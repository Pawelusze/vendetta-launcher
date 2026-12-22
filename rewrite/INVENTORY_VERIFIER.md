# Vendetta Launcher — Independent Verifier Inventory

Exhaustive, source-referenced inventory of the Tauri + Svelte 5 Vendetta launcher frontend (`src/`) and backend interface (`src-tauri/`). Every item includes exact `file:line` references.

---

## 1. Windows & Shell Geometry

### 1.1 Main Window
- **Title**: `"Vendetta"` (`src-tauri/tauri.conf.json:15`, `src-tauri/tauri.macos.conf.json:5`)
- **Identifier / App Data Dir**: `dev.cobble.launcher` → `~/Library/Application Support/dev.cobble.launcher` (`src-tauri/tauri.conf.json:5`)
- **Initial Size**: `1200×780` (`src-tauri/tauri.macos.conf.json:6-7`)
- **Min Size (macOS)**: `1020×680` (`src-tauri/tauri.macos.conf.json:8-9`; non-macOS `880×580` at `src-tauri/tauri.conf.json:18-19`)
- **macOS Chrome**: `titleBarStyle: "Overlay"`, `hiddenTitle: true`, `trafficLightPosition: { x: 18, y: 29 }`, `theme: "Dark"`, `backgroundColor: "#000000"`, `center: true`, `visible: false` (`src-tauri/tauri.macos.conf.json:10-16`)
- **Window State Persistence**: `SIZE | POSITION | MAXIMIZED` persisted via `tauri-plugin-window-state`; denylists `console` window (`src-tauri/src/app/mod.rs:23-26`)
- **Single Instance**: Focusing existing main window on relaunch (`src-tauri/src/app/mod.rs:19-21`)
- **Reveal Sequence**: Hidden until `reveal_window` IPC after `glassRenderer.settled` (max 160ms wait) + `glassRenderer.flush()` + `data-ready="true"` (`src/features/home/Stage.svelte:125-138`), with 1500ms backend fallback (`src-tauri/src/app/mod.rs:15,63-67`). Destroying main closes console window (`src-tauri/src/app/mod.rs:30-37`).
- **Shell Layout**: `display: grid; grid-template-rows: 56px minmax(0, 1fr); height: 100%` (`src/app/App.svelte:155-160`). Main area switches `home` (`Stage`) and `discover` (`Discover`) via `hidden` (`src/app/App.svelte:111-120`).

### 1.2 Console Window
- **Label**: `"console"`, **Title**: `"Konsola"` (`src-tauri/src/app/windows.rs:8`, `src-tauri/src/commands/console.rs:7`)
- **Size**: `980×640`, **Min Size**: `640×380`, `Theme::Dark`, macOS `TitleBarStyle::Overlay` + `hidden_title(true)` (`src-tauri/src/app/windows.rs:10-11,42-53`)
- **Entry**: `src/main.ts:27-31` mounts `ConsoleWindow.svelte` directly with `data-ready="true"`.

---

## 2. Design Tokens: Colors, Radii, Shadows, Blurs, Typography

### 2.1 Color Palette (`src/styles/global.css:4-37`)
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
| `--surface` | `var(--edge-strong)` (`rgb(255 255 255 / 14%)`) | `global.css:35` |
| `--surface-hover` | `rgb(255 255 255 / 20%)` | `global.css:36` |
| `--rim` | `inset 0 0 0 1px var(--edge)` | `global.css:37` |

Additional hardcoded component colors:
- `.menu` (`Select.svelte:216`, `CategoryPicker.svelte:136`): `#141213`
- `ContextMenu` (`ContextMenu.svelte:41`): `rgb(12 10 11 / 95%)`
- Danger button borders/fills (`global.css:279-294`): `rgb(248 113 113 / 35%)`, hover bg `/ 10%`, hover border `/ 55%`, armed bg `/ 18%`, armed border `/ 75%`
- ContextMenu danger hover/armed (`ContextMenu.svelte:69`): `rgb(248 113 113 / 12%)`
- ContentTab command-bar (`ContentTab.svelte:446,454`): `rgb(255 255 255 / 3.5%)`, focus-within `rgb(255 255 255 / 5.5%)`; switch off bg `rgb(255 255 255 / 16%)` (`ContentTab.svelte:697`)
- Console line tints (`ConsoleWindow.svelte:404,408`): error `rgb(248 113 113 / 7%)`, warn `rgb(251 191 36 / 6%)`
- Console legacy/ANSI colors (`src/features/console/logcolor.ts:7-24`): `0:#6e6e73`, `1:#7aa2f7`, `2:#73daca`, `3:#2ac3de`, `4:#f7768e`, `5:#bb9af7`, `6:#ff9e64`, `7:#c0caf5`, `8:#787c99`, `9:#60a5fa`, `a:#4ade80`, `b:#67e8f9`, `c:#f87171`, `d:#f472b6`, `e:#fde047`, `f:#f4f4f6`
- NewInstance close button (`NewInstance.svelte:178`): `rgb(8 6 7 / 55%)` + `blur(12px)`
- InstanceScreenshots remove button (`InstanceScreenshots.svelte:94`): `rgb(0 0 0 / 60%)`
- AccountHero remove pill (`AccountHero.svelte:103,113`): `rgb(0 0 0 / 35%)`, hover `rgb(0 0 0 / 55%)`, armed `var(--danger)`
- ProfileMenu Microsoft icon (`ProfileMenu.svelte:126`): `#f25022`, `#7fba00`, `#00a4ef`, `#ffb900`; Prism icon (`ProfileMenu.svelte:357`): `conic-gradient(from 200deg, #f4b14b, #e65d5d, #7b6cf0, #3fb7d7, #f4b14b)`
- DropOverlay fallback tint (`render/tint.ts:1`): `hsl(214 70% 52%)`; unusable tint (`DropOverlay.svelte:52`): `rgb(140 140 150)`

