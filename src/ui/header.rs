use gpui::{Context, div, prelude::*};

use super::style::{self, StyleExt};
use super::{Menu, MqttOxide, bar_layout::TabSplit, menus, scale::rem, tabs};
use crate::model::ConnectionState;
use gpui_component::{
    ActiveTheme, Sizable,
    button::{Button, ButtonVariants},
};

/// The single top bar: menu button, connection tabs, then the selected tab's status and
/// connect button.
pub(super) fn render(
    view: &MqttOxide,
    tab_split: &TabSplit,
    cx: &mut Context<MqttOxide>,
) -> impl IntoElement {
    div()
        .h(rem(style::BAR_HEIGHT))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_4()
        .px_2()
        .bg(cx.theme().sidebar)
        .divider_bottom(cx)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap_2()
                .child(menu_button(view, cx))
                .child(tabs::render(view, tab_split, cx)),
        )
        .children((!view.tabs.is_empty()).then(|| status_and_connect(view, cx)))
}

fn menu_button(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    div()
        .debug_selector(|| "main-menu".into())
        .relative()
        .flex_shrink_0()
        .capture_any_mouse_down(cx.listener(|this, _, _, _| {
            this.menu_open_at_press = Some(this.open_menu == Some(Menu::Settings));
        }))
        .child(
            Button::new("main-menu")
                .ghost()
                .small()
                .icon(gpui_kit_assets::IconName::Menu)
                .accessibility_label("Menu")
                .tooltip("Menu")
                .on_click(cx.listener(|this, event, window, cx| {
                    this.toggle_menu(Menu::Settings, event, window, cx)
                })),
        )
        .children(
            (view.open_menu == Some(Menu::Settings))
                .then(|| gpui::deferred(menus::settings_menu(view, cx)).with_priority(1)),
        )
}

fn status_and_connect(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    let connection = &view.active().connection;
    let state = connection.state();
    let active = connection.is_active();
    let theme = cx.theme();
    let status_color = tabs::status_color(state, cx);
    div()
        .debug_selector(|| "status".into())
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .size(rem(style::STATUS_DOT))
                        .rounded_full()
                        .bg(status_color),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(state.label()),
                ),
        )
        .child(
            Button::new("toggle-connection")
                .small()
                .when(!active, |button| button.primary())
                .label(connect_label(state))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_connection(cx))),
        )
}

/// Text of the button that connects or disconnects the selected tab.
pub(super) fn connect_label(state: &ConnectionState) -> &'static str {
    if state.is_active() {
        "Disconnect"
    } else if matches!(state, ConnectionState::Failed(_)) {
        "Retry"
    } else {
        "Connect"
    }
}

#[cfg(test)]
pub(super) mod tests {
    use gpui::{
        ClickEvent, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, point, px,
        size,
    };

    use crate::{
        config::MAX_CONNECTIONS,
        model::{ConnectionProfile, ConnectionState, ProfileCollection, Settings},
        state::Workspace,
        ui::{Menu, MqttOxide, Tab, bar_layout, style},
    };

    /// A window with `open` tabs. Tabs are added directly, so nothing connects or is saved.
    pub(in crate::ui) fn window_with_tabs(
        open: usize,
        cx: &mut TestAppContext,
    ) -> (gpui::Entity<MqttOxide>, &mut VisualTestContext) {
        let mut profiles = ProfileCollection::default();
        for index in 0..=MAX_CONNECTIONS {
            profiles.profiles.push(ConnectionProfile {
                id: uuid::Uuid::new_v4(),
                name: format!("home assistant {index}"),
                ..ConnectionProfile::default()
            });
        }
        let ids: Vec<_> = profiles.profiles.iter().map(|p| p.id).collect();
        cx.update(gpui_component::init);
        let (view, cx) = cx.add_window_view(|window, cx| {
            MqttOxide::new(profiles, Settings::default(), window, cx)
        });
        view.update(cx, |view, cx| {
            for (index, id) in ids.into_iter().take(open).enumerate() {
                view.tabs.push(Tab {
                    workspace: Workspace::new(index as u64 + 1, Some(id)),
                    poll_task: None,
                    publish_form: None,
                });
            }
            cx.notify();
        });
        (view, cx)
    }

