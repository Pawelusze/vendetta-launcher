pub mod content;
mod gate;
pub mod pack;
mod search;

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};

use futures_util::future::try_join_all;
use reqwest::{Client, RequestBuilder};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{Error, Result};
use crate::game::download::Item;
use crate::game::loader::LoaderKind;

pub use search::{
    CategoryTag, ProjectKind, SearchHit, SearchPage, SearchQuery, SearchSort, Side,
    cached_categories, cached_search, categories, search,
};

const API: &str = "https://api.modrinth.com/v2";
const ID_BATCH_SIZE: usize = 100;
const HASH_BATCH_SIZE: usize = 200;
const CACHE_TTL: Duration = Duration::from_secs(300);
const MAX_PROJECT_CACHE: usize = 128;
const MAX_DETAILS_CACHE: usize = 32;
const MAX_PACK_CACHE: usize = 32;
const ALLOWED_HOSTS: [&str; 4] = [
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
];

pub(super) struct TtlCache<V> {
    entries: RwLock<HashMap<String, (Instant, V)>>,
    capacity: usize,
}

impl<V: Clone> TtlCache<V> {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            entries: RwLock::default(),
            capacity,
        }
    }

    pub(super) fn get(&self, key: &str) -> Option<V> {
        let guard = self.entries.read().expect("modrinth cache lock");
        let (at, value) = guard.get(key)?;
        (at.elapsed() < CACHE_TTL).then(|| value.clone())
    }

    pub(super) fn insert(&self, key: String, value: V) {
        let mut guard = self.entries.write().expect("modrinth cache lock");
        guard.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
        if guard.len() >= self.capacity
            && let Some(oldest) = guard
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest);
        }
        guard.insert(key, (Instant::now(), value));
    }

    fn insert_many(&self, items: impl IntoIterator<Item = (String, V)>) {
        let mut guard = self.entries.write().expect("modrinth cache lock");
        let now = Instant::now();
        guard.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
        for (key, value) in items {
            if guard.len() >= self.capacity
                && !guard.contains_key(&key)
                && let Some(oldest) = guard
                    .iter()
                    .min_by_key(|(_, (at, _))| *at)
                    .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest);
            }
            guard.insert(key, (now, value));
        }
    }
}

static PROJECT_CACHE: LazyLock<TtlCache<Project>> =
    LazyLock::new(|| TtlCache::new(MAX_PROJECT_CACHE));
static DETAILS_CACHE: LazyLock<TtlCache<ProjectDetails>> =
    LazyLock::new(|| TtlCache::new(MAX_DETAILS_CACHE));
static PACK_CONTENTS_CACHE: LazyLock<TtlCache<Vec<PackEntry>>> =
    LazyLock::new(|| TtlCache::new(MAX_PACK_CACHE));

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GalleryImage {
    #[serde(alias = "raw_url", default)]
    pub raw_url: Option<String>,
    pub url: String,
    pub featured: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    #[serde(alias = "raw_icon_url", default)]
    pub raw_icon_url: Option<String>,
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    #[serde(alias = "project_type")]
    pub project_type: String,
    #[serde(alias = "icon_url")]
    pub icon_url: Option<String>,
    pub downloads: u64,
    #[serde(default)]
    pub gallery: Vec<GalleryImage>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectVersion {
    pub id: String,
    #[serde(alias = "project_id")]
    pub project_id: String,
    pub name: String,
    #[serde(alias = "version_number")]
    pub version_number: String,
    #[serde(alias = "version_type")]
    pub version_type: String,
    #[serde(alias = "game_versions")]
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    #[serde(skip_serializing)]
    pub files: Vec<VersionFile>,
    #[serde(skip_serializing)]
    pub dependencies: Vec<Dependency>,
}

impl ProjectVersion {
    pub fn primary_file(&self) -> Option<&VersionFile> {
        self.files
            .iter()
            .find(|file| file.primary)
            .or(self.files.first())
    }

    pub fn dependencies_of(
        &self,
        kind: DependencyKind,
    ) -> impl Iterator<Item = &Dependency> + use<'_> {
        self.dependencies
            .iter()
            .filter(move |dependency| dependency.dependency_type == kind)
    }
}

#[derive(Clone, Deserialize)]
pub struct VersionFile {
    pub hashes: FileHashes,
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
}

