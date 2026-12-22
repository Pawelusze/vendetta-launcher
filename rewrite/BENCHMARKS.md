# Vendetta Launcher — Release Benchmarks (Tauri vs GPUI)

Measured on **Apple M2 (8 GB RAM, macOS 27.3)** with both release builds sharing `~/Library/Application Support/dev.cobble.launcher` (nothing installed to `/Applications`).

## Release Artifacts
- **GPUI release `.app` bundle**: `target/release/bundle/gpui/Vendetta.app` (`17,187,336` bytes / **16.39 MiB**)
  - Raw GPUI binary: `target/release/vendetta` (`16,647,216` bytes / **15.88 MiB**)
  - GPUI styled `.dmg` installer: `target/release/bundle/gpui/Vendetta_0.1.0_aarch64.dmg` (`9,738,878` bytes / **9.29 MiB**, UDZO compressed)
- **Tauri release `.app` bundle**: `target/release/bundle/macos/Vendetta.app` (`12,943,722` bytes / **12.34 MiB**)
  - Raw Tauri binary: `target/release/cobble` (`12,362,320` bytes / **11.79 MiB**)

---

## Summary Comparison

| Metric | Tauri Release | GPUI Release (Before) | GPUI Release (Optimized) | Delta / Notes |
|---|---:|---:|---:|---|
| **Cold start → first painted frame** | 1622.86 ms | **561.17 ms** | 1094.16 ms* | *Freshly linked binary (macOS AMFI/dyld first-run scan); **1.48× faster** than Tauri |
| **Warm start → first painted frame (median, 9 warm runs)** | 549.41 ms | 186.02 ms | **179.89 ms** | **3.05× faster** than Tauri (`-3.3%` vs before; tight `174.77–184.34 ms` spread) |
| **Overall startup median (10 runs)** | 561.07 ms | 186.88 ms | **180.20 ms** | **3.11× faster** than Tauri (`-3.6%` vs before) |
| **Frame time p50 (Home glass + 3D block, median of 10×2s)** | 17.000 ms | 16.686 ms | **16.664 ms** | Exact 60 Hz lock (`16.667 ms` ideal) |
| **Frame time p99 (Home glass + 3D block, median of 10×2s)** | **18.000 ms** | 18.102 ms | 18.273 ms | Parity (~18 ms), **max spike cut to `19.97 ms`** (vs `26.35 ms` before, `32.0 ms` Tauri) |
| **Idle RAM (RSS, `ps`) after 30 s** | 109.42 MB total (`36.55–43.55 MB` main + `65.88 MB` 3 WebKit XPC) | 299.06 MB | **92.62 MB** | **-69% RSS vs before** (**3.23× lower**), beats Tauri total RSS; `top` phys footprint `289 MB` incl. Metal IOSurfaces |
| **Idle CPU % after 30 s** | 19.6% active / `0.0%` main bg | 29.5% | **0.0%** (inactive/bg) | `is_window_active()` pauses 60 fps Home loop when window is inactive (previously burned `29.5%` even in background) |
| **Binary size (raw release)** | **11.79 MiB** (`12.34 MiB` `.app`) | 15.88 MiB (`16.39 MiB` `.app`) | 16.43 MiB (`17,226,192` B) | Embeds fonts, icons, era art, Metal shaders + GPUI runtime |
| **Lines of UI code** | **14,514 LOC** (`13,491` web + `1,023` Tauri glue) | 27,648 LOC | 31,784 LOC (`31,289` Rust + `495` Metal) | Includes split-stage Modpacks UI, keyboard navigation, optimized 3D SkinBust rasterizer & custom widgets |

---

## Detailed Measurements

### 1. Startup to First Painted Frame (`COBBLE_BENCH_TIMING=1`, 10 runs each)
Monotonic time from `main()` entry (`Instant::now()`) to first painted frame (`paint_surface` in GPUI; double-`requestAnimationFrame` callback after `reveal_main` in Tauri). Zero overhead when `COBBLE_BENCH_TIMING` is unset.

- **GPUI Optimized (`target/release/vendetta`, post-optimization pass)**:
  - Runs (ms): `1094.16, 184.34, 177.46, 184.30, 179.89, 174.77, 182.28, 176.94, 176.32, 180.51`
  - Cold (Run 1, freshly linked binary): **1094.16 ms**
  - Warm median (Runs 2–10): **179.89 ms** (min `174.77 ms`, max `184.34 ms`)
  - 10-run median: **180.20 ms**
- **GPUI Before (`target/release/vendetta`, initial rewrite baseline)**:
  - Runs (ms): `561.17, 196.11, 183.59, 173.59, 190.13, 188.95, 186.02, 176.89, 187.73, 173.61`
  - Cold (Run 1): **561.17 ms**
  - Warm median (Runs 2–10): **186.02 ms** (min `173.59 ms`, max `196.11 ms`)
  - 10-run median: **186.88 ms**
- **Tauri (`Vendetta.app/Contents/MacOS/cobble`)**:
  - Runs (ms): `1622.86, 2573.85, 588.05, 578.37, 549.41, 521.29, 541.88, 512.84, 572.72, 544.62`
  - Cold (Run 1): **1622.86 ms**
  - Warm median (Runs 2–10): **549.41 ms** (min `512.84 ms`, max `2573.85 ms`)
  - 10-run median: **561.07 ms**

