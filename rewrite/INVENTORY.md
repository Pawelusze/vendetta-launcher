# Vendetta Launcher — Authoritative Merged Inventory

Merged authoritative specification produced by `@verifier` from independent cross-check of `rewrite/INVENTORY_VERIFIER.md` and `rewrite/INVENTORY_BUILDER.md`. All parity checks in `rewrite/PARITY.md` are graded against this document.

---

## 1. Windows, Shell & Platform Configuration

### 1.1 Main Window
- Product name `Vendetta`, version `0.1.0`, bundle identifier `dev.cobble.launcher`, shared app data dir `~/Library/Application Support/dev.cobble.launcher` (`src-tauri/tauri.conf.json:3-5`).
- macOS geometry & chrome: `1200×780`, min `1020×680`, centered, initially `visible: false`, `titleBarStyle: "Overlay"`, `hiddenTitle: true`, `trafficLightPosition: { x: 18, y: 29 }`, `theme: "Dark"`, `backgroundColor: "#000000"` (`src-tauri/tauri.macos.conf.json:5-16`).
- Non-macOS fallback geometry: `1200×780`, min `880×580`, `decorations: false` (`src-tauri/tauri.conf.json:15-24`).
- Window state persistence: `SIZE | POSITION | MAXIMIZED` for main window, denylisting `"console"` (`src-tauri/src/app/mod.rs:23-26`).
- Single-instance enforcement: second launch unminimizes & focuses main window (`src-tauri/src/app/mod.rs:19-21`, `src-tauri/src/app/windows.rs:35-40`).
- Main window reveal flow: hidden at startup; frontend awaits `glassRenderer.settled` (or `160ms` timeout), sets `data-ready="true"`, flushes WebGL frame, invokes `reveal_window`; backend fallback reveals after `1500ms` (`src/styles/global.css:109-115`, `src/features/home/Stage.svelte:28,125-138`, `src-tauri/src/app/mod.rs:15,63-67`, `src-tauri/src/app/windows.rs:23-33`).
- Closing main window closes console window if open (`src-tauri/src/app/mod.rs:30-37`).
- Input sanitizer: `autocomplete="off"`, `spellcheck=false`, `autocorrect="off"`, `autocapitalize="off"` on all text inputs (`src/main.ts:17-23`).

### 1.2 Console Window
- Separate window label `"console"`, title `"Konsola"`, inner size `980×640`, min `640×380`, `Theme::Dark`, macOS `TitleBarStyle::Overlay` + `hidden_title(true)` (`src-tauri/src/app/windows.rs:8-11,42-53`, `src-tauri/src/commands/console.rs:7-19`).
- Re-opening console when already open focuses existing console window and updates target (`src-tauri/src/commands/console.rs:12-17`).

---

## 2. Design Tokens: Colors, Gradients, Shadows, Blurs, Radii & Opacities

### 2.1 Core CSS Tokens (`src/styles/global.css:1-66`)
| Token | Value | Source |
|---|---|---|
| `--bg` | `#030000` | `global.css:4` |
| `--panel` | `rgb(8 6 7 / 82%)` | `global.css:5` |
| `--raised` | `rgb(255 255 255 / 4%)` | `global.css:6` |
| `--raised-hover` | `rgb(255 255 255 / 7%)` | `global.css:7` |
| `--well` | `rgb(0 0 0 / 40%)` | `global.css:8` |
| `--well-hover` | `rgb(0 0 0 / 55%)` | `global.css:9` |
| `--scrim` | `rgb(3 0 0 / 60%)` | `global.css:10` |
| `--edge` | `rgb(255 255 255 / 8%)` | `global.css:12` |
| `--edge-strong` | `rgb(255 255 255 / 14%)` | `global.css:13` |
| `--edge-focus` | `rgb(255 255 255 / 40%)` | `global.css:14` |
| `--text` | `#fafafa` | `global.css:16` |
| `--soft` | `#d4d4d8` | `global.css:17` |
| `--muted` | `#a1a1aa` | `global.css:18` |
| `--faint` | `#71717a` | `global.css:19` |
| `--primary` | `rgb(255 255 255 / 95%)` | `global.css:21` |
| `--primary-hover` | `#ffffff` | `global.css:22` |
| `--on-primary` | `#030000` | `global.css:23` |
| `--accent` | `#e8172f` | `global.css:25` |
| `--accent-tint` | `rgb(232 23 47 / 14%)` | `global.css:26` |
| `--accent-line` | `rgb(232 23 47 / 55%)` | `global.css:27` |
| `--on-accent` | `#ffffff` | `global.css:28` |
| `--danger` | `#f87171` | `global.css:30` |
| `--warning` | `#fbbf24` | `global.css:31` |
| `--log-error` | `#fca5a5` | `global.css:32` |
| `--log-warning` | `#fcd34d` | `global.css:33` |
| `--surface` | `rgb(255 255 255 / 14%)` (`var(--edge-strong)`) | `global.css:35` |
| `--surface-hover` | `rgb(255 255 255 / 20%)` | `global.css:36` |
| `--rim` | `inset 0 0 0 1px var(--edge)` | `global.css:37` |
| `.framed` | `outline: 1px solid var(--edge); outline-offset: -1px` | `global.css:88-91` |
| `:focus-visible` | `outline: 2px solid var(--edge-focus); outline-offset: 2px` | `global.css:194-197` |