### 2.2 Radii & Superellipse (`src/styles/global.css:39-45,72`)
- Global `corner-shape: superellipse(1.585)` (`global.css:72`), overridden to `corner-shape: round` on pills/circles
- `--g2: 1.45` (`global.css:39`)
- `--r-xs: 4px` (`global.css:40`)
- `--r-s: calc(8px * 1.45)` = `11.6px` (`global.css:41`)
- `--r-m: calc(12px * 1.45)` = `17.4px` (`global.css:42`)
- `--r-l: calc(16px * 1.45)` = `23.2px` (`global.css:43`)
- `--r-xl: calc(24px * 1.45)` = `34.8px` (`global.css:44`)
- `--r-pill: 999px` (`global.css:45`)

### 2.3 Shadows, Blurs, Hairlines, Gradients
- `.framed`: `outline: 1px solid var(--edge); outline-offset: -1px` (`global.css:88-91`)
- `.liquid`: `background: var(--panel); box-shadow: inset 0 0 0 1px var(--edge), 0 16px 40px rgb(0 0 0 / 50%); backdrop-filter: saturate(180%) blur(20px)` (`global.css:199-207`)
- `ContextMenu`: `box-shadow: inset 0 0 0 1px var(--edge-strong), 0 16px 40px rgb(0 0 0 / 65%); backdrop-filter: saturate(180%) blur(24px)` (`ContextMenu.svelte:42-46`)
- `Select` menu: `box-shadow: inset 0 0 0 1px var(--edge-strong), 0 18px 44px rgb(0 0 0 / 80%)` (`Select.svelte:217-219`)
- `CategoryPicker` deck: `box-shadow: inset 0 0 0 1px var(--edge-strong), 0 20px 48px rgb(0 0 0 / 82%)` (`CategoryPicker.svelte:137-139`)
- `Setup` card & `NewInstance` form: `box-shadow: inset 0 0 0 1px var(--edge), 0 24px 64px rgb(0 0 0 / 60%)` (`Setup.svelte:205-207`, `NewInstance.svelte:140-142`)
- `Setup` backdrop gradient: `radial-gradient(65% 55% at 50% 0%, rgb(255 255 255 / 4%), transparent 70%), var(--bg)` (`Setup.svelte:192-194`)
- `NewInstance` banner fade: `linear-gradient(180deg, rgb(3 0 0 / 8%) 0%, rgb(3 0 0 / 42%) 42%, rgb(3 0 0 / 88%) 78%, var(--bg) 100%)` (`NewInstance.svelte:163-169`)
- `InstanceLook` art fade: `linear-gradient(180deg, transparent 45%, rgb(0 0 0 / 70%) 100%)` (`InstanceLook.svelte:179`)
- `AccountHero` bg: `radial-gradient(70% 70% at 50% 34%, color-mix(in oklab, var(--tint) 70%, transparent), transparent 72%), linear-gradient(180deg, color-mix(in oklab, var(--tint) 22%, rgb(16 16 18)), rgb(14 14 16))` (`AccountHero.svelte:39-41`), floor shadow `radial-gradient(closest-side, rgb(0 0 0 / 55%), transparent)` (`AccountHero.svelte:57`)
- `Discover` right cover mask: `linear-gradient(to left, transparent var(--cover), black calc(var(--cover) + 48px))` (`Discover.svelte:183-184`); thumb mask: `linear-gradient(105deg, black 48%, transparent 86%)` (`Discover.svelte:275-276`)
- `SkinBust` bottom mask: `linear-gradient(to bottom, black 62%, transparent 96%)` (`SkinBust.svelte:154-155`)
- `DropOverlay` bg/glow/orb: `color-mix(in oklab, var(--tint) 7%, rgb(0 0 0 / 38%))`, `inset 0 0 0 2px color-mix(in oklab, var(--tint) 80%, white 20%)`, `inset 0 0 140px color-mix(in oklab, var(--tint) 45%, transparent)`, orb `radial-gradient(circle at 50% 35%, color-mix(in oklab, var(--tint) 75%, white 25%), var(--tint))` + `0 10px 34px color-mix(in oklab, var(--tint) 55%, transparent)` (`DropOverlay.svelte:43-46,74-75`)
- `Profiler` SVG area gradient: vertical `var(--accent)` opacity `0.34` → `0` (`Profiler.svelte:81-84`)
- Focus ring (`:focus-visible`): `outline: 2px solid var(--edge-focus); outline-offset: 2px` (`global.css:194-197`)

### 2.4 Fonts & Typography (`src/styles/fonts.css`, `src/styles/mono.css`, `src/styles/global.css:47-65`)
1. **Geist Variable** (`--body`, `fonts.css:1-17`): woff2-variations, weights `100..900` (latin + latin-ext), default body `14px` (`--size-base`), `-webkit-font-smoothing: antialiased`.
2. **Unbounded Variable** (`--display`, `fonts.css:19-35`): woff2-variations, weights `200..900` (latin + latin-ext). Used for `h1/h2/h3` (weight `600`, letter-spacing `-0.03em`), `.eyebrow` / `Label` (`11px`, weight `500`, tracking `0.08em`, uppercase), `Label` title (`24px`, weight `600`, lh `1.15`, tracking `-0.03em`), `.btn.primary`/`.btn.outline` (`13px`, tracking `-0.01em`), `Segmented` (`13px`, weight `500`, tracking `-0.01em`), `Island` `.play` (`20px`, weight `600`, tracking `-0.03em`), `Stage` `.name` (`clamp(22px, 2.8vw, 30px)`, weight `600`, lh `1.12`, tracking `-0.03em`), `AccountHero` name (`20px`, weight `600`), `Profiler` big number (`48px`, weight `600`, lh `1.1`, `tabular-nums`), `NewInstance` name (`24px`, weight `600`).
3. **JetBrains Mono Variable** (`--mono`, `mono.css:1-17`): woff2-variations, weights `100..800` (latin + latin-ext). Used in `SettingsPanel` `code` (`11px`, lh `1.5`) and `ConsoleWindow` `.lines` (`12px`, lh `1.58`, tracking `-0.01em`, bold `600`).
4. **Minecraft Pixel Font** (`src/render/pixelfont.ts:1-208`, `src-tauri/src/game/textures.rs:24,295-324`):
   - Loaded from latest release client jar `assets/minecraft/font/include/default.json` + bitmap atlases.
   - Constants: `PIXEL_LINE = 12`, `BASELINE = 10`, `SPACE_ADVANCE = 4`, `SHADOW_OFFSET = 1`, `DEFAULT_HEIGHT = 8`.
   - Colors (`pixelfont.ts:6-11`): `white` (`#ffffff` / shadow `#3f3f3f`), `red` (`#ff5555` / shadow `#3f1515`), `yellow` (`#ffff55` / shadow `#3f3f15`), `ink` (`#000000` / no shadow).
   - Used in `ActionBar.svelte` (`GUI_SCALE = 2`, canvas height `24px`, `ActionBar.svelte:5,33`) and 3D block sign (`TITLE_SCALE = 4`, `CAPTION_SCALE = 2`, `ROOMY_CAPTION_SCALE = 3`, `SIGN_LINE_WIDTH = 58`, `textures.ts:255-259,307-360`).
