use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use reqwest::Client;
use serde::Deserialize;
use tokio::task::spawn_blocking;
use zip::ZipArchive;

use super::{Project, ProjectVersion, is_allowed, projects, safe_relative, versions_by_hash};
use crate::core::error::{Error, Result};
use crate::core::game::download::{self, Item};
use crate::core::game::loader::{Loader, LoaderKind, valid_version};
use crate::core::instances::{ContentKind, ContentRecord};
use crate::core::paths::Paths;

const INDEX_NAME: &str = "modrinth.index.json";
const MAX_INDEX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_OVERRIDE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const OVERRIDES: &str = "overrides/";
const CLIENT_OVERRIDES: &str = "client-overrides/";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackIndex {
    files: Vec<PackFile>,
    dependencies: HashMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    hashes: PackHashes,
    env: Option<PackEnv>,
    downloads: Vec<String>,
    file_size: u64,
}

#[derive(Deserialize)]
struct PackHashes {
    sha1: String,
    sha512: Option<String>,
}

#[derive(Deserialize)]
struct PackEnv {
    client: String,
}

pub struct InstalledPack {
    pub game_version: String,
    pub loader: Option<Loader>,
    pub content: Vec<ContentRecord>,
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
    let package = Item {
        url: file.url.clone(),
        path: archive.clone(),
        sha1: Some(file.hashes.sha1.clone()),
        sha512: file.hashes.sha512.clone(),
        size: Some(file.size),
        executable: false,
    };
    download::fetch_all(http, vec![package], |_, _| {}).await?;
    install_archive(http, paths, instance_id, archive, report).await
}

pub struct PackSummary {
    pub name: String,
    pub game_version: String,
    pub loader: Option<Loader>,
}

pub fn summary(path: &Path) -> Result<PackSummary> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let entry = archive.by_name(INDEX_NAME)?;
    let index: NamedIndex = serde_json::from_reader(entry.take(MAX_INDEX_BYTES))?;
    let (game_version, loader) = dependencies(&index.dependencies)?;
    Ok(PackSummary {
        name: index.name,
        game_version,
        loader,
    })
}

#[derive(Deserialize)]
struct NamedIndex {
    #[serde(default)]
    name: String,
    dependencies: HashMap<String, String>,
}

pub async fn install_archive(
    http: &Client,
    paths: &Paths,
    instance_id: &str,
    archive: PathBuf,
    mut report: impl FnMut(u64, u64),
) -> Result<InstalledPack> {
    let reader = archive.clone();
    let index: PackIndex = spawn_blocking(move || read_index(&reader)).await??;
    let (game_version, loader) = dependencies(&index.dependencies)?;

    let game = paths.game(instance_id);
    let items = plan_downloads(&index.files, &game)?;
    let tracked: Vec<(String, String)> = index
        .files
        .iter()
        .filter(|file| wanted_on_client(file))
        .map(|file| (file.path.clone(), file.hashes.sha1.clone()))
        .collect();

    download::fetch_all(http, download::missing(items).await?, &mut report).await?;

    let extract_game = game.clone();
    let extract_archive = archive.clone();
    spawn_blocking(move || extract_overrides(&extract_archive, &extract_game)).await??;
    tokio::fs::remove_file(&archive).await?;

    Ok(InstalledPack {
        game_version,
        loader,
        content: identify(http, tracked).await.unwrap_or_default(),
    })
}

fn read_index(path: &Path) -> Result<PackIndex> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let entry = archive.by_name(INDEX_NAME)?;
    Ok(serde_json::from_reader(entry.take(MAX_INDEX_BYTES))?)
}

fn dependencies(entries: &HashMap<String, String>) -> Result<(String, Option<Loader>)> {
    let game_version = entries
        .get("minecraft")
        .cloned()
        .ok_or_else(|| Error::UnsafePack(INDEX_NAME.to_owned()))?;
    let mut loader = None;
    for (name, version) in entries {
        let kind = match name.as_str() {
            "minecraft" => continue,
            "fabric-loader" => LoaderKind::Fabric,
            "quilt-loader" => LoaderKind::Quilt,
            "neoforge" => LoaderKind::Neoforge,
            "forge" => LoaderKind::Forge,
            other => return Err(Error::UnsupportedLoader(other.to_owned())),
        };
        if !valid_version(version) {
            return Err(Error::UnsafePack(version.clone()));
        }
        loader = Some(Loader {
            kind,
            version: version.clone(),
        });
    }
    Ok((game_version, loader))
}

fn wanted_on_client(file: &PackFile) -> bool {
    file.env
        .as_ref()
        .is_none_or(|env| env.client != "unsupported")
}

fn plan_downloads(files: &[PackFile], game: &Path) -> Result<Vec<Item>> {
    files
        .iter()
        .filter(|file| wanted_on_client(file))
        .map(|file| {
            let url = file
                .downloads
                .iter()
                .find(|url| is_allowed(url))
                .ok_or_else(|| Error::UnsafePack(file.path.clone()))?;
            Ok(Item {
                url: url.clone(),
                path: game.join(safe_relative(&file.path)?),
                sha1: Some(file.hashes.sha1.clone()),
                sha512: file.hashes.sha512.clone(),
                size: Some(file.file_size),
                executable: false,
            })
        })
        .collect()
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
    let mut out = BufWriter::new(File::create(destination)?);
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
    let mut archive = ZipArchive::new(BufReader::new(File::open(archive_path)?))?;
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

async fn identify(http: &Client, tracked: Vec<(String, String)>) -> Result<Vec<ContentRecord>> {
    let relevant: Vec<(String, String, ContentKind)> = tracked
        .into_iter()
        .filter_map(|(path, hash)| Some((ContentKind::from_path(&path)?, path, hash)))
        .map(|(kind, path, hash)| (path, hash, kind))
        .collect();
    let hashes = relevant.iter().map(|(_, hash, _)| hash.clone()).collect();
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
        .filter_map(|(file, hash, kind)| {
            let found = matched.get(&hash)?;
            let project = by_id.get(found.project_id.as_str()).copied()?;
            Some(ContentRecord {
                file,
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
    fn only_published_download_hosts_pass() {
        assert!(is_allowed("https://cdn.modrinth.com/data/a/b.jar"));
        assert!(!is_allowed("http://cdn.modrinth.com/data/a/b.jar"));
        assert!(!is_allowed("https://evil.example/b.jar"));
        assert!(!is_allowed("https://cdn.modrinth.com.evil.example/b.jar"));
    }

    #[test]
    fn reads_loader_from_pack_dependencies() {
        let entries = HashMap::from([
            ("minecraft".to_owned(), "1.21.1".to_owned()),
            ("fabric-loader".to_owned(), "0.16.10".to_owned()),
        ]);
        let (game, loader) = dependencies(&entries).unwrap();
        assert_eq!(game, "1.21.1");
        let loader = loader.unwrap();
        assert_eq!(loader.kind, LoaderKind::Fabric);
        assert_eq!(loader.version, "0.16.10");
    }

    #[test]
    fn loader_version_cannot_escape_the_library_folder() {
        let entries = HashMap::from([
            ("minecraft".to_owned(), "1.21.1".to_owned()),
            ("fabric-loader".to_owned(), "../../../evil".to_owned()),
        ]);
        assert!(dependencies(&entries).is_err());
    }

    #[test]
    fn unknown_loader_is_refused() {
        let entries = HashMap::from([
            ("minecraft".to_owned(), "1.7.10".to_owned()),
            ("liteloader".to_owned(), "1".to_owned()),
        ]);
        assert!(dependencies(&entries).is_err());
    }
}
