use super::ExplorerState;
use crate::json::JsonDocument;

/// Parsed view of the selected message, kept in step with the explorer selection.
#[derive(Default)]
pub struct InspectorState {
    pub json: JsonDocument,
}

impl InspectorState {
    /// Re-parses the selected message when it changed. Call after the selection or
    /// the selected topic's latest message changes, not while rendering.
    pub fn sync(&mut self, explorer: &ExplorerState) {
        let selected = explorer.selected.and_then(|index| {
            let node = explorer.topics.nodes.get(index)?;
            Some((index, node, node.latest.as_ref()?))
        });
        match selected {
            Some((index, node, message)) => self.json.sync(index, node.messages, message),
            None => self.json.clear(),
        }
    }

    pub fn clear(&mut self) {
        self.json.clear();
    }
}
