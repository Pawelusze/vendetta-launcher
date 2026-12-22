use std::time::Duration;

use cobble_core::catalog::{self, ProjectKind, SearchHit, SearchQuery, SearchSort};
use cobble_core::game::loader::LoaderKind;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, ScrollStrategy,
    StatefulInteractiveElement, Styled, Task, UniformListScrollHandle, Window, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder, px, rgba, uniform_list,
};

use crate::features::discover::sheet::{PackFilter, ProjectSheetView, SheetClosed};
use crate::features::instance::icon::instance_icon_el;
use crate::i18n::format::{compact_number, loader_name};
use crate::i18n::{Language, error_message, tr};
use crate::render::image_queue::ImageQueue;
use crate::state::instances::InstancesState;
use crate::state::store::AppStore;
use crate::state::ui::View;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView, sort_options};
use crate::ui::text_input::{TextInput, TextInputEvent};

const ALL_VERSIONS: &str = "*";
const ALL_CATEGORIES: &str = "";
const SEARCH_DELAY_MS: u64 = 110;
const SPLIT_MIN_WIDTH: f32 = 860.0;
const ROW_HEIGHT: f32 = 84.0;
const ROW_GAP: f32 = 4.0;
const CATEGORY_TAGS: &[&str] = &[
    "adventure",
    "kitchen-sink",
    "lightweight",
    "optimization",
    "technology",
    "magic",
    "quests",
    "multiplayer",
    "challenging",
    "combat",
];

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
        crate::render::textures::prefetch_hits_media(
            &bridge.runtime,
            bridge.core.clone(),
            &page.hits,
            if offset == 0 { 4 } else { 0 },
        );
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
            let core = bridge.core.clone();
            let res = bridge
                .runtime
                .spawn(async move { catalog::search(&core.http, &query).await })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.generation != ticket {
                    return;
                }
                match res {
                    Ok(Ok(page)) => {
                        view.apply_search_page(page, offset, cx);
                    }
                    Ok(Err(err)) => {
                        let lang = AppStore::of(cx).lang(cx);
                        view.failure = Some(error_message(lang, err.code()));
                        view.loading = false;
                    }
                    Err(_) => {
                        let lang = AppStore::of(cx).lang(cx);
                        view.failure = Some(error_message(lang, "network"));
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

    fn render_rows(
        &mut self,
        range: std::ops::Range<usize>,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let count = self.hits.len();
        if range.end.saturating_add(4) >= count
            && !self.loading
            && self.failure.is_none()
            && (count as u32) < self.total
        {
            self.schedule_search(count as u32, 0, cx);
        }
        range
            .map(|idx| {
                let Some(hit) = self.hits.get(idx).cloned() else {
                    let more = cx.entity();
                    return div()
                        .w_full()
                        .h(px(ROW_HEIGHT + ROW_GAP))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Button::outline(
                                "disc-more",
                                tr(
                                    lang,
                                    if self.failure.is_some() {
                                        "common.retry"
                                    } else {
                                        "drawer.more"
                                    },
                                ),
                            )
                            .small()
                            .disabled(self.loading)
                            .on_click(move |_, cx| {
                                more.update(cx, |v, cx| v.schedule_search(count as u32, 0, cx))
                            }),
                        )
                        .into_any_element();
                };
                self.ensure_hit_media(&hit, cx);
                let is_selected = self.selected_idx == idx;
                let loader = self
                    .loader
                    .map(loader_name)
                    .or_else(|| primary_loader(&hit.categories));
                let dl_compact = compact_number(lang, hit.downloads);

                let hover_id = hit.project_id.clone();
                let hover_cover = hit.featured_gallery.clone();
                div()
                    .w_full()
                    .h(px(ROW_HEIGHT + ROW_GAP))
                    .child(
                        div()
                            .id(("disc-row", idx))
                            .relative()
                            .w_full()
                            .h(px(ROW_HEIGHT))
                            .flex_none()
                            .pl(px(12.0))
                            .pr(px(14.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .rounded(theme::r_m())
                            .overflow_hidden()
                            .bg(if is_selected {
                                rgba(0xffffff13)
                            } else {
                                rgba(0x00000000)
                            })
                            .border_1()
                            .border_color(if is_selected {
                                theme::edge_strong()
                            } else {
                                rgba(0x00000000).into()
                            })
                            .when(!is_selected, |el| el.hover(|s| s.bg(rgba(0xffffff08))))
                            .on_hover(cx.listener(move |_this, hovered: &bool, _, cx| {
                                if !*hovered {
                                    return;
                                }
                                let bridge = AppStore::of(cx).bridge;
                                if catalog::cached_details(&hover_id).is_none() {
                                    let core = bridge.core.clone();
                                    let id = hover_id.clone();
                                    bridge.runtime.spawn(async move {
                                        let _ = catalog::details(&core.http, &id).await;
                                    });
                                }
                                if let Some(ref url) = hover_cover
                                    && !crate::render::textures::cached_remote_banner_min(url, 1120)
                                {
                                    let core = bridge.core.clone();
                                    let u = url.clone();
                                    bridge.runtime.spawn(async move {
                                        let _ = crate::render::textures::load_remote_banner(
                                            &core, &u, 1120,
                                        )
                                        .await;
                                    });
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.selected_idx = idx;
                                    if this.split_active {
                                        this.sync_preview(true, cx);
                                    } else if let Some(hit) = this.hits.get(idx).cloned() {
                                        this.open_modal_sheet(hit, cx);
                                    }
                                    cx.notify();
                                }),
                            )
                            .when(is_selected, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top(px(12.0))
                                        .bottom(px(12.0))
                                        .w(px(2.5))
                                        .rounded(theme::r_pill())
                                        .bg(theme::accent()),
                                )
                            })
                            .child(div().flex_none().child(instance_icon_el(
                                &hit.project_id,
                                hit.icon_url.as_deref(),
                                48.0,
                            )))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(px(15.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme::text())
                                                    .child(hit.title),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.))
                                                    .text_size(px(12.))
                                                    .text_color(theme::soft())
                                                    .child(icon("icons/download.svg", px(13.)))
                                                    .child(dl_compact),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.))
                                            .text_color(theme::soft())
                                            .child(clean_summary(&hit.description)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(7.))
                                            .items_center()
                                            .text_color(theme::muted())
                                            .text_size(px(12.))
                                            .when_some(loader, |el, l| {
                                                el.child(
                                                    div().font_weight(FontWeight::MEDIUM).child(l),
                                                )
                                                .child("·")
                                            })
                                            .child(div().min_w_0().truncate().child(hit.author)),
                                    ),
                            ),
                    )
                    .into_any_element()
            })
            .collect()
    }
}

