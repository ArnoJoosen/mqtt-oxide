use gpui::{Context, div, prelude::*, px, rgb};

use super::{OxideMqtt, icons};
use crate::mqtt::ConnectionState;

pub(super) fn render(view: &OxideMqtt, cx: &mut Context<OxideMqtt>) -> impl IntoElement {
    let menu_open = view.menu_open;
    let active = view.connection_state.is_active();
    let status_color = match &view.connection_state {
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
        .bg(rgb(0x202024))
        .border_b_1()
        .border_color(rgb(0x303036))
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(div().text_size(px(20.0)).child("OxideMQTT"))
                .child(
                    div()
                        .relative()
                        .child(
                            control()
                                .id("profile-selector")
                                .cursor_pointer()
                                .w(px(180.0))
                                .justify_between()
                                .child(div().min_w_0().overflow_hidden().child(label))
                                .child("▾")
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.menu_open = !menu_open;
                                        cx.notify();
                                    }),
                                ),
                        )
                        .children(
                            view.menu_open
                                .then(|| gpui::deferred(profile_menu(view, cx)).with_priority(1)),
                        ),
                )
                .child(
                    control()
                        .id("add-connection")
                        .cursor_pointer()
                        .child("+ Add connection")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_editor(None, window, cx);
                        })),
                )
                .children(selected.map(|profile| {
                    let id = profile.id;
                    control()
                        .id("edit-connection")
                        .cursor_pointer()
                        .child("Edit")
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
                                .text_color(rgb(0xa1a1aa))
                                .child(view.connection_state.label()),
                        ),
                )
                .child(
                    control()
                        .id("toggle-connection")
                        .text_color(rgb(if selected.is_some() || active {
                            0xfafafa
                        } else {
                            0x71717a
                        }))
                        .child(if active {
                            "Disconnect"
                        } else if matches!(view.connection_state, ConnectionState::Failed(_)) {
                            "Retry"
                        } else {
                            "Connect"
                        })
                        .when(selected.is_some() || active, |button| {
                            button
                                .cursor_pointer()
                                .hover(|style| style.bg(rgb(0x3f3f46)))
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_connection(cx)))
                        }),
                ),
        )
}

fn profile_menu(view: &OxideMqtt, cx: &mut Context<OxideMqtt>) -> impl IntoElement {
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
        .border_color(rgb(0x3f3f46))
        .bg(rgb(0x27272a))
        .shadow_lg()
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.menu_open = false;
            cx.notify();
        }))
        .children(view.profiles.profiles.is_empty().then(|| {
            div()
                .p_3()
                .text_sm()
                .text_color(rgb(0xa1a1aa))
                .child("No profiles yet. Add a connection to get started.")
        }))
        .children(view.profiles.profiles.iter().map(|profile| {
            let id = profile.id;
            let selected = Some(id) == view.profiles.selected_profile_id;
            div()
                .id(id.to_string())
                .p_2()
                .rounded_md()
                .bg(rgb(if selected { 0x3f3f46 } else { 0x27272a }))
                .hover(|style| style.bg(rgb(0x3f3f46)))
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
                        .child(div().text_xs().text_color(rgb(0xa1a1aa)).child(format!(
                            "{}:{}{}",
                            profile.host,
                            profile.port,
                            if profile.use_tls { " · TLS" } else { "" }
                        )))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_profile(id, cx);
                        })),
                )
                .child(
                    control()
                        .id(format!("delete-profile-{id}"))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .text_color(rgb(0xfca5a5))
                        .hover(|style| style.bg(rgb(0x7f1d1d)))
                        .aria_label("Delete profile")
                        .tooltip(|_, cx| cx.new(|_| icons::Tooltip("Delete profile")).into())
                        .child(icons::trash())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.delete_profile(id, cx);
                        })),
                )
        }))
}

pub(super) fn control() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(rgb(0x3f3f46))
        .bg(rgb(0x29292e))
        .text_sm()
}
