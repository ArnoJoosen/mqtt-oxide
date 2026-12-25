use std::time::Instant;

use super::ExplorerState;
use crate::{
    config::{BATCH_MESSAGES, BATCH_TIME},
    model::{ConnectionProfile, ConnectionState, PublishRequest, PublishStatus},
    mqtt::Session,
};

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
    publish_status: PublishStatus,
    /// The draft was edited while its message was being sent.
    draft_changed: bool,
}

impl Default for ConnectionController {
    fn default() -> Self {
        Self {
            state: ConnectionState::Disconnected,
            session: None,
            dropped: 0,
            publish_status: PublishStatus::Idle,
            draft_changed: false,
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

    pub fn is_connected(&self) -> bool {
        matches!(self.state, ConnectionState::Connected { .. })
    }

    pub fn can_publish(&self) -> bool {
        self.is_connected() && self.publish_status != PublishStatus::Sending
    }

    pub fn publish_status(&self) -> &PublishStatus {
        &self.publish_status
    }

    /// Call when the draft changes: an earlier result says nothing about the new text.
    pub fn draft_changed(&mut self) {
        if self.publish_status == PublishStatus::Sending {
            self.draft_changed = true;
        } else {
            self.publish_status = PublishStatus::Idle;
        }
    }

    /// Shows why a message cannot be sent.
    pub fn refuse_publish(&mut self, reason: &str) {
        if self.publish_status != PublishStatus::Sending {
            self.publish_status = PublishStatus::Failed(reason.into());
        }
    }

    /// Sends a message. The outcome, including a refusal, ends up in `publish_status`. Does
    /// nothing while not connected; that is visible from the connection state.
    pub fn publish(&mut self, request: PublishRequest) {
        if self.publish_status == PublishStatus::Sending {
            return;
        }
        self.draft_changed = false;
        let Some(session) = self.session.as_ref().filter(|_| self.is_connected()) else {
            return;
        };
        self.publish_status = match session.publish(request) {
            Ok(()) => PublishStatus::Sending,
            // The connection was lost since the last update.
            Err(_) if !matches!(session.state(), ConnectionState::Connected { .. }) => {
                PublishStatus::Idle
            }
            Err(error) => PublishStatus::Failed(error.to_string()),
        };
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
        if self.publish_status == PublishStatus::Sending {
            self.publish_status = PublishStatus::Failed(
                "Disconnected before the message was confirmed. It may or may not have arrived."
                    .into(),
            );
        }
    }

    /// Stops the session and clears the dropped-message counter.
    pub fn reset(&mut self) {
        self.stop();
        self.dropped = 0;
        self.publish_status = PublishStatus::Idle;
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
        // A refusal is only known here, so the session's older result must not replace it.
        if self.publish_status == PublishStatus::Sending {
            self.publish_status = session.publish_status();
            changed |= self.publish_status != PublishStatus::Sending;
            // A success belongs to the text that was sent; a failure is still worth showing.
            if self.draft_changed
                && matches!(
                    self.publish_status,
                    PublishStatus::Sent | PublishStatus::Confirmed
                )
            {
                self.publish_status = PublishStatus::Idle;
            }
        }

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
    fn a_publish_result_is_cleared_when_the_draft_changes() {
        let mut controller = ConnectionController::default();
        // Not connected: nothing is sent, and nothing stays behind for later.
        controller.publish(PublishRequest::default());
        assert_eq!(controller.publish_status(), &PublishStatus::Idle);
        controller.refuse_publish("no");
        assert_eq!(
            controller.publish_status(),
            &PublishStatus::Failed("no".into())
        );
        controller.draft_changed();
        assert_eq!(controller.publish_status(), &PublishStatus::Idle);
        // A message on its way keeps its status.
        controller.publish_status = PublishStatus::Sending;
        controller.draft_changed();
        assert_eq!(controller.publish_status(), &PublishStatus::Sending);
        assert!(controller.draft_changed);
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
