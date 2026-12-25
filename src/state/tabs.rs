//! The open connection tabs: their order, which one is selected and how many there can be.

use uuid::Uuid;

use super::Workspace;
use crate::config::MAX_CONNECTIONS;

/// An open connection tab.
pub struct Tab<T> {
    pub workspace: Workspace,
    /// What the window keeps for this tab, such as its running task. Gone when the tab closes.
    pub view: T,
}

/// What happened when a tab was asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Opened {
    /// A new, selected tab with this id.
    New(u64),
    /// The profile already had a tab, which is now selected.
    Existing,
    /// Too many tabs are open.
    Refused,
}

/// `T` is what the window keeps for each tab, so that this file does not need GPUI.
pub struct Tabs<T> {
    open: Vec<Tab<T>>,
    /// Position of the selected tab. Always valid, or 0 when no tab is open.
    selected: usize,
    last_id: u64,
    limit_hit: bool,
    /// Stand-in for when no tab is open, so `active` never needs an `Option`.
    idle: Workspace,
}

impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Self {
            open: Vec::new(),
            selected: 0,
            last_id: 0,
            limit_hit: false,
            idle: Workspace::new(0, None),
        }
    }
}

impl<T: Default> Tabs<T> {
    /// Selects the tab of a profile. Adds it at the end when there is none.
    pub fn open(&mut self, profile_id: Uuid) -> Opened {
        self.limit_hit = false;
        let of_profile = |tab: &Tab<T>| tab.workspace.profile_id == Some(profile_id);
        if let Some(index) = self.open.iter().position(of_profile) {
            self.selected = index;
            return Opened::Existing;
        }
        if self.open.len() >= MAX_CONNECTIONS {
            self.limit_hit = true;
            return Opened::Refused;
        }
        self.last_id += 1;
        self.selected = self.open.len();
        self.open.push(Tab {
            workspace: Workspace::new(self.last_id, Some(profile_id)),
            view: T::default(),
        });
        Opened::New(self.last_id)
    }

    pub fn select(&mut self, index: usize) {
        self.limit_hit = false;
        if index < self.open.len() {
            self.selected = index;
        }
    }

    pub fn close(&mut self, index: usize) {
        if let Some(id) = self.get(index).map(|tab| tab.workspace.id) {
            self.remove(|tab| tab.workspace.id == id);
        }
    }

    pub fn close_profile(&mut self, profile_id: Uuid) {
        self.remove(|tab| tab.workspace.profile_id == Some(profile_id));
    }

    /// Removes tabs and keeps the selected one selected. If that one is removed too, the next
    /// tab takes its place, or the last one when there is no next.
    fn remove(&mut self, remove: impl Fn(&Tab<T>) -> bool) {
        let before = self.open.iter().take(self.selected);
        self.selected -= before.filter(|tab| remove(tab)).count();
        self.open.retain(|tab| !remove(tab));
        self.selected = self.selected.min(self.open.len().saturating_sub(1));
        self.limit_hit = false;
    }

