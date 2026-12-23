//! Minimize, maximize and close buttons, for desktops that leave the title bar to the app.
//! The desktop decides which buttons there are and on which side.

use gpui::{App, MouseButton, Pixels, Window, WindowButton, div, prelude::*, px};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable};

use super::{
    header,
    scale::rem,
    style::{WINDOW_BUTTON, WINDOW_BUTTON_GAP},
};

/// The buttons left and right of the bar. Both are empty if the desktop draws a title bar.
fn sides(window: &Window, cx: &App) -> [Vec<WindowButton>; 2] {
    if !header::draws_title_bar(window) {
        return [Vec::new(), Vec::new()];
    }
    let supported = window.window_controls();
    let shown = |button: &WindowButton| match button {
        WindowButton::Minimize => supported.minimize,
        WindowButton::Maximize => supported.maximize,
        WindowButton::Close => true,
    };
    let (left, right) = match cx.button_layout() {
        Some(layout) => (
            layout.left.into_iter().flatten().collect(),
            layout.right.into_iter().flatten().collect(),
        ),
        None => (
            Vec::new(),
            vec![
                WindowButton::Minimize,
                WindowButton::Maximize,
                WindowButton::Close,
            ],
        ),
    };
    [left, right].map(|side: Vec<_>| side.into_iter().filter(shown).collect())
}

/// Width of all buttons together, with the space around them.
pub(super) fn width(window: &Window, cx: &App) -> Pixels {
    sides(window, cx)
        .iter()
        .filter(|side| !side.is_empty())
        .map(|side| {
            let size = side.len() as f32 * (WINDOW_BUTTON + WINDOW_BUTTON_GAP) + WINDOW_BUTTON_GAP;
            rem(size).to_pixels(window.rem_size())
        })
        .fold(px(0.0), |sum, side| sum + side)
}

/// The button groups for the left and right end of the bar.
pub(super) fn render(window: &Window, cx: &App) -> [Option<impl IntoElement + use<>>; 2] {
    sides(window, cx).map(|side| {
        (!side.is_empty()).then(|| {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(rem(WINDOW_BUTTON_GAP))
                .px(rem(WINDOW_BUTTON_GAP))
                .children(side.into_iter().map(|kind| button(kind, window, cx)))
        })
    })
}

fn button(kind: WindowButton, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let (id, icon) = match kind {
        WindowButton::Minimize => ("window-minimize", IconName::WindowMinimize),
        WindowButton::Maximize if window.is_maximized() => {
            ("window-maximize", IconName::WindowRestore)
        }
        WindowButton::Maximize => ("window-maximize", IconName::WindowMaximize),
        WindowButton::Close => ("window-close", IconName::WindowClose),
    };
    let theme = cx.theme();
    let (hover, pressed) = (theme.secondary_hover, theme.secondary_active);
    div()
        .id(id)
        .debug_selector(move || id.into())
        .size(rem(WINDOW_BUTTON))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded_full()
        .text_color(theme.foreground)
        .hover(|style| style.bg(hover))
        .active(|style| style.bg(pressed))
        // Without this, a drag from the button would move the window.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            match kind {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                WindowButton::Close => window.remove_window(),
            }
        })
        .child(Icon::new(icon).small())
}
