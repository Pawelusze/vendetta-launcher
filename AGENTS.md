# Vendetta - Agents Guide

Third-party Minecraft: Java Edition launcher, native Rust with GPUI.

## Layout
- `crates/core` (`cobble-core`) - accounts, instances, game files, Modrinth, running the game. Never depends on GPUI or the launcher.
- `crates/launcher` (`cobble-launcher`, binary `vendetta`) - the app: `features` (screens), `ui` (shared components), `state`, `render`, `i18n`.
- `render/metal` draws on macOS, `render/portable` on Linux and Windows. A visual change in one goes into the other too.
- `packaging` - icons and installers. `tools` - logo and in-game theme generators.

## Code
- KISS, YAGNI, early returns, and match the existing style. Plain structs and functions first; add traits, generics or macros only for a real need.
- No comments or doc comments. The only exception is `// TODO:` with one sentence of at most 15 words.
- No new `unwrap()` outside tests. In `core`, return `crate::error::Result`.
- Keep `unsafe` in the macOS code (`render/metal`, `app/macos.rs`, `anim.rs`).
- Never block the UI thread: run I/O and network on the `CoreBridge` runtime. `core` reports back only through `CoreEvent`.
- Keep views thin and put logic in `state` or `core`.
- Every UI text goes into both `i18n/pl.rs` and `i18n/en.rs`.
- OS-specific code goes behind `cfg` and must keep macOS, Linux and Windows compiling.

## Naming
- Names say what the type does. Avoid `Catalog`, `Snapshot`, `Blueprint` and `Definition` in new names.
- Booleans name the exact condition: `is_`, `has_`, `can_`.
- No types that differ only by a suffix or number.

## Git
- Commit or push only when asked.
- Title only, Conventional Commits style (`feat(launcher): ...`). No description, no co-author.
- The repo is public: no secrets or private data.

## Commands
```bash
cargo run -p cobble-launcher
cargo run -p cobble-launcher --features portable-render
packaging/macos/package.sh
```
The second one previews the Linux and Windows renderer on macOS. Build packages only when asked.

## Before Finishing
```bash
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
cargo test -p cobble-launcher --features portable-render
```
Leave unrelated files alone; the working tree may hold someone else's work.
