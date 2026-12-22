use std::sync::Arc;

use cobble_core::auth::Accounts;
use cobble_core::error::Result;
use tauri::{AppHandle, State};

use super::{blocking, open_url};
use crate::app::AppState;

#[tauri::command]
pub async fn sign_in(app: AppHandle, state: State<'_, AppState>) -> Result<Accounts> {
    state.auth.sign_in(|url| open_url(&app, url)).await
}

#[tauri::command]
pub fn cancel_sign_in(state: State<'_, AppState>) {
    state.auth.cancel_sign_in();
}

#[tauri::command]
pub async fn prism_profile(state: State<'_, AppState>) -> Result<Option<String>> {
    Ok(state.auth.prism_profile().await)
}

#[tauri::command]
pub async fn import_prism_account(state: State<'_, AppState>) -> Result<Accounts> {
    state.auth.import_prism().await
}

#[tauri::command]
pub async fn add_demo_profile(name: String, state: State<'_, AppState>) -> Result<Accounts> {
    let auth = Arc::clone(&state.auth);
    blocking(move || auth.add_demo(&name)).await
}

#[tauri::command]
pub async fn rename_account(
    id: String,
    name: String,
    state: State<'_, AppState>,
) -> Result<Accounts> {
    let auth = Arc::clone(&state.auth);
    blocking(move || auth.rename(&id, name.trim())).await
}

#[tauri::command]
pub async fn select_account(id: String, state: State<'_, AppState>) -> Result<Accounts> {
    let auth = Arc::clone(&state.auth);
    blocking(move || auth.select(&id)).await
}

#[tauri::command]
pub async fn sign_out(id: String, state: State<'_, AppState>) -> Result<Accounts> {
    state.auth.sign_out(&id).await
}
