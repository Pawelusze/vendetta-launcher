use reqwest::Client;
use serde::Serialize;

use super::install;
use super::meta::Latest;
use crate::error::Result;
use crate::paths::Paths;

#[derive(Clone, Debug, Serialize)]
pub struct VersionSummary {
    pub id: String,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct VersionCatalog {
    pub latest: Latest,
    pub versions: Vec<VersionSummary>,
}

pub async fn load(http: &Client, paths: &Paths) -> Result<VersionCatalog> {
    let manifest = install::manifest(http, paths).await?;
    Ok(VersionCatalog {
        latest: manifest.latest.clone(),
        versions: manifest
            .versions
            .iter()
            .filter(|entry| matches!(entry.kind.as_str(), "release" | "snapshot"))
            .map(|entry| VersionSummary {
                id: entry.id.clone(),
                kind: entry.kind.clone(),
            })
            .collect(),
    })
}
