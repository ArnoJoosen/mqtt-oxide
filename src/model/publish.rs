use anyhow::{Result, ensure};

use crate::config::MAX_PACKET_BYTES;

/// Longest topic name MQTT can carry, in bytes.
const MAX_TOPIC_BYTES: usize = 65_535;
/// Most bytes MQTT adds around the topic and payload: packet type, length, topic length and
/// packet id.
const PACKET_OVERHEAD: usize = 1 + 4 + 2 + 2;

/// A message the user wants to send.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishRequest {
    pub topic: String,
    pub payload: Vec<u8>,
    /// 0, 1 or 2.
    pub qos: u8,
    pub retain: bool,
}

/// Control characters and Unicode noncharacters. MQTT lets a broker close the connection when
/// it sees one in a topic.
fn is_disallowed(character: char) -> bool {
    let code = u32::from(character);
    character.is_control() || (0xFDD0..=0xFDEF).contains(&code) || code & 0xFFFE == 0xFFFE
}

impl PublishRequest {
    /// Checks everything that would otherwise make the broker or the MQTT library drop the
    /// whole connection.
    pub fn validate(&self) -> Result<()> {
        ensure!(!self.topic.is_empty(), "Enter a topic.");
        ensure!(
            !self.topic.contains(['+', '#']),
            "A topic to publish to cannot contain + or #."
        );
        ensure!(
            !self.topic.contains(is_disallowed),
            "The topic contains a hidden character that brokers do not accept."
        );
        ensure!(
            self.topic.len() <= MAX_TOPIC_BYTES,
            "The topic is too long."
        );
        ensure!(self.qos <= 2, "QoS must be 0, 1 or 2.");
        ensure!(
            self.topic.len() + self.payload.len() + PACKET_OVERHEAD <= MAX_PACKET_BYTES,
            "The message is too large; the limit is {} KB.",
            MAX_PACKET_BYTES / 1024
        );
        Ok(())
    }
}

/// How the last publish of a connection is going.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PublishStatus {
    #[default]
    Idle,
    Sending,
    /// Written to the connection. `QoS` 0 has no confirmation.
    Sent,
    /// Acknowledged by the broker (`QoS` 1 and 2).
    Confirmed,
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(topic: &str, payload_len: usize) -> PublishRequest {
        PublishRequest {
            topic: topic.into(),
            payload: vec![b'x'; payload_len],
            ..Default::default()
        }
    }

    #[test]
    fn topics_are_checked() {
        for topic in [
            "a",
            "home/temp",
            "/",
            "a//b",
            "$SYS/x",
            "with space",
            "caf\u{e9}/\u{1f4a1}",
        ] {
            assert!(request(topic, 0).validate().is_ok(), "{topic}");
        }
        for topic in [
            "",
            "a/+/b",
            "a/#",
            "a\0b",
            "a\u{1b}b",
            "a\r",
            "a\u{85}",
            "a\u{ffff}",
        ] {
            assert!(request(topic, 0).validate().is_err(), "{topic:?}");
        }
        assert!(request(&"a".repeat(MAX_TOPIC_BYTES), 0).validate().is_ok());
        let too_long = "a".repeat(MAX_TOPIC_BYTES + 1);
        assert!(request(&too_long, 0).validate().is_err());
    }

    #[test]
    fn packets_over_the_limit_are_refused() {
        let largest = MAX_PACKET_BYTES - PACKET_OVERHEAD - 1;
        assert!(request("a", largest).validate().is_ok());
        assert!(request("a", largest + 1).validate().is_err());
    }
}
