mod options;
mod render;
mod rows;

use std::time::Duration;

use cobble_core::catalog::{self, ProjectKind, SearchHit, SearchQuery, SearchSort};
use cobble_core::game::loader::LoaderKind;
use gpui::{
    AppContext, Context, Entity, Focusable, KeyDownEvent, ScrollStrategy, Task,
    UniformListScrollHandle, Window,
};

use self::options::{category_options, loader_options, version_options};
use crate::features::discover::sheet::{PackFilter, ProjectSheetView, SheetClosed};
use crate::i18n::{error_message, tr};
use crate::state::image_queue::ImageQueue;
use crate::state::store::AppStore;
use crate::state::ui::View;
use crate::ui::select::{SelectChange, SelectStyle, SelectView, sort_options};
use crate::ui::text_input::{TextInput, TextInputEvent};

const ALL_VERSIONS: &str = "*";
const ALL_CATEGORIES: &str = "";
const SEARCH_DELAY_MS: u64 = 110;
const SPLIT_MIN_WIDTH: f32 = 860.0;
const ROW_HEIGHT: f32 = 84.0;
const ROW_GAP: f32 = 4.0;
pub struct DiscoverView {
    search_input: Entity<TextInput>,
    sort: SearchSort,
    sort_select: Entity<SelectView>,
    loader_select: Entity<SelectView>,
    loader: Option<LoaderKind>,
    category: String,
    version: String,
    category_select: Entity<SelectView>,
    version_select: Entity<SelectView>,
    scroll_handle: UniformListScrollHandle,
    hits: Vec<SearchHit>,
    selected_idx: usize,
    split_active: bool,
    total: u32,
    loading: bool,
    failure: Option<&'static str>,
    preview_sheet: Option<Entity<ProjectSheetView>>,
    modal_sheet: Option<Entity<ProjectSheetView>>,
    images: ImageQueue,
    generation: u64,
    need_autofocus: bool,
    _search_task: Option<Task<()>>,
}

