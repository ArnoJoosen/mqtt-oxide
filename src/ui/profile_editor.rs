use gpui::{App, Context, Entity, EventEmitter, Focusable, Window, div, prelude::*};

use super::scale::rem;
use super::style::{self, StyleExt};

use crate::model::ConnectionProfile;
use gpui_component::{
    ActiveTheme, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Enter, Escape, Input, InputContentType, InputState},
};

pub(super) enum ProfileEvent {
    Save(ConnectionProfile),
    Cancel,
}

pub(super) struct ProfileEditor {
    draft: ConnectionProfile,
    name: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    username: Entity<InputState>,
    password: Entity<InputState>,
    error: Option<String>,
    editing: bool,
}

impl EventEmitter<ProfileEvent> for ProfileEditor {}

impl ProfileEditor {
    pub(super) fn new(
        profile: Option<ConnectionProfile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editing = profile.is_some();
        let draft = profile.unwrap_or_default();
        Self {
            name: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("e.g. Home broker")
                    .default_value(draft.name.clone())
            }),
            host: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("e.g. localhost")
                    .default_value(draft.host.clone())
            }),
            port: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(crate::config::DEFAULT_PORT.to_string())
                    .default_value(draft.port.to_string())
            }),
            username: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Optional")
                    .default_value(draft.username.clone())
            }),
            password: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Optional")
                    .default_value(draft.password.clone())
                    .masked(true)
            }),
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

    #[cfg(test)]
    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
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
            username: self.username.read(cx).value().to_string(),
            password: self.password.read(cx).value().to_string(),
        };
        if let Err(error) = profile.validate_for_connection() {
            self.set_error(error.to_string(), cx);
            return;
        }
        cx.emit(ProfileEvent::Save(profile));
    }
}

fn field(label: &'static str, input: &Entity<InputState>, cx: &App) -> gpui::Div {
    div()
        .debug_selector(|| format!("field:{label}"))
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(Input::new(input).when(label == "Password", |input| {
            input.content_type(InputContentType::Password).mask_toggle()
        }))
}

impl Render for ProfileEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = super::scale::content_width(window)
            < rem(style::EDITOR_COMPACT_BELOW).to_pixels(window.rem_size());
        div()
            .id("profile-editor")
            .w(rem(style::EDITOR_WIDTH))
            .max_w_full()
            .max_h_full()
            .overflow_y_scroll()
            .occlude()
            .flex()
            .flex_col()
            .gap_3()
            .p_5()
            .rounded_surface()
            .outline(cx)
            .bg(cx.theme().background)
            .floating_shadow()
            .tab_group()
            .on_action(cx.listener(|this, _: &Enter, _, cx| this.save(cx)))
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(ProfileEvent::Cancel)))
            .on_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                // Buttons do not use the input key context, so also handle Escape here.
                if event.keystroke.key == "escape" {
                    cx.emit(ProfileEvent::Cancel);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .text_size(rem(style::TEXT_DIALOG_TITLE))
                    .child(if self.editing {
                        "Edit connection"
                    } else {
                        "Add connection"
                    }),
            )
            .child(field("Profile name", &self.name, cx))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .when(compact, |row| row.flex_col())
                    .child(
                        field("Broker host (without mqtt://)", &self.host, cx)
                            .when(!compact, |field| field.flex_1()),
                    )
                    .child(field("Port", &self.port, cx).when(!compact, |field| {
                        field.w(rem(style::EDITOR_LABEL_WIDTH)).flex_shrink_0()
                    })),
            )
            .child(
                Checkbox::new("profile-tls")
                    .debug_selector(|| "editor-tls".into())
                    .label("Use TLS")
                    .checked(self.draft.use_tls)
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.draft.use_tls = *checked;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .when(compact, |row| row.flex_col())
                    .child(
                        field("Username", &self.username, cx)
                            .when(!compact, |field| field.flex_1()),
                    )
                    .child(
                        field("Password", &self.password, cx)
                            .when(!compact, |field| field.flex_1()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Credentials are saved in the local profiles JSON file."),
            )
            .children(self.error.as_ref().map(|error| {
                div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(error.clone())
            }))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel-profile")
                            .debug_selector(|| "editor-cancel".into())
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ProfileEvent::Cancel))),
                    )
                    .child(
                        Button::new("save-profile")
                            .debug_selector(|| "editor-save".into())
                            .small()
                            .primary()
                            .label("Save profile")
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            )
    }
}