    /// The selected tab, or nothing when no tab is open.
    pub fn active_tab(&self) -> Option<&Tab<T>> {
        self.open.get(self.selected)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab<T>> {
        self.open.get_mut(self.selected)
    }

    /// The workspace of the selected tab, or an empty one when no tab is open.
    pub fn active(&self) -> &Workspace {
        self.active_tab().map_or(&self.idle, |tab| &tab.workspace)
    }

    pub fn active_mut(&mut self) -> &mut Workspace {
        match self.open.get_mut(self.selected) {
            Some(tab) => &mut tab.workspace,
            None => &mut self.idle,
        }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Whether the last tab that was asked for was refused.
    pub fn limit_hit(&self) -> bool {
        self.limit_hit
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn has(&self, profile_id: Uuid) -> bool {
        self.iter()
            .any(|tab| tab.workspace.profile_id == Some(profile_id))
    }

    pub fn get(&self, index: usize) -> Option<&Tab<T>> {
        self.open.get(index)
    }

    pub fn by_id(&mut self, id: u64) -> Option<&mut Tab<T>> {
        self.iter_mut().find(|tab| tab.workspace.id == id)
    }

    /// The tabs from left to right.
    pub fn iter(&self) -> impl Iterator<Item = &Tab<T>> {
        self.open.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Tab<T>> {
        self.open.iter_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tabs for this many new profiles, the last one selected.
    fn tabs(count: usize) -> (Tabs<()>, Vec<Uuid>) {
        let mut tabs = Tabs::default();
        let profiles: Vec<_> = (0..count).map(|_| Uuid::new_v4()).collect();
        for profile in &profiles {
            assert!(matches!(tabs.open(*profile), Opened::New(_)));
        }
        (tabs, profiles)
    }

    fn profiles(tabs: &Tabs<()>) -> Vec<Uuid> {
        tabs.iter()
            .filter_map(|tab| tab.workspace.profile_id)
            .collect()
    }

    #[test]
    fn a_profile_has_one_tab() {
        let (mut tabs, ids) = tabs(3);
        assert_eq!(tabs.selected(), 2);
        assert_eq!(tabs.open(ids[0]), Opened::Existing);
        assert_eq!(tabs.selected(), 0);
        assert_eq!(profiles(&tabs), ids);
        assert!(tabs.has(ids[1]) && !tabs.has(Uuid::new_v4()));
    }

    #[test]
    fn a_tab_over_the_limit_is_refused_until_one_closes() {
        let (mut tabs, ids) = tabs(MAX_CONNECTIONS);
        let extra = Uuid::new_v4();
        assert_eq!(tabs.open(extra), Opened::Refused);
        assert!(tabs.limit_hit());
        assert_eq!(profiles(&tabs), ids);
        // An open profile can still be reached.
        assert_eq!(tabs.open(ids[1]), Opened::Existing);
        assert!(!tabs.limit_hit());

        tabs.close(0);
        assert!(matches!(tabs.open(extra), Opened::New(_)));
    }

    #[test]
    fn an_id_is_never_used_again() {
        let (mut tabs, ids) = tabs(2);
        let old = tabs.active().id;
        tabs.close(1);
        let Opened::New(new) = tabs.open(ids[1]) else {
            panic!("the tab was closed");
        };
        assert_ne!(old, new);
        assert!(tabs.by_id(old).is_none() && tabs.by_id(new).is_some());
    }

    #[test]
    fn closing_keeps_the_selected_tab() {
        for close in 0..4 {
            for selected in 0..4 {
                let (mut tabs, mut ids) = tabs(4);
                tabs.select(selected);
                tabs.close(close);
                let closed = ids.remove(close);
                assert_eq!(profiles(&tabs), ids);
                assert!(!tabs.has(closed));
                // The next one when the selected tab itself was closed, or else the last.
                let expected = if close < selected {
                    selected - 1
                } else {
                    selected.min(2)
                };
                assert_eq!(tabs.selected(), expected, "closed {close} of {selected}");
                assert_eq!(tabs.active().profile_id, Some(ids[expected]));
            }
        }
    }

    #[test]
    fn closing_a_profile_is_the_same_as_closing_its_tab() {
        let (mut tabs, ids) = tabs(3);
        tabs.select(1);
        tabs.close_profile(ids[0]);
        assert_eq!(tabs.active().profile_id, Some(ids[1]));
        tabs.close_profile(Uuid::new_v4());
        assert_eq!(profiles(&tabs), ids[1..]);
    }

    #[test]
    fn without_tabs_there_is_an_empty_workspace() {
        let (mut tabs, _) = tabs(1);
        // A tab that does not exist.
        tabs.select(5);
        tabs.close(5);
        assert_eq!(tabs.selected(), 0);
        assert!(!tabs.is_empty());

        tabs.close(0);
        assert!(tabs.is_empty());
        assert_eq!(tabs.selected(), 0);
        assert!(tabs.active().profile_id.is_none());
        assert!(!tabs.active_mut().connection.is_active());
    }
}
