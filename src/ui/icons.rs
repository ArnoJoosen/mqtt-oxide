use gpui::{Context, PathBuilder, Window, canvas, div, point, prelude::*, px, rgb};

pub(super) fn trash() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let at = |x, y| point(bounds.left() + px(x), bounds.top() + px(y));
            let mut path = PathBuilder::stroke(px(1.5));
            // Lid and handle.
            path.move_to(at(2.0, 4.0));
            path.line_to(at(14.0, 4.0));
            path.move_to(at(6.0, 4.0));
            path.line_to(at(6.0, 2.0));
            path.line_to(at(10.0, 2.0));
            path.line_to(at(10.0, 4.0));
            // Bin and inner lines.
            path.move_to(at(4.0, 6.0));
            path.line_to(at(5.0, 14.0));
            path.line_to(at(11.0, 14.0));
            path.line_to(at(12.0, 6.0));
            path.move_to(at(6.5, 7.0));
            path.line_to(at(7.0, 11.5));
            path.move_to(at(9.5, 7.0));
            path.line_to(at(9.0, 11.5));
            if let Ok(path) = path.build() {
                window.paint_path(path, window.text_style().color);
            }
        },
    )
    .size(px(16.0))
}

pub(super) fn copy() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let at = |x, y| point(bounds.left() + px(x), bounds.top() + px(y));
            let mut path = PathBuilder::stroke(px(1.5));
            path.move_to(at(5.5, 5.5));
            path.line_to(at(13.5, 5.5));
            path.line_to(at(13.5, 13.5));
            path.line_to(at(5.5, 13.5));
            path.line_to(at(5.5, 5.5));
            path.move_to(at(10.5, 3.0));
            path.line_to(at(10.5, 2.5));
            path.line_to(at(2.5, 2.5));
            path.line_to(at(2.5, 10.5));
            path.line_to(at(3.0, 10.5));
            if let Ok(path) = path.build() {
                window.paint_path(path, window.text_style().color);
            }
        },
    )
    .size(px(16.0))
}

pub(super) struct Tooltip(pub &'static str);

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(0x3f3f46))
            .bg(rgb(0x27272a))
            .text_color(rgb(0xfafafa))
            .text_sm()
            .child(self.0)
    }
}
