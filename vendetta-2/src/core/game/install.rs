use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::Serialize;
use tokio::task::spawn_blocking;

use super::download::{self, Item};
use super::java;
use super::loader::{self, Loader};
use super::meta::{AssetIndex, Library, LibraryFile, ManifestEntry, VersionManifest, VersionMeta};
use super::rules::{self, Platform};
use crate::core::error::{Error, Result};
use crate::core::paths::Paths;

const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const ASSET_HOST: &str = "https://resources.download.minecraft.net";
const LWJGL_METADATA: &str = "https://repo1.maven.org/maven2/org/lwjgl/lwjgl/maven-metadata.xml";
const MODERN_LWJGL: (u32, u32) = (3, 3);
const CACHE_TTL: Duration = Duration::from_secs(300);

static MANIFEST_CACHE: LazyLock<RwLock<Option<(Instant, VersionManifest)>>> =
    LazyLock::new(RwLock::default);
static LWJGL_CACHE: LazyLock<RwLock<HashMap<String, (Instant, LwjglVersions)>>> =
    LazyLock::new(RwLock::default);

pub struct Target<'a> {
    pub game_version: &'a str,
    pub loader: Option<&'a Loader>,
    pub lwjgl: Option<&'a str>,
    pub game_dir: &'a Path,
}

