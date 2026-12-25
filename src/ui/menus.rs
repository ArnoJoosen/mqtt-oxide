//! Dropdown menus: the settings menu (connections and theme) and the connection picker.

use gpui::{ClickEvent, Context, Div, ElementId, Stateful, Window, div, prelude::*};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, input::Input};

use super::style::{self, StyleExt};
use super::{Menu, MqttOxide, SettingsSection, avatar, scale::rem, tabs};
use crate::{config::QUICK_LIST_LENGTH, model::Appearance};

impl MqttOxide {
    /// The new state of a menu after its button was clicked. See `menu_open_at_press`.
    pub(super) fn toggled(&mut self, open: bool, event: &ClickEvent) -> bool {
        // A keyboard click has no press; anything stored is from a press that was abandoned.
        let at_press = self.menu_open_at_press.take();
        !at_press.filter(|_| !event.is_keyboard()).unwrap_or(open)
    }

    /// Opens or closes a menu when its button is clicked. Opening one closes the others.
    pub(super) fn toggle_menu(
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

    pub(super) fn close_menus(&mut self) {
        self.open_menu = None;
        self.settings_section = None;
    }
}

/// Shared look of the small dropdown panels.
fn menu_panel(id: &'static str, width: f32, cx: &Context<MqttOxide>) -> Stateful<Div> {
    div()
        .id(id)
        .w(rem(width))
        .max_h(rem(style::MENU_MAX_HEIGHT))
        .overflow_y_scroll()
        .occlude()
        .flex()
        .flex_col()
        .p_1()
        .gap_0p5()
        .text_xs()
        .rounded_control()
        .outline(cx)
        .bg(cx.theme().popover)
        .floating_shadow()
}

fn menu_row(
    id: impl Into<ElementId>,
    label: String,
    selected: bool,
    cx: &Context<MqttOxide>,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| format!("menu:{label}"))
        .px_2()
        .py_0p5()
        .rounded_control()
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_1()
        .when(selected, |row| row.bg(cx.theme().accent))
        .hover(|style| style.bg(cx.theme().accent))
        .child(
            div()
                .w(rem(style::MENU_TICK_WIDTH))
                .flex_shrink_0()
                .children(selected.then(|| Icon::new(gpui_kit_assets::IconName::Check).xsmall())),
        )
        .child(label)
}

/// A plain action row: label aligned with the other entries, no tick column.
fn action_row(id: &'static str, label: &'static str, cx: &Context<MqttOxide>) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| format!("menu:{label}"))
        .px_2()
        .py_0p5()
        .rounded_control()
        .cursor_pointer()
        .hover(|style| style.bg(cx.theme().accent))
        .child(label)
}

/// A row that opens a panel beside the menu; highlighted while its panel is open.
fn section_row(
    id: &'static str,
    label: &'static str,
    open: bool,
    cx: &Context<MqttOxide>,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(|| format!("menu:{label}"))
        .px_2()
        .py_0p5()
        .rounded_control()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_between()
        .when(open, |row| row.bg(cx.theme().accent))
        .hover(|style| style.bg(cx.theme().accent))
        .child(label)
        .child(Icon::new(IconName::ChevronRight).xsmall())
}

fn menu_heading(text: &'static str, cx: &Context<MqttOxide>) -> impl IntoElement {
    div()
        .px_2()
        .pt_0p5()
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

/// The settings menu. Each entry opens its own panel beside the menu.
pub(super) fn settings_menu(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    let section = view.settings_section;
    let entry = |id: &'static str,
                 label: &'static str,
                 target: SettingsSection,
                 cx: &mut Context<MqttOxide>| {
        section_row(id, label, section == Some(target), cx).on_click(cx.listener(
            move |this, _, _, cx| {
                this.settings_section = if this.settings_section == Some(target) {
                    None
                } else {
                    Some(target)
                };
                cx.notify();
            },
        ))
    };
    div()
        .absolute()
        .top(rem(style::MENU_TOP))
        .left_0()
        .flex()
        .items_start()
        .gap_1()
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.close_menus();
            cx.notify();
        }))
        .child(
            menu_panel("settings-menu", style::SETTINGS_MENU_WIDTH, cx)
                .child(menu_heading("Settings", cx))
                .child(
                    div()
                        .id("settings-connections")
                        .debug_selector(|| "menu:Connections".into())
                        .px_2()
                        .py_0p5()
                        .rounded_control()
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().accent))
                        .child("Connections")
                        .on_click(cx.listener(|this, _, window, cx| this.open_manager(window, cx))),
                )
                .child(entry("settings-theme", "Theme", SettingsSection::Theme, cx))
                .child(
                    action_row("settings-licenses", "Licenses", cx).on_click(
                        cx.listener(|this, _, window, cx| this.open_licenses(window, cx)),
                    ),
                ),
        )
        .children(section.map(|section| match section {
            SettingsSection::Theme => theme_panel(view, cx).into_any_element(),
        }))
}

