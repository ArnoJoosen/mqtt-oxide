use gpui::{Context, div, prelude::*, relative, svg};
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    input::Input,
    scroll::ScrollableElement,
};

use super::style::{self, StyleExt};
use super::{MqttOxide, avatar, scale::rem};

/// The lines of the app icon, drawn in the text colour of the theme.
const LOGO: &[u8] = include_bytes!("logo.svg");

/// Shown when no connection tab is open: the saved connections and a button to add one.
#[expect(
    clippy::too_many_lines,
    reason = "older than this rule; split it when it changes"
)]
pub(super) fn render(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    let profiles = view.visible_profiles(cx, view.filter_visible());
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .items_start()
        .justify_center()
        .pt(rem(style::WELCOME_TOP_OFFSET))
        .px_4()
        .child(
            div()
                .w(relative(style::DIALOG_WIDTH_RATIO))
                .max_w(rem(style::WELCOME_MAX_WIDTH))
                .max_h_full()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div().flex().justify_center().child(
                        svg()
                            .data(LOGO)
                            .size(rem(style::WELCOME_LOGO))
                            .text_color(cx.theme().foreground),
                    ),
                )
                .child(div().text_title().text_center().child("Open a connection"))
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
                    div().rounded_control().outline(cx).overflow_hidden().child(
                        div()
                            .id("welcome-profiles")
                            .max_h(rem(style::WELCOME_LIST_MAX_HEIGHT))
                            .overflow_y_scrollbar()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_1()
                            .children(profiles.into_iter().map(|profile| {
                                let id = profile.id;
                                div()
                                    .id(format!("welcome-profile-{id}"))
                                    .debug_selector(|| format!("open:{}", profile.name))
                                    .px_2()
                                    .py_1()
                                    .rounded_control()
                                    .cursor_pointer()
                                    .hover(|style| style.bg(cx.theme().accent))
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_sm()
                                    .child(avatar::avatar(id, style::AVATAR_LARGE, cx))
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
                            .debug_selector(|| "new-connection".into())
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
