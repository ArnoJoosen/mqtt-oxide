//! A session against a broker that sends exactly the given bytes.

use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};

use super::{Session, session::lock};
use crate::{
    config,
    model::{ConnectionProfile, ConnectionState, PublishRequest, PublishStatus},
    random::{self, Random},
};

fn broker(
    handler: impl FnOnce(TcpStream) -> Result<()> + Send + 'static,
) -> Result<(u16, thread::JoinHandle<Result<()>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let worker = thread::spawn(move || {
        let stream = accept(&listener)?;
        handler(stream)
    });
    Ok((port, worker))
}

fn accept(listener: &TcpListener) -> Result<TcpStream> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                ensure!(Instant::now() < deadline, "Client did not connect");
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(error.into()),
        }
    };
    // On Windows and macOS the connection inherits this from the listener.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    Ok(stream)
}

fn read_packet(stream: &mut TcpStream) -> Result<(u8, Vec<u8>)> {
    let mut byte = [0];
    stream.read_exact(&mut byte)?;
    let header = byte[0];
    let mut length = 0;
    let mut multiplier = 1;
    for _ in 0..4 {
        stream.read_exact(&mut byte)?;
        length += usize::from(byte[0] & 127) * multiplier;
        if byte[0] & 128 == 0 {
            ensure!(length <= 4096, "Unexpected packet size in test");
            let mut body = vec![0; length];
            stream.read_exact(&mut body)?;
            return Ok((header, body));
        }
        multiplier *= 128;
    }
    anyhow::bail!("Invalid remaining length")
}

fn acknowledge_connect(stream: &mut TcpStream) -> Result<()> {
    let (header, _) = read_packet(stream)?;
    assert_eq!(header, 0x10);
    stream.write_all(&[0x20, 2, 0, 0])?;
    Ok(())
}

fn acknowledge_subscriptions(stream: &mut TcpStream, grants: [u8; 2]) -> Result<()> {
    let (header, body) = read_packet(stream)?;
    assert_eq!(header, 0x82);
    let mut offset = 2;
    let mut filters = Vec::new();
    while offset < body.len() {
        let length = usize::from(u16::from_be_bytes([body[offset], body[offset + 1]]));
        offset += 2;
        filters.push(std::str::from_utf8(&body[offset..offset + length])?.to_owned());
        offset += length;
        assert_eq!(body[offset], 1); // Requested QoS 1.
        offset += 1;
    }
    assert_eq!(filters, ["#", "$SYS/#"]);
    stream.write_all(&[0x90, 4, body[0], body[1], grants[0], grants[1]])?;
    Ok(())
}

/// Runs a fake broker that accepts the connection and then hands over to `handler`.
fn connected_session(
    handler: impl FnOnce(&mut TcpStream) -> Result<()> + Send + 'static,
) -> Result<(Session, thread::JoinHandle<Result<()>>)> {
    let (port, worker) = broker(|mut stream| {
        acknowledge_connect(&mut stream)?;
        acknowledge_subscriptions(&mut stream, [1, 1])?;
        handler(&mut stream)
    })?;
    let session = session(port)?;
    wait_until(|| matches!(session.state(), ConnectionState::Connected { .. }))?;
    Ok((session, worker))
}

fn request(qos: u8, retain: bool) -> PublishRequest {
    PublishRequest {
        topic: "a/b".into(),
        payload: b"hi".to_vec(),
        qos,
        retain,
    }
}

fn session(port: u16) -> Result<Session> {
    Session::start(&ConnectionProfile {
        name: "Local test".into(),
        host: "127.0.0.1".into(),
        port,
        ..Default::default()
    })
}

/// Keeps the fake broker's socket open until the client hangs up. Closing it straight after
/// the `SubAck` can reset the connection before the client has read the reply.
fn hold_open(stream: &mut TcpStream) {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
    let mut buffer = [0; 64];
    while matches!(stream.read(&mut buffer), Ok(read) if read > 0) {}
}

