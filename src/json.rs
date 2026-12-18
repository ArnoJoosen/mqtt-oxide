use std::collections::HashSet;

use serde_json::Value;

use crate::model::ReceivedMessage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonKind {
    Object,
    Array,
    String,
    Integer,
    Float,
    Boolean,
    Null,
}

impl JsonKind {
    fn of(value: &Value) -> Self {
        match value {
            Value::Object(_) => Self::Object,
            Value::Array(_) => Self::Array,
            Value::String(_) => Self::String,
            // Inspect the representation so large integers never pass through f64.
            Value::Number(number) if number.to_string().contains(['.', 'e', 'E']) => Self::Float,
            Value::Number(_) => Self::Integer,
            Value::Bool(_) => Self::Boolean,
            Value::Null => Self::Null,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Object => "object",
            Self::Array => "array",
            Self::String => "string",
            Self::Integer => "int",
            Self::Float => "float",
            Self::Boolean => "bool",
            Self::Null => "null",
        }
    }

    pub fn is_container(self) -> bool {
        matches!(self, Self::Object | Self::Array)
    }
}

pub struct JsonRow {
    pub path: String,
    pub key: String,
    pub text: String,
    pub kind: JsonKind,
    pub depth: usize,
    pub expandable: bool,
    pub collapsed: bool,
}

#[derive(Default)]
pub struct JsonDocument {
    source: Option<(usize, u64)>,
    value: Option<Value>,
    collapsed: HashSet<String>,
    pub rows: Vec<JsonRow>,
    pub show_raw: bool,
}

impl JsonDocument {
    pub fn sync(&mut self, topic: usize, revision: u64, message: &ReceivedMessage) {
        if self.source == Some((topic, revision)) {
            return;
        }
        if self.source.map(|(topic, _)| topic) != Some(topic) {
            self.collapsed.clear();
        }
        self.source = Some((topic, revision));
        // A truncated preview might happen to be valid JSON while omitting real data.
        self.value = (message.payload.len() == message.original_size)
            .then(|| serde_json::from_slice(&message.payload).ok())
            .flatten();
        self.collapsed.retain(|path| {
            self.value
                .as_ref()
                .and_then(|value| value.pointer(path))
                .is_some_and(expandable)
        });
        self.rebuild_rows();
    }

    pub fn clear(&mut self) {
        self.source = None;
        self.value = None;
        self.collapsed.clear();
        self.rows.clear();
    }

    pub fn kind(&self) -> Option<JsonKind> {
        self.value.as_ref().map(JsonKind::of)
    }

    pub fn copy_value(&self, path: &str) -> Option<String> {
        let value = self.value.as_ref()?.pointer(path)?;
        match value {
            // Leaf strings are useful as plain text; containers remain valid JSON.
            Value::String(value) => Some(value.clone()),
            value => serde_json::to_string_pretty(value).ok(),
        }
    }

    pub fn toggle(&mut self, path: &str) {
        if !self
            .value
            .as_ref()
            .and_then(|value| value.pointer(path))
            .is_some_and(expandable)
        {
            return;
        }
        if !self.collapsed.insert(path.into()) {
            self.collapsed.remove(path);
        }
        self.rebuild_rows();
    }

    pub fn expand_all(&mut self) {
        self.collapsed.clear();
        self.rebuild_rows();
    }

    pub fn collapse_all(&mut self) {
        self.collapsed.clear();
        if let Some(value) = self.value.as_ref() {
            collect_containers(value, "", &mut self.collapsed);
        }
        self.rebuild_rows();
    }

    fn rebuild_rows(&mut self) {
        self.rows.clear();
        if let Some(value) = self.value.as_ref() {
            append_rows(value, "", "root".into(), 0, &self.collapsed, &mut self.rows);
        }
    }
}

fn expandable(value: &Value) -> bool {
    match value {
        Value::Object(fields) => !fields.is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => false,
    }
}

fn child_path(parent: &str, key: &str) -> String {
    // JSON Pointer escapes keep keys containing / or ~ distinct from nested paths.
    format!("{parent}/{}", key.replace('~', "~0").replace('/', "~1"))
}

fn collect_containers(value: &Value, path: &str, output: &mut HashSet<String>) {
    if !expandable(value) {
        return;
    }
    output.insert(path.into());
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                collect_containers(value, &child_path(path, key), output);
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                collect_containers(value, &child_path(path, &index.to_string()), output);
            }
        }
        _ => {}
    }
}

