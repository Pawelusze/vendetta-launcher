use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use cobble_core::catalog::{
    self, CategoryTag, ProjectKind, SearchHit, SearchPage, SearchQuery, SearchSort, Side, Update,
};
use cobble_core::instances::{ContentItem, ContentKind, Instance};
use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, PathPromptOptions, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder,
    px, rgba,
};

use crate::anim;
use crate::features::instance::category_picker::{CategoryChange, CategoryPicker};
use crate::features::instance::content_menu::{ContentMenuState, render_content_menu};
use crate::features::instance::icon::instance_icon_el;
use crate::features::instance::install_button::render_install_button;
use crate::i18n::{Language, tr, tr_fmt, tr_opt};
use crate::state::image_queue::ImageQueue;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView, sort_options};
use crate::ui::text_input::{TextInput, TextInputEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContentMode {
    Installed,
    Browse,
}

const SEARCH_DELAY_MS: u64 = 110;
const UPDATE_DELAY_MS: u64 = 400;
const IRIS_PROJECT: &str = "YL57xq9U";
const COLLAPSED: usize = 6;

fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_ascii() && haystack.is_ascii() {
        let nb = needle_lower.as_bytes();
        haystack
            .as_bytes()
            .windows(nb.len())
            .any(|w| w.eq_ignore_ascii_case(nb))
    } else {
        haystack.to_lowercase().contains(needle_lower)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuardAction {
    Toggle,
    Remove,
}

struct PendingGuard {
    file: String,
    names: Vec<String>,
    action: GuardAction,
}

pub struct ContentTabView {
    instance_id: String,
    kind: ContentKind,
    sort: SearchSort,
    side: Option<Side>,
    category: String,
    mode: ContentMode,
    mode_chosen: bool,
    mode_track: SegmentedTrack,
    search_input: Entity<TextInput>,
    sort_select: Entity<SelectView>,
    side_select: Entity<SelectView>,
    category_picker: Entity<CategoryPicker>,
    found: Vec<SearchHit>,
    total: u32,
    searching: bool,
    failed: bool,
    settled: bool,
    expanded: bool,
    tags: Vec<CategoryTag>,
    updates: Vec<Update>,
    updating: Vec<String>,
    requirements: HashMap<String, Vec<String>>,
    pending_guard: Option<PendingGuard>,
    item_menu: Option<ContentMenuState>,
    scroll_handle: ScrollHandle,
    selected_idx: Option<usize>,
    scroll_prefix: usize,
    images: ImageQueue,
    last_items_len: usize,
    last_project_key: String,
    search_gen: u64,
    spin_origin: Instant,
    _search_task: Option<Task<()>>,
    _update_task: Option<Task<()>>,
}

impl ContentTabView {
    pub fn new(
        instance_id: String,
        kind: ContentKind,
        sort: SearchSort,
        side: Option<Side>,
        cx: &mut Context<Self>,
    ) -> Self {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let placeholder_key = match kind {
            ContentKind::Mod => "content.searchMods",
            ContentKind::Shader => "content.searchShaders",
            ContentKind::Resourcepack => "content.searchPacks",
        };
        let search_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, placeholder_key), cx);
            inp.bare = true;
            inp.font_size = theme::SIZE_MD;
            inp
        });
        let sort_select = cx.new(|cx| {
            SelectView::new(
                "ct-sort",
                sort_key(sort),
                sort_options(lang),
                SelectStyle {
                    quiet: true,
                    bar: true,
                    ..SelectStyle::default()
                },
                cx,
            )
        });
        let side_select = cx.new(|cx| {
            SelectView::new(
                "ct-side",
                side_key(side),
                side_options(lang),
                SelectStyle {
                    quiet: true,
                    bar: true,
                    ..SelectStyle::default()
                },
                cx,
            )
        });
        let category_picker = cx.new(|_| CategoryPicker::new(lang));

        cx.subscribe(&search_input, |this, _, event, cx| match event {
            TextInputEvent::Change => {
                this.selected_idx = None;
                this.schedule_search(0, SEARCH_DELAY_MS, cx);
            }
            TextInputEvent::Submit => {
                this.activate_selected_or_first(cx);
            }
            _ => {}
        })
        .detach();
        cx.subscribe(&sort_select, |this, _, SelectChange(val), cx| {
            this.sort = parse_sort(val);
            this.schedule_search(0, 0, cx);
        })
        .detach();
        cx.subscribe(&side_select, |this, _, SelectChange(val), cx| {
            this.side = parse_side(val);
            this.schedule_search(0, 0, cx);
        })
        .detach();
        cx.subscribe(&category_picker, |this, _, CategoryChange(val), cx| {
            this.category = val.clone();
            this.schedule_search(0, 0, cx);
        })
        .detach();

        cx.observe(&store.content, |this, _, cx| {
            this.on_content_changed(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&store.instances, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&store.settings, |this, _, cx| {
            this.sync_locale(cx);
            cx.notify();
        })
        .detach();

        let mut view = Self {
            instance_id,
            kind,
            sort,
            side,
            category: String::new(),
            mode: ContentMode::Installed,
            mode_chosen: false,
            mode_track: SegmentedTrack::new(),
            search_input,
            sort_select,
            side_select,
            category_picker,
            found: Vec::new(),
            total: 0,
            searching: false,
            failed: false,
            settled: false,
            expanded: false,
            tags: Vec::new(),
            updates: Vec::new(),
            updating: Vec::new(),
            requirements: HashMap::new(),
            pending_guard: None,
            item_menu: None,
            scroll_handle: ScrollHandle::new(),
            selected_idx: None,
            scroll_prefix: 0,
            images: ImageQueue::new(32),
            last_items_len: usize::MAX,
            last_project_key: String::new(),
            search_gen: 0,
            spin_origin: Instant::now(),
            _search_task: None,
            _update_task: None,
        };
        view.load_categories(cx);
        view.schedule_search(0, 0, cx);
        view.on_content_changed(cx);
        view
    }

    pub fn sort(&self) -> SearchSort {
        self.sort
    }

    pub fn side(&self) -> Option<Side> {
        self.side
    }

    pub fn close_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        if self.item_menu.take().is_some() {
            cx.notify();
            return true;
        }
        if self.sort_select.update(cx, |s, cx| s.close(cx)) {
            return true;
        }
        if self.side_select.update(cx, |s, cx| s.close(cx)) {
            return true;
        }
        if self.category_picker.update(cx, |p, cx| p.close(cx)) {
            return true;
        }
        false
    }

    pub fn inject_typeahead(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.search_input.read(cx).is_focused(window) {
            return false;
        }
        self.search_input
            .update(cx, |inp, cx| inp.inject_text(text, window, cx));
        true
    }

    pub fn is_search_focused(&self, window: &Window, cx: &gpui::App) -> bool {
        self.search_input.read(cx).is_focused(window)
    }

    fn has_open_dropdown(&self, cx: &Context<Self>) -> bool {
        self.item_menu.is_some()
            || self.sort_select.read(cx).open
            || self.side_select.read(cx).open
            || self.category_picker.read(cx).open
    }

    fn visible_installed_list(&self, cx: &Context<Self>) -> Vec<ContentItem> {
        let needle = self.search_input.read(cx).value.trim().to_lowercase();
        let take_all = !needle.is_empty() || self.expanded;
        let items = &AppStore::of(cx).content.read(cx).items;
        let iter = items
            .iter()
            .filter(|i| {
                i.kind == self.kind && (needle.is_empty() || contains_ci(&i.title, &needle))
            })
            .cloned();
        if take_all {
            iter.collect()
        } else {
            iter.take(COLLAPSED).collect()
        }
    }

    fn available_hits(&self, cx: &Context<Self>) -> Vec<SearchHit> {
        let owned: HashSet<String> = AppStore::of(cx)
            .content
            .read(cx)
            .items
            .iter()
            .filter_map(|i| i.project_id.clone())
            .collect();
        self.found
            .iter()
            .filter(|h| !owned.contains(&h.project_id))
            .cloned()
            .collect()
    }

    fn activate_selected_or_first(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(instance) = self.current_instance(cx) else {
            return false;
        };
        let store = AppStore::of(cx);
        if store.instances.read(cx).is_busy(&instance.id) {
            return false;
        }
        match self.mode {
            ContentMode::Installed => {
                let list = self.visible_installed_list(cx);
                let idx = self.selected_idx.unwrap_or(0);
                if let Some(item) = list.get(idx) {
                    self.selected_idx = Some(idx);
                    self.guarded(item, GuardAction::Toggle, cx);
                    return true;
                }
            }
            ContentMode::Browse => {
                let hits = self.available_hits(cx);
                let idx = self.selected_idx.unwrap_or(0);
                if let Some(hit) = hits.get(idx) {
                    if store.content.read(cx).is_installing(&hit.project_id) {
                        return true;
                    }
                    self.selected_idx = Some(idx);
                    store.install_content(instance.id, hit.project_id.clone(), None, cx);
                    return true;
                }
            }
        }
        false
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.has_open_dropdown(cx) {
            return false;
        }
        let ks = &event.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            return false;
        }
        let search_focused = self.search_input.read(cx).is_focused(window);
        let len = match self.mode {
            ContentMode::Installed => self.visible_installed_list(cx).len(),
            ContentMode::Browse => self.available_hits(cx).len(),
        };

        match ks.key.as_str() {
            "down" => {
                if len == 0 {
                    return false;
                }
                let next = match self.selected_idx {
                    None => 0,
                    Some(i) => (i + 1).min(len - 1),
                };
                self.selected_idx = Some(next);
                self.scroll_handle.scroll_to_item(self.scroll_prefix + next);
                cx.notify();
                true
            }
            "up" => {
                if len == 0 {
                    return false;
                }
                let next = match self.selected_idx {
                    None => len - 1,
                    Some(i) => i.saturating_sub(1),
                };
                self.selected_idx = Some(next);
                self.scroll_handle.scroll_to_item(self.scroll_prefix + next);
                cx.notify();
                true
            }
            "enter" if !search_focused => self.activate_selected_or_first(cx),
            "space" if !search_focused => self.activate_selected_or_first(cx),
            "backspace" | "delete" if !search_focused && self.mode == ContentMode::Installed => {
                let Some(idx) = self.selected_idx else {
                    return false;
                };
                let Some(instance) = self.current_instance(cx) else {
                    return false;
                };
                if AppStore::of(cx).instances.read(cx).is_busy(&instance.id) {
                    return false;
                }
                let list = self.visible_installed_list(cx);
                if let Some(item) = list.get(idx) {
                    self.guarded(item, GuardAction::Remove, cx);
                    return true;
                }
                false
            }
            "tab" if !search_focused => {
                self.mode = match self.mode {
                    ContentMode::Installed => ContentMode::Browse,
                    ContentMode::Browse => ContentMode::Installed,
                };
                self.mode_chosen = true;
                self.expanded = true;
                self.selected_idx = None;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    fn sync_locale(&mut self, cx: &mut Context<Self>) {
        let lang = AppStore::of(cx).lang(cx);
        let placeholder_key = match self.kind {
            ContentKind::Mod => "content.searchMods",
            ContentKind::Shader => "content.searchShaders",
            ContentKind::Resourcepack => "content.searchPacks",
        };
        self.search_input
            .update(cx, |inp, _| inp.set_placeholder(tr(lang, placeholder_key)));
        self.sort_select
            .update(cx, |s, cx| s.set_options(sort_options(lang), cx));
        self.side_select
            .update(cx, |s, cx| s.set_options(side_options(lang), cx));
        self.rebuild_category_options(cx);
    }

    fn load_categories(&mut self, cx: &mut Context<Self>) {
        if let Some(tags) = catalog::cached_categories() {
            self.tags = tags;
            self.rebuild_category_options(cx);
            return;
        }
        let bridge = AppStore::of(cx).bridge;
        cx.spawn(async move |this, cx| {
            let core = bridge.core.clone();
            let loaded = bridge
                .runtime
                .spawn(async move { catalog::categories(&core.http).await })
                .await
                .ok()
                .and_then(|r| r.ok());
            if let Some(tags) = loaded {
                let _ = this.update(cx, |view, cx| {
                    view.tags = tags;
                    view.rebuild_category_options(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn rebuild_category_options(&mut self, cx: &mut Context<Self>) {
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

    fn current_instance(&self, cx: &Context<Self>) -> Option<Instance> {
        AppStore::of(cx)
            .instances
            .read(cx)
            .list
            .iter()
            .find(|i| i.id == self.instance_id)
            .cloned()
    }

    fn schedule_search(&mut self, offset: u32, delay_ms: u64, cx: &mut Context<Self>) {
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
            let core = bridge.core.clone();
            let res = bridge
                .runtime
                .spawn(async move { catalog::search(&core.http, &query).await })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.search_gen != ticket {
                    return;
                }
                match res {
                    Ok(Ok(page)) => {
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

    fn apply_page(&mut self, page: SearchPage, offset: u32, cx: &Context<Self>) {
        let bridge = AppStore::of(cx).bridge;
        crate::render::textures::prefetch_hits_media(
            &bridge.runtime,
            bridge.core.clone(),
            &page.hits,
            0,
        );
        if offset == 0 {
            self.found = page.hits;
        } else {
            self.found.extend(page.hits);
        }
        self.total = page.total_hits;
        self.failed = false;
    }

    fn on_content_changed(&mut self, cx: &mut Context<Self>) {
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
                    let core = bridge.core.clone();
                    let res = bridge
                        .runtime
                        .spawn(async move {
                            let target = core.instances.get(&inst_id)?;
                            catalog::requirements(&core.http, &target).await
                        })
                        .await;
                    if let Ok(Ok(reqs)) = res {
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
                    let core = bridge.core.clone();
                    let res = bridge
                        .runtime
                        .spawn(async move {
                            let target = core.instances.get(&inst_id)?;
                            catalog::updates(&core.http, &core.paths, &target).await
                        })
                        .await;
                    if let Ok(Ok(found)) = res {
                        let _ = this.update(cx, |view, cx| {
                            view.updates = found;
                            cx.notify();
                        });
                    }
                }));
            }
        }
    }

    fn dependents_of(&self, item: &ContentItem, cx: &Context<Self>) -> Vec<String> {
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

    fn guarded(&mut self, item: &ContentItem, action: GuardAction, cx: &mut Context<Self>) {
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

    fn run_action(&mut self, file: String, action: GuardAction, cx: &mut Context<Self>) {
        self.pending_guard = None;
        let inst_id = self.instance_id.clone();
        AppStore::of(cx).content.update(cx, |c, cx| match action {
            GuardAction::Toggle => c.toggle(inst_id, file, cx),
            GuardAction::Remove => c.remove(inst_id, file, cx),
        });
        cx.notify();
    }

    fn update_items(&mut self, files: Vec<(String, String)>, cx: &mut Context<Self>) {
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

    fn pick_import_files(&mut self, cx: &mut Context<Self>) {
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

impl Render for ContentTabView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(instance) = self.current_instance(cx) else {
            return div().into_any_element();
        };
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let locked = store.instances.read(cx).is_busy(&instance.id);
        let needle = self.search_input.read(cx).value.trim().to_lowercase();

        let (kind_installed_count, installing_iris, has_iris) = {
            let c = store.content.read(cx);
            let mut kind_count = 0usize;
            let mut has_iris = false;
            for item in &c.items {
                if item.project_id.as_deref() == Some(IRIS_PROJECT) {
                    has_iris = true;
                }
                if item.kind == self.kind {
                    kind_count += 1;
                }
            }
            (kind_count, c.is_installing(IRIS_PROJECT), has_iris)
        };

        if !self.mode_chosen {
            self.mode = if kind_installed_count == 0 {
                ContentMode::Browse
            } else {
                ContentMode::Installed
            };
        }
        let mode = self.mode;

        let (installed_count, visible_installed, available) = {
            let c = store.content.read(cx);
            if mode == ContentMode::Installed {
                let mut matched_count = 0usize;
                let mut visible = Vec::new();
                let take_all = !needle.is_empty() || self.expanded;
                for item in &c.items {
                    if item.kind == self.kind
                        && (needle.is_empty() || contains_ci(&item.title, &needle))
                    {
                        matched_count += 1;
                        if take_all || visible.len() < COLLAPSED {
                            visible.push(item.clone());
                        }
                    }
                }
                (matched_count, visible, Vec::new())
            } else {
                let owned: HashSet<&str> = c
                    .items
                    .iter()
                    .filter_map(|i| i.project_id.as_deref())
                    .collect();
                let available: Vec<SearchHit> = self
                    .found
                    .iter()
                    .filter(|h| !owned.contains(h.project_id.as_str()))
                    .cloned()
                    .collect();
                (0, Vec::new(), available)
            }
        };
        let hidden_count = installed_count.saturating_sub(visible_installed.len());

        let needs_iris = self.kind == ContentKind::Shader
            && instance.loader.as_ref().is_some_and(|l| {
                matches!(
                    l.kind,
                    cobble_core::game::loader::LoaderKind::Fabric
                        | cobble_core::game::loader::LoaderKind::Quilt
                        | cobble_core::game::loader::LoaderKind::Neoforge
                )
            })
            && !has_iris;

        // Kick off icon loading only for the active mode.
        if mode == ContentMode::Installed {
            for item in &visible_installed {
                self.images
                    .ensure_icon(&item.file, item.icon.as_deref(), cx);
            }
        } else {
            for hit in &available {
                self.images
                    .ensure_icon(&hit.project_id, hit.icon_url.as_deref(), cx);
            }
        }

        let update_map: HashMap<&str, &Update> = if mode == ContentMode::Installed {
            self.updates.iter().map(|u| (u.file.as_str(), u)).collect()
        } else {
            HashMap::new()
        };
        let kind_updates: Vec<(String, String)> =
            if mode == ContentMode::Installed && !update_map.is_empty() {
                store
                    .content
                    .read(cx)
                    .items
                    .iter()
                    .filter(|i| {
                        i.kind == self.kind && (needle.is_empty() || contains_ci(&i.title, &needle))
                    })
                    .filter_map(|i| {
                        update_map
                            .get(i.file.as_str())
                            .map(|u| (i.file.clone(), u.version_id.clone()))
                    })
                    .collect()
            } else {
                Vec::new()
            };

        // Command bar
        let search_focused = self.search_input.read(cx).is_focused(window);
        let command_bar = div()
            .w_full()
            .h(px(40.0))
            .mb(px(10.0))
            .pl(px(13.0))
            .pr(px(6.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(theme::r_m())
            .bg(if search_focused {
                rgba(0xffffff0e)
            } else {
                rgba(0xffffff09)
            })
            .border_1()
            .border_color(if search_focused {
                theme::edge_focus()
            } else {
                theme::edge()
            })
            .child(
                div()
                    .flex_none()
                    .text_color(if search_focused {
                        theme::soft()
                    } else {
                        theme::faint()
                    })
                    .child(icon("icons/search.svg", px(15.0))),
            )
            .child(div().flex_1().min_w_0().child(self.search_input.clone()))
            .when(!needle.is_empty(), |bar| {
                bar.child(
                    div()
                        .id("ct-clear-q")
                        .size(px(24.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme::r_pill())
                        .text_color(theme::muted())
                        .hover(|s| s.bg(rgba(0xffffff16)).text_color(theme::text()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.search_input
                                .update(cx, |inp, cx| inp.set_value("", false, cx));
                            this.selected_idx = None;
                            this.schedule_search(0, 0, cx);
                        }))
                        .child(icon("icons/close.svg", px(10.0))),
                )
            })
            .when(mode == ContentMode::Browse, |bar| {
                let has_categories = !self.category_picker.read(cx).options.is_empty();
                bar.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .pl(px(8.0))
                        .border_l_1()
                        .border_color(theme::edge())
                        .when(has_categories, |el| {
                            el.child(self.category_picker.clone())
                                .child(div().w(px(1.0)).h(px(12.0)).mx(px(2.0)).bg(theme::edge()))
                        })
                        .child(self.sort_select.clone())
                        .when(self.kind == ContentKind::Mod, |el| {
                            el.child(div().w(px(1.0)).h(px(12.0)).mx(px(2.0)).bg(theme::edge()))
                                .child(self.side_select.clone())
                        }),
                )
            });

        let active_len = match mode {
            ContentMode::Installed => visible_installed.len(),
            ContentMode::Browse => available.len(),
        };
        if let Some(sel) = self.selected_idx
            && (active_len == 0 || sel >= active_len)
        {
            self.selected_idx = active_len.checked_sub(1);
        }

        let mut installed_rows: Vec<AnyElement> = Vec::new();
        for (idx, item) in visible_installed.iter().enumerate() {
            let upd = update_map.get(item.file.as_str()).copied();
            let row_ctx = RowContext {
                locked,
                selected: mode == ContentMode::Installed && self.selected_idx == Some(idx),
                lang,
            };
            installed_rows.push(self.render_installed_row(idx, item, upd, row_ctx, cx));
            if let Some(ref guard) = self.pending_guard
                && guard.file == item.file
            {
                installed_rows.push(render_guard_banner(idx, guard, lang, cx.entity()));
            }
        }

        let hit_rows: Vec<AnyElement> = available
            .iter()
            .enumerate()
            .map(|(idx, hit)| {
                let row_ctx = RowContext {
                    locked,
                    selected: mode == ContentMode::Browse && self.selected_idx == Some(idx),
                    lang,
                };
                self.render_browse_row(idx, hit, &instance.id, row_ctx, window, cx)
            })
            .collect();

        let skeleton_rows = if mode == ContentMode::Browse && !self.settled && available.is_empty()
        {
            render_skeleton_rows(self.spin_origin, window)
        } else {
            Vec::new()
        };

        // Empty / Offline state
        let empty_el = if mode == ContentMode::Browse
            && self.settled
            && !self.searching
            && available.is_empty()
        {
            if self.failed {
                let this_retry = cx.entity().clone();
                let retry_btn = Button::outline("ct-retry", tr(lang, "common.retry"))
                    .small()
                    .on_click(move |_, cx| {
                        this_retry.update(cx, |v, cx| v.schedule_search(0, 0, cx));
                    });
                Some(empty_state(
                    EmptyIcon::Offline,
                    tr(lang, "empty.offline"),
                    tr(lang, "empty.offlineHint"),
                    true,
                    Some(retry_btn),
                ))
            } else {
                let not_found_key = match self.kind {
                    ContentKind::Mod => "empty.mods",
                    ContentKind::Shader => "empty.shaders",
                    ContentKind::Resourcepack => "empty.resourcepacks",
                };
                let has_filter =
                    !needle.is_empty() || !self.category.is_empty() || self.side.is_some();
                let clear_btn = has_filter.then(|| {
                    let this_clear = cx.entity().clone();
                    Button::outline("ct-clear-empty", tr(lang, "content.clearSearch"))
                        .small()
                        .on_click(move |_, cx| {
                            this_clear.update(cx, |v, cx| {
                                v.search_input
                                    .update(cx, |i, cx| i.set_value("", false, cx));
                                v.category.clear();
                                v.side = None;
                                v.side_select.update(cx, |s, cx| s.set_value("", cx));
                                v.category_picker.update(cx, |p, cx| {
                                    p.value.clear();
                                    cx.notify();
                                });
                                v.selected_idx = None;
                                v.schedule_search(0, 0, cx);
                            });
                        })
                });
                Some(empty_state(
                    EmptyIcon::Search,
                    tr(lang, not_found_key),
                    tr(lang, "empty.searchHint"),
                    true,
                    clear_btn,
                ))
            }
        } else {
            None
        };

        // Context menu
        let menu_el = self.item_menu.as_ref().map(|menu| {
            let item_t = menu.item.clone();
            let item_r = menu.item.clone();
            let this_t = cx.entity().clone();
            let this_r = cx.entity().clone();
            let this_arm = cx.entity().clone();
            let this_close = cx.entity().clone();
            render_content_menu(
                menu,
                instance.id.clone(),
                locked,
                lang,
                window,
                move |_, cx| {
                    this_t.update(cx, |v, cx| v.guarded(&item_t, GuardAction::Toggle, cx));
                },
                move |_, cx| {
                    this_r.update(cx, |v, cx| v.guarded(&item_r, GuardAction::Remove, cx));
                },
                move |_, cx| {
                    this_arm.update(cx, |v, cx| {
                        if let Some(ref mut m) = v.item_menu {
                            m.armed = true;
                            cx.notify();
                        }
                    });
                },
                move |_, cx| {
                    this_close.update(cx, |v, cx| {
                        v.item_menu = None;
                        cx.notify();
                    });
                },
            )
        });

        let has_more = mode == ContentMode::Browse
            && (self.found.len() as u32) < self.total
            && !self.found.is_empty();
        let next_offset = self.found.len() as u32;
        let kind_str = kind_tag(self.kind);

        let iris_btn = if needs_iris {
            let inst_id = instance.id.clone();
            Some(
                div()
                    .w_full()
                    .min_h(px(46.0))
                    .py(px(5.0))
                    .flex()
                    .items_center()
                    .gap(px(11.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text())
                            .child(tr(lang, "drawer.needIris")),
                    )
                    .child(
                        Button::primary(
                            "ct-iris",
                            if installing_iris {
                                tr(lang, "common.installing")
                            } else {
                                tr(lang, "common.install")
                            },
                        )
                        .disabled(locked || installing_iris)
                        .on_click(move |_, cx| {
                            AppStore::of(cx).install_content(
                                inst_id.clone(),
                                IRIS_PROJECT.to_owned(),
                                None,
                                cx,
                            );
                        }),
                    ),
            )
        } else {
            None
        };

        let update_all_btn = if !kind_updates.is_empty() {
            let label = format!("{} ({})", tr(lang, "updates.all"), kind_updates.len());
            let pairs = kind_updates.clone();
            let this_ent = cx.entity().clone();
            Some(
                Button::primary("ct-upd-all", label)
                    .small()
                    .disabled(locked || !self.updating.is_empty())
                    .on_click(move |_, cx| {
                        this_ent.update(cx, |v, cx| v.update_items(pairs.clone(), cx));
                    }),
            )
        } else {
            None
        };

        let this_mode = cx.entity().clone();
        let installed_label = if kind_installed_count == 0 {
            tr(lang, "content.tabInstalled").to_owned()
        } else {
            format!(
                "{} ({})",
                tr(lang, "content.tabInstalled"),
                kind_installed_count
            )
        };
        let mode_bar = div()
            .flex_none()
            .mb(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(segmented(
                "ct-mode",
                self.mode_track.clone(),
                mode,
                vec![
                    SegmentedOption {
                        value: ContentMode::Installed,
                        label: installed_label.into(),
                    },
                    SegmentedOption {
                        value: ContentMode::Browse,
                        label: tr(lang, "content.tabBrowse").into(),
                    },
                ],
                SegmentedStyle {
                    small: true,
                    plain: false,
                    ..SegmentedStyle::default()
                },
                move |next, _, cx| {
                    this_mode.update(cx, |v, cx| {
                        v.mode = next;
                        v.mode_chosen = true;
                        v.expanded = true;
                        v.selected_idx = None;
                        cx.notify();
                    });
                },
            ))
            .when(mode == ContentMode::Installed, |el| {
                el.children(update_all_btn)
            });

        let this_to_browse = cx.entity().clone();
        let installed_empty =
            (mode == ContentMode::Installed && kind_installed_count == 0).then(|| {
                empty_state(
                    EmptyIcon::Package,
                    tr(lang, "empty.installed"),
                    tr(lang, "empty.browseHint"),
                    true,
                    Some(
                        Button::primary("ct-go-browse", tr(lang, "content.tabBrowse"))
                            .small()
                            .on_click(move |_, cx| {
                                this_to_browse.update(cx, |v, cx| {
                                    v.mode = ContentMode::Browse;
                                    v.mode_chosen = true;
                                    v.selected_idx = None;
                                    cx.notify();
                                });
                            }),
                    ),
                )
            });

        let this_search_browse = cx.entity().clone();
        let installed_no_match = (mode == ContentMode::Installed
            && kind_installed_count > 0
            && installed_rows.is_empty())
        .then(|| {
            empty_state(
                EmptyIcon::Search,
                tr(lang, "empty.installedSearchHint"),
                tr(lang, "empty.nameHint"),
                true,
                Some(
                    Button::outline("ct-search-in-browse", tr(lang, "content.searchInBrowse"))
                        .small()
                        .on_click(move |_, cx| {
                            this_search_browse.update(cx, |v, cx| {
                                v.mode = ContentMode::Browse;
                                v.mode_chosen = true;
                                v.selected_idx = None;
                                v.schedule_search(0, 0, cx);
                            });
                        }),
                ),
            )
        });

        let mut prefix = 0usize;
        if locked {
            prefix += 1;
        }
        if iris_btn.is_some() {
            prefix += 1;
        }
        if installed_empty.is_some() {
            prefix += 1;
        }
        if installed_no_match.is_some() {
            prefix += 1;
        }
        self.scroll_prefix = prefix;

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(mode_bar)
            .child(command_bar)
            .child(
                div()
                    .id("ct-scroll")
                    .track_scroll(&self.scroll_handle)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pr(px(4.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .when(locked, |el| {
                        el.child(
                            div()
                                .my(px(6.0))
                                .text_color(theme::warning())
                                .text_size(px(theme::SIZE_SM))
                                .child(tr(lang, "drawer.locked")),
                        )
                    })
                    .children(iris_btn)
                    .children(installed_empty)
                    .children(installed_no_match)
                    .when(mode == ContentMode::Installed, |el| {
                        el.children(installed_rows)
                    })
                    .when(mode == ContentMode::Browse, |el| el.children(hit_rows))
                    .when(mode == ContentMode::Installed && hidden_count > 0, |sec| {
                        sec.child(
                            div()
                                .id("ct-show-all")
                                .mt(px(14.0))
                                .mb(px(6.0))
                                .flex()
                                .justify_center()
                                .text_color(theme::text())
                                .font_weight(FontWeight::MEDIUM)
                                .hover(|s| s.underline())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.expanded = true;
                                    cx.notify();
                                }))
                                .child(tr_fmt(
                                    lang,
                                    "content.showAll",
                                    &[("count", &installed_count.to_string())],
                                )),
                        )
                    })
                    .when(has_more, |sec| {
                        let searching = self.searching;
                        sec.child(
                            div()
                                .id("ct-more")
                                .mt(px(14.0))
                                .mb(px(6.0))
                                .flex()
                                .justify_center()
                                .text_color(if searching {
                                    theme::faint()
                                } else {
                                    theme::text()
                                })
                                .font_weight(FontWeight::MEDIUM)
                                .when(!searching, |d| {
                                    d.hover(|s| s.underline()).on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.schedule_search(next_offset, 0, cx);
                                        },
                                    ))
                                })
                                .child(tr(lang, "drawer.more")),
                        )
                    })
                    .children(skeleton_rows)
                    .children(empty_el)
                    .child(
                        div()
                            .mt(px(4.0))
                            .mb(px(8.0))
                            .mx(px(2.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .text_color(theme::muted())
                            .text_size(px(theme::SIZE_SM))
                            .line_height(px(theme::SIZE_SM * 1.5))
                            .child(tr(lang, "content.sourceLead"))
                            .child(
                                div()
                                    .id("ct-cf")
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .underline()
                                    .on_click(move |_, _, cx| {
                                        if let Ok(url) =
                                            cobble_core::links::curseforge_search_url(kind_str)
                                        {
                                            cx.open_url(&url);
                                        }
                                    })
                                    .child("CurseForge"),
                            )
                            .child(tr(lang, "content.sourceMiddle"))
                            .child(
                                div()
                                    .id("ct-import")
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if locked {
                                        theme::faint()
                                    } else {
                                        theme::text()
                                    })
                                    .underline()
                                    .when(!locked, |d| {
                                        d.on_click(cx.listener(|this, _, _, cx| {
                                            this.pick_import_files(cx);
                                        }))
                                    })
                                    .child(tr(lang, "content.sourceImport")),
                            )
                            .child(tr(lang, "content.sourceTail")),
                    ),
            )
            .children(menu_el)
            .into_any_element()
    }
}

#[derive(Clone, Copy)]
struct RowContext {
    locked: bool,
    selected: bool,
    lang: Language,
}

impl ContentTabView {
    fn render_installed_row(
        &self,
        idx: usize,
        item: &ContentItem,
        update: Option<&Update>,
        row_ctx: RowContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let RowContext {
            locked,
            selected,
            lang,
        } = row_ctx;
        let is_updating = self.updating.contains(&item.file);
        let disabled = !item.enabled;
        let item_menu = item.clone();
        let item_toggle = item.clone();
        let item_remove = item.clone();

        let mut row = content_row_shell(("inst-item", idx), selected)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.item_menu = Some(ContentMenuState {
                        item: item_menu.clone(),
                        position: ev.position,
                        armed: false,
                    });
                    cx.notify();
                }),
            )
            .child(
                div()
                    .when(disabled, |el| el.opacity(0.42))
                    .child(instance_icon_el(&item.file, item.icon.as_deref(), 34.0)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(disabled, |el| el.opacity(0.42))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text())
                            .truncate()
                            .child(item.title.clone()),
                    ),
            );

        if let Some(upd) = update {
            let pair = (item.file.clone(), upd.version_id.clone());
            let view = cx.entity().clone();
            row = row.child(
                Button::outline(("upd-one", idx), tr(lang, "updates.one"))
                    .small()
                    .disabled(locked || is_updating)
                    .on_click(move |_, cx| {
                        view.update(cx, |v, cx| v.update_items(vec![pair.clone()], cx));
                    }),
            );
        }

        let knob_left = if item.enabled { 16.0 } else { 2.0 };
        let mut toggle_switch = div()
            .id(("ct-sw", idx))
            .relative()
            .w(px(34.0))
            .h(px(20.0))
            .flex_none()
            .rounded(px(6.0))
            .bg(if item.enabled {
                theme::accent()
            } else {
                rgba(0xffffff29).into()
            })
            .when(locked, |el| el.opacity(0.45))
            .child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .left(px(knob_left))
                    .size(px(16.0))
                    .rounded(px(4.0))
                    .bg(if item.enabled {
                        theme::on_accent()
                    } else {
                        theme::text()
                    }),
            );
        if !locked {
            toggle_switch = toggle_switch.on_click(cx.listener(move |this, _, _, cx| {
                this.guarded(&item_toggle, GuardAction::Toggle, cx);
            }));
        }

        let mut remove_btn = div()
            .id(("ct-rem", idx))
            .size(px(30.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::r_s())
            .text_color(theme::faint())
            .when(locked, |el| el.opacity(0.4))
            .when(!locked, |el| {
                el.hover(|s| s.bg(rgba(0xf8717124)).text_color(theme::danger()))
            })
            .child(icon("icons/close.svg", px(12.5)));
        if !locked {
            remove_btn = remove_btn.on_click(cx.listener(move |this, _, _, cx| {
                this.guarded(&item_remove, GuardAction::Remove, cx);
            }));
        }

        row.child(toggle_switch)
            .child(remove_btn)
            .into_any_element()
    }

    fn render_browse_row(
        &self,
        idx: usize,
        hit: &SearchHit,
        instance_id: &str,
        row_ctx: RowContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let RowContext {
            locked,
            selected,
            lang,
        } = row_ctx;
        let store = AppStore::of(cx);
        let tag = (self.kind == ContentKind::Mod)
            .then(|| side_tag(hit))
            .flatten();
        let busy = store.content.read(cx).is_installing(&hit.project_id);
        let progress = store.content.read(cx).progress_of(&hit.project_id);
        let project_id = hit.project_id.clone();
        let target_id = instance_id.to_owned();

        content_row_shell(("ct-hit", idx), selected)
            .child(instance_icon_el(
                &hit.project_id,
                hit.icon_url.as_deref(),
                34.0,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text())
                                    .truncate()
                                    .child(hit.title.clone()),
                            )
                            .when_some(tag, |el, key| {
                                el.child(
                                    div()
                                        .flex_none()
                                        .px(px(7.0))
                                        .py(px(1.0))
                                        .rounded(theme::r_pill())
                                        .bg(theme::raised())
                                        .border_1()
                                        .border_color(theme::edge())
                                        .text_color(theme::muted())
                                        .text_size(px(theme::SIZE_XS))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(tr(lang, key)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_color(theme::muted())
                            .text_size(px(theme::SIZE_SM))
                            .truncate()
                            .child(single_line(&hit.description)),
                    ),
            )
            .child(render_install_button(
                ("ct-add", idx),
                busy,
                progress,
                locked,
                self.spin_origin,
                window,
                move |_, cx| {
                    AppStore::of(cx).install_content(
                        target_id.clone(),
                        project_id.clone(),
                        None,
                        cx,
                    );
                },
            ))
            .into_any_element()
    }
}

fn render_guard_banner(
    idx: usize,
    guard: &PendingGuard,
    lang: Language,
    view: Entity<ContentTabView>,
) -> AnyElement {
    let file_act = guard.file.clone();
    let act = guard.action;
    let cancel_view = view.clone();
    div()
        .w_full()
        .my(px(6.0))
        .py(px(10.0))
        .pl(px(14.0))
        .pr(px(12.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .rounded(theme::r_m())
        .bg(theme::well())
        .border_1()
        .border_color(theme::edge())
        .text_size(px(theme::SIZE_MD))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(theme::warning())
                .child(tr_fmt(
                    lang,
                    "dependents.notice",
                    &[("names", &guard.names.join(", "))],
                )),
        )
        .child(
            Button::outline(("dep-cancel", idx), tr(lang, "common.cancel"))
                .small()
                .on_click(move |_, cx| {
                    cancel_view.update(cx, |v, cx| {
                        v.pending_guard = None;
                        cx.notify();
                    });
                }),
        )
        .child(
            Button::outline(("dep-confirm", idx), tr(lang, "dependents.confirm"))
                .small()
                .danger(false)
                .on_click(move |_, cx| {
                    view.update(cx, |v, cx| v.run_action(file_act.clone(), act, cx));
                }),
        )
        .into_any_element()
}

fn render_skeleton_rows(spin_origin: Instant, window: &mut Window) -> Vec<AnyElement> {
    let reduced = anim::reduced_motion();
    let elapsed = spin_origin.elapsed().as_secs_f32();
    if !reduced && window.is_window_active() {
        window.request_animation_frame();
    }
    (0..4usize)
        .map(|i| {
            let opacity = if reduced {
                0.7
            } else {
                let phase = ((elapsed - i as f32 * 0.09) / 1.2) * std::f32::consts::TAU;
                0.45 + 0.55 * (phase.sin() * 0.5 + 0.5)
            };
            div()
                .w_full()
                .min_h(px(46.0))
                .py(px(5.0))
                .flex()
                .items_center()
                .gap(px(11.0))
                .opacity(opacity)
                .child(
                    div()
                        .size(px(34.0))
                        .flex_none()
                        .rounded(theme::r_s())
                        .bg(theme::raised_hover()),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(gpui::relative(0.62))
                                .h(px(10.0))
                                .rounded(theme::r_s())
                                .bg(theme::raised_hover()),
                        )
                        .child(
                            div()
                                .w(gpui::relative(0.88))
                                .h(px(8.0))
                                .rounded(theme::r_s())
                                .bg(theme::raised()),
                        ),
                )
                .into_any_element()
        })
        .collect()
}

fn content_row_shell(id: (&'static str, usize), selected: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w_full()
        .flex_none()
        .min_h(px(46.0))
        .py(px(5.0))
        .px(px(4.0))
        .overflow_hidden()
        .rounded(theme::r_s())
        .when(selected, |el| {
            el.bg(rgba(0xffffff12))
                .border_1()
                .border_color(theme::edge_focus())
        })
        .flex()
        .items_center()
        .gap(px(11.0))
}

fn single_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn kind_tag(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Mod => "mod",
        ContentKind::Resourcepack => "resourcepack",
        ContentKind::Shader => "shader",
    }
}

fn sort_key(sort: SearchSort) -> &'static str {
    match sort {
        SearchSort::Relevance => "relevance",
        SearchSort::Downloads => "downloads",
        SearchSort::Updated => "updated",
        SearchSort::Newest => "newest",
        SearchSort::Follows => "relevance",
    }
}

fn parse_sort(s: &str) -> SearchSort {
    match s {
        "downloads" => SearchSort::Downloads,
        "updated" => SearchSort::Updated,
        "newest" => SearchSort::Newest,
        _ => SearchSort::Relevance,
    }
}

fn side_key(side: Option<Side>) -> &'static str {
    match side {
        None => "",
        Some(Side::Client) => "client",
        Some(Side::Server) => "server",
        Some(Side::Both) => "both",
    }
}

fn parse_side(s: &str) -> Option<Side> {
    match s {
        "client" => Some(Side::Client),
        "server" => Some(Side::Server),
        "both" => Some(Side::Both),
        _ => None,
    }
}

fn side_options(lang: Language) -> Vec<SelectOption> {
    [
        ("", "side.any"),
        ("client", "side.client"),
        ("server", "side.server"),
        ("both", "side.both"),
    ]
    .into_iter()
    .map(|(v, k)| SelectOption::new(v, tr(lang, k)))
    .collect()
}

fn side_tag(hit: &SearchHit) -> Option<&'static str> {
    if hit.server_side.as_deref() == Some("unsupported") {
        Some("side.tagClient")
    } else if hit.client_side.as_deref() == Some("unsupported") {
        Some("side.tagServer")
    } else if hit.client_side.as_deref() == Some("required")
        && hit.server_side.as_deref() == Some("required")
    {
        Some("side.tagBoth")
    } else {
        None
    }
}

fn category_label(lang: Language, name: &str) -> String {
    let key = format!("category.{name}");
    if let Some(found) = tr_opt(lang, &key) {
        return found.to_owned();
    }
    let words = name.replace('-', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}
