pub mod auth;
pub mod console;
pub mod error;
pub mod events;
pub mod game;
pub mod instances;
pub mod library;
pub mod modrinth;
pub mod paths;
pub mod profiler;
pub mod runner;
pub mod settings;
pub mod store;

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::broadcast;
use tokio::task::{JoinHandle, spawn_blocking};

pub use auth::{Account, Accounts, GameSession};
pub use console::ConsoleLine;
pub use error::{Error, Failure, Result};
pub use events::CoreEvent;
pub use game::catalog::{VersionCatalog, VersionSummary};
pub use game::install::LwjglVersions;
pub use game::loader::{Loader, LoaderKind};
pub use game::meta::Latest;
pub use instances::{ContentItem, ContentKind, ContentRecord, Hooks, Instance, PackOrigin};
pub use library::{Part, Screenshot, World};
pub use modrinth::content::{Compatibility, Update};
pub use modrinth::{
    CategoryTag, GalleryImage, PackEntry, Project, ProjectDetails, ProjectVersion, SearchHit,
    SearchPage, SearchQuery, Side,
};
pub use profiler::Sample;
pub use runner::TaskState;
pub use settings::{GlobalSettings, MemoryAdvice, Settings};

use auth::Auth;
use console::Console;
use game::catalog;
use game::install;
use game::loader;
use game::textures::{self, TextureCache};
use instances::{InstanceStore, NewInstance};
use paths::Paths;
use runner::Runner;
use settings::SettingsStore;

const APP_IDENTIFIER: &str = "dev.cobble.launcher";
const MICROSOFT_SETUP_URL: &str = "https://aka.ms/mce-reviewappid";
const LIBRARY_FOLDERS: [&str; 2] = ["saves", "screenshots"];
const EVENT_CAPACITY: usize = 256;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub accounts: Accounts,
    pub instances: Vec<Instance>,
    pub selected_instance: Option<String>,
    pub tasks: HashMap<String, TaskState>,
}

pub struct Core {
    _runtime: Runtime,
    handle: Handle,
    events: broadcast::Sender<CoreEvent>,
    http: Client,
    paths: Paths,
    auth: Arc<Auth>,
    runner: Arc<Runner>,
    settings: Arc<SettingsStore>,
    instances: Arc<InstanceStore>,
    console: Arc<Console>,
    textures: TextureCache,
}

impl Core {
    pub fn new() -> Result<Arc<Self>> {
        let root = dirs::data_dir()
            .ok_or_else(|| std::io::Error::other("could not determine app data directory"))?
            .join(APP_IDENTIFIER);
        Self::with_root(root)
    }

