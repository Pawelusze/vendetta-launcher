# Performance audit: Vendetta launcher

Do a deep performance audit of this project, then implement the improvements.

## Stack
- Tauri 2 desktop app. Rust backend in `src-tauri/` (edition 2024, tokio, reqwest, thiserror). Svelte 5 frontend in `src/` (runes, TypeScript, Vite).
- Frontend layout: `app/`, `features/*`, `ui/`, `state/` (rune stores), `ipc/` (Tauri `invoke` wrappers), `i18n/`, `render/` (WebGL glass backdrop, 3D block scene, textures), `utils/`.
- Backend layout: `app/` (setup, state, events, windows), `commands/` (one file per area), `auth/`, `console/`, `game/`, `instances/`, `modrinth/`, `runner/`.
- Toolchain: `export PATH=$HOME/.cargo/bin:$HOME/.local/node/bin:$PATH`.

## Goals, in priority order
1. **Startup time**, from launching the app to the first interactive frame.
   - Measure first, then fix. Areas to check:
     - Rust `setup` in `src-tauri/src/app/mod.rs` and `app/state.rs`: what runs synchronously before the window shows.
     - The window reveal timing (`reveal_main` is called right away and again after a delay).
     - `boot()` in `src/state/boot.ts`.
     - The initial JS bundle size and code splitting (`main.ts` loads `App` and the console window dynamically).
     - Fonts.
     - WebGL shader compilation in `render/glass.ts` and `render/scene.ts`.
     - Reading textures out of the game jar (`game/textures.rs`).
     - The version catalog load.
2. **Runtime smoothness.** Target a steady 60/120 FPS on the glass backdrop and the 3D block.
   - Check for per-frame allocations, unnecessary redraws, and work done while the window is hidden or idle.
   - Check layout thrashing and expensive CSS such as large `backdrop-filter` areas.
   - Animations must use only transform and opacity.
3. **Backend throughput.**
   - Downloads: concurrency, retries, connection reuse.
   - Hashing, JSON parsing, zip handling.
   - Blocking I/O on async threads.
   - Lock contention.
   - Modrinth request batching and caching.
   - Release profile settings in `Cargo.toml` (lto, codegen-units, opt-level, strip, panic).
4. **Memory.** Look for large caches without limits and repeated texture decoding.

## Rules
- Measure before and after each change. Report the numbers in a table: build size, bundle size, startup timings, FPS or frame time where possible.
- Behaviour, UI look and the IPC contract must not change. That covers command names, argument names, serialized shapes, and the event names `task-state`, `settings-changed`, `content-progress`, `console-lines` and `console-target`.
- Write clean, modern code: KISS, no speculative abstractions, no "what" comments. A short "why" comment is fine where it explains a deliberate workaround.
- Work in dev mode with `npm run tauri dev`. Do not build release bundles or DMGs unless a measurement truly needs a release binary, and if you build one, do not install it.
- Before finishing, everything must pass:
  - `cd src-tauri && cargo fmt --check && cargo clippy --all-targets` (zero warnings)
  - `cargo test`
  - `npm run check` (0 errors, 0 warnings)
  - `npx vite build`
- Finish with a report covering: the bottlenecks you found (ranked by impact), what you changed, the before/after numbers, and what you chose not to change and why.
