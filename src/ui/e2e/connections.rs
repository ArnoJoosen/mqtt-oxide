use std::time::Duration;

use gpui::TestAppContext;

use super::{
    app::{TestApp, latest, save_connections},
    broker::{Broker, Rules},
};
use crate::{config::MAX_CONNECTIONS, storage};

#[gpui::test]
fn a_new_connection_opens_and_is_still_there_after_a_restart(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/temp", "21.5");
    let mut app = TestApp::start(cx);
    app.click("new-connection");
    app.fill("Profile name", "Home");
    app.fill("Broker host (without mqtt://)", "127.0.0.1");
    app.fill("Port", &broker.port.to_string());
    app.click("editor-save");
    app.wait_for_status("Connected");
    app.wait_for_message("home/temp", "21.5");
    assert!(!app.shows("editor-save"));
    assert_eq!(app.tabs(), ["Home"]);

    let mut app = TestApp::start(cx);
    assert!(app.tabs().is_empty());
    app.click("open:Home");
    app.wait_for_status("Connected");
}

#[gpui::test]
fn mistakes_in_the_editor_are_explained_and_not_saved(cx: &mut TestAppContext) {
    let mut app = TestApp::start(cx);
    app.click("new-connection");
    let error = |app: &TestApp| app.editor_error().unwrap_or_default();

    app.click("editor-save");
    assert_eq!(error(&app), "Enter a profile name.");
    app.fill("Profile name", "Home");
    app.fill("Port", "70000");
    app.click("editor-save");
    assert_eq!(error(&app), "Port must be a number from 1 to 65535.");
    app.fill("Port", "1883");
    app.fill("Broker host (without mqtt://)", "mqtt://localhost");
    app.press("enter");
    assert!(error(&app).starts_with("Use a hostname"), "{}", error(&app));

    app.press("escape");
    assert!(!app.shows("editor-save"));
    assert!(app.tabs().is_empty());
    assert!(storage::load_profiles().unwrap().profiles.is_empty());
}

#[gpui::test]
fn a_wrong_password_can_be_corrected(cx: &mut TestAppContext) {
    let broker = Broker::with_rules(Rules {
        login: Some(("arno", "right")),
        ..Rules::default()
    });
    let mut app = TestApp::start(cx);
    app.click("new-connection");
    app.fill("Profile name", "Home");
    app.fill("Broker host (without mqtt://)", "127.0.0.1");
    app.fill("Port", &broker.port.to_string());
    app.fill("Username", "arno");
    app.fill("Password", "wrong");
    app.click("editor-save");
    app.wait_for_status("Connection failed");
    assert_eq!(broker.logins(), 0);

    app.click("main-menu");
    app.click("menu:Connections");
    app.click("manager-edit:Home");
    app.fill("Password", "right");
    app.click("editor-save");
    app.click("manager-close");
    app.click("toggle-connection");
    app.wait_for_status("Connected");
    assert_eq!(broker.logins(), 1);
}

#[gpui::test]
fn editing_an_open_connection_ends_the_old_session(cx: &mut TestAppContext) {
    let (old, new) = (Broker::start(), Broker::start());
    old.retain("old/topic", "1");
    let mut app = TestApp::connected(&old, cx);
    app.wait_for_message("old/topic", "1");
    app.click("main-menu");
    app.click("menu:Connections");
    app.click("manager-edit:Home");
    app.fill("Port", &new.port.to_string());
    app.click("editor-save");
    app.click("manager-close");
    app.wait_until("the goodbye", |_| old.goodbyes() == 1);
    app.wait_for_status("Disconnected");
    assert!(app.topic_rows().is_empty());

    app.click("toggle-connection");
    app.wait_for_status("Connected");
    assert_eq!((old.logins(), new.logins()), (1, 1));
}

#[gpui::test]
fn disconnecting_says_goodbye_and_keeps_the_topics(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/temp", "21.5");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home/temp", "21.5");

    app.click("toggle-connection");
    app.wait_until("the goodbye", |_| broker.goodbyes() == 1);
    app.wait_for_status("Disconnected");
    assert_eq!(app.topic_rows(), ["home", "home/temp"]);

    app.click("toggle-connection");
    app.wait_for_status("Connected");
    broker.publish("home/temp", "22");
    app.wait_for_message("home/temp", "22");
}

