//! The saved connections: finding, adding, changing and deleting them.

use gpui::{App, Context, Entity, Focusable, Window, prelude::*};
use uuid::Uuid;

use super::{
    MqttOxide,
    profile_editor::{ProfileEditor, ProfileEvent},
};
use crate::{config, model::ConnectionProfile, storage};

impl MqttOxide {
    pub(super) fn profile(&self, id: Uuid) -> Option<&ConnectionProfile> {
        self.profiles
            .profiles
            .iter()
            .find(|profile| profile.id == id)
    }

    pub(super) fn filter_visible(&self) -> bool {
        self.profiles.profiles.len() > config::SEARCH_BOX_ABOVE
    }

    /// Saved connections matching the search box (all of them while it is hidden or empty).
    pub(super) fn visible_profiles(&self, cx: &App, filtering: bool) -> Vec<&ConnectionProfile> {
        let query = if filtering {
            self.profile_filter.read(cx).value().trim().to_lowercase()
        } else {
            String::new()
        };
        let mut matches: Vec<_> = self
            .profiles
            .profiles
            .iter()
            .filter(|profile| {
                query.is_empty()
                    || profile.name.to_lowercase().contains(&query)
                    || profile.host.to_lowercase().contains(&query)
            })
            .collect();
        // Recently opened connections first, then the rest alphabetically.
        matches.sort_by_cached_key(|profile| {
            (
                self.settings.recent_rank(profile.id).unwrap_or(usize::MAX),
                profile.name.to_lowercase(),
            )
        });
        matches
    }

    pub(super) fn clear_filter(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.profile_filter
            .update(cx, |filter, cx| filter.set_value("", window, cx));
    }

    pub(super) fn open_manager(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_filter(window, cx);
        self.close_menus();
        self.manager_open = true;
        // Otherwise typing would still go to the publish form behind the pop-up.
        let search = self.profile_filter.focus_handle(cx);
        window.focus(&search, cx);
        self.pending_delete = None;
        cx.notify();
    }

    pub(super) fn close_manager(&mut self, cx: &mut Context<Self>) {
        self.manager_open = false;
        self.pending_delete = None;
        cx.notify();
    }

    pub(super) fn open_editor(
        &mut self,
        id: Option<Uuid>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let profile = id.and_then(|id| self.profile(id)).cloned();
        let editor = cx.new(|cx| ProfileEditor::new(profile, window, cx));
        self.editor_subscription = Some(cx.subscribe(&editor, |this, editor, event, cx| {
            match event {
                ProfileEvent::Cancel => {
                    this.editor = None;
                    this.editor_subscription = None;
                }
                ProfileEvent::Save(profile) => this.save_profile(profile, &editor, cx),
            }
            cx.notify();
        }));
        let focus = editor.read(cx).initial_focus(cx);
        window.focus(&focus, cx);
        self.editor = Some(editor);
        self.close_menus();
        cx.notify();
    }

    /// Saves what was typed in the editor. The editor stays open when that fails.
    fn save_profile(
        &mut self,
        profile: &ConnectionProfile,
        editor: &Entity<ProfileEditor>,
        cx: &mut Context<Self>,
    ) {
        let mut candidate = self.profiles.clone();
        let mut existing = candidate.profiles.iter_mut();
        let is_new = if let Some(existing) = existing.find(|other| other.id == profile.id) {
            existing.clone_from(profile);
            false
        } else {
            candidate.profiles.push(profile.clone());
            true
        };
        if let Err(error) = storage::save_profiles(&candidate) {
            editor.update(cx, |editor, cx| {
                editor.set_error(format!("Could not save profile: {error:#}"), cx);
            });
            return;
        }
        self.profiles = candidate;
        self.profile_error = None;
        self.editor = None;
        self.editor_subscription = None;
        if is_new {
            // A new connection opens straight away in its own tab.
            self.open_tab(profile.id, cx);
        } else {
            self.reset_tabs_for(profile.id);
        }
    }

    pub(super) fn delete_profile(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let mut candidate = self.profiles.clone();
        if !candidate.remove_profile(id) {
            return;
        }
        match storage::save_profiles(&candidate) {
            Ok(()) => {
                self.tabs.close_profile(id);
                self.profiles = candidate;
                self.profile_error = None;
            }
            Err(error) => {
                self.profile_error = Some(format!("Could not delete profile: {error:#}"));
            }
        }
        cx.notify();
    }
}
