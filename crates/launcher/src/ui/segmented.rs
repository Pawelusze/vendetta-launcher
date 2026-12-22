use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder,
    px,
};

use crate::anim;
use crate::theme;
use crate::ui::bounds::on_bounds;

const SLIDE_MS: f32 = 280.0;

#[derive(Clone, Default)]
pub struct SegmentedTrack {
    inner: Rc<RefCell<TrackState>>,
}

#[derive(Default)]
struct TrackState {
    selected: usize,
    initialized: bool,
    container_x: f32,
    slots: Vec<(f32, f32)>,
    from: (f32, f32),
    to: (f32, f32),
    anim_start: Option<Instant>,
}

impl SegmentedTrack {
    pub fn new() -> Self {
        Self::default()
    }

    fn begin_frame(&self, selected: usize, count: usize) {
        let mut s = self.inner.borrow_mut();
        if s.slots.len() != count {
            s.slots.resize(count, (0.0, 0.0));
        }
        if s.initialized && s.selected != selected {
            let current = current_rect(&s, Instant::now());
            s.from = current;
            s.selected = selected;
            s.anim_start = if anim::reduced_motion() {
                None
            } else {
                Some(Instant::now())
            };
        } else {
            s.selected = selected;
        }
    }

    fn record_container(&self, bounds: Bounds<Pixels>) {
        self.inner.borrow_mut().container_x = f32::from(bounds.origin.x);
    }

    fn record_slot(&self, index: usize, bounds: Bounds<Pixels>) {
        let mut s = self.inner.borrow_mut();
        if index < s.slots.len() {
            s.slots[index] = (f32::from(bounds.origin.x), f32::from(bounds.size.width));
        }
        if index == s.selected && f32::from(bounds.size.width) > 0.0 {
            let rel = (
                f32::from(bounds.origin.x) - s.container_x,
                f32::from(bounds.size.width),
            );
            if !s.initialized {
                s.from = rel;
                s.to = rel;
                s.initialized = true;
            } else {
                s.to = rel;
            }
        }
    }
}

fn current_rect(s: &TrackState, now: Instant) -> (f32, f32) {
    let target = if s.selected < s.slots.len() && s.slots[s.selected].1 > 0.0 {
        (s.slots[s.selected].0 - s.container_x, s.slots[s.selected].1)
    } else {
        s.to
    };
    let Some(start) = s.anim_start else {
        return target;
    };
    let p = (now.duration_since(start).as_secs_f32() * 1000.0 / SLIDE_MS).clamp(0.0, 1.0);
    let e = anim::SEGMENTED.eval(p);
    (
        s.from.0 + (target.0 - s.from.0) * e,
        s.from.1 + (target.1 - s.from.1) * e,
    )
}

pub struct SegmentedOption<T> {
    pub value: T,
    pub label: SharedString,
}

#[derive(Clone, Copy, Default)]
pub struct SegmentedStyle {
    pub small: bool,
    pub plain: bool,
    pub compact_tabs: bool,
}

pub fn segmented<T: Copy + PartialEq + 'static>(
    id_prefix: &'static str,
    track: SegmentedTrack,
    current: T,
    options: Vec<SegmentedOption<T>>,
    style: SegmentedStyle,
    on_change: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let selected_idx = options
        .iter()
        .position(|opt| opt.value == current)
        .unwrap_or(0);
    if !style.plain {
        track.begin_frame(selected_idx, options.len());
    }

    let btn_h = if style.small { px(26.0) } else { px(30.0) };
    let font_size = if style.compact_tabs {
        px(theme::SIZE_XS)
    } else if style.small || style.plain {
        px(theme::SIZE_SM)
    } else {
        px(theme::SIZE_MD)
    };

    let mut container = div()
        .relative()
        .flex()
        .items_center()
        .when(style.compact_tabs, |el| {
            el.flex_1().min_w_0().justify_between()
        })
        .when(!style.compact_tabs, |el| el.flex_none())
        .when(!style.plain, |el| {
            let thumb_track = track.clone();
            el.p(px(2.0))
                .rounded(theme::r_pill())
                .bg(theme::well())
                .border_1()
                .border_color(theme::edge())
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let now = Instant::now();
                            let (left, width, animating) = {
                                let mut s = thumb_track.inner.borrow_mut();
                                let (l, w) = current_rect(&s, now);
                                let mut anim = false;
                                if let Some(start) = s.anim_start {
                                    if now.duration_since(start).as_secs_f32() * 1000.0 >= SLIDE_MS
                                    {
                                        s.anim_start = None;
                                    } else {
                                        anim = true;
                                    }
                                }
                                (l, w, anim)
                            };
                            if width <= 0.0 {
                                return;
                            }
                            let thumb_bounds = Bounds {
                                origin: gpui::point(
                                    px(thumb_track.inner.borrow().container_x + left),
                                    bounds.origin.y,
                                ),
                                size: gpui::size(px(width), bounds.size.height),
                            };
                            window.paint_quad(gpui::quad(
                                thumb_bounds,
                                bounds.size.height / 2.0,
                                theme::accent_tint(),
                                px(1.0),
                                theme::accent_line(),
                                gpui::BorderStyle::Solid,
                            ));
                            if animating {
                                window.request_animation_frame();
                            }
                        },
                    )
                    .absolute()
                    .top(px(2.0))
                    .bottom(px(2.0))
                    .left_0()
                    .right_0(),
                )
        });

    for (idx, opt) in options.into_iter().enumerate() {
        let active = opt.value == current;
        let value = opt.value;
        let on_change = on_change.clone();
        let pad_x = if style.compact_tabs {
            px(4.0)
        } else if style.plain {
            px(9.0)
        } else if style.small {
            px(12.0)
        } else {
            px(14.0)
        };

        let btn = div()
            .id((id_prefix, idx))
            .relative()
            .h(btn_h)
            .flex()
            .items_center()
            .justify_center()
            .px(pad_x)
            .when(style.plain && idx == 0, |el| el.pl_0())
            .rounded(theme::r_pill())
            .font_family(theme::FONT_DISPLAY)
            .text_size(font_size)
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .text_color(if active {
                theme::text()
            } else {
                theme::muted()
            })
            .hover(|s| s.text_color(theme::text()))
            .on_click(move |_, window, cx| {
                if !active {
                    on_change(value, window, cx);
                }
            })
            .child(opt.label);

        if style.plain {
            container = container.child(btn);
        } else {
            let slot_track = track.clone();
            container = container.child(on_bounds(btn, move |b| slot_track.record_slot(idx, b)));
        }
    }

    if style.plain {
        container.into_any_element()
    } else {
        on_bounds(container, move |b| track.record_container(b))
    }
}