#[gpui::test]
fn a_lost_connection_comes_back_by_itself(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    broker.drop_connections();
    app.wait_for_status("Reconnecting…");
    app.wait_for_status("Connected");
    assert_eq!(broker.logins(), 2);
    broker.publish("home/temp", "22");
    app.wait_for_message("home/temp", "22");
}

#[gpui::test]
fn tabs_do_not_mix_their_messages(cx: &mut TestAppContext) {
    let (home, office) = (Broker::start(), Broker::start());
    save_connections(&[("Home", &home), ("Office", &office)]);
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    app.wait_for_status("Connected");
    app.click("new-tab");
    app.click("quick-open:Office");
    app.wait_for_status("Connected");
    assert_eq!(app.tabs(), ["Home", "Office"]);

    // The tab in the background keeps receiving.
    home.publish("room", "warm");
    office.publish("room", "cold");
    app.wait_for_message("room", "cold");
    app.wait_until("the message in the other tab", |view| {
        latest(&view.tabs.get(0).unwrap().workspace, "room")
            .is_some_and(|message| message.payload == b"warm")
    });

    app.click("close-tab-1");
    app.wait_until("the goodbye", |_| office.goodbyes() == 1);
    assert_eq!(app.tabs(), ["Home"]);
    home.publish("room", "hot");
    app.wait_for_message("room", "hot");
    assert_eq!(home.goodbyes(), 0);
}

#[gpui::test]
fn opening_an_open_connection_goes_to_its_tab(cx: &mut TestAppContext) {
    let (home, office) = (Broker::start(), Broker::start());
    save_connections(&[("Home", &home), ("Office", &office)]);
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    app.click("new-tab");
    app.click("quick-open:Office");
    app.wait_for_status("Connected");

    app.click("new-tab");
    app.click("menu:Manage connections");
    app.click("manager-open:Home");
    app.wait_for_status("Connected");
    assert_eq!(app.tabs(), ["Home", "Office"]);
    assert_eq!(app.read(|view| view.tabs.selected()), 0);
    assert_eq!(home.logins(), 1);
}

#[gpui::test]
fn deleting_a_connection_asks_first(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    app.click("main-menu");
    app.click("menu:Connections");
    app.click("manager-delete:Home");
    app.click("delete-cancel");
    assert_eq!(app.tabs(), ["Home"]);

    app.click("manager-delete:Home");
    app.click("delete-confirm");
    assert!(app.tabs().is_empty());
    app.wait_until("the goodbye", |_| broker.goodbyes() == 1);
    assert!(storage::load_profiles().unwrap().profiles.is_empty());
}

#[gpui::test]
fn a_connection_can_be_found_by_name_or_host(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let names = ["Attic", "Barn", "Cellar", "Garage", "Garden", "Kitchen"];
    save_connections(&names.map(|name| (name, &broker)));
    let mut app = TestApp::start(cx);
    app.click("new-tab");
    // Only the first few are listed before searching.
    assert!(app.shows("quick-open:Attic") && !app.shows("quick-open:Kitchen"));
    app.click("quick-search");
    app.write("KITCH");
    assert!(app.shows("quick-open:Kitchen") && !app.shows("quick-open:Attic"));
    app.press("secondary-a");
    app.write("127.0.0");
    assert!(app.shows("quick-open:Attic"));
    app.press("secondary-a");
    app.write("nowhere");
    assert!(
        names
            .iter()
            .all(|name| !app.shows(&format!("quick-open:{name}")))
    );

    app.press("secondary-a");
    app.write("kitchen");
    app.click("quick-open:Kitchen");
    app.wait_for_status("Connected");
    assert_eq!(app.tabs(), ["Kitchen"]);
    // The next search starts empty.
    app.click("new-tab");
    assert!(app.shows("quick-open:Attic"));
}

#[gpui::test]
fn closing_a_tab_keeps_the_selected_one(cx: &mut TestAppContext) {
    let broker = Broker::start();
    save_connections(&[("Home", &broker), ("Office", &broker), ("Shop", &broker)]);
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    for name in ["Office", "Shop"] {
        app.click("new-tab");
        app.click(&format!("quick-open:{name}"));
    }
    app.click("tab-1");
    let selected = |app: &TestApp| {
        app.read(|view| view.tab_name(view.tabs.get(view.tabs.selected()).unwrap()))
    };
    assert_eq!(selected(&app), "Office");
    app.click("close-tab-0");
    assert_eq!(selected(&app), "Office");
    app.click("close-tab-1");
    assert_eq!(selected(&app), "Office");
    app.click("close-tab-0");
    assert!(app.tabs().is_empty() && app.shows("new-connection"));
}

