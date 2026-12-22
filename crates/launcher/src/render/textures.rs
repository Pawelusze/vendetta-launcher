use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use cobble_core::CoreState;
use cobble_core::auth::Account;
use cobble_core::game::textures as core_tex;
use gpui::RenderImage;
use image::imageops::FilterType;
use image::{Frame, Rgba, RgbaImage};

use crate::assets::Assets;
use crate::render::art::BACKGROUNDS;
use crate::render::blocks::{BLOCK_CATALOG, BlockDef, BlockSign, BlockStatus};
use crate::render::pixelfont::{PIXEL_LINE, PixelColor, PixelFont};

const DEFAULT_SKINS: &[&str] = &[
    "steve", "alex", "ari", "efe", "kai", "makena", "noor", "sunny", "zuri",
];
const FRAMED_SIZE: u32 = 256;
const FRAME_SHARE: f32 = 0.6;
const TITLE_SCALE: u32 = 4;
const CAPTION_SCALE: u32 = 2;
const ROOMY_CAPTION_SCALE: u32 = 3;
const SIGN_LINE_WIDTH: i32 = 58;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkinSpec {
    pub key: String,
    pub url: Option<String>,
    pub path: Option<String>,
    pub slim: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignSide {
    Front,
    Right,
}

pub struct BlockFacesRgba {
    pub top: RgbaImage,
    pub front: RgbaImage,
    pub right: RgbaImage,
    pub status: Option<RgbaImage>,
    pub sign: Option<RgbaImage>,
    pub sign_edge: Option<RgbaImage>,
    pub sign_side: Option<SignSide>,
}

pub fn hash_str(text: &str) -> u32 {
    let mut value: u32 = 2166136261;
    for unit in text.encode_utf16() {
        value = (value ^ u32::from(unit)).wrapping_mul(16777619);
    }
    value = (value ^ (value >> 15)).wrapping_mul(2246822519);
    value ^ (value >> 13)
}

pub fn skin_of(account: Option<&Account>) -> SkinSpec {
    if let Some(acc) = account
        && let Some(url) = &acc.skin
    {
        return SkinSpec {
            key: url.clone(),
            url: Some(url.clone()),
            path: None,
            slim: acc.slim,
        };
    }
    let seed = account.map(|acc| hash_str(&acc.id)).unwrap_or(0);
    let slim = account.is_some() && seed % 2 == 1;
    let name = if account.is_some() {
        DEFAULT_SKINS[(seed as usize) % DEFAULT_SKINS.len()]
    } else {
        "steve"
    };
    let path = format!(
        "entity/player/{}/{name}",
        if slim { "slim" } else { "wide" }
    );
    SkinSpec {
        key: path.clone(),
        url: None,
        path: Some(path),
        slim,
    }
}

pub async fn fetch_skin_rgba(core: &CoreState, spec: &SkinSpec) -> Option<RgbaImage> {
    let bytes = if let Some(path) = &spec.path {
        let mut found =
            core_tex::read_map(&core.http, &core.paths, &core.textures, vec![path.clone()])
                .await
                .ok()?;
        found.remove(path)?
    } else if let Some(url) = &spec.url {
        core_tex::skin(&core.http, &core.paths, &core.textures, url)
            .await
            .ok()?
    } else {
        return None;
    };
    image::load_from_memory(&bytes)
        .ok()
        .map(|img| img.to_rgba8())
}

// Upscale 8x8 Minecraft face+hat via integer nearest-neighbor so GPUI linear filtering stays crisp.
pub fn build_avatar_image(skin: &RgbaImage) -> Option<Arc<RenderImage>> {
    if skin.width() < 64 || skin.height() < 32 {
        return None;
    }
    const SCALE: u32 = 8;
    let mut out = RgbaImage::new(8 * SCALE, 8 * SCALE);
    let has_hat = skin.height() >= 64;

    for sy in 0..8u32 {
        for sx in 0..8u32 {
            let base = *skin.get_pixel(8 + sx, 8 + sy);
            let mut pixel = base.0;
            if has_hat {
                let hat = skin.get_pixel(40 + sx, 8 + sy).0;
                let a = f32::from(hat[3]) / 255.0;
                if a > 0.0 {
                    let inv = 1.0 - a;
                    pixel = [
                        (f32::from(hat[0]) * a + f32::from(pixel[0]) * inv).round() as u8,
                        (f32::from(hat[1]) * a + f32::from(pixel[1]) * inv).round() as u8,
                        (f32::from(hat[2]) * a + f32::from(pixel[2]) * inv).round() as u8,
                        255,
                    ];
                }
            }
            let bgra = [pixel[2], pixel[1], pixel[0], pixel[3]];
            for dy in 0..SCALE {
                for dx in 0..SCALE {
                    out.put_pixel(sx * SCALE + dx, sy * SCALE + dy, Rgba(bgra));
                }
            }
        }
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(out)])))
}

pub async fn load_cracks(core: &CoreState) -> Vec<RgbaImage> {
    let names: Vec<String> = (0..10)
        .map(|i| format!("block/destroy_stage_{i}"))
        .collect();
    let Ok(map) = core_tex::read_map(&core.http, &core.paths, &core.textures, names.clone()).await
    else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(10);
    for name in &names {
        let Some(bytes) = map.get(name) else {
            return Vec::new();
        };
        let Ok(img) = image::load_from_memory(bytes) else {
            return Vec::new();
        };
        out.push(img.to_rgba8());
    }
    out
}

