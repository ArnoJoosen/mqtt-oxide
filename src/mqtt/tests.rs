use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Instant,
};

use super::*;
use crate::random::{self, Random};

fn broker(
    handler: impl FnOnce(TcpStream) -> Result<()> + Send + 'static,
) -> Result<(u16, thread::JoinHandle<Result<()>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let worker = thread::spawn(move || {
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
        handler(stream)
    });
    Ok((port, worker))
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
fn only_network_failures_are_retried() {
    let lost = || std::io::Error::from(ErrorKind::ConnectionReset);
    for error in [
        ConnectionError::Io(lost()),
        ConnectionError::NetworkTimeout,
        ConnectionError::MqttState(StateError::Io(lost())),
        ConnectionError::MqttState(StateError::ConnectionAborted),
        ConnectionError::MqttState(StateError::AwaitPingResp),
        ConnectionError::MqttState(StateError::Deserialization(lost().into())),
        ConnectionError::Tls(TlsError::Io(ErrorKind::UnexpectedEof.into())),
        ConnectionError::ConnectionRefused(ConnectReturnCode::ServiceUnavailable),
    ] {
        assert!(worth_retrying(&error), "{error}");
    }
    for error in [
        ConnectionError::ConnectionRefused(ConnectReturnCode::BadUserNamePassword),
        ConnectionError::MqttState(StateError::WrongPacket),
        ConnectionError::Tls(TlsError::Io(ErrorKind::InvalidData.into())),
    ] {
        assert!(!worth_retrying(&error), "{error}");
    }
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

#[test]
fn tls_and_the_login_are_only_used_when_asked_for() -> Result<()> {
    let settings = NetworkSettings::default();
    let plain = ConnectionProfile::default();
    assert!(matches!(
        options(&plain, &settings)?.transport(),
        Transport::Tcp
    ));
    assert!(options(&plain, &settings)?.credentials().is_none());
    let secure = ConnectionProfile {
        use_tls: true,
        username: "arno".into(),
        password: "secret".into(),
        ..plain
    };
    assert!(matches!(
        options(&secure, &settings)?.transport(),
        Transport::Tls(_)
    ));
    assert!(options(&secure, &settings)?.credentials().is_some());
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
