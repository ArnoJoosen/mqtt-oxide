use gpui::{Context, div, prelude::*};
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
};

use super::{MqttOxide, avatar, menus, scale::rem};
use crate::model::ConnectionState;

/// One tab per open connection, with a "+" button to open another. Meant to sit inside
/// the header bar.
pub(super) fn render(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    div()
        .min_w_0()
        .flex()
        .items_center()
        .gap_1()
        .children(view.tabs.iter().enumerate().map(|(index, tab)| {
            let selected = index == view.active_tab;
            let name = tab
                .workspace
                .profile_id
                .and_then(|id| view.profile(id))
                .map_or("Connection".to_owned(), |profile| profile.name.clone());
            let theme = cx.theme();
            let dot = match tab.workspace.connection.state() {
                ConnectionState::Connected { .. } => theme.success,
                ConnectionState::Connecting | ConnectionState::Subscribing => theme.info,
                ConnectionState::Reconnecting(_) => theme.warning,
                ConnectionState::Failed(_) => theme.danger,
                ConnectionState::Disconnected => theme.muted_foreground,
            };
            div()
                .id(("tab", tab.workspace.id))
                .h(rem(28.0))
                .max_w(rem(200.0))
                .pl_2()
                .pr_1()
                .rounded_md()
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
                        .map(|id| avatar::avatar(id, 16.0, cx)),
                )
                .child(div().min_w_0().overflow_hidden().child(name))
                .child(div().size(rem(8.0)).flex_shrink_0().rounded_full().bg(dot))
                .child(
                    Button::new(("close-tab", tab.workspace.id))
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
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_tab = index;
                    cx.notify();
                }))
        }))
        .child(
            div()
                .relative()
                .flex_shrink_0()
                .child(
                    Button::new("new-tab")
                        .ghost()
                        .small()
                        .icon(IconName::Plus)
                        .accessibility_label("Open connection")
                        .tooltip("Open connection")
                        .on_click(
                            cx.listener(|this, _, window, cx| this.toggle_quick_open(window, cx)),
                        ),
                )
                .children(view.quick_open.then(|| {
                    gpui::deferred(
                        div()
                            .absolute()
                            .top(rem(menus::MENU_TOP))
                            .left_0()
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                this.quick_open = false;
                                cx.notify();
                            }))
                            .child(menus::quick_open_panel(view, cx)),
                    )
                    .with_priority(1)
                })),
        )
}
