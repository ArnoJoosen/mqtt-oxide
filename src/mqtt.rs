use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender, TrySendError};
use rumqttc::{
    AsyncClient, ConnectionError, Event, Incoming, MqttOptions, Outgoing, QoS, SubscribeFilter,
    SubscribeReasonCode, Transport,
};
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::profiles::ConnectionProfile;

pub const PREVIEW_BYTES: usize = 64 * 1024;
const MESSAGE_QUEUE: usize = 256;

#[derive(Clone, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Subscribing,
    Connected { system_topics: bool },
    Reconnecting(String),
    Failed(String),
}

impl ConnectionState {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Connecting | Self::Subscribing | Self::Connected { .. } | Self::Reconnecting(_)
        )
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting…",
            Self::Subscribing => "Subscribing…",
            Self::Connected { .. } => "Connected",
            Self::Reconnecting(_) => "Reconnecting…",
            Self::Failed(_) => "Connection failed",
        }
    }

    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::Reconnecting(message) | Self::Failed(message) => Some(message),
            Self::Connected {
                system_topics: false,
            } => Some(
                "Connected to #. The broker did not allow $SYS/#; system topics are unavailable.",
            ),
            _ => None,
        }
    }
}

pub struct ReceivedMessage {
    pub topic: String,
    pub payload: Vec<u8>,
    pub original_size: usize,
    pub qos: u8,
    pub retained: bool,
}

pub struct Session {
    pub receiver: Receiver<ReceivedMessage>,
    state: Arc<Mutex<ConnectionState>>,
    dropped: Arc<AtomicU64>,
    stop: Option<oneshot::Sender<()>>,
}

impl Session {
    pub fn start(profile: &ConnectionProfile) -> Result<Self> {
        profile.validate()?;
        ensure!(
            profile.password.is_empty() || !profile.username.is_empty(),
            "Enter a username when using a password."
        );
        let profile = profile.clone();
        let (sender, receiver) = async_channel::bounded(MESSAGE_QUEUE);
        let state = Arc::new(Mutex::new(ConnectionState::Connecting));
        let dropped = Arc::new(AtomicU64::new(0));
        let (stop, cancelled) = oneshot::channel();
        let worker_state = state.clone();
        let worker_dropped = dropped.clone();
        std::thread::Builder::new()
            .name("oxide-mqtt-network".into())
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
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn dropped_messages(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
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

fn options(profile: &ConnectionProfile) -> Result<MqttOptions> {
    let id = Uuid::new_v4().simple().to_string();
    let mut options = MqttOptions::new(format!("oxide-{}", &id[..16]), &profile.host, profile.port);
    options.set_keep_alive(Duration::from_secs(30));
    options.set_clean_session(true);
    options.set_max_packet_size(1024 * 1024, 1024 * 1024);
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
    mut cancelled: oneshot::Receiver<()>,
) {
    let (client, mut event_loop) = AsyncClient::new(options, 16);
    event_loop.network_options.set_connection_timeout(10);
    let mut retry_seconds = 1;
    let mut subscription_deadline = None;

    loop {
        let result = tokio::select! {
            biased;
            _ = &mut cancelled => {
                // Only flush an existing connection; stopping must never open a new socket.
                if event_loop.network.is_some() {
                    let _ = client.try_disconnect();
                    let _ = tokio::time::timeout(Duration::from_millis(500), async {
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
                set_state(&state, ConnectionState::Failed("The broker did not acknowledge the topic subscriptions within 10 seconds.".into()));
                return;
            }
            result = event_loop.poll() => result,
        };

        match result {
            Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                set_state(&state, ConnectionState::Subscribing);
                subscription_deadline = Some(tokio::time::Instant::now() + Duration::from_secs(10));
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
                retry_seconds = 1;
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
                    payload: publish.payload[..publish.payload.len().min(PREVIEW_BYTES)].to_vec(),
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
                    set_state(&state, ConnectionState::Failed(error.to_string()));
                    return;
                }
                set_state(
                    &state,
                    ConnectionState::Reconnecting(format!(
                        "{error}. Retrying in {retry_seconds}s."
                    )),
                );
                tokio::select! {
                    _ = &mut cancelled => { set_state(&state, ConnectionState::Disconnected); return; }
                    _ = tokio::time::sleep(Duration::from_secs(retry_seconds)) => {}
                }
                retry_seconds = (retry_seconds * 2).min(30);
            }
        }
    }
}

#[cfg(test)]
mod tests;
