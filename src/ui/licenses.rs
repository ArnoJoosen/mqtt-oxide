//! Pop-up with our license and those of all libraries, which most of them require us to show.

use std::{ops::Range, path::PathBuf};

use gpui::{
    Context, FocusHandle, KeyDownEvent, ListHorizontalSizingBehavior, SharedString,
    UniformListScrollHandle, Window, div, prelude::*, relative, uniform_list,
};
use gpui_component::{
    ActiveTheme, IconName, Sizable,
    button::{Button, ButtonVariants},
    scroll::ScrollableElement,
};

use super::style::{self, StyleExt};
use super::{MqttOxide, header, scale::rem};

/// Made by `packaging/licenses/update.sh`.
const TEXT: &str = include_str!("../../packaging/licenses/LICENSES.txt");
/// Longer lines are split. Most license texts are already narrower than this.
const MAX_LINE_LENGTH: usize = 110;

/// What the open pop-up needs. Gone when it closes.
pub(super) struct Licenses {
    lines: Vec<SharedString>,
    longest: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    /// Where a copy was saved, or why that failed.
    pub(super) saved: Option<Result<String, String>>,
}

impl MqttOxide {
    pub(super) fn open_licenses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus();
        let lines: Vec<SharedString> = TEXT.lines().flat_map(wrap).map(Into::into).collect();
        let longest = (0..lines.len()).max_by_key(|&index| lines.get(index).map(|line| line.len()));
        // Otherwise typing would still go to the publish form behind the pop-up.
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.licenses = Some(Licenses {
            lines,
            longest,
            scroll: UniformListScrollHandle::new(),
            focus,
            saved: None,
        });
        cx.notify();
    }

    /// Asks where to save a copy of the texts, and saves it there.
    fn save_licenses(cx: &Context<Self>) {
        let answer = cx.prompt_for_new_path(&save_folder(), Some("LICENSES.txt"));
        // Not stopped by closing the pop-up: the user may still be choosing a folder.
        cx.spawn(async move |this, cx| {
            let path = match answer.await {
                Ok(Ok(Some(path))) => Ok(path),
                Ok(Err(error)) => Err(format!("Could not ask where to save: {error:#}")),
                // The user cancelled.
                Ok(Ok(None)) | Err(_) => return,
            };
            this.update(cx, |this, cx| this.write_licenses(path, cx))
                .ok();
        })
        .detach();
    }

    /// Writes the texts to the chosen file, and shows how that went.
    pub(super) fn write_licenses(&mut self, path: Result<PathBuf, String>, cx: &mut Context<Self>) {
        let saved = path.and_then(|path| match std::fs::write(&path, TEXT) {
            Ok(()) => Ok(format!("Saved as {}", path.display())),
            Err(error) => Err(format!("Could not save {}: {error}", path.display())),
        });
        if let Some(licenses) = &mut self.licenses {
            licenses.saved = Some(saved);
            cx.notify();
        }
    }

    fn close_licenses(&mut self, cx: &mut Context<Self>) {
        self.licenses = None;
        cx.notify();
    }
}

/// The folder the save window starts in.
fn save_folder() -> PathBuf {
    directories::UserDirs::new().map_or_else(std::env::temp_dir, |folders| {
        let downloads = folders.download_dir().filter(|folder| folder.is_dir());
        downloads
            .unwrap_or_else(|| folders.home_dir())
            .to_path_buf()
    })
}

/// Splits a line between words, and keeps its indent. The list needs lines of one row each.
fn wrap(line: &str) -> Vec<String> {
    let line = line.replace('\t', "    ");
    if line.chars().count() <= MAX_LINE_LENGTH {
        return vec![line];
    }
    let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
    let mut rows = Vec::new();
    let mut row = indent.clone();
    for word in line.split_whitespace() {
        let empty = row.len() == indent.len();
        if !empty && row.chars().count() + 1 + word.chars().count() > MAX_LINE_LENGTH {
            rows.push(std::mem::replace(&mut row, indent.clone()));
        } else if !empty {
            row.push(' ');
        }
        row.push_str(word);
    }
    rows.push(row);
    rows
}

