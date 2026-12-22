mod packs;
pub mod profiler;
mod tasks;

use std::future::Future;
use std::process::ExitStatus;
use std::sync::Arc;

use reqwest::Client;
use tokio::process::Child;
use tokio::runtime::Handle;
use tokio::task::spawn_blocking;
use tokio_util::sync::CancellationToken;

use profiler::{Profiler, Sample};
pub use tasks::{TaskState, Tasks};

use crate::auth::{Auth, GameSession};
use crate::clock::now_ms;
use crate::console::Console;
use crate::error::{Error, Result};
use crate::events::{CoreEvent, EventSink};
use crate::game::install::{self, Installation};
use crate::game::{diagnose, hooks, launch, theme};
use crate::instances::{Instance, InstanceStore};
use crate::paths::Paths;
use crate::settings::{Settings, SettingsStore};

pub struct Runner {
    runtime: Handle,
    events: EventSink,
    http: Client,
    paths: Paths,
    auth: Arc<Auth>,
    instances: Arc<InstanceStore>,
    console: Arc<Console>,
    settings: Arc<SettingsStore>,
    pub tasks: Arc<Tasks>,
    preparation: tokio::sync::Mutex<()>,
    profiler: Arc<Profiler>,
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

struct LaunchedGame {
    child: Child,
    memory_mb: u32,
}

impl Runner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        runtime: Handle,
        events: EventSink,
        http: Client,
        paths: Paths,
        auth: Arc<Auth>,
        instances: Arc<InstanceStore>,
        console: Arc<Console>,
        settings: Arc<SettingsStore>,
    ) -> Self {
        Self {
            tasks: Arc::new(Tasks::new(Arc::clone(&events))),
            runtime,
            events,
            http,
            paths,
            auth,
            instances,
            console,
            settings,
            preparation: tokio::sync::Mutex::new(()),
            profiler: Arc::new(Profiler::default()),
        }
    }

    pub async fn sample(&self, instance: String) -> Option<Sample> {
        self.profiler.sample_async(instance).await
    }

    pub fn play(self: &Arc<Self>, id: String) -> Result<()> {
        self.play_mode(id, false)
    }

    pub fn play_offline(self: &Arc<Self>, id: String) -> Result<()> {
        self.play_mode(id, true)
    }

    fn play_mode(self: &Arc<Self>, id: String, offline: bool) -> Result<()> {
        self.instances.get(&id)?;
        let cancel = self.tasks.claim(&id)?;
        self.console.reset(&id);
        let runner = Arc::clone(self);
        self.spawn_task(id.clone(), async move {
            runner.launch(&id, offline, &cancel).await
        });
        Ok(())
    }

    fn spawn_task(
        self: &Arc<Self>,
        id: String,
        work: impl Future<Output = Result<()>> + Send + 'static,
    ) {
        let runner = Arc::clone(self);
        self.runtime.spawn(async move {
            let outcome = work.await;
            runner.tasks.release(&id);
            runner.tasks.publish(&id, &TaskState::finished(&outcome));
            if runner.instances.get(&id).is_err() {
                runner.tasks.forget(&id);
            }
        });
    }

    async fn launch(&self, id: &str, offline: bool, cancel: &CancellationToken) -> Result<()> {
        self.tasks.publish(id, &TaskState::Preparing);
        let instance = self.instances.get(id)?;
        let (session, installation) = tokio::select! {
            prepared = self.prepare(&instance, offline) => prepared?,
            () = cancel.cancelled() => return Err(Error::Cancelled),
        };
        let _secret = self.protect_secret(id, &session);

        self.tasks.publish(id, &TaskState::Starting);
        let settings = self.settings.get();
        let game_dir = self.paths.game(id);
        let instance_dir = self.paths.instance_dir(id);
        let theme_dir = game_dir.clone();
        let themed = settings.game_theme;
        spawn_blocking(move || theme::apply(&theme_dir, themed)).await??;

        let options = launch_options(&settings, &instance);
        let context = hooks::Context {
            name: &instance.name,
            id,
            instance_dir: &instance_dir,
            game_dir: &game_dir,
            java: options.java.as_deref().unwrap_or(&installation.java),
        };
        if !instance.hooks.pre_launch.is_empty()
            && !hooks::run(&instance.hooks.pre_launch, &context).await?
        {
            return Err(Error::HookFailed);
        }

        let game = LaunchedGame {
            child: launch::spawn(&self.paths, &installation, &session, &options, &game_dir)?,
            memory_mb: options.memory_mb,
        };
        self.instances.mark_played(id)?;
        let status = self
            .watch(id, game, settings.minimize_on_launch, cancel)
            .await;

        if !instance.hooks.post_exit.is_empty() {
            // The game's own exit status decides the verdict, not the cleanup hook.
            let _ = hooks::run(&instance.hooks.post_exit, &context).await;
        }
        self.verdict(id, status.ok_or(Error::Cancelled)??).await
    }

    async fn prepare(
        &self,
        instance: &Instance,
        offline: bool,
    ) -> Result<(GameSession, Installation)> {
        let game_dir = self.paths.game(&instance.id);
        let installation = async {
            let _slot = self.preparation.lock().await;
            install::install(
                &self.http,
                &self.paths,
                install::Target {
                    game_version: &instance.game_version,
                    loader: instance.loader.as_ref(),
                    lwjgl: instance.lwjgl.as_deref(),
                    game_dir: &game_dir,
                },
                |done, total| self.tasks.report(&instance.id, done, total),
            )
            .await
        };
        if offline {
            let session = self.auth.offline_session()?;
            let installed = installation.await?;
            Ok((session, installed))
        } else {
            tokio::try_join!(self.auth.session(), installation)
        }
    }

    fn protect_secret(&self, id: &str, session: &GameSession) -> Option<SecretGuard> {
        if session.offline {
            return None;
        }
        self.console.protect(id, &session.access_token);
        Some(SecretGuard {
            console: Arc::clone(&self.console),
            instance: id.to_owned(),
        })
    }

    async fn watch(
        &self,
        id: &str,
        mut game: LaunchedGame,
        minimize_launcher: bool,
        cancel: &CancellationToken,
    ) -> Option<std::io::Result<ExitStatus>> {
        if let Some(pid) = game.child.id() {
            self.profiler.attach(id, pid, game.memory_mb);
        }
        self.tasks.publish(
            id,
            &TaskState::Running {
                started_at: now_ms(),
            },
        );
        if minimize_launcher {
            (self.events)(CoreEvent::MinimizeLauncher);
        }
        let stop = CancellationToken::new();
        let tail = tokio::spawn(Arc::clone(&self.console).follow(
            id.to_owned(),
            self.paths.game_log(id),
            stop.clone(),
        ));

        let status = tokio::select! {
            status = game.child.wait() => Some(status),
            () = cancel.cancelled() => None,
        };
        if status.is_none() {
            let _ = game.child.kill().await;
        }
        self.profiler.detach(id);
        stop.cancel();
        let _ = tail.await;
        if minimize_launcher {
            (self.events)(CoreEvent::RestoreLauncher);
        }
        status
    }

    async fn verdict(&self, id: &str, status: ExitStatus) -> Result<()> {
        if status.success() {
            return Ok(());
        }
        let log = self.paths.game_log(id);
        let offenders = spawn_blocking(move || diagnose::incompatible_mods(&log)).await?;
        if offenders.is_empty() {
            Err(Error::GameCrashed(status.code().unwrap_or(-1)))
        } else {
            Err(Error::IncompatibleMods(offenders.join("\n")))
        }
    }
}

fn launch_options(settings: &Settings, instance: &Instance) -> launch::Options {
    launch::Options {
        memory_mb: instance
            .memory_override
            .unwrap_or_else(|| settings.memory_for(instance.pack.is_some())),
        jvm_args: launch::split_arguments(&settings.jvm_args),
        java: (!settings.java_path.is_empty()).then(|| settings.java_path.clone().into()),
        window: (settings.game_width > 0).then_some((settings.game_width, settings.game_height)),
        wrapper: launch::split_arguments(&instance.hooks.wrapper),
    }
}
