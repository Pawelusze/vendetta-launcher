pub mod content;
mod gate;
pub mod pack;

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use reqwest::{Client, RequestBuilder};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::core::error::{Error, Result};
use crate::core::game::loader::LoaderKind;

const API: &str = "https://api.modrinth.com/v2";
const PAGE_SIZE: u32 = 30;
const EMBEDDED: &str = "embedded";
const ALLOWED_HOSTS: [&str; 4] = [
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
];
const PACK_LOADERS: [LoaderKind; 4] = [
    LoaderKind::Fabric,
    LoaderKind::Quilt,
    LoaderKind::Neoforge,
    LoaderKind::Forge,
];
const SORTS: [&str; 5] = ["relevance", "downloads", "follows", "newest", "updated"];

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    pub kind: String,
    pub game_version: Option<String>,
    pub loader: Option<LoaderKind>,
    pub sort: String,
    pub offset: u32,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub side: Option<Side>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Client,
    Server,
    Both,
}

fn side_facets(side: Side) -> [Vec<String>; 2] {
    let any = |field: &str, values: &[&str]| {
        values
            .iter()
            .map(|value| format!("{field}:{value}"))
            .collect()
    };
    match side {
        Side::Client => [
            any("client_side", &["required", "optional"]),
            any("server_side", &["unsupported"]),
        ],
        Side::Server => [
            any("client_side", &["unsupported"]),
            any("server_side", &["required", "optional"]),
        ],
        Side::Both => [
            any("client_side", &["required"]),
            any("server_side", &["required"]),
        ],
    }
}

