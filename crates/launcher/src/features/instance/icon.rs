use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, img, px};

use crate::render::blocks::{BlockDef, seeded_block};
use crate::render::textures::{cached_block_thumb, cached_remote_image};
use crate::theme;

pub fn block_thumb_el(block: &BlockDef, size: f32) -> AnyElement {
    if let Some(image) = cached_block_thumb(&block.id) {
        img(image).size(px(size)).flex_none().into_any_element()
    } else {
        div()
            .size(px(size))
            .flex_none()
            .rounded(theme::r_s())
            .bg(theme::well())
            .into_any_element()
    }
}

pub fn instance_icon_el(seed: &str, url: Option<&str>, size: f32) -> AnyElement {
    if let Some(u) = url
        && let Some(Some(image)) = cached_remote_image(u)
    {
        return div()
            .size(px(size))
            .flex_none()
            .rounded(theme::r_s())
            .overflow_hidden()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::edge())
            .child(img(image).size(px(size)))
            .into_any_element();
    }
    let fallback = seeded_block(seed);
    block_thumb_el(&fallback, size)
}
