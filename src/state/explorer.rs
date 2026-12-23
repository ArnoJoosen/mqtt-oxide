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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::ReceivedMessage, state::InspectorState};

    fn receive(explorer: &mut ExplorerState, topic: &str, payload: &str) {
        let before = explorer.node_count();
        explorer.topics.ingest(ReceivedMessage {
            topic: topic.into(),
            payload: payload.into(),
            original_size: payload.len(),
            qos: 0,
            retained: false,
        });
        explorer.finish_batch(before);
    }

    #[test]
    fn the_first_message_is_selected_and_later_ones_do_not_take_over() {
        let mut explorer = ExplorerState::default();
        receive(&mut explorer, "home/temp", "21");
        let selected = explorer.selected.unwrap();
        assert_eq!(
            explorer.topics.topic_path(selected).as_deref(),
            Some("home/temp")
        );
        receive(&mut explorer, "a", "1");
        assert_eq!(explorer.selected, Some(selected));
    }

    #[test]
    fn a_reset_clears_the_topics_but_keeps_the_choices_of_the_user() {
        let mut explorer = ExplorerState::default();
        explorer.topics.set_arrival_window(60_000);
        explorer.topics.set_record_values(true);
        receive(&mut explorer, "home/temp", "21");
        explorer.reset();
        assert_eq!(explorer.node_count(), 0);
        assert!(explorer.topics.rows.is_empty() && explorer.selected.is_none());
        assert_eq!(explorer.topics.arrival_window(), 60_000);
        assert!(explorer.topics.records_values());
    }

    #[test]
    fn the_inspector_follows_the_selected_topic() {
        let mut explorer = ExplorerState::default();
        let mut inspector = InspectorState::default();
        receive(&mut explorer, "a", r#"{"on":true}"#);
        inspector.sync(&explorer);
        assert_eq!(inspector.json.copy_value("/on").as_deref(), Some("true"));
        receive(&mut explorer, "a", r#"{"on":false}"#);
        inspector.sync(&explorer);
        assert_eq!(inspector.json.copy_value("/on").as_deref(), Some("false"));
        explorer.selected = None;
        inspector.sync(&explorer);
        assert!(inspector.json.kind().is_none());
    }
}
