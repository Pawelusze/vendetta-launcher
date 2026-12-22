pub mod auth;
pub mod catalog;
pub mod clock;
pub mod console;
pub mod error;
pub mod events;
pub mod game;
pub mod instances;
pub mod modrinth;
pub mod paths;
pub mod persist;
pub mod runner;
pub mod settings;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::auth::{Accounts, Auth};
use crate::console::Console;
use crate::error::{Error, Result};
use crate::events::{ConsoleWatchCheck, CoreEvent, EventSink};
use crate::game::install;
use crate::game::loader::{self, Loader, LoaderKind};
use crate::game::textures::TextureCache;
use crate::instances::content::import_kind;
use crate::instances::library::{self, Part};
use crate::instances::{ContentKind, Instance, InstanceStore, NewInstance};
use crate::modrinth::content;
use crate::paths::Paths;
use crate::runner::{Runner, TaskState, Tasks};
use crate::settings::{GlobalSettings, Settings, SettingsStore};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(90);
const POOL_MAX_IDLE_PER_HOST: usize = 32;
const MAX_CLASSIFIED_FILES: usize = 64;

pub const MICROSOFT_SETUP_URL: &str = "https://aka.ms/mce-reviewappid";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub accounts: Accounts,
    pub instances: Vec<Instance>,
    pub selected_instance: Option<String>,
    pub tasks: HashMap<String, TaskState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Zip,
    Mrpack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DroppedFile {
    Instance,
    Mod,
    Resourcepack,
    Shader,
    Unknown,
}

