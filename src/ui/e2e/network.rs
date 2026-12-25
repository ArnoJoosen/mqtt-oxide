//! Everything that can go wrong between the app and the broker.

use std::{net::TcpListener, time::Duration};

use gpui::TestAppContext;

use super::{
    app::{TestApp, latest, save_connections},
    broker::{Broker, Fault, publish_packet},
    tls::TlsDoor,
};
use crate::{
    config,
    model::{ConnectionProfile, ProfileCollection},
    mqtt::TEST_SETTINGS,
    storage,
};

/// Shortens the timeouts, so that a test does not have to wait for the real ones.
fn be_impatient() {
    TEST_SETTINGS.with_borrow_mut(|settings| {
        settings.connect_timeout_seconds = 1;
        settings.subscribe_timeout = Duration::from_millis(500);
        settings.keep_alive = Duration::from_secs(1);
    });
}

/// Starts the app and opens a connection to a broker that has a fault.
fn open<'a>(broker: &Broker, cx: &'a mut TestAppContext) -> TestApp<'a> {
    save_connections(&[("Home", broker)]);
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    app
}

fn assert_works(app: &mut TestApp, broker: &Broker) {
    app.wait_for_status("Connected");
    broker.publish("check", "it works");
    app.wait_for_message("check", "it works");
}

#[gpui::test]
fn a_silent_broker_is_tried_again(cx: &mut TestAppContext) {
    be_impatient();
    let broker = Broker::start();
    broker.set_fault(Fault::Silent);
    let mut app = open(&broker, cx);
    app.wait_for_status("Reconnecting…");
    app.wait_for_banner("No MQTT broker answered at this address");
    broker.set_fault(None);
    assert_works(&mut app, &broker);
}

#[gpui::test]
fn the_wait_between_attempts_grows_and_starts_over(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.set_fault(Fault::HangUp);
    let mut app = open(&broker, cx);
    app.wait_for_banner("Retrying in 1s");
    app.wait_for_banner("Retrying in 2s");
    broker.set_fault(None);
    assert_works(&mut app, &broker);
    assert_eq!(broker.attempts(), 3);
    broker.drop_connections();
    app.wait_for_banner("Retrying in 1s");
    assert_works(&mut app, &broker);
}

#[gpui::test]
fn a_broker_that_starts_later_is_found(cx: &mut TestAppContext) {
    // Take a free port and give it back, so that nothing listens on it.
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    save(ConnectionProfile { port, ..profile() });
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    app.wait_for_banner("refused");
    assert_eq!(app.status(), "Reconnecting…");
    let broker = Broker::on_port(port);
    assert_works(&mut app, &broker);
}

#[gpui::test]
fn a_connection_that_died_without_notice_is_replaced(cx: &mut TestAppContext) {
    be_impatient();
    let broker = Broker::start();
    let mut app = open(&broker, cx);
    app.wait_for_status("Connected");
    broker.set_fault(Fault::NoPingAnswer);
    app.wait_for_status("Reconnecting…");
    broker.set_fault(None);
    assert_works(&mut app, &broker);
    assert_eq!(broker.logins(), 2);
}

#[gpui::test]
fn missing_subscriptions_are_reported_and_can_be_retried(cx: &mut TestAppContext) {
    be_impatient();
    let broker = Broker::start();
    broker.set_fault(Fault::NoSubscribeAnswer);
    let mut app = open(&broker, cx);
    app.wait_for_status("Connection failed");
    app.wait_for_banner("did not acknowledge the topic subscriptions");
    broker.set_fault(None);
    app.click("toggle-connection");
    assert_works(&mut app, &broker);
}

#[gpui::test]
fn a_refused_login_is_final_but_a_busy_broker_is_not(cx: &mut TestAppContext) {
    let broker = Broker::start();
    // 5: not authorized.
    broker.set_fault(Fault::Refuse(5));
    let mut app = open(&broker, cx);
    app.wait_for_status("Connection failed");
    assert_eq!(broker.attempts(), 1);
    // 3: the service is unavailable, such as while it starts.
    broker.set_fault(Fault::Refuse(3));
    app.click("toggle-connection");
    app.wait_for_status("Reconnecting…");
    broker.set_fault(None);
    assert_works(&mut app, &broker);
}

