use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, rgba,
};

use crate::i18n::{Language, tr};
use crate::theme;
use crate::ui::bounds::probe_bounds;
use crate::ui::icon::icon;
use crate::ui::modal::dismiss_overlay;

pub fn sort_options(lang: Language) -> Vec<SelectOption> {
    ["relevance", "downloads", "updated", "newest"]
        .into_iter()
        .map(|k| SelectOption::new(k, tr(lang, &format!("sort.{k}"))))
        .collect()
}

const MENU_MAX_H: f32 = 280.0;
const MENU_GAP: f32 = 6.0;

#[derive(Clone, Debug)]
pub struct SelectOption {
    pub value: String,
    pub label: SharedString,
}

impl SelectOption {
    pub fn new(value: impl Into<String>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SelectChange(pub String);

#[derive(Clone, Copy, Default)]
pub struct SelectStyle {
    pub quiet: bool,
    pub bar: bool,
    pub stepper: bool,
    pub header_picker: bool,
}

pub struct SelectView {
    id_prefix: &'static str,
    pub value: String,
    pub options: Vec<SelectOption>,
    pub display: Option<SharedString>,
    pub style: SelectStyle,
    pub open: bool,
    cursor: usize,
    trigger_bounds: Rc<RefCell<Bounds<Pixels>>>,
    focus_handle: FocusHandle,
}

impl EventEmitter<SelectChange> for SelectView {}

impl SelectView {
    pub fn new(
        id_prefix: &'static str,
        value: impl Into<String>,
        options: Vec<SelectOption>,
        style: SelectStyle,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id_prefix,
            value: value.into(),
            options,
            display: None,
            style,
            open: false,
            cursor: 0,
            trigger_bounds: Rc::new(RefCell::new(Bounds::default())),
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn set_options(&mut self, options: Vec<SelectOption>, cx: &mut Context<Self>) {
        self.options = options;
        cx.notify();
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.open {
            self.open = false;
            cx.notify();
            true
        } else {
            false
        }
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
        } else {
            self.cursor = self
                .options
                .iter()
                .position(|o| o.value == self.value)
                .unwrap_or(0);
            self.open = true;
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    fn choose(&mut self, val: String, cx: &mut Context<Self>) {
        let changed = self.value != val;
        self.value = val.clone();
        self.open = false;
        if changed {
            cx.emit(SelectChange(val));
        }
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if !self.open {
            if key == "down" || key == "up" {
                cx.stop_propagation();
                self.toggle(window, cx);
            }
            return;
        }
        match key {
            "down" => {
                cx.stop_propagation();
                if !self.options.is_empty() {
                    self.cursor = (self.cursor + 1) % self.options.len();
                    cx.notify();
                }
            }
            "up" => {
                cx.stop_propagation();
                if !self.options.is_empty() {
                    self.cursor = (self.cursor + self.options.len() - 1) % self.options.len();
                    cx.notify();
                }
            }
            "enter" => {
                cx.stop_propagation();
                if let Some(opt) = self.options.get(self.cursor).cloned() {
                    self.choose(opt.value, cx);
                }
            }
            "escape" => {
                cx.stop_propagation();
                self.open = false;
                cx.notify();
            }
            _ => {}
        }
    }
}

impl Focusable for SelectView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SelectView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current_label: SharedString = self
            .display
            .clone()
            .or_else(|| {
                self.options
                    .iter()
                    .find(|o| o.value == self.value)
                    .map(|o| o.label.clone())
            })
            .unwrap_or_default();

        let open = self.open;
        let trigger = div()
            .id((self.id_prefix, 0usize))
            .flex()
            .items_center()
            .justify_between()
            .overflow_hidden()
            .when(self.style.bar, |el| {
                el.h(px(26.0))
                    .pl(px(8.0))
                    .pr(px(6.0))
                    .gap(px(4.0))
                    .rounded(theme::r_s())
                    .text_size(px(theme::SIZE_XS))
                    .font_weight(FontWeight::MEDIUM)
                    .bg(if open {
                        theme::raised_hover()
                    } else {
                        gpui::transparent_black()
                    })
                    .text_color(if open { theme::text() } else { theme::muted() })
                    .hover(|s| s.bg(theme::raised_hover()).text_color(theme::text()))
            })
            .when(self.style.header_picker, |el| {
                el.w_full()
                    .h(px(30.0))
                    .pl_0()
                    .pr(px(8.0))
                    .gap(px(6.0))
                    .rounded(theme::r_pill())
                    .text_size(px(theme::SIZE_MD))
                    .font_weight(FontWeight::MEDIUM)
                    .bg(if open {
                        theme::raised()
                    } else {
                        gpui::transparent_black()
                    })
                    .text_color(theme::text())
                    .hover(|s| s.bg(theme::raised()))
            })
            .when(self.style.stepper, |el| {
                el.h(px(28.0))
                    .pl(px(10.0))
                    .pr(px(8.0))
                    .gap(px(6.0))
                    .rounded(theme::r_pill())
                    .text_size(px(theme::SIZE_BASE))
                    .font_weight(FontWeight::MEDIUM)
                    .bg(if open {
                        theme::raised()
                    } else {
                        gpui::transparent_black()
                    })
                    .text_color(theme::text())
                    .hover(|s| s.bg(theme::raised()))
            })
            .when(
                self.style.quiet
                    && !self.style.bar
                    && !self.style.stepper
                    && !self.style.header_picker,
                |el| {
                    el.h(px(28.0))
                        .pl(px(10.0))
                        .pr(px(6.0))
                        .gap(px(6.0))
                        .rounded(theme::r_pill())
                        .text_size(px(theme::SIZE_MD))
                        .font_weight(FontWeight::MEDIUM)
                        .bg(if open {
                            theme::raised()
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if open { theme::text() } else { theme::soft() })
                        .hover(|s| s.bg(theme::raised()).text_color(theme::text()))
                },
            )
            .when(
                !self.style.quiet
                    && !self.style.bar
                    && !self.style.stepper
                    && !self.style.header_picker,
                |el| {
                    el.w_full()
                        .h(px(36.0))
                        .pl(px(14.0))
                        .pr(px(8.0))
                        .gap(px(8.0))
                        .rounded(theme::r_pill())
                        .bg(if open {
                            theme::raised_hover()
                        } else {
                            theme::raised()
                        })
                        .border_1()
                        .border_color(theme::edge())
                        .text_color(theme::text())
                        .font_weight(FontWeight::MEDIUM)
                        .hover(|s| s.bg(theme::raised_hover()))
                },
            )
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx)))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(current_label),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(theme::muted())
                    .child(icon("icons/chevron.svg", px(13.5))),
            );