pub async fn compose_block(
    core: &CoreState,
    font: Option<&PixelFont>,
    block: &BlockDef,
) -> Option<BlockFacesRgba> {
    let front_name = block.front.as_deref().unwrap_or(&block.side);
    let mut names = vec![
        format!("block/{}", block.top),
        format!("block/{}", block.side),
        format!("block/{front_name}"),
    ];
    if let Some(ref ov) = block.overlay {
        names.push(format!("block/{ov}"));
    }
    if let Some(status) = block.status {
        names.push(status_wool_name(status).to_owned());
        names.push("block/birch_planks".to_owned());
        names.push("block/item_frame".to_owned());
    }
    if block.icon.is_some() {
        names.push("block/birch_planks".to_owned());
        names.push("block/item_frame".to_owned());
    }
    let sign_side = block.sign.as_ref().and_then(|_| {
        if block.icon.is_none() {
            Some(SignSide::Front)
        } else if block.status.is_none() {
            Some(SignSide::Right)
        } else {
            None
        }
    });
    if sign_side.is_some() {
        names.push("gui/signs/oak".to_owned());
        names.push("block/oak_planks".to_owned());
    }
    names.sort();
    names.dedup();

    let map = core_tex::read_map(&core.http, &core.paths, &core.textures, names)
        .await
        .ok()?;
    let decoded: HashMap<String, RgbaImage> = map
        .into_iter()
        .filter_map(|(k, v)| Some((k, image::load_from_memory(&v).ok()?.to_rgba8())))
        .collect();

    let top_src = decoded.get(&format!("block/{}", block.top))?;
    let side_src = decoded.get(&format!("block/{}", block.side))?;
    let front_src = decoded.get(&format!("block/{front_name}"))?;

    let top = match block.tint.as_deref() {
        Some(hex) => tint_rgba(crop_square(top_src), hex),
        None => crop_square(top_src),
    };
    let tinted_overlay = block.overlay.as_deref().and_then(|ov| {
        let ov_img = decoded.get(&format!("block/{ov}"))?;
        let hex = block.tint.as_deref()?;
        Some(tint_rgba(crop_square(ov_img), hex))
    });

    let paint_side = |src: &RgbaImage| -> RgbaImage {
        let mut base = crop_square(src);
        if let Some(ref ov) = tinted_overlay {
            blit_over(&mut base, ov, 0, 0, 1.0);
        }
        base
    };

    let wood = decoded.get("block/birch_planks");
    let leather = decoded.get("block/item_frame");

    let mut front = paint_side(front_src);
    if let Some(ref icon_url) = block.icon
        && let (Some(wood), Some(leather)) = (wood, leather)
        && let Some(icon_img) = fetch_remote_icon(core, icon_url).await
    {
        front = framed_face(&front, wood, leather, |canvas, x, size, pad| {
            let inner = size.saturating_sub(pad * 2).max(1);
            let resized = image::imageops::resize(&icon_img, inner, inner, FilterType::Lanczos3);
            blit_over(canvas, &resized, (x + pad) as i32, (x + pad) as i32, 1.0);
        });
    }

    let wool = block
        .status
        .and_then(|st| decoded.get(status_wool_name(st)).map(crop_square));
    let mut right = paint_side(side_src);
    if wool.is_some()
        && let (Some(wood), Some(leather)) = (wood, leather)
    {
        right = framed_face(&right, wood, leather, |canvas, x, size, _| {
            let rx = x + (size as f32 * 0.22).round() as u32;
            let ry = x + (size as f32 * 0.28).round() as u32;
            let rw = (size as f32 * 0.56).round() as u32;
            fill_rect_alpha(canvas, rx, ry, rw, rw, [0, 0, 0, (255.0 * 0.42) as u8]);
        });
    }

    let built_sign = if let (Some(sign), Some(_)) = (block.sign.as_ref(), sign_side) {
        build_sign_board(
            sign,
            font,
            decoded.get("gui/signs/oak"),
            decoded.get("block/oak_planks"),
        )
    } else {
        None
    };

    if built_sign.is_some() {
        match sign_side {
            Some(SignSide::Front) => front = sign_shadow_face(&front),
            Some(SignSide::Right) => right = sign_shadow_face(&right),
            None => {}
        }
    }

    Some(BlockFacesRgba {
        top,
        front,
        right,
        status: wool,
        sign: built_sign.as_ref().map(|(f, _)| f.clone()),
        sign_edge: built_sign.map(|(_, e)| e),
        sign_side: sign_side.filter(|_| block.sign.is_some()),
    })
}

fn status_wool_name(status: BlockStatus) -> &'static str {
    match status {
        BlockStatus::Running => "block/lime_wool",
        BlockStatus::Crashed => "block/red_wool",
    }
}

