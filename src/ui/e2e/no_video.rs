//! Videos are only made on Linux. Elsewhere these do nothing.

use gpui::{Pixels, Point, TestAppContext, VisualTestContext};

pub fn prepare(_: &mut TestAppContext) {}

pub fn show(_: &mut VisualTestContext, _: &str) {}

pub fn move_mouse(_: &mut VisualTestContext, _: Point<Pixels>, _: &str) {}

pub fn glance(_: &mut VisualTestContext, _: &str) {}

pub fn recording() -> bool {
    false
}
