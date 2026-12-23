//! Starts the app in a headless window and drives it like a user.

use std::time::{Duration, Instant};

use gpui::{
    Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, prelude::*, px, size,
};
use gpui_component::ActiveTheme;

use super::broker::Broker;
use crate::{
    config,
    model::{ConnectionProfile, ProfileCollection, ReceivedMessage},
    state::Workspace,
    storage,
    ui::{self, MqttOxide},
};

/// How long a test waits for something that goes over the network.
const PATIENCE: Duration = Duration::from_secs(10);

pub struct TestApp<'a> {
    view: Entity<MqttOxide>,
    cx: &'a mut VisualTestContext,
}

/// Saves connections as if the user had made them earlier. Call it before starting the app.
pub fn save_connections(connections: &[(&str, &Broker)]) {
    let profiles = connections.iter().map(|(name, broker)| ConnectionProfile {
        name: (*name).into(),
        host: "127.0.0.1".into(),
        port: broker.port,
        ..ConnectionProfile::default()
    });
    storage::save_profiles(&ProfileCollection {
        profiles: profiles.collect(),
        ..ProfileCollection::default()
    })
    .unwrap();
}

impl<'a> TestApp<'a> {
    /// Starts the app with what is saved on disk. Starting it again in the same test is a
    /// restart.
    pub fn start(cx: &'a mut TestAppContext) -> Self {
        let profiles = storage::load_profiles().unwrap();
        let settings = storage::load_settings();
        cx.update(|cx| ui::init(&settings, cx));
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let app = cx.new(|cx| MqttOxide::new(profiles, settings, window, cx));
            view = Some(app.clone());
            gpui_component::Root::new(app, window, cx)
        });
        cx.simulate_resize(size(px(1200.0), px(800.0)));
        cx.run_until_parked();
        Self {
            view: view.unwrap(),
            cx,
        }
    }

    /// Starts the app with one saved connection and opens it.
    pub fn connected(broker: &Broker, cx: &'a mut TestAppContext) -> Self {
        save_connections(&[("Home", broker)]);
        let mut app = Self::start(cx);
        app.click("open:Home");
        app.wait_for_status("Connected");
        app
    }

    /// Whether a control is drawn.
    pub fn shows(&mut self, selector: &str) -> bool {
        self.bounds(selector).is_some()
    }

    /// Moves the mouse over a control. Some buttons only appear then.
    pub fn hover(&mut self, selector: &str) {
        let Some(bounds) = self.bounds(selector) else {
            panic!("`{selector}` is not on the screen. {}", self.describe());
        };
        self.cx
            .simulate_mouse_move(bounds.center(), None, Modifiers::default());
        self.cx.run_until_parked();
    }

    pub fn click(&mut self, selector: &str) {
        let Some(bounds) = self.bounds(selector) else {
            panic!("`{selector}` is not on the screen. {}", self.describe());
        };
        self.click_at(bounds.center());
    }

    fn click_at(&mut self, position: gpui::Point<gpui::Pixels>) {
        self.cx.simulate_click(position, Modifiers::default());
        self.cx.run_until_parked();
    }

    /// Replaces the text of a field in the profile editor.
    pub fn fill(&mut self, label: &str, text: &str) {
        let Some(bounds) = self.bounds(&format!("field:{label}")) else {
            panic!("There is no field `{label}`. {}", self.describe());
        };
        // The box is below its label.
        self.click_at(point(bounds.center().x, bounds.bottom() - px(8.0)));
        self.press("secondary-a");
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    /// Drags a control sideways. Negative is to the left.
    pub fn drag(&mut self, selector: &str, distance: f32) {
        let Some(bounds) = self.bounds(selector) else {
            panic!("`{selector}` is not on the screen. {}", self.describe());
        };
        let (start, none) = (bounds.center(), Modifiers::default());
        self.cx.simulate_mouse_down(start, MouseButton::Left, none);
        // The first small step starts the drag.
        for step in [distance.signum() * 10.0, distance] {
            let position = start + point(px(step), px(0.0));
            self.cx
                .simulate_mouse_move(position, MouseButton::Left, none);
        }
        let end = start + point(px(distance), px(0.0));
        self.cx.simulate_mouse_up(end, MouseButton::Left, none);
        self.cx.run_until_parked();
    }

    /// Left edge of a control, in pixels.
    pub fn left(&mut self, selector: &str) -> f32 {
        let bounds = self.bounds(selector);
        f32::from(bounds.expect("the control is on the screen").left())
    }

    /// Types into whatever has the focus.
    pub fn write(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    pub fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    /// Reads something from the app.
    pub fn read<R>(&self, read: impl FnOnce(&MqttOxide) -> R) -> R {
        self.view.read_with(self.cx, |view, _| read(view))
    }

    /// Lets the app work until the condition holds. Fails the test when that takes too long.
    #[track_caller]
    pub fn wait_until(&mut self, what: &str, condition: impl Fn(&MqttOxide) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !self.read(&condition) {
            assert!(
                Instant::now() < deadline,
                "Still waiting for: {what}. {}",
                self.describe()
            );
            // The app runs on a simulated clock, the network on the real one.
            std::thread::sleep(Duration::from_millis(2));
            self.cx.executor().advance_clock(config::POLL_INTERVAL);
            self.cx.run_until_parked();
        }
    }

    /// Lets the app run for some real time, to check that nothing happens.
    pub fn wait_a_while(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            self.cx.executor().advance_clock(config::POLL_INTERVAL);
            self.cx.run_until_parked();
        }
    }

    #[track_caller]
    pub fn wait_for_status(&mut self, status: &str) {
        self.wait_until(status, |view| {
            view.active().connection.state().label() == status
        });
    }

    /// Waits until the banner under the bar contains this text.
    #[track_caller]
    pub fn wait_for_banner(&mut self, text: &str) {
        self.wait_until(text, |view| {
            let detail = view.active().connection.state().detail();
            detail.is_some_and(|detail| detail.contains(text))
        });
    }

    pub fn status(&self) -> &'static str {
        self.read(|view| view.active().connection.state().label())
    }

    /// Waits until the selected tab has this payload as the latest of a topic.
    #[track_caller]
    pub fn wait_for_message(&mut self, topic: &str, payload: impl AsRef<[u8]>) {
        self.wait_until(&format!("a message on {topic}"), |view| {
            latest(view.active(), topic).is_some_and(|message| message.payload == payload.as_ref())
        });
    }

    /// Names of the open tabs, from left to right.
    pub fn tabs(&self) -> Vec<String> {
        self.read(|view| view.tabs.iter().map(|tab| view.tab_name(tab)).collect())
    }

    /// Paths of the rows in the topic tree, from top to bottom.
    pub fn topic_rows(&self) -> Vec<String> {
        self.read(|view| {
            let topics = &view.active().explorer.topics;
            let paths = topics.rows.iter().map(|row| topics.topic_path(row.node));
            paths.flatten().collect()
        })
    }

    /// Topic of the message in the inspector.
    pub fn selected_topic(&self) -> Option<String> {
        self.read(|view| {
            let explorer = &view.active().explorer;
            explorer.topics.topic_path(explorer.selected?)
        })
    }

    /// The mistake the profile editor points out.
    pub fn editor_error(&self) -> Option<String> {
        let editor = self.read(|view| view.editor.clone())?;
        editor.read_with(self.cx, |editor, _| editor.error().map(str::to_owned))
    }

    pub fn theme_name(&mut self) -> String {
        self.cx.update(|_, cx| cx.theme().theme_name().to_string())
    }

    /// A theme for the current mode that is not in use.
    pub fn other_theme(&mut self) -> String {
        let current = self.theme_name();
        let names = self
            .cx
            .update(|_, cx| ui::theme::available(cx.theme().mode, cx));
        names.into_iter().find(|name| *name != current).unwrap()
    }

    pub fn is_dark(&mut self) -> bool {
        self.cx.update(|_, cx| cx.theme().is_dark())
    }

    /// The copied text. Empty when an empty text was copied.
    pub fn clipboard(&self) -> String {
        let item = self.cx.read_from_clipboard().expect("nothing was copied");
        item.text().unwrap_or_default()
    }

    fn bounds(&mut self, selector: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
        // GPUI wants a static name. The few bytes are freed when the tests end.
        self.cx.debug_bounds(String::from(selector).leak())
    }

    /// What the app looks like, for the message of a failed test.
    fn describe(&self) -> String {
        let state = self.read(|view| {
            let connection = view.active().connection.state();
            format!(
                "Status: {} {}. Error: {:?}. Pop-ups: manager {}, editor {}",
                connection.label(),
                connection.detail().unwrap_or_default(),
                view.profile_error,
                view.manager_open,
                view.editor.is_some(),
            )
        });
        format!(
            "Tabs: {:?}. Topics: {:?}. {state}",
            self.tabs(),
            self.topic_rows()
        )
    }
}

/// The latest message of a topic.
pub fn latest<'a>(workspace: &'a Workspace, topic: &str) -> Option<&'a ReceivedMessage> {
    let mut nodes = workspace.explorer.topics.nodes.iter();
    nodes
        .find(|node| node.topic.as_deref() == Some(topic))?
        .latest
        .as_ref()
}
