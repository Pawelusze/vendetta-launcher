use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::mem;
use std::sync::Arc;
use std::time::Instant;

use gpui::{Bounds, ContentMask, Corners, Pixels, RenderImage, Window, point, px, size};
use image::RgbaImage;

use super::raster::{Canvas, Shading};
use crate::anim;
use crate::render::blocks::BlockDef;
use crate::render::scene_model::*;
use crate::render::textures::{BlockFacesRgba, SignSide, rgba_to_render_image};

const HALF_WIDTH: f32 = 1.18;
const HALF_HEIGHT: f32 = 0.98;
const MIRROR_DROP: f32 = 0.891;
const MIRROR_DETAIL: f32 = 0.5;
const PLAYER_HALF_WIDTH: f32 = 0.8;
const PLAYER_BOTTOM: f32 = 0.05;
const PLAYER_TOP: f32 = 2.95;
const PLAYER_MAX_RATIO: f32 = 1.5;
const AMBIENT_FRAME_MS: f32 = 50.0;
const RENDERS_PER_FRAME: usize = 2;
const DIM_STEPS: f32 = 20.0;
const SIZE_STEP: f32 = 24.0;
const PLAYER_LIT: Shading = Shading::Lit {
    ramp: [0.0, 32.0, 0.78],
    bevel: 0.0,
};
const BLOCK_LIT: Shading = Shading::Lit {
    ramp: [-0.5, 1.0, 0.66],
    bevel: 0.07,
};

struct Faces {
    preview: bool,
    revision: u64,
    top: RgbaImage,
    front: RgbaImage,
    right: RgbaImage,
    status: Option<RgbaImage>,
    sign: Option<RgbaImage>,
    sign_edge: Option<RgbaImage>,
    sign_side: Option<SignSide>,
}

struct Player {
    key: String,
    texture: RgbaImage,
    vertices: Vec<SceneVertex>,
    parts: [PartRange; 6],
    arm_width: f32,
}

#[derive(Clone, Copy, PartialEq)]
struct Look {
    revision: u64,
    crack: Option<usize>,
    grounded: bool,
    dim: i32,
    pixels: i32,
}

impl Look {
    fn same_content(&self, other: &Self) -> bool {
        self.revision == other.revision
            && self.crack == other.crack
            && self.grounded == other.grounded
    }
}

struct Sprite {
    look: Look,
    body: Arc<RenderImage>,
    mirror: Arc<RenderImage>,
}

struct Placed {
    key: String,
    x: f32,
    y: f32,
    size: f32,
    distance: f32,
}

struct PlayerFrame {
    image: Arc<RenderImage>,
    at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Still,
    Ambient,
    Busy,
}

pub struct SceneEngine {
    cube: Vec<SceneVertex>,
    faces: HashMap<String, Faces>,
    revision: u64,
    cracks: Vec<RgbaImage>,
    player: Option<Player>,
    sprites: HashMap<String, Sprite>,
    placed: Vec<Placed>,
    player_frame: Option<PlayerFrame>,
    player_anchor: [f32; 3],
    retired: Vec<Arc<RenderImage>>,
    blocks: Vec<BlockDef>,
    target_index: usize,
    view_pos: f32,
    shift: f32,
    shift_target: f32,
    inset: f32,
    with_ghosts: bool,
    hovered_ghost: i8,
    progress: Option<f32>,
    hop_start: Option<Instant>,
    pointer: Option<[f32; 2]>,
    yaw: f32,
    pitch: f32,
    lean: f32,
    visible: bool,
    receded: bool,
    opacity: f32,
    opacity_start: Option<Instant>,
    opacity_from: f32,
    opacity_target: f32,
    last_frame: Option<Instant>,
    start_clock: Instant,
}

fn screen_matrix(center: [f32; 2], scale: f32) -> Mat4 {
    [
        scale, 0.0, 0.0, 0.0, 0.0, -scale, 0.0, 0.0, 0.0, 0.0, scale, 0.0, center[0], center[1],
        0.0, 1.0,
    ]
}

