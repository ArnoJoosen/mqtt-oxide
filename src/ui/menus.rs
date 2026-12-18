//! Dropdown menus: the settings menu (connections and theme) and the connection picker.

use gpui::{Context, Div, ElementId, Stateful, div, prelude::*};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, input::Input};

use super::{MqttOxide, SettingsSection, avatar, scale::rem};
use crate::model::Appearance;

/// Distance from the top of a toolbar button to its dropdown.
pub(super) const MENU_TOP: f32 = 30.0;

/// Shared look of the small dropdown panels.
fn menu_panel(id: &'static str, width: f32, cx: &Context<MqttOxide>) -> Stateful<Div> {
    div()
        .id(id)
        .w(rem(width))
        .max_h(rem(360.0))
        .overflow_y_scroll()
        .occlude()
        .flex()
        .flex_col()
        .p_1()
        .gap_0p5()
        .text_xs()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
}

fn menu_row(
    id: impl Into<ElementId>,
    label: String,
    selected: bool,
    cx: &Context<MqttOxide>,
) -> Stateful<Div> {
    div()
        .id(id)
        .px_2()
        .py_0p5()
        .rounded_md()
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_1()
        .when(selected, |row| row.bg(cx.theme().accent))
        .hover(|style| style.bg(cx.theme().accent))
        .child(
            div()
                .w(rem(12.0))
                .flex_shrink_0()
                .children(selected.then(|| Icon::new(gpui_kit_assets::IconName::Check).xsmall())),
        )
        .child(label)
}

/// A plain action row: label aligned with the other entries, no tick column.
fn action_row(id: &'static str, label: &'static str, cx: &Context<MqttOxide>) -> Stateful<Div> {
    div()
        .id(id)
        .px_2()
        .py_0p5()
        .rounded_md()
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
        .px_2()
        .py_0p5()
        .rounded_md()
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
        .text_size(rem(10.0))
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
        .top(rem(MENU_TOP))
        .left_0()
        .flex()
        .items_start()
        .gap_1()
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.settings_menu_open = false;
            this.settings_section = None;
            cx.notify();
        }))
        .child(
            menu_panel("settings-menu", 130.0, cx)
                .child(menu_heading("Settings", cx))
                .child(
                    div()
                        .id("settings-connections")
                        .px_2()
                        .py_0p5()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|style| style.bg(cx.theme().accent))
                        .child("Connections")
                        .on_click(cx.listener(|this, _, window, cx| this.open_manager(window, cx))),
                )
                .child(entry("settings-theme", "Theme", SettingsSection::Theme, cx)),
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
    menu_panel("theme-panel", 150.0, cx)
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

/// Most connections the quick picker lists: the latest ones used, or search matches.
const QUICK_LIST: usize = 4;

/// Quick picker from the "+" button: the last few connections used and a search box that
/// reaches all of them. Editing and deleting happen in the full connection manager.
pub(super) fn quick_open_panel(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    let mut profiles = view.visible_profiles(cx, true);
    let total = view.profiles.profiles.len();
    let searching = !view.profile_filter.read(cx).value().trim().is_empty();
    let hidden = profiles.len().saturating_sub(QUICK_LIST);
    profiles.truncate(QUICK_LIST);
    let heading = if searching { "Matches" } else { "Recent" };
    menu_panel("quick-open", 220.0, cx)
        .child(
            div()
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
                .child("No matching connections.")
        }))
        .children(profiles.into_iter().map(|profile| {
            let id = profile.id;
            let open = view
                .tabs
                .iter()
                .any(|tab| tab.workspace.profile_id == Some(id));
            div()
                .id(format!("quick-{id}"))
                .px_2()
                .py_0p5()
                .rounded_md()
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().accent))
                .when(open, |row| row.bg(cx.theme().accent))
                .flex()
                .items_center()
                .gap_2()
                .child(avatar::avatar(id, 22.0, cx))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(profile.name.clone())
                        .child(
                            div()
                                .text_size(rem(10.0))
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
                .text_size(rem(10.0))
                .text_color(cx.theme().muted_foreground)
                .child(format!("{hidden} more – search to find them"))
        }))
        .child(
            div()
                .mt_1()
                .pt_1()
                .border_t_1()
                .border_color(cx.theme().border)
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