async fn fetch_remote_icon(core: &CoreState, url: &str) -> Option<RgbaImage> {
    if !url.starts_with("https://") {
        return None;
    }
    let mut response = core
        .http
        .get(url)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let limit = 4 * MIB;
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > limit {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    image::load_from_memory(&bytes)
        .ok()
        .map(|img| img.to_rgba8())
}

fn crop_square(src: &RgbaImage) -> RgbaImage {
    let size = src.width().min(src.height()).max(1);
    if src.width() == size && src.height() == size {
        return src.clone();
    }
    image::imageops::crop_imm(src, 0, 0, size, size).to_image()
}

fn tint_rgba(mut img: RgbaImage, hex: &str) -> RgbaImage {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return img;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(255) as f32 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(255) as f32 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(255) as f32 / 255.0;
    for px in img.pixels_mut() {
        px.0[0] = (f32::from(px.0[0]) * r).round() as u8;
        px.0[1] = (f32::from(px.0[1]) * g).round() as u8;
        px.0[2] = (f32::from(px.0[2]) * b).round() as u8;
    }
    img
}

fn framed_face(
    face: &RgbaImage,
    wood: &RgbaImage,
    leather: &RgbaImage,
    draw: impl FnOnce(&mut RgbaImage, u32, u32, u32),
) -> RgbaImage {
    let mut canvas = image::imageops::resize(face, FRAMED_SIZE, FRAMED_SIZE, FilterType::Nearest);
    let outer = (FRAMED_SIZE as f32 * FRAME_SHARE).round() as u32;
    let start = (FRAMED_SIZE - outer) / 2;
    let border = (outer as f32 * 0.09).round() as u32;
    let inner = outer - border * 2;

    fill_rect_alpha(
        &mut canvas,
        start + 5,
        start + 7,
        outer,
        outer,
        [0, 0, 0, (255.0 * 0.38) as u8],
    );
    let wood_scaled = image::imageops::resize(wood, outer, outer, FilterType::Nearest);
    blit_over(&mut canvas, &wood_scaled, start as i32, start as i32, 1.0);
    fill_rect_alpha(&mut canvas, start, start, outer, 4, [255, 255, 255, 51]);
    fill_rect_alpha(&mut canvas, start, start, 4, outer, [255, 255, 255, 51]);
    fill_rect_alpha(
        &mut canvas,
        start,
        start + outer - 4,
        outer,
        4,
        [0, 0, 0, 82],
    );
    fill_rect_alpha(
        &mut canvas,
        start + outer - 4,
        start,
        4,
        outer,
        [0, 0, 0, 82],
    );

    let leather_scaled = image::imageops::resize(leather, inner, inner, FilterType::Nearest);
    blit_over(
        &mut canvas,
        &leather_scaled,
        (start + border) as i32,
        (start + border) as i32,
        1.0,
    );
    fill_rect_alpha(
        &mut canvas,
        start + border,
        start + border,
        inner,
        4,
        [0, 0, 0, 87],
    );
    fill_rect_alpha(
        &mut canvas,
        start + border,
        start + border,
        4,
        inner,
        [0, 0, 0, 87],
    );

    draw(
        &mut canvas,
        start + border,
        inner,
        (border as f32 * 0.8).round() as u32,
    );
    canvas
}

fn sign_shadow_face(face: &RgbaImage) -> RgbaImage {
    let mut canvas = image::imageops::resize(face, FRAMED_SIZE, FRAMED_SIZE, FilterType::Nearest);
    let w = (FRAMED_SIZE as f32 * 0.9).round() as u32;
    let h = (FRAMED_SIZE as f32 * 0.45).round() as u32;
    let x = (FRAMED_SIZE - w) / 2;
    let y = (FRAMED_SIZE as f32 * 0.235).round() as u32;
    fill_rect_alpha(&mut canvas, x + 4, y + 6, w, h, [0, 0, 0, 87]);
    canvas
}

fn wrap_title(font: Option<&PixelFont>, title: &str) -> Vec<String> {
    let measure = |s: &str| -> i32 {
        font.map(|f| f.measure(s))
            .unwrap_or_else(|| s.chars().count() as i32 * 6)
    };
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();

    for word in title.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_owned()
        } else {
            format!("{current} {word}")
        };
        if measure(&candidate) <= SIGN_LINE_WIDTH {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            lines.push(current);
        }
        current = word.to_owned();
        while measure(&current) > SIGN_LINE_WIDTH {
            let chars: Vec<char> = current.chars().collect();
            let mut cut = chars.len().saturating_sub(1).max(1);
            while cut > 1 {
                let prefix: String = chars[..cut].iter().collect();
                if measure(&prefix) <= SIGN_LINE_WIDTH {
                    break;
                }
                cut -= 1;
            }
            lines.push(chars[..cut].iter().collect());
            current = chars[cut..].iter().collect();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.len() <= 2 {
        return lines;
    }
    let mut last_chars: Vec<char> = lines[1].chars().collect();
    while last_chars.len() > 1 {
        let mut probe: String = last_chars.iter().collect();
        probe.push('…');
        if measure(&probe) <= SIGN_LINE_WIDTH {
            break;
        }
        last_chars.pop();
    }
    let trimmed: String = last_chars.into_iter().collect();
    vec![lines[0].clone(), format!("{}…", trimmed.trim_end())]
}

fn build_sign_board(
    sign: &BlockSign,
    font: Option<&PixelFont>,
    board: Option<&RgbaImage>,
    planks: Option<&RgbaImage>,
) -> Option<(RgbaImage, RgbaImage)> {
    if board.is_none() && planks.is_none() {
        return None;
    }
    let width = 256u32;
    let height = 128u32;
    let mut canvas = if let Some(b) = board {
        let crop_w = b.width();
        let crop_h = (b.width() / 2).min(b.height()).max(1);
        let sub = image::imageops::crop_imm(b, 0, 0, crop_w, crop_h).to_image();
        image::imageops::resize(&sub, width, height, FilterType::Nearest)
    } else if let Some(p) = planks {
        let crop_h = (p.width() / 2).min(p.height()).max(1);
        let sub = image::imageops::crop_imm(p, 0, 0, p.width(), crop_h).to_image();
        image::imageops::resize(&sub, width, height, FilterType::Nearest)
    } else {
        RgbaImage::new(width, height)
    };

    if let Some(font) = font {
        let titles: Vec<RgbaImage> = wrap_title(Some(font), &sign.title)
            .into_iter()
            .map(|line| font.render_rgba(&line, PixelColor::Ink))
            .collect();
        let caption = font.render_rgba(&sign.caption, PixelColor::Ink);
        let roomy = titles.len() <= 1 && caption.width() * ROOMY_CAPTION_SCALE <= width - 24;
        let caption_scale = if roomy {
            ROOMY_CAPTION_SCALE
        } else {
            CAPTION_SCALE
        };
        let title_h = (PIXEL_LINE * TITLE_SCALE) as i32 - 8;
        let caption_h = (PIXEL_LINE * caption_scale) as i32 - 4;
        let total = titles.len() as i32 * title_h + caption_h + 4;
        let mut cursor = ((height as i32 - total) as f32 / 2.0).round() as i32;

        for line in &titles {
            let lw = line.width() * TITLE_SCALE;
            let lh = line.height() * TITLE_SCALE;
            let scaled = image::imageops::resize(line, lw, lh, FilterType::Nearest);
            let x = ((width as i32 - lw as i32) as f32 / 2.0).round() as i32;
            blit_over(&mut canvas, &scaled, x, cursor, 1.0);
            cursor += title_h;
        }
        cursor += 4;
        let cw = caption.width() * caption_scale;
        let ch = caption.height() * caption_scale;
        let scaled = image::imageops::resize(&caption, cw, ch, FilterType::Nearest);
        let x = ((width as i32 - cw as i32) as f32 / 2.0).round() as i32;
        blit_over(&mut canvas, &scaled, x, cursor, 0.72);
    }

    let edge = planks.map(crop_square).unwrap_or_else(|| canvas.clone());
    Some((canvas, edge))
}

fn fill_rect_alpha(dst: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: [u8; 4]) {
    let x1 = (x + w).min(dst.width());
    let y1 = (y + h).min(dst.height());
    let sa = f32::from(color[3]) / 255.0;
    let inv = 1.0 - sa;
    for py in y.min(dst.height())..y1 {
        for px in x.min(dst.width())..x1 {
            let d = dst.get_pixel(px, py).0;
            dst.put_pixel(
                px,
                py,
                Rgba([
                    (f32::from(color[0]) * sa + f32::from(d[0]) * inv).round() as u8,
                    (f32::from(color[1]) * sa + f32::from(d[1]) * inv).round() as u8,
                    (f32::from(color[2]) * sa + f32::from(d[2]) * inv).round() as u8,
                    255,
                ]),
            );
        }
    }
}

fn blit_over(dst: &mut RgbaImage, src: &RgbaImage, ox: i32, oy: i32, global_alpha: f32) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    for sy in 0..src.height() {
        let dy = oy + sy as i32;
        if dy < 0 || dy >= dh {
            continue;
        }
        for sx in 0..src.width() {
            let dx = ox + sx as i32;
            if dx < 0 || dx >= dw {
                continue;
            }
            let s = src.get_pixel(sx, sy).0;
            let sa = (f32::from(s[3]) / 255.0) * global_alpha;
            if sa <= 0.0 {
                continue;
            }
            let d = dst.get_pixel(dx as u32, dy as u32).0;
            let da = f32::from(d[3]) / 255.0;
            let out_a = sa + da * (1.0 - sa);
            if out_a <= 0.0 {
                continue;
            }
            let blend = |sc: u8, dc: u8| -> u8 {
                ((f32::from(sc) * sa + f32::from(dc) * da * (1.0 - sa)) / out_a)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            dst.put_pixel(
                dx as u32,
                dy as u32,
                Rgba([
                    blend(s[0], d[0]),
                    blend(s[1], d[1]),
                    blend(s[2], d[2]),
                    (out_a * 255.0).round() as u8,
                ]),
            );
        }
    }
}

pub fn rgba_to_render_image(mut img: RgbaImage) -> Arc<RenderImage> {
    for px in img.pixels_mut() {
        px.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(img)]))
}

