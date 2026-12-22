use cobble_core::error::Result;
use cobble_core::instances::Instance;
use cobble_core::settings::{self, GlobalSettings, MemoryAdvice, Settings};
use gpui::Context;

use crate::i18n::{Language, error_detail_message};
use crate::state::store::AppStore;
use crate::state::task::spawn_core;

pub type SettingsDoneCallback = Box<dyn FnOnce(bool, &mut gpui::App) + 'static>;

pub struct SettingsState {
    pub current: Settings,
    pub memory_advice: MemoryAdvice,
    pub app_version: &'static str,
}

impl SettingsState {
    pub fn new(current: Settings) -> Self {
        Self {
            current,
            memory_advice: settings::memory_advice(),
            app_version: env!("CARGO_PKG_VERSION"),
        }
    }

    pub fn language(&self) -> Language {
        Language::from_code(&self.current.language)
    }

    pub fn memory_for(&self, instance: &Instance) -> u32 {
        instance
            .memory_override
            .unwrap_or_else(|| self.current.memory_for(instance.pack.is_some()))
    }

    pub fn replace(&mut self, next: Settings) {
        self.current = next;
    }

    pub fn set_language_preview(&mut self, code: &str, cx: &mut Context<Self>) {
        self.current.language = code.to_owned();
        cx.notify();
    }

    pub fn save(
        &mut self,
        next: GlobalSettings,
        on_done: Option<SettingsDoneCallback>,
        cx: &mut Context<Self>,
    ) {
        spawn_core(
            cx,
            |core| async move { core.save_settings(next).await },
            |state, result, cx| state.finish_save(result, on_done, cx),
        );
    }

    pub fn complete_setup(
        &mut self,
        on_done: Option<SettingsDoneCallback>,
        cx: &mut Context<Self>,
    ) {
        spawn_core(
            cx,
            |core| async move { core.complete_setup().await },
            |state, result, cx| state.finish_save(result, on_done, cx),
        );
    }

    fn finish_save(
        &mut self,
        result: Result<Settings>,
        on_done: Option<SettingsDoneCallback>,
        cx: &mut Context<Self>,
    ) {
        let saved = result.is_ok();
        match result {
            Ok(settings) => {
                self.current = settings;
                cx.notify();
            }
            Err(err) => {
                let text = error_detail_message(self.language(), err.code(), &err.to_string());
                AppStore::of(cx)
                    .notices
                    .update(cx, |n, cx| n.show(text, None, cx));
            }
        }
        if let Some(on_done) = on_done {
            on_done(saved, cx);
        }
    }
}
