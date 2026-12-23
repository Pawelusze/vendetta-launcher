mod contents_cache;
mod releases;
mod render;

use std::time::Duration;

use cobble_core::catalog::{self, PackEntry, ProjectDetails, SearchHit};
use gpui::{AppContext, Context, Entity, EventEmitter, KeyDownEvent, Task, Window};

use self::contents_cache::CONTENTS_CACHE;
pub use self::releases::PackFilter;
use crate::i18n::{error_message, tr};
use crate::state::image_queue::ImageQueue;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::segmented::SegmentedTrack;
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView};
use crate::ui::text_input::{TextInput, TextInputEvent};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SheetTab {
    Overview,
    Versions,
    Mods,
}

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
            let res = bridge.project_details(id).await;
            let _ = this.update(cx, |view, cx| {
                if view.detail_gen != ticket {
                    return;
                }
                match res {
                    Ok(details) => {
                        view.apply_details(details, cx);
                        cx.notify();
                    }
                    Err(err) => {
                        let lang = AppStore::of(cx).lang(cx);
                        view.failure = Some(error_message(lang, err.code()));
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
            let res = bridge.pack_contents(vid.clone()).await;
            if let Ok(loaded) = res {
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
