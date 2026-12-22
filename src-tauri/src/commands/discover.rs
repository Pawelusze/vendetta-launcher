use cobble_core::error::Result;
use cobble_core::instances::Instance;
use cobble_core::modrinth::{
    self, CategoryTag, PackEntry, ProjectDetails, SearchPage, SearchQuery,
};
use tauri::{AppHandle, State};

use super::open_url;
use crate::app::AppState;

#[tauri::command]
pub async fn search_projects(query: SearchQuery, state: State<'_, AppState>) -> Result<SearchPage> {
    modrinth::search(&state.http, &query).await
}

#[tauri::command]
pub async fn project_details(id: String, state: State<'_, AppState>) -> Result<ProjectDetails> {
    modrinth::details(&state.http, &id).await
}

#[tauri::command]
pub async fn pack_contents(
    version_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<PackEntry>> {
    modrinth::pack_contents(&state.http, &version_id).await
}

#[tauri::command]
pub async fn content_categories(state: State<'_, AppState>) -> Result<Vec<CategoryTag>> {
    modrinth::categories(&state.http).await
}

#[tauri::command]
pub async fn install_pack(
    project_id: String,
    version_id: String,
    state: State<'_, AppState>,
) -> Result<Instance> {
    state.runner.install_pack(&project_id, &version_id).await
}

#[tauri::command]
pub fn open_modrinth_project(project_id: String, app: AppHandle) -> Result<()> {
    open_url(&app, cobble_core::modrinth_project_url(&project_id)?)
}

#[tauri::command]
pub fn open_curseforge(kind: String, app: AppHandle) -> Result<()> {
    open_url(&app, cobble_core::curseforge_search_url(&kind)?)
}
