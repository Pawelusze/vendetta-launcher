use crate::app::LauncherApp;
use crate::ui::i18n::{format_bytes_gb, format_rate, format_uptime, tr};
use crate::ui::theme;
use crate::ui::widgets::{
    TextInput, TextInputEvent, circle_button, empty_state, eyebrow, outline_pill, primary_pill,
    segmented_bar, segmented_btn,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, StatefulInteractiveElement, Styled, UniformListScrollHandle, Window, div, px,
    rgba, uniform_list,
};
use vendetta::core::{ConsoleLine, Sample};

const CAPACITY: usize = 6000;
const HISTORY: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleTab {
    Log,
    Profiler,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogFilter {
    All,
    Error,
    Warn,
}

pub struct ConsoleState {
    pub target_id: Option<String>,
    pub tab: ConsoleTab,
    pub filter: LogFilter,
    pub search_input: Entity<TextInput>,
    pub lines: Vec<ConsoleLine>,
    pub following: bool,
    pub copied: bool,
    pub scroll_handle: UniformListScrollHandle,
    pub mem_history: Vec<u64>,
    pub cpu_history: Vec<f32>,
    pub peak_mem: u64,
}

impl ConsoleState {
    pub fn new(cx: &mut Context<LauncherApp>) -> Self {
        let search_input = cx.new(|cx| TextInput::new("Filter console output...", cx).pill());
        cx.subscribe(&search_input, |_, _, event, cx| {
            if let TextInputEvent::Change = event {
                cx.notify();
            }
        })
        .detach();

        Self {
            target_id: None,
            tab: ConsoleTab::Log,
            filter: LogFilter::All,
            search_input,
            lines: Vec::new(),
            following: true,
            copied: false,
            scroll_handle: UniformListScrollHandle::new(),
            mem_history: Vec::new(),
            cpu_history: Vec::new(),
            peak_mem: 0,
        }
    }

    pub fn set_lines(&mut self, lines: Vec<ConsoleLine>) {
        self.lines = lines;
        if self.lines.len() > CAPACITY {
            let excess = self.lines.len() - CAPACITY;
            self.lines.drain(0..excess);
        }
        if self.following && !self.lines.is_empty() {
            self.scroll_handle
                .scroll_to_item(self.lines.len().saturating_sub(1), gpui::ScrollStrategy::Bottom);
        }
    }

    pub fn append_lines(&mut self, mut batch: Vec<ConsoleLine>) {
        self.lines.append(&mut batch);
        if self.lines.len() > CAPACITY {
            let excess = self.lines.len() - CAPACITY;
            self.lines.drain(0..excess);
        }
        if self.following && !self.lines.is_empty() {
            self.scroll_handle
                .scroll_to_item(self.lines.len().saturating_sub(1), gpui::ScrollStrategy::Bottom);
        }
    }

    pub fn record_sample(&mut self, sample: &Sample) {
        self.peak_mem = self.peak_mem.max(sample.memory);
        self.mem_history.push(sample.memory);
        if self.mem_history.len() > HISTORY {
            self.mem_history.remove(0);
        }
        self.cpu_history.push(sample.cpu);
        if self.cpu_history.len() > HISTORY {
            self.cpu_history.remove(0);
        }
    }

    pub fn filtered_indices(&self, query: &str) -> Vec<usize> {
        let needle = query.trim().to_ascii_lowercase();
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                let level_ok = match self.filter {
                    LogFilter::All => true,
                    LogFilter::Error => line.level.eq_ignore_ascii_case("error"),
                    LogFilter::Warn => line.level.eq_ignore_ascii_case("warn"),
                };
                if !level_ok {
                    return false;
                }
                needle.is_empty()
                    || line.message.to_ascii_lowercase().contains(&needle)
                    || line.source.to_ascii_lowercase().contains(&needle)
            })
            .map(|(ix, _)| ix)
            .collect()
    }
}

