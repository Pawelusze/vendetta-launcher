mod accounts;
mod console;
mod content;
mod discover;
mod game;
mod instances;
mod library;
mod settings;
mod system;

use cobble_core::error::{Error, Result};
use tauri::ipc::Invoke;
use tauri::{AppHandle, Wry};
use tauri_plugin_opener::OpenerExt;

pub fn handler() -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        accounts::sign_in,
        accounts::cancel_sign_in,
        accounts::prism_profile,
        accounts::import_prism_account,
        accounts::add_demo_profile,
        accounts::rename_account,
        accounts::select_account,
        accounts::sign_out,
        console::open_console,
        console::console_target,
        console::console_lines,
        console::clear_console,
        content::instance_content,
        content::set_content_enabled,
        content::remove_content,
        content::reveal_content,
        content::install_content,
        content::content_updates,
        content::update_content,
        content::content_requirements,
        content::classify_files,
        content::import_content,
        discover::search_projects,
        discover::project_details,
        discover::pack_contents,
        discover::content_categories,
        discover::install_pack,
        discover::open_modrinth_project,
        discover::open_curseforge,
        game::play,
        game::cancel_task,
        game::process_sample,
        game::reveal_game_log,
        game::game_textures,
        game::game_font,
        game::skin_texture,
        instances::snapshot,
        instances::list_instances,
        instances::select_instance,
        instances::create_instance,
        instances::rename_instance,
        instances::set_instance_memory,
        instances::set_instance_look,
        instances::set_instance_notes,
        instances::set_instance_hooks,
        instances::delete_instance,
        instances::open_instance_dir,
        instances::duplicate_instance,
        instances::export_instance,
        instances::import_instance,
        instances::list_versions,
        instances::loader_versions,
        instances::lwjgl_versions,
        instances::check_compatibility,
        instances::change_versions,
        library::instance_worlds,
        library::instance_screenshots,
        library::open_library_item,
        library::trash_library_item,
        settings::get_settings,
        settings::save_settings,
        settings::complete_setup,
        settings::memory_advice,
        settings::instances_path,
        settings::open_instances_dir,
        system::app_version,
        system::reveal_window,
        system::open_microsoft_setup,
        system::bench_first_paint,
        system::bench_frame_stats,
    ]
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work).await?
}

fn open_url(app: &AppHandle, url: impl Into<String>) -> Result<()> {
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| Error::System(e.to_string()))
}

fn open_path(app: &AppHandle, path: &std::path::Path) -> Result<()> {
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| Error::System(e.to_string()))
}

fn reveal(app: &AppHandle, path: impl AsRef<std::path::Path>) -> Result<()> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| Error::System(e.to_string()))
}
