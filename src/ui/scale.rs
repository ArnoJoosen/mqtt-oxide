//! Sizes are written in `rem` so text, buttons and panels scale together. GPUI works in
//! logical pixels and already applies the operating system's display scale factor
//! (for example 150% on Windows or a Retina display on macOS), so no scale setting is
//! needed inside the app.

use gpui::{Edges, Pixels, Rems, Window, px, rems};

/// Size of one rem in logical pixels at the default text size.
const BASE_REM_PX: f32 = 16.0;

/// A size given in logical pixels, expressed in rems.
pub(super) fn rem(pixels: f32) -> Rems {
    rems(pixels / BASE_REM_PX)
}

/// Width the app can draw in. On Linux desktops without system window frames (such as GNOME
/// on Wayland) gpui-component draws the frame itself, inside the window's own size.
pub(super) fn content_width(window: &Window) -> Pixels {
    width_inside_frame(
        window.viewport_size().width,
        gpui_component::window_paddings(window),
    )
}

/// `shadow` is the space around the drawn frame. Sides that touch the screen edge have none,
/// and no border line either.
fn width_inside_frame(window_width: Pixels, shadow: Edges<Pixels>) -> Pixels {
    let border = |side: Pixels| if side > px(0.0) { px(1.0) } else { px(0.0) };
    let frame = shadow.left + border(shadow.left) + shadow.right + border(shadow.right);
    (window_width - frame).max(px(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_drawn_by_the_app_takes_width() {
        let mut shadow = Edges::all(px(0.0));
        assert_eq!(width_inside_frame(px(900.0), shadow), px(900.0));
        shadow.left = px(20.0);
        assert_eq!(width_inside_frame(px(900.0), shadow), px(879.0));
        shadow.right = px(20.0);
        assert_eq!(width_inside_frame(px(900.0), shadow), px(858.0));
    }
}
