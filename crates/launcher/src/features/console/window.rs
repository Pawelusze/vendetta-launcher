use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use cobble_core::console::{ConsoleLine, Level};
use gpui::{
    AnyElement, App, AppContext, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable,
    FontWeight, HighlightStyle, InteractiveElement, IntoElement, KeyDownEvent, ListAlignment,
    ListOffset, ListState, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Task, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions, div, list, point,
    prelude::FluentBuilder, px, rgba, size,
};

use crate::app::macos;
use crate::features::console::logcolor::colorize;
use crate::features::console::profiler::ProfilerView;
use crate::features::shell::window_controls::{
    drag_area, leading_padding, resize_edges, window_controls,
};
use crate::i18n::format::clock_time;
use crate::i18n::tr;
use crate::state::instances::InstancesState;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, SegmentedTrack, segmented};
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView};
use crate::ui::text_input::{TextInput, TextInputEvent};

const CAPACITY: usize = 6000;
const VISIBLE: usize = 1800;
const STICK_DISTANCE: f32 = 48.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConsoleTab {
    Console,
    Profiler,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LogFilter {
    All,
    Error,
    Warn,
}

type StyledLine = (SharedString, Vec<(Range<usize>, HighlightStyle)>);

#[derive(Clone)]
pub struct PreparedLine {
    pub id: u64,
    pub level: Level,
    pub source: String,
    pub message: SharedString,
    pub formatted_time: SharedString,
    pub styled: Option<StyledLine>,
}

impl PreparedLine {
    fn from_core(line: ConsoleLine) -> Self {
        let formatted_time: SharedString = line
            .timestamp
            .map(clock_time)
            .or(line.time)
            .unwrap_or_default()
            .into();
        let styled = colorize(&line.message).map(|parts| {
            let mut plain = String::with_capacity(line.message.len());
            let mut highlights = Vec::new();
            for seg in parts {
                let start = plain.len();
                plain.push_str(&seg.text);
                let end = plain.len();
                if end > start && (seg.color.is_some() || seg.bold) {
                    highlights.push((
                        start..end,
                        HighlightStyle {
                            color: seg.color.map(|c| rgba(c).into()),
                            font_weight: seg.bold.then_some(FontWeight::SEMIBOLD),
                            ..Default::default()
                        },
                    ));
                }
            }
            (plain.into(), highlights)
        });
        Self {
            id: line.id,
            level: line.level,
            source: line.source,
            message: line.message.into(),
            formatted_time,
            styled,
        }
    }

    fn matches(&self, needle_lower: &str) -> bool {
        contains_ci(&self.source, needle_lower) || contains_ci(&self.message, needle_lower)
    }
}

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

#[derive(Default)]
pub struct ConsoleState {
    pub target: String,
    pub lines: VecDeque<Arc<PreparedLine>>,
    pub error_count: usize,
    pub warn_count: usize,
    pub version: u64,
    pub window: Option<WindowHandle<ConsoleWindowView>>,
    opening: Option<gpui::Task<()>>,
}

impl ConsoleState {
    pub fn load(&mut self, id: String, cx: &mut Context<Self>) {
        self.target = id.clone();
        let loaded = if id.is_empty() {
            Vec::new()
        } else {
            AppStore::of(cx).bridge.core.console.lines(&id)
        };
        let skip = loaded.len().saturating_sub(CAPACITY);
        self.lines.clear();
        self.error_count = 0;
        self.warn_count = 0;
        for raw in loaded.into_iter().skip(skip) {
            match raw.level {
                Level::Error => self.error_count += 1,
                Level::Warn => self.warn_count += 1,
                _ => {}
            }
            self.lines.push_back(Arc::new(PreparedLine::from_core(raw)));
        }
        self.version = self.version.wrapping_add(1);
        cx.notify();
    }

    pub fn append_lines(
        &mut self,
        instance: &str,
        incoming: Vec<ConsoleLine>,
        cx: &mut Context<Self>,
    ) {
        if instance != self.target || incoming.is_empty() {
            return;
        }
        for raw in incoming {
            match raw.level {
                Level::Error => self.error_count += 1,
                Level::Warn => self.warn_count += 1,
                _ => {}
            }
            self.lines.push_back(Arc::new(PreparedLine::from_core(raw)));
        }
        while self.lines.len() > CAPACITY {
            if let Some(old) = self.lines.pop_front() {
                match old.level {
                    Level::Error => self.error_count = self.error_count.saturating_sub(1),
                    Level::Warn => self.warn_count = self.warn_count.saturating_sub(1),
                    _ => {}
                }
            }
        }
        self.version = self.version.wrapping_add(1);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.lines.clear();
        self.error_count = 0;
        self.warn_count = 0;
        if !self.target.is_empty() {
            AppStore::of(cx).bridge.core.console.clear(&self.target);
        }
        self.version = self.version.wrapping_add(1);
        cx.notify();
    }

    pub fn open_errors(instance_id: String, cx: &mut App) {
        Self::open_with_filter(instance_id, true, cx);
    }

    pub fn open(instance_id: String, cx: &mut App) {
        Self::open_with_filter(instance_id, false, cx);
    }

    fn open_with_filter(instance_id: String, errors_only: bool, cx: &mut App) {
        let store = AppStore::of(cx);
        store.bridge.core.console.set_target(instance_id.clone());
        store.console.update(cx, |s, cx| s.load(instance_id, cx));

        let want_errors = errors_only && store.console.read(cx).error_count > 0;
        if let Some(handle) = store.console.read(cx).window {
            let focused = handle.update(cx, |view, window, cx| {
                view.tab = ConsoleTab::Console;
                if want_errors {
                    view.filter = LogFilter::Error;
                }
                view.on_target_loaded(cx);
                window.activate_window();
            });
            if focused.is_ok() {
                return;
            }
            store.console.update(cx, |s, _| s.window = None);
        }

        store.bridge.console_watching.store(true, Ordering::Relaxed);
        let lang = store.lang(cx);
        let bounds = WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(theme::CONSOLE_WIDTH), px(theme::CONSOLE_HEIGHT)),
            cx,
        ));
        let options = WindowOptions {
            window_bounds: Some(bounds),
            window_min_size: Some(size(
                px(theme::CONSOLE_MIN_WIDTH),
                px(theme::CONSOLE_MIN_HEIGHT),
            )),
            titlebar: Some(TitlebarOptions {
                title: Some(tr(lang, "console.title").into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(18.0), px(19.0))),
            }),
            window_background: WindowBackgroundAppearance::Opaque,
            focus: true,
            show: true,
            ..Default::default()
        };

        if store.console.read(cx).opening.is_some() {
            return;
        }
        let window = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let mut view = ConsoleWindowView::new(window, cx);
                if want_errors {
                    view.filter = LogFilter::Error;
                    view.rebuild_shown(cx);
                }
                view
            })
        });
        store.console.update(cx, |s, cx| {
            s.opening = Some(cx.spawn(async move |this, cx| {
                let handle = window.await.ok();
                let _ = this.update(cx, |s, _| {
                    s.window = handle;
                    s.opening = None;
                });
            }));
        });
    }

    pub fn close_window(cx: &mut App) {
        let store = AppStore::of(cx);
        store
            .bridge
            .console_watching
            .store(false, Ordering::Relaxed);
        let handle = store.console.update(cx, |s, _| s.window.take());
        if let Some(handle) = handle {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }
}

