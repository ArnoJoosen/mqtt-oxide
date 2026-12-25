//! Works out which tabs fit in the top bar, from the window width and the real width of
//! everything else in the bar.
//!
//! The sums below repeat the paddings and gaps used in `header.rs` and `tabs.rs`. A test in
//! `header.rs` compares them with the drawn layout, so it fails when the two drift apart.

use gpui::{App, Pixels, Window, px};

use super::{
    header,
    scale::{content_width, rem},
    style, window_buttons,
};
use crate::model::ConnectionState;

/// Gap between tabs, and between the tabs and the buttons after them (`gap_1`).
const TAB_GAP: f32 = 4.0;
/// Width of a small icon button: menu and "+".
const ICON_BUTTON: f32 = 24.0;
/// Padding of a small button with a label, both sides together.
const BUTTON_PADDING: f32 = 16.0;

/// Tab positions shown in the bar, and those listed under the arrow button.
#[derive(Debug, PartialEq)]
pub(super) struct TabSplit {
    pub visible: Vec<usize>,
    pub hidden: Vec<usize>,
}

/// Decides which tabs to show. `names` are the tab titles in order.
pub(super) fn split(names: &[String], active: usize, window: &Window, cx: &App) -> TabSplit {
    let widths: Vec<Pixels> = names.iter().map(|name| tab_width(name, window)).collect();
    let bar = content_width(window);
    // Bar padding, menu button and its gap, gap before the status, "+" and its gap.
    let fixed = scaled(
        16.0 + ICON_BUTTON + 8.0 + 16.0 + TAB_GAP + ICON_BUTTON,
        window,
    );
    let room = bar
        - fixed
        - widest_status(window)
        - window_buttons::width(window, cx)
        - drag_space(window);
    fit(
        &widths,
        active,
        room,
        scaled(TAB_GAP, window),
        arrow_width(names.len(), window) + scaled(TAB_GAP, window),
    )
}

/// Shows tabs from the first one on for as long as they fit. The selected tab is always
/// shown. `arrow` is the room the arrow button takes once something is hidden.
fn fit(widths: &[Pixels], active: usize, room: Pixels, gap: Pixels, arrow: Pixels) -> TabSplit {
    // Every tab counts one gap; the first one has none, hence the extra gap in the room.
    let total = widths.iter().fold(px(0.0), |sum, &width| sum + width + gap);
    if total <= room + gap {
        return TabSplit {
            visible: (0..widths.len()).collect(),
            hidden: Vec::new(),
        };
    }
    let mut left = room + gap - arrow - widths.get(active).map_or(px(0.0), |&width| width + gap);
    let mut full = false;
    let (mut visible, mut hidden) = (Vec::new(), Vec::new());
    for (index, &width) in widths.iter().enumerate() {
        if index != active {
            left -= width + gap;
            full |= left < px(0.0);
        }
        if index == active || !full {
            visible.push(index);
        } else {
            hidden.push(index);
        }
    }
    TabSplit { visible, hidden }
}

/// Width of one tab: padding, avatar, name, status dot and close button.
pub(super) fn tab_width(name: &str, window: &Window) -> Pixels {
    let close_button = 20.0;
    let fixed =
        8.0 + style::AVATAR_SMALL + 8.0 + 8.0 + style::STATUS_DOT + 8.0 + close_button + 4.0;
    (scaled(fixed, window) + text_width(name, window)).min(scaled(style::TAB_MAX_WIDTH, window))
}

/// Width of the arrow button that shows how many tabs are hidden.
pub(super) fn arrow_width(count: usize, window: &Window) -> Pixels {
    let (icon, gap) = (14.0, 4.0);
    scaled(BUTTON_PADDING + icon + gap, window) + text_width(&count.to_string(), window)
}

/// Width of the status and connect button for one state.
pub(super) fn status_width(state: &ConnectionState, window: &Window) -> Pixels {
    scaled(style::STATUS_DOT + 8.0 + 12.0 + BUTTON_PADDING, window)
        + text_width(state.label(), window)
        + text_width(header::connect_label(state), window)
}

/// Space that tabs leave free to move the window by, when the bar is the title bar.
pub(super) fn drag_space(window: &Window) -> Pixels {
    if header::draws_title_bar(window) {
        scaled(style::DRAG_SPACE, window)
    } else {
        px(0.0)
    }
}

/// The widest the status can get. Using this instead of the current state keeps tabs from
/// jumping in and out of the bar when a connection drops or comes back.
fn widest_status(window: &Window) -> Pixels {
    [
        ConnectionState::Disconnected,
        ConnectionState::Connecting,
        ConnectionState::Subscribing,
        ConnectionState::Connected {
            system_topics: true,
        },
        ConnectionState::Reconnecting(String::new()),
        ConnectionState::Failed(String::new()),
    ]
    .iter()
    .map(|state| status_width(state, window))
    .fold(px(0.0), Pixels::max)
}

fn scaled(size: f32, window: &Window) -> Pixels {
    rem(size).to_pixels(window.rem_size())
}

/// Width of a line of `text_sm` text in the current font.
fn text_width(text: &str, window: &Window) -> Pixels {
    let text = text.replace(['\n', '\r'], " ");
    let run = window.text_style().to_run(text.len());
    window
        .text_system()
        .shape_line(text.into(), scaled(14.0, window), &[run], None)
        .width
        .ceil()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fitted(widths: &[f32], active: usize, room: f32) -> (Vec<usize>, Vec<usize>) {
        let widths: Vec<_> = widths.iter().map(|&width| px(width)).collect();
        let split = fit(&widths, active, px(room), px(4.0), px(44.0));
        (split.visible, split.hidden)
    }

    #[test]
    fn all_tabs_are_shown_when_they_fit_exactly() {
        assert_eq!(fitted(&[100.0; 3], 0, 308.0), (vec![0, 1, 2], vec![]));
        assert_eq!(fitted(&[100.0; 3], 0, 307.0), (vec![0, 1], vec![2]));
        assert_eq!(fitted(&[], 0, 100.0), (vec![], vec![]));
    }

    #[test]
    fn short_names_leave_room_for_more_tabs() {
        assert_eq!(fitted(&[80.0; 8], 0, 500.0).0.len(), 5);
        assert_eq!(fitted(&[180.0; 8], 0, 500.0).0.len(), 2);
    }

    #[test]
    fn the_selected_tab_is_always_shown() {
        assert_eq!(fitted(&[100.0; 5], 4, 360.0), (vec![0, 1, 4], vec![2, 3]));
        assert_eq!(fitted(&[100.0; 3], 1, 20.0), (vec![1], vec![0, 2]));
    }
}