- **Size Scale** (`global.css:50-59`): `--size-xs: 11px`, `--size-sm: 12px`, `--size-md: 13px`, `--size-base: 14px`, `--size-lg: 16px`, `--size-xl: 20px`, `--size-2xl: 24px`, `--size-4xl: 48px`, `--tight: -0.03em`, `--eyebrow-track: 0.08em`.

---

## 3. Animations & Motion Inventory

Global reduced-motion rule: `@media (prefers-reduced-motion: reduce)` disables all CSS animations & transitions (`global.css:439-446`); `Mascot.svelte:77` also checks reduced motion.

| Element / Effect | Property | Duration | Easing | Delay / Notes | Source |
|---|---|---|---|---|---|
| Default `--ease` | — | — | `cubic-bezier(0.2, 0.8, 0.2, 1)` | Shared token | `global.css:61` |
| Input focus | `box-shadow`, `background-color` | `140ms` | `var(--ease)` | — | `global.css:151` |
| `.btn` | `color` | `140ms` | `var(--ease)` | — | `global.css:219` |
| `.btn.primary` / `.outline` | `background-color`, `box-shadow`, `color` / `transform` | `140ms` / `120ms` | `var(--ease)` | Active: `scale(0.97)` | `global.css:239-243,256-259` |
| `.circle` | `background-color`, `color` | `140ms` | `var(--ease)` | — | `global.css:375-377` |
| `.overlay` | `fade-in` (`opacity: 0 → 1`) | `140ms` | `ease-out` | — | `global.css:411-415,436` |
| `Select` / `ContextMenu` | `menu-in` (`opacity: 0`, `translateY(-3px)`) | `110ms` | `ease-out` | — | `global.css:417-422`, `Select.svelte:221`, `ContextMenu.svelte:47` |
| `Select` chevron | `transform` (`rotate(180deg)`) | `140ms` | `var(--ease)` | — | `Select.svelte:201-206` |
| `Segmented` thumb | `transform`, `width` | `280ms` | `cubic-bezier(0.3, 0.7, 0.2, 1)` | Enabled after 1st rAF (`ready`) | `Segmented.svelte:31,85-89` |
| `Segmented` button | `color` | `140ms` | `var(--ease)` | — | `Segmented.svelte:103` |
| `Checkbox` box | `background-color` | `140ms` | `var(--ease)` | — | `Checkbox.svelte:40` |
| `EmptyState` | `rise` (`opacity: 0`, `translateY(6px)`) | `420ms` | `var(--ease)` | `both` | `EmptyState.svelte:28,53-58` |
| `Navbar` icon | `color`, `background-color`, `box-shadow` | `140ms` | `var(--ease)` | — | `Navbar.svelte:85-88` |
| `Stage` canvas | `opacity` (`receded` → `0`) | `200ms` | `ease-out` | — | `Stage.svelte:342-347` |
| `Stage` slot & `.play` | `transform` | `380ms` | `cubic-bezier(0.25, 0.75, 0.25, 1)` | — | `Stage.svelte:362,475` |
| `Stage` hint / bar | `opacity` / `fade-in` | `140ms` | `var(--ease)` / `ease-out` | — | `Stage.svelte:381,391` |
| `Island` morph | `width`, `height` / `padding` | `560ms` / `400ms` | `cubic-bezier(0.34, 1.36, 0.5, 1)` / `ease` | `176×54` → `300×54` → `width×62` | `Island.svelte:137-154` |
| `Island` children | `appear` (`opacity: 0`, `scale(0.94)`) | `360ms` | `ease-out` | Delay `120ms`, `both` | `Island.svelte:156-158,341-346` |
| `Island` `.play` | `transform` | `140ms` | `var(--ease)` | Hover `scale(1.04)`, active `scale(0.97)` | `Island.svelte:170-179` |
| `Island` spinner | `spin` (`rotate(0 → 270deg)`) | `900ms` | `linear` | `infinite` (note `global.css:424-428` rotates to `270deg`) | `Island.svelte:284-286` |
| `Island` progress arc | `stroke-dasharray` | `600ms` | `ease` | — | `Island.svelte:276-278` |
| `InstanceDrawer` | `fade-in` | `200ms` | `ease-out` | — | `InstanceDrawer.svelte:144` |
| `ContentTab` trash lid | `transform` (`rotate(14deg) translateY(-1px)`) | `200ms` | `cubic-bezier(0.3, 1.6, 0.5, 1)` | Origin `15.5px 6px` | `ContentTab.svelte:428-435` |
| `ContentTab` skeleton | `shimmer` (`opacity: 0.45 ↔ 1`) | `1.2s` | `ease-in-out` | `infinite`, stagger `index * 90ms` | `ContentTab.svelte:354,569-570,591-599` |
| `ContentTab` switch | `background-color`, knob `transform` (`14px`) | `140ms` | `var(--ease)` | — | `ContentTab.svelte:698,713,718` |
| `CategoryPicker` deck | `deck-in` (`opacity: 0`, `translateY(-4px)`) | `120ms` | `var(--ease)` | Caret `160ms var(--ease)` | `CategoryPicker.svelte:99,140-148` |
| `InstallButton` ring/arrow | `spin` `900ms linear`, `nudge` `1s ease-in-out` (`translateY(1.5px)`), `stroke-dashoffset` `260ms ease` | — | — | `infinite` | `InstallButton.svelte:67,71,82-89` |
| `InstanceLook` art/tick/block | Art `transform` `220ms`/`400ms var(--ease)`; tick `pop` `260ms cubic-bezier(0.3, 1.6, 0.5, 1)`; block stand `260ms cubic-bezier(0.3, 1.5, 0.5, 1)` (`translateY(-3px) rotate(-3deg)`) | — | — | — | `InstanceLook.svelte:163,173,236,278,282` |
| `Discover` row/install | `box-shadow` `160ms`, thumb overlay `180ms`, install fill `scaleX(0→1)` `260ms var(--ease)`, hover arrow `drop` `900ms var(--ease) infinite` | — | — | Skew `-14deg` | `Discover.svelte:252,292,350,370,387-406` |
| `ProjectSheet` | `fade-in` `140ms ease-out`; thumb opacity `140ms var(--ease)` | — | — | — | `ProjectSheet.svelte:178,210` |
| `ProfileMenu` panel | `drop` (`opacity: 0`, `translateY(-4px) scale(0.98)`) | `220ms` | `var(--ease)` | Origin `top right`; caret `200ms ease` | `ProfileMenu.svelte:187,218-219,391-396` |
| `AccountHero` tint | `--tint` | `400ms` | `ease` | — | `AccountHero.svelte:42` |
| `SkinBust` | `breathe` (`translateY(-1.5px)`) `4.2s ease-in-out infinite`; `look` (`rotateY 0→14→-10→0deg`) `7s ease-in-out infinite` | — | — | — | `SkinBust.svelte:163,180,191-208` |
| `SettingsPanel` | `fade-in` `180ms ease-out` | — | — | — | `SettingsPanel.svelte:172` |
| `Setup` | `fade-in` `220ms ease-out`; step bars `background-color 200ms ease` | — | — | — | `Setup.svelte:195,231` |
| `NewInstance` banner img | `fade-in` `400ms ease-out` | — | — | Re-keyed on `art` change | `NewInstance.svelte:81-83,157` |
| `DropOverlay` | Backdrop `fade-in` `180ms ease-out`; card `rise` `260ms cubic-bezier(0.2, 0.9, 0.3, 1.2)`; orb `bob` `1.6s ease-in-out infinite` (`translateY(-4px)`) | — | — | — | `DropOverlay.svelte:48,63,76,99-110` |
| `GlassRenderer` (JS/GL) | Art crossfade `520ms` smoothstep; panel hover ease `0.22/frame`; glint glide `0.21` (pointer) / `0.096` (rest); spot `0.144`; `GLINT_REST = 0.8` | — | — | `dtScale = dt/16.667` | `render/glass.ts:26,32,54-61,521-527` |
| `Scene` (JS/GL) | Carousel `view` exp `-11*dt`; `shift` exp `-10*dt`; head/lean exp `-14*dt`; hop `340ms` `sin(p*π)*0.42`; arm swing `sin(now/900)*3.5°`; resting throttle `33ms` | — | — | — | `render/scene.ts:42-46,710,720-721,914-925` |
| `Mascot` (Canvas 2D) | Bob `sin(t*2.0)*unit*0.75`, shadow `1 - sinBob*0.06`, 9 tentacles sway `sin(t*2.4 + phase)*0.14` | — | — | — | `Mascot.svelte:130-166` |

