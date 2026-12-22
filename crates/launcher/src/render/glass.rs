use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::mem;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_video::metal_texture::{CVMetalTexture, CVMetalTextureGetTexture, CVMetalTextureKeys};
use core_video::metal_texture_cache::CVMetalTextureCache;
use core_video::pixel_buffer::{
    CVPixelBuffer, CVPixelBufferKeys, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
};
use foreign_types::ForeignTypeRef;
use gpui::{Bounds, Pixels};
use image::imageops::FilterType;
use metal::{
    CommandBuffer, CommandQueue, CompileOptions, ComputePipelineState, Device, MTLOrigin,
    MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLSize, MTLStorageMode, MTLTextureUsage,
    RenderPassDescriptor, RenderPipelineDescriptor, RenderPipelineState, Texture,
    TextureDescriptor, TextureRef,
};

use crate::anim;
use crate::assets::Assets;
use crate::render::art::background_asset;
use crate::render::scene::SceneEngine;
use crate::theme;

const SHADER_SOURCE: &str = include_str!("glass.metal");

const MAX_PANELS: usize = 12;
const MAX_RATIO: f32 = 2.0;
const FADE_MS: f32 = 520.0;
const LIGHT_STEP: f32 = 0.012;
const CACHED_LAYERS: usize = 2;
const FOCUS_Y: f32 = 0.42;
const TARGET_LUMA: f32 = 0.2;
const DEFAULT_LIGHT: [f32; 2] = [0.5, -0.87];
const GLINT_REST: f32 = 0.8;

#[repr(C)]
#[derive(Clone, Copy)]
struct GlassUniforms {
    res: [f32; 2],
    inv_res: [f32; 2],
    ratio: f32,
    blend: f32,
    veil: f32,
    count: i32,
    fit0: [f32; 4],
    fit1: [f32; 4],
    light: [f32; 2],
    _pad: [f32; 2],
    rects: [[f32; 4]; MAX_PANELS],
    params: [[f32; 4]; MAX_PANELS],
    spots: [[f32; 4]; MAX_PANELS],
}

#[derive(Clone, Debug)]
pub struct GlassPanelSpec {
    pub id: u64,
    pub bounds: Bounds<Pixels>,
    pub radius: f32,
    pub shade: f32,
    pub track: bool,
    pub pointer_local: Option<[f32; 2]>,
}

struct PanelAnim {
    hover: f32,
    aim: [f32; 2],
    spot: f32,
    last_geom: [f32; 6],
    had_pointer: bool,
}

impl PanelAnim {
    fn new(track: bool) -> Self {
        Self {
            hover: if anim::reduced_motion() { 1.0 } else { 0.0 },
            aim: [0.0, 0.0],
            spot: if track { GLINT_REST } else { 0.0 },
            last_geom: [0.0; 6],
            had_pointer: false,
        }
    }
}

struct ArtLayer {
    key: &'static str,
    art: Texture,
    soft: Texture,
    aspect: f32,
    exposure: f32,
}

struct DecodedArt {
    key: &'static str,
    w: u32,
    h: u32,
    rgba: Vec<u8>,
    tiny_w: u32,
    tiny_h: u32,
    tiny: Vec<u8>,
    exposure: f32,
}

fn decode_art_cpu(key: &'static str) -> Option<DecodedArt> {
    let path = background_asset(key);
    let file = Assets::get(path)?;
    let decoded = image::load_from_memory(&file.data).ok()?;
    let rgba = decoded.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let tiny_w = 96u32;
    let tiny_h = ((tiny_w as f32 * h as f32) / w as f32).round().max(1.0) as u32;
    let tiny = image::imageops::resize(&rgba, tiny_w, tiny_h, FilterType::Triangle);

    let luma_w = 32u32;
    let luma_h = ((luma_w as f32 * h as f32) / w as f32).round().max(1.0) as u32;
    let luma_img = image::imageops::resize(&tiny, luma_w, luma_h, FilterType::Triangle);
    let exposure = (TARGET_LUMA / mean_luma(luma_img.as_raw())).min(1.0);
    Some(DecodedArt {
        key,
        w,
        h,
        rgba: rgba.into_raw(),
        tiny_w,
        tiny_h,
        tiny: tiny.into_raw(),
        exposure,
    })
}