pub fn render_console_modal(
    app: &LauncherApp,
    _window: &mut Window,
    cx: &mut Context<LauncherApp>,
) -> AnyElement {
    let locale = app.locale();
    let target_name = app
        .console
        .target_id
        .as_deref()
        .and_then(|id| app.instances.iter().find(|i| i.id == id))
        .map(|i| format!("{} ({})", i.name, i.game_version))
        .unwrap_or_else(|| "Console".to_string());

    div()
        .id("console-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .p(px(24.0))
        .pt(px(56.0))
        .bg(theme::scrim())
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.console_open = false;
                cx.notify();
            }),
        )
        .child(
            div()
                .id("console-card")
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w_full()
                .max_w(px(1060.0))
                .h_full()
                .rounded(theme::radius_xl())
                .bg(theme::panel_solid())
                .border_1()
                .border_color(theme::edge())
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(20.0))
                        .h(px(58.0))
                        .border_b_1()
                        .border_color(theme::edge())
                        .child(
                            div()
                                .font_family(theme::FONT_DISPLAY)
                                .text_size(px(15.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(target_name),
                        )
                        .child(
                            segmented_bar()
                                .child(segmented_btn(
                                    "tab-console",
                                    tr(locale, "console.log"),
                                    app.console.tab == ConsoleTab::Log,
                                    cx.listener(|this, _, _, cx| {
                                        this.console.tab = ConsoleTab::Log;
                                        cx.notify();
                                    }),
                                ))
                                .child(segmented_btn(
                                    "tab-profiler",
                                    tr(locale, "console.profiler"),
                                    app.console.tab == ConsoleTab::Profiler,
                                    cx.listener(|this, _, _, cx| {
                                        this.console.tab = ConsoleTab::Profiler;
                                        cx.notify();
                                    }),
                                )),
                        )
                        .child(circle_button("console-close", "icons/close.svg", false).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.console_open = false;
                                cx.notify();
                            },
                        ))),
                )
                .child(match app.console.tab {
                    ConsoleTab::Log => render_log_view(app, cx),
                    ConsoleTab::Profiler => render_profiler_view(app),
                }),
        )
        .into_any_element()
}

