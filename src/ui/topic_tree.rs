use gpui::{Context, Pixels, div, prelude::*, uniform_list};

use super::style::{self, StyleExt};
use super::{MqttOxide, scale::rem};
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
};

pub(super) fn render(
    width: Pixels,
    view: &MqttOxide,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement {
    let skipped = view.active().connection.dropped_messages()
        + view.active().explorer.topics.ignored_messages;
    div()
        .w(width)
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(cx.theme().sidebar)
        .divider_right(cx)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .p_4()
                .divider_bottom(cx)
                .child("Topics")
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(view.active().explorer.topics.topic_count.to_string()),
                ),
        )
        .when(view.active().explorer.topics.rows.is_empty(), |panel| {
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
                            .child(if view.active().connection.state().is_active() {
                                "Waiting for published or retained messages."
                            } else {
                                "Connect to a broker to explore its topics."
                            }),
                    ),
            )
        })
        .when(!view.active().explorer.topics.rows.is_empty(), |panel| {
            panel.child(
                uniform_list(
                    format!("topic-rows-{}", view.active().id),
                    view.active().explorer.topics.rows.len(),
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|index| {
                                let row = this.active().explorer.topics.rows[index];
                                let node = &this.active().explorer.topics.nodes[row.node];
                                let has_children = !node.children.is_empty();
                                let selected = this.active().explorer.selected == Some(row.node);
                                let label = if node.label.is_empty() {
                                    "(empty level)".into()
                                } else {
                                    node.label.clone()
                                };
                                let count = node.messages;
                                div()
                                    .id(row.node)
                                    .debug_selector(|| format!("topic-row-{}", row.node))
                                    .group("topic-row")
                                    .relative()
                                    .h(rem(style::TREE_ROW_HEIGHT))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .pl(rem(style::TREE_PADDING
                                        + row.depth.min(12) as f32 * style::TREE_INDENT))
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
                                                    .w(rem(style::TREE_ARROW_WIDTH))
                                                    .flex_shrink_0()
                                                    .child(if !has_children {
                                                        " "
                                                    } else if this
                                                        .active()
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
                                                                this.active_mut()
                                                                    .explorer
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
                                            .flex()
                                            .items_center()
                                            .child(
                                                div()
                                                    .debug_selector(|| {
                                                        format!("publish-to-{}", row.node)
                                                    })
                                                    .child(
                                                        Button::new(("publish-topic", row.node))
                                                            .ghost()
                                                            .xsmall()
                                                            .icon(gpui_kit_assets::IconName::Send)
                                                            .accessibility_label(
                                                                "Publish to this topic",
                                                            )
                                                            .tooltip("Publish to this topic")
                                                            .on_click(cx.listener(
                                                                move |this, _, window, cx| {
                                                                    cx.stop_propagation();
                                                                    if let Some(path) = this
                                                                        .active()
                                                                        .explorer
                                                                        .topics
                                                                        .topic_path(row.node)
                                                                    {
                                                                        this.publish_to(
                                                                            path, window, cx,
                                                                        );
                                                                    }
                                                                },
                                                            )),
                                                    ),
                                            )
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
                                                                .active()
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
                                        let workspace = this.active_mut();
                                        if workspace
                                            .explorer
                                            .topics
                                            .nodes
                                            .get(row.node)
                                            .is_some_and(|node| node.latest.is_some())
                                        {
                                            workspace.select_topic(row.node);
                                        } else {
                                            workspace.explorer.topics.toggle(row.node);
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
                .divider_top(cx)
                .child(format!(
                    "{} messages",
                    view.active().explorer.topics.message_count
                ))
                .children((skipped > 0).then(|| {
                    div()
                        .text_color(cx.theme().warning)
                        .child(format!("{skipped} skipped (queue or topic limits)"))
                })),
        )
}
