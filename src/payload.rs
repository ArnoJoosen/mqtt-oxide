use crate::model::ReceivedMessage;

pub fn type_label(message: &ReceivedMessage, document: &crate::json::JsonDocument) -> &'static str {
    if message.original_size == 0 {
        "empty"
    } else if message.payload.is_empty() {
        "unavailable"
    } else if message.payload.len() < message.original_size {
        "partial preview"
    } else if let Some(kind) = document.kind() {
        match kind {
            crate::json::JsonKind::Object => "JSON object",
            crate::json::JsonKind::Array => "JSON array",
            kind => kind.label(),
        }
    } else if text_preview(message).is_some() {
        "string"
    } else {
        "binary"
    }
}

pub fn is_scalar(message: &ReceivedMessage, document: &crate::json::JsonDocument) -> bool {
    message.original_size > 0
        && message.payload.len() == message.original_size
        && (document.kind().is_some_and(|kind| !kind.is_container())
            || (document.kind().is_none() && text_preview(message).is_some()))
}

pub fn scalar_value(message: &ReceivedMessage, document: &crate::json::JsonDocument) -> String {
    match document.kind() {
        Some(crate::json::JsonKind::String) => {
            document.copy_value("").unwrap_or_else(|| preview(message))
        }
        Some(kind) if !kind.is_container() => {
            text_preview(message).map_or_else(|| preview(message), |text| text.trim().to_owned())
        }
        _ => preview(message),
    }
}