fn render_log_view(app: &LauncherApp, cx: &mut Context<LauncherApp>) -> AnyElement {
    let locale = app.locale();
    let errors = app
        .console
        .lines
        .iter()
        .filter(|l| l.level.eq_ignore_ascii_case("error"))
        .count();
    let warns = app
        .console
        .lines
        .iter()
        .filter(|l| l.level.eq_ignore_ascii_case("warn"))
        .count();
    let query = app.console.search_input.read(cx).value().to_string();
    let indices = app.console.filtered_indices(&query);
    let count = indices.len();

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(16.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(theme::edge())
                .child(
                    segmented_bar()
                        .child(segmented_btn(
                            "flt-all",
                            tr(locale, "console.all"),
                            app.console.filter == LogFilter::All,
                            cx.listener(|this, _, _, cx| {
                                this.console.filter = LogFilter::All;
                                cx.notify();
                            }),
                        ))
                        .child(segmented_btn(
                            "flt-err",
                            if errors > 0 {
                                format!("{} {errors}", tr(locale, "console.errors"))
                            } else {
                                tr(locale, "console.errors").to_string()
                            },
                            app.console.filter == LogFilter::Error,
                            cx.listener(|this, _, _, cx| {
                                this.console.filter = LogFilter::Error;
                                cx.notify();
                            }),
                        ))
                        .child(segmented_btn(
                            "flt-warn",
                            if warns > 0 {
                                format!("{} {warns}", tr(locale, "console.warnings"))
                            } else {
                                tr(locale, "console.warnings").to_string()
                            },
                            app.console.filter == LogFilter::Warn,
                            cx.listener(|this, _, _, cx| {
                                this.console.filter = LogFilter::Warn;
                                cx.notify();
                            }),
                        )),
                )
                .child(div().flex_1().child(app.console.search_input.clone()))
                .child(
                    outline_pill(
                        "console-copy",
                        if app.console.copied {
                            tr(locale, "console.copied")
                        } else {
                            tr(locale, "console.copy")
                        },
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let q = this.console.search_input.read(cx).value().to_string();
                        let text = this
                            .console
                            .filtered_indices(&q)
                            .into_iter()
                            .map(|ix| {
                                let l = &this.console.lines[ix];
                                format!("[{}] {}: {}", l.level, l.source, l.message)
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                        this.console.copied = true;
                        cx.notify();
                    })),
                )
                .child(
                    outline_pill("console-logfile", tr(locale, "console.logFile"), false)
                        .on_click(cx.listener(|this, _, _, _| {
                            if let (Some(core), Some(id)) = (&this.core, &this.console.target_id) {
                                let _ = core.reveal_game_log(id);
                            }
                        })),
                )
                .child(
                    outline_pill("console-clear", tr(locale, "console.clear"), false).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.console.lines.clear();
                            if let (Some(core), Some(id)) = (&this.core, &this.console.target_id) {
                                core.clear_console(id);
                            }
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(if count == 0 {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(empty_state(
                    tr(locale, "console.idle"),
                    tr(locale, "console.empty"),
                ))
                .into_any_element()
        } else {
            let indices_for_list = indices.clone();
            div()
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .bg(theme::bg())
                .child(
                    uniform_list(
                        "console-lines",
                        count,
                        cx.processor(move |this, range: std::ops::Range<usize>, _, _| {
                            range
                                .filter_map(|row| {
                                    let idx = *indices_for_list.get(row)?;
                                    let line = this.console.lines.get(idx)?;
                                    let (bar_color, text_color) =
                                        if line.level.eq_ignore_ascii_case("error") {
                                            (theme::danger(), theme::log_error())
                                        } else if line.level.eq_ignore_ascii_case("warn") {
                                            (theme::warning(), theme::log_warning())
                                        } else {
                                            (rgba(0x00000000).into(), theme::soft())
                                        };
                                    let time = line.time.clone().unwrap_or_default();
                                    Some(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .h(px(24.0))
                                            .px(px(14.0))
                                            .font_family(theme::FONT_MONO)
                                            .text_size(px(12.0))
                                            .child(
                                                div()
                                                    .w(px(3.0))
                                                    .h(px(14.0))
                                                    .rounded(px(2.0))
                                                    .bg(bar_color),
                                            )
                                            .child(
                                                div()
                                                    .w(px(64.0))
                                                    .text_color(theme::faint())
                                                    .child(time),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.0))
                                                    .truncate()
                                                    .text_color(text_color)
                                                    .child(line.message.clone()),
                                            )
                                            .into_any_element(),
                                    )
                                })
                                .collect()
                        }),
                    )
                    .track_scroll(app.console.scroll_handle.clone())
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(14.0))
                        .right(px(18.0))
                        .child(
                            primary_pill("console-bottom", tr(locale, "console.bottom"), false)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.console.following = true;
                                    let last = this.console.lines.len().saturating_sub(1);
                                    this.console
                                        .scroll_handle
                                        .scroll_to_item(last, gpui::ScrollStrategy::Bottom);
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element()
        })
        .into_any_element()
}

fn render_profiler_view(app: &LauncherApp) -> AnyElement {
    let locale = app.locale();
    let Some(sample) = app.live_sample.as_ref() else {
        return div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .child(empty_state(
                tr(locale, "profiler.idle"),
                tr(locale, "profiler.idleHint"),
            ))
            .into_any_element();
    };

    let max_mem = sample.limit.max(app.console.peak_mem).max(1);
    let max_cpu = app
        .console
        .cpu_history
        .iter()
        .copied()
        .fold(25.0_f32, f32::max);

    div()
        .flex()
        .flex_col()
        .flex_1()
        .p(px(22.0))
        .gap(px(20.0))
        .child(
            div()
                .flex()
                .flex_1()
                .gap(px(16.0))
                .child(metric_card(
                    tr(locale, "profiler.memory"),
                    format!("{} GB", format_bytes_gb(sample.memory)),
                    format!(
                        "Limit {} GB · Peak {} GB",
                        format_bytes_gb(sample.limit),
                        format_bytes_gb(app.console.peak_mem)
                    ),
                    app.console
                        .mem_history
                        .iter()
                        .map(|&v| (v as f32 / max_mem as f32).clamp(0.04, 1.0))
                        .collect(),
                ))
                .child(metric_card(
                    tr(locale, "profiler.cpu"),
                    format!("{}%", sample.cpu.round() as u32),
                    "Total host CPU".to_string(),
                    app.console
                        .cpu_history
                        .iter()
                        .map(|&v| (v / max_cpu).clamp(0.04, 1.0))
                        .collect(),
                )),
        )
        .child(
            div()
                .flex()
                .gap(px(12.0))
                .child(mini_stat(tr(locale, "profiler.time"), format_uptime(sample.uptime_ms)))
                .child(mini_stat(tr(locale, "profiler.read"), format_rate(sample.disk_read)))
                .child(mini_stat(tr(locale, "profiler.write"), format_rate(sample.disk_write))),
        )
        .into_any_element()
}

fn metric_card(
    title: &'static str,
    headline: String,
    subtitle: String,
    bars: Vec<f32>,
) -> gpui::Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .justify_between()
        .p(px(18.0))
        .rounded(theme::radius_l())
        .bg(theme::raised())
        .border_1()
        .border_color(theme::edge())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(eyebrow(title))
                .child(
                    div()
                        .font_family(theme::FONT_DISPLAY)
                        .text_size(px(30.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .child(headline),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::muted())
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(3.0))
                .h(px(130.0))
                .pt(px(16.0))
                .children(bars.into_iter().map(|ratio| {
                    div()
                        .flex_1()
                        .h(gpui::relative(ratio))
                        .rounded_t(px(3.0))
                        .bg(theme::accent_soft())
                        .border_t_1()
                        .border_color(theme::accent())
                })),
        )
}

fn mini_stat(label: &'static str, value: String) -> gpui::Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(14.0))
        .rounded(theme::radius_m())
        .bg(theme::raised())
        .border_1()
        .border_color(theme::edge())
        .child(eyebrow(label))
        .child(
            div()
                .font_family(theme::FONT_MONO)
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme::text())
                .child(value),
        )
}
