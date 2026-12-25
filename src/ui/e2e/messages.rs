use std::time::Duration;

use gpui::TestAppContext;

use super::{
    app::{TestApp, latest},
    broker::{Broker, Rules},
};
use crate::{
    config,
    random::{self, Random},
    ui::MqttOxide,
};

#[gpui::test]
fn the_selected_message_follows_the_broker(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/kitchen/temp", "21.5");
    broker.retain("home/door", "open");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home/door", "open");
    let rows = ["home", "home/door", "home/kitchen", "home/kitchen/temp"];
    assert_eq!(app.topic_rows(), rows);

    app.click("topic:home/door");
    assert_eq!(app.selected_topic().as_deref(), Some("home/door"));
    app.click("copy-payload");
    assert_eq!(app.clipboard(), "open");

    broker.publish("home/door", "closed");
    app.wait_for_message("home/door", "closed");
    app.click("copy-value");
    assert_eq!(app.clipboard(), "closed");
}

#[gpui::test]
fn topics_fold_and_their_path_can_be_copied(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/kitchen/temp", "21.5");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home/kitchen/temp", "21.5");

    app.hover("topic:home/kitchen/temp");
    app.click("topic-copy:home/kitchen/temp");
    assert_eq!(app.clipboard(), "home/kitchen/temp");

    app.click("topic-arrow:home/kitchen");
    assert_eq!(app.topic_rows(), ["home", "home/kitchen"]);
    // A new topic does not open the branch again.
    broker.publish("home/kitchen/light", "on");
    app.wait_for_message("home/kitchen/light", "on");
    assert_eq!(app.topic_rows(), ["home", "home/kitchen"]);
    app.click("topic-arrow:home/kitchen");
    assert_eq!(app.topic_rows().len(), 4);
}

#[gpui::test]
fn json_can_be_folded_and_copied(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let payload = r#"{"room":"kitchen","sensor":{"temp":21.5}}"#;
    broker.retain("home", payload);
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home", payload);
    assert!(app.shows("json:/sensor/temp"));

    app.click("json:/sensor");
    assert!(!app.shows("json:/sensor/temp"));
    app.click("json-expand-all");
    assert!(app.shows("json:/sensor/temp"));
    app.click("json-collapse-all");
    assert!(!app.shows("json:/room"));

    app.click("json-raw-mode");
    assert!(!app.shows("json:"));
    app.click("json-raw-copy");
    assert_eq!(app.clipboard(), payload);
    app.click("json-tree-mode");
    assert!(app.shows("json:"));
}

#[gpui::test]
fn unusual_payloads_are_shown_safely(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("binary", [0x00, 0xff, 0x10]);
    broker.retain("empty", "");
    let large = "x".repeat(config::PREVIEW_BYTES + 100);
    broker.retain("large", &large);
    let preview = large.split_at(config::PREVIEW_BYTES).0;
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("large", preview);

    for (topic, copied) in [("binary", "00 ff 10"), ("empty", ""), ("large", preview)] {
        app.click(&format!("topic:{topic}"));
        app.click("copy-payload");
        assert_eq!(app.clipboard(), copied, "{topic}");
    }
    // Only a complete value can be copied as a value.
    assert!(!app.shows("copy-value"));
}

#[gpui::test]
fn a_flood_of_messages_is_counted_and_the_app_keeps_working(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    let sent = 20 * config::MESSAGE_QUEUE;
    for index in 0..sent {
        broker.publish(&format!("flood/{}", index % 50), index.to_string());
    }
    // Every message is either in the tree or counted as skipped.
    app.wait_until("the whole flood", |view| {
        let workspace = view.active();
        let received = workspace.explorer.topics.message_count;
        received + workspace.connection.dropped_messages() == sent as u64
    });
    broker.publish("after", "still here");
    app.wait_for_message("after", "still here");
    app.click("topic:after");
    assert_eq!(app.selected_topic().as_deref(), Some("after"));
}

#[gpui::test]
fn refused_system_topics_do_not_stop_the_others(cx: &mut TestAppContext) {
    let broker = Broker::with_rules(Rules {
        deny_system_topics: true,
        ..Rules::default()
    });
    let mut app = TestApp::connected(&broker, cx);
    let detail = app.read(|view| view.active().connection.state().detail().map(str::to_owned));
    assert!(detail.unwrap().contains("$SYS/#"));
    broker.publish("home/temp", "21.5");
    app.wait_for_message("home/temp", "21.5");
    assert!(app.read(|view| !latest(view.active(), "home/temp").unwrap().retained));
}

/// Draws anything that can arrive, and keeps working.
#[gpui::test]
fn random_messages_are_drawn_without_a_crash(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("selected", "first");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("selected", "first");
    app.click("topic:selected");
    for seed in random::seeds(100) {
        let mut random = Random::new(seed);
        // On its own topic to see it in the inspector, and on a strange one for the tree.
        let payload = random.payload();
        broker.publish(&format!("x{}", random.text(12)), random.payload());
        broker.publish("selected", &payload);
        app.wait_for_message("selected", &payload);
        app.draw_time();
    }
    assert_eq!(app.status(), "Connected");
    assert_eq!(app.selected_topic().as_deref(), Some("selected"));
}

#[gpui::test]
fn the_arrivals_move_between_messages(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/temp", "21.5");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home/temp", "21.5");
    app.click("toggle-activity");
    assert!(app.shows("arrivals"));
    for value in ["22", "23", "24"] {
        broker.publish("home/temp", value);
        app.wait_for_message("home/temp", value);
    }
    let moves = |app: &mut TestApp| {
        let mut times: Vec<_> = (0..40)
            .map(|_| {
                app.wait_a_while(Duration::from_millis(10));
                app.read(|view| view.drawn_ms)
            })
            .collect();
        times.dedup();
        times.len()
    };
    // No message comes in. The clock alone would redraw only once in 30 steps.
    let moving = moves(&mut app);
    assert!(moving > 8, "{moving}");

    // Without the panel, or without a connection, there is nothing to redraw for.
    app.click("toggle-activity");
    app.wait_a_while(Duration::from_millis(100));
    assert!(!app.read(MqttOxide::history_moved));
    app.click("toggle-activity");
    app.click("toggle-connection");
    app.wait_a_while(Duration::from_millis(100));
    assert!(!app.read(MqttOxide::history_moved));
}

#[gpui::test]
fn the_value_graph_grows_from_the_right(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/temp", "20");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home/temp", "20");
    app.click("toggle-activity");
    app.click("value-graph");
    for value in ["10", "18", "4", "20", "12"] {
        broker.publish("home/temp", value);
        app.wait_for_message("home/temp", value);
        app.wait_a_while(Duration::from_millis(150));
    }
    let start = app.left("value-line");
    for _ in 0..20 {
        app.wait_a_while(Duration::from_millis(20));
    }
    // No message came in, but the line went on to the left.
    assert!(app.left("value-line") < start - 5.0);
}

#[gpui::test]
fn the_activity_becomes_empty_when_the_last_message_expires(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/temp", "21.5");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home/temp", "21.5");
    app.click("toggle-activity");
    app.pass_a_second();
    assert!(!app.shows("activity-empty"));

    // Nobody touches the app and no message arrives.
    app.make_history_old();
    app.pass_a_second();
    assert!(app.shows("activity-empty"));
    assert!(!app.read(MqttOxide::shows_relative_times));
}
