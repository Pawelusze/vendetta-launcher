use gpui::{BoxShadow, Hsla, Pixels, px, rgba};

pub const FONT_BODY: &str = "Geist";
pub const FONT_DISPLAY: &str = "Unbounded";
pub const FONT_EDITORIAL: &str = if cfg!(target_os = "macos") {
    "Helvetica Neue"
} else {
    FONT_BODY
};
pub const FONT_MONO: &str = "JetBrains Mono";

pub const NAVBAR_HEIGHT: f32 = 56.0;
pub const WINDOW_WIDTH: f32 = 1200.0;
pub const WINDOW_HEIGHT: f32 = 780.0;
pub const WINDOW_MIN_WIDTH: f32 = 1020.0;
pub const WINDOW_MIN_HEIGHT: f32 = 680.0;
pub const CONSOLE_WIDTH: f32 = 980.0;
pub const CONSOLE_HEIGHT: f32 = 640.0;
pub const CONSOLE_MIN_WIDTH: f32 = 640.0;
pub const CONSOLE_MIN_HEIGHT: f32 = 380.0;

pub const SIZE_XS: f32 = 11.0;
pub const SIZE_SM: f32 = 12.0;
pub const SIZE_MD: f32 = 13.0;
pub const SIZE_BASE: f32 = 14.0;
pub const SIZE_LG: f32 = 16.0;
pub const SIZE_XL: f32 = 20.0;
pub const SIZE_4XL: f32 = 48.0;

pub const R_XS: f32 = 4.0;
pub const R_S: f32 = 11.6;
pub const R_M: f32 = 17.4;
pub const R_L: f32 = 23.2;
pub const R_XL: f32 = 34.8;
pub const R_PILL: f32 = 999.0;

pub fn bg() -> Hsla {
    rgba(0x030000ff).into()
}

pub fn panel() -> Hsla {
    rgba(0x080607d1).into()
}

pub fn raised() -> Hsla {
    rgba(0xffffff0a).into()
}

pub fn raised_hover() -> Hsla {
    rgba(0xffffff12).into()
}

pub fn well() -> Hsla {
    rgba(0x00000066).into()
}

pub fn well_hover() -> Hsla {
    rgba(0x0000008c).into()
}

pub fn scrim() -> Hsla {
    rgba(0x03000099).into()
}

pub fn edge() -> Hsla {
    rgba(0xffffff14).into()
}

pub fn edge_strong() -> Hsla {
    rgba(0xffffff24).into()
}

pub fn edge_focus() -> Hsla {
    rgba(0xffffff66).into()
}

pub fn text() -> Hsla {
    rgba(0xfafafaff).into()
}

pub fn soft() -> Hsla {
    rgba(0xd4d4d8ff).into()
}

pub fn muted() -> Hsla {
    rgba(0xa1a1aaff).into()
}

pub fn faint() -> Hsla {
    rgba(0x71717aff).into()
}

pub fn primary() -> Hsla {
    rgba(0xfffffff2).into()
}

pub fn primary_hover() -> Hsla {
    rgba(0xffffffff).into()
}

pub fn on_primary() -> Hsla {
    rgba(0x030000ff).into()
}

pub fn accent() -> Hsla {
    rgba(0xe8172fff).into()
}

pub fn accent_tint() -> Hsla {
    rgba(0xe8172f24).into()
}

pub fn accent_line() -> Hsla {
    rgba(0xe8172f8c).into()
}

pub fn on_accent() -> Hsla {
    rgba(0xffffffff).into()
}

pub fn danger() -> Hsla {
    rgba(0xf87171ff).into()
}

pub fn warning() -> Hsla {
    rgba(0xfbbf24ff).into()
}

pub fn log_error() -> Hsla {
    rgba(0xeba3a3ff).into()
}

pub fn log_warning() -> Hsla {
    rgba(0xe3c083ff).into()
}

pub fn surface() -> Hsla {
    edge_strong()
}

pub fn r_xs() -> Pixels {
    px(R_XS)
}

pub fn r_s() -> Pixels {
    px(R_S)
}

pub fn r_m() -> Pixels {
    px(R_M)
}

pub fn r_l() -> Pixels {
    px(R_L)
}

pub fn r_xl() -> Pixels {
    px(R_XL)
}

pub fn r_pill() -> Pixels {
    px(R_PILL)
}

pub fn drop_shadow(offset_y: f32, blur: f32, color: impl Into<Hsla>) -> BoxShadow {
    BoxShadow::new(px(0.0), px(offset_y), color.into()).blur_radius(px(blur))
}

pub fn shadow_modal() -> Vec<BoxShadow> {
    vec![drop_shadow(16.0, 40.0, rgba(0x00000080))]
}

pub fn shadow_menu() -> Vec<BoxShadow> {
    vec![drop_shadow(12.0, 32.0, rgba(0x00000073))]
}
