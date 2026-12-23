use image::RgbaImage;

use crate::render::scene_model::{Mat4, SceneVertex};

#[derive(Clone, Copy)]
pub enum Shading {
    Lit { ramp: [f32; 3], bevel: f32 },
    Shadow,
    Crack,
    Ghost { strength: f32, reflection: f32 },
    Mirror { range: [f32; 2] },
}

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    color: Vec<[f32; 4]>,
    depth: Vec<f32>,
}

fn smoothstep(low: f32, high: f32, value: f32) -> f32 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn transform(matrix: &Mat4, pos: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = pos;
    [
        matrix[0] * x + matrix[4] * y + matrix[8] * z + matrix[12],
        matrix[1] * x + matrix[5] * y + matrix[9] * z + matrix[13],
        matrix[2] * x + matrix[6] * y + matrix[10] * z + matrix[14],
    ]
}

fn sample(texture: &RgbaImage, uv: [f32; 2]) -> [f32; 4] {
    let (w, h) = texture.dimensions();
    let x = ((uv[0] * w as f32).max(0.0) as u32).min(w - 1);
    let y = ((uv[1] * h as f32).max(0.0) as u32).min(h - 1);
    texture.get_pixel(x, y).0.map(|c| f32::from(c) / 255.0)
}

fn shade_pixel(
    shading: Shading,
    texture: Option<&RgbaImage>,
    uv: [f32; 2],
    shade: f32,
    height: f32,
    dim: f32,
) -> Option<[f32; 4]> {
    let rim = uv[0].min(1.0 - uv[0]).min(uv[1].min(1.0 - uv[1]));
    match shading {
        Shading::Shadow => {
            let distance = (uv[0] - 0.5).hypot(uv[1] - 0.5);
            let fade = 1.0 - smoothstep(0.12, 0.5, distance);
            Some([0.0, 0.0, 0.0, 0.13 * fade * dim])
        }
        Shading::Ghost {
            strength,
            reflection,
        } => {
            let line = 1.0 - smoothstep(0.012, 0.03, rim);
            let mx = (uv[0] - 0.5).abs();
            let my = (uv[1] - 0.5).abs();
            let bar = ((1.0 - smoothstep(0.016, 0.03, mx)) * (1.0 - smoothstep(0.16, 0.175, my)))
                .max((1.0 - smoothstep(0.016, 0.03, my)) * (1.0 - smoothstep(0.16, 0.175, mx)));
            let front = if (shade - 0.8).abs() < 0.01 { 1.0 } else { 0.0 };
            let mut alpha = (0.035 + line * 0.42 + bar * front * 0.7) * shade * strength * dim;
            if reflection > 0.0 {
                alpha *= reflection * (0.5 - height).clamp(0.0, 1.0).powf(1.5);
            }
            let alpha = alpha.min(1.0);
            Some([0.96 * alpha, 0.96 * alpha, 0.96 * alpha, alpha])
        }
        Shading::Crack => {
            let texel = sample(texture?, uv);
            (texel[3] >= 0.1).then_some([0.0, 0.0, 0.0, 0.64 * dim])
        }
        Shading::Lit { ramp, bevel } => {
            let texel = sample(texture?, uv);
            if texel[3] < 0.5 {
                return None;
            }
            let rise = smoothstep(0.0, 1.0, (height - ramp[0]) / ramp[1]);
            let lift = ramp[2] + (1.0 - ramp[2]) * rise;
            let polish = 1.0 + bevel * (1.0 - smoothstep(0.0, 0.045, rim));
            let gain = shade * lift * polish * dim;
            Some([
                (texel[0] * gain).min(1.0),
                (texel[1] * gain).min(1.0),
                (texel[2] * gain).min(1.0),
                1.0,
            ])
        }
        Shading::Mirror { range } => {
            let texel = sample(texture?, uv);
            if texel[3] < 0.5 {
                return None;
            }
            let near = (range[0] - height * range[1]).clamp(0.0, 1.0);
            let alpha = near.max(0.004).powf(1.1) * 0.27;
            let gain = shade * dim * alpha;
            Some([texel[0] * gain, texel[1] * gain, texel[2] * gain, alpha])
        }
    }
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            color: vec![[0.0; 4]; width * height],
            depth: vec![f32::NEG_INFINITY; width * height],
        }
    }

    pub fn draw(
        &mut self,
        vertices: &[SceneVertex],
        matrix: &Mat4,
        texture: Option<&RgbaImage>,
        shading: Shading,
        dim: f32,
    ) {
        let blended = matches!(
            shading,
            Shading::Shadow | Shading::Crack | Shading::Ghost { .. }
        );
        for triangle in vertices.as_chunks::<3>().0 {
            let points = triangle.map(|v| transform(matrix, v.pos));
            let [a, b, c] = points;
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area.abs() < 1e-6 {
                continue;
            }
            let min_x = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
            let max_x = (a[0].max(b[0]).max(c[0]).ceil().max(0.0) as usize).min(self.width);
            let min_y = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
            let max_y = (a[1].max(b[1]).max(c[1]).ceil().max(0.0) as usize).min(self.height);
            for y in min_y..max_y {
                let py = y as f32 + 0.5;
                for x in min_x..max_x {
                    let px = x as f32 + 0.5;
                    let wb = ((px - a[0]) * (c[1] - a[1]) - (py - a[1]) * (c[0] - a[0])) / area;
                    let wc = ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area;
                    let wa = 1.0 - wb - wc;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let index = y * self.width + x;
                    let z = wa * a[2] + wb * b[2] + wc * c[2];
                    if z + 0.01 < self.depth[index] {
                        continue;
                    }
                    let mix = |va: f32, vb: f32, vc: f32| wa * va + wb * vb + wc * vc;
                    let [ta, tb, tc] = triangle;
                    let uv = [
                        mix(ta.uv[0], tb.uv[0], tc.uv[0]),
                        mix(ta.uv[1], tb.uv[1], tc.uv[1]),
                    ];
                    let height = mix(ta.pos[1], tb.pos[1], tc.pos[1]);
                    let Some(source) = shade_pixel(shading, texture, uv, ta.shade, height, dim)
                    else {
                        continue;
                    };
                    if blended {
                        let under = self.color[index];
                        let keep = 1.0 - source[3];
                        self.color[index] = std::array::from_fn(|i| source[i] + under[i] * keep);
                    } else {
                        self.color[index] = source;
                        self.depth[index] = z;
                    }
                }
            }
        }
    }

    pub fn blur(&mut self, radius: usize) {
        if radius == 0 {
            return;
        }
        let (w, h) = (self.width, self.height);
        for _ in 0..2 {
            self.color = blur_rows(&self.color, w, h, radius);
            self.color = blur_rows(&self.color, h, w, radius);
        }
    }

    pub fn into_image(self, factor: usize) -> RgbaImage {
        let width = self.width / factor;
        let height = self.height / factor;
        let weight = 1.0 / (factor * factor) as f32;
        RgbaImage::from_fn(width as u32, height as u32, |x, y| {
            let mut sum = [0.0f32; 4];
            for dy in 0..factor {
                for dx in 0..factor {
                    let index = (y as usize * factor + dy) * self.width + x as usize * factor + dx;
                    for (total, value) in sum.iter_mut().zip(self.color[index]) {
                        *total += value * weight;
                    }
                }
            }
            let alpha = sum[3];
            if alpha <= 0.0 {
                return image::Rgba([0; 4]);
            }
            let channel = |v: f32| ((v / alpha).clamp(0.0, 1.0) * 255.0).round() as u8;
            image::Rgba([
                channel(sum[0]),
                channel(sum[1]),
                channel(sum[2]),
                (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
            ])
        })
    }
}

