use gpui::{Context, div, prelude::*, relative};
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    input::Input,
    scroll::ScrollableElement,
};

use super::{MqttOxide, avatar, scale::rem};

/// Shown when no connection tab is open: the saved connections and a button to add one.
pub(super) fn render(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    let profiles = view.visible_profiles(cx, view.filter_visible());
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .items_start()
        .justify_center()
        .pt(rem(64.0))
        .px_4()
        .child(
            div()
                .w(relative(0.9))
                .max_w(rem(360.0))
                .max_h_full()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_size(rem(18.0))
                        .text_center()
                        .child("Open a connection"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_center()
                        .text_color(cx.theme().muted_foreground)
                        .child(if view.profiles.profiles.is_empty() {
                            "You have no saved connections yet."
                        } else {
                            "Choose a saved connection, or create a new one."
                        }),
                )
                .children(
                    view.filter_visible()
                        .then(|| Input::new(&view.profile_filter).small().cleanable(true)),
                )
                .children((!view.profiles.profiles.is_empty()).then(|| {
                    // The border sits on a non-scrolling wrapper so it stays visible while the
                    // list scrolls underneath.
                    div()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .overflow_hidden()
                        .child(
                            div()
                                .id("welcome-profiles")
                                .max_h(rem(320.0))
                                .overflow_y_scrollbar()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .p_1()
                                .children(profiles.into_iter().map(|profile| {
                                    let id = profile.id;
                                    div()
                                        .id(format!("welcome-profile-{id}"))
                                        .px_2()
                                        .py_1()
                                        .rounded_md()
                                        .cursor_pointer()
                                        .hover(|style| style.bg(cx.theme().accent))
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .text_sm()
                                        .child(avatar::avatar(id, 28.0, cx))
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex()
                                                .flex_col()
                                                .child(profile.name.clone())
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(format!(
                                                            "{}:{}{}",
                                                            profile.host,
                                                            profile.port,
                                                            if profile.use_tls {
                                                                " · TLS"
                                                            } else {
                                                                ""
                                                            }
                                                        )),
                                                ),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_tab(id, cx);
                                        }))
                                })),
                        )
                }))
                .child(
                    div().flex().justify_center().child(
                        Button::new("welcome-new-connection")
                            .small()
                            .primary()
                            .icon(IconName::Plus)
                            .label("New connection")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_editor(None, window, cx);
                            })),
                    ),
                ),
        )
}