#[gpui::test]
fn deleting_a_connection_keeps_the_selected_tab(cx: &mut TestAppContext) {
    let broker = Broker::start();
    save_connections(&[("Home", &broker), ("Office", &broker), ("Shop", &broker)]);
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    for name in ["Office", "Shop"] {
        app.click("new-tab");
        app.click(&format!("quick-open:{name}"));
    }
    app.click("tab-1");
    let selected = |app: &TestApp| app.read(|view| view.active().id);
    let office = selected(&app);

    app.click("main-menu");
    app.click("menu:Connections");
    app.click("manager-delete:Home");
    app.click("delete-confirm");
    assert_eq!(app.tabs(), ["Office", "Shop"]);
    assert_eq!(selected(&app), office);

    // The next tab takes the place of the selected one, as when closing a tab.
    app.click("manager-delete:Office");
    app.click("delete-confirm");
    assert_eq!(app.tabs(), ["Shop"]);

    // Nothing closes when the change cannot be saved.
    storage::make_unwritable();
    app.click("manager-delete:Shop");
    app.click("delete-confirm");
    assert_eq!(app.tabs(), ["Shop"]);
    app.wait_for_status("Connected");
}

#[gpui::test]
fn a_connection_that_cannot_be_saved_is_not_lost(cx: &mut TestAppContext) {
    let mut app = TestApp::start(cx);
    storage::make_unwritable();
    app.click("new-connection");
    app.fill("Profile name", "Home");
    app.click("editor-save");
    let error = app.editor_error().unwrap_or_default();
    assert!(error.starts_with("Could not save profile"), "{error}");
    // The editor stays open with what was typed, and nothing is added.
    assert!(app.shows("editor-save") && app.tabs().is_empty());
}

#[gpui::test]
fn connecting_and_disconnecting_quickly_leaves_one_connection(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    // An even number of clicks ends connected. The pauses stop the connection at different
    // moments: before the login, while subscribing and after it.
    for click in 0..20 {
        app.click("toggle-connection");
        app.wait_a_while(Duration::from_millis(click % 5 * 5));
    }
    app.wait_for_status("Connected");
    app.wait_until("the old connections to close", |_| broker.connected() == 1);
    broker.publish("home/temp", "22");
    app.wait_for_message("home/temp", "22");
    // Received once, so no old session is still listening.
    assert_eq!(
        app.read(|view| view.active().explorer.topics.message_count),
        1
    );

    app.click("toggle-connection");
    app.wait_until("the last one to close", |_| broker.connected() == 0);
}

#[gpui::test]
fn every_tab_keeps_up_when_all_brokers_are_busy(cx: &mut TestAppContext) {
    const ROUNDS: u64 = 20;
    // Fits in the queue of one connection, so nothing may be dropped.
    const GROUP: u64 = 200;
    let names: Vec<_> = (0..MAX_CONNECTIONS)
        .map(|index| format!("Broker {index}"))
        .collect();
    let brokers: Vec<_> = names.iter().map(|_| Broker::start()).collect();
    let saved: Vec<_> = names.iter().map(String::as_str).zip(&brokers).collect();
    save_connections(&saved);
    let mut app = TestApp::start(cx);
    for name in &names {
        app.click("new-tab");
        app.click(&format!("quick-open:{name}"));
        app.wait_for_status("Connected");
    }

    for round in 1..=ROUNDS {
        for index in 0..GROUP {
            for (name, broker) in &saved {
                broker.publish(&format!("{name}/{}", index % 10), format!("{round}"));
            }
        }
        app.wait_until("all messages in every tab", |view| {
            view.tabs
                .iter()
                .all(|tab| tab.workspace.explorer.topics.message_count == round * GROUP)
        });
    }

    for (index, name) in names.iter().enumerate() {
        app.read(|view| {
            let workspace = &view.tabs.get(index).unwrap().workspace;
            assert_eq!(workspace.connection.dropped_messages(), 0);
            let last = latest(workspace, &format!("{name}/9")).unwrap();
            assert_eq!(last.payload, ROUNDS.to_string().as_bytes());
        });
    }
    // A tab shows its own topics as soon as it is selected.
    app.click("tab-0");
    let rows = app.topic_rows();
    assert_eq!(rows.len(), 11);
    assert!(rows.iter().all(|row| row.starts_with("Broker 0")));
}
