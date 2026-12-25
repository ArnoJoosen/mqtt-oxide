use gpui::{
    AnyElement, App, Context, Decorations, Div, MouseButton, Stateful, Window, div, prelude::*,
    transparent_black,
};

use super::style::{self, StyleExt};
use super::{
    Menu, MqttOxide,
    bar_layout::{self, TabSplit},
    menus,
    scale::rem,
    tabs, window_buttons,
};
use crate::model::ConnectionState;
use gpui_component::{
    ActiveTheme, Sizable, TitleBar,
    button::{Button, ButtonVariants},
};

/// Whether the desktop leaves the title bar to the app, such as GNOME on Wayland. KDE,
/// Windows and macOS draw their own.
pub(super) fn draws_title_bar(window: &Window) -> bool {
    matches!(window.window_decorations(), Decorations::Client { .. })
}

/// Wraps a control in the bar. The bar can be the title bar, so without this a drag that
/// starts on the control would move the window and a double click would maximize it.
pub(super) fn control(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click(|_, _, cx| cx.stop_propagation())
}

/// The app's own title bar around `content`: it moves the window and holds the window buttons.
fn title_bar(content: Div, window: &Window, cx: &App) -> TitleBar {
    let [left, right] = window_buttons::render(window, cx);
    TitleBar::new()
        // Its own buttons are square and turn red.
        .window_controls(false)
        .h(rem(style::BAR_HEIGHT))
        .pl_0()
        // `TitleBar` never gets narrower than its content. Starting from zero width lets a
        // full bar shrink instead of pushing the window buttons out of the window.
        .children(left)
        .child(content.w_0().min_w_0().flex_grow(1.0).h_full())
        .children(right)
}

/// A see-through title bar for on top of the backdrop of a pop-up. The backdrop blocks the bar
/// below it, and without this also moving, minimizing and closing the window.
pub(super) fn popup_title_bar(window: &Window, cx: &App) -> Option<Div> {
    draws_title_bar(window).then(|| {
        div().absolute().top_0().left_0().right_0().child(
            title_bar(div(), window, cx)
                .bg(transparent_black())
                .border_color(transparent_black()),
        )
    })
}

/// The single top bar: menu button, connection tabs, then the selected tab's status and
/// connect button. Without a title bar from the desktop, it is also the title bar: it moves
/// the window and holds the window buttons.
pub(super) fn render(
    view: &MqttOxide,
    tab_split: &TabSplit,
    window: &Window,
    cx: &mut Context<MqttOxide>,
) -> AnyElement {
    let bar = div()
        .flex()
        .items_center()
        .gap_4()
        .px_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap_2()
                .pr(bar_layout::drag_space(window))
                .child(menu_button(view, cx))
                .child(tabs::render(view, tab_split, cx)),
        )
        .children((!view.tabs.is_empty()).then(|| status_and_connect(view, cx)));

    if draws_title_bar(window) {
        title_bar(bar, window, cx)
            .bg(cx.theme().sidebar)
            .divider_bottom(cx)
            .into_any_element()
    } else {
        bar.h(rem(style::BAR_HEIGHT))
            .flex_shrink_0()
            .bg(cx.theme().sidebar)
            .divider_bottom(cx)
            .into_any_element()
    }
}

