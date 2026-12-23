use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    config::{
        ARRIVAL_BUDGET, DEFAULT_HISTORY_MINUTES, MAX_ARRIVALS_PER_TOPIC, MAX_DEPTH, MAX_NODES,
        MAX_NUMBER_BYTES, MAX_VALUES_PER_TOPIC, MIN_VISIBLE_HISTORY_MS, PAYLOAD_BUDGET,
        SMALL_HISTORY, TOPIC_NAME_BUDGET, VALUE_BUDGET,
    },
    model::ReceivedMessage,
};

/// How long arrival times are kept unless a window is set.
const DEFAULT_ARRIVAL_WINDOW_MS: u64 = DEFAULT_HISTORY_MINUTES as u64 * 60_000;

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

#[derive(Clone, Copy)]
pub struct TopicRow {
    pub node: usize,
    pub depth: usize,
}

/// Topics sorted by how much history they hold, so the largest is found without looking at
/// every topic.
#[derive(Default)]
struct BySize(BTreeSet<(usize, usize)>);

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

#[derive(Default)]
pub struct TopicStore {
    pub nodes: Vec<TopicNode>,
    roots: BTreeMap<String, usize>,
    collapsed: HashSet<usize>,
    pub rows: Vec<TopicRow>,
    pub topic_count: usize,
    pub message_count: u64,
    pub ignored_messages: u64,
    payload_bytes: usize,
    arrival_count: usize,
    arrivals_by_size: BySize,
    /// How long arrival times are kept, in milliseconds (0 = the default).
    arrival_window_ms: u64,
    record_values: bool,
    value_count: usize,
    values_by_size: BySize,
    topic_name_bytes: usize,
}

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

    /// When a budget is full, a topic with little history takes a point from the topic that
    /// holds the most, so quiet or new topics are not starved by busy ones.
    fn make_room_for_small_topic(&mut self, index: usize, wants_value: bool) {
        let Some(node) = self.nodes.get(index) else {
            return;
        };
        let wants_arrival =
            self.arrival_count >= ARRIVAL_BUDGET && node.arrivals.len() < SMALL_HISTORY;
        let wants_value =
            wants_value && self.value_count >= VALUE_BUDGET && node.values.len() < SMALL_HISTORY;
        if wants_arrival
            && let Some(largest) = self.arrivals_by_size.largest()
            && let Some(node) = self.nodes.get_mut(largest)
            && node.arrivals.pop_front().is_some()
        {
            let left = node.arrivals.len();
            self.arrival_count -= 1;
            self.arrivals_by_size.resized(largest, left + 1, left);
        }
        if wants_value
            && let Some(largest) = self.values_by_size.largest()
            && let Some(node) = self.nodes.get_mut(largest)
            && node.values.pop_front().is_some()
        {
            let left = node.values.len();
            self.value_count -= 1;
            self.values_by_size.resized(largest, left + 1, left);
        }
    }

    /// The node for one level below `parent`, or below the top when there is no parent.
    fn child(&self, parent: Option<usize>, label: &str) -> Option<usize> {
        let children = match parent {
            Some(index) => &self.nodes.get(index)?.children,
            None => &self.roots,
        };
        children.get(label).copied()
    }

    /// Turns recording of numeric payloads on or off. Turning it off frees what was kept.
    pub fn set_record_values(&mut self, record: bool) {
        self.record_values = record;
        if !record {
            for node in &mut self.nodes {
                node.values = VecDeque::new();
            }
            self.value_count = 0;
            self.values_by_size = BySize::default();
        }
    }

    pub fn records_values(&self) -> bool {
        self.record_values
    }

    pub fn set_arrival_window(&mut self, window_ms: u64) {
        self.arrival_window_ms = window_ms;
    }

    /// How long arrival times are kept, in milliseconds.
    pub fn arrival_window(&self) -> u64 {
        if self.arrival_window_ms == 0 {
            DEFAULT_ARRIVAL_WINDOW_MS
        } else {
            self.arrival_window_ms
        }
    }

    /// Drops arrival times older than the retention window, on every topic.
    pub fn prune_arrivals(&mut self, now_ms: u64) {
        let cutoff = now_ms.saturating_sub(self.arrival_window());
        for (index, node) in self.nodes.iter_mut().enumerate() {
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

    /// Like `ingest`, with the arrival time given in milliseconds since the Unix epoch.
    pub fn ingest_at(&mut self, mut message: ReceivedMessage, at_ms: u64) {
        self.message_count += 1;
        let parts: Vec<_> = message.topic.split('/').collect();
        if message.topic.is_empty() || parts.len() > MAX_DEPTH {
            self.ignored_messages += 1;
            return;
        }

        let system_topic = parts.first().copied() == Some("$SYS");

        // Check the whole path before inserting so a rejected topic leaves no partial branches.
        let mut parent: Option<usize> = None;
        let mut missing = 0;
        let mut missing_label_bytes = 0;
        for label in &parts {
            if missing != 0 {
                missing += 1;
                missing_label_bytes += label.len();
                continue;
            }
            if let Some(index) = self.child(parent, label) {
                parent = Some(index);
            } else {
                missing = 1;
                missing_label_bytes += label.len();
            }
        }
        let new_topic = missing > 0
            || parent
                .and_then(|index| self.nodes.get(index))
                .is_some_and(|node| node.latest.is_none());
        let added_name_bytes = missing_label_bytes * 2
            + missing * size_of::<Option<usize>>()
            + if new_topic {
                message.topic.len() * 2
            } else {
                0
            };
        if self.nodes.len() + missing > MAX_NODES
            || self.topic_name_bytes + added_name_bytes > TOPIC_NAME_BUDGET
        {
            self.ignored_messages += 1;
            return;
        }

        self.topic_name_bytes += added_name_bytes;
        parent = None;
        for label in parts {
            let index = self.child(parent, label).unwrap_or_else(|| {
                let index = self.nodes.len();
                self.nodes.push(TopicNode {
                    parent,
                    label: label.into(),
                    topic: None,
                    children: BTreeMap::new(),
                    latest: None,
                    messages: 0,
                    arrivals: VecDeque::new(),
                    values: VecDeque::new(),
                    numeric: false,
                });
                // Only initialize new nodes; preserve branches the user has already opened.
                if system_topic {
                    self.collapsed.insert(index);
                }
                let siblings = match parent {
                    Some(parent) => self.nodes.get_mut(parent).map(|node| &mut node.children),
                    None => Some(&mut self.roots),
                };
                if let Some(siblings) = siblings {
                    siblings.insert(label.into(), index);
                }
                index
            });
            parent = Some(index);
        }

        let Some(index) = parent else {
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
        let value = number.filter(|_| self.record_values);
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
        self.record_history(index, at_ms, value);
    }

    /// Adds one message to the history of a topic, within the limits.
    fn record_history(&mut self, index: usize, at_ms: u64, value: Option<f64>) {
        self.make_room_for_small_topic(index, value.is_some());
        let cutoff = at_ms.saturating_sub(self.arrival_window());
        let Some(node) = self.nodes.get_mut(index) else {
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

    pub fn topic_path(&self, index: usize) -> Option<String> {
        let node = self.nodes.get(index)?;
        if let Some(topic) = &node.topic {
            return Some(topic.clone());
        }
        let mut parts = Vec::new();
        let mut current = Some(index);
        while let Some(index) = current {
            let node = self.nodes.get(index)?;
            parts.push(node.label.as_str());
            current = node.parent;
        }
        parts.reverse();
        Some(parts.join("/"))
    }

    pub fn rebuild_rows(&mut self) {
        self.rows.clear();
        let mut pending: Vec<_> = self
            .roots
            .values()
            .rev()
            .map(|&node| TopicRow { node, depth: 0 })
            .collect();
        while let Some(row) = pending.pop() {
            self.rows.push(row);
            if !self.collapsed.contains(&row.node)
                && let Some(node) = self.nodes.get(row.node)
            {
                pending.extend(node.children.values().rev().map(|&node| TopicRow {
                    node,
                    depth: row.depth + 1,
                }));
            }
        }
    }

    pub fn toggle(&mut self, node: usize) {
        if !self.collapsed.insert(node) {
            self.collapsed.remove(&node);
        }
        self.rebuild_rows();
    }

    pub fn is_collapsed(&self, node: usize) -> bool {
        self.collapsed.contains(&node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(topic: &str, payload: &str) -> ReceivedMessage {
        ReceivedMessage {
            topic: topic.into(),
            payload: payload.as_bytes().into(),
            original_size: payload.len(),
            qos: 1,
            retained: true,
        }
    }

    #[test]
    fn full_paths_include_unpublished_branches_and_preserve_empty_levels() {
        let mut store = TopicStore::default();
        for topic in [
            "home/kitchen/temperature",
            "a//b",
            "/",
            "$SYS/broker/uptime",
        ] {
            store.ingest(message(topic, "value"));
        }
        for (index, node) in store.nodes.iter().enumerate() {
            if let Some(topic) = node.topic.as_deref() {
                assert_eq!(store.topic_path(index).as_deref(), Some(topic));
            }
        }
        let kitchen = store
            .nodes
            .iter()
            .position(|node| node.label == "kitchen")
            .unwrap();
        assert!(store.nodes[kitchen].topic.is_none());
        assert_eq!(store.topic_path(kitchen).as_deref(), Some("home/kitchen"));
        let paths: Vec<_> = (0..store.nodes.len())
            .map(|index| store.topic_path(index).unwrap())
            .collect();
        assert!(paths.iter().any(|path| path == "a/"));
        assert!(paths.iter().any(|path| path == "$SYS/broker"));
        assert!(store.topic_path(usize::MAX).is_none());
    }

    #[test]
    fn topics_can_have_payloads_and_children_without_duplicates() {
        let mut store = TopicStore::default();
        store.ingest(message("home", "root"));
        store.ingest(message("home/kitchen/temperature", "20"));
        store.ingest(message("home/kitchen/temperature", "21"));
        store.rebuild_rows();
        assert_eq!(store.topic_count, 2);
        assert_eq!(store.message_count, 3);
        assert_eq!(store.rows.len(), 3);
        let leaf = &store.nodes[store.rows[2].node];
        assert_eq!(leaf.messages, 2);
        assert_eq!(leaf.latest.as_ref().unwrap().payload, b"21");
        let root = store.rows[0].node;
        store.toggle(root);
        assert_eq!(store.rows.len(), 1);
        store.toggle(root);
        assert_eq!(store.rows.len(), 3);
    }

    #[test]
    fn empty_levels_and_dollar_topics_remain_distinct_and_sorted() {
        let mut store = TopicStore::default();
        for topic in ["a//b", "a/b", "/", "$SYS/broker", "a/"] {
            store.ingest(message(topic, ""));
        }
        store.rebuild_rows();
        assert_eq!(store.topic_count, 5);
        let published: Vec<_> = store
            .rows
            .iter()
            .filter_map(|row| store.nodes[row.node].topic.as_deref())
            .collect();
        assert!(published.contains(&"a//b"));
        assert!(published.contains(&"a/b"));
        assert!(published.contains(&"/"));
        assert!(published.contains(&"a/"));
        assert_eq!(store.nodes[store.rows[0].node].label, "");
    }

    #[test]
    fn preview_budget_bounds_allocations_while_topic_metadata_still_updates() {
        let mut store = TopicStore::default();
        for index in 0..600 {
            store.ingest(ReceivedMessage {
                topic: format!("topic-{index}"),
                payload: vec![b'x'; crate::config::PREVIEW_BYTES],
                original_size: crate::config::PREVIEW_BYTES,
                qos: 0,
                retained: false,
            });
        }
        assert_eq!(store.topic_count, 600);
        assert!(store.payload_bytes <= PAYLOAD_BUDGET);
        let allocated: usize = store
            .nodes
            .iter()
            .filter_map(|node| node.latest.as_ref())
            .map(|message| message.payload.capacity())
            .sum();
        assert!(allocated <= PAYLOAD_BUDGET);
        assert!(store.nodes.iter().any(|node| {
            node.latest
                .as_ref()
                .is_some_and(|message| message.payload.is_empty())
        }));
    }

    #[test]
    fn topic_limit_rejects_new_nodes_but_existing_values_keep_updating() {
        let mut store = TopicStore::default();
        for index in 0..MAX_NODES {
            store.ingest(message(&format!("topic-{index}"), ""));
        }
        store.ingest(message("new/branch", "ignored"));
        assert_eq!(store.nodes.len(), MAX_NODES);
        assert_eq!(store.ignored_messages, 1);
        store.ingest(message("topic-0", "updated"));
        assert_eq!(store.nodes[0].latest.as_ref().unwrap().payload, b"updated");
    }

    #[test]
    fn excessive_depth_is_rejected_without_partial_branches() {
        let mut store = TopicStore::default();
        store.ingest(message(&vec!["a"; MAX_DEPTH + 1].join("/"), ""));
        assert!(store.nodes.is_empty());
        assert_eq!(store.ignored_messages, 1);
    }

    #[test]
    fn arrival_times_are_recorded_and_bounded() {
        let mut store = TopicStore::default();
        for i in 0..(MAX_ARRIVALS_PER_TOPIC as u64 + 50) {
            store.ingest_at(message("a/b", "x"), 1_000 + i);
        }
        store.ingest_at(message("c", "y"), 5);
        let node = store.nodes.iter().find(|node| node.label == "b").unwrap();
        assert_eq!(node.arrivals.len(), MAX_ARRIVALS_PER_TOPIC);
        assert_eq!(node.arrivals.front(), Some(&1_050));
        assert_eq!(
            node.arrivals.back(),
            Some(&(1_000 + MAX_ARRIVALS_PER_TOPIC as u64 + 49))
        );
        assert_eq!(node.messages, MAX_ARRIVALS_PER_TOPIC as u64 + 50);
        assert_eq!(store.arrival_count, MAX_ARRIVALS_PER_TOPIC + 1);
    }

    #[test]
    fn arrival_times_expire_after_the_window() {
        let mut store = TopicStore::default();
        store.set_arrival_window(10_000);
        store.ingest_at(message("a", "1"), 1_000);
        store.ingest_at(message("a", "2"), 5_000);
        store.ingest_at(message("b", "1"), 6_000);
        // Ingesting prunes the topic it touches.
        store.ingest_at(message("a", "3"), 14_000);
        let a = store.nodes.iter().find(|node| node.label == "a").unwrap();
        assert_eq!(a.arrivals, [5_000, 14_000]);
        // Idle topics are pruned by the periodic sweep.
        store.prune_arrivals(20_000);
        let a = store.nodes.iter().find(|node| node.label == "a").unwrap();
        let b = store.nodes.iter().find(|node| node.label == "b").unwrap();
        assert_eq!(a.arrivals, [14_000]);
        assert!(b.arrivals.is_empty());
        assert_eq!(store.arrival_count, 1);
        assert_eq!(a.messages, 3);
    }

    #[test]
    fn numbers_are_parsed_strictly() {
        assert_eq!(parse_number(b"21"), Some(21.0));
        assert_eq!(parse_number(b" -3.5\n"), Some(-3.5));
        assert_eq!(parse_number(b"1e3"), Some(1000.0));
        for bad in [
            &b"abc"[..],
            b"",
            b"nan",
            b"inf",
            b"{\"a\":1}",
            b"1 2",
            &[0xff, 0xfe],
        ] {
            assert_eq!(parse_number(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn values_are_only_recorded_when_enabled_and_expire_with_the_window() {
        let mut store = TopicStore::default();
        store.set_arrival_window(10_000);
        store.ingest_at(message("t", "1"), 1_000);
        assert!(store.nodes[0].values.is_empty());

        store.set_record_values(true);
        store.ingest_at(message("t", "2"), 2_000);
        store.ingest_at(message("t", "not a number"), 3_000);
        store.ingest_at(message("t", "4.5"), 4_000);
        assert_eq!(store.nodes[0].values, [(2_000, 2.0), (4_000, 4.5)]);
        assert_eq!(store.value_count, 2);

        store.prune_arrivals(13_000);
        assert_eq!(store.nodes[0].values, [(4_000, 4.5)]);
        assert_eq!(store.value_count, 1);

        // The newest value outlives the window so a quiet topic keeps a flat line.
        store.prune_arrivals(60_000);
        assert_eq!(store.nodes[0].values, [(4_000, 4.5)]);

        store.set_record_values(false);
        assert!(store.nodes[0].values.is_empty());
        assert_eq!(store.value_count, 0);
    }

    #[test]
    fn covered_window_follows_the_data_up_to_the_configured_window() {
        assert_eq!(covered_window(Some(0), 3_000_000, 3_600_000), 3_000_000);
        assert_eq!(covered_window(Some(0), 9_000_000, 3_600_000), 3_600_000);
        assert_eq!(covered_window(Some(590_000), 600_000, 3_600_000), 10_000);
        assert_eq!(covered_window(None, 600_000, 3_600_000), 3_600_000);
    }

    #[test]
    fn numeric_flag_survives_payload_truncation_and_ignores_large_payloads() {
        let mut store = TopicStore::default();
        store.ingest_at(message("t", "42"), 1_000);
        assert!(store.nodes[0].numeric);
        store.ingest_at(message("t", "hello"), 2_000);
        assert!(!store.nodes[0].numeric);
        store.ingest_at(message("t", &"1".repeat(100)), 3_000);
        assert!(!store.nodes[0].numeric);
    }

    #[test]
    fn a_full_value_history_is_thinned_not_truncated() {
        let mut store = TopicStore::default();
        store.set_arrival_window(10_000_000);
        store.set_record_values(true);
        for i in 0..(MAX_VALUES_PER_TOPIC as u64 + 10) {
            store.ingest_at(message("t", &i.to_string()), 1_000 + i);
        }
        let values = &store.nodes[0].values;
        // Still reaches back to the very first value and up to the newest.
        assert_eq!(values.front().map(|v| v.0), Some(1_000));
        assert_eq!(
            values.back().map(|v| v.1),
            Some(MAX_VALUES_PER_TOPIC as f64 + 9.0)
        );
        assert!(values.len() < MAX_VALUES_PER_TOPIC);
        assert_eq!(store.value_count, values.len());
    }

    /// What `BySize` should hold, counted from the topics themselves.
    fn sizes(store: &TopicStore, size: impl Fn(&TopicNode) -> usize) -> BTreeSet<(usize, usize)> {
        let sizes = store.nodes.iter().map(size).enumerate();
        sizes
            .filter(|&(_, size)| size > 0)
            .map(|(index, size)| (size, index))
            .collect()
    }

    /// Any order of messages, clean-ups and setting changes must leave the running totals
    /// equal to what is really stored, or the memory limits stop working.
    #[test]
    fn random_traffic_keeps_the_totals_correct() {
        for seed in 1..=20u64 {
            let mut random = seed;
            // A fixed sequence per seed, so a failure can be repeated.
            let mut next = move |limit: u64| {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                random % limit
            };
            let mut store = TopicStore::default();
            let mut now = 1_000_000;
            for step in 0..3000 {
                now += next(500);
                match next(100) {
                    0 => store.prune_arrivals(now),
                    1 => store.set_record_values(next(3) > 0),
                    2 => store.set_arrival_window((1 + next(5)) * 60_000),
                    _ => {
                        let topic = match next(3) {
                            0 => format!("a/{}", next(20)),
                            1 => format!("a/{}/{}", next(20), next(5)),
                            _ => "busy".to_owned(),
                        };
                        let payload = match next(3) {
                            0 => "text".repeat(usize::try_from(next(50)).unwrap()),
                            _ => next(1000).to_string(),
                        };
                        store.ingest_at(message(&topic, &payload), now);
                    }
                }
                if step % 100 != 0 {
                    continue;
                }
                let latest = || store.nodes.iter().filter_map(|node| node.latest.as_ref());
                let place = format!("seed {seed}, step {step}");
                assert_eq!(store.topic_count, latest().count(), "{place}");
                let bytes: usize = latest().map(|message| message.payload.len()).sum();
                assert_eq!(store.payload_bytes, bytes, "{place}");
                let arrivals: usize = store.nodes.iter().map(|node| node.arrivals.len()).sum();
                assert_eq!(store.arrival_count, arrivals, "{place}");
                let values: usize = store.nodes.iter().map(|node| node.values.len()).sum();
                assert_eq!(store.value_count, values, "{place}");
                assert_eq!(
                    store.arrivals_by_size.0,
                    sizes(&store, |node| node.arrivals.len())
                );
                assert_eq!(
                    store.values_by_size.0,
                    sizes(&store, |node| node.values.len())
                );
                let messages: u64 = store.nodes.iter().map(|node| node.messages).sum();
                assert_eq!(store.message_count, messages, "{place}");
            }
        }
    }

    /// Fills the history of all topics together up to the limit, without sending 350,000
    /// messages.
    fn full_store() -> TopicStore {
        let mut store = TopicStore::default();
        store.set_record_values(true);
        for index in 0..ARRIVAL_BUDGET / MAX_ARRIVALS_PER_TOPIC {
            store.ingest_at(message(&format!("busy/{index}"), "1"), 1_000);
        }
        for node in &mut store.nodes {
            if node.topic.is_none() {
                continue;
            }
            let missing = MAX_ARRIVALS_PER_TOPIC - node.arrivals.len();
            node.arrivals.extend(std::iter::repeat_n(1_000, missing));
            store.arrival_count += missing;
            let missing = (MAX_VALUES_PER_TOPIC - node.values.len())
                .min(VALUE_BUDGET.saturating_sub(store.value_count));
            node.values
                .extend(std::iter::repeat_n((1_000, 1.0), missing));
            store.value_count += missing;
        }
        assert_eq!(store.arrival_count, ARRIVAL_BUDGET);
        assert_eq!(store.value_count, VALUE_BUDGET);
        store.arrivals_by_size = BySize(sizes(&store, |node| node.arrivals.len()));
        store.values_by_size = BySize(sizes(&store, |node| node.values.len()));
        store
    }

    #[test]
    fn a_quiet_topic_still_gets_history_when_memory_is_full() {
        let mut store = full_store();
        for index in 0..10 {
            store.ingest_at(message("quiet", "2"), 1_001 + index);
        }
        let quiet = store.nodes.last().unwrap();
        assert_eq!(quiet.label, "quiet");
        assert_eq!((quiet.arrivals.len(), quiet.values.len()), (10, 10));
        assert_eq!(store.arrival_count, ARRIVAL_BUDGET);
        assert_eq!(store.value_count, VALUE_BUDGET);
    }

    #[test]
    fn a_busy_topic_replaces_its_own_history_when_memory_is_full() {
        let mut store = full_store();
        for index in 0..100 {
            store.ingest_at(message("busy/0", "2"), 1_001 + index);
        }
        assert_eq!(store.arrival_count, ARRIVAL_BUDGET);
        assert!(store.value_count <= VALUE_BUDGET);
        let arrivals: usize = store.nodes.iter().map(|node| node.arrivals.len()).sum();
        let values: usize = store.nodes.iter().map(|node| node.values.len()).sum();
        assert_eq!((arrivals, values), (store.arrival_count, store.value_count));
        let busy = store.nodes.iter().find(|node| node.label == "0").unwrap();
        assert_eq!(busy.arrivals.back(), Some(&1_100));
        assert_eq!(busy.values.back(), Some(&(1_100, 2.0)));
    }

    /// With a full memory and many topics, a message must not cost much more than usual.
    #[test]
    fn a_full_memory_does_not_make_messages_slow() {
        const TOPICS: usize = 15_000;
        let mut stores = [TopicStore::default(), full_store()];
        for store in &mut stores {
            store.set_record_values(true);
            for index in 0..TOPICS {
                store.ingest_at(message(&format!("quiet/{index}"), "1"), 1_001);
            }
        }
        // The fastest of a few rounds, so that other work on the computer does not matter.
        let mut fastest = [std::time::Duration::MAX; 2];
        for _ in 0..10 {
            for (store, fastest) in stores.iter_mut().zip(&mut fastest) {
                let start = std::time::Instant::now();
                for index in 0..500 {
                    store.ingest_at(message(&format!("quiet/{index}"), "2"), 1_002);
                }
                *fastest = start.elapsed().min(*fastest);
            }
        }
        let [normal, full] = fastest;
        assert!(full < normal * 5, "normal: {normal:?}, full: {full:?}");
    }

    #[test]
    fn long_topic_names_cannot_use_unlimited_memory() {
        let mut store = TopicStore::default();
        for index in 0..200 {
            let name = format!("{index}{}", "x".repeat(60_000));
            store.ingest(message(&name, ""));
        }
        assert!(store.topic_name_bytes <= TOPIC_NAME_BUDGET);
        assert!(store.ignored_messages > 0);
        assert_eq!(store.nodes.len() as u64 + store.ignored_messages, 200);
    }
}
