use gpui::{Bounds, Pixels, point, px, size};
use image::RgbaImage;

use super::backdrop::{Stage, luma, smoothstep};

const HALO: f32 = 14.0;
const MARGIN: f32 = 2.0;
const FROST: f32 = 0.94;

#[derive(Clone, Copy, PartialEq)]
pub struct PaneLook {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub radius: f32,
    pub shade: f32,
    pub presence: f32,
    pub spot: [f32; 3],
    pub light: [f32; 2],
    pub veil: f32,
    pub ratio: f32,
}

struct Edge {
    distance: f32,
    normal: [f32; 2],
    radius: f32,
}

fn normalize(v: [f32; 2]) -> [f32; 2] {
    let v = v.map(|c| c + 0.0001);
    let length = v[0].hypot(v[1]).max(1e-9);
    v.map(|c| c / length)
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

impl PaneLook {
    fn margin(&self) -> f32 {
        if self.spot[2] > 0.003 { HALO } else { MARGIN }
    }

    pub fn area(&self) -> Bounds<Pixels> {
        let margin = self.margin();
        let extent = self.half.map(|h| h + margin);
        Bounds::new(
            point(
                px(self.center[0] - extent[0]),
                px(self.center[1] - extent[1]),
            ),
            size(px(extent[0] * 2.0), px(extent[1] * 2.0)),
        )
    }

    fn edge(&self, p: [f32; 2]) -> Edge {
        let capped = self.radius <= 0.0;
        let limit = self.half[0].min(self.half[1]);
        let radius = if capped {
            limit
        } else {
            self.radius.min(limit)
        };
        let q = [
            p[0].abs() - self.half[0] + radius,
            p[1].abs() - self.half[1] + radius,
        ];
        let m = q.map(|v| v.max(0.0));
        let corner = if capped {
            m[0].hypot(m[1])
        } else {
            (m[0].powi(3) + m[1].powi(3)).cbrt()
        };
        let sign = p.map(|v| if v < 0.0 { -1.0 } else { 1.0 });
        let gradient = if m[0] > 0.0 || m[1] > 0.0 {
            if capped { m } else { m.map(|v| v * v) }
        } else {
            let t = smoothstep(-0.6, 0.6, q[0] - q[1]);
            [t, 1.0 - t]
        };
        Edge {
            distance: q[0].max(q[1]).min(0.0) + corner - radius,
            normal: normalize([sign[0] * gradient[0], sign[1] * gradient[1]]),
            radius,
        }
    }

    fn frosted(&self, stage: &Stage, at: [f32; 2], p: [f32; 2], edge: &Edge) -> [f32; 3] {
        let d = edge.distance;
        let toward = dot(edge.normal, self.light);
        let upper = toward.max(0.0).powi(5);
        let lower = (-toward).max(0.0).powi(5);
        let bezel = (edge.radius * 0.9).min(16.0);
        let rise = 1.0 - (-d / bezel).clamp(0.0, 1.0);
        let refracted = if rise > 0.0 {
            let quartic = rise.powi(4);
            let height = (1.0 - quartic).max(0.0).powf(0.25);
            let slope = rise.powi(3) / (1.0 - quartic).max(0.004).powf(0.75);
            let up = 1.0 / (slope * slope + 1.0).sqrt();
            let eta = 1.0 / 1.5;
            let k = 1.0 - eta * eta * (1.0 - up * up);
            let bend = eta * up - k.sqrt();
            let lateral = bend * slope * up;
            let depth = (eta - bend * up).max(0.12);
            let mut reach = lateral / depth * (bezel * height + 8.0);
            reach = reach.clamp(-bezel * 2.2, bezel * 2.2);
            let shift = edge.normal.map(|n| n * reach);
            let tap = |scale: f32| {
                stage.sample([at[0] + shift[0] * scale, at[1] + shift[1] * scale], FROST)
            };
            [tap(0.97)[0], tap(1.0)[1], tap(1.03)[2]]
        } else {
            stage.sample(at, FROST)
        };
        let tinted = refracted.map(|c| c * self.veil * 1.3 * self.shade);
        let grey = luma(tinted);
        let sheen = smoothstep(self.half[1] * 0.05, self.half[1] * 0.95, -p[1]);
        let core = smoothstep(1.2, 0.2, (d + 0.75).abs());
        let glow =
            0.018 + (0.054 + sheen * 0.05) * 0.25 + core * (0.07 + 0.3 * upper + 0.12 * lower);
        tinted.map(|c| (grey + (c - grey) * 0.3) * 0.7 + glow)
    }

    fn smoked(&self, stage: &Stage, at: [f32; 2], p: [f32; 2], edge: &Edge) -> [f32; 3] {
        let d = edge.distance;
        let toward = dot(edge.normal, self.light);
        let upper = toward.max(0.0).powi(5);
        let lower = (-toward).max(0.0).powi(5);
        let inside = (-d / self.half[0].min(self.half[1]).max(1.0)).clamp(0.0, 1.0);
        let wall = 1.0 - smoothstep(0.0, 0.5, inside);
        let gain = self.veil * 0.12 * (1.0 - wall * (0.5 + 0.45 * upper));
        let source = [at[0] - edge.normal[0] * 4.0, at[1] - edge.normal[1] * 4.0];
        let depth = stage.sample(source, FROST).map(|c| c * gain);
        let lip = smoothstep(2.2, 0.0, (d + 0.8).abs());
        let [aim_x, aim_y, power] = self.spot;
        if power <= 0.003 {
            let low = lip * (0.07 + 0.62 * lower);
            let high = lip * upper * 0.06;
            let light = [
                0.7 * low + 0.6 * high,
                0.72 * low + 0.62 * high,
                0.78 * low + 0.68 * high,
            ];
            return std::array::from_fn(|i| depth[i] + light[i]);
        }
        let aim = [aim_x / self.half[0], aim_y / self.half[1]];
        let reach = aim[0].hypot(aim[1]).clamp(0.0, 1.0);
        let facing = self.facing(p);
        let glint = facing.powf(10.0 - 7.0 * reach) * power * (0.55 + 0.45 * reach);
        let band = smoothstep(3.5, 0.0, (d + 1.4).abs());
        let away = [p[0] - aim_x, p[1] - aim_y];
        let bloom = (-dot(away, away) / (2.0 * 34.0 * 34.0)).exp() * power;
        let (rim, streak, glow) = (lip * 0.07, band * glint * 0.8, bloom * 0.07);
        [
            depth[0] + 0.7 * rim + streak + 0.88 * glow,
            depth[1] + 0.72 * rim + 0.98 * streak + 0.9 * glow,
            depth[2] + 0.78 * rim + 0.96 * streak + 0.95 * glow,
        ]
    }

    fn facing(&self, p: [f32; 2]) -> f32 {
        let from = normalize([p[0] / self.half[0], p[1] / self.half[1]]);
        let aim = normalize([self.spot[0] / self.half[0], self.spot[1] / self.half[1]]);
        dot(from, aim).max(0.0)
    }

    fn pixel(&self, stage: &Stage, p: [f32; 2]) -> [f32; 4] {
        let edge = self.edge(p);
        let d = edge.distance;
        let cover = smoothstep(0.7, -0.7, d) * self.presence;
        let mut out = [0.0; 4];
        if cover > 0.0 {
            let at = [self.center[0] + p[0], self.center[1] + p[1]];
            let glass = if self.shade < 1.0 {
                self.frosted(stage, at, p, &edge)
            } else {
                self.smoked(stage, at, p, &edge)
            };
            out = [
                glass[0].clamp(0.0, 1.0) * cover,
                glass[1].clamp(0.0, 1.0) * cover,
                glass[2].clamp(0.0, 1.0) * cover,
                cover,
            ];
        }
        if self.spot[2] > 0.003 && d > -0.7 && d <= HALO {
            let fade = (-d.max(0.0) / 2.5).exp() * smoothstep(-0.7, 0.7, d);
            let halo = fade * self.facing(p).powi(6) * self.spot[2] * self.presence * 0.22;
            out[0] += 0.85 * halo;
            out[1] += 0.88 * halo;
            out[2] += 0.95 * halo;
            out[3] += 0.95 * halo * (1.0 - out[3]);
        }
        out
    }

    pub fn render(&self, stage: &Stage) -> RgbaImage {
        let margin = self.margin();
        let extent = self.half.map(|h| h + margin);
        let width = (extent[0] * 2.0 * self.ratio).round().max(1.0) as usize;
        let height = (extent[1] * 2.0 * self.ratio).round().max(1.0) as usize;
        let mut pixels = vec![0u8; width * height * 4];
        let threads = if width * height < 40_000 {
            1
        } else {
            std::thread::available_parallelism()
                .map_or(1, usize::from)
                .min(6)
        };
        let rows = height.div_ceil(threads);
        std::thread::scope(|scope| {
            for (part, chunk) in pixels.chunks_mut(rows * width * 4).enumerate() {
                scope.spawn(move || {
                    for (index, pixel) in chunk.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let x = (index % width) as f32 + 0.5;
                        let y = (part * rows + index / width) as f32 + 0.5;
                        let p = [
                            (x / width as f32 * 2.0 - 1.0) * extent[0],
                            (y / height as f32 * 2.0 - 1.0) * extent[1],
                        ];
                        let color = self.pixel(stage, p);
                        let alpha = color[3].clamp(0.0, 1.0);
                        if alpha <= 0.0 {
                            continue;
                        }
                        for (out, value) in pixel.iter_mut().zip(&color[..3]) {
                            *out = (value / alpha * 255.0).round().clamp(0.0, 255.0) as u8;
                        }
                        pixel[3] = (alpha * 255.0).round() as u8;
                    }
                });
            }
        });
        RgbaImage::from_raw(width as u32, height as u32, pixels).expect("buffer matches dimensions")
    }
}

