use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use reqwest::Client;
use serde::Serialize;
use tokio::runtime::Handle;
use tokio::sync::broadcast;
use tokio::task::spawn_blocking;
use tokio_util::sync::CancellationToken;

use crate::core::auth::Auth;
use crate::core::console::Console;
use crate::core::error::{Error, Failure, Result};
use crate::core::events::CoreEvent;
use crate::core::game::loader::Loader;
use crate::core::game::{diagnose, hooks, install, launch, theme};
use crate::core::instances::{Instance, InstanceStore, NewInstance, PackOrigin, now_ms};
use crate::core::modrinth::{self, pack};
use crate::core::paths::Paths;
use crate::core::profiler::{Profiler, Sample};
use crate::core::settings::SettingsStore;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum TaskState {
    Idle,
    Preparing,
    Downloading {
        done: u64,
        total: u64,
    },
    Starting,
    Running {
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    Failed {
        failure: Failure,
    },
}

pub struct Runner {
    runtime: Handle,
    events: broadcast::Sender<CoreEvent>,
    http: Client,
    paths: Paths,
    auth: Arc<Auth>,
    instances: Arc<InstanceStore>,
    console: Arc<Console>,
    settings: Arc<SettingsStore>,
    states: Mutex<HashMap<String, TaskState>>,
    active: Mutex<HashMap<String, CancellationToken>>,
    preparations: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    profiler: Arc<Profiler>,
    edits: Mutex<HashMap<String, u32>>,
}

pub struct EditGuard {
    runner: Arc<Runner>,
    instance: String,
}

impl Drop for EditGuard {
    fn drop(&mut self) {
        let mut edits = self
            .runner
            .edits
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(count) = edits.get_mut(&self.instance) {
            *count -= 1;
            if *count == 0 {
                edits.remove(&self.instance);
            }
        }
    }
}

struct SecretGuard {
    console: Arc<Console>,
    instance: String,
}

impl Drop for SecretGuard {
    fn drop(&mut self) {
        self.console.unprotect(&self.instance);
    }
}

impl Runner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        runtime: Handle,
        events: broadcast::Sender<CoreEvent>,
        http: Client,
        paths: Paths,
        auth: Arc<Auth>,
        instances: Arc<InstanceStore>,
        console: Arc<Console>,
        settings: Arc<SettingsStore>,
    ) -> Self {
        Self {
            runtime,
            events,
            http,
            paths,
            auth,
            instances,
            console,
            settings,
            states: Mutex::default(),
            active: Mutex::default(),
            preparations: Mutex::default(),
            profiler: Arc::new(Profiler::default()),
            edits: Mutex::default(),
        }
    }

    pub fn states(&self) -> HashMap<String, TaskState> {
        self.states
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    pub fn begin_edit(self: &Arc<Self>, instance: &str) -> Result<EditGuard> {
        let active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if active.contains_key(instance) {
            return Err(Error::Busy);
        }
        *self
            .edits
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .entry(instance.to_owned())
            .or_default() += 1;
        Ok(EditGuard {
            runner: Arc::clone(self),
            instance: instance.to_owned(),
        })
    }

    pub fn forget(&self, instance: &str) {
        self.states
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(instance);
    }

    pub async fn sample(&self, instance: String) -> Option<Sample> {
        self.profiler.sample_async(instance).await
    }

    pub fn ensure_idle(&self, instance: &str) -> Result<()> {
        if self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .contains_key(instance)
        {
            Err(Error::Busy)
        } else {
            Ok(())
        }
    }

    pub fn cancel(&self, instance: &str) {
        if let Some(token) = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(instance)
        {
            token.cancel();
        }
    }

    pub fn play(self: &Arc<Self>, id: String) -> Result<()> {
        self.instances.get(&id)?;
        let cancel = self.claim(&id)?;
        self.console.reset(&id);
        let runner = Arc::clone(self);
        self.spawn_task(id.clone(), async move { runner.launch(&id, &cancel).await });
        Ok(())
    }

    pub async fn install_pack(
        self: &Arc<Self>,
        project_id: &str,
        version_id: &str,
    ) -> Result<Instance> {
        let (project, version) = tokio::try_join!(
            modrinth::project(&self.http, project_id),
            modrinth::version(&self.http, version_id),
        )?;
        let game_version = version
            .game_versions
            .first()
            .cloned()
            .ok_or_else(|| Error::NoCompatibleVersion(project.title.clone()))?;
        let instance = self.instances.create(NewInstance {
            name: project.title.clone(),
            game_version,
            loader: None,
            memory_override: None,
            icon: project.icon_url.clone(),
            pack: Some(PackOrigin {
                project_id: project.id.clone(),
                version_id: version.id.clone(),
                version_name: version.version_number.clone(),
            }),
            installing: true,
        })?;

        let cancel = self.claim(&instance.id)?;
        let runner = Arc::clone(self);
        let id = instance.id.clone();
        self.spawn_task(instance.id.clone(), async move {
            let outcome = runner.unpack(&id, &version, &cancel).await;
            if outcome.is_err() {
                runner.instances.remove(&id).await?;
            }
            outcome
        });
        Ok(instance)
    }

    pub async fn import_pack(self: &Arc<Self>, source: PathBuf) -> Result<Instance> {
        let summary_path = source.clone();
        let summary = spawn_blocking(move || pack::summary(&summary_path)).await??;
        let name = if summary.name.trim().is_empty() {
            source
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Modpack")
                .to_owned()
        } else {
            summary.name.clone()
        };
        let instance = self.instances.create(NewInstance {
            name,
            game_version: summary.game_version,
            loader: summary.loader,
            memory_override: None,
            icon: None,
            pack: None,
            installing: true,
        })?;
        let archive = self.paths.instance_dir(&instance.id).join("pack.mrpack");
        let dest = archive.clone();
        spawn_blocking(move || std::fs::copy(&source, &dest)).await??;
        let cancel = self.claim(&instance.id)?;
        let runner = Arc::clone(self);
        let id = instance.id.clone();
        let lock_key = format!("pack:{id}");
        self.spawn_task(instance.id.clone(), async move {
            runner.publish(&id, TaskState::Preparing);
            let lock = runner.prep_lock(&lock_key);
            let installed = async {
                let _slot = lock.lock().await;
                pack::install_archive(&runner.http, &runner.paths, &id, archive, |done, total| {
                    runner.report(&id, done, total);
                })
                .await
            };
            let outcome = tokio::select! {
                installed = installed => installed,
                () = cancel.cancelled() => Err(Error::Cancelled),
            };
            match outcome {
                Ok(installed) => {
                    runner.instances.update(&id, |entry| {
                        entry.game_version = installed.game_version;
                        entry.loader = installed.loader;
                        entry.content = installed.content;
                        entry.installing = false;
                    })?;
                    Ok(())
                }
                Err(error) => {
                    runner.instances.remove(&id).await?;
                    Err(error)
                }
            }
        });
        Ok(instance)
    }

    fn prep_lock(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut map = self
            .preparations
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        Arc::clone(
            map.entry(key.to_owned())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
        )
    }

    fn claim(&self, id: &str) -> Result<CancellationToken> {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if active.contains_key(id)
            || self
                .edits
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .contains_key(id)
        {
            return Err(Error::Busy);
        }
        let token = CancellationToken::new();
        active.insert(id.to_owned(), token.clone());
        Ok(token)
    }

    fn spawn_task(
        self: &Arc<Self>,
        id: String,
        work: impl Future<Output = Result<()>> + Send + 'static,
    ) {
        let runner = Arc::clone(self);
        self.runtime.spawn(async move {
            let outcome = work.await;
            runner
                .active
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .remove(&id);
            runner.publish(
                &id,
                match outcome {
                    Ok(()) | Err(Error::Cancelled) => TaskState::Idle,
                    Err(error) => TaskState::Failed {
                        failure: Failure::from(&error),
                    },
                },
            );
            if runner.instances.get(&id).is_err() {
                runner.forget(&id);
            }
        });
    }

    async fn unpack(
        &self,
        id: &str,
        version: &modrinth::ProjectVersion,
        cancel: &CancellationToken,
    ) -> Result<()> {
        self.publish(id, TaskState::Preparing);
        let lock = self.prep_lock(&format!("pack:{id}"));
        let installed = async {
            let _slot = lock.lock().await;
            pack::install(&self.http, &self.paths, id, version, |done, total| {
                self.report(id, done, total);
            })
            .await
        };
        let installed = tokio::select! {
            installed = installed => installed?,
            () = cancel.cancelled() => return Err(Error::Cancelled),
        };
        self.instances.update(id, |instance| {
            instance.game_version = installed.game_version;
            instance.loader = installed.loader;
            instance.content = installed.content;
            instance.installing = false;
        })?;
        Ok(())
    }

    async fn launch(&self, id: &str, cancel: &CancellationToken) -> Result<()> {
        self.publish(id, TaskState::Preparing);
        let instance = self.instances.get(id)?;
        let game_dir = self.paths.game(id);
        let lock_key = version_lock_key(
            &instance.game_version,
            instance.loader.as_ref(),
            instance.lwjgl.as_deref(),
        );
        let lock = self.prep_lock(&lock_key);
        let prepared = async {
            let installation = async {
                let _slot = lock.lock().await;
                let loader: Option<&Loader> = instance.loader.as_ref();
                install::install(
                    &self.http,
                    &self.paths,
                    install::Target {
                        game_version: &instance.game_version,
                        loader,
                        lwjgl: instance.lwjgl.as_deref(),
                        game_dir: &game_dir,
                    },
                    |done, total| self.report(id, done, total),
                )
                .await
            };
            tokio::try_join!(self.auth.session(), installation)
        };
        let (session, installation) = tokio::select! {
            prepared = prepared => prepared?,
            () = cancel.cancelled() => return Err(Error::Cancelled),
        };

        let _secret_guard = if !session.offline {
            self.console.protect(id, &session.access_token);
            Some(SecretGuard {
                console: Arc::clone(&self.console),
                instance: id.to_owned(),
            })
        } else {
            None
        };

        self.publish(id, TaskState::Starting);
        let settings = self.settings.get();
        let theme_dir = game_dir.clone();
        let theme_enabled = settings.game_theme;
        spawn_blocking(move || theme::apply(&theme_dir, theme_enabled)).await??;

        let options = launch::Options {
            memory_mb: instance
                .memory_override
                .unwrap_or_else(|| settings.memory_for(instance.pack.is_some())),
            jvm_args: launch::split_arguments(&settings.jvm_args),
            java: (!settings.java_path.is_empty()).then(|| settings.java_path.clone().into()),
            window: (settings.game_width > 0)
                .then_some((settings.game_width, settings.game_height)),
            wrapper: launch::split_arguments(&instance.hooks.wrapper),
        };
        let java = options
            .java
            .clone()
            .unwrap_or_else(|| installation.java.clone());
        let instance_dir = self.paths.instance_dir(id);
        let context = hooks::Context {
            name: &instance.name,
            id,
            instance_dir: &instance_dir,
            game_dir: &game_dir,
            java: &java,
        };
        if !instance.hooks.pre_launch.is_empty()
            && !hooks::run(&instance.hooks.pre_launch, &context).await?
        {
            return Err(Error::HookFailed);
        }
        let mut child = launch::spawn(&self.paths, &installation, &session, &options, &game_dir)?;
        self.instances.mark_played(id)?;
        if let Some(pid) = child.id() {
            self.profiler.attach(id, pid, options.memory_mb);
        }
        self.publish(
            id,
            TaskState::Running {
                started_at: now_ms(),
            },
        );
        if settings.open_console {
            self.console.set_target(id.to_owned());
            let _ = self.events.send(CoreEvent::OpenConsole {
                instance: id.to_owned(),
            });
        }
        if settings.minimize_on_launch {
            let _ = self.events.send(CoreEvent::MinimizeMain);
        }
        let stop = CancellationToken::new();
        let tail = tokio::spawn(Arc::clone(&self.console).follow(
            id.to_owned(),
            self.paths.game_log(id),
            stop.clone(),
        ));
        let status = tokio::select! {
            status = child.wait() => Some(status),
            () = cancel.cancelled() => None,
        };
        if status.is_none() {
            child.kill().await?;
        }
        self.profiler.detach(id);
        stop.cancel();
        let _ = tail.await;
        if settings.minimize_on_launch {
            let _ = self.events.send(CoreEvent::RestoreMain);
        }
        if !instance.hooks.post_exit.is_empty() {
            let _ = hooks::run(&instance.hooks.post_exit, &context).await;
        }
        let status = status.ok_or(Error::Cancelled)??;
        if status.success() {
            return Ok(());
        }
        let log_path = self.paths.game_log(id);
        let offenders = spawn_blocking(move || diagnose::incompatible_mods(&log_path)).await?;
        if offenders.is_empty() {
            Err(Error::GameCrashed(status.code().unwrap_or(-1)))
        } else {
            Err(Error::IncompatibleMods(offenders.join("\n")))
        }
    }

    fn report(&self, id: &str, done: u64, total: u64) {
        self.publish(
            id,
            if total == 0 {
                TaskState::Preparing
            } else {
                TaskState::Downloading { done, total }
            },
        );
    }

    fn publish(&self, id: &str, state: TaskState) {
        {
            let mut states = self
                .states
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if matches!(state, TaskState::Idle) {
                states.remove(id);
            } else {
                states.insert(id.to_owned(), state.clone());
            }
        }
        let _ = self.events.send(CoreEvent::TaskState {
            instance: id.to_owned(),
            state,
        });
    }
}

fn version_lock_key(game_version: &str, loader: Option<&Loader>, lwjgl: Option<&str>) -> String {
    let loader_part = loader
        .map(|l| format!("{}:{}", l.kind.tag(), l.version))
        .unwrap_or_default();
    let lwjgl_part = lwjgl.unwrap_or_default();
    format!("{game_version}|{loader_part}|{lwjgl_part}")
}
