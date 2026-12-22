use crate::assets::Assets;
use crate::ui::blocks::BlockDef;
use gpui::RenderImage;
use image::{Frame, Rgba, RgbaImage, imageops::FilterType};
use std::collections::HashMap;
use std::sync::Arc;

const TILT: f32 = 27.0 * std::f32::consts::PI / 180.0;
const SPIN: f32 = -42.0 * std::f32::consts::PI / 180.0;
const BODY_YAW: f32 = 24.0 * std::f32::consts::PI / 180.0;
const HEAD_YAW: f32 = 8.0 * std::f32::consts::PI / 180.0;

pub fn rgba_to_render_image(mut img: RgbaImage) -> Arc<RenderImage> {
    for pixel in img.pixels_mut() {
        let r = pixel[0];
        pixel[0] = pixel[2];
        pixel[2] = r;
    }
    Arc::new(RenderImage::new(vec![Frame::new(img)]))
}

pub fn unpack_texture_bundle(bytes: &[u8]) -> HashMap<String, RgbaImage> {
    let mut out = HashMap::new();
    let mut offset = 0usize;
    while offset + 8 <= bytes.len() {
        let name_len = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        offset += 4;
        if offset + name_len + 4 > bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[offset..offset + name_len]).into_owned();
        offset += name_len;
        let data_len = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        offset += 4;
        if offset + data_len > bytes.len() {
            break;
        }
        if let Ok(decoded) = image::load_from_memory(&bytes[offset..offset + data_len]) {
            out.insert(name, decoded.to_rgba8());
        }
        offset += data_len;
    }
    out
}

