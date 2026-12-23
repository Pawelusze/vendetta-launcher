use std::f32::consts::PI;

pub const TILT: f32 = 27.0 * PI / 180.0;
pub const SPIN: f32 = -42.0 * PI / 180.0;
pub const DEGREE: f32 = PI / 180.0;
pub const SHADOW_SPREAD: f32 = 0.82;
pub const HOP_MS: f32 = 340.0;
pub const HOP_HEIGHT: f32 = 0.42;
pub const CRACK_STAGES: usize = 10;
pub const SETTLED: f32 = 0.001;
pub const STATUS_HALF_WIDTH: f32 = 0.115;
pub const STATUS_DEPTH: f32 = 0.14;
pub const STATUS_FIRST: u64 = 24;
pub const STATUS_SIDES: u64 = 12;
pub const SIGN_HALF_WIDTH: f32 = 0.45;
pub const SIGN_BOTTOM: f32 = -0.185;
pub const SIGN_TOP: f32 = 0.265;
pub const SIGN_DEPTH: f32 = 0.095;
pub const SIGN_FRONT_FACE: u64 = 42;
pub const SIGN_FRONT_EDGES: u64 = 48;
pub const SIGN_RIGHT_FACE: u64 = 60;
pub const SIGN_RIGHT_EDGES: u64 = 66;
pub const BODY_YAW: f32 = 24.0 * DEGREE;
pub const HEAD_YAW: f32 = 8.0 * DEGREE;
pub const RECEDE_MS: f32 = 200.0;

pub const FLOOR: f32 = 74.0;
pub const FOOTER: f32 = 96.0;
pub const UNIT_MAX: f32 = 270.0;

pub type Mat4 = [f32; 16];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SceneVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub shade: f32,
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
pub struct PartRange {
    pub first: u64,
    pub count: u64,
}

pub fn mul_mat(a: &Mat4, b: &Mat4) -> Mat4 {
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

pub fn translate(x: f32, y: f32, z: f32) -> Mat4 {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0,
    ]
}

pub fn scale_mat(s: f32) -> Mat4 {
    [
        s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

pub fn rotate_x(a: f32) -> Mat4 {
    let (s, c) = a.sin_cos();
    [
        1.0, 0.0, 0.0, 0.0, 0.0, c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

pub fn rotate_y(a: f32) -> Mat4 {
    let (s, c) = a.sin_cos();
    [
        c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

pub fn flip_y_down() -> Mat4 {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 1.0,
    ]
}

pub fn player_shadow_offset() -> Mat4 {
    [
        0.48, 0.0, 0.0, 0.0, 0.0, 0.48, 0.0, 0.0, 0.0, 0.0, 0.48, 0.0, 0.0, 0.742, 0.0, 1.0,
    ]
}

pub fn view_matrix() -> Mat4 {
    mul_mat(&rotate_x(TILT), &rotate_y(SPIN))
}

pub fn pivot(stand: &Mat4, px: f32, py: f32, rot: &Mat4) -> Mat4 {
    mul_mat(
        &mul_mat(&mul_mat(stand, &translate(px, py, 0.0)), rot),
        &translate(-px, -py, 0.0),
    )
}

pub fn block_model(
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

pub fn cube_geometry() -> Vec<SceneVertex> {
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

pub fn player_geometry(slim: bool, tex_height: u32) -> (Vec<SceneVertex>, [PartRange; 6], f32) {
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
