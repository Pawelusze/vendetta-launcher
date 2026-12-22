use std::collections::HashMap;
use std::sync::Arc;

use cobble_core::CoreState;
use cobble_core::game::textures as core_tex;
use gpui::RenderImage;
use image::{Frame, Rgba, RgbaImage};
use serde::Deserialize;

pub const PIXEL_LINE: u32 = 12;
const BASELINE: i32 = 10;
const SPACE_ADVANCE: i32 = 4;
const SHADOW_OFFSET: i32 = 1;
const DEFAULT_HEIGHT: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelColor {
    White,
    Red,
    Ink,
}

impl PixelColor {
    fn palette(self) -> ([u8; 3], Option<[u8; 3]>) {
        match self {
            Self::White => ([0xff, 0xff, 0xff], Some([0x3f, 0x3f, 0x3f])),
            Self::Red => ([0xff, 0x55, 0x55], Some([0x3f, 0x15, 0x15])),
            Self::Ink => ([0x00, 0x00, 0x00], None),
        }
    }
}

#[derive(Deserialize)]
struct FontLayout {
    #[serde(default)]
    providers: Vec<Provider>,
}

#[derive(Deserialize)]
struct Provider {
    #[serde(rename = "type")]
    kind: Option<String>,
    file: Option<String>,
    height: Option<f32>,
    ascent: Option<i32>,
    chars: Option<Vec<String>>,
}

#[derive(Clone, Copy)]
struct Glyph {
    atlas: usize,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    draw_width: u32,
    draw_height: u32,
    top: i32,
    advance: i32,
}

pub struct PixelFont {
    atlases: Vec<RgbaImage>,
    glyphs: HashMap<char, Glyph>,
}

fn texture_name(file: &str) -> String {
    file.trim_start_matches("minecraft:")
        .trim_end_matches(".png")
        .to_owned()
}

