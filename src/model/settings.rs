use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::{DEFAULT_HISTORY_MINUTES, MAX_HISTORY_MINUTES, MAX_RECENT};

/// Which colour mode the app uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follow the operating system's light/dark setting.
    #[default]
    System,
    Light,
    Dark,
}

/// User interface preferences, stored separately from connection profiles.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    /// Name of the chosen light theme; `None` uses the built-in one.
    pub light_theme: Option<String>,
    /// Name of the chosen dark theme; `None` uses the built-in one.
    pub dark_theme: Option<String>,
    /// Connections opened most recently, newest first.
    pub recent_profiles: Vec<Uuid>,
    /// Whether the activity side panel (message arrival timeline) is open.
    pub show_activity: bool,
    /// Whether the publish form under the message inspector is open.
    pub show_publish: bool,
    /// How many minutes of message arrival times to keep (`None` = the default).
    pub activity_window_minutes: Option<u32>,
    /// Whether numeric payloads are recorded and drawn as a graph (off by default; it costs
    /// a little memory per message).
    pub plot_values: bool,
}

impl Settings {
    /// How long arrival times are kept, in milliseconds.
    pub fn activity_window_ms(&self) -> u64 {
        u64::from(
            self.activity_window_minutes
                .unwrap_or(DEFAULT_HISTORY_MINUTES)
                .clamp(1, MAX_HISTORY_MINUTES),
        ) * 60_000
    }

    /// Moves a connection to the front of the recently used list.
    pub fn mark_recent(&mut self, id: Uuid) {
        self.recent_profiles.retain(|existing| *existing != id);
        self.recent_profiles.insert(0, id);
        self.recent_profiles.truncate(MAX_RECENT);
    }

    /// Position in the recent list (0 = most recent), or `None` if never opened.
    pub fn recent_rank(&self, id: Uuid) -> Option<usize> {
        self.recent_profiles
            .iter()
            .position(|existing| *existing == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_connections_are_newest_first_without_duplicates() {
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut settings = Settings::default();
        settings.mark_recent(a);
        settings.mark_recent(b);
        settings.mark_recent(c);
        settings.mark_recent(a);
        assert_eq!(settings.recent_profiles, vec![a, c, b]);
        assert_eq!(settings.recent_rank(a), Some(0));
        assert_eq!(settings.recent_rank(b), Some(2));
        assert_eq!(settings.recent_rank(Uuid::new_v4()), None);
    }

    #[test]
    fn old_settings_without_recent_list_still_load() {
        let settings: Settings = serde_json::from_str(r#"{"appearance":"dark"}"#).unwrap();
        assert!(settings.recent_profiles.is_empty());
        assert!(!settings.show_publish);
    }

    #[test]
    fn history_length_from_the_file_stays_within_limits() {
        for (minutes, expected) in [
            (None, DEFAULT_HISTORY_MINUTES),
            (Some(0), 1),
            (Some(15), 15),
            (Some(u32::MAX), MAX_HISTORY_MINUTES),
        ] {
            let settings = Settings {
                activity_window_minutes: minutes,
                ..Settings::default()
            };
            assert_eq!(settings.activity_window_ms(), u64::from(expected) * 60_000);
        }
    }

    #[test]
    fn the_list_of_recent_connections_does_not_grow_forever() {
        let mut settings = Settings::default();
        let first = Uuid::new_v4();
        settings.mark_recent(first);
        for _ in 0..MAX_RECENT {
            settings.mark_recent(Uuid::new_v4());
        }
        assert_eq!(settings.recent_profiles.len(), MAX_RECENT);
        assert_eq!(settings.recent_rank(first), None);
    }
}