/// What web servers and proxies say to something that is not HTTP. The network library reads a
/// short and a long answer differently.
const WEB_ANSWERS: [&[u8]; 3] = [
    b"HTTP/1.1 400 Bad Request\r\n\r\n",
    b"HTTP/1.1 400 Bad Request\r\nServer: nginx\r\nContent-Type: text/html\r\n\
      Content-Length: 65\r\nConnection: close\r\n\r\n\
      <html><body><center><h1>400 Bad Request</h1></center></body></html>",
    b"<html><body>Bad Request</body></html>",
];

#[gpui::test]
fn a_web_server_is_not_a_broker(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.set_fault(Fault::Answer(WEB_ANSWERS[0]));
    let mut app = open(&broker, cx);
    for (index, answer) in WEB_ANSWERS.into_iter().enumerate() {
        if index > 0 {
            broker.set_fault(Fault::Answer(answer));
            app.click("toggle-connection");
        }
        app.wait_for_status("Connection failed");
        app.wait_for_banner("does not answer like an MQTT broker");
        assert_eq!(broker.attempts(), index + 1);
    }
    broker.set_fault(None);
    app.click("toggle-connection");
    assert_works(&mut app, &broker);
}

/// A broker that was there before is probably restarting, so the app keeps trying.
fn assert_tried_again(answer: &'static [u8], cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = open(&broker, cx);
    app.wait_for_status("Connected");
    broker.set_fault(Fault::Answer(answer));
    broker.drop_connections();
    // The second wait means that the strange answer was seen.
    app.wait_for_banner("Retrying in 2s");
    broker.set_fault(None);
    assert_works(&mut app, &broker);
}

#[gpui::test]
fn a_short_proxy_error_during_a_restart_is_tried_again(cx: &mut TestAppContext) {
    assert_tried_again(WEB_ANSWERS[0], cx);
}

#[gpui::test]
fn a_long_proxy_error_during_a_restart_is_tried_again(cx: &mut TestAppContext) {
    assert_tried_again(WEB_ANSWERS[1], cx);
}

#[gpui::test]
fn a_broken_packet_ends_the_connection_but_keeps_the_topics(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = open(&broker, cx);
    app.wait_for_status("Connected");
    broker.publish("home/temp", "21.5");
    app.wait_for_message("home/temp", "21.5");
    // Packet type 0 does not exist.
    broker.send_raw(&[0x00, 0x02, 0xff, 0xff]);
    app.wait_for_status("Connection failed");
    assert_eq!(app.topic_rows(), ["home", "home/temp"]);
    app.click("toggle-connection");
    assert_works(&mut app, &broker);
}

#[gpui::test]
fn a_message_that_is_cut_off_is_not_shown(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = open(&broker, cx);
    app.wait_for_status("Connected");
    let packet = publish_packet("home/temp", b"21.5", false);
    broker.send_raw(&packet[..packet.len() - 2]);
    broker.drop_connections();
    app.wait_for_status("Reconnecting…");
    assert_works(&mut app, &broker);
    assert!(app.read(|view| latest(view.active(), "home/temp").is_none()));
}

#[gpui::test]
fn a_message_that_arrives_in_small_pieces_is_complete(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let mut app = open(&broker, cx);
    app.wait_for_status("Connected");
    for byte in publish_packet("home/temp", b"21.5", false) {
        broker.send_raw(&[byte]);
        std::thread::sleep(Duration::from_millis(5));
    }
    app.wait_for_message("home/temp", "21.5");
}

