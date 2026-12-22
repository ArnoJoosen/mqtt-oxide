use gpui::{App, EmptyView, div, prelude::*};
use gpui_component::ActiveTheme;

use super::{scale::rem, style};

// Identifies a topic-panel resize gesture.
pub(super) struct ResizeTopicTree;

// Identifies an activity-panel resize gesture.
pub(super) struct ResizeActivity;

/// A thin line with a wider invisible area on top of it, so it is easy to grab.
fn handle<T: 'static>(id: &'static str, gesture: T, cx: &App) -> impl IntoElement + use<T> {
    let grab_width = style::SPLITTER_GRAB_WIDTH.max(style::SPLITTER_WIDTH);
    let grab_area = div()
        .id(id)
        .debug_selector(|| id.into())
        .group(id)
        .absolute()
        .top_0()
        .bottom_0()
        .left(rem((style::SPLITTER_WIDTH - grab_width) / 2.0))
        .w(rem(grab_width))
        .flex()
        .justify_center()
        .occlude()
        .cursor_col_resize()
        .on_drag(gesture, |_, _, _, cx| cx.new(|_| EmptyView))
        .child(
            div()
                .w(rem(style::SPLITTER_WIDTH))
                .h_full()
                .bg(cx.theme().border)
                .group_hover(id, |style| style.bg(cx.theme().drag_border)),
        );
    div()
        .relative()
        .w(rem(style::SPLITTER_WIDTH))
        .h_full()
        .flex_shrink_0()
        // Drawn after the panels, which would otherwise cover the grab area.
        .child(gpui::deferred(grab_area))
}

/// Handle between the topic tree and the inspector.
pub(super) fn render(cx: &App) -> impl IntoElement + use<> {
    handle("topic-tree-splitter", ResizeTopicTree, cx)
}

/// Handle between the inspector and the activity panel.
pub(super) fn render_activity(cx: &App) -> impl IntoElement + use<> {
    handle("activity-splitter", ResizeActivity, cx)
}
