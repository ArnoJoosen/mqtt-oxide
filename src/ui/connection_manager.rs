//! Pop-up for managing all saved connections: search, open, edit, delete and create.

use gpui::{Context, Window, div, prelude::*, relative};
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    input::Input,
    scroll::ScrollableElement,
};

use super::style::{self, StyleExt};
use super::{MqttOxide, avatar, header, scale::rem};

#[expect(
    clippy::too_many_lines,
    reason = "older than this rule; split it when it changes"
)]
pub(super) fn render(
    view: &MqttOxide,
    window: &Window,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement + Styled {
    let profiles = view.visible_profiles(cx, true);
    let total = view.profiles.profiles.len();
    let summary = if total == 0 {
        "No saved connections yet.".to_owned()
    } else if profiles.len() == total {
        format!("{total} saved")
    } else {
        format!("{} of {total} shown", profiles.len())
    };

    div()
        .id("connection-manager-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_start()
        .justify_center()
        .pt(rem(style::MANAGER_TOP_OFFSET))
        .px_4()
        .bg(gpui::rgba(style::BACKDROP))
        .children(header::popup_title_bar(window, cx))
        .child(
            div()
                .id("connection-manager")
                .w(relative(style::DIALOG_WIDTH_RATIO))
                .max_w(rem(style::MANAGER_MAX_WIDTH))
                .max_h(relative(style::DIALOG_MAX_HEIGHT_RATIO))
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded_surface()
                .outline(cx)
                .bg(cx.theme().popover)
                .floating_shadow()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_title().child("Connections"))
                        .child(
                            Button::new("close-connection-manager")
                                .debug_selector(|| "manager-close".into())
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .accessibility_label("Close")
                                .tooltip("Close")
                                .on_click(cx.listener(|this, _, _, cx| this.close_manager(cx))),
                        ),
                )
                .child(Input::new(&view.profile_filter).small().cleanable(true))
                .child(
                    div()
                        .id("connection-manager-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children((profiles.is_empty() && total > 0).then(|| {
                            div()
                                .p_2()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child("No matching connections.")
                        }))
                        .children(profiles.into_iter().map(|profile| {
                            let id = profile.id;
                            let open = view
                                .tabs
                                .iter()
                                .any(|tab| tab.workspace.profile_id == Some(id));
                            let confirming = view.pending_delete == Some(id);
                            div()
                                .id(format!("manage-{id}"))
                                .px_2()
                                .py_1()
                                .rounded_control()
                                .outline(cx)
                                .hover(|style| style.bg(cx.theme().accent))
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(avatar::avatar(id, style::AVATAR_LARGE, cx))
                                .child(
                                    div()
                                        .id(format!("manage-open-{id}"))
                                        .debug_selector(|| format!("manager-open:{}", profile.name))
                                        .flex_1()
                                        .min_w_0()
                                        .cursor_pointer()
                                        .flex()
                                        .flex_col()
                                        .text_sm()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(profile.name.clone())
                                                .children(open.then(|| {
                                                    div()
                                                        .text_caption()
                                                        .text_color(cx.theme().success)
                                                        .child("open")
                                                })),
                                        )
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
                                            this.open_tab(id, cx);
                                        })),
                                )
                                .children(confirming.then(|| {
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            Button::new(format!("confirm-delete-{id}"))
                                                .debug_selector(|| "delete-confirm".into())
                                                .xsmall()
                                                .danger()
                                                .label("Delete")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.pending_delete = None;
                                                    this.delete_profile(id, cx);
                                                })),
                                        )
                                        .child(
                                            Button::new(format!("cancel-delete-{id}"))
                                                .debug_selector(|| "delete-cancel".into())
                                                .xsmall()
                                                .ghost()
                                                .label("Cancel")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.pending_delete = None;
                                                    cx.notify();
                                                })),
                                        )
                                }))
                                .children((!confirming).then(|| {
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            Button::new(format!("manage-edit-{id}"))
                                                .debug_selector(|| {
                                                    format!("manager-edit:{}", profile.name)
                                                })
                                                .ghost()
                                                .xsmall()
                                                .icon(gpui_kit_assets::IconName::Settings2)
                                                .accessibility_label("Edit connection")
                                                .tooltip("Edit connection")
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.open_editor(Some(id), window, cx);
                                                    },
                                                )),
                                        )
                                        .child(
                                            Button::new(format!("manage-delete-{id}"))
                                                .debug_selector(|| {
                                                    format!("manager-delete:{}", profile.name)
                                                })
                                                .ghost()
                                                .xsmall()
                                                .icon(gpui_kit_assets::IconName::Trash)
                                                .accessibility_label("Delete connection")
                                                .tooltip("Delete connection")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.pending_delete = Some(id);
                                                    cx.notify();
                                                })),
                                        )
                                }))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(summary),
                        )
                        .child(
                            Button::new("manager-new-connection")
                                .debug_selector(|| "manager-new".into())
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
