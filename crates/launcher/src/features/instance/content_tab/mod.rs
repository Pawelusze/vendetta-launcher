mod actions;
mod filters;
mod rows;
mod search;
mod sections;

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use cobble_core::catalog::{CategoryTag, SearchHit, SearchSort, Side, Update};
use cobble_core::instances::{ContentItem, ContentKind, Instance};
use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Task,
    Window, div, prelude::FluentBuilder, px,
};

use self::actions::{GuardAction, PendingGuard};
use self::filters::{contains_ci, parse_side, parse_sort, side_key, side_options, sort_key};
use self::rows::{RowContext, render_guard_banner, render_skeleton_rows};
use self::sections::{installed_empty, installed_no_match, iris_row};
use crate::features::instance::category_picker::{CategoryChange, CategoryPicker};
use crate::features::instance::content_menu::ContentMenuState;
use crate::i18n::{tr, tr_fmt};
use crate::state::image_queue::ImageQueue;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::segmented::SegmentedTrack;
use crate::ui::select::{SelectChange, SelectStyle, SelectView, sort_options};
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

    fn current_instance(&self, cx: &Context<Self>) -> Option<Instance> {
        AppStore::of(cx)
            .instances
            .read(cx)
            .list
            .iter()
            .find(|i| i.id == self.instance_id)
            .cloned()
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

        let command_bar = self.command_bar(!needle.is_empty(), mode, window, cx);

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
            Some(self.browse_empty(!needle.is_empty(), lang, cx))
        } else {
            None
        };

        let menu_el = self.context_menu(&instance.id, locked, lang, window, cx);

        let has_more = mode == ContentMode::Browse
            && (self.found.len() as u32) < self.total
            && !self.found.is_empty();
        let next_offset = self.found.len() as u32;

        let iris_btn =
            needs_iris.then(|| iris_row(instance.id.clone(), installing_iris, locked, lang));

        let mode_bar = self.mode_bar(kind_installed_count, kind_updates, locked, lang, cx);

        let installed_empty = (mode == ContentMode::Installed && kind_installed_count == 0)
            .then(|| installed_empty(lang, cx.entity()));
        let installed_no_match = (mode == ContentMode::Installed
            && kind_installed_count > 0
            && installed_rows.is_empty())
        .then(|| installed_no_match(lang, cx.entity()));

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
                    .child(self.source_footer(locked, lang, cx)),
            )
            .children(menu_el)
            .into_any_element()
    }
}
