//! How to connect: address, login, TLS and timeouts.

use std::time::Duration;

use anyhow::{Result, ensure};
use rumqttc::{MqttOptions, Transport};
use uuid::Uuid;

use crate::{config, model::ConnectionProfile};

/// What a session needs to know besides the connection profile.
#[derive(Clone)]
pub struct NetworkSettings {
    pub connect_timeout_seconds: u64,
    pub subscribe_timeout: Duration,
    pub keep_alive: Duration,
    /// Certificate of the test broker, trusted next to those of the system.
    #[cfg(test)]
    pub test_certificate: Option<rustls::pki_types::CertificateDer<'static>>,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            connect_timeout_seconds: config::CONNECT_TIMEOUT_SECONDS,
            subscribe_timeout: Duration::from_secs(config::SUBSCRIBE_TIMEOUT_SECONDS),
            keep_alive: config::KEEP_ALIVE,
            #[cfg(test)]
            test_certificate: None,
        }
    }
}

#[cfg(not(test))]
pub fn network_settings() -> NetworkSettings {
    NetworkSettings::default()
}

#[cfg(test)]
thread_local! {
    /// Lets a test shorten the timeouts for the sessions it starts.
    pub static TEST_SETTINGS: std::cell::RefCell<NetworkSettings> = std::cell::RefCell::default();
}

#[cfg(test)]
pub fn network_settings() -> NetworkSettings {
    TEST_SETTINGS.with_borrow(Clone::clone)
}

/// Everything the MQTT library needs to connect.
pub fn options(profile: &ConnectionProfile, settings: &NetworkSettings) -> Result<MqttOptions> {
    let id = Uuid::new_v4().simple().to_string();
    let mut options = MqttOptions::new(format!("oxide-{id:.16}"), &profile.host, profile.port);
    options.set_keep_alive(settings.keep_alive);
    options.set_clean_session(true);
    options.set_max_packet_size(config::MAX_PACKET_BYTES, config::MAX_PACKET_BYTES);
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
        #[cfg(test)]
        if let Some(certificate) = &settings.test_certificate {
            roots.add(certificate.clone())?;
        }
        let config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        options.set_transport(Transport::tls_with_config(config.into()));
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_and_the_login_are_only_used_when_asked_for() -> Result<()> {
        let settings = NetworkSettings::default();
        let plain = ConnectionProfile::default();
        assert!(matches!(
            options(&plain, &settings)?.transport(),
            Transport::Tcp
        ));
        assert!(options(&plain, &settings)?.credentials().is_none());
        let secure = ConnectionProfile {
            use_tls: true,
            username: "arno".into(),
            password: "secret".into(),
            ..plain
        };
        assert!(matches!(
            options(&secure, &settings)?.transport(),
            Transport::Tls(_)
        ));
        assert!(options(&secure, &settings)?.credentials().is_some());
        Ok(())
    }
}