fn plain_tag(tag: &str) -> bool {
    (1..=32).contains(&tag.len())
        && tag
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    #[serde(alias = "project_id")]
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    #[serde(alias = "icon_url")]
    pub icon_url: Option<String>,
    #[serde(alias = "featured_gallery")]
    pub featured_gallery: Option<String>,
    #[serde(default)]
    pub gallery: Vec<String>,
    pub color: Option<u32>,
    pub downloads: u64,
    #[serde(alias = "client_side", default)]
    pub client_side: Option<String>,
    #[serde(alias = "server_side", default)]
    pub server_side: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub hits: Vec<SearchHit>,
    #[serde(alias = "total_hits")]
    pub total_hits: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GalleryImage {
    pub url: String,
    pub featured: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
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

#[derive(Clone, Debug, Deserialize, Serialize)]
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
}

#[derive(Clone, Debug, Deserialize)]
pub struct VersionFile {
    pub hashes: FileHashes,
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FileHashes {
    pub sha1: String,
    pub sha512: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Dependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEntry {
    pub id: String,
    pub title: String,
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProjectDetails {
    pub project: Project,
    pub versions: Vec<ProjectVersion>,
}

async fn fetch<T: DeserializeOwned>(request: RequestBuilder) -> Result<T> {
    Ok(gate::send(request).await?.json().await?)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryTag {
    pub name: String,
    #[serde(alias = "project_type")]
    pub project_type: String,
    pub header: String,
}

static CATEGORIES: tokio::sync::OnceCell<Vec<CategoryTag>> = tokio::sync::OnceCell::const_new();

pub async fn categories(http: &Client) -> Result<Vec<CategoryTag>> {
    let loaded = CATEGORIES
        .get_or_try_init(|| async {
            let tags: Vec<CategoryTag> = http
                .get(format!("{API}/tag/category"))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok::<_, Error>(
                tags.into_iter()
                    .filter(|tag| plain_tag(&tag.name) && tag.header.len() <= 32)
                    .collect(),
            )
        })
        .await?;
    Ok(loaded.clone())
}

pub async fn search(http: &Client, query: &SearchQuery) -> Result<SearchPage> {
    let sort = if SORTS.contains(&query.sort.as_str()) {
        query.sort.as_str()
    } else {
        SORTS[0]
    };
    fetch(http.get(format!("{API}/search")).query(&[
        ("query", query.text.as_str()),
        ("index", sort),
        ("facets", facets(query).to_string().as_str()),
        ("offset", query.offset.to_string().as_str()),
        ("limit", PAGE_SIZE.to_string().as_str()),
    ]))
    .await
}

fn facets(query: &SearchQuery) -> serde_json::Value {
    let mut facets = vec![vec![format!("project_type:{}", query.kind)]];
    if let Some(version) = &query.game_version {
        facets.push(vec![format!("versions:{version}")]);
    }
    if query.kind == "modpack" {
        facets.push(
            PACK_LOADERS
                .iter()
                .map(|kind| format!("categories:{}", kind.tag()))
                .collect(),
        );
    } else if let Some(loader) = query.loader.filter(|_| query.kind == "mod") {
        facets.push(categories_for(loader));
    }
    if let Some(category) = query.category.as_deref().filter(|tag| plain_tag(tag)) {
        facets.push(vec![format!("categories:{category}")]);
    }
    if let Some(side) = query.side.filter(|_| query.kind == "mod") {
        facets.extend(side_facets(side));
    }
    serde_json::json!(facets)
}

fn categories_for(loader: LoaderKind) -> Vec<String> {
    compatible_tags(loader)
        .iter()
        .map(|tag| format!("categories:{tag}"))
        .collect()
}

pub fn compatible_tags(loader: LoaderKind) -> Vec<&'static str> {
    match loader {
        LoaderKind::Quilt => vec!["quilt", "fabric"],
        other => vec![other.tag()],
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
    let mut ids: Vec<String> = version(http, version_id)
        .await?
        .dependencies
        .into_iter()
        .filter(|dependency| dependency.dependency_type == EMBEDDED)
        .filter_map(|dependency| dependency.project_id)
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
    Ok(entries)
}

pub async fn project(http: &Client, id: &str) -> Result<Project> {
    let id = checked_id(id)?;
    fetch(http.get(format!("{API}/project/{id}"))).await
}

pub async fn projects(http: &Client, ids: &[String]) -> Result<Vec<Project>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    fetch(
        http.get(format!("{API}/projects"))
            .query(&[("ids", serde_json::to_string(ids)?)]),
    )
    .await
}

pub async fn versions_by_ids(http: &Client, ids: &[String]) -> Result<Vec<ProjectVersion>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids = ids
        .iter()
        .map(|id| checked_id(id).map(str::to_owned))
        .collect::<Result<Vec<_>>>()?;
    fetch(
        http.get(format!("{API}/versions"))
            .query(&[("ids", serde_json::to_string(&ids)?)]),
    )
    .await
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

pub async fn details(http: &Client, id: &str) -> Result<ProjectDetails> {
    let (project, versions) = tokio::try_join!(project(http, id), versions(http, id, &[], &[]))?;
    Ok(ProjectDetails { project, versions })
}

pub async fn compatible_by_hash(
    http: &Client,
    hashes: Vec<String>,
    loaders: &[&str],
    game_version: &str,
) -> Result<HashMap<String, ProjectVersion>> {
    fetch(
        http.post(format!("{API}/version_files/update"))
            .json(&serde_json::json!({
                "hashes": hashes,
                "algorithm": "sha1",
                "loaders": loaders,
                "game_versions": [game_version],
            })),
    )
    .await
}

pub async fn versions_by_hash(
    http: &Client,
    hashes: Vec<String>,
) -> Result<HashMap<String, ProjectVersion>> {
    fetch(
        http.post(format!("{API}/version_files"))
            .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" })),
    )
    .await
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

    fn query(kind: &str, loader: Option<LoaderKind>) -> SearchQuery {
        SearchQuery {
            text: String::new(),
            kind: kind.to_owned(),
            game_version: Some("1.21.1".to_owned()),
            loader,
            sort: "relevance".to_owned(),
            offset: 0,
            category: None,
            side: None,
        }
    }

    #[test]
    fn client_side_filter_excludes_server_mods() {
        let mut picked = query("mod", None);
        picked.side = Some(Side::Client);
        let value = facets(&picked);
        assert_eq!(
            value[2],
            serde_json::json!(["client_side:required", "client_side:optional"])
        );
        assert_eq!(value[3], serde_json::json!(["server_side:unsupported"]));
        let mut packs = query("resourcepack", None);
        packs.side = Some(Side::Client);
        assert_eq!(facets(&packs).as_array().unwrap().len(), 2);
    }

    #[test]
    fn category_is_a_plain_tag() {
        let mut picked = query("mod", None);
        picked.category = Some("optimization".to_owned());
        assert_eq!(facets(&picked).as_array().unwrap().len(), 3);
        picked.category = Some("x\"],[\"y".to_owned());
        assert_eq!(facets(&picked).as_array().unwrap().len(), 2);
    }

    #[test]
    fn quilt_mods_also_match_fabric() {
        let value = facets(&query("mod", Some(LoaderKind::Quilt)));
        assert_eq!(
            value,
            serde_json::json!([
                ["project_type:mod"],
                ["versions:1.21.1"],
                ["categories:quilt", "categories:fabric"]
            ])
        );
    }

    #[test]
    fn resource_packs_ignore_the_loader() {
        let value = facets(&query("resourcepack", Some(LoaderKind::Fabric)));
        assert_eq!(value.as_array().unwrap().len(), 2);
    }

    #[test]
    fn ids_cannot_escape_the_api_path() {
        assert!(checked_id("1KVo5zza").is_ok());
        assert!(checked_id("fabulously-optimized").is_ok());
        for id in ["", "../user", "a/b", "a?b=c"] {
            assert!(checked_id(id).is_err(), "{id}");
        }
    }

    #[test]
    fn rejects_escaping_paths() {
        assert!(safe_relative("mods/a.jar").is_ok());
        for path in ["../a", "mods/../../a", "/etc/passwd", "", "mods\\..\\a"] {
            assert!(safe_relative(path).is_err(), "{path}");
        }
    }
}
