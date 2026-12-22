/goal Rewrite the Vendetta launcher frontend from Tauri + Svelte to native GPUI. Keep the Rust backend. The result must look and behave 1:1 like today's app, use less code, start faster, run lighter, and end with benchmarks against the Tauri build.

# Context

Project: `/Users/enhrite/Downloads/Desktop/cobble`, a Minecraft launcher called Vendetta, on macOS (Apple Silicon).

- `src-tauri/`: the Rust backend. It stays. Its modules are:
  - `auth`: Microsoft/Xbox/Minecraft login, Prism import, demo profiles.
  - `game`: catalog, install, launch, loaders, forge, java, meta, rules, download, textures, theme, diagnose.
  - `instances`: CRUD, content, files, library.
  - `modrinth`: search, content, pack, gate.
  - `runner`: tasks, packs, launch, profiler.
  - `console`: log parser, redaction.
  - `persist`, `settings`, `paths`, `clock`, `error`.
- `src-tauri/src/commands/` and `src-tauri/src/app/`: Tauri glue only, which means commands, events and windows. This is the layer you replace.
- `src/`: the Svelte 5 frontend. It is the exact visual specification you must reproduce:
  - `app/`, `features/*`, `ui/`, `state/`, `i18n/` (pl, en), `ipc/`, `styles/global.css` (design tokens).
  - `render/` holds the WebGL glass backdrop (`glass.ts`), the 3D block scene (`scene.ts`), textures, the pixel font, blocks, art and tint.
  - `assets/backgrounds/*.webp`.
- `vendetta-2/`: an older, abandoned GPUI attempt (gpui 0.2.2 with `runtime_shaders`, about 19k lines, including its own backend copy).
  - Read it for working GPUI patterns and API usage.
  - Do not build on its backend copy.
  - Reuse its UI code only where it matches today's design.

Toolchain: run `export PATH=$HOME/.cargo/bin:$HOME/.local/node/bin:$PATH` first. Run the reference app with `npm run tauri dev`.

# Step 0, for both agents: read everything before writing any code

Read all of `src/`: every component, every `<style>` block, `styles/global.css`, `render/*.ts` (including the GLSL shaders), and `i18n`. Read `src-tauri/src` too. Then each agent writes its own inventory to `rewrite/INVENTORY.md`. It must list:

- Every screen, panel, dialog, menu and the console window.
- Every state: hover, pressed, focus, disabled, busy, empty, error, skeleton.
- Every animation, with its duration, easing (`cubic-bezier` values), delay and which property it animates.
- Every color, gradient, shadow, blur, glow, radius, hairline and opacity.
- Every font: Geist Variable, Unbounded Variable, JetBrains Mono, and the Minecraft pixel font taken from the game jar. For each one, record its weights, sizes, letter-spacing and line-heights.
- Every asset.
- Every IPC command and event the UI uses.

Nothing goes in the inventory without a source reference (`file:line`).

# Architecture: one Cargo workspace

```
cobble/
  Cargo.toml              workspace
  crates/core/            backend moved out of src-tauri, no tauri dependency
  src-tauri/              stays and keeps working, as a thin layer over core (the reference app for comparison)
  crates/launcher/        new GPUI app, depends on core
```

## Moving the backend into `core`

- Move the code, don't rewrite it. Behavior stays identical.
- Four files touch `tauri::` outside the glue layer: `error.rs`, `runner/mod.rs`, `runner/tasks.rs` and `console/mod.rs`. Replace that with a small event sink:
  - Use plain callbacks, or a channel of a `CoreEvent` enum (`TaskState`, `ContentProgress`, `ConsoleLines`, `ConsoleTarget`, `SettingsChanged`).
  - Tauri forwards these as its current events. GPUI applies them to its entities.
  - Don't add a trait unless there are really two implementations.
- `cargo test` must still pass all 55 tests in `core`.
- The Tauri app must still build and run unchanged.

## The GPUI app: `crates/launcher`

- **Structure:** `app` (window setup, title bar, global theme), `theme` (tokens copied 1:1 from `global.css`), `state` (GPUI entities replacing the Svelte stores ui, notices, settings, accounts, instances, content), `features/*` (mirroring `src/features`), `ui/*` (Icon, Select, Segmented, Checkbox, Label, EmptyState, ContextMenu…), `render/*` (glass, scene, pixel font), `i18n`.
- **Backend calls:** call `core` directly, with async work on GPUI's executor or a tokio runtime bridge. There is no IPC and no JSON layer.
- **Windows:** keep the same set as today. The main window uses the macOS overlay title bar with the same traffic-light position. The console window is separate, 980x640, minimum 640x380. The window-state restore behaves the same.
- **Glass backdrop and 3D block scene:** these are custom GPU rendering and are the hardest part. Port the GLSL from `render/glass.ts` and `render/scene.ts` exactly: same math, uniforms, sampling, tint, glint and parallax.
  - Use whatever GPUI path renders it identically.
  - Option A: GPUI custom shaders, if the gpui version you pin supports them.
  - Option B: render with Metal or wgpu into an IOSurface/CVPixelBuffer and show it with GPUI's `surface` element.
  - Write down which you chose and why in `rewrite/DECISIONS.md`.
