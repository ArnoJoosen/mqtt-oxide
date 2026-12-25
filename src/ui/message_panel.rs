use gpui::{Context, div, prelude::*};

use super::style::{self, StyleExt};
use super::{MqttOxide, json_view, scale::rem, value_style::type_color};
use crate::payload::{self, is_scalar, scalar_value, text_preview};
use gpui_component::{
    ActiveTheme, Disableable, IconName, Selectable, Sizable,
    button::{Button, ButtonVariants},
    scroll::ScrollableElement,
};

#[expect(
    clippy::too_many_lines,
    reason = "older than this rule; split it when it changes"
)]
pub(super) fn render(
    view: &MqttOxide,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement + Styled + use<> {
    let selected = view
        .active()
        .explorer
        .selected
        .and_then(|index| view.active().explorer.topics.nodes.get(index));
    let message = selected.and_then(|node| node.latest.as_ref());
    let container = view
        .active()
        .inspector
        .json
        .kind()
        .is_some_and(super::super::json::JsonKind::is_container);
    let show_activity = view.settings.show_activity;
    let show_publish = view.settings.show_publish;
    let structured = container && !view.active().inspector.json.show_raw;
    let scalar_color = message
        .filter(|message| is_scalar(message, &view.active().inspector.json))
        .map(|_| {
            type_color(
                view.active()
                    .inspector
                    .json
                    .kind()
                    .unwrap_or(crate::json::JsonKind::String),
                cx.theme(),
            )
        });

    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(cx.theme().background)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_4()
                .divider_bottom(cx)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_title()
                                .child("Message inspector"),
                        )
                        .child(
                            // The buttons stay reachable in a narrow inspector.
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("toggle-publish")
                                        .debug_selector(|| "toggle-publish".into())
                                        .ghost()
                                        .xsmall()
                                        .icon(gpui_kit_assets::IconName::Send)
                                        .selected(show_publish)
                                        .accessibility_label("Publish a message")
                                        .tooltip(if show_publish {
                                            "Hide publish form"
                                        } else {
                                            "Publish a message"
                                        })
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.toggle_publish(cx)),
                                        ),
                                )
                                .child(
                                    Button::new("toggle-activity")
                                        .debug_selector(|| "toggle-activity".into())
                                        .ghost()
                                        .xsmall()
                                        .icon(if show_activity {
                                            gpui_kit_assets::IconName::PanelRightClose
                                        } else {
                                            gpui_kit_assets::IconName::PanelRightOpen
                                        })
                                        .accessibility_label("Activity")
                                        .tooltip(if show_activity {
                                            "Hide activity"
                                        } else {
                                            "Show activity"
                                        })
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.toggle_activity(cx)),
                                        ),
                                )
                                .children(message.map(|message| {
                                    let can_copy =
                                        message.original_size == 0 || !message.payload.is_empty();
                                    let label = if message.payload.len() < message.original_size {
                                        "Copy preview"
                                    } else if message.original_size == 0
                                        || text_preview(message).is_some()
                                    {
                                        "Copy payload"
                                    } else {
                                        "Copy hex"
                                    };
                                    Button::new("copy-payload")
                                        .debug_selector(|| "copy-payload".into())
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Copy)
                                        .accessibility_label(label)
                                        .tooltip(label)
                                        .disabled(!can_copy)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(message) = this
                                                .active()
                                                .explorer
                                                .selected
                                                .and_then(|index| {
                                                    this.active().explorer.topics.nodes.get(index)
                                                })
                                                .and_then(|node| node.latest.as_ref())
                                            {
                                                let text = if message.original_size == 0 {
                                                    String::new()
                                                } else {
                                                    payload::preview(message)
                                                };
                                                cx.write_to_clipboard(
                                                    gpui::ClipboardItem::new_string(text),
                                                );
                                            }
                                        }))
                                })),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(message.map_or_else(
                            || "No topic selected".into(),
                            |message| message.topic.clone(),
                        )),
                )
                .children(message.map(|message| {
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "{} bytes · QoS {} · {} · {} received",
                            message.original_size,
                            message.qos,
                            if message.retained {
                                "Retained delivery"
                            } else {
                                "Live delivery"
                            },
                            selected.map_or(0, |node| node.messages),
                        ))
                })),
        )
        .children(message.map(|message| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_4()
                .py_2()
                .divider_bottom(cx)
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Type:")
                        .child(
                            div()
                                .text_color(scalar_color.unwrap_or(cx.theme().muted_foreground))
                                .child(payload::type_label(message, &view.active().inspector.json)),
                        ),
                )
                .children(is_scalar(message, &view.active().inspector.json).then(|| {
                    Button::new("copy-scalar-value")
                        .debug_selector(|| "copy-value".into())
                        .ghost()
                        .xsmall()
                        .icon(IconName::Copy)
                        .accessibility_label("Copy value")
                        .tooltip("Copy the value; strings are copied without JSON quotes")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(message) = this
                                .active()
                                .explorer
                                .selected
                                .and_then(|index| this.active().explorer.topics.nodes.get(index))
                                .and_then(|node| node.latest.as_ref())
                            {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                    scalar_value(message, &this.active().inspector.json),
                                ));
                            }
                        }))
                }))
        }))
        .children(container.then(|| json_view::toolbar(view, cx)))
        .when(message.is_none(), |panel| {
            panel.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_6()
                    .child(
                        div()
                            .text_size(rem(style::TEXT_DISPLAY))
                            .child("Your messages, in detail"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_center()
                            .text_color(cx.theme().muted_foreground)
                            .child("Select a topic from the tree to inspect its latest message."),
                    ),
            )
        })
        .when(structured, |panel| panel.child(json_view::render(view, cx)))
        .children(message.filter(|_| !structured).map(|message| {
            div()
                .id(format!(
                    "message-payload-{}",
                    view.active().explorer.selected.unwrap_or_default()
                ))
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .p_4()
                .children((message.payload.len() < message.original_size).then(|| {
                    div()
                        .mb_3()
                        .text_sm()
                        .text_color(cx.theme().warning)
                        .child(format!(
                            "Preview limited to {} of {} bytes.",
                            message.payload.len(),
                            message.original_size
                        ))
                }))
                .child(div().font_family("monospace").text_sm().child(
                    if is_scalar(message, &view.active().inspector.json) {
                        scalar_value(message, &view.active().inspector.json)
                    } else {
                        payload::preview(message)
                    },
                ))
        }))
}
