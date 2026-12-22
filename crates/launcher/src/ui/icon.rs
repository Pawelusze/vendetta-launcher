use gpui::{Canvas, Pixels, SharedString, Styled, TransformationMatrix, canvas};

pub fn icon(path: impl Into<SharedString>, size: Pixels) -> Canvas<()> {
    let path = path.into();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let color = window.text_style().color;
            let _ = window.paint_svg(
                bounds,
                path.clone(),
                None,
                TransformationMatrix::unit(),
                color,
                cx,
            );
        },
    )
    .size(size)
    .flex_none()
}

pub fn shared_icon(name: &str, scale: f32) -> Canvas<()> {
    let px_size = (7.0 * scale + 2.0).round();
    icon(format!("icons/{name}.svg"), gpui::px(px_size))
}