pub fn render_backdrop_image(asset_path: &str, veil: f32) -> Option<Arc<RenderImage>> {
    let file = Assets::get(asset_path)?;
    let decoded = image::load_from_memory(&file.data).ok()?.to_rgba8();
    let w = 960u32;
    let h = 540u32;
    let src_w = decoded.width() as f32;
    let src_h = decoded.height() as f32;
    let target_aspect = w as f32 / h as f32;
    let src_aspect = src_w / src_h.max(1.0);
    let (crop_x, crop_y, crop_w, crop_h) = if src_aspect > target_aspect {
        let cw = (src_h * target_aspect).round().min(src_w) as u32;
        let cx = ((src_w - cw as f32) * 0.5).round().max(0.0) as u32;
        (cx, 0u32, cw.max(1), decoded.height())
    } else {
        let ch = (src_w / target_aspect).round().min(src_h) as u32;
        let cy = ((src_h - ch as f32) * 0.42).round().max(0.0) as u32;
        (0u32, cy, decoded.width(), ch.max(1))
    };
    let cropped = image::imageops::crop_imm(&decoded, crop_x, crop_y, crop_w, crop_h).to_image();
    let sharp = image::imageops::resize(&cropped, w, h, FilterType::Triangle);
    let soft = image::imageops::blur(&sharp, 10.0);

    let mut luma_sum = 0.0f64;
    let mut samples = 0u64;
    for y in (0..h).step_by(8) {
        for x in (0..w).step_by(8) {
            let p = sharp.get_pixel(x, y);
            let l = (0.3 * p[0] as f64 + 0.59 * p[1] as f64 + 0.11 * p[2] as f64) / 255.0;
            luma_sum += l;
            samples += 1;
        }
    }
    let avg_luma = (luma_sum / samples.max(1) as f64) as f32;
    let exposure = (0.2 / avg_luma.max(0.06)).clamp(0.55, 1.85);

    let mut out = RgbaImage::new(w, h);
    let wf = w as f32;
    let hf = h as f32;
    let horizon = 0.64f32;

    for y in 0..h {
        let yf = y as f32 / hf;
        let below = (yf - horizon).max(0.0);
        let horizon_blend = smoothstep(horizon - 0.015, horizon + 0.05, yf);
        let top_fade = smoothstep(0.02, 0.16, yf);
        let reach = 1.0 - smoothstep(0.0, 0.30, below);
        let wet_frost = mix(0.25, 1.0, smoothstep(0.0, 0.15, below));

        for x in 0..w {
            let xf = x as f32;
            let qx = (xf - wf * 0.5) / hf * 0.68;
            let qy = (y as f32 - hf * 0.36) / hf;
            let falloff = smoothstep(0.76, 0.10, (qx * qx + qy * qy).sqrt());

            let base = sample_mix(&sharp, &soft, x, y, 0.4, exposure);
            let l = 0.3 * base[0] + 0.59 * base[1] + 0.11 * base[2];
            let sky = [
                mix(l, base[0], 1.12) * falloff * falloff * 0.7 * top_fade,
                mix(l, base[1], 1.12) * falloff * falloff * 0.7 * top_fade,
                mix(l, base[2], 1.12) * falloff * falloff * 0.7 * top_fade,
            ];

            let color = if horizon_blend > 0.001 {
                let mx = (xf + (y as f32 * 0.42).sin() * below * 12.0).clamp(0.0, wf - 1.0) as u32;
                let my = ((horizon - below * 1.5) * hf).clamp(0.0, hf - 1.0) as u32;
                let span = smoothstep(0.7, 0.05, (xf / wf - 0.5).abs());
                let wet_src = sample_mix(&sharp, &soft, mx, my, wet_frost, exposure);
                let wet = [
                    wet_src[0] * span * reach * 0.36,
                    wet_src[1] * span * reach * 0.36,
                    wet_src[2] * span * reach * 0.36,
                ];
                [
                    mix(sky[0], wet[0], horizon_blend),
                    mix(sky[1], wet[1], horizon_blend),
                    mix(sky[2], wet[2], horizon_blend),
                ]
            } else {
                sky
            };

            let r = ((color[0] * veil * 255.0) + 3.0).clamp(0.0, 255.0) as u8;
            let g = (color[1] * veil * 255.0).clamp(0.0, 255.0) as u8;
            let b = (color[2] * veil * 255.0).clamp(0.0, 255.0) as u8;
            out.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }

    Some(rgba_to_render_image(out))
}

fn sample_mix(sharp: &RgbaImage, soft: &RgbaImage, x: u32, y: u32, frost: f32, exposure: f32) -> [f32; 3] {
    let a = sharp.get_pixel(x, y);
    let b = soft.get_pixel(x, y);
    [
        mix(a[0] as f32, b[0] as f32, frost) / 255.0 * exposure,
        mix(a[1] as f32, b[1] as f32, frost) / 255.0 * exposure,
        mix(a[2] as f32, b[2] as f32, frost) / 255.0 * exposure,
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Copy)]
struct Vec2 {
    x: f32,
    y: f32,
}

#[derive(Clone, Copy)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    fn rotate_y(self, angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self {
            x: self.x * c + self.z * s,
            y: self.y,
            z: -self.x * s + self.z * c,
        }
    }

    fn rotate_x(self, angle: f32) -> Self {
        let (s, c) = angle.sin_cos();
        Self {
            x: self.x,
            y: self.y * c - self.z * s,
            z: self.y * s + self.z * c,
        }
    }
}

#[derive(Clone, Copy)]
struct Camera {
    cx: f32,
    cy: f32,
    scale: f32,
}

impl Camera {
    fn project(self, p: Vec3) -> (Vec2, f32) {
        let view = p.rotate_y(SPIN).rotate_x(TILT);
        (
            Vec2 {
                x: self.cx + view.x * self.scale,
                y: self.cy - view.y * self.scale,
            },
            view.z,
        )
    }
}

#[derive(Clone, Copy)]
struct QuadStyle {
    shade: f32,
    bevel: f32,
    alpha: f32,
}

struct PendingQuad<'a> {
    corners: [Vec2; 4],
    depth: f32,
    tex: &'a RgbaImage,
    style: QuadStyle,
}

