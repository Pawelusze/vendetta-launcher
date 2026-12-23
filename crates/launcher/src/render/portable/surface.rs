use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, Corners, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, ParentElement, Pixels, RenderImage, Styled, Window, canvas, div,
};

use super::backdrop::Art;
use super::glass::PaneLook;
use super::scene::{Motion, SceneEngine};
use crate::render::panel_anim::{DEFAULT_LIGHT, LIGHT_STEP, PanelAnim, glide};
use crate::render::textures::rgba_to_render_image;
use crate::{anim, theme};

const FADE_MS: f32 = 520.0;
const RESIZE_SETTLE_MS: u128 = 140;

#[derive(Clone)]
pub struct GlassFrameBus {
    inner: Rc<RefCell<Inner>>,
}

#[derive(Clone, Copy, PartialEq)]
struct Wanted {
    art: &'static str,
    width: f32,
    height: f32,
    veil: f32,
}

struct Composed {
    wanted: Wanted,
    source: Option<Arc<Art>>,
    image: Option<Arc<RenderImage>>,
}

struct Panel {
    id: u64,
    bounds: Bounds<Pixels>,
    radius: f32,
    shade: f32,
    track: bool,
    pointer: Option<[f32; 2]>,
}

struct Pane {
    anim: PanelAnim,
    drawn: Option<(PaneLook, &'static str)>,
    image: Option<Arc<RenderImage>>,
}

struct Inner {
    scene: Option<SceneEngine>,
    panels: Vec<Panel>,
    panes: HashMap<u64, Pane>,
    light: [f32; 2],
    last_glass: Option<Instant>,
    art: &'static str,
    veil: f32,
    arts: HashMap<&'static str, Arc<Art>>,
    shown: Option<(Wanted, Arc<RenderImage>)>,
    previous: Option<Arc<RenderImage>>,
    fade_start: Option<Instant>,
    fade: f32,
    pending: Option<Wanted>,
    failed: Option<Wanted>,
    last_size: ([f32; 2], Instant),
    retired: Vec<Arc<RenderImage>>,
    results: (Sender<Composed>, Receiver<Composed>),
}

fn compose(wanted: Wanted, source: Option<Arc<Art>>) -> Composed {
    let source = source.or_else(|| Art::load(wanted.art).map(Arc::new));
    let image = source
        .as_ref()
        .map(|art| rgba_to_render_image(art.compose(wanted.width, wanted.height, wanted.veil)));
    Composed {
        wanted,
        source,
        image,
    }
}

impl GlassFrameBus {
    pub fn new(initial_art: &'static str, initial_veil: f32, with_scene: bool) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                scene: with_scene.then(SceneEngine::new),
                panels: Vec::new(),
                panes: HashMap::new(),
                light: DEFAULT_LIGHT,
                last_glass: None,
                art: initial_art,
                veil: initial_veil,
                arts: HashMap::new(),
                shown: None,
                previous: None,
                fade_start: None,
                fade: 1.0,
                pending: None,
                failed: None,
                last_size: ([0.0; 2], Instant::now()),
                retired: Vec::new(),
                results: mpsc::channel(),
            })),
        }
    }

    pub fn begin_frame(&self, art: &'static str, veil: f32) {
        let mut inner = self.inner.borrow_mut();
        inner.panels.clear();
        inner.art = art;
        inner.veil = veil;
    }

    pub fn with_scene<R>(&self, f: impl FnOnce(&mut SceneEngine) -> R) -> Option<R> {
        self.inner.borrow_mut().scene.as_mut().map(f)
    }

    pub fn set_pointer(&self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let mut inner = self.inner.borrow_mut();
        if inner.panels.is_empty() || width <= 0.0 || height <= 0.0 {
            return false;
        }
        let light = [
            DEFAULT_LIGHT[0] + (x / width - 0.5) * 0.5,
            DEFAULT_LIGHT[1] + (y / height - 0.5) * 0.5,
        ];
        if (light[0] - inner.light[0]).hypot(light[1] - inner.light[1]) < LIGHT_STEP {
            return false;
        }
        inner.light = light;
        true
    }
}

