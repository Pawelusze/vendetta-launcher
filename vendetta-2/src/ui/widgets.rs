use crate::ui::theme;
use gpui::{
    AnyElement, Context, Div, EventEmitter, FocusHandle, Focusable, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Render, RenderImage, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::FluentBuilder, px,
    rgba, svg,
};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub enum TextInputEvent {
    Change,
    Submit(String),
    Escape,
}

pub struct TextInput {
    value: String,
    placeholder: SharedString,
    focus_handle: FocusHandle,
    max_len: usize,
    pill: bool,
    large: bool,
    numeric: bool,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            value: String::new(),
            placeholder: placeholder.into(),
            focus_handle: cx.focus_handle(),
            max_len: 120,
            pill: false,
            large: false,
            numeric: false,
        }
    }

    pub fn with_max_len(mut self, max_len: usize) -> Self {
        self.max_len = max_len;
        self
    }

    pub fn pill(mut self) -> Self {
        self.pill = true;
        self
    }

    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }

    pub fn numeric(mut self) -> Self {
        self.numeric = true;
        self
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;

        if key == "enter" {
            cx.emit(TextInputEvent::Submit(self.value.clone()));
            return;
        }
        if key == "escape" {
            cx.emit(TextInputEvent::Escape);
            return;
        }
        if key == "backspace" {
            if mods.platform || mods.control {
                self.value.clear();
            } else {
                self.value.pop();
            }
            cx.emit(TextInputEvent::Change);
            cx.notify();
            return;
        }
        if (mods.platform || mods.control) && key == "v" {
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                self.push_str(&text);
                cx.emit(TextInputEvent::Change);
                cx.notify();
            }
            return;
        }
        if (mods.platform || mods.control) && key == "a" {
            window.prevent_default();
            return;
        }
        if (mods.platform || mods.control) && key == "c" {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.value.clone()));
            return;
        }
        if mods.platform || mods.control || mods.alt {
            return;
        }
        if let Some(ref key_char) = event.keystroke.key_char {
            self.push_str(key_char);
            cx.emit(TextInputEvent::Change);
            cx.notify();
        }
    }

    fn push_str(&mut self, input: &str) {
        for ch in input.chars() {
            if ch.is_control() {
                continue;
            }
            if self.numeric && !ch.is_ascii_digit() {
                continue;
            }
            if self.value.chars().count() >= self.max_len {
                break;
            }
            self.value.push(ch);
        }
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let radius = if self.pill {
            theme::radius_pill()
        } else {
            theme::radius_m()
        };
        let empty = self.value.is_empty();
        let display = if empty {
            self.placeholder.clone()
        } else {
            SharedString::from(self.value.clone())
        };

        div()
            .id("text-input")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handle);
                    cx.notify();
                }),
            )
            .flex()
            .items_center()
            .w_full()
            .h(if self.large {
                px(54.0)
            } else if self.pill {
                px(42.0)
            } else {
                px(40.0)
            })
            .px(if self.large {
                px(24.0)
            } else if self.pill {
                px(18.0)
            } else {
                px(14.0)
            })
            .rounded(radius)
            .bg(if focused {
                theme::well_hover()
            } else {
                theme::well()
            })
            .border_1()
            .border_color(if focused {
                theme::edge_focus()
            } else {
                theme::edge()
            })
            .text_size(if self.large { px(20.0) } else { px(14.0) })
            .text_color(if empty { theme::muted() } else { theme::text() })
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(1.0))
                    .truncate()
                    .child(display)
                    .when(focused, |el| {
                        el.child(div().w(px(1.5)).h(px(16.0)).bg(theme::text()).rounded(px(1.0)))
                    }),
            )
    }
}

pub fn segmented_bar() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .p(px(3.0))
        .rounded(theme::radius_pill())
        .bg(theme::well())
        .border_1()
        .border_color(theme::edge())
}

