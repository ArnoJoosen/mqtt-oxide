use gpui::TestAppContext;
use gpui_component::ActiveTheme;

use super::{app::TestApp, broker::Broker};
use crate::storage;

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
    let error = app.read(|view| view.profile_error.clone());
    assert!(error.unwrap().starts_with("Could not save settings"));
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
