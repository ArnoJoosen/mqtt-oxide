//! The connection to a broker. The rest of the app only uses `Session`.
//!
//! - `session`: starts and stops a connection, and tells its state
//! - `worker`: talks to the broker, on a thread of its own
//! - `outbox`: the message that is being published
//! - `options`: address, login, TLS and timeouts
//! - `errors`: what went wrong, and whether trying again can help

mod errors;
mod options;
mod outbox;
mod session;
mod worker;

#[cfg(test)]
mod tests;

#[cfg(test)]
pub use options::TEST_SETTINGS;
pub use session::Session;
