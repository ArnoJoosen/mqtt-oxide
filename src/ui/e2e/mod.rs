//! End-to-end tests: the whole app in a headless window, connected over a real socket to a
//! small broker. A test clicks and types like a user, and checks what the app shows, what it
//! saves and what the broker receives.
//!
//! Controls are found by their `debug_selector`. Release builds leave those out.

mod app;
mod broker;
mod tls;
#[cfg(target_os = "linux")]
mod video;
#[cfg(not(target_os = "linux"))]
#[path = "no_video.rs"]
mod video;

mod connections;
mod messages;
mod network;
mod performance;
mod preferences;
mod publish;
