use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
}

/// How many recently used connections are remembered.
const MAX_RECENT: usize = 32;

impl Settings {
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
    }
}
