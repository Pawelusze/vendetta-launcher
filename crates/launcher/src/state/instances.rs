use std::collections::HashMap;
use std::path::PathBuf;

use cobble_core::error::Result;
use cobble_core::game::catalog::{self, VersionCatalog};
use cobble_core::game::diagnose::CrashCause;
use cobble_core::game::loader::{Loader, LoaderKind};
use cobble_core::instances::library::ExportFormat;
use cobble_core::instances::library::Part;
use cobble_core::instances::{Hooks, Instance, InstanceStore};
use cobble_core::runner::TaskState;
use gpui::{App, Context};

use crate::i18n::{error_detail_message, tr, tr_fmt};
use crate::state::cooldown::Cooldowns;
use crate::state::notices::{NoticeAction, NoticeActionKind, UndoPayload};
use crate::state::store::AppStore;
use crate::state::task::{spawn_core, spawn_core_blocking};
use crate::state::ui::{CrashModal, IncompatibleModal, View};

pub struct InstancesState {
    pub list: Vec<Instance>,
    pub selected_id: Option<String>,
    pub catalog: Option<VersionCatalog>,
    catalog_loading: bool,
    pub tasks: HashMap<String, TaskState>,
    pub cooldowns: Cooldowns,
}

impl InstancesState {
    pub fn new(
        list: Vec<Instance>,
        selected_id: Option<String>,
        tasks: HashMap<String, TaskState>,
    ) -> Self {
        let selected_id = selected_id
            .filter(|id| list.iter().any(|i| &i.id == id))
            .or_else(|| list.first().map(|i| i.id.clone()));
        Self {
            list,
            selected_id,
            catalog: None,
            catalog_loading: false,
            tasks,
            cooldowns: Cooldowns::default(),
        }
    }

    pub fn ensure_catalog(&mut self, cx: &mut Context<Self>) {
        if self.catalog.is_some() || self.catalog_loading {
            return;
        }
        self.catalog_loading = true;
        spawn_core(
            cx,
            |core| async move { catalog::load(&core.http, &core.paths).await },
            |state, result, cx| {
                state.catalog_loading = false;
                match result {
                    Ok(catalog) => {
                        state.catalog = Some(catalog);
                        cx.notify();
                    }
                    Err(err) => {
                        let store = AppStore::of(cx);
                        let lang = store.lang(cx);
                        let text = error_detail_message(lang, err.code(), &err.to_string());
                        let retry = NoticeAction {
                            label: tr(lang, "common.retry").to_owned(),
                            kind: NoticeActionKind::RetryVersions,
                        };
                        store
                            .notices
                            .update(cx, |n, cx| n.show(text, Some(retry), cx));
                    }
                }
            },
        );
    }

    pub fn add(&mut self, created: Instance, cx: &mut Context<Self>) {
        self.list.retain(|i| i.id != created.id);
        self.list.insert(0, created);
        cx.notify();
    }

    pub fn replace(&mut self, updated: Instance, cx: &mut Context<Self>) {
        if let Some(slot) = self.list.iter_mut().find(|i| i.id == updated.id) {
            *slot = updated;
            cx.notify();
        }
    }

    pub fn add_and_select(&mut self, created: Instance, cx: &mut Context<Self>) {
        let id = created.id.clone();
        self.add(created, cx);
        self.select(id, cx);
    }

