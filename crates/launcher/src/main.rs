#![allow(unexpected_cfgs)]
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod anim;
mod app;
mod assets;
mod bench;
mod features;
mod i18n;
mod macos;
mod render;
mod runtime;
mod state;
mod theme;
mod ui;

use std::sync::Arc;

use gpui::{
    App, AppContext, KeyBinding, TitlebarOptions, WindowBackgroundAppearance, WindowOptions,
    actions, point, px, size,
};

use crate::app::{LauncherApp, window_state};
use crate::assets::{Assets, load_embedded_fonts};
use crate::runtime::CoreBridge;

actions!(vendetta, [Quit]);

// GPUI positions the button top-left from the titlebar top; macOS close button height is 16pt -> 29 - 8 = 21.
const TRAFFIC_LIGHT_X: f32 = 18.0;
const TRAFFIC_LIGHT_Y: f32 = 21.0;
const QUIT_KEYS: &str = if cfg!(target_os = "macos") {
    "cmd-q"
} else {
    "ctrl-q"
};

fn main() {
    bench::init();
    let (bridge, events) = match CoreBridge::start() {
        Ok(pair) => pair,
        Err(err) => {
            eprintln!("failed to initialize cobble-core: {err}");
            std::process::exit(1);
        }
    };
    let bridge = Arc::new(bridge);

    let startup_scene = features::home::stage::preload_scene(&bridge);
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            load_embedded_fonts(cx);

            cx.bind_keys([KeyBinding::new(QUIT_KEYS, Quit, None)]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let window_bounds = window_state::load_main_window_bounds(cx);
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                window_min_size: Some(size(
                    px(theme::WINDOW_MIN_WIDTH),
                    px(theme::WINDOW_MIN_HEIGHT),
                )),
                titlebar: Some(TitlebarOptions {
                    title: Some("Vendetta".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(TRAFFIC_LIGHT_X), px(TRAFFIC_LIGHT_Y))),
                }),
                window_background: WindowBackgroundAppearance::Opaque,
                app_id: Some("dev.cobble.launcher".into()),
                focus: true,
                show: true,
                ..Default::default()
            };

            cx.open_window(options, move |window, cx| {
                cx.new(|cx| LauncherApp::new(bridge, events, startup_scene, window, cx))
            })
            .detach();
            cx.activate(true);
        });
}
