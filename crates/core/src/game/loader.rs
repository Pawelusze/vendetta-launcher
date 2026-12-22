use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};

use reqwest::{Client, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::fs;

use super::download;
use super::forge::{self, ForgeInstaller};
use crate::error::{Error, Result};
use crate::paths::Paths;

const MAX_LISTED_VERSIONS: usize = 40;
const MAX_VERSIONS_CACHE: usize = 64;
const VERSIONS_TTL: Duration = Duration::from_secs(300);
const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
const QUILT_META: &str = "https://meta.quiltmc.org/v3";
const NEOFORGE_VERSIONS: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
const FORGE_PROMOTIONS: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind {
    Fabric,
    Quilt,
    Neoforge,
    Forge,
}

impl LoaderKind {
    pub const ALL: [Self; 4] = [Self::Fabric, Self::Quilt, Self::Neoforge, Self::Forge];

    pub fn tag(self) -> &'static str {
        match self {
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::Neoforge => "neoforge",
            Self::Forge => "forge",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Loader {
    pub kind: LoaderKind,
    pub version: String,
}

pub fn valid_version(text: &str) -> bool {
    !text.is_empty()
        && !text.contains("..")
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._+- ".contains(character))
}

pub struct LoaderSetup {
    pub profile_id: String,
    pub profile: Vec<u8>,
    pub forge: Option<ForgeInstaller>,
}

pub async fn prepare(
    http: &Client,
    paths: &Paths,
    game_version: &str,
    loader: &Loader,
) -> Result<LoaderSetup> {
    let version = &loader.version;
    let (id, url) = match loader.kind {
        kind @ (LoaderKind::Fabric | LoaderKind::Quilt) => (
            format!("{}-loader-{version}-{game_version}", kind.tag()),
            format!(
                "{}/versions/loader/{game_version}/{version}/profile/json",
                meta_base(kind)
            ),
        ),
        LoaderKind::Neoforge | LoaderKind::Forge => {
            let mut installer = forge::fetch(http, paths, game_version, loader).await?;
            return Ok(LoaderSetup {
                profile_id: installer.profile_id.clone(),
                profile: std::mem::take(&mut installer.version_json),
                forge: Some(installer),
            });
        }
    };
    let profile = cached_profile(http, &url, &paths.version_json(&id)).await?;
    Ok(LoaderSetup {
        profile_id: id,
        profile,
        forge: None,
    })
}

async fn cached_profile(http: &Client, url: &str, path: &Path) -> Result<Vec<u8>> {
    if let Ok(cached) = fs::read(path).await {
        return Ok(cached);
    }
    let body = available(http.get(url).send().await?)?.bytes().await?;
    download::write_atomic(path, &body).await?;
    Ok(body.to_vec())
}

fn available(response: reqwest::Response) -> Result<reqwest::Response> {
    match response.status() {
        StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND => Err(Error::LoaderUnavailable),
        _ => Ok(response.error_for_status()?),
    }
}

#[derive(Deserialize)]
struct MetaEntry {
    loader: MetaLoader,
}

#[derive(Deserialize)]
struct MetaLoader {
    version: String,
    #[serde(default)]
    stable: Option<bool>,
}

#[derive(Deserialize)]
struct NeoforgeVersions {
    versions: Vec<String>,
}

#[derive(Clone, Deserialize)]
struct Promotions {
    promos: HashMap<String, String>,
}

impl Promotions {
    fn get(&self, game_version: &str, channel: &str) -> Option<String> {
        self.promos
            .get(&format!("{game_version}-{channel}"))
            .cloned()
    }
}

const FORGE_CHANNELS: [&str; 2] = ["recommended", "latest"];

type TimedArc<T> = LazyLock<RwLock<Option<(Instant, Arc<T>)>>>;

static NEOFORGE_CACHE: TimedArc<Vec<String>> = LazyLock::new(RwLock::default);
static FORGE_PROMOS_CACHE: TimedArc<Promotions> = LazyLock::new(RwLock::default);

async fn get_json<T: DeserializeOwned>(http: &Client, url: &str) -> Result<T> {
    Ok(available(http.get(url).send().await?)?.json().await?)
}

async fn meta_entries(http: &Client, base: &str, game_version: &str) -> Result<Vec<MetaEntry>> {
    get_json(http, &format!("{base}/versions/loader/{game_version}")).await
}

async fn neoforge_versions(http: &Client) -> Result<Arc<Vec<String>>> {
    if let Some((at, cached)) = NEOFORGE_CACHE.read().expect("neoforge cache lock").as_ref()
        && at.elapsed() < VERSIONS_TTL
    {
        return Ok(Arc::clone(cached));
    }
    let loaded = Arc::new(
        get_json::<NeoforgeVersions>(http, NEOFORGE_VERSIONS)
            .await?
            .versions,
    );
    *NEOFORGE_CACHE.write().expect("neoforge cache lock") =
        Some((Instant::now(), Arc::clone(&loaded)));
    Ok(loaded)
}

async fn forge_promotions(http: &Client) -> Result<Arc<Promotions>> {
    if let Some((at, cached)) = FORGE_PROMOS_CACHE
        .read()
        .expect("forge promos cache lock")
        .as_ref()
        && at.elapsed() < VERSIONS_TTL
    {
        return Ok(Arc::clone(cached));
    }
    let loaded = Arc::new(get_json::<Promotions>(http, FORGE_PROMOTIONS).await?);
    *FORGE_PROMOS_CACHE.write().expect("forge promos cache lock") =
        Some((Instant::now(), Arc::clone(&loaded)));
    Ok(loaded)
}

pub async fn latest(http: &Client, kind: LoaderKind, game_version: &str) -> Result<String> {
    match kind {
        LoaderKind::Fabric | LoaderKind::Quilt => {
            let entries = meta_entries(http, meta_base(kind), game_version).await?;
            latest_stable(entries).ok_or(Error::LoaderUnavailable)
        }
        LoaderKind::Neoforge => latest_neoforge(&neoforge_versions(http).await?, game_version),
        LoaderKind::Forge => {
            let promotions = forge_promotions(http).await?;
            FORGE_CHANNELS
                .iter()
                .find_map(|channel| promotions.get(game_version, channel))
                .ok_or(Error::LoaderUnavailable)
        }
    }
}

type VersionCache = HashMap<(LoaderKind, String), (Instant, Vec<String>)>;

static VERSIONS_CACHE: LazyLock<RwLock<VersionCache>> = LazyLock::new(RwLock::default);

pub async fn versions(http: &Client, kind: LoaderKind, game_version: &str) -> Result<Vec<String>> {
    let key = (kind, game_version.to_owned());
    if let Some((at, cached)) = VERSIONS_CACHE.read().expect("loader cache lock").get(&key)
        && at.elapsed() < VERSIONS_TTL
    {
        return Ok(cached.clone());
    }
    let mut found: Vec<String> = match kind {
        LoaderKind::Fabric | LoaderKind::Quilt => meta_entries(http, meta_base(kind), game_version)
            .await?
            .into_iter()
            .map(|entry| entry.loader.version)
            .collect(),
        LoaderKind::Neoforge => {
            let prefix = neoforge_prefix(game_version).ok_or(Error::LoaderUnavailable)?;
            neoforge_versions(http)
                .await?
                .iter()
                .rev()
                .filter(|version| version.starts_with(&prefix))
                .cloned()
                .collect()
        }
        LoaderKind::Forge => {
            let promotions = forge_promotions(http).await?;
            FORGE_CHANNELS
                .iter()
                .filter_map(|channel| promotions.get(game_version, channel))
                .collect()
        }
    };
    found.dedup();
    found.truncate(MAX_LISTED_VERSIONS);
    {
        let mut cache = VERSIONS_CACHE.write().expect("loader cache lock");
        cache.retain(|_, (at, _)| at.elapsed() < VERSIONS_TTL);
        if cache.len() >= MAX_VERSIONS_CACHE
            && let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, (at, _))| *at)
                .map(|(k, _)| k.clone())
        {
            cache.remove(&oldest);
        }
        cache.insert(key, (Instant::now(), found.clone()));
    }
    Ok(found)
}

fn meta_base(kind: LoaderKind) -> &'static str {
    if kind == LoaderKind::Quilt {
        QUILT_META
    } else {
        FABRIC_META
    }
}

