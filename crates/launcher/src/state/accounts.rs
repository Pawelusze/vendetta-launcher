use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use cobble_core::auth::{Account, Accounts};
use cobble_core::error::Result;
use futures::channel::oneshot;
use gpui::{App, Context, RenderImage};

use crate::i18n::{error_detail_message, tr};
use crate::render::textures::{build_avatar_image, fetch_skin_rgba, skin_of};
use crate::state::cooldown::Cooldowns;
use crate::state::notices::{NoticeAction, NoticeActionKind};
use crate::state::store::AppStore;
use crate::state::task::{spawn_core, spawn_core_blocking};

pub struct AccountsState {
    pub list: Accounts,
    pub signing_in: bool,
    avatars: HashMap<String, Arc<RenderImage>>,
    loading: HashSet<String>,
    cooldowns: Cooldowns,
}

impl AccountsState {
    pub fn new(list: Accounts) -> Self {
        Self {
            list,
            signing_in: false,
            avatars: HashMap::new(),
            loading: HashSet::new(),
            cooldowns: Cooldowns::default(),
        }
    }

    pub fn active(&self) -> Option<&Account> {
        let id = self.list.active.as_deref()?;
        self.list.entries.iter().find(|entry| entry.id == id)
    }

    pub fn avatar_for(&self, account: &Account) -> Option<Arc<RenderImage>> {
        let key = skin_of(Some(account)).key;
        self.avatars.get(&key).cloned()
    }

    pub fn ensure_avatar(&mut self, account: &Account, cx: &mut Context<Self>) {
        let spec = skin_of(Some(account));
        if self.avatars.contains_key(&spec.key) || !self.loading.insert(spec.key.clone()) {
            return;
        }
        let bridge = AppStore::of(cx).bridge;
        let core = bridge.core.clone();
        let rt = bridge.runtime.clone();
        let key = spec.key.clone();
        cx.spawn(async move |this, cx| {
            let handle = rt.spawn(async move {
                let skin = fetch_skin_rgba(&core, &spec).await?;
                build_avatar_image(&skin)
            });
            let image = handle.await.ok().flatten();
            let _ = this.update(cx, |state, cx| {
                state.loading.remove(&key);
                if let Some(img) = image {
                    state.avatars.insert(key, img);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn ensure_all_avatars(&mut self, cx: &mut Context<Self>) {
        let entries = self.list.entries.clone();
        for acc in &entries {
            self.ensure_avatar(acc, cx);
        }
    }

    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        if !self.cooldowns.allow("signIn") || self.signing_in {
            return;
        }
        self.signing_in = true;
        cx.notify();
        let (url_tx, url_rx) = oneshot::channel::<String>();
        cx.spawn(async move |_, cx| {
            if let Ok(url) = url_rx.await {
                cx.update(|cx| cx.open_url(&url));
            }
        })
        .detach();
        spawn_core(
            cx,
            |core| async move {
                core.auth
                    .sign_in(|url| {
                        let _ = url_tx.send(url.to_owned());
                        Ok(())
                    })
                    .await
            },
            |state, result, cx| {
                state.signing_in = false;
                state.apply_result(result, cx);
            },
        );
    }

    pub fn cancel_sign_in(&self, cx: &App) {
        AppStore::of(cx).bridge.core.auth.cancel_sign_in();
    }

    pub fn import_prism(&mut self, cx: &mut Context<Self>) {
        if !self.cooldowns.allow("prism") {
            return;
        }
        spawn_core(
            cx,
            |core| async move { core.auth.import_prism().await },
            Self::apply_result,
        );
    }

    pub fn add_demo(&mut self, name: String, cx: &mut Context<Self>) {
        if !self.cooldowns.allow("demo") {
            return;
        }
        self.run_blocking(move |auth| auth.add_demo(&name), cx);
    }

    pub fn rename(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        self.run_blocking(move |auth| auth.rename(&id, name.trim()), cx);
    }

    pub fn select(&mut self, id: String, cx: &mut Context<Self>) {
        self.run_blocking(move |auth| auth.select(&id), cx);
    }

    pub fn sign_out(&mut self, id: String, cx: &mut Context<Self>) {
        spawn_core(
            cx,
            |core| async move { core.auth.sign_out(&id).await },
            Self::apply_result,
        );
    }

    fn run_blocking(
        &mut self,
        op: impl FnOnce(&cobble_core::auth::Auth) -> Result<Accounts> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        spawn_core_blocking(cx, move |core| op(&core.auth), Self::apply_result);
    }

    fn apply_result(&mut self, result: Result<Accounts>, cx: &mut Context<Self>) {
        cx.notify();
        let err = match result {
            Ok(accounts) => {
                self.list = accounts;
                self.ensure_all_avatars(cx);
                return;
            }
            Err(err) if err.code() == "authCancelled" => return,
            Err(err) => err,
        };
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let text = error_detail_message(lang, err.code(), &err.to_string());
        let action = match err.code() {
            "authNotConfigured" => Some(("notice.settings", NoticeActionKind::OpenSettings)),
            "sessionExpired" | "prismSessionExpired" => {
                Some(("notice.signIn", NoticeActionKind::OpenProfiles))
            }
            _ => None,
        }
        .map(|(key, kind)| NoticeAction {
            label: tr(lang, key).to_owned(),
            kind,
        });
        store.notices.update(cx, |n, cx| n.show(text, action, cx));
    }
}

pub fn is_valid_profile_name(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_minecraft_profile_names() {
        assert!(is_valid_profile_name("Steve_01"));
        assert!(is_valid_profile_name("abc"));
        assert!(!is_valid_profile_name("ab"));
        assert!(!is_valid_profile_name("too_long_profile_name"));
        assert!(!is_valid_profile_name("bad name"));
        assert!(!is_valid_profile_name("bad-name"));
    }
}
