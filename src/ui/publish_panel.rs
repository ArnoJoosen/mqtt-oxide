//! The form for sending a message, below the message inspector.

use gpui::{
    App, Context, DragMoveEvent, Entity, Focusable, Hsla, Pixels, Subscription, Window, div,
    prelude::*,
};
use gpui_component::{
    ActiveTheme, Disableable, IconName, Selectable, Sizable,
    button::{Button, ButtonVariants},
    input::{Enter, Input, InputEvent, InputState, Textarea, TextareaState},
};

use super::style::{self, StyleExt};
use super::{MqttOxide, message_panel, scale::rem, splitter};
use crate::{
    model::{PublishRequest, PublishStatus},
    state::ConnectionController,
};

/// The message being written in one tab. Every tab has its own, so a draft can never go to
/// the broker of another tab.
pub(super) struct PublishForm {
    pub(super) topic: Entity<InputState>,
    pub(super) message: Entity<TextareaState>,
    qos: u8,
    retain: bool,
    _subscriptions: [Subscription; 2],
}

impl PublishForm {
    fn new(window: &mut Window, cx: &mut Context<MqttOxide>) -> Self {
        let message = cx.new(|cx| TextareaState::new(window, cx).placeholder("Message"));
        let topic = cx.new(|cx| InputState::new(window, cx).placeholder("e.g. home/light"));
        let subscriptions = [
            cx.subscribe(&topic, |this, _, event: &InputEvent, cx| {
                this.draft_edited(event, cx);
            }),
            cx.subscribe(&message, |this, _, event: &InputEvent, cx| {
                this.draft_edited(event, cx);
            }),
        ];
        Self {
            topic,
            message,
            qos: 0,
            retain: false,
            _subscriptions: subscriptions,
        }
    }

    fn request(&self, cx: &App) -> PublishRequest {
        PublishRequest {
            topic: self.topic.read(cx).value().to_string(),
            payload: self.message.read(cx).value().as_bytes().to_vec(),
            qos: self.qos,
            retain: self.retain,
        }
    }
}

impl MqttOxide {
    /// Only the form of the selected tab is on screen, so that is the one being edited.
    fn draft_edited(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.active_mut().connection.draft_changed();
            cx.notify();
        }
    }

    /// The form of the selected tab, created the first time it is needed.
    pub(super) fn publish_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<&mut PublishForm> {
        let tab = self.tabs.active_tab_mut()?;
        Some(
            tab.view
                .publish_form
                .get_or_insert_with(|| PublishForm::new(window, cx)),
        )
    }

    /// Opens the publish form for a topic, ready to type the message.
    pub(super) fn publish_to(&mut self, topic: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.show_publish {
            self.toggle_publish(cx);
        }
        let Some(form) = self.publish_form(window, cx) else {
            return;
        };
        let (topic_input, message) = (form.topic.clone(), form.message.clone());
        let filled_in = topic_input.update(cx, |input, cx| {
            input.set_value(topic.to_owned(), window, cx);
            // The field drops tabs and line breaks. That would be a different topic.
            let same = input.value().as_ref() == topic;
            if !same {
                input.set_value("", window, cx);
            }
            same
        });
        let connection = &mut self.active_mut().connection;
        connection.draft_changed();
        if !filled_in {
            connection.refuse_publish(
                "This topic contains hidden characters, so you cannot publish to it.",
            );
        }
        window.focus(&message.focus_handle(cx), cx);
        cx.notify();
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        if self.manager_open || self.licenses.is_some() || self.editor.is_some() {
            return; // The form is behind a pop-up.
        }
        let Some(tab) = self.tabs.active_tab_mut() else {
            return;
        };
        if let Some(form) = &tab.view.publish_form {
            let request = form.request(cx);
            tab.workspace.connection.publish(request);
            cx.notify();
        }
    }
}

