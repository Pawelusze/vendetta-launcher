use cobble_core::console::Level;
use gpui::{
    AnyElement, App, AppContext, Context, Div, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    StyledText, Window, div, list, prelude::FluentBuilder, px, rgba,
};

use super::{ConsoleTab, ConsoleWindowView, LogFilter};
use crate::features::console::profiler::ProfilerView;
use crate::features::shell::window_controls::{
    drag_area, leading_padding, resize_edges, window_controls,
};
use crate::i18n::tr;
use crate::state::console::PreparedLine;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, segmented};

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

impl ConsoleWindowView {
    fn header(&self, target: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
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

        div()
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
            .children(window_controls(window))
            .into_any_element()
    }

    fn search_box(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let search_focused = self.search_input.read(cx).is_focused(window);
        let has_query = !self.search_input.read(cx).value.is_empty();

        div()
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
            })
    }

    fn log_area(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let shown = self.shown.clone();
        let is_empty = shown.is_empty();
        if is_empty {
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
        }
    }

    fn log_view(&self, target: &str, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let (error_count, warn_count) = {
            let c = store.console.read(cx);
            (c.error_count, c.warn_count)
        };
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

        let tools = div()
            .flex_none()
            .pt(px(2.0))
            .px(px(18.0))
            .pb(px(12.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(filter_seg)
            .child(self.search_box(window, cx))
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

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(tools)
            .child(self.log_area(cx))
            .into_any_element()
    }
}

impl Render for ConsoleWindowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = AppStore::of(cx);
        let target = store.console.read(cx).target.clone();
        let header = self.header(&target, window, cx);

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
                self.log_view(&target, window, cx)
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
