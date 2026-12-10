use gpui::{EmptyView, div, prelude::*, px, rgb};

// Identifies a topic-panel resize gesture.
pub(super) struct ResizeTopicTree;

pub(super) fn render() -> impl IntoElement {
    div()
        .id("topic-tree-splitter")
        .w(px(7.0))
        .h_full()
        .flex_shrink_0()
        .cursor_col_resize()
        .bg(rgb(0x18181b))
        .hover(|style| style.bg(rgb(0x52525b)))
        .on_drag(ResizeTopicTree, |_, _, _, cx| cx.new(|_| EmptyView))
}
