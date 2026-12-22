use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px};

use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelColor {
    Default,
    Yellow,
}

pub fn eyebrow(text: impl Into<SharedString>, color: LabelColor, fit: bool) -> AnyElement {
    let text = text.into().to_uppercase();
    let fg = match color {
        LabelColor::Default => theme::muted(),
        LabelColor::Yellow => theme::warning(),
    };
    let mut el = div()
        .min_w_0()
        .font_family(theme::FONT_DISPLAY)
        .text_size(px(theme::SIZE_XS))
        .font_weight(FontWeight::MEDIUM)
        .line_height(px(theme::SIZE_XS * 1.3))
        .text_color(fg)
        .whitespace_nowrap();
    if fit {
        el = el.overflow_hidden().text_ellipsis();
    }
    el.child(text).into_any_element()
}

pub fn title(text: impl Into<SharedString>) -> AnyElement {
    div()
        .min_w_0()
        .font_family(theme::FONT_EDITORIAL)
        .text_size(px(26.0))
        .font_weight(FontWeight::BOLD)
        .line_height(px(26.0 * 1.12))
        .text_color(theme::text())
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(text.into())
        .into_any_element()
}