fn latest_stable(entries: Vec<MetaEntry>) -> Option<String> {
    let stable = entries.iter().position(|entry| {
        entry
            .loader
            .stable
            .unwrap_or(!entry.loader.version.contains('-'))
    });
    entries
        .into_iter()
        .nth(stable.unwrap_or(0))
        .map(|entry| entry.loader.version)
}

fn latest_neoforge(versions: &[String], game_version: &str) -> Result<String> {
    let prefix = neoforge_prefix(game_version).ok_or(Error::LoaderUnavailable)?;
    let matching = || {
        versions
            .iter()
            .filter(|version| version.starts_with(&prefix))
    };
    matching()
        .rfind(|version| !version.contains("beta"))
        .or_else(|| matching().next_back())
        .cloned()
        .ok_or(Error::LoaderUnavailable)
}

fn neoforge_prefix(game_version: &str) -> Option<String> {
    let parts: Vec<&str> = game_version.split('.').collect();
    match parts.as_slice() {
        ["1", major] => Some(format!("{major}.0.")),
        ["1", major, minor] => Some(format!("{major}.{minor}.")),
        [year, drop] => Some(format!("{year}.{drop}.0.")),
        [year, drop, hotfix] => Some(format!("{year}.{drop}.{hotfix}.")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_prefix_covers_both_version_schemes() {
        assert_eq!(neoforge_prefix("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(neoforge_prefix("1.21").as_deref(), Some("21.0."));
        assert_eq!(neoforge_prefix("26.3").as_deref(), Some("26.3.0."));
        assert_eq!(neoforge_prefix("26.1.2").as_deref(), Some("26.1.2."));
    }

    #[test]
    fn neoforge_prefers_stable_builds() {
        let versions = ["21.1.1".to_owned(), "21.1.2-beta".to_owned()];
        assert_eq!(latest_neoforge(&versions, "1.21.1").unwrap(), "21.1.1");
    }
}