pub fn text_preview(message: &ReceivedMessage) -> Option<&str> {
    let text = match std::str::from_utf8(&message.payload) {
        Ok(text) => Some(text),
        Err(error)
            // The end was cut off in the middle of a character. Not when nothing else is left.
            if message.payload.len() < message.original_size
                && error.error_len().is_none()
                && error.valid_up_to() > 0 =>
        {
            let valid = message.payload.get(..error.valid_up_to())?;
            std::str::from_utf8(valid).ok()
        }
        Err(_) => None,
    }?;
    (!text
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t')))
    .then_some(text)
}

pub fn preview(message: &ReceivedMessage) -> String {
    if message.original_size == 0 {
        return "Empty payload (0 bytes)".into();
    }
    if message.payload.is_empty() {
        return "Payload preview unavailable: memory limit reached.".into();
    }
    match text_preview(message) {
        Some(text) => text.to_owned(),
        None => message
            .payload
            .chunks(16)
            .map(|chunk| {
                chunk
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        json::JsonDocument,
        random::{self, Random},
    };

    /// Everything the inspector does with a message, for any payload.
    #[test]
    fn random_payloads_are_shown_and_copied_correctly() {
        for seed in random::seeds(2000) {
            let mut random = Random::new(seed);
            let mut message = message(&random.payload());
            if random.below(5) == 0 {
                // Only the start was kept, as with a large message.
                let kept = random.below(message.payload.len() + 1);
                message.payload.truncate(kept);
            }
            let mut document = JsonDocument::default();
            document.sync(0, 1, &message);

            let label = type_label(&message, &document);
            let shown = preview(&message);
            assert!(!label.is_empty() && !shown.is_empty());
            if is_scalar(&message, &document) {
                scalar_value(&message, &document);
            }
            if message.payload.len() < message.original_size {
                assert!(document.kind().is_none(), "half a message is not JSON");
                continue;
            }
            let json = serde_json::from_slice::<serde_json::Value>(&message.payload).ok();
            assert_eq!(document.kind().is_some(), json.is_some());
            let Some(json) = json else { continue };

            // Every row can be found, copied and folded, and the copy is the same value.
            let rows: Vec<_> = document.rows.iter().map(|row| row.path.clone()).collect();
            for path in &rows {
                let copied = document.copy_value(path).expect("a row has a value");
                match json.pointer(path).unwrap() {
                    serde_json::Value::String(text) => assert_eq!(copied, *text),
                    value => assert_eq!(
                        serde_json::from_str::<serde_json::Value>(&copied).unwrap(),
                        *value
                    ),
                }
                let before = document.rows.len();
                document.toggle(path);
                document.toggle(path);
                assert_eq!(document.rows.len(), before);
            }
            document.collapse_all();
            assert_eq!(document.rows.len(), 1);
            document.expand_all();
            assert!(document.rows.iter().map(|row| &row.path).eq(&rows));
        }
    }

    fn message(payload: &[u8]) -> ReceivedMessage {
        ReceivedMessage {
            topic: "test".into(),
            payload: payload.to_vec(),
            original_size: payload.len(),
            qos: 0,
            retained: false,
        }
    }

    #[test]
    fn detects_payload_types_and_copies_scalar_values() {
        for (payload, label, copied) in [
            ("42", "int", "42"),
            ("-42", "int", "-42"),
            (
                "123456789012345678901234567890",
                "int",
                "123456789012345678901234567890",
            ),
            ("21.5", "float", "21.5"),
            ("1e100", "float", "1e100"),
            ("  1.00  ", "float", "1.00"),
            ("hello", "string", "hello"),
            ("  hello  ", "string", "  hello  "),
            (r#""42""#, "string", "42"),
            (r#""hello\nworld""#, "string", "hello\nworld"),
            ("true", "bool", "true"),
            ("null", "null", "null"),
        ] {
            let message = message(payload.as_bytes());
            let mut document = JsonDocument::default();
            document.sync(0, 1, &message);
            assert_eq!(type_label(&message, &document), label, "{payload}");
            assert!(is_scalar(&message, &document));
            assert_eq!(scalar_value(&message, &document), copied, "{payload}");
            assert_eq!(preview(&message), payload);
        }
    }

    #[test]
    fn containers_binary_empty_and_partial_payloads_are_not_scalars() {
        for (bytes, label) in [
            (b"{}".as_slice(), "JSON object"),
            (b"[]".as_slice(), "JSON array"),
            (b"\xff\x00".as_slice(), "binary"),
            (b"".as_slice(), "empty"),
        ] {
            let message = message(bytes);
            let mut document = JsonDocument::default();
            document.sync(0, 1, &message);
            assert_eq!(type_label(&message, &document), label);
            assert!(!is_scalar(&message, &document));
        }
        let mut message = message(b"42");
        message.original_size = 100;
        let mut document = JsonDocument::default();
        document.sync(0, 1, &message);
        assert_eq!(type_label(&message, &document), "partial preview");
        assert!(!is_scalar(&message, &document));
    }

    #[test]
    fn raw_previews_preserve_json_and_text_and_render_binary_as_hex() {
        let mut message = ReceivedMessage {
            topic: "test".into(),
            payload: br#"{"n":1}"#.to_vec(),
            original_size: 7,
            qos: 0,
            retained: false,
        };
        assert_eq!(preview(&message), r#"{"n":1}"#);
        message.payload = b"hello".to_vec();
        assert_eq!(preview(&message), "hello");
        message.payload = vec![0xff, 0x00];
        assert_eq!(preview(&message), "ff 00");
        message.payload = b"hello\xc3".to_vec();
        message.original_size = 7;
        assert_eq!(preview(&message), "hello");
    }

    #[test]
    fn missing_and_unprintable_payloads_are_explained() {
        let document = JsonDocument::default();
        let mut dropped = message(b"");
        dropped.original_size = 10;
        assert_eq!(type_label(&dropped, &document), "unavailable");
        assert!(preview(&dropped).contains("memory limit"));
        // Valid UTF-8, but not readable text.
        let control = message(b"a\x07b");
        assert_eq!(type_label(&control, &document), "binary");
        assert_eq!(preview(&control), "61 07 62");
        assert_eq!(text_preview(&message(b"a\tb\r\n")), Some("a\tb\r\n"));
        // Only a part of the first character was kept.
        let mut cut = message(b"\xf0\x9f");
        cut.original_size = 100;
        assert_eq!(preview(&cut), "f0 9f");
    }
}
