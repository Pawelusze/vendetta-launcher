use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton, ObjectFit,
    ParentElement, Render, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    prelude::FluentBuilder, px, rgba,
};

use super::releases::compatibility;
use super::{PackFilter, ProjectSheetView, SheetClosed, SheetTab};
use crate::features::discover::pack_cover::render_pack_cover;
use crate::features::instance::icon::instance_icon_el;
use crate::i18n::format::compact_number;
use crate::i18n::{Language, tr, tr_fmt};
use crate::render::textures::cached_remote_banner;
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::empty_state::{EmptyIcon, empty_state};
use crate::ui::icon::icon;
use crate::ui::segmented::{SegmentedOption, SegmentedStyle, segmented};

impl ProjectSheetView {
    fn gallery_strip(
        &self,
        gallery: &[String],
        shown_image: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if gallery.len() <= 1 {
            return None;
        }
        let mut items = Vec::with_capacity(gallery.len());
        for (idx, url) in gallery.iter().enumerate() {
            let active = shown_image == Some(url.as_str());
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
                .children(items)
                .into_any_element(),
        )
    }

    fn pack_header(
        &self,
        active_tab: SheetTab,
        tabs: Vec<SegmentedOption<SheetTab>>,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> Div {
        let show_tabs = tabs.len() > 1;
        let this_tab = cx.entity();
        div()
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
                        self.hit.icon_url.as_deref(),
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
            })
    }

    fn overview(
        &self,
        image: Option<&str>,
        thumbs_el: Option<AnyElement>,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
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
                        image,
                        self.hit.icon_url.as_deref(),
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
            .into_any_element()
    }

    fn version_list(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .min_h_0()
            .px(px(18.))
            .overflow_hidden()
            .child(
                gpui::uniform_list(
                    ("sheet-versions", self.detail_gen as usize),
                    count,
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
            .into_any_element()
    }

    fn mod_list(&self, lang: Language, window: &Window, cx: &mut Context<Self>) -> AnyElement {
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
                            let pair = &filtered[idx * 2..(idx * 2 + 2).min(filtered.len())];
                            let mut row = div().w_full().h(px(46.)).flex().gap(px(10.0));
                            for &index in pair {
                                let entry = this.entries[index].clone();
                                this.images
                                    .ensure_icon(&entry.id, entry.icon_url.as_deref(), cx);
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

    fn footer(
        &self,
        has_choice: bool,
        installing: bool,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> Div {
        let proj_url_id = self.hit.project_id.clone();
        let this_install = cx.entity().clone();
        let can_install = !self.version_id.is_empty() && !installing;

        let release = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.))
            .text_size(px(12.))
            .text_color(theme::soft())
            .when(has_choice, |el| {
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
        div()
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
            )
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
        let has_choice = supported.iter().any(|v| v.id == self.version_id);
        let installing = store.content.read(cx).is_installing(&self.hit.project_id);

        let thumbs_el = self.gallery_strip(&gallery, shown_image.as_deref(), cx);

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
        let active_tab = if tabs.iter().any(|t| t.value == self.tab) {
            self.tab
        } else {
            SheetTab::Overview
        };

        let pack_header = self.pack_header(active_tab, tabs, lang, cx);
        let scroll_body = match active_tab {
            SheetTab::Overview => self.overview(shown_image.as_deref(), thumbs_el, lang, cx),
            SheetTab::Versions => self.version_list(supported.len(), cx),
            SheetTab::Mods => self.mod_list(lang, window, cx),
        };

        let footer = self.footer(has_choice, installing, lang, cx);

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