fn wait_until(mut condition: impl FnMut() -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        ensure!(
            Instant::now() < deadline,
            "Timed out waiting for MQTT worker"
        );
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

#[test]
fn subscribes_receives_retained_payload_and_disconnects() -> Result<()> {
    let (port, worker) = broker(|mut stream| {
        acknowledge_connect(&mut stream)?;
        acknowledge_subscriptions(&mut stream, [1, 1])?;
        // QoS 0 retained PUBLISH: topic "home/temp", payload "21.5".
        stream.write_all(b"\x31\x0f\x00\x09home/temp21.5")?;
        assert_eq!(read_packet(&mut stream)?.0, 0xe0);
        Ok(())
    })?;
    let session = session(port)?;
    wait_until(|| !session.receiver.is_empty())?;
    let message = session.receiver.try_recv()?;
    assert_eq!(message.topic, "home/temp");
    assert_eq!(message.payload, b"21.5");
    assert!(message.retained);
    assert!(matches!(
        session.state(),
        ConnectionState::Connected {
            system_topics: true
        }
    ));
    drop(session);
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

#[test]
fn wildcard_denial_is_a_visible_terminal_error() -> Result<()> {
    let (port, worker) = broker(|mut stream| {
        acknowledge_connect(&mut stream)?;
        acknowledge_subscriptions(&mut stream, [0x80, 1])?;
        hold_open(&mut stream);
        Ok(())
    })?;
    let session = session(port)?;
    wait_until(|| matches!(session.state(), ConnectionState::Failed(_)))?;
    let state = session.state();
    let detail = state.detail().unwrap_or_default();
    assert!(
        detail.contains("# subscription"),
        "unexpected detail: {detail}"
    );
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

#[test]
fn system_topic_denial_keeps_normal_subscription_connected() -> Result<()> {
    let (port, worker) = broker(|mut stream| {
        acknowledge_connect(&mut stream)?;
        acknowledge_subscriptions(&mut stream, [1, 0x80])?;
        assert_eq!(read_packet(&mut stream)?.0, 0xe0);
        Ok(())
    })?;
    let session = session(port)?;
    wait_until(|| {
        matches!(
            session.state(),
            ConnectionState::Connected {
                system_topics: false
            }
        )
    })?;
    drop(session);
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

#[test]
fn full_ui_queue_drops_previews_without_blocking_disconnect() -> Result<()> {
    let (port, worker) = broker(|mut stream| {
        acknowledge_connect(&mut stream)?;
        acknowledge_subscriptions(&mut stream, [1, 1])?;
        for _ in 0..config::MESSAGE_QUEUE + 32 {
            stream.write_all(b"\x30\x04\x00\x01ax")?;
        }
        assert_eq!(read_packet(&mut stream)?.0, 0xe0);
        Ok(())
    })?;
    let session = session(port)?;
    wait_until(|| session.dropped_messages() > 0)?;
    assert_eq!(session.receiver.len(), config::MESSAGE_QUEUE);
    drop(session);
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

#[test]
fn publishes_with_every_qos() -> Result<()> {
    let (session, worker) = connected_session(|stream| {
        // QoS 0 has no packet id and no reply.
        assert_eq!(read_packet(stream)?, (0x31, b"\x00\x03a/bhi".to_vec()));
        let (header, body) = read_packet(stream)?;
        assert_eq!((header, &body[..5]), (0x32, &b"\x00\x03a/b"[..]));
        assert_eq!(&body[7..], b"hi");
        thread::sleep(Duration::from_millis(100));
        stream.write_all(&[0x40, 2, body[5], body[6]])?;
        let (header, body) = read_packet(stream)?;
        assert_eq!(header, 0x35);
        let id = [body[5], body[6]];
        stream.write_all(&[0x50, 2, id[0], id[1]])?;
        assert_eq!(read_packet(stream)?, (0x62, id.to_vec()));
        stream.write_all(&[0x70, 2, id[0], id[1]])?;
        assert_eq!(read_packet(stream)?.0, 0xe0);
        Ok(())
    })?;
    session.publish(request(0, true))?;
    wait_until(|| session.publish_status() == PublishStatus::Sent)?;
    session.publish(request(1, false))?;
    // The reply is held back, so a second message has to wait.
    assert_eq!(session.publish_status(), PublishStatus::Sending);
    assert!(session.publish(request(0, false)).is_err());
    wait_until(|| session.publish_status() == PublishStatus::Confirmed)?;
    session.publish(request(2, true))?;
    wait_until(|| session.publish_status() == PublishStatus::Confirmed)?;
    drop(session);
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

#[test]
fn losing_the_connection_fails_the_message_and_refuses_new_ones() -> Result<()> {
    let (session, worker) = connected_session(|stream| {
        assert_eq!(read_packet(stream)?.0, 0x32);
        Ok(()) // Hangs up without confirming.
    })?;
    session.publish(request(1, false))?;
    wait_until(|| matches!(session.publish_status(), PublishStatus::Failed(_)))?;
    assert!(session.publish(request(0, false)).is_err());
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

#[test]
fn an_invalid_message_does_not_end_the_connection() -> Result<()> {
    let (session, worker) = connected_session(|stream| {
        assert_eq!(read_packet(stream)?.0, 0xe0);
        Ok(())
    })?;
    let mut too_large = request(0, false);
    too_large.payload = vec![0; config::MAX_PACKET_BYTES];
    assert!(session.publish(too_large).is_err());
    let mut wildcard = request(0, false);
    wildcard.topic = "a/#".into();
    assert!(session.publish(wildcard).is_err());
    assert!(matches!(session.state(), ConnectionState::Connected { .. }));
    drop(session);
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

#[test]
fn an_unconfirmed_message_is_dropped_with_its_connection() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let worker = thread::spawn(move || -> Result<()> {
        let mut first = accept(&listener)?;
        acknowledge_connect(&mut first)?;
        acknowledge_subscriptions(&mut first, [1, 1])?;
        assert_eq!(read_packet(&mut first)?.0, 0x32); // Never confirmed.
        let mut second = accept(&listener)?;
        acknowledge_connect(&mut second)?;
        acknowledge_subscriptions(&mut second, [1, 1])?;
        // The next packet is the new message, not the old one again.
        let (header, body) = read_packet(&mut second)?;
        assert_eq!((header, &body[7..]), (0x32, &b"new"[..]));
        second.write_all(&[0x40, 2, body[5], body[6]])?;
        assert_eq!(read_packet(&mut second)?.0, 0xe0);
        Ok(())
    });
    let session = session(port)?;
    let connected = || matches!(session.state(), ConnectionState::Connected { .. });
    wait_until(connected)?;
    session.publish(request(1, false))?;
    wait_until(|| session.outbox.publishing().packet_id.is_some())?;
    // Pretend the time is up instead of waiting for it.
    session.outbox.publishing().started = Instant::now().checked_sub(config::PUBLISH_TIMEOUT);
    assert!(matches!(session.publish_status(), PublishStatus::Failed(_)));
    wait_until(|| !session.outbox.publishing().reset_needed)?;
    wait_until(connected)?;
    let mut next = request(1, false);
    next.payload = b"new".to_vec();
    session.publish(next)?;
    wait_until(|| session.publish_status() == PublishStatus::Confirmed)?;
    drop(session);
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

#[test]
fn an_oversized_message_stops_the_connection() -> Result<()> {
    let (port, worker) = broker(|mut stream| {
        acknowledge_connect(&mut stream)?;
        acknowledge_subscriptions(&mut stream, [1, 1])?;
        // A PUBLISH that says it is 2 MiB long.
        stream.write_all(&[0x30, 0x80, 0x80, 0x80, 0x01])?;
        hold_open(&mut stream);
        Ok(())
    })?;
    let session = session(port)?;
    // Trying again would get the same message again.
    wait_until(|| matches!(session.state(), ConnectionState::Failed(_)))?;
    worker.join().expect("broker thread panicked")?;
    Ok(())
}

/// Whatever a broker sends, the app notices the end of the connection. After a crash in the
/// background it would keep saying "connected".
#[test]
fn random_packets_do_not_stop_the_app_from_noticing_a_lost_connection() -> Result<()> {
    for seed in random::seeds(100) {
        let mut random = Random::new(seed);
        let mut bytes = Vec::new();
        for _ in 0..=random.below(5) {
            let mut packet = random
                .pick(&[
                    // PUBLISH with QoS 0, 1 and 2, then PUBREL, SUBACK, CONNACK and PINGRESP.
                    b"\x31\x0f\x00\x09home/temp21.5".as_slice(),
                    b"\x32\x07\x00\x01a\x00\x0721",
                    b"\x34\x07\x00\x01a\x00\x0821",
                    b"\x62\x02\x00\x08",
                    b"\x90\x04\x00\x01\x01\x80",
                    b"\x20\x02\x00\x00",
                    b"\xd0\x00",
                ])
                .to_vec();
            if random.below(3) > 0 {
                random.damage(&mut packet);
            }
            bytes.extend(packet);
        }
        let logged_in = random.below(4) > 0;
        let (port, worker) = broker(move |mut stream| {
            if logged_in {
                acknowledge_connect(&mut stream)?;
                acknowledge_subscriptions(&mut stream, [1, 1])?;
            } else {
                read_packet(&mut stream)?;
            }
            stream.write_all(&bytes)?;
            // Closes our side only, so that the app reads everything first.
            stream.shutdown(std::net::Shutdown::Write)?;
            hold_open(&mut stream);
            Ok(())
        })?;
        let session = session(port)?;
        wait_until(|| {
            matches!(
                session.state(),
                ConnectionState::Reconnecting(_) | ConnectionState::Failed(_)
            )
        })
        .with_context(|| format!("seed {seed}"))?;
        drop(session);
        worker.join().expect("broker thread panicked").ok();
    }
    Ok(())
}

/// The library notices a lost connection a moment before the app does. A message from that
/// moment must not reach the broker later, when nobody expects it.
#[test]
fn a_message_from_the_moment_the_connection_breaks_is_never_sent() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let (hang_up, may_hang_up) = std::sync::mpsc::channel::<()>();
    let worker = thread::spawn(move || -> Result<()> {
        let mut first = accept(&listener)?;
        acknowledge_connect(&mut first)?;
        acknowledge_subscriptions(&mut first, [1, 1])?;
        may_hang_up.recv()?;
        drop(first);
        let mut second = accept(&listener)?;
        acknowledge_connect(&mut second)?;
        acknowledge_subscriptions(&mut second, [1, 1])?;
        // Only the message that was sent again on purpose.
        let (header, body) = read_packet(&mut second)?;
        assert_eq!((header, &body[5..]), (0x30, &b"retry"[..]));
        assert_eq!(read_packet(&mut second)?.0, 0xe0);
        Ok(())
    });
    let session = session(port)?;
    let connected = || matches!(session.state(), ConnectionState::Connected { .. });
    wait_until(connected)?;
    {
        // While this is held, the networking thread cannot tell that the connection is lost.
        let state = lock(&session.state);
        hang_up.send(())?;
        wait_until(|| session.outbox.breaks.load(Ordering::SeqCst) == 1)?;
        session.hand_over(&state, request(0, false))?;
    }
    wait_until(|| matches!(session.publish_status(), PublishStatus::Failed(_)))?;
    wait_until(connected)?;
    // Enough time for the old message to go out, if it was still waiting somewhere.
    thread::sleep(Duration::from_millis(100));
    let mut retry = request(0, false);
    retry.payload = b"retry".to_vec();
    session.publish(retry)?;
    wait_until(|| session.publish_status() == PublishStatus::Sent)?;
    drop(session);
    worker.join().expect("broker thread panicked")?;
    Ok(())
}
