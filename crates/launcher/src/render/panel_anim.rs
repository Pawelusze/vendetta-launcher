use crate::anim;

pub const DEFAULT_LIGHT: [f32; 2] = [0.5, -0.87];
pub const GLINT_REST: f32 = 0.8;
pub const LIGHT_STEP: f32 = 0.012;

pub struct PanelAnim {
    pub hover: f32,
    pub aim: [f32; 2],
    pub spot: f32,
    #[cfg_attr(
        any(not(target_os = "macos"), feature = "portable-render"),
        expect(dead_code)
    )]
    pub last_geom: [f32; 6],
    #[cfg_attr(
        any(not(target_os = "macos"), feature = "portable-render"),
        expect(dead_code)
    )]
    pub had_pointer: bool,
}

impl PanelAnim {
    pub fn new(track: bool) -> Self {
        Self {
            hover: if anim::reduced_motion() { 1.0 } else { 0.0 },
            aim: [0.0, 0.0],
            spot: if track { GLINT_REST } else { 0.0 },
            last_geom: [0.0; 6],
            had_pointer: false,
        }
    }
}

pub fn glide(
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