### 2.2 Radii & Superellipse (`src/styles/global.css:39-45,72`)
- Universal `corner-shape: superellipse(1.585)` (`global.css:72`); circular/pill controls use `corner-shape: round`.
- `--g2: 1.45`, `--r-xs: 4px`, `--r-s: 11.6px` (`8*1.45`), `--r-m: 17.4px` (`12*1.45`), `--r-l: 23.2px` (`16*1.45`), `--r-xl: 34.8px` (`24*1.45`), `--r-pill: 999px`.

### 2.3 Component Surfaces, Gradients, Shadows & Blurs
- `.liquid`: `var(--panel)`, `inset 0 0 0 1px var(--edge), 0 16px 40px rgb(0 0 0 / 50%)`, `backdrop-filter: saturate(180%) blur(20px)` (`global.css:199-207`).
- Danger outline button: border `rgb(248 113 113 / 35%)`, hover bg `/ 10%` + border `/ 55%`, armed bg `/ 18%` + border `/ 75%` + `weight: 600` (`global.css:278-295`).
- `ContextMenu`: `rgb(12 10 11 / 95%)`, `inset 0 0 0 1px var(--edge-strong), 0 16px 40px rgb(0 0 0 / 65%)`, `backdrop-filter: saturate(180%) blur(24px)`; danger hover/armed `rgb(248 113 113 / 12%)`; `hr` `0.5px` `var(--edge)` (`ContextMenu.svelte:35-82`).
- `Select` `.menu` & `CategoryPicker` `.deck`: `#141213`, border `var(--edge-strong)`, shadow `0 18px 44px rgb(0 0 0 / 80%)` / `0 20px 48px rgb(0 0 0 / 82%)` (`Select.svelte:208-222`, `CategoryPicker.svelte:125-141`).
- `ContentTab`: `.command-bar` `rgb(255 255 255 / 3.5%)` (focus-within `/ 5.5%` + `var(--edge-focus)`); `.switch` off `rgb(255 255 255 / 16%)`; `.row.off` `opacity: 0.42`; `.remove:hover` `color-mix(in srgb, var(--danger) 14%, transparent)` (`ContentTab.svelte:407-456,659-719`).
- `InstanceLook`: `.art::after` `linear-gradient(180deg, transparent 45%, rgb(0 0 0 / 70%) 100%)`; `.art.active` `0 0 0 2px var(--text)`; `.block.active` `var(--rim), 0 0 0 2px var(--accent)`; `.tick` bg `var(--text)`, stroke `#111`, shadow `0 2px 6px rgb(0 0 0 / 35%)` (`InstanceLook.svelte:176-275`).
- `InstanceScreenshots`: `.remove` `rgb(0 0 0 / 60%)` (`InstanceScreenshots.svelte:88-99`).
- `Discover`: `.covered` `linear-gradient(to left, transparent var(--cover), black calc(var(--cover) + 48px))`; `.thumb` `linear-gradient(105deg, black 48%, transparent 86%)` + black veil `0.16 → 0`; `.install` skew `-14deg`, bg `rgb(255 255 255 / 5%)`, sweep `var(--primary)` (`Discover.svelte:182-185,270-297,349-422`).
- `PackCover`: `.tone` `color-mix(in srgb, var(--tone, transparent) 34%, black)` (`PackCover.svelte:36-40`).
- `AccountHero`: `radial-gradient(70% 70% at 50% 34%, color-mix(in oklab, var(--tint) 70%, transparent), transparent 72%), linear-gradient(180deg, color-mix(in oklab, var(--tint) 22%, rgb(16 16 18)), rgb(14 14 16))`; `.floor` `radial-gradient(closest-side, rgb(0 0 0 / 55%), transparent)`; `.remove` `rgb(0 0 0 / 35%)` → `/ 55%` → `var(--danger)` (`AccountHero.svelte:39-120`).
- `SkinBust`: bottom mask `linear-gradient(to bottom, black 62%, transparent 96%)`; face shades `1.0/0.62/0.74/0.82/1.12/0.55`; tint fallback `rgb(60 60 70)` (`SkinBust.svelte:14-19,58,154-155`).
- `ProfileMenu`: Microsoft 4-color `#f25022/#7fba00/#00a4ef/#ffb900`; Prism `conic-gradient(from 200deg, #f4b14b, #e65d5d, #7b6cf0, #3fb7d7, #f4b14b)` (`ProfileMenu.svelte:126,352-358`).
- `Setup`: backdrop `radial-gradient(65% 55% at 50% 0%, rgb(255 255 255 / 4%), transparent 70%), var(--bg)`; card shadow `inset 0 0 0 1px var(--edge), 0 24px 64px rgb(0 0 0 / 60%)` (`Setup.svelte:192-207`).
- `NewInstance`: form shadow `inset 0 0 0 1px var(--edge), 0 24px 64px rgb(0 0 0 / 60%)`; banner fade `180deg` `rgb(3 0 0 / 8%) 0%`, `/ 42% 42%`, `/ 88% 78%`, `var(--bg) 100%`; close `rgb(8 6 7 / 55%)` + `blur(12px)` (`NewInstance.svelte:140-180`).
- `DropOverlay`: `.drop` `color-mix(in oklab, var(--tint) 7%, rgb(0 0 0 / 38%))`, inset `2px` (`80% tint + 20% white`) + `140px` (`45% tint`); unusable `rgb(140 140 150)`; fallback `hsl(214 70% 52%)`; `.orb` radial gradient + `0 10px 34px` glow (`DropOverlay.svelte:43-75`, `render/tint.ts:1`).
- `ConsoleWindow` & `logcolor.ts`: error bg `rgb(248 113 113 / 7%)`, warn bg `rgb(251 191 36 / 6%)`; 16 legacy/ANSI colors (`0:#6e6e73`..`f:#f4f4f6`) (`ConsoleWindow.svelte:403-452`, `logcolor.ts:7-26`).
- `Profiler`: `#profiler-fade` vertical `var(--accent)` `0.34 → 0`, stroke `2px` (`Profiler.svelte:81-84,195-202`).
- `Mascot`: glow `rgb(255 255 255 / 9% → 2.5% → 0%)`, shadow `rgb(0 0 0 / 30%)`, face shades `1.0/0.88/0.72/0.85/0.68` (`Mascot.svelte:35-39,95-98,146-149`).

