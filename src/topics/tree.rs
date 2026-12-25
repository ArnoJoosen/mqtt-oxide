//! The topics as a tree: `home/kitchen/temp` has three levels.

use std::collections::{BTreeMap, VecDeque};

use super::{TopicNode, TopicStore};
use crate::config::{MAX_DEPTH, MAX_NODES, TOPIC_NAME_BUDGET};

#[derive(Clone, Copy)]
pub struct TopicRow {
    pub node: usize,
    pub depth: usize,
}

impl TopicStore {
    /// The node for one level below `parent`, or below the top when there is no parent.
    fn child(&self, parent: Option<usize>, label: &str) -> Option<usize> {
        let children = match parent {
            Some(index) => &self.nodes.get(index)?.children,
            None => &self.roots,
        };
        children.get(label).copied()
    }

    /// The node of a topic. Adds it when it is new, or gives nothing when a limit is reached.
    pub(super) fn find_or_add(&mut self, topic: &str) -> Option<usize> {
        let parts: Vec<_> = topic.split('/').collect();
        if topic.is_empty() || parts.len() > MAX_DEPTH {
            return None;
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
            + if new_topic { topic.len() * 2 } else { 0 };
        if self.nodes.len() + missing > MAX_NODES
            || self.topic_name_bytes + added_name_bytes > TOPIC_NAME_BUDGET
        {
            return None;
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

        parent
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
