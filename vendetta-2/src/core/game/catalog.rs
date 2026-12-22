use reqwest::Client;
use serde::Serialize;

use super::install;
use super::meta::Latest;
use crate::core::error::Result;
use crate::core::paths::Paths;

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
        latest: manifest.latest,
        versions: manifest
            .versions
            .into_iter()
            .filter(|entry| matches!(entry.kind.as_str(), "release" | "snapshot"))
            .map(|entry| VersionSummary {
                id: entry.id,
                kind: entry.kind,
            })
            .collect(),
    })
}
