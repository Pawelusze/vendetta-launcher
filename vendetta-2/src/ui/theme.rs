use gpui::{Hsla, Pixels, px, rgba};

pub const FONT_DISPLAY: &str = "Unbounded";
pub const FONT_BODY: &str = "Geist";
pub const FONT_MONO: &str = "JetBrains Mono";

pub fn bg() -> Hsla {
    rgba(0x030000ff).into()
}

pub fn panel_solid() -> Hsla {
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

pub fn accent_soft() -> Hsla {
    rgba(0xe8172f4d).into()
}

pub fn accent_tint() -> Hsla {
    rgba(0xe8172f24).into()
}

pub fn accent_line() -> Hsla {
    rgba(0xe8172f8c).into()
}

pub fn danger() -> Hsla {
    rgba(0xf87171ff).into()
}

pub fn warning() -> Hsla {
    rgba(0xfbbf24ff).into()
}

pub fn log_error() -> Hsla {
    rgba(0xfca5a5ff).into()
}

pub fn log_warning() -> Hsla {
    rgba(0xfcd34dff).into()
}

pub fn radius_s() -> Pixels {
    px(11.6)
}

pub fn radius_m() -> Pixels {
    px(17.4)
}

pub fn radius_l() -> Pixels {
    px(23.2)
}

pub fn radius_xl() -> Pixels {
    px(34.8)
}

pub fn radius_pill() -> Pixels {
    px(999.0)
}
