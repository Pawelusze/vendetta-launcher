use cobble_core::console::ConsoleLine;
use cobble_core::error::{Error, Result};
use tauri::{AppHandle, Emitter, State};

use crate::app::{AppState, events, windows};

const CONSOLE_TITLE: &str = "Konsola";

#[tauri::command]
pub fn open_console(instance: String, app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    state.console.set_target(instance.clone());
    match windows::console(&app) {
        Some(window) => {
            window
                .set_focus()
                .map_err(|e| Error::System(e.to_string()))?;
            app.emit(events::CONSOLE_TARGET, instance)
                .map_err(|e| Error::System(e.to_string()))?;
            Ok(())
        }
        None => windows::open_console(&app, CONSOLE_TITLE),
    }
}

#[tauri::command]
pub fn console_target(state: State<'_, AppState>) -> Option<String> {
    state.console.target()
}

#[tauri::command]
pub fn console_lines(instance: String, state: State<'_, AppState>) -> Vec<ConsoleLine> {
    state.console.lines(&instance)
}

#[tauri::command]
pub fn clear_console(instance: String, state: State<'_, AppState>) {
    state.console.clear(&instance);
}
