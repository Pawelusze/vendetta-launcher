use image::RgbaImage;
use image::imageops::FilterType;

use crate::assets::Assets;
use crate::render::art::background_asset;

const HORIZON: f32 = 0.64;
const FOCUS_Y: f32 = 0.42;
const TARGET_LUMA: f32 = 0.2;
const TINY_WIDTH: u32 = 96;
const MAX_WIDTH: f32 = 1600.0;

pub struct Art {
    sharp: RgbaImage,
    soft: RgbaImage,
    exposure: f32,
}

pub fn smoothstep(low: f32, high: f32, value: f32) -> f32 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn luma(c: [f32; 3]) -> f32 {
    c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11
}

fn bilinear(image: &RgbaImage, u: f32, v: f32) -> [f32; 3] {
    let (w, h) = image.dimensions();
    let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as u32, y as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let texels = [
        image.get_pixel(x0, y0).0,
        image.get_pixel(x1, y0).0,
        image.get_pixel(x0, y1).0,
        image.get_pixel(x1, y1).0,
    ];
    std::array::from_fn(|i| {
        let [a, b, c, d] = texels.map(|t| f32::from(t[i]));
        let top = a + (b - a) * fx;
        let bottom = c + (d - c) * fx;
        (top + (bottom - top) * fy) / 255.0
    })
}

impl Art {
    pub fn load(key: &str) -> Option<Self> {
        let file = Assets::get(background_asset(key))?;
        let sharp = image::load_from_memory(&file.data).ok()?.to_rgba8();
        let (w, h) = sharp.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        let tiny_h = (TINY_WIDTH as f32 * h as f32 / w as f32).round().max(1.0) as u32;
        let soft = image::imageops::resize(&sharp, TINY_WIDTH, tiny_h, FilterType::Triangle);
        let total: f32 = soft
            .pixels()
            .map(|p| luma([p.0[0], p.0[1], p.0[2]].map(|c| f32::from(c) / 255.0)))
            .sum();
        let mean = (total / (TINY_WIDTH * tiny_h) as f32).max(0.01);
        Some(Self {
            sharp,
            soft,
            exposure: (TARGET_LUMA / mean).min(1.0),
        })
    }

    pub fn stage(&self, width: f32, height: f32) -> Stage<'_> {
        let aspect = self.sharp.width() as f32 / self.sharp.height() as f32;
        let view = width / height;
        let fit = [(view / aspect).min(1.0), (aspect / view).min(1.0)];
        Stage {
            art: self,
            res: [width, height],
            fit: [fit[0], fit[1], (0.5 - FOCUS_Y) * (1.0 - fit[1])],
        }
    }

    pub fn compose(&self, width: f32, height: f32, veil: f32) -> RgbaImage {
        let scale = (MAX_WIDTH / width).min(1.0);
        let out_w = (width * scale).round().max(1.0) as u32;
        let out_h = (height * scale).round().max(1.0) as u32;
        let stage = self.stage(width, height);
        let mut pixels = vec![0u8; out_w as usize * out_h as usize * 4];
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(6);
        let rows = (out_h as usize).div_ceil(threads);
        std::thread::scope(|scope| {
            for (chunk_index, chunk) in pixels.chunks_mut(rows * out_w as usize * 4).enumerate() {
                let stage = &stage;
                scope.spawn(move || {
                    for (index, pixel) in chunk.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let x = index as u32 % out_w;
                        let y = (chunk_index * rows) as u32 + index as u32 / out_w;
                        let at = [(x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale];
                        let color = stage.sample(at, 0.4);
                        let grain = (52.982_918
                            * (x as f32 * 0.067_110_56 + y as f32 * 0.005_837_15).fract())
                        .fract()
                            - 0.5;
                        for (out, value) in pixel.iter_mut().zip(color) {
                            *out = (value * veil * 255.0 + grain).round().clamp(0.0, 255.0) as u8;
                        }
                        pixel[3] = 255;
                    }
                });
            }
        });
        RgbaImage::from_raw(out_w, out_h, pixels).expect("buffer matches dimensions")
    }
}

pub struct Stage<'a> {
    art: &'a Art,
    res: [f32; 2],
    fit: [f32; 3],
}

impl Stage<'_> {
    fn backdrop(&self, at: [f32; 2], frost: f32) -> [f32; 3] {
        let u = (at[0] / self.res[0] - 0.5) * self.fit[0] + 0.5;
        let v = (at[1] / self.res[1] - 0.5) * self.fit[1] + 0.5 - self.fit[2];
        let sharp = if frost < 1.0 {
            bilinear(&self.art.sharp, u, v)
        } else {
            [0.0; 3]
        };
        let soft = bilinear(&self.art.soft, u, v);
        std::array::from_fn(|i| (sharp[i] + (soft[i] - sharp[i]) * frost) * self.art.exposure)
    }

    fn sky(&self, at: [f32; 2], frost: f32, y: f32) -> [f32; 3] {
        let qx = (at[0] - self.res[0] * 0.5) / self.res[1] * 0.68;
        let qy = (at[1] - self.res[1] * 0.36) / self.res[1];
        let falloff = smoothstep(0.76, 0.1, qx.hypot(qy));
        let gain = falloff * falloff * 0.7 * smoothstep(0.02, 0.16, y);
        if gain <= 0.0 {
            return [0.0; 3];
        }
        let color = self.backdrop(at, frost);
        let grey = luma(color);
        color.map(|c| (grey + (c - grey) * 1.12) * gain)
    }

    pub fn sample(&self, at: [f32; 2], frost: f32) -> [f32; 3] {
        let y = at[1] / self.res[1];
        if y < HORIZON - 0.015 {
            return self.sky(at, frost, y);
        }
        let below = (y - HORIZON).max(0.0);
        let reach = 1.0 - smoothstep(0.0, 0.3, below);
        let span = smoothstep(0.7, 0.05, (at[0] / self.res[0] - 0.5).abs());
        let gain = span * reach * 0.36;
        let wet = if gain > 0.0 {
            let mirrored = [
                at[0] + (at[1] * 0.42).sin() * below * 12.0,
                (HORIZON - below * 1.5) * self.res[1],
            ];
            let blur = 0.25 + 0.75 * smoothstep(0.0, 0.15, below);
            self.backdrop(mirrored, blur).map(|c| c * gain)
        } else {
            [0.0; 3]
        };
        if y > HORIZON + 0.05 {
            return wet;
        }
        let sky = self.sky(at, frost, y);
        let mix = smoothstep(HORIZON - 0.015, HORIZON + 0.05, y);
        std::array::from_fn(|i| sky[i] + (wet[i] - sky[i]) * mix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::art::DEFAULT_BACKGROUND;

    #[test]
    fn composes_a_visible_sky_over_a_dark_floor() {
        let art = Art::load(DEFAULT_BACKGROUND).expect("default art is embedded");
        let image = art.compose(600.0, 390.0, 1.14);
        assert_eq!(image.dimensions(), (600, 390));
        let brightness = |y| -> u32 {
            (0..600)
                .map(|x| {
                    image.get_pixel(x, y).0[..3]
                        .iter()
                        .map(|c| u32::from(*c))
                        .sum::<u32>()
                })
                .sum()
        };
        assert!(brightness(140) > 4 * brightness(388).max(1));
    }
}
