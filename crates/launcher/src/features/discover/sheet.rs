use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use cobble_core::catalog::{self, PackEntry, ProjectDetails, ProjectVersion, SearchHit};
use cobble_core::game::loader::LoaderKind;
use gpui::{
    AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ObjectFit, ParentElement, Render, StatefulInteractiveElement,
    Styled, StyledImage, Task, Window, div, img, prelude::FluentBuilder, px, rgba,
};

use crate::features::discover::pack_cover::render_pack_cover;
use crate::features::instance::icon::instance_icon_el;
use crate::i18n::format::{compact_number, loader_name};
use crate::i18n::{error_message, tr, tr_fmt};
use crate::render::textures::cached_remote_banner;
use crate::state::image_queue::ImageQueue;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView};
use crate::ui::text_input::{TextInput, TextInputEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SheetTab {
    Overview,
    Versions,
    Mods,
}

const MAX_CONTENTS: usize = 30;

struct PackContentsCache {
    order: VecDeque<String>,
    entries: HashMap<String, Vec<PackEntry>>,
}

impl PackContentsCache {
    fn get(&self, id: &str) -> Option<Vec<PackEntry>> {
        self.entries.get(id).cloned()
    }

    fn insert(&mut self, id: String, list: Vec<PackEntry>) {
        if !self.entries.contains_key(&id) {
            self.order.push_back(id.clone());
        }
        self.entries.insert(id, list);
        while self.entries.len() > MAX_CONTENTS {
            if let Some(old) = self.order.pop_front() {
                self.entries.remove(&old);
            }
        }
    }
}

static CONTENTS_CACHE: LazyLock<Mutex<PackContentsCache>> = LazyLock::new(|| {
    Mutex::new(PackContentsCache {
        order: VecDeque::new(),
        entries: HashMap::new(),
    })
});

#[derive(Clone, Copy, Debug)]
pub struct SheetClosed;

pub struct ProjectSheetView {
    pub hit: SearchHit,
    details: Option<ProjectDetails>,
    failure: Option<&'static str>,
    preview: Option<String>,
    filter: PackFilter,
    version_id: String,
    version_select: Entity<SelectView>,
    entries: Vec<PackEntry>,
    loaded_contents_for: Option<String>,
    images: ImageQueue,
    embedded: bool,
    tab: SheetTab,
    tab_track: SegmentedTrack,
    mods_search: Entity<TextInput>,
    detail_gen: u64,
    _detail_task: Option<Task<()>>,
}

impl EventEmitter<SheetClosed> for ProjectSheetView {}

impl ProjectSheetView {
    pub fn new(hit: SearchHit, filter: PackFilter, embedded: bool, cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let version_select =
            cx.new(|cx| SelectView::new("sheet-ver", "", Vec::new(), SelectStyle::default(), cx));
        let mods_search = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "sheet.searchMods"), cx);
            inp.bare = true;
            inp.font_size = theme::SIZE_MD;
            inp
        });
        cx.subscribe(&mods_search, |this, input, ev, cx| match ev {
            TextInputEvent::Escape => {
                if input.read(cx).value.is_empty() {
                    this.tab = SheetTab::Overview;
                } else {
                    input.update(cx, |i, cx| i.set_value("", false, cx));
                }
                cx.notify();
            }
            TextInputEvent::Change => cx.notify(),
            _ => {}
        })
        .detach();
        cx.subscribe(&version_select, |this, _, SelectChange(val), cx| {
            this.choose_version(val.clone(), cx);
        })
        .detach();
        cx.observe(&store.content, |_, _, cx| cx.notify()).detach();
        cx.observe(&store.settings, |this, _, cx| {
            let lang = AppStore::of(cx).lang(cx);
            this.mods_search
                .update(cx, |i, _| i.set_placeholder(tr(lang, "sheet.searchMods")));
            cx.notify();
        })
        .detach();

        let mut view = Self {
            hit,
            filter,
            details: None,
            failure: None,
            preview: None,
            version_id: String::new(),
            version_select,
            entries: Vec::new(),
            loaded_contents_for: None,
            images: ImageQueue::new(32),
            embedded,
            tab: SheetTab::Overview,
            tab_track: SegmentedTrack::new(),
            mods_search,
            detail_gen: 0,
            _detail_task: None,
        };
        view.load_details(0, cx);
        view
    }

    pub fn set_hit(&mut self, hit: SearchHit, instant: bool, cx: &mut Context<Self>) {
        if self.hit.project_id == hit.project_id {
            return;
        }
        self.hit = hit;
        self.details = None;
        self.failure = None;
        self.preview = None;
        self.version_id.clear();
        self.entries.clear();
        self.loaded_contents_for = None;
        self.tab = SheetTab::Overview;
        self.mods_search
            .update(cx, |i, cx| i.set_value("", false, cx));
        self.version_select.update(cx, |s, cx| {
            let _ = s.close(cx);
            s.set_options(Vec::new(), cx);
            s.set_value("", cx);
        });
        self.load_details(if instant { 0 } else { 45 }, cx);
        cx.notify();
    }

    pub fn editing(&self, window: &Window, cx: &gpui::App) -> bool {
        self.version_select.read(cx).open
            || (self.tab == SheetTab::Mods && self.mods_search.read(cx).is_focused(window))
    }
    pub fn close_overlays(&mut self, cx: &mut Context<Self>) -> bool {
        self.version_select.update(cx, |s, cx| s.close(cx))
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.tab != SheetTab::Overview || self.version_select.read(cx).open {
            return false;
        }
        let ks = &event.keystroke;
        if ks.modifiers.platform || ks.modifiers.control || ks.modifiers.alt {
            return false;
        }
        let gallery: Vec<String> = self
            .details
            .as_ref()
            .map(|d| d.project.gallery.iter().map(|g| g.url.clone()).collect())
            .unwrap_or_default();
        if gallery.len() <= 1 {
            return false;
        }
        match ks.key.as_str() {
            "left" | "right" => {
                let current_url = self
                    .preview
                    .as_deref()
                    .or(self.hit.featured_gallery.as_deref())
                    .or_else(|| self.hit.gallery.first().map(String::as_str))
                    .or_else(|| gallery.first().map(String::as_str));
                let cur_idx = current_url
                    .and_then(|u| gallery.iter().position(|g| g == u))
                    .unwrap_or(0);
                let next_idx = if ks.key == "right" {
                    (cur_idx + 1) % gallery.len()
                } else {
                    (cur_idx + gallery.len() - 1) % gallery.len()
                };
                self.preview = Some(gallery[next_idx].clone());
                cx.notify();
                true
            }
            _ => false,
        }
    }

    fn apply_details(&mut self, mut details: ProjectDetails, cx: &mut Context<Self>) {
        // The filter is fixed for the lifetime of this sheet.
        details.versions.retain(|v| self.filter.matches(v));
        let supported = &details.versions;
        let default_id = supported
            .iter()
            .find(|v| v.version_type == "release")
            .or_else(|| supported.first())
            .map(|v| v.id.clone())
            .unwrap_or_default();
        let opts: Vec<SelectOption> = supported
            .iter()
            .map(|v| {
                let label = if v.version_type == "release" {
                    v.version_number.clone()
                } else {
                    format!("{} ({})", v.version_number, v.version_type)
                };
                SelectOption::new(v.id.clone(), label)
            })
            .collect();
        self.version_id = default_id.clone();
        self.version_select.update(cx, |s, cx| {
            s.set_options(opts, cx);
            s.set_value(default_id, cx);
        });
        self.details = Some(details);
        self.failure = None;
        self.load_pack_contents(cx);
    }

    fn load_details(&mut self, delay_ms: u64, cx: &mut Context<Self>) {
        self.detail_gen = self.detail_gen.wrapping_add(1);
        let ticket = self.detail_gen;
        let id = self.hit.project_id.clone();
        if let Some(cached) = catalog::cached_details(&id) {
            self._detail_task = None;
            self.apply_details(cached, cx);
            return;
        }
        let bridge = AppStore::of(cx).bridge;
        self._detail_task = Some(cx.spawn(async move |this, cx| {
            if delay_ms > 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(delay_ms))
                    .await;
            }
            let core = bridge.core.clone();
            let res = bridge
                .runtime
                .spawn(async move { catalog::details(&core.http, &id).await })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.detail_gen != ticket {
                    return;
                }
                match res {
                    Ok(Ok(details)) => {
                        view.apply_details(details, cx);
                        cx.notify();
                    }
                    Ok(Err(err)) => {
                        let lang = AppStore::of(cx).lang(cx);
                        view.failure = Some(error_message(lang, err.code()));
                        cx.notify();
                    }
                    Err(_) => {
                        let lang = AppStore::of(cx).lang(cx);
                        view.failure = Some(error_message(lang, "network"));
                        cx.notify();
                    }
                }
            });
        }));
    }

    fn choose_version(&mut self, id: String, cx: &mut Context<Self>) {
        if self.version_id == id {
            return;
        }
        self.version_id = id;
        if self.tab == SheetTab::Mods {
            self.tab = SheetTab::Overview;
        }
        self.load_pack_contents(cx);
        cx.notify();
    }

    fn load_pack_contents(&mut self, cx: &mut Context<Self>) {
        let vid = self.version_id.clone();
        if vid.is_empty() {
            self.entries.clear();
            self.loaded_contents_for = None;
            return;
        }
        if self.loaded_contents_for.as_deref() == Some(vid.as_str()) {
            return;
        }
        if let Ok(cache) = CONTENTS_CACHE.lock()
            && let Some(hit) = cache.get(&vid)
        {
            self.entries = hit;
            self.loaded_contents_for = Some(vid);
            return;
        }
        self.entries.clear();
        self.loaded_contents_for = Some(vid.clone());
        let bridge = AppStore::of(cx).bridge;
        let gen_ticket = self.detail_gen;
        cx.spawn(async move |this, cx| {
            // Defer .mrpack download slightly so cover images get full CDN bandwidth during rapid browsing.
            cx.background_executor()
                .timer(Duration::from_millis(450))
                .await;
            let still_current = this
                .read_with(cx, |view, _| {
                    view.detail_gen == gen_ticket && view.version_id == vid
                })
                .unwrap_or(false);
            if !still_current {
                return;
            }
            let core = bridge.core.clone();
            let req = vid.clone();
            let res = bridge
                .runtime
                .spawn(async move { catalog::pack_contents(&core.http, &req).await })
                .await;
            if let Ok(Ok(loaded)) = res {
                if let Ok(mut cache) = CONTENTS_CACHE.lock() {
                    cache.insert(vid.clone(), loaded.clone());
                }
                let _ = this.update(cx, |view, cx| {
                    if view.version_id == vid {
                        view.entries = loaded;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn trigger_install(&mut self, cx: &mut Context<Self>) -> bool {
        if self.version_id.is_empty()
            || AppStore::of(cx)
                .content
                .read(cx)
                .is_installing(&self.hit.project_id)
        {
            return false;
        }
        self.install(cx);
        true
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        if self.version_id.is_empty() {
            return;
        }
        let proj = self.hit.project_id.clone();
        let vid = self.version_id.clone();
        AppStore::of(cx)
            .content
            .update(cx, |c, cx| c.install_pack(proj, vid, cx));
        cx.emit(SheetClosed);
    }
}

impl Render for ProjectSheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::render::textures::release_evicted(window, cx);
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let vp = window.viewport_size();
        let vw = f32::from(vp.width);
        let sheet_w = 500.0f32.min((vw - 24.0).max(320.0));
        let gallery: Vec<String> = self
            .details
            .as_ref()
            .map(|d| d.project.gallery.iter().map(|g| g.url.clone()).collect())
            .unwrap_or_default();
        let shown_image: Option<String> = self
            .preview
            .clone()
            .or_else(|| self.hit.featured_gallery.clone())
            .or_else(|| self.hit.gallery.first().cloned())
            .or_else(|| gallery.first().cloned());

        let hit_id = self.hit.project_id.clone();
        let hit_icon = self.hit.icon_url.clone();
        self.images.ensure_icon(&hit_id, hit_icon.as_deref(), cx);
        if let Some(ref url) = shown_image {
            self.images.ensure_banner(url, 1120, cx);
        }
        let full_image = shown_image.clone();
        for url in &gallery {
            if Some(url) != shown_image.as_ref() {
                self.images.ensure_banner(url, 192, cx);
            }
        }
        let supported = self
            .details
            .as_ref()
            .map(|d| d.versions.as_slice())
            .unwrap_or_default();
        let chosen = supported.iter().find(|v| v.id == self.version_id);
        let has_choice = chosen.is_some();
        let installing = store.content.read(cx).is_installing(&self.hit.project_id);

        // Gallery strip
        let thumbs_el = if gallery.len() > 1 {
            let mut items = Vec::with_capacity(gallery.len());
            for (idx, url) in gallery.iter().enumerate() {
                let active = shown_image.as_deref() == Some(url.as_str());
                let thumb = cached_remote_banner(url).flatten();
                let u_click = url.clone();
                items.push(
                    div()
                        .id(("sheet-thumb", idx))
                        .w(px(76.0))
                        .h(px(44.0))
                        .flex_none()
                        .rounded(theme::r_s())
                        .overflow_hidden()
                        .bg(theme::well())
                        .border_1()
                        .border_color(if active {
                            theme::edge_focus()
                        } else {
                            theme::edge()
                        })
                        .opacity(if active { 1.0 } else { 0.55 })
                        .hover(|s| s.opacity(1.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.preview = Some(u_click.clone());
                            cx.notify();
                        }))
                        .children(thumb.map(|im| img(im).size_full().object_fit(ObjectFit::Cover))),
                );
            }
            Some(
                div()
                    .id("sheet-thumbs")
                    .w_full()
                    .flex_none()
                    .flex()
                    .gap(px(6.0))
                    .overflow_x_scroll()
                    .children(items),
            )
        } else {
            None
        };

        let this_tab = cx.entity().clone();
        let mut tabs = vec![SegmentedOption {
            value: SheetTab::Overview,
            label: tr(lang, "sheet.overview").into(),
        }];
        if !supported.is_empty() {
            tabs.push(SegmentedOption {
                value: SheetTab::Versions,
                label: format!("{} ({})", tr(lang, "sheet.versions"), supported.len()).into(),
            });
        }
        if !self.entries.is_empty() {
            tabs.push(SegmentedOption {
                value: SheetTab::Mods,
                label: format!("{} ({})", tr(lang, "sheet.mods"), self.entries.len()).into(),
            });
        }
        let show_tabs = tabs.len() > 1;
        let active_tab = if tabs.iter().any(|t| t.value == self.tab) {
            self.tab
        } else {
            SheetTab::Overview
        };

        let pack_header = div()
            .w_full()
            .flex_none()
            .px(px(18.0))
            .pt(px(16.0))
            .pb(px(12.0))
            .border_b_1()
            .border_color(theme::edge())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(div().flex_none().child(instance_icon_el(
                        &self.hit.project_id,
                        hit_icon.as_deref(),
                        44.0,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .font_family(theme::FONT_EDITORIAL)
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::BOLD)
                                    .line_height(px(22.0 * 1.15))
                                    .text_color(theme::text())
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(self.hit.title.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(theme::SIZE_SM))
                                    .text_color(theme::muted())
                                    .child(self.hit.author.clone())
                                    .child(div().text_color(theme::faint()).child("·"))
                                    .child(tr_fmt(
                                        lang,
                                        "discover.downloads",
                                        &[("count", &compact_number(lang, self.hit.downloads))],
                                    )),
                            ),
                    ),
            )
            .when(show_tabs, |el| {
                el.child(div().flex().child(segmented(
                    "sheet-tabs",
                    self.tab_track.clone(),
                    active_tab,
                    tabs,
                    SegmentedStyle {
                        small: true,
                        plain: false,
                        ..SegmentedStyle::default()
                    },
                    move |next, _, cx| {
                        this_tab.update(cx, |v, cx| {
                            v.tab = next;
                            cx.notify();
                        });
                    },
                )))
            });

        let proj_url_id = self.hit.project_id.clone();
        let this_install = cx.entity().clone();
        let can_install = !self.version_id.is_empty() && !installing;

        let scroll_body = match active_tab {
            SheetTab::Overview => div()
                .id(("sheet-scroll-overview", self.detail_gen as usize))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(18.0))
                .pt(px(14.0))
                .pb(px(14.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .w_full()
                        .flex_1()
                        .min_h(px(150.))
                        .relative()
                        .overflow_hidden()
                        .child(div().absolute().inset_0().child(render_pack_cover(
                            full_image.as_deref(),
                            hit_icon.as_deref(),
                            self.hit.color,
                            true,
                            96.,
                        ))),
                )
                .children(thumbs_el)
                .child(
                    div()
                        .text_size(px(theme::SIZE_MD))
                        .flex_none()
                        .text_color(theme::soft())
                        .line_height(px(theme::SIZE_MD * 1.5))
                        .child(self.hit.description.clone()),
                )
                .when_some(self.failure, |el, msg| {
                    let retry = cx.entity();
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(div().text_color(theme::danger()).child(msg))
                            .child(
                                Button::outline("retry-pack", tr(lang, "common.retry"))
                                    .small()
                                    .on_click(move |_, cx| {
                                        retry.update(cx, |view, cx| {
                                            view.failure = None;
                                            view.load_details(0, cx);
                                            cx.notify();
                                        })
                                    }),
                            ),
                    )
                })
                .into_any_element(),
            SheetTab::Versions => div()
                .flex_1()
                .min_h_0()
                .px(px(18.))
                .overflow_hidden()
                .child(
                    gpui::uniform_list(
                        ("sheet-versions", self.detail_gen as usize),
                        supported.len(),
                        cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                            let versions = this
                                .details
                                .as_ref()
                                .map(|d| d.versions.as_slice())
                                .unwrap_or_default();
                            range
                                .filter_map(|index| {
                                    let v = versions.get(index)?;
                                    let id = v.id.clone();
                                    let selected = this.version_id == id;
                                    Some(
                                        div()
                                            .id(("pack-release", index))
                                            .h(px(58.))
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .gap(px(12.))
                                            .px(px(12.))
                                            .border_b_1()
                                            .border_color(theme::edge())
                                            .cursor_pointer()
                                            .when(selected, |el| el.bg(theme::well()))
                                            .hover(|s| s.bg(theme::raised()))
                                            .on_click(cx.listener(move |view, _, _, cx| {
                                                view.version_select.update(cx, |select, cx| {
                                                    select.set_value(id.clone(), cx)
                                                });
                                                view.choose_version(id.clone(), cx);
                                            }))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.))
                                                    .child(
                                                        div()
                                                            .truncate()
                                                            .text_size(px(theme::SIZE_MD))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(theme::text())
                                                            .child(v.version_number.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .truncate()
                                                            .text_size(px(theme::SIZE_SM))
                                                            .text_color(theme::muted())
                                                            .child(compatibility(v)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(theme::SIZE_SM))
                                                    .text_color(theme::soft())
                                                    .child(v.version_type.clone()),
                                            )
                                            .child(
                                                div()
                                                    .w(px(16.))
                                                    .text_color(theme::text())
                                                    .when(selected, |el| {
                                                        el.child(icon("icons/check.svg", px(16.)))
                                                    }),
                                            ),
                                    )
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .size_full(),
                )
                .into_any_element(),
            SheetTab::Mods => {
                let needle = self.mods_search.read(cx).value.trim().to_lowercase();
                let search_focused = self.mods_search.read(cx).is_focused(window);
                let has_q = !self.mods_search.read(cx).value.is_empty();
                let filtered: Vec<_> = self
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| needle.is_empty() || e.title.to_lowercase().contains(&needle))
                    .map(|(i, _)| i)
                    .collect();
                let mods = if filtered.is_empty() {
                    empty_state(
                        EmptyIcon::Search,
                        tr(lang, "discover.noMods"),
                        tr(lang, "empty.nameHint"),
                        true,
                        None,
                    )
                } else {
                    gpui::uniform_list(
                        ("sheet-scroll-mods", self.detail_gen as usize),
                        filtered.len().div_ceil(2),
                        cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                            range
                                .map(|idx| {
                                    let pair =
                                        &filtered[idx * 2..(idx * 2 + 2).min(filtered.len())];
                                    let mut row = div().w_full().h(px(46.)).flex().gap(px(10.0));
                                    for &index in pair {
                                        let entry = this.entries[index].clone();
                                        this.images.ensure_icon(
                                            &entry.id,
                                            entry.icon_url.as_deref(),
                                            cx,
                                        );
                                        row = row.child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .h(px(40.0))
                                                .px(px(10.0))
                                                .rounded(theme::r_s())
                                                .bg(rgba(0xffffff06))
                                                .border_1()
                                                .border_color(rgba(0xffffff0c))
                                                .flex()
                                                .items_center()
                                                .gap(px(9.0))
                                                .child(div().flex_none().child(instance_icon_el(
                                                    &entry.id,
                                                    entry.icon_url.as_deref(),
                                                    24.0,
                                                )))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(theme::SIZE_SM))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(theme::text())
                                                        .overflow_hidden()
                                                        .text_ellipsis()
                                                        .whitespace_nowrap()
                                                        .child(entry.title.clone()),
                                                ),
                                        );
                                    }
                                    if pair.len() == 1 {
                                        row = row.child(div().flex_1());
                                    }
                                    row
                                })
                                .collect()
                        }),
                    )
                    .size_full()
                    .into_any_element()
                };

                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .px(px(18.0))
                    .pt(px(12.0))
                    .gap(px(10.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(34.0))
                            .pl(px(11.0))
                            .pr(px(7.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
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
                                    .text_color(theme::muted())
                                    .child(icon("icons/search.svg", px(13.5))),
                            )
                            .child(div().flex_1().min_w_0().child(self.mods_search.clone()))
                            .when(has_q, |el| {
                                el.child(
                                    div()
                                        .id("sheet-mods-clear")
                                        .size(px(20.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(theme::r_pill())
                                        .text_color(theme::muted())
                                        .hover(|s| s.bg(rgba(0xffffff18)).text_color(theme::text()))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mods_search
                                                .update(cx, |i, cx| i.set_value("", false, cx));
                                            cx.notify();
                                        }))
                                        .child(icon("icons/close.svg", px(10.0))),
                                )
                            }),
                    )
                    .child(div().flex_1().min_h_0().overflow_hidden().child(mods))
                    .into_any_element()
            }
        };

        let release = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.))
            .text_size(px(12.))
            .text_color(theme::soft())
            .when_some(chosen, |el, _| {
                el.child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr(lang, "sheet.packVersion")),
                )
                .child(div().w_full().child(self.version_select.clone()))
            })
            .when(
                self.failure.is_none() && self.details.is_some() && !has_choice,
                |el| {
                    if self.filter == PackFilter::default() {
                        el.child(tr(lang, "sheet.noVersion"))
                    } else {
                        el.child(tr(lang, "discover.mismatch"))
                            .child(tr(lang, "discover.mismatchHint"))
                    }
                },
            );
        let footer = div()
            .w_full()
            .flex_none()
            .pt(px(10.0))
            .px(px(16.0))
            .pb(px(16.0))
            .flex()
            .items_center()
            .justify_end()
            .gap(px(12.0))
            .min_h(px(84.))
            .child(release)
            .child(
                Button::outline("sheet-redirect", "Modrinth").on_click(move |_, cx| {
                    if let Ok(url) = cobble_core::links::modrinth_project_url(&proj_url_id) {
                        cx.open_url(&url);
                    }
                }),
            )
            .child(
                Button::primary(
                    "sheet-install",
                    if installing {
                        tr(lang, "common.installing")
                    } else {
                        tr(lang, "common.install")
                    },
                )
                .disabled(!can_install)
                .on_click(move |_, cx| {
                    this_install.update(cx, |v, cx| v.install(cx));
                }),
            );

        if self.embedded {
            return div()
                .id("project-preview")
                .w_full()
                .h_full()
                .flex()
                .flex_col()
                .rounded(theme::r_l())
                .bg(rgba(0x0e0e11ff))
                .border_1()
                .border_color(theme::edge())
                .overflow_hidden()
                .child(pack_header)
                .child(scroll_body)
                .child(
                    div()
                        .w_full()
                        .flex_none()
                        .border_t_1()
                        .border_color(theme::edge())
                        .child(footer),
                )
                .into_any_element();
        }

        let panel_inner = div()
            .id("project-sheet")
            .w(px(sheet_w))
            .h_full()
            .flex()
            .flex_col()
            .rounded(theme::r_xl())
            .bg(rgba(0x0d0d0fff))
            .border_1()
            .border_color(theme::edge_strong())
            .shadow(theme::shadow_modal())
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(pack_header)
            .child(scroll_body)
            .child(footer);

        div()
            .id("sheet-backdrop")
            .absolute()
            .inset_0()
            .pt(px(0.0))
            .pr(px(12.0))
            .pb(px(12.0))
            .pl(px(12.0))
            .bg(rgba(0x00000070))
            .occlude()
            .flex()
            .justify_end()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                    cx.emit(SheetClosed);
                }),
            )
            .child(panel_inner)
            .into_any_element()
    }
}

