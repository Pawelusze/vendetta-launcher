use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::task::spawn_blocking;
use zip::ZipArchive;

use super::{
    FileHashes, Project, ProjectVersion, VersionFile, is_allowed, projects, safe_relative,
    versions_by_hash,
};
use crate::error::{Error, Result};
use crate::game::download::{self, Item};
use crate::game::loader::{Loader, LoaderKind, valid_version};
use crate::instances::{ContentKind, ContentRecord};
use crate::paths::Paths;

pub const INDEX_NAME: &str = "modrinth.index.json";
pub const OVERRIDES: &str = "overrides/";
const CLIENT_OVERRIDES: &str = "client-overrides/";
const MAX_INDEX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_OVERRIDE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const ZIP_BUFFER: usize = 64 * 1024;
const FORMAT_VERSION: u32 = 1;
const GAME: &str = "minecraft";
const EXPORTED_VERSION: &str = "1.0.0";
const UNSUPPORTED: &str = "unsupported";

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackIndex {
    #[serde(default)]
    format_version: u32,
    #[serde(default)]
    game: String,
    #[serde(default)]
    version_id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    files: Vec<PackFile>,
    dependencies: HashMap<String, String>,
}

impl PackIndex {
    pub fn new(
        name: String,
        game_version: &str,
        loader: Option<&Loader>,
        files: Vec<PackFile>,
    ) -> Self {
        let mut dependencies = HashMap::from([(GAME.to_owned(), game_version.to_owned())]);
        if let Some(loader) = loader {
            dependencies.insert(loader_key(loader.kind).to_owned(), loader.version.clone());
        }
        Self {
            format_version: FORMAT_VERSION,
            game: GAME.to_owned(),
            version_id: EXPORTED_VERSION.to_owned(),
            name,
            files,
            dependencies,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackFile {
    path: String,
    hashes: FileHashes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    env: Option<PackEnv>,
    downloads: Vec<String>,
    file_size: u64,
}

impl PackFile {
    pub fn new(path: String, file: &VersionFile) -> Self {
        Self {
            path,
            hashes: file.hashes.clone(),
            env: None,
            downloads: vec![file.url.clone()],
            file_size: file.size,
        }
    }

    fn wanted_on_client(&self) -> bool {
        self.env
            .as_ref()
            .is_none_or(|env| env.client != UNSUPPORTED)
    }

    fn item(&self, game: &Path) -> Result<Item> {
        let url = self
            .downloads
            .iter()
            .find(|url| is_allowed(url))
            .ok_or_else(|| Error::UnsafePack(self.path.clone()))?;
        Ok(Item {
            sha512: self.hashes.sha512.clone(),
            ..Item::new(
                url.clone(),
                game.join(safe_relative(&self.path)?),
                Some(self.hashes.sha1.clone()),
                Some(self.file_size),
            )
        })
    }
}

#[derive(Deserialize, Serialize)]
struct PackEnv {
    client: String,
}

pub struct InstalledPack {
    pub game_version: String,
    pub loader: Option<Loader>,
    pub content: Vec<ContentRecord>,
}

pub struct PackSummary {
    pub name: String,
    pub game_version: String,
    pub loader: Option<Loader>,
}

pub async fn install(
    http: &Client,
    paths: &Paths,
    instance_id: &str,
    version: &ProjectVersion,
    report: impl FnMut(u64, u64),
) -> Result<InstalledPack> {
    let file = version
        .primary_file()
        .ok_or_else(|| Error::NoCompatibleVersion(version.name.clone()))?;
    let archive = paths.instance_dir(instance_id).join("pack.mrpack");
    download::fetch_all(http, vec![file.item(archive.clone())], |_, _| {}).await?;
    install_archive(http, paths, instance_id, archive, report).await
}

pub fn summary(path: &Path) -> Result<PackSummary> {
    let index = read_index(path)?;
    let (game_version, loader) = dependencies(&index.dependencies)?;
    Ok(PackSummary {
        name: index.name,
        game_version,
        loader,
    })
}

pub async fn install_archive(
    http: &Client,
    paths: &Paths,
    instance_id: &str,
    archive: PathBuf,
    report: impl FnMut(u64, u64),
) -> Result<InstalledPack> {
    let reader = archive.clone();
    let index = spawn_blocking(move || read_index(&reader)).await??;
    let (game_version, loader) = dependencies(&index.dependencies)?;

    let game = paths.game(instance_id);
    let wanted: Vec<&PackFile> = index
        .files
        .iter()
        .filter(|file| file.wanted_on_client())
        .collect();
    let items = wanted
        .iter()
        .map(|file| file.item(&game))
        .collect::<Result<Vec<_>>>()?;
    let pending = download::missing(items).await?;
    let (dl_res, content) = tokio::join!(
        download::fetch_all(http, pending, report),
        identify(http, &wanted),
    );
    dl_res?;

    let extracted = archive.clone();
    spawn_blocking(move || extract_overrides(&extracted, &game)).await??;
    tokio::fs::remove_file(&archive).await?;

    Ok(InstalledPack {
        game_version,
        loader,
        content: content.unwrap_or_default(),
    })
}

fn read_index(path: &Path) -> Result<PackIndex> {
    let mut archive = ZipArchive::new(BufReader::with_capacity(ZIP_BUFFER, File::open(path)?))?;
    let entry = archive.by_name(INDEX_NAME)?;
    Ok(serde_json::from_reader(entry.take(MAX_INDEX_BYTES))?)
}

fn loader_key(kind: LoaderKind) -> &'static str {
    match kind {
        LoaderKind::Fabric => "fabric-loader",
        LoaderKind::Quilt => "quilt-loader",
        LoaderKind::Neoforge => "neoforge",
        LoaderKind::Forge => "forge",
    }
}

fn dependencies(entries: &HashMap<String, String>) -> Result<(String, Option<Loader>)> {
    let game_version = entries
        .get(GAME)
        .ok_or_else(|| Error::UnsafePack(INDEX_NAME.to_owned()))?;
    let mut loader = None;
    for (name, version) in entries {
        if !valid_version(version) {
            return Err(Error::UnsafePack(version.clone()));
        }
        if name == GAME {
            continue;
        }
        let kind = LoaderKind::ALL
            .into_iter()
            .find(|kind| loader_key(*kind) == name)
            .ok_or_else(|| Error::UnsupportedLoader(name.clone()))?;
        loader = Some(Loader {
            kind,
            version: version.clone(),
        });
    }
    Ok((game_version.clone(), loader))
}

fn extract_entry(
    archive: &mut ZipArchive<BufReader<File>>,
    position: usize,
    root: &str,
    game: &Path,
    created_dirs: &mut HashSet<PathBuf>,
    remaining: &mut u64,
) -> Result<()> {
    let mut entry = archive.by_index(position)?;
    let Some(enclosed) = entry.enclosed_name() else {
        return Ok(());
    };
    let Ok(relative) = enclosed.strip_prefix(root) else {
        return Ok(());
    };
    let destination: PathBuf = game.join(relative);
    if entry.is_dir() {
        if created_dirs.insert(destination.clone()) {
            fs::create_dir_all(destination)?;
        }
        return Ok(());
    }
    if let Some(parent) = destination.parent()
        && created_dirs.insert(parent.to_path_buf())
    {
        fs::create_dir_all(parent)?;
    }
    let mut out = BufWriter::with_capacity(ZIP_BUFFER, File::create(destination)?);
    let copied = io::copy(
        &mut (&mut entry).take(remaining.saturating_add(1)),
        &mut out,
    )?;
    out.flush()?;
    *remaining = remaining
        .checked_sub(copied)
        .ok_or_else(|| Error::UnsafePack(root.to_owned()))?;
    Ok(())
}

fn extract_overrides(archive_path: &Path, game: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(BufReader::with_capacity(
        ZIP_BUFFER,
        File::open(archive_path)?,
    ))?;
    let mut remaining = MAX_OVERRIDE_BYTES;
    let mut created_dirs = HashSet::new();
    let mut client_positions = Vec::new();
    for position in 0..archive.len() {
        let is_client = {
            let entry = archive.by_index(position)?;
            let Some(enclosed) = entry.enclosed_name() else {
                continue;
            };
            if enclosed.starts_with(CLIENT_OVERRIDES) {
                true
            } else if enclosed.starts_with(OVERRIDES) {
                false
            } else {
                continue;
            }
        };
        if is_client {
            client_positions.push(position);
        } else {
            extract_entry(
                &mut archive,
                position,
                OVERRIDES,
                game,
                &mut created_dirs,
                &mut remaining,
            )?;
        }
    }
    for position in client_positions {
        extract_entry(
            &mut archive,
            position,
            CLIENT_OVERRIDES,
            game,
            &mut created_dirs,
            &mut remaining,
        )?;
    }
    Ok(())
}

async fn identify(http: &Client, files: &[&PackFile]) -> Result<Vec<ContentRecord>> {
    let relevant: Vec<(&PackFile, ContentKind)> = files
        .iter()
        .filter_map(|file| Some((*file, ContentKind::from_path(&file.path)?)))
        .collect();
    let hashes = relevant
        .iter()
        .map(|(file, _)| file.hashes.sha1.clone())
        .collect();
    let matched = versions_by_hash(http, hashes).await?;
    let mut ids: Vec<String> = matched
        .values()
        .map(|found| found.project_id.clone())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let known = projects(http, &ids).await?;
    let by_id: HashMap<&str, &Project> = known
        .iter()
        .map(|project| (project.id.as_str(), project))
        .collect();

    Ok(relevant
        .into_iter()
        .filter_map(|(file, kind)| {
            let found = matched.get(&file.hashes.sha1)?;
            let project = by_id.get(found.project_id.as_str())?;
            Some(ContentRecord {
                file: file.path.clone(),
                kind,
                project_id: project.id.clone(),
                version_id: found.id.clone(),
                title: project.title.clone(),
                icon: project.icon_url.clone(),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exported_loader_reads_back() {
        for kind in LoaderKind::ALL {
            let loader = Loader {
                kind,
                version: "0.16.10".to_owned(),
            };
            let index = PackIndex::new("Pack".to_owned(), "1.21.1", Some(&loader), Vec::new());
            let (game, found) = dependencies(&index.dependencies).unwrap();
            assert_eq!(game, "1.21.1");
            assert_eq!(found, Some(loader));
        }
    }

    #[test]
    fn versions_cannot_escape_the_library_folder() {
        for (game, loader) in [("1.21.1", "../../../evil"), ("../../evil", "0.16.10")] {
            let entries = HashMap::from([
                (GAME.to_owned(), game.to_owned()),
                ("fabric-loader".to_owned(), loader.to_owned()),
            ]);
            assert!(dependencies(&entries).is_err(), "{game} {loader}");
        }
    }

    #[test]
    fn unknown_loader_is_refused() {
        let entries = HashMap::from([
            (GAME.to_owned(), "1.7.10".to_owned()),
            ("liteloader".to_owned(), "1".to_owned()),
        ]);
        assert!(dependencies(&entries).is_err());
    }
}
