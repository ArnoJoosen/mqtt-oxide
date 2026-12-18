use crate::topics::TopicStore;

/// The topic tree together with the currently selected topic.
#[derive(Default)]
pub struct ExplorerState {
    pub topics: TopicStore,
    pub selected: Option<usize>,
}

impl ExplorerState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Number of topic nodes, used to detect structural changes across a batch of messages.
    pub fn node_count(&self) -> usize {
        self.topics.nodes.len()
    }

    /// Finishes a batch of ingested messages: rebuilds the visible rows when the tree grew
    /// and selects the first topic with a message if nothing is selected yet.
    pub fn finish_batch(&mut self, nodes_before: usize) {
        if self.topics.nodes.len() != nodes_before {
            self.topics.rebuild_rows();
        }
        if self.selected.is_none() {
            self.selected = self
                .topics
                .nodes
                .iter()
                .position(|node| node.latest.is_some());
        }
    }
}