impl Render for DiscoverView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::render::textures::release_evicted(window, cx);
        if self.need_autofocus && self.modal_sheet.is_none() {
            self.need_autofocus = false;
            self.search_input.focus_handle(cx).focus(window, cx);
        }

        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let vw = f32::from(window.viewport_size().width);
        let split = vw >= SPLIT_MIN_WIDTH;
        self.split_active = split;

        if !self.hits.is_empty() && self.selected_idx >= self.hits.len() {
            self.selected_idx = self.hits.len() - 1;
        }
        if split && self.preview_sheet.is_none() && !self.hits.is_empty() {
            self.sync_preview(true, cx);
        }

        let cover_w = if self.modal_sheet.is_some() {
            512.0
        } else if store.ui.read(cx).settings_open {
            452.0
        } else {
            0.0
        };

        let search_focused = self.search_input.read(cx).is_focused(window);
        let has_query = !self.search_input.read(cx).value.trim().is_empty();
        let has_filters = self.category != ALL_CATEGORIES
            || self.version != ALL_VERSIONS
            || self.loader.is_some();

        let search_bar = div()
            .flex_1()
            .min_w(px(200.0))
            .h(px(44.0))
            .pl(px(13.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(9.0))
            .rounded(theme::r_m())
            .bg(if search_focused {
                rgba(0xffffff10)
            } else {
                rgba(0xffffff07)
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
                        theme::text()
                    } else {
                        theme::muted()
                    })
                    .child(icon("icons/search.svg", px(17.0))),
            )
            .child(div().flex_1().min_w_0().child(self.search_input.clone()))
            .when(!has_query && !search_focused, |el| {
                el.child(
                    div()
                        .flex_none()
                        .pr(px(6.))
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(if cfg!(target_os = "macos") {
                            "⌘ F"
                        } else {
                            "Ctrl F"
                        }),
                )
            })
            .when(has_query, |el| {
                el.child(
                    div()
                        .id("disc-clear-q")
                        .size(px(28.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme::r_pill())
                        .text_color(theme::muted())
                        .hover(|s| s.bg(rgba(0xffffff18)).text_color(theme::text()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.search_input
                                .update(cx, |inp, cx| inp.set_value("", false, cx));
                            this.selected_idx = 0;
                            this.schedule_search(0, 0, cx);
                        }))
                        .child(icon("icons/close.svg", px(10.5))),
                )
            });

        let status = if self.failure.is_some() && self.hits.is_empty() {
            String::new()
        } else if self.loading && self.hits.is_empty() {
            tr(lang, "discover.loading").to_owned()
        } else {
            format!("{}  {}", tr(lang, "discover.results"), self.total)
        };
        let header = div()
            .flex_none()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(9.))
            .pb(px(6.))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(search_bar)
                    .when(has_filters, |el| {
                        el.child(
                            div()
                                .id("disc-reset-filters")
                                .flex_none()
                                .px(px(8.))
                                .py(px(9.))
                                .text_size(px(12.))
                                .text_color(theme::soft())
                                .hover(|s| s.text_color(theme::text()))
                                .on_click(cx.listener(|this, _, _, cx| this.reset_filters(cx)))
                                .child(tr(lang, "discover.reset")),
                        )
                    }),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(self.category_select.clone()))
                    .child(div().w(px(144.)).child(self.version_select.clone()))
                    .child(div().w(px(122.)).child(self.loader_select.clone())),
            )
            .when(!self.hits.is_empty() || self.loading, |el| {
                el.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .pl(px(10.))
                        .gap(px(4.))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::muted())
                                .child(status),
                        )
                        .when(self.hits.len() > 1, |el| {
                            el.child(
                                div()
                                    .id("disc-surprise")
                                    .h(px(28.0))
                                    .px(px(12.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .rounded(theme::r_pill())
                                    .text_size(px(theme::SIZE_SM))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::soft())
                                    .hover(|s| {
                                        s.bg(theme::raised_hover())
                                            .border_color(theme::edge_strong())
                                            .text_color(theme::text())
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let len = this.hits.len();
                                        if len <= 1 {
                                            return;
                                        }
                                        let nanos = std::time::SystemTime::now()
                                            .duration_since(std::time::UNIX_EPOCH)
                                            .map(|d| d.subsec_nanos() as usize)
                                            .unwrap_or(1);
                                        let mut pick = nanos % len;
                                        if pick == this.selected_idx {
                                            pick = (pick + 1) % len;
                                        }
                                        this.selected_idx = pick;
                                        this.scroll_row_into_view(pick);
                                        if this.split_active {
                                            this.sync_preview(true, cx);
                                        } else if let Some(hit) = this.hits.get(pick).cloned() {
                                            this.open_modal_sheet(hit, cx);
                                        }
                                        cx.notify();
                                    }))
                                    .child(tr(lang, "discover.surprise")),
                            )
                        })
                        .child(div().w(px(132.)).child(self.sort_select.clone())),
                )
            });

        let list_body: AnyElement = if self.failure.is_some() && self.hits.is_empty() {
            let this_retry = cx.entity().clone();
            let retry_btn =
                Button::outline("disc-retry", tr(lang, "common.retry")).on_click(move |_, cx| {
                    this_retry.update(cx, |v, cx| v.schedule_search(0, 0, cx));
                });
            empty_state(
                EmptyIcon::Offline,
                tr(lang, "empty.offline"),
                tr(lang, "empty.offlineHint"),
                false,
                Some(retry_btn),
            )
        } else if self.loading && self.hits.is_empty() {
            let mut skels = Vec::with_capacity(8);
            for _ in 0..8 {
                skels.push(
                    div()
                        .w_full()
                        .h(px(ROW_HEIGHT))
                        .flex_none()
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(54.0))
                                .flex_none()
                                .rounded(theme::r_s())
                                .bg(rgba(0xffffff0a)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(7.0))
                                .child(
                                    div()
                                        .w(gpui::relative(0.45))
                                        .h(px(11.0))
                                        .rounded(theme::r_s())
                                        .bg(rgba(0xffffff0d)),
                                )
                                .child(
                                    div()
                                        .w(gpui::relative(0.82))
                                        .h(px(9.0))
                                        .rounded(theme::r_s())
                                        .bg(rgba(0xffffff07)),
                                ),
                        ),
                );
            }
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(skels)
                .into_any_element()
        } else if !self.loading && self.hits.is_empty() {
            let reset_btn = (has_query || has_filters).then(|| {
                let this_reset = cx.entity().clone();
                Button::outline(
                    "disc-empty-reset",
                    tr(
                        lang,
                        if has_filters {
                            "discover.resetFilters"
                        } else {
                            "discover.clear"
                        },
                    ),
                )
                .on_click(move |_, cx| {
                    this_reset.update(cx, |v, cx| {
                        if !has_filters {
                            v.search_input
                                .update(cx, |i, cx| i.set_value("", false, cx));
                        }
                        v.reset_filters(cx);
                    });
                })
            });
            empty_state(
                EmptyIcon::Search,
                tr(lang, "empty.packs"),
                tr(lang, "empty.searchHint"),
                false,
                reset_btn,
            )
        } else {
            let count = self.hits.len() + usize::from((self.hits.len() as u32) < self.total);
            uniform_list(
                "disc-virtual",
                count,
                cx.processor(move |this, range, _, cx| this.render_rows(range, lang, cx)),
            )
            .track_scroll(&self.scroll_handle)
            .size_full()
            .into_any_element()
        };

        let left_pane = div()
            .id("discover-results")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .pr(px(4.))
            .child(list_body);

        let right_pane = (split && (!self.hits.is_empty() || self.loading)).then(|| {
            if let Some(ref preview) = self.preview_sheet {
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(preview.clone())
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .rounded(theme::r_l())
                    .bg(rgba(0x0e0e11ff))
                    .border_1()
                    .border_color(theme::edge())
                    .into_any_element()
            }
        });

        div()
            .id("discover-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px(px(20.0))
                    .pb(px(16.0))
                    .flex()
                    .gap(px(16.0))
                    .pt(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .h_full()
                            .min_w_0()
                            .when(right_pane.is_some(), |el| {
                                el.w(gpui::relative(0.46)).min_w(px(450.))
                            })
                            .when(right_pane.is_none(), |el| el.flex_1())
                            .child(
                                div()
                                    .w_full()
                                    .when(split && right_pane.is_none(), |el| {
                                        el.max_w(px(640.0)).mx_auto()
                                    })
                                    .child(header),
                            )
                            .child(left_pane),
                    )
                    .children(right_pane),
            )
            .when(cover_w > 0.0, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(px(cover_w + 48.0))
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(rgba(0x03000000), 0.0),
                            linear_color_stop(rgba(0x030000d8), 48.0 / (cover_w + 48.0)),
                        )),
                )
            })
            .children(self.modal_sheet.clone())
            .into_any_element()
    }
}

