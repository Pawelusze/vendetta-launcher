use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cobble_core::runner::TaskState;
use gpui::{
    AppContext, Context, Entity, Focusable, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Render, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px,
};

use crate::anim;
use crate::features::home::action_bar::ActionBarCache;
use crate::features::home::island::IslandView;
use crate::features::instance::drawer::InstanceDrawerView;
use crate::features::instance::menu::{InstanceMenuState, render_instance_menu};
use crate::i18n::tr;
use crate::render::blocks::{BlockDef, BlockStatus, block_for, grass_block};
use crate::render::pixelfont::{PixelColor, PixelFont};
use crate::render::scene_model::{FLOOR, FOOTER, placement, stage_unit};
use crate::render::surface::GlassFrameBus;
use crate::render::textures::{
    BlockFacesRgba, SkinSpec, compose_block, fetch_skin_rgba, load_cracks, skin_of,
};
use crate::runtime::CoreBridge;
use crate::state::store::AppStore;
use crate::state::ui::View;
use crate::theme;
use crate::ui::text_input::{TextInput, TextInputEvent};

// Decode local surfaces while GPUI creates the window and Metal pipelines.
// Never wait for the network, pack artwork or sign lettering on the UI thread.
pub struct StartupScene {
    faces: std::sync::mpsc::Receiver<(String, BlockFacesRgba)>,
    skins: std::sync::mpsc::Receiver<(SkinSpec, image::RgbaImage)>,
}

pub fn preload_scene(bridge: &CoreBridge) -> StartupScene {
    let (face_tx, faces) = std::sync::mpsc::channel();
    let (skin_tx, skins) = std::sync::mpsc::channel();
    let snapshot = bridge.core.snapshot();
    let active = snapshot
        .accounts
        .entries
        .iter()
        .find(|a| Some(&a.id) == snapshot.accounts.active.as_ref());
    let skin = skin_of(active);
    let fallback = skin.url.is_some().then(|| skin_of(None));
    for spec in std::iter::once(skin).chain(fallback) {
        let core = bridge.core.clone();
        let tx = skin_tx.clone();
        bridge.runtime.spawn(async move {
            if let Some(img) = fetch_skin_rgba(&core, &spec).await {
                let _ = tx.send((spec, img));
            }
        });
    }
    let center = snapshot
        .instances
        .iter()
        .position(|i| Some(&i.id) == snapshot.selected_instance.as_ref())
        .unwrap_or(0);
    let mut blocks: Vec<_> = snapshot
        .instances
        .iter()
        .enumerate()
        .filter(|(index, _)| index.abs_diff(center) <= 3)
        .map(|(_, inst)| block_for(inst, None))
        .collect();
    if blocks.is_empty() {
        blocks.push(grass_block());
    }
    for mut block in blocks {
        block.icon = None;
        block.sign = None;
        let core = bridge.core.clone();
        let tx = face_tx.clone();
        bridge.runtime.spawn(async move {
            if let Some(data) = compose_block(&core, None, &block).await {
                let _ = tx.send((block.id, data));
            }
        });
    }
    StartupScene { faces, skins }
}

const WHEEL_STEP_MS: u128 = 170;
const SETTINGS_WIDTH: f32 = 440.0;
const PANEL_MARGIN: f32 = 12.0;
const ISLAND_SIDES: f32 = 480.0;
const DRAWER_MIN: f32 = 450.0;
const DRAWER_MAX: f32 = 480.0;
const DRAWER_SHARE: f32 = 0.44;
const SLOT_SLIDE_MS: f32 = 380.0;

pub struct StageView {
    glass: GlassFrameBus,
    island: Entity<IslandView>,
    drawer: Option<Entity<InstanceDrawerView>>,
    rename_input: Entity<TextInput>,
    renaming_id: Option<String>,
    menu: Option<InstanceMenuState>,
    hovered_id: Option<String>,
    pixel_font: Option<Arc<PixelFont>>,
    font_loading: bool,
    pending_blocks: HashSet<String>,
    pending_skin: Option<String>,
    startup_scene: Option<StartupScene>,
    cracks_loading: bool,
    action_bars: ActionBarCache,
    _bar_timer: Option<Task<()>>,
    last_selected_id: Option<String>,
    last_wheel: Option<Instant>,
    slot_from: f32,
    slot_to: f32,
    slot_anim_start: Option<Instant>,
    shift_from: f32,
    shift_to: f32,
    shift_anim_start: Option<Instant>,
}

