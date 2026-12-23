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
            if message.payload.len() < message.original_size && error.error_len().is_none() =>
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
            let mut document = crate::json::JsonDocument::default();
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
            let mut document = crate::json::JsonDocument::default();
            document.sync(0, 1, &message);
            assert_eq!(type_label(&message, &document), label);
            assert!(!is_scalar(&message, &document));
        }
        let mut message = message(b"42");
        message.original_size = 100;
        let mut document = crate::json::JsonDocument::default();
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
        let document = crate::json::JsonDocument::default();
        let mut dropped = message(b"");
        dropped.original_size = 10;
        assert_eq!(type_label(&dropped, &document), "unavailable");
        assert!(preview(&dropped).contains("memory limit"));
        // Valid UTF-8, but not readable text.
        let control = message(b"a\x07b");
        assert_eq!(type_label(&control, &document), "binary");
        assert_eq!(preview(&control), "61 07 62");
        assert_eq!(text_preview(&message(b"a\tb\r\n")), Some("a\tb\r\n"));
    }
}