pub fn draw_affine_nearest(
    dst: &mut RgbaImage,
    src: &RgbaImage,
    origin: [f32; 2],
    x_axis: [f32; 2],
    y_axis: [f32; 2],
    shade: f32,
) {
    let det = x_axis[0] * y_axis[1] - x_axis[1] * y_axis[0];
    if det.abs() < 1e-6 {
        return;
    }
    let inv_det = 1.0 / det;
    let corners = [
        origin,
        [origin[0] + x_axis[0], origin[1] + x_axis[1]],
        [origin[0] + y_axis[0], origin[1] + y_axis[1]],
        [
            origin[0] + x_axis[0] + y_axis[0],
            origin[1] + x_axis[1] + y_axis[1],
        ],
    ];
    let min_x = corners
        .iter()
        .map(|c| c[0])
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as u32;
    let max_x = corners
        .iter()
        .map(|c| c[0])
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(dst.width() as f32) as u32;
    let min_y = corners
        .iter()
        .map(|c| c[1])
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as u32;
    let max_y = corners
        .iter()
        .map(|c| c[1])
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(dst.height() as f32) as u32;

    let sw = src.width() as f32;
    let sh = src.height() as f32;
    let mult = 1.0 - shade;
    for py in min_y..max_y {
        let dy = py as f32 + 0.5 - origin[1];
        for px in min_x..max_x {
            let dx = px as f32 + 0.5 - origin[0];
            let u = (dx * y_axis[1] - dy * y_axis[0]) * inv_det;
            let v = (x_axis[0] * dy - x_axis[1] * dx) * inv_det;
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                continue;
            }
            let sx = ((u * sw).floor() as u32).min(src.width() - 1);
            let sy = ((v * sh).floor() as u32).min(src.height() - 1);
            let s = src.get_pixel(sx, sy).0;
            if s[3] == 0 {
                continue;
            }
            let r = (f32::from(s[0]) * mult).round() as u8;
            let g = (f32::from(s[1]) * mult).round() as u8;
            let b = (f32::from(s[2]) * mult).round() as u8;
            let sa = f32::from(s[3]) / 255.0;
            if s[3] == 255 {
                dst.put_pixel(px, py, Rgba([r, g, b, 255]));
            } else {
                let d = dst.get_pixel(px, py).0;
                let da = f32::from(d[3]) / 255.0;
                let oa = sa + da * (1.0 - sa);
                if oa > 0.0 {
                    let mix = |sc: u8, dc: u8| -> u8 {
                        ((f32::from(sc) * sa + f32::from(dc) * da * (1.0 - sa)) / oa)
                            .round()
                            .clamp(0.0, 255.0) as u8
                    };
                    dst.put_pixel(
                        px,
                        py,
                        Rgba([
                            mix(r, d[0]),
                            mix(g, d[1]),
                            mix(b, d[2]),
                            (oa * 255.0).round() as u8,
                        ]),
                    );
                }
            }
        }
    }
}

