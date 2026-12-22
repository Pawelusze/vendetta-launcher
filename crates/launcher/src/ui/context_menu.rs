use gpui::{
    AnyElement, App, ClickEvent, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Point, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, rgba,
};

use crate::theme;
use crate::ui::modal::dismiss_overlay;

const MARGIN: f32 = 8.0;

pub fn context_menu(
    id: &'static str,
    pos: Point<Pixels>,
    width: f32,
    est_height: f32,
    window: &Window,
    on_close: impl Fn(&mut Window, &mut App) + Clone + 'static,
    items: Vec<AnyElement>,
) -> AnyElement {
    let vp = window.viewport_size();
    let max_x = (f32::from(vp.width) - width - MARGIN).max(MARGIN);
    let max_y = (f32::from(vp.height) - est_height - MARGIN).max(MARGIN);
    let left = f32::from(pos.x).clamp(MARGIN, max_x);
    let top = f32::from(pos.y).clamp(MARGIN, max_y);

    let menu = div()
        .id((id, 1usize))
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .flex()
        .flex_col()
        .p(px(6.0))
        .rounded(theme::r_m())
        .bg(rgba(0x0c0a0bf2))
        .border_1()
        .border_color(theme::edge_strong())
        .shadow(theme::shadow_modal())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .children(items);

    dismiss_overlay(vp, 80, on_close, menu)
}

pub fn menu_item(
    id: &'static str,
    label: impl Into<SharedString>,
    danger: bool,
    armed: bool,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let color = if disabled {
        theme::faint()
    } else if danger {
        theme::danger()
    } else {
        theme::text()
    };
    let hover_bg = if danger {
        rgba(0xf871711f).into()
    } else {
        theme::raised()
    };

    let mut el = div()
        .id(id)
        .h(px(34.0))
        .w_full()
        .flex()
        .items_center()
        .px(px(10.0))
        .rounded(theme::r_s())
        .text_size(px(theme::SIZE_BASE))
        .font_weight(if armed {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(color)
        .when(armed, |el| el.bg(rgba(0xf871711f)));

    if !disabled {
        el = el.hover(move |s| s.bg(hover_bg)).on_click(on_click);
    }
    el.child(label.into()).into_any_element()
}

pub fn menu_divider() -> AnyElement {
    div()
        .h(px(1.0))
        .mx(px(8.0))
        .my(px(3.0))
        .bg(theme::edge())
        .into_any_element()
}