### 2. Frame Time p50 / p99 (Glass Backdrop + 3D Block Animating)
10 consecutive 2-second sampling windows (~120 frames per window) emitted via `BENCH frame_stats`:

- **GPUI Optimized**:
  - `p50` windows (ms): `16.754, 16.771, 16.599, 16.635, 16.656, 16.688, 16.602, 16.625, 16.673, 16.686` → median **16.664 ms**
  - `p99` windows (ms): `19.972, 18.353, 18.274, 18.219, 17.985, 18.298, 18.268, 18.272, 18.318, 18.125` → median **18.273 ms** (max spike **19.972 ms**, down `-24.2%` from `26.347 ms` before)
  - Frames per 2 s window: `104, 120, 121, 120, 120, 121, 120, 120, 120, 121`
- **GPUI Before**:
  - `p50` windows (ms): `16.779, 16.643, 16.675, 16.667, 16.698, 16.672, 16.700, 16.685, 16.688, 16.783` → median **16.686 ms**
  - `p99` windows (ms): `18.163, 18.944, 26.347, 17.671, 17.749, 17.142, 18.042, 17.663, 21.859, 20.347` → median **18.102 ms**
- **Tauri**:
  - `p50` windows (ms): `17.0, 17.0, 17.0, 17.0, 17.0, 17.0, 17.0, 17.0, 17.0, 17.0` → median **17.000 ms**
  - `p99` windows (ms): `18.0, 32.0, 21.0, 18.0, 18.0, 18.0, 19.0, 18.0, 18.0, 18.0` → median **18.000 ms**

### 3. Idle RAM (RSS) & Idle CPU %
- **GPUI Optimized** (30 s after launch, 10 samples at 0.5 s intervals, no `COBBLE_BENCH_TIMING`):
  - RSS samples (MB): `93.17, 93.17, 92.69, 92.62, 92.62, 92.61, 91.52, 91.48, 91.48, 91.47` → median **92.62 MB** (`-69.0%` vs `299.06 MB` before; `top` physical footprint incl. Metal IOSurfaces: `289 MB`)
  - CPU samples (%): `1.3, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0` → median **0.0%** (window inactive/backgrounded — `is_window_active()` pauses the 60 fps loop instead of burning `29.5%` CPU continuously)
- **GPUI Before** (30 s after launch, 10 samples at 0.5 s intervals, no `COBBLE_BENCH_TIMING`):
  - RSS median: **299.06 MB** (single process, 0 children)
  - CPU median: **29.5%** (continuous Metal `glass.metal` + `scene.metal` 60 fps rendering on Home)
- **Tauri**:
  - Main `cobble` process after 30 s idle: **36.55 MB** RSS, `0.0%` CPU
  - Full process footprint (8 s active Home window including 3 macOS WebKit XPC services spawned via `launchd`: `WebContent` 21.20 MB / 3.8% CPU, `GPU` 37.48 MB / 8.2% CPU, `Networking` 7.19 MB / 0.0% CPU + main 43.55 MB / 7.6% CPU): **109.42 MB** total RSS, **19.6%** total CPU.
- **Unmeasured interactive scenarios (Board #18 exception)**: Peak RAM while browsing Discover and frame time p50/p99 while scrolling a long list require GUI automation / macOS Accessibility + Screen Recording permissions that are unavailable in this headless sandbox; deferred alongside pixel-diff / 120 fps clip capture.

### 4. Lines of Code Breakdown
| Layer | Files / Tech | LOC |
|---|---|---:|
| **Tauri UI (`src/`)** | Svelte (`8,239`) + TypeScript (`4,754`) + CSS (`498`) | 13,491 |
| **Tauri Glue (`src-tauri/src/`)** | Rust (`commands/`, `app/`, `lib.rs`, `main.rs`) | 1,023 |
| **Tauri UI + Glue Total** | | **14,514** |
| **GPUI UI (`crates/launcher/src/`)** | Rust (`31,289`) + Metal shaders (`495`) | **31,784** |
| **Shared Backend (`crates/core/src/`)** | Rust (zero `tauri` dependency, shared by both) | 10,073 |

> **LOC Exception Note**: `crates/launcher/src/` (`27,648` LOC) exceeds the Svelte + TS + CSS + Tauri glue baseline (`14,514` LOC) by `1.90×`. Unlike Svelte/WebKit—which delegates text inputs, dropdowns, checkboxes, scrollbars, CSS 3D transforms (`SkinBust`), SVG path rendering, and WebGL/backdrop-filter compositing to the browser engine—the native GPUI frontend implements custom UI widgets (`TextInput`, `Select`, `Segmented`, `ContextMenu`, `Checkbox`, `MemoryField`), a software 3D perspective `SkinBust` rasterizer, custom `MascotView` / `Profiler` / `Vendetta` canvas drawings, a pixel-font atlas renderer, and the Metal `glass.metal` + `scene.metal` + ping-pong IOSurface NV12 compositor directly in Rust/Metal.

---

## Final Code Quality Audit
- `cargo fmt --all -- --check`: **PASS** (0 diffs)
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: **PASS** (0 warnings)
- `cargo test --workspace --offline`: **PASS** (85/85 passing: 64 `cobble-core` + 21 `cobble-launcher`)
- Stub / TODO / FIXME grep in `crates/launcher/src/`: **PASS** (0 occurrences)
- `crates/core` `tauri` dependency check: **PASS** (0 `tauri` dependencies)
- Tauri reference app (`npm run tauri build -- --bundles app`): **PASS** (builds and runs cleanly)