---

## 3. Fonts & Typography
- **Geist Variable** (`--body`, weights `100..900`, `src/styles/fonts.css:1-17`, TTF in `vendetta-2/assets/fonts/Geist.ttf`): default body `14px`.
- **Unbounded Variable** (`--display`, weights `200..900`, `src/styles/fonts.css:19-35`, TTF in `vendetta-2/assets/fonts/Unbounded.ttf`): headings, `Label`, primary/outline buttons, `Segmented`, `Island` Play, `Stage` name, `AccountHero` name, `NewInstance` name, `Profiler` 48px numbers.
- **JetBrains Mono Variable** (`--mono`, weights `100..800`, `src/styles/mono.css:1-17`, TTF in `vendetta-2/assets/fonts/JetBrainsMono.ttf`): `SettingsPanel` `code` (`11px`, lh `1.5`), `ConsoleWindow` `.lines` (`12px`, lh `1.58`, tracking `-0.01em`, bold `600`).
- **Minecraft Bitmap Pixel Font** (`src/render/pixelfont.ts:1-208`, `src-tauri/src/game/textures.rs:24,295-324`):
  - Loaded from latest release client jar `assets/minecraft/font/include/default.json` + bitmap PNG atlases.
  - `PIXEL_LINE = 12`, `BASELINE = 10`, `SPACE_ADVANCE = 4`, `SHADOW_OFFSET = 1`, `DEFAULT_HEIGHT = 8`, advance `floor((lastInk + 1) * scale) + 1`.
  - Palette: `white` (`#ffffff`/`#3f3f3f`), `red` (`#ff5555`/`#3f1515`), `yellow` (`#ffff55`/`#3f3f15`), `ink` (`#000000`/none).
  - `ActionBar` (`GUI_SCALE = 2`, height `24px`); 3D Oak Sign (`TITLE_SCALE = 4`, `CAPTION_SCALE = 2`, `ROOMY_CAPTION_SCALE = 3`, `SIGN_LINE_WIDTH = 58`, caption `alpha = 0.72`, `256×128`).
