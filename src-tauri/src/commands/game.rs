use cobble_core::error::Result;
use cobble_core::game::textures;
use cobble_core::runner::profiler::Sample;
use tauri::ipc::Response;
use tauri::{AppHandle, State};

use super::reveal;
use crate::app::AppState;

#[tauri::command]
pub fn play(id: String, state: State<'_, AppState>) -> Result<()> {
    state.play(id)
}

#[tauri::command]
pub fn cancel_task(id: String, state: State<'_, AppState>) {
    state.tasks.cancel(&id);
}

#[tauri::command]
pub async fn process_sample(
    instance: String,
    state: State<'_, AppState>,
) -> Result<Option<Sample>> {
    Ok(state.runner.sample(instance).await)
}

#[tauri::command]
pub fn reveal_game_log(id: String, app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    state.instances.get(&id)?;
    reveal(&app, state.paths.game_log(&id))
}

#[tauri::command]
pub async fn game_textures(names: Vec<String>, state: State<'_, AppState>) -> Result<Response> {
    let bundle = textures::read(&state.http, &state.paths, &state.textures, names).await?;
    Ok(Response::new(bundle))
}

#[tauri::command]
pub async fn game_font(state: State<'_, AppState>) -> Result<String> {
    textures::font_layout(&state.http, &state.paths, &state.textures).await
}

#[tauri::command]
pub async fn skin_texture(url: String, state: State<'_, AppState>) -> Result<Response> {
    let bytes = textures::skin(&state.http, &state.paths, &state.textures, &url).await?;
    Ok(Response::new(bytes))
}
