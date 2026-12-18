use std::time::Duration;

use gpui::Context;

use super::MqttOxide;

impl MqttOxide {
    pub(super) fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        if self.connection.is_active() {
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
        if self.connection.start(&profile) {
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
        cx.notify();
    }

    pub(super) fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.mqtt_task = None;
        self.connection.stop();
        cx.notify();
    }

    pub(super) fn reset_connection(&mut self, cx: &mut Context<Self>) {
        self.mqtt_task = None;
        self.connection.reset();
        self.explorer.reset();
        self.inspector.clear();
        cx.notify();
    }

    fn poll_mqtt(&mut self, cx: &mut Context<Self>) -> bool {
        let outcome = self.connection.process_pending(&mut self.explorer);
        if outcome.changed {
            self.sync_inspector();
            cx.notify();
        }
        outcome.keep_polling
    }
}