fn draw_quad(canvas: &mut RgbaImage, corners: [Vec2; 4], tex: &RgbaImage, style: QuadStyle) {
    let [p00, p10, p11, p01] = corners;
    let min_x = p00.x.min(p10.x).min(p11.x).min(p01.x).floor().max(0.0) as u32;
    let max_x = p00.x.max(p10.x).max(p11.x).max(p01.x).ceil().min((canvas.width() - 1) as f32) as u32;
    let min_y = p00.y.min(p10.y).min(p11.y).min(p01.y).floor().max(0.0) as u32;
    let max_y = p00.y.max(p10.y).max(p11.y).max(p01.y).ceil().min((canvas.height() - 1) as f32) as u32;

    let ux = p10.x - p00.x;
    let uy = p10.y - p00.y;
    let vx = p01.x - p00.x;
    let vy = p01.y - p00.y;
    let det = ux * vy - uy * vx;
    if det.abs() < 1e-4 {
        return;
    }
    let inv_det = 1.0 / det;
    let tw = tex.width() as f32;
    let th = tex.height() as f32;

    for y in min_y..=max_y {
        let py = y as f32 + 0.5 - p00.y;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5 - p00.x;
            let u = (px * vy - py * vx) * inv_det;
            let v = (ux * py - uy * px) * inv_det;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let tx = ((u * tw).floor() as u32).min(tex.width() - 1);
            let ty = ((v * th).floor() as u32).min(tex.height() - 1);
            let src = tex.get_pixel(tx, ty);
            if src[3] < 128 {
                continue;
            }
            let rim = u.min(1.0 - u).min(v).min(1.0 - v);
            let polish = 1.0 + style.bevel * (1.0 - smoothstep(0.0, 0.045, rim));
            let s = style.shade * polish;
            let a = (src[3] as f32 / 255.0) * style.alpha;
            let sr = (src[0] as f32 * s).clamp(0.0, 255.0);
            let sg = (src[1] as f32 * s).clamp(0.0, 255.0);
            let sb = (src[2] as f32 * s).clamp(0.0, 255.0);
            blend_pixel(canvas, x, y, sr, sg, sb, a);
        }
    }
}

fn blend_pixel(canvas: &mut RgbaImage, x: u32, y: u32, r: f32, g: f32, b: f32, a: f32) {
    if a <= 0.001 {
        return;
    }
    let dst = canvas.get_pixel_mut(x, y);
    let da = dst[3] as f32 / 255.0;
    let out_a = a + da * (1.0 - a);
    if out_a <= 0.001 {
        return;
    }
    dst[0] = ((r * a + dst[0] as f32 * da * (1.0 - a)) / out_a).clamp(0.0, 255.0) as u8;
    dst[1] = ((g * a + dst[1] as f32 * da * (1.0 - a)) / out_a).clamp(0.0, 255.0) as u8;
    dst[2] = ((b * a + dst[2] as f32 * da * (1.0 - a)) / out_a).clamp(0.0, 255.0) as u8;
    dst[3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
}

fn push_world_quad<'a>(
    list: &mut Vec<PendingQuad<'a>>,
    cam: Camera,
    pts: [Vec3; 4],
    tex: &'a RgbaImage,
    style: QuadStyle,
) {
    let mut corners = [Vec2 { x: 0.0, y: 0.0 }; 4];
    let mut depth = 0.0f32;
    for i in 0..4 {
        let (p2, z) = cam.project(pts[i]);
        corners[i] = p2;
        depth += z;
    }
    let e1x = corners[1].x - corners[0].x;
    let e1y = corners[1].y - corners[0].y;
    let e2x = corners[3].x - corners[0].x;
    let e2y = corners[3].y - corners[0].y;
    if e1x * e2y - e1y * e2x <= 0.0 {
        return;
    }
    list.push(PendingQuad {
        corners,
        depth: depth * 0.25,
        tex,
        style,
    });
}