/// The message inspector, with the publish form below it when that is open. `corner` is how round
/// the window is at its bottom right.
pub(super) fn inspector_column(
    view: &MqttOxide,
    corner: Pixels,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement + use<> {
    let show = view.settings.show_publish;
    let form = show.then(|| render(view, gpui::relative(view.publish_ratio), cx));
    let inspector = message_panel::render(view, cx);
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .on_drag_move(cx.listener(
            |this, event: &DragMoveEvent<splitter::ResizePublish>, _, cx| {
                let (position, area) = (event.event.position.y, event.bounds);
                if let Some(ratio) = dragged_ratio(position, area.top(), area.bottom()) {
                    this.publish_ratio = ratio;
                    cx.notify();
                }
            },
        ))
        .child(inspector.when(!show, |panel| panel.rounded_br(corner)))
        .children(show.then(|| splitter::render_publish(cx)))
        .children(form.flatten().map(|form| form.rounded_br(corner)))
}

/// What came of the last message, and in which colour.
fn result(connection: &ConnectionController, cx: &App) -> Option<(String, Hsla)> {
    let muted = cx.theme().muted_foreground;
    Some(match connection.publish_status() {
        PublishStatus::Failed(error) => (error.clone(), cx.theme().danger),
        PublishStatus::Sending => ("Sending…".into(), muted),
        _ if !connection.is_connected() => ("Connect to a broker to publish.".into(), muted),
        PublishStatus::Sent => ("Sent".into(), cx.theme().success),
        PublishStatus::Confirmed => ("Confirmed by the broker".into(), cx.theme().success),
        PublishStatus::Idle => return None,
    })
}

/// What to know before sending this draft. An earlier failure says nothing about it, so that
/// does not hide the warning. After a success the draft is the message that was just sent.
fn warning(
    form: &PublishForm,
    connection: &ConnectionController,
    cx: &App,
) -> Option<&'static str> {
    let clears_retained = form.retain && form.message.read(cx).value().is_empty();
    let unsent = matches!(
        connection.publish_status(),
        PublishStatus::Idle | PublishStatus::Failed(_)
    );
    (clears_retained && unsent).then_some("An empty retained message clears the stored one.")
}

fn title_row(cx: &mut Context<MqttOxide>) -> impl IntoElement + use<> {
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .px_4()
        .py_2()
        .divider_bottom(cx)
        .child(div().text_heading().child("Publish"))
        .child(
            Button::new("close-publish")
                .debug_selector(|| "close-publish".into())
                .ghost()
                .xsmall()
                .icon(IconName::Close)
                .accessibility_label("Hide publish form")
                .tooltip("Hide publish form")
                .on_click(cx.listener(|this, _, _, cx| this.toggle_publish(cx))),
        )
}

/// The topic and the message.
fn fields(form: &PublishForm, cx: &App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    div()
        .id("publish-fields")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        // The text fields have no box of their own; the rows are the fields, like
        // the rows of the inspector above. Their built-in padding of 8 px, plus
        // the 8 px here, lines the text up with everything else.
        .child(
            div()
                .debug_selector(|| "publish-topic".into())
                .flex_shrink_0()
                .flex()
                .items_center()
                .pl_4()
                .pr_2()
                .py_1()
                .divider_bottom(cx)
                .child(div().text_xs().text_color(muted).child("Topic:"))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&form.topic).small().appearance(false)),
                ),
        )
        .child(
            div()
                .debug_selector(|| "publish-message".into())
                .flex_1()
                .min_h(rem(style::PUBLISH_MESSAGE_MIN_HEIGHT))
                .px_2()
                .py_2()
                .font_family("monospace")
                .child(
                    Textarea::new(&form.message)
                        .small()
                        .appearance(false)
                        .h(gpui::relative(1.0)),
                ),
        )
}

