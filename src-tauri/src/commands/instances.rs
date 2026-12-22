use std::path::PathBuf;
use std::sync::Arc;

use cobble_core::error::Result;
use cobble_core::game::catalog::{self, VersionCatalog};
use cobble_core::game::install::{self, LwjglVersions};
use cobble_core::game::loader::{self, Loader, LoaderKind};
use cobble_core::instances::library::Part;
use cobble_core::instances::{Hooks, Instance};
use cobble_core::modrinth::content::{self, Compatibility};
use cobble_core::{ExportFormat, Snapshot, ensure_version};
use tauri::{AppHandle, State};

use super::{blocking, open_path, reveal};
use crate::app::AppState;

#[tauri::command]
pub fn snapshot(state: State<'_, AppState>) -> Snapshot {
    state.snapshot()
}

#[tauri::command]
pub fn list_instances(state: State<'_, AppState>) -> Vec<Instance> {
    state.instances.list()
}

#[tauri::command]
pub async fn select_instance(id: String, state: State<'_, AppState>) -> Result<()> {
    let settings = Arc::clone(&state.settings);
    blocking(move || settings.select_instance(id)).await
}

#[tauri::command]
pub async fn create_instance(
    name: String,
    game_version: String,
    loader: Option<LoaderKind>,
    state: State<'_, AppState>,
) -> Result<Instance> {
    state.create_instance(name, game_version, loader).await
}

#[tauri::command]
pub async fn rename_instance(
    id: String,
    name: String,
    state: State<'_, AppState>,
) -> Result<Instance> {
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.rename(&id, &name)).await
}

#[tauri::command]
pub async fn set_instance_memory(
    id: String,
    megabytes: Option<u32>,
    state: State<'_, AppState>,
) -> Result<Instance> {
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.set_memory(&id, megabytes)).await
}

#[tauri::command]
pub async fn set_instance_look(
    id: String,
    block: Option<String>,
    background: Option<String>,
    state: State<'_, AppState>,
) -> Result<Instance> {
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.set_look(&id, block, background)).await
}

#[tauri::command]
pub async fn set_instance_notes(
    id: String,
    notes: String,
    state: State<'_, AppState>,
) -> Result<Instance> {
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.set_notes(&id, &notes)).await
}

#[tauri::command]
pub async fn set_instance_hooks(
    id: String,
    hooks: Hooks,
    state: State<'_, AppState>,
) -> Result<Instance> {
    let instances = Arc::clone(&state.instances);
    blocking(move || instances.set_hooks(&id, &hooks)).await
}

#[tauri::command]
pub async fn delete_instance(id: String, state: State<'_, AppState>) -> Result<()> {
    state.delete_instance(id).await
}

#[tauri::command]
pub async fn open_instance_dir(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<()> {
    state.instances.get(&id)?;
    let directory = state.paths.game(&id);
    tokio::fs::create_dir_all(&directory).await?;
    open_path(&app, &directory)
}

#[tauri::command]
pub async fn duplicate_instance(
    id: String,
    name: String,
    parts: Vec<Part>,
    state: State<'_, AppState>,
) -> Result<Instance> {
    state.duplicate_instance(id, name, parts).await
}

#[tauri::command]
pub async fn export_instance(
    id: String,
    format: ExportFormat,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<()> {
    let target = state.export_instance(&id, format).await?;
    reveal(&app, target)
}

#[tauri::command]
pub async fn import_instance(path: PathBuf, state: State<'_, AppState>) -> Result<Instance> {
    state.import_instance(path).await
}

#[tauri::command]
pub async fn list_versions(state: State<'_, AppState>) -> Result<VersionCatalog> {
    catalog::load(&state.http, &state.paths).await
}

#[tauri::command]
pub async fn loader_versions(
    kind: LoaderKind,
    game_version: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>> {
    ensure_version(&game_version)?;
    loader::versions(&state.http, kind, &game_version).await
}

#[tauri::command]
pub async fn lwjgl_versions(
    game_version: String,
    state: State<'_, AppState>,
) -> Result<LwjglVersions> {
    install::lwjgl_versions(&state.http, &state.paths, &game_version).await
}

#[tauri::command]
pub async fn check_compatibility(
    id: String,
    game_version: String,
    loader: Option<LoaderKind>,
    state: State<'_, AppState>,
) -> Result<Compatibility> {
    let instance = state.instances.get(&id)?;
    content::check(&state.http, &state.paths, &instance, &game_version, loader).await
}

#[tauri::command]
pub async fn change_versions(
    id: String,
    game_version: String,
    loader: Option<Loader>,
    lwjgl: Option<String>,
    state: State<'_, AppState>,
) -> Result<Instance> {
    state.change_versions(id, game_version, loader, lwjgl).await
}