- **Textures:** block and item textures and the pixel font come from the latest release client jar, as they do today (`game/textures.rs`). The sign and pixel-font text rendering, its scale constants and line widths must match `render/textures.ts` and `render/pixelfont.ts`.
- **Animations:** only transform and opacity equivalents, at a steady 120 Hz on ProMotion. Use the same durations and easing curves (write a cubic-bezier helper; don't approximate). Respect reduced motion like the CSS does.

## Code rules

- Write less code than the Svelte frontend plus the Tauri glue together, and measure both.
- KISS. No speculative abstractions. No god structs or components.
- Clear names. No "what" comments. A one-line "why" comment is allowed only for a deliberate workaround.
- `cargo fmt`, and `cargo clippy --workspace --all-targets` with zero warnings.

# Two agents, separate roles

The builder never grades its own work. The verifier never writes application code.

## Agent 1: BUILDER (Neon, Extra High)

- Do step 0, then the workspace and `core` extraction. Prove it with tests passing and the Tauri app running.
- Build screen by screen in this order:
  1. Window shell, title bar, glass backdrop.
  2. Home stage with the 3D block.
  3. Instance drawer, all tabs.
  4. Discover and the project sheet.
  5. Accounts and profile menu.
  6. Settings and first-run setup.
  7. Dialogs.
  8. Notices and drop overlay.
  9. Console window and profiler.
- After each screen, hand it to the verifier with the exact steps to reach each state. Don't start the next screen until the verifier has passed the current one, unless you are working on its reported diffs in parallel.

## Agent 2: VERIFIER (Neon, Medium)

The verifier confirms 1:1 parity and is the only one who can mark a screen done.

**How to compare:**
- Run the reference with `npm run tauri dev` and the GPUI build side by side, at the same window size and scale factor, with the same instance, account and settings data (use the same app data directory).
- Capture every state from the inventory in both apps.
- Diff them pixel by pixel, for example with `compare -metric AE -fuzz 2%` from ImageMagick or a small Python script, and save the heatmaps to `rewrite/parity/<screen>/`.

**Pass rule:**
- Layout and geometry: at most 1px off.
- Colors: ΔE < 2.
- Text: same font, weight, size and wrapping.
- Glass and the 3D scene: same composition and colors. Allow only per-frame noise or the glint position.
- Animations: record 120 fps clips of both, then compare the timing curves and end states frame by frame.

**Report** each failure as: screen, state, element, expected vs actual, with the file and line of the Svelte or CSS source of truth and the heatmap path. Track all of it in `rewrite/PARITY.md` with a status per screen and state.

**Behavior parity** is part of the check too:
- Keyboard: Escape order, Enter and Escape when renaming, typeahead.
- Context menus and outside-click dismissal.
- Drag-and-drop of files.
- Both locales, pl and en.
- Long names, empty lists, offline errors, and busy or locked instances.

# Done means all of this is true

1. `rewrite/PARITY.md` shows every screen and state passed by the verifier.
2. The GPUI app does everything the Svelte app does. Nothing is stubbed and nothing is left as a TODO.
3. `cargo test --workspace` passes and clippy reports zero warnings. The Tauri reference app still works.
4. `rewrite/BENCHMARKS.md` compares the Tauri release build and the GPUI release build on the same machine, giving the median of 10 runs for each:
   - Cold start to first painted frame (log a monotonic timestamp at process start and at first paint) and warm start.
   - Idle RAM (RSS) after 30 s, and peak RAM while browsing Discover.
   - Idle CPU %.
   - Frame time p50/p99 while the glass backdrop and block animate, and while scrolling a long list.
   - App bundle size and binary size.
   - Lines of UI code (Svelte + TS + CSS + Tauri glue vs GPUI crate).
5. A short final report covers what was built, the decisions taken, any parity exceptions with the user's sign-off needed, and the benchmark table.

**Release builds:** build them only for benchmarking. Do not install anything into `/Applications` and do not create a DMG.
