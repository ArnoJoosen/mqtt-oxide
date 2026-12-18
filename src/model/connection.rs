#[derive(Clone, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Subscribing,
    Connected { system_topics: bool },
    Reconnecting(String),
    Failed(String),
}

impl ConnectionState {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Connecting | Self::Subscribing | Self::Connected { .. } | Self::Reconnecting(_)
        )
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting…",
            Self::Subscribing => "Subscribing…",
            Self::Connected { .. } => "Connected",
            Self::Reconnecting(_) => "Reconnecting…",
            Self::Failed(_) => "Connection failed",
        }
    }

    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::Reconnecting(message) | Self::Failed(message) => Some(message),
            Self::Connected {
                system_topics: false,
            } => Some(
                "Connected to #. The broker did not allow $SYS/#; system topics are unavailable.",
            ),
            _ => None,
        }
    }
}