/// How to send it, what came of it, and the button.
fn send_row(
    form: &PublishForm,
    connection: &ConnectionController,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let result = result(connection, cx).map(|(text, color)| {
        div()
            .debug_selector(|| "publish-result".into())
            .text_color(color)
            .child(text)
    });
    let warning = warning(form, connection, cx).map(|text| {
        div()
            .debug_selector(|| "publish-warning".into())
            .text_color(cx.theme().warning)
            .child(text)
    });
    div()
        .flex_shrink_0()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_4()
        .py_2()
        .divider_top(cx)
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().text_xs().text_color(muted).child("QoS:"))
                .children([0u8, 1, 2].map(|qos| {
                    Button::new(("publish-qos", usize::from(qos)))
                        .debug_selector(|| format!("publish-qos:{qos}"))
                        .xsmall()
                        .label(qos.to_string())
                        .tooltip(match qos {
                            0 => "At most once, not confirmed",
                            1 => "At least once, confirmed by the broker",
                            _ => "Exactly once, confirmed by the broker",
                        })
                        .selected(qos == form.qos)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(form) = this.publish_form(window, cx) {
                                form.qos = qos;
                            }
                            this.active_mut().connection.draft_changed();
                            cx.notify();
                        }))
                })),
        )
        .child(
            Button::new("publish-retain")
                .debug_selector(|| "publish-retain".into())
                .xsmall()
                .label("Retain")
                .tooltip("The broker keeps this message for new subscribers")
                .selected(form.retain)
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(form) = this.publish_form(window, cx) {
                        form.retain = !form.retain;
                    }
                    this.active_mut().connection.draft_changed();
                    cx.notify();
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .children(result)
                .children(warning),
        )
        .child(
            div()
                .debug_selector(|| "publish-send".into())
                .flex_shrink_0()
                .child(
                    Button::new("publish-send")
                        .xsmall()
                        .label("Publish")
                        .disabled(!connection.can_publish())
                        .on_click(cx.listener(|this, _, _, cx| this.publish(cx))),
                ),
        )
}

/// The form under the message inspector. Empty until the tab's form exists.
fn render(
    view: &MqttOxide,
    height: gpui::DefiniteLength,
    cx: &mut Context<MqttOxide>,
) -> Option<impl IntoElement + Styled + use<>> {
    let form = view.tabs.active_tab()?.view.publish_form.as_ref()?;
    let connection = &view.active().connection;
    Some(
        div()
            .debug_selector(|| "publish-panel".into())
            .h(height)
            .flex_shrink_0()
            .w_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(cx.theme().background)
            // Before the text box sees it, which would add a line break.
            .capture_action(cx.listener(|this, enter: &Enter, _, cx| {
                if enter.secondary {
                    cx.stop_propagation();
                    this.publish(cx);
                }
            }))
            .child(title_row(cx))
            .child(fields(form, cx))
            .child(send_row(form, connection, cx)),
    )
}

