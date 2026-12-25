//! The side of a connection that talks to the broker.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use async_channel::{Sender, TrySendError};
use rumqttc::{
    AsyncClient, ClientError, ConnectionError, Event, EventLoop, Incoming, MqttOptions, Outgoing,
    Publish, QoS, SubAck, SubscribeFilter, SubscribeReasonCode,
};
use tokio::sync::oneshot;

use super::{
    errors::{is_foreign_answer, worth_retrying},
    options::NetworkSettings,
    outbox::Outbox,
    session::{connection_lost, set_state},
};
use crate::{
    config,
    model::{ConnectionState, ReceivedMessage},
};

/// Keeps the connection going until `cancelled` or a problem that trying again cannot solve.
pub async fn run(
    options: MqttOptions,
    settings: NetworkSettings,
    sender: Sender<ReceivedMessage>,
    state: Arc<Mutex<ConnectionState>>,
    dropped: Arc<AtomicU64>,
    outbox: Arc<Outbox>,
    mut cancelled: oneshot::Receiver<()>,
) {
    let (client, mut event_loop) = AsyncClient::new(options, 16);
    outbox.client.set(client.clone()).ok();
    event_loop
        .network_options
        .set_connection_timeout(settings.connect_timeout_seconds);
    let mut retry_seconds = config::RETRY_FIRST_SECONDS;
    let mut subscription_deadline = None;
    // Whether the current connection got past the login, and whether any connection did.
    let mut logged_in = false;
    let mut found_broker = false;

    loop {
        let result = tokio::select! {
            biased;
            _ = &mut cancelled => {
                // Only flush an existing connection; stopping must never open a new socket.
                if event_loop.network.is_some() {
                    say_goodbye(&client, &mut event_loop).await;
                }
                set_state(&state, ConnectionState::Disconnected);
                return;
            }
            () = tokio::time::sleep_until(subscription_deadline.unwrap_or_else(||
                tokio::time::Instant::now() + Duration::from_hours(24))),
                if subscription_deadline.is_some() => {
                set_state(&state, ConnectionState::Failed(format!("The broker did not acknowledge the topic subscriptions within {} seconds.", settings.subscribe_timeout.as_secs())));
                return;
            }
            () = outbox.reset_needed() => {
                subscription_deadline = None;
                logged_in = false;
                connection_lost(&state, &outbox, ConnectionState::Reconnecting(
                    "The broker did not confirm a message in time. Reconnecting.".into()
                ));
                forget_requests(&mut event_loop);
                continue;
            }
            result = event_loop.poll() => result,
        };

        if let Ok(event) = &result {
            outbox.observe(event);
        }
        match result {
            Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                logged_in = true;
                found_broker = true;
                set_state(&state, ConnectionState::Subscribing);
                subscription_deadline =
                    Some(tokio::time::Instant::now() + settings.subscribe_timeout);
                if let Err(error) = subscribe(&client) {
                    set_state(
                        &state,
                        ConnectionState::Failed(format!("Could not subscribe: {error}")),
                    );
                    return;
                }
            }
            Ok(Event::Incoming(Incoming::SubAck(ack))) => {
                subscription_deadline = None;
                let next = subscribed(&ack);
                let refused = matches!(next, ConnectionState::Failed(_));
                set_state(&state, next);
                if refused {
                    return;
                }
                retry_seconds = config::RETRY_FIRST_SECONDS;
            }
            Ok(Event::Incoming(Incoming::Publish(publish))) => {
                match sender.try_send(received(publish)) {
                    Err(TrySendError::Full(_)) => {
                        dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    // Closed means that the session is being dropped. `cancelled` was signalled
                    // first, so the next round says goodbye to the broker.
                    Ok(()) | Err(TrySendError::Closed(_)) => {}
                }
            }
            Ok(_) => {}
            Err(error) => {
                subscription_deadline = None;
                let foreign = !std::mem::take(&mut logged_in) && is_foreign_answer(&error);
                if let Some(problem) = final_problem(&error, foreign, found_broker) {
                    connection_lost(&state, &outbox, ConnectionState::Failed(problem));
                    return;
                }
                let reason = reason(&error, found_broker);
                connection_lost(
                    &state,
                    &outbox,
                    ConnectionState::Reconnecting(format!(
                        "{reason}. Retrying in {retry_seconds}s."
                    )),
                );
                forget_requests(&mut event_loop);
                tokio::select! {
                    _ = &mut cancelled => { set_state(&state, ConnectionState::Disconnected); return; }
                    () = tokio::time::sleep(Duration::from_secs(retry_seconds)) => {}
                }
                retry_seconds = (retry_seconds * 2).min(config::RETRY_MAX_SECONDS);
            }
        }
    }
}

/// Ends the connection and drops everything that was still to be sent, so that it does not go out
/// on the next connection. Call it after `connection_lost`: only then can the app not add a
/// message any more. Messages that were received stay.
fn forget_requests(event_loop: &mut EventLoop) {
    // Also takes what is still waiting in the channel of the client.
    event_loop.clean();
    event_loop.pending.clear();
    event_loop.state.collision = None;
}

/// Asks for all topics. `$SYS` is asked for by name, because `#` leaves it out.
fn subscribe(client: &AsyncClient) -> Result<(), ClientError> {
    client.try_subscribe_many([
        SubscribeFilter::new("#".into(), QoS::AtLeastOnce),
        SubscribeFilter::new("$SYS/#".into(), QoS::AtLeastOnce),
    ])
}

/// What the answer of the broker to `subscribe` means.
fn subscribed(ack: &SubAck) -> ConnectionState {
    let granted = |index| {
        let code = ack.return_codes.get(index);
        matches!(code, Some(SubscribeReasonCode::Success(_)))
    };
    if granted(0) {
        ConnectionState::Connected {
            system_topics: granted(1),
        }
    } else {
        ConnectionState::Failed(
            "The broker rejected the # subscription. Check this account's topic permissions."
                .into(),
        )
    }
}

/// Tells the broker that we leave on purpose, and waits a moment until that is sent.
async fn say_goodbye(client: &AsyncClient, event_loop: &mut EventLoop) {
    client.try_disconnect().ok();
    let sent = async {
        loop {
            match event_loop.poll().await {
                Ok(Event::Outgoing(Outgoing::Disconnect)) | Err(_) => break,
                _ => {}
            }
        }
    };
    tokio::time::timeout(config::DISCONNECT_TIMEOUT, sent)
        .await
        .ok();
}

/// Keeps only the start of a large payload.
fn received(publish: Publish) -> ReceivedMessage {
    let preview = publish.payload.get(..config::PREVIEW_BYTES);
    let preview = preview.unwrap_or(&publish.payload);
    ReceivedMessage {
        topic: publish.topic,
        original_size: publish.payload.len(),
        payload: preview.to_vec(),
        qos: publish.qos as u8,
        retained: publish.retain,
    }
}

/// The message for the user when trying again cannot help.
fn final_problem(error: &ConnectionError, foreign: bool, found_broker: bool) -> Option<String> {
    if foreign && !found_broker {
        return Some(
            "This address does not answer like an MQTT broker. Check the host and port.".into(),
        );
    }
    // Where a broker was before, a foreign answer is likely a proxy that reports a restart.
    (!foreign && !worth_retrying(error)).then(|| error.to_string())
}

/// Why the connection was lost, for the user.
fn reason(error: &ConnectionError, found_broker: bool) -> String {
    match error {
        // Some web servers wait forever for a login they understand.
        ConnectionError::NetworkTimeout if !found_broker => {
            "No MQTT broker answered at this address. Check the host and port".into()
        }
        error => error.to_string(),
    }
}
