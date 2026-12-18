use gpui::{Context, div, prelude::*, px, rgb, uniform_list};

use super::{MqttOxide, value_style::type_color};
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
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().text_xs().text_color(rgb(0x86efac)).child("JSON"))
                .child(
                    Button::new("json-tree-mode")
                        .small()
                        .label("Tree")
                        .selected(!view.inspector.json.show_raw)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.inspector.json.show_raw = false;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("json-raw-mode")
                        .small()
                        .label("Raw")
                        .selected(view.inspector.json.show_raw)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.inspector.json.show_raw = true;
                            cx.notify();
                        })),
                ),
        )
        .children((!view.inspector.json.show_raw).then(|| {
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("json-expand-all")
                        .small()
                        .ghost()
                        .label("Expand all")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.inspector.json.expand_all();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("json-collapse-all")
                        .small()
                        .ghost()
                        .label("Collapse all")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.inspector.json.collapse_all();
                            cx.notify();
                        })),
                )
        }))
        .children(view.inspector.json.show_raw.then(|| {
            let copyable = view
                .explorer
                .selected
                .and_then(|index| view.explorer.topics.nodes.get(index))
                .and_then(|node| node.latest.as_ref())
                .is_some_and(raw_copyable);
            Button::new("json-raw-copy")
                .disabled(!copyable)
                .ghost()
                .xsmall()
                .icon(IconName::Copy)
                .accessibility_label("Copy raw JSON")
                .tooltip("Copy raw JSON")
                .on_click(cx.listener(|this, _, _, cx| {
                    let text = this
                        .explorer
                        .selected
                        .and_then(|index| this.explorer.topics.nodes.get(index))
                        .and_then(|node| node.latest.as_ref())
                        .filter(|message| raw_copyable(message))
                        .and_then(|message| crate::payload::text_preview(message));
                    if let Some(text) = text {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
                    }
                }))
        }))
}

pub(super) fn render(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    uniform_list(
        format!("json-rows-{}", view.explorer.selected.unwrap_or_default()),
        view.inspector.json.rows.len(),
        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            range
                .map(|index| {
                    let row = &this.inspector.json.rows[index];
                    let path = row.path.clone();
                    let copy_path = row.path.clone();
                    let color = type_color(row.kind);
                    div()
                        .id(format!("json-node-{}", row.path))
                        .group("json-row")
                        .h(px(28.0))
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
                                    this.inspector.json.toggle(&path);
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
                                .child(div().w(px(row.depth as f32 * 16.0)).flex_shrink_0())
                                .child(
                                    div()
                                        .w(px(14.0))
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
                                        .text_color(rgb(0x7dd3fc))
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
                                .group_hover("json-row", |style| style.visible())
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
                                                this.inspector.json.copy_value(&copy_path)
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
