//! Sizes are written in `rem` so text, buttons and panels scale together. GPUI works in
//! logical pixels and already applies the operating system's display scale factor
//! (for example 150% on Windows or a Retina display on macOS), so no scale setting is
//! needed inside the app.

use gpui::{Rems, rems};

/// Size of one rem in logical pixels at the default text size.
const BASE_REM_PX: f32 = 16.0;

/// A size given in logical pixels, expressed in rems.
pub(super) fn rem(pixels: f32) -> Rems {
    rems(pixels / BASE_REM_PX)
}
