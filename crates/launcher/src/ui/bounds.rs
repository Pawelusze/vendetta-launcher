use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Style, Window,
};

pub fn on_bounds<F: FnMut(Bounds<Pixels>) + 'static>(
    child: impl IntoElement,
    callback: F,
) -> AnyElement {
    BoundsObserver {
        child: Some(child.into_any_element()),
        callback,
    }
    .into_any_element()
}

pub fn probe_bounds(child: impl IntoElement, out: Rc<RefCell<Bounds<Pixels>>>) -> AnyElement {
    on_bounds(child, move |bounds| *out.borrow_mut() = bounds)
}

struct BoundsObserver<F> {
    child: Option<AnyElement>,
    callback: F,
}

impl<F: FnMut(Bounds<Pixels>) + 'static> Element for BoundsObserver<F> {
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
        let id = self
            .child
            .as_mut()
            .map(|c| c.request_layout(window, cx))
            .unwrap_or_else(|| window.request_layout(Style::default(), [], cx));
        (id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _req: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        (self.callback)(bounds);
        if let Some(child) = self.child.as_mut() {
            child.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _req: &mut (),
        _pre: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = self.child.as_mut() {
            child.paint(window, cx);
        }
    }
}
