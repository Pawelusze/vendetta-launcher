use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use gpui::{Hsla, hsla};
use image::imageops::FilterType;

use crate::assets::Assets;
use crate::render::art::BACKGROUNDS;

const SAMPLE_W: u32 = 24;
const SAMPLE_H: u32 = 16;

pub fn fallback_tint() -> Hsla {
    hsla(214.0 / 360.0, 0.70, 0.52, 1.0)
}

fn rgb_to_tint(red: f32, green: f32, blue: f32) -> Hsla {
    let r = red / 255.0;
    let g = green / 255.0;
    let b = blue / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let mut hue = 0.0f32;
    if delta > 0.0 {
        if (max - r).abs() < 1e-6 {
            hue = ((g - b) / delta) % 6.0;
        } else if (max - g).abs() < 1e-6 {
            hue = (b - r) / delta + 2.0;
        } else {
            hue = (r - g) / delta + 4.0;
        }
    }
    let lightness = (max + min) * 0.5;
    let saturation = if delta == 0.0 {
        0.0
    } else {
        delta / (1.0 - (2.0 * lightness - 1.0).abs()).max(1e-5)
    };
    let deg = ((hue * 60.0) + 360.0) % 360.0;
    hsla(deg / 360.0, saturation.clamp(0.42, 0.78), 0.50, 1.0)
}

static ART_TINT_CACHE: LazyLock<Mutex<HashMap<&'static str, Hsla>>> = LazyLock::new(Mutex::default);

pub fn tint_for_art(key: &'static str) -> Hsla {
    if let Ok(cache) = ART_TINT_CACHE.lock()
        && let Some(&hit) = cache.get(key)
    {
        return hit;
    }
    let computed = BACKGROUNDS
        .iter()
        .find(|b| b.key == key)
        .and_then(|info| Assets::get(info.asset_path))
        .and_then(|file| image::load_from_memory(&file.data).ok())
        .map(|decoded| {
            let small = image::imageops::resize(
                &decoded.to_rgba8(),
                SAMPLE_W,
                SAMPLE_H,
                FilterType::Triangle,
            );
            let mut red = 0.0f32;
            let mut green = 0.0f32;
            let mut blue = 0.0f32;
            let mut total = 0.0f32;
            for px in small.pixels() {
                let r = f32::from(px.0[0]);
                let g = f32::from(px.0[1]);
                let b = f32::from(px.0[2]);
                let max = r.max(g).max(b);
                let min = r.min(g).min(b);
                let sat = (max - min) / 255.0;
                let light = (max + min) / 510.0;
                let weight = sat * sat * (1.0 - (light - 0.5).abs() * 1.7).max(0.05);
                red += r * weight;
                green += g * weight;
                blue += b * weight;
                total += weight;
            }
            if total < 0.01 {
                fallback_tint()
            } else {
                rgb_to_tint(red / total, green / total, blue / total)
            }
        })
        .unwrap_or_else(fallback_tint);

    if let Ok(mut cache) = ART_TINT_CACHE.lock() {
        cache.insert(key, computed);
    }
    computed
}
