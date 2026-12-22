use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Div, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Size, Stateful, Styled, Window, anchored, deferred, div, point, px,
};

use crate::anim;
use crate::theme;

const MODAL_FADE_MS: f32 = 140.0;

pub fn dismiss_overlay(
    vp: Size<Pixels>,
    priority: usize,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    child: impl IntoElement,
) -> AnyElement {
    let close_l = Rc::new(on_close);
    let close_r = close_l.clone();
    deferred(
        anchored().position(point(px(0.0), px(0.0))).child(
            div()
                .relative()
                .w(vp.width)
                .h(vp.height)
                .occlude()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    close_l(window, cx);
                })
                .on_mouse_down(MouseButton::Right, move |_, window, cx| {
                    cx.stop_propagation();
                    close_r(window, cx);
                })
                .child(child),
        ),
    )
    .with_priority(priority)
    .into_any_element()
}

pub fn modal_fade_alpha(opened_at: Instant, window: &mut Window) -> f32 {
    if anim::reduced_motion() {
        return 1.0;
    }
    let p = (opened_at.elapsed().as_secs_f32() * 1000.0 / MODAL_FADE_MS).clamp(0.0, 1.0);
    if p < 1.0 {
        window.request_animation_frame();
    }
    anim::EASE_OUT.eval(p)
}

pub fn modal_card(id: &'static str, width: f32, border: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(width))
        .rounded(theme::r_l())
        .bg(theme::panel())
        .border_1()
        .border_color(border)
        .shadow(theme::shadow_modal())
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

pub fn modal_backdrop(
    id: &'static str,
    alpha: f32,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
    card: impl IntoElement,
) -> AnyElement {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::scrim())
        .opacity(alpha)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            on_dismiss(window, cx);
        })
        .on_scroll(|_, _, cx| cx.stop_propagation())
        .child(card)
        .into_any_element()
}
