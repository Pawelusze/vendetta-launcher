mod keychain;
mod minecraft;
mod oauth;
mod prism;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::core::error::{Error, Result};
use crate::core::paths::Paths;
use crate::core::settings::SettingsStore;
use crate::core::store;

const CLIENT_ID: Option<&str> = option_env!("COBBLE_MS_CLIENT_ID");
const EXPIRY_MARGIN: Duration = Duration::from_secs(300);
const DEMO_TOKEN: &str = "0";
const MAX_ACCOUNTS: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    pub skin: Option<String>,
    #[serde(default)]
    pub slim: bool,
    #[serde(default)]
    pub demo: bool,
    #[serde(default)]
    pub prism: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accounts {
    pub entries: Vec<Account>,
    pub active: Option<String>,
}

#[derive(Clone, Debug)]
pub struct GameSession {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub demo: bool,
    pub offline: bool,
}

struct CachedToken {
    value: String,
    valid_until: Instant,
}

pub struct Auth {
    http: Client,
    paths: Paths,
    settings: Arc<SettingsStore>,
    accounts: Mutex<Accounts>,
    tokens: tokio::sync::Mutex<HashMap<String, CachedToken>>,
    pending_sign_in: Mutex<Option<CancellationToken>>,
}

impl Auth {
    pub fn load(http: Client, paths: Paths, settings: Arc<SettingsStore>) -> Result<Self> {
        let accounts = store::read_or_default(&paths.accounts())?;
        Ok(Self {
            http,
            paths,
            settings,
            accounts: Mutex::new(accounts),
            tokens: tokio::sync::Mutex::default(),
            pending_sign_in: Mutex::default(),
        })
    }

