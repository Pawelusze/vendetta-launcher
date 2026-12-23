use gpui::{
    AnyElement, CursorStyle, Decorations, InteractiveElement, IntoElement, MouseButton,
    ParentElement, ResizeEdge, StatefulInteractiveElement, Styled, Window, WindowControlArea, div,
    prelude::FluentBuilder, px, rgba,
};

use crate::theme;
use crate::ui::icon::icon;

const BUTTON_WIDTH: f32 = 42.0;
const BUTTON_HEIGHT: f32 = 32.0;
const EDGE: f32 = 5.0;
const CORNER: f32 = 12.0;
const NATIVE_BUTTONS_WIDTH: f32 = 92.0;
const PLAIN_PADDING: f32 = 22.0;

fn client_drawn(window: &Window) -> bool {
    matches!(window.window_decorations(), Decorations::Client { .. })
}

pub fn leading_padding() -> f32 {
    if cfg!(target_os = "macos") {
        NATIVE_BUTTONS_WIDTH
    } else {
        PLAIN_PADDING
    }
}

pub fn drag_area() -> gpui::Div {
    div().window_control_area(WindowControlArea::Drag)
}

pub fn window_controls(window: &Window) -> Option<AnyElement> {
    let shown = cfg!(target_os = "windows") || (cfg!(target_os = "linux") && client_drawn(window));
    shown.then(|| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(control(
                "window-minimize",
                "icons/minimize.svg",
                WindowControlArea::Min,
            ))
            .child(control(
                "window-maximize",
                "icons/maximize.svg",
                WindowControlArea::Max,
            ))
            .child(control(
                "window-close",
                "icons/close.svg",
                WindowControlArea::Close,
            ))
            .into_any_element()
    })
}

fn control(id: &'static str, path: &'static str, area: WindowControlArea) -> AnyElement {
    let hover = if area == WindowControlArea::Close {
        rgba(0xc42b1cff)
    } else {
        rgba(0xffffff1a)
    };
    div()
        .id(id)
        .w(px(BUTTON_WIDTH))
        .h(px(BUTTON_HEIGHT))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(theme::r_s())
        .text_color(theme::soft())
        .hover(move |s| s.bg(hover).text_color(theme::text()))
        .occlude()
        .window_control_area(area)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(cfg!(not(target_os = "windows")), |el| {
            el.on_click(move |_, window, _| match area {
                WindowControlArea::Min => window.minimize_window(),
                WindowControlArea::Max => window.zoom_window(),
                WindowControlArea::Close => window.remove_window(),
                WindowControlArea::Drag => {}
            })
        })
        .child(icon(path, px(14.0)))
        .into_any_element()
}

pub fn resize_edges(window: &Window) -> Vec<AnyElement> {
    if !cfg!(target_os = "linux") || !client_drawn(window) || window.is_maximized() {
        return Vec::new();
    }
    let edge = px(EDGE);
    let corner = px(CORNER);
    let zero = px(0.0);
    let strip = |side: ResizeEdge, cursor: CursorStyle| {
        div().absolute().occlude().cursor(cursor).on_mouse_down(
            MouseButton::Left,
            move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(side);
            },
        )
    };
    vec![
        strip(ResizeEdge::Top, CursorStyle::ResizeUpDown)
            .top(zero)
            .left(corner)
            .right(corner)
            .h(edge),
        strip(ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
            .bottom(zero)
            .left(corner)
            .right(corner)
            .h(edge),
        strip(ResizeEdge::Left, CursorStyle::ResizeLeftRight)
            .left(zero)
            .top(corner)
            .bottom(corner)
            .w(edge),
        strip(ResizeEdge::Right, CursorStyle::ResizeLeftRight)
            .right(zero)
            .top(corner)
            .bottom(corner)
            .w(edge),
        strip(ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight)
            .top(zero)
            .left(zero)
            .size(corner),
        strip(ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight)
            .bottom(zero)
            .right(zero)
            .size(corner),
        strip(ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)
            .top(zero)
            .right(zero)
            .size(corner),
        strip(ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft)
            .bottom(zero)
            .left(zero)
            .size(corner),
    ]
    .into_iter()
    .map(IntoElement::into_any_element)
    .collect()
}
