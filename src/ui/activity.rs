//! Side panel with the selected topic's message activity. Hidden until opened with the
//! button in the inspector header.

use gpui::{Context, div, prelude::*};
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
};

use super::style::{self, StyleExt};
use super::{MqttOxide, scale::rem, timeline, value_plot};
use crate::config::HISTORY_CHOICES_MINUTES;
use gpui_component::Selectable;

/// Messages in the last `window_ms` before `now`.
fn recent_count(arrivals: &std::collections::VecDeque<u64>, now: u64, window_ms: u64) -> usize {
    arrivals
        .iter()
        .filter(|&&at| now.saturating_sub(at) <= window_ms)
        .count()
}

/// Average gap between the kept arrivals, in milliseconds.
fn average_interval(arrivals: &std::collections::VecDeque<u64>) -> Option<u64> {
    let (first, last) = (arrivals.front()?, arrivals.back()?);
    let gaps = arrivals.len().checked_sub(1).filter(|gaps| *gaps > 0)?;
    Some(last.saturating_sub(*first) / gaps as u64)
}

fn interval_label(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        format!("{:.1} s", ms as f64 / 1000.0)
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "older than this rule; split it when it changes"
)]
pub(super) fn render(
    view: &MqttOxide,
    width: gpui::Pixels,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement + Styled {
    let workspace = view.active();
    let node = workspace
        .explorer
        .selected
        .and_then(|index| workspace.explorer.topics.nodes.get(index));
    let now = workspace.history_time();
    let muted = cx.theme().muted_foreground;
    let window_ms = view.settings.activity_window_ms();
    let window_minutes = window_ms / 60_000;

    let row = |label: &'static str, value: String| {
        div()
            .flex()
            .justify_between()
            .text_sm()
            .child(div().text_color(muted).child(label))
            .child(value)
    };

    div()
        .w(width)
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(cx.theme().sidebar)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .p_4()
                .divider_bottom(cx)
                .child(div().text_heading().child("Activity"))
                .child(
                    Button::new("close-activity")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .accessibility_label("Hide activity")
                        .tooltip("Hide activity")
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_activity(cx))),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_xs().text_color(muted).child("Keep history for"))
                        .child(div().flex().gap_1().children(HISTORY_CHOICES_MINUTES.map(
                            |minutes| {
                                Button::new(("activity-window", minutes))
                                    .debug_selector(|| format!("history:{minutes}"))
                                    .xsmall()
                                    .label(if minutes >= 60 {
                                        format!("{}h", minutes / 60)
                                    } else {
                                        format!("{minutes}m")
                                    })
                                    .selected(u64::from(minutes) == window_minutes)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_activity_window(minutes, cx);
                                    }))
                            },
                        ))),
                )
                .children(match node {
                    Some(node) if !node.arrivals.is_empty() => {
                        let arrivals = &node.arrivals;
                        let topic = node.topic.clone().unwrap_or_else(|| node.label.clone());
                        let last_minute = recent_count(arrivals, now, 60_000);
                        Some(
                            div()
                                .flex()
                                .flex_col()
                                .gap_3()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(muted)
                                        .overflow_hidden()
                                        .child(topic),
                                )
                                .child(timeline::render(arrivals, now, window_ms, cx))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(row("Received", node.messages.to_string()))
                                        .child(row("Last minute", last_minute.to_string()))
                                        .children(
                                            average_interval(arrivals)
                                                .map(|ms| row("Average gap", interval_label(ms))),
                                        ),
                                )
                                .into_any_element(),
                        )
                    }
                    _ => Some(
                        div()
                            .debug_selector(|| "activity-empty".into())
                            .text_sm()
                            .text_color(muted)
                            .child("Select a topic with messages to see when they arrive.")
                            .into_any_element(),
                    ),
                })
                .child(plot_section(view, node, now, window_ms, cx)),
        )
}

/// The opt-in value graph, shown below everything else in the panel.
fn plot_section(
    view: &MqttOxide,
    node: Option<&crate::topics::TopicNode>,
    now: u64,
    window_ms: u64,
    cx: &mut Context<MqttOxide>,
) -> gpui::AnyElement {
    let muted = cx.theme().muted_foreground;
    let enabled = view.settings.plot_values;
    // Only offer the graph when the selected topic's latest payload is a number.
    let plottable = node.is_some_and(|node| node.numeric);
    if !plottable {
        return div().into_any_element();
    }
    let body = node.filter(|_| enabled).map(|node| {
        if node.values.is_empty() {
            div()
                .text_xs()
                .text_color(muted)
                .child(
                    "No numeric values yet. Values are recorded from the moment \
                     plotting is switched on.",
                )
                .into_any_element()
        } else {
            value_plot::render(&node.values, now, window_ms, cx).into_any_element()
        }
    });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .pt_3()
        .divider_top(cx)
        .child(
            div()
                .id("plot-values")
                .debug_selector(|| "value-graph".into())
                .flex()
                .items_center()
                .gap_1()
                .cursor_pointer()
                .text_sm()
                .child(
                    div()
                        .w(rem(style::SECTION_ARROW_WIDTH))
                        .text_color(muted)
                        .child(if enabled { "▾" } else { "▸" }),
                )
                .child("Value graph")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_plot_values(!enabled, cx);
                })),
        )
        .children(body)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn counts_recent_arrivals() {
        let arrivals = VecDeque::from([1_000, 50_000, 95_000, 99_000]);
        assert_eq!(recent_count(&arrivals, 100_000, 60_000), 3);
        assert_eq!(recent_count(&arrivals, 100_000, 2_000), 1);
    }

    #[test]
    fn average_gap_needs_two_arrivals() {
        assert_eq!(average_interval(&VecDeque::new()), None);
        assert_eq!(average_interval(&VecDeque::from([5])), None);
        assert_eq!(
            average_interval(&VecDeque::from([0, 1_000, 4_000])),
            Some(2_000)
        );
    }

    #[test]
    fn intervals_read_naturally() {
        assert_eq!(interval_label(250), "250 ms");
        assert_eq!(interval_label(2_500), "2.5 s");
    }
}
