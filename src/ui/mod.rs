mod activity;
mod avatar;
mod connection;
mod connection_manager;
mod header;
mod json_view;
mod menus;
mod message_panel;
mod profile_editor;
mod scale;
mod splitter;
mod tabs;
mod theme;
mod timeline;
mod topic_tree;
mod value_plot;
mod value_style;
mod welcome;

use crate::state::Workspace;
use gpui::{Context, DragMoveEvent, Entity, Subscription, Window, div, prelude::*, px, rgba};
use gpui_component::{
    ActiveTheme,
    input::{InputEvent, InputState},
};
use uuid::Uuid;

use crate::{
    model::{Appearance, ProfileCollection, Settings},
    storage,
};
use profile_editor::{ProfileEditor, ProfileEvent};

pub fn init(settings: &Settings, cx: &mut gpui::App) {
    theme::init(settings, cx.window_appearance(), cx);
}

/// Which entry of the settings menu has its panel open beside it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Theme,
}

/// An open connection tab: its state plus the task that polls its session.
struct Tab {
    workspace: Workspace,
    poll_task: Option<gpui::Task<()>>,
}

pub struct MqttOxide {
    topic_tree_ratio: f32,
    /// Share of the window taken by the activity panel when it is open.
    activity_ratio: f32,
    profiles: ProfileCollection,
    /// The pop-up for managing all saved connections.
    manager_open: bool,
    /// The quick picker opened from the tab bar's "+" button.
    quick_open: bool,
    /// Connection waiting for the user to confirm its deletion.
    pending_delete: Option<Uuid>,
    /// Search box in the connection lists; only shown when there are many connections.
    profile_filter: Entity<InputState>,
    _filter_subscription: Subscription,
    settings: Settings,
    settings_menu_open: bool,
    settings_section: Option<SettingsSection>,
    _appearance_subscription: Subscription,
    /// Redraws once a second so relative times ("4s ago") keep moving between messages.
    _clock_task: gpui::Task<()>,
    editor: Option<Entity<ProfileEditor>>,
    editor_subscription: Option<Subscription>,
    profile_error: Option<String>,
    tabs: Vec<Tab>,
    active_tab: usize,
    next_tab_id: u64,
    /// Stand-in shown when no tab is open, so rendering never needs an `Option`.
    idle: Workspace,
}