    fn name_of(&self, id: &str) -> Option<String> {
        self.list
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.name.clone())
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selected_id.as_deref() == Some(id)
    }

    pub fn selected(&self) -> Option<&Instance> {
        let id = self.selected_id.as_deref()?;
        self.list.iter().find(|i| i.id == id)
    }

    pub fn current_index(&self) -> usize {
        self.selected_id
            .as_deref()
            .and_then(|id| self.list.iter().position(|i| i.id == id))
            .unwrap_or(0)
    }

    pub fn task_of(&self, id: &str) -> TaskState {
        self.tasks.get(id).cloned().unwrap_or(TaskState::Idle)
    }

    pub fn is_busy(&self, id: &str) -> bool {
        matches!(
            self.tasks.get(id),
            Some(
                TaskState::Preparing
                    | TaskState::Downloading { .. }
                    | TaskState::Starting
                    | TaskState::Running { .. }
            )
        )
    }

    pub fn progress_of(&self, id: &str) -> Option<f32> {
        match self.tasks.get(id) {
            Some(TaskState::Downloading { done, total }) if *total > 0 => {
                Some((*done as f32 / *total as f32).clamp(0.0, 1.0))
            }
            _ => None,
        }
    }

    pub fn select(&mut self, id: String, cx: &mut Context<Self>) {
        if self.selected_id.as_deref() == Some(id.as_str()) {
            return;
        }
        if !self.list.iter().any(|i| i.id == id) {
            return;
        }
        self.selected_id = Some(id.clone());
        let bridge = AppStore::of(cx).bridge;
        let core = bridge.core.clone();
        bridge.runtime.spawn(async move {
            let _ = core.settings.select_instance(id);
        });
        cx.notify();
    }

    pub fn create(
        &mut self,
        name: String,
        game_version: String,
        loader: Option<LoaderKind>,
        on_done: impl FnOnce(bool, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        if !self.cooldowns.allow("create") {
            on_done(false, cx);
            return;
        }
        spawn_core(
            cx,
            |core| async move { core.create_instance(name, game_version, loader).await },
            |state, result, cx| {
                let created = result.map(|created| {
                    state.add_and_select(created, cx);
                    show_home(cx);
                });
                on_done(report_err(created, cx), cx);
            },
        );
    }

    pub fn duplicate(
        &mut self,
        id: String,
        name: String,
        parts: Vec<Part>,
        cx: &mut Context<Self>,
    ) {
        if !self.cooldowns.allow(format!("duplicate:{id}")) {
            return;
        }
        let store = AppStore::of(cx);
        store.ui.update(cx, |u, cx| {
            u.duplicating = None;
            cx.notify();
        });
        let source = self.name_of(&id).unwrap_or_else(|| name.clone());
        let progress = store.show_progress("notice.duplicating", &source, cx);
        spawn_core(
            cx,
            |core| async move { core.duplicate_instance(id, name, parts).await },
            move |state, result, cx| {
                store.notices.update(cx, |n, cx| n.dismiss_id(progress, cx));
                match result {
                    Ok(created) => {
                        let name = created.name.clone();
                        state.add_and_select(created, cx);
                        store.notify_success("notice.duplicated", &name, cx);
                    }
                    Err(err) => store.report(&err, cx),
                }
            },
        );
    }

    pub fn import_archive(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.cooldowns.allow(format!("import:{}", path.display())) {
            return;
        }
        let store = AppStore::of(cx);
        let progress = store.show_progress("notice.importing", "", cx);
        spawn_core(
            cx,
            |core| async move { core.import_instance(path).await },
            move |state, result, cx| {
                store.notices.update(cx, |n, cx| n.dismiss_id(progress, cx));
                match result {
                    Ok(created) => {
                        let name = created.name.clone();
                        state.add_and_select(created, cx);
                        show_home(cx);
                        store.notify_success("notice.imported", &name, cx);
                    }
                    Err(err) => store.report(&err, cx),
                }
            },
        );
    }

    pub fn rename(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let store = AppStore::of(cx);
        match store.bridge.core.instances.rename(&id, name) {
            Ok(updated) => self.replace(updated, cx),
            Err(err) => store.report(&err, cx),
        }
    }

    fn mutate_instance(
        &mut self,
        op: impl FnOnce(&InstanceStore) -> Result<Instance> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        spawn_core_blocking(
            cx,
            move |core| op(&core.instances),
            |state, result, cx| {
                report_err(result.map(|updated| state.replace(updated, cx)), cx);
            },
        );
    }

    pub fn set_memory(&mut self, id: String, megabytes: Option<u32>, cx: &mut Context<Self>) {
        self.mutate_instance(move |insts| insts.set_memory(&id, megabytes), cx);
    }

    pub fn set_look(
        &mut self,
        id: String,
        block: Option<String>,
        background: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.mutate_instance(move |insts| insts.set_look(&id, block, background), cx);
    }

    pub fn save_notes(&mut self, id: String, notes: String, cx: &mut Context<Self>) {
        self.mutate_instance(move |insts| insts.set_notes(&id, &notes), cx);
    }

    pub fn save_hooks(&mut self, id: String, hooks: Hooks, cx: &mut Context<Self>) {
        self.mutate_instance(move |insts| insts.set_hooks(&id, &hooks), cx);
    }

    pub fn change_versions(
        &mut self,
        id: String,
        game_version: String,
        loader: Option<Loader>,
        lwjgl: Option<String>,
        on_done: impl FnOnce(bool, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        spawn_core(
            cx,
            |core| async move { core.change_versions(id, game_version, loader, lwjgl).await },
            |state, result, cx| {
                let updated = result.map(|updated| state.replace(updated, cx));
                on_done(report_err(updated, cx), cx);
            },
        );
    }

    pub fn export(&mut self, id: String, format: ExportFormat, cx: &mut Context<Self>) {
        if !self.cooldowns.allow(format!("export:{id}")) {
            return;
        }
        let store = AppStore::of(cx);
        let name = self.name_of(&id).unwrap_or_else(|| id.clone());
        let progress = store.show_progress("notice.exporting", &name, cx);
        spawn_core(
            cx,
            |core| async move { core.export_instance(&id, format).await },
            move |_, result, cx| {
                store.notices.update(cx, |n, cx| n.dismiss_id(progress, cx));
                match result {
                    Ok(target) => {
                        cx.reveal_path(&target);
                        store.notify_success("notice.exported", &name, cx);
                    }
                    Err(err) => store.report(&err, cx),
                }
            },
        );
    }

    pub fn remove(&mut self, id: String, cx: &mut Context<Self>) {
        let target = id.clone();
        spawn_core(
            cx,
            |core| async move { core.stage_delete_instance(target).await },
            move |state, result, cx| {
                let store = AppStore::of(cx);
                match result {
                    Ok((removed, ticket)) => {
                        state.list.retain(|i| i.id != id);
                        if state.is_selected(&id) {
                            state.selected_id = state.list.first().map(|i| i.id.clone());
                        }
                        state.tasks.remove(&id);
                        store.ui.update(cx, |u, cx| {
                            u.drawer = false;
                            cx.notify();
                        });
                        store.notify_trashed(
                            &removed.name.clone(),
                            UndoPayload::Instance {
                                instance: Box::new(removed),
                                ticket,
                            },
                            cx,
                        );
                        cx.notify();
                    }
                    Err(err) => store.report(&err, cx),
                }
            },
        );
    }

    pub fn open_directory(&self, id: &str, cx: &App) {
        let core = &AppStore::of(cx).bridge.core;
        if core.instances.get(id).is_ok() {
            let dir = core.paths.game(id);
            let _ = std::fs::create_dir_all(&dir);
            cx.open_with_system(&dir);
        }
    }

    pub fn play(&mut self, id: String, cx: &mut Context<Self>) -> bool {
        self.play_mode(id, false, cx)
    }

    pub fn play_offline(&mut self, id: String, cx: &mut Context<Self>) -> bool {
        self.play_mode(id, true, cx)
    }

    fn play_mode(&mut self, id: String, offline: bool, cx: &mut Context<Self>) -> bool {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let (has_active, signing_in) = {
            let accs = store.accounts.read(cx);
            (accs.active().is_some(), accs.signing_in)
        };
        if !self.cooldowns.allow(format!("play:{id}")) || self.is_busy(&id) || signing_in {
            return false;
        }
        if !has_active {
            let inst_name = self.name_of(&id).unwrap_or_default();
            store.ui.update(cx, |u, cx| {
                u.profiles_open = true;
                u.pending_play_after_sign_in = Some(id.clone());
                cx.notify();
            });
            let hint = tr_fmt(lang, "notice.signInToLaunch", &[("name", &inst_name)]);
            store.notices.update(cx, |n, cx| n.show_info(hint, cx));
            return false;
        }
        store.notices.update(cx, |n, cx| n.dismiss(cx));
        let res = if offline {
            store.bridge.core.play_offline(id.clone())
        } else {
            store.bridge.core.play(id.clone())
        };
        if let Err(err) = res {
            self.handle_error(&id, err.code(), &err.to_string(), cx);
            false
        } else {
            true
        }
    }

    pub fn cancel(&self, id: &str, cx: &App) {
        AppStore::of(cx).bridge.core.tasks.cancel(id);
    }

    pub fn update_task(&mut self, instance_id: String, state: TaskState, cx: &mut Context<Self>) {
        let store = AppStore::of(cx);
        let refresh = matches!(
            state,
            TaskState::Idle | TaskState::Running { .. } | TaskState::Failed { .. }
        );
        if matches!(state, TaskState::Idle) {
            self.tasks.remove(&instance_id);
        } else {
            self.tasks.insert(instance_id.clone(), state.clone());
        }
        if refresh {
            let list = store.bridge.core.instances.list();
            self.tasks.retain(|k, _| list.iter().any(|i| &i.id == k));
            self.list = list;
        }
        if let TaskState::Failed { failure } = state {
            if failure.code == "incompatibleMods" {
                let names = failure
                    .detail
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                show_incompatible(instance_id, names, cx);
            } else if failure.code == "gameCrashed" {
                let exit_code = failure
                    .detail
                    .split_whitespace()
                    .last()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(-1);
                let diagnosis = store.bridge.core.diagnose_crash(&instance_id, exit_code);
                if let CrashCause::IncompatibleMods(names) = diagnosis.cause {
                    show_incompatible(instance_id, names, cx);
                } else {
                    let instance_name = self
                        .name_of(&instance_id)
                        .unwrap_or_else(|| instance_id.clone());
                    store.ui.update(cx, |u, cx| {
                        u.crash = Some(CrashModal {
                            instance_id,
                            instance_name,
                            diagnosis,
                        });
                        cx.notify();
                    });
                }
            } else {
                self.handle_error(&instance_id, failure.code, &failure.detail, cx);
            }
        }
    }

    fn handle_error(&self, instance_id: &str, code: &str, detail: &str, cx: &mut Context<Self>) {
        if code == "authCancelled" {
            return;
        }
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let msg = error_detail_message(lang, code, detail);
        let (primary, secondary) = match code {
            "authNotConfigured" | "invalidJavaPath" | "hookFailed" => (
                Some(NoticeAction {
                    label: tr(lang, "notice.settings").to_owned(),
                    kind: NoticeActionKind::OpenSettings,
                }),
                None,
            ),
            "sessionExpired" | "prismSessionExpired" | "notSignedIn" => (
                Some(NoticeAction {
                    label: tr(lang, "notice.signIn").to_owned(),
                    kind: NoticeActionKind::OpenProfiles,
                }),
                None,
            ),
            "rosettaRequired" => (
                Some(NoticeAction {
                    label: tr(lang, "notice.copyCommand").to_owned(),
                    kind: NoticeActionKind::CopyCommand(
                        "softwareupdate --install-rosetta".to_owned(),
                    ),
                }),
                None,
            ),
            "network" => (
                Some(NoticeAction {
                    label: tr(lang, "notice.playOffline").to_owned(),
                    kind: NoticeActionKind::PlayOffline(instance_id.to_owned()),
                }),
                Some(NoticeAction {
                    label: tr(lang, "notice.retry").to_owned(),
                    kind: NoticeActionKind::RetryPlay(instance_id.to_owned()),
                }),
            ),
            "gameCrashed" => (
                Some(NoticeAction {
                    label: tr(lang, "notice.openConsole").to_owned(),
                    kind: NoticeActionKind::OpenConsoleErrors(instance_id.to_owned()),
                }),
                Some(NoticeAction {
                    label: tr(lang, "notice.retry").to_owned(),
                    kind: NoticeActionKind::RetryPlay(instance_id.to_owned()),
                }),
            ),
            _ => (None, None),
        };
        store.notices.update(cx, |n, cx| {
            n.show_error_actions(msg, primary, secondary, cx);
        });
    }
}

fn report_err(result: Result<()>, cx: &mut App) -> bool {
    if let Err(err) = &result {
        AppStore::of(cx).report(err, cx);
    }
    result.is_ok()
}

fn show_home(cx: &mut App) {
    AppStore::of(cx).ui.update(cx, |u, cx| {
        u.set_view(View::Home);
        u.creating = false;
        cx.notify();
    });
}

fn show_incompatible(instance_id: String, names: Vec<String>, cx: &mut App) {
    AppStore::of(cx).ui.update(cx, |u, cx| {
        u.incompatible = Some(IncompatibleModal { instance_id, names });
        cx.notify();
    });
}
