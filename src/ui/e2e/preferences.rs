use gpui::TestAppContext;
use gpui_component::ActiveTheme;

use super::{
    app::{TestApp, save_connections},
    broker::Broker,
};
use crate::{model::Appearance, storage};

#[gpui::test]
fn the_theme_is_kept_after_a_restart(cx: &mut TestAppContext) {
    let mut app = TestApp::start(cx);
    app.click("main-menu");
    app.click("menu:Theme");
    for (mode, dark) in [("menu:Light", false), ("menu:Dark", true)] {
        app.click(mode);
        assert_eq!(app.is_dark(), dark, "{mode}");
    }
    // Back to light, so that only the saved choice can make it dark again.
    cx.update(|cx| gpui_component::Theme::change(gpui_component::ThemeMode::Light, None, cx));
    TestApp::start(cx);
    assert!(cx.update(|cx| cx.theme().is_dark()));
}

#[gpui::test]
fn the_activity_panel_and_its_choices_are_kept(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/temp", "21.5");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home/temp", "21.5");
    assert!(!app.shows("history:15"));
    app.click("toggle-activity");
    app.click("history:15");
    app.click("value-graph");
    // The graph only has values from after it was switched on.
    for value in ["22", "23"] {
        broker.publish("home/temp", value);
        app.wait_for_message("home/temp", value);
    }
    let values = app.read(|view| {
        let explorer = &view.active().explorer;
        let node = &explorer.topics.nodes[explorer.selected.unwrap()];
        node.values
            .iter()
            .map(|(_, value)| *value)
            .collect::<Vec<_>>()
    });
    assert_eq!(values, [22.0, 23.0]);

    let settings = storage::load_settings();
    assert!(settings.show_activity && settings.plot_values);
    assert_eq!(settings.activity_window_ms(), 15 * 60_000);
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    assert!(app.shows("history:15"));
}

#[gpui::test]
fn a_chosen_theme_belongs_to_its_mode(cx: &mut TestAppContext) {
    let mut app = TestApp::start(cx);
    app.click("main-menu");
    app.click("menu:Theme");
    app.click("menu:Dark");
    let name = app.other_theme();
    app.click(&format!("menu:{name}"));
    assert_eq!(app.theme_name(), name);
    app.click("menu:Light");
    assert_ne!(app.theme_name(), name);
    app.click("menu:Dark");
    assert_eq!(app.theme_name(), name);
    assert_eq!(storage::load_settings().dark_theme, Some(name));
}

#[gpui::test]
fn a_failed_save_is_reported_and_the_choice_still_works(cx: &mut TestAppContext) {
    let mut app = TestApp::start(cx);
    storage::make_unwritable();
    app.click("main-menu");
    app.click("menu:Theme");
    app.click("menu:Dark");
    assert!(app.is_dark());
    let error = app.read(|view| view.settings_error.clone());
    assert!(error.unwrap().starts_with("Could not save settings"));
}

#[gpui::test]
fn an_error_stays_until_the_same_file_is_saved(cx: &mut TestAppContext) {
    let broker = Broker::start();
    save_connections(&[("Home", &broker)]);
    let mut app = TestApp::start(cx);
    let choose_mode = |app: &mut TestApp, mode: &str| {
        app.click("main-menu");
        app.click("menu:Theme");
        app.click(mode);
        app.click("main-menu");
    };
    let open_manager = |app: &mut TestApp| {
        app.click("main-menu");
        app.click("menu:Connections");
    };

    storage::block_file("settings.json", true);
    choose_mode(&mut app, "menu:Dark");
    let name = app.other_theme();
    choose_mode(&mut app, &format!("menu:{name}"));
    assert_eq!(app.theme_name(), name);
    assert!(app.shows("settings-error") && !app.shows("profile-error"));

    // Saving a connection says nothing about the settings.
    open_manager(&mut app);
    app.click("manager-edit:Home");
    app.fill("Profile name", "House");
    app.click("editor-save");
    assert_eq!(storage::load_profiles().unwrap().profiles[0].name, "House");
    assert!(app.shows("settings-error"));

    storage::block_file("profiles.json", true);
    app.click("manager-delete:House");
    app.click("delete-confirm");
    app.click("manager-close");
    assert!(app.shows("settings-error") && app.shows("profile-error"));

    // The next save also writes the change that failed, but not the connections.
    storage::block_file("settings.json", false);
    choose_mode(&mut app, "menu:Light");
    assert!(!app.shows("settings-error") && app.shows("profile-error"));
    let settings = storage::load_settings();
    assert_eq!(settings.appearance, Appearance::Light);
    assert_eq!(settings.dark_theme, Some(name));

    storage::block_file("profiles.json", false);
    open_manager(&mut app);
    app.click("manager-delete:House");
    app.click("delete-confirm");
    app.click("manager-close");
    assert!(!app.shows("profile-error"));
    assert!(storage::load_profiles().unwrap().profiles.is_empty());
}

#[gpui::test]
fn the_inspector_keeps_room_beside_wide_panels(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    let start = app.left("topic-tree-splitter");
    app.drag("topic-tree-splitter", 5000.0);
    let wide = app.left("topic-tree-splitter");
    assert!(wide > start && wide < 1000.0, "{wide}");

    // Opening the activity panel makes the tree narrower.
    app.click("toggle-activity");
    let inspector =
        |app: &mut TestApp| app.left("activity-splitter") - app.left("topic-tree-splitter");
    assert!(inspector(&mut app) > 300.0);
    app.drag("activity-splitter", -5000.0);
    app.drag("topic-tree-splitter", 5000.0);
    assert!(inspector(&mut app) > 300.0);
    app.drag("topic-tree-splitter", -5000.0);
    assert!(app.left("topic-tree-splitter") > 100.0);
}

#[gpui::test]
fn the_licenses_are_in_the_app(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    app.click("toggle-publish");
    app.click("publish-message");
    app.write("draft");
    app.click("main-menu");
    app.click("menu:Licenses");
    assert!(app.shows("licenses-line:0") && !app.shows("licenses-line:200"));
    app.scroll("licenses-text", 3200.0);
    assert!(app.shows("licenses-line:200") && !app.shows("licenses-line:0"));

    // Typing does not reach the form behind the pop-up.
    app.write("x");
    app.press("escape");
    assert!(!app.shows("licenses"));
    assert_eq!(app.publish_draft(), "draft");

    app.click("main-menu");
    app.click("menu:Licenses");
    app.click("licenses-close");
    assert!(!app.shows("licenses"));
}

#[gpui::test]
fn the_licenses_can_be_saved_as_a_file(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("LICENSES.txt");
    let mut app = TestApp::start(cx);
    app.click("main-menu");
    app.click("menu:Licenses");

    app.click("licenses-save");
    app.choose_file(None);
    assert!(!app.shows("licenses-saved") && !path.exists());

    // A folder that does not exist.
    app.click("licenses-save");
    app.choose_file(Some(&folder.path().join("missing/LICENSES.txt")));
    let saved = |app: &TestApp| app.read(|view| view.licenses.as_ref()?.saved.clone());
    assert!(saved(&app).unwrap().is_err() && app.shows("licenses-saved"));

    app.click("licenses-save");
    app.choose_file(Some(&path));
    assert!(saved(&app).unwrap().is_ok() && app.shows("licenses-saved"));
    let text = include_str!("../../../packaging/licenses/LICENSES.txt");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    // Closing the pop-up first does not lose the file.
    std::fs::remove_file(&path).unwrap();
    app.click("licenses-save");
    app.press("escape");
    assert!(!app.shows("licenses"));
    app.choose_file(Some(&path));
    assert!(path.exists());
}
