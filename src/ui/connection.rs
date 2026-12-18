use std::time::Duration;

use gpui::Context;

use super::MqttOxide;

impl MqttOxide {
    /// Connects or disconnects the selected tab.
    pub(super) fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let id = tab.workspace.id;
        if tab.workspace.connection.is_active() {
            self.disconnect_tab(id, cx);
        } else {
            self.connect_tab(id, cx);
        }
    }

    pub(super) fn connect_tab(&mut self, tab_id: u64, cx: &mut Context<Self>) {
        let Some(index) = self.tab_index(tab_id) else {
            return;
        };
        let Some(profile) = self.tabs[index]
            .workspace
            .profile_id
            .and_then(|id| self.profile(id))
            .cloned()
        else {
            return;
        };
        let tab = &mut self.tabs[index];
        tab.poll_task = None;
        if tab.workspace.connect(&profile) {
            tab.poll_task = Some(cx.spawn(async move |entity, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(33))
                        .await;
                    match entity.update(cx, |this, cx| this.poll_tab(tab_id, cx)) {
                        Ok(true) => {}
                        _ => break,
                    }
                }
            }));
        }
        cx.notify();
    }

    fn disconnect_tab(&mut self, tab_id: u64, cx: &mut Context<Self>) {
        if let Some(index) = self.tab_index(tab_id) {
            self.tabs[index].poll_task = None;
            self.tabs[index].workspace.disconnect();
        }
        cx.notify();
    }

    fn tab_index(&self, tab_id: u64) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.workspace.id == tab_id)
    }

    /// Drains one tab's queued messages. Returns whether polling should continue.
    fn poll_tab(&mut self, tab_id: u64, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.tab_index(tab_id) else {
            return false;
        };
        let outcome = self.tabs[index].workspace.poll();
        if outcome.changed {
            cx.notify();
        }
        outcome.keep_polling
    }
}
