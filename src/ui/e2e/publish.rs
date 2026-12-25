use std::time::Duration;

use gpui::TestAppContext;

use super::{
    app::{TestApp, save_connections},
    broker::{Broker, Fault, Received},
};
use crate::{model::PublishStatus, storage};

fn message(topic: &str, payload: &str, qos: u8, retain: bool) -> Received {
    Received {
        topic: topic.into(),
        payload: payload.into(),
        qos,
        retain,
    }
}

/// Replaces what is in a field of the form.
fn enter(app: &mut TestApp, field: &str, text: &str) {
    app.click(field);
    app.press("secondary-a");
    app.write(text);
}

fn failure(app: &TestApp) -> String {
    app.read(|view| match view.active().connection.publish_status() {
        PublishStatus::Failed(reason) => reason.clone(),
        other => format!("{other:?}"),
    })
}

#[gpui::test]
fn a_message_goes_to_a_topic_from_the_tree(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("home/lamp", "off");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("home/lamp", "off");
    app.hover("topic:home/lamp");
    app.click("topic-publish:home/lamp");
    // The message box has the focus.
    app.write("on");
    app.click("publish-send");
    app.wait_for_publish(&PublishStatus::Sent);
    app.wait_for_message("home/lamp", "on");

    // With the keyboard, and confirmed by the broker.
    for qos in [1, 2] {
        app.click(&format!("publish-qos:{qos}"));
        // The old result says nothing about the new choice.
        app.wait_for_publish(&PublishStatus::Idle);
        enter(&mut app, "publish-message", &format!("level {qos}"));
        app.press("secondary-enter");
        app.wait_for_publish(&PublishStatus::Confirmed);
        app.wait_for_message("home/lamp", format!("level {qos}"));
    }
    assert_eq!(
        broker.received(),
        [
            message("home/lamp", "on", 0, false),
            message("home/lamp", "level 1", 1, false),
            message("home/lamp", "level 2", 2, false),
        ]
    );
}

#[gpui::test]
fn a_retained_message_on_a_new_topic_can_be_cleared(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    app.click("toggle-publish");
    enter(&mut app, "publish-topic", "new/topic");
    enter(&mut app, "publish-message", "21.5");
    app.click("publish-retain");
    app.click("publish-qos:1");
    app.click("publish-send");
    app.wait_for_publish(&PublishStatus::Confirmed);
    app.wait_for_message("new/topic", "21.5");
    assert_eq!(app.topic_rows(), ["new", "new/topic"]);

    // It is still there for a new visitor, until an empty message removes it.
    let topics_after_restart = |app: &mut TestApp| {
        app.click("close-tab-0");
        app.click("open:Home");
        app.wait_for_status("Connected");
        app.wait_a_while(Duration::from_millis(100));
        app.topic_rows()
    };
    assert_eq!(topics_after_restart(&mut app), ["new", "new/topic"]);
    enter(&mut app, "publish-topic", "new/topic");
    app.click("publish-retain");
    app.click("publish-qos:1");
    app.click("publish-send");
    app.wait_for_publish(&PublishStatus::Confirmed);
    assert!(topics_after_restart(&mut app).is_empty());
}

#[gpui::test]
fn a_message_that_cannot_be_sent_is_explained(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    app.click("toggle-publish");
    app.click("publish-send");
    assert_eq!(failure(&app), "Enter a topic.");
    enter(&mut app, "publish-topic", "home/#");
    app.click("publish-send");
    assert!(failure(&app).contains("cannot contain + or #"));

    // Nothing is sent without a connection, and nothing is kept for later.
    enter(&mut app, "publish-topic", "home/lamp");
    app.click("toggle-connection");
    app.wait_for_status("Disconnected");
    app.click("publish-send");
    app.click("publish-message");
    app.press("secondary-enter");
    app.click("toggle-connection");
    app.wait_for_status("Connected");
    app.wait_a_while(Duration::from_millis(100));
    assert!(broker.received().is_empty());
}

