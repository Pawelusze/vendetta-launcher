use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, rgba,
};

use super::{DiscoverView, ROW_GAP, ROW_HEIGHT};
use crate::features::instance::icon::instance_icon_el;
use crate::i18n::format::{compact_number, loader_name};
use crate::i18n::{Language, tr};
use crate::state::store::AppStore;
use crate::theme;
use crate::ui::button::Button;
use crate::ui::icon::icon;

impl DiscoverView {
    pub(super) fn render_rows(
        &mut self,
        range: std::ops::Range<usize>,
        lang: Language,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let count = self.hits.len();
        if range.end.saturating_add(4) >= count
            && !self.loading
            && self.failure.is_none()
            && (count as u32) < self.total
        {
            self.schedule_search(count as u32, 0, cx);
        }
        range
            .map(|idx| {
                let Some(hit) = self.hits.get(idx).cloned() else {
                    let more = cx.entity();
                    return div()
                        .w_full()
                        .h(px(ROW_HEIGHT + ROW_GAP))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Button::outline(
                                "disc-more",
                                tr(
                                    lang,
                                    if self.failure.is_some() {
                                        "common.retry"
                                    } else {
                                        "drawer.more"
                                    },
                                ),
                            )
                            .small()
                            .disabled(self.loading)
                            .on_click(move |_, cx| {
                                more.update(cx, |v, cx| v.schedule_search(count as u32, 0, cx))
                            }),
                        )
                        .into_any_element();
                };
                self.ensure_hit_media(&hit, cx);
                let is_selected = self.selected_idx == idx;
                let loader = self
                    .loader
                    .map(loader_name)
                    .or_else(|| primary_loader(&hit.categories));
                let dl_compact = compact_number(lang, hit.downloads);

                let hover_id = hit.project_id.clone();
                let hover_cover = hit.featured_gallery.clone();
                div()
                    .w_full()
                    .h(px(ROW_HEIGHT + ROW_GAP))
                    .child(
                        div()
                            .id(("disc-row", idx))
                            .relative()
                            .w_full()
                            .h(px(ROW_HEIGHT))
                            .flex_none()
                            .pl(px(12.0))
                            .pr(px(14.0))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .rounded(theme::r_m())
                            .overflow_hidden()
                            .bg(if is_selected {
                                rgba(0xffffff13)
                            } else {
                                rgba(0x00000000)
                            })
                            .border_1()
                            .border_color(if is_selected {
                                theme::edge_strong()
                            } else {
                                rgba(0x00000000).into()
                            })
                            .when(!is_selected, |el| el.hover(|s| s.bg(rgba(0xffffff08))))
                            .on_hover(cx.listener(move |_this, hovered: &bool, _, cx| {
                                if !*hovered {
                                    return;
                                }
                                AppStore::of(cx)
                                    .bridge
                                    .prefetch_project(&hover_id, hover_cover.as_deref());
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.selected_idx = idx;
                                    if this.split_active {
                                        this.sync_preview(true, cx);
                                    } else if let Some(hit) = this.hits.get(idx).cloned() {
                                        this.open_modal_sheet(hit, cx);
                                    }
                                    cx.notify();
                                }),
                            )
                            .when(is_selected, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top(px(12.0))
                                        .bottom(px(12.0))
                                        .w(px(2.5))
                                        .rounded(theme::r_pill())
                                        .bg(theme::accent()),
                                )
                            })
                            .child(div().flex_none().child(instance_icon_el(
                                &hit.project_id,
                                hit.icon_url.as_deref(),
                                48.0,
                            )))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(px(15.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme::text())
                                                    .child(hit.title),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.))
                                                    .text_size(px(12.))
                                                    .text_color(theme::soft())
                                                    .child(icon("icons/download.svg", px(13.)))
                                                    .child(dl_compact),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.))
                                            .text_color(theme::soft())
                                            .child(clean_summary(&hit.description)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(7.))
                                            .items_center()
                                            .text_color(theme::muted())
                                            .text_size(px(12.))
                                            .when_some(loader, |el, l| {
                                                el.child(
                                                    div().font_weight(FontWeight::MEDIUM).child(l),
                                                )
                                                .child("·")
                                            })
                                            .child(div().min_w_0().truncate().child(hit.author)),
                                    ),
                            ),
                    )
                    .into_any_element()
            })
            .collect()
    }
}

fn clean_summary(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn primary_loader(categories: &[String]) -> Option<&'static str> {
    for cat in categories {
        match cat.as_str() {
            "fabric" => return Some("Fabric"),
            "neoforge" => return Some("NeoForge"),
            "forge" => return Some("Forge"),
            "quilt" => return Some("Quilt"),
            _ => {}
        }
    }
    None
}
