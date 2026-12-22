use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::ffi::c_void;
use std::mem;
use std::time::Instant;

use image::RgbaImage;
use metal::{
    Buffer, CommandBufferRef, CompileOptions, DepthStencilDescriptor, DepthStencilState, Device,
    MTLBlendFactor, MTLBlendOperation, MTLClearColor, MTLCompareFunction, MTLLoadAction,
    MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLResourceOptions, MTLScissorRect,
    MTLStorageMode, MTLStoreAction, MTLTextureUsage, MTLViewport, RenderPassDescriptor,
    RenderPipelineDescriptor, RenderPipelineState, Texture, TextureDescriptor,
};

use crate::anim;
use crate::render::blocks::BlockDef;
use crate::render::textures::{BlockFacesRgba, SignSide};

const SCENE_SHADER: &str = include_str!("scene.metal");

const TILT: f32 = 27.0 * PI / 180.0;
const SPIN: f32 = -42.0 * PI / 180.0;
const DEGREE: f32 = PI / 180.0;
const SHADOW_SPREAD: f32 = 0.82;
const HOP_MS: f32 = 340.0;
const HOP_HEIGHT: f32 = 0.42;
const CRACK_STAGES: usize = 10;
const RESTING_FRAME_MS: f32 = 33.0;
const SETTLED: f32 = 0.001;
const MIRROR_SCALE: f32 = 0.55;
const MIRROR_BLUR: f32 = 0.075;
const STATUS_HALF_WIDTH: f32 = 0.115;
const STATUS_DEPTH: f32 = 0.14;
const STATUS_FIRST: u64 = 24;
const STATUS_SIDES: u64 = 12;
const SIGN_HALF_WIDTH: f32 = 0.45;
const SIGN_BOTTOM: f32 = -0.185;
const SIGN_TOP: f32 = 0.265;
const SIGN_DEPTH: f32 = 0.095;
const SIGN_FRONT_FACE: u64 = 42;
const SIGN_FRONT_EDGES: u64 = 48;
const SIGN_RIGHT_FACE: u64 = 60;
const SIGN_RIGHT_EDGES: u64 = 66;
const BODY_YAW: f32 = 24.0 * DEGREE;
const HEAD_YAW: f32 = 8.0 * DEGREE;
const RECEDE_MS: f32 = 200.0;

pub const FLOOR: f32 = 74.0;
pub const FOOTER: f32 = 96.0;
pub const UNIT_MAX: f32 = 270.0;

type Mat4 = [f32; 16];