impl MqttOxide {
    pub fn new(
        profiles: ProfileCollection,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Use the window's appearance: it is more reliable than the app-level value on Linux.
        theme::apply(&settings, window.appearance(), cx);
        // Follow operating-system light/dark changes while the preference is "System".
        let appearance_subscription = cx.observe_window_appearance(window, |this, window, cx| {
            if this.settings.appearance == Appearance::System {
                theme::apply(&this.settings, window.appearance(), cx);
            }
        });
        let profile_filter =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search connections"));
        let filter_subscription = cx.subscribe(&profile_filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let clock_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                let alive = this.update(cx, |this, cx| {
                    // Expire old arrival times even on topics that have gone quiet.
                    let now = crate::topics::now_ms();
                    for tab in &mut this.tabs {
                        tab.workspace.tick(now);
                        let clock = tab.workspace.history_time();
                        tab.workspace.explorer.topics.prune_arrivals(clock);
                    }
                    if this.shows_relative_times() {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        Self {
            topic_tree_ratio: 0.28,
            activity_ratio: 0.25,
            profiles,
            manager_open: false,
            quick_open: false,
            pending_delete: None,
            profile_filter,
            _filter_subscription: filter_subscription,
            settings,
            settings_menu_open: false,
            settings_section: None,
            _appearance_subscription: appearance_subscription,
            _clock_task: clock_task,
            editor: None,
            editor_subscription: None,
            profile_error: None,
            tabs: Vec::new(),
            active_tab: 0,
            next_tab_id: 0,
            idle: Workspace::new(0, None),
        }
    }

    /// The workspace of the selected tab, or an empty one when no tab is open.
    fn active(&self) -> &Workspace {
        self.tabs
            .get(self.active_tab)
            .map_or(&self.idle, |tab| &tab.workspace)
    }

    fn active_mut(&mut self) -> &mut Workspace {
        match self.tabs.get_mut(self.active_tab) {
            Some(tab) => &mut tab.workspace,
            None => &mut self.idle,
        }
    }

    /// Whether the visible inspector has a timeline whose labels depend on the clock.
    fn shows_relative_times(&self) -> bool {
        if !self.settings.show_activity {
            return false;
        }
        let workspace = self.active();
        if !workspace.connection.is_active() {
            return false;
        }
        workspace
            .explorer
            .selected
            .and_then(|index| workspace.explorer.topics.nodes.get(index))
            .is_some_and(|node| !node.arrivals.is_empty())
    }

    fn profile(&self, id: Uuid) -> Option<&crate::model::ConnectionProfile> {
        self.profiles
            .profiles
            .iter()
            .find(|profile| profile.id == id)
    }

    /// Above this many connections the lists get a search box.
    const FILTER_THRESHOLD: usize = 4;

    fn filter_visible(&self) -> bool {
        self.profiles.profiles.len() > Self::FILTER_THRESHOLD
    }

    /// Saved connections matching the search box (all of them while it is hidden or empty).
    fn visible_profiles(
        &self,
        cx: &gpui::App,
        filtering: bool,
    ) -> Vec<&crate::model::ConnectionProfile> {
        let query = if filtering {
            self.profile_filter.read(cx).value().trim().to_lowercase()
        } else {
            String::new()
        };
        let mut matches: Vec<_> = self
            .profiles
            .profiles
            .iter()
            .filter(|profile| {
                query.is_empty()
                    || profile.name.to_lowercase().contains(&query)
                    || profile.host.to_lowercase().contains(&query)
            })
            .collect();
        // Recently opened connections first, then the rest alphabetically.
        matches.sort_by_cached_key(|profile| {
            (
                self.settings.recent_rank(profile.id).unwrap_or(usize::MAX),
                profile.name.to_lowercase(),
            )
        });
        matches
    }

    /// Remembers a connection as recently used.
    fn mark_recent(&mut self, id: Uuid) {
        self.settings.mark_recent(id);
        if let Err(error) = storage::save_settings(&self.settings) {
            self.profile_error = Some(format!("Could not save settings: {error:#}"));
        }
    }

    fn clear_filter(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.profile_filter
            .update(cx, |filter, cx| filter.set_value("", window, cx));
    }

    fn toggle_activity(&mut self, cx: &mut Context<Self>) {
        self.settings.show_activity = !self.settings.show_activity;
        if let Err(error) = storage::save_settings(&self.settings) {
            self.profile_error = Some(format!("Could not save settings: {error:#}"));
        }
        cx.notify();
    }

    /// Chooses how many minutes of arrival times to keep, and applies it to every tab.
    fn set_activity_window(&mut self, minutes: u32, cx: &mut Context<Self>) {
        self.settings.activity_window_minutes = Some(minutes);
        if let Err(error) = storage::save_settings(&self.settings) {
            self.profile_error = Some(format!("Could not save settings: {error:#}"));
        }
        let window = self.settings.activity_window_ms();
        for tab in &mut self.tabs {
            let now = tab.workspace.history_time();
            let topics = &mut tab.workspace.explorer.topics;
            topics.set_arrival_window(window);
            topics.prune_arrivals(now);
        }
        self.idle.explorer.topics.set_arrival_window(window);
        cx.notify();
    }

    /// Turns recording and graphing of numeric values on or off, for every tab.
    fn set_plot_values(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.plot_values = enabled;
        if let Err(error) = storage::save_settings(&self.settings) {
            self.profile_error = Some(format!("Could not save settings: {error:#}"));
        }
        for tab in &mut self.tabs {
            tab.workspace.explorer.topics.set_record_values(enabled);
        }
        self.idle.explorer.topics.set_record_values(enabled);
        cx.notify();
    }

    fn open_manager(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_filter(window, cx);
        self.quick_open = false;
        self.manager_open = true;
        self.pending_delete = None;
        self.settings_menu_open = false;
        self.settings_section = None;
        cx.notify();
    }

    fn toggle_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quick_open = !self.quick_open;
        if self.quick_open {
            self.clear_filter(window, cx);
            self.settings_menu_open = false;
            self.settings_section = None;
        }
        cx.notify();
    }

    fn close_manager(&mut self, cx: &mut Context<Self>) {
        self.manager_open = false;
        self.pending_delete = None;
        cx.notify();
    }

    /// Opens a profile in a new tab and connects, or switches to its tab if already open.
    fn open_tab(&mut self, profile_id: Uuid, cx: &mut Context<Self>) {
        self.manager_open = false;
        self.quick_open = false;
        self.settings_menu_open = false;
        self.settings_section = None;
        if self.profile(profile_id).is_some() {
            self.mark_recent(profile_id);
        }
        if let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.workspace.profile_id == Some(profile_id))
        {
            self.active_tab = index;
        } else if self.profile(profile_id).is_some() {
            self.next_tab_id += 1;
            let id = self.next_tab_id;
            let mut workspace = Workspace::new(id, Some(profile_id));
            workspace
                .explorer
                .topics
                .set_arrival_window(self.settings.activity_window_ms());
            workspace
                .explorer
                .topics
                .set_record_values(self.settings.plot_values);
            self.tabs.push(Tab {
                workspace,
                poll_task: None,
            });
            self.active_tab = self.tabs.len() - 1;
            self.connect_tab(id, cx);
        }
        cx.notify();
    }

    fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if index < self.active_tab {
            self.active_tab -= 1;
        }
        self.active_tab = self.active_tab.min(self.tabs.len().saturating_sub(1));
        cx.notify();
    }

    fn close_tabs_for(&mut self, profile_id: Uuid) {
        self.tabs
            .retain(|tab| tab.workspace.profile_id != Some(profile_id));
        self.active_tab = self.active_tab.min(self.tabs.len().saturating_sub(1));
    }

    /// Disconnects and clears the tabs of a profile whose settings changed.
    fn reset_tabs_for(&mut self, profile_id: Uuid) {
        for tab in &mut self.tabs {
            if tab.workspace.profile_id == Some(profile_id) {
                tab.poll_task = None;
                tab.workspace.reset();
            }
        }
    }

    fn set_appearance(&mut self, appearance: Appearance, window: &Window, cx: &mut Context<Self>) {
        self.settings.appearance = appearance;
        self.apply_settings(window, cx);
    }

    /// Chooses a named theme for the mode it was made for.
    fn set_theme(&mut self, name: String, dark: bool, window: &Window, cx: &mut Context<Self>) {
        if dark {
            self.settings.dark_theme = Some(name);
        } else {
            self.settings.light_theme = Some(name);
        }
        self.apply_settings(window, cx);
    }

    fn apply_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        theme::apply(&self.settings, window.appearance(), cx);
        if let Err(error) = storage::save_settings(&self.settings) {
            self.profile_error = Some(format!("Could not save settings: {error:#}"));
        }
        cx.notify();
    }