- **Type Scale**: `11 / 12 / 13 / 14 / 16 / 20 / 24 / 48px`, `--tight: -0.03em`, `--eyebrow-track: 0.08em`; `tabular-nums` on all numeric readouts, counts, versions, and timestamps.

---

## 4. Animations & Motion Curves
- `--ease: cubic-bezier(0.2, 0.8, 0.2, 1)` (`global.css:61`); `@media (prefers-reduced-motion: reduce)` disables all CSS transitions/animations (`global.css:439-446`) and freezes `Mascot` (`Mascot.svelte:77`).
- Key custom curves (must be exact, never approximated):
  - `Segmented` thumb: `280ms cubic-bezier(0.3, 0.7, 0.2, 1)` (`Segmented.svelte:86-88`)
  - `Stage` slot & `.play` shift: `380ms cubic-bezier(0.25, 0.75, 0.25, 1)` (`Stage.svelte:362,475`)
  - `Island` morph: `560ms cubic-bezier(0.34, 1.36, 0.5, 1)` (width/height), `400ms ease` (padding), children `appear 360ms ease-out 120ms both` (`Island.svelte:137-158`)
  - `ContentTab` trash lid: `200ms cubic-bezier(0.3, 1.6, 0.5, 1)` (`ContentTab.svelte:430`)
  - `InstanceLook` tick pop: `260ms cubic-bezier(0.3, 1.6, 0.5, 1)`; block stand: `260ms cubic-bezier(0.3, 1.5, 0.5, 1)` (`InstanceLook.svelte:236,278`)
  - `DropOverlay` card rise: `260ms cubic-bezier(0.2, 0.9, 0.3, 1.2)`; orb bob: `1.6s ease-in-out infinite` (`DropOverlay.svelte:63,76`)
  - `GlassRenderer`: art crossfade `520ms` smoothstep; panel hover `0.22/frame`; glint glide `0.21` (pointer) / `0.096` (rest); spot `0.144`; `GLINT_REST = 0.8` (`render/glass.ts:26-63,521-527`).
  - `Scene`: carousel `1 - exp(-11*dt)`, shift `1 - exp(-10*dt)`, look `1 - exp(-14*dt)`, hop `340ms sin(p*π)*0.42`, arm swing `sin(now/900)*3.5°`, resting throttle `33ms` (`render/scene.ts:42-46,710-721,914-925`).
  - All other transitions & keyframes per `INVENTORY_VERIFIER.md §3` and `INVENTORY_BUILDER.md §4`.

---

## 5. GPU Renderers (`render/glass.ts` & `render/scene.ts`)
- **`GlassBackdrop`** (`render/glass.ts:1-692`): exact GLSL shader math (`HORIZON = 0.64`, `FOCUS_Y = 0.42`, `TARGET_LUMA = 0.2`, `DEFAULT_LIGHT = [0.5, -0.87]`, `96px` soft blur texture, `32px` exposure norm, `veil` `1.14` home / `0` discover / `0.34` console, `MAX_PANELS = 12`, refracting superellipse p=3 glass with RGB chromatic aberration for `shade < 1.0`, capsule glint+bloom+halo glass for `shade == 1.0`, final dither noise).
- **`Scene`** (`render/scene.ts:1-1122`): orthographic `TILT = 27°`, `SPIN = -42°`, `FLOOR = 74`, `FOOTER = 96`, `unit = clamp(min(w*0.2, (h-96)*0.235), 104, 270)`, exact `placement(offset)`, block shadow/bevel/ramp, framed pack icon (`256px`, `0.6` share), protruding status wool (`lime_wool`/`red_wool`), oak sign (`256×128`), download cracks (`0..9`), ghost `+` blocks, 6-part articulated player (64×64 modern + 64×32 legacy, slim/wide, pointer tracking, hop, shadow), `0.55×` FBO mirror + 12-tap Poisson blur (`MIRROR_BLUR = 0.075`, `* 0.27`), scissored by `visibleWidth()`.