---

## 4. GPU Shaders & Custom Renderers

### 4.1 `GlassBackdrop` (`src/render/glass.ts`, `src/features/shell/GlassBackdrop.svelte`)
- Full-viewport WebGL canvas (`alpha: false, antialias: false`, `MAX_RATIO = 2`, `MAX_PANELS = 12`, `CACHED_LAYERS = 4`, `FOCUS_Y = 0.42`, `TARGET_LUMA = 0.2`, `DEFAULT_LIGHT = [0.5, -0.87]`, `LIGHT_STEP = 0.012`).
- Soft texture: `96px` wide downscale; exposure normalized from `32px` luma sample: `min(1, 0.2 / meanLuma)`.
- Veil: `1.14` on Home (`App.svelte:25`), `0` on Discover (`App.svelte:25`), `0.34` on Console (`ConsoleWindow.svelte:227`).
- Fragment shader (`glass.ts:69-224`):
  - `sky()`: radial falloff around `(0.5, 0.36)` scaled `(0.68, 1.0)`, saturation `1.12`, `* 0.7 * smoothstep(0.02, 0.16, y)`.
  - `stage()`: horizon at `0.64`, mirrored wave reflection below (`sin(px.y * 0.42) * below * 12.0`, `reach`, `span`, `* 0.36`).
  - Glass panels (`shade < 1.0`, e.g. Drawer / SettingsPanel / ProjectSheet with `radius: 26, shade: 0.13`): superellipse p=3 SDF (`pow(m.x^3 + m.y^3, 1/3)`), analytical gradient, quartic bezel refraction (`ior = 1/1.5`), RGB chromatic aberration (`0.97, 1.0, 1.03`), desaturation `0.3`, sheen & rim highlight.
  - Pill/Island glass (`shade >= 1.0`, `Island` with `radius: 0, shade: 1, track: true`): circular cap SDF, inner depth (`* 0.12`), wall darkening, pointer-tracked glint + bloom (`sigma = 34px`) + outer halo (`exp(-d/2.5)`).
  - Final dither noise `(noise - 0.5) / 255.0`.