    #[gpui::test]
    fn tabs_never_overlap_the_status(cx: &mut TestAppContext) {
        let (_, cx) = window_with_tabs(MAX_CONNECTIONS, cx);
        for width in [1600.0, 1200.0, 900.0, 600.0] {
            cx.simulate_resize(size(px(width), px(600.0)));
            cx.run_until_parked();
            let strip = cx.debug_bounds("tab-strip").unwrap();
            let plus = cx.debug_bounds("new-tab").unwrap();
            let status = cx.debug_bounds("status").unwrap();
            assert!(strip.right() <= plus.left(), "{width}");
            // The calculated widths match what is drawn, and no shown tab is squeezed.
            let (tab_width, arrow_width, status_width) = cx.update(|window, _| {
                (
                    bar_layout::tab_width("home assistant 0", window),
                    bar_layout::arrow_width(1, window),
                    bar_layout::status_width(&ConnectionState::Disconnected, window),
                )
            });
            let same = |calculated: Pixels, drawn: Pixels| {
                assert!(
                    (calculated - drawn).abs() <= px(1.5),
                    "{width}: calculated {calculated:?}, drawn {drawn:?}"
                );
            };
            let shown = (0..MAX_CONNECTIONS)
                .filter_map(|index| {
                    cx.debug_bounds(
                        [
                            "tab-0", "tab-1", "tab-2", "tab-3", "tab-4", "tab-5", "tab-6", "tab-7",
                        ][index],
                    )
                })
                .collect::<Vec<_>>();
            for tab in &shown {
                same(tab_width, tab.size.width);
            }
            same(status_width, status.size.width);
            if let Some(arrow) = cx.debug_bounds("tab-list") {
                same(arrow_width, arrow.size.width);
            }
            assert!(plus.right() <= status.left(), "{width}");
            assert!(status.right() <= px(width), "{width}");
        }
    }

    #[gpui::test]
    fn the_tab_list_reaches_a_hidden_tab(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(MAX_CONNECTIONS, cx);
        cx.simulate_resize(size(px(600.0), px(600.0)));
        cx.run_until_parked();
        let last = MAX_CONNECTIONS - 1;
        assert!(cx.debug_bounds("tab-7").is_none());

        let button = cx.debug_bounds("tab-list").unwrap().center();
        cx.simulate_click(button, Modifiers::default());
        cx.run_until_parked();
        let row = cx.debug_bounds("tab-row-7").unwrap().center();
        cx.simulate_click(row, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert_eq!(view.active_tab, last);
            assert!(!(view.open_menu == Some(Menu::MoreTabs)));
        });
        assert!(cx.debug_bounds("tab-7").is_some());
        let button = cx.debug_bounds("tab-list").unwrap().center();

