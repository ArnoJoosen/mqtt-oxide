//! Changing the settings. Every change is saved right away.

use gpui::{Context, Window};
use uuid::Uuid;

use super::{MqttOxide, theme};
use crate::{model::Appearance, storage};

impl MqttOxide {
    /// Saves the settings. When that fails they still count until the app closes, and a banner
    /// tells the user. The next save writes all settings, so it also makes up for a failed one.
    fn save_settings(&mut self) {
        self.settings_error = storage::save_settings(&self.settings)
            .err()
            .map(|error| format!("Could not save settings: {error:#}"));
    }

    /// Remembers a connection as recently used.
    pub(super) fn mark_recent(&mut self, id: Uuid) {
        self.settings.mark_recent(id);
        self.save_settings();
    }

    pub(super) fn toggle_activity(&mut self, cx: &mut Context<Self>) {
        self.settings.show_activity = !self.settings.show_activity;
        self.save_settings();
        cx.notify();
    }

    pub(super) fn toggle_publish(&mut self, cx: &mut Context<Self>) {
        self.settings.show_publish = !self.settings.show_publish;
        self.save_settings();
        cx.notify();
    }

    /// Chooses how many minutes of arrival times to keep, and applies it to every tab.
    pub(super) fn set_activity_window(&mut self, minutes: u32, cx: &mut Context<Self>) {
        self.settings.activity_window_minutes = Some(minutes);
        self.save_settings();
        let window = self.settings.activity_window_ms();
        for tab in self.tabs.iter_mut() {
            let now = tab.workspace.history_time();
            let topics = &mut tab.workspace.explorer.topics;
            topics.set_arrival_window(window);
            topics.prune_arrivals(now);
        }
        cx.notify();
    }

    /// Turns recording and graphing of numeric values on or off, for every tab.
    pub(super) fn set_plot_values(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.plot_values = enabled;
        self.save_settings();
        for tab in self.tabs.iter_mut() {
            tab.workspace.explorer.topics.set_record_values(enabled);
        }
        cx.notify();
    }

    pub(super) fn set_appearance(
        &mut self,
        appearance: Appearance,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.appearance = appearance;
        self.apply_settings(window, cx);
    }

    /// Chooses a named theme for the mode it was made for.
    pub(super) fn set_theme(
        &mut self,
        name: String,
        dark: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if dark {
            self.settings.dark_theme = Some(name);
        } else {
            self.settings.light_theme = Some(name);
        }
        self.apply_settings(window, cx);
    }

    fn apply_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        theme::apply(&self.settings, window.appearance(), cx);
        self.save_settings();
        cx.notify();
    }
}