    fn delete_profile(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let mut candidate = self.profiles.clone();
        if !candidate.remove_profile(id) {
            return;
        }
        match storage::save_profiles(&candidate) {
            Ok(()) => {
                self.close_tabs_for(id);
                self.profiles = candidate;
                self.profile_error = None;
            }
            Err(error) => {
                self.profile_error = Some(format!("Could not delete profile: {error:#}"));
            }
        }
        cx.notify();
    }

    fn open_editor(&mut self, id: Option<Uuid>, window: &mut Window, cx: &mut Context<Self>) {
        let profile = id.and_then(|id| {
            self.profiles
                .profiles
                .iter()
                .find(|profile| profile.id == id)
                .cloned()
        });
        let editor = cx.new(|cx| ProfileEditor::new(profile, window, cx));
        self.editor_subscription = Some(cx.subscribe(&editor, |this, editor, event, cx| {
            match event {
                ProfileEvent::Cancel => {
                    this.editor = None;
                    this.editor_subscription = None;
                }
                ProfileEvent::Save(profile) => {
                    let mut candidate = this.profiles.clone();
                    let is_new = if let Some(existing) = candidate
                        .profiles
                        .iter_mut()
                        .find(|existing| existing.id == profile.id)
                    {
                        *existing = profile.clone();
                        false
                    } else {
                        candidate.profiles.push(profile.clone());
                        true
                    };
                    match storage::save_profiles(&candidate) {
                        Ok(()) => {
                            this.profiles = candidate;
                            this.profile_error = None;
                            this.editor = None;
                            this.editor_subscription = None;
                            if is_new {
                                // A new connection opens straight away in its own tab.
                                this.open_tab(profile.id, cx);
                            } else {
                                this.reset_tabs_for(profile.id);
                            }
                        }
                        Err(error) => editor.update(cx, |editor, cx| {
                            editor.set_error(format!("Could not save profile: {error:#}"), cx);
                        }),
                    }
                }
            }
            cx.notify();
        }));
        let focus = editor.read(cx).initial_focus(cx);
        window.focus(&focus, cx);
        self.editor = Some(editor);
        self.quick_open = false;
        self.settings_menu_open = false;
        self.settings_section = None;
        cx.notify();
    }
}

