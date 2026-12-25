//! The side of a connection that the app sees.

use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicU64, Ordering},
};
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use async_channel::Receiver;
use rumqttc::QoS;
use tokio::sync::oneshot;

use super::{
    options::{network_settings, options},
    outbox::{Outbox, Publishing},
    worker,
};
use crate::{
    config,
    model::{ConnectionProfile, ConnectionState, PublishRequest, PublishStatus, ReceivedMessage},
};

/// A connection to one broker. Dropping it says goodbye to the broker and stops the thread.
pub struct Session {
    pub receiver: Receiver<ReceivedMessage>,
    pub(super) state: Arc<Mutex<ConnectionState>>,
    dropped: Arc<AtomicU64>,
    pub(super) outbox: Arc<Outbox>,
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
        let outbox = Arc::new(Outbox::default());
        let (stop, cancelled) = oneshot::channel();
        let worker_state = state.clone();
        let worker_dropped = dropped.clone();
        let worker_outbox = outbox.clone();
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
                runtime.block_on(worker::run(
                    options,
                    settings,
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
        lock(&self.state).clone()
    }

    pub fn dropped_messages(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Hands a message to the networking thread. Refuses while not connected, because the
    /// MQTT library would keep it and send it at an unexpected moment.
    pub fn publish(&self, request: PublishRequest) -> Result<()> {
        request.validate()?;
        // Held until the message is handed over, so a lost connection is noticed either
        // before this or for this message. See `connection_lost`.
        let state = lock(&self.state);
        self.hand_over(&state, request)
    }

    pub(super) fn hand_over(&self, state: &ConnectionState, request: PublishRequest) -> Result<()> {
        let qos = match request.qos {
            0 => QoS::AtMostOnce,
            1 => QoS::AtLeastOnce,
            _ => QoS::ExactlyOnce,
        };
        ensure!(
            matches!(state, ConnectionState::Connected { .. }),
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
            stop.send(()).ok();
        }
    }
}

pub fn lock(state: &Mutex<ConnectionState>) -> MutexGuard<'_, ConnectionState> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn set_state(state: &Mutex<ConnectionState>, next: ConnectionState) {
    *lock(state) = next;
}

/// Records that the connection broke, together with what that means for a message that was
/// being sent.
pub fn connection_lost(state: &Mutex<ConnectionState>, outbox: &Outbox, next: ConnectionState) {
    #[cfg(test)]
    outbox.breaks.fetch_add(1, Ordering::SeqCst);
    let mut state = lock(state);
    let mut publishing = outbox.publishing();
    publishing.fail("The connection was lost. The message may or may not have arrived.");
    publishing.reset_needed = false;
    *state = next;
}
