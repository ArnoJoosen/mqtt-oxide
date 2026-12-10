use gpui::{Context, Entity, EventEmitter, Focusable, Window, div, prelude::*, px, rgb};

use super::{header::control, text_input::TextInput};
use crate::profiles::ConnectionProfile;

pub(super) enum ProfileEvent {
    Save(ConnectionProfile),
    Cancel,
}

pub(super) struct ProfileEditor {
    draft: ConnectionProfile,
    name: Entity<TextInput>,
    host: Entity<TextInput>,
    port: Entity<TextInput>,
    username: Entity<TextInput>,
    password: Entity<TextInput>,
    error: Option<String>,
    editing: bool,
}

impl EventEmitter<ProfileEvent> for ProfileEditor {}

impl ProfileEditor {
    pub(super) fn new(profile: Option<ConnectionProfile>, cx: &mut Context<Self>) -> Self {
        let editing = profile.is_some();
        let draft = profile.unwrap_or_default();
        Self {
            name: cx.new(|cx| TextInput::new(&draft.name, "e.g. Home broker", false, cx)),
            host: cx.new(|cx| TextInput::new(&draft.host, "e.g. localhost", false, cx)),
            port: cx.new(|cx| TextInput::new(&draft.port.to_string(), "1883", false, cx)),
            username: cx.new(|cx| TextInput::new(&draft.username, "Optional", false, cx)),
            password: cx.new(|cx| TextInput::new(&draft.password, "Optional", true, cx)),
            draft,
            error: None,
            editing,
        }
    }

    pub(super) fn initial_focus(&self, cx: &gpui::App) -> gpui::FocusHandle {
        self.name.focus_handle(cx)
    }

    pub(super) fn set_error(&mut self, message: String, cx: &mut Context<Self>) {
        self.error = Some(message);
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let port = match self.port.read(cx).value().trim().parse::<u16>() {
            Ok(port) if port != 0 => port,
            _ => {
                self.set_error("Port must be a number from 1 to 65535.".into(), cx);
                return;
            }
        };

        let profile = ConnectionProfile {
            id: self.draft.id,
            name: self.name.read(cx).value().trim().into(),
            host: self.host.read(cx).value().trim().into(),
            port,
            use_tls: self.draft.use_tls,
            username: self.username.read(cx).value().into(),
            password: self.password.read(cx).value().into(),
        };
        if let Err(error) = profile.validate() {
            self.set_error(error.to_string(), cx);
            return;
        }
        cx.emit(ProfileEvent::Save(profile));
    }
}

fn field(label: &'static str, input: &Entity<TextInput>) -> gpui::Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_sm().text_color(rgb(0xd4d4d8)).child(label))
        .child(input.clone())
}

impl Render for ProfileEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = window.viewport_size().width < px(420.0);
        div()
            .id("profile-editor")
            .w(px(680.0))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .occlude()
            .flex()
            .flex_col()
            .gap_3()
            .p_5()
            .rounded_lg()
            .border_1()
            .border_color(rgb(0x3f3f46))
            .bg(rgb(0x202024))
            .shadow_lg()
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => cx.emit(ProfileEvent::Cancel),
                    "enter" => this.save(cx),
                    "tab" => {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev(cx);
                        } else {
                            window.focus_next(cx);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(div().text_size(px(20.0)).child(if self.editing {
                "Edit connection"
            } else {
                "Add connection"
            }))
            .child(field("Profile name", &self.name))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .when(compact, |row| row.flex_col())
                    .child(
                        field("Broker host (without mqtt://)", &self.host)
                            .when(!compact, |field| field.flex_1()),
                    )
                    .child(
                        field("Port", &self.port)
                            .when(!compact, |field| field.w(px(112.0)).flex_shrink_0()),
                    ),
            )
            .child(
                control()
                    .id("profile-tls")
                    .cursor_pointer()
                    .child(if self.draft.use_tls {
                        "☑ Use TLS"
                    } else {
                        "☐ Use TLS"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.draft.use_tls = !this.draft.use_tls;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .when(compact, |row| row.flex_col())
                    .child(field("Username", &self.username).when(!compact, |field| field.flex_1()))
                    .child(
                        field("Password", &self.password).when(!compact, |field| field.flex_1()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0xa1a1aa))
                    .child("Credentials are saved in the local profiles JSON file."),
            )
            .children(self.error.as_ref().map(|error| {
                div()
                    .text_sm()
                    .text_color(rgb(0xfca5a5))
                    .child(error.clone())
            }))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        control()
                            .id("cancel-profile")
                            .cursor_pointer()
                            .child("Cancel")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ProfileEvent::Cancel))),
                    )
                    .child(
                        control()
                            .id("save-profile")
                            .cursor_pointer()
                            .bg(rgb(0x1d4ed8))
                            .child("Save profile")
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            )
    }
}
