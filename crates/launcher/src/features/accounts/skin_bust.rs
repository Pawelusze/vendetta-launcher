use std::sync::Arc;
use std::time::Instant;

use cobble_core::auth::Account;
use gpui::{Context, IntoElement, Render, RenderImage, Styled, Window, div, img, px};
use image::{Rgba, RgbaImage};

use crate::anim;
use crate::render::textures::{fetch_skin_rgba, rgba_to_render_image, skin_of};
use crate::state::store::AppStore;

const DEFAULT_TINT: [f32; 3] = [60.0 / 255.0, 60.0 / 255.0, 70.0 / 255.0];

#[derive(Clone, Copy)]
struct BoxUv {
    u: f32,
    v: f32,
    w: f32,
    h: f32,
    d: f32,
}

#[derive(Clone, Copy)]
struct PartSpec {
    uv: BoxUv,
    x: f32,
    y: f32,
    z: f32,
    inflate: f32,
    is_head: bool,
}

pub fn average_skin_tint(skin: &RgbaImage) -> [f32; 3] {
    let mut r = 0.0f32;
    let mut g = 0.0f32;
    let mut b = 0.0f32;
    let mut count = 0u32;
    let sx = skin.width() as f32 / 64.0;
    let sy = if skin.height() >= 64 {
        skin.height() as f32 / 64.0
    } else {
        skin.height() as f32 / 32.0
    };
    for y in 20..32u32 {
        for x in 20..28u32 {
            let px_x = ((x as f32 * sx).floor() as u32).min(skin.width().saturating_sub(1));
            let px_y = ((y as f32 * sy).floor() as u32).min(skin.height().saturating_sub(1));
            let p = skin.get_pixel(px_x, px_y).0;
            if p[3] < 128 {
                continue;
            }
            r += f32::from(p[0]);
            g += f32::from(p[1]);
            b += f32::from(p[2]);
            count += 1;
        }
    }
    if count == 0 {
        return DEFAULT_TINT;
    }
    let red = r / count as f32 / 255.0;
    let green = g / count as f32 / 255.0;
    let blue = b / count as f32 / 255.0;
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let delta = max - min;
    let mut hue = 0.0f32;
    if delta > 0.0 {
        if (max - red).abs() < 1e-6 {
            hue = ((green - blue) / delta) % 6.0;
        } else if (max - green).abs() < 1e-6 {
            hue = (blue - red) / delta + 2.0;
        } else {
            hue = (red - green) / delta + 4.0;
        }
    }
    let h_deg = ((hue * 60.0) + 360.0) % 360.0;
    let sat = if delta < 0.04 {
        0.18
    } else {
        let denom = (1.0 - (max + min - 1.0).abs()).max(1e-5);
        (delta / denom).clamp(0.5, 0.8)
    };
    hsl_to_rgb(h_deg, sat, 0.46)
}

fn hsl_to_rgb(h_deg: f32, s: f32, l: f32) -> [f32; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h_deg / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r, g, b) = if h_deg < 60.0 {
        (c, x, 0.0)
    } else if h_deg < 120.0 {
        (x, c, 0.0)
    } else if h_deg < 180.0 {
        (0.0, c, x)
    } else if h_deg < 240.0 {
        (0.0, x, c)
    } else if h_deg < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [r + m, g + m, b + m]
}

