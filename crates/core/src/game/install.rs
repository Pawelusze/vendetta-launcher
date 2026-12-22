use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::Serialize;
use tokio::task::spawn_blocking;

use super::download::{self, Item};
use super::java;
use super::loader::{self, Loader, LoaderSetup};
use super::meta::{
    Artifact, AssetIndex, Library, LibraryFile, ManifestEntry, VersionManifest, VersionMeta,
};
use super::rules::{self, Platform};
use crate::error::{Error, Result};
use crate::paths::Paths;

const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const ASSET_HOST: &str = "https://resources.download.minecraft.net";
const CACHE_TTL: Duration = Duration::from_secs(300);
const MAX_LWJGL_CACHE: usize = 32;
const MAX_ASSET_INDEX_CACHE: usize = 8;
const ZIP_BUFFER: usize = 64 * 1024;

type Timed<T> = LazyLock<RwLock<Option<(Instant, T)>>>;

static MANIFEST_CACHE: Timed<Arc<VersionManifest>> = LazyLock::new(RwLock::default);
static LWJGL_LISTING_CACHE: Timed<String> = LazyLock::new(RwLock::default);
static LWJGL_CACHE: LazyLock<RwLock<HashMap<String, (Instant, LwjglVersions)>>> =
    LazyLock::new(RwLock::default);
// Keyed by immutable SHA-1 digest so cached asset indexes never go stale.
static ASSET_INDEX_CACHE: LazyLock<RwLock<HashMap<String, Arc<AssetIndex>>>> =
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

pub async fn manifest(http: &Client, paths: &Paths) -> Result<Arc<VersionManifest>> {
    if let Some((at, cached)) = MANIFEST_CACHE.read().expect("manifest cache lock").as_ref()
        && at.elapsed() < CACHE_TTL
    {
        return Ok(Arc::clone(cached));
    }
    let bytes = download::metadata_fresh(
        http,
        VERSION_MANIFEST_URL,
        &paths.version_manifest(),
        CACHE_TTL,
    )
    .await?;
    let parsed: VersionManifest = spawn_blocking(move || serde_json::from_slice(&bytes)).await??;
    let shared = Arc::new(parsed);
    *MANIFEST_CACHE.write().expect("manifest cache lock") =
        Some((Instant::now(), Arc::clone(&shared)));
    Ok(shared)
}

