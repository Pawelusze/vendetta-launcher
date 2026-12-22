use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{AnyElement, App, IntoElement, RenderImage, Styled, Window, div, img, px};

use crate::i18n::format::{play_time, until_next_change};
use crate::render::pixelfont::{PIXEL_LINE, PixelColor, PixelFont};

const GUI_SCALE: u32 = 2;

#[derive(Default)]
pub struct ActionBarCache {
    entries: HashMap<(String, PixelColor), (Arc<RenderImage>, u32)>,
    retired: Vec<Arc<RenderImage>>,
}

impl ActionBarCache {
    pub fn release_retired(&mut self, window: &mut Window, cx: &mut App) {
        for old in self.retired.drain(..) {
            cx.drop_image(old, Some(window));
        }
    }

    pub fn render_bar(
        &mut self,
        font: Option<&PixelFont>,
        label: &str,
        color: PixelColor,
        started_at_ms: Option<u64>,
    ) -> (AnyElement, Option<u64>) {
        let (text, next_tick_ms) = if let Some(started) = started_at_ms {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(started);
            let elapsed = now_ms.saturating_sub(started);
            (
                format!("{label} (Time: {})", play_time(elapsed)),
                Some(until_next_change(elapsed)),
            )
        } else {
            (label.to_owned(), None)
        };

        let Some(font) = font else {
            return (
                div()
                    .h(px((PIXEL_LINE * GUI_SCALE) as f32))
                    .into_any_element(),
                next_tick_ms,
            );
        };

        let key = (text.clone(), color);
        if self.entries.len() >= 8 && !self.entries.contains_key(&key) {
            for (_, (old_img, _)) in self.entries.drain() {
                self.retired.push(old_img);
            }
        }
        let (image, logical_w) = self
            .entries
            .entry(key)
            .or_insert_with(|| font.render_gpui_image(&text, color, GUI_SCALE))
            .clone();

        let el = img(image)
            .w(px(logical_w as f32))
            .h(px((PIXEL_LINE * GUI_SCALE) as f32))
            .into_any_element();
        (el, next_tick_ms)
    }
}
