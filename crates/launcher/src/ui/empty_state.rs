use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};

use crate::theme;
use crate::ui::button::Button;
use crate::ui::icon::icon;

#[derive(Clone, Copy)]
pub enum EmptyIcon {
    Worlds,
    Search,
    Screenshots,
    Package,
    Offline,
    Terminal,
}

impl EmptyIcon {
    // GPUI tints SVG masks with the inherited text color. Both layers
    // share one viewBox so the accent stays aligned at either size.
    fn layers(self) -> (&'static str, &'static str, u32) {
        match self {
            Self::Worlds => (
                "icons/empty-world.svg",
                "icons/empty-world-accent.svg",
                0xa0d994,
            ),
            Self::Search => (
                "icons/empty-search.svg",
                "icons/empty-search-accent.svg",
                0xffd490,
            ),
            Self::Screenshots => (
                "icons/empty-photo.svg",
                "icons/empty-photo-accent.svg",
                0xff9c86,
            ),
            Self::Package => (
                "icons/empty-package.svg",
                "icons/empty-package-accent.svg",
                0x92dacc,
            ),
            Self::Offline => (
                "icons/empty-offline.svg",
                "icons/empty-offline-accent.svg",
                0xffac82,
            ),
            Self::Terminal => (
                "icons/empty-terminal.svg",
                "icons/empty-terminal-accent.svg",
                0xb6a5fa,
            ),
        }
    }

    fn render(self, small: bool) -> impl IntoElement {
        let size = px(if small { 36. } else { 48. });
        let (base, accent, color) = self.layers();
        div()
            .relative()
            .flex_none()
            .size(size)
            .text_color(gpui::rgb(0xc6c6d0))
            .child(icon(base, size))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .text_color(gpui::rgb(color))
                    .child(icon(accent, size)),
            )
    }
}

pub fn empty_state(
    symbol: EmptyIcon,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    compact: bool,
    action: Option<Button>,
) -> AnyElement {
    let hint_s: SharedString = hint.into();
    let small = compact && !matches!(symbol, EmptyIcon::Worlds | EmptyIcon::Screenshots);
    div()
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .px(px(16.))
        .pt(px(if small { 16. } else { 44. }))
        .pb(px(if compact { 20. } else { 28. }))
        .child(symbol.render(small))
        .child(
            div()
                .mt(px(if small { 8. } else { 12. }))
                .max_w(px(310.))
                .text_center()
                .text_color(theme::text())
                .text_size(px(if small { 14. } else { 16. }))
                .line_height(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .when(!hint_s.is_empty(), |el| {
            el.child(
                div()
                    .mt(px(3.))
                    .max_w(px(310.0))
                    .text_color(theme::muted())
                    .text_size(px(theme::SIZE_MD))
                    .line_height(px(19.))
                    .text_center()
                    .child(hint_s),
            )
        })
        .when_some(action, |el, btn| el.child(div().mt(px(15.0)).child(btn)))
        .into_any_element()
}
