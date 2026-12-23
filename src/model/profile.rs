use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::{DEFAULT_HOST, DEFAULT_PORT};

#[derive(Clone, Serialize, Deserialize)]
pub struct ConnectionProfile {
    pub id: Uuid,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub use_tls: bool,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

impl Default for ConnectionProfile {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            name: String::new(),
            host: DEFAULT_HOST.into(),
            port: DEFAULT_PORT,
            use_tls: false,
            username: String::new(),
            password: String::new(),
        }
    }
}

impl ConnectionProfile {
    pub fn validate(&self) -> Result<()> {
        ensure!(!self.name.trim().is_empty(), "Enter a profile name.");
        ensure!(!self.host.trim().is_empty(), "Enter a broker host.");
        ensure!(
            !self.host.contains("://")
                && !self.host.contains('/')
                && !self.host.chars().any(char::is_whitespace),
            "Use a hostname or IP address, without a scheme, path, or spaces."
        );
        ensure!(self.port != 0, "Port must be a number from 1 to 65535.");
        Ok(())
    }

    /// Stricter check applied when editing a profile or connecting. It is kept apart from
    /// `validate` so profile files saved before this rule existed still load.
    pub fn validate_for_connection(&self) -> Result<()> {
        self.validate()?;
        ensure!(
            self.password.is_empty() || !self.username.is_empty(),
            "Enter a username when using a password."
        );
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ProfileCollection {
    pub version: u32,
    pub profiles: Vec<ConnectionProfile>,
    #[serde(default)]
    pub selected_profile_id: Option<Uuid>,
}

impl Default for ProfileCollection {
    fn default() -> Self {
        Self {
            version: 1,
            profiles: Vec::new(),
            selected_profile_id: None,
        }
    }
}

impl ProfileCollection {
    pub fn remove_profile(&mut self, id: Uuid) -> bool {
        let before = self.profiles.len();
        self.profiles.retain(|profile| profile.id != id);
        if self.selected_profile_id == Some(id) {
            self.selected_profile_id = None;
        }
        self.profiles.len() != before
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1,
            "Unsupported profile file version: {}",
            self.version
        );
        let mut ids = std::collections::HashSet::new();
        for profile in &self.profiles {
            profile.validate()?;
            ensure!(
                ids.insert(profile.id),
                "The profiles file contains duplicate profile IDs."
            );
        }
        ensure!(
            self.selected_profile_id.is_none_or(|id| ids.contains(&id)),
            "The selected profile does not exist in the profiles file."
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_without_username_is_rejected_for_connection_but_still_loads() {
        let profile = ConnectionProfile {
            name: "p".into(),
            password: "secret".into(),
            ..ConnectionProfile::default()
        };
        assert!(profile.validate().is_ok());
        assert!(profile.validate_for_connection().is_err());
        let with_user = ConnectionProfile {
            username: "user".into(),
            ..profile
        };
        assert!(with_user.validate_for_connection().is_ok());
    }

    #[test]
    fn only_plain_host_names_are_accepted() {
        let named = |host: &str| ConnectionProfile {
            name: "p".into(),
            host: host.into(),
            ..ConnectionProfile::default()
        };
        for host in ["localhost", "192.168.1.10", "broker.example.com", "::1"] {
            assert!(named(host).validate().is_ok(), "{host}");
        }
        for host in ["", "  ", "mqtt://broker", "broker/path", "my broker"] {
            assert!(named(host).validate().is_err(), "{host:?}");
        }
        let no_port = ConnectionProfile {
            port: 0,
            ..named("localhost")
        };
        assert!(no_port.validate().is_err());
    }

    #[test]
    fn a_file_with_conflicting_connections_is_refused() {
        let profile = ConnectionProfile {
            name: "p".into(),
            ..ConnectionProfile::default()
        };
        let twice = ProfileCollection {
            profiles: vec![profile.clone(), profile.clone()],
            ..ProfileCollection::default()
        };
        assert!(twice.validate().is_err());
        let unknown_selection = ProfileCollection {
            profiles: vec![profile],
            selected_profile_id: Some(Uuid::new_v4()),
            ..ProfileCollection::default()
        };
        assert!(unknown_selection.validate().is_err());
    }
}