#[gpui::test]
fn stopping_works_at_every_moment(cx: &mut TestAppContext) {
    let broker = Broker::start();
    broker.set_fault(Fault::Silent);
    let mut app = open(&broker, cx);
    // While the broker is silent.
    app.wait_until("the attempt", |_| broker.attempts() == 1);
    app.click("toggle-connection");
    assert_eq!(app.status(), "Disconnected");
    // While waiting for the next attempt.
    broker.set_fault(Fault::HangUp);
    app.click("toggle-connection");
    app.wait_for_status("Reconnecting…");
    app.click("toggle-connection");
    let attempts = broker.attempts();
    broker.set_fault(None);
    app.wait_a_while(Duration::from_secs(config::RETRY_FIRST_SECONDS) * 3 / 2);
    assert_eq!(app.status(), "Disconnected");
    assert_eq!((broker.attempts(), broker.logins()), (attempts, 0));
}

fn profile() -> ConnectionProfile {
    ConnectionProfile {
        name: "Home".into(),
        host: "127.0.0.1".into(),
        ..ConnectionProfile::default()
    }
}

fn save(profile: ConnectionProfile) {
    storage::save_profiles(&ProfileCollection {
        profiles: vec![profile],
        ..ProfileCollection::default()
    })
    .unwrap();
}

fn trust(door: &TlsDoor) {
    TEST_SETTINGS.with_borrow_mut(|settings| {
        settings.test_certificate = Some(door.certificate.clone());
    });
}

/// Opens a saved connection that uses TLS.
fn open_tls<'a>(door: &TlsDoor, cx: &'a mut TestAppContext) -> TestApp<'a> {
    save(ConnectionProfile {
        port: door.port,
        use_tls: true,
        ..profile()
    });
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    app
}

#[gpui::test]
fn tls_can_be_switched_on_in_the_editor(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let door = TlsDoor::start(&broker, "127.0.0.1");
    trust(&door);
    let mut app = TestApp::start(cx);
    app.click("new-connection");
    app.fill("Profile name", "Home");
    app.fill("Broker host (without mqtt://)", "127.0.0.1");
    app.fill("Port", &door.port.to_string());
    app.click("editor-tls");
    app.click("editor-save");
    assert_works(&mut app, &broker);
    app.click("toggle-connection");
    app.wait_until("the goodbye", |_| broker.goodbyes() == 1);
}

#[gpui::test]
fn an_unknown_certificate_is_refused(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let door = TlsDoor::start(&broker, "127.0.0.1");
    let mut app = open_tls(&door, cx);
    app.wait_for_status("Connection failed");
    app.wait_for_banner("certificate");
    assert_eq!(broker.attempts(), 0);
}

#[gpui::test]
fn a_certificate_for_another_host_is_refused(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let door = TlsDoor::start(&broker, "other.example");
    trust(&door);
    let mut app = open_tls(&door, cx);
    app.wait_for_status("Connection failed");
    app.wait_for_banner("certificate");
    assert_eq!(broker.attempts(), 0);
}

#[gpui::test]
fn an_interrupted_tls_handshake_is_tried_again(cx: &mut TestAppContext) {
    let broker = Broker::start();
    let door = TlsDoor::start(&broker, "127.0.0.1");
    trust(&door);
    door.interrupt_handshakes(1);
    let mut app = open_tls(&door, cx);
    app.wait_until("the interruption", |_| door.interruptions_left() == 0);
    assert_works(&mut app, &broker);
}

#[gpui::test]
fn tls_to_a_broker_without_tls_fails_clearly(cx: &mut TestAppContext) {
    // The first bytes of its answer are not TLS.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut stream, _) = listener.accept().unwrap();
        assert!(stream.read(&mut [0; 4096]).unwrap() > 0);
        stream.write_all(&[0x20, 2, 0, 0, 0, 0, 0, 0]).ok();
        // Wait until the app hangs up.
        while matches!(stream.read(&mut [0; 4096]), Ok(read) if read > 0) {}
    });
    save(ConnectionProfile {
        port,
        use_tls: true,
        ..profile()
    });
    let mut app = TestApp::start(cx);
    app.click("open:Home");
    app.wait_for_status("Connection failed");
    app.wait_for_banner("TLS");
}