pub async fn install(
    http: &Client,
    paths: &Paths,
    target: Target<'_>,
    mut report: impl FnMut(u64, u64),
) -> Result<Installation> {
    let version = target.game_version;
    let mut meta = version_meta(http, paths, version).await?;
    let (index, runtime, setup) = tokio::try_join!(
        asset_index(http, paths, &meta),
        java::resolve(http, paths, &meta),
        loader_setup(http, paths, version, target.loader),
    )?;
    let profile_id = setup
        .as_ref()
        .map_or_else(|| version.to_owned(), |setup| setup.profile_id.clone());
    let forge = setup.as_ref().and_then(|setup| setup.forge.as_ref());
    if let Some(setup) = &setup {
        meta.apply(serde_json::from_slice(&setup.profile)?);
    }
    if let Some(lwjgl) = target.lwjgl {
        meta.override_lwjgl(lwjgl);
    }

    let platform = Platform::current();
    let libraries = active_libraries(&meta, platform);
    let mut items = runtime.files;
    items.push(client_item(&meta, paths));
    items.extend(library_items(&libraries, paths, platform));
    items.extend(asset_items(&index, paths));
    items.extend(log_config_item(&meta, paths));
    items.extend(
        forge
            .into_iter()
            .flat_map(|forge| forge.library_items(paths)),
    );
    let pending = download::missing(items).await?;
    if !pending.is_empty() {
        download::fetch_all(http, pending, &mut report).await?;
    }

    let client_jar = paths.client_jar(&meta.id);
    let profile_jar = paths.client_jar(&profile_id);
    let classpath = build_classpath(&libraries, paths, profile_jar.clone());
    let links = runtime.links;
    let natives = native_archives(&libraries, paths, platform);
    let natives_dir = paths.natives(&meta.id);
    let assets =
        assets_dir(&index, paths, &meta.asset_index.id, target.game_dir).map(|dir| (index, dir));
    let (shared_paths, client) = (paths.clone(), client_jar.clone());
    spawn_blocking(move || -> Result<()> {
        java::create_links(&links)?;
        extract_natives(&natives, &natives_dir)?;
        link_client_jar(&client, &profile_jar)?;
        match &assets {
            Some((index, dir)) => materialize_assets(index, &shared_paths, dir),
            None => Ok(()),
        }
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

async fn asset_index(http: &Client, paths: &Paths, meta: &VersionMeta) -> Result<Arc<AssetIndex>> {
    let reference = &meta.asset_index;
    if let Some(cached) = ASSET_INDEX_CACHE
        .read()
        .expect("asset index cache lock")
        .get(&reference.sha1)
        .cloned()
    {
        return Ok(cached);
    }
    let bytes = download::metadata_verified(
        http,
        &reference.url,
        &reference.sha1,
        &paths.asset_index(&reference.id),
    )
    .await?;
    let parsed: AssetIndex = spawn_blocking(move || serde_json::from_slice(&bytes)).await??;
    let shared = Arc::new(parsed);
    let mut cache = ASSET_INDEX_CACHE.write().expect("asset index cache lock");
    if cache.len() >= MAX_ASSET_INDEX_CACHE && !cache.contains_key(&reference.sha1) {
        cache.clear();
    }
    cache.insert(reference.sha1.clone(), Arc::clone(&shared));
    Ok(shared)
}

async fn loader_setup(
    http: &Client,
    paths: &Paths,
    version: &str,
    chosen: Option<&Loader>,
) -> Result<Option<LoaderSetup>> {
    match chosen {
        Some(chosen) => Ok(Some(loader::prepare(http, paths, version, chosen).await?)),
        None => Ok(None),
    }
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
    let meta = version_meta(http, paths, version).await?;
    let pending = download::missing(vec![client_item(&meta, paths)]).await?;
    if !pending.is_empty() {
        download::fetch_all(http, pending, |_, _| {}).await?;
    }
    Ok(paths.client_jar(version))
}

const LWJGL_METADATA: &str = "https://repo1.maven.org/maven2/org/lwjgl/lwjgl/maven-metadata.xml";
const MODERN_LWJGL: (u32, u32) = (3, 3);

#[derive(Clone, Debug, Serialize)]
pub struct LwjglVersions {
    pub default: Option<String>,
    pub options: Vec<String>,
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

async fn lwjgl_listing(http: &Client) -> Result<String> {
    if let Some((at, cached)) = LWJGL_LISTING_CACHE
        .read()
        .expect("lwjgl listing cache lock")
        .as_ref()
        && at.elapsed() < CACHE_TTL
    {
        return Ok(cached.clone());
    }
    let listing = http
        .get(LWJGL_METADATA)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    *LWJGL_LISTING_CACHE
        .write()
        .expect("lwjgl listing cache lock") = Some((Instant::now(), listing.clone()));
    Ok(listing)
}

pub async fn lwjgl_versions(http: &Client, paths: &Paths, version: &str) -> Result<LwjglVersions> {
    if let Some((at, cached)) = LWJGL_CACHE.read().expect("lwjgl cache lock").get(version)
        && at.elapsed() < CACHE_TTL
    {
        return Ok(cached.clone());
    }
    let meta = version_meta(http, paths, version).await?;
    let default = meta.lwjgl().map(str::to_owned);
    let modern = default.as_deref().and_then(numeric).is_some_and(|parts| {
        (
            parts.first().copied().unwrap_or(0),
            parts.get(1).copied().unwrap_or(0),
        ) >= MODERN_LWJGL
    });
    let mut options = Vec::new();
    if let (true, Some(default)) = (modern, &default) {
        let listing = lwjgl_listing(http).await?;
        options = lwjgl_options(&listing, default);
    }
    let result = LwjglVersions { default, options };
    {
        let mut cache = LWJGL_CACHE.write().expect("lwjgl cache lock");
        cache.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
        if cache.len() >= MAX_LWJGL_CACHE
            && let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(k, _)| k.clone())
        {
            cache.remove(&oldest);
        }
        cache.insert(version.to_owned(), (Instant::now(), result.clone()));
    }
    Ok(result)
}

pub async fn version_exists(http: &Client, paths: &Paths, version: &str) -> Result<bool> {
    Ok(manifest(http, paths)
        .await?
        .versions
        .iter()
        .any(|entry| entry.id == version))
}

async fn version_meta(http: &Client, paths: &Paths, version: &str) -> Result<VersionMeta> {
    let entry = find_entry(http, paths, version).await?;
    let bytes =
        download::metadata_verified(http, &entry.url, &entry.sha1, &paths.version_json(version))
            .await?;
    Ok(serde_json::from_slice(&bytes)?)
}

async fn find_entry(http: &Client, paths: &Paths, version: &str) -> Result<ManifestEntry> {
    let lookup = |manifest: &VersionManifest| {
        manifest
            .versions
            .iter()
            .find(|entry| entry.id == version)
            .cloned()
    };
    let remembered = MANIFEST_CACHE
        .read()
        .expect("manifest cache lock")
        .as_ref()
        .and_then(|(_, manifest)| lookup(manifest));
    if let Some(entry) = remembered {
        return Ok(entry);
    }
    if let Ok(bytes) = tokio::fs::read(paths.version_manifest()).await
        && let Ok(Ok(parsed)) =
            spawn_blocking(move || serde_json::from_slice::<VersionManifest>(&bytes)).await
    {
        let shared = Arc::new(parsed);
        let found = lookup(&shared);
        *MANIFEST_CACHE.write().expect("manifest cache lock") = Some((Instant::now(), shared));
        if let Some(entry) = found {
            return Ok(entry);
        }
    }
    let loaded = manifest(http, paths).await?;
    lookup(&loaded).ok_or_else(|| Error::UnknownVersion(version.to_owned()))
}

fn active_libraries(meta: &VersionMeta, platform: Platform) -> Vec<&Library> {
    meta.libraries
        .iter()
        .filter(|library| rules::allowed(&library.rules, platform))
        .collect()
}

fn client_item(meta: &VersionMeta, paths: &Paths) -> Item {
    let client = &meta.downloads.client;
    Item::new(
        client.url.clone(),
        paths.client_jar(&meta.id),
        client.sha1.clone(),
        client.size,
    )
}

fn native_artifact(library: &Library, platform: Platform) -> Option<&Artifact> {
    let classifier = rules::native_classifier(library, platform)?;
    library
        .downloads
        .as_ref()?
        .classifiers
        .as_ref()?
        .get(&classifier)
}

fn library_items(libraries: &[&Library], paths: &Paths, platform: Platform) -> Vec<Item> {
    let artifacts = libraries.iter().filter_map(|library| library.artifact());
    let natives = libraries.iter().filter_map(|library| {
        let artifact = native_artifact(library, platform)?;
        Some(LibraryFile {
            path: artifact.path.clone()?,
            url: artifact.url.clone(),
            sha1: artifact.sha1.clone(),
            size: artifact.size,
        })
    });
    artifacts
        .chain(natives)
        .filter(|file| !file.url.is_empty())
        .map(|file| file.into_item(paths))
        .collect()
}

fn asset_items(index: &AssetIndex, paths: &Paths) -> Vec<Item> {
    index
        .objects
        .values()
        .filter_map(|object| {
            let prefix = object.hash.get(..2)?;
            Some(Item::new(
                format!("{ASSET_HOST}/{prefix}/{}", object.hash),
                paths.asset_object(&object.hash),
                Some(object.hash.clone()),
                Some(object.size),
            ))
        })
        .collect()
}

fn log_config_item(meta: &VersionMeta, paths: &Paths) -> Option<Item> {
    let file = &meta.logging.as_ref()?.client.as_ref()?.file;
    Some(Item::new(
        file.url.clone(),
        paths.log_config(&file.id),
        Some(file.sha1.clone()),
        Some(file.size),
    ))
}

fn build_classpath(libraries: &[&Library], paths: &Paths, client_jar: PathBuf) -> Vec<PathBuf> {
    let mut seen = HashSet::with_capacity(libraries.len() + 1);
    let mut classpath: Vec<PathBuf> = Vec::with_capacity(libraries.len() + 1);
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
            let artifact = native_artifact(library, platform)?;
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
        let mut archive = zip::ZipArchive::new(BufReader::with_capacity(
            ZIP_BUFFER,
            File::open(&native.path)?,
        ))?;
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
            let mut out = BufWriter::with_capacity(ZIP_BUFFER, File::create(destination)?);
            io::copy(&mut entry, &mut out)?;
            out.flush()?;
        }
    }
    fs::rename(staging, target)?;
    Ok(())
}

fn assets_dir(index: &AssetIndex, paths: &Paths, id: &str, game_dir: &Path) -> Option<PathBuf> {
    if index.map_to_resources {
        Some(game_dir.join("resources"))
    } else if index.r#virtual {
        Some(paths.virtual_assets(id))
    } else {
        None
    }
}

fn materialize_assets(index: &AssetIndex, paths: &Paths, target: &Path) -> Result<()> {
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
        let source = paths.asset_object(&object.hash);
        if fs::hard_link(&source, &destination).is_err() {
            fs::copy(source, destination)?;
        }
    }
    Ok(())
}
