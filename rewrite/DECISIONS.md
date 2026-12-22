# Vendetta GPUI Rewrite — Architecture & Engineering Decisions

This document records the concrete architectural, GPU rendering, runtime, windowing, and parity decisions for rewriting the Vendetta launcher frontend from Tauri + Svelte 5 to native GPUI on macOS (Apple Silicon).

---

## 1. Cargo Workspace & `crates/core` Extraction

### Workspace Layout
Root `/Users/enhrite/Downloads/Desktop/cobble/Cargo.toml` defines a Cargo workspace (`resolver = "3"`):
- `members = ["crates/core", "src-tauri", "crates/launcher"]`
- `exclude = ["vendetta-2"]` (read-only abandoned reference, excluded from builds/tests)
- Shared `[profile.release]` (`lto = true`, `codegen-units = 1`, `opt-level = "s"`, `strip = true`, `panic = "abort"`).

### `crates/core` (`cobble-core`)
- Contains all backend domain modules moved intact from `src-tauri/src/` without altering behavior: `auth`, `console`, `game`, `instances`, `modrinth`, `runner`, `clock`, `error`, `paths`, `persist`, `settings`, plus `events.rs` and shared `CoreState` orchestration helpers in `lib.rs`.
- **Zero `tauri` dependency** (verified via `cargo tree -p cobble-core`).
- Embeds `crates/core/theme/index.html` for the Microsoft OAuth callback page via `crates/core/build.rs`.
- Uses the identical app data directory: `~/Library/Application Support/dev.cobble.launcher` (via `paths::data_dir()`).

### Event Decoupling (`events.rs`)
The 4 previously Tauri-coupled backend files (`error.rs`, `runner/mod.rs`, `runner/tasks.rs`, `console/mod.rs`) were decoupled without introducing a speculative trait:
- `CoreEvent` enum: `TaskState`, `ContentProgress`, `ConsoleLines`, `ConsoleTarget`, `SettingsChanged`, `MinimizeLauncher`, `RestoreLauncher`.
- `EventSink = Arc<dyn Fn(CoreEvent) + Send + Sync>` and `ConsoleWatchCheck = Arc<dyn Fn() -> bool + Send + Sync>`.
- `error::Error`: replaced `tauri::Error` and `tauri_plugin_opener::Error` with `Error::System(String)` preserving the exact `"system"` wire error code.
- `runner::Runner`: stores a `tokio::runtime::Handle` explicitly so synchronous callers (`play`) spawn async instance tasks cleanly from either Tauri's synchronous command threads or GPUI's main thread.

### Thin `src-tauri` Glue
- `src-tauri/` remains a thin adapter over `cobble-core`, forwarding `CoreEvent`s to the exact existing Tauri events (`task-state`, `content-progress`, `console-lines`, `console-target`, `settings-changed`) and exposing all 68 IPC commands with unchanged signatures and JSON shapes so the reference Tauri app continues to build and run unchanged for side-by-side verification.

---

## 2. GPU Rendering Path (`render/glass.ts` & `render/scene.ts`)

### Options Evaluated for `gpui 0.2.2` on macOS (Apple Silicon)

1. **Option A — GPUI Custom Shaders (Not Supported)**
   - Inspection of `gpui-0.2.2/src/platform/mac/metal_renderer.rs` and `shaders.metal` confirms `MetalRenderer` is `pub(crate)` with 8 hard-coded pipelines (`paths_rasterization`, `path_sprites`, `shadows`, `quads`, `underlines`, `monochrome_sprites`, `polychrome_sprites`, `surfaces`) and no public custom-shader or custom-pass hook.
   - The `runtime_shaders` feature only compiles GPUI's internal `stitched_shaders.metal` at runtime via `device.new_library_with_source(...)` (removing the build-time `xcrun metal` dependency).

2. **Option B2 — Separate `CAMetalLayer` Subview Behind GPUI's Layer (Rejected)**
   - Although GPUI's `CAMetalLayer` is non-opaque, presenting a sibling `CAMetalLayer` on a separate command queue/transaction risks 1-frame skew between refracting glass panel outlines (rendered in Metal) and the GPUI drawer/island overlays during 560ms slides, island morphs, and live window resizes (where GPUI toggles `presents_with_transaction` on its own layer). It also requires AppKit view-hierarchy patching and special-casing for macOS window shadows.

3. **Option B3 — GPU-to-CPU Readback via `gpui::RenderImage` (Rejected for Fullscreen)**
   - `MetalAtlas` uploads `RenderImage` tiles via CPU `replace_region` (~15 MB/frame at 2400×1560×4 RGBA, ~1.8 GB/s at 120 Hz plus synchronous readback stalls). Unacceptable for 120 Hz fullscreen shaders, though well-suited for small cached textures (`BlockThumb`, `SkinBust`).

