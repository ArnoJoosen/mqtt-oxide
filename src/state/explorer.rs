use crate::topics::TopicStore;

/// The topic tree together with the currently selected topic.
#[derive(Default)]
pub struct ExplorerState {
    pub topics: TopicStore,
    pub selected: Option<usize>,
}

impl ExplorerState {
    /// Clears everything but keeps the arrival-history window the user chose.
    pub fn reset(&mut self) {
        let window = self.topics.arrival_window();
        let record_values = self.topics.records_values();
        *self = Self::default();
        self.topics.set_arrival_window(window);
        self.topics.set_record_values(record_values);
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
