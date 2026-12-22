use gpui::{
    AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder,
    px,
};

use crate::theme;
use crate::ui::label::{LabelColor, eyebrow};

pub fn section_group(heading: &str, rows: Vec<AnyElement>) -> AnyElement {
    div()
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(eyebrow(heading.to_owned(), LabelColor::Default, false))
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .rounded(theme::r_l())
                .bg(theme::raised())
                .border_1()
                .border_color(theme::edge())
                .children(rows),
        )
        .into_any_element()
}

pub fn stacked_row(border_top: bool, label: Option<AnyElement>, child: AnyElement) -> AnyElement {
    div()
        .w_full()
        .px(px(16.0))
        .pt(px(12.0))
        .pb(px(14.0))
        .when(border_top, |el| el.border_t_1().border_color(theme::edge()))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .children(label)
        .child(child)
        .into_any_element()
}

pub fn stacked_text_row(border_top: bool, label: Option<&str>, child: AnyElement) -> AnyElement {
    stacked_row(
        border_top,
        label.map(|text| row_title(text).into_any_element()),
        child,
    )
}

pub fn row_title(text: &str) -> Div {
    div()
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::text())
        .child(text.to_owned())
}

pub fn setting_row(border_top: bool) -> Div {
    div()
        .w_full()
        .min_h(px(50.0))
        .px(px(16.0))
        .py(px(8.0))
        .when(border_top, |el| el.border_t_1().border_color(theme::edge()))
        .flex()
        .items_center()
}