pub(super) fn render(
    licenses: &Licenses,
    window: &Window,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement + Styled + use<> {
    div()
        .id("licenses-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::rgba(style::BACKDROP))
        .children(header::popup_title_bar(window, cx))
        .child(
            div()
                .debug_selector(|| "licenses".into())
                .track_focus(&licenses.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_licenses(cx);
                    }
                }))
                .w(relative(style::DIALOG_WIDTH_RATIO))
                .max_w(rem(style::LICENSES_MAX_WIDTH))
                .h(relative(style::DIALOG_MAX_HEIGHT_RATIO))
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded_surface()
                .outline(cx)
                .bg(cx.theme().popover)
                .floating_shadow()
                .child(title_row(cx))
                .children(licenses.saved.clone().map(|saved| {
                    let (text, color) = match saved {
                        Ok(text) => (text, cx.theme().success),
                        Err(text) => (text, cx.theme().danger),
                    };
                    div()
                        .debug_selector(|| "licenses-saved".into())
                        .text_xs()
                        .text_color(color)
                        .child(text)
                }))
                .child(text(licenses, cx)),
        )
}

fn title_row(cx: &mut Context<MqttOxide>) -> impl IntoElement + use<> {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_1().text_title().child("Licenses"))
        .child(
            Button::new("save-licenses")
                .debug_selector(|| "licenses-save".into())
                .xsmall()
                .label("Save as…")
                .tooltip("Save all license texts as a text file")
                .on_click(cx.listener(|_, _, _, cx| MqttOxide::save_licenses(cx))),
        )
        .child(
            Button::new("close-licenses")
                .debug_selector(|| "licenses-close".into())
                .ghost()
                .xsmall()
                .icon(IconName::Close)
                .accessibility_label("Close")
                .tooltip("Close")
                .on_click(cx.listener(|this, _, _, cx| this.close_licenses(cx))),
        )
}

/// Only draws the lines on the screen: there are more than ten thousand.
fn text(licenses: &Licenses, cx: &mut Context<MqttOxide>) -> impl IntoElement + use<> {
    let list = uniform_list(
        "licenses-text",
        licenses.lines.len(),
        cx.processor(|this, range: Range<usize>, _, _| {
            let lines = this.licenses.iter().flat_map(|open| &open.lines);
            lines
                .enumerate()
                .skip(range.start)
                .take(range.len())
                .map(|(index, line)| {
                    div()
                        .debug_selector(|| format!("licenses-line:{index}"))
                        .h(rem(style::LICENSES_ROW_HEIGHT))
                        .whitespace_nowrap()
                        .child(line.clone())
                })
                .collect::<Vec<_>>()
        }),
    )
    .track_scroll(&licenses.scroll)
    // A small window scrolls sideways.
    .with_width_from_item(licenses.longest)
    .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
    .size_full();
    div()
        .debug_selector(|| "licenses-text".into())
        .relative()
        .flex_1()
        .min_h_0()
        .text_xs()
        .font_family("monospace")
        .child(list)
        .vertical_scrollbar(&licenses.scroll)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_split_between_words() {
        assert_eq!(wrap(""), [""]);
        assert_eq!(wrap("  a\tb"), ["  a    b"]);
        let long = format!("  {}", "word ".repeat(40));
        let rows = wrap(&long);
        assert!(rows.len() > 1);
        for row in &rows {
            assert!(row.starts_with("  word") && row.len() <= MAX_LINE_LENGTH);
        }
        let words = |text: &str| text.split_whitespace().count();
        assert_eq!(rows.iter().map(|row| words(row)).sum::<usize>(), 40);
        // A long address stays whole.
        let address = "x".repeat(MAX_LINE_LENGTH + 10);
        assert_eq!(wrap(&address), [address]);
    }

    #[test]
    fn the_app_the_icons_and_the_libraries_are_in_the_text() {
        for part in [
            include_str!("../../LICENSE").trim_end(),
            "Lucide icons",
            "- gpui-pre ",
            "- rumqttc ",
            "- rustls ",
            "- tokio ",
        ] {
            assert!(TEXT.contains(part), "{part}");
        }
    }
}
