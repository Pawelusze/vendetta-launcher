#[derive(Clone, Copy, Debug)]
pub struct CubicBezier {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl CubicBezier {
    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self { x1, y1, x2, y2 }
    }

    pub fn eval(self, x: f32) -> f32 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let target = f64::from(x);
        let t = self.solve_t(target);
        self.sample_y(t) as f32
    }

    fn sample_x(self, t: f64) -> f64 {
        let cx = 3.0 * self.x1;
        let bx = 3.0 * (self.x2 - self.x1) - cx;
        let ax = 1.0 - cx - bx;
        ((ax * t + bx) * t + cx) * t
    }

    fn sample_x_derivative(self, t: f64) -> f64 {
        let cx = 3.0 * self.x1;
        let bx = 3.0 * (self.x2 - self.x1) - cx;
        let ax = 1.0 - cx - bx;
        (3.0 * ax * t + 2.0 * bx) * t + cx
    }

    fn sample_y(self, t: f64) -> f64 {
        let cy = 3.0 * self.y1;
        let by = 3.0 * (self.y2 - self.y1) - cy;
        let ay = 1.0 - cy - by;
        ((ay * t + by) * t + cy) * t
    }

    fn solve_t(self, x: f64) -> f64 {
        let mut t = x;
        for _ in 0..8 {
            let err = self.sample_x(t) - x;
            if err.abs() < 1e-7 {
                return t;
            }
            let slope = self.sample_x_derivative(t);
            if slope.abs() < 1e-6 {
                break;
            }
            t = (t - err / slope).clamp(0.0, 1.0);
        }
        let mut lo = 0.0;
        let mut hi = 1.0;
        t = x;
        for _ in 0..24 {
            let val = self.sample_x(t);
            if (val - x).abs() < 1e-7 {
                return t;
            }
            if val < x {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        t
    }
}

pub const EASE: CubicBezier = CubicBezier::new(0.2, 0.8, 0.2, 1.0);
pub const CSS_EASE: CubicBezier = CubicBezier::new(0.25, 0.1, 0.25, 1.0);
pub const SEGMENTED: CubicBezier = CubicBezier::new(0.3, 0.7, 0.2, 1.0);
pub const STAGE_SLIDE: CubicBezier = CubicBezier::new(0.25, 0.75, 0.25, 1.0);
pub const ISLAND_MORPH: CubicBezier = CubicBezier::new(0.34, 1.36, 0.5, 1.0);
pub const DROP_RISE: CubicBezier = CubicBezier::new(0.2, 0.9, 0.3, 1.2);
pub const EASE_OUT: CubicBezier = CubicBezier::new(0.0, 0.0, 0.58, 1.0);
pub const EASE_IN_OUT: CubicBezier = CubicBezier::new(0.42, 0.0, 0.58, 1.0);

pub fn reduced_motion() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc::runtime::{BOOL, Object, YES};
        use objc::{class, msg_send, sel, sel_impl};
        unsafe {
            let workspace: *mut Object = msg_send![class!(NSWorkspace), sharedWorkspace];
            let reduce: BOOL = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
            reduce == YES
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}