impl SceneEngine {
    pub fn new() -> Self {
        Self {
            cube: cube_geometry(),
            faces: HashMap::new(),
            revision: 0,
            cracks: Vec::new(),
            player: None,
            sprites: HashMap::new(),
            placed: Vec::new(),
            player_frame: None,
            player_anchor: [0.0; 3],
            retired: Vec::new(),
            blocks: Vec::new(),
            target_index: 0,
            view_pos: 0.0,
            shift: 0.0,
            shift_target: 0.0,
            inset: 0.0,
            with_ghosts: false,
            hovered_ghost: 0,
            progress: None,
            hop_start: None,
            pointer: None,
            yaw: 0.0,
            pitch: 0.0,
            lean: 0.0,
            visible: true,
            receded: false,
            opacity: 1.0,
            opacity_start: None,
            opacity_from: 1.0,
            opacity_target: 1.0,
            last_frame: None,
            start_clock: Instant::now(),
        }
    }

    pub fn set_visible(&mut self, visible: bool, receded: bool) {
        self.visible = visible;
        if self.receded == receded {
            return;
        }
        self.receded = receded;
        let target = if receded { 0.0 } else { 1.0 };
        self.opacity_target = target;
        if anim::reduced_motion() {
            self.opacity = target;
            self.opacity_start = None;
        } else {
            self.opacity_from = self.opacity;
            self.opacity_start = Some(Instant::now());
        }
    }

    pub fn set_blocks(&mut self, blocks: Vec<BlockDef>, current: usize, instant: bool) {
        self.blocks = blocks;
        self.target_index = current;
        if instant || anim::reduced_motion() {
            self.view_pos = current as f32;
        }
        let live: HashSet<&str> = self
            .blocks
            .iter()
            .flat_map(|b| b.base.as_deref().into_iter().chain([b.id.as_str()]))
            .collect();
        self.faces.retain(|id, _| live.contains(id.as_str()));
    }

    pub fn missing_block_ids(&self, refresh_previews: bool) -> Vec<BlockDef> {
        if self.blocks.is_empty() {
            return Vec::new();
        }
        let first = self.target_index.saturating_sub(4);
        let last = (self.target_index + 4).min(self.blocks.len() - 1);
        self.blocks[first..=last]
            .iter()
            .filter(|b| {
                self.faces
                    .get(&b.id)
                    .is_none_or(|face| refresh_previews && face.preview)
            })
            .cloned()
            .collect()
    }

    pub fn upload_block(&mut self, id: String, faces: &BlockFacesRgba, preview: bool) {
        if !self.blocks.iter().any(|b| b.id == id) {
            return;
        }
        self.revision += 1;
        self.faces.insert(
            id,
            Faces {
                preview,
                revision: self.revision,
                top: faces.top.clone(),
                front: faces.front.clone(),
                right: faces.right.clone(),
                status: faces.status.clone(),
                sign: faces.sign.clone(),
                sign_edge: faces.sign_edge.clone(),
                sign_side: faces.sign_side,
            },
        );
    }

    pub fn has_cracks(&self) -> bool {
        self.cracks.len() == CRACK_STAGES
    }

    pub fn upload_cracks(&mut self, images: &[RgbaImage]) {
        if images.len() == CRACK_STAGES {
            self.cracks = images.to_vec();
        }
    }

    pub fn player_skin_key(&self) -> Option<&str> {
        self.player.as_ref().map(|p| p.key.as_str())
    }

    pub fn upload_skin(&mut self, key: String, slim: bool, image: &RgbaImage) {
        let (vertices, parts, arm_width) = player_geometry(slim, image.height());
        self.player = Some(Player {
            key,
            texture: image.clone(),
            vertices,
            parts,
            arm_width,
        });
        self.retire_player();
    }

    pub fn show_ghosts(&mut self, shown: bool) {
        self.with_ghosts = shown;
    }

    pub fn hover_ghost(&mut self, side: i8) {
        self.hovered_ghost = side;
    }

