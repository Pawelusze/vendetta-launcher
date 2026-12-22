use cobble_core::error::Result;
use cobble_core::settings::{self, GlobalSettings, MemoryAdvice, Settings};
use tauri::{AppHandle, State};

use super::open_path;
use crate::app::AppState;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.get()
}

#[tauri::command]
pub async fn save_settings(
    settings: GlobalSettings,
    state: State<'_, AppState>,
) -> Result<Settings> {
    state.save_settings(settings).await
}

#[tauri::command]
pub async fn complete_setup(state: State<'_, AppState>) -> Result<Settings> {
    state.complete_setup().await
}

#[tauri::command]
pub fn memory_advice() -> MemoryAdvice {
    settings::memory_advice()
}

#[tauri::command]
pub fn instances_path(state: State<'_, AppState>) -> String {
    state.paths.instances().display().to_string()
}

#[tauri::command]
pub fn open_instances_dir(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    open_path(&app, &state.paths.instances())
}