pub fn segmented_btn(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(30.0))
        .px(px(14.0))
        .rounded(theme::radius_pill())
        .font_family(theme::FONT_DISPLAY)
        .text_size(px(13.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .bg(if active {
            theme::accent_tint()
        } else {
            rgba(0x00000000).into()
        })
        .border_1()
        .border_color(if active {
            theme::accent_line()
        } else {
            rgba(0x00000000).into()
        })
        .text_color(if active {
            theme::text()
        } else {
            theme::muted()
        })
        .cursor_pointer()
        .hover(|s| s.text_color(theme::text()))
        .on_click(on_click)
        .child(label.into())
}

pub fn svg_icon(path: &'static str, size: Pixels, color: Hsla) -> AnyElement {
    svg()
        .path(SharedString::from(path))
        .size(size)
        .text_color(color)
        .into_any_element()
}

pub fn eyebrow(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(theme::FONT_DISPLAY)
        .text_size(px(10.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme::muted())
        .child(text.into().to_uppercase())
}

pub fn primary_pill(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    disabled: bool,
) -> gpui::Stateful<Div> {
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(18.0))
        .rounded(theme::radius_pill())
        .font_family(theme::FONT_DISPLAY)
        .text_size(px(13.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(label.into());

    if disabled {
        el = el
            .bg(theme::raised())
            .border_1()
            .border_color(theme::edge())
            .text_color(theme::faint());
    } else {
        el = el
            .bg(theme::primary())
            .text_color(theme::on_primary())
            .cursor_pointer()
            .hover(|s| s.bg(theme::primary_hover()));
    }
    el
}

pub fn outline_pill(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    danger: bool,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(34.0))
        .px(px(15.0))
        .rounded(theme::radius_pill())
        .border_1()
        .border_color(if danger {
            rgba(0xf8717155).into()
        } else {
            theme::edge_strong()
        })
        .font_family(theme::FONT_DISPLAY)
        .text_size(px(12.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(if danger {
            theme::danger()
        } else {
            theme::text()
        })
        .cursor_pointer()
        .hover(|s| {
            s.bg(theme::raised()).border_color(if danger {
                theme::danger()
            } else {
                theme::edge_focus()
            })
        })
        .child(label.into())
}

pub fn circle_button(
    id: impl Into<gpui::ElementId>,
    icon_path: &'static str,
    danger: bool,
) -> gpui::Stateful<Div> {
    let color = if danger { theme::danger() } else { theme::soft() };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(32.0))
        .h(px(32.0))
        .rounded(theme::radius_pill())
        .bg(theme::raised())
        .border_1()
        .border_color(theme::edge())
        .cursor_pointer()
        .hover(|s| s.bg(theme::raised_hover()))
        .child(svg_icon(icon_path, px(14.0), color))
}

pub fn group_card() -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .rounded(theme::radius_l())
        .bg(theme::raised())
        .border_1()
        .border_color(theme::edge())
        .overflow_hidden()
}

pub fn group_row(bordered_top: bool) -> Div {
    let mut el = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.0))
        .min_h(px(48.0))
        .px(px(16.0))
        .py(px(8.0))
        .text_size(px(14.0))
        .text_color(theme::text());
    if bordered_top {
        el = el.border_t_1().border_color(theme::edge());
    }
    el
}

pub fn group_row_stacked(bordered_top: bool) -> Div {
    let mut el = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .px(px(16.0))
        .py(px(12.0))
        .text_size(px(14.0))
        .text_color(theme::text());
    if bordered_top {
        el = el.border_t_1().border_color(theme::edge());
    }
    el
}

pub fn checkbox_row(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    on_toggle: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .cursor_pointer()
        .on_click(on_toggle)
        .child(div().text_size(px(14.0)).text_color(theme::text()).child(label.into()))
        .child(
            div()
                .flex()
                .items_center()
                .w(px(38.0))
                .h(px(22.0))
                .p(px(2.0))
                .rounded(theme::radius_pill())
                .bg(if checked {
                    theme::accent()
                } else {
                    theme::well()
                })
                .border_1()
                .border_color(if checked {
                    theme::accent_line()
                } else {
                    theme::edge_strong()
                })
                .justify_end()
                .when(!checked, |el| el.justify_start())
                .child(
                    div()
                        .w(px(16.0))
                        .h(px(16.0))
                        .rounded(theme::radius_pill())
                        .bg(theme::text()),
                ),
        )
}

pub fn skeleton_box(width: Pixels, height: Pixels, radius: Pixels) -> Div {
    div()
        .w(width)
        .h(height)
        .rounded(radius)
        .bg(theme::raised_hover())
        .border_1()
        .border_color(theme::edge())
}

pub fn skeleton_row() -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(14.0))
        .w_full()
        .py(px(12.0))
        .border_b_1()
        .border_color(theme::edge())
        .child(skeleton_box(px(48.0), px(48.0), theme::radius_s()))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(8.0))
                .child(skeleton_box(px(180.0), px(14.0), px(6.0)))
                .child(skeleton_box(px(280.0), px(11.0), px(5.0))),
        )
        .child(skeleton_box(px(84.0), px(32.0), theme::radius_pill()))
}

pub fn empty_state(title: impl Into<SharedString>, hint: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .py(px(48.0))
        .px(px(24.0))
        .child(
            div()
                .w(px(56.0))
                .h(px(56.0))
                .rounded(theme::radius_l())
                .bg(theme::raised())
                .border_1()
                .border_color(theme::edge())
                .flex()
                .items_center()
                .justify_center()
                .child(svg_icon("icons/ghast.svg", px(38.0), theme::soft())),
        )
        .child(
            div()
                .font_family(theme::FONT_DISPLAY)
                .text_size(px(15.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(13.0))
                .text_color(theme::muted())
                .child(hint.into()),
        )
}

pub fn skin_avatar(head: Option<Arc<RenderImage>>, name: &str, size: Pixels) -> AnyElement {
    if let Some(image) = head {
        return div()
            .w(size)
            .h(size)
            .rounded(px(6.0))
            .overflow_hidden()
            .border_1()
            .border_color(theme::edge_strong())
            .child(img(image).size_full().object_fit(gpui::ObjectFit::Cover))
            .into_any_element();
    }
    avatar_badge(name, size).into_any_element()
}

pub fn avatar_badge(name: &str, size: Pixels) -> Div {
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_ascii_uppercase()
        .to_string();
    let hash = crate::ui::blocks::fnv_hash(name);
    let palette = [
        0xe8172fff,
        0x3b82f6ff,
        0x10b981ff,
        0xf59e0bff,
        0x8b5cf6ff,
        0xec4899ff,
    ];
    let color: Hsla = rgba(palette[hash % palette.len()]).into();
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(size)
        .h(size)
        .rounded(px(6.0))
        .bg(color)
        .border_1()
        .border_color(theme::edge_strong())
        .font_family(theme::FONT_DISPLAY)
        .text_size(size * 0.45)
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(theme::text())
        .child(initial)
}
