use std::ops::Range;

use gpui::{
    App, Bounds, Context, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, HighlightStyle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point, Render, SharedString, Styled,
    StyledText, TextLayout, UTF16Selection, UnderlineStyle, Window, canvas, div, fill, point,
    prelude::FluentBuilder, px, size,
};

use crate::theme;

const MAX_UNDO: usize = 64;

#[derive(Clone, Copy, Debug)]
pub enum TextInputEvent {
    Change,
    Submit,
    Escape,
    Blur,
}

#[derive(Clone, Debug)]
struct Snapshot {
    value: String,
    cursor: usize,
    anchor: usize,
}

pub struct TextInput {
    pub value: String,
    pub placeholder: SharedString,
    pub max_len: Option<usize>,
    pub bare: bool,
    pub pill: bool,
    pub large_pill: bool,
    pub multiline: bool,
    pub centered: bool,
    pub custom_height: Option<f32>,
    pub font_family: &'static str,
    pub font_size: f32,
    pub bold: bool,
    cursor: usize,
    anchor: usize,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    marked: Option<Range<usize>>,
    layout: Option<TextLayout>,
    scroll: Pixels,
    selecting: bool,
    was_focused: bool,
    focus_handle: FocusHandle,
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        Self {
            value: String::new(),
            placeholder: placeholder.into(),
            max_len: None,
            bare: false,
            pill: false,
            large_pill: false,
            multiline: false,
            centered: false,
            custom_height: None,
            font_family: theme::FONT_BODY,
            font_size: theme::SIZE_BASE,
            bold: false,
            cursor: 0,
            anchor: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            marked: None,
            layout: None,
            scroll: px(0.0),
            selecting: false,
            was_focused: false,
            focus_handle,
        }
    }

    pub fn set_value(
        &mut self,
        value: impl Into<String>,
        select_all: bool,
        cx: &mut Context<Self>,
    ) {
        self.value = value.into();
        let len = self.value.chars().count();
        self.cursor = len;
        self.anchor = if select_all { 0 } else { len };
        self.marked = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        cx.notify();
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>) {
        self.placeholder = placeholder.into();
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    pub fn inject_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        self.insert_text(text, cx);
    }

    fn char_len(&self) -> usize {
        self.value.chars().count()
    }

    fn selection_range(&self) -> (usize, usize) {
        if self.anchor <= self.cursor {
            (self.anchor, self.cursor)
        } else {
            (self.cursor, self.anchor)
        }
    }

    fn has_selection(&self) -> bool {
        self.anchor != self.cursor
    }

    fn byte_index(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
    }

    fn char_index(&self, byte_idx: usize) -> usize {
        self.value
            .char_indices()
            .take_while(|(b, _)| *b < byte_idx)
            .count()
    }

    fn to_utf16(&self, char_idx: usize) -> usize {
        self.value.chars().take(char_idx).map(char::len_utf16).sum()
    }

    fn char_from_utf16(&self, offset: usize) -> usize {
        let mut units = 0;
        self.value
            .chars()
            .take_while(|c| {
                let before = units;
                units += c.len_utf16();
                before < offset
            })
            .count()
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        if self.value.is_empty() {
            return 0;
        }
        self.layout.as_ref().map_or(self.cursor, |layout| {
            let byte = layout
                .index_for_position(position)
                .unwrap_or_else(|nearest| nearest);
            self.char_index(byte)
        })
    }

    fn select_for_input(&mut self, range: Option<Range<usize>>) {
        let target = range
            .map(|r| self.char_from_utf16(r.start)..self.char_from_utf16(r.end))
            .or_else(|| self.marked.take());
        if let Some(target) = target {
            self.anchor = target.start;
            self.cursor = target.end;
        }
        self.marked = None;
    }

    fn keep_caret_visible(&mut self, frame: Bounds<Pixels>, caret_x: Pixels) -> bool {
        let scroll = if caret_x < frame.left() {
            self.scroll - (frame.left() - caret_x)
        } else if caret_x + px(2.0) > frame.right() {
            self.scroll + (caret_x + px(2.0) - frame.right())
        } else {
            return false;
        };
        let changed = scroll.max(px(0.0)) != self.scroll;
        self.scroll = scroll.max(px(0.0));
        changed
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(Snapshot {
            value: self.value.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        });
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(Snapshot {
                value: self.value.clone(),
                cursor: self.cursor,
                anchor: self.anchor,
            });
            self.value = prev.value;
            self.cursor = prev.cursor;
            self.anchor = prev.anchor;
            cx.emit(TextInputEvent::Change);
            cx.notify();
        }
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(Snapshot {
                value: self.value.clone(),
                cursor: self.cursor,
                anchor: self.anchor,
            });
            self.value = next.value;
            self.cursor = next.cursor;
            self.anchor = next.anchor;
            cx.emit(TextInputEvent::Change);
            cx.notify();
        }
    }

    fn prev_word(&self, from: usize) -> usize {
        let chars: Vec<char> = self.value.chars().take(from).collect();
        let mut i = chars.len();
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    }

    fn next_word(&self, from: usize) -> usize {
        let chars: Vec<char> = self.value.chars().collect();
        let len = chars.len();
        let mut i = from.min(len);
        while i < len && !chars[i].is_whitespace() {
            i += 1;
        }
        while i < len && chars[i].is_whitespace() {
            i += 1;
        }
        i
    }

    fn delete_selection_raw(&mut self) -> bool {
        if !self.has_selection() {
            return false;
        }
        let (start, end) = self.selection_range();
        let b_start = self.byte_index(start);
        let b_end = self.byte_index(end);
        self.value.replace_range(b_start..b_end, "");
        self.cursor = start;
        self.anchor = start;
        true
    }

    fn move_cursor(&mut self, target: usize, extend: bool) {
        self.cursor = target.min(self.char_len());
        if !extend {
            self.anchor = self.cursor;
        }
    }

    fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let allow_nl = self.multiline;
        let filtered: String = text
            .chars()
            .filter(|c| !c.is_control() || (allow_nl && *c == '\n'))
            .collect();
        if filtered.is_empty() {
            return;
        }
        self.push_undo();
        self.delete_selection_raw();
        let current_len = self.char_len();
        let allowed = match self.max_len {
            Some(max) => max.saturating_sub(current_len),
            None => usize::MAX,
        };
        let to_insert: String = filtered.chars().take(allowed).collect();
        if to_insert.is_empty() {
            return;
        }
        let byte_pos = self.byte_index(self.cursor);
        self.value.insert_str(byte_pos, &to_insert);
        self.cursor += to_insert.chars().count();
        self.anchor = self.cursor;
        cx.emit(TextInputEvent::Change);
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform || ks.modifiers.control;
        let shift = ks.modifiers.shift;
        let alt = ks.modifiers.alt;

        if ks.key == "escape" {
            cx.stop_propagation();
            cx.emit(TextInputEvent::Escape);
            return;
        }
        if ks.key == "enter" {
            cx.stop_propagation();
            if self.multiline {
                self.insert_text("\n", cx);
            } else {
                cx.emit(TextInputEvent::Submit);
            }
            return;
        }
        if cmd && ks.key == "z" {
            cx.stop_propagation();
            if shift {
                self.redo(cx);
            } else {
                self.undo(cx);
            }
            return;
        }
        if cmd && ks.key == "a" {
            cx.stop_propagation();
            self.anchor = 0;
            self.cursor = self.char_len();
            cx.notify();
            return;
        }
        if cmd && ks.key == "c" {
            cx.stop_propagation();
            let text = if self.has_selection() {
                let (s, e) = self.selection_range();
                self.value[self.byte_index(s)..self.byte_index(e)].to_owned()
            } else {
                self.value.clone()
            };
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            return;
        }
        if cmd && ks.key == "x" {
            cx.stop_propagation();
            if self.has_selection() {
                let (s, e) = self.selection_range();
                let text = self.value[self.byte_index(s)..self.byte_index(e)].to_owned();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                self.push_undo();
                self.delete_selection_raw();
                cx.emit(TextInputEvent::Change);
                cx.notify();
            } else {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.value.clone()));
            }
            return;
        }
        if cmd && ks.key == "v" {
            cx.stop_propagation();
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                self.insert_text(&text, cx);
            }
            return;
        }
        if ks.key == "backspace" {
            cx.stop_propagation();
            if self.has_selection() {
                self.push_undo();
                self.delete_selection_raw();
                cx.emit(TextInputEvent::Change);
                cx.notify();
            } else if self.cursor > 0 {
                self.push_undo();
                let end = self.byte_index(self.cursor);
                let start_char = if cmd {
                    0
                } else if alt {
                    self.prev_word(self.cursor)
                } else {
                    self.cursor - 1
                };
                let start = self.byte_index(start_char);
                self.value.replace_range(start..end, "");
                self.cursor = start_char;
                self.anchor = start_char;
                cx.emit(TextInputEvent::Change);
                cx.notify();
            }
            return;
        }
        if ks.key == "delete" {
            cx.stop_propagation();
            let len = self.char_len();
            if self.has_selection() {
                self.push_undo();
                self.delete_selection_raw();
                cx.emit(TextInputEvent::Change);
                cx.notify();
            } else if self.cursor < len {
                self.push_undo();
                let end_char = if alt {
                    self.next_word(self.cursor)
                } else {
                    self.cursor + 1
                };
                let start = self.byte_index(self.cursor);
                let end = self.byte_index(end_char);
                self.value.replace_range(start..end, "");
                cx.emit(TextInputEvent::Change);
                cx.notify();
            }
            return;
        }
        if ks.key == "left" {
            cx.stop_propagation();
            let target = if cmd {
                0
            } else if alt {
                self.prev_word(self.cursor)
            } else if self.has_selection() && !shift {
                self.selection_range().0
            } else {
                self.cursor.saturating_sub(1)
            };
            self.move_cursor(target, shift);
            cx.notify();
            return;
        }
        if ks.key == "right" {
            cx.stop_propagation();
            let len = self.char_len();
            let target = if cmd {
                len
            } else if alt {
                self.next_word(self.cursor)
            } else if self.has_selection() && !shift {
                self.selection_range().1
            } else {
                (self.cursor + 1).min(len)
            };
            self.move_cursor(target, shift);
            cx.notify();
            return;
        }
        if ks.key == "home" {
            cx.stop_propagation();
            self.move_cursor(0, shift);
            cx.notify();
            return;
        }
        if ks.key == "end" {
            cx.stop_propagation();
            let len = self.char_len();
            self.move_cursor(len, shift);
            cx.notify();
            return;
        }

        if !cmd && let Some(ref ch) = ks.key_char {
            cx.stop_propagation();
            self.insert_text(ch, cx);
        }
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        if self.was_focused && !focused {
            self.anchor = self.cursor;
            cx.emit(TextInputEvent::Blur);
        }
        self.was_focused = focused;

        if self.value.is_empty() || self.multiline || self.centered || !focused {
            self.scroll = px(0.0);
        }

        let mut highlights = Vec::new();
        if self.has_selection() {
            let (start, end) = self.selection_range();
            highlights.push((
                self.byte_index(start)..self.byte_index(end),
                HighlightStyle {
                    background_color: Some(theme::accent_tint()),
                    ..Default::default()
                },
            ));
        } else if let Some(marked) = &self.marked {
            highlights.push((
                self.byte_index(marked.start)..self.byte_index(marked.end),
                HighlightStyle {
                    underline: Some(UnderlineStyle {
                        thickness: px(1.0),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ));
        }
        let (shown, color) = if !self.value.is_empty() {
            (SharedString::from(self.value.clone()), theme::text())
        } else if self.large_pill {
            (self.placeholder.clone(), theme::soft())
        } else {
            (self.placeholder.clone(), theme::muted())
        };
        let text = StyledText::new(shown).with_highlights(highlights);
        let layout = text.layout().clone();
        self.layout = Some(layout.clone());

        let caret = self.byte_index(self.cursor);
        let show_caret = focused && !self.has_selection();
        let caret_height = px(self.font_size * 1.1);
        let scrolls = !self.multiline && !self.centered;
        let input = cx.entity();
        let focus = self.focus_handle.clone();
        let overlay = canvas(
            |_, _, _| {},
            move |frame, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(frame, input.clone()), cx);
                let Some(origin) = layout.position_for_index(caret) else {
                    return;
                };
                if focused
                    && scrolls
                    && input.update(cx, |input, _| input.keep_caret_visible(frame, origin.x))
                {
                    let input = input.clone();
                    cx.defer(move |cx| input.update(cx, |_, cx| cx.notify()));
                }
                if show_caret {
                    let top = origin.y + (layout.line_height() - caret_height) / 2.0;
                    window.paint_quad(fill(
                        Bounds::new(point(origin.x, top), size(px(1.5), caret_height)),
                        theme::text(),
                    ));
                }
            },
        )
        .absolute()
        .inset_0();

        let content = div()
            .relative()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .text_color(color)
            .map(|el| {
                if self.multiline {
                    el.line_height(px(self.font_size * 1.45))
                } else {
                    el.flex()
                        .items_center()
                        .whitespace_nowrap()
                        .when(self.centered, |el| el.justify_center())
                }
            })
            .child(
                div()
                    .relative()
                    .left(-self.scroll)
                    .pr(px(2.0))
                    .when(!self.multiline, |el| el.flex_none())
                    .when(self.multiline, |el| el.w_full())
                    .child(text),
            )
            .child(overlay);

        let (height, padding, radius) = if self.large_pill {
            (54.0, 24.0, theme::r_pill())
        } else if self.pill {
            let height = self.custom_height.unwrap_or(36.0);
            let padding = if height <= 32.0 { 12.0 } else { 14.0 };
            (height, padding, theme::r_pill())
        } else {
            let padding = if self.centered { 8.0 } else { 14.0 };
            (self.custom_height.unwrap_or(40.0), padding, theme::r_m())
        };
        let (bg, border) = if focused {
            (theme::well_hover(), theme::edge_focus())
        } else {
            (theme::well(), theme::edge())
        };

        div()
            .w_full()
            .map(|el| {
                if self.bare {
                    return el
                        .flex()
                        .items_center()
                        .when_some(self.custom_height, |el, h| el.h(px(h)));
                }
                let el = el
                    .px(px(padding))
                    .rounded(radius)
                    .bg(bg)
                    .border_1()
                    .border_color(border);
                if self.multiline {
                    el.min_h(px(96.0)).py(px(10.0))
                } else {
                    el.h(px(height)).flex().items_center()
                }
            })
            .overflow_hidden()
            .font_family(self.font_family)
            .text_size(px(self.font_size))
            .font_weight(if self.bold {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .track_focus(&self.focus_handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus_handle, cx);
                    this.marked = None;
                    if event.click_count >= 2 {
                        this.anchor = 0;
                        this.cursor = this.char_len();
                    } else {
                        this.selecting = true;
                        this.move_cursor(this.index_at(event.position), event.modifiers.shift);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.selecting && event.dragging() {
                    this.move_cursor(this.index_at(event.position), true);
                    cx.notify();
                } else {
                    this.selecting = false;
                }
            }))
            .on_key_down(cx.listener(Self::on_key_down))
            .child(content)
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let (start, end) = (
            self.char_from_utf16(range.start),
            self.char_from_utf16(range.end),
        );
        *adjusted = Some(self.to_utf16(start)..self.to_utf16(end));
        Some(self.value[self.byte_index(start)..self.byte_index(end)].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (start, end) = self.selection_range();
        Some(UTF16Selection {
            range: self.to_utf16(start)..self.to_utf16(end),
            reversed: self.cursor < self.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked
            .as_ref()
            .map(|r| self.to_utf16(r.start)..self.to_utf16(r.end))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_for_input(range);
        if !text.is_empty() {
            self.insert_text(text, cx);
        } else if self.delete_selection_raw() {
            cx.emit(TextInputEvent::Change);
            cx.notify();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_for_input(range);
        let start = self.selection_range().0;
        self.replace_text_in_range(None, text, window, cx);
        self.marked = (!text.is_empty() && self.cursor > start).then_some(start..self.cursor);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let start =
            layout.position_for_index(self.byte_index(self.char_from_utf16(range.start)))?;
        let end = layout.position_for_index(self.byte_index(self.char_from_utf16(range.end)))?;
        Some(Bounds::from_corners(
            start,
            point(end.x, end.y + layout.line_height()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.to_utf16(self.index_at(position)))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, Modifiers, TestAppContext};

    use super::*;

    #[gpui::test]
    fn option_key_types_polish_letters(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|_, cx| TextInput::new("", cx));
        input.update_in(cx, |input, window, cx| {
            let event = KeyDownEvent {
                keystroke: Keystroke {
                    modifiers: Modifiers {
                        alt: true,
                        ..Default::default()
                    },
                    key: "a".into(),
                    key_char: Some("ą".into()),
                },
                is_held: false,
                prefer_character_input: false,
            };
            input.on_key_down(&event, window, cx);
            assert_eq!(input.value, "ą");
        });
    }

    #[gpui::test]
    fn composed_accents_replace_the_marked_text(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|_, cx| TextInput::new("", cx));
        input.update_in(cx, |input, window, cx| {
            input.set_value("a😀b", false, cx);
            input.replace_and_mark_text_in_range(None, "´", None, window, cx);
            assert_eq!(input.marked_text_range(window, cx), Some(4..5));
            input.replace_text_in_range(None, "é", window, cx);
            assert_eq!(input.value, "a😀bé");
            assert_eq!(input.marked_text_range(window, cx), None);
            input.replace_text_in_range(Some(1..3), "x", window, cx);
            assert_eq!(input.value, "axbé");
        });
    }

    #[gpui::test]
    fn long_text_scrolls_to_keep_the_caret_visible(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            let mut input = TextInput::new("", cx);
            input.set_value("abc ".repeat(400), false, cx);
            window.focus(&input.focus_handle, cx);
            input
        });
        cx.run_until_parked();
        input.update(cx, |input, _| assert!(input.scroll > px(0.0)));
    }
}