4. **Option B1 — Native Metal Offscreen Pipeline -> IOSurface NV12 `CVPixelBuffer` -> GPUI `window.paint_surface` (Selected)**
   - **Verified GPUI support**: `gpui 0.2.2` exposes `Window::paint_surface(bounds, CVPixelBuffer)` (`elements/surface.rs`, `platform/mac/metal_renderer.rs:1059-1156`), which wraps `kCVPixelFormatType_420YpCbCr8BiPlanarFullRange` (NV12) IOSurface planes directly via `CVMetalTextureCache` with **zero CPU pixel copies**.
   - **Exact single-GPU pipeline** (using `metal 0.29`, `core-video 0.4.3`, `core-foundation`, already in `Cargo.lock`):
     1. **Shader compilation**: Exact MSL ports of `src/render/glass.ts` and `src/render/scene.ts` compiled at startup via `metal::Device::new_library_with_source` (~4 ms on Apple Silicon, zero `xcrun metal` build dependency).
     2. **Pass 1 (`Glass`)**: Renders `glass.ts` (sky falloff, wet horizon reflection, 520ms art crossfade, luma-normalized exposure, up to 12 refracting glass panels with analytic SDF gradients & RGB chromatic dispersion, pointer-tracking pill glint & halo, dithering) to a `Private` `BGRA8Unorm` render target `T_composite`.
     3. **Pass 2 (`Scene`, Main window Home stage when visible/fading)**: Renders `scene.ts` in the exact same DOM compositing order (`GlassBackdrop` -> `Scene` -> UI chrome, with zero UI elements sitting between `Glass` and `Scene`):
        - `0.55×` depth-buffered mirror FBO for inverted reflections.
        - Depth-buffered main 3D pass: orthographic isometric blocks, item-frame modpack icon, 3D status wool cube, 3D oak sign (rendered with client-jar pixel font), 10-stage download cracks, ghost `+` cubes, articulated 6-part player avatar, plus 12-tap Poisson-blurred mirror quad, composited with premultiplied alpha (`ONE, ONE_MINUS_SRC_ALPHA`) onto `T_composite` inside the stage viewport `(0, 56..H)` with `scene_opacity` fade and right-side drawer/settings `inset` clip.
     4. **Pass 3 (`bgra_to_nv12` Compute Shader)**: Converts `T_composite` into the writable half of a ping-pong pair of IOSurface-backed NV12 `CVPixelBuffer`s (`R8Unorm` Y plane at full Retina resolution + `RG8Unorm` 2×2 box-averaged CbCr plane at half resolution = 1:1 logical CSS pixels on 2× Retina), using the **exact mathematical inverse** of GPUI's `surface_fragment` BT.601 full-range matrix (`gpui/src/platform/mac/shaders.metal:877-886`):
        - `Y  =  0.299000 * R + 0.587000 * G + 0.114000 * B`
        - `Cb = -0.168736 * R - 0.331264 * G + 0.500000 * B + 0.5`
        - `Cr =  0.500000 * R - 0.418688 * G - 0.081312 * B + 0.5`
     5. **Presentation**: `window.paint_surface(window_bounds, pixel_buffer)` paints the composited `Glass + Scene` backdrop inside GPUI's own Metal command buffer. Total Metal render + convert time on Apple Silicon is < 1 ms (well inside the 8.33 ms 120 Hz ProMotion budget).
   - **Zero-frame lag for glass panels**: GPUI executes `prepaint()` across the entire element tree before `paint()` runs on any element. Each glass panel (`InstanceDrawer`, `SettingsPanel`, `ProjectSheet`, `Island`) records its exact current-frame `Bounds<Pixels>`, `radius`, `shade`, and pointer state during `prepaint()`, and `GlassBackdrop` renders with those exact bounds during `paint()` of the **same frame**.
   - **Multi-window**: Main window renders `Glass + Scene`; Console window runs a lightweight `Glass`-only instance (`veil = 0.34`, no panels, no 3D scene).
   - **UI-foreground 3D widgets**:
     - `BlockThumb` (`64×64` in InstanceLook): rendered on demand to cached RGBA `RenderImage` (`paint_image`).
     - `SkinBust` (`160×160` in ProfileMenu): rendered via Metal into a small RGBA `RenderImage` only while the profile menu popover is open, applying the exact `linear-gradient(to bottom, black 62%, transparent 96%)` alpha mask over `AccountHero`'s tinted background.

---

## 3. Runtime, Async Bridge & State Architecture

