use std::f32::consts::PI;
use std::time::{Duration, Instant};

use cobble_core::instances::Instance;
use cobble_core::runner::TaskState;
use cobble_core::runner::profiler::Sample;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FontWeight, InteractiveElement,
    IntoElement, MouseButton, ParentElement, PathBuilder, Pixels, Render,
    StatefulInteractiveElement, Styled, Task, Window, canvas, div, point, prelude::FluentBuilder,
    px, rgba,
};

use crate::anim;
use crate::features::accounts::skin_bust::SkinBustView;
use crate::i18n::format::{decimal, gigabytes, task_label};
use crate::i18n::{Language, tr};
use crate::render::surface::glass_panel;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::icon::icon;
use crate::ui::label::{LabelColor, eyebrow};
use crate::ui::tooltip::tooltip_text;

const SAMPLE_MS: u64 = 1500;
const BYTES_PER_MB: f64 = 1024.0 * 1024.0;
const HOT: f32 = 85.0;
const FULL_WIDTH: f32 = 576.0;
const MORPH_MS: f32 = 560.0;
const ISLAND_PANEL_ID: u64 = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum IslandMode {
    Idle,
    Working,
    Running,
}

pub struct IslandView {
    bust: Option<Entity<SkinBustView>>,
    sample: Option<Sample>,
    polling_id: Option<String>,
    _poll_task: Option<Task<()>>,
    last_mode: IslandMode,
    from_size: (f32, f32),
    to_size: (f32, f32),
    morph_start: Option<Instant>,
    spin_origin: Instant,
    window_active: bool,
    progress_from: f32,
    progress_to: f32,
    progress_start: Option<Instant>,
    armed_kill: bool,
    armed_kill_at: Option<Instant>,
}

