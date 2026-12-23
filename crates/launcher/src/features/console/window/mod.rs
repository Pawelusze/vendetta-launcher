mod render;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use cobble_core::console::Level;
use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable, KeyDownEvent,
    ListAlignment, ListOffset, ListState, Task, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, point, px, size,
};

use crate::features::console::profiler::ProfilerView;
use crate::i18n::tr;
use crate::macos;
use crate::state::console::{OpenConsole, PreparedLine};
use crate::state::instances::InstancesState;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::segmented::SegmentedTrack;
use crate::ui::select::{SelectChange, SelectOption, SelectStyle, SelectView};
use crate::ui::text_input::{TextInput, TextInputEvent};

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

pub fn open(request: &OpenConsole, cx: &mut App) {
    let instance_id = request.instance_id.clone();
    let store = AppStore::of(cx);
    store.console.update(cx, |s, cx| s.watch(instance_id, cx));

    let want_errors = request.errors_only && store.console.read(cx).error_count > 0;
    let existing = store
        .console
        .read(cx)
        .window
        .and_then(|handle| handle.downcast::<ConsoleWindowView>());
    if let Some(handle) = existing {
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
            let handle = window.await.ok().map(Into::into);
            let _ = this.update(cx, |s, _| {
                s.window = handle;
                s.opening = None;
            });
        }));
    });
}

pub fn close(cx: &mut App) {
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