fn push_box<'a>(
    list: &mut Vec<PendingQuad<'a>>,
    cam: Camera,
    center: Vec3,
    half: Vec3,
    yaw: f32,
    faces: [&'a RgbaImage; 3],
    bevel: f32,
) {
    let xform = |lx: f32, ly: f32, lz: f32| -> Vec3 {
        let r = Vec3::new(lx * half.x, ly * half.y, lz * half.z).rotate_y(yaw);
        Vec3::new(center.x + r.x, center.y + r.y, center.z + r.z)
    };

    push_world_quad(
        list,
        cam,
        [
            xform(-1.0, 1.0, -1.0),
            xform(1.0, 1.0, -1.0),
            xform(1.0, 1.0, 1.0),
            xform(-1.0, 1.0, 1.0),
        ],
        faces[0],
        QuadStyle { shade: 1.0, bevel, alpha: 1.0 },
    );
    push_world_quad(
        list,
        cam,
        [
            xform(-1.0, 1.0, 1.0),
            xform(1.0, 1.0, 1.0),
            xform(1.0, -1.0, 1.0),
            xform(-1.0, -1.0, 1.0),
        ],
        faces[1],
        QuadStyle { shade: 0.80, bevel, alpha: 1.0 },
    );
    push_world_quad(
        list,
        cam,
        [
            xform(1.0, 1.0, 1.0),
            xform(1.0, 1.0, -1.0),
            xform(1.0, -1.0, -1.0),
            xform(1.0, -1.0, 1.0),
        ],
        faces[2],
        QuadStyle { shade: 0.62, bevel, alpha: 1.0 },
    );
    push_world_quad(
        list,
        cam,
        [
            xform(-1.0, 1.0, -1.0),
            xform(-1.0, 1.0, 1.0),
            xform(-1.0, -1.0, 1.0),
            xform(-1.0, -1.0, -1.0),
        ],
        faces[2],
        QuadStyle { shade: 0.66, bevel, alpha: 1.0 },
    );
}

fn flush_quads(canvas: &mut RgbaImage, mut quads: Vec<PendingQuad<'_>>) {
    quads.sort_by(|a, b| a.depth.partial_cmp(&b.depth).unwrap_or(std::cmp::Ordering::Equal));
    for q in quads {
        draw_quad(canvas, q.corners, q.tex, q.style);
    }
}

fn square_face(img: &RgbaImage) -> RgbaImage {
    let size = img.width().min(img.height()).max(1);
    let mut out = RgbaImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            out.put_pixel(x, y, *img.get_pixel(x, y));
        }
    }
    out
}

fn tint_face(face: &RgbaImage, tint: [u8; 3]) -> RgbaImage {
    let mut out = face.clone();
    for p in out.pixels_mut() {
        p[0] = ((p[0] as u16 * tint[0] as u16) / 255) as u8;
        p[1] = ((p[1] as u16 * tint[1] as u16) / 255) as u8;
        p[2] = ((p[2] as u16 * tint[2] as u16) / 255) as u8;
    }
    out
}