#[gpui::test]
fn a_lost_connection_does_not_send_the_message_twice(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.set_fault(Fault::NoPublishAnswer);
    let mut app = TestApp::connected(&broker, cx);
    app.click("toggle-publish");
    enter(&mut app, "publish-topic", "home/door");
    enter(&mut app, "publish-message", "open");
    app.click("publish-qos:1");
    app.click("publish-send");
    app.wait_until("the message", |_| broker.received().len() == 1);
    assert!(app.read(|view| !view.active().connection.can_publish()));

    broker.drop_connections();
    broker.set_fault(None);
    app.wait_until("the reason", |view| {
        matches!(
            view.active().connection.publish_status(),
            PublishStatus::Failed(_)
        )
    });
    assert!(failure(&app).contains("may or may not have arrived"));
    app.wait_for_status("Connected");
    app.wait_a_while(Duration::from_millis(100));
    assert_eq!(broker.received().len(), 1);

    // The text is still there, so the user can decide to send it again.
    app.click("publish-send");
    app.wait_for_publish(&PublishStatus::Confirmed);
    let again = message("home/door", "open", 1, false);
    assert_eq!(broker.received(), [again.clone(), again]);
}

#[gpui::test]
fn every_tab_publishes_to_its_own_broker(cx: &mut TestAppContext) {
    let (home, office) = (Broker::start(), Broker::start());
    save_connections(&[("Home", &home), ("Office", &office)]);
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    app.wait_for_status("Connected");
    app.click("toggle-publish");
    enter(&mut app, "publish-topic", "lamp");
    enter(&mut app, "publish-message", "for home");
    app.click("new-tab");
    app.click("quick-open:Office");
    app.wait_for_status("Connected");
    enter(&mut app, "publish-topic", "lamp");
    enter(&mut app, "publish-message", "for the office");
    app.click("publish-send");
    app.wait_for_publish(&PublishStatus::Sent);
    app.wait_for_message("lamp", "for the office");

    app.click("tab-0");
    app.click("publish-send");
    app.wait_for_publish(&PublishStatus::Sent);
    app.wait_for_message("lamp", "for home");
    assert_eq!(home.received(), [message("lamp", "for home", 0, false)]);
    assert_eq!(
        office.received(),
        [message("lamp", "for the office", 0, false)]
    );
}

#[gpui::test]
fn the_form_stays_open_after_a_restart(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    assert!(!app.shows("publish-panel"));
    app.click("toggle-publish");
    assert!(storage::load_settings().show_publish);

    let mut app = TestApp::start(cx);
    app.click("open:Home");
    assert!(app.shows("publish-panel"));
    app.click("close-publish");
    assert!(!app.shows("publish-panel"));
    assert!(!storage::load_settings().show_publish);
}

#[gpui::test]
fn an_earlier_failure_does_not_hide_that_a_message_clears_the_stored_one(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.set_fault(Fault::NoPublishAnswer);
    let mut app = TestApp::connected(&broker, cx);
    app.click("toggle-publish");
    enter(&mut app, "publish-topic", "home/door");
    enter(&mut app, "publish-message", "open");
    app.click("publish-retain");
    app.click("publish-qos:1");
    app.click("publish-send");
    app.wait_until("the message", |_| broker.received().len() == 1);
    // The text is changed while the message is on its way.
    app.click("publish-message");
    app.press("secondary-a");
    app.press("backspace");
    broker.drop_connections();
    broker.set_fault(None);
    app.wait_for_status("Reconnecting…");
    app.wait_for_status("Connected");
    assert!(failure(&app).contains("may or may not have arrived"));
    assert!(app.shows("publish-result") && app.shows("publish-warning"));

    app.click("publish-send");
    app.wait_for_publish(&PublishStatus::Confirmed);
    assert!(!app.shows("publish-warning"));
    assert_eq!(
        broker.received().last(),
        Some(&message("home/door", "", 1, true))
    );
}