fn compatibility(v: &ProjectVersion) -> String {
    let loaders = v
        .loaders
        .iter()
        .filter_map(|l| parse_loader(l).map(loader_name))
        .collect::<Vec<_>>()
        .join(", ");
    if loaders.is_empty() {
        v.game_versions.join(", ")
    } else {
        format!("{} · {}", v.game_versions.join(", "), loaders)
    }
}

fn parse_loader(name: &str) -> Option<LoaderKind> {
    match name {
        "fabric" => Some(LoaderKind::Fabric),
        "quilt" => Some(LoaderKind::Quilt),
        "neoforge" => Some(LoaderKind::Neoforge),
        "forge" => Some(LoaderKind::Forge),
        _ => None,
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct PackFilter {
    pub game: Option<String>,
    pub loader: Option<LoaderKind>,
}
impl PackFilter {
    fn matches(&self, v: &ProjectVersion) -> bool {
        self.game
            .as_ref()
            .is_none_or(|g| v.game_versions.contains(g))
            && v.loaders
                .iter()
                .filter_map(|l| parse_loader(l))
                .any(|l| self.loader.is_none_or(|wanted| wanted == l))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_and_loader_must_match_the_same_release() {
        let release = |game: &str, loader: &str| ProjectVersion {
            id: String::new(),
            project_id: String::new(),
            name: String::new(),
            version_number: String::new(),
            version_type: "release".into(),
            game_versions: vec![game.into()],
            loaders: vec![loader.into()],
            files: vec![],
            dependencies: vec![],
        };
        let versions = [
            release("1.21", "fabric"),
            release("1.20", "forge"),
            release("1.20", "unsupported"),
        ];
        let mut filter = PackFilter::default();
        assert_eq!(versions.iter().filter(|v| filter.matches(v)).count(), 2);
        filter.game = Some("1.20".into());
        assert_eq!(versions.iter().filter(|v| filter.matches(v)).count(), 1);
        filter.loader = Some(LoaderKind::Fabric);
        assert!(!versions.iter().any(|v| filter.matches(v)));
        filter.loader = Some(LoaderKind::Forge);
        assert_eq!(versions.iter().filter(|v| filter.matches(v)).count(), 1);
    }
}