#[repr(C)]
#[derive(Clone, Copy)]
struct SceneVertex {
    pos: [f32; 3],
    uv: [f32; 2],
    shade: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SceneUniforms {
    matrix: Mat4,
    ramp_bevel: [f32; 4],
    flags: [f32; 4],
    mirror_crack: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MirrorUniforms {
    texel: [f32; 2],
    spread: f32,
    opacity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SlotPlacement {
    pub shift: f32,
    pub scale: f32,
    pub dim: f32,
    pub visible: bool,
}

pub fn placement(offset: f32) -> SlotPlacement {
    let distance = offset.abs();
    let shift = if distance < 1.0 {
        distance * 1.62
    } else {
        1.62 + (distance - 1.0) * 1.08
    };
    let size = if distance < 1.0 {
        1.0 - 0.42 * distance
    } else {
        (0.58 - (distance - 1.0) * 0.1).max(0.38)
    };
    let vanish = ((3.2 - distance) / 0.6).clamp(0.0, 1.0);
    let sign = if offset > 0.0 {
        1.0
    } else if offset < 0.0 {
        -1.0
    } else {
        0.0
    };
    SlotPlacement {
        shift: sign * shift,
        scale: size * vanish,
        dim: (1.0 - distance * 0.4).max(0.24),
        visible: vanish > 0.0,
    }
}

pub fn stage_unit(width: f32, height: f32) -> f32 {
    (width * 0.2)
        .min((height - FOOTER) * 0.235)
        .clamp(104.0, UNIT_MAX)
}

#[derive(Clone, Copy)]
struct PartRange {
    first: u64,
    count: u64,
}

struct PlayerGpu {
    key: String,
    buffer: Buffer,
    texture: Texture,
    head: PartRange,
    body: PartRange,
    arm_right: PartRange,
    arm_left: PartRange,
    leg_right: PartRange,
    leg_left: PartRange,
    arm_width: f32,
}

struct FaceGpu {
    preview: bool,
    top: Texture,
    front: Texture,
    right: Texture,
    status: Option<Texture>,
    sign: Option<Texture>,
    sign_edge: Option<Texture>,
    sign_side: Option<SignSide>,
}

struct SceneTargets {
    comp_w: u64,
    comp_h: u64,
    width: u64,
    height: u64,
    mirror_w: u64,
    mirror_h: u64,
    stage_color: Option<Texture>,
    stage_depth: Texture,
    mirror_color: Texture,
    mirror_depth: Texture,
    mirror_blur: Texture,
}

struct PlayerPose {
    anchor: Mat4,
    head: Mat4,
    stand: Mat4,
    arm_right: Mat4,
    arm_left: Mat4,
}

pub struct SceneEngine {
    device: Device,
    main_pipeline: RenderPipelineState,
    mirror_pipeline: RenderPipelineState,
    blur_pipeline: RenderPipelineState,
    blit_stage_pipeline: RenderPipelineState,
    composite_pipeline: RenderPipelineState,
    depth_rw: DepthStencilState,
    depth_ro: DepthStencilState,
    depth_none: DepthStencilState,
    cube_buf: Buffer,
    dummy_tex: Texture,
    targets: Option<SceneTargets>,
    faces: HashMap<String, FaceGpu>,
    cracks: Vec<Texture>,
    player: Option<PlayerGpu>,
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
    player_easing: bool,
    visible: bool,
    receded: bool,
    opacity: f32,
    opacity_start: Option<Instant>,
    opacity_from: f32,
    opacity_target: f32,
    mirror_dirty: bool,
    dirty: bool,
    last_frame: Option<Instant>,
    start_clock: Instant,
}

impl SceneEngine {
    pub fn new(device: Device) -> Option<Self> {
        let library = device
            .new_library_with_source(SCENE_SHADER, &CompileOptions::new())
            .ok()?;

        let scene_v = library.get_function("scene_vertex", None).ok()?;
        let scene_f = library.get_function("scene_fragment", None).ok()?;
        let mirror_v = library.get_function("mirror_vertex", None).ok()?;
        let blur_f = library.get_function("mirror_blur_fragment", None).ok()?;
        let blit_f = library.get_function("blit_fragment", None).ok()?;

        let main_pipeline = build_pipeline(&device, &scene_v, &scene_f, true, true)?;
        let mirror_pipeline = build_pipeline(&device, &scene_v, &scene_f, true, false)?;
        let blur_pipeline = build_pipeline(&device, &mirror_v, &blur_f, false, false)?;
        let blit_stage_pipeline = build_pipeline(&device, &mirror_v, &blit_f, true, true)?;
        let composite_pipeline = build_pipeline(&device, &mirror_v, &blit_f, false, true)?;

        let depth_rw = build_depth_state(&device, MTLCompareFunction::LessEqual, true);
        let depth_ro = build_depth_state(&device, MTLCompareFunction::LessEqual, false);
        let depth_none = build_depth_state(&device, MTLCompareFunction::Always, false);

        let cube_verts = cube_geometry();
        let cube_buf = device.new_buffer_with_data(
            cube_verts.as_ptr().cast::<c_void>(),
            mem::size_of_val(cube_verts.as_slice()) as u64,
            MTLResourceOptions::StorageModeShared,
        );
        let dummy_tex = upload_rgba(&device, 1, 1, &[255, 255, 255, 255]);

        Some(Self {
            device,
            main_pipeline,
            mirror_pipeline,
            blur_pipeline,
            blit_stage_pipeline,
            composite_pipeline,
            depth_rw,
            depth_ro,
            depth_none,
            cube_buf,
            dummy_tex,
            targets: None,
            faces: HashMap::new(),
            cracks: Vec::new(),
            player: None,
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
            player_easing: false,
            visible: true,
            receded: false,
            opacity: 1.0,
            opacity_start: None,
            opacity_from: 1.0,
            opacity_target: 1.0,
            mirror_dirty: true,
            dirty: true,
            last_frame: None,
            start_clock: Instant::now(),
        })
    }

    pub fn set_visible(&mut self, visible: bool, receded: bool) {
        if self.visible != visible {
            self.visible = visible;
            self.dirty = true;
            self.mirror_dirty = true;
        }
        if self.receded != receded {
            self.receded = receded;
            let next_target = if receded { 0.0 } else { 1.0 };
            if anim::reduced_motion() {
                self.opacity = next_target;
                self.opacity_target = next_target;
                self.opacity_start = None;
            } else {
                self.opacity_from = self.opacity;
                self.opacity_target = next_target;
                self.opacity_start = Some(Instant::now());
            }
            self.dirty = true;
        }
    }

    pub fn set_blocks(&mut self, blocks: Vec<BlockDef>, current: usize, instant: bool) {
        let same = self.target_index == current
            && self.blocks.len() == blocks.len()
            && self.blocks.iter().zip(&blocks).all(|(a, b)| a.id == b.id);
        if same && !instant {
            return;
        }
        self.blocks = blocks;
        self.target_index = current;
        if instant || anim::reduced_motion() {
            self.view_pos = current as f32;
        }
        self.evict_unused();
        self.mirror_dirty = true;
        self.dirty = true;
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
        self.faces.insert(
            id,
            FaceGpu {
                preview,
                top: upload_image(&self.device, &faces.top),
                front: upload_image(&self.device, &faces.front),
                right: upload_image(&self.device, &faces.right),
                status: faces.status.as_ref().map(|i| upload_image(&self.device, i)),
                sign: faces.sign.as_ref().map(|i| upload_image(&self.device, i)),
                sign_edge: faces
                    .sign_edge
                    .as_ref()
                    .map(|i| upload_image(&self.device, i)),
                sign_side: faces.sign_side,
            },
        );
        self.mirror_dirty = true;
        self.dirty = true;
    }

    pub fn has_cracks(&self) -> bool {
        self.cracks.len() == CRACK_STAGES
    }

    pub fn upload_cracks(&mut self, images: &[RgbaImage]) {
        if images.len() == CRACK_STAGES {
            self.cracks = images
                .iter()
                .map(|img| upload_image(&self.device, img))
                .collect();
            self.dirty = true;
        }
    }

    pub fn player_skin_key(&self) -> Option<&str> {
        self.player.as_ref().map(|p| p.key.as_str())
    }

    pub fn upload_skin(&mut self, key: String, slim: bool, image: &RgbaImage) {
        let (verts, parts, arm_width) = player_geometry(slim, image.height());
        let buffer = self.device.new_buffer_with_data(
            verts.as_ptr().cast::<c_void>(),
            mem::size_of_val(verts.as_slice()) as u64,
            MTLResourceOptions::StorageModeShared,
        );
        let texture = upload_image(&self.device, image);
        self.player = Some(PlayerGpu {
            key,
            buffer,
            texture,
            head: parts[0],
            body: parts[1],
            arm_right: parts[2],
            arm_left: parts[3],
            leg_right: parts[4],
            leg_left: parts[5],
            arm_width,
        });
        self.mirror_dirty = true;
        self.dirty = true;
    }

    pub fn show_ghosts(&mut self, shown: bool) {
        if self.with_ghosts != shown {
            self.with_ghosts = shown;
            self.dirty = true;
        }
    }

    pub fn hover_ghost(&mut self, side: i8) {
        if self.hovered_ghost != side {
            self.hovered_ghost = side;
            self.dirty = true;
        }
    }

    pub fn set_progress(&mut self, progress: Option<f32>) {
        if self.progress != progress {
            self.progress = progress;
            self.dirty = true;
        }
    }

    pub fn set_panel_layout(&mut self, shift: f32, inset: f32) {
        if (self.shift_target - shift).abs() > 0.1 || (self.inset - inset).abs() > 0.1 {
            self.shift_target = shift;
            self.inset = inset;
            if anim::reduced_motion() {
                self.shift = shift;
            }
            self.mirror_dirty = true;
            self.dirty = true;
        }
    }

    pub fn hop(&mut self) {
        if !anim::reduced_motion() {
            self.hop_start = Some(Instant::now());
            self.mirror_dirty = true;
            self.dirty = true;
        }
    }

    pub fn set_pointer_stage(&mut self, x: f32, y_from_bottom: f32) {
        self.pointer = Some([x, y_from_bottom]);
        self.mirror_dirty = true;
        self.dirty = true;
    }

    pub fn is_active(&self) -> bool {
        self.visible && (self.opacity > 0.002 || self.opacity_start.is_some())
    }

    pub fn needs_redraw(&self) -> bool {
        if !self.is_active() {
            return false;
        }
        if self.dirty || self.mirror_dirty || self.opacity_start.is_some() {
            return true;
        }
        !self.is_resting(Instant::now()) || self.player_easing || self.player.is_some()
    }

    pub fn is_ambient_only(&self) -> bool {
        self.is_active()
            && !self.dirty
            && !self.mirror_dirty
            && self.opacity_start.is_none()
            && self.is_resting(Instant::now())
            && !self.player_easing
            && self.player.is_some()
    }

    pub fn render_into(
        &mut self,
        cmd: &CommandBufferRef,
        composite: &Texture,
        logical_w: f32,
        logical_h: f32,
        navbar_h: f32,
        ratio: f32,
    ) -> bool {
        let now = Instant::now();
        if let Some(start) = self.opacity_start {
            let p = (now.duration_since(start).as_secs_f32() * 1000.0 / RECEDE_MS).clamp(0.0, 1.0);
            let e = anim::EASE_OUT.eval(p);
            self.opacity = self.opacity_from + (self.opacity_target - self.opacity_from) * e;
            if p >= 1.0 {
                self.opacity = self.opacity_target;
                self.opacity_start = None;
            }
        }
        if !self.visible || self.opacity <= 0.002 {
            self.dirty = false;
            self.last_frame = None;
            self.targets = None;
            return false;
        }

        let stage_logical_h = (logical_h - navbar_h).max(1.0);
        let comp_w = composite.width();
        let comp_h = composite.height();
        let stage_w_px = comp_w;
        let navbar_px = (navbar_h * ratio).round() as u64;
        let stage_h_px = comp_h.saturating_sub(navbar_px).max(2);

        let resized = self.targets.as_ref().is_none_or(|t| {
            t.comp_w != comp_w
                || t.comp_h != comp_h
                || t.width != stage_w_px
                || t.height != stage_h_px
        });
        if resized {
            self.targets = Some(allocate_targets(
                &self.device,
                comp_w,
                comp_h,
                stage_w_px,
                stage_h_px,
            ));
            self.mirror_dirty = true;
            self.dirty = true;
        }

        let waited_ms = self
            .last_frame
            .map(|prev| now.duration_since(prev).as_secs_f32() * 1000.0)
            .unwrap_or(16.667);
        let resting = self.is_resting(now);
        let elapsed = (waited_ms / 1000.0).min(0.1);
        let should_step = !resting || self.dirty || waited_ms >= RESTING_FRAME_MS;
        if should_step {
            self.last_frame = Some(now);
            if anim::reduced_motion() {
                self.view_pos = self.target_index as f32;
                self.shift = self.shift_target;
            } else {
                self.view_pos +=
                    (self.target_index as f32 - self.view_pos) * (1.0 - (-elapsed * 11.0).exp());
                self.shift += (self.shift_target - self.shift) * (1.0 - (-elapsed * 10.0).exp());
            }
        }

        let unit = stage_unit(logical_w, stage_logical_h);
        let floor = FLOOR + FOOTER;
        let projection = ortho_metal(logical_w, stage_logical_h);
        let pose = self.pose_player(now, elapsed, logical_w, stage_logical_h, unit, floor);
        let active = !self.is_resting(now) || self.player_easing;

        let direct = self.opacity >= 0.999;
        {
            let targets = self.targets.as_mut().unwrap();
            if direct {
                targets.stage_color = None;
            } else if targets.stage_color.is_none() {
                targets.stage_color = Some(make_color_tex(&self.device, comp_w, comp_h));
            }
        }
        let targets = self.targets.as_ref().unwrap();
        let reach = ((floor + unit) / stage_logical_h).clamp(0.0, 1.0);
        let visible_w =
            ((stage_w_px as f32 * (1.0 - self.inset / logical_w)).round() as u64).min(stage_w_px);

        if self.mirror_dirty || active {
            self.encode_mirror(
                cmd,
                targets,
                &projection,
                logical_w,
                unit,
                floor,
                reach,
                pose.as_ref(),
            );
            self.mirror_dirty = active;
        }

        // Main stage 3D pass: render directly onto Glass composite when opaque to avoid an
        // extra 2400x1450 intermediate target and full-screen composite pass.
        let rp = RenderPassDescriptor::new();
        let ca = rp.color_attachments().object_at(0).unwrap();
        if direct {
            ca.set_texture(Some(composite));
            ca.set_load_action(MTLLoadAction::Load);
        } else {
            ca.set_texture(targets.stage_color.as_deref());
            ca.set_load_action(MTLLoadAction::Clear);
            ca.set_clear_color(MTLClearColor::new(0.0, 0.0, 0.0, 0.0));
        }
        ca.set_store_action(MTLStoreAction::Store);
        let da = rp.depth_attachment().unwrap();
        da.set_texture(Some(&targets.stage_depth));
        da.set_load_action(MTLLoadAction::Clear);
        da.set_clear_depth(1.0);
        da.set_store_action(MTLStoreAction::DontCare);

        let enc = cmd.new_render_command_encoder(rp);
        enc.set_viewport(MTLViewport {
            originX: 0.0,
            originY: navbar_px as f64,
            width: targets.width as f64,
            height: targets.height as f64,
            znear: 0.0,
            zfar: 1.0,
        });

        // 1) Blit blurred mirror reflection (bottom reach band, clipped by visible_w).
        let reach_px = ((targets.height as f32 * reach).ceil() as u64).min(targets.height);
        if visible_w > 0 && reach_px > 0 {
            enc.set_render_pipeline_state(&self.blit_stage_pipeline);
            enc.set_depth_stencil_state(&self.depth_none);
            enc.set_scissor_rect(MTLScissorRect {
                x: 0,
                y: navbar_px + (targets.height - reach_px),
                width: visible_w,
                height: reach_px,
            });
            let blit_u = MirrorUniforms {
                texel: [0.0, 0.0],
                spread: 0.0,
                opacity: 1.0,
            };
            enc.set_fragment_bytes(
                0,
                mem::size_of::<MirrorUniforms>() as u64,
                (&blit_u as *const MirrorUniforms).cast::<c_void>(),
            );
            enc.set_fragment_texture(0, Some(&targets.mirror_blur));
            enc.draw_primitives(MTLPrimitiveType::Triangle, 0, 3);
        }

        // 2) Draw blocks, ghosts, and articulated player avatar.
        if visible_w > 0 {
            enc.set_render_pipeline_state(&self.main_pipeline);
            enc.set_scissor_rect(MTLScissorRect {
                x: 0,
                y: navbar_px,
                width: visible_w,
                height: targets.height,
            });
            enc.set_vertex_buffer(0, Some(&self.cube_buf), 0);

            if !self.blocks.is_empty() {
                let first = (self.view_pos.floor() as isize - 3).max(0) as usize;
                let last = ((self.view_pos.ceil() as isize + 3).min(self.blocks.len() as isize - 1))
                    .max(0) as usize;
                for idx in first..=last {
                    self.draw_block(
                        enc,
                        &projection,
                        &self.blocks[idx],
                        idx as f32 - self.view_pos,
                        logical_w,
                        unit,
                        floor,
                    );
                }
            }

            if self.with_ghosts {
                self.draw_ghost(
                    enc,
                    &projection,
                    -1.0 - self.view_pos,
                    self.hovered_ghost == -1,
                    logical_w,
                    unit,
                    floor,
                );
                self.draw_ghost(
                    enc,
                    &projection,
                    self.blocks.len() as f32 - self.view_pos,
                    self.hovered_ghost == 1,
                    logical_w,
                    unit,
                    floor,
                );
            }

            if let Some(ref p) = pose {
                self.draw_player(enc, &projection, p, false);
            }
        }
        enc.end_encoding();

        // 3) Only during opacity fades, composite stage_color onto full-window Glass composite.
        if !direct && let Some(ref stage_color) = targets.stage_color {
            let comp_rp = RenderPassDescriptor::new();
            let cca = comp_rp.color_attachments().object_at(0).unwrap();
            cca.set_texture(Some(composite));
            cca.set_load_action(MTLLoadAction::Load);
            cca.set_store_action(MTLStoreAction::Store);
            let cenc = cmd.new_render_command_encoder(comp_rp);
            cenc.set_viewport(MTLViewport {
                originX: 0.0,
                originY: 0.0,
                width: targets.comp_w as f64,
                height: targets.comp_h as f64,
                znear: 0.0,
                zfar: 1.0,
            });
            cenc.set_render_pipeline_state(&self.composite_pipeline);
            let comp_u = MirrorUniforms {
                texel: [0.0, 0.0],
                spread: 0.0,
                opacity: self.opacity,
            };
            cenc.set_fragment_bytes(
                0,
                mem::size_of::<MirrorUniforms>() as u64,
                (&comp_u as *const MirrorUniforms).cast::<c_void>(),
            );
            cenc.set_fragment_texture(0, Some(stage_color));
            cenc.draw_primitives(MTLPrimitiveType::Triangle, 0, 3);
            cenc.end_encoding();
        }

        self.dirty = false;
        let animating_opacity = self.opacity_start.is_some();
        let has_player_sway = pose.is_some() && !anim::reduced_motion();
        active || animating_opacity || has_player_sway
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_mirror(
        &self,
        cmd: &CommandBufferRef,
        targets: &SceneTargets,
        projection: &Mat4,
        logical_w: f32,
        unit: f32,
        floor: f32,
        reach: f32,
        pose: Option<&PlayerPose>,
    ) {
        let rp = RenderPassDescriptor::new();
        let ca = rp.color_attachments().object_at(0).unwrap();
        ca.set_texture(Some(&targets.mirror_color));
        ca.set_load_action(MTLLoadAction::Clear);
        ca.set_clear_color(MTLClearColor::new(0.0, 0.0, 0.0, 0.0));
        ca.set_store_action(MTLStoreAction::Store);
        let da = rp.depth_attachment().unwrap();
        da.set_texture(Some(&targets.mirror_depth));
        da.set_load_action(MTLLoadAction::Clear);
        da.set_clear_depth(1.0);
        da.set_store_action(MTLStoreAction::DontCare);

        let enc = cmd.new_render_command_encoder(rp);
        enc.set_viewport(MTLViewport {
            originX: 0.0,
            originY: 0.0,
            width: targets.mirror_w as f64,
            height: targets.mirror_h as f64,
            znear: 0.0,
            zfar: 1.0,
        });
        enc.set_render_pipeline_state(&self.mirror_pipeline);
        enc.set_depth_stencil_state(&self.depth_rw);
        enc.set_vertex_buffer(0, Some(&self.cube_buf), 0);

        if !self.blocks.is_empty() {
            let first = (self.view_pos.floor() as isize - 3).max(0) as usize;
            let last = ((self.view_pos.ceil() as isize + 3).min(self.blocks.len() as isize - 1))
                .max(0) as usize;
            let flip = flip_y_down();
            for idx in first..=last {
                let block = &self.blocks[idx];
                let Some(faces) = self.faces_for(block) else {
                    continue;
                };
                let (model, dim, visible) = block_model(
                    idx as f32 - self.view_pos,
                    logical_w,
                    self.shift,
                    unit,
                    floor,
                );
                if !visible {
                    continue;
                }
                let mvp = mul_mat(projection, &mul_mat(&model, &flip));
                let uniforms = SceneUniforms {
                    matrix: mvp,
                    ramp_bevel: [0.0; 4],
                    flags: [dim, 0.0, 1.0, 0.0],
                    mirror_crack: [0.5, 1.0, 0.0, 0.0],
                };
                set_scene_uniforms(enc, &uniforms);
                enc.set_fragment_texture(0, Some(&faces.front));
                enc.draw_primitives(MTLPrimitiveType::Triangle, 12, 6);
                enc.set_fragment_texture(0, Some(&faces.right));
                enc.draw_primitives(MTLPrimitiveType::Triangle, 18, 6);
                if let Some(ref st) = faces.status {
                    enc.set_fragment_texture(0, Some(st));
                    enc.draw_primitives(MTLPrimitiveType::Triangle, STATUS_FIRST + 6, STATUS_SIDES);
                }
                if let (Some(sign), Some(edge), Some(side)) =
                    (&faces.sign, &faces.sign_edge, faces.sign_side)
                {
                    let (face_start, edge_start) = match side {
                        SignSide::Front => (SIGN_FRONT_FACE, SIGN_FRONT_EDGES),
                        SignSide::Right => (SIGN_RIGHT_FACE, SIGN_RIGHT_EDGES),
                    };
                    enc.set_fragment_texture(0, Some(sign));
                    enc.draw_primitives(MTLPrimitiveType::Triangle, face_start, 6);
                    enc.set_fragment_texture(0, Some(edge));
                    enc.draw_primitives(MTLPrimitiveType::Triangle, edge_start, 12);
                }
            }
        }

        if let Some(p) = pose {
            self.draw_player(enc, projection, p, true);
        }
        enc.end_encoding();

        // 12-tap Poisson blur pass into targets.mirror_blur
        let brp = RenderPassDescriptor::new();
        let bca = brp.color_attachments().object_at(0).unwrap();
        bca.set_texture(Some(&targets.mirror_blur));
        bca.set_load_action(MTLLoadAction::Clear);
        bca.set_clear_color(MTLClearColor::new(0.0, 0.0, 0.0, 0.0));
        bca.set_store_action(MTLStoreAction::Store);
        let benc = cmd.new_render_command_encoder(brp);
        benc.set_viewport(MTLViewport {
            originX: 0.0,
            originY: 0.0,
            width: targets.mirror_w as f64,
            height: targets.mirror_h as f64,
            znear: 0.0,
            zfar: 1.0,
        });
        let reach_px = ((targets.mirror_h as f32 * reach).ceil() as u64).min(targets.mirror_h);
        if reach_px > 0 {
            benc.set_scissor_rect(MTLScissorRect {
                x: 0,
                y: targets.mirror_h - reach_px,
                width: targets.mirror_w,
                height: reach_px,
            });
            benc.set_render_pipeline_state(&self.blur_pipeline);
            let blur_u = MirrorUniforms {
                texel: [1.0 / targets.mirror_w as f32, 1.0 / targets.mirror_h as f32],
                spread: unit * MIRROR_BLUR * (targets.mirror_w as f32 / logical_w),
                opacity: 1.0,
            };
            benc.set_fragment_bytes(
                0,
                mem::size_of::<MirrorUniforms>() as u64,
                (&blur_u as *const MirrorUniforms).cast::<c_void>(),
            );
            benc.set_fragment_texture(0, Some(&targets.mirror_color));
            benc.draw_primitives(MTLPrimitiveType::Triangle, 0, 3);
        }
        benc.end_encoding();
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_block(
        &self,
        enc: &metal::RenderCommandEncoderRef,
        projection: &Mat4,
        block: &BlockDef,
        offset: f32,
        logical_w: f32,
        unit: f32,
        floor: f32,
    ) {
        let Some(faces) = self.faces_for(block) else {
            return;
        };
        let (model, dim, visible) = block_model(offset, logical_w, self.shift, unit, floor);
        if !visible {
            return;
        }
        let mvp = mul_mat(projection, &model);

        // Ground shadow
        let mut uniforms = SceneUniforms {
            matrix: mvp,
            ramp_bevel: [-0.5, 1.0, 0.66, 0.07],
            flags: [dim, 1.0, 0.0, 0.0],
            mirror_crack: [0.0; 4],
        };
        enc.set_depth_stencil_state(&self.depth_ro);
        set_scene_uniforms(enc, &uniforms);
        enc.set_fragment_texture(0, Some(&self.dummy_tex));
        enc.draw_primitives(MTLPrimitiveType::Triangle, 0, 6);

        // Main cube faces
        uniforms.flags[1] = 0.0;
        enc.set_depth_stencil_state(&self.depth_rw);
        set_scene_uniforms(enc, &uniforms);
        enc.set_fragment_texture(0, Some(&faces.top));
        enc.draw_primitives(MTLPrimitiveType::Triangle, 6, 6);
        enc.set_fragment_texture(0, Some(&faces.front));
        enc.draw_primitives(MTLPrimitiveType::Triangle, 12, 6);
        enc.set_fragment_texture(0, Some(&faces.right));
        enc.draw_primitives(MTLPrimitiveType::Triangle, 18, 6);

        if let Some(ref st) = faces.status {
            enc.set_fragment_texture(0, Some(st));
            enc.draw_primitives(MTLPrimitiveType::Triangle, STATUS_FIRST, STATUS_SIDES + 6);
        }
        if let (Some(sign), Some(edge), Some(side)) =
            (&faces.sign, &faces.sign_edge, faces.sign_side)
        {
            let (face_start, edge_start) = match side {
                SignSide::Front => (SIGN_FRONT_FACE, SIGN_FRONT_EDGES),
                SignSide::Right => (SIGN_RIGHT_FACE, SIGN_RIGHT_EDGES),
            };
            enc.set_fragment_texture(0, Some(sign));
            enc.draw_primitives(MTLPrimitiveType::Triangle, face_start, 6);
            enc.set_fragment_texture(0, Some(edge));
            enc.draw_primitives(MTLPrimitiveType::Triangle, edge_start, 12);
        }

        // Download crack overlay on selected block
        if offset.abs() < 0.5
            && let Some(p) = self.progress
            && self.cracks.len() == CRACK_STAGES
        {
            let stage = ((p * CRACK_STAGES as f32).floor() as usize).min(CRACK_STAGES - 1);
            uniforms.mirror_crack[2] = 1.0;
            enc.set_depth_stencil_state(&self.depth_ro);
            set_scene_uniforms(enc, &uniforms);
            enc.set_fragment_texture(0, Some(&self.cracks[stage]));
            enc.draw_primitives(MTLPrimitiveType::Triangle, 6, 18);
            uniforms.mirror_crack[2] = 0.0;
        }

        // Player shadow on top of central block
        if offset.abs() < 0.5 && self.player.is_some() {
            let shadow_m = mul_mat(&model, &player_shadow_offset());
            uniforms.matrix = mul_mat(projection, &shadow_m);
            uniforms.flags[1] = 1.0;
            enc.set_depth_stencil_state(&self.depth_ro);
            set_scene_uniforms(enc, &uniforms);
            enc.set_fragment_texture(0, Some(&self.dummy_tex));
            enc.draw_primitives(MTLPrimitiveType::Triangle, 0, 6);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ghost(
        &self,
        enc: &metal::RenderCommandEncoderRef,
        projection: &Mat4,
        offset: f32,
        hovered: bool,
        logical_w: f32,
        unit: f32,
        floor: f32,
    ) {
        let (model, dim, visible) = block_model(offset, logical_w, self.shift, unit, floor);
        if !visible {
            return;
        }
        enc.set_depth_stencil_state(&self.depth_ro);
        enc.set_fragment_texture(0, Some(&self.dummy_tex));
        let ghost_dim = dim.max(0.72);
        let ghost_val = if hovered { 1.8 } else { 1.0 };

        let flip_mvp = mul_mat(projection, &mul_mat(&model, &flip_y_down()));
        let u_refl = SceneUniforms {
            matrix: flip_mvp,
            ramp_bevel: [0.0; 4],
            flags: [ghost_dim, 0.0, 0.5, ghost_val],
            mirror_crack: [0.0; 4],
        };
        set_scene_uniforms(enc, &u_refl);
        enc.draw_primitives(MTLPrimitiveType::Triangle, 12, 12);

        let u_main = SceneUniforms {
            matrix: mul_mat(projection, &model),
            ramp_bevel: [0.0; 4],
            flags: [ghost_dim, 0.0, 0.0, ghost_val],
            mirror_crack: [0.0; 4],
        };
        set_scene_uniforms(enc, &u_main);
        enc.draw_primitives(MTLPrimitiveType::Triangle, 6, 18);
    }

    fn pose_player(
        &mut self,
        now: Instant,
        elapsed: f32,
        logical_w: f32,
        stage_h: f32,
        unit: f32,
        floor: f32,
    ) -> Option<PlayerPose> {
        let arm_width = self.player.as_ref()?.arm_width;
        let (anchor, _, _) = block_model(0.0, logical_w, self.shift, unit, floor);

        let head_x = logical_w * 0.5 + self.shift;
        let head_y = floor + unit * 1.8;
        let (look_x, look_y) = match self.pointer {
            Some([px, py]) => (
                ((px - head_x) / (logical_w * 0.5)).clamp(-1.0, 1.0),
                ((py - head_y) / (stage_h * 0.5)).clamp(-1.0, 1.0),
            ),
            None => (0.0, 0.0),
        };
        let target_yaw = look_x * 44.0 * DEGREE + HEAD_YAW;
        let target_pitch = -look_y * 26.0 * DEGREE;
        let target_lean = look_x * 7.0 * DEGREE;

        if anim::reduced_motion() {
            self.yaw = target_yaw;
            self.pitch = target_pitch;
            self.lean = target_lean;
            self.player_easing = false;
        } else {
            let easing = 1.0 - (-elapsed * 14.0).exp();
            self.yaw += (target_yaw - self.yaw) * easing;
            self.pitch += (target_pitch - self.pitch) * easing;
            self.lean += (target_lean - self.lean) * easing;
            self.player_easing = (target_yaw - self.yaw).abs() > 0.002
                || (target_pitch - self.pitch).abs() > 0.002
                || (target_lean - self.lean).abs() > 0.002;
        }

        let hop = match self.hop_start {
            Some(start) => {
                let p = (now.duration_since(start).as_secs_f32() * 1000.0 / HOP_MS).clamp(0.0, 1.0);
                if p >= 1.0 {
                    self.hop_start = None;
                    0.0
                } else {
                    (p * PI).sin() * HOP_HEIGHT
                }
            }
            None => 0.0,
        };
        let swing = if anim::reduced_motion() {
            0.0
        } else {
            (now.duration_since(self.start_clock).as_secs_f32() * 1000.0 / 900.0).sin()
                * 3.5
                * DEGREE
        };
        let shoulder_x = 4.0 + arm_width * 0.5;

        let stand = mul_mat(
            &mul_mat(&translate(0.0, 0.5 + hop, 0.0), &scale_mat(1.0 / 16.0)),
            &rotate_y(BODY_YAW + self.lean),
        );
        let head_rot = mul_mat(&rotate_y(self.yaw - self.lean), &rotate_x(self.pitch));
        let head = pivot(&stand, 0.0, 24.0, &head_rot);
        let arm_right = pivot(&stand, -shoulder_x, 22.0, &rotate_x(swing));
        let arm_left = pivot(&stand, shoulder_x, 22.0, &rotate_x(-swing));

        Some(PlayerPose {
            anchor,
            head,
            stand,
            arm_right,
            arm_left,
        })
    }

    fn draw_player(
        &self,
        enc: &metal::RenderCommandEncoderRef,
        projection: &Mat4,
        pose: &PlayerPose,
        mirror: bool,
    ) {
        let Some(ref player) = self.player else {
            return;
        };
        enc.set_depth_stencil_state(&self.depth_rw);
        enc.set_vertex_buffer(0, Some(&player.buffer), 0);
        enc.set_fragment_texture(0, Some(&player.texture));

        let world = if mirror {
            mul_mat(&pose.anchor, &flip_y_down())
        } else {
            pose.anchor
        };
        let parts = [
            (player.head, &pose.head),
            (player.body, &pose.stand),
            (player.arm_right, &pose.arm_right),
            (player.arm_left, &pose.arm_left),
            (player.leg_right, &pose.stand),
            (player.leg_left, &pose.stand),
        ];

        for (range, local) in parts {
            let mvp = mul_mat(projection, &mul_mat(&world, local));
            let uniforms = SceneUniforms {
                matrix: mvp,
                ramp_bevel: [0.0, 32.0, 0.78, 0.0],
                flags: [1.0, 0.0, if mirror { 1.0 } else { 0.0 }, 0.0],
                mirror_crack: if mirror {
                    [0.26, 0.26 / 32.0, 0.0, 0.0]
                } else {
                    [0.0; 4]
                },
            };
            set_scene_uniforms(enc, &uniforms);
            enc.draw_primitives(MTLPrimitiveType::Triangle, range.first, range.count);
        }
    }

    fn faces_for(&self, block: &BlockDef) -> Option<&FaceGpu> {
        self.faces
            .get(&block.id)
            .or_else(|| block.base.as_deref().and_then(|b| self.faces.get(b)))
    }

    fn evict_unused(&mut self) {
        let live: HashSet<&str> = self
            .blocks
            .iter()
            .flat_map(|b| {
                b.base
                    .as_deref()
                    .into_iter()
                    .chain(std::iter::once(b.id.as_str()))
            })
            .collect();
        self.faces.retain(|id, _| live.contains(id.as_str()));
    }

    fn is_resting(&self, now: Instant) -> bool {
        (self.target_index as f32 - self.view_pos).abs() < SETTLED
            && (self.shift_target - self.shift).abs() < SETTLED
            && self
                .hop_start
                .is_none_or(|s| now.duration_since(s).as_secs_f32() * 1000.0 > HOP_MS)
            && self.progress.is_none()
    }
}

fn set_scene_uniforms(enc: &metal::RenderCommandEncoderRef, uniforms: &SceneUniforms) {
    let ptr = (uniforms as *const SceneUniforms).cast::<c_void>();
    let len = mem::size_of::<SceneUniforms>() as u64;
    enc.set_vertex_bytes(1, len, ptr);
    enc.set_fragment_bytes(1, len, ptr);
}

fn build_pipeline(
    device: &Device,
    vert: &metal::FunctionRef,
    frag: &metal::FunctionRef,
    with_depth: bool,
    premul_blend: bool,
) -> Option<RenderPipelineState> {
    let desc = RenderPipelineDescriptor::new();
    desc.set_vertex_function(Some(vert));
    desc.set_fragment_function(Some(frag));
    let att = desc.color_attachments().object_at(0)?;
    att.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
    if premul_blend {
        att.set_blending_enabled(true);
        att.set_rgb_blend_operation(MTLBlendOperation::Add);
        att.set_alpha_blend_operation(MTLBlendOperation::Add);
        att.set_source_rgb_blend_factor(MTLBlendFactor::One);
        att.set_destination_rgb_blend_factor(MTLBlendFactor::OneMinusSourceAlpha);
        att.set_source_alpha_blend_factor(MTLBlendFactor::One);
        att.set_destination_alpha_blend_factor(MTLBlendFactor::OneMinusSourceAlpha);
    }
    if with_depth {
        desc.set_depth_attachment_pixel_format(MTLPixelFormat::Depth16Unorm);
    }
    device.new_render_pipeline_state(&desc).ok()
}

fn build_depth_state(device: &Device, func: MTLCompareFunction, write: bool) -> DepthStencilState {
    let desc = DepthStencilDescriptor::new();
    desc.set_depth_compare_function(func);
    desc.set_depth_write_enabled(write);
    device.new_depth_stencil_state(&desc)
}

fn make_color_tex(device: &Device, w: u64, h: u64) -> Texture {
    let d = TextureDescriptor::new();
    d.set_width(w);
    d.set_height(h);
    d.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
    d.set_storage_mode(MTLStorageMode::Private);
    d.set_usage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
    device.new_texture(&d)
}

fn allocate_targets(
    device: &Device,
    comp_w: u64,
    comp_h: u64,
    width: u64,
    height: u64,
) -> SceneTargets {
    let mirror_w = ((width as f32 * MIRROR_SCALE).round() as u64).max(1);
    let mirror_h = ((height as f32 * MIRROR_SCALE).round() as u64).max(1);

    // Depth attachments use Load=Clear / Store=DontCare, so Memoryless keeps them in on-chip tile SRAM (0 MB RAM).
    let depth_storage = if device.has_unified_memory() {
        MTLStorageMode::Memoryless
    } else {
        MTLStorageMode::Private
    };
    let make_depth = |w: u64, h: u64| {
        let d = TextureDescriptor::new();
        d.set_width(w);
        d.set_height(h);
        d.set_pixel_format(MTLPixelFormat::Depth16Unorm);
        d.set_storage_mode(depth_storage);
        d.set_usage(MTLTextureUsage::RenderTarget);
        device.new_texture(&d)
    };

    SceneTargets {
        comp_w,
        comp_h,
        width,
        height,
        mirror_w,
        mirror_h,
        stage_color: None,
        stage_depth: make_depth(comp_w, comp_h),
        mirror_color: make_color_tex(device, mirror_w, mirror_h),
        mirror_depth: make_depth(mirror_w, mirror_h),
        mirror_blur: make_color_tex(device, mirror_w, mirror_h),
    }
}

fn upload_image(device: &Device, img: &RgbaImage) -> Texture {
    upload_rgba(device, img.width(), img.height(), img.as_raw())
}

fn upload_rgba(device: &Device, width: u32, height: u32, pixels: &[u8]) -> Texture {
    let desc = TextureDescriptor::new();
    desc.set_width(u64::from(width));
    desc.set_height(u64::from(height));
    desc.set_pixel_format(MTLPixelFormat::RGBA8Unorm);
    desc.set_storage_mode(MTLStorageMode::Shared);
    desc.set_usage(MTLTextureUsage::ShaderRead);
    let tex = device.new_texture(&desc);
    let region = MTLRegion::new_2d(0, 0, u64::from(width), u64::from(height));
    tex.replace_region(
        region,
        0,
        pixels.as_ptr().cast::<c_void>(),
        u64::from(width) * 4,
    );
    tex
}

fn ortho_metal(width: f32, height: f32) -> Mat4 {
    // Map world z in [-8192, +8192] into Metal depth [0, 1] centered at 0.5.
    let depth = 0.5 / 8192.0;
    [
        2.0 / width,
        0.0,
        0.0,
        0.0,
        0.0,
        2.0 / height,
        0.0,
        0.0,
        0.0,
        0.0,
        -depth,
        0.0,
        -1.0,
        -1.0,
        0.5,
        1.0,
    ]
}

fn mul_mat(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [0.0f32; 16];
    for col in 0..4 {
        let b0 = b[col * 4];
        let b1 = b[col * 4 + 1];
        let b2 = b[col * 4 + 2];
        let b3 = b[col * 4 + 3];
        for row in 0..4 {
            out[col * 4 + row] = a[row] * b0 + a[4 + row] * b1 + a[8 + row] * b2 + a[12 + row] * b3;
        }
    }
    out
}

fn translate(x: f32, y: f32, z: f32) -> Mat4 {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0,
    ]
}

fn scale_mat(s: f32) -> Mat4 {
    [
        s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn rotate_x(a: f32) -> Mat4 {
    let (s, c) = a.sin_cos();
    [
        1.0, 0.0, 0.0, 0.0, 0.0, c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn rotate_y(a: f32) -> Mat4 {
    let (s, c) = a.sin_cos();
    [
        c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn flip_y_down() -> Mat4 {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 1.0,
    ]
}

fn player_shadow_offset() -> Mat4 {
    [
        0.48, 0.0, 0.0, 0.0, 0.0, 0.48, 0.0, 0.0, 0.0, 0.0, 0.48, 0.0, 0.0, 0.742, 0.0, 1.0,
    ]
}

fn view_matrix() -> Mat4 {
    mul_mat(&rotate_x(TILT), &rotate_y(SPIN))
}

fn pivot(stand: &Mat4, px: f32, py: f32, rot: &Mat4) -> Mat4 {
    mul_mat(
        &mul_mat(&mul_mat(stand, &translate(px, py, 0.0)), rot),
        &translate(-px, -py, 0.0),
    )
}

fn block_model(
    offset: f32,
    logical_w: f32,
    shift: f32,
    unit: f32,
    floor: f32,
) -> (Mat4, f32, bool) {
    let p = placement(offset);
    let size = unit * p.scale;
    let x = logical_w * 0.5 + shift + unit * p.shift;
    let cube_half_h = 0.5 * (TILT.cos() + TILT.sin() * ((-SPIN).sin() + SPIN.cos()));
    let y = floor + cube_half_h * size;
    if !p.visible {
        return ([0.0; 16], p.dim, false);
    }
    let model = mul_mat(
        &mul_mat(&translate(x, y, 0.0), &scale_mat(size)),
        &view_matrix(),
    );
    (model, p.dim, true)
}

fn push_quad(out: &mut Vec<SceneVertex>, corners: [[f32; 3]; 4], uv: [f32; 4], shade: f32) {
    let uvs = [
        [uv[0], uv[1]],
        [uv[2], uv[1]],
        [uv[2], uv[3]],
        [uv[0], uv[3]],
    ];
    for idx in [0usize, 1, 2, 0, 2, 3] {
        out.push(SceneVertex {
            pos: corners[idx],
            uv: uvs[idx],
            shade,
        });
    }
}

fn cube_geometry() -> Vec<SceneVertex> {
    let mut data = Vec::with_capacity(78);
    let h = 0.5;
    let s = SHADOW_SPREAD;
    push_quad(
        &mut data,
        [[-s, -h, -s], [s, -h, -s], [s, -h, s], [-s, -h, s]],
        [0.0, 0.0, 1.0, 1.0],
        1.0,
    );
    push_quad(
        &mut data,
        [[-h, h, -h], [h, h, -h], [h, h, h], [-h, h, h]],
        [0.0, 0.0, 1.0, 1.0],
        1.0,
    );
    push_quad(
        &mut data,
        [[-h, h, h], [h, h, h], [h, -h, h], [-h, -h, h]],
        [0.0, 0.0, 1.0, 1.0],
        0.8,
    );
    push_quad(
        &mut data,
        [[h, h, h], [h, h, -h], [h, -h, -h], [h, -h, h]],
        [0.0, 0.0, 1.0, 1.0],
        0.6,
    );

    let w = STATUS_HALF_WIDTH;
    let out = h + STATUS_DEPTH;
    push_quad(
        &mut data,
        [[h, w, -w], [out, w, -w], [out, w, w], [h, w, w]],
        [0.0, 0.0, 1.0, 1.0],
        1.0,
    );
    push_quad(
        &mut data,
        [[h, w, w], [out, w, w], [out, -w, w], [h, -w, w]],
        [0.0, 0.0, 1.0, 1.0],
        0.8,
    );
    push_quad(
        &mut data,
        [[out, w, w], [out, w, -w], [out, -w, -w], [out, -w, w]],
        [0.0, 0.0, 1.0, 1.0],
        0.6,
    );

    let sw = SIGN_HALF_WIDTH;
    let sy0 = SIGN_BOTTOM;
    let sy1 = SIGN_TOP;
    let sout = h + SIGN_DEPTH;
    push_quad(
        &mut data,
        [
            [-sw, sy1, sout],
            [sw, sy1, sout],
            [sw, sy0, sout],
            [-sw, sy0, sout],
        ],
        [0.0, 0.0, 1.0, 1.0],
        0.8,
    );
    push_quad(
        &mut data,
        [
            [-sw, sy1, h],
            [sw, sy1, h],
            [sw, sy1, sout],
            [-sw, sy1, sout],
        ],
        [0.0, 0.0, 1.0, 0.16],
        1.0,
    );
    push_quad(
        &mut data,
        [[sw, sy1, sout], [sw, sy1, h], [sw, sy0, h], [sw, sy0, sout]],
        [0.0, 0.0, 0.16, 0.5],
        0.6,
    );

    push_quad(
        &mut data,
        [
            [sout, sy1, sw],
            [sout, sy1, -sw],
            [sout, sy0, -sw],
            [sout, sy0, sw],
        ],
        [0.0, 0.0, 1.0, 1.0],
        0.6,
    );
    push_quad(
        &mut data,
        [
            [h, sy1, -sw],
            [sout, sy1, -sw],
            [sout, sy1, sw],
            [h, sy1, sw],
        ],
        [0.0, 0.0, 0.16, 1.0],
        1.0,
    );
    push_quad(
        &mut data,
        [[h, sy1, sw], [sout, sy1, sw], [sout, sy0, sw], [h, sy0, sw]],
        [0.0, 0.0, 0.16, 0.5],
        0.8,
    );
    data
}

struct BoxSpec {
    origin: [f32; 3],
    size: [f32; 3],
    uv: [f32; 2],
    inflate: f32,
    mirror: bool,
}

fn push_box(out: &mut Vec<SceneVertex>, b: BoxSpec, tex_h: f32) {
    let [w, h, d] = b.size;
    let [u, v] = b.uv;
    let x0 = b.origin[0] - b.inflate;
    let x1 = b.origin[0] + w + b.inflate;
    let y0 = b.origin[1] - b.inflate;
    let y1 = b.origin[1] + h + b.inflate;
    let z0 = b.origin[2] - b.inflate;
    let z1 = b.origin[2] + d + b.inflate;

    let rect = |left: f32, top: f32, rw: f32, rh: f32| -> [f32; 4] {
        let start = if b.mirror { left + rw } else { left } / 64.0;
        let end = if b.mirror { left } else { left + rw } / 64.0;
        [start, top / tex_h, end, (top + rh) / tex_h]
    };
    let left_strip = if b.mirror { u + d + w } else { u };
    let right_strip = if b.mirror { u } else { u + d + w };

    push_quad(
        out,
        [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]],
        rect(u + d, v + d, w, h),
        0.84,
    );
    push_quad(
        out,
        [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]],
        rect(u + 2.0 * d + w, v + d, w, h),
        0.7,
    );
    push_quad(
        out,
        [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]],
        rect(left_strip, v + d, d, h),
        0.7,
    );
    push_quad(
        out,
        [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]],
        rect(right_strip, v + d, d, h),
        0.62,
    );
    push_quad(
        out,
        [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
        rect(u + d, v, w, d),
        1.0,
    );
    push_quad(
        out,
        [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]],
        rect(u + d + w, v, w, d),
        0.5,
    );
}

fn player_geometry(slim: bool, tex_height: u32) -> (Vec<SceneVertex>, [PartRange; 6], f32) {
    let modern = tex_height >= 64;
    let th = tex_height as f32;
    let arm_w = if slim { 3.0 } else { 4.0 };
    let mut data = Vec::new();

    let mut build_part = |boxes: Vec<BoxSpec>| -> PartRange {
        let first = data.len() as u64;
        for b in boxes {
            push_box(&mut data, b, th);
        }
        PartRange {
            first,
            count: data.len() as u64 - first,
        }
    };

    let head = {
        let mut list = vec![BoxSpec {
            origin: [-4.0, 24.0, -4.0],
            size: [8.0, 8.0, 8.0],
            uv: [0.0, 0.0],
            inflate: 0.0,
            mirror: false,
        }];
        if modern {
            list.push(BoxSpec {
                origin: [-4.0, 24.0, -4.0],
                size: [8.0, 8.0, 8.0],
                uv: [32.0, 0.0],
                inflate: 0.5,
                mirror: false,
            });
        }
        build_part(list)
    };
    let body = {
        let mut list = vec![BoxSpec {
            origin: [-4.0, 12.0, -2.0],
            size: [8.0, 12.0, 4.0],
            uv: [16.0, 16.0],
            inflate: 0.0,
            mirror: false,
        }];
        if modern {
            list.push(BoxSpec {
                origin: [-4.0, 12.0, -2.0],
                size: [8.0, 12.0, 4.0],
                uv: [16.0, 32.0],
                inflate: 0.25,
                mirror: false,
            });
        }
        build_part(list)
    };
    let arm_right = {
        let mut list = vec![BoxSpec {
            origin: [-4.0 - arm_w, 12.0, -2.0],
            size: [arm_w, 12.0, 4.0],
            uv: [40.0, 16.0],
            inflate: 0.0,
            mirror: false,
        }];
        if modern {
            list.push(BoxSpec {
                origin: [-4.0 - arm_w, 12.0, -2.0],
                size: [arm_w, 12.0, 4.0],
                uv: [40.0, 32.0],
                inflate: 0.25,
                mirror: false,
            });
        }
        build_part(list)
    };
    let arm_left = build_part(if modern {
        vec![
            BoxSpec {
                origin: [4.0, 12.0, -2.0],
                size: [arm_w, 12.0, 4.0],
                uv: [32.0, 48.0],
                inflate: 0.0,
                mirror: false,
            },
            BoxSpec {
                origin: [4.0, 12.0, -2.0],
                size: [arm_w, 12.0, 4.0],
                uv: [48.0, 48.0],
                inflate: 0.25,
                mirror: false,
            },
        ]
    } else {
        vec![BoxSpec {
            origin: [4.0, 12.0, -2.0],
            size: [arm_w, 12.0, 4.0],
            uv: [40.0, 16.0],
            inflate: 0.0,
            mirror: true,
        }]
    });
    let leg_right = {
        let mut list = vec![BoxSpec {
            origin: [-4.0, 0.0, -2.0],
            size: [4.0, 12.0, 4.0],
            uv: [0.0, 16.0],
            inflate: 0.0,
            mirror: false,
        }];
        if modern {
            list.push(BoxSpec {
                origin: [-4.0, 0.0, -2.0],
                size: [4.0, 12.0, 4.0],
                uv: [0.0, 32.0],
                inflate: 0.25,
                mirror: false,
            });
        }
        build_part(list)
    };
    let leg_left = build_part(if modern {
        vec![
            BoxSpec {
                origin: [0.0, 0.0, -2.0],
                size: [4.0, 12.0, 4.0],
                uv: [16.0, 48.0],
                inflate: 0.0,
                mirror: false,
            },
            BoxSpec {
                origin: [0.0, 0.0, -2.0],
                size: [4.0, 12.0, 4.0],
                uv: [0.0, 48.0],
                inflate: 0.25,
                mirror: false,
            },
        ]
    } else {
        vec![BoxSpec {
            origin: [0.0, 0.0, -2.0],
            size: [4.0, 12.0, 4.0],
            uv: [0.0, 16.0],
            inflate: 0.0,
            mirror: true,
        }]
    });

    (
        data,
        [head, body, arm_right, arm_left, leg_right, leg_left],
        arm_w,
    )
}