pub struct Installation {
    pub meta: VersionMeta,
    pub profile_id: String,
    pub java: PathBuf,
    pub classpath: Vec<PathBuf>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LwjglVersions {
    pub default: Option<String>,
    pub options: Vec<String>,
}

pub async fn manifest(http: &Client, paths: &Paths) -> Result<VersionManifest> {
    if let Some((at, cached)) = MANIFEST_CACHE
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .as_ref()
        && at.elapsed() < CACHE_TTL
    {
        return Ok(cached.clone());
    }
    let bytes =
        download::metadata_latest(http, VERSION_MANIFEST_URL, &paths.version_manifest()).await?;
    let parsed: VersionManifest = serde_json::from_slice(&bytes)?;
    *MANIFEST_CACHE
        .write()
        .unwrap_or_else(|poison| poison.into_inner()) = Some((Instant::now(), parsed.clone()));
    Ok(parsed)
}

pub async fn install(
    http: &Client,
    paths: &Paths,
    target: Target<'_>,
    mut report: impl FnMut(u64, u64),
) -> Result<Installation> {
    let version = target.game_version;
    let entry = find_entry(http, paths, version).await?;
    let mut meta: VersionMeta = serde_json::from_slice(
        &download::metadata_verified(http, &entry.url, &entry.sha1, &paths.version_json(version))
            .await?,
    )?;

    let asset_fut = async {
        let bytes = download::metadata_verified(
            http,
            &meta.asset_index.url,
            &meta.asset_index.sha1,
            &paths.asset_index(&meta.asset_index.id),
        )
        .await?;
        Ok::<AssetIndex, Error>(serde_json::from_slice(&bytes)?)
    };
    let java_fut = java::resolve(http, paths, &meta);
    let loader_fut = async {
        match target.loader {
            Some(chosen) => Ok(Some(loader::prepare(http, paths, version, chosen).await?)),
            None => Ok(None),
        }
    };

    let (index, runtime, setup) = tokio::try_join!(asset_fut, java_fut, loader_fut)?;

    let platform = Platform::current();
    let client = client_item(&meta, paths);
    let forge = setup.as_ref().and_then(|setup| setup.forge.as_ref());
    let extra_items = forge
        .map(|forge| forge.library_items(paths))
        .unwrap_or_default();
    let log_config = log_config_item(&meta, paths);
    let profile_id = setup
        .as_ref()
        .map_or_else(|| version.to_owned(), |setup| setup.profile_id.clone());
    if let Some(setup) = &setup {
        meta.apply(serde_json::from_slice(&setup.profile)?);
    }
    if let Some(lwjgl) = target.lwjgl {
        meta.override_lwjgl(lwjgl);
    }

    let libraries = active_libraries(&meta, platform);
    let mut items = runtime.files;
    items.push(client);
    items.extend(library_items(&libraries, paths, platform));
    items.extend(asset_items(&index, paths));
    items.extend(log_config);
    items.extend(extra_items);

    let pending = download::missing(items).await?;
    if !pending.is_empty() {
        download::fetch_all(http, pending, &mut report).await?;
    }

    let client_jar = paths.client_jar(&meta.id);
    let profile_jar = paths.client_jar(&profile_id);
    let classpath = build_classpath(&libraries, paths, profile_jar.clone());
    let natives = native_archives(&libraries, paths, platform);
    let links = runtime.links;
    let task_paths = paths.clone();
    let id = meta.id.clone();
    let asset_id = meta.asset_index.id.clone();
    let game_dir = target.game_dir.to_owned();
    let jars = (client_jar.clone(), profile_jar);
    spawn_blocking(move || -> Result<()> {
        java::create_links(&links)?;
        extract_natives(&natives, &task_paths.natives(&id))?;
        link_client_jar(&jars.0, &jars.1)?;
        materialize_assets(&index, &asset_id, &task_paths, &game_dir)
    })
    .await??;

    if let Some(forge) = forge {
        report(0, 0);
        forge
            .run_processors(paths, &runtime.executable, &client_jar, version)
            .await?;
    }

    Ok(Installation {
        meta,
        profile_id,
        java: runtime.executable,
        classpath,
    })
}

fn link_client_jar(source: &Path, target: &Path) -> Result<()> {
    if source == target || target.exists() {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::hard_link(source, target).is_err() {
        fs::copy(source, target)?;
    }
    Ok(())
}

pub async fn ensure_client(http: &Client, paths: &Paths, version: &str) -> Result<PathBuf> {
    let entry = find_entry(http, paths, version).await?;
    let meta: VersionMeta = serde_json::from_slice(
        &download::metadata_verified(http, &entry.url, &entry.sha1, &paths.version_json(version))
            .await?,
    )?;
    let pending = download::missing(vec![client_item(&meta, paths)]).await?;
    if !pending.is_empty() {
        download::fetch_all(http, pending, |_, _| {}).await?;
    }
    Ok(paths.client_jar(version))
}

fn numeric(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

fn lwjgl_options(listing: &str, default: &str) -> Vec<String> {
    let Some(floor) = numeric(default) else {
        return Vec::new();
    };
    let mut found: Vec<Vec<u32>> = listing
        .split("<version>")
        .skip(1)
        .filter_map(|part| numeric(part.split('<').next()?))
        .filter(|version| version.len() == 3 && *version >= floor)
        .collect();
    found.sort_unstable();
    found.dedup();
    found
        .into_iter()
        .rev()
        .map(|version| {
            version
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(".")
        })
        .collect()
}

pub async fn lwjgl_versions(http: &Client, paths: &Paths, version: &str) -> Result<LwjglVersions> {
    if let Some((at, cached)) = LWJGL_CACHE
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(version)
        && at.elapsed() < CACHE_TTL
    {
        return Ok(cached.clone());
    }
    let entry = find_entry(http, paths, version).await?;
    let meta: VersionMeta = serde_json::from_slice(
        &download::metadata_verified(http, &entry.url, &entry.sha1, &paths.version_json(version))
            .await?,
    )?;
    let default = meta.lwjgl().map(str::to_owned);
    let modern = default.as_deref().and_then(numeric).is_some_and(|parts| {
        (
            parts.first().copied().unwrap_or(0),
            parts.get(1).copied().unwrap_or(0),
        ) >= MODERN_LWJGL
    });
    let mut options = Vec::new();
    if let (true, Some(default)) = (modern, &default) {
        let listing = http
            .get(LWJGL_METADATA)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        options = lwjgl_options(&listing, default);
    }
    let result = LwjglVersions { default, options };
    LWJGL_CACHE
        .write()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(version.to_owned(), (Instant::now(), result.clone()));
    Ok(result)
}

pub async fn version_exists(http: &Client, paths: &Paths, version: &str) -> Result<bool> {
    Ok(manifest(http, paths)
        .await?
        .versions
        .iter()
        .any(|entry| entry.id == version))
}

async fn find_entry(http: &Client, paths: &Paths, version: &str) -> Result<ManifestEntry> {
    if let Some((at, cached)) = MANIFEST_CACHE
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .as_ref()
        && at.elapsed() < CACHE_TTL
        && let Some(entry) = cached.versions.iter().find(|entry| entry.id == version)
    {
        return Ok(entry.clone());
    }
    let cached = tokio::fs::read(paths.version_manifest())
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice::<VersionManifest>(&bytes).ok())
        .and_then(|manifest| {
            manifest
                .versions
                .into_iter()
                .find(|entry| entry.id == version)
        });
    if let Some(entry) = cached {
        return Ok(entry);
    }
    manifest(http, paths)
        .await?
        .versions
        .into_iter()
        .find(|entry| entry.id == version)
        .ok_or_else(|| Error::UnknownVersion(version.to_owned()))
}

fn active_libraries(meta: &VersionMeta, platform: Platform) -> Vec<&Library> {
    meta.libraries
        .iter()
        .filter(|library| rules::allowed(&library.rules, platform))
        .collect()
}

fn client_item(meta: &VersionMeta, paths: &Paths) -> Item {
    let client = &meta.downloads.client;
    Item {
        url: client.url.clone(),
        path: paths.client_jar(&meta.id),
        sha1: client.sha1.clone(),
        size: client.size,
        sha512: None,
        executable: false,
    }
}

fn library_items(libraries: &[&Library], paths: &Paths, platform: Platform) -> Vec<Item> {
    let artifacts = libraries.iter().filter_map(|library| library.artifact());
    let classifiers = libraries.iter().filter_map(|library| {
        let classifier = rules::native_classifier(library, platform)?;
        let artifact = library
            .downloads
            .as_ref()?
            .classifiers
            .as_ref()?
            .get(&classifier)?;
        Some(LibraryFile {
            path: artifact.path.clone()?,
            url: artifact.url.clone(),
            sha1: artifact.sha1.clone(),
            size: artifact.size,
        })
    });
    artifacts
        .chain(classifiers)
        .filter(|file| !file.url.is_empty())
        .map(|file| Item {
            path: paths.library(&file.path),
            url: file.url,
            sha1: file.sha1,
            size: file.size,
            sha512: None,
            executable: false,
        })
        .collect()
}

fn asset_items(index: &AssetIndex, paths: &Paths) -> Vec<Item> {
    index
        .objects
        .values()
        .map(|object| Item {
            url: format!("{ASSET_HOST}/{}/{}", &object.hash[..2], object.hash),
            path: paths.asset_object(&object.hash),
            sha1: Some(object.hash.clone()),
            size: Some(object.size),
            sha512: None,
            executable: false,
        })
        .collect()
}

fn log_config_item(meta: &VersionMeta, paths: &Paths) -> Option<Item> {
    let file = &meta.logging.as_ref()?.client.as_ref()?.file;
    Some(Item {
        url: file.url.clone(),
        path: paths.log_config(&file.id),
        sha1: Some(file.sha1.clone()),
        size: Some(file.size),
        sha512: None,
        executable: false,
    })
}

fn build_classpath(libraries: &[&Library], paths: &Paths, client_jar: PathBuf) -> Vec<PathBuf> {
    let mut seen = HashSet::with_capacity(libraries.len() + 1);
    let mut classpath = Vec::with_capacity(libraries.len() + 1);
    for path in libraries
        .iter()
        .filter_map(|library| library.artifact())
        .map(|file| paths.library(&file.path))
    {
        if seen.insert(path.clone()) {
            classpath.push(path);
        }
    }
    classpath.push(client_jar);
    classpath
}

struct NativeArchive {
    path: PathBuf,
    exclude: Vec<String>,
}

fn native_archives(
    libraries: &[&Library],
    paths: &Paths,
    platform: Platform,
) -> Vec<NativeArchive> {
    libraries
        .iter()
        .filter_map(|library| {
            let classifier = rules::native_classifier(library, platform)?;
            let artifact = library
                .downloads
                .as_ref()?
                .classifiers
                .as_ref()?
                .get(&classifier)?;
            Some(NativeArchive {
                path: paths.library(artifact.path.as_deref()?),
                exclude: library
                    .extract
                    .as_ref()
                    .map(|extract| extract.exclude.clone())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

fn extract_natives(archives: &[NativeArchive], target: &Path) -> Result<()> {
    if target.is_dir() {
        return Ok(());
    }
    let staging = target.with_extension("part");
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    let mut created_dirs = HashSet::new();
    for native in archives {
        let mut archive = zip::ZipArchive::new(BufReader::new(File::open(&native.path)?))?;
        for position in 0..archive.len() {
            let mut entry = archive.by_index(position)?;
            let name = entry.name()?.into_owned();
            let excluded = native
                .exclude
                .iter()
                .any(|prefix| name.starts_with(prefix.as_str()));
            let Some(relative) = entry.enclosed_name() else {
                continue;
            };
            if excluded || entry.is_dir() {
                continue;
            }
            let destination = staging.join(relative);
            if let Some(parent) = destination.parent()
                && created_dirs.insert(parent.to_path_buf())
            {
                fs::create_dir_all(parent)?;
            }
            let mut out = BufWriter::new(File::create(destination)?);
            io::copy(&mut entry, &mut out)?;
            out.flush()?;
        }
    }
    fs::rename(staging, target)?;
    Ok(())
}

fn materialize_assets(index: &AssetIndex, id: &str, paths: &Paths, game_dir: &Path) -> Result<()> {
    let target = if index.map_to_resources {
        game_dir.join("resources")
    } else if index.r#virtual {
        paths.virtual_assets(id)
    } else {
        return Ok(());
    };
    let mut created_dirs = HashSet::new();
    for (name, object) in &index.objects {
        let destination = target.join(name);
        if destination.exists() {
            continue;
        }
        if let Some(parent) = destination.parent()
            && created_dirs.insert(parent.to_path_buf())
        {
            fs::create_dir_all(parent)?;
        }
        fs::copy(paths.asset_object(&object.hash), destination)?;
    }
    Ok(())
}
