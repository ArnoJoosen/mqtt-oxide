use gpui::{App, Div, EmptyView, Stateful, div, prelude::*};
use gpui_component::ActiveTheme;

use super::scale::rem;

// Identifies a topic-panel resize gesture.
pub(super) struct ResizeTopicTree;

// Identifies an activity-panel resize gesture.
pub(super) struct ResizeActivity;

/// Width of the drag handle, at 100% UI scale.
pub(super) const WIDTH: f32 = 7.0;

fn handle(id: &'static str, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .w(rem(WIDTH))
        .h_full()
        .flex_shrink_0()
        .cursor_col_resize()
        .bg(cx.theme().border)
        .hover(|style| style.bg(cx.theme().drag_border))
}

/// Handle between the topic tree and the inspector.
pub(super) fn render(cx: &App) -> impl IntoElement {
    handle("topic-tree-splitter", cx).on_drag(ResizeTopicTree, |_, _, _, cx| cx.new(|_| EmptyView))
}

/// Handle between the inspector and the activity panel.
pub(super) fn render_activity(cx: &App) -> impl IntoElement {
    handle("activity-splitter", cx).on_drag(ResizeActivity, |_, _, _, cx| cx.new(|_| EmptyView))
}