impl Render for MqttOxide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let splitter_width = scale::rem(splitter::WIDTH).to_pixels(window.rem_size());
        let available_width = (window.viewport_size().width - splitter_width).max(px(0.0));
        // Leave the inspector at least 30% of the width. This only affects drawing, so the
        // sizes the user chose come back when the activity panel is hidden again.
        let (mut tree_ratio, mut activity_ratio) = (self.topic_tree_ratio, self.activity_ratio);
        if self.settings.show_activity && tree_ratio + activity_ratio > 0.7 {
            activity_ratio = (0.7 - tree_ratio).max(0.15);
            tree_ratio = tree_ratio.min(0.7 - activity_ratio);
        }
        let tree_width = available_width * tree_ratio;
        let activity_width = available_width * activity_ratio;

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(header::render(self, cx))
            .children(self.profile_error.as_ref().map(|message| {
                div()
                    .p_3()
                    .text_sm()
                    .bg(cx.theme().danger.opacity(0.15))
                    .text_color(cx.theme().danger)
                    .child(message.clone())
            }))
            .children(self.active().connection.state().detail().map(|message| {
                div()
                    .p_3()
                    .text_sm()
                    .bg(cx.theme().warning.opacity(0.15))
                    .text_color(cx.theme().warning)
                    .child(message.to_owned())
            }))
            .when(self.tabs.is_empty(), |root| {
                root.child(welcome::render(self, cx))
            })
            .when(!self.tabs.is_empty(), |root| {
                root.child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .on_drag_move(cx.listener(
                            |this, event: &DragMoveEvent<splitter::ResizeTopicTree>, window, cx| {
                                let splitter_width =
                                    scale::rem(splitter::WIDTH).to_pixels(window.rem_size());
                                let available = f32::from(event.bounds.size.width - splitter_width);
                                if available <= 0.0 {
                                    return;
                                }
                                let position =
                                    f32::from(event.event.position.x - event.bounds.origin.x);
                                // Leave room for the inspector when the activity panel is open.
                                let max = if this.settings.show_activity {
                                    (0.7 - this.activity_ratio).max(0.3)
                                } else {
                                    0.8
                                };
                                this.topic_tree_ratio = (position / available).clamp(0.2, max);
                                cx.notify();
                            },
                        ))
                        .on_drag_move(cx.listener(
                            |this, event: &DragMoveEvent<splitter::ResizeActivity>, window, cx| {
                                let splitter_width =
                                    scale::rem(splitter::WIDTH).to_pixels(window.rem_size());
                                let available = f32::from(event.bounds.size.width - splitter_width);
                                if available <= 0.0 {
                                    return;
                                }
                                // The panel grows as the handle moves left from the right edge.
                                let width =
                                    f32::from(event.bounds.right() - event.event.position.x);
                                let max = (0.7 - this.topic_tree_ratio).clamp(0.15, 0.5);
                                this.activity_ratio = (width / available).clamp(0.15, max);
                                cx.notify();
                            },
                        ))
                        .child(topic_tree::render(tree_width, self, cx))
                        .child(splitter::render(cx))
                        .child(message_panel::render(self, cx))
                        .children(
                            self.settings
                                .show_activity
                                .then(|| splitter::render_activity(cx)),
                        )
                        .children(
                            self.settings
                                .show_activity
                                .then(|| activity::render(self, activity_width, cx)),
                        ),
                )
            })
            .children(
                self.manager_open
                    .then(|| gpui::deferred(connection_manager::render(self, cx)).with_priority(1)),
            )
            .children(self.editor.as_ref().map(|editor| {
                gpui::deferred(
                    div()
                        .id("profile-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .flex()
                        .items_center()
                        .justify_center()
                        .p_4()
                        .bg(rgba(0x000000a0))
                        .child(editor.clone()),
                )
                .with_priority(2)
            }))
    }
}
