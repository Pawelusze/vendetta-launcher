use gpui::{
    AnyElement, Context, Div, Focusable, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, linear_color_stop,
    linear_gradient, prelude::FluentBuilder, px, rgba, uniform_list,
};

use super::{ALL_CATEGORIES, ALL_VERSIONS, DiscoverView, ROW_GAP, ROW_HEIGHT, SPLIT_MIN_WIDTH};
use crate::i18n::{Language, tr};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;

impl DiscoverView {
    fn search_bar(&self, has_query: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let search_focused = self.search_input.read(cx).is_focused(window);
        div()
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
            })
    }

    fn header(
        &self,
        has_query: bool,
        has_filters: bool,
        lang: Language,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let status = if self.failure.is_some() && self.hits.is_empty() {
            String::new()
        } else if self.loading && self.hits.is_empty() {
            tr(lang, "discover.loading").to_owned()
        } else {
            format!("{}  {}", tr(lang, "discover.results"), self.total)
        };
        div()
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
                    .child(self.search_bar(has_query, window, cx))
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
            })
    }

    fn results(
        &self,
        has_query: bool,
        has_filters: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.failure.is_some() && self.hits.is_empty() {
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
            skeleton_rows()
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
        }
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

        let has_query = !self.search_input.read(cx).value.trim().is_empty();
        let has_filters = self.category != ALL_CATEGORIES
            || self.version != ALL_VERSIONS
            || self.loader.is_some();

        let header = self.header(has_query, has_filters, lang, window, cx);
        let list_body = self.results(has_query, has_filters, lang, cx);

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

fn skeleton_rows() -> AnyElement {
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
}
