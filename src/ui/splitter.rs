use gpui::{App, Axis, EmptyView, div, prelude::*};
use gpui_component::ActiveTheme;

use super::{scale::rem, style};

// Identifies a topic-panel resize gesture.
pub(super) struct ResizeTopicTree;

// Identifies an activity-panel resize gesture.
pub(super) struct ResizeActivity;

// Identifies a publish-form resize gesture.
pub(super) struct ResizePublish;

/// A thin line with a wider invisible area on top of it, so it is easy to grab.
/// `Axis::Horizontal` moves left and right, `Axis::Vertical` up and down.
fn handle<T: 'static>(
    id: &'static str,
    axis: Axis,
    gesture: T,
    cx: &App,
) -> impl IntoElement + use<T> {
    let sideways = axis == Axis::Horizontal;
    let line = rem(style::SPLITTER_WIDTH);
    let grab_width = style::SPLITTER_GRAB_WIDTH.max(style::SPLITTER_WIDTH);
    let offset = rem((style::SPLITTER_WIDTH - grab_width) / 2.0);
    let grab_area = div()
        .id(id)
        .debug_selector(|| id.into())
        .group(id)
        .absolute()
        .flex()
        .justify_center()
        .map(|area| {
            if sideways {
                area.top_0()
                    .bottom_0()
                    .left(offset)
                    .w(rem(grab_width))
                    .cursor_col_resize()
            } else {
                area.left_0()
                    .right_0()
                    .top(offset)
                    .h(rem(grab_width))
                    .flex_col()
                    .cursor_row_resize()
            }
        })
        .occlude()
        .on_drag(gesture, |_, _, _, cx| cx.new(|_| EmptyView))
        .child(
            div()
                .map(|bar| {
                    if sideways {
                        bar.w(line).h_full()
                    } else {
                        bar.h(line).w_full()
                    }
                })
                .bg(cx.theme().border)
                .group_hover(id, |style| style.bg(cx.theme().drag_border)),
        );
    div()
        .relative()
        .map(|spacer| {
            if sideways {
                spacer.w(line).h_full()
            } else {
                spacer.h(line).w_full()
            }
        })
        .flex_shrink_0()
        // Drawn after the panels, which would otherwise cover the grab area.
        .child(gpui::deferred(grab_area))
}

/// Handle between the topic tree and the inspector.
pub(super) fn render(cx: &App) -> impl IntoElement + use<> {
    handle("topic-tree-splitter", Axis::Horizontal, ResizeTopicTree, cx)
}

/// Handle between the inspector and the activity panel.
pub(super) fn render_activity(cx: &App) -> impl IntoElement + use<> {
    handle("activity-splitter", Axis::Horizontal, ResizeActivity, cx)
}

/// Handle between the inspector and the publish form below it.
pub(super) fn render_publish(cx: &App) -> impl IntoElement + use<> {
    handle("publish-splitter", Axis::Vertical, ResizePublish, cx)
}