pub fn render_hero_backdrop(tint: [f32; 3]) -> Arc<RenderImage> {
    // 304 x 200 AccountHero background matching AccountHero.svelte:39-59
    let w = 152u32;
    let h = 100u32;
    let mut img = RgbaImage::new(w, h);
    let top_base = [
        (tint[0] * 0.22 + (16.0 / 255.0) * 0.78),
        (tint[1] * 0.22 + (16.0 / 255.0) * 0.78),
        (tint[2] * 0.22 + (18.0 / 255.0) * 0.78),
    ];
    let bot_base = [14.0 / 255.0, 14.0 / 255.0, 16.0 / 255.0];

    for py in 0..h {
        let fy = (py as f32 + 0.5) / h as f32;
        let bg = [
            top_base[0] * (1.0 - fy) + bot_base[0] * fy,
            top_base[1] * (1.0 - fy) + bot_base[1] * fy,
            top_base[2] * (1.0 - fy) + bot_base[2] * fy,
        ];
        // Radial glow at (50%, 34%), radius (70% * 0.72, 70% * 0.72)
        let dy_g = (fy - 0.34) / (0.70 * 0.72);
        // Floor shadow ellipse at (50%, 79.5%), rx = 60/304, ry = 9/200
        let dy_s = (fy - 0.795) / 0.045;
        for px in 0..w {
            let fx = (px as f32 + 0.5) / w as f32;
            let dx_g = (fx - 0.50) / (0.70 * 0.72);
            let dg = dx_g.hypot(dy_g);
            let glow_a = if dg < 1.0 { (1.0 - dg) * 0.70 } else { 0.0 };
            let mut c = [
                bg[0] * (1.0 - glow_a) + tint[0] * glow_a,
                bg[1] * (1.0 - glow_a) + tint[1] * glow_a,
                bg[2] * (1.0 - glow_a) + tint[2] * glow_a,
            ];
            let dx_s = (fx - 0.50) / (60.0 / 304.0);
            let ds = dx_s.hypot(dy_s);
            if ds < 1.0 {
                let sh_a = (1.0 - ds) * 0.55;
                c[0] *= 1.0 - sh_a;
                c[1] *= 1.0 - sh_a;
                c[2] *= 1.0 - sh_a;
            }
            img.put_pixel(
                px,
                py,
                Rgba([
                    (c[0] * 255.0).round().clamp(0.0, 255.0) as u8,
                    (c[1] * 255.0).round().clamp(0.0, 255.0) as u8,
                    (c[2] * 255.0).round().clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    rgba_to_render_image(img)
}

#[derive(Clone, Copy)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    fn rot_x(self, rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self {
            x: self.x,
            y: self.y * c - self.z * s,
            z: self.y * s + self.z * c,
        }
    }
    fn rot_y(self, rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self {
            x: self.x * c + self.z * s,
            y: self.y,
            z: -self.x * s + self.z * c,
        }
    }
    fn add(self, o: Self) -> Self {
        Self {
            x: self.x + o.x,
            y: self.y + o.y,
            z: self.z + o.z,
        }
    }
}

#[cfg(test)]
pub fn render_bust_frame(skin: &RgbaImage, slim: bool, size: u32, t: f32) -> RgbaImage {
    let mut zbuf = Vec::new();
    render_bust_frame_with_buf(skin, slim, size, t, &mut zbuf)
}

fn render_bust_frame_with_buf(
    skin: &RgbaImage,
    slim: bool,
    size: u32,
    t: f32,
    zbuf: &mut Vec<f32>,
) -> RgbaImage {
    let modern = skin.height() >= 64;
    let arm = if slim { 3.0 } else { 4.0 };
    let all_parts: [PartSpec; 8] = [
        PartSpec {
            uv: BoxUv {
                u: 16.0,
                v: 16.0,
                w: 8.0,
                h: 12.0,
                d: 4.0,
            },
            x: 0.0,
            y: 4.0,
            z: 0.0,
            inflate: 0.0,
            is_head: false,
        },
        PartSpec {
            uv: BoxUv {
                u: 40.0,
                v: 16.0,
                w: arm,
                h: 12.0,
                d: 4.0,
            },
            x: -(4.0 + arm * 0.5),
            y: 4.0,
            z: 0.0,
            inflate: 0.0,
            is_head: false,
        },
        PartSpec {
            uv: BoxUv {
                u: if modern { 32.0 } else { 40.0 },
                v: if modern { 48.0 } else { 16.0 },
                w: arm,
                h: 12.0,
                d: 4.0,
            },
            x: 4.0 + arm * 0.5,
            y: 4.0,
            z: 0.0,
            inflate: 0.0,
            is_head: false,
        },
        PartSpec {
            uv: BoxUv {
                u: 0.0,
                v: 0.0,
                w: 8.0,
                h: 8.0,
                d: 8.0,
            },
            x: 0.0,
            y: -6.0,
            z: 0.0,
            inflate: 0.0,
            is_head: true,
        },
        PartSpec {
            uv: BoxUv {
                u: 32.0,
                v: 0.0,
                w: 8.0,
                h: 8.0,
                d: 8.0,
            },
            x: 0.0,
            y: -6.0,
            z: 0.0,
            inflate: 0.5,
            is_head: true,
        },
        PartSpec {
            uv: BoxUv {
                u: 16.0,
                v: 32.0,
                w: 8.0,
                h: 12.0,
                d: 4.0,
            },
            x: 0.0,
            y: 4.0,
            z: 0.0,
            inflate: 0.25,
            is_head: false,
        },
        PartSpec {
            uv: BoxUv {
                u: 40.0,
                v: 32.0,
                w: arm,
                h: 12.0,
                d: 4.0,
            },
            x: -(4.0 + arm * 0.5),
            y: 4.0,
            z: 0.0,
            inflate: 0.25,
            is_head: false,
        },
        PartSpec {
            uv: BoxUv {
                u: 48.0,
                v: 48.0,
                w: arm,
                h: 12.0,
                d: 4.0,
            },
            x: 4.0 + arm * 0.5,
            y: 4.0,
            z: 0.0,
            inflate: 0.25,
            is_head: false,
        },
    ];
    let parts = if modern {
        &all_parts[..]
    } else {
        &all_parts[..5]
    };

    // Exact CSS animations from SkinBust.svelte:191-208
    let breathe_p = (t / 4.2).fract();
    let breathe_t = if breathe_p < 0.5 {
        anim::EASE_IN_OUT.eval(breathe_p * 2.0)
    } else {
        anim::EASE_IN_OUT.eval((1.0 - breathe_p) * 2.0)
    };
    let breathe_y = -1.5 * breathe_t;

    let look_p = (t / 7.0).fract();
    let head_yaw_deg = if look_p < 0.35 {
        14.0 * anim::EASE_IN_OUT.eval(look_p / 0.35)
    } else if look_p < 0.70 {
        14.0 + (-24.0) * anim::EASE_IN_OUT.eval((look_p - 0.35) / 0.35)
    } else {
        -10.0 + 10.0 * anim::EASE_IN_OUT.eval((look_p - 0.70) / 0.30)
    };

    let dpr = 2.0f32;
    let pw = (size as f32 * dpr).round() as u32;
    let ph = pw;
    let unit = size as f32 / 20.0;
    let perspective = 900.0f32;
    let origin_x = size as f32 * 0.5;
    let origin_y = size as f32 * 0.57 + breathe_y;
    let model_rx = (-12.0f32).to_radians();
    let model_ry = (-34.0f32).to_radians();
    let head_ry = head_yaw_deg.to_radians();

    let mut out = RgbaImage::new(pw, ph);
    let total_px = (pw * ph) as usize;
    if zbuf.len() != total_px {
        zbuf.resize(total_px, f32::NEG_INFINITY);
    } else {
        zbuf.fill(f32::NEG_INFINITY);
    }

    let tex_sx = skin.width() as f32 / 64.0;
    let tex_sy = if modern {
        skin.height() as f32 / 64.0
    } else {
        skin.height() as f32 / 32.0
    };

    for part in parts {
        let BoxUv { u, v, w, h, d } = part.uv;
        let hw = (w + part.inflate * 2.0) * unit * 0.5;
        let hh = (h + part.inflate * 2.0) * unit * 0.5;
        let hd = (d + part.inflate * 2.0) * unit * 0.5;
        let part_pos = Vec3 {
            x: part.x * unit,
            y: part.y * unit,
            z: part.z * unit,
        };

        // 6 faces matching SkinBust.svelte:14-19 (TL, TR, BR, BL in local face space)
        let face_defs: [([Vec3; 4], f32, f32, f32, f32, f32); 6] = [
            // front (+Z)
            (
                [
                    Vec3 {
                        x: -hw,
                        y: -hh,
                        z: hd,
                    },
                    Vec3 {
                        x: hw,
                        y: -hh,
                        z: hd,
                    },
                    Vec3 {
                        x: hw,
                        y: hh,
                        z: hd,
                    },
                    Vec3 {
                        x: -hw,
                        y: hh,
                        z: hd,
                    },
                ],
                u + d,
                v + d,
                w,
                h,
                1.0,
            ),
            // back (-Z)
            (
                [
                    Vec3 {
                        x: hw,
                        y: -hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: -hw,
                        y: -hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: -hw,
                        y: hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: hw,
                        y: hh,
                        z: -hd,
                    },
                ],
                u + d * 2.0 + w,
                v + d,
                w,
                h,
                0.62,
            ),
            // right (-X)
            (
                [
                    Vec3 {
                        x: -hw,
                        y: -hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: -hw,
                        y: -hh,
                        z: hd,
                    },
                    Vec3 {
                        x: -hw,
                        y: hh,
                        z: hd,
                    },
                    Vec3 {
                        x: -hw,
                        y: hh,
                        z: -hd,
                    },
                ],
                u,
                v + d,
                d,
                h,
                0.74,
            ),
            // left (+X)
            (
                [
                    Vec3 {
                        x: hw,
                        y: -hh,
                        z: hd,
                    },
                    Vec3 {
                        x: hw,
                        y: -hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: hw,
                        y: hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: hw,
                        y: hh,
                        z: hd,
                    },
                ],
                u + d + w,
                v + d,
                d,
                h,
                0.82,
            ),
            // top (-Y)
            (
                [
                    Vec3 {
                        x: -hw,
                        y: -hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: hw,
                        y: -hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: hw,
                        y: -hh,
                        z: hd,
                    },
                    Vec3 {
                        x: -hw,
                        y: -hh,
                        z: hd,
                    },
                ],
                u + d,
                v,
                w,
                d,
                1.12,
            ),
            // bottom (+Y)
            (
                [
                    Vec3 {
                        x: -hw,
                        y: hh,
                        z: hd,
                    },
                    Vec3 {
                        x: hw,
                        y: hh,
                        z: hd,
                    },
                    Vec3 {
                        x: hw,
                        y: hh,
                        z: -hd,
                    },
                    Vec3 {
                        x: -hw,
                        y: hh,
                        z: -hd,
                    },
                ],
                u + d + w,
                v,
                w,
                d,
                0.55,
            ),
        ];

        for (corners, su, sv, sw, sh, shade) in face_defs {
            let mut proj = [[0.0f32; 3]; 4];
            for (i, c) in corners.iter().enumerate() {
                let p = if part.is_head { c.rot_y(head_ry) } else { *c };
                // CSS transform chain: rotateX(-12deg) rotateY(-34deg) translate3d(part_pos)
                let wp = p.add(part_pos).rot_y(model_ry).rot_x(model_rx);
                let persp = perspective / (perspective - wp.z).max(1.0);
                proj[i] = [
                    (origin_x + wp.x * persp) * dpr,
                    (origin_y + wp.y * persp) * dpr,
                    wp.z,
                ];
            }
            // Backface culling in screen space (clockwise winding in Y-down screen coords is front-facing)
            let cross = (proj[1][0] - proj[0][0]) * (proj[2][1] - proj[0][1])
                - (proj[1][1] - proj[0][1]) * (proj[2][0] - proj[0][0]);
            if cross <= 0.0 {
                continue;
            }
            let uvs = [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            raster_tri(
                &mut out,
                zbuf,
                skin,
                [proj[0], proj[1], proj[2]],
                [uvs[0], uvs[1], uvs[2]],
                (su, sv, sw, sh, tex_sx, tex_sy, shade),
            );
            raster_tri(
                &mut out,
                zbuf,
                skin,
                [proj[0], proj[2], proj[3]],
                [uvs[0], uvs[2], uvs[3]],
                (su, sv, sw, sh, tex_sx, tex_sy, shade),
            );
        }
    }

    // Bottom alpha fade mask: linear-gradient(to bottom, black 62%, transparent 96%)
    let start_y = ((ph as f32 * 0.62).floor() as u32).min(ph);
    let out_raw: &mut [u8] = out.as_mut();
    let row_bytes = (pw as usize) * 4;
    for py in start_y..ph {
        let fy = (py as f32 + 0.5) / ph as f32;
        if fy <= 0.62 {
            continue;
        }
        let mask_q = (((0.96 - fy) / (0.96 - 0.62)).clamp(0.0, 1.0) * 256.0).round() as u32;
        let row = &mut out_raw[(py as usize) * row_bytes..(py as usize + 1) * row_bytes];
        for px in row.as_chunks_mut::<4>().0 {
            if px[3] > 0 {
                px[3] = ((u32::from(px[3]) * mask_q + 128) >> 8).min(255) as u8;
            }
        }
    }
    out
}

fn build_shade_lut(shade: f32) -> [u8; 256] {
    let mut lut = [0u8; 256];
    if shade <= 1.0 {
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = (i as f32 * shade).round().clamp(0.0, 255.0) as u8;
        }
    } else {
        let lift = shade - 1.0;
        let keep = 1.0 - lift;
        let add = 255.0 * lift;
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = (i as f32 * keep + add).round().clamp(0.0, 255.0) as u8;
        }
    }
    lut
}

fn raster_tri(
    out: &mut RgbaImage,
    zbuf: &mut [f32],
    skin: &RgbaImage,
    v: [[f32; 3]; 3],
    uv: [[f32; 2]; 3],
    tex: (f32, f32, f32, f32, f32, f32, f32),
) {
    let (su, sv, sw, sh, tex_sx, tex_sy, shade) = tex;
    let w = out.width();
    let h = out.height();
    let min_x = v[0][0].min(v[1][0]).min(v[2][0]).floor().max(0.0) as u32;
    let max_x = v[0][0].max(v[1][0]).max(v[2][0]).ceil().min(w as f32) as u32;
    let min_y = v[0][1].min(v[1][1]).min(v[2][1]).floor().max(0.0) as u32;
    let max_y = v[0][1].max(v[1][1]).max(v[2][1]).ceil().min(h as f32) as u32;
    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let area =
        (v[1][0] - v[0][0]) * (v[2][1] - v[0][1]) - (v[1][1] - v[0][1]) * (v[2][0] - v[0][0]);
    if area.abs() < 1e-4 {
        return;
    }
    let inv = 1.0 / area;

    // Incremental barycentric deltas (2 adds per pixel instead of 8 multiplies/subs)
    let dw0_dx = (v[1][1] - v[2][1]) * inv;
    let dw0_dy = (v[2][0] - v[1][0]) * inv;
    let dw1_dx = (v[2][1] - v[0][1]) * inv;
    let dw1_dy = (v[0][0] - v[2][0]) * inv;

    let start_fx = min_x as f32 + 0.5;
    let start_fy = min_y as f32 + 0.5;
    let mut row_w0 = ((v[1][0] - start_fx) * (v[2][1] - start_fy)
        - (v[1][1] - start_fy) * (v[2][0] - start_fx))
        * inv;
    let mut row_w1 = ((v[2][0] - start_fx) * (v[0][1] - start_fy)
        - (v[2][1] - start_fy) * (v[0][0] - start_fx))
        * inv;

    let lut = build_shade_lut(shade);
    let skin_w = skin.width();
    let skin_h = skin.height();
    let max_sx = skin_w.saturating_sub(1);
    let max_sy = skin_h.saturating_sub(1);
    let skin_raw = skin.as_raw();
    let out_raw: &mut [u8] = out.as_mut();
    let stride = w as usize;

    let u_base = su * tex_sx;
    let u_scale = sw * tex_sx;
    let v_base = sv * tex_sy;
    let v_scale = sh * tex_sy;

    for py in min_y..max_y {
        let mut w0 = row_w0;
        let mut w1 = row_w1;
        let row_idx = (py as usize) * stride;
        for px in min_x..max_x {
            let w2 = 1.0 - w0 - w1;
            if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                let z = v[0][2] * w0 + v[1][2] * w1 + v[2][2] * w2;
                let idx = row_idx + px as usize;
                if z > zbuf[idx] {
                    let tu = (uv[0][0] * w0 + uv[1][0] * w1 + uv[2][0] * w2).clamp(0.0, 0.9999);
                    let tv = (uv[0][1] * w0 + uv[1][1] * w1 + uv[2][1] * w2).clamp(0.0, 0.9999);
                    let sx = ((u_base + tu * u_scale) as u32).min(max_sx);
                    let sy = ((v_base + tv * v_scale) as u32).min(max_sy);
                    let s_off = ((sy * skin_w + sx) as usize) * 4;
                    if skin_raw[s_off + 3] >= 128 {
                        zbuf[idx] = z;
                        let o_off = idx * 4;
                        out_raw[o_off] = lut[skin_raw[s_off] as usize];
                        out_raw[o_off + 1] = lut[skin_raw[s_off + 1] as usize];
                        out_raw[o_off + 2] = lut[skin_raw[s_off + 2] as usize];
                        out_raw[o_off + 3] = 255;
                    }
                }
            }
            w0 += dw0_dx;
            w1 += dw1_dx;
        }
        row_w0 += dw0_dy;
        row_w1 += dw1_dy;
    }
}

