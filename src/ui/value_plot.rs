//! Line graph of a topic's numeric values over the history window. Only used when the
//! "Plot numeric values" setting is on.

use std::collections::VecDeque;

use gpui::{Context, div, prelude::*};
use gpui_component::{ActiveTheme, chart::LineChart};

use super::style::{self, StyleExt};
use crate::config::GRAPH_POINTS;

use super::{MqttOxide, scale::rem, timeline::duration_label};

/// Resamples (time, value) points onto `GRAPH_POINTS` evenly spaced times across the last
/// `window_ms`, so the graph is proportional to time even when messages arrive irregularly.
/// Each sample is the average of the values in its slice of time, or the previous sample when
/// the slice has none; times before the first value are skipped.
/// Returns (milliseconds before `now`, value).
fn resample(values: &VecDeque<(u64, f64)>, now: u64, window_ms: u64) -> Vec<(u64, f64)> {
    let window = window_ms.max(GRAPH_POINTS as u64);
    let start = now.saturating_sub(window);
    let mut samples = Vec::new();
    let mut next = 0;
    let mut current = None;
    for bucket in 0..GRAPH_POINTS {
        let end = start + window * (bucket as u64 + 1) / GRAPH_POINTS as u64;
        let (mut sum, mut count) = (0.0, 0u32);
        while next < values.len() && values[next].0 <= end {
            sum += values[next].1;
            count += 1;
            next += 1;
        }
        if count > 0 {
            current = Some(sum / f64::from(count));
        }
        if let Some(value) = current {
            samples.push((now.saturating_sub(end), value));
        }
    }
    samples
}

pub(super) fn render(
    values: &VecDeque<(u64, f64)>,
    now: u64,
    window_ms: u64,
    cx: &mut Context<MqttOxide>,
) -> gpui::AnyElement {
    let window_ms =
        crate::topics::covered_window(values.front().map(|&(at, _)| at), now, window_ms);
    let muted = cx.theme().muted_foreground;
    let samples: Vec<(String, f64)> = resample(values, now, window_ms)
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
            div().h(rem(style::PLOT_HEIGHT)).w_full().child(
                LineChart::new(samples)
                    .x(|(label, _): &(String, f64)| label.clone())
                    .y(|(_, value): &(String, f64)| *value)
                    .stroke(cx.theme().primary)
                    .linear()
                    .tick_margin(12)
                    .grid(true),
            ),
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

    #[test]
    fn resampling_carries_values_forward_and_skips_the_time_before_the_first() {
        // 72 s window ending at 100 s -> one bucket per second, starting at 28 s.
        let values = VecDeque::from([(60_000, 1.0), (90_000, 5.0)]);
        let samples = resample(&values, 100_000, 72_000);
        // The first value is seen from the bucket ending at 60 s.
        assert_eq!(samples.first(), Some(&(40_000, 1.0)));
        // The last bucket ends exactly now and carries the newest value.
        assert_eq!(samples.last(), Some(&(0, 5.0)));
        // Between the two values the earlier one is held.
        assert!(
            samples
                .iter()
                .any(|&(ago, value)| ago == 20_000 && (value - 1.0).abs() < f64::EPSILON)
        );
        assert!(resample(&VecDeque::new(), 100_000, 72_000).is_empty());
    }

    #[test]
    fn values_in_one_slice_are_averaged() {
        let values = VecDeque::from([(99_100, 2.0), (99_400, 4.0)]);
        let samples = resample(&values, 100_000, 72_000);
        assert_eq!(samples.last(), Some(&(0, 3.0)));
    }
}
