use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
            host: "localhost".into(),
            port: 1883,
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
