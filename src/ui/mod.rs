mod activity;
mod avatar;
mod bar_layout;
mod connection;
mod connection_manager;
mod header;
mod json_view;
mod menus;
mod message_panel;
mod profile_editor;
mod publish_panel;
mod scale;
mod splitter;
mod style;
mod tabs;
mod theme;
mod timeline;
mod topic_tree;
mod value_plot;
mod value_style;
mod welcome;

use crate::state::Workspace;
use gpui::{
    ClickEvent, Context, DragMoveEvent, Entity, Focusable, Subscription, Window, div, prelude::*,
    px, rgba,
};
use gpui_component::{
    ActiveTheme,
    input::{InputEvent, InputState},
};
use uuid::Uuid;

use crate::{
    config::{self, MAX_CONNECTIONS},
    model::{Appearance, ProfileCollection, Settings},
    storage,
};
use profile_editor::{ProfileEditor, ProfileEvent};

pub fn init(settings: &Settings, cx: &mut gpui::App) {
    theme::init(settings, cx.window_appearance(), cx);
}

/// The dropdown menus of the top bar. Only one can be open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    /// The main menu.
    Settings,
    /// The quick picker behind the "+" button.
    QuickOpen,
    /// The tabs that do not fit in the bar, behind the arrow button.
    MoreTabs,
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
    /// Created when the publish form is first shown in this tab.
    publish_form: Option<publish_panel::PublishForm>,
}

pub struct MqttOxide {
    topic_tree_ratio: f32,
    /// Share of the window taken by the activity panel when it is open.
    activity_ratio: f32,
    /// Share of the message inspector's height taken by the publish form when it is open.
    publish_ratio: f32,
    profiles: ProfileCollection,
    /// The pop-up for managing all saved connections.
    manager_open: bool,
    /// Whether a menu was open when the mouse went down on its button. That press already
    /// closes the menu as a click outside it, so the click must not open it again.
    menu_open_at_press: Option<bool>,
    open_menu: Option<Menu>,
    /// Connection waiting for the user to confirm its deletion.
    pending_delete: Option<Uuid>,
    /// Search box in the connection lists; only shown when there are many connections.
    profile_filter: Entity<InputState>,
    _filter_subscription: Subscription,
    settings: Settings,
    settings_section: Option<SettingsSection>,
    _appearance_subscription: Subscription,
    /// Redraws once a second so relative times ("4s ago") keep moving between messages.
    _clock_task: gpui::Task<()>,
    editor: Option<Entity<ProfileEditor>>,
    editor_subscription: Option<Subscription>,
    profile_error: Option<String>,
    /// Set when opening a connection was refused because too many are open.
    tab_limit_hit: bool,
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
                    .timer(config::HISTORY_REFRESH)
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
            topic_tree_ratio: style::TREE_DEFAULT_RATIO,
            activity_ratio: style::ACTIVITY_DEFAULT_RATIO,
            publish_ratio: style::PUBLISH_DEFAULT_RATIO,
            profiles,
            manager_open: false,
            menu_open_at_press: None,
            open_menu: None,
            pending_delete: None,
            profile_filter,
            _filter_subscription: filter_subscription,
            settings,
            settings_section: None,
            _appearance_subscription: appearance_subscription,
            _clock_task: clock_task,
            editor: None,
            editor_subscription: None,
            profile_error: None,
            tab_limit_hit: false,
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

    fn filter_visible(&self) -> bool {
        self.profiles.profiles.len() > config::SEARCH_BOX_ABOVE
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
        self.close_menus();
        self.manager_open = true;
        // Otherwise typing would still go to the publish form behind the pop-up.
        let search = self.profile_filter.focus_handle(cx);
        window.focus(&search, cx);
        self.pending_delete = None;
        cx.notify();
    }

    /// The new state of a menu after its button was clicked. See `menu_open_at_press`.
    fn toggled(&mut self, open: bool, event: &ClickEvent) -> bool {
        // A keyboard click has no press; anything stored is from a press that was abandoned.
        let at_press = self.menu_open_at_press.take();
        !at_press.filter(|_| !event.is_keyboard()).unwrap_or(open)
    }

    /// Opens or closes a menu when its button is clicked. Opening one closes the others.
    fn toggle_menu(
        &mut self,
        menu: Menu,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.toggled(self.open_menu == Some(menu), event);
        self.close_menus();
        if open {
            self.open_menu = Some(menu);
            if menu == Menu::QuickOpen {
                self.clear_filter(window, cx);
            }
        }
        cx.notify();
    }

    fn close_menus(&mut self) {
        self.open_menu = None;
        self.settings_section = None;
    }

    fn close_manager(&mut self, cx: &mut Context<Self>) {
        self.manager_open = false;
        self.pending_delete = None;
        cx.notify();
    }

    /// Opens a profile in a new tab and connects, or switches to its tab if already open.
    /// Refuses, with a notice, when `MAX_CONNECTIONS` tabs are open.
    fn open_tab(&mut self, profile_id: Uuid, cx: &mut Context<Self>) {
        self.manager_open = false;
        self.close_menus();
        self.tab_limit_hit = false;
        if self.profile(profile_id).is_none() {
            cx.notify();
            return;
        }
        if let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.workspace.profile_id == Some(profile_id))
        {
            self.active_tab = index;
        } else if self.tabs.len() >= MAX_CONNECTIONS {
            self.tab_limit_hit = true;
            cx.notify();
            return;
        } else {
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
                publish_form: None,
            });
            self.active_tab = self.tabs.len() - 1;
            self.connect_tab(id, cx);
        }
        self.mark_recent(profile_id);
        cx.notify();
    }

    /// Switches to a tab.
    fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.active_tab = index;
        self.tab_limit_hit = false;
        self.close_menus();
        cx.notify();
    }

    fn tab_name(&self, tab: &Tab) -> String {
        tab.workspace
            .profile_id
            .and_then(|id| self.profile(id))
            .map_or("Connection".to_owned(), |profile| profile.name.clone())
    }

    fn is_open(&self, profile_id: Uuid) -> bool {
        self.tabs
            .iter()
            .any(|tab| tab.workspace.profile_id == Some(profile_id))
    }

    fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        self.close_menus();
        self.tab_limit_hit = false;
        if index < self.active_tab {
            self.active_tab -= 1;
        }
        self.active_tab = self.active_tab.min(self.tabs.len().saturating_sub(1));
        cx.notify();
    }

    fn close_tabs_for(&mut self, profile_id: Uuid) {
        self.tab_limit_hit = false;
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
                // The profile may now point at another broker.
                tab.publish_form = None;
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
        self.close_menus();
        cx.notify();
    }
}