struct TargetSlot {
    pixel_buffer: CVPixelBuffer,
    y_cv: CVMetalTexture,
    cbcr_cv: CVMetalTexture,
}

struct RenderTargets {
    width: u64,
    height: u64,
    composite: Texture,
    slots: [TargetSlot; 2],
    next_slot: usize,
}

struct InFlightFrame {
    cmd: CommandBuffer,
    pixel_buffer: CVPixelBuffer,
}

pub struct GlassEngine {
    device: Device,
    queue: CommandQueue,
    glass_pipeline: RenderPipelineState,
    nv12_pipeline: ComputePipelineState,
    texture_cache: CVMetalTextureCache,
    targets: Option<RenderTargets>,
    layers: HashMap<&'static str, ArtLayer>,
    lru: VecDeque<&'static str>,
    previous_key: Option<&'static str>,
    current_key: Option<&'static str>,
    pending_key: Option<&'static str>,
    art_tx: Sender<DecodedArt>,
    art_rx: Receiver<DecodedArt>,
    fade_start: Option<Instant>,
    veil: f32,
    light: [f32; 2],
    panels: HashMap<u64, PanelAnim>,
    last_frame: Option<Instant>,
    last_ambient: Option<Instant>,
    window_active: bool,
    dirty: bool,
    last_presented: Option<CVPixelBuffer>,
    in_flight: Option<InFlightFrame>,
}

impl GlassEngine {
    pub fn new(initial_art: &'static str, initial_veil: f32) -> Option<Self> {
        // Overlap CPU WebP decoding of the initial 1920x1080 backdrop with Metal shader compilation.
        let decode_handle = std::thread::spawn(move || decode_art_cpu(initial_art));
        let device = Device::system_default()?;
        let queue = device.new_command_queue();
        let library = device
            .new_library_with_source(SHADER_SOURCE, &CompileOptions::new())
            .ok()?;

        let vertex_fn = library.get_function("glass_vertex", None).ok()?;
        let fragment_fn = library.get_function("glass_fragment", None).ok()?;
        let rp_desc = RenderPipelineDescriptor::new();
        rp_desc.set_vertex_function(Some(&vertex_fn));
        rp_desc.set_fragment_function(Some(&fragment_fn));
        rp_desc
            .color_attachments()
            .object_at(0)?
            .set_pixel_format(MTLPixelFormat::BGRA8Unorm);
        let glass_pipeline = device.new_render_pipeline_state(&rp_desc).ok()?;

        let nv12_fn = library.get_function("bgra_to_nv12", None).ok()?;
        let nv12_pipeline = device
            .new_compute_pipeline_state_with_function(&nv12_fn)
            .ok()?;

        let texture_cache = CVMetalTextureCache::new(None, device.clone(), None).ok()?;

        let (art_tx, art_rx) = mpsc::channel();
        let mut engine = Self {
            device,
            queue,
            glass_pipeline,
            nv12_pipeline,
            texture_cache,
            targets: None,
            layers: HashMap::new(),
            lru: VecDeque::new(),
            previous_key: None,
            current_key: None,
            pending_key: None,
            art_tx,
            art_rx,
            fade_start: None,
            veil: initial_veil,
            light: DEFAULT_LIGHT,
            panels: HashMap::new(),
            last_frame: None,
            last_ambient: None,
            window_active: true,
            dirty: true,
            last_presented: None,
            in_flight: None,
        };
        if let Ok(Some(decoded)) = decode_handle.join() {
            engine.upload_decoded_art(decoded);
            engine.activate_layer(initial_art);
        } else {
            engine.set_art(initial_art);
        }
        Some(engine)
    }