pub fn render_block_thumb_rgba(top: &RgbaImage, front: &RgbaImage, right: &RgbaImage) -> RgbaImage {
    const CANVAS: u32 = 72;
    const HALF_W: f32 = 32.0;
    const HALF_D: f32 = 18.0;
    const HEIGHT: f32 = 35.0;
    let middle = CANVAS as f32 * 0.5;
    let roof = 0.5;
    let mut canvas = RgbaImage::new(CANVAS, CANVAS);
    draw_affine_nearest(
        &mut canvas,
        top,
        [middle, roof],
        [HALF_W, HALF_D],
        [-HALF_W, HALF_D],
        0.0,
    );
    draw_affine_nearest(
        &mut canvas,
        front,
        [middle - HALF_W, roof + HALF_D],
        [HALF_W, HALF_D],
        [0.0, HEIGHT],
        0.2,
    );
    draw_affine_nearest(
        &mut canvas,
        right,
        [middle, roof + HALF_D * 2.0],
        [HALF_W, -HALF_D],
        [0.0, HEIGHT],
        0.4,
    );
    canvas
}

static BLOCK_THUMB_CACHE: LazyLock<Mutex<HashMap<String, Arc<RenderImage>>>> =
    LazyLock::new(Mutex::default);

pub fn cached_block_thumb(id: &str) -> Option<Arc<RenderImage>> {
    BLOCK_THUMB_CACHE.lock().ok()?.get(id).cloned()
}

pub async fn load_block_thumb(core: &CoreState, block: &BlockDef) -> Option<Arc<RenderImage>> {
    if let Some(hit) = cached_block_thumb(&block.id) {
        return Some(hit);
    }
    let faces = compose_block(core, None, block).await?;
    let thumb = rgba_to_render_image(render_block_thumb_rgba(
        &faces.top,
        &faces.front,
        &faces.right,
    ));
    if let Ok(mut cache) = BLOCK_THUMB_CACHE.lock() {
        cache.insert(block.id.clone(), thumb.clone());
    }
    Some(thumb)
}

