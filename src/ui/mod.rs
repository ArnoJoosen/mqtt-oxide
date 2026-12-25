mod activity;
mod avatar;
mod bar_layout;
mod connection;
mod connection_manager;
#[cfg(test)]
mod e2e;
mod header;
mod json_view;
mod licenses;
mod menus;
mod message_panel;
mod preferences;
mod profile_editor;
mod profiles;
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
mod window_buttons;

use self::style::StyleExt;
use gpui::{Context, DragMoveEvent, Entity, Subscription, Window, div, prelude::*, px, rgba};
use gpui_component::{
    ActiveTheme,
    input::{InputEvent, InputState},
};
use uuid::Uuid;

use crate::{
    config::{self, MAX_CONNECTIONS},
    model::{Appearance, ProfileCollection, Settings},
    state::{self, Tabs, Workspace},
    topics::TopicNode,
};
use profile_editor::ProfileEditor;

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

/// What the window keeps for each open connection tab.
#[derive(Default)]
struct TabView {
    /// Polls the session of this tab.
    poll_task: Option<gpui::Task<()>>,
    /// Created when the publish form is first shown in this tab.
    publish_form: Option<publish_panel::PublishForm>,
}

type Tab = state::Tab<TabView>;

pub struct MqttOxide {
    topic_tree_ratio: f32,
    /// Share of the window taken by the activity panel when it is open.
    activity_ratio: f32,
    /// Share of the message inspector's height taken by the publish form when it is open.
    publish_ratio: f32,
    profiles: ProfileCollection,
    /// The pop-up for managing all saved connections.
    /// The license texts, while their pop-up is open.
    licenses: Option<licenses::Licenses>,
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
    /// Time in the history that the window shows, see `history_moved`.
    drawn_ms: u64,
    /// Redraws once a second so relative times ("4s ago") keep moving between messages.
    _clock_task: gpui::Task<()>,
    editor: Option<Entity<ProfileEditor>>,
    editor_subscription: Option<Subscription>,
    /// Why the last change to the settings was not saved. Gone after a save that works.
    settings_error: Option<String>,
    /// The same for the saved connections. They are in another file, so one can fail alone.
    profile_error: Option<String>,
    tabs: Tabs<TabView>,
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
                    // Asked first: removing the last arrival must still be shown.
                    let redraw = this.shows_relative_times();
                    // Expire old arrival times even on topics that have gone quiet.
                    let now = crate::topics::now_ms();
                    for tab in this.tabs.iter_mut() {
                        tab.workspace.tick(now);
                        let clock = tab.workspace.history_time();
                        tab.workspace.explorer.topics.prune_arrivals(clock);
                    }
                    if redraw {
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
            licenses: None,
            manager_open: false,
            menu_open_at_press: None,
            open_menu: None,
            pending_delete: None,
            profile_filter,
            _filter_subscription: filter_subscription,
            settings,
            settings_section: None,
            _appearance_subscription: appearance_subscription,
            drawn_ms: 0,
            _clock_task: clock_task,
            editor: None,
            editor_subscription: None,
            settings_error: None,
            profile_error: None,
            tabs: Tabs::default(),
        }
    }

    /// The workspace of the selected tab, or an empty one when no tab is open.
    fn active(&self) -> &Workspace {
        self.tabs.active()
    }

    fn active_mut(&mut self) -> &mut Workspace {
        self.tabs.active_mut()
    }

    /// Whether the visible inspector has a timeline whose labels depend on the clock.
    fn shows_relative_times(&self) -> bool {
        self.moving_topic().is_some()
    }

    /// The topic in the activity panel, while its history still moves.
    fn moving_topic(&self) -> Option<&TopicNode> {
        let workspace = self.active();
        if !self.settings.show_activity || !workspace.connection.is_active() {
            return None;
        }
        let explorer = &workspace.explorer;
        let node = explorer.topics.nodes.get(explorer.selected?)?;
        (!node.arrivals.is_empty()).then_some(node)
    }

    /// Whether the arrivals or the value graph have moved about a pixel since they were drawn.
    fn history_moved(&self) -> bool {
        let Some(node) = self.moving_topic() else {
            return false;
        };
        let now = self.active().history_time();
        let window = self.settings.activity_window_ms();
        // The one that shows the shortest time moves the fastest.
        let oldest = node.arrivals.front().copied();
        let oldest = oldest.max(node.values.front().map(|&(at, _)| at));
        now.saturating_sub(self.drawn_ms)
            >= timeline::span(oldest, now, window) / config::HISTORY_STEPS
    }
}

impl Render for MqttOxide {
    #[expect(
        clippy::too_many_lines,
        reason = "older than this rule; split it when it changes"
    )]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn_ms = self.active().history_time();
        let names: Vec<_> = self.tabs.iter().map(|tab| self.tab_name(tab)).collect();
        let tab_split = bar_layout::split(&names, self.tabs.selected(), window, cx);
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
        // Everything that touches the edge of the window has to follow its corners.
        let corners = gpui_component::window_corner_radii(window, cx);

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .rounded_window(corners)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(header::render(self, &tab_split, window, cx))
            .children(
                [
                    ("settings-error", &self.settings_error),
                    ("profile-error", &self.profile_error),
                ]
                .into_iter()
                .filter_map(|(name, message)| {
                    let banner = div()
                        .debug_selector(|| name.into())
                        .p_3()
                        .text_sm()
                        .bg(cx.theme().danger.opacity(style::BANNER_TINT))
                        .text_color(cx.theme().danger);
                    Some(banner.child(message.clone()?))
                }),
            )
            .children(self.tabs.limit_hit().then(|| {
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
                        .child(topic_tree::render(tree_width, self, cx).rounded_bl(corners.bottom_left))
                        .child(splitter::render(cx))
                        .child(publish_panel::inspector_column(
                            self,
                            if self.settings.show_activity { px(0.0) } else { corners.bottom_right },
                            cx,
                        ))
                        .children(
                            self.settings
                                .show_activity
                                .then(|| splitter::render_activity(cx)),
                        )
                        .children(
                            self.settings
                                .show_activity
                                .then(|| activity::render(self, activity_width, cx).rounded_br(corners.bottom_right)),
                        ),
                )
            })
            .children(
                self.manager_open
                    .then(|| gpui::deferred(connection_manager::render(self, window, cx).rounded_window(corners)).with_priority(1)),
            )
            .children(self.licenses.as_ref().map(|licenses| {
                let pop_up = licenses::render(licenses, window, cx).rounded_window(corners);
                gpui::deferred(pop_up).with_priority(1)
            }))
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
                        .rounded_window(corners)
                        .bg(rgba(style::BACKDROP))
                        .children(header::popup_title_bar(window, cx))
                        .child(editor.clone()),
                )
                .with_priority(2)
            }))
    }
}