    pub fn accounts(&self) -> Accounts {
        self.accounts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    pub async fn sign_in(&self, open_browser: impl FnOnce(&str) -> Result<()>) -> Result<Accounts> {
        let client_id = self.client_id()?;
        let cancel = CancellationToken::new();
        {
            let mut pending = self
                .pending_sign_in
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            if pending.is_some() {
                return Err(Error::Busy);
            }
            *pending = Some(cancel.clone());
        }

        let outcome = tokio::select! {
            outcome = self.complete_sign_in(&client_id, open_browser) => outcome,
            () = cancel.cancelled() => Err(Error::AuthCancelled),
        };
        *self
            .pending_sign_in
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = None;
        outcome
    }

    async fn complete_sign_in(
        &self,
        client_id: &str,
        open_browser: impl FnOnce(&str) -> Result<()>,
    ) -> Result<Accounts> {
        let tokens = oauth::authorize(&self.http, client_id, open_browser).await?;
        let login = minecraft::login(&self.http, &tokens.access_token).await?;
        keychain::save(&login.profile.id, &tokens.refresh_token).await?;
        self.cache_token(&login).await;
        self.upsert(account_of(&login.profile), true)
    }

    pub async fn prism_profile(&self) -> Option<String> {
        let known = self.accounts();
        prism::accounts()
            .await
            .ok()?
            .into_iter()
            .find(|found| !known.entries.iter().any(|entry| entry.id == found.id))
            .map(|found| found.name)
    }

    pub async fn import_prism(&self) -> Result<Accounts> {
        let known = self.accounts();
        let mut found = prism::accounts().await?;
        let fresh = found
            .iter()
            .position(|found| !known.entries.iter().any(|entry| entry.id == found.id))
            .unwrap_or(0);
        if found.is_empty() {
            return Err(Error::NotOwned);
        }
        let found = found.swap_remove(fresh);
        self.upsert(
            Account {
                id: found.id,
                name: found.name,
                skin: found.skin,
                slim: found.slim,
                demo: false,
                prism: true,
            },
            true,
        )
    }

    pub fn add_demo(&self, name: &str) -> Result<Accounts> {
        if !valid_profile_name(name) {
            return Err(Error::InvalidProfileName);
        }
        if self.accounts().entries.len() >= MAX_ACCOUNTS {
            return Err(Error::TooManyAccounts);
        }
        let mut raw = [0; 16];
        getrandom::fill(&mut raw).map_err(|error| std::io::Error::other(error.to_string()))?;
        let account = Account {
            id: hex::encode(raw),
            name: name.to_owned(),
            skin: None,
            slim: false,
            demo: true,
            prism: false,
        };
        self.mutate(|accounts| {
            accounts.active = Some(account.id.clone());
            accounts.entries.push(account);
        })
    }

    pub fn cancel_sign_in(&self) {
        if let Some(cancel) = self
            .pending_sign_in
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .as_ref()
        {
            cancel.cancel();
        }
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<Accounts> {
        if !valid_profile_name(name) {
            return Err(Error::InvalidProfileName);
        }
        self.mutate(|accounts| {
            if let Some(entry) = accounts
                .entries
                .iter_mut()
                .find(|entry| entry.id == id && entry.demo)
            {
                entry.name = name.to_owned();
            }
        })
    }

    pub fn select(&self, id: &str) -> Result<Accounts> {
        self.mutate(|accounts| {
            if accounts.entries.iter().any(|entry| entry.id == id) {
                accounts.active = Some(id.to_owned());
            }
        })
    }

    pub async fn sign_out(&self, id: &str) -> Result<Accounts> {
        let demo = self
            .accounts()
            .entries
            .iter()
            .any(|entry| entry.id == id && entry.demo);
        if !demo {
            keychain::delete(id).await?;
            self.tokens.lock().await.remove(id);
        }
        self.mutate(|accounts| {
            accounts.entries.retain(|entry| entry.id != id);
            if accounts.active.as_deref() == Some(id) {
                accounts.active = accounts.entries.first().map(|entry| entry.id.clone());
            }
        })
    }

    pub async fn session(&self) -> Result<GameSession> {
        let account = self.active().ok_or(Error::NotSignedIn)?;
        if account.demo {
            let owns_game = self.accounts().entries.iter().any(|entry| !entry.demo);
            return Ok(GameSession {
                name: account.name,
                uuid: account.id,
                access_token: DEMO_TOKEN.to_owned(),
                demo: !owns_game,
                offline: true,
            });
        }
        if account.prism {
            return self.prism_session(account).await;
        }
        let mut tokens = self.tokens.lock().await;
        if let Some(cached) = tokens
            .get(&account.id)
            .filter(|cached| cached.valid_until > Instant::now() + EXPIRY_MARGIN)
        {
            return Ok(GameSession {
                name: account.name,
                uuid: account.id,
                access_token: cached.value.clone(),
                demo: false,
                offline: false,
            });
        }

        let client_id = self.client_id()?;
        let refresh_token = keychain::load(&account.id)
            .await?
            .ok_or(Error::SessionExpired)?;
        let renewed = oauth::refresh(&self.http, &client_id, &refresh_token).await?;
        keychain::save(&account.id, &renewed.refresh_token).await?;

        let login = minecraft::login(&self.http, &renewed.access_token).await?;
        tokens.insert(login.profile.id.clone(), cached_token(&login));
        self.upsert(account_of(&login.profile), false)?;
        Ok(GameSession {
            name: login.profile.name,
            uuid: login.profile.id,
            access_token: login.access_token,
            demo: false,
            offline: false,
        })
    }

    async fn prism_session(&self, account: Account) -> Result<GameSession> {
        let found = prism::find(&account.id)
            .await?
            .filter(|found| found.valid_for > EXPIRY_MARGIN)
            .ok_or(Error::PrismSessionExpired)?;
        Ok(GameSession {
            name: found.name,
            uuid: found.id,
            access_token: found.access_token,
            demo: false,
            offline: false,
        })
    }

    fn client_id(&self) -> Result<String> {
        let configured = self.settings.get().ms_client_id;
        if !configured.is_empty() {
            return Ok(configured);
        }
        CLIENT_ID
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .ok_or(Error::AuthNotConfigured)
    }

    fn active(&self) -> Option<Account> {
        let accounts = self
            .accounts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let active = accounts.active.as_deref()?;
        accounts
            .entries
            .iter()
            .find(|entry| entry.id == active)
            .cloned()
    }

    async fn cache_token(&self, login: &minecraft::Login) {
        self.tokens
            .lock()
            .await
            .insert(login.profile.id.clone(), cached_token(login));
    }

    fn upsert(&self, account: Account, activate: bool) -> Result<Accounts> {
        let known = self.accounts();
        if known.entries.len() >= MAX_ACCOUNTS
            && !known.entries.iter().any(|entry| entry.id == account.id)
        {
            return Err(Error::TooManyAccounts);
        }
        self.mutate(|accounts| {
            match accounts
                .entries
                .iter_mut()
                .find(|entry| entry.id == account.id)
            {
                Some(existing) => *existing = account.clone(),
                None => accounts.entries.push(account.clone()),
            }
            if activate {
                accounts.active = Some(account.id.clone());
            }
        })
    }

    fn mutate(&self, change: impl FnOnce(&mut Accounts)) -> Result<Accounts> {
        let (snapshot, changed) = {
            let mut accounts = self
                .accounts
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let before = accounts.clone();
            change(&mut accounts);
            let changed = *accounts != before;
            (accounts.clone(), changed)
        };
        if changed {
            store::write(&self.paths.accounts(), &snapshot)?;
        }
        Ok(snapshot)
    }
}

fn valid_profile_name(name: &str) -> bool {
    (3..=16).contains(&name.len())
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn account_of(profile: &minecraft::Profile) -> Account {
    Account {
        id: profile.id.clone(),
        name: profile.name.clone(),
        skin: profile.active_skin(),
        slim: profile.has_slim_arms(),
        demo: false,
        prism: false,
    }
}

fn cached_token(login: &minecraft::Login) -> CachedToken {
    CachedToken {
        value: login.access_token.clone(),
        valid_until: Instant::now() + login.expires_in,
    }
}

#[cfg(test)]
mod tests {
    use super::valid_profile_name;

    #[test]
    fn profile_names_follow_game_rules() {
        assert!(valid_profile_name("Steve_01"));
        for name in ["ab", "x".repeat(17).as_str(), "zolw z", "żółw"] {
            assert!(!valid_profile_name(name), "{name}");
        }
    }
}