    pub fn set_art(&mut self, key: &'static str) {
        self.drain_decoded_art();
        if self.current_key == Some(key) {
            self.pending_key = None;
            return;
        }
        if self.layers.contains_key(key) {
            self.lru.retain(|k| *k != key);
            self.lru.push_back(key);
            self.activate_layer(key);
            return;
        }
        // First frame on startup decodes synchronously so frame 0 already has its backdrop.
        if self.current_key.is_none() {
            if let Some(decoded) = decode_art_cpu(key) {
                self.upload_decoded_art(decoded);
                self.activate_layer(key);
            }
            return;
        }
        if self.pending_key == Some(key) {
            return;
        }
        self.pending_key = Some(key);
        let tx = self.art_tx.clone();
        std::thread::spawn(move || {
            if let Some(decoded) = decode_art_cpu(key) {
                let _ = tx.send(decoded);
            }
        });
        self.dirty = true;
    }

    fn activate_layer(&mut self, key: &'static str) {
        let first_load = self.current_key.is_none();
        self.previous_key = if first_load || anim::reduced_motion() {
            Some(key)
        } else {
            self.current_key
        };
        self.current_key = Some(key);
        self.pending_key = None;
        self.fade_start = if first_load || anim::reduced_motion() {
            None
        } else {
            Some(Instant::now())
        };
        self.trim_layers();
        self.dirty = true;
    }

    fn upload_decoded_art(&mut self, decoded: DecodedArt) {
        let art = upload_rgba_texture(&self.device, decoded.w, decoded.h, &decoded.rgba);
        let soft = upload_rgba_texture(&self.device, decoded.tiny_w, decoded.tiny_h, &decoded.tiny);
        let key = decoded.key;
        self.layers.insert(
            key,
            ArtLayer {
                key,
                art,
                soft,
                aspect: decoded.w as f32 / decoded.h as f32,
                exposure: decoded.exposure,
            },
        );
        self.lru.retain(|k| *k != key);
        self.lru.push_back(key);
    }

    fn drain_decoded_art(&mut self) {
        while let Ok(decoded) = self.art_rx.try_recv() {
            let key = decoded.key;
            self.upload_decoded_art(decoded);
            if self.pending_key == Some(key) {
                self.activate_layer(key);
            } else {
                self.trim_layers();
            }
        }
    }

    pub fn set_veil(&mut self, veil: f32) {
        if (self.veil - veil).abs() > 1e-4 {
            self.veil = veil;
            self.dirty = true;
        }
    }

    pub fn set_pointer(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        has_panels: bool,
    ) -> bool {
        if !has_panels || width <= 0.0 || height <= 0.0 {
            return false;
        }
        let nx = DEFAULT_LIGHT[0] + (x / width - 0.5) * 0.5;
        let ny = DEFAULT_LIGHT[1] + (y / height - 0.5) * 0.5;
        if (nx - self.light[0]).hypot(ny - self.light[1]) < LIGHT_STEP {
            return false;
        }
        self.light = [nx, ny];
        self.dirty = true;
        true
    }

