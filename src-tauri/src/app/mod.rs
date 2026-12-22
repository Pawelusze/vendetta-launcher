pub mod bench;
pub mod events;
pub mod state;
pub mod windows;

use std::sync::Arc;
use std::time::Duration;

use tauri::{App, Manager, WindowEvent};
use tauri_plugin_window_state::StateFlags;

pub use state::AppState;

use crate::commands;

const REVEAL_FALLBACK: Duration = Duration::from_millis(1500);

pub fn run() {
    let mut builder = tauri::Builder::default();
    if !bench::enabled() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            windows::focus_main(app);
        }));
    }
    builder
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&[windows::CONSOLE])
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .on_window_event(|window, event| {
            if window.label() == windows::MAIN
                && matches!(event, WindowEvent::Destroyed)
                && let Some(console) = windows::console(window.app_handle())
            {
                let _ = console.close();
            }
        })
        .setup(setup)
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("failed to run application");
}

fn setup(app: &mut App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let startup = state::build(app.handle())?;
    let auth = Arc::clone(&startup.state.auth);
    app.manage(startup.state);

    let abandoned = startup.abandoned_installs;
    if !abandoned.is_empty() {
        tauri::async_runtime::spawn_blocking(move || {
            for directory in abandoned {
                let _ = std::fs::remove_dir_all(directory);
            }
        });
    }
    tauri::async_runtime::spawn(async move {
        let _ = auth.session().await;
    });

    // Wait for the frontend reveal_window call so the window doesn't flash empty;
    // keep a fallback timer in case frontend initialization stalls.
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(REVEAL_FALLBACK).await;
        windows::reveal_main(&handle);
    });
    Ok(())
}