impl Render for MqttOxide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let names: Vec<_> = self.tabs.iter().map(|tab| self.tab_name(tab)).collect();
        let tab_split = bar_layout::split(&names, self.active_tab, window);
        if tab_split.hidden.is_empty() && self.open_menu == Some(Menu::MoreTabs) {
            // Its button is gone, so the list must not come back by itself later.
            self.close_menus();
        }
        if self.settings.show_publish {
            self.publish_form(window, cx);
        }
        let splitter_width = scale::rem(style::SPLITTER_WIDTH).to_pixels(window.rem_size());
        let available_width = (scale::content_width(window) - splitter_width).max(px(0.0));
        // Always leave some width for the inspector. This only affects drawing, so the
        // sizes the user chose come back when the activity panel is hidden again.
        let (mut tree_ratio, mut activity_ratio) = (self.topic_tree_ratio, self.activity_ratio);
        if self.settings.show_activity && tree_ratio + activity_ratio > style::SIDE_PANELS_MAX_RATIO
        {
            activity_ratio =
                (style::SIDE_PANELS_MAX_RATIO - tree_ratio).max(style::ACTIVITY_MIN_RATIO);
            tree_ratio = tree_ratio.min(style::SIDE_PANELS_MAX_RATIO - activity_ratio);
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
            .child(header::render(self, &tab_split, cx))
            .children(self.profile_error.as_ref().map(|message| {
                div()
                    .p_3()
                    .text_sm()
                    .bg(cx.theme().danger.opacity(style::BANNER_TINT))
                    .text_color(cx.theme().danger)
                    .child(message.clone())
            }))
            .children(self.tab_limit_hit.then(|| {
                div()
                    .p_3()
                    .text_sm()
                    .bg(cx.theme().warning.opacity(style::BANNER_TINT))
                    .text_color(cx.theme().warning)
                    .child(format!(
                        "{MAX_CONNECTIONS} connections are already open. Close a tab to open another."
                    ))
            }))
            .children(self.active().connection.state().detail().map(|message| {
                div()
                    .p_3()
                    .text_sm()
                    .bg(cx.theme().warning.opacity(style::BANNER_TINT))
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
                                    scale::rem(style::SPLITTER_WIDTH).to_pixels(window.rem_size());
                                let available = f32::from(event.bounds.size.width - splitter_width);
                                if available <= 0.0 {
                                    return;
                                }
                                let position =
                                    f32::from(event.event.position.x - event.bounds.origin.x);
                                // Leave room for the inspector when the activity panel is open.
                                let max = if this.settings.show_activity {
                                    (style::SIDE_PANELS_MAX_RATIO - this.activity_ratio)
                                        .max(style::TREE_MAX_RATIO_WITH_ACTIVITY)
                                } else {
                                    style::TREE_MAX_RATIO
                                };
                                this.topic_tree_ratio =
                                    (position / available).clamp(style::TREE_MIN_RATIO, max);
                                cx.notify();
                            },
                        ))
                        .on_drag_move(cx.listener(
                            |this, event: &DragMoveEvent<splitter::ResizeActivity>, window, cx| {
                                let splitter_width =
                                    scale::rem(style::SPLITTER_WIDTH).to_pixels(window.rem_size());
                                let available = f32::from(event.bounds.size.width - splitter_width);
                                if available <= 0.0 {
                                    return;
                                }
                                // The panel grows as the handle moves left from the right edge.
                                let width =
                                    f32::from(event.bounds.right() - event.event.position.x);
                                let max = (style::SIDE_PANELS_MAX_RATIO - this.topic_tree_ratio)
                                    .clamp(style::ACTIVITY_MIN_RATIO, style::ACTIVITY_MAX_RATIO);
                                this.activity_ratio =
                                    (width / available).clamp(style::ACTIVITY_MIN_RATIO, max);
                                cx.notify();
                            },
                        ))
                        .child(topic_tree::render(tree_width, self, cx))
                        .child(splitter::render(cx))
                        .child(inspector_column(self, cx))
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

/// The message inspector, with the publish form below it when that is open.
fn inspector_column(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement + use<> {
    let show_publish = view.settings.show_publish;
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .on_drag_move(cx.listener(
            |this, event: &DragMoveEvent<splitter::ResizePublish>, _, cx| {
                let bounds = event.bounds;
                if let Some(ratio) = publish_panel::dragged_ratio(
                    event.event.position.y,
                    bounds.top(),
                    bounds.bottom(),
                ) {
                    this.publish_ratio = ratio;
                    cx.notify();
                }
            },
        ))
        .child(message_panel::render(view, cx))
        .children(show_publish.then(|| splitter::render_publish(cx)))
        .children(
            show_publish
                .then(|| publish_panel::render(view, gpui::relative(view.publish_ratio), cx))
                .flatten(),
        )
}
