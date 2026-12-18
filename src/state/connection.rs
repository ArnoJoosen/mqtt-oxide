use std::time::{Duration, Instant};

use super::ExplorerState;
use crate::{
    model::{ConnectionProfile, ConnectionState},
    mqtt::Session,
};

const BATCH_MESSAGES: usize = 512;
const BATCH_TIME: Duration = Duration::from_millis(8);

/// Result of draining pending messages.
pub struct PollOutcome {
    /// Something visible changed and the UI should redraw.
    pub changed: bool,
    /// More polling is needed (connection active or messages still queued).
    pub keep_polling: bool,
}

/// Owns the MQTT session and its connection state.
pub struct ConnectionController {
    state: ConnectionState,
    session: Option<Session>,
    dropped: u64,
}

impl Default for ConnectionController {
    fn default() -> Self {
        Self {
            state: ConnectionState::Disconnected,
            session: None,
            dropped: 0,
        }
    }
}

impl ConnectionController {
    pub fn state(&self) -> &ConnectionState {
        &self.state
    }

    pub fn dropped_messages(&self) -> u64 {
        self.dropped
    }

    pub fn is_active(&self) -> bool {
        self.state.is_active()
    }

    /// Starts a session. Returns false and records a failed state if it could not start.
    pub fn start(&mut self, profile: &ConnectionProfile) -> bool {
        self.reset();
        match Session::start(profile) {
            Ok(session) => {
                self.state = ConnectionState::Connecting;
                self.session = Some(session);
                true
            }
            Err(error) => {
                self.state = ConnectionState::Failed(error.to_string());
                false
            }
        }
    }

    pub fn stop(&mut self) {
        self.session = None;
        self.state = ConnectionState::Disconnected;
    }

    /// Stops the session and clears the dropped-message counter.
    pub fn reset(&mut self) {
        self.stop();
        self.dropped = 0;
    }

    /// Drains queued messages into the explorer, bounded in count and time so the
    /// foreground executor stays responsive.
    pub fn process_pending(&mut self, explorer: &mut ExplorerState) -> PollOutcome {
        let Some(session) = self.session.as_ref() else {
            return PollOutcome {
                changed: false,
                keep_polling: false,
            };
        };
        let state = session.state();
        let dropped = session.dropped_messages();
        let mut changed = self.state != state || self.dropped != dropped;
        self.state = state;
        self.dropped = dropped;

        let nodes_before = explorer.node_count();
        let started = Instant::now();
        for _ in 0..BATCH_MESSAGES {
            let Ok(message) = session.receiver.try_recv() else {
                break;
            };
            explorer.topics.ingest(message);
            changed = true;
            if started.elapsed() >= BATCH_TIME {
                break;
            }
        }
        explorer.finish_batch(nodes_before);

        PollOutcome {
            changed,
            // A terminal failure needs no idle polling once all queued messages are drained.
            keep_polling: self.state.is_active() || !session.receiver.is_empty(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_controller_has_nothing_to_poll() {
        let mut controller = ConnectionController::default();
        let mut explorer = ExplorerState::default();
        let outcome = controller.process_pending(&mut explorer);
        assert!(!outcome.changed && !outcome.keep_polling);
        assert!(!controller.is_active());
    }

    #[test]
    fn invalid_profile_fails_without_a_session() {
        let mut controller = ConnectionController::default();
        let profile = ConnectionProfile {
            host: String::new(),
            ..ConnectionProfile::default()
        };
        assert!(!controller.start(&profile));
        assert!(matches!(controller.state(), ConnectionState::Failed(_)));
        assert!(!controller.is_active());
        controller.stop();
        assert!(matches!(controller.state(), ConnectionState::Disconnected));
    }
}