        // Clicking a menu's button again closes it.
        for (selector, menu) in [("main-menu", Menu::Settings), ("new-tab", Menu::QuickOpen)] {
            let button = cx.debug_bounds(selector).unwrap().center();
            for expected in [true, false] {
                cx.simulate_click(button, Modifiers::default());
                cx.run_until_parked();
                assert_eq!(
                    view.read_with(cx, |view, _| view.open_menu == Some(menu)),
                    expected,
                    "{selector}"
                );
            }
        }
        cx.simulate_click(button, Modifiers::default());
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.open_menu == Some(Menu::MoreTabs)));
        cx.simulate_click(button, Modifiers::default());
        cx.run_until_parked();
        assert!(!view.read_with(cx, |view, _| view.open_menu == Some(Menu::MoreTabs)));
    }

    #[gpui::test]
    fn the_tab_list_does_not_reopen_by_itself(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(MAX_CONNECTIONS, cx);
        cx.simulate_resize(size(px(600.0), px(600.0)));
        cx.run_until_parked();
        let button = cx.debug_bounds("tab-list").unwrap().center();
        cx.simulate_click(button, Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("tab-row-7").is_some());
        // Wide enough for every tab, then narrow again.
        for width in [3000.0, 600.0] {
            cx.simulate_resize(size(px(width), px(600.0)));
            cx.run_until_parked();
            assert!(cx.debug_bounds("tab-row-7").is_none(), "{width}");
        }
        assert!(!view.read_with(cx, |view, _| view.open_menu == Some(Menu::MoreTabs)));
    }

    #[gpui::test]
    fn a_keyboard_click_ignores_an_abandoned_mouse_press(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(1, cx);
        view.update(cx, |view, _| {
            view.menu_open_at_press = Some(true);
            assert!(view.toggled(false, &ClickEvent::Keyboard(Default::default())));
            assert!(view.menu_open_at_press.is_none());
            // With the mouse, the press already closed the menu, so it stays closed.
            view.menu_open_at_press = Some(true);
            assert!(!view.toggled(false, &ClickEvent::Mouse(Default::default())));
        });
    }

    #[gpui::test]
    fn menus_stay_open_when_every_tab_fits(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(1, cx);
        cx.run_until_parked();
        for (selector, menu) in [("main-menu", Menu::Settings), ("new-tab", Menu::QuickOpen)] {
            let button = cx.debug_bounds(selector).unwrap().center();
            cx.simulate_click(button, Modifiers::default());
            cx.run_until_parked();
            assert_eq!(view.read_with(cx, |view, _| view.open_menu), Some(menu));
        }
    }

    #[gpui::test]
    fn opening_a_menu_with_the_keyboard_closes_the_others(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(MAX_CONNECTIONS, cx);
        let enter = ClickEvent::Keyboard(Default::default());
        view.update_in(cx, |view, window, cx| {
            for menu in [Menu::MoreTabs, Menu::QuickOpen, Menu::Settings] {
                view.toggle_menu(menu, &enter, window, cx);
                assert_eq!(view.open_menu, Some(menu));
            }
            view.toggle_menu(Menu::Settings, &enter, window, cx);
            assert_eq!(view.open_menu, None);
        });
    }

    #[gpui::test]
    fn a_panel_border_can_be_grabbed_beside_its_line(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(1, cx);
        cx.simulate_resize(size(px(1000.0), px(600.0)));
        cx.run_until_parked();
        let grab = cx.debug_bounds("topic-tree-splitter").unwrap();
        for start_x in [grab.left() + px(1.0), grab.right() - px(1.0)] {
            view.update(cx, |view, cx| {
                view.topic_tree_ratio = style::TREE_DEFAULT_RATIO;
                cx.notify();
            });
            cx.run_until_parked();
            let start = point(start_x, grab.center().y);
            let end = point(px(500.0), start.y);
            cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(
                start + point(px(10.0), px(0.0)),
                MouseButton::Left,
                Modifiers::default(),
            );
            cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
            cx.run_until_parked();
            let ratio = view.read_with(cx, |view, _| view.topic_tree_ratio);
            assert!((ratio - 0.5).abs() < 0.02, "{ratio}");
        }
    }

    #[gpui::test]
    fn a_connection_over_the_limit_is_refused(cx: &mut TestAppContext) {
        let (view, cx) = window_with_tabs(MAX_CONNECTIONS, cx);
        view.update(cx, |view, cx| {
            let extra = view.profiles.profiles[MAX_CONNECTIONS].id;
            view.open_tab(extra, cx);
            assert_eq!(view.tabs.len(), MAX_CONNECTIONS);
            assert!(view.tab_limit_hit);
            view.close_tab(0, cx);
            assert!(!view.tab_limit_hit);
        });
    }
}
