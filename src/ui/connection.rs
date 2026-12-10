use std::time::{Duration, Instant};

use gpui::Context;

use super::MqttOxide;
use crate::{
    mqtt::{ConnectionState, Session},
    topics::TopicStore,
};

impl MqttOxide {
    pub(super) fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        if self.connection_state.is_active() {
            self.disconnect(cx);
            return;
        }
        let Some(profile) = self
            .profiles
            .profiles
            .iter()
            .find(|profile| Some(profile.id) == self.profiles.selected_profile_id)
            .cloned()
        else {
            return;
        };

        self.reset_connection(cx);
        match Session::start(&profile) {
            Ok(session) => {
                self.connection_state = ConnectionState::Connecting;
                self.session = Some(session);
                self.mqtt_task = Some(cx.spawn(async move |entity, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(33))
                            .await;
                        match entity.update(cx, |this, cx| this.poll_mqtt(cx)) {
                            Ok(true) => {}
                            _ => break,
                        }
                    }
                }));
            }
            Err(error) => self.connection_state = ConnectionState::Failed(error.to_string()),
        }
        cx.notify();
    }

    pub(super) fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.mqtt_task = None;
        self.session = None;
        self.connection_state = ConnectionState::Disconnected;
        cx.notify();
    }

    pub(super) fn reset_connection(&mut self, cx: &mut Context<Self>) {
        self.disconnect(cx);
        self.topics = TopicStore::default();
        self.selected_topic = None;
        self.json.clear();
        self.dropped_messages = 0;
    }

    fn poll_mqtt(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        let state = session.state();
        let dropped = session.dropped_messages();
        let mut changed = self.connection_state != state || self.dropped_messages != dropped;
        self.connection_state = state;
        self.dropped_messages = dropped;
        let previous_nodes = self.topics.nodes.len();

        // Bound both batch size and processing time on the foreground executor.
        let batch_started = Instant::now();
        for _ in 0..512 {
            let Ok(message) = session.receiver.try_recv() else {
                break;
            };
            self.topics.ingest(message);
            changed = true;
            if batch_started.elapsed() >= Duration::from_millis(8) {
                break;
            }
        }
        if self.topics.nodes.len() != previous_nodes {
            self.topics.rebuild_rows();
        }
        if self.selected_topic.is_none() {
            self.selected_topic = self
                .topics
                .nodes
                .iter()
                .position(|node| node.latest.is_some());
        }
        if changed {
            cx.notify();
        }
        // A terminal failure needs no idle polling once all queued messages are drained.
        self.connection_state.is_active() || !session.receiver.is_empty()
    }
}
