mod app;
mod assets;
mod ui;

use crate::app::LauncherApp;
use crate::assets::{Assets, load_embedded_fonts};
use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, px,
    size,
};

fn main() {
    Application::new().with_assets(Assets).run(|cx: &mut App| {
        load_embedded_fonts(cx);
        let bounds = Bounds::centered(None, size(px(1200.0), px(780.0)), cx);
        let _ = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(880.0), px(580.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Vendetta".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(18.0), px(20.0))),
                }),
                focus: true,
                show: true,
                ..Default::default()
            },
            |window, cx| cx.new(|cx| LauncherApp::new(window, cx)),
        );
        cx.activate(true);
    });
}
