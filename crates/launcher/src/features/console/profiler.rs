use std::time::Duration;

use cobble_core::runner::profiler::Sample;
use gpui::{
    AnyElement, Bounds, Context, FontWeight, IntoElement, ParentElement, PathBuilder, Pixels,
    Render, Styled, Task, Window, canvas, div, linear_color_stop, linear_gradient, point, px,
};

use crate::i18n::format::{gigabytes, play_time};
use crate::i18n::{tr, tr_fmt};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::label::{LabelColor, eyebrow};

const INTERVAL_MS: u64 = 1000;
const HISTORY: usize = 60;
const BYTES_PER_MB: f64 = 1024.0 * 1024.0;
const VIEW_HEIGHT: f32 = 100.0;

pub struct ProfilerView {
    instance: String,
    sample: Option<Sample>,
    memory: Vec<f64>,
    cpu: Vec<f64>,
    peak: u64,
    _poll_task: Option<Task<()>>,
}

impl ProfilerView {
    pub fn new(instance: String, cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        cx.observe(&store.settings, |_, _, cx| cx.notify()).detach();
        let mut view = Self {
            instance,
            sample: None,
            memory: Vec::new(),
            cpu: Vec::new(),
            peak: 0,
            _poll_task: None,
        };
        view.start_polling(cx);
        view
    }

    pub fn set_instance(&mut self, next: String, cx: &mut Context<Self>) {
        if self.instance == next {
            return;
        }
        self.instance = next;
        self.sample = None;
        self.memory.clear();
        self.cpu.clear();
        self.peak = 0;
        self.start_polling(cx);
        cx.notify();
    }

    fn start_polling(&mut self, cx: &mut Context<Self>) {
        let target = self.instance.clone();
        if target.is_empty() {
            self._poll_task = None;
            return;
        }
        let bridge = AppStore::of(cx).bridge;
        self._poll_task = Some(cx.spawn(async move |this, cx| {
            loop {
                let core = bridge.core.clone();
                let id_req = target.clone();
                let next = bridge
                    .runtime
                    .spawn(async move { core.runner.sample(id_req).await })
                    .await
                    .ok()
                    .flatten();
                let alive = this
                    .update(cx, |view, cx| {
                        if view.instance != target {
                            return false;
                        }
                        view.sample = next.clone();
                        if let Some(s) = next {
                            remember(&mut view.memory, s.memory as f64);
                            remember(&mut view.cpu, f64::from(s.cpu));
                            view.peak = view.peak.max(s.memory);
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(INTERVAL_MS))
                    .await;
            }
        }));
    }
}

fn remember(series: &mut Vec<f64>, value: f64) {
    if series.len() >= HISTORY {
        let drop = series.len() + 1 - HISTORY;
        series.drain(0..drop);
    }
    series.push(value);
}

fn format_rate(bytes: u64) -> String {
    let mb = bytes as f64 / BYTES_PER_MB;
    if mb >= 1.0 {
        format!("{mb:.1} MB/s")
    } else {
        format!("{} KB/s", (bytes as f64 / 1024.0).round() as u64)
    }
}

fn area_chart(series: Vec<f64>, ceiling: f64) -> AnyElement {
    let ceiling = ceiling.max(1e-6);
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            if series.is_empty() {
                return;
            }
            let left = f32::from(bounds.origin.x);
            let top = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w <= 1.0 || h <= 1.0 {
                return;
            }

            let sx = |gx: f32| left + (gx / HISTORY as f32) * w;
            let sy = |gy: f32| top + (gy / VIEW_HEIGHT) * h;

            let len = series.len();
            let pts: Vec<(f32, f32)> = series
                .iter()
                .enumerate()
                .map(|(i, &val)| {
                    let gx = (HISTORY - len + i) as f32;
                    let gy = VIEW_HEIGHT - ((val.min(ceiling) / ceiling) as f32) * VIEW_HEIGHT;
                    (sx(gx), sy(gy))
                })
                .collect();

            let mut stroke = PathBuilder::stroke(px(2.0));
            let mut fill = PathBuilder::fill();

            if pts.len() == 1 {
                let p0 = point(px(pts[0].0), px(pts[0].1));
                let p1 = point(px(sx(HISTORY as f32)), px(pts[0].1));
                stroke.move_to(p0);
                stroke.line_to(p1);

                fill.move_to(p0);
                fill.line_to(p1);
                fill.line_to(point(px(sx(HISTORY as f32)), px(sy(VIEW_HEIGHT))));
                fill.line_to(point(px(pts[0].0), px(sy(VIEW_HEIGHT))));
                fill.close();
            } else {
                let start = point(px(pts[0].0), px(pts[0].1));
                stroke.move_to(start);
                fill.move_to(start);
                for idx in 1..pts.len() {
                    let prev = pts[idx - 1];
                    let curr = pts[idx];
                    let mid = (prev.0 + curr.0) * 0.5;
                    let c1 = point(px(mid), px(prev.1));
                    let c2 = point(px(mid), px(curr.1));
                    let to = point(px(curr.0), px(curr.1));
                    stroke.cubic_bezier_to(to, c1, c2);
                    fill.cubic_bezier_to(to, c1, c2);
                }
                let x_end = sx(HISTORY as f32);
                let x_start = sx((HISTORY - len) as f32);
                let y_bottom = sy(VIEW_HEIGHT);
                fill.line_to(point(px(x_end), px(y_bottom)));
                fill.line_to(point(px(x_start), px(y_bottom)));
                fill.close();
            }

            let accent = theme::accent();
            if let Ok(path) = fill.build() {
                window.paint_path(
                    path,
                    linear_gradient(
                        180.0,
                        linear_color_stop(accent.opacity(0.34), 0.0),
                        linear_color_stop(accent.opacity(0.0), 1.0),
                    ),
                );
            }
            if let Ok(path) = stroke.build() {
                window.paint_path(path, accent);
            }
        },
    )
    .size_full()
    .into_any_element()
}