impl From<Option<ContentKind>> for DroppedFile {
    fn from(kind: Option<ContentKind>) -> Self {
        match kind {
            Some(ContentKind::Mod) => Self::Mod,
            Some(ContentKind::Resourcepack) => Self::Resourcepack,
            Some(ContentKind::Shader) => Self::Shader,
            None => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryFolder {
    Saves,
    Screenshots,
}

impl LibraryFolder {
    pub fn name(self) -> &'static str {
        match self {
            Self::Saves => "saves",
            Self::Screenshots => "screenshots",
        }
    }
}

pub fn classify_files(paths: &[PathBuf]) -> Vec<DroppedFile> {
    paths
        .iter()
        .take(MAX_CLASSIFIED_FILES)
        .map(|path| {
            if library::is_instance_archive(path) {
                DroppedFile::Instance
            } else {
                import_kind(path, true).into()
            }
        })
        .collect()
}

pub fn ensure_version(text: &str) -> Result<()> {
    if loader::valid_version(text) {
        Ok(())
    } else {
        Err(Error::InvalidInput(text.to_owned()))
    }
}

pub fn modrinth_project_url(project_id: &str) -> Result<String> {
    let id = modrinth::checked_id(project_id)?;
    Ok(format!("https://modrinth.com/project/{id}"))
}

pub fn curseforge_search_url(kind: &str) -> Result<String> {
    let class = match ContentKind::from_project_type(kind) {
        Some(ContentKind::Mod) => "mc-mods",
        Some(ContentKind::Resourcepack) => "texture-packs",
        Some(ContentKind::Shader) => "shaders",
        None => return Err(Error::InvalidInput(kind.to_owned())),
    };
    Ok(format!(
        "https://www.curseforge.com/minecraft/search?class={class}"
    ))
}

pub struct CoreState {
    pub http: Client,
    pub paths: Paths,
    pub auth: Arc<Auth>,
    pub runner: Arc<Runner>,
    pub tasks: Arc<Tasks>,
    pub settings: Arc<SettingsStore>,
    pub instances: Arc<InstanceStore>,
    pub console: Arc<Console>,
    pub textures: TextureCache,
    pub events: EventSink,
}

pub struct Startup {
    pub state: CoreState,
    pub abandoned_installs: Vec<PathBuf>,
}

impl CoreState {
    pub fn build(
        root: PathBuf,
        runtime: tokio::runtime::Handle,
        events: EventSink,
        console_open: ConsoleWatchCheck,
    ) -> Result<Startup> {
        std::fs::create_dir_all(&root)?;

        let http = Client::builder()
            .user_agent(concat!("Vendetta/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(30))
            .pool_max_idle_per_host(POOL_MAX_IDLE_PER_HOST)
            .pool_idle_timeout(POOL_IDLE_TIMEOUT)
            .http2_adaptive_window(true)
            .http2_keep_alive_interval(Duration::from_secs(20))
            .http2_keep_alive_while_idle(false)
            .build()?;
        let paths = Paths::new(root);
        let stale_root = paths.root().to_path_buf();
        runtime.spawn_blocking(move || crate::instances::files::flush_stale_trash(&stale_root));
        let settings = Arc::new(SettingsStore::load(&paths)?);
        let auth = Arc::new(Auth::load(http.clone(), &paths, Arc::clone(&settings))?);
        let (instances, abandoned_installs) = InstanceStore::load(paths.clone())?;
        let instances = Arc::new(instances);
        let console = Arc::new(Console::new(Arc::clone(&events), console_open));
        let runner = Arc::new(Runner::new(
            runtime,
            Arc::clone(&events),
            http.clone(),
            paths.clone(),
            Arc::clone(&auth),
            Arc::clone(&instances),
            Arc::clone(&console),
            Arc::clone(&settings),
        ));
        Ok(Startup {
            state: Self {
                tasks: Arc::clone(&runner.tasks),
                http,
                paths,
                auth,
                runner,
                settings,
                instances,
                console,
                textures: TextureCache::default(),
                events,
            },
            abandoned_installs,
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            accounts: self.auth.accounts(),
            instances: self.instances.list(),
            selected_instance: self.settings.get().instance,
            tasks: self.tasks.states(),
        }
    }

    pub async fn save_settings(&self, next: GlobalSettings) -> Result<Settings> {
        let store = Arc::clone(&self.settings);
        let saved = tokio::task::spawn_blocking(move || store.save_global(&next)).await??;
        (self.events)(CoreEvent::SettingsChanged(saved.clone()));
        Ok(saved)
    }

    pub async fn complete_setup(&self) -> Result<Settings> {
        let store = Arc::clone(&self.settings);
        let saved = tokio::task::spawn_blocking(move || store.complete_setup()).await??;
        (self.events)(CoreEvent::SettingsChanged(saved.clone()));
        Ok(saved)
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
        let instances = Arc::clone(&self.instances);
        tokio::task::spawn_blocking(move || {
            instances.create(NewInstance {
                name,
                game_version,
                loader,
                ..NewInstance::default()
            })
        })
        .await?
    }

    pub async fn delete_instance(&self, id: String) -> Result<()> {
        self.tasks.ensure_idle(&id)?;
        let instances = Arc::clone(&self.instances);
        let removed = id.clone();
        tokio::task::spawn_blocking(move || instances.move_to_trash(&removed)).await??;
        self.tasks.forget(&id);
        self.console.forget(&id);
        Ok(())
    }

    pub async fn duplicate_instance(
        &self,
        id: String,
        name: String,
        parts: Vec<Part>,
    ) -> Result<Instance> {
        self.tasks.ensure_idle(&id)?;
        let paths = self.paths.clone();
        let instances = Arc::clone(&self.instances);
        tokio::task::spawn_blocking(move || {
            library::duplicate(&paths, &instances, &id, &name, &parts)
        })
        .await?
    }

    pub async fn export_instance(&self, id: &str, format: ExportFormat) -> Result<PathBuf> {
        self.tasks.ensure_idle(id)?;
        match format {
            ExportFormat::Mrpack => {
                library::export_mrpack(&self.http, &self.paths, &self.instances, id).await
            }
            ExportFormat::Zip => {
                let paths = self.paths.clone();
                let instances = Arc::clone(&self.instances);
                let id = id.to_owned();
                tokio::task::spawn_blocking(move || library::export_zip(&paths, &instances, &id))
                    .await?
            }
        }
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
                tokio::task::spawn_blocking(move || library::import_zip(&paths, &instances, &path))
                    .await?
            }
            _ => Err(Error::InvalidInput(path.display().to_string())),
        }
    }

    pub async fn change_versions(
        &self,
        id: String,
        game_version: String,
        loader: Option<Loader>,
        lwjgl: Option<String>,
    ) -> Result<Instance> {
        let _edit = self.tasks.begin_edit(&id)?;
        ensure_version(&game_version)?;
        for text in loader
            .iter()
            .map(|loader| &loader.version)
            .chain(lwjgl.iter())
        {
            ensure_version(text)?;
        }
        if !install::version_exists(&self.http, &self.paths, &game_version).await? {
            return Err(Error::UnknownVersion(game_version));
        }
        let instance = self.instances.get(&id)?;
        let kind = loader.as_ref().map(|loader| loader.kind);
        let unchanged = instance.game_version == game_version
            && instance.loader.as_ref().map(|loader| loader.kind) == kind;
        let migrated = if unchanged {
            instance.content.clone()
        } else {
            content::migrate(&self.http, &self.paths, &instance, &game_version, kind).await?
        };
        let instances = Arc::clone(&self.instances);
        tokio::task::spawn_blocking(move || {
            instances.update(&id, |entry| {
                entry.game_version = game_version;
                entry.loader = loader;
                entry.lwjgl = lwjgl;
                entry.content = migrated;
            })
        })
        .await?
    }

    pub async fn install_content(
        &self,
        instance: String,
        project_id: String,
        version_id: Option<String>,
    ) -> Result<Instance> {
        let _edit = self.tasks.begin_edit(&instance)?;
        let target = self.instances.get(&instance)?;
        let events = Arc::clone(&self.events);
        let progress_project = project_id.clone();
        let progress = move |done: u64, total: u64| {
            events(CoreEvent::ContentProgress {
                project_id: progress_project.clone(),
                done,
                total,
            });
        };
        let records = content::install(
            &self.http,
            &self.paths,
            &target,
            project_id,
            version_id,
            progress,
        )
        .await?;
        let instances = Arc::clone(&self.instances);
        tokio::task::spawn_blocking(move || {
            instances.update(&instance, |entry| {
                entry
                    .content
                    .retain(|existing| records.iter().all(|record| record.file != existing.file));
                entry.content.extend(records);
            })
        })
        .await?
    }

    pub async fn update_content(
        &self,
        instance: String,
        file: String,
        version_id: String,
    ) -> Result<Instance> {
        let _edit = self.tasks.begin_edit(&instance)?;
        let target = self.instances.get(&instance)?;
        let record = content::update(&self.http, &self.paths, &target, &file, &version_id).await?;
        let instances = Arc::clone(&self.instances);
        tokio::task::spawn_blocking(move || {
            instances.update(&instance, |entry| {
                if let Some(existing) = entry
                    .content
                    .iter_mut()
                    .find(|existing| existing.file == file)
                {
                    *existing = record;
                }
            })
        })
        .await?
    }

    pub fn play(&self, id: String) -> Result<()> {
        if !self.auth.has_active() {
            return Err(Error::NotSignedIn);
        }
        self.runner.play(id)
    }

    pub fn play_offline(&self, id: String) -> Result<()> {
        if !self.auth.has_active() {
            return Err(Error::NotSignedIn);
        }
        self.runner.play_offline(id)
    }

    pub async fn stage_delete_instance(
        &self,
        id: String,
    ) -> Result<(Instance, crate::instances::files::UndoTicket)> {
        self.tasks.ensure_idle(&id)?;
        let instances = Arc::clone(&self.instances);
        let removed = id.clone();
        let res = tokio::task::spawn_blocking(move || instances.stage_delete(&removed)).await??;
        self.tasks.forget(&id);
        self.console.forget(&id);
        Ok(res)
    }

    pub fn diagnose_crash(
        &self,
        id: &str,
        exit_code: i32,
    ) -> crate::game::diagnose::CrashDiagnosis {
        let log = self.paths.game_log(id);
        crate::game::diagnose::diagnose_crash(&log, exit_code)
    }

    pub fn detect_javas(&self) -> Vec<crate::game::java::DetectedJava> {
        crate::game::java::detect_installed(&self.paths)
    }

    pub fn library_item_path(
        &self,
        id: &str,
        folder: LibraryFolder,
        name: &str,
    ) -> Result<PathBuf> {
        self.instances.get(id)?;
        library::game_child(&self.paths, id, folder.name(), name)
    }
}
