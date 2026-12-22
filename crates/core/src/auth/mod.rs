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

use crate::error::{Error, Result};
use crate::paths::Paths;
use crate::persist::Persisted;
use crate::settings::SettingsStore;

const CLIENT_ID: &str = match option_env!("COBBLE_MS_CLIENT_ID") {
    Some(id) => id,
    None => "9419b7ee-1448-4d1b-b52a-550d8f36ab56",
};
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

impl Accounts {
    pub fn has_game_account(&self) -> bool {
        self.entries.iter().any(|entry| !entry.demo)
    }
}

#[derive(Clone, Debug)]
pub struct GameSession {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub demo: bool,
    pub offline: bool,
}

impl GameSession {
    fn online(name: String, uuid: String, access_token: String) -> Self {
        Self {
            name,
            uuid,
            access_token,
            demo: false,
            offline: false,
        }
    }
}

struct CachedToken {
    value: String,
    valid_until: Instant,
}

pub struct Auth {
    http: Client,
    settings: Arc<SettingsStore>,
    accounts: Persisted<Accounts>,
    tokens: tokio::sync::Mutex<HashMap<String, CachedToken>>,
    pending_sign_in: Mutex<Option<CancellationToken>>,
}

impl Auth {
    pub fn load(http: Client, paths: &Paths, settings: Arc<SettingsStore>) -> Result<Self> {
        Ok(Self {
            http,
            settings,
            accounts: Persisted::load(paths.accounts())?,
            tokens: tokio::sync::Mutex::default(),
            pending_sign_in: Mutex::default(),
        })
    }

    pub fn accounts(&self) -> Accounts {
        self.accounts.get()
    }

    pub fn has_active(&self) -> bool {
        self.active().is_some()
    }

    pub async fn sign_in(&self, open_browser: impl FnOnce(&str) -> Result<()>) -> Result<Accounts> {
        let client_id = self.client_id()?;
        let cancel = CancellationToken::new();
        {
            let mut pending = self.pending_sign_in.lock().expect("sign-in lock");
            if pending.is_some() {
                return Err(Error::Busy);
            }
            *pending = Some(cancel.clone());
        }

        let outcome = tokio::select! {
            outcome = self.complete_sign_in(&client_id, open_browser) => outcome,
            () = cancel.cancelled() => Err(Error::AuthCancelled),
        };
        *self.pending_sign_in.lock().expect("sign-in lock") = None;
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
        let found = prism::accounts().await.ok()?;
        let fresh = self.first_unknown(&found)?;
        found.into_iter().nth(fresh).map(|found| found.name)
    }

    pub async fn import_prism(&self) -> Result<Accounts> {
        let mut found = prism::accounts().await?;
        if found.is_empty() {
            return Err(Error::NotOwned);
        }
        let fresh = self.first_unknown(&found).unwrap_or(0);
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
        let mut raw = [0; 16];
        getrandom::fill(&mut raw)?;
        self.upsert(
            Account {
                id: hex::encode(raw),
                name: name.to_owned(),
                skin: None,
                slim: false,
                demo: true,
                prism: false,
            },
            true,
        )
    }

