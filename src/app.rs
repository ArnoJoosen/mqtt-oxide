use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};

use crate::{
    config,
    model::{ProfileCollection, Settings},
    ui::{self, MqttOxide},
};

pub fn run(profiles: ProfileCollection, settings: Settings) {
    gpui_platform::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(move |cx: &mut App| {
            ui::init(&settings, cx);
            let bounds = Bounds::centered(
                None,
                size(px(config::WINDOW_WIDTH), px(config::WINDOW_HEIGHT)),
                cx,
            );

            cx.on_window_closed(|cx, _window_id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            cx.open_window(
                WindowOptions {
                    // Linux desktops find the window icon through the menu entry with this name.
                    // Gear Lever derives that name from `Name=` in packaging/linux/mqtt_oxide.desktop.
                    app_id: Some("mqtt_oxide".into()),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("MQTT Oxide".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let view = cx.new(|cx| MqttOxide::new(profiles, settings, window, cx));
                    cx.new(|cx| gpui_component::Root::new(view, window, cx))
                },
            )
            .detach_and_log_err(cx);

            cx.activate(true);
        });
}
