//! Everything received on one connection: the topics, their latest message and their history.
//!
//! - `tree`: finds and adds topics, and lists the rows to show
//! - `history`: arrival times and values over time, within a memory limit

mod history;
mod tree;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

pub use self::history::covered_window;
use self::{history::History, tree::TopicRow};
use crate::{
    config::{MAX_NUMBER_BYTES, PAYLOAD_BUDGET},
    model::ReceivedMessage,
};

pub struct TopicNode {
    parent: Option<usize>,
    pub label: String,
    pub topic: Option<String>,
    pub children: BTreeMap<String, usize>,
    pub latest: Option<ReceivedMessage>,
    pub messages: u64,
    /// When recent messages arrived, as milliseconds since the Unix epoch, oldest first.
    pub arrivals: VecDeque<u64>,
    /// Numeric payloads over time as (milliseconds since the Unix epoch, value). Only filled
    /// while value plotting is enabled.
    pub values: VecDeque<(u64, f64)>,
    /// Whether the latest payload is a plain number. Decided before the payload is truncated.
    pub numeric: bool,
}

#[derive(Default)]
pub struct TopicStore {
    /// Every level of every topic. A node never moves, so its index can be used as its id.
    pub nodes: Vec<TopicNode>,
    roots: BTreeMap<String, usize>,
    collapsed: HashSet<usize>,
    pub rows: Vec<TopicRow>,
    pub topic_count: usize,
    pub message_count: u64,
    pub ignored_messages: u64,
    payload_bytes: usize,
    topic_name_bytes: usize,
    history: History,
}

/// A whole payload that is a plain number ("21", "-3.5", "1e3"), as used for plotting.
pub fn parse_number(payload: &[u8]) -> Option<f64> {
    // Numbers are short; skip the UTF-8 check on large payloads.
    if payload.len() > MAX_NUMBER_BYTES {
        return None;
    }
    std::str::from_utf8(payload)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// The current time in milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

impl TopicStore {
    pub fn ingest(&mut self, message: ReceivedMessage) {
        self.ingest_at(message, now_ms());
    }

    /// Like `ingest`, with the arrival time given in milliseconds since the Unix epoch.
    pub fn ingest_at(&mut self, mut message: ReceivedMessage, at_ms: u64) {
        self.message_count += 1;
        let Some(index) = self.find_or_add(&message.topic) else {
            self.ignored_messages += 1;
            return;
        };
        // The value is read before the payload is truncated for storage.
        let number = parse_number(&message.payload);
        let Some(node) = self.nodes.get_mut(index) else {
            return;
        };
        if node.latest.is_none() {
            node.topic = Some(message.topic.clone());
            self.topic_count += 1;
        }
        node.numeric = number.is_some();
        self.payload_bytes -= node
            .latest
            .as_ref()
            .map_or(0, |previous| previous.payload.len());
        message
            .payload
            .truncate(PAYLOAD_BUDGET.saturating_sub(self.payload_bytes));
        // Release excess capacity as well as truncating length when the global budget is full.
        message.payload = message.payload.into_boxed_slice().into_vec();
        self.payload_bytes += message.payload.len();
        node.latest = Some(message);
        node.messages += 1;
        self.history.record(&mut self.nodes, index, at_ms, number);
    }

    /// Turns recording of numeric payloads on or off. Turning it off frees what was kept.
    pub fn set_record_values(&mut self, record: bool) {
        self.history.set_record_values(&mut self.nodes, record);
    }

    pub fn records_values(&self) -> bool {
        self.history.record_values
    }

    pub fn set_arrival_window(&mut self, window_ms: u64) {
        self.history.arrival_window_ms = window_ms;
    }

    /// How long arrival times are kept, in milliseconds.
    pub fn arrival_window(&self) -> u64 {
        self.history.window()
    }

    /// Drops history older than the retention window, on every topic.
    pub fn prune_arrivals(&mut self, now_ms: u64) {
        self.history.prune(&mut self.nodes, now_ms);
    }
}
