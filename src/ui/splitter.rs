use gpui::{App, EmptyView, div, prelude::*};
use gpui_component::ActiveTheme;

use super::scale::rem;

// Identifies a topic-panel resize gesture.
pub(super) struct ResizeTopicTree;

/// Width of the drag handle, at 100% UI scale.
pub(super) const WIDTH: f32 = 7.0;

pub(super) fn render(cx: &App) -> impl IntoElement {
    div()
        .id("topic-tree-splitter")
        .w(rem(WIDTH))
        .h_full()
        .flex_shrink_0()
        .cursor_col_resize()
        .bg(cx.theme().border)
        .hover(|style| style.bg(cx.theme().drag_border))
        .on_drag(ResizeTopicTree, |_, _, _, cx| cx.new(|_| EmptyView))
}