    pub fn set_progress(&mut self, progress: Option<f32>) {
        self.progress = progress;
    }

    pub fn set_panel_layout(&mut self, shift: f32, inset: f32) {
        self.shift_target = shift;
        self.inset = inset;
    }

    pub fn hop(&mut self) {
        if !anim::reduced_motion() {
            self.hop_start = Some(Instant::now());
        }
    }

    pub fn set_pointer_stage(&mut self, x: f32, y_from_bottom: f32) {
        self.pointer = Some([x, y_from_bottom]);
    }

    pub fn is_active(&self) -> bool {
        self.visible && (self.opacity > 0.002 || self.opacity_start.is_some())
    }

    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    pub fn take_retired(&mut self) -> Vec<Arc<RenderImage>> {
        mem::take(&mut self.retired)
    }

    pub fn advance(&mut self, width: f32, stage_h: f32, ratio: f32) -> Motion {
        let now = Instant::now();
        if let Some(start) = self.opacity_start {
            let p = (now.duration_since(start).as_secs_f32() * 1000.0 / RECEDE_MS).clamp(0.0, 1.0);
            self.opacity = self.opacity_from
                + (self.opacity_target - self.opacity_from) * anim::EASE_OUT.eval(p);
            if p >= 1.0 {
                self.opacity = self.opacity_target;
                self.opacity_start = None;
            }
        }
        if !self.is_active() {
            self.last_frame = None;
            self.placed.clear();
            self.retire_player();
            return Motion::Still;
        }

        let elapsed = self
            .last_frame
            .map_or(1.0 / 60.0, |prev| now.duration_since(prev).as_secs_f32())
            .min(0.1);
        self.last_frame = Some(now);
        let target = self.target_index as f32;
        if anim::reduced_motion() {
            self.view_pos = target;
            self.shift = self.shift_target;
        } else {
            self.view_pos += (target - self.view_pos) * (1.0 - (-elapsed * 11.0).exp());
            self.shift += (self.shift_target - self.shift) * (1.0 - (-elapsed * 10.0).exp());
            if (target - self.view_pos).abs() < SETTLED {
                self.view_pos = target;
            }
            if (self.shift_target - self.shift).abs() < 0.1 {
                self.shift = self.shift_target;
            }
        }
        let moving = self.view_pos != target || self.shift != self.shift_target;

        let unit = stage_unit(width, stage_h);
        let stale = self.arrange_blocks(width, unit, ratio);
        let easing = self.advance_player(now, elapsed, width, stage_h, unit, ratio);
        if moving || stale || easing || self.opacity_start.is_some() {
            Motion::Busy
        } else if self.player.is_some() && !anim::reduced_motion() {
            Motion::Ambient
        } else {
            Motion::Still
        }
    }

