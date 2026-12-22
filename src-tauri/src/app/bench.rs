use std::ffi::OsStr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use tauri::WebviewWindow;

static START: OnceLock<Option<Instant>> = OnceLock::new();
static FIRST_PAINT_LOGGED: AtomicBool = AtomicBool::new(false);

const RAF_SCRIPT: &str = r#"(() => {
  if (window.__cobbleBenchInstalled) return;
  window.__cobbleBenchInstalled = true;
  const invoke = window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke;
  if (!invoke) return;
  requestAnimationFrame(() => requestAnimationFrame(() => {
    void invoke("bench_first_paint");
    let prev = performance.now();
    let winStart = prev;
    let deltas = [];
    const step = (now) => {
      deltas.push(now - prev);
      prev = now;
      if (now - winStart >= 2000 && deltas.length >= 10) {
        const sorted = deltas.slice().sort((a, b) => a - b);
        const p50 = sorted[Math.floor((sorted.length - 1) * 0.5)];
        const p99 = sorted[Math.floor((sorted.length - 1) * 0.99)];
        void invoke("bench_frame_stats", { p50Ms: p50, p99Ms: p99, count: sorted.length });
        deltas = [];
        winStart = now;
      }
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }));
})();"#;

pub fn init() {
    let _ = START.get_or_init(|| {
        let on = std::env::var_os("COBBLE_BENCH_TIMING").as_deref() == Some(OsStr::new("1"));
        on.then(Instant::now)
    });
}

#[inline]
pub fn enabled() -> bool {
    START.get().is_some_and(Option::is_some)
}

pub fn attach(window: &WebviewWindow) {
    if enabled() {
        let _ = window.eval(RAF_SCRIPT);
    }
}

pub fn report_first_paint() {
    let Some(Some(start)) = START.get() else {
        return;
    };
    if !FIRST_PAINT_LOGGED.swap(true, Ordering::AcqRel) {
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        eprintln!("BENCH first_paint_ms={ms:.3}");
    }
}

pub fn report_frame_stats(p50_ms: f64, p99_ms: f64, count: usize) {
    if enabled() {
        eprintln!("BENCH frame_stats p50_ms={p50_ms:.3} p99_ms={p99_ms:.3} count={count}");
    }
}
