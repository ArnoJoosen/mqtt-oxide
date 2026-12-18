use gpui::{Context, div, prelude::*, px, rgb};

use super::MqttOxide;
use crate::model::ConnectionState;
use gpui_component::{
    ActiveTheme, Disableable, IconName,
    button::{Button, ButtonVariants},
};

pub(super) fn render(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    let menu_open = view.menu_open;
    let active = view.connection.state().is_active();
    let status_color = match &view.connection.state() {
        ConnectionState::Connected { .. } => 0x4ade80,
        ConnectionState::Connecting | ConnectionState::Subscribing => 0x60a5fa,
        ConnectionState::Reconnecting(_) => 0xfbbf24,
        ConnectionState::Failed(_) => 0xf87171,
        ConnectionState::Disconnected => 0x71717a,
    };
    let selected = view
        .profiles
        .profiles
        .iter()
        .find(|profile| Some(profile.id) == view.profiles.selected_profile_id);
    let label = selected
        .map(|profile| profile.name.clone())
        .unwrap_or_else(|| "Select profile".into());

    div()
        .h(px(64.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px_4()
        .bg(cx.theme().sidebar)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(div().text_size(px(20.0)).child("MqttOxide"))
                .child(
                    div()
                        .relative()
                        .child(
                            Button::new("profile-selector")
                                .label(label)
                                .icon(IconName::ChevronDown)
                                .w(px(180.0))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.menu_open = !menu_open;
                                    cx.notify();
                                })),
                        )
                        .children(
                            view.menu_open
                                .then(|| gpui::deferred(profile_menu(view, cx)).with_priority(1)),
                        ),
                )
                .child(
                    Button::new("add-connection")
                        .icon(IconName::Plus)
                        .label("Add connection")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_editor(None, window, cx);
                        })),
                )
                .children(selected.map(|profile| {
                    let id = profile.id;
                    Button::new("edit-connection")
                        .ghost()
                        .label("Edit")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_editor(Some(id), window, cx);
                        }))
                })),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().size(px(8.0)).rounded_full().bg(rgb(status_color)))
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(view.connection.state().label()),
                        ),
                )
                .child(
                    Button::new("toggle-connection")
                        .when(!active, |button| button.primary())
                        .disabled(selected.is_none() && !active)
                        .label(if active {
                            "Disconnect"
                        } else if matches!(*view.connection.state(), ConnectionState::Failed(_)) {
                            "Retry"
                        } else {
                            "Connect"
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_connection(cx))),
                ),
        )
}

fn profile_menu(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    div()
        .id("profile-menu")
        .absolute()
        .top(px(42.0))
        .left_0()
        .w(px(320.0))
        .max_h(px(320.0))
        .overflow_y_scroll()
        .occlude()
        .flex()
        .flex_col()
        .p_2()
        .gap_1()
        .rounded_md()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.menu_open = false;
            cx.notify();
        }))
        .children(view.profiles.profiles.is_empty().then(|| {
            div()
                .p_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("No profiles yet. Add a connection to get started.")
        }))
        .children(view.profiles.profiles.iter().map(|profile| {
            let id = profile.id;
            let selected = Some(id) == view.profiles.selected_profile_id;
            div()
                .id(id.to_string())
                .p_2()
                .rounded_md()
                .when(selected, |row| row.bg(cx.theme().accent))
                .hover(|style| style.bg(cx.theme().accent))
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .id(format!("select-profile-{id}"))
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .cursor_pointer()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(profile.name.clone())
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "{}:{}{}",
                                    profile.host,
                                    profile.port,
                                    if profile.use_tls { " · TLS" } else { "" }
                                )),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_profile(id, cx);
                        })),
                )
                .child(
                    Button::new(format!("delete-profile-{id}"))
                        .ghost()
                        .icon(gpui_kit_assets::IconName::Trash)
                        .accessibility_label("Delete profile")
                        .tooltip("Delete profile")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.delete_profile(id, cx);
                        })),
                )
        }))
}