fn composite_overlay(base: &RgbaImage, overlay: &RgbaImage, tint: [u8; 3]) -> RgbaImage {
    let mut out = base.clone();
    let w = out.width().min(overlay.width());
    let h = out.height().min(overlay.height());
    for y in 0..h {
        for x in 0..w {
            let ov = overlay.get_pixel(x, y);
            if ov[3] > 16 {
                let a = ov[3] as f32 / 255.0;
                let dst = out.get_pixel_mut(x, y);
                let tr = (ov[0] as f32 * tint[0] as f32) / 255.0;
                let tg = (ov[1] as f32 * tint[1] as f32) / 255.0;
                let tb = (ov[2] as f32 * tint[2] as f32) / 255.0;
                dst[0] = (dst[0] as f32 * (1.0 - a) + tr * a).clamp(0.0, 255.0) as u8;
                dst[1] = (dst[1] as f32 * (1.0 - a) + tg * a).clamp(0.0, 255.0) as u8;
                dst[2] = (dst[2] as f32 * (1.0 - a) + tb * a).clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn fallback_face(color: [u8; 3]) -> RgbaImage {
    let mut img = RgbaImage::new(16, 16);
    for y in 0..16 {
        for x in 0..16 {
            let noise = (((x * 37 + y * 17) % 11) as i16 - 5) * 3;
            let r = (color[0] as i16 + noise).clamp(0, 255) as u8;
            let g = (color[1] as i16 + noise).clamp(0, 255) as u8;
            let b = (color[2] as i16 + noise).clamp(0, 255) as u8;
            img.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    img
}

fn block_faces(
    block: BlockDef,
    textures: &HashMap<String, RgbaImage>,
) -> (RgbaImage, RgbaImage, RgbaImage) {
    let top_key = format!("block/{}", block.top_tex);
    let side_key = format!("block/{}", block.side_tex);
    let front_key = block.front_tex.map(|f| format!("block/{f}"));

    let mut top = textures
        .get(&top_key)
        .map(square_face)
        .unwrap_or_else(|| fallback_face(block.fallback_top));
    if let Some(tint) = block.tint
        && textures.contains_key(&top_key)
    {
        top = tint_face(&top, tint);
    }

    let mut side = textures
        .get(&side_key)
        .map(square_face)
        .unwrap_or_else(|| fallback_face(block.fallback_side));
    if let (Some(overlay_name), Some(tint)) = (block.overlay_tex, block.tint) {
        let ov_key = format!("block/{overlay_name}");
        if let Some(ov) = textures.get(&ov_key) {
            side = composite_overlay(&side, &square_face(ov), tint);
        }
    }

    let front = front_key
        .as_deref()
        .and_then(|k| textures.get(k))
        .map(square_face)
        .unwrap_or_else(|| side.clone());

    (top, front, side)
}

fn build_oak_sign(
    textures: &HashMap<String, RgbaImage>,
    title: &str,
    caption: &str,
) -> (RgbaImage, RgbaImage) {
    let base_oak = textures
        .get("block/oak_planks")
        .map(square_face)
        .unwrap_or_else(|| fallback_face([184, 148, 95]));
    let sw = 128u32;
    let sh = 64u32;
    let mut face = RgbaImage::new(sw, sh);
    for y in 0..sh {
        for x in 0..sw {
            let p = base_oak.get_pixel((x / 2) % base_oak.width(), (y / 2) % base_oak.height());
            let border = x < 3 || x >= sw - 3 || y < 3 || y >= sh - 3;
            let k = if border { 0.72 } else { 0.96 };
            face.put_pixel(
                x,
                y,
                Rgba([
                    (p[0] as f32 * k) as u8,
                    (p[1] as f32 * k) as u8,
                    (p[2] as f32 * k) as u8,
                    255,
                ]),
            );
        }
    }
    draw_pixel_line(&mut face, title, 16, 2, [28, 18, 10]);
    draw_pixel_line(&mut face, caption, 40, 1, [62, 42, 24]);

    let mut edge = RgbaImage::new(8, 8);
    for p in edge.pixels_mut() {
        *p = Rgba([120, 92, 56, 255]);
    }
    (face, edge)
}

fn draw_pixel_line(img: &mut RgbaImage, text: &str, y0: u32, scale: u32, color: [u8; 3]) {
    let chars: Vec<char> = text.chars().take(16).collect();
    let char_w = 6 * scale;
    let total_w = chars.len() as u32 * char_w;
    let start_x = img.width().saturating_sub(total_w) / 2;
    for (idx, ch) in chars.into_iter().enumerate() {
        let glyph = glyph_5x7(ch);
        let gx = start_x + idx as u32 * char_w;
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5u32 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = gx + col * scale + sx;
                            let py = y0 + row as u32 * scale + sy;
                            if px < img.width() && py < img.height() {
                                img.put_pixel(px, py, Rgba([color[0], color[1], color[2], 255]));
                            }
                        }
                    }
                }
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        _ => [0x00; 7],
    }
}

pub fn render_block_tile(
    block: BlockDef,
    textures: &HashMap<String, RgbaImage>,
    size: u32,
) -> Arc<RenderImage> {
    let mut canvas = RgbaImage::new(size, size);
    let (top, front, right) = block_faces(block, textures);
    let cam = Camera {
        cx: size as f32 * 0.5,
        cy: size as f32 * 0.5,
        scale: size as f32 * 0.58,
    };
    let mut quads = Vec::new();
    push_box(
        &mut quads,
        cam,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.5, 0.5, 0.5),
        0.0,
        [&top, &front, &right],
        0.08,
    );
    flush_quads(&mut canvas, quads);
    rgba_to_render_image(canvas)
}

pub const SPRITE_UNITS_W: f32 = 2.0;
pub const SPRITE_UNITS_H: f32 = 3.4;
pub const SPRITE_FLOOR_BELOW: f32 = 0.884;
const SPRITE_PPU: f32 = 192.0;
const SPRITE_CENTER_UNITS: f32 = 1.75;
const MIRROR_SCALE: f32 = 0.55;

fn sprite_canvas() -> (RgbaImage, Camera) {
    let w = (SPRITE_UNITS_W * SPRITE_PPU) as u32;
    let h = (SPRITE_UNITS_H * SPRITE_PPU) as u32;
    let cam = Camera {
        cx: w as f32 * 0.5,
        cy: SPRITE_CENTER_UNITS * SPRITE_PPU,
        scale: SPRITE_PPU,
    };
    (RgbaImage::new(w, h), cam)
}

fn compose_sprite(body: &RgbaImage, mirror_strength: f32, shadow_strength: f32) -> Arc<RenderImage> {
    let w = body.width();
    let h = body.height();
    let mut canvas = RgbaImage::new(w, h);
    let floor_y = h as f32 - SPRITE_FLOOR_BELOW * SPRITE_PPU;
    let floor_center_y = SPRITE_CENTER_UNITS * SPRITE_PPU + 0.445 * SPRITE_PPU;

    let mut mirrored = RgbaImage::new(w, h);
    let start = floor_y as u32;
    for y in start..h {
        let src_y = floor_y - (y as f32 - floor_y) / MIRROR_SCALE;
        if src_y < 0.0 {
            continue;
        }
        for x in 0..w {
            mirrored.put_pixel(x, y, *body.get_pixel(x, src_y as u32));
        }
    }
    let blurred = image::imageops::blur(&mirrored, 5.0);
    let span = h as f32 - floor_y;
    for y in start..h {
        let fade = (1.0 - (y as f32 - floor_y) / span).clamp(0.0, 1.0).powf(1.9);
        for x in 0..w {
            let p = blurred.get_pixel(x, y);
            if p[3] > 2 {
                blend_pixel(
                    &mut canvas,
                    x,
                    y,
                    p[0] as f32,
                    p[1] as f32,
                    p[2] as f32,
                    (p[3] as f32 / 255.0) * fade * mirror_strength,
                );
            }
        }
    }

    let rx = 0.82 * SPRITE_PPU;
    let ry = 0.22 * SPRITE_PPU;
    let min_y = (floor_center_y - ry).max(0.0) as u32;
    let max_y = ((floor_center_y + ry) as u32).min(h - 1);
    let min_x = (w as f32 * 0.5 - rx).max(0.0) as u32;
    let max_x = ((w as f32 * 0.5 + rx) as u32).min(w - 1);
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = (x as f32 - w as f32 * 0.5) / rx;
            let dy = (y as f32 - floor_center_y) / ry;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 1.0 {
                let a = (1.0 - smoothstep(0.15, 1.0, dist)) * shadow_strength;
                blend_pixel(&mut canvas, x, y, 0.0, 0.0, 0.0, a);
            }
        }
    }

    for y in 0..h {
        for x in 0..w {
            let p = body.get_pixel(x, y);
            if p[3] > 0 {
                blend_pixel(
                    &mut canvas,
                    x,
                    y,
                    p[0] as f32,
                    p[1] as f32,
                    p[2] as f32,
                    p[3] as f32 / 255.0,
                );
            }
        }
    }

    rgba_to_render_image(canvas)
}