pub struct SkinBustView {
    size: u32,
    with_backdrop: bool,
    skin_key: String,
    slim: bool,
    skin_rgba: Option<Arc<RgbaImage>>,
    pub tint: [f32; 3],
    pub backdrop: Option<Arc<RenderImage>>,
    origin: Instant,
    last_frame: Option<(Instant, Arc<RenderImage>)>,
    zbuf: Vec<f32>,
    retired: Vec<Arc<RenderImage>>,
    tick_scheduled: bool,
}

impl SkinBustView {
    pub fn new(
        account: Option<&Account>,
        size: u32,
        with_backdrop: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            size,
            with_backdrop,
            skin_key: String::new(),
            slim: false,
            skin_rgba: None,
            tint: DEFAULT_TINT,
            backdrop: with_backdrop.then(|| render_hero_backdrop(DEFAULT_TINT)),
            origin: Instant::now(),
            last_frame: None,
            zbuf: Vec::new(),
            retired: Vec::new(),
            tick_scheduled: false,
        };
        view.set_account(account, cx);
        view
    }

    pub fn set_account(&mut self, account: Option<&Account>, cx: &mut Context<Self>) {
        let spec = skin_of(account);
        if self.skin_key == spec.key {
            return;
        }
        self.skin_key = spec.key.clone();
        self.slim = spec.slim;
        if let Some((_, old)) = self.last_frame.take() {
            self.retired.push(old);
        }
        let bridge = AppStore::of(cx).bridge;
        let with_backdrop = self.with_backdrop;
        let req_key = spec.key.clone();
        cx.spawn(async move |this, cx| {
            let core = bridge.core.clone();
            let loaded = bridge
                .runtime
                .spawn(async move { fetch_skin_rgba(&core, &spec).await })
                .await
                .ok()
                .flatten();
            if let Some(rgba) = loaded {
                let tint = average_skin_tint(&rgba);
                let backdrop = with_backdrop.then(|| render_hero_backdrop(tint));
                let arc = Arc::new(rgba);
                let _ = this.update(cx, |v, cx| {
                    if v.skin_key == req_key {
                        v.skin_rgba = Some(arc);
                        v.tint = tint;
                        if let Some(prev_bg) = std::mem::replace(&mut v.backdrop, backdrop) {
                            v.retired.push(prev_bg);
                        }
                        if let Some((_, old)) = v.last_frame.take() {
                            v.retired.push(old);
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
}

impl Render for SkinBustView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for old in self.retired.drain(..) {
            cx.drop_image(old, Some(window));
        }
        let s = self.size as f32;
        let Some(ref skin) = self.skin_rgba else {
            return div().size(px(s)).flex_none().into_any_element();
        };
        let animate = !anim::reduced_motion() && window.is_window_active();
        let now = Instant::now();
        let needs_new = match self.last_frame {
            None => true,
            Some((prev, _)) => animate && now.duration_since(prev).as_millis() >= 33,
        };
        let image = if needs_new {
            let t = if animate {
                now.duration_since(self.origin).as_secs_f32()
            } else {
                0.0
            };
            let built = rgba_to_render_image(render_bust_frame_with_buf(
                skin,
                self.slim,
                self.size,
                t,
                &mut self.zbuf,
            ));
            if let Some((_, old)) = self.last_frame.replace((now, built.clone())) {
                cx.drop_image(old, Some(window));
            }
            built
        } else {
            self.last_frame.as_ref().unwrap().1.clone()
        };
        if animate && !self.tick_scheduled {
            self.tick_scheduled = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(33))
                    .await;
                let _ = this.update(cx, |v, cx| {
                    v.tick_scheduled = false;
                    cx.notify();
                });
            })
            .detach();
        }
        img(image).size(px(s)).flex_none().into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bust_rasterizer_and_skin_tint_match_spec() {
        let mut skin = RgbaImage::from_pixel(64, 64, Rgba([40, 120, 220, 255]));
        // Set transparent top-right corner outside torso
        skin.put_pixel(0, 0, Rgba([0, 0, 0, 0]));
        let tint = average_skin_tint(&skin);
        assert!(tint[2] > tint[0]);

        let frame0 = render_bust_frame(&skin, false, 176, 0.0);
        let frame1 = render_bust_frame(&skin, false, 176, 2.0);
        assert_eq!(frame0.dimensions(), (352, 352));
        // Head center opaque, bottom row faded out by 62%..96% mask
        assert!(frame0.pixels().any(|p| p.0[3] == 255));
        assert_eq!(frame0.get_pixel(176, 350).0[3], 0);
        assert_ne!(frame0.as_raw(), frame1.as_raw());
    }
}