### 4.2 3D Block & Player Scene (`src/render/scene.ts`, `src/render/blocks.ts`, `src/render/textures.ts`)
- WebGL (`alpha: true, antialias: true, premultipliedAlpha: true`, `MAX_PIXEL_RATIO = 2`).
- Camera: orthographic projection (`2/w, 2/h, -1/8192`), `TILT = 27°`, `SPIN = -42°`, `FLOOR = 74`, `FOOTER = 96`, `unit = clamp(min(w*0.2, (h-96)*0.235), 104, 270)` (`Stage.svelte:19-26,82-83`, `scene.ts:37-39,534-540`).
- Carousel placement (`scene.ts:399-411`): `shift = d<1 ? d*1.62 : 1.62+(d-1)*1.08`, `size = d<1 ? 1-0.42*d : max(0.38, 0.58-(d-1)*0.1)`, `vanish = clamp((3.2-d)/0.6, 0, 1)`, `dim = max(0.24, 1-d*0.4)`.
- Block features: ground shadow quad (`0.13 * fade`), top/front/right faces (`shade 1.0 / 0.8 / 0.6`), vertical ramp (`-0.5, 1, 0.66`), edge bevel (`0.07`), framed pack icon (`FRAMED_SIZE = 256`, `FRAME_SHARE = 0.6`, birch planks + item frame), status protrusion (`lime_wool` running / `red_wool` crashed, `STATUS_HALF_WIDTH = 0.115`, `STATUS_DEPTH = 0.14`), oak sign (`256×128`, `SIGN_HALF_WIDTH = 0.45`, `SIGN_BOTTOM = -0.185`, `SIGN_TOP = 0.265`, `SIGN_DEPTH = 0.095`, pixel font title + caption), crack overlay (`destroy_stage_0..9` during download), ghost "+" blocks at `-1` and `len` (`ghost = 1.0` / `1.8` hovered).
- Player model (`scene.ts:348-397,898-971`): 64×64 modern (with overlays) & 64×32 legacy skins, wide (4px arm) & slim (3px arm), `BODY_YAW = 24°`, `HEAD_YAW = 8°`, pointer-tracked head (`±44°` yaw, `±26°` pitch) and body lean (`±7°`), idle arm swing, hop on switch, shadow on block top.
- Mirror reflection (`scene.ts:973-1065`): rendered at `0.55×` resolution into FBO, blurred with 12-tap Poisson kernel (`MIRROR_BLUR = 0.075`, `* 0.27`), blitted onto main canvas scissored by `visibleWidth()` (excludes open drawer/settings panel).

---

## 5. Assets Inventory

### 5.1 Bundled WebP Backgrounds (`src/assets/backgrounds/`, `src/render/art.ts:1-50`)
13 files: `deep-freeze.webp` (default, ≥26.4), `wilderness-bound.webp` (≥26.3), `chaos-cubed.webp` (≥26.2), `tiny-takeover.webp` (≥26.1), `mounts-of-mayhem.webp` (≥1.21.11), `copper-age.webp` (≥1.21.9), `chase-the-skies.webp` (≥1.21.6), `spring-to-life.webp` (≥1.21.5), `garden-awakens.webp` (≥1.21.4), `tricky-trials.webp` (≥1.21), `anniversary.webp` (≥1.19), `java-edition.webp` (≥1.17, fallback), `nether-update.webp` (≥1.16).

### 5.2 Bundled Fonts (`package.json`, `src/styles/fonts.css`, `src/styles/mono.css`)
- `@fontsource-variable/geist` (`geist-latin-wght-normal.woff2`, `geist-latin-ext-wght-normal.woff2`)
- `@fontsource-variable/unbounded` (`unbounded-latin-wght-normal.woff2`, `unbounded-latin-ext-wght-normal.woff2`)
- `@fontsource-variable/jetbrains-mono` (`jetbrains-mono-latin-wght-normal.woff2`, `jetbrains-mono-latin-ext-wght-normal.woff2`)

### 5.3 Inline SVG Icons
- `src/ui/icons.ts:1-11`: `close`, `plus`, `download`, `folder`, `check`, `chevron`, `minimize`, `maximize` (16×16 viewBox, rendered by `Icon.svelte` at `size = round(7 * scale + 2)`).
- Custom inline SVGs: `Navbar.svelte:29-47` (update, console, settings), `InstanceDrawer.svelte:103-106` (gear), `ContentTab.svelte:255-258` (search), `ContentTab.svelte:301-305` (animated trash), `InstallButton.svelte:17-21` (progress ring + arrow), `Island.svelte:100,108-111,116` (console, progress ring, close), `ProfileMenu.svelte:85,126` (caret, Microsoft), `Setup.svelte:71-77` (Vendetta cube logo), `NewInstance.svelte:95,101` (prev/next chevrons), `DropOverlay.svelte:29` (drop arrow), `InstanceLook.svelte:33` (tick), `Profiler.svelte:79-112` (area charts).

### 5.4 Dynamic Game Jar & Remote Assets
- Minecraft client jar textures via `game_textures`: all blocks in `blockCatalog` (`src/render/blocks.ts:38-163`), `block/birch_planks`, `block/item_frame`, `gui/signs/oak`, `block/oak_planks`, `block/lime_wool`, `block/red_wool`, `block/destroy_stage_0..9`, `entity/player/{wide,slim}/{steve,alex,ari,efe,kai,makena,noor,sunny,zuri}`, `entity/ghast/{happy_ghast,ghast}`, bitmap font atlases from `assets/minecraft/font/include/default.json`.
- Player skins from `https://textures.minecraft.net/...` via `skin_texture`.
- Modrinth icons & gallery images from `https://cdn.modrinth.com/...`.
- Local instance files via asset protocol: `$APPDATA/instances/*/game/screenshots/*.png`, `$APPDATA/instances/*/game/saves/*/icon.png`.

---

## 6. Screens, Panels, Dialogs, Menus & States (9-Screen Breakdown)

### Screen 1: Window Shell, Title Bar, Glass Backdrop
- Components: `App.svelte`, `GlassBackdrop.svelte`, `Navbar.svelte`, `Segmented.svelte`, `WindowControls.svelte` (non-macOS only).
- Header height `56px` (`App.svelte:158`), macOS `padding-left: 92px` (`Navbar.svelte:66-68`), `padding-right: 22px`, `data-tauri-drag-region`.
- Left: `Segmented` (`Home` / `Modpacks`). Right: update icon, console icon (disabled when no selected instance), settings icon, `ProfileMenu` pill.
- States: Home vs Discover active tab (sliding thumb), icon hover (`--raised` + `--rim`), console icon disabled (`--faint`), backdrop veil `1.14` (home) vs `0` (discover), art crossfade, pointer-reactive glass lighting.