    pub fn set_window_active(&mut self, active: bool) {
        if self.window_active != active {
            self.window_active = active;
            if active {
                self.dirty = true;
            }
        }
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    pub fn render(
        &mut self,
        logical_w: f32,
        logical_h: f32,
        scale_factor: f32,
        frame_panels: &[GlassPanelSpec],
        mut scene: Option<&mut SceneEngine>,
    ) -> Option<(CVPixelBuffer, bool)> {
        self.drain_decoded_art();
        if logical_w < 1.0 || logical_h < 1.0 {
            return None;
        }
        // Skip GPU backdrop work completely on solid-black views (e.g. Discover) with no glass panels.
        if self.veil <= 0.001
            && frame_panels.is_empty()
            && !scene.as_ref().is_some_and(|s| s.is_active())
        {
            if let Some(prev) = self.in_flight.take() {
                prev.cmd.wait_until_completed();
            }
            self.last_frame = None;
            self.last_presented = None;
            self.targets = None;
            if self.layers.len() > 1 {
                self.previous_key = self.current_key;
                self.fade_start = None;
                self.trim_layers();
            }
            return None;
        }
        let ratio = scale_factor.clamp(1.0, MAX_RATIO);
        let target_w = (((logical_w * ratio).round() as u64).max(2) + 1) & !1;
        let target_h = (((logical_h * ratio).round() as u64).max(2) + 1) & !1;

        let resized = self
            .targets
            .as_ref()
            .is_none_or(|t| t.width != target_w || t.height != target_h);
        if resized {
            if let Some(prev) = self.in_flight.take() {
                prev.cmd.wait_until_completed();
            }
            self.targets = self.allocate_targets(target_w, target_h);
            self.last_presented = None;
            self.dirty = true;
        }

        let current_key = self.current_key?;
        let previous_key = self.previous_key.unwrap_or(current_key);

        let now = Instant::now();
        let dt_ms = self
            .last_frame
            .map(|prev| (now.duration_since(prev).as_secs_f32() * 1000.0).clamp(4.0, 50.0))
            .unwrap_or(16.667);
        let dt_scale = dt_ms / 16.667;
        let hover_rate = 1.0 - (1.0 - 0.22_f32).powf(dt_scale);

        let mut moving = false;
        let blend = match self.fade_start {
            Some(start) => {
                let elapsed = now.duration_since(start).as_secs_f32() * 1000.0;
                let p = (elapsed / FADE_MS).clamp(0.0, 1.0);
                if p < 1.0 {
                    moving = true;
                } else {
                    self.previous_key = Some(current_key);
                    self.fade_start = None;
                    self.trim_layers();
                }
                p * p * (3.0 - 2.0 * p)
            }
            None => 1.0,
        };

        // Reconcile panel animations against current frame specs without per-frame heap Vecs.
        let mut sorted_idx = [0usize; MAX_PANELS];
        let mut sorted_len = 0usize;
        for (i, p) in frame_panels.iter().enumerate() {
            if f32::from(p.bounds.size.width) > 0.0
                && f32::from(p.bounds.size.height) > 0.0
                && sorted_len < MAX_PANELS
            {
                sorted_idx[sorted_len] = i;
                sorted_len += 1;
            }
        }
        sorted_idx[..sorted_len]
            .sort_by(|&a, &b| frame_panels[b].radius.total_cmp(&frame_panels[a].radius));

        let mut active_ids = [0u64; MAX_PANELS];
        for (slot_i, &idx) in sorted_idx[..sorted_len].iter().enumerate() {
            let spec = &frame_panels[idx];
            active_ids[slot_i] = spec.id;
            if let std::collections::hash_map::Entry::Vacant(entry) = self.panels.entry(spec.id) {
                entry.insert(PanelAnim::new(spec.track));
                self.dirty = true;
            }
        }
        let prev_panel_count = self.panels.len();
        self.panels
            .retain(|id, _| active_ids[..sorted_len].contains(id));
        let mut panels_changed = self.panels.len() != prev_panel_count;
        for &idx in &sorted_idx[..sorted_len] {
            let spec = &frame_panels[idx];
            let geom = [
                f32::from(spec.bounds.origin.x),
                f32::from(spec.bounds.origin.y),
                f32::from(spec.bounds.size.width),
                f32::from(spec.bounds.size.height),
                spec.radius,
                spec.shade,
            ];
            if let Some(st) = self.panels.get(&spec.id) {
                let geom_diff = geom
                    .iter()
                    .zip(st.last_geom.iter())
                    .any(|(a, b)| (a - b).abs() > 0.05);
                let has_ptr = spec.pointer_local.is_some();
                let target_spot = if has_ptr { 1.0 } else { GLINT_REST };
                let spot_moving = spec.track && (st.spot - target_spot).abs() > 0.01;
                let hover_moving = !anim::reduced_motion() && (1.0 - st.hover) > 0.01;
                if geom_diff || has_ptr || st.had_pointer || spot_moving || hover_moving {
                    panels_changed = true;
                }
            }
        }
        if panels_changed {
            self.dirty = true;
        }

        let scene_needs = scene.as_ref().is_some_and(|s| s.needs_redraw());
        let scene_ambient = scene.as_ref().is_some_and(|s| s.is_ambient_only());
        if !self.dirty && !moving {
            if !scene_needs {
                if let Some(prev) = self.in_flight.take() {
                    prev.cmd.wait_until_completed();
                    self.last_presented = Some(prev.pixel_buffer);
                }
                if let Some(cached) = &self.last_presented {
                    self.last_frame = None;
                    return Some((cached.clone(), false));
                }
            } else if scene_ambient && !crate::bench::enabled() {
                if !self.window_active || anim::reduced_motion() {
                    if let Some(prev) = self.in_flight.take() {
                        prev.cmd.wait_until_completed();
                        self.last_presented = Some(prev.pixel_buffer);
                    }
                    if let Some(cached) = &self.last_presented {
                        self.last_frame = None;
                        return Some((cached.clone(), false));
                    }
                }
                // Throttle idle avatar sway to ~24 fps when nothing else is animating.
                if self
                    .last_ambient
                    .is_some_and(|t| now.duration_since(t).as_millis() < 42)
                {
                    if let Some(prev) = self.in_flight.take() {
                        prev.cmd.wait_until_completed();
                        self.last_presented = Some(prev.pixel_buffer);
                    }
                    if let Some(cached) = &self.last_presented {
                        return Some((cached.clone(), true));
                    }
                }
            }
        }

        let reduced = anim::reduced_motion();
        let mut rects = [[0.0f32; 4]; MAX_PANELS];
        let mut params = [[0.0f32; 4]; MAX_PANELS];
        let mut spots = [[0.0f32; 4]; MAX_PANELS];
        let mut count = 0usize;

        for &idx in &sorted_idx[..sorted_len] {
            let spec = &frame_panels[idx];
            let bw = f32::from(spec.bounds.size.width);
            let bh = f32::from(spec.bounds.size.height);
            let bx = f32::from(spec.bounds.origin.x);
            let by = f32::from(spec.bounds.origin.y);

            let anim_state = self
                .panels
                .entry(spec.id)
                .or_insert_with(|| PanelAnim::new(spec.track));
            if reduced {
                anim_state.hover = 1.0;
            } else {
                anim_state.hover += (1.0 - anim_state.hover) * hover_rate;
                if 1.0 - anim_state.hover > 0.01 {
                    moving = true;
                }
            }
            if spec.track && glide(anim_state, bw, bh, spec.pointer_local, dt_scale, reduced) {
                moving = true;
            }

            anim_state.last_geom = [bx, by, bw, bh, spec.radius, spec.shade];
            anim_state.had_pointer = spec.pointer_local.is_some();

            let grow = anim_state.hover * 1.5;
            rects[count] = [
                bx + bw * 0.5,
                by + bh * 0.5,
                bw * 0.5 + grow,
                bh * 0.5 + grow,
            ];
            params[count] = [anim_state.hover, spec.radius, spec.shade, 0.0];
            spots[count] = [anim_state.aim[0], anim_state.aim[1], anim_state.spot, 0.0];
            count += 1;
        }

        let prev_layer = self.layers.get(previous_key)?;
        let curr_layer = self.layers.get(current_key)?;
        let fit0 = compute_fit(logical_w, logical_h, prev_layer.aspect, prev_layer.exposure);
        let fit1 = compute_fit(logical_w, logical_h, curr_layer.aspect, curr_layer.exposure);
        let light_len = self.light[0].hypot(self.light[1]).max(1e-5);

        let uniforms = GlassUniforms {
            res: [logical_w, logical_h],
            inv_res: [1.0 / logical_w, 1.0 / logical_h],
            ratio,
            blend,
            veil: self.veil,
            count: count as i32,
            fit0,
            fit1,
            light: [self.light[0] / light_len, self.light[1] / light_len],
            _pad: [0.0, 0.0],
            rects,
            params,
            spots,
        };

        // Wait on the previous frame's GPU work (submitted ~16ms ago -> already complete) so
        // the main thread never stalls on the newly submitted command buffer during animations.
        if let Some(prev) = self.in_flight.take() {
            prev.cmd.wait_until_completed();
            self.last_presented = Some(prev.pixel_buffer);
        }

        let targets = self.targets.as_mut()?;
        let slot_idx = targets.next_slot;
        targets.next_slot = 1 - slot_idx;
        let slot = &targets.slots[slot_idx];

        let cmd = self.queue.new_command_buffer();

        // Pass 1: Glass fragment shader -> BGRA8Unorm composite
        let rp = RenderPassDescriptor::new();
        let color_att = rp.color_attachments().object_at(0)?;
        color_att.set_texture(Some(&targets.composite));
        color_att.set_load_action(metal::MTLLoadAction::DontCare);
        color_att.set_store_action(metal::MTLStoreAction::Store);
        let enc = cmd.new_render_command_encoder(rp);
        enc.set_render_pipeline_state(&self.glass_pipeline);
        enc.set_fragment_bytes(
            0,
            mem::size_of::<GlassUniforms>() as u64,
            (&uniforms as *const GlassUniforms).cast::<c_void>(),
        );
        enc.set_fragment_texture(0, Some(&prev_layer.art));
        enc.set_fragment_texture(1, Some(&prev_layer.soft));
        enc.set_fragment_texture(2, Some(&curr_layer.art));
        enc.set_fragment_texture(3, Some(&curr_layer.soft));
        enc.draw_primitives(MTLPrimitiveType::Triangle, 0, 3);
        enc.end_encoding();

        // Pass 1.5: 3D Home Stage Scene composited over Glass inside the stage rect (below navbar).
        let scene_moving = scene.as_mut().is_some_and(|s| {
            s.render_into(
                cmd,
                &targets.composite,
                logical_w,
                logical_h,
                theme::NAVBAR_HEIGHT,
                ratio,
            )
        });

        // Pass 2: BGRA8Unorm -> IOSurface NV12 CVPixelBuffer compute pass
        let y_ptr = unsafe { CVMetalTextureGetTexture(slot.y_cv.as_concrete_TypeRef()) };
        let cbcr_ptr = unsafe { CVMetalTextureGetTexture(slot.cbcr_cv.as_concrete_TypeRef()) };
        if y_ptr.is_null() || cbcr_ptr.is_null() {
            return None;
        }
        let y_tex = unsafe { TextureRef::from_ptr(y_ptr) };
        let cbcr_tex = unsafe { TextureRef::from_ptr(cbcr_ptr) };

        let comp = cmd.new_compute_command_encoder();
        comp.set_compute_pipeline_state(&self.nv12_pipeline);
        comp.set_texture(0, Some(&targets.composite));
        comp.set_texture(1, Some(y_tex));
        comp.set_texture(2, Some(cbcr_tex));
        let grid = MTLSize::new(targets.width / 2, targets.height / 2, 1);
        let tg = MTLSize::new(16, 16, 1);
        comp.dispatch_threads(grid, tg);
        comp.end_encoding();

        cmd.commit();

        let keep_going = moving
            || self.pending_key.is_some()
            || (scene_moving && (self.window_active || crate::bench::enabled()));
        self.dirty = false;
        self.last_ambient = Some(now);
        self.last_frame = if keep_going { Some(now) } else { None };

        // Pipeline 1 frame in flight during continuous animation so we don't block the main thread.
        if keep_going && let Some(ready_pb) = self.last_presented.clone() {
            self.in_flight = Some(InFlightFrame {
                cmd: cmd.to_owned(),
                pixel_buffer: slot.pixel_buffer.clone(),
            });
            return Some((ready_pb, true));
        }

        cmd.wait_until_completed();
        let pb = slot.pixel_buffer.clone();
        self.last_presented = Some(pb.clone());
        Some((pb, keep_going))
    }

    fn trim_layers(&mut self) {
        while self.lru.len() > CACHED_LAYERS {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };
            if self.current_key == Some(oldest) || self.previous_key == Some(oldest) {
                self.lru.push_back(oldest);
                if self.lru.len() <= CACHED_LAYERS + 2 {
                    break;
                }
                continue;
            }
            let _ = self.layers.remove(oldest).map(|l| l.key);
        }
    }

