mod connection;
mod header;
mod json_view;
mod message_panel;
mod profile_editor;
mod splitter;
mod topic_tree;
mod value_style;

use crate::{
    mqtt::{ConnectionState, Session},
    topics::TopicStore,
};
use gpui::{Context, DragMoveEvent, Entity, Subscription, Window, div, prelude::*, px, rgb, rgba};
use gpui_component::ActiveTheme;
use uuid::Uuid;

use crate::{profiles::ProfileCollection, storage};
use profile_editor::{ProfileEditor, ProfileEvent};

pub fn init(cx: &mut gpui::App) {
    gpui_component::init(cx);
    gpui_component::Theme::change(gpui_component::ThemeMode::Dark, None, cx);
}

pub struct MqttOxide {
    topic_tree_ratio: f32,
    profiles: ProfileCollection,
    menu_open: bool,
    editor: Option<Entity<ProfileEditor>>,
    editor_subscription: Option<Subscription>,
    profile_error: Option<String>,
    connection_state: ConnectionState,
    session: Option<Session>,
    mqtt_task: Option<gpui::Task<()>>,
    topics: TopicStore,
    selected_topic: Option<usize>,
    dropped_messages: u64,
    json: crate::json::JsonDocument,
}

impl MqttOxide {
    pub fn new(profiles: ProfileCollection) -> Self {
        Self {
            topic_tree_ratio: 0.28,
            profiles,
            menu_open: false,
            editor: None,
            editor_subscription: None,
            profile_error: None,
            connection_state: ConnectionState::Disconnected,
            session: None,
            mqtt_task: None,
            topics: TopicStore::default(),
            selected_topic: None,
            dropped_messages: 0,
            json: crate::json::JsonDocument::default(),
        }
    }

    fn select_profile(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let mut candidate = self.profiles.clone();
        candidate.selected_profile_id = Some(id);
        match storage::save_profiles(&candidate) {
            Ok(()) => {
                if self.profiles.selected_profile_id != candidate.selected_profile_id {
                    self.reset_connection(cx);
                }
                self.profiles = candidate;
                self.profile_error = None;
                self.menu_open = false;
            }
            Err(error) => self.profile_error = Some(format!("Could not select profile: {error:#}")),
        }
        cx.notify();
    }

    fn delete_profile(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let mut candidate = self.profiles.clone();
        if !candidate.remove_profile(id) {
            return;
        }
        match storage::save_profiles(&candidate) {
            Ok(()) => {
                if self.profiles.selected_profile_id != candidate.selected_profile_id {
                    self.reset_connection(cx);
                }
                self.profiles = candidate;
                self.profile_error = None;
            }
            Err(error) => {
                self.profile_error = Some(format!("Could not delete profile: {error:#}"));
            }
        }
        cx.notify();
    }

    fn open_editor(&mut self, id: Option<Uuid>, window: &mut Window, cx: &mut Context<Self>) {
        let profile = id.and_then(|id| {
            self.profiles
                .profiles
                .iter()
                .find(|profile| profile.id == id)
                .cloned()
        });
        let editor = cx.new(|cx| ProfileEditor::new(profile, window, cx));
        self.editor_subscription = Some(cx.subscribe(&editor, |this, editor, event, cx| {
            match event {
                ProfileEvent::Cancel => {
                    this.editor = None;
                    this.editor_subscription = None;
                }
                ProfileEvent::Save(profile) => {
                    let mut candidate = this.profiles.clone();
                    if let Some(existing) = candidate
                        .profiles
                        .iter_mut()
                        .find(|existing| existing.id == profile.id)
                    {
                        *existing = profile.clone();
                    } else {
                        candidate.profiles.push(profile.clone());
                    }
                    candidate.selected_profile_id = Some(profile.id);
                    match storage::save_profiles(&candidate) {
                        Ok(()) => {
                            this.reset_connection(cx);
                            this.profiles = candidate;
                            this.profile_error = None;
                            this.editor = None;
                            this.editor_subscription = None;
                        }
                        Err(error) => editor.update(cx, |editor, cx| {
                            editor.set_error(format!("Could not save profile: {error:#}"), cx);
                        }),
                    }
                }
            }
            cx.notify();
        }));
        let focus = editor.read(cx).initial_focus(cx);
        window.focus(&focus, cx);
        self.editor = Some(editor);
        self.menu_open = false;
        cx.notify();
    }
}

impl Render for MqttOxide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        message_panel::prepare(self);
        let available_width = (window.viewport_size().width - px(6.0)).max(px(0.0));
        let tree_width = available_width * self.topic_tree_ratio;

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(header::render(self, cx))
            .children(self.profile_error.as_ref().map(|message| {
                div()
                    .p_3()
                    .text_sm()
                    .bg(rgb(0x451a1a))
                    .text_color(rgb(0xfca5a5))
                    .child(message.clone())
            }))
            .children(self.connection_state.detail().map(|message| {
                div()
                    .p_3()
                    .text_sm()
                    .bg(rgb(0x302719))
                    .text_color(rgb(0xfbbf24))
                    .child(message.to_owned())
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .on_drag_move(cx.listener(
                        |this, event: &DragMoveEvent<splitter::ResizeTopicTree>, _window, cx| {
                            let available = f32::from(event.bounds.size.width - px(6.0));
                            if available <= 0.0 {
                                return;
                            }
                            let position =
                                f32::from(event.event.position.x - event.bounds.origin.x);
                            this.topic_tree_ratio = (position / available).clamp(0.2, 0.8);
                            cx.notify();
                        },
                    ))
                    .child(topic_tree::render(tree_width, self, cx))
                    .child(splitter::render())
                    .child(message_panel::render(self, cx)),
            )
            .children(self.editor.as_ref().map(|editor| {
                gpui::deferred(
                    div()
                        .id("profile-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .flex()
                        .items_center()
                        .justify_center()
                        .p_4()
                        .bg(rgba(0x000000a0))
                        .child(editor.clone()),
                )
                .with_priority(2)
            }))
    }
}
