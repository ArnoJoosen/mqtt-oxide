//! The side of a connection that the app sees.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

use anyhow::{Context, Result};
use async_channel::Receiver;
use tokio::sync::oneshot;

use super::{
    options::{network_settings, options},
    worker,
};
use crate::{
    config,
    model::{ConnectionProfile, ConnectionState, ReceivedMessage},
};

/// A connection to one broker. Dropping it says goodbye to the broker and stops the thread.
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
                runtime.block_on(worker::run(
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

pub fn set_state(state: &Mutex<ConnectionState>, next: ConnectionState) {
    *state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = next;
}
