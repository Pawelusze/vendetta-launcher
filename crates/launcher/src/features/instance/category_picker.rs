use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Bounds, Context, EventEmitter, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, rgba,
};

use crate::i18n::{Language, tr};
use crate::theme;
use crate::ui::bounds::probe_bounds;
use crate::ui::icon::icon;
use crate::ui::modal::dismiss_overlay;

#[derive(Clone, Debug)]
pub struct CategoryChange(pub String);

pub struct CategoryPicker {
    pub value: String,
    pub options: Vec<(String, SharedString)>,
    pub lang: Language,
    pub open: bool,
    trigger_bounds: Rc<RefCell<Bounds<Pixels>>>,
}

impl EventEmitter<CategoryChange> for CategoryPicker {}

impl CategoryPicker {
    pub fn new(lang: Language) -> Self {
        Self {
            value: String::new(),
            options: Vec::new(),
            lang,
            open: false,
            trigger_bounds: Rc::new(RefCell::new(Bounds::default())),
        }
    }

    pub fn set_options(
        &mut self,
        options: Vec<(String, SharedString)>,
        lang: Language,
        cx: &mut Context<Self>,
    ) {
        self.options = options;
        self.lang = lang;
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

    fn pick(&mut self, next: String, cx: &mut Context<Self>) {
        self.open = false;
        if self.value != next {
            self.value = next.clone();
            cx.emit(CategoryChange(next));
        }
        cx.notify();
    }
}

impl Render for CategoryPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filtered = !self.value.is_empty();
        let current_label: SharedString = if !filtered {
            tr(self.lang, "category.all").into()
        } else {
            self.options
                .iter()
                .find(|(v, _)| v == &self.value)
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| self.value.clone().into())
        };

        let trigger = div()
            .id("cat-trigger")
            .h(px(26.0))
            .max_w(px(120.0))
            .flex_none()
            .pl(px(8.0))
            .pr(px(6.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .rounded(theme::r_s())
            .text_size(px(theme::SIZE_XS))
            .font_weight(FontWeight::MEDIUM)
            .bg(if filtered {
                theme::accent_tint()
            } else if self.open {
                theme::raised_hover()
            } else {
                gpui::transparent_black()
            })
            .when(filtered, |el| {
                el.border_1().border_color(theme::accent_line())
            })
            .text_color(if filtered || self.open {
                theme::text()
            } else {
                theme::muted()
            })
            .hover(|s| {
                if filtered {
                    s
                } else {
                    s.bg(theme::raised_hover()).text_color(theme::text())
                }
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.open = !this.open;
                cx.notify();
            }))
            .child(div().min_w_0().truncate().child(current_label))
            .child(
                div()
                    .flex_none()
                    .text_color(if self.open {
                        theme::text()
                    } else {
                        theme::muted()
                    })
                    .child(icon("icons/chevron.svg", px(13.5))),
            );

        let wrapped = probe_bounds(trigger, self.trigger_bounds.clone());

        let popup = if self.open {
            let vp = window.viewport_size();
            let vw = f32::from(vp.width);
            let vh = f32::from(vp.height);
            let b = *self.trigger_bounds.borrow();
            let right_edge = f32::from(b.origin.x) + f32::from(b.size.width);
            let deck_w = 340.0;
            let left = (right_edge - deck_w).clamp(8.0, (vw - deck_w - 8.0).max(8.0));
            let top_below = f32::from(b.origin.y) + f32::from(b.size.height) + 6.0;
            let rows_count = (self.options.len() + 1).div_ceil(2);
            let est_h = (rows_count as f32 * 37.0 + 16.0).min(360.0);
            let top = if top_below + est_h <= vh - 8.0 {
                top_below
            } else {
                (f32::from(b.origin.y) - est_h - 6.0).max(8.0)
            };

            let mut all_opts = Vec::with_capacity(self.options.len() + 1);
            all_opts.push((
                String::new(),
                SharedString::from(tr(self.lang, "category.all")),
            ));
            all_opts.extend(self.options.iter().cloned());

            let mut grid_rows = Vec::new();
            for pair in all_opts.chunks(2) {
                let mut row = div().w_full().flex().gap(px(3.0));
                for (val, label) in pair {
                    let active = val == &self.value;
                    let next = if active { String::new() } else { val.clone() };
                    row = row.child(
                        div()
                            .id(SharedString::from(format!("cat-opt-{val}")))
                            .flex_1()
                            .min_w_0()
                            .h(px(34.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(theme::r_s())
                            .text_size(px(theme::SIZE_MD))
                            .font_weight(FontWeight::MEDIUM)
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .bg(if active {
                                theme::accent_tint()
                            } else {
                                gpui::transparent_black()
                            })
                            .when(active, |el| {
                                el.border_1().border_color(theme::accent_line())
                            })
                            .text_color(if active {
                                theme::text()
                            } else {
                                theme::muted()
                            })
                            .when(!active, |el| {
                                el.hover(|s| s.bg(rgba(0xffffff0f)).text_color(theme::text()))
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.pick(next.clone(), cx);
                            }))
                            .child(label.clone()),
                    );
                }
                if pair.len() == 1 {
                    row = row.child(div().flex_1());
                }
                grid_rows.push(row);
            }

            let deck = div()
                .id("cat-deck")
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(deck_w))
                .max_h(px(360.0))
                .overflow_y_scroll()
                .p(px(8.0))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .rounded(theme::r_m())
                .bg(rgba(0x141213ff))
                .border_1()
                .border_color(theme::edge_strong())
                .shadow(theme::shadow_modal())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .children(grid_rows);

            let this_close = cx.entity().clone();
            Some(dismiss_overlay(
                vp,
                55,
                move |_, cx| {
                    this_close.update(cx, |this, cx| {
                        this.open = false;
                        cx.notify();
                    });
                },
                deck,
            ))
        } else {
            None
        };

        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(wrapped)
            .when(filtered, |el| {
                el.child(
                    div()
                        .id("cat-clear")
                        .size(px(28.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme::r_pill())
                        .text_color(theme::muted())
                        .hover(|s| s.bg(rgba(0xffffff14)).text_color(theme::text()))
                        .on_click(cx.listener(|this, _, _, cx| this.pick(String::new(), cx)))
                        .child(icon("icons/close.svg", px(12.0))),
                )
            })
            .children(popup)
    }
}
