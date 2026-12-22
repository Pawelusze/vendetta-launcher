use cobble_core::LibraryFolder;
use cobble_core::error::Result;
use cobble_core::instances::files;
use cobble_core::instances::library::{self, Screenshot, World};
use tauri::{AppHandle, State};

use super::{blocking, open_path, reveal};
use crate::app::AppState;

#[tauri::command]
pub async fn instance_worlds(id: String, state: State<'_, AppState>) -> Result<Vec<World>> {
    state.instances.get(&id)?;
    let paths = state.paths.clone();
    blocking(move || Ok(library::worlds(&paths, &id))).await
}

#[tauri::command]
pub async fn instance_screenshots(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<Screenshot>> {
    state.instances.get(&id)?;
    let paths = state.paths.clone();
    blocking(move || Ok(library::screenshots(&paths, &id))).await
}

#[tauri::command]
pub fn open_library_item(
    id: String,
    folder: LibraryFolder,
    name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<()> {
    let path = state.library_item_path(&id, folder, &name)?;
    match folder {
        LibraryFolder::Saves => reveal(&app, path),
        LibraryFolder::Screenshots => open_path(&app, &path),
    }
}

#[tauri::command]
pub async fn trash_library_item(
    id: String,
    folder: LibraryFolder,
    name: String,
    state: State<'_, AppState>,
) -> Result<()> {
    state.tasks.ensure_idle(&id)?;
    let path = state.library_item_path(&id, folder, &name)?;
    blocking(move || files::trash(&path)).await
}
