//! Every limit, timeout and default of the app in one place. Change a value here and rebuild.
//!
//! Looks (sizes, widths, borders) live in `ui/style.rs`. Choices the user makes in the app,
//! such as the theme, are saved at runtime and live in `model/settings.rs`.

use std::time::Duration;

// ── Window ──────────────────────────────────────────────────────────────────────────────

/// Window size at startup, in logical pixels.
pub const WINDOW_WIDTH: f32 = 900.0;
pub const WINDOW_HEIGHT: f32 = 600.0;

// ── Connections and tabs ────────────────────────────────────────────────────────────────

/// How many connections (tabs) can be open at the same time. Each one has its own network
/// thread and message history.
pub const MAX_CONNECTIONS: usize = 8;
/// Connections listed under the "+" button before searching.
pub const QUICK_LIST_LENGTH: usize = 4;
/// The start page gets a search box above this many saved connections.
pub const SEARCH_BOX_ABOVE: usize = 4;
/// How many recently used connections are remembered.
pub const MAX_RECENT: usize = 32;
/// Filled in for a new connection.
pub const DEFAULT_HOST: &str = "localhost";
pub const DEFAULT_PORT: u16 = 1883;

// ── Network ─────────────────────────────────────────────────────────────────────────────

/// How often an idle connection is checked.
pub const KEEP_ALIVE: Duration = Duration::from_secs(30);
/// How long to wait for the broker to accept a connection, in seconds.
pub const CONNECT_TIMEOUT_SECONDS: u64 = 10;
/// How long to wait for the broker to confirm the topic subscriptions, in seconds.
pub const SUBSCRIBE_TIMEOUT_SECONDS: u64 = 10;
/// How long to wait until a published message is sent and confirmed.
pub const PUBLISH_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a disconnect may take before the connection is simply dropped.
/// Tests wait longer, so that a busy computer does not make them fail.
pub const DISCONNECT_TIMEOUT: Duration =
    Duration::from_millis(if cfg!(test) { 10_000 } else { 500 });
/// Wait before the first reconnect attempt, in seconds. Doubles after every failure.
pub const RETRY_FIRST_SECONDS: u64 = 1;
/// Longest wait between reconnect attempts, in seconds.
pub const RETRY_MAX_SECONDS: u64 = 30;
/// Largest MQTT packet sent or accepted, in bytes. A bigger one ends the connection.
pub const MAX_PACKET_BYTES: usize = 1024 * 1024;

// ── Message processing ──────────────────────────────────────────────────────────────────

/// Messages waiting for the UI, per connection. When full, new messages are dropped and
/// counted.
pub const MESSAGE_QUEUE: usize = 256;
/// How often the UI picks up waiting messages.
pub const POLL_INTERVAL: Duration = Duration::from_millis(33);
/// One pick-up stops after this many messages or this much time, so the UI stays smooth.
pub const BATCH_MESSAGES: usize = 512;
pub const BATCH_TIME: Duration = Duration::from_millis(8);

// ── Memory limits, per connection ───────────────────────────────────────────────────────

/// Largest part of a payload that is kept for display, in bytes.
pub const PREVIEW_BYTES: usize = 64 * 1024;
/// Payloads of all topics together, in bytes.
pub const PAYLOAD_BUDGET: usize = 32 * 1024 * 1024;
/// Entries in the topic tree, counting every level.
pub const MAX_NODES: usize = 20_000;
/// Levels in one topic name (`a/b/c` has three).
pub const MAX_DEPTH: usize = 128;
/// Topic names of all topics together, in bytes.
pub const TOPIC_NAME_BUDGET: usize = 16 * 1024 * 1024;

// ── History: activity panel and value graph ─────────────────────────────────────────────

/// Choices offered under "Keep history for", in minutes.
pub const HISTORY_CHOICES_MINUTES: [u32; 4] = [1, 5, 15, 60];
/// Used until the user picks one of the choices, in minutes.
pub const DEFAULT_HISTORY_MINUTES: u32 = 5;
/// Longest history accepted from the settings file, in minutes.
pub const MAX_HISTORY_MINUTES: u32 = 24 * 60;
/// The timeline and graph never zoom in further than this, in milliseconds.
pub const MIN_VISIBLE_HISTORY_MS: u64 = 10_000;
/// Spans the arrivals strip and the value graph can show, in milliseconds. They take the first
/// one that fits, so the scale stays the same for a while instead of changing with every message.
pub const HISTORY_SPANS_MS: [u64; 9] = [
    10_000, 30_000, 60_000, 120_000, 300_000, 600_000, 900_000, 1_800_000, 3_600_000,
];
/// They are redrawn this many times while a message crosses them: about once per pixel.
pub const HISTORY_STEPS: u64 = 400;
/// How often relative times are refreshed and old history is removed.
pub const HISTORY_REFRESH: Duration = Duration::from_secs(1);
/// Arrival times kept per topic (8 bytes each). The oldest are dropped first.
pub const MAX_ARRIVALS_PER_TOPIC: usize = 2000;
/// Arrival times kept across all topics (about 2 MB).
pub const ARRIVAL_BUDGET: usize = 250_000;
/// Numeric values kept per topic (16 bytes each). When full, the older half is thinned out.
pub const MAX_VALUES_PER_TOPIC: usize = 2000;
/// Numeric values kept across all topics (about 1.6 MB).
pub const VALUE_BUDGET: usize = 100_000;
/// When a budget is full, topics with fewer points than this take room from the topic that
/// has the most.
pub const SMALL_HISTORY: usize = 32;
/// Longer payloads are never treated as a number, in bytes.
pub const MAX_NUMBER_BYTES: usize = 64;
/// Points across the width of the value graph, about one per pixel.
pub const GRAPH_POINTS: u64 = 240;
