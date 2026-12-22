use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::theme;
use crate::ui::icon::icon;

pub fn checkbox(
    id: impl Into<gpui::ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    checkbox_styled(id, checked, label, false, on_toggle)
}

pub fn checkbox_soft(
    id: impl Into<gpui::ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    checkbox_styled(id, checked, label, true, on_toggle)
}

fn checkbox_styled(
    id: impl Into<gpui::ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    soft: bool,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(9.0))
        .when(soft, |el| {
            el.text_size(px(theme::SIZE_MD))
                .text_color(theme::soft())
                .hover(|s| s.text_color(theme::text()))
        })
        .when(!soft, |el| el.text_color(theme::text()))
        .font_weight(FontWeight::MEDIUM)
        .on_click(move |_, window, cx| on_toggle(window, cx))
        .child(
            div()
                .size(px(17.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::r_xs())
                .bg(if checked {
                    theme::accent()
                } else {
                    theme::well()
                })
                .when(!checked, |el| {
                    el.border_1()
                        .border_color(theme::edge_strong())
                        .hover(|s| s.bg(theme::well_hover()))
                })
                .text_color(theme::on_accent())
                .when(checked, |el| el.child(icon("icons/check.svg", px(12.0)))),
        )
        .child(label.into())
        .into_any_element()
}