impl StageView {
    pub fn new(startup_scene: StartupScene, cx: &mut Context<Self>) -> Self {
        let store = AppStore::of(cx);
        let island = cx.new(IslandView::new);
        let rename_input = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.max_len = Some(48);
            input.bare = true;
            input.font_family = theme::FONT_EDITORIAL;
            input.font_size = 28.0;
            input.bold = true;
            input
        });

        cx.subscribe(&rename_input, |this, _, event, cx| match event {
            TextInputEvent::Submit | TextInputEvent::Blur => this.commit_rename(cx),
            TextInputEvent::Escape => {
                this.renaming_id = None;
                cx.notify();
            }
            TextInputEvent::Change => {}
        })
        .detach();

        cx.observe(&store.ui, |_, _, cx| cx.notify()).detach();
        cx.observe(&store.settings, |_, _, cx| cx.notify()).detach();
        cx.observe(&store.accounts, |_, _, cx| cx.notify()).detach();
        cx.observe(&store.instances, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&island, |_, _, cx| cx.notify()).detach();

        let initial_idx = store.instances.read(cx).current_index() as f32;
        let mut view = Self {
            glass: store.glass,
            island,
            drawer: None,
            rename_input,
            renaming_id: None,
            menu: None,
            hovered_id: None,
            pixel_font: None,
            font_loading: false,
            pending_blocks: HashSet::new(),
            pending_skin: None,
            startup_scene: Some(startup_scene),
            cracks_loading: false,
            action_bars: ActionBarCache::default(),
            _bar_timer: None,
            last_selected_id: None,
            last_wheel: None,
            slot_from: initial_idx,
            slot_to: initial_idx,
            slot_anim_start: None,
            shift_from: 0.0,
            shift_to: 0.0,
            shift_anim_start: None,
        };
        view.ensure_pixel_font(cx);
        view
    }

    pub fn close_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.menu.take().is_some() {
            cx.notify();
            return true;
        }
        if self.renaming_id.take().is_some() {
            cx.notify();
            return true;
        }
        if AppStore::of(cx).ui.read(cx).drawer
            && let Some(ref drawer) = self.drawer
            && drawer.update(cx, |d, cx| d.close_overlays(cx))
        {
            return true;
        }
        false
    }

    pub fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.renaming_id.is_some() {
            return false;
        }
        let store = AppStore::of(cx);
        let ui_state = store.ui.read(cx);
        let setup_done = store.settings.read(cx).current.setup_done;
        let active = ui_state.view == View::Home
            && setup_done
            && !ui_state.creating
            && !ui_state.settings_open
            && !ui_state.profiles_open
            && ui_state.duplicating.is_none()
            && ui_state.incompatible.is_none();
        if !active {
            return false;
        }
        if store.ui.read(cx).drawer
            && let Some(ref drawer) = self.drawer
        {
            if drawer.update(cx, |d, cx| d.handle_key_down(event, window, cx)) {
                return true;
            }
            // Don't switch Home carousel instances behind an open drawer
            if matches!(
                event.keystroke.key.as_str(),
                "left" | "right" | "up" | "down"
            ) {
                return true;
            }
            return false;
        }
        match event.keystroke.key.as_str() {
            "right" => {
                self.move_selection(1, cx);
                true
            }
            "left" => {
                self.move_selection(-1, cx);
                true
            }
            "down" | "up" => {
                if store.instances.read(cx).selected().is_some() {
                    store.ui.update(cx, |u, cx| {
                        u.drawer = true;
                        cx.notify();
                    });
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    pub fn on_window_pointer_move(&mut self, pos_x: f32, pos_y: f32, viewport_h: f32) -> bool {
        let stage_y_from_bottom = (viewport_h - pos_y).max(0.0);
        self.glass
            .with_scene(|scene| {
                scene.set_pointer_stage(pos_x, stage_y_from_bottom);
                scene.is_active()
            })
            .unwrap_or(false)
    }

    fn move_selection(&mut self, step: isize, cx: &mut Context<Self>) {
        let store = AppStore::of(cx);
        let next_id = {
            let insts = store.instances.read(cx);
            if insts.list.is_empty() {
                return;
            }
            let cur = insts.current_index() as isize;
            let next = (cur + step).clamp(0, insts.list.len() as isize - 1) as usize;
            insts.list.get(next).map(|i| i.id.clone())
        };
        if let Some(id) = next_id {
            store.instances.update(cx, |s, cx| s.select(id, cx));
        }
    }

    fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = AppStore::of(cx);
        let selected = store.instances.read(cx).selected().cloned();
        let Some(inst) = selected else {
            return;
        };
        store.ui.update(cx, |u, cx| {
            u.drawer = false;
            cx.notify();
        });
        self.renaming_id = Some(inst.id);
        let name = inst.name;
        self.rename_input
            .update(cx, |input, cx| input.set_value(name, true, cx));
        self.rename_input.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.renaming_id.take() else {
            return;
        };
        let store = AppStore::of(cx);
        let draft = self.rename_input.read(cx).value.trim().to_owned();
        let current_name = store
            .instances
            .read(cx)
            .list
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.name.clone());
        if !draft.is_empty() && current_name.as_deref() != Some(draft.as_str()) {
            store.instances.update(cx, |s, cx| s.rename(id, draft, cx));
        }
        cx.notify();
    }

    fn ensure_pixel_font(&mut self, cx: &mut Context<Self>) {
        if self.pixel_font.is_some() || self.font_loading {
            return;
        }
        self.font_loading = true;
        let bridge = AppStore::of(cx).bridge;
        cx.spawn(async move |this, cx| {
            let core = bridge.core.clone();
            let loaded = bridge
                .runtime
                .spawn(async move { PixelFont::load(&core).await })
                .await
                .ok()
                .flatten();
            let _ = this.update(cx, |view, cx| {
                view.font_loading = false;
                view.pixel_font = loaded;
                // Keep old surfaces visible until their replacements are uploaded.
                cx.notify();
            });
        })
        .detach();
    }

    fn sync_scene(&mut self, stage_w: f32, cx: &mut Context<Self>) -> (f32, f32, f32) {
        let store = AppStore::of(cx);
        let ui_state = store.ui.read(cx);
        let setup_done = store.settings.read(cx).current.setup_done;
        let visible = ui_state.view == View::Home && setup_done;
        let receded = ui_state.creating;

        let insts = store.instances.read(cx);
        let selected = insts.selected().cloned();
        let current = insts.current_index();
        let items_empty = insts.list.is_empty();
        let blocks: Vec<BlockDef> = if items_empty {
            vec![grass_block()]
        } else {
            insts
                .list
                .iter()
                .map(|inst| {
                    let st = match insts.task_of(&inst.id) {
                        TaskState::Running { .. } => Some(BlockStatus::Running),
                        TaskState::Failed { .. } => Some(BlockStatus::Crashed),
                        _ => None,
                    };
                    block_for(inst, st)
                })
                .collect()
        };
        let progress = selected.as_ref().and_then(|s| insts.progress_of(&s.id));

        let drawer_open = ui_state.drawer && selected.is_some();
        let drawer_w = (stage_w * DRAWER_SHARE).clamp(DRAWER_MIN, DRAWER_MAX);
        let panel_w = if drawer_open {
            drawer_w
        } else if ui_state.settings_open {
            SETTINGS_WIDTH.min(stage_w - PANEL_MARGIN * 2.0)
        } else {
            0.0
        };
        let shift_target = -panel_w * 0.5;
        let inset = if panel_w > 0.0 {
            panel_w + PANEL_MARGIN
        } else {
            0.0
        };

        let sel_id = selected.as_ref().map(|s| s.id.clone());
        let first_sync = self.last_selected_id.is_none();
        let switched = self.last_selected_id.is_some() && self.last_selected_id != sel_id;
        self.last_selected_id = sel_id;

        if (self.slot_to - current as f32).abs() > 0.001 {
            let now = Instant::now();
            self.slot_from = self.animated_slot(now);
            self.slot_to = current as f32;
            self.slot_anim_start = if first_sync || anim::reduced_motion() {
                self.slot_from = self.slot_to;
                None
            } else {
                Some(now)
            };
        }

        if (self.shift_to - shift_target).abs() > 0.5 {
            let now = Instant::now();
            self.shift_from = self.animated_shift(now);
            self.shift_to = shift_target;
            self.shift_anim_start = if anim::reduced_motion() {
                self.shift_from = self.shift_to;
                None
            } else {
                Some(now)
            };
        }

        let skin = skin_of(store.accounts.read(cx).active());
        let startup = self.startup_scene.take();
        let missing = self
            .glass
            .with_scene(|scene| {
                scene.set_visible(visible, receded);
                scene.set_blocks(blocks, current, first_sync);
                if let Some(startup) = startup {
                    for (id, faces) in startup.faces.try_iter() {
                        scene.upload_block(id, &faces, !items_empty);
                    }
                    let ready = startup
                        .skins
                        .try_iter()
                        .filter(|(spec, _)| spec.key == skin.key || spec.key == skin_of(None).key)
                        .max_by_key(|(spec, _)| spec.key == skin.key);
                    if let Some((spec, rgba)) = ready {
                        scene.upload_skin(spec.key, spec.slim, &rgba);
                    }
                }
                if switched {
                    scene.hop();
                }
                scene.show_ghosts(!items_empty);
                scene.set_progress(progress);
                scene.set_panel_layout(shift_target, inset);
                scene.missing_block_ids(!self.font_loading)
            })
            .unwrap_or_default();

        // Load missing block faces asynchronously on Tokio runtime.
        for block in missing {
            if !self.pending_blocks.insert(block.id.clone()) {
                continue;
            }
            let bridge = store.bridge.clone();
            let font = self.pixel_font.clone();
            let needs_lettering = self.font_loading && block.sign.is_some();
            let glass = self.glass.clone();
            let block_id = block.id.clone();
            cx.spawn(async move |this, cx| {
                let core = bridge.core.clone();
                let composed = bridge
                    .runtime
                    .spawn(async move { compose_block(&core, font.as_deref(), &block).await })
                    .await
                    .ok()
                    .flatten();
                let _ = this.update(cx, |view, cx| {
                    view.pending_blocks.remove(&block_id);
                    if let Some(faces) = composed {
                        glass.with_scene(|scene| {
                            scene.upload_block(block_id, &faces, needs_lettering)
                        });
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        // Load crack textures once if downloading.
        let need_cracks = progress.is_some()
            && !self.cracks_loading
            && self.glass.with_scene(|s| !s.has_cracks()).unwrap_or(false);
        if need_cracks {
            self.cracks_loading = true;
            let bridge = store.bridge.clone();
            let glass = self.glass.clone();
            cx.spawn(async move |this, cx| {
                let core = bridge.core.clone();
                let imgs = bridge
                    .runtime
                    .spawn(async move { load_cracks(&core).await })
                    .await
                    .unwrap_or_default();
                let _ = this.update(cx, |view, cx| {
                    view.cracks_loading = false;
                    if !imgs.is_empty() {
                        glass.with_scene(|scene| scene.upload_cracks(&imgs));
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        // Load player 3D skin if changed.
        let skin_loaded = self
            .glass
            .with_scene(|s| s.player_skin_key() == Some(skin.key.as_str()))
            .unwrap_or(true);
        if !skin_loaded && self.pending_skin.as_deref() != Some(skin.key.as_str()) {
            self.pending_skin = Some(skin.key.clone());
            let bridge = store.bridge.clone();
            let glass = self.glass.clone();
            cx.spawn(async move |this, cx| {
                let core = bridge.core.clone();
                let spec = skin.clone();
                let img = bridge
                    .runtime
                    .spawn(async move { fetch_skin_rgba(&core, &spec).await })
                    .await
                    .ok()
                    .flatten();
                let _ = this.update(cx, |view, cx| {
                    if view.pending_skin.as_deref() != Some(skin.key.as_str()) {
                        return;
                    }
                    view.pending_skin = None;
                    if skin_of(AppStore::of(cx).accounts.read(cx).active()).key != skin.key {
                        return;
                    }
                    if let Some(rgba) = img {
                        glass.with_scene(|s| s.upload_skin(skin.key, skin.slim, &rgba));
                        cx.notify();
                    }
                });
            })
            .detach();
        }

        (panel_w, shift_target, inset)
    }

    fn animated_slot(&self, now: Instant) -> f32 {
        let Some(start) = self.slot_anim_start else {
            return self.slot_to;
        };
        let p = (now.duration_since(start).as_secs_f32() * 1000.0 / SLOT_SLIDE_MS).clamp(0.0, 1.0);
        let e = anim::STAGE_SLIDE.eval(p);
        self.slot_from + (self.slot_to - self.slot_from) * e
    }

    fn animated_shift(&self, now: Instant) -> f32 {
        let Some(start) = self.shift_anim_start else {
            return self.shift_to;
        };
        let p = (now.duration_since(start).as_secs_f32() * 1000.0 / SLOT_SLIDE_MS).clamp(0.0, 1.0);
        let e = anim::STAGE_SLIDE.eval(p);
        self.shift_from + (self.shift_to - self.shift_from) * e
    }

    fn on_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta_px = match event.delta {
            ScrollDelta::Pixels(p) => {
                if f32::from(p.x).abs() > f32::from(p.y).abs() {
                    -f32::from(p.x)
                } else {
                    -f32::from(p.y)
                }
            }
            ScrollDelta::Lines(l) => {
                if l.x.abs() > l.y.abs() {
                    -l.x * 20.0
                } else {
                    -l.y * 20.0
                }
            }
        };
        if delta_px.abs() < 4.0 {
            return;
        }
        let now = Instant::now();
        if let Some(prev) = self.last_wheel
            && now.duration_since(prev).as_millis() < WHEEL_STEP_MS
        {
            return;
        }
        self.last_wheel = Some(now);
        self.move_selection(if delta_px > 0.0 { 1 } else { -1 }, cx);
    }
}

impl Render for StageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.action_bars.release_retired(window, cx);
        let vp = window.viewport_size();
        let stage_w = f32::from(vp.width).max(1.0);
        let stage_h = (f32::from(vp.height) - theme::NAVBAR_HEIGHT).max(1.0);
        let unit = stage_unit(stage_w, stage_h);

        let (panel_w, _, _) = self.sync_scene(stage_w, cx);

        let now = Instant::now();
        let anim_slot = self.animated_slot(now);
        let anim_shift = self.animated_shift(now);
        let mut need_frame = false;
        if let Some(start) = self.slot_anim_start {
            if now.duration_since(start).as_secs_f32() * 1000.0 >= SLOT_SLIDE_MS {
                self.slot_anim_start = None;
                self.slot_from = self.slot_to;
            } else {
                need_frame = true;
            }
        }
        if let Some(start) = self.shift_anim_start {
            if now.duration_since(start).as_secs_f32() * 1000.0 >= SLOT_SLIDE_MS {
                self.shift_anim_start = None;
                self.shift_from = self.shift_to;
            } else {
                need_frame = true;
            }
        }
        if need_frame && window.is_window_active() {
            window.request_animation_frame();
        }

        let store = AppStore::of(cx);
        let lang = store.lang(cx);
        let drawer_open = store.ui.read(cx).drawer && store.instances.read(cx).selected().is_some();
        let selected_id = store.instances.read(cx).selected().map(|i| i.id.clone());
        store
            .content
            .update(cx, |c, cx| c.sync_for_drawer(selected_id, cx));

        let drawer_w = (stage_w * DRAWER_SHARE).clamp(DRAWER_MIN, DRAWER_MAX);
        if drawer_open {
            if let Some(sel) = store.instances.read(cx).selected().cloned() {
                let need_new = self
                    .drawer
                    .as_ref()
                    .is_none_or(|d| d.read(cx).instance_id != sel.id);
                if need_new {
                    self.drawer = Some(cx.new(|cx| InstanceDrawerView::new(&sel, drawer_w, cx)));
                } else if let Some(ref d) = self.drawer {
                    d.update(cx, |v, _| v.width = drawer_w);
                }
            }
        } else if let Some(sel) = store.instances.read(cx).selected() {
            if self
                .drawer
                .as_ref()
                .is_some_and(|d| d.read(cx).instance_id != sel.id)
            {
                self.drawer = None;
            }
        } else {
            self.drawer = None;
        }

        let modal_open = {
            let ui = store.ui.read(cx);
            ui.creating
                || ui.duplicating.is_some()
                || ui.crash.is_some()
                || ui.incompatible.is_some()
        };
        if modal_open {
            self.hovered_id = None;
        }
        let mut next_bar_tick: Option<u64> = None;
        let mut slot_elements = Vec::new();
        let (items_len, current, selected, visible_slots) = {
            let insts = store.instances.read(cx);
            let current = insts.current_index();
            let selected = insts.selected().cloned();
            let mut slots = Vec::new();
            if !modal_open {
                for (idx, inst) in insts.list.iter().enumerate() {
                    let offset = idx as f32 - anim_slot;
                    let spot = placement(offset);
                    if !spot.visible {
                        continue;
                    }
                    let task = insts.task_of(&inst.id);
                    let slot_progress = insts.progress_of(&inst.id);
                    slots.push((idx, spot, inst.id.clone(), task, slot_progress));
                }
            }
            (insts.list.len(), current, selected, slots)
        };
        for (idx, spot, inst_id, task, slot_progress) in visible_slots {
            let slot_w = unit * 1.5 * spot.scale;
            let slot_h = unit * 1.532 * spot.scale;
            let center_x = stage_w * 0.5 + anim_shift + unit * spot.shift;
            let left = center_x - slot_w * 0.5;
            let bottom = FLOOR;

            let slot_status = match task {
                TaskState::Running { .. } => Some(BlockStatus::Running),
                TaskState::Failed { .. } => Some(BlockStatus::Crashed),
                _ => None,
            };
            let started_at = match task {
                TaskState::Running { started_at, .. } => Some(started_at),
                _ => None,
            };

            let is_center = idx == current;
            let is_hovered = self.hovered_id.as_deref() == Some(inst_id.as_str());
            let inst_id_click = inst_id.clone();
            let inst_id_hover = inst_id.clone();
            let inst_id_menu = inst_id;

            let mut overlay_child = None;
            if let Some(st) = slot_status {
                if st == BlockStatus::Running || is_hovered {
                    let (label, color) = match st {
                        BlockStatus::Running => ("Running", PixelColor::White),
                        BlockStatus::Crashed => ("Crashed", PixelColor::Red),
                    };
                    let (bar_el, tick) = self.action_bars.render_bar(
                        self.pixel_font.as_deref(),
                        label,
                        color,
                        started_at,
                    );
                    if let Some(ms) = tick {
                        next_bar_tick = Some(next_bar_tick.map_or(ms, |cur| cur.min(ms)));
                    }
                    overlay_child = Some(
                        div()
                            .absolute()
                            .bottom(px(-36.0))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(bar_el)
                            .into_any_element(),
                    );
                }
            } else if is_center && is_hovered {
                overlay_child = Some(
                    div()
                        .absolute()
                        .bottom(px(-30.0))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .text_size(px(theme::SIZE_MD))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::text().opacity(0.9))
                        .whitespace_nowrap()
                        .child(if drawer_open {
                            tr(lang, "common.close")
                        } else {
                            tr(lang, "stage.manage")
                        })
                        .into_any_element(),
                );
            }

            let slot_el = div()
                .id(("stage-slot", idx))
                .absolute()
                .left(px(left))
                .bottom(px(bottom))
                .w(px(slot_w))
                .h(px(slot_h))
                .on_hover(cx.listener(move |this, hovering: &bool, _, cx| {
                    if *hovering {
                        this.hovered_id = Some(inst_id_hover.clone());
                    } else if this.hovered_id.as_deref() == Some(inst_id_hover.as_str()) {
                        this.hovered_id = None;
                    }
                    cx.notify();
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.renaming_id.is_some() {
                        this.commit_rename(cx);
                    }
                    if is_center {
                        AppStore::of(cx).ui.update(cx, |u, cx| {
                            u.drawer = !u.drawer;
                            cx.notify();
                        });
                    } else {
                        AppStore::of(cx)
                            .instances
                            .update(cx, |insts, cx| insts.select(inst_id_click.clone(), cx));
                    }
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if let Some(instance) = AppStore::of(cx)
                            .instances
                            .read(cx)
                            .list
                            .iter()
                            .find(|i| i.id == inst_id_menu)
                            .cloned()
                        {
                            this.menu = Some(InstanceMenuState {
                                instance,
                                position: event.position,
                                armed: false,
                            });
                            cx.notify();
                        }
                    }),
                )
                .children(overlay_child)
                .when_some(slot_progress.filter(|_| !is_center), |el, p| {
                    let track_w = slot_w * 0.64;
                    el.child(
                        div()
                            .absolute()
                            .bottom(px(-8.0))
                            .left(px(slot_w * 0.18))
                            .w(px(track_w))
                            .h(px(2.0))
                            .bg(theme::surface())
                            .child(div().h_full().w(px(track_w * p)).bg(theme::text())),
                    )
                });
            slot_elements.push(slot_el);
        }

        // Schedule next ActionBar elapsed time tick when a running instance is displayed.
        if let Some(wait_ms) = next_bar_tick {
            self._bar_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(wait_ms.max(250)))
                    .await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }));
        } else {
            self._bar_timer = None;
        }

        // Ghost "+" end slots when instances exist.
        if !modal_open && items_len > 0 {
            for (side, offset) in [
                (-1i8, -1.0 - anim_slot),
                (1i8, items_len as f32 - anim_slot),
            ] {
                let spot = placement(offset);
                if !spot.visible {
                    continue;
                }
                let slot_w = unit * 1.5 * spot.scale;
                let slot_h = unit * 1.532 * spot.scale;
                let left = stage_w * 0.5 + anim_shift + unit * spot.shift - slot_w * 0.5;
                let glass = self.glass.clone();
                let ghost = div()
                    .id(("stage-ghost", if side < 0 { 0usize } else { 1usize }))
                    .absolute()
                    .left(px(left))
                    .bottom(px(FLOOR))
                    .w(px(slot_w))
                    .h(px(slot_h))
                    .on_hover(move |hovering: &bool, _, _| {
                        glass.with_scene(|s| s.hover_ghost(if *hovering { side } else { 0 }));
                    })
                    .on_click(|_, _, cx| {
                        AppStore::of(cx).ui.update(cx, |u, cx| {
                            u.open_creating();
                            cx.notify();
                        });
                    });
                slot_elements.push(ghost);
            }
        }

        // Footer (96px tall)
        let island_room = if panel_w > 0.0 {
            stage_w - panel_w - 56.0
        } else {
            stage_w - ISLAND_SIDES
        };

        let footer = if let Some(ref sel) = selected {
            let (task, progress, busy) = {
                let insts = store.instances.read(cx);
                (
                    insts.task_of(&sel.id),
                    insts.progress_of(&sel.id),
                    insts.is_busy(&sel.id),
                )
            };
            let disabled = busy || store.accounts.read(cx).signing_in;

            let sel_play = sel.id.clone();
            let sel_cancel = sel.id.clone();
            let sel_console = sel.id.clone();

            let island_el = self.island.update(cx, |island, cx| {
                island.render_island(
                    sel,
                    &task,
                    progress,
                    island_room,
                    disabled,
                    lang,
                    move |_, cx| {
                        let s = AppStore::of(cx);
                        let started = s
                            .instances
                            .update(cx, |insts, cx| insts.play(sel_play.clone(), cx));
                        if started && s.settings.read(cx).current.open_console {
                            s.open_console(sel_play.clone(), cx);
                        }
                    },
                    move |_, cx| {
                        AppStore::of(cx).instances.read(cx).cancel(&sel_cancel, cx);
                    },
                    move |_, cx| {
                        AppStore::of(cx).open_console(sel_console.clone(), cx);
                    },
                    window,
                    cx,
                )
            });

            let renaming_this = self.renaming_id.as_deref() == Some(sel.id.as_str());
            if renaming_this {
                let rename_sz = (stage_w * 0.028).clamp(22.0, 30.0);
                self.rename_input.update(cx, |input, _| {
                    input.font_size = rename_sz;
                });
            }
            let left_col = div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .when(renaming_this && panel_w == 0.0, |el| {
                    el.child(self.rename_input.clone())
                });

            div()
                .h(px(FOOTER))
                .w_full()
                .px(px(28.0))
                .flex()
                .items_center()
                .gap(px(24.0))
                .child(left_col)
                .child(
                    div()
                        .relative()
                        .left(px(anim_shift))
                        .h(px(FOOTER))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(island_el),
                )
                .child(div().flex_1().min_w_0())
                .into_any_element()
        } else {
            div()
                .h(px(FOOTER))
                .w_full()
                .px(px(28.0))
                .flex()
                .items_center()
                .gap(px(24.0))
                .child(div().flex_1())
                .child(
                    div()
                        .id("stage-empty-new")
                        .px(px(34.0))
                        .py(px(10.0))
                        .font_family(theme::FONT_EDITORIAL)
                        .text_size(px(26.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::text())
                        .on_click(|_, _, cx| {
                            AppStore::of(cx).ui.update(cx, |u, cx| {
                                u.open_creating();
                                cx.notify();
                            });
                        })
                        .child(tr(lang, "stage.newInstance")),
                )
                .child(
                    div().flex_1().flex().justify_end().child(
                        div()
                            .id("stage-empty-pack")
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::muted())
                            .hover(|s| s.text_color(theme::text()))
                            .on_click(|_, _, cx| {
                                AppStore::of(cx).ui.update(cx, |u, cx| {
                                    u.set_view(View::Discover);
                                    cx.notify();
                                });
                            })
                            .child(tr(lang, "stage.installPack")),
                    ),
                )
                .into_any_element()
        };

        let menu_el = self.menu.as_ref().map(|menu| {
            let stage_entity = cx.entity().clone();
            let stage_arm = cx.entity().clone();
            let stage_close = cx.entity().clone();
            render_instance_menu(
                menu,
                true,
                window,
                move |window, cx| {
                    stage_entity.update(cx, |s, cx| s.start_rename(window, cx));
                },
                move |_, cx| {
                    stage_arm.update(cx, |s, cx| {
                        if let Some(ref mut m) = s.menu {
                            m.armed = true;
                            cx.notify();
                        }
                    });
                },
                move |_, cx| {
                    stage_close.update(cx, |s, cx| {
                        s.menu = None;
                        cx.notify();
                    });
                },
                cx,
            )
        });

        div()
            .id("home-stage")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::on_scroll_wheel))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.renaming_id.is_some() {
                        this.commit_rename(cx);
                    }
                    let ui = AppStore::of(cx).ui;
                    if ui.read(cx).drawer {
                        ui.update(cx, |u, cx| {
                            u.drawer = false;
                            cx.notify();
                        });
                    }
                }),
            )
            .child(div().relative().flex_1().min_h_0().children(slot_elements))
            .child(footer)
            .children(drawer_open.then(|| self.drawer.clone()).flatten())
            .children(menu_el)
    }
}