### Screen 2: Home Stage with 3D Block
- Components: `Stage.svelte`, `Island.svelte`, `ActionBar.svelte`, `InstanceTags.svelte`, `InstanceMenu.svelte`.
- Grid: `minmax(0, 1fr) 96px` (`Stage.svelte:331`).
- 3D scene: carousel of instances + ghost "+" blocks on both ends + player skin standing on selected block + blurred floor mirror + cracks on download + status wool protrusion + oak sign.
- Interactions: click center block toggles drawer, click side block selects & hops, click ghost opens `NewInstance`, wheel (`WHEEL_STEP_MS = 170`) & `ArrowLeft`/`ArrowRight` navigate, right-click opens `InstanceMenu`, pointer moves player head/body.
- Footer: left `.identity` (hidden via `.hidden` visually, inline rename input when renaming; `Enter` commits, `Escape` cancels), center `.play` (`Island`), right empty (or `Install a modpack` when no instances exist, with center `New instance` button).
- `Island` states:
  - Idle (`176×54`): `Play` button (hover `scale(1.04)`, active `scale(0.97)`, disabled `opacity: 0.4` when busy/signingIn).
  - Working (`300×54`): `preparing` / `downloading` (`N%`, ring progress) / `starting`; cancel `×` button shown for `preparing`/`downloading`.
  - Running (`clamp(260, room, 576)×62`): 32px `Avatar`, `CPU` (`yellow` when ≥85%), `RAM` (shown ≥430px, `yellow` when ≥85%), `DISK` (shown ≥540px), console round button (`42×42`), red `Quit` button (`42px` height, hover `brightness(1.18)`).
- `ActionBar` (pixel font): shown below block when `running` (`Running (Time: ...)`, white) or hovered while `crashed` (`Crashed`, red); hover hint `Click to Manage` / `Close` on center idle block.
- Shift when drawer/settings open: `-panelWidth / 2`, scene scissored by `panelWidth + 12`.

### Screen 3: Instance Drawer (All Tabs)
- Components: `InstanceDrawer.svelte`, `ContentTab.svelte`, `CategoryPicker.svelte`, `ContentMenu.svelte`, `InstallButton.svelte`, `InstanceIcon.svelte`, `InstanceWorlds.svelte`, `InstanceScreenshots.svelte`, `InstanceLook.svelte`, `InstanceSettings.svelte`, `InstanceVersions.svelte`, `MemoryField.svelte`, `InstanceMenu.svelte`, `BlockThumb.svelte`, `EmptyState.svelte`, `Mascot.svelte`.
- Geometry: `position: absolute; top: 4px; right: 12px; bottom: 12px; width: clamp(450, 44% of stageWidth, 480); padding: 18px 18px 8px 22px; border-radius: var(--r-xl)`, glass `{ radius: 26, shade: 0.13 }`.
- Header: `46px` `InstanceIcon`, clickable title (inline rename `Enter` blurs/commits, `Escape` cancels), right-click opens `InstanceMenu` (`manage: false`), `30×30` close circle.
- Tabs: `Segmented plain` (`Mods`, `Textures`, `Shaders`, `Worlds`, `Screenshots`, `Look`) + `30×30` gear button (`Settings`). Default tab: `mod` if loader present, else `resourcepack`.
- **Content tabs (`mod`/`resourcepack`/`shader`)**:
  - Vanilla instance on `mod` tab: `EmptyState` (`box` mascot, `Mods need a loader`).
  - Command bar (`40px` height): search icon, `typeahead` search input, quiet `Select` for sort (`relevance/downloads/updated/newest`), and for mods: divider + quiet `Select` for side (`any/client/server/both`).
  - Locked banner (`--warning`) when instance busy.
  - Iris banner on `shader` tab for Fabric/Quilt/NeoForge when Iris (`YL57xq9U`) not installed.
  - Installed section: collapses to 6 rows (`Show all (N)`), `Update all (N)` button, per-row `34px` icon, title, update badge (red dot + version), `Update` button, `34×20` toggle switch, animated trash button, off-state (`opacity: 0.42`), inline dependent-mod warning banner (`Cancel` / `Anyway`), right-click `ContentMenu` (`Open on Modrinth`, `Show in folder`, `Enable/Disable`, armed `Uninstall` / `Uninstall for sure?`).
  - Discover section: `CategoryPicker` (2-col `340px` deck + clear `×`), Modrinth hit rows with side tag pill (`Client`/`Server`/`Client + server`) and `InstallButton` (idle download icon, busy progress ring + bouncing arrow), `Show more`, 4-row shimmering skeleton, offline `EmptyState` (`signal` + `Retry`), empty `EmptyState` (`question`).
  - Footer source note with `CurseForge` and `imported` file-picker links.
- **Worlds tab**: list of `58px` rows (`40px` icon or placeholder, name, date, open-folder circle, two-click armed delete circle), or `EmptyState` (`globe` happy ghast).
- **Screenshots tab**: `repeat(auto-fill, minmax(150px, 1fr))` 16:9 grid, hover zoom `scale(1.04)`, top-right `28×28` armed delete circle, or `EmptyState` (`camera` happy ghast).
- **Look tab**: `Segmented` (`Background` / `Block on stage`). Background grid (`150px` min, 16:10, `Automatic` + 13 arts, white active ring + checkmark badge). Block view: current block pedestal (`56px` `BlockThumb`, `Use automatic` button when custom), pill search, grid (`64px` min, `44px` `BlockThumb`, red active ring + tick, hover lift+tilt), or `EmptyState` (`question`).
- **Settings tab**: grouped sections (`General`: Name, `InstanceVersions` [MC version, Loader, Loader version, LWJGL, warnings, `Switch to X` button], Memory Auto/Custom + `MemoryField`; `Commands`: preLaunch/postExit/wrapper; `Notes`: textarea max 20000; `Backup and export`: Duplicate, Export `.zip`/`.mrpack`, Open folder; `Removal`: armed Delete).

