//! Line graph of a topic's numeric values over the history window. Only used when the
//! "Plot numeric values" setting is on.

use std::collections::VecDeque;

use gpui::{Context, div, prelude::*, relative};
use gpui_component::{ActiveTheme, chart::LineChart};

use super::style::{self, StyleExt};
use crate::config::GRAPH_POINTS;

use super::{
    MqttOxide,
    scale::rem,
    timeline::{self, duration_label},
};

/// Divides the last `span_ms` into `GRAPH_POINTS` equal slices of time and gives each a value, so
/// the graph is proportional to time even when messages arrive irregularly. A slice without
/// messages keeps the value before it; those before the first value are left out.
///
/// The slices are counted from a fixed moment, not from `now`. A value stays in its slice, so
/// the line moves to the left without changing its shape.
/// Returns (age of the slice in milliseconds, value), oldest first.
fn resample(values: &VecDeque<(u64, f64)>, now: u64, span_ms: u64) -> Vec<(u64, f64)> {
    let span = span_ms.max(1);
    let slice = |at: u64| at.saturating_mul(GRAPH_POINTS) / span;
    let last = slice(now);
    let first = last.saturating_sub(GRAPH_POINTS - 1);
    let mut values = values.iter().copied().peekable();
    let mut current = None;
    while let Some((_, value)) = values.next_if(|&(at, _)| slice(at) < first) {
        current = Some(value);
    }
    let mut samples = Vec::new();
    let mut inside = Vec::new();
    for index in first..=last {
        inside.clear();
        while let Some((_, value)) = values.next_if(|&(at, _)| slice(at) <= index) {
            inside.push(value);
        }
        // The end of the line is the latest value.
        let value = if index == last {
            inside.last().copied()
        } else {
            peak(&inside)
        };
        current = value.or(current);
        if let Some(value) = current {
            samples.push(((last - index) * span / GRAPH_POINTS, value));
        }
    }
    samples
}

/// The value furthest from the average, so that a short peak is not lost.
fn peak(values: &[f64]) -> Option<f64> {
    let average = values.iter().sum::<f64>() / values.len() as f64;
    let distance = |value: &f64| (value - average).abs();
    values
        .iter()
        .copied()
        .max_by(|a, b| distance(a).total_cmp(&distance(b)))
}

pub(super) fn render(
    values: &VecDeque<(u64, f64)>,
    now: u64,
    window_ms: u64,
    cx: &mut Context<MqttOxide>,
) -> gpui::AnyElement {
    let span_ms = timeline::span(values.front().map(|&(at, _)| at), now, window_ms);
    let muted = cx.theme().muted_foreground;
    let samples: Vec<(String, f64)> = resample(values, now, span_ms)
        .into_iter()
        .map(|(ago, value)| {
            let label = if ago < 1000 {
                "now".to_owned()
            } else {
                format!("-{}", duration_label(ago))
            };
            (label, value)
        })
        .collect();
    let (low, high) = values
        .iter()
        .fold((f64::MAX, f64::MIN), |(low, high), &(_, value)| {
            (low.min(value), high.max(value))
        });
    let latest = values.back().map_or(0.0, |&(_, value)| value);
    if samples.len() < 2 {
        return div()
            .text_xs()
            .text_color(muted)
            .child(format!(
                "Latest {latest}. Waiting for more values to draw a line."
            ))
            .into_any_element();
    }
    // Between the first and the last point.
    let covered = (samples.len() - 1) as f32 / (GRAPH_POINTS - 1) as f32;

    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(muted)
                .child("Value graph")
                .child(format!("latest {latest}")),
        )
        .child(
            // The line ends at the right. Its left end moves out until the graph is full.
            div()
                .h(rem(style::PLOT_HEIGHT))
                .w_full()
                .flex()
                .justify_end()
                .child(
                    div()
                        .debug_selector(|| "value-line".into())
                        .h_full()
                        .w(relative(covered))
                        .child(
                            LineChart::new(samples)
                                .x(|(label, _): &(String, f64)| label.clone())
                                .y(|(_, value): &(String, f64)| *value)
                                .stroke(cx.theme().primary)
                                .linear()
                                .x_axis(false)
                                .grid(true),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_caption()
                .text_color(muted)
                .child(format!("{} ago", duration_label(span_ms)))
                .child("now"),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_caption()
                .text_color(muted)
                .child(format!("min {low}"))
                .child(format!("max {high}")),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One slice takes 100 ms.
    const SPAN: u64 = GRAPH_POINTS * 100;

    #[test]
    fn a_value_is_held_until_the_next_and_nothing_is_drawn_before_the_first() {
        let values = VecDeque::from([(90_000, 1.0), (95_000, 5.0)]);
        let samples = resample(&values, 100_000, SPAN);
        assert_eq!(samples.first(), Some(&(10_000, 1.0)));
        assert_eq!(samples.last(), Some(&(0, 5.0)));
        assert!(samples.contains(&(5_100, 1.0)) && samples.contains(&(5_000, 5.0)));
        assert!(resample(&VecDeque::new(), 100_000, SPAN).is_empty());
        // The value from before the graph is still there at the left edge.
        let values = VecDeque::from([(1_000, 1.0), (2_000, 3.0)]);
        let samples = resample(&values, 100_000, SPAN);
        assert_eq!(samples.len() as u64, GRAPH_POINTS);
        assert!(samples.iter().all(|&(_, value)| (value - 3.0).abs() < 0.1));
    }

    #[test]
    fn the_line_moves_without_changing_its_shape() {
        let values: VecDeque<_> = (0..1_000)
            .map(|index| (80_000 + index * 20, (index * 7_919 % 101) as f64))
            .collect();
        let line = |now| {
            let samples = resample(&values, now, SPAN).into_iter();
            samples.map(|(_, value)| value).collect::<Vec<_>>()
        };
        // Within a slice nothing moves. After that the line moves by whole points; only the
        // end, where values were still coming in, may differ.
        assert_eq!(line(105_000), line(105_099));
        let (before, after) = (line(104_000), line(105_000));
        assert_eq!(before[10..], after[..before.len() - 10]);
    }

    #[test]
    fn a_short_peak_stays_visible() {
        let mut values: VecDeque<_> = (0..10).map(|index| (99_000 + index * 10, 1.0)).collect();
        values[4].1 = 50.0;
        let samples = resample(&values, 100_000, SPAN);
        assert_eq!(samples.first(), Some(&(1_000, 50.0)));
        assert_eq!(peak(&[]), None);
    }
}
