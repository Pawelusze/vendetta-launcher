use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use reqwest::Client;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::pack::{self, PackFile, PackIndex};
use super::{ProjectVersion, versions_by_ids};
use crate::error::Result;
use crate::instances::library::{ZIP_BUFFER, add_tree, export_path};
use crate::instances::{Instance, InstanceStore};
use crate::paths::Paths;

pub async fn export_mrpack(
    http: &Client,
    paths: &Paths,
    store: &InstanceStore,
    id: &str,
) -> Result<PathBuf> {
    let instance = store.get(id)?;
    let ids: Vec<String> = instance
        .content
        .iter()
        .map(|record| record.version_id.clone())
        .collect();
    let versions = versions_by_ids(http, &ids).await?;
    let game = paths.game(id);
    tokio::task::spawn_blocking(move || write_mrpack(&instance, &versions, &game)).await?
}

fn write_mrpack(instance: &Instance, versions: &[ProjectVersion], game: &Path) -> Result<PathBuf> {
    let by_version: HashMap<&str, &ProjectVersion> = versions
        .iter()
        .map(|version| (version.id.as_str(), version))
        .collect();
    let mut files = Vec::new();
    let mut packed = HashSet::new();
    for record in &instance.content {
        let Some(file) = by_version
            .get(record.version_id.as_str())
            .and_then(|version| version.primary_file())
        else {
            continue;
        };
        if !game.join(&record.file).is_file() {
            continue;
        }
        files.push(PackFile::new(record.file.clone(), file));
        packed.insert(PathBuf::from(&record.file));
    }
    let index = PackIndex::new(
        instance.name.clone(),
        &instance.game_version,
        instance.loader.as_ref(),
        files,
    );
    let target = export_path(&instance.name, "mrpack")?;
    let mut writer = ZipWriter::new(BufWriter::with_capacity(ZIP_BUFFER, File::create(&target)?));
    writer.start_file(pack::INDEX_NAME, SimpleFileOptions::default())?;
    writer.write_all(&serde_json::to_vec_pretty(&index)?)?;
    let exclude = |relative: &Path| packed.contains(relative) || relative.starts_with("saves");
    add_tree(&mut writer, game, game, pack::OVERRIDES, &exclude)?;
    writer.finish()?.flush()?;
    Ok(target)
}
