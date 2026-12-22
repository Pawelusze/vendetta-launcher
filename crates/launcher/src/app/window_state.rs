use std::fs;
use std::path::PathBuf;

use cobble_core::paths::Paths;
use gpui::{App, Bounds, Pixels, WindowBounds, point, px, size};
use serde::{Deserialize, Serialize};

use crate::theme;

const STATE_FILE: &str = "window-state-gpui.json";

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct SavedWindowState {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

fn state_path() -> Option<PathBuf> {
    Paths::default_root().map(|dir| dir.join(STATE_FILE))
}

pub fn load_main_window_bounds(cx: &App) -> WindowBounds {
    let fallback = WindowBounds::Windowed(Bounds::centered(
        None,
        size(px(theme::WINDOW_WIDTH), px(theme::WINDOW_HEIGHT)),
        cx,
    ));

    let Some(path) = state_path() else {
        return fallback;
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return fallback;
    };
    let Ok(saved) = serde_json::from_str::<SavedWindowState>(&raw) else {
        return fallback;
    };

    if saved.width < theme::WINDOW_MIN_WIDTH || saved.height < theme::WINDOW_MIN_HEIGHT {
        return fallback;
    }

    let bounds = Bounds::new(
        point(px(saved.x), px(saved.y)),
        size(px(saved.width), px(saved.height)),
    );
    if saved.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

pub fn save_main_window_bounds(bounds: Bounds<Pixels>, maximized: bool) {
    let Some(path) = state_path() else {
        return;
    };
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width < theme::WINDOW_MIN_WIDTH || height < theme::WINDOW_MIN_HEIGHT {
        return;
    }
    let state = SavedWindowState {
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        width,
        height,
        maximized,
    };
    if let Ok(json) = serde_json::to_string_pretty(&state) {
        let _ = fs::write(path, json);
    }
}
