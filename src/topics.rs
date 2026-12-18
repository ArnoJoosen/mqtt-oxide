use std::collections::{BTreeMap, HashSet};

use crate::model::ReceivedMessage;

const MAX_NODES: usize = 20_000;
const MAX_DEPTH: usize = 128;
const TOPIC_NAME_BUDGET: usize = 16 * 1024 * 1024;
const PAYLOAD_BUDGET: usize = 32 * 1024 * 1024;

pub struct TopicNode {
    parent: Option<usize>,
    pub label: String,
    pub topic: Option<String>,
    pub children: BTreeMap<String, usize>,
    pub latest: Option<ReceivedMessage>,
    pub messages: u64,
}

#[derive(Clone, Copy)]
pub struct TopicRow {
    pub node: usize,
    pub depth: usize,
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
    topic_name_bytes: usize,
}

impl TopicStore {
    pub fn ingest(&mut self, mut message: ReceivedMessage) {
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
            let children = match parent {
                Some(index) => &self.nodes[index].children,
                None => &self.roots,
            };
            if let Some(&index) = children.get(*label) {
                parent = Some(index);
            } else {
                missing = 1;
                missing_label_bytes += label.len();
            }
        }
        let new_topic =
            missing > 0 || parent.is_some_and(|index| self.nodes[index].latest.is_none());
        let added_name_bytes = missing_label_bytes * 2
            + missing * std::mem::size_of::<Option<usize>>()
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
            let existing = match parent {
                Some(index) => self.nodes[index].children.get(label).copied(),
                None => self.roots.get(label).copied(),
            };
            let index = existing.unwrap_or_else(|| {
                let index = self.nodes.len();
                self.nodes.push(TopicNode {
                    parent,
                    label: label.into(),
                    topic: None,
                    children: BTreeMap::new(),
                    latest: None,
                    messages: 0,
                });
                // Only initialize new nodes; preserve branches the user has already opened.
                if system_topic {
                    self.collapsed.insert(index);
                }
                match parent {
                    Some(parent) => {
                        self.nodes[parent].children.insert(label.into(), index);
                    }
                    None => {
                        self.roots.insert(label.into(), index);
                    }
                }
                index
            });
            parent = Some(index);
        }

        let node = &mut self.nodes[parent.expect("a nonempty topic has at least one level")];
        if node.latest.is_none() {
            node.topic = Some(message.topic.clone());
            self.topic_count += 1;
        }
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
            if !self.collapsed.contains(&row.node) {
                pending.extend(self.nodes[row.node].children.values().rev().map(|&node| {
                    TopicRow {
                        node,
                        depth: row.depth + 1,
                    }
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
                payload: vec![b'x'; crate::model::PREVIEW_BYTES],
                original_size: crate::model::PREVIEW_BYTES,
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
}
