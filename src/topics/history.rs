//! When messages arrived and which numbers they had, within a fixed amount of memory for all
//! topics together. The totals and the order by size are kept here, next to the only code that
//! changes a history.

use std::collections::{BTreeSet, VecDeque};

use super::TopicNode;
use crate::config::{
    ARRIVAL_BUDGET, DEFAULT_HISTORY_MINUTES, MAX_ARRIVALS_PER_TOPIC, MAX_VALUES_PER_TOPIC,
    MIN_VISIBLE_HISTORY_MS, SMALL_HISTORY, VALUE_BUDGET,
};

/// How long arrival times are kept unless a window is set.
const DEFAULT_ARRIVAL_WINDOW_MS: u64 = DEFAULT_HISTORY_MINUTES as u64 * 60_000;

/// The span a history strip should show: the configured window, but no longer than the data
/// really reaches back, so a young history fills the strip instead of sitting in one corner.
pub fn covered_window(oldest: Option<u64>, now: u64, window_ms: u64) -> u64 {
    match oldest {
        Some(oldest) => now
            .saturating_sub(oldest)
            .clamp(MIN_VISIBLE_HISTORY_MS.min(window_ms), window_ms),
        None => window_ms,
    }
}

/// Topics sorted by how much history they hold, so the largest is found without looking at
/// every topic.
#[derive(Default)]
pub struct BySize(pub(super) BTreeSet<(usize, usize)>);

impl BySize {
    /// Call this whenever the history of a topic went from `before` to `after` entries.
    fn resized(&mut self, node: usize, before: usize, after: usize) {
        if before == after {
            return;
        }
        self.0.remove(&(before, node));
        if after > 0 {
            self.0.insert((after, node));
        }
    }

    fn largest(&self) -> Option<usize> {
        self.0.last().map(|&(_, node)| node)
    }
}

/// The limits and totals of the histories. The histories themselves are in the topics.
#[derive(Default)]
pub struct History {
    /// How long it is kept, in milliseconds (0 = the default).
    pub(super) arrival_window_ms: u64,
    pub(super) record_values: bool,
    pub(super) arrival_count: usize,
    pub(super) arrivals_by_size: BySize,
    pub(super) value_count: usize,
    pub(super) values_by_size: BySize,
}

impl History {
    /// How long it is kept, in milliseconds.
    pub fn window(&self) -> u64 {
        if self.arrival_window_ms == 0 {
            DEFAULT_ARRIVAL_WINDOW_MS
        } else {
            self.arrival_window_ms
        }
    }

    /// Turns recording of numeric payloads on or off. Turning it off frees what was kept.
    pub fn set_record_values(&mut self, nodes: &mut [TopicNode], record: bool) {
        self.record_values = record;
        if !record {
            for node in nodes {
                node.values = VecDeque::new();
            }
            self.value_count = 0;
            self.values_by_size = BySize::default();
        }
    }

    /// Drops what is older than the retention window, on every topic.
    pub fn prune(&mut self, nodes: &mut [TopicNode], now_ms: u64) {
        let cutoff = now_ms.saturating_sub(self.window());
        for (index, node) in nodes.iter_mut().enumerate() {
            let (arrivals, values) = (node.arrivals.len(), node.values.len());
            while node.arrivals.front().is_some_and(|&at| at < cutoff) {
                node.arrivals.pop_front();
                self.arrival_count -= 1;
            }
            while node.values.len() > 1 && node.values.front().is_some_and(|&(at, _)| at < cutoff) {
                node.values.pop_front();
                self.value_count -= 1;
            }
            self.arrivals_by_size
                .resized(index, arrivals, node.arrivals.len());
            self.values_by_size
                .resized(index, values, node.values.len());
        }
    }

    /// Adds one message to the history of a topic, within the limits. The value is only
    /// kept while values are recorded.
    pub fn record(
        &mut self,
        nodes: &mut [TopicNode],
        index: usize,
        at_ms: u64,
        value: Option<f64>,
    ) {
        let value = value.filter(|_| self.record_values);
        self.make_room(nodes, index, value.is_some());
        let cutoff = at_ms.saturating_sub(self.window());
        let Some(node) = nodes.get_mut(index) else {
            return;
        };
        let (arrivals, values) = (node.arrivals.len(), node.values.len());
        // Remember only when it arrived, not the payload, to keep memory use small.
        while node.arrivals.front().is_some_and(|&at| at < cutoff) {
            node.arrivals.pop_front();
            self.arrival_count -= 1;
        }
        let full =
            node.arrivals.len() >= MAX_ARRIVALS_PER_TOPIC || self.arrival_count >= ARRIVAL_BUDGET;
        if full && node.arrivals.pop_front().is_some() {
            self.arrival_count -= 1;
        }
        if self.arrival_count < ARRIVAL_BUDGET {
            node.arrivals.push_back(at_ms);
            self.arrival_count += 1;
        }
        while node.values.len() > 1 && node.values.front().is_some_and(|&(at, _)| at < cutoff) {
            node.values.pop_front();
            self.value_count -= 1;
        }
        if let Some(value) = value {
            if node.values.len() >= MAX_VALUES_PER_TOPIC {
                // Thin out the older half instead of dropping it, so a long window still
                // spans its full length, only with fewer points further back.
                let before = node.values.len();
                let half = before / 2;
                let mut thinned = VecDeque::with_capacity(before);
                thinned.extend(node.values.iter().take(half).step_by(2));
                thinned.extend(node.values.iter().skip(half));
                self.value_count -= before - thinned.len();
                node.values = thinned;
            }
            if self.value_count >= VALUE_BUDGET && node.values.pop_front().is_some() {
                self.value_count -= 1;
            }
            if self.value_count < VALUE_BUDGET {
                node.values.push_back((at_ms, value));
                self.value_count += 1;
            }
        }
        self.arrivals_by_size
            .resized(index, arrivals, node.arrivals.len());
        self.values_by_size
            .resized(index, values, node.values.len());
    }

    /// When a budget is full, a topic with little history takes a point from the topic that
    /// holds the most, so quiet or new topics are not starved by busy ones.
    fn make_room(&mut self, nodes: &mut [TopicNode], index: usize, wants_value: bool) {
        let Some(node) = nodes.get(index) else {
            return;
        };
        let wants_arrival =
            self.arrival_count >= ARRIVAL_BUDGET && node.arrivals.len() < SMALL_HISTORY;
        let wants_value =
            wants_value && self.value_count >= VALUE_BUDGET && node.values.len() < SMALL_HISTORY;
        if wants_arrival
            && let Some(largest) = self.arrivals_by_size.largest()
            && let Some(node) = nodes.get_mut(largest)
            && node.arrivals.pop_front().is_some()
        {
            let left = node.arrivals.len();
            self.arrival_count -= 1;
            self.arrivals_by_size.resized(largest, left + 1, left);
        }
        if wants_value
            && let Some(largest) = self.values_by_size.largest()
            && let Some(node) = nodes.get_mut(largest)
            && node.values.pop_front().is_some()
        {
            let left = node.values.len();
            self.value_count -= 1;
            self.values_by_size.resized(largest, left + 1, left);
        }
    }
}
