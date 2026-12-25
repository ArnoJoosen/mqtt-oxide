//! Shared look of the app: named sizes plus small helpers for the repeated styling patterns
//! (dividers, borders, corner radii, text sizes). Change a value here and it changes
//! everywhere. Colours always come from the active theme, never from this file.
//!
//! All sizes are logical pixels that go through [`rem`], so they follow the OS display scale.

use gpui::{App, Corners, Pixels, Styled};
use gpui_component::ActiveTheme;

use super::scale::rem;

// Text sizes. Body text uses gpui's own `text_sm` (14) and `text_xs` (12).
pub(super) const TEXT_CAPTION: f32 = 10.0;
pub(super) const TEXT_HEADING: f32 = 16.0;
pub(super) const TEXT_TITLE: f32 = 18.0;
pub(super) const TEXT_DIALOG_TITLE: f32 = 20.0;
pub(super) const TEXT_DISPLAY: f32 = 22.0;

// Component sizes.
/// Height of the top bar.
pub(super) const BAR_HEIGHT: f32 = 40.0;
/// Free space kept beside the tabs to move the window by, when the top bar is the title bar.
pub(super) const DRAG_SPACE: f32 = 80.0;
/// Diameter of the round minimize, maximize and close buttons.
pub(super) const WINDOW_BUTTON: f32 = 24.0;
/// Space between and around those buttons.
pub(super) const WINDOW_BUTTON_GAP: f32 = 8.0;
/// Corner radius of a window without a desktop title bar, unless the theme file has its own
/// `window.radius`.
pub(super) const WINDOW_RADIUS: usize = 10;
/// Height of tabs, timeline strip and other single-line controls.
pub(super) const CONTROL_HEIGHT: f32 = 28.0;
/// Height of a row in the topic tree.
pub(super) const TREE_ROW_HEIGHT: f32 = 30.0;
/// Diameter of the connection status dot.
pub(super) const STATUS_DOT: f32 = 8.0;
/// Width of a tab at most; a longer name is cut off.
pub(super) const TAB_MAX_WIDTH: f32 = 200.0;
/// Height of the value graph.
pub(super) const PLOT_HEIGHT: f32 = 150.0;

// Movable borders between the panels.
/// Width of the visible line.
pub(super) const SPLITTER_WIDTH: f32 = 3.0;
/// Width of the area the mouse can grab, centred on the line.
pub(super) const SPLITTER_GRAB_WIDTH: f32 = 9.0;

// Panel widths, as a share of the window width (0.0 to 1.0).
pub(super) const TREE_DEFAULT_RATIO: f32 = 0.28;
pub(super) const TREE_MIN_RATIO: f32 = 0.2;
/// Widest the topic tree can be dragged while the activity panel is hidden.
pub(super) const TREE_MAX_RATIO: f32 = 0.8;
/// Widest the topic tree can always be dragged while the activity panel is open.
pub(super) const TREE_MAX_RATIO_WITH_ACTIVITY: f32 = 0.3;
pub(super) const ACTIVITY_DEFAULT_RATIO: f32 = 0.25;
pub(super) const ACTIVITY_MIN_RATIO: f32 = 0.15;
pub(super) const ACTIVITY_MAX_RATIO: f32 = 0.5;
/// Height of the publish form, as a share of the message inspector's height.
pub(super) const PUBLISH_DEFAULT_RATIO: f32 = 0.45;
pub(super) const PUBLISH_MIN_RATIO: f32 = 0.25;
pub(super) const PUBLISH_MAX_RATIO: f32 = 0.8;
/// The form scrolls rather than making the message box lower than this.
pub(super) const PUBLISH_MESSAGE_MIN_HEIGHT: f32 = 56.0;
/// Topic tree and activity panel together; the message inspector gets the rest.
pub(super) const SIDE_PANELS_MAX_RATIO: f32 = 0.7;

// Avatars.
pub(super) const AVATAR_SMALL: f32 = 16.0;
pub(super) const AVATAR_MEDIUM: f32 = 22.0;
pub(super) const AVATAR_LARGE: f32 = 28.0;
/// Space around the avatar pattern, as a share of its size.
pub(super) const AVATAR_PADDING_RATIO: f32 = 0.12;