/// Appearance mode and theme list.
fn theme_panel(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    let dark = cx.theme().is_dark();
    let current = cx.theme().theme_name().to_string();
    let themes = super::theme::available(cx.theme().mode, cx);
    menu_panel("theme-panel", style::THEME_MENU_WIDTH, cx)
        .child(menu_heading("Appearance", cx))
        .children(
            [
                (Appearance::System, "Match system"),
                (Appearance::Light, "Light"),
                (Appearance::Dark, "Dark"),
            ]
            .map(|(appearance, label)| {
                menu_row(
                    format!("appearance-{label}"),
                    label.into(),
                    view.settings.appearance == appearance,
                    cx,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_appearance(appearance, window, cx);
                }))
            }),
        )
        .child(menu_heading(
            if dark { "Dark theme" } else { "Light theme" },
            cx,
        ))
        .children(themes.into_iter().map(|name| {
            let selected = name == current;
            let chosen = name.clone();
            menu_row(format!("theme-{name}"), name, selected, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.set_theme(chosen.clone(), dark, window, cx);
                },
            ))
        }))
}

/// The tabs that do not fit in the bar, with their state; picking one switches to it.
pub(super) fn tab_list_panel(
    view: &MqttOxide,
    hidden: &[usize],
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement + use<> {
    menu_panel("tab-list-menu", style::QUICK_MENU_WIDTH, cx)
        .child(menu_heading("More tabs", cx))
        .children(
            hidden
                .iter()
                .filter_map(|&index| Some((index, view.tabs.get(index)?)))
                .map(|(index, tab)| {
                    div()
                        .id(("tab-row", tab.workspace.id))
                        .debug_selector(move || format!("tab-row-{index}"))
                        .px_2()
                        .py_1()
                        .rounded_control()
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().accent))
                        .flex()
                        .items_center()
                        .gap_2()
                        .children(
                            tab.workspace
                                .profile_id
                                .map(|id| avatar::avatar(id, style::AVATAR_SMALL, cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(view.tab_name(tab)),
                        )
                        .child(
                            div()
                                .size(rem(style::STATUS_DOT))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(tabs::status_color(tab.workspace.connection.state(), cx)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.select_tab(index, cx)))
                }),
        )
}

/// Quick picker from the "+" button: the last few connections used that are not open yet, and
/// a search box that reaches all of them. Editing and deleting happen in the full connection manager.
pub(super) fn quick_open_panel(
    view: &MqttOxide,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement + use<> {
    let mut profiles = view.visible_profiles(cx, true);
    let total = view.profiles.profiles.len();
    let searching = !view.profile_filter.read(cx).value().trim().is_empty();
    if !searching {
        // Open connections are reached through their tabs.
        profiles.retain(|profile| !view.tabs.has(profile.id));
    }
    let hidden = profiles.len().saturating_sub(QUICK_LIST_LENGTH);
    profiles.truncate(QUICK_LIST_LENGTH);
    let heading = if searching { "Matches" } else { "Recent" };
    menu_panel("quick-open", style::QUICK_MENU_WIDTH, cx)
        .child(
            div()
                .debug_selector(|| "quick-search".into())
                .p_1()
                .child(Input::new(&view.profile_filter).small().cleanable(true)),
        )
        .children((!profiles.is_empty()).then(|| menu_heading(heading, cx)))
        .children((total == 0).then(|| {
            div()
                .px_2()
                .py_1()
                .text_color(cx.theme().muted_foreground)
                .child("No connections yet.")
        }))
        .children((total > 0 && profiles.is_empty()).then(|| {
            div()
                .px_2()
                .py_1()
                .text_color(cx.theme().muted_foreground)
                .child(if searching {
                    "No matching connections."
                } else {
                    "All connections are already open."
                })
        }))
        .children(profiles.into_iter().map(|profile| {
            let id = profile.id;
            let open = view.tabs.has(id);
            div()
                .id(format!("quick-{id}"))
                .debug_selector(|| format!("quick-open:{}", profile.name))
                .px_2()
                .py_0p5()
                .rounded_control()
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().accent))
                .when(open, |row| row.bg(cx.theme().accent))
                .flex()
                .items_center()
                .gap_2()
                .child(avatar::avatar(id, style::AVATAR_MEDIUM, cx))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(profile.name.clone())
                        .child(
                            div()
                                .text_caption()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "{}:{}{}",
                                    profile.host,
                                    profile.port,
                                    if profile.use_tls { " · TLS" } else { "" }
                                )),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.open_tab(id, cx)))
        }))
        .children((hidden > 0).then(|| {
            div()
                .px_2()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(format!("{hidden} more – search to find them"))
        }))
        .child(
            div()
                .mt_1()
                .pt_1()
                .divider_top(cx)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    action_row("quick-manage", "Manage connections", cx)
                        .on_click(cx.listener(|this, _, window, cx| this.open_manager(window, cx))),
                )
                .child(action_row("quick-new", "New connection", cx).on_click(
                    cx.listener(|this, _, window, cx| this.open_editor(None, window, cx)),
                )),
        )
}