        let wrapped = probe_bounds(trigger, self.trigger_bounds.clone());

        let popup = if self.open {
            let vp = window.viewport_size();
            let vw = f32::from(vp.width);
            let vh = f32::from(vp.height);
            let b = *self.trigger_bounds.borrow();
            let bx = f32::from(b.origin.x);
            let by = f32::from(b.origin.y);
            let bw = f32::from(b.size.width);
            let bh = f32::from(b.size.height);

            let width = bw.max(200.0);
            let height = ((self.options.len() as f32) * 34.0 + 12.0).min(MENU_MAX_H);
            let below = vh - (by + bh) - MENU_GAP;
            let top = if below >= height {
                by + bh + MENU_GAP
            } else {
                (by - height - MENU_GAP).max(MENU_GAP)
            };
            let left = bx.min((vw - width - MENU_GAP).max(MENU_GAP));

            let mut rows = Vec::with_capacity(self.options.len());
            for (idx, opt) in self.options.iter().enumerate() {
                let is_active = opt.value == self.value;
                let is_cursor = idx == self.cursor;
                let val = opt.value.clone();
                rows.push(
                    div()
                        .id((self.id_prefix, idx + 100))
                        .w_full()
                        .h(px(34.0))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .rounded(theme::r_s())
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .bg(if is_cursor {
                            theme::raised()
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if is_active || is_cursor {
                            theme::text()
                        } else {
                            theme::muted()
                        })
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .on_hover(cx.listener(move |this, hovering: &bool, _, cx| {
                            if *hovering && this.cursor != idx {
                                this.cursor = idx;
                                cx.notify();
                            }
                        }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.choose(val.clone(), cx);
                        }))
                        .child(opt.label.clone()),
                );
            }

            let menu_box = div()
                .id((self.id_prefix, 9999usize))
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(width))
                .max_h(px(MENU_MAX_H))
                .overflow_y_scroll()
                .p(px(6.0))
                .rounded(theme::r_m())
                .bg(rgba(0x141213ff))
                .border_1()
                .border_color(theme::edge_strong())
                .shadow(theme::shadow_modal())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .children(rows);

            let this_close = cx.entity().clone();
            Some(dismiss_overlay(
                vp,
                60,
                move |_, cx| {
                    this_close.update(cx, |this, cx| {
                        this.open = false;
                        cx.notify();
                    });
                },
                menu_box,
            ))
        } else {
            None
        };

        div().min_w_0().child(wrapped).children(popup)
    }
}
