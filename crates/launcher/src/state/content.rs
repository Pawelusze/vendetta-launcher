use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use cobble_core::instances::{ContentItem, ContentKind, Instance};
use gpui::{App, Context};

use crate::state::cooldown::Cooldowns;
use crate::state::notices::UndoPayload;
use crate::state::store::AppStore;
use crate::state::task::{spawn_core, spawn_core_blocking};
use crate::state::ui::View;

pub type ImportCallback = Box<dyn FnOnce(usize, &mut App) + 'static>;

#[derive(Default)]
pub struct ContentState {
    pub items: Vec<ContentItem>,
    pub installing: Vec<String>,
    pub progress: HashMap<String, f32>,
    pending_toggles: HashMap<String, bool>,
    loaded_for: Option<String>,
    cooldowns: Cooldowns,
}

impl ContentState {
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.items.is_empty() || self.loaded_for.is_some() {
            self.items.clear();
            self.loaded_for = None;
            cx.notify();
        }
    }

    pub fn sync_for_drawer(&mut self, instance_id: Option<String>, cx: &mut Context<Self>) {
        let Some(id) = instance_id else {
            self.clear(cx);
            return;
        };
        if self.loaded_for.as_deref() == Some(id.as_str()) {
            return;
        }
        self.refresh(id, cx);
    }

    pub fn refresh(&mut self, instance_id: String, cx: &mut Context<Self>) {
        self.loaded_for = Some(instance_id.clone());
        let requested = instance_id.clone();
        spawn_core_blocking(
            cx,
            move |core| core.instances.content(&requested),
            move |state, result, cx| {
                let store = AppStore::of(cx);
                if !store.instances.read(cx).is_selected(&instance_id) {
                    return;
                }
                match result {
                    Ok(items) => {
                        state.items = items;
                        state.loaded_for = Some(instance_id);
                        cx.notify();
                    }
                    Err(err) => {
                        state.loaded_for = None;
                        store.report(&err, cx);
                    }
                }
            },
        );
    }

    fn reload_or_expire(&mut self, instance_id: String, cx: &mut Context<Self>) {
        let store = AppStore::of(cx);
        if store.ui.read(cx).drawer && store.instances.read(cx).is_selected(&instance_id) {
            self.refresh(instance_id, cx);
        } else {
            self.loaded_for = None;
        }
    }

    pub fn is_installing(&self, project_id: &str) -> bool {
        self.installing.iter().any(|id| id == project_id)
    }

    pub fn progress_of(&self, project_id: &str) -> Option<f32> {
        self.progress.get(project_id).copied()
    }

    pub fn report_progress(
        &mut self,
        project_id: String,
        done: u64,
        total: u64,
        cx: &mut Context<Self>,
    ) {
        if !self.is_installing(&project_id) || total == 0 {
            return;
        }
        let share = (done as f32 / total as f32).clamp(0.0, 1.0);
        self.progress.insert(project_id, share);
        cx.notify();
    }

    pub fn toggle(&mut self, instance_id: String, file: String, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter_mut().find(|i| i.file == file) else {
            return;
        };
        let writing = self.pending_toggles.contains_key(&file);
        if !writing {
            self.pending_toggles.insert(file.clone(), item.enabled);
        }
        item.enabled = !item.enabled;
        cx.notify();
        if !writing {
            self.flush_toggle(instance_id, file, cx);
        }
    }

    fn flush_toggle(&mut self, instance_id: String, file: String, cx: &mut Context<Self>) {
        let on_disk = self.pending_toggles.get(&file).copied();
        let wanted = self
            .items
            .iter()
            .find(|i| i.file == file)
            .map(|i| i.enabled);
        let (Some(on_disk), Some(wanted)) = (on_disk, wanted) else {
            self.pending_toggles.remove(&file);
            return;
        };
        if on_disk == wanted {
            self.pending_toggles.remove(&file);
            return;
        }
        let (id, name) = (instance_id.clone(), file.clone());
        spawn_core_blocking(
            cx,
            move |core| {
                core.tasks.ensure_idle(&id)?;
                core.instances.set_content_enabled(&id, &name, wanted)
            },
            move |state, result, cx| match result {
                Ok(()) => {
                    state.pending_toggles.insert(file.clone(), wanted);
                    state.flush_toggle(instance_id, file, cx);
                }
                Err(err) => {
                    state.pending_toggles.remove(&file);
                    if let Some(item) = state.items.iter_mut().find(|i| i.file == file) {
                        item.enabled = on_disk;
                    }
                    AppStore::of(cx).report(&err, cx);
                    cx.notify();
                }
            },
        );
    }

    pub fn remove(&mut self, instance_id: String, file: String, cx: &mut Context<Self>) {
        if !self.cooldowns.allow(format!("remove:{file}")) {
            return;
        }
        let label = self
            .items
            .iter()
            .find(|e| e.file == file)
            .map_or_else(|| file.clone(), |e| e.title.clone());
        let (id, name) = (instance_id.clone(), file.clone());
        spawn_core_blocking(
            cx,
            move |core| {
                core.tasks.ensure_idle(&id)?;
                core.instances.stage_remove_content(&id, &name)
            },
            move |state, result, cx| {
                let store = AppStore::of(cx);
                match result {
                    Ok((updated, record, ticket)) => {
                        store.instances.update(cx, |s, cx| s.replace(updated, cx));
                        state.items.retain(|entry| entry.file != file);
                        store.notify_trashed(
                            &label.clone(),
                            UndoPayload::Content {
                                instance_id,
                                label,
                                record,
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

    pub fn import_files(
        &mut self,
        target: Instance,
        paths: Vec<PathBuf>,
        on_done: Option<ImportCallback>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let id = target.id.clone();
        spawn_core_blocking(
            cx,
            move |core| {
                core.tasks.ensure_idle(&id)?;
                core.instances.import_files(&id, &paths)
            },
            move |state, result, cx| match result {
                Ok(count) => {
                    let selected = AppStore::of(cx).instances.read(cx).is_selected(&target.id);
                    if count > 0 && selected {
                        state.reload_or_expire(target.id, cx);
                    }
                    if let Some(on_done) = on_done {
                        on_done(count, cx);
                    }
                }
                Err(err) => AppStore::of(cx).report(&err, cx),
            },
        );
    }

    pub fn install(
        &mut self,
        target_id: String,
        project_id: String,
        version_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.cooldowns.allow(format!("install:{project_id}")) {
            return;
        }
        self.installing.push(project_id.clone());
        cx.notify();
        let project = project_id.clone();
        spawn_core(
            cx,
            |core| async move { core.install_content(target_id, project, version_id).await },
            move |state, result, cx| {
                state.finish_install(&project_id, cx);
                let store = AppStore::of(cx);
                match result {
                    Ok(updated) => {
                        let id = updated.id.clone();
                        store.instances.update(cx, |s, cx| s.replace(updated, cx));
                        state.reload_or_expire(id, cx);
                    }
                    Err(err) => store.report(&err, cx),
                }
            },
        );
    }

    fn finish_install(&mut self, project_id: &str, cx: &mut Context<Self>) {
        self.installing.retain(|id| id != project_id);
        self.progress.remove(project_id);
        cx.notify();
    }

    pub fn install_pack(&mut self, project_id: String, version_id: String, cx: &mut Context<Self>) {
        if !self.cooldowns.allow(format!("pack:{project_id}")) {
            return;
        }
        self.installing.push(project_id.clone());
        cx.notify();
        let project = project_id.clone();
        spawn_core(
            cx,
            |core| async move { core.runner.install_pack(&project, &version_id).await },
            move |state, result, cx| {
                state.finish_install(&project_id, cx);
                let store = AppStore::of(cx);
                match result {
                    Ok(created) => {
                        store
                            .instances
                            .update(cx, |s, cx| s.add_and_select(created, cx));
                        store.ui.update(cx, |u, cx| {
                            u.set_view(View::Home);
                            cx.notify();
                        });
                    }
                    Err(err) => store.report(&err, cx),
                }
            },
        );
    }

    pub fn update_one(
        &mut self,
        instance_id: String,
        file: String,
        version_id: String,
        on_done: impl FnOnce(bool, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        if !self.cooldowns.allow(format!("update:{file}")) {
            cx.defer(|cx| on_done(false, cx));
            return;
        }
        let id = instance_id.clone();
        spawn_core(
            cx,
            |core| async move { core.update_content(id, file, version_id).await },
            move |state, result, cx| {
                let store = AppStore::of(cx);
                let updated = result.is_ok();
                match result {
                    Ok(instance) => {
                        store.instances.update(cx, |s, cx| s.replace(instance, cx));
                        state.refresh(instance_id, cx);
                    }
                    Err(err) => store.report(&err, cx),
                }
                cx.defer(move |cx| on_done(updated, cx));
            },
        );
    }

    pub fn disable_incompatible_and_play(&mut self, cx: &mut Context<Self>) {
        let store = AppStore::of(cx);
        let report = store.ui.update(cx, |u, cx| {
            cx.notify();
            u.incompatible.take()
        });
        let Some(report) = report else {
            return;
        };
        let id = report.instance_id;
        store.instances.update(cx, |s, cx| s.select(id.clone(), cx));
        let wanted: HashSet<String> = report.names.iter().map(|n| n.to_lowercase()).collect();
        let target = id.clone();
        spawn_core_blocking(
            cx,
            move |core| {
                let disabled: HashSet<String> = core
                    .instances
                    .content(&target)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|item| {
                        item.kind == ContentKind::Mod
                            && item.enabled
                            && wanted.contains(&item.title.to_lowercase())
                            && core
                                .instances
                                .set_content_enabled(&target, &item.file, false)
                                .is_ok()
                    })
                    .map(|item| item.file)
                    .collect();
                Ok(disabled)
            },
            move |state, disabled, cx| {
                let disabled = disabled.unwrap_or_default();
                for item in &mut state.items {
                    item.enabled &= !disabled.contains(&item.file);
                }
                let started = store.instances.update(cx, |s, cx| {
                    s.cooldowns.reset(&format!("play:{id}"));
                    s.play(id.clone(), cx)
                });
                if started && store.settings.read(cx).current.open_console {
                    store.open_console(id, cx);
                }
                cx.notify();
            },
        );
    }
}