impl Inner {
    fn accept(&mut self, composed: Composed) {
        self.pending = None;
        let Some(image) = composed.image else {
            self.failed = Some(composed.wanted);
            return;
        };
        if let Some(source) = composed.source {
            self.arts.retain(|key, _| *key == self.art);
            self.arts.insert(composed.wanted.art, source);
        }
        if let Some((old, old_image)) = self.shown.replace((composed.wanted, image)) {
            if old.art != composed.wanted.art && !anim::reduced_motion() {
                self.retired.extend(self.previous.replace(old_image));
                self.fade_start = Some(Instant::now());
                self.fade = 0.0;
            } else {
                self.retired.push(old_image);
            }
        }
    }

    fn update_backdrop(&mut self, width: f32, height: f32) -> bool {
        while let Ok(composed) = self.results.1.try_recv() {
            self.accept(composed);
        }
        if let Some(start) = self.fade_start {
            let p = (start.elapsed().as_secs_f32() * 1000.0 / FADE_MS).clamp(0.0, 1.0);
            self.fade = p * p * (3.0 - 2.0 * p);
            if p >= 1.0 {
                self.fade_start = None;
                self.retired.extend(self.previous.take());
            }
        }
        if self.veil <= 0.001 || width < 1.0 || height < 1.0 {
            return self.pending.is_some();
        }
        if self.last_size.0 != [width, height] {
            self.last_size = ([width, height], Instant::now());
        }
        let wanted = Wanted {
            art: self.art,
            width,
            height,
            veil: self.veil,
        };
        let current = self.shown.as_ref().map(|(shown, _)| *shown);
        if current != Some(wanted) && self.failed != Some(wanted) && self.pending.is_none() {
            let source = self.arts.get(wanted.art).cloned();
            match current {
                None => self.accept(compose(wanted, source)),
                Some(shown)
                    if shown.art == wanted.art
                        && self.last_size.1.elapsed().as_millis() < RESIZE_SETTLE_MS =>
                {
                    return true;
                }
                Some(_) => {
                    self.pending = Some(wanted);
                    let sender = self.results.0.clone();
                    std::thread::spawn(move || {
                        let _ = sender.send(compose(wanted, source));
                    });
                }
            }
        }
        self.pending.is_some() || self.fade_start.is_some()
    }

    fn update_panes(&mut self, width: f32, height: f32, ratio: f32) -> bool {
        let live: Vec<u64> = self.panels.iter().map(|panel| panel.id).collect();
        for (_, pane) in self.panes.extract_if(|id, _| !live.contains(id)) {
            self.retired.extend(pane.image);
        }
        let shown = self.shown.as_ref().map(|(wanted, _)| wanted.art);
        let Some((key, art)) = shown.and_then(|key| Some((key, self.arts.get(key)?.clone())))
        else {
            return false;
        };
        if self.panels.is_empty() {
            self.last_glass = None;
            return false;
        }

        let now = Instant::now();
        let step = self
            .last_glass
            .replace(now)
            .map_or(1.0, |prev| now.duration_since(prev).as_secs_f32() * 60.0)
            .clamp(0.25, 3.0);
        let reduced = anim::reduced_motion();
        let length = self.light[0].hypot(self.light[1]).max(1e-5);
        let light = self.light.map(|v| v / length);
        let stage = art.stage(width, height);
        let mut moving = false;
        self.panels.sort_by(|a, b| b.radius.total_cmp(&a.radius));
        for panel in &self.panels {
            let size = [
                f32::from(panel.bounds.size.width),
                f32::from(panel.bounds.size.height),
            ];
            if size[0] <= 0.0 || size[1] <= 0.0 {
                continue;
            }
            let pane = self.panes.entry(panel.id).or_insert_with(|| Pane {
                anim: PanelAnim::new(panel.track),
                drawn: None,
                image: None,
            });
            let state = &mut pane.anim;
            if reduced || 1.0 - state.hover < 0.01 {
                state.hover = 1.0;
            } else {
                state.hover += (1.0 - state.hover) * (1.0 - 0.78_f32.powf(step));
                moving = true;
            }
            if panel.track {
                moving |= glide(state, size[0], size[1], panel.pointer, step, reduced);
            }
            let grow = state.hover * 1.5;
            let look = PaneLook {
                center: [
                    f32::from(panel.bounds.origin.x) + size[0] * 0.5,
                    f32::from(panel.bounds.origin.y) + size[1] * 0.5,
                ],
                half: [size[0] * 0.5 + grow, size[1] * 0.5 + grow],
                radius: panel.radius,
                shade: panel.shade,
                presence: state.hover,
                spot: [state.aim[0], state.aim[1], state.spot],
                light,
                veil: self.veil,
                ratio: ratio.clamp(1.0, 2.0),
            };
            let current = Some((look, key));
            if pane.drawn != current {
                pane.drawn = current;
                let image = rgba_to_render_image(look.render(&stage));
                self.retired.extend(pane.image.replace(image));
            }
        }
        moving
    }

