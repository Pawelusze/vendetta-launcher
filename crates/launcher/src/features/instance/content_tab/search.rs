use std::time::Duration;

use cobble_core::catalog::{self, ProjectKind, SearchPage, SearchQuery};
use cobble_core::instances::ContentKind;
use gpui::{Context, SharedString};

use super::filters::{category_label, kind_tag};
use super::{ContentTabView, UPDATE_DELAY_MS};
use crate::state::store::AppStore;

impl ContentTabView {
    pub(super) fn load_categories(&mut self, cx: &mut Context<Self>) {
        if let Some(tags) = catalog::cached_categories() {
            self.tags = tags;
            self.rebuild_category_options(cx);
            return;
        }
        let bridge = AppStore::of(cx).bridge;
        cx.spawn(async move |this, cx| {
            if let Ok(tags) = bridge.categories().await {
                let _ = this.update(cx, |view, cx| {
                    view.tags = tags;
                    view.rebuild_category_options(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn rebuild_category_options(&mut self, cx: &mut Context<Self>) {
        let lang = AppStore::of(cx).lang(cx);
        let kind_str = kind_tag(self.kind);
        let mut opts: Vec<(String, SharedString)> = self
            .tags
            .iter()
            .filter(|tag| {
                tag.project_type == kind_str
                    && (tag.header == "categories"
                        || (self.kind != ContentKind::Mod && tag.header == "features"))
            })
            .map(|tag| {
                let label = category_label(lang, &tag.name);
                (tag.name.clone(), SharedString::from(label))
            })
            .collect();
        opts.sort_by_key(|a| a.1.to_lowercase());
        self.category_picker
            .update(cx, |p, cx| p.set_options(opts, lang, cx));
    }

    pub(super) fn schedule_search(&mut self, offset: u32, delay_ms: u64, cx: &mut Context<Self>) {
        let Some(inst) = self.current_instance(cx) else {
            return;
        };
        self.search_gen += 1;
        let ticket = self.search_gen;
        if offset == 0 {
            self.settled = false;
        }
        let text = self.search_input.read(cx).value.trim().to_owned();
        let query = SearchQuery {
            text,
            kind: match self.kind {
                ContentKind::Mod => ProjectKind::Mod,
                ContentKind::Resourcepack => ProjectKind::Resourcepack,
                ContentKind::Shader => ProjectKind::Shader,
            },
            game_version: Some(inst.game_version),
            loader: inst.loader.map(|l| l.kind),
            sort: self.sort,
            offset,
            category: (!self.category.is_empty()).then(|| self.category.clone()),
            side: self.side,
        };
        if let Some(page) = catalog::cached_search(&query) {
            self._search_task = None;
            self.apply_page(page, offset, cx);
            self.searching = false;
            self.settled = true;
            cx.notify();
            return;
        }

        let bridge = AppStore::of(cx).bridge;
        self._search_task = Some(cx.spawn(async move |this, cx| {
            if delay_ms > 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(delay_ms))
                    .await;
            }
            if let Some(page) = catalog::cached_search(&query) {
                let _ = this.update(cx, |view, cx| {
                    if view.search_gen != ticket {
                        return;
                    }
                    view.apply_page(page, offset, cx);
                    view.searching = false;
                    view.settled = true;
                    cx.notify();
                });
                return;
            }
            let _ = this.update(cx, |view, cx| {
                if view.search_gen == ticket {
                    view.searching = true;
                    cx.notify();
                }
            });
            let res = bridge.search_projects(query).await;
            let _ = this.update(cx, |view, cx| {
                if view.search_gen != ticket {
                    return;
                }
                match res {
                    Ok(page) => {
                        view.apply_page(page, offset, cx);
                    }
                    _ => {
                        view.found.clear();
                        view.failed = true;
                    }
                }
                view.searching = false;
                view.settled = true;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn apply_page(&mut self, page: SearchPage, offset: u32, cx: &Context<Self>) {
        AppStore::of(cx).bridge.prefetch_media(&page.hits, 0);
        if offset == 0 {
            self.found = page.hits;
        } else {
            self.found.extend(page.hits);
        }
        self.total = page.total_hits;
        self.failed = false;
    }

    pub(super) fn on_content_changed(&mut self, cx: &mut Context<Self>) {
        let store = AppStore::of(cx);
        let items = &store.content.read(cx).items;
        let kind_count = items.iter().filter(|i| i.kind == self.kind).count();

        if self.kind == ContentKind::Mod {
            let mut proj_ids: Vec<&str> = items
                .iter()
                .filter(|i| i.kind == ContentKind::Mod)
                .filter_map(|i| i.project_id.as_deref())
                .collect();
            proj_ids.sort_unstable();
            let proj_key = proj_ids.join(",");

            if !proj_key.is_empty() && proj_key != self.last_project_key {
                self.last_project_key = proj_key;
                let bridge = store.bridge.clone();
                let inst_id = self.instance_id.clone();
                cx.spawn(async move |this, cx| {
                    if let Ok(reqs) = bridge.mod_requirements(inst_id).await {
                        let _ = this.update(cx, |view, cx| {
                            view.requirements = reqs;
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
        }

        if kind_count != self.last_items_len {
            self.last_items_len = kind_count;
            if kind_count == 0 {
                self._update_task = None;
                self.updates.clear();
            } else {
                let bridge = store.bridge;
                let inst_id = self.instance_id.clone();
                self._update_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(UPDATE_DELAY_MS))
                        .await;
                    if let Ok(found) = bridge.content_updates(inst_id).await {
                        let _ = this.update(cx, |view, cx| {
                            view.updates = found;
                            cx.notify();
                        });
                    }
                }));
            }
        }
    }
}
