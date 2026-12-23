use cobble_core::instances::{ContentItem, ContentKind};
use gpui::{Context, PathPromptOptions};

use super::ContentTabView;
use crate::i18n::tr;
use crate::state::store::AppStore;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GuardAction {
    Toggle,
    Remove,
}

pub(super) struct PendingGuard {
    pub(super) file: String,
    pub(super) names: Vec<String>,
    pub(super) action: GuardAction,
}

impl ContentTabView {
    pub(super) fn dependents_of(&self, item: &ContentItem, cx: &Context<Self>) -> Vec<String> {
        let Some(ref target) = item.project_id else {
            return Vec::new();
        };
        if item.kind != ContentKind::Mod {
            return Vec::new();
        }
        AppStore::of(cx)
            .content
            .read(cx)
            .items
            .iter()
            .filter(|other| {
                other.enabled
                    && other.project_id.as_deref().is_some_and(|pid| {
                        self.requirements
                            .get(pid)
                            .is_some_and(|deps| deps.iter().any(|d| d == target))
                    })
            })
            .map(|other| other.title.clone())
            .collect()
    }

    pub(super) fn guarded(
        &mut self,
        item: &ContentItem,
        action: GuardAction,
        cx: &mut Context<Self>,
    ) {
        self.pending_guard = None;
        let leaving = action == GuardAction::Remove || item.enabled;
        let names = if leaving {
            self.dependents_of(item, cx)
        } else {
            Vec::new()
        };
        if !names.is_empty() {
            self.pending_guard = Some(PendingGuard {
                file: item.file.clone(),
                names,
                action,
            });
            cx.notify();
        } else {
            self.run_action(item.file.clone(), action, cx);
        }
    }

    pub(super) fn run_action(&mut self, file: String, action: GuardAction, cx: &mut Context<Self>) {
        self.pending_guard = None;
        let inst_id = self.instance_id.clone();
        AppStore::of(cx).content.update(cx, |c, cx| match action {
            GuardAction::Toggle => c.toggle(inst_id, file, cx),
            GuardAction::Remove => c.remove(inst_id, file, cx),
        });
        cx.notify();
    }

    pub(super) fn update_items(&mut self, files: Vec<(String, String)>, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        let mut iter = files.into_iter();
        let Some((file, version_id)) = iter.next() else {
            return;
        };
        let rest: Vec<(String, String)> = iter.collect();
        self.updating.push(file.clone());
        cx.notify();

        let this_ent = cx.entity().clone();
        let file_done = file.clone();
        let inst_id = self.instance_id.clone();
        AppStore::of(cx).content.update(cx, |c, cx| {
            c.update_one(
                inst_id,
                file,
                version_id,
                move |ok, cx| {
                    this_ent.update(cx, |view, cx| {
                        view.updating.retain(|f| f != &file_done);
                        if ok {
                            view.updates.retain(|u| u.file != file_done);
                        }
                        if !rest.is_empty() {
                            view.update_items(rest, cx);
                        }
                        cx.notify();
                    });
                },
                cx,
            );
        });
    }

    pub(super) fn pick_import_files(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.current_instance(cx) else {
            return;
        };
        let s = AppStore::of(cx);
        let lang = s.lang(cx);
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr(lang, "content.importFilter").into()),
        });
        cx.spawn(async move |_this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let valid: Vec<_> = paths
                .into_iter()
                .filter(|p| {
                    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                        e.eq_ignore_ascii_case("jar") || e.eq_ignore_ascii_case("zip")
                    })
                })
                .collect();
            if valid.is_empty() {
                return;
            }
            s.content
                .update(cx, |c, cx| c.import_files(target, valid, None, cx));
        })
        .detach();
    }
}
