//! The message that is being published, as both the app and the networking thread see it.

use std::{
    sync::{Mutex, MutexGuard, OnceLock},
    time::Instant,
};

use rumqttc::{AsyncClient, Event, Incoming, Outgoing};
use tokio::sync::Notify;

use crate::model::PublishStatus;

/// The message being published, or the last one. Only one is in progress at a time, so a
/// reply from the broker always belongs to it.
#[derive(Default)]
pub struct Publishing {
    pub status: PublishStatus,
    pub qos: u8,
    pub started: Option<Instant>,
    /// Known once the message was written to the connection; 0 for `QoS` 0.
    pub packet_id: Option<u16>,
    /// The message timed out, so the networking thread must start a fresh connection.
    /// Otherwise the MQTT library keeps waiting for it: a late reply could be taken for the
    /// next message, and reusing its packet id would block all publishing.
    pub reset_needed: bool,
}

impl Publishing {
    pub fn sending(&self) -> bool {
        self.status == PublishStatus::Sending
    }

    fn written(&mut self, packet_id: u16) {
        if self.sending() && self.packet_id.is_none() {
            self.packet_id = Some(packet_id);
            if self.qos == 0 {
                self.status = PublishStatus::Sent;
            }
        }
    }

    /// Handles the last reply of a `QoS` level: `PubAck` for 1, `PubComp` for 2.
    fn confirmed(&mut self, qos: u8, packet_id: u16) {
        if self.sending() && self.qos == qos && self.packet_id == Some(packet_id) {
            self.status = PublishStatus::Confirmed;
        }
    }

    pub fn fail(&mut self, reason: &str) {
        if self.sending() {
            self.status = PublishStatus::Failed(reason.into());
        }
    }
}

/// State shared between the UI and the networking thread.
#[derive(Default)]
pub struct Outbox {
    /// Set by the networking thread once it is ready.
    pub client: OnceLock<AsyncClient>,
    pub publishing: Mutex<Publishing>,
    /// Wakes the networking thread when `reset_needed` is set.
    pub timed_out: Notify,
    /// How often the connection broke, counted before the app is told. Lets a test act in
    /// between.
    #[cfg(test)]
    pub breaks: std::sync::atomic::AtomicUsize,
}

impl Outbox {
    pub fn publishing(&self) -> MutexGuard<'_, Publishing> {
        self.publishing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Follows the message through what happens on the connection.
    pub fn observe(&self, event: &Event) {
        match event {
            Event::Outgoing(Outgoing::Publish(packet_id)) => self.publishing().written(*packet_id),
            Event::Incoming(Incoming::PubAck(ack)) => self.publishing().confirmed(1, ack.pkid),
            Event::Incoming(Incoming::PubComp(done)) => self.publishing().confirmed(2, done.pkid),
            _ => {}
        }
    }

    /// Waits until the connection has to be replaced. Ignores a wake-up that is left over from
    /// a connection that was already lost.
    pub async fn reset_needed(&self) {
        loop {
            self.timed_out.notified().await;
            if self.publishing().reset_needed {
                return;
            }
        }
    }
}