    pub fn with_root(root: PathBuf) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&root)?;
        let runtime = Builder::new_multi_thread().enable_all().build()?;
        let handle = runtime.handle().clone();
        let (events, _) = broadcast::channel(EVENT_CAPACITY);
        let http = http_client()?;
        let paths = Paths::new(root);
        let settings = Arc::new(SettingsStore::load(paths.clone())?);
        let auth = Arc::new(Auth::load(
            http.clone(),
            paths.clone(),
            Arc::clone(&settings),
        )?);
        let instances = Arc::new(InstanceStore::load(paths.clone())?);
        let console = Arc::new(Console::new(events.clone()));
        let runner = Arc::new(Runner::new(
            handle.clone(),
            events.clone(),
            http.clone(),
            paths.clone(),
            Arc::clone(&auth),
            Arc::clone(&instances),
            Arc::clone(&console),
            Arc::clone(&settings),
        ));
        let warm_auth = Arc::clone(&auth);
        handle.spawn(async move {
            let _ = warm_auth.session().await;
        });
        Ok(Arc::new(Self {
            _runtime: runtime,
            handle,
            events,
            http,
            paths,
            auth,
            runner,
            settings,
            instances,
            console,
            textures: TextureCache::new(),
        }))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.events.subscribe()
    }

    pub fn tokio_handle(&self) -> Handle {
        self.handle.clone()
    }

    pub fn spawn<F>(&self, future: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.handle.spawn(future)
    }

    pub fn app_version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            accounts: self.auth.accounts(),
            instances: self.instances.list(),
            selected_instance: self.settings.get().instance,
            tasks: self.runner.states(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.get()
    }

    pub fn memory_advice(&self) -> MemoryAdvice {
        settings::memory_advice()
    }

    pub fn instances_path(&self) -> PathBuf {
        self.paths.instances()
    }

    pub fn open_instances_dir(&self) -> Result<()> {
        open_path(&self.paths.instances())
    }

    pub fn complete_setup(&self) -> Result<Settings> {
        let saved = self.settings.complete_setup()?;
        let _ = self.events.send(CoreEvent::SettingsChanged(saved.clone()));
        Ok(saved)
    }

    pub fn save_settings(&self, settings: GlobalSettings) -> Result<Settings> {
        let saved = self.settings.save_global(settings)?;
        let _ = self.events.send(CoreEvent::SettingsChanged(saved.clone()));
        Ok(saved)
    }

    pub fn open_microsoft_setup(&self) -> Result<()> {
        open_url(MICROSOFT_SETUP_URL)
    }

    pub async fn list_versions(&self) -> Result<VersionCatalog> {
        catalog::load(&self.http, &self.paths).await
    }

    pub fn list_instances(&self) -> Vec<Instance> {
        self.instances.list()
    }

    pub fn select_instance(&self, id: String) -> Result<()> {
        self.settings.select_instance(id)
    }

    pub async fn create_instance(
        &self,
        name: String,
        game_version: String,
        loader: Option<LoaderKind>,
    ) -> Result<Instance> {
        let loader = match loader {
            Some(kind) => Some(Loader {
                kind,
                version: loader::latest(&self.http, kind, &game_version).await?,
            }),
            None => None,
        };
        self.instances.create(NewInstance {
            name,
            game_version,
            loader,
            memory_override: None,
            icon: None,
            pack: None,
            installing: false,
        })
    }

    pub fn rename_instance(&self, id: &str, name: &str) -> Result<Instance> {
        self.instances.rename(id, name)
    }

    pub fn set_instance_memory(&self, id: &str, megabytes: Option<u32>) -> Result<Instance> {
        self.instances.set_memory(id, megabytes)
    }

    pub fn set_instance_look(
        &self,
        id: &str,
        block: Option<String>,
        background: Option<String>,
    ) -> Result<Instance> {
        self.instances.set_look(id, block, background)
    }

    pub fn set_instance_notes(&self, id: &str, notes: &str) -> Result<Instance> {
        self.instances.set_notes(id, notes)
    }

    pub fn set_instance_hooks(&self, id: &str, hooks: Hooks) -> Result<Instance> {
        self.instances.set_hooks(id, hooks)
    }

    pub async fn delete_instance(&self, id: String) -> Result<()> {
        self.runner.ensure_idle(&id)?;
        let instances = Arc::clone(&self.instances);
        let instance = id.clone();
        spawn_blocking(move || instances.move_to_trash(&id)).await??;
        self.runner.forget(&instance);
        self.console.forget(&instance);
        Ok(())
    }

    pub async fn duplicate_instance(
        &self,
        id: String,
        name: String,
        parts: Vec<Part>,
    ) -> Result<Instance> {
        self.runner.ensure_idle(&id)?;
        let paths = self.paths.clone();
        let instances = Arc::clone(&self.instances);
        spawn_blocking(move || library::duplicate(&paths, &instances, &id, &name, &parts)).await?
    }

    pub async fn export_instance(&self, id: String, format: &str) -> Result<PathBuf> {
        self.runner.ensure_idle(&id)?;
        let target = if format == "mrpack" {
            library::export_mrpack(&self.http, &self.paths, &self.instances, &id).await?
        } else {
            let paths = self.paths.clone();
            let instances = Arc::clone(&self.instances);
            spawn_blocking(move || library::export_zip(&paths, &instances, &id)).await??
        };
        reveal_in_dir(&target)?;
        Ok(target)
    }

    pub async fn import_instance(&self, path: PathBuf) -> Result<Instance> {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("mrpack") => self.runner.import_pack(path).await,
            Some("zip") => {
                let paths = self.paths.clone();
                let instances = Arc::clone(&self.instances);
                spawn_blocking(move || library::import_zip(&paths, &instances, &path)).await?
            }
            _ => Err(Error::UnsafePack(path.display().to_string())),
        }
    }

    pub fn open_instance_dir(&self, id: &str) -> Result<()> {
        self.instances.get(id)?;
        let directory = self.paths.game(id);
        std::fs::create_dir_all(&directory)?;
        open_path(&directory)
    }

    pub async fn pack_contents(&self, version_id: &str) -> Result<Vec<PackEntry>> {
        modrinth::pack_contents(&self.http, version_id).await
    }

    pub async fn loader_versions(
        &self,
        kind: LoaderKind,
        game_version: &str,
    ) -> Result<Vec<String>> {
        ensure_version_text(game_version)?;
        loader::versions(&self.http, kind, game_version).await
    }

    pub async fn lwjgl_versions(&self, game_version: &str) -> Result<LwjglVersions> {
        install::lwjgl_versions(&self.http, &self.paths, game_version).await
    }

    pub async fn check_compatibility(
        &self,
        id: &str,
        game_version: &str,
        loader: Option<LoaderKind>,
    ) -> Result<Compatibility> {
        let instance = self.instances.get(id)?;
        modrinth::content::check(&self.http, &self.paths, &instance, game_version, loader).await
    }

    pub async fn change_versions(
        &self,
        id: String,
        game_version: String,
        loader: Option<Loader>,
        lwjgl: Option<String>,
    ) -> Result<Instance> {
        let _edit = self.runner.begin_edit(&id)?;
        ensure_version_text(&game_version)?;
        for text in loader
            .iter()
            .map(|loader| &loader.version)
            .chain(lwjgl.iter())
        {
            ensure_version_text(text)?;
        }
        if !install::version_exists(&self.http, &self.paths, &game_version).await? {
            return Err(Error::UnknownVersion(game_version));
        }
        let instance = self.instances.get(&id)?;
        let kind = loader.as_ref().map(|loader| loader.kind);
        let unchanged = instance.game_version == game_version
            && instance.loader.as_ref().map(|loader| loader.kind) == kind;
        let content = if unchanged {
            instance.content.clone()
        } else {
            modrinth::content::migrate(&self.http, &self.paths, &instance, &game_version, kind)
                .await?
        };
        self.instances.update(&id, |entry| {
            entry.game_version = game_version;
            entry.loader = loader;
            entry.lwjgl = lwjgl;
            entry.content = content;
        })
    }

    pub async fn process_sample(&self, instance: String) -> Result<Option<Sample>> {
        Ok(self.runner.sample(instance).await)
    }

    pub async fn instance_content(&self, id: String) -> Result<Vec<ContentItem>> {
        let instances = Arc::clone(&self.instances);
        spawn_blocking(move || instances.content(&id)).await?
    }

    pub async fn set_content_enabled(&self, id: String, file: String, enabled: bool) -> Result<()> {
        self.runner.ensure_idle(&id)?;
        let instances = Arc::clone(&self.instances);
        spawn_blocking(move || instances.set_content_enabled(&id, &file, enabled)).await?
    }

    pub async fn remove_content(&self, id: String, file: String) -> Result<Instance> {
        self.runner.ensure_idle(&id)?;
        let instances = Arc::clone(&self.instances);
        spawn_blocking(move || instances.remove_content(&id, &file)).await?
    }

    pub async fn search_projects(&self, query: &SearchQuery) -> Result<SearchPage> {
        modrinth::search(&self.http, query).await
    }

    pub async fn project_details(&self, id: &str) -> Result<ProjectDetails> {
        modrinth::details(&self.http, id).await
    }

    pub async fn install_pack(&self, project_id: &str, version_id: &str) -> Result<Instance> {
        self.runner.install_pack(project_id, version_id).await
    }

    pub async fn install_content(
        &self,
        instance: String,
        project_id: String,
        version_id: Option<String>,
    ) -> Result<Instance> {
        let _edit = self.runner.begin_edit(&instance)?;
        let target = self.instances.get(&instance)?;
        let events = self.events.clone();
        let pid = project_id.clone();
        let progress = move |done: u64, total: u64| {
            let _ = events.send(CoreEvent::ContentProgress {
                project_id: pid.clone(),
                done,
                total,
            });
        };
        let records = modrinth::content::install(
            &self.http,
            &self.paths,
            &target,
            project_id,
            version_id,
            progress,
        )
        .await?;
        self.instances.update(&instance, |entry| {
            entry
                .content
                .retain(|existing| records.iter().all(|record| record.file != existing.file));
            entry.content.extend(records);
        })
    }

    pub async fn content_updates(&self, instance: &str) -> Result<Vec<Update>> {
        let target = self.instances.get(instance)?;
        modrinth::content::updates(&self.http, &self.paths, &target).await
    }

    pub async fn update_content(
        &self,
        instance: String,
        file: String,
        version_id: String,
    ) -> Result<Instance> {
        let _edit = self.runner.begin_edit(&instance)?;
        let target = self.instances.get(&instance)?;
        let record =
            modrinth::content::update(&self.http, &self.paths, &target, &file, &version_id).await?;
        self.instances.update(&instance, |entry| {
            if let Some(existing) = entry
                .content
                .iter_mut()
                .find(|existing| existing.file == file)
            {
                *existing = record;
            }
        })
    }

    pub async fn content_requirements(
        &self,
        instance: &str,
    ) -> Result<HashMap<String, Vec<String>>> {
        let target = self.instances.get(instance)?;
        modrinth::content::requirements(&self.http, &target).await
    }

    pub async fn content_categories(&self) -> Result<Vec<CategoryTag>> {
        modrinth::categories(&self.http).await
    }

    pub async fn import_content(&self, instance: String, paths: Vec<PathBuf>) -> Result<usize> {
        self.runner.ensure_idle(&instance)?;
        let instances = Arc::clone(&self.instances);
        spawn_blocking(move || instances.import_files(&instance, &paths)).await?
    }

    pub async fn classify_files(&self, paths: Vec<PathBuf>) -> Result<Vec<&'static str>> {
        spawn_blocking(move || {
            paths
                .iter()
                .take(64)
                .map(|path| {
                    if library::is_instance_archive(path) {
                        "instance"
                    } else {
                        match instances::import_kind(path, true) {
                            Some(ContentKind::Mod) => "mod",
                            Some(ContentKind::Resourcepack) => "resourcepack",
                            Some(ContentKind::Shader) => "shader",
                            None => "unknown",
                        }
                    }
                })
                .collect()
        })
        .await
        .map_err(Into::into)
    }

    pub fn open_curseforge(&self, kind: &str) -> Result<()> {
        let class = match kind {
            "mod" => "mc-mods",
            "resourcepack" => "texture-packs",
            "shader" => "shaders",
            _ => return Err(Error::UnsafePack(kind.to_owned())),
        };
        open_url(&format!(
            "https://www.curseforge.com/minecraft/search?class={class}"
        ))
    }

    pub fn open_modrinth_project(&self, project_id: &str) -> Result<()> {
        let id = modrinth::checked_id(project_id)?;
        open_url(&format!("https://modrinth.com/project/{id}"))
    }

    pub fn reveal_content(&self, instance: &str, file: &str) -> Result<()> {
        let path = self.instances.existing_content(instance, file)?;
        reveal_in_dir(&path)
    }

    pub async fn sign_in(&self) -> Result<Accounts> {
        self.auth.sign_in(open_url).await
    }

    pub fn cancel_sign_in(&self) {
        self.auth.cancel_sign_in();
    }

    pub async fn prism_profile(&self) -> Option<String> {
        self.auth.prism_profile().await
    }

    pub async fn import_prism_account(&self) -> Result<Accounts> {
        self.auth.import_prism().await
    }

    pub fn add_demo_profile(&self, name: &str) -> Result<Accounts> {
        self.auth.add_demo(name)
    }

    pub fn rename_account(&self, id: &str, name: &str) -> Result<Accounts> {
        self.auth.rename(id, name.trim())
    }

    pub fn select_account(&self, id: &str) -> Result<Accounts> {
        self.auth.select(id)
    }

    pub async fn sign_out(&self, id: &str) -> Result<Accounts> {
        self.auth.sign_out(id).await
    }

    pub async fn game_textures(&self, names: Vec<String>) -> Result<Vec<u8>> {
        textures::read(&self.http, &self.paths, &self.textures, names).await
    }

    pub async fn game_font(&self) -> Result<String> {
        textures::font_layout(&self.http, &self.paths, &self.textures).await
    }

    pub async fn skin_texture(&self, url: &str) -> Result<Vec<u8>> {
        textures::skin(&self.http, &self.paths, &self.textures, url).await
    }

    pub fn play(&self, id: String) -> Result<()> {
        if self.auth.accounts().active.is_none() {
            return Err(Error::NotSignedIn);
        }
        self.runner.play(id)
    }

    pub fn cancel_task(&self, id: &str) {
        self.runner.cancel(id);
    }

    pub fn reveal_game_log(&self, id: &str) -> Result<()> {
        self.instances.get(id)?;
        reveal_in_dir(&self.paths.game_log(id))
    }

    pub fn set_console_target(&self, instance: String) {
        self.console.set_target(instance);
    }

    pub fn console_target(&self) -> Option<String> {
        self.console.target()
    }

    pub fn console_lines(&self, instance: &str) -> Vec<ConsoleLine> {
        self.console.lines(instance)
    }

    pub fn clear_console(&self, instance: &str) {
        self.console.clear(instance);
    }

    pub async fn instance_worlds(&self, id: String) -> Result<Vec<World>> {
        self.instances.get(&id)?;
        let paths = self.paths.clone();
        Ok(spawn_blocking(move || library::worlds(&paths, &id)).await?)
    }

    pub async fn instance_screenshots(&self, id: String) -> Result<Vec<Screenshot>> {
        self.instances.get(&id)?;
        let paths = self.paths.clone();
        Ok(spawn_blocking(move || library::screenshots(&paths, &id)).await?)
    }

    pub fn open_library_item(&self, id: &str, folder: &str, name: &str) -> Result<()> {
        let path = self.library_path(id, folder, name)?;
        if folder == "saves" {
            reveal_in_dir(&path)
        } else {
            open_path(&path)
        }
    }

    pub async fn trash_library_item(
        &self,
        id: String,
        folder: String,
        name: String,
    ) -> Result<()> {
        self.runner.ensure_idle(&id)?;
        let path = self.library_path(&id, &folder, &name)?;
        spawn_blocking(move || instances::trash_path(&path)).await?
    }

    fn library_path(&self, id: &str, folder: &str, name: &str) -> Result<PathBuf> {
        self.instances.get(id)?;
        if !LIBRARY_FOLDERS.contains(&folder) {
            return Err(Error::UnsafePack(folder.to_owned()));
        }
        library::game_child(&self.paths, id, folder, name)
    }
}

fn http_client() -> reqwest::Result<Client> {
    Client::builder()
        .user_agent(concat!("Vendetta/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
}

fn ensure_version_text(text: &str) -> Result<()> {
    if loader::valid_version(text) {
        Ok(())
    } else {
        Err(Error::UnsafePack(text.to_owned()))
    }
}

fn open_url(url: &str) -> Result<()> {
    open::that_detached(url).map_err(Into::into)
}

fn open_path(path: &Path) -> Result<()> {
    open::that_detached(path).map_err(Into::into)
}

#[cfg(target_os = "macos")]
fn reveal_in_dir(path: &Path) -> Result<()> {
    std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn()?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn reveal_in_dir(path: &Path) -> Result<()> {
    std::process::Command::new("explorer")
        .arg("/select,")
        .arg(path)
        .spawn()?;
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn reveal_in_dir(path: &Path) -> Result<()> {
    open::that_detached(path.parent().unwrap_or(path)).map_err(Into::into)
}
