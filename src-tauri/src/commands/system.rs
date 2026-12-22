use cobble_core::MICROSOFT_SETUP_URL;
use cobble_core::error::Result;
use tauri::AppHandle;

use super::open_url;
use crate::app::windows;

#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub fn reveal_window(app: AppHandle) {
    windows::reveal_main(&app);
}

#[tauri::command]
pub fn open_microsoft_setup(app: AppHandle) -> Result<()> {
    open_url(&app, MICROSOFT_SETUP_URL)
}

#[tauri::command]
pub fn bench_first_paint() {
    crate::app::bench::report_first_paint();
}

#[tauri::command]
pub fn bench_frame_stats(p50_ms: f64, p99_ms: f64, count: usize) {
    crate::app::bench::report_frame_stats(p50_ms, p99_ms, count);
}