fn last_ink(atlas: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> i32 {
    for col in (0..w).rev() {
        for row in 0..h {
            if atlas.get_pixel(x + col, y + row).0[3] > 0 {
                return col as i32;
            }
        }
    }
    -1
}

fn build_pixel_font(
    providers: Vec<Provider>,
    raw_map: HashMap<String, Vec<u8>>,
) -> Option<Arc<PixelFont>> {
    let mut atlases = Vec::new();
    let mut glyphs = HashMap::new();

    for provider in &providers {
        let Some(file) = provider.file.as_deref() else {
            continue;
        };
        let name = texture_name(file);
        let Some(bytes) = raw_map.get(&name) else {
            continue;
        };
        let Ok(decoded) = image::load_from_memory(bytes) else {
            continue;
        };
        let atlas = decoded.to_rgba8();
        let rows: Vec<Vec<char>> = provider
            .chars
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(|r| r.chars().collect())
            .collect();
        let cols = rows.first().map(|r| r.len()).unwrap_or(0);
        if cols == 0 || rows.is_empty() {
            continue;
        }
        let w = atlas.width() / cols as u32;
        let h = atlas.height() / rows.len() as u32;
        if w == 0 || h == 0 {
            continue;
        }
        let draw_h = provider.height.unwrap_or(DEFAULT_HEIGHT);
        let scale = draw_h / h as f32;
        let draw_w = (w as f32 * scale).round().max(1.0) as u32;
        let draw_h_px = draw_h.round().max(1.0) as u32;
        let top = BASELINE - provider.ascent.unwrap_or(DEFAULT_HEIGHT as i32 - 1);
        let slot = atlases.len();

        for (row_idx, row) in rows.iter().enumerate() {
            let gy = row_idx as u32 * h;
            for (col_idx, &ch) in row.iter().enumerate() {
                if ch == '\0' || ch == ' ' || glyphs.contains_key(&ch) {
                    continue;
                }
                let gx = col_idx as u32 * w;
                let ink = last_ink(&atlas, gx, gy, w, h);
                let advance = (((ink + 1) as f32 * scale).floor() as i32) + 1;
                glyphs.insert(
                    ch,
                    Glyph {
                        atlas: slot,
                        x: gx,
                        y: gy,
                        width: w,
                        height: h,
                        draw_width: draw_w,
                        draw_height: draw_h_px,
                        top,
                        advance,
                    },
                );
            }
        }
        atlases.push(atlas);
    }

    (!glyphs.is_empty()).then(|| Arc::new(PixelFont { atlases, glyphs }))
}

impl PixelFont {
    pub async fn load(core: &CoreState) -> Option<Arc<Self>> {
        let layout_json = core_tex::font_layout(&core.http, &core.paths, &core.textures)
            .await
            .ok()?;
        let layout: FontLayout = serde_json::from_str(&layout_json).ok()?;
        let providers: Vec<Provider> = layout
            .providers
            .into_iter()
            .filter(|p| {
                p.kind.as_deref() == Some("bitmap")
                    && p.file.is_some()
                    && p.chars.as_ref().is_some_and(|c| !c.is_empty())
            })
            .collect();
        if providers.is_empty() {
            return None;
        }
        let names: Vec<String> = providers
            .iter()
            .filter_map(|p| p.file.as_deref().map(texture_name))
            .collect();
        let raw_map = core_tex::read_map(&core.http, &core.paths, &core.textures, names)
            .await
            .ok()?;

        tokio::task::spawn_blocking(move || build_pixel_font(providers, raw_map))
            .await
            .ok()
            .flatten()
    }

    pub fn measure(&self, text: &str) -> i32 {
        text.chars()
            .map(|ch| {
                if ch == ' ' {
                    SPACE_ADVANCE
                } else {
                    self.glyphs
                        .get(&ch)
                        .map(|g| g.advance)
                        .unwrap_or(SPACE_ADVANCE)
                }
            })
            .sum()
    }

    pub fn render_rgba(&self, text: &str, color: PixelColor) -> RgbaImage {
        let advance_of = |ch: char| -> i32 {
            if ch == ' ' {
                SPACE_ADVANCE
            } else {
                self.glyphs
                    .get(&ch)
                    .map(|g| g.advance)
                    .unwrap_or(SPACE_ADVANCE)
            }
        };
        let total_w = (SHADOW_OFFSET + text.chars().map(advance_of).sum::<i32>()).max(1) as u32;
        let mut out = RgbaImage::new(total_w, PIXEL_LINE);
        let (main, shadow) = color.palette();

        let mut passes: Vec<([u8; 3], i32)> = Vec::with_capacity(2);
        if let Some(sh) = shadow {
            passes.push((sh, SHADOW_OFFSET));
        }
        passes.push((main, 0));

        for (rgb, offset) in passes {
            let mut cursor_x = offset;
            for ch in text.chars() {
                if let Some(g) = self.glyphs.get(&ch) {
                    let atlas = &self.atlases[g.atlas];
                    for dy in 0..g.draw_height {
                        let py = g.top + offset + dy as i32;
                        if py < 0 || py >= PIXEL_LINE as i32 {
                            continue;
                        }
                        let sy = g.y + (dy * g.height / g.draw_height).min(g.height - 1);
                        for dx in 0..g.draw_width {
                            let px = cursor_x + dx as i32;
                            if px < 0 || px >= total_w as i32 {
                                continue;
                            }
                            let sx = g.x + (dx * g.width / g.draw_width).min(g.width - 1);
                            let alpha = atlas.get_pixel(sx, sy).0[3];
                            if alpha > 0 {
                                blend_pixel(
                                    &mut out,
                                    px as u32,
                                    py as u32,
                                    [rgb[0], rgb[1], rgb[2], alpha],
                                );
                            }
                        }
                    }
                }
                cursor_x += advance_of(ch);
            }
        }
        out
    }

    // Integer-scaled nearest-neighbor BGRA RenderImage for crisp ActionBar display.
    pub fn render_gpui_image(
        &self,
        text: &str,
        color: PixelColor,
        gui_scale: u32,
    ) -> (Arc<RenderImage>, u32) {
        let src = self.render_rgba(text, color);
        let scale = gui_scale.max(1);
        let logical_w = src.width() * scale;
        // 2x Retina backing pixels for crisp nearest-neighbor under GPUI linear sampler.
        let backing = scale * 2;
        let mut out = RgbaImage::new(src.width() * backing, src.height() * backing);
        for y in 0..src.height() {
            for x in 0..src.width() {
                let p = src.get_pixel(x, y).0;
                let bgra = Rgba([p[2], p[1], p[0], p[3]]);
                for dy in 0..backing {
                    for dx in 0..backing {
                        out.put_pixel(x * backing + dx, y * backing + dy, bgra);
                    }
                }
            }
        }
        (Arc::new(RenderImage::new(vec![Frame::new(out)])), logical_w)
    }
}

fn blend_pixel(dst: &mut RgbaImage, x: u32, y: u32, src: [u8; 4]) {
    let sa = f32::from(src[3]) / 255.0;
    if sa >= 0.999 {
        dst.put_pixel(x, y, Rgba(src));
        return;
    }
    let d = dst.get_pixel(x, y).0;
    let da = f32::from(d[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return;
    }
    let blend = |sc: u8, dc: u8| -> u8 {
        ((f32::from(sc) * sa + f32::from(dc) * da * (1.0 - sa)) / out_a)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    dst.put_pixel(
        x,
        y,
        Rgba([
            blend(src[0], d[0]),
            blend(src[1], d[1]),
            blend(src[2], d[2]),
            (out_a * 255.0).round() as u8,
        ]),
    );
}