- **Tokio bridge**: `crates/launcher` creates one multi-threaded `tokio::runtime::Runtime` (owning `Arc<CoreState>`) and passes its `Handle` into `CoreState`. Async `core` calls spawn on this runtime and send results back to GPUI via `cx.spawn` / `AsyncApp` without blocking the UI thread.
- **Core events**: `EventSink` pushes `CoreEvent`s into a channel consumed by a single GPUI foreground task (`cx.spawn`), updating the owning GPUI entities and calling `cx.notify()`.
- **Modular GPUI entities** (no god structs; mirroring `src/state/*`):
  - `UiState` (active view, drawer, settings, dialogs, profile menu, Escape precedence `close_topmost()`)
  - `NoticeState` (notice text + optional action button, 7s auto-dismiss when no action)
  - `SettingsState` (current `Settings`, live `pl`/`en` locale updates, optimistic save)
  - `AccountsState` (account list, active account, `signing_in`, Microsoft/Prism/offline demo flows)
  - `InstancesState` (instances, selection, `task_state` / `content_progress` maps, version catalog, 600ms per-action cooldowns)
  - `ContentState` (installed content, Modrinth search/cache, optimistic serialized toggles with rollback, dependents check)
  - `ConsoleState` (live targets, buffered lines with `§`/`&`/ANSI parsing, filter counts, profiler ring buffer)

---

## 4. Animations, Frame Pacing & Reduced Motion

- **120 Hz ProMotion**: Active animations and GPU transitions schedule redraws via `Window::request_animation_frame()` (driven by GPUI's `CVDisplayLink`). When settled (no active animation, crossfade, pointer glide, or resting scene motion), the window stops requesting frames (0% idle GPU/CPU). Resting 3D scene breathing throttles to the same `33 ms` cadence as `src/render/scene.ts`.
- **Exact cubic-bezier**: `crates/launcher/src/anim.rs` implements a Newton-Raphson + bisection solver matching CSS `cubic-bezier(x1, y1, x2, y2)` exactly — covering `--ease: (0.2, 0.8, 0.2, 1)`, `Segmented` `(0.3, 0.7, 0.2, 1)`, `Stage` `(0.25, 0.75, 0.25, 1)`, `Island` `(0.34, 1.36, 0.5, 1)`, trash/tick `(0.3, 1.6, 0.5, 1)`, block stand `(0.3, 1.5, 0.5, 1)`, drop card `(0.2, 0.9, 0.3, 1.2)`, `ease-out`, and `ease-in-out` — rather than polynomial approximations.
- **Reduced motion**: Queries macOS `NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion` at startup and on workspace notification, disabling non-essential transitions and motion identically to `@media (prefers-reduced-motion: reduce)`.

---

## 5. Fonts, Pixel Font & Assets

- **UI fonts**: Variable TTFs (`Geist.ttf`, `Unbounded.ttf`, `JetBrainsMono.ttf`) bundled in `crates/launcher/assets/fonts/` and loaded into GPUI's `TextSystem` at startup, matching `src/styles/fonts.css`, `mono.css`, and `global.css` weights, sizes, tracking, and tabular numerals.
- **Background art**: All 13 `.webp` era backgrounds from `src/assets/backgrounds/` (including `deep-freeze.webp`) copied into `crates/launcher/assets/backgrounds/` and decoded on demand for `GlassBackdrop` and `NewInstance`/`InstanceLook`.
- **Minecraft pixel font (`render/pixelfont.rs`)**: Exact Rust port of `src/render/pixelfont.ts`, reading `assets/minecraft/textures/font/{ascii,accented,nonlatin_european}.png` from the latest installed release client jar via `core::game::textures`, preserving exact glyph widths, Polish diacritic mapping (`ąćęłńóśźż`), sign text wrapping/scaling, and `ActionBar` pixel typography.

---

## 6. Windowing, Native macOS Integration & Parity Rules

- **Main window**: `1200×780` default, `1020×680` min, overlay transparent titlebar (`appears_transparent: true`), hidden title, traffic lights calibrated to match Tauri's `trafficLightPosition: { x: 18, y: 29 }` (note: GPUI positions the button top-left from the titlebar top whereas Tauri/tao uses vertical center; exact `y` offset is verified visually side-by-side in Screen 1).
- **Window state persistence**: Restores and saves window bounds/maximized state in `~/Library/Application Support/dev.cobble.launcher/` alongside existing launcher state.
- **Console window**: Separate GPUI window `980×640` (min `640×380`), overlay titlebar, single-instance (focuses if already open), toggling `ConsoleWatchCheck` so log streaming only emits while open.
- **Native integrations**: GPUI `cx.prompt_for_paths` / `rfd` for native file/directory pickers, `open` for Finder/browser links, GPUI `ExternalPaths` drag-and-drop for `DropOverlay`, GPUI clipboard API for copy actions.
- **Cross-cutting behaviors (`rewrite/INVENTORY.md §6`)**:
  - 600ms per-action cooldown helper (`utils/cooldown.ts` parity).
  - Exact Escape precedence chain (`ui.closeTopmost()`).
  - Global `typeahead` capture with exact guard conditions (`utils/typeahead.ts` parity).
  - Optimistic serialized content toggles with rollback on failure (`state/content.svelte.ts` parity).
  - Silent `authCancelled`; notice auto-actions (`Settings` on `authNotConfigured`, `Show logs` on `gameCrashed`, `Retry` on `list_versions` failure).
- **Code budget**: Keep `crates/launcher` modular, idiomatic, and strictly fewer total lines than the Svelte frontend + Tauri glue combined (~14,662 lines).
