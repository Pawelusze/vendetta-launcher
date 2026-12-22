use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};

use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::fs;

use super::download;
use super::forge::{self, ForgeInstaller};
use crate::core::error::{Error, Result};
use crate::core::paths::Paths;

const MAX_LISTED_VERSIONS: usize = 40;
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
        LoaderKind::Fabric => (
            format!("fabric-loader-{version}-{game_version}"),
            format!("{FABRIC_META}/versions/loader/{game_version}/{version}/profile/json"),
        ),
        LoaderKind::Quilt => (
            format!("quilt-loader-{version}-{game_version}"),
            format!("{QUILT_META}/versions/loader/{game_version}/{version}/profile/json"),
        ),
        LoaderKind::Neoforge | LoaderKind::Forge => {
            let installer = forge::fetch(http, paths, game_version, loader).await?;
            return Ok(LoaderSetup {
                profile_id: installer.profile_id.clone(),
                profile: installer.version_json.clone(),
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

#[derive(Deserialize)]
struct Promotions {
    promos: HashMap<String, String>,
}

type VersionCache = HashMap<(LoaderKind, String), (Instant, Vec<String>)>;

static VERSIONS_CACHE: LazyLock<RwLock<VersionCache>> = LazyLock::new(RwLock::default);

pub async fn latest(http: &Client, kind: LoaderKind, game_version: &str) -> Result<String> {
    match kind {
        LoaderKind::Fabric => latest_from_meta(http, FABRIC_META, game_version).await,
        LoaderKind::Quilt => latest_from_meta(http, QUILT_META, game_version).await,
        LoaderKind::Neoforge => {
            let listing: NeoforgeVersions = available(http.get(NEOFORGE_VERSIONS).send().await?)?
                .json()
                .await?;
            latest_neoforge(&listing.versions, game_version)
        }
        LoaderKind::Forge => {
            let mut promotions: Promotions = available(http.get(FORGE_PROMOTIONS).send().await?)?
                .json()
                .await?;
            promotions
                .promos
                .remove(&format!("{game_version}-recommended"))
                .or_else(|| promotions.promos.remove(&format!("{game_version}-latest")))
                .ok_or(Error::LoaderUnavailable)
        }
    }
}

pub async fn versions(http: &Client, kind: LoaderKind, game_version: &str) -> Result<Vec<String>> {
    let key = (kind, game_version.to_owned());
    if let Some((at, cached)) = VERSIONS_CACHE
        .read()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(&key)
        && at.elapsed() < VERSIONS_TTL
    {
        return Ok(cached.clone());
    }

    let mut found = match kind {
        LoaderKind::Fabric => meta_versions(http, FABRIC_META, game_version).await?,
        LoaderKind::Quilt => meta_versions(http, QUILT_META, game_version).await?,
        LoaderKind::Neoforge => {
            let listing: NeoforgeVersions = available(http.get(NEOFORGE_VERSIONS).send().await?)?
                .json()
                .await?;
            let prefix = neoforge_prefix(game_version).ok_or(Error::LoaderUnavailable)?;
            listing
                .versions
                .into_iter()
                .rev()
                .filter(|version| version.starts_with(&prefix))
                .collect()
        }
        LoaderKind::Forge => {
            let promotions: Promotions = available(http.get(FORGE_PROMOTIONS).send().await?)?
                .json()
                .await?;
            ["recommended", "latest"]
                .iter()
                .filter_map(|channel| promotions.promos.get(&format!("{game_version}-{channel}")))
                .cloned()
                .collect()
        }
    };
    found.dedup();
    found.truncate(MAX_LISTED_VERSIONS);
    VERSIONS_CACHE
        .write()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(key, (Instant::now(), found.clone()));
    Ok(found)
}

async fn meta_versions(http: &Client, base: &str, game_version: &str) -> Result<Vec<String>> {
    let url = format!("{base}/versions/loader/{game_version}");
    let entries: Vec<MetaEntry> = available(http.get(url).send().await?)?.json().await?;
    Ok(entries
        .into_iter()
        .map(|entry| entry.loader.version)
        .collect())
}

async fn latest_from_meta(http: &Client, base: &str, game_version: &str) -> Result<String> {
    let url = format!("{base}/versions/loader/{game_version}");
    let entries: Vec<MetaEntry> = available(http.get(url).send().await?)?.json().await?;
    let stable = entries.iter().find(|entry| {
        entry
            .loader
            .stable
            .unwrap_or(!entry.loader.version.contains('-'))
    });
    stable
        .or(entries.first())
        .map(|entry| entry.loader.version.clone())
        .ok_or(Error::LoaderUnavailable)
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
