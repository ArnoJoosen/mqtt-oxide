use gpui::{Context, div, prelude::*, uniform_list};

use super::style::{self, StyleExt};
use super::{MqttOxide, scale::rem, value_style::type_color};
use gpui_component::{
    ActiveTheme, Disableable, IconName, Selectable, Sizable,
    button::{Button, ButtonVariants},
};

/// Only a complete text payload can be copied as raw JSON: never a placeholder,
/// a hex dump or a truncated preview.
fn raw_copyable(message: &crate::model::ReceivedMessage) -> bool {
    !message.payload.is_empty()
        && message.payload.len() == message.original_size
        && crate::payload::text_preview(message).is_some()
}

pub(super) fn toolbar(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_4()
        .py_2()
        .divider_bottom(cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().text_xs().text_color(cx.theme().green).child("JSON"))
                .child(
                    Button::new("json-tree-mode")
                        .debug_selector(|| "json-tree-mode".into())
                        .small()
                        .label("Tree")
                        .selected(!view.active().inspector.json.show_raw)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_mut().inspector.json.show_raw = false;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("json-raw-mode")
                        .debug_selector(|| "json-raw-mode".into())
                        .small()
                        .label("Raw")
                        .selected(view.active().inspector.json.show_raw)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_mut().inspector.json.show_raw = true;
                            cx.notify();
                        })),
                ),
        )
        .children((!view.active().inspector.json.show_raw).then(|| {
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("json-expand-all")
                        .debug_selector(|| "json-expand-all".into())
                        .small()
                        .ghost()
                        .label("Expand all")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_mut().inspector.json.expand_all();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("json-collapse-all")
                        .debug_selector(|| "json-collapse-all".into())
                        .small()
                        .ghost()
                        .label("Collapse all")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_mut().inspector.json.collapse_all();
                            cx.notify();
                        })),
                )
        }))
        .children(view.active().inspector.json.show_raw.then(|| {
            let copyable = view
                .active()
                .explorer
                .selected
                .and_then(|index| view.active().explorer.topics.nodes.get(index))
                .and_then(|node| node.latest.as_ref())
                .is_some_and(raw_copyable);
            Button::new("json-raw-copy")
                .debug_selector(|| "json-raw-copy".into())
                .disabled(!copyable)
                .ghost()
                .xsmall()
                .icon(IconName::Copy)
                .accessibility_label("Copy raw JSON")
                .tooltip("Copy raw JSON")
                .on_click(cx.listener(|this, _, _, cx| {
                    let text = this
                        .active()
                        .explorer
                        .selected
                        .and_then(|index| this.active().explorer.topics.nodes.get(index))
                        .and_then(|node| node.latest.as_ref())
                        .filter(|message| raw_copyable(message))
                        .and_then(|message| crate::payload::text_preview(message));
                    if let Some(text) = text {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
                    }
                }))
        }))
}

#[expect(
    clippy::too_many_lines,
    reason = "older than this rule; split it when it changes"
)]
pub(super) fn render(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    uniform_list(
        format!(
            "json-rows-{}-{}",
            view.active().id,
            view.active().explorer.selected.unwrap_or_default()
        ),
        view.active().inspector.json.rows.len(),
        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            range
                .filter_map(|index| this.active().inspector.json.rows.get(index))
                .map(|row| {
                    let path = row.path.clone();
                    let copy_path = row.path.clone();
                    let color = type_color(row.kind, cx.theme());
                    div()
                        .id(format!("json-node-{}", row.path))
                        .debug_selector(|| format!("json:{}", row.path))
                        .group("json-row")
                        .h(rem(style::CONTROL_HEIGHT))
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_2()
                        .pl_3()
                        .pr_4()
                        .font_family("monospace")
                        .text_sm()
                        .overflow_hidden()
                        .when(row.expandable, |row| {
                            row.cursor_pointer()
                                .hover(|style| style.bg(cx.theme().muted))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.active_mut().inspector.json.toggle(&path);
                                    cx.notify();
                                }))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(rem(row.depth as f32 * style::JSON_INDENT))
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .w(rem(style::JSON_ARROW_WIDTH))
                                        .flex_shrink_0()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(if !row.expandable {
                                            " "
                                        } else if row.collapsed {
                                            "▸"
                                        } else {
                                            "▾"
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .text_color(cx.theme().blue)
                                        .child(format!("{}:", row.key)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_color(color)
                                        .child(row.text.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(color)
                                .child(row.kind.label()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .invisible()
                                .group_hover("json-row", Styled::visible)
                                .child(
                                    Button::new(format!("copy-json-{}", row.path))
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Copy)
                                        .accessibility_label(format!("Copy {}", row.key))
                                        .tooltip("Copy value or section")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(text) =
                                                this.active().inspector.json.copy_value(&copy_path)
                                            {
                                                cx.write_to_clipboard(
                                                    gpui::ClipboardItem::new_string(text),
                                                );
                                            }
                                        })),
                                ),
                        )
                })
                .collect::<Vec<_>>()
        }),
    )
    .flex_1()
    .min_h_0()
    .w_full()
}