    fn arrange_blocks(&mut self, width: f32, unit: f32, ratio: f32) -> bool {
        self.placed.clear();
        let mut wanted: Vec<(usize, f32, Option<usize>, Look)> = Vec::new();
        let count = self.blocks.len() as isize;
        let first = self.view_pos.floor() as isize - 3;
        let last = self.view_pos.ceil() as isize + 3;
        for index in first..=last {
            let ghost = index == -1 || index == count;
            if !(0..=count).contains(&index) && !ghost || (ghost && !self.with_ghosts) {
                continue;
            }
            let offset = index as f32 - self.view_pos;
            let (model, dim, visible) =
                block_model(offset, width, self.shift, unit, FLOOR + FOOTER);
            if !visible {
                continue;
            }
            let central = offset.abs() < 0.5 && !ghost;
            let (key, revision, dim) = if ghost {
                let side = if index < 0 { -1 } else { 1 };
                let hovered = self.hovered_ghost == side;
                (format!("ghost:{side}"), u64::from(hovered), dim.max(0.72))
            } else {
                let block = &self.blocks[index as usize];
                let Some(faces) = self.faces_for(block) else {
                    continue;
                };
                (format!("block:{}", block.id), faces.revision, dim)
            };
            let crack = self
                .progress
                .filter(|_| central && self.has_cracks())
                .map(|p| {
                    ((p * CRACK_STAGES as f32).floor().max(0.0) as usize).min(CRACK_STAGES - 1)
                });
            let size = unit * placement(offset).scale;
            let look = Look {
                revision,
                crack,
                grounded: central && self.player.is_some(),
                dim: (dim * DIM_STEPS).round() as i32,
                pixels: ((size * ratio / SIZE_STEP).ceil().max(1.0) * SIZE_STEP) as i32,
            };
            wanted.push((
                self.placed.len(),
                offset.abs(),
                (!ghost).then_some(index as usize),
                look,
            ));
            self.placed.push(Placed {
                key,
                x: model[12],
                y: model[13],
                size,
                distance: offset.abs(),
            });
        }

        let mut pending: Vec<_> = wanted
            .into_iter()
            .filter_map(|(slot, distance, block, look)| {
                let urgency = match self.sprites.get(&self.placed[slot].key) {
                    None => 2,
                    Some(sprite) if !sprite.look.same_content(&look) => 1,
                    Some(sprite) if sprite.look != look => 0,
                    Some(_) => return None,
                };
                Some((urgency, distance, slot, block, look))
            })
            .collect();
        pending.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
        let stale = pending.len() > RENDERS_PER_FRAME;
        for (_, _, slot, block, look) in pending.into_iter().take(RENDERS_PER_FRAME) {
            let sprite = match block {
                Some(index) => self.render_block(&self.blocks[index], look, ratio),
                None => Some(self.render_ghost(look, ratio)),
            };
            if let Some(sprite) = sprite {
                let old = self.sprites.insert(self.placed[slot].key.clone(), sprite);
                self.retire(old);
            }
        }

        let live: HashSet<&str> = self.placed.iter().map(|p| p.key.as_str()).collect();
        let gone: Vec<String> = self
            .sprites
            .keys()
            .filter(|key| !live.contains(key.as_str()))
            .cloned()
            .collect();
        for key in gone {
            let old = self.sprites.remove(&key);
            self.retire(old);
        }
        self.placed
            .sort_by(|a, b| b.distance.total_cmp(&a.distance));
        stale
    }

    fn render_block(&self, block: &BlockDef, look: Look, ratio: f32) -> Option<Sprite> {
        let faces = self.faces_for(block)?;
        let dim = look.dim as f32 / DIM_STEPS;
        let detail = if ratio < 1.5 { 2 } else { 1 };
        let (mut canvas, view) = block_canvas(look.pixels as f32, detail);

        canvas.draw(&self.cube[0..6], &view, None, Shading::Shadow, dim);
        self.draw_faces(&mut canvas, faces, &view, BLOCK_LIT, dim, true);
        if let Some(stage) = look.crack {
            canvas.draw(
                &self.cube[6..24],
                &view,
                self.cracks.get(stage),
                Shading::Crack,
                dim,
            );
        }
        if look.grounded {
            let shadow = mul_mat(&view, &player_shadow_offset());
            canvas.draw(&self.cube[0..6], &shadow, None, Shading::Shadow, dim);
        }

        let mirror_pixels = look.pixels as f32 * MIRROR_DETAIL;
        let (mut mirror, mirror_view) = mirror_canvas(mirror_pixels);
        let shading = Shading::Mirror { range: [0.5, 1.0] };
        self.draw_faces(&mut mirror, faces, &mirror_view, shading, dim, false);
        mirror.blur((mirror_pixels * 0.03).round() as usize);

        Some(Sprite {
            look,
            body: rgba_to_render_image(canvas.into_image(detail)),
            mirror: rgba_to_render_image(mirror.into_image(1)),
        })
    }

