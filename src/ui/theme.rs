//! Light/dark mode and theme selection.
//!
//! The mode can follow the operating system (macOS, Windows and Linux all report it through
//! the window appearance) or be forced. Themes come from gpui-component's built-in pair,
//! the bundled set in `themes/bundled.json`, and any `*.json` theme files the user puts
//! in the `themes` folder of the configuration directory.

use std::rc::Rc;

use gpui::{App, WindowAppearance, px};
use gpui_component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};

use super::style::WINDOW_RADIUS;
use crate::{
    model::{Appearance, Settings},
    storage,
};

const BUNDLED_THEMES: &str = include_str!("themes/bundled.json");

/// Sets up gpui-component, registers the extra themes and applies the saved settings.
pub fn init(settings: &Settings, system: WindowAppearance, cx: &mut App) {
    gpui_component::init(cx);
    register_themes(cx);
    apply(settings, system, cx);
}

#[expect(
    clippy::print_stderr,
    reason = "a broken theme file must not stop the app, and there is no log file"
)]
fn register_themes(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    if let Err(error) = registry.load_themes_from_str(BUNDLED_THEMES) {
        eprintln!("Could not load bundled themes: {error:#}");
    }
    let Ok(directory) = storage::themes_dir() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    for path in files {
        let loaded = std::fs::read_to_string(&path)
            .map_err(anyhow::Error::from)
            .and_then(|content| registry.load_themes_from_str(&content));
        if let Err(error) = loaded {
            eprintln!("Ignoring theme file {}: {error:#}", path.display());
        }
    }
}

/// The mode to show for the given preference and operating-system appearance.
pub fn resolve_mode(appearance: Appearance, system: WindowAppearance) -> ThemeMode {
    match appearance {
        Appearance::System => ThemeMode::from(system),
        Appearance::Light => ThemeMode::Light,
        Appearance::Dark => ThemeMode::Dark,
    }
}

/// Applies the chosen mode and themes to the whole app.
pub fn apply(settings: &Settings, system: WindowAppearance, cx: &mut App) {
    let mode = resolve_mode(settings.appearance, system);
    let (light, dark) = {
        let registry = ThemeRegistry::global(cx);
        (
            pick(registry, settings.light_theme.as_deref(), ThemeMode::Light),
            pick(registry, settings.dark_theme.as_deref(), ThemeMode::Dark),
        )
    };
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::change(mode, None, cx);
    // gpui-component keeps the radius of the previous theme when the new one has none.
    Theme::update(cx, |theme| {
        let config = if mode.is_dark() {
            &theme.dark_theme
        } else {
            &theme.light_theme
        };
        theme.window_radius = px(config.window_radius.unwrap_or(WINDOW_RADIUS) as f32);
    });
}

/// The named theme if it exists for this mode, otherwise the built-in default.
fn pick(registry: &ThemeRegistry, name: Option<&str>, mode: ThemeMode) -> Rc<ThemeConfig> {
    name.and_then(|name| registry.themes().get(name))
        .filter(|theme| theme.mode == mode)
        .cloned()
        .unwrap_or_else(|| match mode {
            ThemeMode::Light => registry.default_light_theme().clone(),
            ThemeMode::Dark => registry.default_dark_theme().clone(),
        })
}

/// Names of the themes available for a mode, sorted.
pub fn available(mode: ThemeMode, cx: &App) -> Vec<String> {
    ThemeRegistry::global(cx)
        .sorted_themes()
        .into_iter()
        .filter(|theme| theme.mode == mode)
        .map(|theme| theme.name.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_component::ThemeSet;

    #[test]
    fn bundled_themes_parse_and_cover_both_modes() {
        let set: ThemeSet = serde_json::from_str(BUNDLED_THEMES).expect("bundled themes parse");
        assert!(set.themes.iter().any(|theme| theme.mode.is_dark()));
        assert!(set.themes.iter().any(|theme| !theme.mode.is_dark()));
        let mut names: Vec<_> = set.themes.iter().map(|theme| theme.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), set.themes.len(), "theme names are unique");
    }

    #[test]
    fn system_appearance_is_followed_only_in_system_mode() {
        assert!(resolve_mode(Appearance::System, WindowAppearance::Dark).is_dark());
        assert!(!resolve_mode(Appearance::System, WindowAppearance::Light).is_dark());
        assert!(resolve_mode(Appearance::Dark, WindowAppearance::Light).is_dark());
        assert!(!resolve_mode(Appearance::Light, WindowAppearance::Dark).is_dark());
    }

    #[gpui::test]
    fn an_unknown_theme_or_one_for_the_other_mode_falls_back(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            init(&Settings::default(), WindowAppearance::Light, cx);
            let registry = ThemeRegistry::global(cx);
            let standard = registry.default_light_theme().name.clone();
            let dark = available(ThemeMode::Dark, cx).pop().unwrap();
            for name in [None, Some("No such theme"), Some(dark.as_str())] {
                assert_eq!(pick(registry, name, ThemeMode::Light).name, standard);
            }
            let light = available(ThemeMode::Light, cx).pop().unwrap();
            assert_eq!(pick(registry, Some(&light), ThemeMode::Light).name, light);
        });
    }

    #[gpui::test]
    fn theme_files_of_the_user_are_added_and_broken_ones_skipped(cx: &mut gpui::TestAppContext) {
        let mut set: serde_json::Value = serde_json::from_str(BUNDLED_THEMES).unwrap();
        let mut theme = set["themes"][0].take();
        theme["name"] = "Mine".into();
        theme["mode"] = "dark".into();
        set["themes"] = vec![theme].into();
        let directory = storage::themes_dir().unwrap();
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("broken.json"), "{").unwrap();
        std::fs::write(directory.join("mine.json"), set.to_string()).unwrap();
        std::fs::write(directory.join("notes.txt"), "not a theme").unwrap();
        cx.update(|cx| {
            init(&Settings::default(), WindowAppearance::Dark, cx);
            assert!(available(ThemeMode::Dark, cx).contains(&"Mine".to_owned()));
        });
    }
}