fn append_rows(
    value: &Value,
    path: &str,
    key: String,
    depth: usize,
    collapsed_paths: &HashSet<String>,
    rows: &mut Vec<JsonRow>,
) {
    let expandable = expandable(value);
    let collapsed = expandable && collapsed_paths.contains(path);
    let kind = JsonKind::of(value);
    let text = match value {
        Value::Object(fields) => format!("{{{} fields}}", fields.len()),
        Value::Array(items) => format!("[{} items]", items.len()),
        Value::String(value) => serde_json::to_string(value).unwrap(),
        Value::Number(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Null => "null".into(),
    };
    rows.push(JsonRow {
        path: path.into(),
        key,
        text,
        kind,
        depth,
        expandable,
        collapsed,
    });
    if collapsed {
        return;
    }
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                append_rows(
                    value,
                    &child_path(path, key),
                    serde_json::to_string(key).unwrap(),
                    depth + 1,
                    collapsed_paths,
                    rows,
                );
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                append_rows(
                    value,
                    &child_path(path, &index.to_string()),
                    format!("[{index}]"),
                    depth + 1,
                    collapsed_paths,
                    rows,
                );
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(payload: &str) -> ReceivedMessage {
        ReceivedMessage {
            topic: "test".into(),
            payload: payload.as_bytes().into(),
            original_size: payload.len(),
            qos: 0,
            retained: false,
        }
    }

    #[test]
    fn distinguishes_integer_float_and_string_fields_without_losing_precision() {
        let mut document = JsonDocument::default();
        document.sync(0, 1, &message(r#"{"int":-42,"big":123456789012345678901234567890,"float":21.5,"exponent":1e100,"string":"42"}"#));
        for (path, expected) in [
            ("/int", JsonKind::Integer),
            ("/big", JsonKind::Integer),
            ("/float", JsonKind::Float),
            ("/exponent", JsonKind::Float),
            ("/string", JsonKind::String),
        ] {
            assert_eq!(
                document
                    .rows
                    .iter()
                    .find(|row| row.path == path)
                    .unwrap()
                    .kind,
                expected
            );
        }
    }

    #[test]
    fn copies_preserve_large_numbers_and_field_order() {
        let mut document = JsonDocument::default();
        document.sync(
            0,
            1,
            &message(r#"{"z":123456789012345678901234567890,"a":1}"#),
        );
        assert_eq!(
            document.copy_value("/z").as_deref(),
            Some("123456789012345678901234567890")
        );
        assert_eq!(document.rows[1].key, "\"z\"");
        let copied = document.copy_value("").unwrap();
        assert!(copied.find("\"z\"").unwrap() < copied.find("\"a\"").unwrap());
    }

    #[test]
    fn nested_objects_and_arrays_fold_independently() {
        let mut document = JsonDocument::default();
        document.sync(
            0,
            1,
            &message(r#"{"devices":[{"name":"a","online":true},{"name":"b"}],"n":2}"#),
        );
        assert!(document.kind().is_some());
        assert!(
            document
                .rows
                .iter()
                .any(|row| row.path == "/devices/0/name")
        );
        document.toggle("/devices/0");
        assert!(
            !document
                .rows
                .iter()
                .any(|row| row.path == "/devices/0/name")
        );
        assert!(
            document
                .rows
                .iter()
                .any(|row| row.path == "/devices/1/name")
        );
        document.toggle("/devices");
        assert!(!document.rows.iter().any(|row| row.path == "/devices/1"));
        document.expand_all();
        assert!(
            document
                .rows
                .iter()
                .any(|row| row.path == "/devices/0/name")
        );
        document.collapse_all();
        assert_eq!(document.rows.len(), 1);
        document.toggle("");
        assert!(
            document
                .rows
                .iter()
                .any(|row| row.path == "/devices" && row.collapsed)
        );
    }

    #[test]
    fn folding_survives_updates_and_unusual_keys_have_distinct_paths() {
        let mut document = JsonDocument::default();
        document.sync(1, 1, &message(r#"{"a/b":{"~x":1},"a":{"b":2}}"#));
        document.toggle("/a~1b");
        assert!(document.rows.iter().any(|row| row.path == "/a/b"));
        assert!(!document.rows.iter().any(|row| row.path == "/a~1b/~0x"));
        document.sync(1, 2, &message(r#"{"a/b":{"~x":3},"a":{"b":4}}"#));
        assert!(
            document
                .rows
                .iter()
                .any(|row| row.path == "/a~1b" && row.collapsed)
        );
        document.sync(2, 1, &message(r#"{"a/b":{"~x":3}}"#));
        assert!(document.rows.iter().any(|row| row.path == "/a~1b/~0x"));
    }

    #[test]
    fn detection_rejects_malformed_and_truncated_json_but_accepts_scalars() {
        let mut document = JsonDocument::default();
        document.sync(0, 1, &message("not JSON"));
        assert!(document.kind().is_none());
        let mut truncated = message("{}");
        truncated.original_size = 100;
        document.sync(0, 2, &truncated);
        assert!(document.kind().is_none());
        for (index, value) in ["null", "true", "42", r#""hello""#, "[]", "{}"]
            .iter()
            .enumerate()
        {
            document.sync(0, index as u64 + 3, &message(value));
            assert!(document.kind().is_some());
            assert_eq!(document.rows.len(), 1);
            assert!(!document.rows[0].expandable);
        }
    }

    #[test]
    fn copying_collapsed_sections_includes_all_descendants_and_strings_copy_as_text() {
        let mut document = JsonDocument::default();
        document.sync(
            0,
            1,
            &message(r#"{"devices":[{"name":"living room","n":2}],"online":true}"#),
        );
        document.collapse_all();
        let copied: Value =
            serde_json::from_str(&document.copy_value("/devices").unwrap()).unwrap();
        assert_eq!(copied[0]["name"], "living room");
        assert_eq!(
            document.copy_value("/devices/0/name").unwrap(),
            "living room"
        );
        assert_eq!(document.copy_value("/devices/0/n").unwrap(), "2");
        assert_eq!(document.copy_value("/online").unwrap(), "true");
        assert!(document.copy_value("/missing").is_none());
        let entire: Value = serde_json::from_str(&document.copy_value("").unwrap()).unwrap();
        assert!(entire.get("devices").is_some());
        assert!(entire.get("online").is_some());
    }
}