/// Share of the inspector's height for a border dragged to `position`.
fn dragged_ratio(position: Pixels, top: Pixels, bottom: Pixels) -> Option<f32> {
    let available = f32::from(bottom - top);
    (available > 0.0).then(|| {
        (f32::from(bottom - position) / available)
            .clamp(style::PUBLISH_MIN_RATIO, style::PUBLISH_MAX_RATIO)
    })
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, MouseButton, TestAppContext, point, px, size};

    use crate::{
        model::{PublishStatus, ReceivedMessage},
        ui::{MqttOxide, header::tests::window_with_tabs, style},
    };

    // The form is switched on directly in these tests, because its button saves the settings.

    #[gpui::test]
    fn the_form_splits_the_inspector_and_can_be_resized(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(1, cx);
        cx.simulate_resize(size(px(900.0), px(600.0)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("publish-panel").is_none());
        view.update(cx, |view, cx| {
            view.settings.show_publish = true;
            cx.notify();
        });
        cx.run_until_parked();
        let panel = cx.debug_bounds("publish-panel").unwrap();
        let message = cx.debug_bounds("publish-message").unwrap();
        let send = cx.debug_bounds("publish-send").unwrap();
        assert!((panel.bottom() - px(600.0)).abs() < px(1.0), "{panel:?}");
        assert!(message.size.height >= px(style::PUBLISH_MESSAGE_MIN_HEIGHT));
        assert!(message.bottom() <= send.top(), "{message:?} {send:?}");
        assert!(send.bottom() <= panel.bottom());
        assert!(send.right() <= panel.right());

        let start = cx.debug_bounds("publish-splitter").unwrap().center();
        let end = point(start.x, px(250.0));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        for position in [start - point(px(0.0), px(10.0)), end] {
            cx.simulate_mouse_move(position, MouseButton::Left, Modifiers::default());
        }
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let top = cx.debug_bounds("publish-panel").unwrap().top();
        assert!((top - px(250.0)).abs() < px(6.0), "{top:?}");
    }

    #[gpui::test]
    fn the_hover_button_fills_the_topic_and_each_tab_keeps_its_draft(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(2, cx);
        cx.simulate_resize(size(px(900.0), px(600.0)));
        view.update(cx, |view, cx| {
            view.settings.show_publish = true;
            let explorer = &mut view.active_mut().explorer;
            explorer.topics.ingest(ReceivedMessage {
                topic: "lamp".into(),
                payload: b"on".to_vec(),
                original_size: 2,
                qos: 0,
                retained: false,
            });
            explorer.finish_batch(0);
            cx.notify();
        });
        cx.run_until_parked();
        let row = cx.debug_bounds("topic:lamp").unwrap().center();
        cx.simulate_mouse_move(row, None, Modifiers::default());
        cx.run_until_parked();
        let button = cx.debug_bounds("topic-publish:lamp").unwrap().center();
        cx.simulate_click(button, Modifiers::default());
        cx.run_until_parked();

        let topic = |view: &MqttOxide, cx: &gpui::App| {
            let form = view
                .tabs
                .active_tab()
                .unwrap()
                .view
                .publish_form
                .as_ref()
                .unwrap();
            (
                form.topic.read(cx).value().to_string(),
                form.message.read(cx).value().to_string(),
            )
        };
        // The message box has the focus, so typing goes there. Ctrl+Enter adds no line break.
        cx.simulate_input("off");
        cx.simulate_keystrokes("secondary-enter");
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            assert_eq!(topic(view, cx), ("lamp".into(), "off".into()));
        });
        view.update(cx, |view, cx| view.select_tab(1, cx));
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            assert_eq!(topic(view, cx), (String::new(), String::new()));
        });
        view.update(cx, |view, cx| view.select_tab(0, cx));
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            assert_eq!(topic(view, cx), ("lamp".into(), "off".into()));
        });
    }

    #[gpui::test]
    fn a_topic_the_field_cannot_hold_is_refused(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(1, cx);
        view.update_in(cx, |view, window, cx| {
            view.settings.show_publish = true;
            view.publish_to("sensor\t1", window, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            let form = view
                .tabs
                .get(0)
                .unwrap()
                .view
                .publish_form
                .as_ref()
                .unwrap();
            assert_eq!(form.topic.read(cx).value().as_ref(), "");
            assert!(matches!(
                view.active().connection.publish_status(),
                PublishStatus::Failed(_)
            ));
        });
        // Typing clears the message about the old topic.
        cx.simulate_input("x");
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            let status = view.active().connection.publish_status();
            assert_eq!(status, &PublishStatus::Idle);
        });
    }

    #[gpui::test]
    fn typing_goes_to_the_connection_manager_while_it_is_open(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(1, cx);
        view.update_in(cx, |view, window, cx| {
            view.settings.show_publish = true;
            view.publish_to("lamp", window, cx);
        });
        cx.run_until_parked();
        cx.simulate_input("on");
        view.update_in(cx, MqttOxide::open_manager);
        cx.run_until_parked();
        cx.simulate_input("home");
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            let form = view
                .tabs
                .get(0)
                .unwrap()
                .view
                .publish_form
                .as_ref()
                .unwrap();
            assert_eq!(form.message.read(cx).value().as_ref(), "on");
            assert_eq!(view.profile_filter.read(cx).value().as_ref(), "home");
        });
    }

    #[gpui::test]
    fn editing_a_profile_discards_the_draft(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(1, cx);
        view.update_in(cx, |view, window, cx| {
            view.settings.show_publish = true;
            view.publish_to("plant/valve", window, cx);
            let id = view.tabs.get(0).unwrap().workspace.profile_id.unwrap();
            view.reset_tabs_for(id);
            cx.notify();
        });
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            let form = view
                .tabs
                .get(0)
                .unwrap()
                .view
                .publish_form
                .as_ref()
                .unwrap();
            assert_eq!(form.topic.read(cx).value().as_ref(), "");
        });
    }
}