#[cfg(test)]
mod tests {
    use super::super::backdrop::Art;
    use super::*;
    use crate::render::art::DEFAULT_BACKGROUND;

    fn look(shade: f32, radius: f32) -> PaneLook {
        PaneLook {
            center: [600.0, 400.0],
            half: [120.0, 80.0],
            radius,
            shade,
            presence: 1.0,
            spot: [0.0, 80.0, 0.8],
            light: [0.5, -0.866],
            veil: 1.14,
            ratio: 1.0,
        }
    }

    #[test]
    fn glass_is_solid_inside_and_clear_at_the_corners() {
        let art = Art::load(DEFAULT_BACKGROUND).expect("default art is embedded");
        let stage = art.stage(1200.0, 780.0);
        for (shade, radius) in [(0.13, 26.0), (1.0, 0.0)] {
            let image = look(shade, radius).render(&stage);
            let (w, h) = image.dimensions();
            assert_eq!(image.get_pixel(w / 2, h / 2).0[3], 255);
            assert_eq!(image.get_pixel(0, 0).0[3], 0);
        }
    }

    #[test]
    fn rim_is_brighter_than_the_interior() {
        let art = Art::load(DEFAULT_BACKGROUND).expect("default art is embedded");
        let stage = art.stage(1200.0, 780.0);
        let image = look(0.13, 26.0).render(&stage);
        let (w, h) = image.dimensions();
        let rim = image.get_pixel(w / 2, HALO as u32).0[0];
        let interior = image.get_pixel(w / 2, h / 2).0[0];
        assert!(rim > interior, "{rim} <= {interior}");
    }
}
