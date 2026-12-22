use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;

use core_foundation::base::TCFType;
use core_video::pixel_buffer::CVPixelBuffer;
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    Pixels, Style, Window,
};

use objc2_core_foundation::CFRetained;

use crate::render::glass::{GlassEngine, GlassPanelSpec};
use crate::render::scene::SceneEngine;

fn retain_for_gpui(buffer: &CVPixelBuffer) -> CFRetained<objc2_core_video::CVPixelBuffer> {
    let raw =
        NonNull::new(buffer.as_concrete_TypeRef().cast()).expect("CVPixelBuffer is never null");
    unsafe { CFRetained::retain(raw) }
}

#[derive(Clone)]
pub struct GlassFrameBus {
    inner: Rc<RefCell<GlassBusInner>>,
}

struct GlassBusInner {
    engine: Option<GlassEngine>,
    scene: Option<SceneEngine>,
    panels: Vec<GlassPanelSpec>,
    art: &'static str,
    veil: f32,
}

impl GlassFrameBus {
    pub fn new(initial_art: &'static str, initial_veil: f32, with_scene: bool) -> Self {
        let engine = GlassEngine::new(initial_art, initial_veil);
        let scene = if with_scene {
            engine
                .as_ref()
                .and_then(|eng| SceneEngine::new(eng.device().clone()))
        } else {
            None
        };
        Self {
            inner: Rc::new(RefCell::new(GlassBusInner {
                engine,
                scene,
                panels: Vec::new(),
                art: initial_art,
                veil: initial_veil,
            })),
        }
    }

    pub fn begin_frame(&self, art: &'static str, veil: f32) {
        let mut inner = self.inner.borrow_mut();
        inner.panels.clear();
        inner.art = art;
        inner.veil = veil;
        if let Some(ref mut eng) = inner.engine {
            eng.set_art(art);
            eng.set_veil(veil);
        }
    }

    pub fn register_panel(&self, spec: GlassPanelSpec) {
        self.inner.borrow_mut().panels.push(spec);
    }

    pub fn with_scene<R>(&self, f: impl FnOnce(&mut SceneEngine) -> R) -> Option<R> {
        self.inner.borrow_mut().scene.as_mut().map(f)
    }

    pub fn set_pointer(&self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let mut inner = self.inner.borrow_mut();
        let has_panels = !inner.panels.is_empty();
        inner
            .engine
            .as_mut()
            .is_some_and(|eng| eng.set_pointer(x, y, width, height, has_panels))
    }
}

pub struct GlassBackdropElement {
    bus: GlassFrameBus,
}

pub fn glass_backdrop(bus: GlassFrameBus) -> GlassBackdropElement {
    GlassBackdropElement { bus }
}

impl Element for GlassBackdropElement {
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
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = Style {
            position: gpui::Position::Absolute,
            inset: gpui::Edges::all(gpui::px(0.0).into()),
            size: gpui::Size {
                width: gpui::relative(1.0).into(),
                height: gpui::relative(1.0).into(),
            },
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let mut inner = self.bus.inner.borrow_mut();
        let GlassBusInner {
            engine,
            scene,
            panels,
            ..
        } = &mut *inner;
        let is_main = scene.is_some();
        let active = window.is_window_active();
        let result = engine.as_mut().and_then(|eng| {
            eng.set_window_active(active);
            eng.render(
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
                window.scale_factor(),
                panels,
                scene.as_mut(),
            )
        });
        drop(inner);

        if let Some((pixel_buffer, needs_next_frame)) = result {
            window.paint_surface(bounds, retain_for_gpui(&pixel_buffer));
            if is_main {
                crate::bench::record_frame();
            }
            if needs_next_frame && (active || crate::bench::enabled()) {
                window.request_animation_frame();
            } else if is_main && crate::bench::enabled() {
                window.on_next_frame(|window, _| window.refresh());
            }
        }
    }
}

pub struct GlassPanelWrapper {
    bus: GlassFrameBus,
    panel_id: u64,
    radius: f32,
    shade: f32,
    track: bool,
    child: Option<AnyElement>,
}

pub fn glass_panel(
    bus: GlassFrameBus,
    panel_id: u64,
    radius: f32,
    shade: f32,
    track: bool,
    child: AnyElement,
) -> GlassPanelWrapper {
    GlassPanelWrapper {
        bus,
        panel_id,
        radius,
        shade,
        track,
        child: Some(child),
    }
}

impl Element for GlassPanelWrapper {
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
    ) -> (LayoutId, Self::RequestLayoutState) {
        let layout_id = self.child.as_mut().unwrap().request_layout(window, cx);
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let pointer_local = if self.track {
            let mouse = window.mouse_position();
            if bounds.contains(&mouse) {
                let cx_pos = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
                let cy_pos = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
                Some([f32::from(mouse.x) - cx_pos, f32::from(mouse.y) - cy_pos])
            } else {
                None
            }
        } else {
            None
        };
        self.bus.register_panel(GlassPanelSpec {
            id: self.panel_id,
            bounds,
            radius: self.radius,
            shade: self.shade,
            track: self.track,
            pointer_local,
        });
        self.child.as_mut().unwrap().prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _req: &mut Self::RequestLayoutState,
        _pre: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.as_mut().unwrap().paint(window, cx);
    }
}