### Screen 4: Discover & Project Sheet
- Components: `Discover.svelte`, `PackCover.svelte`, `ProjectSheet.svelte`.
- Max width `1120px` centered; right-edge fade mask when `ProjectSheet` (`512px`) or `SettingsPanel` (`452px`) is open.
- Header: `54px` pill search (`typeahead`, autofocused when opening Discover), `Segmented` sort, `170px` category `Select` (10 pack tags + All), `150px` release version `Select`.
- Results: `104px` cards (`--raised`, `--rim`; hover `--raised-hover`, `--edge-strong`), `232px` angled-mask `PackCover` (16:9 or tinted color + 26% icon), `22px` icon + title + author, 2-line clamped description, download count, right skewed `-14deg` `112px` install strip (hover fills white `scaleX(1)` + bouncing arrow). Infinite scroll (`IntersectionObserver`, `400px` margin). Empty (`question`) & offline (`signal` + `Retry`) states. `Escape` clears search text first, then returns to `home`.
- `ProjectSheet`: right-aligned `min(500px, 100%)` glass panel (`radius: 26, shade: 0.13`, `padding: 56px 12px 12px` backdrop). Scrollable body: `PackCover` (`max-height: 36vh`), gallery thumbs (`76×44`, `opacity: 0.55` → `1` active/hover), `52px` icon + title + author/downloads, selectable description, error / `No supported version` / version `Select` + MC versions + loaders, 2-col `Includes (N)` mod list (`26px` icons). Footer: `Redirect to Modrinth` (outline), `Install` / `Installing` (primary). Dismiss via backdrop click or `Escape`.

### Screen 5: Accounts & Profile Menu
- Components: `ProfileMenu.svelte`, `AccountHero.svelte`, `SkinBust.svelte`, `AccountMenu.svelte`, `Avatar.svelte`.
- Trigger in Navbar (`38px` pill): `24px` `Avatar` + name + caret, or `+ Add profile` when none; replaced by `Finish signing in in your browser` + `Cancel` while `accounts.signingIn`.
- Dropdown panel (`316px` wide, `max-height: calc(100vh - 72px)`, `.liquid`, `border-radius: var(--r-l)`):
  - `AccountHero` (`200px` tall): skin-tinted radial/linear backdrop, animated CSS-3D `SkinBust` (`176px`), floor shadow, bottom name + kind badge (`Microsoft`/`Cracked`), top-right armed `Sign out` / `Remove for sure?` pill.
  - Other accounts section (if ≥1 other): heading + count badge, pill search when ≥6 others, `44px` rows (`28px` Avatar, name, kind → swaps to `Switch` on hover), `No account with that name` empty state.
  - Add account section: `Microsoft` button, conditional `Prism <name>` button (when `prism_profile` returns a name), offline/cracked form (`input maxlength 16`, regex `/^[A-Za-z0-9_]{3,16}$/`, `Add` primary button).
- Right-click `AccountMenu` (`220px` wide): `Rename` (inline form, cracked/demo only) and armed `Remove account` / `Remove for sure?`.

### Screen 6: Settings & First-Run Setup
- **SettingsPanel** (`SettingsPanel.svelte`): right-aligned `min(440px, 100%)` glass panel (`radius: 26, shade: 0.13`, `padding: 56px 12px 12px` backdrop). Header: `Settings` title + `Vendetta <version>`, close circle.
  - Game: Memory (Auto showing standard & modpacks advice / Custom with `MemoryField` slider `2048..16384` step `512` + click-to-edit decimal `1..32 GB`), Game window size (`92px` width × height inputs, placeholders `854`/`480`), 3 checkboxes (`Open console`, `Minimize on launch`, `Dark menus in game`).
  - Java: `Java arguments`, `Java path`.
  - Launcher: `Microsoft application ID` + `How to get one` link, `Instances folder` + `Open` link + monospace path, `Language` (`Polski`/`English` `Select`), `Version` + `Check for updates` link.
  - Auto-saves on blur/toggle/select. Dismiss via backdrop click or `Escape`.
- **Setup** (`Setup.svelte`): shown when `settings.current.setupDone === false`. Full-screen `z-index: 60` backdrop with `min(460px, 100%)` dark card, Vendetta SVG logo, 4 step progress bars (`22×4px`, `--accent` when `index <= step`).
  - Step 0: Welcome + Language `Segmented`.
  - Step 1: Memory Auto/Custom + `MemoryField`.
  - Step 2: Game window size (`72×32px` inputs) + 3 checkboxes.
  - Step 3: Microsoft Sign-in (or `Signed in as <name>`), `Skip` + `Let's go` (`finish` calls `save` + `completeSetup`).

### Screen 7: Dialogs
- **NewInstance** (`NewInstance.svelte`): `.overlay` (`z-index: 30`), `min(528px, calc(100vw - 32px))` card. `148px` era-art banner with gradient fade, frosted close circle, autofocused `24px` display name input (`maxlength 48`). Version stepper (`<` / quiet `Select` / `>`, wheel-scrollable) + `Snapshots` checkbox. Loader `Segmented` (`Vanilla`, `Fabric`, `Quilt`, `NeoForge`, `Forge`). Footer: `Install a modpack` · `Import modpack (.mrpack)` links + `Create` / `Creating` primary button.
- **DuplicateDialog** (`DuplicateDialog.svelte`): `.overlay` (`z-index: 40`), `min(380px, calc(100vw - 32px))` `.liquid` card. Title, autofocused name input (`{name} (copy)`), 7 `Checkbox` rows (`worlds`, `servers`, `mods`, `textures`, `shaders`, `settings`, `screenshots` — all checked by default), `Cancel` + `Duplicate instance`.
- **IncompatibleDialog** (`IncompatibleDialog.svelte`): `.overlay` (`z-index: 40`), `min(420px, calc(100vw - 32px))` `.liquid` `alertdialog`. Title, explanation body, scrollable well list of offending mod names in `--warning`, `Cancel` + `Disable and play`.