    fn release(&mut self, window: &mut Window) {
        let scene = self.scene.as_mut().map(SceneEngine::take_retired);
        for image in self.retired.drain(..).chain(scene.into_iter().flatten()) {
            let _ = window.drop_image(image);
        }
    }
}

fn paint_full(window: &mut Window, bounds: Bounds<Pixels>, image: &Arc<RenderImage>) {
    let _ = window.paint_image(bounds, bounds, Corners::default(), image.clone(), 0, false);
}

pub fn glass_backdrop(bus: GlassFrameBus) -> AnyElement {
    let (fade, scene_opacity) = {
        let inner = bus.inner.borrow();
        let scene = inner.scene.as_ref().map_or(1.0, SceneEngine::opacity);
        (inner.fade, scene)
    };
    let base = bus.clone();
    let current = bus.clone();
    let scene = bus.clone();
    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let mut inner = base.inner.borrow_mut();
                    let (width, height) =
                        (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let ratio = window.scale_factor();
                    let mut animating = inner.update_backdrop(width, height);
                    animating |= inner.update_panes(width, height, ratio);
                    let visible = window.is_window_active() || crate::bench::enabled();
                    if let Some(scene) = inner.scene.as_mut() {
                        animating |=
                            match scene.advance(width, height - theme::NAVBAR_HEIGHT, ratio) {
                                Motion::Still => false,
                                Motion::Ambient => visible,
                                Motion::Busy => true,
                            };
                        crate::bench::record_frame();
                    }
                    inner.release(window);
                    if inner.veil > 0.001
                        && let Some(image) = &inner.previous
                    {
                        paint_full(window, bounds, image);
                    }
                    if animating {
                        window.request_animation_frame();
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .child(
            div().absolute().inset_0().opacity(fade).child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let inner = current.inner.borrow();
                        if inner.veil > 0.001
                            && let Some((_, image)) = &inner.shown
                        {
                            paint_full(window, bounds, image);
                        }
                    },
                )
                .size_full(),
            ),
        )
        .child(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let inner = bus.inner.borrow();
                    for panel in &inner.panels {
                        if let Some(pane) = inner.panes.get(&panel.id)
                            && let (Some((look, _)), Some(image)) = (&pane.drawn, &pane.image)
                        {
                            paint_full(window, look.area(), image);
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .child(
            div().absolute().inset_0().opacity(scene_opacity).child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        if let Some(scene) = &scene.inner.borrow().scene {
                            scene.paint(bounds, theme::NAVBAR_HEIGHT, window);
                        }
                    },
                )
                .size_full(),
            ),
        )
        .into_any_element()
}

pub struct GlassPanel {
    bus: GlassFrameBus,
    id: u64,
    radius: f32,
    shade: f32,
    track: bool,
    child: AnyElement,
}

pub fn glass_panel(
    bus: GlassFrameBus,
    id: u64,
    radius: f32,
    shade: f32,
    track: bool,
    child: AnyElement,
) -> GlassPanel {
    GlassPanel {
        bus,
        id,
        radius,
        shade,
        track,
        child,
    }
}

impl Element for GlassPanel {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let mouse = window.mouse_position();
        let center = bounds.center();
        let pointer = (self.track && bounds.contains(&mouse))
            .then(|| [f32::from(mouse.x - center.x), f32::from(mouse.y - center.y)]);
        self.bus.inner.borrow_mut().panels.push(Panel {
            id: self.id,
            bounds,
            radius: self.radius,
            shade: self.shade,
            track: self.track,
            pointer,
        });
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