fn blur_rows(source: &[[f32; 4]], width: usize, height: usize, radius: usize) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0f32; 4]; width * height];
    let weight = 1.0 / (radius * 2 + 1) as f32;
    for y in 0..height {
        let row = &source[y * width..(y + 1) * width];
        let mut sum = [0.0f32; 4];
        for texel in row.iter().take(radius.min(width)) {
            for (total, value) in sum.iter_mut().zip(texel) {
                *total += value;
            }
        }
        for x in 0..width {
            if let Some(texel) = row.get(x + radius) {
                for (total, value) in sum.iter_mut().zip(texel) {
                    *total += value;
                }
            }
            if x > radius {
                for (total, value) in sum.iter_mut().zip(&row[x - radius - 1]) {
                    *total -= value;
                }
            }
            out[x * height + y] = sum.map(|v| (v * weight).max(0.0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::scene_model::{cube_geometry, mul_mat, scale_mat, translate, view_matrix};

    fn cube_matrix() -> Mat4 {
        mul_mat(
            &mul_mat(&translate(50.0, 50.0, 0.0), &scale_mat(50.0)),
            &view_matrix(),
        )
    }

    #[test]
    fn cube_covers_the_centre_and_leaves_corners_clear() {
        let mut canvas = Canvas::new(100, 100);
        let texture = RgbaImage::from_pixel(1, 1, image::Rgba([200, 100, 50, 255]));
        let shading = Shading::Lit {
            ramp: [-0.5, 1.0, 0.66],
            bevel: 0.0,
        };
        canvas.draw(
            &cube_geometry()[6..24],
            &cube_matrix(),
            Some(&texture),
            shading,
            1.0,
        );
        let image = canvas.into_image(1);
        assert_eq!(image.get_pixel(50, 50).0[3], 255);
        assert_eq!(image.get_pixel(1, 1).0[3], 0);
    }

    #[test]
    fn blur_keeps_total_energy_of_an_interior_point() {
        let mut canvas = Canvas::new(41, 31);
        canvas.color[15 * 41 + 20] = [1.0; 4];
        canvas.blur(3);
        let total: f32 = canvas.color.iter().map(|c| c[3]).sum();
        assert!((total - 1.0).abs() < 1e-3);
    }
}
