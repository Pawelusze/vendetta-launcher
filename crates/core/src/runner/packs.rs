use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::task::spawn_blocking;

use super::{Runner, TaskState};
use crate::error::{Error, Result};
use crate::instances::{Instance, NewInstance, PackOrigin};
use crate::modrinth;
use crate::modrinth::pack::{self, InstalledPack};

const FALLBACK_PACK_NAME: &str = "Modpack";
const IMPORTED_ARCHIVE: &str = "pack.mrpack";

impl Runner {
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
            name: project.title,
            game_version,
            icon: project.icon_url,
            pack: Some(PackOrigin {
                project_id: project.id,
                version_id: version.id.clone(),
                version_name: version.version_number.clone(),
            }),
            installing: true,
            ..NewInstance::default()
        })?;
        self.spawn_pack_install(&instance.id, move |runner, id| async move {
            pack::install(&runner.http, &runner.paths, &id, &version, |done, total| {
                runner.tasks.report(&id, done, total);
            })
            .await
        })?;
        Ok(instance)
    }

    pub async fn import_pack(self: &Arc<Self>, source: PathBuf) -> Result<Instance> {
        let summary_source = source.clone();
        let summary = spawn_blocking(move || pack::summary(&summary_source)).await??;
        let name = if summary.name.trim().is_empty() {
            source
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or(FALLBACK_PACK_NAME)
                .to_owned()
        } else {
            summary.name
        };
        let instance = self.instances.create(NewInstance {
            name,
            game_version: summary.game_version,
            loader: summary.loader,
            installing: true,
            ..NewInstance::default()
        })?;
        let archive = self.paths.instance_dir(&instance.id).join(IMPORTED_ARCHIVE);
        tokio::fs::copy(&source, &archive).await?;
        self.spawn_pack_install(&instance.id, move |runner, id| async move {
            pack::install_archive(&runner.http, &runner.paths, &id, archive, |done, total| {
                runner.tasks.report(&id, done, total);
            })
            .await
        })?;
        Ok(instance)
    }

    fn spawn_pack_install<Install, Installing>(
        self: &Arc<Self>,
        id: &str,
        install: Install,
    ) -> Result<()>
    where
        Install: FnOnce(Arc<Self>, String) -> Installing + Send + 'static,
        Installing: Future<Output = Result<InstalledPack>> + Send,
    {
        let cancel = self.tasks.claim(id)?;
        let runner = Arc::clone(self);
        let id = id.to_owned();
        self.spawn_task(id.clone(), async move {
            runner.tasks.publish(&id, &TaskState::Preparing);
            let installing = async {
                let _slot = runner.preparation.lock().await;
                install(Arc::clone(&runner), id.clone()).await
            };
            let outcome = tokio::select! {
                installed = installing => installed,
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
        Ok(())
    }
}
