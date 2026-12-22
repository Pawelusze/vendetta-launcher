use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use crate::core::error::Result;

const FOLDER: &str = "PrismLauncher";
const FILE: &str = "accounts.json";

#[derive(Deserialize)]
struct Stored {
    #[serde(default)]
    accounts: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(default)]
    active: bool,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    entitlement: Entitlement,
    #[serde(default)]
    profile: Profile,
    #[serde(default)]
    ygg: Token,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entitlement {
    #[serde(default)]
    owns_minecraft: bool,
}

#[derive(Default, Deserialize)]
struct Profile {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    skin: Skin,
}

#[derive(Default, Deserialize)]
struct Skin {
    #[serde(default)]
    url: String,
    #[serde(default)]
    variant: String,
}

#[derive(Default, Deserialize)]
struct Token {
    #[serde(default)]
    token: String,
    #[serde(default)]
    exp: u64,
}

pub struct Imported {
    pub id: String,
    pub name: String,
    pub skin: Option<String>,
    pub slim: bool,
    pub access_token: String,
    pub valid_for: Duration,
}

fn location() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join(FOLDER).join(FILE))
}

pub async fn accounts() -> Result<Vec<Imported>> {
    let Some(path) = location() else {
        return Ok(Vec::new());
    };
    let raw = match tokio::fs::read(path).await {
        Ok(raw) => raw,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    Ok(owned(serde_json::from_slice(&raw)?, now))
}

pub async fn find(id: &str) -> Result<Option<Imported>> {
    Ok(accounts().await?.into_iter().find(|entry| entry.id == id))
}

fn owned(stored: Stored, now: u64) -> Vec<Imported> {
    let mut entries: Vec<Entry> = stored
        .accounts
        .into_iter()
        .filter(|entry| {
            entry.kind == "MSA"
                && entry.entitlement.owns_minecraft
                && !entry.profile.id.is_empty()
                && !entry.profile.name.is_empty()
                && !entry.ygg.token.is_empty()
        })
        .collect();
    entries.sort_by_key(|entry| !entry.active);
    entries
        .into_iter()
        .map(|entry| Imported {
            id: entry.profile.id,
            name: entry.profile.name,
            skin: Some(entry.profile.skin.url.replacen("http://", "https://", 1))
                .filter(|url| !url.is_empty()),
            slim: entry.profile.skin.variant.eq_ignore_ascii_case("slim"),
            access_token: entry.ygg.token,
            valid_for: Duration::from_secs(entry.ygg.exp.saturating_sub(now)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_owned_accounts_are_offered_active_first() {
        let stored = serde_json::from_str(
            r#"{"formatVersion":3,"accounts":[
                {"type":"MSA","entitlement":{"ownsMinecraft":false},"profile":{},"ygg":{"token":"a","exp":50}},
                {"type":"MSA","entitlement":{"ownsMinecraft":true},"profile":{"id":"1","name":"Alex","skin":{"url":"http://textures.minecraft.net/x","variant":"SLIM"}},"ygg":{"token":"b","exp":400}},
                {"type":"MSA","active":true,"entitlement":{"ownsMinecraft":true},"profile":{"id":"2","name":"Steve"},"ygg":{"token":"c","exp":90}}
            ]}"#,
        )
        .unwrap();
        let found = owned(stored, 100);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].name.as_str(), found[0].valid_for),
            ("Steve", Duration::ZERO)
        );
        assert_eq!(found[0].skin, None);
        assert_eq!(
            found[1].skin.as_deref(),
            Some("https://textures.minecraft.net/x")
        );
        assert!(found[1].slim);
        assert_eq!(found[1].valid_for, Duration::from_secs(300));
    }
}