    fn allocate_targets(&self, width: u64, height: u64) -> Option<RenderTargets> {
        let comp_desc = TextureDescriptor::new();
        comp_desc.set_width(width);
        comp_desc.set_height(height);
        comp_desc.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
        comp_desc.set_storage_mode(MTLStorageMode::Private);
        comp_desc.set_usage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        let composite = self.device.new_texture(&comp_desc);

        let slot0 = self.allocate_slot(width as usize, height as usize)?;
        let slot1 = self.allocate_slot(width as usize, height as usize)?;

        Some(RenderTargets {
            width,
            height,
            composite,
            slots: [slot0, slot1],
            next_slot: 0,
        })
    }

    fn allocate_slot(&self, width: usize, height: usize) -> Option<TargetSlot> {
        let empty_io = CFDictionary::<CFString, CFType>::from_CFType_pairs(&[]);
        let pb_attrs = CFDictionary::<CFString, CFType>::from_CFType_pairs(&[
            (
                CFString::from(CVPixelBufferKeys::IOSurfaceProperties),
                empty_io.as_CFType(),
            ),
            (
                CFString::from(CVPixelBufferKeys::MetalCompatibility),
                CFBoolean::true_value().as_CFType(),
            ),
        ]);
        let pixel_buffer = CVPixelBuffer::new(
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange,
            width,
            height,
            Some(&pb_attrs),
        )
        .ok()?;

        let usage = (MTLTextureUsage::ShaderWrite | MTLTextureUsage::ShaderRead).bits() as i64;
        let tex_attrs = CFDictionary::<CFString, CFType>::from_CFType_pairs(&[(
            CFString::from(CVMetalTextureKeys::Usage),
            CFNumber::from(usage).as_CFType(),
        )]);

        let y_cv = self
            .texture_cache
            .create_texture_from_image(
                pixel_buffer.as_concrete_TypeRef(),
                Some(&tex_attrs),
                MTLPixelFormat::R8Unorm,
                pixel_buffer.get_width_of_plane(0),
                pixel_buffer.get_height_of_plane(0),
                0,
            )
            .ok()?;
        let cbcr_cv = self
            .texture_cache
            .create_texture_from_image(
                pixel_buffer.as_concrete_TypeRef(),
                Some(&tex_attrs),
                MTLPixelFormat::RG8Unorm,
                pixel_buffer.get_width_of_plane(1),
                pixel_buffer.get_height_of_plane(1),
                1,
            )
            .ok()?;

        Some(TargetSlot {
            pixel_buffer,
            y_cv,
            cbcr_cv,
        })
    }
}

