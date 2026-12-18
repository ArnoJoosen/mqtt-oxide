use uuid::Uuid;

use super::{ConnectionController, ExplorerState, InspectorState, connection::PollOutcome};
use crate::model::ConnectionProfile;

/// Everything belonging to one open connection tab: its session, topic tree and inspector.
pub struct Workspace {
    /// Unique per open tab; stays stable when other tabs are closed.
    pub id: u64,
    /// The profile this tab was opened from, or `None` for the empty placeholder.
    pub profile_id: Option<Uuid>,
    pub connection: ConnectionController,
    pub explorer: ExplorerState,
    pub inspector: InspectorState,
}

impl Workspace {
    pub fn new(id: u64, profile_id: Option<Uuid>) -> Self {
        Self {
            id,
            profile_id,
            connection: ConnectionController::default(),
            explorer: ExplorerState::default(),
            inspector: InspectorState::default(),
        }
    }

    /// Clears old data and starts a fresh session. Returns false if it could not start.
    pub fn connect(&mut self, profile: &ConnectionProfile) -> bool {
        self.reset();
        self.connection.start(profile)
    }

    pub fn disconnect(&mut self) {
        self.connection.stop();
    }

    /// Stops the session and discards everything received so far.
    pub fn reset(&mut self) {
        self.connection.reset();
        self.explorer.reset();
        self.inspector.clear();
    }

    /// Drains pending messages and keeps the inspector in step.
    pub fn poll(&mut self) -> PollOutcome {
        let outcome = self.connection.process_pending(&mut self.explorer);
        if outcome.changed {
            self.sync_inspector();
        }
        outcome
    }

    pub fn select_topic(&mut self, node: usize) {
        self.explorer.selected = Some(node);
        self.sync_inspector();
    }

    /// Re-parses the selected message. Call whenever the selection or its message changes.
    pub fn sync_inspector(&mut self) {
        self.inspector.sync(&self.explorer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_workspace_is_idle_and_empty() {
        let mut workspace = Workspace::new(7, None);
        assert!(!workspace.connection.is_active());
        assert!(workspace.explorer.selected.is_none());
        let outcome = workspace.poll();
        assert!(!outcome.changed && !outcome.keep_polling);
    }

    #[test]
    fn failed_connect_leaves_a_clean_workspace() {
        let mut workspace = Workspace::new(1, None);
        let profile = ConnectionProfile {
            host: String::new(),
            ..ConnectionProfile::default()
        };
        assert!(!workspace.connect(&profile));
        assert!(!workspace.connection.is_active());
        assert_eq!(workspace.explorer.node_count(), 0);
        workspace.reset();
    }
}
