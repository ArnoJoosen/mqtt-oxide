use std::{
    io::ErrorKind,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender, TrySendError};
use rumqttc::{
    AsyncClient, ConnectReturnCode, ConnectionError, Event, Incoming, MqttOptions, Outgoing, QoS,
    StateError, SubscribeFilter, SubscribeReasonCode, TlsError, Transport,
};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::{
    config,
    model::{ConnectionProfile, ConnectionState, ReceivedMessage},
};

/// What a session needs to know besides the connection profile.
#[derive(Clone)]
pub struct NetworkSettings {
    pub connect_timeout_seconds: u64,
    pub subscribe_timeout: Duration,
    pub keep_alive: Duration,
    /// Certificate of the test broker, trusted next to those of the system.
    #[cfg(test)]
    pub test_certificate: Option<rustls::pki_types::CertificateDer<'static>>,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            connect_timeout_seconds: config::CONNECT_TIMEOUT_SECONDS,
            subscribe_timeout: Duration::from_secs(config::SUBSCRIBE_TIMEOUT_SECONDS),
            keep_alive: config::KEEP_ALIVE,
            #[cfg(test)]
            test_certificate: None,
        }
    }
}

#[cfg(not(test))]
fn network_settings() -> NetworkSettings {
    NetworkSettings::default()
}

#[cfg(test)]
thread_local! {
    /// Lets a test shorten the timeouts for the sessions it starts.
    pub static TEST_SETTINGS: std::cell::RefCell<NetworkSettings> = std::cell::RefCell::default();
}

#[cfg(test)]
fn network_settings() -> NetworkSettings {
    TEST_SETTINGS.with_borrow(Clone::clone)
}

pub struct Session {
    pub receiver: Receiver<ReceivedMessage>,
    state: Arc<Mutex<ConnectionState>>,
    dropped: Arc<AtomicU64>,
    stop: Option<oneshot::Sender<()>>,
}

impl Session {
    pub fn start(profile: &ConnectionProfile) -> Result<Self> {
        profile.validate_for_connection()?;
        let profile = profile.clone();
        let settings = network_settings();
        let (sender, receiver) = async_channel::bounded(config::MESSAGE_QUEUE);
        let state = Arc::new(Mutex::new(ConnectionState::Connecting));
        let dropped = Arc::new(AtomicU64::new(0));
        let (stop, cancelled) = oneshot::channel();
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
                let options = match options(&profile, &settings) {
                    Ok(options) => options,
                    Err(error) => {
                        set_state(&worker_state, ConnectionState::Failed(format!("{error:#}")));
                        return;
                    }
                };
                runtime.block_on(run(
                    options,
                    settings,
                    sender,
                    worker_state,
                    worker_dropped,
                    cancelled,
                ));
            })
            .context("Could not start the MQTT networking thread")?;
        Ok(Self {
            receiver,
            state,
            dropped,
            stop: Some(stop),
        })
    }

    pub fn state(&self) -> ConnectionState {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn dropped_messages(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.send(()).ok();
        }
    }
}

fn set_state(state: &Mutex<ConnectionState>, next: ConnectionState) {
    *state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = next;
}

fn options(profile: &ConnectionProfile, settings: &NetworkSettings) -> Result<MqttOptions> {
    let id = Uuid::new_v4().simple().to_string();
    let mut options = MqttOptions::new(format!("oxide-{id:.16}"), &profile.host, profile.port);
    options.set_keep_alive(settings.keep_alive);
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
        #[cfg(test)]
        if let Some(certificate) = &settings.test_certificate {
            roots.add(certificate.clone())?;
        }
        let config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        options.set_transport(Transport::tls_with_config(config.into()));
    }
    Ok(options)
}

/// Whether connecting again can help. A refused login or a broken packet would only fail again.
fn worth_retrying(error: &ConnectionError) -> bool {
    match error {
        ConnectionError::MqttState(error) => match error {
            // The broker closed the connection or stopped answering, such as during a restart.
            // The last one means that it was cut in the middle of a packet.
            StateError::ConnectionAborted
            | StateError::AwaitPingResp
            | StateError::Io(_)
            | StateError::Deserialization(rumqttc::Error::Io(_)) => true,
            _ => false,
        },
        // The TLS library reports a bad certificate or answer as invalid data. Anything else
        // means that the connection was cut.
        ConnectionError::Tls(TlsError::Io(error)) => error.kind() != ErrorKind::InvalidData,
        ConnectionError::ConnectionRefused(code) => {
            matches!(code, ConnectReturnCode::ServiceUnavailable)
        }
        ConnectionError::Tls(_) | ConnectionError::NotConnAck(_) => false,
        _ => true,
    }
}

