use std::sync::Arc;

use cobble_core::console::ConsoleLine;
use cobble_core::error::{Error, Result};
use cobble_core::events::CoreEvent;
use cobble_core::runner::TaskState;
use cobble_core::{CoreState, Startup};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::{events, windows};

pub type AppState = CoreState;

#[derive(Clone, Serialize)]
struct TaskEvent<'a> {
    instance: &'a str,
    state: &'a TaskState,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ContentProgress<'a> {
    project_id: &'a str,
    done: u64,
    total: u64,
}

#[derive(Clone, Serialize)]
struct LinesEvent<'a> {
    instance: &'a str,
    lines: &'a [ConsoleLine],
}

pub fn build(app: &AppHandle) -> Result<Startup> {
    let root = app
        .path()
        .app_data_dir()
        .map_err(|e| Error::System(e.to_string()))?;
    let runtime = tauri::async_runtime::block_on(async { tokio::runtime::Handle::current() });
    let emit_app = app.clone();
    let sink = Arc::new(move |event: CoreEvent| match event {
        CoreEvent::TaskState { instance, state } => {
            let _ = emit_app.emit(
                events::TASK_STATE,
                TaskEvent {
                    instance: &instance,
                    state: &state,
                },
            );
        }
        CoreEvent::ContentProgress {
            project_id,
            done,
            total,
        } => {
            let _ = emit_app.emit(
                events::CONTENT_PROGRESS,
                ContentProgress {
                    project_id: &project_id,
                    done,
                    total,
                },
            );
        }
        CoreEvent::ConsoleLines { instance, lines } => {
            let _ = emit_app.emit_to(
                windows::CONSOLE,
                events::CONSOLE_LINES,
                LinesEvent {
                    instance: &instance,
                    lines: &lines,
                },
            );
        }
        CoreEvent::ConsoleTarget { instance } => {
            let _ = emit_app.emit_to(windows::CONSOLE, events::CONSOLE_TARGET, instance);
        }
        CoreEvent::SettingsChanged(saved) => {
            let _ = emit_app.emit(events::SETTINGS_CHANGED, &saved);
        }
        CoreEvent::MinimizeLauncher => {
            if let Some(window) = windows::main(&emit_app) {
                let _ = window.minimize();
            }
        }
        CoreEvent::RestoreLauncher => {
            if let Some(window) = windows::main(&emit_app) {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }
    });
    let watch_app = app.clone();
    let console_open = Arc::new(move || windows::console(&watch_app).is_some());
    CoreState::build(root, runtime, sink, console_open)
}
