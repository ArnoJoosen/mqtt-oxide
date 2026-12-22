use std::{
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender, TrySendError};
use rumqttc::{
    AsyncClient, ConnectionError, Event, Incoming, MqttOptions, Outgoing, QoS, SubscribeFilter,
    SubscribeReasonCode, Transport,
};
use tokio::sync::{Notify, oneshot};
use uuid::Uuid;

use crate::{
    config,
    model::{ConnectionProfile, ConnectionState, PublishRequest, PublishStatus, ReceivedMessage},
};

/// The message being published, or the last one. Only one is in progress at a time, so a
/// reply from the broker always belongs to it.
#[derive(Default)]
struct Publishing {
    status: PublishStatus,
    qos: u8,
    started: Option<Instant>,
    /// Known once the message was written to the connection; 0 for QoS 0.
    packet_id: Option<u16>,
    /// The message timed out, so the networking thread must start a fresh connection.
    /// Otherwise the MQTT library keeps waiting for it: a late reply could be taken for the
    /// next message, and reusing its packet id would block all publishing.
    reset_needed: bool,
}

impl Publishing {
    fn sending(&self) -> bool {
        self.status == PublishStatus::Sending
    }

    fn written(&mut self, packet_id: u16) {
        if self.sending() && self.packet_id.is_none() {
            self.packet_id = Some(packet_id);
            if self.qos == 0 {
                self.status = PublishStatus::Sent;
            }
        }
    }

    /// Handles the last reply of a QoS level: PubAck for 1, PubComp for 2.
    fn confirmed(&mut self, qos: u8, packet_id: u16) {
        if self.sending() && self.qos == qos && self.packet_id == Some(packet_id) {
            self.status = PublishStatus::Confirmed;
        }
    }

    fn fail(&mut self, reason: &str) {
        if self.sending() {
            self.status = PublishStatus::Failed(reason.into());
        }
    }
}

/// State shared between the UI and the networking thread.
#[derive(Default)]
struct Outbox {
    /// Set by the networking thread once it is ready.
    client: OnceLock<AsyncClient>,
    publishing: Mutex<Publishing>,
    /// Wakes the networking thread when `reset_needed` is set.
    timed_out: Notify,
}

impl Outbox {
    fn publishing(&self) -> MutexGuard<'_, Publishing> {
        self.publishing
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    /// Waits until the connection has to be replaced. Ignores a wake-up that is left over from
    /// a connection that was already lost.
    async fn reset_needed(&self) {
        loop {
            self.timed_out.notified().await;
            if self.publishing().reset_needed {
                return;
            }
        }
    }
}

pub struct Session {
    pub receiver: Receiver<ReceivedMessage>,
    state: Arc<Mutex<ConnectionState>>,
    dropped: Arc<AtomicU64>,
    outbox: Arc<Outbox>,
    stop: Option<oneshot::Sender<()>>,
}

