//! GitHub-style generated avatars: every connection gets a symmetric 5x5 pattern and a
//! colour derived from its id, so it is recognisable at a glance and never changes.

use gpui::{Hsla, div, hsla, prelude::*};
use gpui_component::ActiveTheme;
use uuid::Uuid;

use super::scale::rem;
use super::style::{self, StyleExt};

const GRID: usize = 5;

/// The pattern and hue (0.0-1.0) for an id. The left three columns come from the id and
/// are mirrored to the right, so the result is always left-right symmetric.
fn pattern(id: Uuid) -> ([[bool; GRID]; GRID], f32) {
    let bytes = id.as_bytes();
    let mut cells = [[false; GRID]; GRID];
    for row in 0..GRID {
        for column in 0..=GRID / 2 {
            let on = (bytes[row * 3 + column] & 1) == 1;
            cells[row][column] = on;
            cells[row][GRID - 1 - column] = on;
        }
    }
    // Avoid an empty avatar: light the centre column if nothing is set.
    if cells.iter().all(|row| row.iter().all(|cell| !cell)) {
        for row in &mut cells {
            row[GRID / 2] = true;
        }
    }
    let hue = f32::from(bytes[15]) / 255.0;
    (cells, hue)
}

/// A square avatar for a connection, `size` pixels at 100% scale.
pub(super) fn avatar(id: Uuid, size: f32, cx: &gpui::App) -> impl IntoElement {
    let (cells, hue) = pattern(id);
    let dark = cx.theme().is_dark();
    let color: Hsla = hsla(hue, 0.55, if dark { 0.62 } else { 0.45 }, 1.0);
    let background: Hsla = hsla(hue, 0.25, if dark { 0.16 } else { 0.92 }, 1.0);
    div()
        .size(rem(size))
        .flex_shrink_0()
        .p(rem(size * style::AVATAR_PADDING_RATIO))
        .rounded_control()
        .bg(background)
        .flex()
        .flex_col()
        .children(cells.map(|row| {
            div()
                .flex_1()
                .flex()
                .children(row.map(|on| div().flex_1().when(on, |cell| cell.bg(color))))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_are_stable_symmetric_and_never_empty() {
        let id = Uuid::new_v4();
        let (first, hue) = pattern(id);
        assert_eq!(pattern(id).0, first);
        assert!((0.0..=1.0).contains(&hue));
        for row in first {
            for column in 0..GRID {
                assert_eq!(row[column], row[GRID - 1 - column]);
            }
        }
        assert!(first.iter().flatten().any(|cell| *cell));
        let (empty, _) = pattern(Uuid::nil());
        assert!(empty.iter().flatten().any(|cell| *cell));
    }

    #[test]
    fn different_ids_usually_differ() {
        let patterns: std::collections::HashSet<_> = (0..20)
            .map(|_| {
                let (cells, _) = pattern(Uuid::new_v4());
                cells
            })
            .collect();
        assert!(patterns.len() > 10);
    }
}
