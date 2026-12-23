use std::sync::Arc;

use cobble_core::error::Error;
use cobble_core::instances::Instance;
use cobble_core::settings::GlobalSettings;
use gpui::{App, Entity, Global};

use crate::i18n::{Language, error_detail_message, tr, tr_fmt};
use crate::render::surface::GlassFrameBus;
use crate::runtime::CoreBridge;
use crate::state::accounts::AccountsState;
use crate::state::console::{ConsoleState, OpenConsole};
use crate::state::content::ContentState;
use crate::state::instances::InstancesState;
use crate::state::notices::{NoticeState, UndoPayload};
use crate::state::settings::SettingsState;
use crate::state::ui::UiState;

pub type SaveCallback = Box<dyn FnOnce(bool, &mut App)>;

#[derive(Clone)]
pub struct AppStore {
    pub bridge: Arc<CoreBridge>,
    pub ui: Entity<UiState>,
    pub settings: Entity<SettingsState>,
    pub accounts: Entity<AccountsState>,
    pub instances: Entity<InstancesState>,
    pub content: Entity<ContentState>,
    pub notices: Entity<NoticeState>,
    pub console: Entity<ConsoleState>,
    pub glass: GlassFrameBus,
}

impl Global for AppStore {}

impl AppStore {
    pub fn of(cx: &App) -> Self {
        cx.global::<Self>().clone()
    }

    pub fn lang(&self, cx: &App) -> Language {
        self.settings.read(cx).language()
    }

    pub fn report(&self, err: &Error, cx: &mut App) {
        let text = error_detail_message(self.lang(cx), err.code(), &err.to_string());
        self.notices.update(cx, |n, cx| n.show(text, None, cx));
    }

    pub fn show_progress(&self, key: &str, name: &str, cx: &mut App) -> u64 {
        let text = tr_fmt(self.lang(cx), key, &[("name", name)]);
        self.notices.update(cx, |n, cx| n.show_progress(text, cx))
    }

    pub fn notify_success(&self, key: &str, name: &str, cx: &mut App) {
        let text = tr_fmt(self.lang(cx), key, &[("name", name)]);
        self.notices
            .update(cx, |n, cx| n.show_success(text, None, cx));
    }

    pub fn notify_trashed(&self, name: &str, payload: UndoPayload, cx: &mut App) {
        let lang = self.lang(cx);
        let text = tr_fmt(lang, "notice.trashed", &[("name", name)]);
        self.notices.update(cx, |n, cx| {
            n.show_undo(text, tr(lang, "notice.undo"), payload, cx)
        });
    }

    pub fn selected_instance(&self, cx: &App) -> Option<Instance> {
        self.instances.read(cx).selected().cloned()
    }

    pub fn open_console(&self, instance_id: String, cx: &mut App) {
        self.request_console(instance_id, false, cx);
    }

    pub fn open_console_errors(&self, instance_id: String, cx: &mut App) {
        self.request_console(instance_id, true, cx);
    }

    fn request_console(&self, instance_id: String, errors_only: bool, cx: &mut App) {
        self.console.update(cx, |_, cx| {
            cx.emit(OpenConsole {
                instance_id,
                errors_only,
            })
        });
    }

    pub fn install_content(
        &self,
        instance_id: String,
        project_id: String,
        version_id: Option<String>,
        cx: &mut App,
    ) {
        self.content.update(cx, |c, cx| {
            c.install(instance_id, project_id, version_id, cx)
        });
    }

    pub fn save_settings(&self, next: GlobalSettings, on_done: Option<SaveCallback>, cx: &mut App) {
        self.settings
            .update(cx, |settings, cx| settings.save(next, on_done, cx));
    }
}