// Dropdown menus.
/// Distance from the top of a toolbar button to its dropdown.
pub(super) const MENU_TOP: f32 = 30.0;
pub(super) const MENU_MAX_HEIGHT: f32 = 360.0;
pub(super) const SETTINGS_MENU_WIDTH: f32 = 130.0;
pub(super) const THEME_MENU_WIDTH: f32 = 150.0;
pub(super) const QUICK_MENU_WIDTH: f32 = 220.0;
/// Column that holds the tick in front of a menu entry.
pub(super) const MENU_TICK_WIDTH: f32 = 12.0;

// Topic tree, JSON view and collapsible sections.
/// Space before a top-level topic.
pub(super) const TREE_PADDING: f32 = 8.0;
/// Extra space per topic level.
pub(super) const TREE_INDENT: f32 = 8.0;
/// Extra space per JSON level.
pub(super) const JSON_INDENT: f32 = 16.0;
/// Columns that hold the open/closed arrow.
pub(super) const TREE_ARROW_WIDTH: f32 = 16.0;
pub(super) const JSON_ARROW_WIDTH: f32 = 14.0;
pub(super) const SECTION_ARROW_WIDTH: f32 = 12.0;

// Message arrival strip.
pub(super) const ARRIVAL_BAR_WIDTH: f32 = 2.0;
/// Space above and below each bar.
pub(super) const ARRIVAL_BAR_INSET: f32 = 3.0;

/// Strength of the background tint of error and warning banners.
pub(super) const BANNER_TINT: f32 = 0.15;

/// Colour behind a pop-up: black, see-through (red, green, blue, opacity).
pub(super) const BACKDROP: u32 = 0x0000_00a0;
// Dialogs and pages.
/// Width of a dialog or page in a small window, as a share of the window width.
pub(super) const DIALOG_WIDTH_RATIO: f32 = 0.9;
pub(super) const DIALOG_MAX_HEIGHT_RATIO: f32 = 0.85;
pub(super) const WELCOME_MAX_WIDTH: f32 = 360.0;
/// Logo on the start page.
pub(super) const WELCOME_LOGO: f32 = 48.0;
pub(super) const WELCOME_LIST_MAX_HEIGHT: f32 = 320.0;
/// Width of the label column in the profile editor.
pub(super) const EDITOR_LABEL_WIDTH: f32 = 112.0;
pub(super) const MANAGER_MAX_WIDTH: f32 = 460.0;
/// Fits the longest lines of the license texts.
pub(super) const LICENSES_MAX_WIDTH: f32 = 850.0;
pub(super) const LICENSES_ROW_HEIGHT: f32 = 16.0;
pub(super) const EDITOR_WIDTH: f32 = 680.0;
/// Below this window width the profile editor stacks its fields.
pub(super) const EDITOR_COMPACT_BELOW: f32 = 420.0;
pub(super) const MANAGER_TOP_OFFSET: f32 = 56.0;
pub(super) const WELCOME_TOP_OFFSET: f32 = 64.0;

/// Styling helpers for any gpui element.
pub(super) trait StyleExt: Styled + Sized {
    /// A one-pixel line along the top edge.
    fn divider_top(self, cx: &App) -> Self {
        self.border_t_1().border_color(cx.theme().border)
    }

    fn divider_bottom(self, cx: &App) -> Self {
        self.border_b_1().border_color(cx.theme().border)
    }

    fn divider_right(self, cx: &App) -> Self {
        self.border_r_1().border_color(cx.theme().border)
    }

    /// A one-pixel outline on all sides.
    fn outline(self, cx: &App) -> Self {
        self.border_1().border_color(cx.theme().border)
    }

    /// Corner radius of buttons, rows, tabs and small panels.
    fn rounded_control(self) -> Self {
        self.rounded_md()
    }

    /// Corner radius of dialogs.
    fn rounded_surface(self) -> Self {
        self.rounded_lg()
    }

    /// Shadow of anything that floats above the page: menus and dialogs.
    fn floating_shadow(self) -> Self {
        self.shadow_lg()
    }

    /// Follows the corners of the window, which are only round if the app draws its frame.
    fn rounded_window(self, corners: Corners<Pixels>) -> Self {
        self.rounded_tl(corners.top_left)
            .rounded_tr(corners.top_right)
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
    }

    fn text_caption(self) -> Self {
        self.text_size(rem(TEXT_CAPTION))
    }

    fn text_heading(self) -> Self {
        self.text_size(rem(TEXT_HEADING))
    }

    fn text_title(self) -> Self {
        self.text_size(rem(TEXT_TITLE))
    }
}

impl<T: Styled> StyleExt for T {}
