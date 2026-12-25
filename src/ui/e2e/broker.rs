//! A small MQTT 3.1.1 broker for tests. It only sends what a test publishes, and it can
//! misbehave on purpose, see `Fault`.

use std::{
    io::{Read, Result, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{Arc, Mutex, MutexGuard},
    thread,
};

/// Something that goes wrong at the broker.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Accepts the connection, then never says anything.
    Silent,
    /// Closes every new connection.
    HangUp,
    /// Refuses every login with this MQTT return code.
    Refuse(u8),
    /// Answers every login with these bytes and closes the connection, like a web server.
    Answer(&'static [u8]),
    /// Never confirms subscriptions.
    NoSubscribeAnswer,
    /// Stops answering pings, like a connection that died without notice.
    NoPingAnswer,
    /// Never confirms the messages it gets.
    NoPublishAnswer,
}

/// A message that a client sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    pub topic: String,
    pub payload: Vec<u8>,
    pub qos: u8,
    pub retain: bool,
}

/// What the broker accepts. The default accepts everyone and everything.
#[derive(Clone, Default)]
pub struct Rules {
    /// The only username and password that may connect.
    pub login: Option<(&'static str, &'static str)>,
    /// Refuse the subscription to `$SYS/#`.
    pub deny_system_topics: bool,
}

#[derive(Default)]
struct State {
    rules: Rules,
    fault: Option<Fault>,
    /// Connections accepted so far, also those that never logged in.
    attempts: usize,
    /// Connections that are open now.
    connected: usize,
    /// Topic and payload of the messages every new subscriber gets.
    retained: Vec<(String, Vec<u8>)>,
    subscribers: Vec<TcpStream>,
    received: Vec<Received>,
    /// Successful logins so far.
    logins: usize,
    /// Clients that said goodbye before closing the connection.
    goodbyes: usize,
    stopped: bool,
}

pub struct Broker {
    pub port: u16,
    state: Arc<Mutex<State>>,
}

impl Broker {
    pub fn start() -> Self {
        Self::with_rules(Rules::default())
    }

    pub fn with_rules(rules: Rules) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("no free port for the broker");
        Self::listen(listener, rules)
    }

    /// Starts on a port that was free a moment ago.
    pub fn on_port(port: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("the port is in use");
        Self::listen(listener, Rules::default())
    }

    fn listen(listener: TcpListener, rules: Rules) -> Self {
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State {
            rules,
            ..State::default()
        }));
        let shared = state.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if lock(&shared).stopped {
                    return;
                }
                {
                    let mut state = lock(&shared);
                    state.attempts += 1;
                    state.connected += 1;
                }
                let shared = shared.clone();
                thread::spawn(move || {
                    // An error only means that this client is gone.
                    serve(stream, &shared).ok();
                    lock(&shared).connected -= 1;
                });
            }
        });
        Self { port, state }
    }

    /// Sends a message to every connected client.
    pub fn publish(&self, topic: &str, payload: impl AsRef<[u8]>) {
        self.send_raw(&publish_packet(topic, payload.as_ref(), false));
    }

    /// Makes the broker misbehave from now on, or behave again.
    pub fn set_fault(&self, fault: impl Into<Option<Fault>>) {
        lock(&self.state).fault = fault.into();
    }

    /// Sends bytes as they are to every connected client.
    pub fn send_raw(&self, bytes: &[u8]) {
        for subscriber in &mut lock(&self.state).subscribers {
            // A client that just left is not an error.
            subscriber.write_all(bytes).ok();
        }
    }

    /// Keeps a message for clients that connect later.
    pub fn retain(&self, topic: &str, payload: impl AsRef<[u8]>) {
        lock(&self.state)
            .retained
            .push((topic.into(), payload.as_ref().into()));
    }

    /// The messages that clients sent, oldest first.
    pub fn received(&self) -> Vec<Received> {
        lock(&self.state).received.clone()
    }

    /// Cuts every connection without a goodbye, like a network failure.
    pub fn drop_connections(&self) {
        for subscriber in lock(&self.state).subscribers.drain(..) {
            subscriber.shutdown(Shutdown::Both).ok();
        }
    }

    pub fn attempts(&self) -> usize {
        lock(&self.state).attempts
    }

    pub fn connected(&self) -> usize {
        lock(&self.state).connected
    }

    pub fn logins(&self) -> usize {
        lock(&self.state).logins
    }

    pub fn goodbyes(&self) -> usize {
        lock(&self.state).goodbyes
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        lock(&self.state).stopped = true;
        self.drop_connections();
        // Wakes the listener, so that its thread sees `stopped`.
        TcpStream::connect(("127.0.0.1", self.port)).ok();
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) -> Result<()> {
    loop {
        let (kind, body) = read_packet(&mut stream)?;
        let fault = lock(state).fault;
        match (kind >> 4, fault) {
            (_, Some(Fault::Silent))
            | (8, Some(Fault::NoSubscribeAnswer))
            | (12, Some(Fault::NoPingAnswer)) => {}
            (1, Some(Fault::HangUp)) => return Ok(()),
            (1, Some(Fault::Refuse(code))) => return stream.write_all(&[0x20, 2, 0, code]),
            (1, Some(Fault::Answer(bytes))) => return stream.write_all(bytes),
            // CONNECT
            (1, _) => {
                let mut state = lock(state);
                let accepted = state.rules.login.is_none_or(|(username, password)| {
                    login(&body) == Some((username.into(), password.into()))
                });
                if !accepted {
                    // 5: not authorized.
                    return stream.write_all(&[0x20, 2, 0, 5]);
                }
                state.logins += 1;
                stream.write_all(&[0x20, 2, 0, 0])?;
            }
            // PUBLISH
            (3, fault) => {
                let answer = fault != Some(Fault::NoPublishAnswer);
                take_message(kind, &body, answer, &mut stream, &mut lock(state))?;
            }
            // PUBREL, the second half of QoS 2
            (6, _) => stream.write_all(&packet(0x70, &body))?,
            // SUBSCRIBE
            (8, _) => {
                // Holding the lock until the client is listed keeps other messages from
                // arriving before the answer.
                let mut state = lock(state);
                let mut answer = vec![body[0], body[1]];
                let mut rest = &body[2..];
                while !rest.is_empty() {
                    let filter = take_string(&mut rest);
                    rest = &rest[1..]; // The requested QoS.
                    let denied = state.rules.deny_system_topics && filter.starts_with("$SYS");
                    answer.push(if denied { 0x80 } else { 0 });
                }
                stream.write_all(&packet(0x90, &answer))?;
                for (topic, payload) in &state.retained {
                    stream.write_all(&publish_packet(topic, payload, true))?;
                }
                state.subscribers.push(stream.try_clone()?);
            }
            // PINGREQ
            (12, _) => stream.write_all(&[0xd0, 0])?,
            // DISCONNECT
            (14, _) => {
                lock(state).goodbyes += 1;
                return Ok(());
            }
            _ => {}
        }
    }
}

