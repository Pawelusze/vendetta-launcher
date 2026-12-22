use gpui::{
    AnyElement, Hsla, IntoElement, ObjectFit, ParentElement, Styled, StyledImage, div, img,
    prelude::FluentBuilder, px, rgba,
};

use crate::render::textures::{cached_remote_banner, cached_remote_image};
use crate::theme;

pub fn tone_color(color: Option<u32>) -> Hsla {
    let Some(c) = color else {
        return rgba(0x000000ff).into();
    };
    let r = (((c >> 16) & 0xff) as f32 * 0.34).round() as u32;
    let g = (((c >> 8) & 0xff) as f32 * 0.34).round() as u32;
    let b = ((c & 0xff) as f32 * 0.34).round() as u32;
    rgba((r << 24) | (g << 16) | (b << 8) | 0xff).into()
}

pub fn render_pack_cover(
    image_url: Option<&str>,
    icon_url: Option<&str>,
    color: Option<u32>,
    rounded: bool,
    mark_size: f32,
) -> AnyElement {
    if let Some(url) = image_url
        && let Some(Some(image)) = cached_remote_banner(url)
    {
        return div()
            .size_full()
            .overflow_hidden()
            .when(rounded, |el| el.rounded(theme::r_m()))
            .bg(theme::raised())
            .child(img(image).size_full().object_fit(ObjectFit::Cover))
            .into_any_element();
    }

    let mark = icon_url.and_then(|u| cached_remote_image(u).flatten());
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .when(rounded, |el| el.rounded(theme::r_m()))
        .bg(tone_color(color))
        .when_some(mark, |el, icon_img| {
            el.child(
                div()
                    .size(px(mark_size))
                    .rounded(px(mark_size * 0.18))
                    .overflow_hidden()
                    .border_1()
                    .border_color(theme::edge())
                    .child(img(icon_img).size_full().object_fit(ObjectFit::Cover)),
            )
        })
        .into_any_element()
}