fn menu_button(view: &MqttOxide, cx: &mut Context<MqttOxide>) -> impl IntoElement {
    control("main-menu-control")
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
                    this.toggle_menu(Menu::Settings, event, window, cx);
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
            control("toggle-connection-control")
                .debug_selector(|| "toggle-connection".into())
                .child(
                    Button::new("toggle-connection")
                        .small()
                        .when(!active, ButtonVariants::primary)
                        .label(connect_label(state))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_connection(cx))),
                ),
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
        ClickEvent, Context, Decorations, Modifiers, MouseButton, Pixels, TestAppContext,
        VisualTestContext, Window, point, px, size,
    };

    use crate::{
        config::MAX_CONNECTIONS,
        model::{ConnectionProfile, ConnectionState, ProfileCollection, Settings},
        ui::{Menu, MqttOxide, bar_layout, style, window_buttons},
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
            for id in ids.into_iter().take(open) {
                view.tabs.open(id);
            }
            view.tabs.select(0);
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
    fn window_buttons_only_show_without_a_desktop_title_bar(cx: &mut TestAppContext) {
        let (_, cx) = window_with_tabs(MAX_CONNECTIONS, cx);
        cx.run_until_parked();
        assert!(!cx.update(|window, _| super::draws_title_bar(window)));
        assert_eq!(
            cx.update(|window, cx| window_buttons::width(window, cx)),
            px(0.0)
        );

        let handle = cx.update(|window, _| window.window_handle());
        cx.simulate_window_decorations_change(
            handle,
            Decorations::Client {
                tiling: gpui::Tiling::default(),
            },
        );
        for width in [1600.0, 1200.0, 900.0, 700.0, 600.0] {
            cx.simulate_resize(size(px(width), px(600.0)));
            cx.run_until_parked();
            let buttons = cx.update(|window, cx| window_buttons::width(window, cx));
            assert!(buttons > px(0.0));
            let plus = cx.debug_bounds("new-tab").unwrap();
            let status = cx.debug_bounds("status").unwrap();
            // Even a full bar keeps room to move the window by.
            assert!(
                status.left() - plus.right() >= px(style::DRAG_SPACE),
                "{width}"
            );
            // The status ends before the window buttons start.
            assert!(status.right() <= px(width) - buttons, "{width}");
            let first = cx.debug_bounds("window-minimize").unwrap();
            let last = cx.debug_bounds("window-close").unwrap();
            assert!(status.right() <= first.left(), "{width}");
            assert!(last.right() <= px(width), "{width}");
        }
    }

    #[gpui::test]
    fn window_buttons_work_behind_the_connection_manager(cx: &mut TestAppContext) {
        assert_only_window_buttons_work(cx, |view, _, _| view.manager_open = true);
    }

    #[gpui::test]
    fn window_buttons_work_behind_the_profile_editor(cx: &mut TestAppContext) {
        assert_only_window_buttons_work(cx, |view, window, cx| view.open_editor(None, window, cx));
    }

    #[gpui::test]
    fn window_buttons_work_behind_the_licenses(cx: &mut TestAppContext) {
        assert_only_window_buttons_work(cx, MqttOxide::open_licenses);
    }

    /// With a pop-up open, the window can be closed while the rest of the bar stays blocked.
    fn assert_only_window_buttons_work(
        cx: &mut TestAppContext,
        open_pop_up: fn(&mut MqttOxide, &mut Window, &mut Context<MqttOxide>),
    ) {
        let (view, cx) = window_with_tabs(1, cx);
        let handle = cx.update(|window, _| window.window_handle());
        cx.simulate_window_decorations_change(
            handle,
            Decorations::Client {
                tiling: gpui::Tiling::default(),
            },
        );
        view.update_in(cx, |view, window, cx| {
            open_pop_up(view, window, cx);
            cx.notify();
        });
        cx.run_until_parked();

        let menu = cx.debug_bounds("main-menu").unwrap();
        cx.simulate_click(menu.center(), Modifiers::default());
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(view.open_menu.is_none()));

        let close = cx.debug_bounds("window-close").unwrap();
        cx.simulate_click(close.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(cx.cx.windows().is_empty());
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
            assert_eq!(view.tabs.selected(), last);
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
            assert!(view.toggled(
                false,
                &ClickEvent::Keyboard(gpui::KeyboardClickEvent::default())
            ));
            assert!(view.menu_open_at_press.is_none());
            // With the mouse, the press already closed the menu, so it stays closed.
            view.menu_open_at_press = Some(true);
            assert!(!view.toggled(false, &ClickEvent::Mouse(gpui::MouseClickEvent::default())));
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
        let enter = ClickEvent::Keyboard(gpui::KeyboardClickEvent::default());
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
            assert_eq!(view.tabs.iter().count(), MAX_CONNECTIONS);
            assert!(view.tabs.limit_hit());
            view.close_tab(0, cx);
            assert!(!view.tabs.limit_hit());
        });
    }
}
