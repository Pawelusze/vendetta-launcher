use std::ffi::OsStr;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct BenchState {
    start: Instant,
    first_painted: bool,
    prev_frame: Option<Instant>,
    window_start: Option<Instant>,
    deltas: Vec<f64>,
}

static BENCH: OnceLock<Option<Mutex<BenchState>>> = OnceLock::new();

pub fn init() {
    let _ = BENCH.get_or_init(|| {
        let on = std::env::var_os("COBBLE_BENCH_TIMING").as_deref() == Some(OsStr::new("1"));
        on.then(|| {
            Mutex::new(BenchState {
                start: Instant::now(),
                first_painted: false,
                prev_frame: None,
                window_start: None,
                deltas: Vec::with_capacity(256),
            })
        })
    });
}

#[inline]
pub fn enabled() -> bool {
    BENCH.get().is_some_and(Option::is_some)
}

#[inline]
pub fn record_frame() {
    let Some(Some(lock)) = BENCH.get() else {
        return;
    };
    let Ok(mut state) = lock.lock() else {
        return;
    };
    let now = Instant::now();
    if !state.first_painted {
        state.first_painted = true;
        let ms = now.duration_since(state.start).as_secs_f64() * 1000.0;
        eprintln!("BENCH first_paint_ms={ms:.3}");
        state.prev_frame = Some(now);
        state.window_start = Some(now);
        return;
    }
    if let Some(prev) = state.prev_frame {
        state
            .deltas
            .push(now.duration_since(prev).as_secs_f64() * 1000.0);
    }
    state.prev_frame = Some(now);
    let win_start = *state.window_start.get_or_insert(now);
    if now.duration_since(win_start).as_secs_f64() >= 2.0 && state.deltas.len() >= 10 {
        state.deltas.sort_by(f64::total_cmp);
        let count = state.deltas.len();
        let p50 = state.deltas[(count - 1) / 2];
        let p99_idx = (((count - 1) as f64) * 0.99).floor() as usize;
        let p99 = state.deltas[p99_idx.min(count - 1)];
        eprintln!("BENCH frame_stats p50_ms={p50:.3} p99_ms={p99:.3} count={count}");
        state.deltas.clear();
        state.window_start = Some(now);
    }
}
