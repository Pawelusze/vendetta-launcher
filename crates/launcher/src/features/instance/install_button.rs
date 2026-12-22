use std::f32::consts::PI;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::FluentBuilder, px,
};

use crate::anim;
use crate::theme;
use crate::ui::icon::icon;

#[allow(clippy::too_many_arguments)]
pub fn render_install_button(
    id: impl Into<gpui::ElementId>,
    busy: bool,
    progress: Option<f32>,
    disabled: bool,
    spin_origin: Instant,
    window: &mut Window,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let reduced = anim::reduced_motion();
    let elapsed = spin_origin.elapsed().as_secs_f32();
    let spin_angle = if busy && progress.is_none() && !reduced {
        (elapsed / 0.9).fract() * 2.0 * PI
    } else {
        0.0
    };
    let nudge_y = if busy && !reduced {
        ((elapsed * PI * 2.0).sin() * 0.5 + 0.5) * 1.5
    } else {
        0.0
    };
    if busy && !reduced && window.is_window_active() {
        window.request_animation_frame();
    }

    let is_disabled = disabled || busy;
    let mut btn = div()
        .id(id)
        .relative()
        .size(px(30.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_color(if busy {
            theme::accent()
        } else if disabled {
            theme::faint()
        } else {
            theme::muted()
        })
        .when(!is_disabled, |el| el.hover(|s| s.text_color(theme::text())));

    if busy {
        let share = progress.unwrap_or(0.28).clamp(0.02, 1.0);
        btn = btn
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds: Bounds<Pixels>, _, window, _| {
                        let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
                        let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
                        let radius = 13.0;
                        let stroke = px(2.6);
                        draw_arc(
                            window,
                            (cx, cy),
                            radius,
                            0.0,
                            2.0 * PI,
                            stroke,
                            theme::edge(),
                        );
                        let start = -PI * 0.5 + spin_angle;
                        draw_arc(
                            window,
                            (cx, cy),
                            radius,
                            start,
                            share * 2.0 * PI,
                            stroke,
                            theme::accent(),
                        );
                    },
                )
                .absolute()
                .inset(px(-1.0)),
            )
            .child(
                div()
                    .relative()
                    .top(px(nudge_y))
                    .child(icon("icons/arrow-down.svg", px(15.0))),
            );
    } else {
        btn = btn.child(icon("icons/download.svg", px(16.0)));
    }

    if !is_disabled {
        btn = btn.on_click(move |_, window, cx| on_click(window, cx));
    }
    btn.into_any_element()
}

fn draw_arc(
    window: &mut Window,
    (cx, cy): (f32, f32),
    radius: f32,
    start: f32,
    sweep: f32,
    stroke: Pixels,
    color: gpui::Hsla,
) {
    let steps = ((sweep.abs() / (2.0 * PI)) * 32.0).ceil().max(6.0) as usize;
    let mut builder = PathBuilder::stroke(stroke);
    for i in 0..=steps {
        let a = start + sweep * (i as f32 / steps as f32);
        let pt = point(px(cx + a.cos() * radius), px(cy + a.sin() * radius));
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