pub fn render_stage_slot(
    block: BlockDef,
    textures: &HashMap<String, RgbaImage>,
    sign: Option<(&str, &str)>,
    skin: Option<&RgbaImage>,
    slim: bool,
    with_player: bool,
) -> Arc<RenderImage> {
    let (mut body, cam) = sprite_canvas();
    let (top, front, right) = block_faces(block, textures);
    let oak_sign = sign.map(|(t, c)| build_oak_sign(textures, t, c));
    let mut quads = Vec::new();
    push_box(
        &mut quads,
        cam,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.5, 0.5, 0.5),
        0.0,
        [&top, &front, &right],
        0.08,
    );
    if let Some((ref sign_face, ref sign_edge)) = oak_sign {
        push_box(
            &mut quads,
            cam,
            Vec3::new(0.0, 0.04, 0.545),
            Vec3::new(0.45, 0.225, 0.045),
            0.0,
            [sign_edge, sign_face, sign_edge],
            0.04,
        );
    }
    flush_quads(&mut body, quads);

    if with_player
        && let Some(skin_img) = skin
    {
        draw_player_3d(&mut body, cam, skin_img, slim, 0.5);
    }

    compose_sprite(&body, 0.36, 0.2)
}

fn crop_skin(skin: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> RgbaImage {
    let mut out = RgbaImage::new(w, h);
    let sw = skin.width();
    let sh = skin.height();
    for dy in 0..h {
        for dx in 0..w {
            let sx = (x + dx).min(sw.saturating_sub(1));
            let sy = (y + dy).min(sh.saturating_sub(1));
            out.put_pixel(dx, dy, *skin.get_pixel(sx, sy));
        }
    }
    out
}

fn overlay_layer(dst: &mut RgbaImage, src: &RgbaImage) {
    for y in 0..dst.height().min(src.height()) {
        for x in 0..dst.width().min(src.width()) {
            let p = src.get_pixel(x, y);
            if p[3] > 16 {
                let a = p[3] as f32 / 255.0;
                let d = dst.get_pixel_mut(x, y);
                d[0] = (d[0] as f32 * (1.0 - a) + p[0] as f32 * a).clamp(0.0, 255.0) as u8;
                d[1] = (d[1] as f32 * (1.0 - a) + p[1] as f32 * a).clamp(0.0, 255.0) as u8;
                d[2] = (d[2] as f32 * (1.0 - a) + p[2] as f32 * a).clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn draw_player_3d(
    canvas: &mut RgbaImage,
    cam: Camera,
    skin: &RgbaImage,
    slim: bool,
    base_y: f32,
) {
    let u = 0.033f32;
    let modern = skin.height() >= 64;
    let arm_w = if slim { 3u32 } else { 4u32 };

    let r_leg_f = crop_skin(skin, 4, 20, 4, 12);
    let r_leg_s = crop_skin(skin, 0, 20, 4, 12);
    let r_leg_t = crop_skin(skin, 4, 16, 4, 4);
    let (l_leg_f, l_leg_s, l_leg_t) = if modern {
        (
            crop_skin(skin, 20, 52, 4, 12),
            crop_skin(skin, 16, 52, 4, 12),
            crop_skin(skin, 20, 48, 4, 4),
        )
    } else {
        (r_leg_f.clone(), r_leg_s.clone(), r_leg_t.clone())
    };

    let body_f = crop_skin(skin, 20, 20, 8, 12);
    let body_s = crop_skin(skin, 16, 20, 4, 12);
    let body_t = crop_skin(skin, 20, 16, 8, 4);

    let r_arm_f = crop_skin(skin, 44, 20, arm_w, 12);
    let r_arm_s = crop_skin(skin, 40, 20, 4, 12);
    let r_arm_t = crop_skin(skin, 44, 16, arm_w, 4);
    let (l_arm_f, l_arm_s, l_arm_t) = if modern {
        (
            crop_skin(skin, 36, 52, arm_w, 12),
            crop_skin(skin, 32, 52, 4, 12),
            crop_skin(skin, 36, 48, arm_w, 4),
        )
    } else {
        (r_arm_f.clone(), r_arm_s.clone(), r_arm_t.clone())
    };

    let mut head_f = crop_skin(skin, 8, 8, 8, 8);
    let mut head_s = crop_skin(skin, 0, 8, 8, 8);
    let mut head_t = crop_skin(skin, 8, 0, 8, 8);
    overlay_layer(&mut head_f, &crop_skin(skin, 40, 8, 8, 8));
    overlay_layer(&mut head_s, &crop_skin(skin, 32, 8, 8, 8));
    overlay_layer(&mut head_t, &crop_skin(skin, 40, 0, 8, 8));

    let body_pos = |lx: f32, ly: f32, lz: f32| -> Vec3 {
        let r = Vec3::new(lx * u, ly * u, lz * u).rotate_y(BODY_YAW);
        Vec3::new(r.x, base_y + r.y, r.z)
    };

    let mut quads = Vec::new();
    push_box(
        &mut quads,
        cam,
        body_pos(-2.0, 6.0, 0.0),
        Vec3::new(2.0 * u, 6.0 * u, 2.0 * u),
        BODY_YAW,
        [&r_leg_t, &r_leg_f, &r_leg_s],
        0.02,
    );
    push_box(
        &mut quads,
        cam,
        body_pos(2.0, 6.0, 0.0),
        Vec3::new(2.0 * u, 6.0 * u, 2.0 * u),
        BODY_YAW,
        [&l_leg_t, &l_leg_f, &l_leg_s],
        0.02,
    );
    push_box(
        &mut quads,
        cam,
        body_pos(0.0, 18.0, 0.0),
        Vec3::new(4.0 * u, 6.0 * u, 2.0 * u),
        BODY_YAW,
        [&body_t, &body_f, &body_s],
        0.02,
    );
    let arm_offset = 4.0 + arm_w as f32 * 0.5;
    push_box(
        &mut quads,
        cam,
        body_pos(-arm_offset, 18.0, 0.0),
        Vec3::new(arm_w as f32 * 0.5 * u, 6.0 * u, 2.0 * u),
        BODY_YAW,
        [&r_arm_t, &r_arm_f, &r_arm_s],
        0.02,
    );
    push_box(
        &mut quads,
        cam,
        body_pos(arm_offset, 18.0, 0.0),
        Vec3::new(arm_w as f32 * 0.5 * u, 6.0 * u, 2.0 * u),
        BODY_YAW,
        [&l_arm_t, &l_arm_f, &l_arm_s],
        0.02,
    );
    push_box(
        &mut quads,
        cam,
        body_pos(0.0, 28.0, 0.0),
        Vec3::new(4.0 * u, 4.0 * u, 4.0 * u),
        BODY_YAW + HEAD_YAW,
        [&head_t, &head_f, &head_s],
        0.03,
    );
    flush_quads(canvas, quads);
}

pub fn render_skin_head(skin: &RgbaImage, size: u32) -> Arc<RenderImage> {
    let mut face = crop_skin(skin, 8, 8, 8, 8);
    let hat = crop_skin(skin, 40, 8, 8, 8);
    overlay_layer(&mut face, &hat);
    let scaled = image::imageops::resize(&face, size, size, FilterType::Nearest);
    rgba_to_render_image(scaled)
}

pub fn render_skin_bust(skin: &RgbaImage, slim: bool) -> Arc<RenderImage> {
    let mut canvas = RgbaImage::new(160, 160);
    let cam = Camera {
        cx: 80.0,
        cy: 162.0,
        scale: 158.0,
    };
    draw_player_3d(&mut canvas, cam, skin, slim, -0.30);
    rgba_to_render_image(canvas)
}

pub fn render_ghost_cube() -> Arc<RenderImage> {
    let (mut body, cam) = sprite_canvas();
    let mut face_tex = RgbaImage::new(64, 64);
    let mut front_tex = RgbaImage::new(64, 64);
    for y in 0..64 {
        for x in 0..64 {
            let edge = x <= 1 || x >= 62 || y <= 1 || y >= 62;
            let base_a = if edge { 115 } else { 12 };
            face_tex.put_pixel(x, y, Rgba([245, 245, 248, base_a]));

            let plus = ((29..=34).contains(&x) && (20..=43).contains(&y))
                || ((29..=34).contains(&y) && (20..=43).contains(&x));
            let fa = if plus { 195 } else { base_a };
            front_tex.put_pixel(x, y, Rgba([245, 245, 248, fa]));
        }
    }

    let mut quads = Vec::new();
    push_box(
        &mut quads,
        cam,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.5, 0.5, 0.5),
        0.0,
        [&face_tex, &front_tex, &face_tex],
        0.0,
    );
    flush_quads(&mut body, quads);
    compose_sprite(&body, 0.22, 0.0)
}