fn compute_fit(width: f32, height: f32, aspect: f32, exposure: f32) -> [f32; 4] {
    let view = width / height;
    let x = if view > aspect { 1.0 } else { view / aspect };
    let y = if view > aspect { aspect / view } else { 1.0 };
    [x, y, (0.5 - FOCUS_Y) * (1.0 - y), exposure]
}

fn mean_luma(rgba: &[u8]) -> f32 {
    if rgba.is_empty() {
        return 0.01;
    }
    let mut total = 0.0f64;
    for px in rgba.as_chunks::<4>().0 {
        total += 0.3 * f64::from(px[0]) + 0.59 * f64::from(px[1]) + 0.11 * f64::from(px[2]);
    }
    ((total / (rgba.len() / 4) as f64 / 255.0) as f32).max(0.01)
}

fn upload_rgba_texture(device: &Device, width: u32, height: u32, pixels: &[u8]) -> Texture {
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
    let _ = MTLOrigin { x: 0, y: 0, z: 0 };
    tex
}

fn glide(
    panel: &mut PanelAnim,
    width: f32,
    height: f32,
    pointer_local: Option<[f32; 2]>,
    dt_scale: f32,
    reduced: bool,
) -> bool {
    let half_x = (width * 0.5).max(1.0);
    let half_y = (height * 0.5).max(1.0);
    let (target, spot_target, has_pointer) = match pointer_local {
        Some(pos) => (pos, 1.0, true),
        None => ([0.0, half_y], GLINT_REST, false),
    };
    if reduced {
        panel.aim = target;
        panel.spot = spot_target;
        return false;
    }
    if panel.aim[0] == 0.0 && panel.aim[1] == 0.0 {
        panel.aim = target;
    }
    let from_x = panel.aim[0] / half_x;
    let from_y = panel.aim[1] / half_y;
    let to_x = target[0] / half_x;
    let to_y = target[1] / half_y;
    let from = from_y.atan2(from_x);
    let raw_turn = to_y.atan2(to_x) - from;
    let turn = raw_turn.sin().atan2(raw_turn.cos());
    let reach = from_x.hypot(from_y);
    let reach_target = to_x.hypot(to_y);
    let base_rate = if has_pointer { 0.21_f32 } else { 0.096_f32 };
    let rate = 1.0 - (1.0 - base_rate).powf(dt_scale);
    let angle = from + turn * rate;
    let radius = reach + (reach_target - reach) * rate;
    panel.aim = [angle.cos() * radius * half_x, angle.sin() * radius * half_y];
    let spot_rate = 1.0 - (1.0 - 0.144_f32).powf(dt_scale);
    panel.spot += (spot_target - panel.spot) * spot_rate;
    turn.abs() > 0.003
        || (reach_target - reach).abs() > 0.003
        || (panel.spot - spot_target).abs() > 0.005
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::art::DEFAULT_BACKGROUND;
    use gpui::{point, px, size};

    #[test]
    fn metal_glass_pipeline_compiles_and_renders_nv12_surface() {
        let Some(mut engine) = GlassEngine::new(DEFAULT_BACKGROUND, 1.14) else {
            return;
        };
        let panels = vec![
            GlassPanelSpec {
                id: 1,
                bounds: Bounds::new(point(px(720.0), px(68.0)), size(px(460.0), px(690.0))),
                radius: 26.0,
                shade: 0.13,
                track: false,
                pointer_local: None,
            },
            GlassPanelSpec {
                id: 2,
                bounds: Bounds::new(point(px(500.0), px(690.0)), size(px(200.0), px(52.0))),
                radius: 0.0,
                shade: 1.0,
                track: true,
                pointer_local: Some([12.0, -4.0]),
            },
        ];
        let (pb, _) = engine
            .render(1200.0, 780.0, 2.0, &panels, None)
            .expect("Metal glass render should produce NV12 CVPixelBuffer");
        assert_eq!(pb.get_width(), 2400);
        assert_eq!(pb.get_height(), 1560);
        assert_eq!(
            pb.get_pixel_format(),
            kCVPixelFormatType_420YpCbCr8BiPlanarFullRange
        );

        let mut scene = SceneEngine::new(engine.device().clone())
            .expect("Metal 3D scene pipeline should compile");
        scene.set_blocks(vec![crate::render::blocks::grass_block()], 0, true);
        scene.show_ghosts(true);
        let (pb2, _) = engine
            .render(1200.0, 780.0, 2.0, &panels, Some(&mut scene))
            .expect("Combined Glass + 3D Scene render should produce NV12 CVPixelBuffer");
        assert_eq!(pb2.get_width(), 2400);
        assert_eq!(pb2.get_height(), 1560);
    }
}