impl VersionFile {
    pub fn item(&self, path: PathBuf) -> Item {
        Item {
            sha512: self.hashes.sha512.clone(),
            ..Item::new(
                self.url.clone(),
                path,
                Some(self.hashes.sha1.clone()),
                Some(self.size),
            )
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct FileHashes {
    pub sha1: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha512: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct Dependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub dependency_type: DependencyKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DependencyKind {
    Required,
    Optional,
    Incompatible,
    Embedded,
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEntry {
    pub id: String,
    pub title: String,
    pub icon_url: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct ProjectDetails {
    pub project: Project,
    pub versions: Vec<ProjectVersion>,
}

async fn fetch<T: DeserializeOwned>(request: RequestBuilder) -> Result<T> {
    Ok(gate::send(request).await?.json().await?)
}

pub fn compatible_tags(loader: LoaderKind) -> &'static [&'static str] {
    match loader {
        LoaderKind::Quilt => &["quilt", "fabric"],
        LoaderKind::Fabric => &["fabric"],
        LoaderKind::Neoforge => &["neoforge"],
        LoaderKind::Forge => &["forge"],
    }
}

pub fn checked_id(id: &str) -> Result<&str> {
    let valid = !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'));
    if valid {
        Ok(id)
    } else {
        Err(Error::UnsafePack(id.to_owned()))
    }
}

pub fn is_allowed(candidate: &str) -> bool {
    Url::parse(candidate).is_ok_and(|url| {
        url.scheme() == "https"
            && url
                .host_str()
                .is_some_and(|host| ALLOWED_HOSTS.contains(&host))
    })
}

pub async fn pack_contents(http: &Client, version_id: &str) -> Result<Vec<PackEntry>> {
    let version_id = checked_id(version_id)?;
    if let Some(cached) = PACK_CONTENTS_CACHE.get(version_id) {
        return Ok(cached);
    }
    let mut ids: Vec<String> = version(http, version_id)
        .await?
        .dependencies_of(DependencyKind::Embedded)
        .filter_map(|dependency| dependency.project_id.clone())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let mut entries: Vec<PackEntry> = projects(http, &ids)
        .await?
        .into_iter()
        .map(|project| PackEntry {
            id: project.id,
            title: project.title,
            icon_url: project.icon_url,
        })
        .collect();
    entries.sort_by_key(|entry| entry.title.to_lowercase());
    PACK_CONTENTS_CACHE.insert(version_id.to_owned(), entries.clone());
    Ok(entries)
}

pub async fn project(http: &Client, id: &str) -> Result<Project> {
    let id = checked_id(id)?;
    if let Some(cached) = PROJECT_CACHE.get(id) {
        return Ok(cached);
    }
    let loaded: Project = fetch(http.get(format!("{API}/project/{id}"))).await?;
    PROJECT_CACHE.insert(loaded.id.clone(), loaded.clone());
    Ok(loaded)
}

pub async fn projects(http: &Client, ids: &[String]) -> Result<Vec<Project>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = Vec::with_capacity(ids.len());
    let mut missing = Vec::new();
    for id in ids {
        let valid = checked_id(id)?;
        if let Some(cached) = PROJECT_CACHE.get(valid) {
            found.push(cached);
        } else {
            missing.push(valid.to_owned());
        }
    }
    missing.sort_unstable();
    missing.dedup();
    if !missing.is_empty() {
        let batches = try_join_all(missing.chunks(ID_BATCH_SIZE).map(|chunk| async move {
            let encoded = serde_json::to_string(chunk)?;
            fetch::<Vec<Project>>(
                http.get(format!("{API}/projects"))
                    .query(&[("ids", encoded)]),
            )
            .await
        }))
        .await?;
        let fetched: Vec<Project> = batches.into_iter().flatten().collect();
        PROJECT_CACHE.insert_many(fetched.iter().map(|p| (p.id.clone(), p.clone())));
        found.extend(fetched);
    }
    Ok(found)
}

pub async fn versions_by_ids(http: &Client, ids: &[String]) -> Result<Vec<ProjectVersion>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut ids = ids
        .iter()
        .map(|id| checked_id(id).map(str::to_owned))
        .collect::<Result<Vec<_>>>()?;
    ids.sort_unstable();
    ids.dedup();
    let batches = try_join_all(ids.chunks(ID_BATCH_SIZE).map(|chunk| async move {
        let encoded = serde_json::to_string(chunk)?;
        fetch::<Vec<ProjectVersion>>(
            http.get(format!("{API}/versions"))
                .query(&[("ids", encoded)]),
        )
        .await
    }))
    .await?;
    Ok(batches.into_iter().flatten().collect())
}

pub async fn version(http: &Client, id: &str) -> Result<ProjectVersion> {
    let id = checked_id(id)?;
    fetch(http.get(format!("{API}/version/{id}"))).await
}

pub async fn versions(
    http: &Client,
    project_id: &str,
    loaders: &[&str],
    game_versions: &[&str],
) -> Result<Vec<ProjectVersion>> {
    let project_id = checked_id(project_id)?;
    let mut request = http.get(format!("{API}/project/{project_id}/version"));
    if !loaders.is_empty() {
        request = request.query(&[("loaders", serde_json::to_string(loaders)?)]);
    }
    if !game_versions.is_empty() {
        request = request.query(&[("game_versions", serde_json::to_string(game_versions)?)]);
    }
    fetch(request).await
}

pub fn cached_details(id: &str) -> Option<ProjectDetails> {
    let id = checked_id(id).ok()?;
    DETAILS_CACHE.get(id)
}

pub async fn details(http: &Client, id: &str) -> Result<ProjectDetails> {
    let id = checked_id(id)?;
    if let Some(cached) = DETAILS_CACHE.get(id) {
        return Ok(cached);
    }
    let (project, versions) = tokio::try_join!(project(http, id), versions(http, id, &[], &[]))?;
    let loaded = ProjectDetails { project, versions };
    DETAILS_CACHE.insert(id.to_owned(), loaded.clone());
    Ok(loaded)
}

pub async fn compatible_by_hash(
    http: &Client,
    hashes: Vec<String>,
    loaders: &[&str],
    game_version: &str,
) -> Result<HashMap<String, ProjectVersion>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let batches = try_join_all(hashes.chunks(HASH_BATCH_SIZE).map(|chunk| async move {
        fetch::<HashMap<String, ProjectVersion>>(
            http.post(format!("{API}/version_files/update"))
                .json(&serde_json::json!({
                    "hashes": chunk,
                    "algorithm": "sha1",
                    "loaders": loaders,
                    "game_versions": [game_version],
                })),
        )
        .await
    }))
    .await?;
    let mut combined = HashMap::with_capacity(hashes.len());
    for batch in batches {
        combined.extend(batch);
    }
    Ok(combined)
}

pub async fn versions_by_hash(
    http: &Client,
    hashes: Vec<String>,
) -> Result<HashMap<String, ProjectVersion>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let batches = try_join_all(hashes.chunks(HASH_BATCH_SIZE).map(|chunk| async move {
        fetch::<HashMap<String, ProjectVersion>>(
            http.post(format!("{API}/version_files"))
                .json(&serde_json::json!({ "hashes": chunk, "algorithm": "sha1" })),
        )
        .await
    }))
    .await?;
    let mut combined = HashMap::with_capacity(hashes.len());
    for batch in batches {
        combined.extend(batch);
    }
    Ok(combined)
}

pub fn safe_relative(path: &str) -> Result<PathBuf> {
    let candidate = Path::new(path);
    let safe = !path.is_empty()
        && !path.contains('\\')
        && candidate
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
    if safe {
        Ok(candidate.to_owned())
    } else {
        Err(Error::UnsafePack(path.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_cannot_escape_the_api_path() {
        assert!(checked_id("1KVo5zza").is_ok());
        assert!(checked_id("fabulously-optimized").is_ok());
        for id in ["", "../user", "a/b", "a?b=c"] {
            assert!(checked_id(id).is_err(), "{id}");
        }
    }

    #[test]
    fn only_published_download_hosts_pass() {
        assert!(is_allowed("https://cdn.modrinth.com/data/a/b.jar"));
        assert!(!is_allowed("http://cdn.modrinth.com/data/a/b.jar"));
        assert!(!is_allowed("https://evil.example/b.jar"));
        assert!(!is_allowed("https://cdn.modrinth.com.evil.example/b.jar"));
    }

    #[test]
    fn rejects_escaping_paths() {
        assert!(safe_relative("mods/a.jar").is_ok());
        for path in ["../a", "mods/../../a", "/etc/passwd", "", "mods\\..\\a"] {
            assert!(safe_relative(path).is_err(), "{path}");
        }
    }
}