impl Render for ProfilerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = AppStore::of(cx).lang(cx);
        let Some(ref sample) = self.sample else {
            return div()
                .flex_1()
                .min_h_0()
                .border_t_1()
                .border_color(theme::edge())
                .flex()
                .items_center()
                .justify_center()
                .child(empty_state(
                    EmptyIcon::Terminal,
                    tr(lang, "profiler.idle"),
                    tr(lang, "profiler.idleHint"),
                    true,
                    None,
                ))
                .into_any_element();
        };

        let gb = |bytes: u64| gigabytes(lang, bytes as f64 / BYTES_PER_MB);
        let mem_ceiling = (sample.limit.max(self.peak) as f64 * 1.05).max(1.0);
        let cpu_max = self.cpu.iter().copied().fold(25.0_f64, f64::max);
        let cpu_ceiling = cpu_max * 1.2;

        let mem_card = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .pt(px(18.0))
                    .px(px(22.0))
                    .pb(px(8.0))
                    .flex()
                    .flex_col()
                    .child(div().mb(px(8.0)).child(eyebrow(
                        tr(lang, "profiler.memory"),
                        LabelColor::Default,
                        false,
                    )))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .child(
                                div()
                                    .font_family(theme::FONT_DISPLAY)
                                    .text_size(px(theme::SIZE_4XL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .line_height(px(theme::SIZE_4XL * 1.1))
                                    .text_color(theme::text())
                                    .child(gb(sample.memory)),
                            )
                            .child(
                                div()
                                    .ml(px(4.0))
                                    .font_family(theme::FONT_DISPLAY)
                                    .text_size(px(theme::SIZE_XL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::muted())
                                    .child("GB"),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(3.0))
                            .text_size(px(theme::SIZE_SM))
                            .text_color(theme::muted())
                            .child(tr_fmt(
                                lang,
                                "profiler.allocated",
                                &[("value", &gb(sample.limit))],
                            )),
                    )
                    .child(
                        div()
                            .mt(px(3.0))
                            .text_size(px(theme::SIZE_SM))
                            .text_color(theme::muted())
                            .child(tr_fmt(lang, "profiler.peak", &[("value", &gb(self.peak))])),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(area_chart(self.memory.clone(), mem_ceiling)),
            );

        let cpu_card = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .border_l_1()
            .border_color(theme::edge())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .pt(px(18.0))
                    .px(px(22.0))
                    .pb(px(8.0))
                    .flex()
                    .flex_col()
                    .child(div().mb(px(8.0)).child(eyebrow(
                        tr(lang, "profiler.cpu"),
                        LabelColor::Default,
                        false,
                    )))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .child(
                                div()
                                    .font_family(theme::FONT_DISPLAY)
                                    .text_size(px(theme::SIZE_4XL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .line_height(px(theme::SIZE_4XL * 1.1))
                                    .text_color(theme::text())
                                    .child(format!("{}", sample.cpu.round() as u32)),
                            )
                            .child(
                                div()
                                    .ml(px(4.0))
                                    .font_family(theme::FONT_DISPLAY)
                                    .text_size(px(theme::SIZE_XL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::muted())
                                    .child("%"),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(3.0))
                            .text_size(px(theme::SIZE_SM))
                            .text_color(theme::muted())
                            .child(tr(lang, "profiler.cpuHint")),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(area_chart(self.cpu.clone(), cpu_ceiling)),
            );

        let footer = div()
            .flex_none()
            .pt(px(16.0))
            .px(px(22.0))
            .pb(px(4.0))
            .border_t_1()
            .border_color(theme::edge())
            .flex()
            .child(metric_cell(
                tr(lang, "profiler.time"),
                play_time(sample.uptime_ms),
            ))
            .child(metric_cell(
                tr(lang, "profiler.read"),
                format_rate(sample.disk_read),
            ))
            .child(metric_cell(
                tr(lang, "profiler.write"),
                format_rate(sample.disk_write),
            ));

        div()
            .flex_1()
            .min_h_0()
            .pb(px(14.0))
            .border_t_1()
            .border_color(theme::edge())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h(px(150.0))
                    .flex()
                    .child(mem_card)
                    .child(cpu_card),
            )
            .child(footer)
            .into_any_element()
    }
}

fn metric_cell(label: &str, value: String) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(theme::SIZE_SM))
                .text_color(theme::muted())
                .child(label.to_owned()),
        )
        .child(
            div()
                .mt(px(2.0))
                .text_size(px(theme::SIZE_XL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .child(value),
        )
        .into_any_element()
}
