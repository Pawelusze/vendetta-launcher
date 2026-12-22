use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use cobble_core::DroppedFile;
use cobble_core::error::Result;
use cobble_core::instances::{ContentItem, Instance};
use cobble_core::modrinth::content::{self, Update};
use tauri::{AppHandle, State};

use super::{blocking, reveal};
use crate::app::AppState;

#[tauri::command]
pub async fn instance_content(id: String, state: State<'_, AppState>) -> Result<Vec<ContentItem>> {
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.content(&id)).await
}

#[tauri::command]
pub async fn set_content_enabled(
    id: String,
    file: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<()> {
    state.tasks.ensure_idle(&id)?;
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.set_content_enabled(&id, &file, enabled)).await
}

#[tauri::command]
pub async fn remove_content(
    id: String,
    file: String,
    state: State<'_, AppState>,
) -> Result<Instance> {
    state.tasks.ensure_idle(&id)?;
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.remove_content(&id, &file)).await
}

#[tauri::command]
pub fn reveal_content(
    instance: String,
    file: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<()> {
    reveal(&app, state.instances.existing_content(&instance, &file)?)
}

#[tauri::command]
pub async fn install_content(
    instance: String,
    project_id: String,
    version_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Instance> {
    state
        .install_content(instance, project_id, version_id)
        .await
}

#[tauri::command]
pub async fn content_updates(instance: String, state: State<'_, AppState>) -> Result<Vec<Update>> {
    let target = state.instances.get(&instance)?;
    content::updates(&state.http, &state.paths, &target).await
}

#[tauri::command]
pub async fn update_content(
    instance: String,
    file: String,
    version_id: String,
    state: State<'_, AppState>,
) -> Result<Instance> {
    state.update_content(instance, file, version_id).await
}

#[tauri::command]
pub async fn content_requirements(
    instance: String,
    state: State<'_, AppState>,
) -> Result<HashMap<String, Vec<String>>> {
    let target = state.instances.get(&instance)?;
    content::requirements(&state.http, &target).await
}

#[tauri::command]
pub async fn classify_files(paths: Vec<PathBuf>) -> Result<Vec<DroppedFile>> {
    blocking(move || Ok(cobble_core::classify_files(&paths))).await
}

#[tauri::command]
pub async fn import_content(
    instance: String,
    paths: Vec<PathBuf>,
    state: State<'_, AppState>,
) -> Result<usize> {
    state.tasks.ensure_idle(&instance)?;
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.import_files(&instance, &paths)).await
}