/// Whether the answer to the login was not MQTT, such as from a web server.
fn is_foreign_answer(error: &ConnectionError) -> bool {
    matches!(
        error,
        ConnectionError::NotConnAck(_) | ConnectionError::MqttState(StateError::Deserialization(_))
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "older than this rule; split it when it changes"
)]
async fn run(
    options: MqttOptions,
    settings: NetworkSettings,
    sender: Sender<ReceivedMessage>,
    state: Arc<Mutex<ConnectionState>>,
    dropped: Arc<AtomicU64>,
    mut cancelled: oneshot::Receiver<()>,
) {
    let (client, mut event_loop) = AsyncClient::new(options, 16);
    event_loop
        .network_options
        .set_connection_timeout(settings.connect_timeout_seconds);
    let mut retry_seconds = config::RETRY_FIRST_SECONDS;
    let mut subscription_deadline = None;
    // Whether the current connection got past the login, and whether any connection did.
    let mut logged_in = false;
    let mut found_broker = false;

    loop {
        let result = tokio::select! {
            biased;
            _ = &mut cancelled => {
                // Only flush an existing connection; stopping must never open a new socket.
                if event_loop.network.is_some() {
                    client.try_disconnect().ok();
                    tokio::time::timeout(config::DISCONNECT_TIMEOUT, async {
                        loop {
                            match event_loop.poll().await {
                                Ok(Event::Outgoing(Outgoing::Disconnect)) | Err(_) => break,
                                _ => {},
                            }
                        }
                    }).await.ok();
                }
                set_state(&state, ConnectionState::Disconnected);
                return;
            }
            () = tokio::time::sleep_until(subscription_deadline.unwrap_or_else(||
                tokio::time::Instant::now() + Duration::from_hours(24))),
                if subscription_deadline.is_some() => {
                set_state(&state, ConnectionState::Failed(format!("The broker did not acknowledge the topic subscriptions within {} seconds.", settings.subscribe_timeout.as_secs())));
                return;
            }
            result = event_loop.poll() => result,
        };

        match result {
            Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                logged_in = true;
                found_broker = true;
                set_state(&state, ConnectionState::Subscribing);
                subscription_deadline =
                    Some(tokio::time::Instant::now() + settings.subscribe_timeout);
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
                let preview = publish.payload.get(..config::PREVIEW_BYTES);
                let preview = preview.unwrap_or(&publish.payload);
                let message = ReceivedMessage {
                    topic: publish.topic,
                    original_size: publish.payload.len(),
                    payload: preview.to_vec(),
                    qos: publish.qos as u8,
                    retained: publish.retain,
                };
                match sender.try_send(message) {
                    Err(TrySendError::Full(_)) => {
                        dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    // Closed means that the session is being dropped. `cancelled` was signalled
                    // first, so the next round says goodbye to the broker.
                    Ok(()) | Err(TrySendError::Closed(_)) => {}
                }
            }
            Ok(_) => {}
            Err(error) => {
                subscription_deadline = None;
                let foreign = !std::mem::take(&mut logged_in) && is_foreign_answer(&error);
                if foreign && !found_broker {
                    set_state(
                        &state,
                        ConnectionState::Failed(
                            "This address does not answer like an MQTT broker. Check the host and port.".into(),
                        ),
                    );
                    return;
                }
                // Where a broker was before, it is likely a proxy that reports a restart.
                if !foreign && !worth_retrying(&error) {
                    set_state(&state, ConnectionState::Failed(error.to_string()));
                    return;
                }
                let reason = match error {
                    // Some web servers wait forever for a login they understand.
                    ConnectionError::NetworkTimeout if !found_broker => {
                        "No MQTT broker answered at this address. Check the host and port".into()
                    }
                    error => error.to_string(),
                };
                set_state(
                    &state,
                    ConnectionState::Reconnecting(format!(
                        "{reason}. Retrying in {retry_seconds}s."
                    )),
                );
                tokio::select! {
                    _ = &mut cancelled => { set_state(&state, ConnectionState::Disconnected); return; }
                    () = tokio::time::sleep(Duration::from_secs(retry_seconds)) => {}
                }
                retry_seconds = (retry_seconds * 2).min(config::RETRY_MAX_SECONDS);
            }
        }
    }
}

#[cfg(test)]
mod tests;
