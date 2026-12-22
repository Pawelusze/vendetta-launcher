use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use cobble_core::error::{Error, Result};

pub const MAIN: &str = "main";
pub const CONSOLE: &str = "console";

const CONSOLE_SIZE: (f64, f64) = (980.0, 640.0);
const CONSOLE_MIN_SIZE: (f64, f64) = (640.0, 380.0);

static MAIN_REVEALED: AtomicBool = AtomicBool::new(false);

pub fn main(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN)
}

pub fn console(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(CONSOLE)
}

pub fn reveal_main(app: &AppHandle) {
    if MAIN_REVEALED.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Some(window) = main(app) {
        if !window.is_visible().unwrap_or(true) {
            let _ = window.show();
            let _ = window.set_focus();
        }
        super::bench::attach(&window);
    }
}

pub fn focus_main(app: &AppHandle) {
    if let Some(window) = main(app) {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn open_console(app: &AppHandle, title: &str) -> Result<()> {
    let builder = WebviewWindowBuilder::new(app, CONSOLE, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(CONSOLE_SIZE.0, CONSOLE_SIZE.1)
        .min_inner_size(CONSOLE_MIN_SIZE.0, CONSOLE_MIN_SIZE.1)
        .theme(Some(Theme::Dark));
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    builder.build().map_err(|e| Error::System(e.to_string()))?;
    Ok(())
}