pub async fn preload_block_catalog_thumbs(core: &CoreState) {
    let missing: Vec<&'static BlockDef> = BLOCK_CATALOG
        .iter()
        .filter(|b| cached_block_thumb(&b.id).is_none())
        .collect();
    if missing.is_empty() {
        return;
    }
    let mut names: Vec<String> = Vec::new();
    for block in &missing {
        names.push(format!("block/{}", block.top));
        names.push(format!("block/{}", block.side));
        if let Some(ref f) = block.front {
            names.push(format!("block/{f}"));
        }
        if let Some(ref o) = block.overlay {
            names.push(format!("block/{o}"));
        }
    }
    names.sort();
    names.dedup();
    let Ok(raw_map) = core_tex::read_map(&core.http, &core.paths, &core.textures, names).await
    else {
        return;
    };
    let built = tokio::task::spawn_blocking(move || {
        let decoded: HashMap<String, RgbaImage> = raw_map
            .into_iter()
            .filter_map(|(k, v)| Some((k, image::load_from_memory(&v).ok()?.to_rgba8())))
            .collect();
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(4)
            .min(missing.len());
        let chunk = missing.len().div_ceil(threads);
        std::thread::scope(|scope| {
            let handles: Vec<_> = missing
                .chunks(chunk)
                .map(|slice| {
                    let decoded = &decoded;
                    scope.spawn(move || {
                        let mut out = Vec::with_capacity(slice.len());
                        for block in slice {
                            let front_name = block.front.as_deref().unwrap_or(&block.side);
                            let (Some(top_src), Some(side_src), Some(front_src)) = (
                                decoded.get(&format!("block/{}", block.top)),
                                decoded.get(&format!("block/{}", block.side)),
                                decoded.get(&format!("block/{front_name}")),
                            ) else {
                                continue;
                            };
                            let top = match block.tint.as_deref() {
                                Some(hex) => tint_rgba(crop_square(top_src), hex),
                                None => crop_square(top_src),
                            };
                            let tinted_overlay = block.overlay.as_deref().and_then(|ov| {
                                let ov_img = decoded.get(&format!("block/{ov}"))?;
                                let hex = block.tint.as_deref()?;
                                Some(tint_rgba(crop_square(ov_img), hex))
                            });
                            let paint_side = |src: &RgbaImage| -> RgbaImage {
                                let mut base = crop_square(src);
                                if let Some(ref ov) = tinted_overlay {
                                    blit_over(&mut base, ov, 0, 0, 1.0);
                                }
                                base
                            };
                            let front = paint_side(front_src);
                            let right = paint_side(side_src);
                            let thumb =
                                rgba_to_render_image(render_block_thumb_rgba(&top, &front, &right));
                            out.push((block.id.clone(), thumb));
                        }
                        out
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_default())
                .collect::<Vec<_>>()
        })
    })
    .await
    .unwrap_or_default();

    if let Ok(mut cache) = BLOCK_THUMB_CACHE.lock() {
        for (id, thumb) in built {
            cache.insert(id, thumb);
        }
    }
}

const MIB: usize = 1024 * 1024;
type Picture = Arc<RenderImage>;

struct RemoteEntry {
    width: u32,
    image: Option<Picture>,
    last_used: u64,
    failed_at: Option<std::time::Instant>,
}
impl RemoteEntry {
    fn bytes(&self) -> usize {
        self.image
            .as_ref()
            .and_then(|i| i.as_bytes(0))
            .map_or(0, <[u8]>::len)
    }
}
struct RemoteCache {
    entries: HashMap<String, RemoteEntry>,
    clock: u64,
    bytes: usize,
    max_bytes: usize,
    max_count: usize,
    retired: Vec<Picture>,
}
impl RemoteCache {
    fn new(max_bytes: usize, max_count: usize) -> Self {
        Self {
            entries: HashMap::new(),
            clock: 0,
            bytes: 0,
            max_bytes,
            max_count,
            retired: Vec::new(),
        }
    }
    fn get(&mut self, url: &str, min_width: u32) -> Option<Option<Picture>> {
        let item = self.entries.get_mut(url)?;
        if item.width < min_width || item.failed_at.is_some_and(|t| t.elapsed().as_secs() >= 60) {
            return None;
        }
        self.clock += 1;
        item.last_used = self.clock;
        Some(item.image.clone())
    }
    fn retire(&mut self, url: &str) {
        if let Some(old) = self.entries.remove(url) {
            self.bytes -= old.bytes();
            if let Some(img) = old.image {
                self.retired.push(img);
            }
        }
    }
    fn insert(&mut self, url: &str, width: u32, image: Option<Picture>) {
        if let Some(old) = self.entries.get_mut(url)
            && old.image.is_some()
        {
            if old.width >= width {
                return;
            }
            if image.is_none() {
                old.width = width;
                return;
            }
        }
        self.retire(url);
        self.clock += 1;
        let entry = RemoteEntry {
            width,
            failed_at: image.is_none().then(std::time::Instant::now),
            image,
            last_used: self.clock,
        };
        self.bytes += entry.bytes();
        self.entries.insert(url.into(), entry);
        while self.bytes > self.max_bytes || self.entries.len() > self.max_count {
            let Some(victim) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.retire(&victim);
        }
    }
}

static REMOTE_IMG_CACHE: LazyLock<Mutex<RemoteCache>> =
    LazyLock::new(|| Mutex::new(RemoteCache::new(16 * MIB, 512)));
static REMOTE_BANNER_CACHE: LazyLock<Mutex<RemoteCache>> =
    LazyLock::new(|| Mutex::new(RemoteCache::new(28 * MIB, 48)));
static LOCAL_IMG_CACHE: LazyLock<Mutex<RemoteCache>> =
    LazyLock::new(|| Mutex::new(RemoteCache::new(16 * MIB, 64)));
static BG_BANNER_CACHE: LazyLock<Mutex<RemoteCache>> =
    LazyLock::new(|| Mutex::new(RemoteCache::new(8 * MIB, 3)));
static NETWORK: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(16);
static DECODERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

// Only the GPUI thread may remove images from the shared sprite atlas.
pub fn release_evicted(window: &mut gpui::Window, cx: &mut gpui::App) {
    for cache in [
        &REMOTE_IMG_CACHE,
        &REMOTE_BANNER_CACHE,
        &LOCAL_IMG_CACHE,
        &BG_BANNER_CACHE,
    ] {
        let retired = cache
            .lock()
            .map(|mut c| std::mem::take(&mut c.retired))
            .unwrap_or_default();
        for img in retired {
            cx.drop_image(img, Some(window));
        }
    }
}

fn image_cache_path(core: &CoreState, url: &str) -> std::path::PathBuf {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in url.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let hex = format!("{hash:016x}");
    core.paths
        .image_cache()
        .join(&hex[..2])
        .join(format!("{hex}.img"))
}

pub fn cached_remote_image(url: &str) -> Option<Option<Picture>> {
    REMOTE_IMG_CACHE.lock().ok()?.get(url, 0)
}
pub fn cached_remote_banner(url: &str) -> Option<Option<Picture>> {
    REMOTE_BANNER_CACHE.lock().ok()?.get(url, 0)
}
pub fn cached_remote_banner_min(url: &str, min_w: u32) -> bool {
    REMOTE_BANNER_CACHE
        .lock()
        .ok()
        .and_then(|mut c| c.get(url, min_w))
        .is_some()
}
pub async fn load_remote_image(core: &CoreState, url: &str) -> Option<Picture> {
    load_picture(core, url, 128, &REMOTE_IMG_CACHE).await
}
pub async fn load_remote_banner(core: &CoreState, url: &str, max_w: u32) -> Option<Picture> {
    load_picture(core, url, max_w, &REMOTE_BANNER_CACHE).await
}

pub fn prefetch_hits_media(
    runtime: &tokio::runtime::Runtime,
    core: Arc<CoreState>,
    hits: &[cobble_core::catalog::SearchHit],
    banner_count: usize,
) {
    let icons: Vec<String> = hits
        .iter()
        .filter_map(|h| h.icon_url.clone())
        .filter(|u| cached_remote_image(u).is_none())
        .collect();
    let banners: Vec<String> = hits
        .iter()
        .take(banner_count)
        .filter_map(|h| {
            h.featured_gallery
                .clone()
                .or_else(|| h.gallery.first().cloned())
        })
        .filter(|u| !cached_remote_banner_min(u, 1120))
        .collect();
    if icons.is_empty() && banners.is_empty() {
        return;
    }
    for url in banners {
        let c = core.clone();
        runtime.spawn(async move {
            let _ = load_remote_banner(&c, &url, 1120).await;
        });
    }
    for url in icons {
        let c = core.clone();
        runtime.spawn(async move {
            let _ = load_remote_image(&c, &url).await;
        });
    }
}

async fn load_picture(
    core: &CoreState,
    url: &str,
    width: u32,
    cache: &Mutex<RemoteCache>,
) -> Option<Picture> {
    if !url.starts_with("https://") {
        return None;
    }
    if let Some(hit) = cache.lock().ok()?.get(url, width) {
        return hit;
    }
    let disk_path = image_cache_path(core, url);
    let bytes = if let Ok(cached_bytes) = tokio::fs::read(&disk_path).await
        && !cached_bytes.is_empty()
    {
        Some(cached_bytes)
    } else {
        let _slot = NETWORK.acquire().await.ok()?;
        if let Some(hit) = cache.lock().ok()?.get(url, width) {
            return hit;
        }
        let fetched = async {
            let mut response = core
                .http
                .get(url)
                .timeout(std::time::Duration::from_secs(12))
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?;
            let limit = if width > 512 { 16 * MIB } else { 4 * MIB };
            let cap = response.content_length().unwrap_or(0);
            if cap > limit as u64 {
                return None;
            }
            let mut buf = Vec::with_capacity(usize::try_from(cap).unwrap_or(0).min(limit));
            while let Some(chunk) = response.chunk().await.ok()? {
                if buf.len() + chunk.len() > limit {
                    return None;
                }
                buf.extend_from_slice(&chunk);
            }
            Some(buf)
        }
        .await;
        if let Some(ref raw) = fetched {
            let save_path = disk_path;
            let save_bytes = raw.clone();
            tokio::spawn(async move {
                let _ = cobble_core::game::download::write_atomic(&save_path, &save_bytes).await;
            });
        }
        fetched
    };
    let loaded = match bytes {
        Some(raw) => {
            let permit = DECODERS.acquire().await.ok()?;
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                decode_picture(&raw, width)
            })
            .await
            .ok()?
        }
        None => None,
    };
    let mut cache = cache.lock().ok()?;
    cache.insert(url, width, loaded);
    cache.get(url, 0).flatten()
}
fn decode_picture(bytes: &[u8], width: u32) -> Option<Picture> {
    let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if w == 0 || h == 0 || w.max(h) > 8192 || u64::from(w) * u64::from(h) > 16_777_216 {
        return None;
    }
    let image = image::load_from_memory(bytes).ok()?;
    let height = width.min(1440);
    let resized = if w > width || h > height {
        image.resize(width, height, FilterType::Triangle)
    } else {
        image
    };
    Some(rgba_to_render_image(resized.into_rgba8()))
}

pub fn cached_local_image(key: &str) -> Option<Arc<RenderImage>> {
    LOCAL_IMG_CACHE.lock().ok()?.get(key, 0).flatten()
}

pub async fn load_local_image(
    path: &Path,
    max_dim: u32,
    nearest: bool,
) -> Option<Arc<RenderImage>> {
    let key = format!("{}@{max_dim}", path.display());
    if let Some(hit) = cached_local_image(&key) {
        return Some(hit);
    }
    let owned = path.to_path_buf();
    let img = tokio::task::spawn_blocking(move || {
        let decoded = image::open(&owned).ok()?.to_rgba8();
        let out = if decoded.width() > max_dim || decoded.height() > max_dim {
            let scale = (max_dim as f32 / decoded.width().max(decoded.height()) as f32).min(1.0);
            let nw = (decoded.width() as f32 * scale).round().max(1.0) as u32;
            let nh = (decoded.height() as f32 * scale).round().max(1.0) as u32;
            image::imageops::resize(
                &decoded,
                nw,
                nh,
                if nearest {
                    FilterType::Nearest
                } else {
                    FilterType::Triangle
                },
            )
        } else {
            decoded
        };
        Some(rgba_to_render_image(out))
    })
    .await
    .ok()
    .flatten()?;
    if let Ok(mut cache) = LOCAL_IMG_CACHE.lock() {
        cache.insert(&key, max_dim, Some(img.clone()));
    }
    Some(img)
}

static BG_THUMB_CACHE: LazyLock<Mutex<HashMap<&'static str, Arc<RenderImage>>>> =
    LazyLock::new(Mutex::default);

pub fn cached_background_thumb(key: &'static str) -> Option<Arc<RenderImage>> {
    BG_THUMB_CACHE.lock().ok()?.get(key).cloned()
}

pub fn load_background_thumb(key: &'static str) -> Option<Arc<RenderImage>> {
    if let Ok(cache) = BG_THUMB_CACHE.lock()
        && let Some(hit) = cache.get(key)
    {
        return Some(hit.clone());
    }
    let img = decode_background_scaled(key, 320)?;
    if let Ok(mut cache) = BG_THUMB_CACHE.lock() {
        cache.insert(key, img.clone());
    }
    Some(img)
}

pub fn preload_background_thumbs() {
    let missing: Vec<&'static str> = BACKGROUNDS
        .iter()
        .map(|b| b.key)
        .filter(|k| cached_background_thumb(k).is_none())
        .collect();
    if missing.is_empty() {
        return;
    }
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4)
        .min(missing.len());
    let chunk = missing.len().div_ceil(threads);
    std::thread::scope(|scope| {
        for slice in missing.chunks(chunk) {
            scope.spawn(move || {
                for &key in slice {
                    let _ = load_background_thumb(key);
                }
            });
        }
    });
}

