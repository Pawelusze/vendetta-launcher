use gpui::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, px,
};

use crate::theme;

struct SimpleTooltip {
    text: SharedString,
}

impl Render for SimpleTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(theme::r_s())
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge_strong())
            .shadow(theme::shadow_menu())
            .text_size(px(theme::SIZE_SM))
            .text_color(theme::text())
            .whitespace_nowrap()
            .child(self.text.clone())
    }
}

pub fn tooltip_text(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_window, cx| {
        let t = text.clone();
        cx.new(|_| SimpleTooltip { text: t }).into()
    }
}