---

## 6. Screens (1–9), Behavioral Rules & Edge Cases

All 9 screens and their subcomponents/states match `rewrite/PARITY.md` and the detailed sections of `INVENTORY_VERIFIER.md §6` and `INVENTORY_BUILDER.md §6`.

### Critical Behavioral Parity Rules (Verified Across Both Inventories)
1. **Escape Precedence Chain**:
   - Open `Select` / `ContextMenu` / `CategoryPicker` / inline rename (`stopPropagation` or `preventDefault`) → `IncompatibleDialog` / `ProjectSheet` / `NewInstance` / `SettingsPanel` → `ui.closeTopmost()` (`duplicating` → `profilesOpen` → `drawer`) → `Discover` (clears search text first, then switches to `home`).
   - In Console window: clears `search` if non-empty, else switches from `profiler` to `console` (`ConsoleWindow.svelte:220-224`).
2. **Typeahead** (`src/utils/typeahead.ts:4-15`):
   - Any printable single-char key (not Space, no Meta/Ctrl) focuses the visible search input when `!ui.settingsOpen && !ui.creating && !ui.profilesOpen`, no `[aria-modal='true']` exists, and focus is not in an input/textarea.
3. **Action Cooldown** (`src/utils/cooldown.ts:1-18`):
   - `600ms` per action key (`signIn`, `prism`, `demo`, `create`, `duplicate:<id>`, `import:<path>`, `export:<id>`, `play:<id>`, `remove:<file>`, `install:<id>`, `pack:<id>`, `update:<file>`); `disableIncompatibleAndPlay` resets `play:<id>` cooldown before relaunching (`content.svelte.ts:133`).
4. **Optimistic Content Toggle** (`src/state/content.svelte.ts:57-64,137-149`):
   - Toggles immediately in UI and serializes disk writes per file in `#flushToggle`, rolling back on failure.
5. **Notices & Error Handling** (`src/state/notices.svelte.ts`, `src/i18n/describe.ts`, `src/state/instances.svelte.ts:174-189`):
   - `authCancelled` is silent (`isSilent`).
   - `authNotConfigured` attaches a `Settings` action button (`ui.settingsOpen = true`).
   - `gameCrashed` attaches a `Show logs` action button (`reveal_game_log`).
   - `incompatibleMods` opens `IncompatibleDialog` instead of a toast.
   - `list_versions` failure attaches a `Retry` action button.
   - Toasts with an action do NOT auto-hide; toasts without an action auto-hide after `7000ms`.
6. **Two-Click Armed Destructive Actions**:
   - Instance delete (menu & settings), Content uninstall (`ContentMenu`), World delete, Screenshot delete, Account sign-out (`AccountHero`) and remove (`AccountMenu`) all require two clicks (first arms, blur resets where applicable, second executes).
7. **Localization (`pl` & `en`)**:
   - Default `pl`, live-switchable to `en` in Settings & Setup; 342 keys in `src/i18n/pl.ts` and `src/i18n/en.ts`; locale-aware formatting in `src/utils/format.ts` (`compactNumber`, `clockTime`, `decimal`, `gigabytes`, `playTime`).

---

## 7. Assets & IPC Summary
- **Assets**: 13 WebP era backgrounds (`src/assets/backgrounds/*.webp`), 3 variable fonts (Geist, Unbounded, JetBrains Mono), 8 shared SVG icons (`src/ui/icons.ts`), component-inline SVGs, `icon.svg`, `src-tauri/theme/` (16 dark-theme files), `src-tauri/src/auth/completed.html`, and runtime client-jar textures/skins/pixel-font atlases.
- **IPC**: 68 commands (`src-tauri/src/commands/mod.rs:19-88`, `src/ipc/api.ts:36-129`) and 5 events (`task-state`, `settings-changed`, `content-progress`, `console-lines`, `console-target`).
- **Phase 1 Decoupling Scope**: 4 backend files (`error.rs`, `runner/mod.rs`, `runner/tasks.rs`, `console/mod.rs`) replace `tauri::` with a small `CoreEvent` sink; `crates/core` has zero `tauri` dependency.