fn clean_summary(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn primary_loader(categories: &[String]) -> Option<&'static str> {
    for cat in categories {
        match cat.as_str() {
            "fabric" => return Some("Fabric"),
            "neoforge" => return Some("NeoForge"),
            "forge" => return Some("Forge"),
            "quilt" => return Some("Quilt"),
            _ => {}
        }
    }
    None
}

fn category_options(lang: Language) -> Vec<SelectOption> {
    let mut list = Vec::with_capacity(CATEGORY_TAGS.len() + 1);
    list.push(SelectOption::new(
        ALL_CATEGORIES,
        tr(lang, "discover.categories"),
    ));
    for tag in CATEGORY_TAGS {
        let key = format!("category.{tag}");
        list.push(SelectOption::new(*tag, tr(lang, &key)));
    }
    list
}

fn version_options(
    lang: Language,
    instances: &Entity<InstancesState>,
    cx: &gpui::App,
) -> Vec<SelectOption> {
    let mut list = vec![SelectOption::new(
        ALL_VERSIONS,
        tr(lang, "discover.version"),
    )];
    if let Some(ref cat) = instances.read(cx).catalog {
        for v in &cat.versions {
            if v.kind == "release" {
                list.push(SelectOption::new(v.id.clone(), v.id.clone()));
            }
        }
    }
    list
}

fn loader_options(lang: Language) -> Vec<SelectOption> {
    let mut list = vec![SelectOption::new("", tr(lang, "discover.loader"))];
    list.extend(LoaderKind::ALL.map(|l| SelectOption::new(l.tag(), loader_name(l))));
    list
}
