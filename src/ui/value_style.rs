use gpui::{Hsla, rgb};

use crate::json::JsonKind;

pub(super) fn type_color(kind: JsonKind) -> Hsla {
    rgb(match kind {
        JsonKind::Object | JsonKind::Array => 0xa1a1aa,
        JsonKind::String => 0x86efac,
        JsonKind::Integer | JsonKind::Float => 0x93c5fd,
        JsonKind::Boolean => 0xc4b5fd,
        JsonKind::Null => 0xfca5a5,
    })
    .into()
}