/// Confirms a message and sends it to every subscriber, also to the one it came from.
fn take_message(
    kind: u8,
    body: &[u8],
    answer: bool,
    stream: &mut TcpStream,
    state: &mut State,
) -> Result<()> {
    let (qos, retain) = (kind >> 1 & 3, kind & 1 != 0);
    let mut rest = body;
    let topic = take_string(&mut rest);
    if qos > 0 {
        let (id, payload) = rest.split_at(2);
        rest = payload;
        if answer {
            // PUBACK for QoS 1, PUBREC for QoS 2.
            stream.write_all(&packet(if qos == 1 { 0x40 } else { 0x50 }, id))?;
        }
    }
    state.received.push(Received {
        topic: topic.clone(),
        payload: rest.to_vec(),
        qos,
        retain,
    });
    if !answer {
        return Ok(());
    }
    if retain {
        // An empty message only removes the old one.
        state.retained.retain(|(other, _)| *other != topic);
        if !rest.is_empty() {
            state.retained.push((topic.clone(), rest.to_vec()));
        }
    }
    let message = publish_packet(&topic, rest, false);
    for subscriber in &mut state.subscribers {
        subscriber.write_all(&message).ok();
    }
    Ok(())
}

/// The username and password in a CONNECT packet.
fn login(body: &[u8]) -> Option<(String, String)> {
    let flags = body[7];
    // Protocol name, level, flags and keep-alive; the app never sends a will.
    let mut rest = &body[10..];
    take_string(&mut rest); // The client id.
    let username = (flags & 0x80 != 0).then(|| take_string(&mut rest))?;
    let password = (flags & 0x40 != 0).then(|| take_string(&mut rest))?;
    Some((username, password))
}

/// Reads a string that starts with its length, and moves past it.
fn take_string(rest: &mut &[u8]) -> String {
    let length = usize::from(u16::from_be_bytes([rest[0], rest[1]]));
    let text = String::from_utf8_lossy(&rest[2..2 + length]).into_owned();
    *rest = &rest[2 + length..];
    text
}

fn read_packet(stream: &mut TcpStream) -> Result<(u8, Vec<u8>)> {
    let mut byte = [0];
    stream.read_exact(&mut byte)?;
    let kind = byte[0];
    let mut length = 0;
    for shift in [0, 7, 14, 21] {
        stream.read_exact(&mut byte)?;
        length |= usize::from(byte[0] & 0x7f) << shift;
        if byte[0] & 0x80 == 0 {
            break;
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    Ok((kind, body))
}

fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut packet = vec![kind];
    let mut length = body.len();
    loop {
        let byte = u8::try_from(length & 0x7f).unwrap();
        length >>= 7;
        packet.push(if length > 0 { byte | 0x80 } else { byte });
        if length == 0 {
            break;
        }
    }
    packet.extend_from_slice(body);
    packet
}

pub fn publish_packet(topic: &str, payload: &[u8], retained: bool) -> Vec<u8> {
    let mut body = u16::try_from(topic.len()).unwrap().to_be_bytes().to_vec();
    body.extend_from_slice(topic.as_bytes());
    body.extend_from_slice(payload);
    packet(0x30 | u8::from(retained), &body)
}
