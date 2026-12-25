use gpui::{App, Context, Hsla, MouseButton, MouseDownEvent, Window, div, prelude::*};
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
};

use super::style::{self, StyleExt};
use super::{Menu, MqttOxide, avatar, bar_layout::TabSplit, header, menus, scale::rem};
use crate::model::ConnectionState;

/// One tab per open connection, with a "+" button to open another. Meant to sit inside
/// the header bar.
pub(super) fn render(
    view: &MqttOxide,
    split: &TabSplit,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement {
    let TabSplit { visible, hidden } = split;
    div()
        .min_w_0()
        .flex()
        .items_center()
        .gap_1()
        .child(tab_strip(view, visible, cx))
        .children((!hidden.is_empty()).then(|| tab_list_button(view, hidden, cx)))
        .child(new_tab_button(view, cx))
}

fn tab_strip(view: &MqttOxide, visible: &[usize], cx: &mut Context<MqttOxide>) -> impl IntoElement {
    div()
        .id("tab-strip")
        .debug_selector(|| "tab-strip".into())
        .min_w_0()
        .flex()
        .items_center()
        .gap_1()
        .overflow_hidden()
        .children(
            visible
                .iter()
                .filter_map(|&index| Some((index, view.tabs.get(index)?)))
                .map(|(index, tab)| {
                    let selected = index == view.tabs.selected();
                    let name = view.tab_name(tab);
                    let dot = status_color(tab.workspace.connection.state(), cx);
                    div()
                        .id(("tab", tab.workspace.id))
                        .debug_selector(move || format!("tab-{index}"))
                        .h(rem(style::CONTROL_HEIGHT))
                        .min_w_0()
                        .max_w(rem(style::TAB_MAX_WIDTH))
                        .pl_2()
                        .pr_1()
                        .rounded_control()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .when(selected, |tab| tab.bg(cx.theme().accent))
                        .when(!selected, |tab| {
                            tab.text_color(cx.theme().muted_foreground)
                                .hover(|style| style.bg(cx.theme().muted))
                        })
                        .children(
                            tab.workspace
                                .profile_id
                                .map(|id| avatar::avatar(id, style::AVATAR_SMALL, cx)),
                        )
                        .child(div().min_w_0().truncate().child(name))
                        .child(
                            div()
                                .size(rem(style::STATUS_DOT))
                                .flex_shrink_0()
                                .rounded_full()
                                .bg(dot),
                        )
                        .child(
                            Button::new(("close-tab", tab.workspace.id))
                                .debug_selector(|| format!("close-tab-{index}"))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .accessibility_label("Close tab")
                                .tooltip("Close tab")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(index, cx);
                                })),
                        )
                        // The bar can be the title bar: a press on a tab must not move the window, nor
                        // a double click maximize it.
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.select_tab(index, cx);
                        }))
                }),
        )
}

fn new_tab_button(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    header::control("new-tab-control")
        .debug_selector(|| "new-tab".into())
        .relative()
        .flex_shrink_0()
        .capture_any_mouse_down(cx.listener(|this, _, _, _| {
            this.menu_open_at_press = Some(this.open_menu == Some(Menu::QuickOpen));
        }))
        .child(
            Button::new("new-tab")
                .ghost()
                .small()
                .icon(IconName::Plus)
                .accessibility_label("Open connection")
                .tooltip("Open connection")
                .on_click(cx.listener(|this, event, window, cx| {
                    this.toggle_menu(Menu::QuickOpen, event, window, cx);
                })),
        )
        .children((view.open_menu == Some(Menu::QuickOpen)).then(|| {
            dropdown(
                menus::quick_open_panel(view, cx),
                cx.listener(|this, _, _, cx| {
                    this.close_menus();
                    cx.notify();
                }),
            )
        }))
}

/// Shows how many tabs do not fit in the bar, and lists them.
fn tab_list_button(
    view: &MqttOxide,
    hidden: &[usize],
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement {
    header::control("tab-list-control")
        .debug_selector(|| "tab-list".into())
        .relative()
        .flex_shrink_0()
        .capture_any_mouse_down(cx.listener(|this, _, _, _| {
            this.menu_open_at_press = Some(this.open_menu == Some(Menu::MoreTabs));
        }))
        .child(
            Button::new("tab-list")
                .ghost()
                .small()
                .icon(IconName::ChevronDown)
                .label(hidden.len().to_string())
                .accessibility_label("Show more tabs")
                .tooltip("Show more tabs")
                .on_click(cx.listener(|this, event, window, cx| {
                    this.toggle_menu(Menu::MoreTabs, event, window, cx);
                })),
        )
        .children((view.open_menu == Some(Menu::MoreTabs)).then(|| {
            dropdown(
                menus::tab_list_panel(view, hidden, cx),
                cx.listener(|this, _, _, cx| {
                    this.close_menus();
                    cx.notify();
                }),
            )
        }))
}

/// Places a menu under its button, moved left if it would run off the window.
fn dropdown(
    panel: impl IntoElement,
    on_click_outside: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    gpui::deferred(
        div().absolute().top(rem(style::MENU_TOP)).left_0().child(
            gpui::anchored()
                .snap_to_window()
                .child(div().on_mouse_down_out(on_click_outside).child(panel)),
        ),
    )
    .with_priority(1)
}

/// Colour of the dot that shows a connection's state.
pub(super) fn status_color(state: &ConnectionState, cx: &App) -> Hsla {
    let theme = cx.theme();
    match state {
        ConnectionState::Connected { .. } => theme.success,
        ConnectionState::Connecting | ConnectionState::Subscribing => theme.info,
        ConnectionState::Reconnecting(_) => theme.warning,
        ConnectionState::Failed(_) => theme.danger,
        ConnectionState::Disconnected => theme.muted_foreground,
    }
}
