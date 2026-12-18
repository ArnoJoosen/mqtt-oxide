use gpui::{Context, Hsla, div, prelude::*};

use super::{MqttOxide, menus, scale::rem, tabs};
use crate::model::ConnectionState;
use gpui_component::{
    ActiveTheme, Sizable,
    button::{Button, ButtonVariants},
};

/// The single top bar: menu button, connection tabs, then the selected tab's status and
/// connect button.
pub(super) fn render(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    div()
        .h(rem(40.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_4()
        .px_2()
        .bg(cx.theme().sidebar)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap_2()
                .child(menu_button(view, cx))
                .child(tabs::render(view, cx)),
        )
        .children((!view.tabs.is_empty()).then(|| status_and_connect(view, cx)))
}

fn menu_button(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    div()
        .relative()
        .flex_shrink_0()
        .child(
            Button::new("main-menu")
                .ghost()
                .small()
                .icon(gpui_kit_assets::IconName::Menu)
                .accessibility_label("Menu")
                .tooltip("Menu")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings_menu_open = !this.settings_menu_open;
                    this.settings_section = None;
                    cx.notify();
                })),
        )
        .children(
            view.settings_menu_open
                .then(|| gpui::deferred(menus::settings_menu(view, cx)).with_priority(1)),
        )
}

fn status_and_connect(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    let connection = &view.active().connection;
    let state = connection.state();
    let active = connection.is_active();
    let theme = cx.theme();
    let status_color: Hsla = match state {
        ConnectionState::Connected { .. } => theme.success,
        ConnectionState::Connecting | ConnectionState::Subscribing => theme.info,
        ConnectionState::Reconnecting(_) => theme.warning,
        ConnectionState::Failed(_) => theme.danger,
        ConnectionState::Disconnected => theme.muted_foreground,
    };
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().size(rem(8.0)).rounded_full().bg(status_color))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(state.label()),
                ),
        )
        .child(
            Button::new("toggle-connection")
                .small()
                .when(!active, |button| button.primary())
                .label(if active {
                    "Disconnect"
                } else if matches!(state, ConnectionState::Failed(_)) {
                    "Retry"
                } else {
                    "Connect"
                })
                .on_click(cx.listener(|this, _, _, cx| this.toggle_connection(cx))),
        )
}
