//! What went wrong with a connection, and what that means.

use std::io::ErrorKind;

use rumqttc::{ConnectReturnCode, ConnectionError, StateError, TlsError};

/// Whether connecting again can help. A refused login or a broken packet would only fail again.
pub fn worth_retrying(error: &ConnectionError) -> bool {
    match error {
        ConnectionError::MqttState(error) => match error {
            // The broker closed the connection or stopped answering, such as during a restart.
            // The last one means that it was cut in the middle of a packet.
            StateError::ConnectionAborted
            | StateError::AwaitPingResp
            | StateError::Io(_)
            | StateError::Deserialization(rumqttc::Error::Io(_)) => true,
            _ => false,
        },
        // The TLS library reports a bad certificate or answer as invalid data. Anything else
        // means that the connection was cut.
        ConnectionError::Tls(TlsError::Io(error)) => error.kind() != ErrorKind::InvalidData,
        ConnectionError::ConnectionRefused(code) => {
            matches!(code, ConnectReturnCode::ServiceUnavailable)
        }
        ConnectionError::Tls(_) | ConnectionError::NotConnAck(_) => false,
        _ => true,
    }
}

/// Whether the answer to the login was not MQTT, such as from a web server.
pub fn is_foreign_answer(error: &ConnectionError) -> bool {
    matches!(
        error,
        ConnectionError::NotConnAck(_) | ConnectionError::MqttState(StateError::Deserialization(_))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
