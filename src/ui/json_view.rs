use gpui::{Context, div, prelude::*, px, rgb, uniform_list};

use super::OxideMqtt;
use crate::json::JsonKind;
use gpui_component::{
    ActiveTheme, IconName, Selectable, Sizable,
    button::{Button, ButtonVariants},
};

pub(super) fn toolbar(view: &OxideMqtt, cx: &mut Context<OxideMqtt>) -> impl IntoElement {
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
                        .selected(!view.json.show_raw)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.json.show_raw = false;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("json-raw-mode")
                        .small()
                        .label("Raw")
                        .selected(view.json.show_raw)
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
                    Button::new("json-expand-all")
                        .small()
                        .ghost()
                        .label("Expand all")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.json.expand_all();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("json-collapse-all")
                        .small()
                        .ghost()
                        .label("Collapse all")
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
                                .hover(|style| style.bg(cx.theme().muted))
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
                                        .text_color(rgb(color))
                                        .child(row.text.clone()),
                                ),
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
                                            if let Some(text) = this.json.copy_value(&copy_path) {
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
