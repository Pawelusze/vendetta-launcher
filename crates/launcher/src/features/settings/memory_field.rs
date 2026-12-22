use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AppContext, Bounds, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::i18n::Language;
use crate::i18n::format::gigabytes;
use crate::theme;
use crate::ui::bounds::probe_bounds;
use crate::ui::text_input::{TextInput, TextInputEvent};

const MIN_GB: f64 = 1.0;
const MAX_GB: f64 = 32.0;
const SLIDER_MIN: f32 = 2048.0;
const SLIDER_MAX: f32 = 16384.0;
const SLIDER_STEP: f32 = 512.0;

#[derive(Clone, Copy, Debug)]
pub struct MemoryChange(pub u32);

pub struct MemoryField {
    pub value: u32,
    pub lang: Language,
    editing: bool,
    dragging: bool,
    input: Entity<TextInput>,
    track_bounds: Rc<RefCell<Bounds<Pixels>>>,
}

impl EventEmitter<MemoryChange> for MemoryField {}

impl MemoryField {
    pub fn new(value: u32, lang: Language, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut inp = TextInput::new("", cx);
            inp.bare = true;
            inp.max_len = Some(5);
            inp.font_size = theme::SIZE_XL;
            inp.bold = true;
            inp
        });
        cx.subscribe(&input, |this, _, event, cx| match event {
            TextInputEvent::Submit | TextInputEvent::Blur => this.commit_edit(cx),
            TextInputEvent::Escape => {
                this.editing = false;
                cx.notify();
            }
            TextInputEvent::Change => {}
        })
        .detach();
        Self {
            value,
            lang,
            editing: false,
            dragging: false,
            input,
            track_bounds: Rc::new(RefCell::new(Bounds::default())),
        }
    }

    pub fn set_value(&mut self, value: u32, lang: Language, cx: &mut Context<Self>) {
        self.lang = lang;
        if !self.editing && self.value != value {
            self.value = value;
            cx.notify();
        }
    }

    fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let formatted = gigabytes(self.lang, self.value as f64);
        self.editing = true;
        self.input
            .update(cx, |inp, cx| inp.set_value(formatted, true, cx));
        self.input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn commit_edit(&mut self, cx: &mut Context<Self>) {
        if !self.editing {
            return;
        }
        self.editing = false;
        let raw = self.input.read(cx).value.replace(',', ".");
        if let Ok(parsed) = raw.trim().parse::<f64>()
            && parsed.is_finite()
        {
            let clamped = parsed.clamp(MIN_GB, MAX_GB);
            let rounded = (clamped * 100.0).round() / 100.0;
            let mb = (rounded * 1024.0).round() as u32;
            if mb != self.value {
                self.value = mb;
                cx.emit(MemoryChange(mb));
            }
        }
        cx.notify();
    }

    fn set_from_x(&mut self, x: f32, emit: bool, cx: &mut Context<Self>) {
        let b = *self.track_bounds.borrow();
        let w = f32::from(b.size.width).max(1.0);
        let rel = ((x - f32::from(b.origin.x)) / w).clamp(0.0, 1.0);
        let raw = SLIDER_MIN + rel * (SLIDER_MAX - SLIDER_MIN);
        let stepped =
            ((raw / SLIDER_STEP).round() * SLIDER_STEP).clamp(SLIDER_MIN, SLIDER_MAX) as u32;
        if stepped != self.value {
            self.value = stepped;
            if emit {
                cx.emit(MemoryChange(stepped));
            }
            cx.notify();
        }
    }
}

impl Render for MemoryField {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frac = ((self.value as f32 - SLIDER_MIN) / (SLIDER_MAX - SLIDER_MIN)).clamp(0.0, 1.0);
        let track_w = f32::from(self.track_bounds.borrow().size.width).max(1.0);
        let thumb_left = (frac * (track_w - 14.0)).clamp(0.0, (track_w - 14.0).max(0.0));

        let amount = div()
            .h(px(28.0))
            .flex()
            .items_baseline()
            .gap(px(5.0))
            .child(if self.editing {
                div()
                    .w(px(62.0))
                    .h(px(28.0))
                    .child(self.input.clone())
                    .into_any_element()
            } else {
                div()
                    .id("mem-amount")
                    .text_size(px(theme::SIZE_XL))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text())
                    .on_click(cx.listener(|this, _, window, cx| this.start_edit(window, cx)))
                    .child(gigabytes(self.lang, self.value as f64))
                    .into_any_element()
            })
            .child(
                div()
                    .text_size(px(theme::SIZE_BASE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::muted())
                    .child("GB"),
            );

        let slider_inner = div()
            .id("mem-slider")
            .relative()
            .w_full()
            .h(px(22.0))
            .flex()
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.dragging = true;
                    this.set_from_x(f32::from(ev.position.x), true, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.dragging {
                    if ev.pressed_button == Some(MouseButton::Left) {
                        this.set_from_x(f32::from(ev.position.x), true, cx);
                    } else {
                        this.dragging = false;
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.dragging = false;
                }),
            )
            .child(
                div()
                    .w_full()
                    .h(px(3.0))
                    .rounded(theme::r_pill())
                    .bg(theme::surface()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(thumb_left))
                    .top(px(4.0))
                    .size(px(14.0))
                    .rounded(theme::r_pill())
                    .bg(theme::text()),
            );

        let slider = probe_bounds(slider_inner, self.track_bounds.clone());

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(amount)
            .child(slider)
    }
}