impl DiscoverView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        store.instances.update(cx, |s, cx| s.ensure_catalog(cx));

        let search_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "discover.search"), cx);
            inp.bare = true;
            inp.font_size = 15.0;
            inp
        });
        let sort_select = cx.new(|cx| {
            SelectView::new(
                "disc-sort",
                "relevance",
                sort_options(lang),
                SelectStyle {
                    quiet: true,
                    ..Default::default()
                },
                cx,
            )
        });
        let loader_select = cx.new(|cx| {
            SelectView::new(
                "disc-loader",
                "",
                loader_options(lang),
                SelectStyle::default(),
                cx,
            )
        });
        cx.subscribe(&loader_select, |this, _, SelectChange(val), cx| {
            this.loader = LoaderKind::ALL.into_iter().find(|l| l.tag() == val);
            this.schedule_search(0, 0, cx);
        })
        .detach();
        cx.subscribe(&sort_select, |this, _, SelectChange(val), cx| {
            this.sort = match val.as_str() {
                "downloads" => SearchSort::Downloads,
                "updated" => SearchSort::Updated,
                "newest" => SearchSort::Newest,
                _ => SearchSort::Relevance,
            };
            this.schedule_search(0, 0, cx);
        })
        .detach();
        let category_select = cx.new(|cx| {
            SelectView::new(
                "disc-cat",
                ALL_CATEGORIES,
                category_options(lang),
                SelectStyle::default(),
                cx,
            )
        });
        let ver_opts = version_options(lang, &store.instances, cx);
        let version_select = cx.new(|cx| {
            SelectView::new(
                "disc-ver",
                ALL_VERSIONS,
                ver_opts,
                SelectStyle::default(),
                cx,
            )
        });

        cx.subscribe(&search_input, |this, _, ev, cx| match ev {
            TextInputEvent::Escape => {
                this.handle_escape(cx);
            }
            TextInputEvent::Change => {
                this.schedule_search(0, SEARCH_DELAY_MS, cx);
            }
            TextInputEvent::Submit => {
                if !this.split_active
                    && let Some(hit) = this.hits.get(this.selected_idx).cloned()
                {
                    this.open_modal_sheet(hit, cx);
                }
            }
            _ => {}
        })
        .detach();
        cx.subscribe(&category_select, |this, _, SelectChange(val), cx| {
            this.category = val.clone();
            this.schedule_search(0, 0, cx);
        })
        .detach();
        cx.subscribe(&version_select, |this, _, SelectChange(val), cx| {
            this.version = val.clone();
            this.schedule_search(0, 0, cx);
        })
        .detach();
        cx.observe(&store.instances, |this, _, cx| {
            let store = AppStore::of(cx);
            let opts = version_options(store.lang(cx), &store.instances, cx);
            this.version_select
                .update(cx, |s, cx| s.set_options(opts, cx));
            cx.notify();
        })
        .detach();
        cx.observe(&store.settings, |this, _, cx| {
            let store = AppStore::of(cx);
            let lang = store.lang(cx);
            this.search_input
                .update(cx, |i, _| i.set_placeholder(tr(lang, "discover.search")));
            this.sort_select
                .update(cx, |s, cx| s.set_options(sort_options(lang), cx));
            this.loader_select
                .update(cx, |s, cx| s.set_options(loader_options(lang), cx));
            this.category_select
                .update(cx, |s, cx| s.set_options(category_options(lang), cx));
            let opts = version_options(lang, &store.instances, cx);
            this.version_select
                .update(cx, |s, cx| s.set_options(opts, cx));
            cx.notify();
        })
        .detach();

        let mut view = Self {
            search_input,
            sort: SearchSort::Relevance,
            sort_select,
            loader_select,
            loader: None,
            category: ALL_CATEGORIES.to_owned(),
            version: ALL_VERSIONS.to_owned(),
            category_select,
            version_select,
            scroll_handle: UniformListScrollHandle::new(),
            hits: Vec::new(),
            selected_idx: 0,
            split_active: true,
            total: 0,
            loading: false,
            failure: None,
            preview_sheet: None,
            modal_sheet: None,
            images: ImageQueue::new(32),
            generation: 0,
            need_autofocus: true,
            _search_task: None,
        };
        view.schedule_search(0, 0, cx);
        view
    }

    pub fn request_autofocus(&mut self) {
        self.need_autofocus = true;
    }

    fn filter(&self) -> PackFilter {
        PackFilter {
            game: (self.version != ALL_VERSIONS).then(|| self.version.clone()),
            loader: self.loader,
        }
    }
    fn reset_filters(&mut self, cx: &mut Context<Self>) {
        self.category.clear();
        self.version = ALL_VERSIONS.into();
        self.loader = None;
        self.category_select
            .update(cx, |s, cx| s.set_value(ALL_CATEGORIES, cx));
        self.version_select
            .update(cx, |s, cx| s.set_value(ALL_VERSIONS, cx));
        self.loader_select.update(cx, |s, cx| s.set_value("", cx));
        self.schedule_search(0, 0, cx);
    }
    fn sync_preview(&mut self, instant: bool, cx: &mut Context<Self>) {
        let Some(hit) = self.hits.get(self.selected_idx).cloned() else {
            self.preview_sheet = None;
            return;
        };
        if let Some(ref preview) = self.preview_sheet {
            preview.update(cx, |p, cx| p.set_hit(hit, instant, cx));
        } else {
            let sheet = cx.new(|cx| ProjectSheetView::new(hit, self.filter(), true, cx));
            self.preview_sheet = Some(sheet);
        }
    }

    fn open_modal_sheet(&mut self, hit: SearchHit, cx: &mut Context<Self>) {
        let sheet = cx.new(|cx| ProjectSheetView::new(hit, self.filter(), false, cx));
        cx.subscribe(&sheet, |this, _, _: &SheetClosed, cx| {
            this.modal_sheet = None;
            this.need_autofocus = true;
            cx.notify();
        })
        .detach();
        self.modal_sheet = Some(sheet);
        cx.notify();
    }

    fn scroll_row_into_view(&self, idx: usize) {
        let top = -f32::from(self.scroll_handle.0.borrow().base_handle.offset().y);
        let strategy = if idx as f32 * (ROW_HEIGHT + ROW_GAP) < top {
            ScrollStrategy::Top
        } else {
            ScrollStrategy::Bottom
        };
        self.scroll_handle.scroll_to_item(idx, strategy);
    }

    pub fn handle_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(ref sheet) = self.modal_sheet {
            if sheet.update(cx, |s, cx| s.close_overlays(cx)) {
                return true;
            }
            self.modal_sheet = None;
            cx.notify();
            return true;
        }
        if let Some(ref preview) = self.preview_sheet
            && preview.update(cx, |s, cx| s.close_overlays(cx))
        {
            return true;
        }
        if self.category_select.update(cx, |s, cx| s.close(cx))
            || self.version_select.update(cx, |s, cx| s.close(cx))
            || self.loader_select.update(cx, |s, cx| s.close(cx))
            || self.sort_select.update(cx, |s, cx| s.close(cx))
        {
            return true;
        }
        let store = AppStore::of(cx);
        let ui = store.ui.read(cx);
        if ui.settings_open || ui.profiles_open || ui.creating {
            return false;
        }
        let has_text = !self.search_input.read(cx).value.is_empty();
        if has_text {
            self.search_input
                .update(cx, |i, cx| i.set_value("", false, cx));
            self.selected_idx = 0;
            self.schedule_search(0, 0, cx);
            return true;
        }
        store.ui.update(cx, |u, cx| {
            u.set_view(View::Home);
            cx.notify();
        });
        true
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(ref sheet) = self.modal_sheet {
            return sheet.update(cx, |s, cx| s.handle_key_down(event, window, cx));
        }
        let ui = AppStore::of(cx).ui.read(cx);
        if ui.settings_open || ui.profiles_open || ui.creating || ui.duplicating.is_some() {
            return false;
        }
        if self.category_select.read(cx).open
            || self.version_select.read(cx).open
            || self.loader_select.read(cx).open
            || self.sort_select.read(cx).open
        {
            return false;
        }
        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform || ks.modifiers.control;
        if cmd && ks.key == "f" {
            self.search_input.focus_handle(cx).focus(window, cx);
            return true;
        }
        if self
            .preview_sheet
            .as_ref()
            .is_some_and(|p| p.read(cx).editing(window, cx))
        {
            return false;
        }
        if cmd && ks.key == "enter" && self.split_active {
            if let Some(ref preview) = self.preview_sheet
                && preview.update(cx, |p, cx| p.trigger_install(cx))
            {
                return true;
            }
            return false;
        }
        if cmd || ks.modifiers.alt {
            return false;
        }
        let search_focused = self.search_input.read(cx).is_focused(window);
        match ks.key.as_str() {
            "down" => {
                if self.hits.is_empty() {
                    return false;
                }
                let next = (self.selected_idx + 1).min(self.hits.len() - 1);
                if next != self.selected_idx {
                    self.selected_idx = next;
                    self.scroll_row_into_view(next);
                    if self.split_active {
                        self.sync_preview(false, cx);
                    }

                    cx.notify();
                }
                return true;
            }
            "up" => {
                if self.hits.is_empty() {
                    return false;
                }
                let next = self.selected_idx.saturating_sub(1);
                if next != self.selected_idx {
                    self.selected_idx = next;
                    self.scroll_row_into_view(next);
                    if self.split_active {
                        self.sync_preview(false, cx);
                    }
                    cx.notify();
                }
                return true;
            }
            "left" | "right" if !search_focused => {
                if self.split_active
                    && let Some(ref preview) = self.preview_sheet
                    && preview.update(cx, |p, cx| p.handle_key_down(event, window, cx))
                {
                    return true;
                }
                return false;
            }
            "enter" if !search_focused => {
                if !self.split_active
                    && let Some(hit) = self.hits.get(self.selected_idx).cloned()
                {
                    self.open_modal_sheet(hit, cx);
                    return true;
                }
                return false;
            }
            _ => {}
        }
        if search_focused {
            return false;
        }
        let Some(ref ch) = ks.key_char else {
            return false;
        };
        if ch.chars().count() != 1 || ch == " " {
            return false;
        }
        self.search_input
            .update(cx, |inp, cx| inp.inject_text(ch, window, cx));
        true
    }

    fn apply_search_page(
        &mut self,
        mut page: cobble_core::catalog::SearchPage,
        offset: u32,
        cx: &mut Context<Self>,
    ) {
        // Only the cover is used before details arrive. Avoid retaining
        // every gallery URL for every page the user has scrolled past.
        for hit in &mut page.hits {
            if hit.featured_gallery.is_none() {
                hit.featured_gallery = hit.gallery.first().cloned();
            }
            hit.gallery = Vec::new();
        }
        let bridge = AppStore::of(cx).bridge;
        bridge.prefetch_media(&page.hits, if offset == 0 { 4 } else { 0 });
        let exhausted = page.hits.is_empty();
        if offset == 0 {
            self.hits = page.hits;
            self.selected_idx = 0;
            self.scroll_handle = UniformListScrollHandle::new();
        } else {
            self.hits.extend(page.hits);
        }
        self.total = if exhausted {
            self.hits.len() as u32
        } else {
            page.total_hits
        };
        self.failure = None;
        self.loading = false;
        if offset == 0 && self.split_active {
            self.sync_preview(true, cx);
        }
    }

    fn schedule_search(&mut self, offset: u32, delay_ms: u64, cx: &mut Context<Self>) {
        self.generation += 1;
        let ticket = self.generation;
        let query = SearchQuery {
            text: self.search_input.read(cx).value.trim().to_owned(),
            kind: ProjectKind::Modpack,
            game_version: (self.version != ALL_VERSIONS).then(|| self.version.clone()),
            loader: self.loader,
            sort: self.sort,
            offset,
            category: (!self.category.is_empty()).then(|| self.category.clone()),
            side: None,
        };
        if let Some(cached) = catalog::cached_search(&query) {
            self._search_task = None;
            self.apply_search_page(cached, offset, cx);
            cx.notify();
            return;
        }
        if offset == 0 {
            self.selected_idx = 0;
            self.preview_sheet = None;
            self.hits.clear();
            self.total = 0;
            self.scroll_handle = UniformListScrollHandle::new();
        }
        self.failure = None;
        self.loading = true;
        let bridge = AppStore::of(cx).bridge;
        self._search_task = Some(cx.spawn(async move |this, cx| {
            if delay_ms > 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(delay_ms))
                    .await;
            }
            let res = bridge.search_projects(query).await;
            let _ = this.update(cx, |view, cx| {
                if view.generation != ticket {
                    return;
                }
                match res {
                    Ok(page) => {
                        view.apply_search_page(page, offset, cx);
                    }
                    Err(err) => {
                        let lang = AppStore::of(cx).lang(cx);
                        view.failure = Some(error_message(lang, err.code()));
                        view.loading = false;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn ensure_hit_media(&mut self, hit: &SearchHit, cx: &mut Context<Self>) {
        self.images
            .ensure_icon(&hit.project_id, hit.icon_url.as_deref(), cx);
    }
}