    fn draw_faces(
        &self,
        canvas: &mut Canvas,
        faces: &Faces,
        view: &Mat4,
        shading: Shading,
        dim: f32,
        with_tops: bool,
    ) {
        if with_tops {
            canvas.draw(&self.cube[6..12], view, Some(&faces.top), shading, dim);
        }
        canvas.draw(&self.cube[12..18], view, Some(&faces.front), shading, dim);
        canvas.draw(&self.cube[18..24], view, Some(&faces.right), shading, dim);
        if let Some(status) = &faces.status {
            let first = STATUS_FIRST as usize;
            let start = if with_tops { first } else { first + 6 };
            let end = first + 6 + STATUS_SIDES as usize;
            canvas.draw(&self.cube[start..end], view, Some(status), shading, dim);
        }
        if let (Some(sign), Some(edge), Some(side)) =
            (&faces.sign, &faces.sign_edge, faces.sign_side)
        {
            let (face, edges) = match side {
                SignSide::Front => (SIGN_FRONT_FACE as usize, SIGN_FRONT_EDGES as usize),
                SignSide::Right => (SIGN_RIGHT_FACE as usize, SIGN_RIGHT_EDGES as usize),
            };
            canvas.draw(&self.cube[face..face + 6], view, Some(sign), shading, dim);
            canvas.draw(
                &self.cube[edges..edges + 12],
                view,
                Some(edge),
                shading,
                dim,
            );
        }
    }

    fn render_ghost(&self, look: Look, ratio: f32) -> Sprite {
        let dim = look.dim as f32 / DIM_STEPS;
        let strength = if look.revision == 1 { 1.8 } else { 1.0 };
        let detail = if ratio < 1.5 { 2 } else { 1 };
        let (mut canvas, view) = block_canvas(look.pixels as f32, detail);
        let solid = Shading::Ghost {
            strength,
            reflection: 0.0,
        };
        canvas.draw(&self.cube[6..24], &view, None, solid, dim);
        let (mut mirror, mirror_view) = mirror_canvas(look.pixels as f32 * MIRROR_DETAIL);
        let faded = Shading::Ghost {
            strength,
            reflection: 0.5,
        };
        mirror.draw(&self.cube[12..24], &mirror_view, None, faded, dim);
        Sprite {
            look,
            body: rgba_to_render_image(canvas.into_image(detail)),
            mirror: rgba_to_render_image(mirror.into_image(1)),
        }
    }

