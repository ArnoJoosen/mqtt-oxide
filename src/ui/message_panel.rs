use gpui::{Context, div, prelude::*, px, rgb};

use super::{OxideMqtt, header::control, icons, json_view};
use crate::mqtt::ReceivedMessage;

pub(super) fn prepare(view: &mut OxideMqtt) {
    if let Some((index, node, message)) = view.selected_topic.and_then(|index| {
        let node = view.topics.nodes.get(index)?;
        Some((index, node, node.latest.as_ref()?))
    }) {
        view.json.sync(index, node.messages, message);
    } else {
        view.json.clear();
    }
}

pub(super) fn render(view: &OxideMqtt, cx: &mut Context<OxideMqtt>) -> impl IntoElement {
    let selected = view
        .selected_topic
        .and_then(|index| view.topics.nodes.get(index));
    let message = selected.and_then(|node| node.latest.as_ref());
    let structured = view.json.is_json() && !view.json.show_raw;

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(rgb(0x18181b))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_4()
                .border_b_1()
                .border_color(rgb(0x303036))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(div().text_size(px(18.0)).child("Message inspector"))
                        .children(message.map(|message| {
                            let can_copy =
                                message.original_size == 0 || !message.payload.is_empty();
                            let label = if message.payload.len() < message.original_size {
                                "Copy preview"
                            } else if text_preview(message).is_some() {
                                "Copy payload"
                            } else {
                                "Copy hex"
                            };
                            control()
                                .id("copy-payload")
                                .flex_shrink_0()
                                .text_color(rgb(if can_copy { 0xd4d4d8 } else { 0x71717a }))
                                .aria_label(label)
                                .tooltip(move |_, cx| cx.new(|_| icons::Tooltip(label)).into())
                                .child(icons::copy())
                                .child(label)
                                .when(can_copy, |button| {
                                    button
                                        .cursor_pointer()
                                        .hover(|style| style.bg(rgb(0x3f3f46)))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(message) = this
                                                .selected_topic
                                                .and_then(|index| this.topics.nodes.get(index))
                                                .and_then(|node| node.latest.as_ref())
                                            {
                                                let text = if message.original_size == 0 {
                                                    String::new()
                                                } else {
                                                    payload_preview(message)
                                                };
                                                cx.write_to_clipboard(
                                                    gpui::ClipboardItem::new_string(text),
                                                );
                                            }
                                        }))
                                })
                        })),
                )
                .child(
                    div().text_sm().text_color(rgb(0xa1a1aa)).child(
                        message
                            .map(|message| message.topic.clone())
                            .unwrap_or_else(|| "No topic selected".into()),
                    ),
                )
                .children(message.map(|message| {
                    div().text_xs().text_color(rgb(0xa1a1aa)).child(format!(
                        "{} bytes · QoS {} · {} · {} received",
                        message.original_size,
                        message.qos,
                        if message.retained {
                            "Retained delivery"
                        } else {
                            "Live delivery"
                        },
                        selected.map_or(0, |node| node.messages),
                    ))
                })),
        )
        .children(view.json.is_json().then(|| json_view::toolbar(view, cx)))
        .when(message.is_none(), |panel| {
            panel.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_6()
                    .child(div().text_size(px(22.0)).child("Your messages, in detail"))
                    .child(
                        div()
                            .text_sm()
                            .text_center()
                            .text_color(rgb(0xa1a1aa))
                            .child("Select a topic from the tree to inspect its latest message."),
                    ),
            )
        })
        .when(structured, |panel| panel.child(json_view::render(view, cx)))
        .children(message.filter(|_| !structured).map(|message| {
            div()
                .id(format!(
                    "message-payload-{}",
                    view.selected_topic.unwrap_or_default()
                ))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_4()
                .children((message.payload.len() < message.original_size).then(|| {
                    div()
                        .mb_3()
                        .text_sm()
                        .text_color(rgb(0xfbbf24))
                        .child(format!(
                            "Preview limited to {} of {} bytes.",
                            message.payload.len(),
                            message.original_size
                        ))
                }))
                .child(
                    div()
                        .font_family("monospace")
                        .text_sm()
                        .child(payload_preview(message)),
                )
        }))
}

fn text_preview(message: &ReceivedMessage) -> Option<&str> {
    let text = match std::str::from_utf8(&message.payload) {
        Ok(text) => Some(text),
        Err(error)
            if message.payload.len() < message.original_size && error.error_len().is_none() =>
        {
            std::str::from_utf8(&message.payload[..error.valid_up_to()]).ok()
        }
        Err(_) => None,
    }?;
    (!text
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t')))
    .then_some(text)
}

fn payload_preview(message: &ReceivedMessage) -> String {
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

    #[test]
    fn raw_previews_preserve_json_and_text_and_render_binary_as_hex() {
        let mut message = ReceivedMessage {
            topic: "test".into(),
            payload: br#"{"n":1}"#.to_vec(),
            original_size: 7,
            qos: 0,
            retained: false,
        };
        assert_eq!(payload_preview(&message), r#"{"n":1}"#);
        message.payload = b"hello".to_vec();
        assert_eq!(payload_preview(&message), "hello");
        message.payload = vec![0xff, 0x00];
        assert_eq!(payload_preview(&message), "ff 00");
        message.payload = b"hello\xc3".to_vec();
        message.original_size = 7;
        assert_eq!(payload_preview(&message), "hello");
    }
}
