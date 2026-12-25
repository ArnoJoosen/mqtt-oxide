//! What the tabs do: open, close, connect and receive.

use gpui::Context;
use uuid::Uuid;

use super::{MqttOxide, Tab, TabView};
use crate::state::Opened;

impl MqttOxide {
    /// Opens a profile in a new tab and connects, or switches to its tab if already open.
    /// Refuses, with a notice, when `MAX_CONNECTIONS` tabs are open.
    pub(super) fn open_tab(&mut self, profile_id: Uuid, cx: &mut Context<Self>) {
        self.manager_open = false;
        self.close_menus();
        cx.notify();
        let window = self.settings.activity_window_ms();
        let plot_values = self.settings.plot_values;
        if self.profile(profile_id).is_none() {
            return;
        }
        match self.tabs.open(profile_id) {
            Opened::New(id) => {
                let topics = &mut self.active_mut().explorer.topics;
                topics.set_arrival_window(window);
                topics.set_record_values(plot_values);
                self.connect_tab(id, cx);
            }
            Opened::Existing => {}
            Opened::Refused => return,
        }
        self.mark_recent(profile_id);
    }

    /// Switches to a tab.
    pub(super) fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.tabs.select(index);
        self.close_menus();
        cx.notify();
    }

    pub(super) fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.tabs.close(index);
        self.close_menus();
        cx.notify();
    }

    /// Disconnects and clears the tabs of a profile whose settings changed.
    pub(super) fn reset_tabs_for(&mut self, profile_id: Uuid) {
        for tab in self.tabs.iter_mut() {
            if tab.workspace.profile_id == Some(profile_id) {
                // The form too: the profile may now point at another broker.
                tab.view = TabView::default();
                tab.workspace.reset();
            }
        }
    }

    pub(super) fn tab_name(&self, tab: &Tab) -> String {
        tab.workspace
            .profile_id
            .and_then(|id| self.profile(id))
            .map_or_else(|| "Connection".to_owned(), |profile| profile.name.clone())
    }

    /// Connects or disconnects the selected tab.
    pub(super) fn toggle_connection(&mut self, cx: &mut Context<Self>) {
        let workspace = self.active();
        let id = workspace.id;
        if workspace.connection.is_active() {
            self.disconnect_tab(id, cx);
        } else {
            self.connect_tab(id, cx);
        }
    }

    fn connect_tab(&mut self, tab_id: u64, cx: &mut Context<Self>) {
        let Some(profile) = self
            .tabs
            .by_id(tab_id)
            .and_then(|tab| tab.workspace.profile_id)
            .and_then(|id| self.profile(id))
            .cloned()
        else {
            return;
        };
        let Some(tab) = self.tabs.by_id(tab_id) else {
            return;
        };
        tab.view.poll_task = None;
        if tab.workspace.connect(&profile) {
            tab.view.poll_task = Some(cx.spawn(async move |entity, cx| {
                loop {
                    cx.background_executor()
                        .timer(crate::config::POLL_INTERVAL)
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
        if let Some(tab) = self.tabs.by_id(tab_id) {
            tab.view.poll_task = None;
            tab.workspace.disconnect();
        }
        cx.notify();
    }

    /// Drains one tab's queued messages. Returns whether polling should continue.
    fn poll_tab(&mut self, tab_id: u64, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.tabs.by_id(tab_id) else {
            return false;
        };
        let outcome = tab.workspace.poll();
        if outcome.changed || (self.active().id == tab_id && self.history_moved()) {
            cx.notify();
        }
        outcome.keep_polling
    }
}
