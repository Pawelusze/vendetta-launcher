use std::sync::LazyLock;

use reqwest::Client;
use serde::{Deserialize, Serialize};

use super::{API, TtlCache, compatible_tags, fetch};
use crate::error::{Error, Result};
use crate::game::loader::LoaderKind;

const PAGE_SIZE: u32 = 30;
const MAX_SEARCH_CACHE: usize = 128;

static SEARCH_CACHE: LazyLock<TtlCache<SearchPage>> =
    LazyLock::new(|| TtlCache::new(MAX_SEARCH_CACHE));

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    pub kind: ProjectKind,
    pub game_version: Option<String>,
    pub loader: Option<LoaderKind>,
    pub sort: SearchSort,
    pub offset: u32,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub side: Option<Side>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectKind {
    Modpack,
    Mod,
    Resourcepack,
    Shader,
}

impl ProjectKind {
    fn tag(self) -> &'static str {
        match self {
            Self::Modpack => "modpack",
            Self::Mod => "mod",
            Self::Resourcepack => "resourcepack",
            Self::Shader => "shader",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchSort {
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl SearchSort {
    fn index(self) -> &'static str {
        match self {
            Self::Relevance => "relevance",
            Self::Downloads => "downloads",
            Self::Follows => "follows",
            Self::Newest => "newest",
            Self::Updated => "updated",
        }
    }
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
    #[serde(default)]
    pub categories: Vec<String>,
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
#[serde(rename_all = "camelCase")]
pub struct CategoryTag {
    pub name: String,
    #[serde(alias = "project_type")]
    pub project_type: String,
    pub header: String,
}

static CATEGORIES: tokio::sync::OnceCell<Vec<CategoryTag>> = tokio::sync::OnceCell::const_new();

pub fn cached_categories() -> Option<Vec<CategoryTag>> {
    CATEGORIES.get().cloned()
}

pub async fn categories(http: &Client) -> Result<Vec<CategoryTag>> {
    let loaded = CATEGORIES
        .get_or_try_init(|| async {
            let tags: Vec<CategoryTag> = fetch(http.get(format!("{API}/tag/category"))).await?;
            Ok::<_, Error>(
                tags.into_iter()
                    .filter(|tag| plain_tag(&tag.name) && tag.header.len() <= 32)
                    .collect(),
            )
        })
        .await?;
    Ok(loaded.clone())
}

fn search_cache_key(query: &SearchQuery) -> String {
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{}|{:?}|{}",
        query.kind,
        query.game_version,
        query.loader,
        query.sort,
        query.side,
        query.offset,
        query.category,
        query.text
    )
}

pub fn cached_search(query: &SearchQuery) -> Option<SearchPage> {
    SEARCH_CACHE.get(&search_cache_key(query))
}

pub async fn search(http: &Client, query: &SearchQuery) -> Result<SearchPage> {
    let key = search_cache_key(query);
    if let Some(hit) = SEARCH_CACHE.get(&key) {
        return Ok(hit);
    }
    let page: SearchPage = fetch(http.get(format!("{API}/search")).query(&[
        ("query", query.text.as_str()),
        ("index", query.sort.index()),
        ("facets", facets(query).to_string().as_str()),
        ("offset", query.offset.to_string().as_str()),
        ("limit", PAGE_SIZE.to_string().as_str()),
    ]))
    .await?;
    SEARCH_CACHE.insert(key, page.clone());
    Ok(page)
}

fn facets(query: &SearchQuery) -> serde_json::Value {
    let is_mod = query.kind == ProjectKind::Mod;
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", query.kind.tag())]];
    if let Some(version) = &query.game_version {
        facets.push(vec![format!("versions:{version}")]);
    }
    if query.kind == ProjectKind::Modpack {
        facets.push(match query.loader {
            Some(loader) => category_facet([loader.tag()]),
            None => category_facet(LoaderKind::ALL.map(LoaderKind::tag)),
        });
    } else if let Some(loader) = query.loader.filter(|_| is_mod) {
        facets.push(category_facet(compatible_tags(loader).iter().copied()));
    }
    if let Some(category) = query.category.as_deref().filter(|tag| plain_tag(tag)) {
        facets.push(vec![format!("categories:{category}")]);
    }
    if let Some(side) = query.side.filter(|_| is_mod) {
        facets.extend(side_facets(side));
    }
    serde_json::json!(facets)
}

fn category_facet<'a>(tags: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    tags.into_iter()
        .map(|tag| format!("categories:{tag}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(kind: ProjectKind, loader: Option<LoaderKind>) -> SearchQuery {
        SearchQuery {
            text: String::new(),
            kind,
            game_version: Some("1.21.1".to_owned()),
            loader,
            sort: SearchSort::Relevance,
            offset: 0,
            category: None,
            side: None,
        }
    }

    #[test]
    fn client_side_filter_excludes_server_mods() {
        let mut picked = query(ProjectKind::Mod, None);
        picked.side = Some(Side::Client);
        let value = facets(&picked);
        assert_eq!(
            value[2],
            serde_json::json!(["client_side:required", "client_side:optional"])
        );
        assert_eq!(value[3], serde_json::json!(["server_side:unsupported"]));
        let mut packs = query(ProjectKind::Resourcepack, None);
        packs.side = Some(Side::Client);
        assert_eq!(facets(&packs).as_array().unwrap().len(), 2);
    }

    #[test]
    fn category_is_a_plain_tag() {
        let mut picked = query(ProjectKind::Mod, None);
        picked.category = Some("optimization".to_owned());
        assert_eq!(facets(&picked).as_array().unwrap().len(), 3);
        picked.category = Some("x\"],[\"y".to_owned());
        assert_eq!(facets(&picked).as_array().unwrap().len(), 2);
    }

    #[test]
    fn quilt_mods_also_match_fabric() {
        let value = facets(&query(ProjectKind::Mod, Some(LoaderKind::Quilt)));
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
    fn modpacks_match_exact_loader_and_category() {
        let mut q = query(ProjectKind::Modpack, Some(LoaderKind::Quilt));
        q.category = Some("magic".into());
        assert_eq!(
            facets(&q),
            serde_json::json!([
                ["project_type:modpack"],
                ["versions:1.21.1"],
                ["categories:quilt"],
                ["categories:magic"]
            ])
        );
        q.loader = None;
        assert_eq!(
            facets(&q)[2].as_array().unwrap().len(),
            LoaderKind::ALL.len()
        );
    }

    #[test]
    fn resource_packs_ignore_the_loader() {
        let value = facets(&query(ProjectKind::Resourcepack, Some(LoaderKind::Fabric)));
        assert_eq!(value.as_array().unwrap().len(), 2);
    }
}
