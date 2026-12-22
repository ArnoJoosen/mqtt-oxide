//! A strip showing when messages arrived on the selected topic, one bar per message.
//! Only arrival times are kept (no payloads), so it costs very little memory.

use std::collections::VecDeque;

use gpui::{Context, div, prelude::*, relative};
use gpui_component::ActiveTheme;

use super::style::{self, StyleExt};
use super::{MqttOxide, scale::rem};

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

/// Position of each arrival along the strip, from 0.0 (a full window ago) to 1.0 (now).
/// The strip always covers the last `window_ms`, so bars drift left as time passes and
/// disappear once they are older than the window.
fn positions(arrivals: &VecDeque<u64>, now: u64, window_ms: u64) -> Vec<f32> {
    let window = window_ms.max(1);
    let start = now.saturating_sub(window);
    arrivals
        .iter()
        .filter(|&&at| at >= start)
        .map(|&at| ((at - start) as f32 / window as f32).min(1.0))
        .collect()
}

pub(super) fn render(
    arrivals: &VecDeque<u64>,
    now: u64,
    window_ms: u64,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement {
    let window_ms = crate::topics::covered_window(arrivals.front().copied(), now, window_ms);
    let last = arrivals.back().copied().unwrap_or(now);
    let positions = positions(arrivals, now, window_ms);
    let newest = positions.len().saturating_sub(1);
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
                    positions.len(),
                    ago_label(now.saturating_sub(last))
                )),
        )
        .child(
            div()
                .relative()
                .h(rem(style::CONTROL_HEIGHT))
                .w_full()
                .rounded_control()
                .bg(cx.theme().muted)
                .overflow_hidden()
                .children(positions.into_iter().enumerate().map(|(index, position)| {
                    div()
                        .absolute()
                        .top(rem(style::ARRIVAL_BAR_INSET))
                        .bottom(rem(style::ARRIVAL_BAR_INSET))
                        .left(relative(position * 0.985))
                        .w(rem(style::ARRIVAL_BAR_WIDTH))
                        .bg(if index == newest { newest_bar } else { bar })
                })),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_caption()
                .text_color(muted)
                .child(format!("{} ago", duration_label(window_ms)))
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
    fn strip_covers_a_fixed_window_ending_now() {
        let arrivals = VecDeque::from([10_000, 20_000, 30_000]);
        // 20 s window ending at 30 s: the 10 s arrival is at the left edge.
        assert_eq!(positions(&arrivals, 30_000, 20_000), vec![0.0, 0.5, 1.0]);
        // Ten quiet seconds later the same bars have moved left, and the oldest has left.
        let later = positions(&arrivals, 40_000, 20_000);
        assert_eq!(later, vec![0.0, 0.5]);
        assert!(positions(&VecDeque::new(), 1, 1_000).is_empty());
    }
}