    fn advance_player(
        &mut self,
        now: Instant,
        elapsed: f32,
        width: f32,
        stage_h: f32,
        unit: f32,
        ratio: f32,
    ) -> bool {
        let Some(player) = &self.player else {
            return false;
        };
        let floor = FLOOR + FOOTER;
        let (anchor, _, _) = block_model(0.0, width, self.shift, unit, floor);
        self.player_anchor = [anchor[12], anchor[13], unit];

        let head_x = width * 0.5 + self.shift;
        let head_y = floor + unit * 1.8;
        let [look_x, look_y] = self.pointer.map_or([0.0, 0.0], |[x, y]| {
            [
                ((x - head_x) / (width * 0.5)).clamp(-1.0, 1.0),
                ((y - head_y) / (stage_h * 0.5)).clamp(-1.0, 1.0),
            ]
        });
        let goal = [
            look_x * 44.0 * DEGREE + HEAD_YAW,
            -look_y * 26.0 * DEGREE,
            look_x * 7.0 * DEGREE,
        ];
        let still = anim::reduced_motion();
        let ease = if still {
            1.0
        } else {
            1.0 - (-elapsed * 14.0).exp()
        };
        self.yaw += (goal[0] - self.yaw) * ease;
        self.pitch += (goal[1] - self.pitch) * ease;
        self.lean += (goal[2] - self.lean) * ease;
        let easing = (goal[0] - self.yaw).abs() > 0.002
            || (goal[1] - self.pitch).abs() > 0.002
            || (goal[2] - self.lean).abs() > 0.002;

        let hop_ms = self
            .hop_start
            .map(|start| now.duration_since(start).as_secs_f32() * 1000.0)
            .filter(|ms| *ms < HOP_MS);
        let hop = hop_ms.map_or(0.0, |ms| (ms / HOP_MS * PI).sin() * HOP_HEIGHT);
        let landed = self.hop_start.is_some() && hop_ms.is_none();
        if landed {
            self.hop_start = None;
        }

        let busy = easing || landed || self.hop_start.is_some();
        let fresh = self.player_frame.as_ref().is_some_and(|frame| {
            !busy
                && (still || now.duration_since(frame.at).as_secs_f32() * 1000.0 < AMBIENT_FRAME_MS)
        });
        if fresh {
            return false;
        }

        let swing = if still {
            0.0
        } else {
            (now.duration_since(self.start_clock).as_secs_f32() / 0.9).sin() * 3.5 * DEGREE
        };
        let shoulder = 4.0 + player.arm_width * 0.5;
        let stand = mul_mat(
            &mul_mat(&translate(0.0, 0.5 + hop, 0.0), &scale_mat(1.0 / 16.0)),
            &rotate_y(BODY_YAW + self.lean),
        );
        let turn = mul_mat(&rotate_y(self.yaw - self.lean), &rotate_x(self.pitch));
        let poses = [
            pivot(&stand, 0.0, 24.0, &turn),
            stand,
            pivot(&stand, -shoulder, 22.0, &rotate_x(swing)),
            pivot(&stand, shoulder, 22.0, &rotate_x(-swing)),
            stand,
            stand,
        ];

        let detail = if ratio < 1.5 { 2 } else { 1 };
        let scale = (unit * ratio.min(PLAYER_MAX_RATIO)).round() * detail as f32;
        let columns = (PLAYER_HALF_WIDTH * 2.0 * scale) as usize / detail * detail;
        let rows = ((PLAYER_TOP - PLAYER_BOTTOM) * scale) as usize / detail * detail;
        let mut canvas = Canvas::new(columns, rows);
        let screen = screen_matrix([columns as f32 * 0.5, PLAYER_TOP * scale], scale);
        let view = mul_mat(&screen, &view_matrix());
        for (part, pose) in player.parts.iter().zip(&poses) {
            let range = part.first as usize..(part.first + part.count) as usize;
            canvas.draw(
                &player.vertices[range],
                &mul_mat(&view, pose),
                Some(&player.texture),
                PLAYER_LIT,
                1.0,
            );
        }
        let image = rgba_to_render_image(canvas.into_image(detail));
        self.retire_player();
        self.player_frame = Some(PlayerFrame { image, at: now });
        busy
    }

    pub fn paint(&self, bounds: Bounds<Pixels>, navbar_h: f32, window: &mut Window) {
        if !self.is_active() {
            return;
        }
        let bottom = f32::from(bounds.bottom());
        let left = f32::from(bounds.left());
        let clip = Bounds::new(
            point(bounds.left(), bounds.top() + px(navbar_h)),
            size(
                (bounds.size.width - px(self.inset)).max(px(0.0)),
                (bounds.size.height - px(navbar_h)).max(px(0.0)),
            ),
        );
        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            for placed in &self.placed {
                if let Some(sprite) = self.sprites.get(&placed.key) {
                    let center = placed.y - MIRROR_DROP * placed.size;
                    let area = block_area(left + placed.x, bottom - center, placed.size);
                    paint(window, area, &sprite.mirror);
                }
            }
            for placed in &self.placed {
                if let Some(sprite) = self.sprites.get(&placed.key) {
                    let area = block_area(left + placed.x, bottom - placed.y, placed.size);
                    paint(window, area, &sprite.body);
                }
            }
            if let Some(frame) = &self.player_frame {
                let [x, y, unit] = self.player_anchor;
                let area = Bounds::new(
                    point(
                        px(left + x - PLAYER_HALF_WIDTH * unit),
                        px(bottom - y - PLAYER_TOP * unit),
                    ),
                    size(
                        px(PLAYER_HALF_WIDTH * 2.0 * unit),
                        px((PLAYER_TOP - PLAYER_BOTTOM) * unit),
                    ),
                );
                paint(window, area, &frame.image);
            }
        });
    }

    fn retire(&mut self, sprite: Option<Sprite>) {
        if let Some(sprite) = sprite {
            self.retired.extend([sprite.body, sprite.mirror]);
        }
    }

    fn retire_player(&mut self) {
        self.retired
            .extend(self.player_frame.take().map(|frame| frame.image));
    }

    fn faces_for(&self, block: &BlockDef) -> Option<&Faces> {
        self.faces
            .get(&block.id)
            .or_else(|| block.base.as_deref().and_then(|b| self.faces.get(b)))
    }
}

