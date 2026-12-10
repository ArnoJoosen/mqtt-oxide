use gpui::{Context, div, prelude::*, px, rgb, uniform_list};

use super::{OxideMqtt, header::control, icons};
use crate::json::JsonKind;

pub(super) fn toolbar(view: &OxideMqtt, cx: &mut Context<OxideMqtt>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_4()
        .py_2()
        .border_b_1()
        .border_color(rgb(0x303036))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().text_xs().text_color(rgb(0x86efac)).child("JSON"))
                .child(
                    control()
                        .id("json-tree-mode")
                        .cursor_pointer()
                        .bg(rgb(if !view.json.show_raw {
                            0x1e3a5f
                        } else {
                            0x29292e
                        }))
                        .child("Tree")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.json.show_raw = false;
                            cx.notify();
                        })),
                )
                .child(
                    control()
                        .id("json-raw-mode")
                        .cursor_pointer()
                        .bg(rgb(if view.json.show_raw {
                            0x1e3a5f
                        } else {
                            0x29292e
                        }))
                        .child("Raw")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.json.show_raw = true;
                            cx.notify();
                        })),
                ),
        )
        .children((!view.json.show_raw).then(|| {
            div()
                .flex()
                .gap_2()
                .child(
                    control()
                        .id("json-expand-all")
                        .cursor_pointer()
                        .child("Expand all")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.json.expand_all();
                            cx.notify();
                        })),
                )
                .child(
                    control()
                        .id("json-collapse-all")
                        .cursor_pointer()
                        .child("Collapse all")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.json.collapse_all();
                            cx.notify();
                        })),
                )
        }))
}

pub(super) fn render(view: &OxideMqtt, cx: &mut Context<OxideMqtt>) -> impl IntoElement {
    uniform_list(
        format!("json-rows-{}", view.selected_topic.unwrap_or_default()),
        view.json.rows.len(),
        cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            range
                .map(|index| {
                    let row = &this.json.rows[index];
                    let path = row.path.clone();
                    let copy_path = row.path.clone();
                    let color = match row.kind {
                        JsonKind::Object | JsonKind::Array => 0xa1a1aa,
                        JsonKind::String => 0x86efac,
                        JsonKind::Number => 0x93c5fd,
                        JsonKind::Boolean => 0xc4b5fd,
                        JsonKind::Null => 0xfca5a5,
                    };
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
                                .hover(|style| style.bg(rgb(0x27272a)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.json.toggle(&path);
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
                                        .text_color(rgb(0xa1a1aa))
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
                                        .text_color(rgb(color))
                                        .child(row.text.clone()),
                                ),
                        )
                        .child(
                            div()
                                .id(format!("copy-json-{}", row.path))
                                .size(px(24.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_md()
                                .cursor_pointer()
                                .text_color(rgb(0xd4d4d8))
                                .invisible()
                                .group_hover("json-row", |style| style.visible())
                                .hover(|style| style.bg(rgb(0x3f3f46)))
                                .aria_label(format!("Copy {}", row.key))
                                .tooltip(|_, cx| {
                                    cx.new(|_| icons::Tooltip("Copy value or section")).into()
                                })
                                .child(icons::copy())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(text) = this.json.copy_value(&copy_path) {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            text,
                                        ));
                                    }
                                })),
                        )
                })
                .collect::<Vec<_>>()
        }),
    )
    .flex_1()
    .min_h_0()
    .w_full()
}
