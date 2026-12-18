use gpui::{Context, Pixels, div, prelude::*, px, rgb, uniform_list};

use super::MqttOxide;
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
};

pub(super) fn render(
    width: Pixels,
    view: &MqttOxide,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement {
    let skipped = view.connection.dropped_messages() + view.explorer.topics.ignored_messages;
    div()
        .w(width)
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(cx.theme().sidebar)
        .border_r_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .p_4()
                .border_b_1()
                .border_color(cx.theme().border)
                .child("Topics")
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(view.explorer.topics.topic_count.to_string()),
                ),
        )
        .when(view.explorer.topics.rows.is_empty(), |panel| {
            panel.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_4()
                    .child("No topics yet")
                    .child(
                        div()
                            .text_sm()
                            .text_center()
                            .text_color(cx.theme().muted_foreground)
                            .child(if view.connection.state().is_active() {
                                "Waiting for published or retained messages."
                            } else {
                                "Connect to a broker to explore its topics."
                            }),
                    ),
            )
        })
        .when(!view.explorer.topics.rows.is_empty(), |panel| {
            panel.child(
                uniform_list(
                    "topic-rows",
                    view.explorer.topics.rows.len(),
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|index| {
                                let row = this.explorer.topics.rows[index];
                                let node = &this.explorer.topics.nodes[row.node];
                                let has_children = !node.children.is_empty();
                                let selected = this.explorer.selected == Some(row.node);
                                let label = if node.label.is_empty() {
                                    "(empty level)".into()
                                } else {
                                    node.label.clone()
                                };
                                let count = node.messages;
                                div()
                                    .id(row.node)
                                    .group("topic-row")
                                    .relative()
                                    .h(px(30.0))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .pl(px(8.0 + row.depth.min(12) as f32 * 8.0))
                                    .pr_2()
                                    .bg(if selected {
                                        cx.theme().accent
                                    } else {
                                        cx.theme().sidebar
                                    })
                                    .hover(|style| style.bg(cx.theme().muted))
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .id(("toggle-topic", row.node))
                                                    .w(px(16.0))
                                                    .flex_shrink_0()
                                                    .child(if !has_children {
                                                        " "
                                                    } else if this
                                                        .explorer
                                                        .topics
                                                        .is_collapsed(row.node)
                                                    {
                                                        "▸"
                                                    } else {
                                                        "▾"
                                                    })
                                                    .when(has_children, |arrow| {
                                                        arrow.on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                cx.stop_propagation();
                                                                this.explorer
                                                                    .topics
                                                                    .toggle(row.node);
                                                                cx.notify();
                                                            },
                                                        ))
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .text_sm()
                                                    .child(label),
                                            ),
                                    )
                                    .children((count > 0).then(|| {
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(count.to_string())
                                    }))
                                    .child(
                                        div()
                                            .absolute()
                                            .right_1()
                                            .bg(cx.theme().muted)
                                            .invisible()
                                            .group_hover("topic-row", |style| style.visible())
                                            .child(
                                                Button::new(("copy-topic", row.node))
                                                    .ghost()
                                                    .xsmall()
                                                    .icon(IconName::Copy)
                                                    .accessibility_label("Copy topic path")
                                                    .tooltip("Copy topic path")
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            cx.stop_propagation();
                                                            if let Some(path) = this
                                                                .explorer
                                                                .topics
                                                                .topic_path(row.node)
                                                            {
                                                                cx.write_to_clipboard(
                                                                    gpui::ClipboardItem::new_string(
                                                                        path,
                                                                    ),
                                                                );
                                                            }
                                                        },
                                                    )),
                                            ),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.explorer.topics.nodes[row.node].latest.is_some() {
                                            this.explorer.selected = Some(row.node);
                                            this.sync_inspector();
                                        } else {
                                            this.explorer.topics.toggle(row.node);
                                        }
                                        cx.notify();
                                    }))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .min_h_0(),
            )
        })
        .child(
            div()
                .p_3()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .border_t_1()
                .border_color(cx.theme().border)
                .child(format!("{} messages", view.explorer.topics.message_count))
                .children((skipped > 0).then(|| {
                    div()
                        .text_color(rgb(0xfbbf24))
                        .child(format!("{skipped} skipped (queue or topic limits)"))
                })),
        )
}