    pub fn cancel_sign_in(&self) {
        if let Some(cancel) = self.pending_sign_in.lock().expect("sign-in lock").as_ref() {
            cancel.cancel();
        }
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<Accounts> {
        if !valid_profile_name(name) {
            return Err(Error::InvalidProfileName);
        }
        self.accounts.update(|accounts| {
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
        self.accounts.update(|accounts| {
            if accounts.entries.iter().any(|entry| entry.id == id) {
                accounts.active = Some(id.to_owned());
            }
        })
    }

    pub async fn sign_out(&self, id: &str) -> Result<Accounts> {
        let demo = self.accounts.read(|accounts| {
            accounts
                .entries
                .iter()
                .any(|entry| entry.id == id && entry.demo)
        });
        if !demo {
            keychain::delete(id).await?;
            self.tokens.lock().await.remove(id);
        }
        self.accounts.update(|accounts| {
            accounts.entries.retain(|entry| entry.id != id);
            if accounts.active.as_deref() == Some(id) {
                accounts.active = accounts.entries.first().map(|entry| entry.id.clone());
            }
        })
    }

    pub fn offline_session(&self) -> Result<GameSession> {
        let account = self.active().ok_or(Error::NotSignedIn)?;
        let owns_game = self.accounts.read(Accounts::has_game_account);
        Ok(GameSession {
            name: account.name,
            uuid: account.id,
            access_token: DEMO_TOKEN.to_owned(),
            demo: account.demo && !owns_game,
            offline: true,
        })
    }

    pub async fn session(&self) -> Result<GameSession> {
        let account = self.active().ok_or(Error::NotSignedIn)?;
        if account.demo {
            let owns_game = self.accounts.read(Accounts::has_game_account);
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
            return Ok(GameSession::online(
                account.name,
                account.id,
                cached.value.clone(),
            ));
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
        Ok(GameSession::online(
            login.profile.name,
            login.profile.id,
            login.access_token,
        ))
    }

    async fn prism_session(&self, account: Account) -> Result<GameSession> {
        let found = prism::find(&account.id)
            .await?
            .filter(|found| found.valid_for > EXPIRY_MARGIN)
            .ok_or(Error::PrismSessionExpired)?;
        Ok(GameSession::online(
            found.name,
            found.id,
            found.access_token,
        ))
    }

    fn client_id(&self) -> Result<String> {
        let configured = self.settings.get().ms_client_id;
        if !configured.is_empty() {
            return Ok(configured);
        }
        if CLIENT_ID.is_empty() {
            return Err(Error::AuthNotConfigured);
        }
        Ok(CLIENT_ID.to_owned())
    }

    fn active(&self) -> Option<Account> {
        self.accounts.read(|accounts| {
            let active = accounts.active.as_deref()?;
            accounts
                .entries
                .iter()
                .find(|entry| entry.id == active)
                .cloned()
        })
    }

    fn first_unknown(&self, found: &[prism::Imported]) -> Option<usize> {
        self.accounts.read(|accounts| {
            found
                .iter()
                .position(|found| !accounts.entries.iter().any(|entry| entry.id == found.id))
        })
    }

    async fn cache_token(&self, login: &minecraft::Login) {
        self.tokens
            .lock()
            .await
            .insert(login.profile.id.clone(), cached_token(login));
    }

    fn upsert(&self, account: Account, activate: bool) -> Result<Accounts> {
        self.accounts.try_update(|accounts| {
            if activate {
                accounts.active = Some(account.id.clone());
            }
            let entries = &mut accounts.entries;
            match entries.iter().position(|entry| entry.id == account.id) {
                Some(index) => entries[index] = account,
                None if entries.len() >= MAX_ACCOUNTS => return Err(Error::TooManyAccounts),
                None => entries.push(account),
            }
            Ok(())
        })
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
    use super::{Account, Accounts, valid_profile_name};

    #[test]
    fn local_profiles_follow_game_account_availability() {
        let mut accounts = Accounts::default();
        let local = Account {
            id: "local".into(),
            name: "Player".into(),
            skin: None,
            slim: false,
            demo: true,
            prism: false,
        };
        accounts.active = Some(local.id.clone());
        accounts.entries.push(local.clone());
        assert!(!accounts.has_game_account());
        accounts.entries.push(Account {
            id: "owner".into(),
            demo: false,
            ..local
        });
        assert!(accounts.has_game_account());
        accounts.entries.pop();
        assert!(!accounts.has_game_account());
    }

    #[test]
    fn profile_names_follow_game_rules() {
        assert!(valid_profile_name("Steve_01"));
        for name in ["ab", "x".repeat(17).as_str(), "zolw z", "żółw"] {
            assert!(!valid_profile_name(name), "{name}");
        }
    }
}
