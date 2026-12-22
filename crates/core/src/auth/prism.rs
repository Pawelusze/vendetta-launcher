use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

use crate::clock::now_ms;
use crate::error::Result;

const FOLDER: &str = "PrismLauncher";
const FILE: &str = "accounts.json";

#[derive(Deserialize)]
struct Stored {
    #[serde(default)]
    accounts: Vec<Entry>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Entry {
    active: bool,
    #[serde(rename = "type")]
    kind: String,
    entitlement: Entitlement,
    profile: Profile,
    ygg: Token,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Entitlement {
    owns_minecraft: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Profile {
    id: String,
    name: String,
    skin: Skin,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Skin {
    url: String,
    variant: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Token {
    token: String,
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
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        variable("APPDATA")?
    } else {
        variable("XDG_DATA_HOME").or_else(|| Some(variable("HOME")?.join(".local/share")))?
    };
    Some(base.join(FOLDER).join(FILE))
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
    Ok(owned(serde_json::from_slice(&raw)?, now_ms() / 1000))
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
        .expect("accounts file");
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