pub fn cached_background_banner(key: &'static str) -> Option<Arc<RenderImage>> {
    BG_BANNER_CACHE.lock().ok()?.get(key, 960).flatten()
}

pub fn load_background_banner(key: &'static str) -> Option<Arc<RenderImage>> {
    if let Some(hit) = cached_background_banner(key) {
        return Some(hit);
    }
    let img = decode_background_scaled(key, 960)?;
    if let Ok(mut cache) = BG_BANNER_CACHE.lock() {
        cache.insert(key, 960, Some(img.clone()));
    }
    Some(img)
}

fn decode_background_scaled(key: &'static str, target_w: u32) -> Option<Arc<RenderImage>> {
    let info = BACKGROUNDS.iter().find(|b| b.key == key)?;
    let bytes = Assets::get(info.asset_path)?.data;
    let decoded = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let w = target_w.min(decoded.width().max(1));
    let h = ((decoded.height() as f32 / decoded.width().max(1) as f32) * w as f32)
        .round()
        .max(1.0) as u32;
    let small = if w < decoded.width() {
        image::imageops::resize(&decoded, w, h, FilterType::Triangle)
    } else {
        decoded
    };
    Some(rgba_to_render_image(small))
}

#[cfg(test)]
mod remote_cache_tests {
    use super::*;
    fn picture() -> Picture {
        rgba_to_render_image(RgbaImage::new(4, 4))
    }
    #[test]
    fn least_recently_used_is_retired_without_flushing_hot_images() {
        let mut c = RemoteCache::new(128, 5);
        for k in ["a", "b"] {
            c.insert(k, 4, Some(picture()));
        }
        assert!(c.get("a", 4).is_some());
        c.insert("c", 4, Some(picture()));
        assert!(c.get("b", 0).is_none());
        assert_eq!((c.bytes, c.entries.len(), c.retired.len()), (128, 2, 1));
        assert!(c.get("a", 4).is_some());
    }
    #[test]
    fn delayed_thumbnail_cannot_replace_full_image() {
        let mut c = RemoteCache::new(128, 2);
        let full = picture();
        c.insert("x", 2048, Some(full.clone()));
        c.insert("x", 192, Some(picture()));
        assert_eq!(c.get("x", 2048), Some(Some(full)));
        for i in 0..100 {
            c.insert(&i.to_string(), 192, None);
        }
        assert_eq!(c.entries.len(), 2);
    }
}
