//! Speed and memory of the whole app. The limits compare the app with itself, so they do not
//! depend on how fast the computer is.

use std::{process::Command, time::Duration};

use gpui::TestAppContext;

use super::{app::TestApp, broker::Broker};

const MB: usize = 1024 * 1024;

/// Runs a test again in a process of its own, because other tests also use memory. Returns
/// true in that process; the test then does its work there.
fn alone(test: &str) -> bool {
    const MARK: &str = "MQTTOXIDE_TEST_ALONE";
    if std::env::var_os(MARK).is_some() {
        return true;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([&format!("ui::e2e::performance::{test}"), "--exact"])
        .env(MARK, "1")
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{report}");
    assert!(
        report.contains("1 passed"),
        "the test did not run: {report}"
    );
    false
}

fn memory() -> usize {
    memory_stats::memory_stats()
        .expect("the memory use is known")
        .physical_mem
}

#[track_caller]
fn assert_growth(before: usize, limit: usize) {
    let growth = memory().saturating_sub(before);
    assert!(
        growth < limit,
        "memory grew by {} KB, from {} KB",
        growth / 1024,
        before / 1024
    );
}

/// Sends messages in small groups, so that none is dropped.
fn send(broker: &Broker, app: &mut TestApp, messages: u64) {
    const GROUP: u64 = 200;
    for _ in 0..messages / GROUP {
        let before = app.read(|view| view.active().explorer.topics.message_count);
        for index in 0..GROUP {
            broker.publish(&format!("busy/{}", index % 10), index.to_string());
        }
        app.wait_until("all messages", |view| {
            view.active().explorer.topics.message_count == before + GROUP
        });
    }
}

#[gpui::test]
fn memory_stays_flat_while_messages_keep_coming(cx: &mut TestAppContext) {
    if !alone("memory_stays_flat_while_messages_keep_coming") {
        return;
    }
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    // Fills the history of the ten topics.
    send(&broker, &mut app, 30_000);
    let before = memory();
    send(&broker, &mut app, 60_000);
    // Keeping even 50 bytes of every message would be 3 MB.
    assert_growth(before, 3 * MB);
}

#[gpui::test]
fn closed_connections_give_their_memory_back(cx: &mut TestAppContext) {
    if !alone("closed_connections_give_their_memory_back") {
        return;
    }
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    let mut reopen = |times| {
        for _ in 0..times {
            app.add_topics(5_000);
            app.click("close-tab-0");
            app.click("open:Home");
            app.wait_for_status("Connected");
        }
    };
    reopen(10);
    let before = memory();
    reopen(20);
    // One connection with these topics uses about 3 MB.
    assert_growth(before, 10 * MB);
}

#[gpui::test]
fn many_topics_do_not_make_the_window_slow(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = TestApp::connected(&broker, cx);
    let mut fastest = |topics| {
        app.add_topics(topics);
        // The fastest of a few, so that other work on the computer does not matter.
        let times = (0..15).map(|_| app.draw_time());
        times.min().unwrap_or(Duration::MAX)
    };
    let few = fastest(100);
    let many = fastest(15_000);
    assert!(many < few * 2, "100 topics: {few:?}, 15,000: {many:?}");
}

#[gpui::test]
fn a_full_history_does_not_make_the_window_slow(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.retain("busy", "1");
    let mut app = TestApp::connected(&broker, cx);
    app.wait_for_message("busy", "1");
    app.click("toggle-activity");
    app.click("value-graph");
    let mut fastest = |messages| {
        app.fill_history("busy", messages);
        let times = (0..15).map(|_| app.draw_time());
        times.min().unwrap_or(Duration::MAX)
    };
    let few = fastest(10);
    let many = fastest(2_000);
    assert!(many < few * 2, "10 messages: {few:?}, 2,000: {many:?}");
}