impl Session {
    pub fn start(profile: &ConnectionProfile) -> Result<Self> {
        profile.validate_for_connection()?;
        let profile = profile.clone();
        let (sender, receiver) = async_channel::bounded(config::MESSAGE_QUEUE);
        let state = Arc::new(Mutex::new(ConnectionState::Connecting));
        let dropped = Arc::new(AtomicU64::new(0));
        let outbox = Arc::new(Outbox::default());
        let (stop, cancelled) = oneshot::channel();
        let worker_outbox = outbox.clone();
        let worker_state = state.clone();
        let worker_dropped = dropped.clone();
        std::thread::Builder::new()
            .name("mqttoxide-network".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        set_state(
                            &worker_state,
                            ConnectionState::Failed(format!("Could not start networking: {error}")),
                        );
                        return;
                    }
                };
                let options = match options(&profile) {
                    Ok(options) => options,
                    Err(error) => {
                        set_state(&worker_state, ConnectionState::Failed(format!("{error:#}")));
                        return;
                    }
                };
                runtime.block_on(run(
                    options,
                    sender,
                    worker_state,
                    worker_dropped,
                    worker_outbox,
                    cancelled,
                ));
            })
            .context("Could not start the MQTT networking thread")?;
        Ok(Self {
            receiver,
            state,
            dropped,
            outbox,
            stop: Some(stop),
        })
    }

    pub fn state(&self) -> ConnectionState {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn dropped_messages(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Hands a message to the networking thread. Refuses while not connected, because the
    /// MQTT library would keep it and send it at an unexpected moment.
    pub fn publish(&self, request: PublishRequest) -> Result<()> {
        request.validate()?;
        let qos = match request.qos {
            0 => QoS::AtMostOnce,
            1 => QoS::AtLeastOnce,
            _ => QoS::ExactlyOnce,
        };
        // Held until the message is handed over, so a lost connection is noticed either
        // before this or for this message. See `connection_lost`.
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        ensure!(
            matches!(*state, ConnectionState::Connected { .. }),
            "Not connected."
        );
        let client = self.outbox.client.get().context("Not connected.")?;
        let mut publishing = self.outbox.publishing();
        ensure!(!publishing.sending(), "Still sending the previous message.");
        ensure!(
            !publishing.reset_needed,
            "Reconnecting. Try again in a moment."
        );
        client
            .try_publish(request.topic, qos, request.retain, request.payload)
            .map_err(|_| anyhow::anyhow!("The connection is too busy. Try again."))?;
        *publishing = Publishing {
            status: PublishStatus::Sending,
            qos: request.qos,
            started: Some(Instant::now()),
            packet_id: None,
            reset_needed: false,
        };
        Ok(())
    }

    /// Also notices when the message took too long, so call this regularly while sending.
    pub fn publish_status(&self) -> PublishStatus {
        let mut publishing = self.outbox.publishing();
        if publishing.sending()
            && publishing
                .started
                .is_some_and(|started| started.elapsed() >= config::PUBLISH_TIMEOUT)
        {
            publishing.fail(
                "The broker did not confirm the message in time. It may or may not have arrived.",
            );
            publishing.reset_needed = true;
            self.outbox.timed_out.notify_one();
        }
        publishing.status.clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

fn set_state(state: &Mutex<ConnectionState>, next: ConnectionState) {
    *state.lock().unwrap_or_else(|error| error.into_inner()) = next;
}

/// Records that the connection broke, together with what that means for a message that was
/// being sent.
fn connection_lost(state: &Mutex<ConnectionState>, outbox: &Outbox, next: ConnectionState) {
    let mut state = state.lock().unwrap_or_else(|error| error.into_inner());
    let mut publishing = outbox.publishing();
    publishing.fail("The connection was lost. The message may or may not have arrived.");
    publishing.reset_needed = false;
    *state = next;
}

fn options(profile: &ConnectionProfile) -> Result<MqttOptions> {
    let id = Uuid::new_v4().simple().to_string();
    let mut options = MqttOptions::new(format!("oxide-{}", &id[..16]), &profile.host, profile.port);
    options.set_keep_alive(config::KEEP_ALIVE);
    options.set_clean_session(true);
    options.set_max_packet_size(config::MAX_PACKET_BYTES, config::MAX_PACKET_BYTES);
    if !profile.username.is_empty() {
        options.set_credentials(&profile.username, &profile.password);
    }
    if profile.use_tls {
        let native = rustls_native_certs::load_native_certs();
        let mut roots = rustls::RootCertStore::empty();
        let (added, _) = roots.add_parsable_certificates(native.certs);
        ensure!(
            added > 0,
            "No usable system CA certificates were found for TLS."
        );
        let config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        options.set_transport(Transport::tls_with_config(config.into()));
    }
    Ok(options)
}

async fn run(
    options: MqttOptions,
    sender: Sender<ReceivedMessage>,
    state: Arc<Mutex<ConnectionState>>,
    dropped: Arc<AtomicU64>,
    outbox: Arc<Outbox>,
    mut cancelled: oneshot::Receiver<()>,
) {
    let (client, mut event_loop) = AsyncClient::new(options, 16);
    let _ = outbox.client.set(client.clone());
    event_loop
        .network_options
        .set_connection_timeout(config::CONNECT_TIMEOUT_SECONDS);
    let mut retry_seconds = config::RETRY_FIRST_SECONDS;
    let mut subscription_deadline = None;

    loop {
        let result = tokio::select! {
            biased;
            _ = &mut cancelled => {
                // Only flush an existing connection; stopping must never open a new socket.
                if event_loop.network.is_some() {
                    let _ = client.try_disconnect();
                    let _ = tokio::time::timeout(config::DISCONNECT_TIMEOUT, async {
                        loop {
                            match event_loop.poll().await {
                                Ok(Event::Outgoing(Outgoing::Disconnect)) | Err(_) => break,
                                _ => {},
                            }
                        }
                    }).await;
                }
                set_state(&state, ConnectionState::Disconnected);
                return;
            }
            _ = tokio::time::sleep_until(subscription_deadline.unwrap_or_else(||
                tokio::time::Instant::now() + Duration::from_secs(86400))),
                if subscription_deadline.is_some() => {
                set_state(&state, ConnectionState::Failed(format!("The broker did not acknowledge the topic subscriptions within {} seconds.", config::SUBSCRIBE_TIMEOUT_SECONDS)));
                return;
            }
            _ = outbox.reset_needed() => {
                event_loop.clean();
                // Forget the message instead of sending it again on the new connection.
                event_loop.pending.clear();
                event_loop.state.events.clear();
                event_loop.state.collision = None;
                subscription_deadline = None;
                connection_lost(&state, &outbox, ConnectionState::Reconnecting(
                    "The broker did not confirm a message in time. Reconnecting.".into()
                ));
                continue;
            }
            result = event_loop.poll() => result,
        };

        match result {
            Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                set_state(&state, ConnectionState::Subscribing);
                subscription_deadline = Some(
                    tokio::time::Instant::now()
                        + Duration::from_secs(config::SUBSCRIBE_TIMEOUT_SECONDS),
                );
                if let Err(error) = client.try_subscribe_many([
                    SubscribeFilter::new("#".into(), QoS::AtLeastOnce),
                    SubscribeFilter::new("$SYS/#".into(), QoS::AtLeastOnce),
                ]) {
                    set_state(
                        &state,
                        ConnectionState::Failed(format!("Could not subscribe: {error}")),
                    );
                    return;
                }
            }
            Ok(Event::Incoming(Incoming::SubAck(ack))) => {
                subscription_deadline = None;
                if !matches!(
                    ack.return_codes.first(),
                    Some(SubscribeReasonCode::Success(_))
                ) {
                    set_state(&state, ConnectionState::Failed(
                        "The broker rejected the # subscription. Check this account's topic permissions.".into()
                    ));
                    return;
                }
                retry_seconds = config::RETRY_FIRST_SECONDS;
                let system_topics = matches!(
                    ack.return_codes.get(1),
                    Some(SubscribeReasonCode::Success(_))
                );
                set_state(&state, ConnectionState::Connected { system_topics });
            }
            Ok(Event::Incoming(Incoming::Publish(publish))) => {
                let message = ReceivedMessage {
                    topic: publish.topic,
                    original_size: publish.payload.len(),
                    payload: publish.payload[..publish.payload.len().min(config::PREVIEW_BYTES)]
                        .to_vec(),
                    qos: publish.qos as u8,
                    retained: publish.retain,
                };
                match sender.try_send(message) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) => {
                        dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(TrySendError::Closed(_)) => return,
                }
            }
            Ok(Event::Outgoing(Outgoing::Publish(packet_id))) => {
                outbox.publishing().written(packet_id);
            }
            Ok(Event::Incoming(Incoming::PubAck(ack))) => {
                outbox.publishing().confirmed(1, ack.pkid);
            }
            Ok(Event::Incoming(Incoming::PubComp(done))) => {
                outbox.publishing().confirmed(2, done.pkid);
            }
            Ok(_) => {}
            Err(error) => {
                subscription_deadline = None;
                if matches!(
                    error,
                    ConnectionError::ConnectionRefused(_)
                        | ConnectionError::Tls(_)
                        | ConnectionError::MqttState(_)
                        | ConnectionError::NotConnAck(_)
                ) {
                    connection_lost(&state, &outbox, ConnectionState::Failed(error.to_string()));
                    return;
                }
                connection_lost(
                    &state,
                    &outbox,
                    ConnectionState::Reconnecting(format!(
                        "{error}. Retrying in {retry_seconds}s."
                    )),
                );
                tokio::select! {
                    _ = &mut cancelled => { set_state(&state, ConnectionState::Disconnected); return; }
                    _ = tokio::time::sleep(Duration::from_secs(retry_seconds)) => {}
                }
                retry_seconds = (retry_seconds * 2).min(config::RETRY_MAX_SECONDS);
            }
        }
    }
}

#[cfg(test)]
mod tests;