fn block_canvas(pixels: f32, detail: usize) -> (Canvas, Mat4) {
    let scale = pixels * detail as f32;
    let columns = (HALF_WIDTH * 2.0 * pixels).round() as usize * detail;
    let rows = (HALF_HEIGHT * 2.0 * pixels).round() as usize * detail;
    let center = [columns as f32 * 0.5, rows as f32 * 0.5];
    let view = mul_mat(&screen_matrix(center, scale), &view_matrix());
    (Canvas::new(columns, rows), view)
}

fn mirror_canvas(pixels: f32) -> (Canvas, Mat4) {
    let (canvas, _) = block_canvas(pixels, 1);
    let center = [
        canvas.width as f32 * 0.5,
        canvas.height as f32 * 0.5 - MIRROR_DROP * pixels,
    ];
    let view = mul_mat(&screen_matrix(center, pixels), &view_matrix());
    let flipped = mul_mat(&view, &flip_y_down());
    (canvas, flipped)
}

fn block_area(x: f32, y: f32, unit: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(px(x - HALF_WIDTH * unit), px(y - HALF_HEIGHT * unit)),
        size(px(HALF_WIDTH * 2.0 * unit), px(HALF_HEIGHT * 2.0 * unit)),
    )
}

fn paint(window: &mut Window, area: Bounds<Pixels>, image: &Arc<RenderImage>) {
    let columns = image.size(0).width.0.max(1) as f32;
    let texel = f32::from(area.size.width) / columns;
    let bounds = area.inset(px(texel.max(1.0)));
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        let _ = window.paint_image(area, area, Corners::default(), image.clone(), 0, false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::blocks::grass_block;

    fn faces() -> BlockFacesRgba {
        let solid = |c| RgbaImage::from_pixel(16, 16, image::Rgba([c, c, c, 255]));
        BlockFacesRgba {
            top: solid(200),
            front: solid(150),
            right: solid(100),
            status: None,
            sign: None,
            sign_edge: None,
            sign_side: None,
        }
    }

    #[test]
    fn selected_block_and_player_are_rendered_and_old_images_released() {
        let mut scene = SceneEngine::new();
        let block = grass_block();
        scene.set_blocks(vec![block.clone()], 0, true);
        scene.upload_block(block.id, &faces(), false);
        let skin = RgbaImage::from_pixel(64, 64, image::Rgba([90, 90, 90, 255]));
        scene.upload_skin("test".into(), false, &skin);
        assert_ne!(scene.advance(1200.0, 700.0, 1.0), Motion::Still);
        assert_eq!(scene.sprites.len(), 1);
        assert!(scene.player_frame.is_some());

        scene.set_visible(false, false);
        assert_eq!(scene.advance(1200.0, 700.0, 1.0), Motion::Still);
        assert_eq!(scene.take_retired().len(), 1);
    }

    #[test]
    fn ghosts_appear_on_both_sides_of_the_instances() {
        let mut scene = SceneEngine::new();
        let block = grass_block();
        scene.set_blocks(vec![block.clone()], 0, true);
        scene.upload_block(block.id, &faces(), false);
        scene.show_ghosts(true);
        assert_eq!(scene.advance(1200.0, 700.0, 1.0), Motion::Busy);
        assert_eq!(scene.placed.len(), 3);
        scene.advance(1200.0, 700.0, 1.0);
        assert_eq!(scene.sprites.len(), 3);
    }
}
