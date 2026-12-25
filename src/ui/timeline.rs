//! A strip showing when messages arrived on the selected topic, a bar for each message.
//! Only arrival times are kept (no payloads), so it costs very little memory.

use std::collections::VecDeque;

use gpui::{Bounds, Context, Hsla, canvas, div, fill, point, prelude::*, px};
use gpui_component::ActiveTheme;

use super::style::{self, StyleExt};
use super::{MqttOxide, scale::rem};
use crate::config::HISTORY_SPANS_MS;

/// Formats an elapsed time such as "4s", "3m 12s" or "2h 5m".
pub(super) fn duration_label(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60),
    }
}

/// "just now", "4s ago", "3m 12s ago".
fn ago_label(ms: u64) -> String {
    if ms < 1000 {
        "just now".to_owned()
    } else {
        format!("{} ago", duration_label(ms))
    }
}

/// How much time to show for a history that starts at `oldest`. It grows in steps up to the
/// chosen window, so that a young history is not a small corner of it.
pub(super) fn span(oldest: Option<u64>, now: u64, window_ms: u64) -> u64 {
    let covered = crate::topics::covered_window(oldest, now, window_ms);
    HISTORY_SPANS_MS
        .into_iter()
        .find(|&span| span >= covered)
        .map_or(window_ms, |span| span.min(window_ms))
}

/// How many pixels each bar is away from "now", oldest first. Messages in the same pixel share
/// a bar. Pixels are counted from a fixed moment, so all bars move together and keep their
/// distances.
fn distances(arrivals: impl Iterator<Item = u64>, now: u64, span_ms: u64, width: u64) -> Vec<u64> {
    let pixel = |at: u64| at.saturating_mul(width) / span_ms.max(1);
    let mut distances: Vec<_> = arrivals
        .map(|at| pixel(now).saturating_sub(pixel(at)))
        .filter(|&distance| distance <= width)
        .collect();
    distances.dedup();
    distances
}

/// Draws the bars directly. An element per bar would make the window slow on a busy topic.
fn bars(arrivals: Vec<u64>, now: u64, span_ms: u64, bar: Hsla, newest: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |area, (), window, _| {
            let scale = window.scale_factor();
            let inset = rem(style::ARRIVAL_BAR_INSET).to_pixels(window.rem_size());
            let bar_width = rem(style::ARRIVAL_BAR_WIDTH).to_pixels(window.rem_size());
            // Whole pixels of the screen, so that every bar is equally sharp.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a width in pixels, never below zero"
            )]
            let width = (f32::from(area.size.width - bar_width) * scale).max(0.0) as u64;
            let distances = distances(arrivals.into_iter(), now, span_ms, width);
            let last = distances.len().saturating_sub(1);
            for (index, distance) in distances.into_iter().enumerate() {
                let right = area.right() - px(distance as f32 / scale);
                let bounds = Bounds::from_corners(
                    point(right - bar_width, area.top() + inset),
                    point(right, area.bottom() - inset),
                );
                window.paint_quad(fill(bounds, if index == last { newest } else { bar }));
            }
        },
    )
    .size_full()
}

pub(super) fn render(
    arrivals: &VecDeque<u64>,
    now: u64,
    window_ms: u64,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement {
    let span_ms = span(arrivals.front().copied(), now, window_ms);
    let last = arrivals.back().copied().unwrap_or(now);
    let start = now.saturating_sub(span_ms);
    let shown: Vec<_> = arrivals.iter().copied().filter(|&at| at >= start).collect();
    let count = shown.len();
    let theme = cx.theme();
    let (bar, newest_bar, muted) = (theme.primary, theme.success, theme.muted_foreground);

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
                .child("Message arrivals")
                .child(format!(
                    "{} shown · last {}",
                    count,
                    ago_label(now.saturating_sub(last))
                )),
        )
        .child(
            div()
                .debug_selector(|| "arrivals".into())
                .h(rem(style::CONTROL_HEIGHT))
                .w_full()
                .rounded_control()
                .bg(cx.theme().muted)
                .overflow_hidden()
                .child(bars(shown, now, span_ms, bar, newest_bar)),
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration_label(4_000), "4s");
        assert_eq!(duration_label(192_000), "3m 12s");
        assert_eq!(duration_label(7_500_000), "2h 5m");
    }

    #[test]
    fn labels_say_just_now_under_a_second() {
        assert_eq!(ago_label(400), "just now");
        assert_eq!(ago_label(4_000), "4s ago");
    }

    #[test]
    fn bars_move_left_together() {
        let arrivals = [10_000, 14_990, 20_000, 30_000];
        let at = |now| distances(arrivals.into_iter(), now, 20_000, 200);
        // 100 ms per pixel: the oldest is at the left edge.
        assert_eq!(at(30_000), [200, 151, 100, 0]);
        // Less than a pixel later nothing moves, a pixel later everything does.
        assert_eq!(at(30_099), [200, 151, 100, 0]);
        assert_eq!(at(30_100), [152, 101, 1]);
    }

    #[test]
    fn messages_in_the_same_pixel_share_a_bar() {
        let busy = (0..2_000).map(|index| 10_000 + index * 10);
        assert_eq!(distances(busy, 30_000, 20_000, 200).len(), 200);
        assert!(distances(std::iter::empty(), 1, 0, 200).is_empty());
    }

    #[test]
    fn the_scale_only_changes_in_steps() {
        let span = |now, window| span(Some(100_000), now, window);
        assert_eq!(span(101_000, 300_000), 10_000);
        assert_eq!(span(110_001, 300_000), 30_000);
        assert_eq!(span(130_000, 300_000), 30_000);
        assert_eq!(span(900_000, 300_000), 300_000);
        // A window from the settings file that is not one of the steps.
        assert_eq!(span(900_000, 45_000), 45_000);
        assert_eq!(span(99_000_000, 7_200_000), 7_200_000);
    }
}
