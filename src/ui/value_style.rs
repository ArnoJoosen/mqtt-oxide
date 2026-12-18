use gpui::Hsla;
use gpui_component::Theme;

use crate::json::JsonKind;

/// Colour for a JSON value type, taken from the active theme so it works in light and dark.
pub(super) fn type_color(kind: JsonKind, theme: &Theme) -> Hsla {
    match kind {
        JsonKind::Object | JsonKind::Array => theme.muted_foreground,
        JsonKind::String => theme.green,
        JsonKind::Integer | JsonKind::Float => theme.blue,
        JsonKind::Boolean => theme.magenta,
        JsonKind::Null => theme.red,
    }
}