### Screen 8: Notices & Drop Overlay
- **NoticeLine** (`NoticeLine.svelte`): fixed bottom `20px`, centered, `z-index: 40`, `.liquid`, `max-width: min(620px, calc(100% - 40px))`, `padding: 12px 12px 12px 20px`, `border-radius: var(--r-m)`, selectable text, optional action button (`Show logs`, `Settings`, `Retry`), `24×24` close button. Auto-hides after `7000ms` when no action.
- **DropOverlay** (`DropOverlay.svelte`): fixed full-screen `z-index: 80`, tinted scrim + inset border/glow (`--tint` from current art via `tintOf`, or gray `rgb(140 140 150)` if unusable), `.liquid` card (`min-width: 280px`, `padding: 26px 34px 24px`, `border-radius: var(--r-xl)`), `58×58` bobbing orb with arrow SVG, title (`Drop to add to {name}` / `Drop to create a new instance` / `These files can't be added`), comma-joined counts (`Mods: N`, `Resource packs: N`, `Shaders: N`, `Instances: N`).

### Screen 9: Console Window & Profiler
- **ConsoleWindow** (`ConsoleWindow.svelte`): `GlassBackdrop` (`veil: 0.34`), `54px` draggable header (macOS `padding-left: 88px`): left shows instance name + version (or `180px` `Select` when ≥2 live instances), center `Segmented` (`Console` / `Profiler`).
  - Console view: tools row (`Segmented small` for `All` / `Errors N` / `Warnings N`, `30px` pill search with `typeahead`, `Copy`/`Copied` [1400ms reset], `Log file`, `Clear`). Virtualized log list (`CAPACITY = 6000`, `VISIBLE = 1800`, `ROW_ESTIMATE = 22`, `OVERSCAN = 18`, `STICK_DISTANCE = 48`): `3px` level bar (`--danger`/`--warning`), `64px` tabular time, `pre` with legacy/ANSI colorized segments (`logcolor.ts`), hover `--raised`, `EmptyState` (`sleep` happy ghast) when empty, floating `Jump to end` button when scrolled up. `Escape` clears search, then switches from profiler to console.
- **Profiler** (`Profiler.svelte`): polls `process_sample` every `1000ms` (when visible), `HISTORY = 60`. Two-column top row (Memory GB + allocated + peak + cubic Bezier area chart; CPU % + hint + chart), bottom 3-column `dl` (`Play time`, `Disk read`, `Disk write`). Idle: `EmptyState` (`sleep` happy ghast).

---

## 7. Global Keyboard, Cooldown & Localization Behavior
- **Escape order** (`App.svelte:93-96`, `ui.svelte.ts:55-61`, plus component listeners): Open `Select` / `ContextMenu` / `CategoryPicker` / inline rename (`stopPropagation` or `preventDefault`) → `IncompatibleDialog` / `ProjectSheet` / `NewInstance` / `SettingsPanel` → `ui.closeTopmost()` (`duplicating` → `profilesOpen` → `drawer`) → `Discover` (clears search, then returns to `home`).
- **Typeahead** (`utils/typeahead.ts`): Printable non-space key without Cmd/Ctrl focuses visible search input when no modal/settings/creating/profiles/input is active.
- **Action Cooldown** (`utils/cooldown.ts`): `600ms` per action key (`signIn`, `prism`, `demo`, `create`, `duplicate:<id>`, `import:<path>`, `export:<id>`, `play:<id>`, `remove:<file>`, `install:<id>`, `pack:<id>`, `update:<file>`).
- **Locales**: `pl` (default) and `en` (`src/i18n/pl.ts`, `src/i18n/en.ts`, 342 message keys each). Locale-aware formatting in `src/utils/format.ts` (`compactNumber`, `clockTime`, `decimal`, `gigabytes`, `playTime`).

---

## 8. IPC Commands (68) & Events (5)

### 8.1 Events (`src-tauri/src/app/events.rs:1-5`, `src/ipc/api.ts:102-128`)
1. `task-state` → `TaskEvent { instance, state }`
2. `settings-changed` → `GlobalSettings`
3. `content-progress` → `ContentProgress { projectId, done, total }`
4. `console-lines` → `ConsoleBatch { instance, lines }` (emitted to `console` window)
5. `console-target` → `string` (emitted to `console` window)

### 8.2 Commands (`src-tauri/src/commands/mod.rs:19-88`, `src/ipc/api.ts:36-129`)
- **Accounts (8)**: `sign_in`, `cancel_sign_in`, `prism_profile`, `import_prism_account`, `add_demo_profile`, `rename_account`, `select_account`, `sign_out`
- **Console (4)**: `open_console`, `console_target`, `console_lines`, `clear_console`
- **Content (10)**: `instance_content`, `set_content_enabled`, `remove_content`, `reveal_content`, `install_content`, `content_updates`, `update_content`, `content_requirements`, `classify_files`, `import_content`
- **Discover (7)**: `search_projects`, `project_details`, `pack_contents`, `content_categories`, `install_pack`, `open_modrinth_project`, `open_curseforge`
- **Game (7)**: `play`, `cancel_task`, `process_sample`, `reveal_game_log`, `game_textures`, `game_font`, `skin_texture`
- **Instances (19)**: `snapshot`, `list_instances`, `select_instance`, `create_instance`, `rename_instance`, `set_instance_memory`, `set_instance_look`, `set_instance_notes`, `set_instance_hooks`, `delete_instance`, `open_instance_dir`, `duplicate_instance`, `export_instance`, `import_instance`, `list_versions`, `loader_versions`, `lwjgl_versions`, `check_compatibility`, `change_versions`
- **Library (4)**: `instance_worlds`, `instance_screenshots`, `open_library_item`, `trash_library_item`
- **Settings (6)**: `get_settings`, `save_settings`, `complete_setup`, `memory_advice`, `instances_path`, `open_instances_dir`
- **System (3)**: `app_version`, `reveal_window`, `open_microsoft_setup`