impl IslandView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        cx.observe(&store.accounts, |this, accounts, cx| {
            if let Some(ref bust) = this.bust {
                let active = accounts.read(cx).active().cloned();
                bust.update(cx, |b, cx| b.set_account(active.as_ref(), cx));
            }
            cx.notify();
        })
        .detach();
        Self {
            bust: None,
            sample: None,
            polling_id: None,
            _poll_task: None,
            last_mode: IslandMode::Idle,
            from_size: (176.0, 54.0),
            to_size: (176.0, 54.0),
            morph_start: None,
            spin_origin: Instant::now(),
            window_active: true,
            progress_from: 0.25,
            progress_to: 0.25,
            progress_start: None,
            armed_kill: false,
            armed_kill_at: None,
        }
    }

    pub fn sync_polling(&mut self, instance_id: &str, running: bool, cx: &mut Context<Self>) {
        if !running {
            if self.polling_id.is_some() || self.sample.is_some() {
                self.polling_id = None;
                self._poll_task = None;
                self.sample = None;
            }
            return;
        }
        if self.polling_id.as_deref() == Some(instance_id) {
            return;
        }
        self.polling_id = Some(instance_id.to_owned());
        let id = instance_id.to_owned();
        let bridge = AppStore::of(cx).bridge;
        self._poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let active = this
                    .read_with(cx, |view, _| {
                        view.polling_id.as_deref() == Some(id.as_str()) && view.window_active
                    })
                    .unwrap_or(false);
                if active {
                    let core = bridge.core.clone();
                    let id_req = id.clone();
                    let sample = bridge
                        .runtime
                        .spawn(async move { core.runner.sample(id_req).await })
                        .await
                        .ok()
                        .flatten();
                    let keep = this
                        .update(cx, |view, cx| {
                            if view.polling_id.as_deref() != Some(id.as_str()) {
                                return false;
                            }
                            view.sample = sample;
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !keep {
                        break;
                    }
                } else if this
                    .read_with(cx, |view, _| {
                        view.polling_id.as_deref() != Some(id.as_str())
                    })
                    .unwrap_or(true)
                {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(SAMPLE_MS))
                    .await;
            }
        }));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_island(
        &mut self,
        instance: &Instance,
        task: &TaskState,
        progress: Option<f32>,
        room: f32,
        disabled: bool,
        lang: Language,
        on_play: impl Fn(&mut Window, &mut App) + 'static,
        on_cancel: impl Fn(&mut Window, &mut App) + 'static,
        on_console: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.window_active = window.is_window_active();
        let mode = match task {
            TaskState::Running { .. } => IslandMode::Running,
            TaskState::Preparing | TaskState::Downloading { .. } | TaskState::Starting => {
                IslandMode::Working
            }
            TaskState::Idle | TaskState::Failed { .. } => IslandMode::Idle,
        };
        let cancellable = matches!(task, TaskState::Preparing | TaskState::Downloading { .. });
        self.sync_polling(&instance.id, mode == IslandMode::Running, cx);

        let store = AppStore::of(cx);
        let has_account = store.accounts.read(cx).active().is_some();
        let running_w = room.clamp(260.0, FULL_WIDTH);
        let target_size = match mode {
            IslandMode::Idle => {
                if has_account {
                    (176.0, 54.0)
                } else {
                    (244.0, 54.0)
                }
            }
            IslandMode::Working => (320.0, 54.0),
            IslandMode::Running => (running_w, 62.0),
        };

        let now = Instant::now();
        if mode != IslandMode::Running
            || self
                .armed_kill_at
                .is_some_and(|at| now.duration_since(at) >= Duration::from_secs(4))
        {
            self.armed_kill = false;
            self.armed_kill_at = None;
        }
        if mode != self.last_mode {
            let cur = self.animated_size(now);
            self.from_size = cur;
            self.to_size = target_size;
            self.last_mode = mode;
            self.morph_start = if anim::reduced_motion() {
                None
            } else {
                Some(now)
            };
        } else if (self.to_size.0 - target_size.0).abs() > 0.5
            || (self.to_size.1 - target_size.1).abs() > 0.5
        {
            self.to_size = target_size;
            if self.morph_start.is_none() {
                self.from_size = target_size;
            }
        }

        let target_prog = progress.unwrap_or(0.25);
        if (self.progress_to - target_prog).abs() > 0.001 {
            self.progress_from = self.animated_progress(now);
            self.progress_to = target_prog;
            self.progress_start = if anim::reduced_motion() {
                self.progress_from = target_prog;
                None
            } else {
                Some(now)
            };
        }

        let (cur_w, cur_h) = self.animated_size(now);
        let smooth_progress = progress.map(|_| self.animated_progress(now));
        let mut needs_anim = false;
        let appear_opacity = if let Some(start) = self.morph_start {
            let ms = now.duration_since(start).as_secs_f32() * 1000.0;
            if ms >= MORPH_MS {
                self.morph_start = None;
                self.from_size = self.to_size;
                1.0
            } else {
                needs_anim = true;
                let ap = ((ms - 120.0) / 360.0).clamp(0.0, 1.0);
                anim::EASE_OUT.eval(ap)
            }
        } else {
            1.0
        };
        if let Some(start) = self.progress_start {
            if now.duration_since(start).as_secs_f32() * 1000.0 >= 600.0 {
                self.progress_start = None;
                self.progress_from = self.progress_to;
            } else {
                needs_anim = true;
            }
        }
        if mode == IslandMode::Working && progress.is_none() && !anim::reduced_motion() {
            needs_anim = true;
        }
        if needs_anim {
            window.request_animation_frame();
        }

        let status = task_label(lang, task, progress);
        let show_disk = running_w >= 540.0;
        let show_memory = running_w >= 430.0;

        let inner = match mode {
            IslandMode::Running => {
                let sample = self.sample.as_ref();
                let cpu = sample.map(|s| s.cpu.round().min(100.0) as u32).unwrap_or(0);
                let mem_mb = sample
                    .map(|s| s.memory as f64 / BYTES_PER_MB)
                    .unwrap_or(0.0);
                let mem_share = sample
                    .filter(|s| s.limit > 0)
                    .map(|s| (s.memory as f64 / s.limit as f64).min(1.0) as f32)
                    .unwrap_or(0.0);
                let disk_bytes = sample.map(|s| s.disk_read + s.disk_write).unwrap_or(0);
                let disk_str = format_rate(lang, disk_bytes);

                let bust = match &self.bust {
                    Some(b) => b.clone(),
                    None => {
                        let active = store.accounts.read(cx).active().cloned();
                        let created =
                            cx.new(|cx| SkinBustView::new(active.as_ref(), 42, false, cx));
                        cx.observe(&created, |_, _, cx| cx.notify()).detach();
                        self.bust = Some(created.clone());
                        created
                    }
                };
                let face = div()
                    .size(px(42.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .child(bust);

                div()
                    .w(px(cur_w))
                    .h(px(cur_h))
                    .pl(px(12.0))
                    .pr(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(14.0))
                    .overflow_hidden()
                    .rounded(theme::r_pill())
                    .opacity(appear_opacity)
                    .child(face)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(18.0))
                            .child(stat_figure(
                                "CPU",
                                if cpu as f32 >= HOT {
                                    LabelColor::Yellow
                                } else {
                                    LabelColor::Default
                                },
                                format!("{cpu}%"),
                            ))
                            .when(show_memory, |el| {
                                el.child(stat_figure(
                                    "RAM",
                                    if mem_share >= HOT / 100.0 {
                                        LabelColor::Yellow
                                    } else {
                                        LabelColor::Default
                                    },
                                    format!("{} GB", gigabytes(lang, mem_mb)),
                                ))
                            })
                            .when(show_disk, |el| {
                                el.child(stat_figure(
                                    tr(lang, "island.disk"),
                                    LabelColor::Default,
                                    disk_str,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("island-console")
                                    .size(px(42.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(theme::r_pill())
                                    .bg(theme::raised_hover())
                                    .border_1()
                                    .border_color(theme::edge())
                                    .text_color(theme::soft())
                                    .tooltip(tooltip_text(tr(lang, "tooltip.console")))
                                    .hover(|s| s.text_color(theme::text()))
                                    .on_click(move |_, window, cx| on_console(window, cx))
                                    .child(icon("icons/console-mini.svg", px(18.0))),
                            )
                            .child({
                                let armed = self.armed_kill;
                                let this_kill = cx.entity().clone();
                                div()
                                    .id("island-end")
                                    .h(px(42.0))
                                    .px(px(18.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(theme::r_pill())
                                    .bg(if armed {
                                        rgba(0xf8717133).into()
                                    } else {
                                        theme::raised_hover()
                                    })
                                    .border_1()
                                    .border_color(if armed {
                                        rgba(0xf8717199).into()
                                    } else {
                                        theme::edge()
                                    })
                                    .text_color(if armed {
                                        theme::danger()
                                    } else {
                                        theme::soft()
                                    })
                                    .text_size(px(theme::SIZE_BASE))
                                    .font_weight(if armed {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .hover(move |s| {
                                        if armed {
                                            s.bg(rgba(0xf8717148))
                                        } else {
                                            s.bg(rgba(0xf871711a))
                                                .border_color(rgba(0xf8717166))
                                                .text_color(theme::text())
                                        }
                                    })
                                    .on_click(move |_, window, cx| {
                                        if armed {
                                            this_kill.update(cx, |v, cx| {
                                                v.armed_kill = false;
                                                v.armed_kill_at = None;
                                                cx.notify();
                                            });
                                            on_cancel(window, cx);
                                        } else {
                                            this_kill.update(cx, |v, cx| {
                                                v.armed_kill = true;
                                                v.armed_kill_at = Some(Instant::now());
                                                cx.notify();
                                            });
                                        }
                                    })
                                    .child(if armed {
                                        tr(lang, "stage.forceQuitConfirm")
                                    } else {
                                        tr(lang, "stage.end")
                                    })
                            }),
                    )
                    .into_any_element()
            }
            IslandMode::Working => {
                let spin_angle = if progress.is_none() && !anim::reduced_motion() {
                    let secs = now.duration_since(self.spin_origin).as_secs_f32();
                    (secs / 0.9).fract() * 2.0 * PI
                } else {
                    0.0
                };
                div()
                    .w(px(cur_w))
                    .h(px(cur_h))
                    .pl(px(14.0))
                    .pr(px(9.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .overflow_hidden()
                    .rounded(theme::r_pill())
                    .opacity(appear_opacity)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(11.0))
                            .min_w_0()
                            .child(progress_ring(smooth_progress, spin_angle))
                            .child(
                                div()
                                    .text_size(px(theme::SIZE_BASE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text())
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(status),
                            ),
                    )
                    .when(cancellable, |el| {
                        el.child(
                            div()
                                .id("island-cancel")
                                .size(px(36.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(theme::r_pill())
                                .bg(theme::raised_hover())
                                .border_1()
                                .border_color(theme::edge())
                                .text_color(theme::soft())
                                .hover(|s| s.text_color(theme::text()).bg(theme::surface()))
                                .on_click(move |_, window, cx| on_cancel(window, cx))
                                .child(icon("icons/close.svg", px(12.0))),
                        )
                    })
                    .into_any_element()
            }
            IslandMode::Idle => {
                let label = if has_account {
                    tr(lang, "stage.play")
                } else {
                    tr(lang, "stage.signInToPlay")
                };
                let mut btn = div()
                    .id("island-play")
                    .w(px(cur_w))
                    .h(px(cur_h))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::r_pill())
                    .opacity(appear_opacity)
                    .font_family(theme::FONT_DISPLAY)
                    .text_size(px(if has_account {
                        theme::SIZE_XL
                    } else {
                        theme::SIZE_BASE
                    }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_nowrap()
                    .text_color(if disabled {
                        theme::text().opacity(0.4)
                    } else {
                        theme::text()
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(label);
                if !disabled {
                    btn = btn.on_click(move |_, window, cx| on_play(window, cx));
                }
                btn.into_any_element()
            }
        };

        glass_panel(store.glass, ISLAND_PANEL_ID, 0.0, 1.0, true, inner).into_any_element()
    }

    fn animated_size(&self, now: Instant) -> (f32, f32) {
        let Some(start) = self.morph_start else {
            return self.to_size;
        };
        let p = (now.duration_since(start).as_secs_f32() * 1000.0 / MORPH_MS).clamp(0.0, 1.0);
        let e = anim::ISLAND_MORPH.eval(p);
        (
            (self.from_size.0 + (self.to_size.0 - self.from_size.0) * e).max(120.0),
            (self.from_size.1 + (self.to_size.1 - self.from_size.1) * e).max(40.0),
        )
    }

    fn animated_progress(&self, now: Instant) -> f32 {
        let Some(start) = self.progress_start else {
            return self.progress_to;
        };
        let p = (now.duration_since(start).as_secs_f32() * 1000.0 / 600.0).clamp(0.0, 1.0);
        let e = anim::CSS_EASE.eval(p);
        self.progress_from + (self.progress_to - self.progress_from) * e
    }
}

impl Render for IslandView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn stat_figure(label: &str, color: LabelColor, value: String) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(2.0))
        .whitespace_nowrap()
        .child(eyebrow(label.to_owned(), color, false))
        .child(
            div()
                .text_size(px(theme::SIZE_BASE))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(theme::SIZE_BASE * 1.1))
                .text_color(theme::text())
                .child(value),
        )
        .into_any_element()
}

fn format_rate(lang: Language, bytes: u64) -> String {
    let mb = bytes as f64 / BYTES_PER_MB;
    if mb >= 1.0 {
        format!("{} MB/s", decimal(lang, mb))
    } else {
        format!("{} KB/s", (bytes as f64 / 1024.0).round() as u64)
    }
}

fn progress_ring(progress: Option<f32>, spin_angle: f32) -> AnyElement {
    let share = progress.unwrap_or(0.25).clamp(0.02, 1.0);
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let cx_p = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy_p = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let radius = 11.0 * (f32::from(bounds.size.width) / 26.0);
            let stroke = px(3.0 * (f32::from(bounds.size.width) / 26.0));
            let accent = theme::accent();
            let track = accent.opacity(0.2);

            paint_arc(window, (cx_p, cy_p), radius, 0.0, 2.0 * PI, stroke, track);
            let start = -PI * 0.5 + spin_angle;
            let sweep = share * 2.0 * PI;
            paint_arc(window, (cx_p, cy_p), radius, start, sweep, stroke, accent);
        },
    )
    .size(px(30.0))
    .flex_none()
    .into_any_element()
}

fn paint_arc(
    window: &mut Window,
    (cx, cy): (f32, f32),
    radius: f32,
    start: f32,
    sweep: f32,
    stroke: Pixels,
    color: gpui::Hsla,
) {
    let steps = ((sweep.abs() / (2.0 * PI)) * 36.0).ceil().max(6.0) as usize;
    let mut builder = PathBuilder::stroke(stroke);
    for i in 0..=steps {
        let a = start + sweep * (i as f32 / steps as f32);
        let pt = point(px(cx + a.cos() * radius), px(cy + a.sin() * radius));
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