pub struct ConsoleWindowView {
    tab: ConsoleTab,
    tab_track: SegmentedTrack,
    filter: LogFilter,
    filter_track: SegmentedTrack,
    search_input: Entity<TextInput>,
    instance_select: Entity<SelectView>,
    profiler: Option<Entity<ProfilerView>>,
    last_target: String,
    shown: Arc<Vec<Arc<PreparedLine>>>,
    shown_key: (u64, LogFilter, String),
    list_state: ListState,
    following: bool,
    copied: bool,
    _copied_timer: Option<Task<()>>,
    focus_handle: FocusHandle,
}

impl ConsoleWindowView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        macos::force_dark_appearance(window);

        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let target = store.console.read(cx).target.clone();

        let search_input = cx.new(|cx| {
            let mut inp = TextInput::new(tr(lang, "common.search"), cx);
            inp.bare = true;
            inp.font_size = theme::SIZE_MD;
            inp
        });
        cx.subscribe(&search_input, |this, _, event, cx| match event {
            TextInputEvent::Change => {
                this.rebuild_shown(cx);
                cx.notify();
            }
            TextInputEvent::Escape if !this.search_input.read(cx).value.is_empty() => {
                this.search_input
                    .update(cx, |inp, cx| inp.set_value("", false, cx));
                this.rebuild_shown(cx);
                cx.notify();
            }
            _ => {}
        })
        .detach();

        let picker_opts = live_options(&store.instances, &target, cx);
        let instance_select = cx.new(|cx| {
            SelectView::new(
                "console-inst",
                target.clone(),
                picker_opts,
                SelectStyle {
                    header_picker: true,
                    ..SelectStyle::default()
                },
                cx,
            )
        });
        cx.subscribe(&instance_select, |this, _, SelectChange(id), cx| {
            let id = id.clone();
            AppStore::of(cx).console.update(cx, |c, cx| c.load(id, cx));
            this.on_target_loaded(cx);
        })
        .detach();

        let list_state = ListState::new(0, ListAlignment::Top, px(360.0));
        let weak_self = cx.entity().downgrade();
        let ls_ref = list_state.clone();
        list_state.set_scroll_handler(move |event, _, cx| {
            let count = event.count;
            let visible_end = event.visible_range.end;
            let weak = weak_self.clone();
            let ls = ls_ref.clone();
            // Defer reading ListState offsets until GPUI releases its mutable borrow.
            cx.defer(move |cx| {
                let max_y = f32::from(ls.max_offset_for_scrollbar().y);
                let cur_y = -f32::from(ls.scroll_px_offset_for_scrollbar().y);
                let at_bottom =
                    count == 0 || (visible_end >= count && (max_y - cur_y) < STICK_DISTANCE);
                let _ = weak.update(cx, |view, cx| {
                    if view.following != at_bottom {
                        view.following = at_bottom;
                        cx.notify();
                    }
                });
            });
        });

        window.on_window_should_close(cx, move |_, cx| {
            let store = AppStore::of(cx);
            store
                .bridge
                .console_watching
                .store(false, Ordering::Relaxed);
            store.console.update(cx, |s, _| s.window = None);
            true
        });

        cx.observe(&store.console, |this, console, cx| {
            let next_target = console.read(cx).target.clone();
            if next_target != this.last_target {
                this.last_target = next_target;
                this.following = true;
            }
            this.sync_picker(cx);
            this.rebuild_shown(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&store.instances, |this, _, cx| {
            this.sync_picker(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&store.settings, |this, settings, cx| {
            let lang = settings.read(cx).language();
            this.search_input
                .update(cx, |inp, _| inp.set_placeholder(tr(lang, "common.search")));
            cx.notify();
        })
        .detach();

        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let mut view = Self {
            tab: ConsoleTab::Console,
            tab_track: SegmentedTrack::new(),
            filter: LogFilter::All,
            filter_track: SegmentedTrack::new(),
            search_input,
            instance_select,
            profiler: None,
            last_target: target,
            shown: Arc::new(Vec::new()),
            shown_key: (u64::MAX, LogFilter::All, String::new()),
            list_state,
            following: true,
            copied: false,
            _copied_timer: None,
            focus_handle,
        };
        view.rebuild_shown(cx);
        view
    }

    pub fn on_target_loaded(&mut self, cx: &mut Context<Self>) {
        self.following = true;
        self.sync_picker(cx);
        self.rebuild_shown(cx);
        cx.notify();
    }

    fn sync_picker(&mut self, cx: &mut Context<Self>) {
        let store = AppStore::of(cx);
        let target = store.console.read(cx).target.clone();
        let opts = live_options(&store.instances, &target, cx);
        self.instance_select.update(cx, |sel, cx| {
            sel.options = opts;
            sel.value = target.clone();
            cx.notify();
        });
        if let Some(ref profiler) = self.profiler {
            profiler.update(cx, |p, cx| p.set_instance(target, cx));
        }
    }

    fn rebuild_shown(&mut self, cx: &mut Context<Self>) {
        let store = AppStore::of(cx);
        let state = store.console.read(cx);
        let search = self.search_input.read(cx).value.trim().to_lowercase();
        let same_query = self.shown_key.1 == self.filter && self.shown_key.2 == search;
        let key = (state.version, self.filter, search.clone());
        if key == self.shown_key {
            return;
        }
        self.shown_key = key;

        let filtered: Vec<Arc<PreparedLine>> = if self.filter == LogFilter::All && search.is_empty()
        {
            let skip = state.lines.len().saturating_sub(VISIBLE);
            state.lines.iter().skip(skip).map(Arc::clone).collect()
        } else {
            let mut matched: Vec<Arc<PreparedLine>> = state
                .lines
                .iter()
                .rev()
                .filter(|line| {
                    let level_ok = match self.filter {
                        LogFilter::All => true,
                        LogFilter::Error => line.level == Level::Error,
                        LogFilter::Warn => line.level == Level::Warn,
                    };
                    level_ok && (search.is_empty() || line.matches(&search))
                })
                .take(VISIBLE)
                .map(Arc::clone)
                .collect();
            matched.reverse();
            matched
        };

        let old_shown = Arc::clone(&self.shown);
        let new_len = filtered.len();
        self.shown = Arc::new(filtered);

        // Preserve measured row heights and scroll position when only appending lines.
        let spliced = if same_query && !old_shown.is_empty() && new_len > 0 {
            let prev_last_id = old_shown.last().unwrap().id;
            let prev_first_id = old_shown.first().unwrap().id;
            let new_first_id = self.shown.first().unwrap().id;
            if new_first_id == prev_first_id && new_len >= old_shown.len() {
                let added = new_len - old_shown.len();
                if added > 0 {
                    self.list_state
                        .splice(old_shown.len()..old_shown.len(), added);
                }
                true
            } else if let Some(prev_last_pos) =
                self.shown.iter().rposition(|l| l.id == prev_last_id)
            {
                let kept = prev_last_pos + 1;
                if kept <= old_shown.len() {
                    let dropped = old_shown.len() - kept;
                    let added = new_len - kept;
                    if dropped > 0 {
                        self.list_state.splice(0..dropped, 0);
                    }
                    if added > 0 {
                        self.list_state.splice(kept..kept, added);
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        if !spliced {
            self.list_state.reset(new_len);
        }
        if self.following && new_len > 0 {
            self.list_state.scroll_to(ListOffset {
                item_ix: new_len,
                offset_in_item: px(0.0),
            });
        }
    }

    fn jump_to_end(&mut self, cx: &mut Context<Self>) {
        self.following = true;
        let len = self.shown.len();
        if len > 0 {
            self.list_state.scroll_to(ListOffset {
                item_ix: len,
                offset_in_item: px(0.0),
            });
        }
        cx.notify();
    }

    fn copy_visible(&mut self, cx: &mut Context<Self>) {
        let text = self
            .shown
            .iter()
            .map(|line| {
                let lvl = match line.level {
                    Level::Debug => "debug",
                    Level::Info => "info",
                    Level::Warn => "warn",
                    Level::Error => "error",
                };
                format!(
                    "[{}] [{}] {}: {}",
                    line.formatted_time, lvl, line.source, line.message
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        self._copied_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1400))
                .await;
            let _ = this.update(cx, |view, cx| {
                view.copied = false;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn clear_logs(&mut self, cx: &mut Context<Self>) {
        AppStore::of(cx).console.update(cx, |c, cx| c.clear(cx));
        self.following = true;
        self.rebuild_shown(cx);
        cx.notify();
    }

    fn reveal_log_file(&self, cx: &App) {
        let store = AppStore::of(cx);
        let target = store.console.read(cx).target.clone();
        if !target.is_empty() && store.bridge.core.instances.get(&target).is_ok() {
            cx.reveal_path(&store.bridge.core.paths.game_log(&target));
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            if self.instance_select.update(cx, |s, cx| s.close(cx)) {
                cx.stop_propagation();
                return;
            }
            if !self.search_input.read(cx).value.is_empty() {
                self.search_input
                    .update(cx, |inp, cx| inp.set_value("", false, cx));
                self.rebuild_shown(cx);
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if self.tab == ConsoleTab::Profiler {
                self.tab = ConsoleTab::Console;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            return;
        }

        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform || ks.modifiers.control;
        if cmd && key == "f" && self.tab == ConsoleTab::Console {
            self.search_input.focus_handle(cx).focus(window, cx);
            cx.stop_propagation();
            return;
        }

        let search_focused = self.search_input.read(cx).is_focused(window);
        if !search_focused && !self.instance_select.read(cx).open && !cmd && !ks.modifiers.alt {
            match key {
                "left" | "right" => {
                    self.tab = match self.tab {
                        ConsoleTab::Console => ConsoleTab::Profiler,
                        ConsoleTab::Profiler => ConsoleTab::Console,
                    };
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "up" | "down" | "pageup" | "pagedown" | "home" | "end"
                    if self.tab == ConsoleTab::Console && !self.shown.is_empty() =>
                {
                    let len = self.shown.len();
                    let cur = self.list_state.logical_scroll_top().item_ix;
                    match key {
                        "home" => {
                            self.following = false;
                            self.list_state.scroll_to(ListOffset {
                                item_ix: 0,
                                offset_in_item: px(0.0),
                            });
                        }
                        "end" => {
                            self.jump_to_end(cx);
                        }
                        "up" => {
                            self.following = false;
                            let target = cur.saturating_sub(3);
                            self.list_state.scroll_to(ListOffset {
                                item_ix: target,
                                offset_in_item: px(0.0),
                            });
                        }
                        "down" => {
                            let target = (cur + 3).min(len);
                            if target >= len {
                                self.jump_to_end(cx);
                            } else {
                                self.following = false;
                                self.list_state.scroll_to(ListOffset {
                                    item_ix: target,
                                    offset_in_item: px(0.0),
                                });
                            }
                        }
                        "pageup" => {
                            self.following = false;
                            let target = cur.saturating_sub(24);
                            self.list_state.scroll_to(ListOffset {
                                item_ix: target,
                                offset_in_item: px(0.0),
                            });
                        }
                        "pagedown" => {
                            let target = (cur + 24).min(len);
                            if target >= len {
                                self.jump_to_end(cx);
                            } else {
                                self.following = false;
                                self.list_state.scroll_to(ListOffset {
                                    item_ix: target,
                                    offset_in_item: px(0.0),
                                });
                            }
                        }
                        _ => {}
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        // Typeahead into search box when viewing console logs
        if self.tab == ConsoleTab::Console
            && !self.search_input.read(cx).is_focused(window)
            && !event.keystroke.modifiers.platform
            && !event.keystroke.modifiers.control
            && !event.keystroke.modifiers.alt
            && let Some(ref text) = event.keystroke.key_char
            && text.chars().all(|c| !c.is_control())
            && !text.is_empty()
        {
            self.search_input
                .update(cx, |inp, cx| inp.inject_text(text, window, cx));
            self.rebuild_shown(cx);
            cx.stop_propagation();
            cx.notify();
        }
    }
}

impl Focusable for ConsoleWindowView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn live_options(instances: &Entity<InstancesState>, target: &str, cx: &App) -> Vec<SelectOption> {
    let state = instances.read(cx);
    state
        .list
        .iter()
        .filter(|i| state.is_busy(&i.id) || i.id == target)
        .map(|i| SelectOption::new(i.id.clone(), i.name.clone()))
        .collect()
}

fn with_count(label: &str, count: usize) -> SharedString {
    if count > 0 {
        format!("{label} {count}").into()
    } else {
        label.to_owned().into()
    }
}

fn render_log_line(line: &PreparedLine) -> AnyElement {
    let (row_bg, bar_color, text_color) = match line.level {
        Level::Error => (
            rgba(0xd9484810).into(),
            Some(rgba(0xd95353ff)),
            theme::log_error(),
        ),
        Level::Warn => (
            rgba(0xd99b260c).into(),
            Some(rgba(0xd49a3aff)),
            theme::log_warning(),
        ),
        Level::Debug => (gpui::transparent_black(), None, rgba(0x63636bff).into()),
        Level::Info => (gpui::transparent_black(), None, rgba(0xd4d4d8ff).into()),
    };

    let msg_el: AnyElement = if let Some((plain, highlights)) = &line.styled {
        StyledText::new(plain.clone())
            .with_highlights(highlights.iter().cloned())
            .into_any_element()
    } else {
        line.message.clone().into_any_element()
    };

    div()
        .id(("log-line", line.id))
        .w_full()
        .flex()
        .gap(px(12.0))
        .px(px(18.0))
        .py(px(1.5))
        .bg(row_bg)
        .hover(|s| s.bg(theme::raised()))
        .child(
            div()
                .w(px(3.0))
                .flex_none()
                .py(px(2.0))
                .when_some(bar_color, |el, col| {
                    el.child(div().w(px(2.5)).h_full().rounded(theme::r_xs()).bg(col))
                }),
        )
        .child(
            div()
                .w(px(64.0))
                .flex_none()
                .text_color(rgba(0x52525bff))
                .whitespace_nowrap()
                .child(line.formatted_time.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(text_color)
                .line_height(px(theme::SIZE_SM * 1.58))
                .child(msg_el),
        )
        .into_any_element()
}

fn tool_outline_btn(
    id: &'static str,
    label: SharedString,
    disabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .h(px(30.0))
        .px(px(12.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::r_pill())
        .border_1()
        .border_color(if disabled {
            theme::edge()
        } else {
            theme::edge_strong()
        })
        .font_family(theme::FONT_DISPLAY)
        .text_size(px(theme::SIZE_SM))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .text_color(if disabled {
            theme::faint()
        } else {
            theme::text()
        })
        .when(!disabled, |el| {
            el.hover(|s| s.bg(theme::raised()).border_color(theme::edge_focus()))
                .on_click(move |_, window, cx| on_click(window, cx))
        })
        .child(label)
        .into_any_element()
}

impl Render for ConsoleWindowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let (target, error_count, warn_count) = {
            let c = store.console.read(cx);
            (c.target.clone(), c.error_count, c.warn_count)
        };

        let (live_count, current_name, current_version) = {
            let insts = store.instances.read(cx);
            let live = insts.list.iter().filter(|i| insts.is_busy(&i.id)).count();
            let cur = insts.list.iter().find(|i| i.id == target);
            (
                live,
                cur.map(|i| i.name.clone()).unwrap_or_default(),
                cur.map(|i| i.game_version.clone()),
            )
        };

        let this_tab = cx.entity().clone();
        let tab_seg = segmented(
            "console-view",
            self.tab_track.clone(),
            self.tab,
            vec![
                SegmentedOption {
                    value: ConsoleTab::Console,
                    label: tr(lang, "console.log").into(),
                },
                SegmentedOption {
                    value: ConsoleTab::Profiler,
                    label: tr(lang, "console.profiler").into(),
                },
            ],
            SegmentedStyle::default(),
            move |next, _, cx| {
                this_tab.update(cx, |v, cx| {
                    v.tab = next;
                    cx.notify();
                });
            },
        );

        let identity: AnyElement = if live_count >= 2 {
            div()
                .w(px(180.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.instance_select.clone())
                .into_any_element()
        } else {
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_size(px(theme::SIZE_LG))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .child(current_name),
                )
                .when_some(current_version, |el, ver| {
                    el.child(
                        div()
                            .flex_none()
                            .text_size(px(theme::SIZE_MD))
                            .text_color(theme::muted())
                            .child(ver),
                    )
                })
                .into_any_element()
        };

        let header = div()
            .id("console-header")
            .flex_none()
            .min_h(px(54.0))
            .pl(px(leading_padding()))
            .pr(px(18.0))
            .flex()
            .items_center()
            .gap(px(16.0))
            .on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else if event.click_count == 1 {
                    window.start_window_move();
                }
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .child(identity),
            )
            .child(
                div()
                    .flex_none()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(tab_seg),
            )
            .child(drag_area().flex_1().min_w_0().h(px(54.0)))
            .children(window_controls(window));

        let body: AnyElement = match self.tab {
            ConsoleTab::Profiler => {
                let target_now = target.clone();
                let profiler = self
                    .profiler
                    .get_or_insert_with(|| cx.new(|cx| ProfilerView::new(target_now.clone(), cx)))
                    .clone();
                profiler.update(cx, |p, cx| p.set_instance(target_now, cx));
                profiler.into_any_element()
            }
            ConsoleTab::Console => {
                self.profiler = None;
                let this_flt = cx.entity().clone();
                let filter_seg = segmented(
                    "console-filter",
                    self.filter_track.clone(),
                    self.filter,
                    vec![
                        SegmentedOption {
                            value: LogFilter::All,
                            label: tr(lang, "console.all").into(),
                        },
                        SegmentedOption {
                            value: LogFilter::Error,
                            label: with_count(tr(lang, "console.errors"), error_count),
                        },
                        SegmentedOption {
                            value: LogFilter::Warn,
                            label: with_count(tr(lang, "console.warnings"), warn_count),
                        },
                    ],
                    SegmentedStyle {
                        small: true,
                        ..SegmentedStyle::default()
                    },
                    move |next, _, cx| {
                        this_flt.update(cx, |v, cx| {
                            v.filter = next;
                            v.rebuild_shown(cx);
                            cx.notify();
                        });
                    },
                );

                let this_copy = cx.entity().clone();
                let this_log = cx.entity().clone();
                let this_clear = cx.entity().clone();
                let copy_label: SharedString = if self.copied {
                    tr(lang, "console.copied").into()
                } else {
                    tr(lang, "console.copy").into()
                };

                let has_any_lines = !store.console.read(cx).lines.is_empty();
                let has_visible_lines = !self.shown.is_empty();
                let search_focused = self.search_input.read(cx).is_focused(window);
                let has_query = !self.search_input.read(cx).value.is_empty();

                let search_box = div()
                    .flex_1()
                    .min_w(px(90.0))
                    .h(px(30.0))
                    .pl(px(11.0))
                    .pr(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .rounded(theme::r_pill())
                    .bg(if search_focused {
                        rgba(0xffffff10)
                    } else {
                        rgba(0xffffff08)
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
                            .child(icon("icons/search.svg", px(13.5))),
                    )
                    .child(div().flex_1().min_w_0().child(self.search_input.clone()))
                    .when(has_query, |el| {
                        el.child(
                            div()
                                .id("console-clear-q")
                                .size(px(20.0))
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
                                    this.rebuild_shown(cx);
                                    cx.notify();
                                }))
                                .child(icon("icons/close.svg", px(9.5))),
                        )
                    });

                let tools = div()
                    .flex_none()
                    .pt(px(2.0))
                    .px(px(18.0))
                    .pb(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(filter_seg)
                    .child(search_box)
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .gap(px(6.0))
                            .child(tool_outline_btn(
                                "console-copy",
                                copy_label,
                                !has_visible_lines,
                                move |_, cx| {
                                    this_copy.update(cx, |v, cx| v.copy_visible(cx));
                                },
                            ))
                            .child(tool_outline_btn(
                                "console-logfile",
                                tr(lang, "console.logFile").into(),
                                target.is_empty(),
                                move |_, cx| {
                                    this_log.read(cx).reveal_log_file(cx);
                                },
                            ))
                            .child(tool_outline_btn(
                                "console-clear",
                                tr(lang, "console.clear").into(),
                                !has_any_lines,
                                move |_, cx| {
                                    this_clear.update(cx, |v, cx| v.clear_logs(cx));
                                },
                            )),
                    );

                let shown = self.shown.clone();
                let is_empty = shown.is_empty();
                let lines_area = if is_empty {
                    let filtered = !store.console.read(cx).lines.is_empty();
                    let (illustration, title, hint) = if filtered {
                        (EmptyIcon::Search, "console.noMatch", "empty.searchHint")
                    } else {
                        (EmptyIcon::Terminal, "console.idle", "console.empty")
                    };
                    div()
                        .flex_1()
                        .min_h_0()
                        .border_t_1()
                        .border_color(theme::edge())
                        .bg(rgba(0x0b0b0dff))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(empty_state(
                            illustration,
                            tr(lang, title),
                            tr(lang, hint),
                            true,
                            None,
                        ))
                        .into_any_element()
                } else {
                    let list_el = list(self.list_state.clone(), move |ix, _, _| {
                        match shown.get(ix) {
                            Some(line) => render_log_line(line),
                            None => div().into_any_element(),
                        }
                    })
                    .size_full()
                    .pt(px(10.0))
                    .pb(px(18.0));

                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .border_t_1()
                        .border_color(theme::edge())
                        .bg(rgba(0x0b0b0dff))
                        .font_family(theme::FONT_MONO)
                        .text_size(px(theme::SIZE_SM))
                        .child(list_el)
                        .when(!self.following, |el| {
                            let this_jump = cx.entity().clone();
                            el.child(
                                div()
                                    .id("console-jump")
                                    .absolute()
                                    .right(px(24.0))
                                    .bottom(px(16.0))
                                    .h(px(32.0))
                                    .px(px(16.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(theme::r_pill())
                                    .bg(theme::primary())
                                    .hover(|s| s.bg(theme::primary_hover()))
                                    .text_color(theme::on_primary())
                                    .font_family(theme::FONT_DISPLAY)
                                    .text_size(px(theme::SIZE_MD))
                                    .font_weight(FontWeight::MEDIUM)
                                    .on_click(move |_, _, cx| {
                                        this_jump.update(cx, |v, cx| v.jump_to_end(cx));
                                    })
                                    .child(tr(lang, "console.bottom")),
                            )
                        })
                        .into_any_element()
                };

                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(tools)
                    .child(lines_area)
                    .into_any_element()
            }
        };

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme::bg())
            .text_color(theme::text())
            .font_family(theme::FONT_BODY)
            .text_size(px(theme::SIZE_BASE))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .children(resize_edges(window))
    }
}
