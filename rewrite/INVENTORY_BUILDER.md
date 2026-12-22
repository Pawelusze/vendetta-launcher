# Vendetta Launcher — Exhaustive Frontend & IPC Inventory (Builder)

Complete source-of-truth inventory of the Tauri + Svelte 5 Vendetta launcher in `src/` and `src-tauri/`. Every item carries a `file:line` reference.

---

## 1. Windows, Shell & Platform Configuration

### 1.1 Main Window
- Product name `Vendetta`, version `0.1.0`, bundle identifier `dev.cobble.launcher`, app data dir `~/Library/Application Support/dev.cobble.launcher` (`src-tauri/tauri.conf.json:3-5`).
- Default geometry (macOS override): `1200x780`, min `1020x680`, centered, initially `visible: false`, `titleBarStyle: "Overlay"`, `hiddenTitle: true`, `trafficLightPosition: { x: 18, y: 29 }`, `theme: "Dark"`, `backgroundColor: "#000000"` (`src-tauri/tauri.macos.conf.json:5-16`).
- Base config geometry (non-macOS fallback): `1200x780`, min `880x580`, `decorations: false`, `visible: false`, `theme: "Dark"`, `backgroundColor: "#000000"` (`src-tauri/tauri.conf.json:15-24`).
- Window state persistence: `tauri-plugin-window-state` restores `SIZE | POSITION | MAXIMIZED` for main window, denylisting `"console"` (`src-tauri/src/app/mod.rs:23-26`).
- Single-instance enforcement: second launch focuses/unminimizes main window (`src-tauri/src/app/mod.rs:19-21`, `src-tauri/src/app/windows.rs:35-40`).
- Main window reveal flow: hidden at startup; frontend awaits `glassRenderer.settled` (or `160ms` timeout), sets `html[data-ready="true"]`, flushes WebGL frame, invokes `reveal_window`; backend fallback reveals after `1500ms` (`src/styles/global.css:109-115`, `src/features/home/Stage.svelte:28,125-138`, `src-tauri/src/app/mod.rs:15,63-67`, `src-tauri/src/app/windows.rs:23-33`).
- Closing main window closes console window if open (`src-tauri/src/app/mod.rs:30-37`).
- Production right-click guard: blocks native contextmenu except on `input` and `.lines` (`src/main.ts:10-15`).
- Global `<input>` focusin sanitizer: sets `autocomplete="off"`, `spellcheck=false`, `autocorrect="off"`, `autocapitalize="off"` (`src/main.ts:17-23`).
- Platform attribute: `html[data-platform="mac"]` on macOS, `"desktop"` otherwise (`src/main.ts:6`).

### 1.2 Console Window
- Separate window label `"console"`, title `"Konsola"`, inner size `980x640`, min size `640x380`, `Theme::Dark`, macOS `TitleBarStyle::Overlay` + `hidden_title(true)` (`src-tauri/src/app/windows.rs:8-11,42-53`, `src-tauri/src/commands/console.rs:7-19`).
- Console boot skips `boot()` and immediately sets `html[data-ready="true"]` and mounts `ConsoleWindow.svelte` (`src/main.ts:27-31`).
- Re-opening console when already open focuses existing console window and emits `console-target` (`src-tauri/src/commands/console.rs:12-17`).

---

## 2. Design Tokens: Colors, Gradients, Shadows, Blurs, Radii & Opacities

### 2.1 CSS Custom Properties (`src/styles/global.css:1-66`)
- `color-scheme: dark` (`src/styles/global.css:2`).
- Surfaces & backgrounds:
  - `--bg: #030000` (`src/styles/global.css:4`)
  - `--panel: rgb(8 6 7 / 82%)` (`src/styles/global.css:5`)
  - `--raised: rgb(255 255 255 / 4%)` (`src/styles/global.css:6`)
  - `--raised-hover: rgb(255 255 255 / 7%)` (`src/styles/global.css:7`)
  - `--well: rgb(0 0 0 / 40%)` (`src/styles/global.css:8`)
  - `--well-hover: rgb(0 0 0 / 55%)` (`src/styles/global.css:9`)
  - `--scrim: rgb(3 0 0 / 60%)` (`src/styles/global.css:10`)
  - `--surface: var(--edge-strong)` = `rgb(255 255 255 / 14%)` (`src/styles/global.css:35`)
  - `--surface-hover: rgb(255 255 255 / 20%)` (`src/styles/global.css:36`)
- Borders / Hairlines:
  - `--edge: rgb(255 255 255 / 8%)` (`src/styles/global.css:12`)
  - `--edge-strong: rgb(255 255 255 / 14%)` (`src/styles/global.css:13`)
  - `--edge-focus: rgb(255 255 255 / 40%)` (`src/styles/global.css:14`)
  - `--rim: inset 0 0 0 1px var(--edge)` (`src/styles/global.css:37`)
  - `.framed`: `outline: 1px solid var(--edge); outline-offset: -1px` (`src/styles/global.css:88-91`)
- Text hierarchy:
  - `--text: #fafafa` (`src/styles/global.css:16`)
  - `--soft: #d4d4d8` (`src/styles/global.css:17`)
  - `--muted: #a1a1aa` (`src/styles/global.css:18`)
  - `--faint: #71717a` (`src/styles/global.css:19`)
- Primary / Accent / Semantic:
  - `--primary: rgb(255 255 255 / 95%)` (`src/styles/global.css:21`)
  - `--primary-hover: #ffffff` (`src/styles/global.css:22`)
  - `--on-primary: #030000` (`src/styles/global.css:23`)
  - `--accent: #e8172f` (`src/styles/global.css:25`)
  - `--accent-tint: rgb(232 23 47 / 14%)` (`src/styles/global.css:26`)
  - `--accent-line: rgb(232 23 47 / 55%)` (`src/styles/global.css:27`)
  - `--on-accent: #ffffff` (`src/styles/global.css:28`)
  - `--danger: #f87171` (`src/styles/global.css:30`)
  - `--warning: #fbbf24` (`src/styles/global.css:31`)
  - `--log-error: #fca5a5` (`src/styles/global.css:32`)
  - `--log-warning: #fcd34d` (`src/styles/global.css:33`)
- Radii & Superellipse:
  - Universal `corner-shape: superellipse(1.585)` on `*, *::before, *::after` (`src/styles/global.css:68-73`); circular/pill controls override to `corner-shape: round` (e.g. `src/styles/global.css:189,235,371`).
  - `--g2: 1.45` (`src/styles/global.css:39`)
  - `--r-xs: 4px` (`src/styles/global.css:40`)
  - `--r-s: calc(8px * 1.45) = 11.6px` (`src/styles/global.css:41`)
  - `--r-m: calc(12px * 1.45) = 17.4px` (`src/styles/global.css:42`)
  - `--r-l: calc(16px * 1.45) = 23.2px` (`src/styles/global.css:43`)
  - `--r-xl: calc(24px * 1.45) = 34.8px` (`src/styles/global.css:44`)
  - `--r-pill: 999px` (`src/styles/global.css:45`)

### 2.2 Component-Specific Colors, Gradients, Shadows, Blurs & Masks
- `.liquid`: `background: var(--panel)`, `box-shadow: inset 0 0 0 1px var(--edge), 0 16px 40px rgb(0 0 0 / 50%)`, `backdrop-filter: saturate(180%) blur(20px)` (`src/styles/global.css:199-207`).
- Focus ring: `:focus-visible { outline: 2px solid var(--edge-focus); outline-offset: 2px }` (`src/styles/global.css:194-197`).
- Danger outline button: border `rgb(248 113 113 / 35%)`, hover bg `rgb(248 113 113 / 10%)` + border `55%`, armed bg `rgb(248 113 113 / 18%)` + border `75%` + `font-weight: 600` (`src/styles/global.css:278-295`).
- `ContextMenu.svelte` `.menu`: bg `rgb(12 10 11 / 95%)`, shadow `inset 0 0 0 1px var(--edge-strong), 0 16px 40px rgb(0 0 0 / 65%)`, `backdrop-filter: saturate(180%) blur(24px)`; danger hover/armed bg `rgb(248 113 113 / 12%)`; `hr` `0.5px` height `var(--edge)` (`src/ui/ContextMenu.svelte:35-82`).
- `Select.svelte` `.menu`: solid bg `#141213`, shadow `inset 0 0 0 1px var(--edge-strong), 0 18px 44px rgb(0 0 0 / 80%)` (`src/ui/Select.svelte:208-222`).
- `CategoryPicker.svelte`: trigger hover/open bg `rgb(255 255 255 / 8%)`, border `var(--edge-strong)`; filtered bg `var(--accent-tint)`, border `var(--accent-line)`; deck bg `#141213`, shadow `inset 0 0 0 1px var(--edge-strong), 0 20px 48px rgb(0 0 0 / 82%)`; item hover bg `rgb(255 255 255 / 6%)` (`src/features/instance/CategoryPicker.svelte:83-178`).
- `ContentTab.svelte`:
  - `.command-bar`: bg `rgb(255 255 255 / 3.5%)`, focus-within bg `rgb(255 255 255 / 5.5%)` + border `var(--edge-focus)` (`src/features/instance/ContentTab.svelte:446-456`).
  - `.remove:hover`: bg `color-mix(in srgb, var(--danger) 14%, transparent)`, color `var(--danger)`; `.can` `fill-opacity: 0.12` (`src/features/instance/ContentTab.svelte:407-426`).
  - `.switch`: off bg `rgb(255 255 255 / 16%)`, on bg `var(--accent)`, thumb `var(--text)` (off) / `var(--on-accent)` (on) (`src/features/instance/ContentTab.svelte:691-719`).
  - `.row.off`: `img` and `.text` `opacity: 0.42` (`src/features/instance/ContentTab.svelte:659-662`).
  - `.fresh::before`: `6x6px` circle `var(--accent)` (`src/features/instance/ContentTab.svelte:625-633`).
- `InstanceLook.svelte`:
  - `.art::after`: `linear-gradient(180deg, transparent 45%, rgb(0 0 0 / 70%) 100%)` (`src/features/instance/InstanceLook.svelte:176-181`).
  - `.art.active`: `box-shadow: 0 0 0 2px var(--text)` (`src/features/instance/InstanceLook.svelte:191-193`).
  - `.block.active`: `box-shadow: var(--rim), 0 0 0 2px var(--accent)` (`src/features/instance/InstanceLook.svelte:271-275`).
  - `.tick`: bg `var(--text)`, stroke `#111`, shadow `0 2px 6px rgb(0 0 0 / 35%)` (`src/features/instance/InstanceLook.svelte:222-247`).
- `InstanceScreenshots.svelte`: `.remove` bg `rgb(0 0 0 / 60%)`, `.remove.armed` color `var(--danger)` (`src/features/instance/InstanceScreenshots.svelte:88-99`).
- `Discover.svelte`:
  - `.covered`: `mask-image: linear-gradient(to left, transparent var(--cover), black calc(var(--cover) + 48px))` (`src/features/discover/Discover.svelte:182-185`).
  - `.thumb`: `mask-image: linear-gradient(105deg, black 48%, transparent 86%)`; `::after` `background: black; opacity: 0.16` (hover `0`) (`src/features/discover/Discover.svelte:270-297`).
  - `.install`: skew `-14deg`, bg `rgb(255 255 255 / 5%)`; `::before` sweep `var(--primary)` (hover `var(--primary-hover)`); `:active` `filter: brightness(0.9)` (`src/features/discover/Discover.svelte:349-422`).
- `PackCover.svelte`: `.tone` `background: color-mix(in srgb, var(--tone, transparent) 34%, black)` (`src/features/discover/PackCover.svelte:36-40`).
- `AccountHero.svelte`:
  - `.hero` bg: `radial-gradient(70% 70% at 50% 34%, color-mix(in oklab, var(--tint) 70%, transparent), transparent 72%), linear-gradient(180deg, color-mix(in oklab, var(--tint) 22%, rgb(16 16 18)), rgb(14 14 16))` (`src/features/accounts/AccountHero.svelte:39-41`).
  - `.floor`: `radial-gradient(closest-side, rgb(0 0 0 / 55%), transparent)` (`src/features/accounts/AccountHero.svelte:49-59`).
  - `.remove`: bg `rgb(0 0 0 / 35%)`, hover `rgb(0 0 0 / 55%)`, armed `var(--danger)` (`src/features/accounts/AccountHero.svelte:95-120`).
- `SkinBust.svelte`: `.bust` `mask-image: linear-gradient(to bottom, black 62%, transparent 96%)`; face shading overlays: front `1.0`, back `0.62`, right `0.74`, left `0.82`, top `1.12`, bottom `0.55`; torso average tint fallback `"rgb(60 60 70)"` (`src/features/accounts/SkinBust.svelte:14-19,58,72,116-120,154-155`).
- `ProfileMenu.svelte`: `.prism` swatch `conic-gradient(from 200deg, #f4b14b, #e65d5d, #7b6cf0, #3fb7d7, #f4b14b)`; Microsoft logo 4 squares `#f25022`, `#7fba00`, `#00a4ef`, `#ffb900` (`src/features/accounts/ProfileMenu.svelte:126,352-358`).
- `Setup.svelte`:
  - `.backdrop` bg: `radial-gradient(65% 55% at 50% 0%, rgb(255 255 255 / 4%), transparent 70%), var(--bg)` (`src/features/settings/Setup.svelte:192-194`).
  - `.card` shadow: `inset 0 0 0 1px var(--edge), 0 24px 64px rgb(0 0 0 / 60%)` (`src/features/settings/Setup.svelte:205-207`).
- `NewInstance.svelte`:
  - `form` bg `var(--bg)`, shadow `inset 0 0 0 1px var(--edge), 0 24px 64px rgb(0 0 0 / 60%)` (`src/features/dialogs/NewInstance.svelte:139-142`).
  - `.banner::after`: `linear-gradient(180deg, rgb(3 0 0 / 8%) 0%, rgb(3 0 0 / 42%) 42%, rgb(3 0 0 / 88%) 78%, var(--bg) 100%)` (`src/features/dialogs/NewInstance.svelte:163-169`).
  - `.close`: bg `rgb(8 6 7 / 55%)`, `backdrop-filter: blur(12px)` (`src/features/dialogs/NewInstance.svelte:178-180`).
- `DropOverlay.svelte`:
  - `.drop`: bg `color-mix(in oklab, var(--tint) 7%, rgb(0 0 0 / 38%))`, shadow `inset 0 0 0 2px color-mix(in oklab, var(--tint) 80%, white 20%), inset 0 0 140px color-mix(in oklab, var(--tint) 45%, transparent)`; unusable tint `rgb(140 140 150)`; fallback tint `hsl(214 70% 52%)` (`src/features/shell/DropOverlay.svelte:43-53`, `src/render/tint.ts:1`).
  - `.orb`: `radial-gradient(circle at 50% 35%, color-mix(in oklab, var(--tint) 75%, white 25%), var(--tint))`, shadow `0 10px 34px color-mix(in oklab, var(--tint) 55%, transparent)` (`src/features/shell/DropOverlay.svelte:74-75`).
- `ConsoleWindow.svelte` & `logcolor.ts`:
  - `.line.error` bg `rgb(248 113 113 / 7%)`, bar `var(--danger)`, pre `var(--log-error)`; `.line.warn` bg `rgb(251 191 36 / 6%)`, bar `var(--warning)`, pre `var(--log-warning)`; `.debug pre` `var(--faint)` (`src/features/console/ConsoleWindow.svelte:403-452`).
  - Legacy `§`/`&` & ANSI color palette (16 colors): `0:#6e6e73`, `1:#7aa2f7`, `2:#73daca`, `3:#2ac3de`, `4:#f7768e`, `5:#bb9af7`, `6:#ff9e64`, `7:#c0caf5`, `8:#787c99`, `9:#60a5fa`, `a:#4ade80`, `b:#67e8f9`, `c:#f87171`, `d:#f472b6`, `e:#fde047`, `f:#f4f4f6` (`src/features/console/logcolor.ts:7-26`).
- `Profiler.svelte`: area gradient `#profiler-fade` vertical `var(--accent)` stop 0 opacity `0.34` -> stop 1 opacity `0`; stroke `var(--accent)` width `2` (`src/features/console/Profiler.svelte:81-84,195-202`).
- `Mascot.svelte`: radial glow `rgb(255 255 255 / 9%)` (0) -> `2.5%` (0.55) -> `0%` (1); floor ellipse shadow `rgb(0 0 0 / 30%)`; face shades top `1.0`, front `0.88`, right `0.72`, tentacleFront `0.85`, tentacleSide `0.68` (`src/ui/Mascot.svelte:35-39,95-98,146-149`).

---

## 3. Typography & Fonts

### 3.1 Font Families & Files
- **Geist Variable** (`--body`): `"Geist Variable", -apple-system, BlinkMacSystemFont, "Segoe UI Variable", system-ui, sans-serif`, weight `100..900`, `latin` + `latin-ext` woff2 (`src/styles/fonts.css:1-17`, `src/styles/global.css:48`). Variable TTF available in `vendetta-2/assets/fonts/Geist.ttf`.
- **Unbounded Variable** (`--display`): `"Unbounded Variable", "Geist Variable", -apple-system, sans-serif`, weight `200..900`, `latin` + `latin-ext` woff2 (`src/styles/fonts.css:19-35`, `src/styles/global.css:47`). Variable TTF available in `vendetta-2/assets/fonts/Unbounded.ttf`.
- **JetBrains Mono Variable** (`--mono`): `"JetBrains Mono Variable", "SF Mono", ui-monospace, "Cascadia Mono", Menlo, Consolas, monospace`, weight `100..800`, `latin` + `latin-ext` woff2, loaded lazily by `SettingsPanel.svelte` and `ConsoleWindow.svelte` (`src/styles/mono.css:1-17`, `src/styles/global.css:49`, `src/features/settings/SettingsPanel.svelte:2`, `src/features/console/ConsoleWindow.svelte:2`). Variable TTF available in `vendetta-2/assets/fonts/JetBrainsMono.ttf`.
- **Minecraft Bitmap Pixel Font** (`src/render/pixelfont.ts:1-208`):
  - Source: `assets/minecraft/font/include/default.json` + bitmap PNG atlases (`type === "bitmap"`) extracted from latest release client jar via `game_font` / `game_textures` (`src-tauri/src/game/textures.rs:24,295-324`, `src/render/pixelfont.ts:89-130`).
  - Constants: `PIXEL_LINE = 12`, `BASELINE = 10`, `SPACE_ADVANCE = 4`, `SHADOW_OFFSET = 1`, `DEFAULT_HEIGHT = 8` (`src/render/pixelfont.ts:12-17`).
  - Advance formula: `Math.floor((lastInk + 1) * scale) + 1`, where `scale = drawHeight / cellHeight`, `top = BASELINE - ascent` (`src/render/pixelfont.ts:76-87,104-107`).
  - Colors (`PixelColor`): `white` (`#ffffff`, shadow `#3f3f3f`), `red` (`#ff5555`, shadow `#3f1515`), `yellow` (`#ffff55`, shadow `#3f3f15`), `ink` (`#000000`, shadow `null`) (`src/render/pixelfont.ts:4-11`).
  - Usages:
    1. `ActionBar.svelte`: `GUI_SCALE = 2`, canvas height `12px` displayed at `24px`, `image-rendering: pixelated`, white for `"Running (Time: ...)"`, red for `"Crashed"` (`src/features/home/ActionBar.svelte:5,13,28,31-35`, `src/features/home/Stage.svelte:238-242`).
    2. 3D Oak Sign in `render/textures.ts`: `TITLE_SCALE = 4`, `CAPTION_SCALE = 2`, `ROOMY_CAPTION_SCALE = 3`, `SIGN_LINE_WIDTH = 58`, `ink` color (`#000000`, no shadow), caption drawn at `globalAlpha = 0.72` on `256x128` board (`src/render/textures.ts:255-259,289-360`).

### 3.2 Type Scale, Weights, Tracking & Line Heights (`src/styles/global.css:50-100`)
- `--size-xs: 11px` (`src/styles/global.css:50`)
- `--size-sm: 12px` (`src/styles/global.css:51`)
- `--size-md: 13px` (`src/styles/global.css:52`)
- `--size-base: 14px` (root default) (`src/styles/global.css:53,64`)
- `--size-lg: 16px` (`src/styles/global.css:54`)
- `--size-xl: 20px` (`src/styles/global.css:55`)
- `--size-2xl: 24px` (`src/styles/global.css:56`)
- `--size-4xl: 48px` (`src/styles/global.css:57`)
- `--tight: -0.03em` (`src/styles/global.css:58`)
- `--eyebrow-track: 0.08em` (`src/styles/global.css:59`)
- `h1, h2, h3`: `--display`, `weight: 600`, `letter-spacing: -0.03em`, `text-wrap: balance` (`src/styles/global.css:75-82`).
- `.eyebrow` / `Label.svelte` (`scale=2`): `--display`, `11px`, `weight: 500`, `line-height: 1.3`, `letter-spacing: 0.08em`, `uppercase`, color `var(--muted)` (or `var(--warning)` if `color="yellow"`) (`src/styles/global.css:93-100`, `src/ui/Label.svelte:13-38`).
- `Label.svelte` (`scale=3` `.title`): `--display`, `24px`, `weight: 600`, `line-height: 1.15`, `letter-spacing: -0.03em`, `text-transform: none`, color `var(--text)` (`src/ui/Label.svelte:27-34`).
- `.btn.primary`/`.btn.outline`: `--display`, `13px`, `weight: 500`, `letter-spacing: -0.01em`; `.btn.small` `12px` (`src/styles/global.css:217,236-238,301`).
- `Segmented`: `--display`, `13px`, `weight: 500`, `letter-spacing: -0.01em`; `.small`/`.plain` `12px`; drawer tabs override `11px`, `letter-spacing: -0.03em` (`src/ui/Segmented.svelte:98-101,123,133`, `src/features/instance/InstanceDrawer.svelte:221-222`).
- `Island` `.play`: `--display`, `20px`, `weight: 600`, `letter-spacing: -0.03em` (`src/features/home/Island.svelte:166-169`).
- `Stage` `.name`/`.rename`: `--display`, `clamp(22px, 2.8vw, 30px)`, `weight: 600`, `letter-spacing: -0.03em`, `line-height: 1.12` (`src/features/home/Stage.svelte:437-441`).
- `ConsoleWindow` `.lines`: `--mono`, `12px`, `line-height: 1.58`, `letter-spacing: -0.01em` (`src/features/console/ConsoleWindow.svelte:383-386`).
- `Profiler` `strong`: `--display`, `48px`, `weight: 600`, `letter-spacing: -0.03em`, `line-height: 1.1`, `tabular-nums`; `small`: `20px`, `weight: 600`, `letter-spacing: 0` (`src/features/console/Profiler.svelte:163-179`).
- `SettingsPanel` `code`: `--mono`, `11px`, `line-height: 1.5`, `overflow-wrap: anywhere` (`src/features/settings/SettingsPanel.svelte:242-249`).
- `tabular-nums` used on: `Island` `.label`/`.figure`, `InstanceSettings` `b`, `Discover` `.meta`, `ProfileMenu` `.count`, `NewInstance` `.picker .trigger`, `SettingsPanel` `.value b`, `ConsoleWindow` `time`, `Profiler` `strong`/`p`/`dd` (`src/features/home/Island.svelte:197,216`, `src/features/instance/InstanceSettings.svelte:220`, `src/features/discover/Discover.svelte:346`, `src/features/accounts/ProfileMenu.svelte:248`, `src/features/dialogs/NewInstance.svelte:284`, `src/features/settings/SettingsPanel.svelte:220`, `src/features/console/ConsoleWindow.svelte:428`, `src/features/console/Profiler.svelte:169,185,223`).

---

## 4. Animations, Transitions & Motion Curves

- Global easing token: `--ease: cubic-bezier(0.2, 0.8, 0.2, 1)` (`src/styles/global.css:61`).
- Reduced motion rule: `@media (prefers-reduced-motion: reduce)` disables all CSS animations & transitions (`src/styles/global.css:439-446`) and freezes `Mascot.svelte` animation at `t = 0` (`src/ui/Mascot.svelte:77,125,130`).
- Global keyframes (`src/styles/global.css:411-428`):
  - `fade-in`: `from { opacity: 0 }`
  - `menu-in`: `from { opacity: 0; transform: translateY(-3px) }`
  - `spin`: `to { transform: rotate(270deg) }` (note: 270deg, not 360deg, used on SVG progress rings starting at `-90deg`)
- Complete transition & animation inventory:
  - `input[type=text/search]`: `box-shadow 140ms var(--ease), background-color 140ms var(--ease)` (`src/styles/global.css:151`).
  - `.btn`: `color 140ms var(--ease)`; `.btn.primary`/`.outline`: `background-color 140ms var(--ease), box-shadow 140ms var(--ease), color 140ms var(--ease), transform 120ms var(--ease)`; `:active` `scale(0.97)` (`src/styles/global.css:219,239-243,256-259`).
  - `.circle`: `background-color 140ms var(--ease), color 140ms var(--ease)` (`src/styles/global.css:375-377`).
  - `.overlay`: `fade-in 140ms ease-out` (`src/styles/global.css:436`).
  - `Navbar` `.icon`: `color, background-color, box-shadow 140ms var(--ease)` (`src/features/shell/Navbar.svelte:85-88`).
  - `Segmented` `.thumb.ready`: `transform 280ms cubic-bezier(0.3, 0.7, 0.2, 1), width 280ms cubic-bezier(0.3, 0.7, 0.2, 1)`; `button`: `color 140ms var(--ease)` (`src/ui/Segmented.svelte:85-89,103`).
  - `Select`: `.trigger` `background-color 140ms var(--ease)`, `.chevron` `transform 140ms var(--ease)` (`rotate(180deg)`), `.menu` `menu-in 110ms ease-out` (`src/ui/Select.svelte:168,201-206,221`).
  - `Checkbox` `.box`: `background-color 140ms var(--ease)` (`src/ui/Checkbox.svelte:40`).
  - `ContextMenu` `.menu`: `menu-in 110ms ease-out` (`src/ui/ContextMenu.svelte:47`).
  - `EmptyState`: `rise 420ms var(--ease) both` (`from { opacity: 0; transform: translateY(6px) }`) (`src/ui/EmptyState.svelte:28,53-58`).
  - `Mascot`: RAF loop bob `sin(t * 2.0) * unit * 0.75`, shadow scale `1 - sinBob * 0.06`, 9 tentacles sway `sin(t * 2.4 + phase) * 0.14` (`src/ui/Mascot.svelte:127-175`).
  - `Stage`:
    - `canvas`: `opacity 200ms ease-out` (`.receded` -> `0`) (`src/features/home/Stage.svelte:342-347`).
    - `.slot`: `transform 380ms cubic-bezier(0.25, 0.75, 0.25, 1)` (`src/features/home/Stage.svelte:362`).
    - `.hint`: `opacity 140ms var(--ease)` (`0` -> `0.9`) (`src/features/home/Stage.svelte:380-381,394-397`).
    - `.bar`: `fade-in 140ms ease-out` (`src/features/home/Stage.svelte:391`).
    - `.play` wrapper: `transform 380ms cubic-bezier(0.25, 0.75, 0.25, 1)` (`src/features/home/Stage.svelte:474-475`).
  - `Island`:
    - `.island`: `width 560ms cubic-bezier(0.34, 1.36, 0.5, 1), height 560ms cubic-bezier(0.34, 1.36, 0.5, 1), padding 400ms ease` (`src/features/home/Island.svelte:137-140`).
    - `.island > *`: `appear 360ms ease-out 120ms both` (`from { opacity: 0; transform: scale(0.94) }`) (`src/features/home/Island.svelte:156-158,341-346`).
    - `.play`: `transform 140ms var(--ease)` (hover `scale(1.04)`, active `scale(0.97)`) (`src/features/home/Island.svelte:170-179`).
    - `.arc`: `stroke-dasharray 600ms ease`; `.progress.spinning`: `spin 900ms linear infinite` (`src/features/home/Island.svelte:276-286`).
    - `.round`: `color 140ms var(--ease)`; `.end`/`.dismiss`: `filter 140ms var(--ease)` (hover `brightness(1.18)`) (`src/features/home/Island.svelte:252,301-306,326-331`).
  - `InstanceDrawer`: `.drawer` `fade-in 200ms ease-out`; `.close` `color 140ms var(--ease)`; `.gear` `background-color, color 140ms var(--ease)` (`src/features/instance/InstanceDrawer.svelte:144,189,239-241`).
  - `ContentTab`: `.command-bar` `background-color, box-shadow 140ms var(--ease)`; `.search-icon` `stroke 140ms var(--ease)`; `.remove` `color, background-color 140ms var(--ease)`; `.remove .lid` `transform 200ms cubic-bezier(0.3, 1.6, 0.5, 1)` (`rotate(14deg) translateY(-1px)`, origin `15.5px 6px`); `.switch` `background-color 140ms var(--ease)`, `i` `transform 140ms var(--ease)` (`translateX(14px)`); `.skeleton` `shimmer 1.2s ease-in-out infinite` with stagger `delay = index * 90ms` (`0.45 -> 1 -> 0.45`) (`src/features/instance/ContentTab.svelte:354,398-400,428-435,448-450,466,569-570,591-599,698,713-719`).
  - `CategoryPicker`: `.trigger` `background-color, box-shadow, color 140ms var(--ease)`; `.caret` `transform 160ms var(--ease)` (`180deg`); `.clear` `background-color, color 140ms var(--ease)`; `.deck` `deck-in 120ms var(--ease)` (`from { opacity: 0; transform: translateY(-4px) }`); `.item` `background-color, color 120ms var(--ease)` (`src/features/instance/CategoryPicker.svelte:77-80,99-105,115-117,140-148,164-166`).
  - `InstallButton`: `.add` `color 140ms var(--ease)`; `.ring .value` `stroke-dashoffset 260ms ease`; `.ring.spinning` `spin 900ms linear infinite`; `.arrow` `nudge 1s ease-in-out infinite` (`50% { transform: translateY(1.5px) }`) (`src/features/instance/InstallButton.svelte:36,67-89`).
  - `InstanceLook`: `.art` `transform 220ms var(--ease), box-shadow 140ms var(--ease)` (hover `translateY(-2px)`); `.art img` `transform 400ms var(--ease)` (hover `scale(1.05)`); `.tick` `pop 260ms cubic-bezier(0.3, 1.6, 0.5, 1)` (`from { transform: scale(0.4); opacity: 0 }`); `.block` `background-color 140ms var(--ease)`; `.stand` `transform 260ms cubic-bezier(0.3, 1.5, 0.5, 1)` (hover `translateY(-3px) rotate(-3deg)`) (`src/features/instance/InstanceLook.svelte:162-189,236,264,277-283,297-302`).
  - `InstanceScreenshots`: `img` `transform 140ms var(--ease)` (hover `scale(1.04)`) (`src/features/instance/InstanceScreenshots.svelte:81-86`).
  - `Discover`: `li` `box-shadow 160ms var(--ease)`; `.thumb::after` `opacity 180ms var(--ease)`; `.install::before` `transform 260ms var(--ease)` (`scaleX(0 -> 1)`, origin right); `.label` `color 200ms var(--ease)`; `.arrow` `transform 260ms var(--ease)` (row hover `translateY(2px)`, install hover `drop 900ms var(--ease) infinite` `2px -> -2px -> 2px`) (`src/features/discover/Discover.svelte:252,292,370,382,387-410`).
  - `ProjectSheet`: `.sheet` `fade-in 140ms ease-out`; `.thumbs button` `opacity 140ms var(--ease)` (`0.55 -> 1`) (`src/features/discover/ProjectSheet.svelte:178,209-216`).
  - `ProfileMenu`: `.current` `background-color 140ms var(--ease)`; `.caret` `transform 200ms ease` (`180deg`); `.panel` `drop 220ms var(--ease)` (`from { opacity: 0; transform: translateY(-4px) scale(0.98) }`, origin `top right`); `.account` & `.source` `background-color 140ms var(--ease)` (`src/features/accounts/ProfileMenu.svelte:170,187-192,218-219,279,339,391-396`).
  - `AccountHero`: `.hero` `--tint 400ms ease`; `.remove` `background-color, color 140ms var(--ease)` (`src/features/accounts/AccountHero.svelte:42,107-109`).
  - `SkinBust`: `.stage` `breathe 4.2s ease-in-out infinite` (`50% { translateY(-1.5px) }`); `.head` `look 7s ease-in-out infinite` (`0%,100%: 0deg; 35%: 14deg; 70%: -10deg` on Y) (`src/features/accounts/SkinBust.svelte:163,180,191-208`).
  - `SettingsPanel`: `.backdrop` `fade-in 180ms ease-out` (`src/features/settings/SettingsPanel.svelte:172`).
  - `Setup`: `.backdrop` `fade-in 220ms ease-out`; `.steps span` `background-color 200ms ease` (`src/features/settings/Setup.svelte:195,231`).
  - `NewInstance`: `.banner img` `fade-in 400ms ease-out`; `.arrow` `background-color, color 140ms var(--ease)`; `.alt` `color 140ms var(--ease)` (`src/features/dialogs/NewInstance.svelte:157,252-254,325`).
  - `DropOverlay`: `.drop` `fade-in 180ms ease-out`; `.card` `rise 260ms cubic-bezier(0.2, 0.9, 0.3, 1.2)` (`from { opacity: 0; transform: translateY(10px) scale(0.96) }`); `.orb` `bob 1.6s ease-in-out infinite` (`50% { translateY(-4px) }`) (`src/features/shell/DropOverlay.svelte:48,63,76,99-110`).
  - `GlassBackdrop` (`src/render/glass.ts`): art crossfade `FADE_MS = 520` smoothstep; panel hover/presence exponential `1 - (1 - 0.22)^dtScale`; tracked glint polar glide `baseRate = pointer ? 0.21 : 0.096`, spot rate `0.144`, rest intensity `GLINT_REST = 0.8` (`src/render/glass.ts:26,32,34-63,522-527`).
  - `Scene` (`src/render/scene.ts`): carousel view exponential `1 - exp(-dt * 11)`, panel shift `1 - exp(-dt * 10)`, player look yaw/pitch/lean `1 - exp(-dt * 14)`, switch hop `HOP_MS = 340` `sin(p * PI) * 0.42`, arm idle swing `sin(now / 900) * 3.5deg`, resting throttle `RESTING_FRAME_MS = 33` (`src/render/scene.ts:42-46,710,720-721,914-925`).

---

## 5. GPU Renderers (`render/glass.ts` & `render/scene.ts`)

### 5.1 Glass Backdrop (`src/render/glass.ts:1-692`)
- Fullscreen WebGL canvas (`fixed; inset: 0`), `MAX_RATIO = 2`, `MAX_PANELS = 12`, `CACHED_LAYERS = 4`, `FOCUS_Y = 0.42`, `TARGET_LUMA = 0.2`, `DEFAULT_LIGHT = [0.5, -0.87]`, `LIGHT_STEP = 0.012` (`src/render/glass.ts:24-32`).
- Per art layer: full-res `art` texture + `96px`-wide downsampled `soft` texture (LINEAR + CLAMP_TO_EDGE), `aspect = w / h`, `exposure = min(1, 0.2 / meanLuma(32px sample))` (`src/render/glass.ts:226-232,453-491`).
- Veil parameter: Home `1.14`, Discover `0`, Console `0.34` (`src/app/App.svelte:25`, `src/features/console/ConsoleWindow.svelte:227`).
- Stage background shader (`HORIZON = 0.64`):
  - Sky (`y < HORIZON - 0.015`): backdrop mixed at `frost = 0.4`, saturation boosted `1.12x`, radial falloff around `(0.5, 0.36)` with aspect `(0.68, 1.0)` `smoothstep(0.76, 0.1, len)^2 * 0.7`, top edge fade `smoothstep(0.02, 0.16, y)` (`src/render/glass.ts:109-114`).
  - Wet reflection (`y > HORIZON + 0.05`): mirrored Y `(HORIZON - below * 1.5) * res.y`, horizontal wave `sin(px.y * 0.42) * below * 12.0`, frost `mix(0.25, 1.0, smoothstep(0, 0.15, below))`, `reach = 1 - smoothstep(0, 0.3, below)`, `span = smoothstep(0.7, 0.05, abs(x/res.x - 0.5))`, scaled `* 0.36` (`src/render/glass.ts:116-126`).
  - Horizon blend between `HORIZON - 0.015` and `HORIZON + 0.05` (`src/render/glass.ts:125`).
- Registered glass panels (sorted by `second.radius - first.radius`, `grow = hover * 1.5`):
  - **Refracting glass panels (`shade < 1.0`, used with `radius: 26, shade: 0.13` on `InstanceDrawer`, `SettingsPanel`, `ProjectSheet`)**: cubic superellipse SDF `pow(mx^3 + my^3, 1/3)` (or circle if `radii <= 0`), analytical SDF gradient, Snell refraction `ior = 1/1.5`, chromatic aberration `0.97 / 1.0 / 1.03` on `shift`, `bezel = min(16, r * 0.9)`, desaturation `0.3 * 0.7 + 0.018`, top sheen + crisp rim specular (`0.07 + 0.3 * upper + 0.12 * lower`) (`src/render/glass.ts:145-192`).
  - **Pill glass panel (`shade == 1.0`, used with `radius: 0, shade: 1, track: true` on `Island`)**: capsule SDF, subtle inner depth sample `px - n * 4.0` `* veil * 0.12`, dark inner wall shadow, crisp edge lip, plus pointer-tracked directional glint (`band`, `glint`, `bloom` sigma `34px`) and outer halo (`d > -0.7`, `exp(-max(d,0)/2.5)`) (`src/render/glass.ts:192-219`).
  - Final interleaved gradient noise dithering `(noise - 0.5) / 255.0` (`src/render/glass.ts:222-223`).
- Pointer parallax: global `pointermove` shifts light vector by `(x/w - 0.5)*0.5`, `(y/h - 0.5)*0.5` when panels exist (`src/render/glass.ts:367-375`).

### 5.2 3D Block & Player Stage (`src/render/scene.ts:1-1122`)
- Orthographic WebGL canvas with premultiplied alpha (`blendFunc(ONE, ONE_MINUS_SRC_ALPHA)`), depth test `LEQUAL`, `TILT = 27°`, `SPIN = -42°`, `CUBE_HALF_HEIGHT = 0.5 * (cos(27°) + sin(27°) * (sin(42°) + cos(42°)))` (`src/render/scene.ts:37-39,479,503-507,534-540`).
- Block unit formula: `unit = clamp(min(width * 0.2, (height - 96) * 0.235), 104, 270)`, floor baseline `FLOOR + FOOTER = 74 + 96 = 170px` from bottom (`src/features/home/Stage.svelte:19-20,26,82-83`).
- Carousel placement math (`placement(offset)`):
  - `shift`: `d < 1 ? d * 1.62 : 1.62 + (d - 1) * 1.08` (signed)
  - `scale`: `(d < 1 ? 1 - 0.42 * d : max(0.38, 0.58 - (d - 1) * 0.1)) * clamp((3.2 - d) / 0.6, 0, 1)`
  - `dim`: `max(0.24, 1 - d * 0.4)` (`src/render/scene.ts:399-411`).
- Cube geometry & attachments (`src/render/scene.ts:284-311`):
  - Floor contact shadow quad (`±0.82` at `y = -0.5`), radial fade `0.13 * (1 - smoothstep(0.12, 0.5, len)) * dim` (`src/render/scene.ts:98-102,288`).
  - Top face (`shade=1.0`), front face (`shade=0.8`), right face (`shade=0.6`), vertical height ramp `(-0.5, 1.0, 0.66)`, edge bevel polish `0.07` (`src/render/scene.ts:130-133,289-291,812-813`).
  - Optional modpack icon in item frame (`FRAMED_SIZE = 256`, `FRAME_SHARE = 0.6`, birch planks border + item_frame leather + icon) painted onto front face (`src/render/textures.ts:198-253`).
  - Optional 3D protruding status wool cube on right face (`STATUS_HALF_WIDTH = 0.115`, `STATUS_DEPTH = 0.14`, `block/lime_wool` for running, `block/red_wool` for crashed) backed by item frame on right face (`src/render/scene.ts:50-53,292-296,828-831`, `src/render/textures.ts:362-368`).
  - Optional 3D Oak Sign (`SIGN_HALF_WIDTH = 0.45`, `SIGN_BOTTOM = -0.185`, `SIGN_TOP = 0.265`, `SIGN_DEPTH = 0.095`) mounted on front face (or right face if front has modpack icon, omitted if both icon & status present), with drop shadow painted onto parent block face (`src/render/scene.ts:54-61,298-308,832-839`, `src/render/textures.ts:294-360,377-384`).
  - Download crack overlay on selected block: `block/destroy_stage_0..9` mapped to `floor(progress * 10)`, rendered black at `0.64 * dim` alpha (`src/render/scene.ts:45,119-123,610-620,841-852`).
- Ghost "+" placeholder blocks at index `-1` and `blocks.length` when `items.length > 0`: procedural translucent wireframe + centered `+` on front face (`vShade == 0.8`), `ghost = hovered ? 1.8 : 1.0`, `dim = max(dim, 0.72)`, plus reflected ghost pass (`src/render/scene.ts:103-117,866-888`).
- 3D Player Avatar standing on selected block (`src/render/scene.ts:348-397,854-863,898-971`):
  - Full 6-part articulated Minecraft model (`head`, `body`, `armRight`, `armLeft`, `legRight`, `legLeft`) with modern 64x64 overlay layers (`inflate: 0.5` head, `0.25` limbs/torso) and legacy 64x32 mirroring, slim (3px) vs wide (4px) arms, standing at `y = 0.5 + hop`, scale `1/16`, `BODY_YAW = 24°`, `HEAD_YAW = 8°`.
  - Pointer tracking: head yaw `±44° + 8°`, pitch `±26°`, body lean `±7°`, subtle breathing arm swing `±3.5°`, contact shadow under feet (`PLAYER_SHADOW_OFFSET` scale `0.48`, `y = 0.742`).
- Floor reflection pass (`renderMirror` + `compositeMirror`, `src/render/scene.ts:136-181,973-1065`):
  - Renders flipped (`FLIP_Y_DOWN`) blocks, signs, status cubes, and player into `0.55x` FBO (`mirrorTarget`), then runs 12-tap Poisson-disk blur (`MIRROR_BLUR = 0.075`, distance-dependent radius `mix(spread, 0.5, smoothstep(0, 0.9, near))`, final `* 0.27`) into `mirrorBlurTarget`, then blits to main canvas scissored to `visibleWidth()` (excluding open drawer/settings panel).

---

## 6. Screen-by-Screen, Component & State Inventory

### Screen 1: Window Shell, Title Bar & Glass Backdrop
- **`App.svelte`** (`src/app/App.svelte:1-176`):
  - Grid `grid-template-rows: 56px minmax(0, 1fr)`, `height: 100%` (`App.svelte:155-160`).
  - Contains `GlassBackdrop`, `Navbar`, `<main>` hosting `.view` for `Stage` (hidden when `ui.view !== "home"`) and lazy `Discover` (hidden when `ui.view !== "discover"`), `NoticeLine`, and conditional overlays: `DropOverlay`, `NewInstance`, `SettingsPanel`, `IncompatibleDialog`, `DuplicateDialog`, `Setup` (`App.svelte:101-152`).
  - Global `Escape` handler invokes `ui.closeTopmost()` (`duplicating -> profilesOpen -> drawer`) (`App.svelte:93-96`, `src/state/ui.svelte.ts:55-61`).
- **`Navbar.svelte`** (`src/features/shell/Navbar.svelte:1-120`):
  - Height `56px`, drag region (`data-tauri-drag-region`), `z-index: 5`, flex `gap: 22px`, padding `0 22px 0 92px` on macOS (`0 22px 0 28px` non-macOS) (`Navbar.svelte:18,57-68`).
  - Left: `Segmented` with 2 tabs (`nav.start` "Start"/"Home", `nav.modpacks` "Modpacki"/"Modpacks") (`Navbar.svelte:19-26`).
  - Right `.actions` (`margin-left: auto`, `gap: 4px`):
    1. Check for updates icon button (`36x36` circle, `20x20` SVG) -> calls `settings.checkForUpdates()` (`Navbar.svelte:28-33`).
    2. Console icon button (`36x36` circle, `20x20` SVG), disabled when `!instances.selected` -> calls `api.openConsole(selected.id)` (`Navbar.svelte:34-40`).
    3. Settings icon button (`36x36` circle, `20x20` SVG, `margin-right: 4px`) -> opens `SettingsPanel` (`Navbar.svelte:41-48,101-103`).
    4. `ProfileMenu` trigger (`Navbar.svelte:49`).
    5. `WindowControls` (non-macOS only: minimize, maximize, close `36x36` buttons) (`Navbar.svelte:50-52`, `src/features/shell/WindowControls.svelte:9-46`).
  - States on `.icon`: default `color: var(--soft)`, hover (enabled) `bg: var(--raised), shadow: var(--rim), color: var(--text)`, disabled `color: var(--faint)` (`Navbar.svelte:84-99`).
- **`GlassBackdrop.svelte`** (`src/features/shell/GlassBackdrop.svelte:1-34`):
  - Fixed fullscreen canvas behind shell; responds to `art`, `veil`, window `resize`, and `pointermove`.

### Screen 2: Home Stage with 3D Block
- **`Stage.svelte`** (`src/features/home/Stage.svelte:1-506`):
  - Grid `grid-template-rows: minmax(0, 1fr) 96px`, `overflow: hidden` (`Stage.svelte:328-334`).
  - 3D `<canvas>` (`Stage.svelte:216,336-347`): `.receded` (`opacity: 0`) when `ui.creating` is true; scene stops when `ui.view !== "home" || setupDone === false || ui.creating` (`Stage.svelte:44,120-123`).
  - Interactive `.slot` hit targets positioned over every visible block (`abs(offset) <= 2` tabbable, disabled/hidden when `!spot.shown`), size `1.5*unit x 1.532*unit`, bottom `74px` (`Stage.svelte:218-266,355-367`):
    - Click selected block (`offset === 0`) toggles `InstanceDrawer`; click side block selects it & triggers avatar hop; right-click opens `InstanceMenu` (`Stage.svelte:101,230-233`).
    - Ghost slots (`-1 - current`, `items.length - current`) when `items.length > 0`: hover calls `scene.hoverGhost(±1)`, click sets `ui.creating = true` (`Stage.svelte:253-266`).
    - Status `ActionBar` (pixel font, bottom `-36px`): shown permanently when `running` (`"Running (Time: ...)"`, white) or on hover when `crashed` (`"Crashed"`, red) (`Stage.svelte:235-244,384-392`, `src/features/home/ActionBar.svelte:1-36`).
    - Hover/focus hint (bottom `-30px`, `opacity: 0 -> 0.9`): on selected block with no status, displays `drawerOpen ? common.close : stage.manage` (`Stage.svelte:245-247,369-382,394-397`).
    - Non-selected downloading progress bar `.track` (`height: 2px`, bottom `-8px`, left/right `18%`, `scaleX(progress)`) (`Stage.svelte:248-250,399-414`).
  - Wheel & keyboard navigation: horizontal or vertical wheel (`abs(delta) >= 4`, `170ms` throttle, ignored inside `.drawer`) and `ArrowLeft`/`ArrowRight` (ignored when modal open or input focused) step selection; `Escape` closes drawer (`Stage.svelte:18,177-197`).
  - Panel shift: when drawer (`clamp(stageWidth * 0.44, 450, 480)`) or settings (`min(440, stageWidth - 24)`) opens, `--shift = -panelWidth / 2` slides 3D scene, hit slots, and Play island left smoothly (`Stage.svelte:21-29,64-70,114-118,474-475`).
  - **Footer** (`height: 96px`, 3-column grid `minmax(0, 1fr) auto minmax(0, 1fr)`, `gap: 24px`, `padding: 0 28px`) (`Stage.svelte:269-310,416-496`):
    - When `selected` exists:
      - Left `.identity` (hidden when `panelWidth > 0`): inline rename `<input class="name rename">` when `renaming === selected.id` (Enter commits, Escape cancels + stops propagation, blur commits, `maxlength=48`); otherwise visually hidden accessible `.name` & `.details` (`InstanceTags`) buttons (`Stage.svelte:145-167,271-289,446-467,498-505`, `src/features/home/InstanceTags.svelte:1-23`).
      - Center `.play`: hosts `Island.svelte` (`Stage.svelte:290-301`).
    - When no instances exist (empty state):
      - Center `.start` button (`stage.newInstance`, `24px`, `weight: 600`, `padding: 10px 34px`) -> opens `NewInstance` (`Stage.svelte:305,492-496`).
      - Right `.side` button (`stage.installPack`, `var(--muted)`, hover `var(--text)`) -> switches to `Discover` (`Stage.svelte:306-308,478-490`).
- **`Island.svelte`** (`src/features/home/Island.svelte:1-347`):
  - Glass pill (`glass({ radius: 0, shade: 1, track: true })`), 3 states:
    1. **Idle / Failed**: `176x54px`, single `.play` button (`stage.play`, `--display`, `20px`, `weight: 600`), hover `scale(1.04)`, active `scale(0.97)`, disabled (`busy || signingIn`) `opacity: 0.4` (`Island.svelte:119-121,130-131,160-183`).
    2. **Working (`preparing`, `downloading`, `starting`)**: `300x54px`, padding `0 9px 0 14px`; `30x30` SVG circular progress ring (`r=11`, `stroke-width: 3`, `var(--accent)`, track `opacity: 0.2`, indeterminate spinning when `progress === null`) + status label (`Preparing` / `42%` / `Starting`); cancel `36x36` circle button (`X` icon) shown for `preparing` & `downloading` only (`Island.svelte:41-42,106-118,143-147,224-228,269-286,315-339`).
    3. **Running**: responsive width `clamp(room, 260, 576)` x `62px`, padding `0 10px 0 14px`; left `32x32` `Avatar`; middle stats (`gap: 18px`): CPU (`Label` yellow when `>= 85%`), RAM (shown when `width >= 430`, `Label` yellow when `memoryShare >= 0.85`), DISK (shown when `width >= 540`, `KB/s` or `MB/s`), polled every `1500ms` while window focused/visible; right actions: `42x42` console circle button + `42px` tall `.end` quit pill (`10x10` red square + `stage.end`, hover `brightness(1.18)`) (`Island.svelte:10-15,43-76,85-105,149-154,202-218,230-267,288-313`).

### Screen 3: Instance Drawer (All 7 Tabs + Subcomponents)
- **`InstanceDrawer.svelte`** (`src/features/instance/InstanceDrawer.svelte:1-271`):
  - Right-docked glass panel (`glass({ radius: 26, shade: 0.13 })`): `top: 4px; right: 12px; bottom: 12px`, `width: clamp(stageWidth * 0.44, 450, 480)`, `padding: 18px 18px 8px 22px`, `border-radius: var(--r-xl)` (`InstanceDrawer.svelte:74,134-145`).
  - Header (`margin-bottom: 12px`, right-click opens `InstanceMenu` with `manage: false`): `46px` `InstanceIcon`, clickable title (`Label scale=3 fit`) switching to inline rename `<input class="rename">` (`40px`, `20px`, `weight: 600`, `maxlength=48`, Enter blurs/commits, Escape reverts), and `30x30` `.close.circle` button (`InstanceDrawer.svelte:47-98,147-194`).
  - Tab bar (`.tabs`, bottom hairline `var(--edge)`): `Segmented plain` with 6 tabs (`mod`, `resourcepack`, `shader`, `worlds`, `screenshots`, `look`) + right `30x30` `.gear` circle button for `"settings"` tab (hover `bg: var(--raised)`, active `bg: var(--raised), shadow: var(--rim), color: var(--text)`). Default tab: `"mod"` if `instance.loader !== null`, else `"resourcepack"` (`InstanceDrawer.svelte:22-36,100-108,196-262`).
- **Tabs 1–3: `ContentTab.svelte`** (`mod`, `resourcepack`, `shader`) (`src/features/instance/ContentTab.svelte:1-749`):
  - Vanilla + `mod` tab renders `EmptyState` (`scene="box"`, `content.needsLoader` / `content.needsLoaderHint`) instead of `ContentTab` (`InstanceDrawer.svelte:45,118-121`).
  - Command bar (`40px` height, `r-m`): `15px` search icon + `<input class="search" type="search">` (with `typeahead`) + `.bar-controls` (left border `var(--edge)`) containing quiet `Select` for `sort` (`relevance`, `downloads`, `updated`, `newest`) and (for `mod` only) `1x12px` separator + quiet `Select` for `side` (`""`, `client`, `server`, `both`) (`ContentTab.svelte:254-267,437-517`).
  - Scrollable `.body` states:
    - Busy/locked banner: `.locked` (`var(--warning)`, `12px`, `drawer.locked`) disables toggles, removes, installs, updates, imports (`ContentTab.svelte:64,269-271,635-639`).
    - Iris notice row (shown on `shader` tab when loader is `fabric`/`quilt`/`neoforge` and Iris `YL57xq9U` not installed): `drawer.needIris` + `.btn.primary` install button (`ContentTab.svelte:39-40,71-73,272-279`).
    - **Installed section** (when `kindInstalled.length > 0`): heading `Label(content.installed)` + optional `.btn.primary.small` `"Update all (N)"`; collapses to first 6 items unless searching or expanded (`"Show all (N)"`); empty filter hint `.quiet`; each row (`min-height: 46px`, right-click opens `ContentMenu`): `34px` `InstanceIcon`, title + optional red-dot `.fresh` update subtitle, optional `.btn.outline.small` `"Update"` button, `34x20px` square-rounded `.switch` (`border-radius: 6px`, `16x16` thumb `border-radius: 4px`), and `30x30` trash `.remove` button with animated lid (`ContentTab.svelte:41,281-322,390-435,612-730`).
    - Dependent-mod inline confirmation bar (`.dependents`): when disabling/removing a mod required by enabled mods, shows warning text + `Cancel` + `Anyway` (danger) (`ContentTab.svelte:220-240,308-314,732-748`).
    - **Discover on Modrinth section**: heading `Label(content.discover)` + `CategoryPicker` (2-column `340px` dropdown deck with "All" + localized tags filtered by `projectType === kind`); result rows (excluding already owned) with `34px` `InstanceIcon`, bold title + optional side pill tag (`Client` / `Server` / `Client + server`), 1-line truncated description, and `InstallButton` (`30x30` download icon -> `32x32` circular accent progress ring + nudging arrow when busy); `"Show more"` pagination button (`ContentTab.svelte:77-89,324-351,519-558`, `CategoryPicker.svelte:1-179`, `InstallButton.svelte:1-90`).
    - **Skeleton state**: 4 shimmer rows (`34x34` ghost icon + `62%`/`88%` bars, `90ms` stagger) while `!settled && available.length === 0` (`ContentTab.svelte:352-359,560-599`).
    - **Empty & Error states**: offline `EmptyState` (`compact`, `scene="signal"`, `Retry` button) or not-found `EmptyState` (`compact`, `scene="question"`) (`ContentTab.svelte:360-368`).
    - **Footer attribution**: `"Results come from Modrinth, and files from CurseForge can be imported or dropped into the window."` with CurseForge link + native file-picker import link (`.jar`/`.zip`) (`ContentTab.svelte:91-99,371-373,601-610`).
  - Client-side 5-min LRU search cache (60 entries), `200ms` typing debounce, `400ms` update-check delay (`ContentTab.svelte:4-5,37-43,128-165,204-218`).
- **`ContentMenu.svelte`** (`src/features/instance/ContentMenu.svelte:1-69`):
  - `ContextMenu` (`width: 230`, height `(projectId ? 4 : 3) * 34 + 21`): truncated muted title, optional `Open on Modrinth`, `Show in folder`, `Enable`/`Disable` (disabled when locked), `<hr>`, two-click armed `Uninstall` / `Uninstall for sure?` (`danger`, disabled when locked).
- **Tab 4: `InstanceWorlds.svelte`** (`src/features/instance/InstanceWorlds.svelte:1-120`):
  - Empty state: `EmptyState` (`compact`, `scene="globe"`, `worlds.empty` / `empty.worldsHint`).
  - List rows (`min-height: 58px`, separated by `1px solid var(--edge)`): `40x40` pixelated world icon (or `.placeholder` well+rim), folder name + locale-formatted modified date, `.circle` open folder button, `.circle.danger` two-click armed move-to-trash button (resets on blur).
- **Tab 5: `InstanceScreenshots.svelte`** (`src/features/instance/InstanceScreenshots.svelte:1-100`):
  - Empty state: `EmptyState` (`compact`, `scene="camera"`, `screenshots.empty` / `empty.screenshotsHint`).
  - Responsive grid `repeat(auto-fill, minmax(150px, 1fr))`, `gap: 10px`: `16:9` `.image` (`r-m`, hover img `scale(1.04)`, click opens image) + top-right `28x28` translucent `.circle.remove` two-click armed delete button (resets on blur).
- **Tab 6: `InstanceLook.svelte`** (`src/features/instance/InstanceLook.svelte:1-303`):
  - Top `Segmented`: `Background` (`art`) / `Block on stage` (`block`).
  - **Art view**: grid `repeat(auto-fill, minmax(150px, 1fr))`, `gap: 10px`, `16:10` cards: `"Automatic"` card (matched to `gameVersion`) + all 13 `backgrounds`, dark bottom gradient overlay, active `2px var(--text)` ring + `20x20` white circular check tick (`InstanceLook.svelte:55-70,147-247`).
  - **Block view**: current block preview banner (`.current`: `64x64` pedestal with `56px` `BlockThumb`, title + hint, optional `"Use automatic"` button), pill search input (`36px`), `EmptyState` (`compact`, `scene="question"`) if no match, or grid `repeat(auto-fill, minmax(64px, 1fr))`, `gap: 8px` of `44px` `BlockThumb` tiles (Automatic first when unfiltered + sorted `blockCatalog`), active `2px var(--accent)` ring + `16x16` check tick (`InstanceLook.svelte:71-93,103-145,249-302`).
- **Tab 7: `InstanceSettings.svelte` & `InstanceVersions.svelte`** (`src/features/instance/InstanceSettings.svelte:1-222`, `InstanceVersions.svelte:1-202`):
  - 5 grouped sections (`.group` cards with `.group-row` hairlines, `Label` headers):
    1. **General**: Instance name text input (`maxlength=48`, commit on blur/Enter); `InstanceVersions` (Minecraft release picker, Loader picker `Vanilla/Fabric/Quilt/NeoForge/Forge`, Loader version picker when available, LWJGL picker or static label, unavailable-loader note & downgrade warning, `"Switch to {version}"` primary button when dirty); Memory Auto/Custom (`Segmented small` + `MemoryField` when custom).
    2. **Commands (Hooks)**: `preLaunch`, `postExit`, `wrapper` text inputs (commit on blur).
    3. **Notes**: `<textarea maxlength="20000" min-height="96px">` (commit on blur).
    4. **Backup and export**: Duplicate (`Start duplicating` -> opens `DuplicateDialog`), Export (`.zip` and `.mrpack` buttons), Instance folder (`Open`), all busy-gated except Open.
    5. **Removal (Danger Zone)**: `Delete instance` / `Moves to Trash` + two-click armed `.btn.outline.small.danger` (resets on blur, busy-gated).
- **`InstanceMenu.svelte`** (`src/features/instance/InstanceMenu.svelte:1-56`):
  - `ContextMenu` (`width: 220`, `height: 192`): optional `Manage` (shown on stage, omitted in drawer header), `Rename`, `Duplicate instance`, `Open folder`, `<hr>`, two-click armed `Delete instance` / `Move to Trash?` (`danger`, disabled when busy).

### Screen 4: Discover & Project Sheet
- **`Discover.svelte`** (`src/features/discover/Discover.svelte:1-427`):
  - Grid `grid-template-rows: auto minmax(0, 1fr)`; applies right-edge fade mask when `ProjectSheet` (`cover = 512px`) or `SettingsPanel` (`cover = 452px`) is open (`Discover.svelte:51,124,176-185`).
  - Header (`max-width: 1120px`, centered, `padding: 6px 28px 16px`, `gap: 12px`):
    - Pill search input `.query` (`54px` height, `padding: 0 24px`, `20px`, `weight: 500`, auto-focused on view entry, `typeahead`, `220ms` debounce) (`Discover.svelte:18,44-49,126,199-212`).
    - Filters row: `Segmented` sort (`relevance`, `downloads`, `updated`, `newest`) + `.selects` (`170px` Category `Select` with All + 10 pack tags, `150px` Game version `Select` with Any version + releases) (`Discover.svelte:20-21,53-64,127-133,214-226`).
  - Keyboard `Escape` (when no sheet/settings/profiles open): clears `text` if non-empty, else switches `ui.view = "home"` (`Discover.svelte:76-82`).
  - Scrollable `.results` (`padding: 0 28px 28px`, infinite scroll via `IntersectionObserver` with `400px` rootMargin):
    - Failure state: `EmptyState` (`scene="signal"`, `empty.offline`, `.btn.outline` Retry) (`Discover.svelte:137-140`).
    - Empty state: `EmptyState` (`scene="question"`, `empty.packs` / `empty.searchHint`) (`Discover.svelte:142-144`).
    - Result rows (`max-width: 1120px`, `height: 104px`, `gap: 8px`, `r-m`, `var(--raised)` + `var(--rim)`, hover `var(--raised-hover)` + `var(--edge-strong)`):
      - Left `232px` angled-mask `PackCover` (`105deg` mask, `16%` black hover-clearing veil) (`Discover.svelte:149,270-297`, `PackCover.svelte:1-48`).
      - Middle `.text`: `22px` `InstanceIcon` + `16px` bold title + `13px` muted author, 2-line clamped `13px` soft description, `12px` muted download icon + compact download count (`Discover.svelte:150-158,299-347`).
      - Right `-14deg` skewed `.install` tab (`width: 112px`, `margin-right: -26px`): sweeps white primary fill from right on row hover, download arrow drops/bobs on button hover (`Discover.svelte:160-162,349-422`).
- **`ProjectSheet.svelte`** (`src/features/discover/ProjectSheet.svelte:1-331`):
  - Fixed backdrop (`z-index: 25`, `padding: 56px 12px 12px`, right-aligned, click-outside & Escape close).
  - Glass sheet (`glass({ radius: 26, shade: 0.13 })`, `width: min(500px, 100%)`, `r-xl`):
    - Scrollable body (`padding: 14px 14px 8px`, `gap: 16px`): `PackCover` (`max-height: 36vh`), horizontal gallery thumbnail strip (`76x44px`, `opacity: 0.55`, active/hover `1.0`) when `gallery.length > 1`, header (`52px` `InstanceIcon` + `20px` title + author & downloads), selectable description, error/no-version message or version choices (`Pack version` `230px` `Select`, `Minecraft` versions, `Loader` names), and 2-column `"Includes (N)"` mod list (`26px` icons, cached up to 30 versions) (`ProjectSheet.svelte:4-5,93-151,181-321`).
    - Footer (`padding: 10px 16px 16px`, `gap: 12px`): `.btn.outline` `Redirect to Modrinth` + `.btn.primary` `Install` / `Installing` (disabled if `!versionId || installing`) (`ProjectSheet.svelte:153-158,323-330`).

### Screen 5: Accounts & Profile Menu
- **`ProfileMenu.svelte`** (`src/features/accounts/ProfileMenu.svelte:1-397`):
  - Signing-in state (`.pending`, height `38px`): `"Finish signing in in your browser"` + `Cancel` button (`ProfileMenu.svelte:70-74,194-204`).
  - Default trigger (`.current`, height `38px`, pill, `gap: 8px`, `padding: 0 10px 0 6px`, right-click opens `AccountMenu`): active account `24px` `Avatar` + name, OR `plus` icon + `Add profile`; `12px` rotating caret (`180deg` when open); hover/open `bg: var(--raised), shadow: var(--rim)` (`ProfileMenu.svelte:77-86,165-192`).
  - Popover `.panel.liquid` (`top: calc(100% + 8px); right: 0; width: 316px; max-height: calc(100vh - 72px); padding: 6px; r-l; z-index: 10`; outside-click & Escape dismiss):
    1. **`AccountHero.svelte`** (when `active` exists, `height: 200px`, `r-l`): skin-color-tinted radial+linear background, floor shadow ellipse, `176px` animated 3D **`SkinBust.svelte`** (CSS 3D torso/arms/head + overlays, perspective `900px`, rotated `rotateX(-12deg) rotateY(-34deg)`, bottom fade mask, breathes + looks around, computes average torso HSL tint), bottom identity (`20px` display bold name + pill badge `Cracked`/`Microsoft`), top-right `.remove` pill (`Sign out` / two-click armed `Remove for sure?` red) (`AccountHero.svelte:1-121`, `SkinBust.svelte:1-209`).
    2. **Other accounts section** (when `others.length > 0`): `Label(profile.others)` + count pill, search pill input shown when `others.length >= 6`, scrollable list (`max-height: 220px`) of `44px` rows (`28px` `Avatar`, name, kind swapped for `"Switch"` on hover, right-click opens `AccountMenu`), or `"No account with that name"` empty row (`ProfileMenu.svelte:12,96-120,232-319`).
    3. **Add account section**: `Label(profile.addTitle)`, `.sources` grid (`Microsoft` button with 4-color SVG + conditional `Prism` button with rainbow conic swatch and detected username when `api.prismProfile()` returns a name), and offline cracked account form (`maxlength=16`, regex `/^[A-Za-z0-9_]{3,16}$/`, `.btn.primary` `Add` disabled until valid) (`ProfileMenu.svelte:24,122-140,321-389`).
- **`Avatar.svelte`** (`src/features/accounts/Avatar.svelte:1-28`): `8x8` pixelated canvas drawing skin head `(8,8,8,8)` + hat overlay `(40,8,8,8)` when `height === 64`, `border-radius: var(--r-s)`, fallback `bg: var(--surface)`.
- **`AccountMenu.svelte`** (`src/features/accounts/AccountMenu.svelte:1-53`):
  - `ContextMenu` (`width: 220`, `height: 120`): for `demo` accounts shows `Rename` (swaps menu content to inline autofocus form input `height: 34px`, `maxlength=16`, regex validated on submit) + two-click armed `Remove account` / `Remove for sure?` (`danger`).

### Screen 6: Settings & First-Run Setup
- **`SettingsPanel.svelte`** (`src/features/settings/SettingsPanel.svelte:1-270`):
  - Fixed right backdrop (`z-index: 25`, `padding: 56px 12px 12px`, click-outside & Escape close).
  - Glass `<aside>` (`glass({ radius: 26, shade: 0.13 })`, `width: min(440px, 100%)`, `padding: 24px 26px 26px`, `gap: 26px`, `r-xl`):
    - Header: `Label(settings.title, scale=3)`, `"Vendetta {version}"` subtitle, `30x30` `.close.circle`.
    - Section 1 (`Game`): Memory Auto/Custom (auto shows standard GB + modpack GB subtitle; custom reveals `MemoryField` with inline click-to-edit decimal GB input `1..32 GB` and range slider `2048..16384 MB` step `512`), Game window size (`92px` numeric W × `92px` H, placeholders `854` × `480`), 3 `Checkbox` rows (`openConsole`, `minimizeOnLaunch`, `gameTheme`).
    - Section 2 (`Java`): `jvmArgs` text input, `javaPath` text input (saved on blur).
    - Section 3 (`Launcher`): `msClientId` input + `"How to get one"` link, `instancesPath` monospace `<code>` + `"Open"` link, `Language` (`140px` `Select` `Polski`/`English`), `Version` + `"Check for updates"` link.
- **`MemoryField.svelte`** (`src/features/settings/MemoryField.svelte:1-97`):
  - Clickable `20px` bold GB value switches to `62x28px` decimal input (`maxlength=5`, `,` normalized to `.`, clamped `1..32 GB`, Enter/blur commits, Escape cancels + stops propagation) + `input[type=range]` (`2048..16384`, step `512`, `3px` track, `14px` white round thumb).
- **`Setup.svelte`** (`src/features/settings/Setup.svelte:1-282`):
  - Fullscreen onboarding overlay (`z-index: 60`, drag region, shown when `settings.current.setupDone === false`), centered `460px` card (`padding: 26px 28px 24px`, `r-xl`, `var(--bg)`):
    - Header: `38x38` Vendetta cube logo SVG + 4 step progress bars (`22x4px`, `var(--surface)` -> `var(--accent)` for `index <= step`).
    - 4 steps (`min-height: 178px`):
      - Step 0: Welcome + Language `Segmented small` (live locale switch).
      - Step 1: Memory Auto/Custom + optional `MemoryField`.
      - Step 2: Game window size (`72x32px` W × H) + 3 checkboxes (`openConsole`, `minimizeOnLaunch`, `gameTheme`).
      - Step 3: Microsoft account sign-in button (or signed-in confirmation box), footer shows `Skip` (when not signed in) + `Let's go` (`finish` saves settings & calls `completeSetup()`).
    - Footer: `Back` (steps 1–3) and `Next` (steps 0–2, saves on step advance).

### Screen 7: Dialogs
- **`NewInstance.svelte`** (`src/features/dialogs/NewInstance.svelte:1-344`):
  - `.overlay` (`z-index: 30`, click-outside & Escape close), `width: min(528px, calc(100vw - 32px))`, `r-xl`, `var(--bg)`:
    - Top `.banner` (`height: 148px`): dynamic era artwork `<img>` matching selected `version`, gradient fade into `--bg`, top-right blurred `.close.circle`, bottom-aligned borderless `24px` display autofocus name input (`maxlength=48`, placeholder `New instance {version}`).
    - `.content` (`padding: 14px 22px 20px`, `gap: 18px`):
      - Version row: `72px` muted `Label` + pill `.stepper` (`height: 36px`, left/right `28px` arrow buttons + wheel stepping `90ms` throttle + quiet `Select` of all versions) + `Snapshots` `Checkbox`.
      - Loader row: `72px` muted `Label` + `Segmented` (`Vanilla`, `Fabric`, `Quilt`, `NeoForge`, `Forge`).
      - Actions footer (top border `var(--edge)`): left `.alt` buttons `Install a modpack` (opens Discover) + `3px` dot + `Import modpack (.mrpack)` (native dialog `.mrpack`/`.zip`), right `.btn.primary` (`min-width: 108px`, `Create` / `Creating`, disabled while `saving || !version`).
- **`DuplicateDialog.svelte`** (`src/features/dialogs/DuplicateDialog.svelte:1-85`):
  - `.overlay` (`z-index: 40`, click-outside & Escape close), `.dialog.liquid` (`width: min(380px, calc(100vw - 32px))`, `padding: 22px`, `gap: 14px`, `r-l`):
    - `20px` heading, autofocus name input (`maxlength=48`, default `{name} (copy)` / `{name} (kopia)`), `.group` of 7 `42px`-min-height `Checkbox` rows (`worlds`, `servers`, `mods`, `textures`, `shaders`, `settings`, `screenshots`, all default checked), right-aligned `Cancel` (`.btn.outline`) + `Duplicate instance` (`.btn.primary`).
- **`IncompatibleDialog.svelte`** (`src/features/dialogs/IncompatibleDialog.svelte:1-86`):
  - `.overlay` (`z-index: 40`, click-outside & Escape close), `.dialog.liquid` (`width: min(420px, calc(100vw - 32px))`, `padding: 22px 22px 18px`, `gap: 12px`, `r-l`):
    - `20px` title (`incompatible.title`), explanatory paragraph, scrollable well list (`max-height: 180px`, `r-m`) of offending mod names in `var(--warning)` bold, right-aligned `Cancel` (`.btn.outline`) + `Disable and play` (`.btn.primary`, disables offending mods and relaunches).

### Screen 8: Notices & Drop Overlay
- **`NoticeLine.svelte`** (`src/features/shell/NoticeLine.svelte:1-68`):
  - Fixed bottom-center toast (`bottom: 20px`, `z-index: 40`, `max-width: min(620px, calc(100% - 40px))`, `padding: 12px 12px 12px 20px`, `gap: 14px`, `r-m`, `.liquid`, selectable text).
  - Auto-hides after `7000ms` ONLY when no `action` is attached (`NoticeLine.svelte:6,10-14`).
  - Optional action button (`font-weight: 600`: e.g. `Retry`, `Show logs`, `Settings`) + `24x24` circle close button (`Icon name="close" scale={1.5}`).
- **`DropOverlay.svelte`** (`src/features/shell/DropOverlay.svelte:1-111`):
  - Fixed fullscreen (`z-index: 80`, `pointer-events: none`), tinted via `tintOf(art)` (`src/render/tint.ts:1-70`) when `usable`, neutral gray `rgb(140 140 150)` when unusable.
  - Centered `.card.liquid` (`min-width: 280px`, `padding: 26px 34px 24px`, `gap: 8px`, `r-xl`): `58x58` bobbing gradient `.orb` with `26x26` download-tray arrow SVG, `16px` bold title (`drop.toInstance` / `drop.newInstance` / `drop.unknown`), and `13px` muted comma-joined breakdown (`Mods: N`, `Resource packs: N`, `Shaders: N`, `Instances: N`).
  - Drag-drop behavior (`src/app/App.svelte:49-91`): `enter` classifies paths via `classify_files`, `leave` cancels, `drop` imports `.mrpack`/`.zip` instances and imports mod/resourcepack/shader files into selected instance, then shows summary notice.

### Screen 9: Console Window & Profiler
- **`ConsoleWindow.svelte`** (`src/features/console/ConsoleWindow.svelte:1-462`):
  - Uses `GlassBackdrop` with `veil={0.34}` and current instance's art (`ConsoleWindow.svelte:65,227`).
  - Header (`min-height: 54px`, drag region, `padding: 0 18px`, macOS `padding-left: 88px`, 3-column grid `minmax(0, 1fr) auto minmax(0, 1fr)`):
    - Left: when `live.length >= 2`, `180px` `Select` of live+target instances; otherwise instance name (`16px`, `weight: 600`) + muted `gameVersion` (`13px`) (`ConsoleWindow.svelte:231-240,308-341`).
    - Center: `Segmented` (`Console` / `Profiler`) (`ConsoleWindow.svelte:241`).
  - Escape order: clears `search` if non-empty, else switches from `profiler` back to `console` (`ConsoleWindow.svelte:219-225`).
  - **Console view**:
    - Tools bar (`padding: 2px 18px 12px`, `gap: 10px`): `Segmented small` filter (`All`, `Errors [N]`, `Warnings [N]`), pill search input (`30px` height, `typeahead`), `.actions` buttons (`30px` `.btn.outline`: `Copy` -> `Copied` for `1400ms`, `Log file`, `Clear`) (`ConsoleWindow.svelte:201-216,248-261,343-374`).
    - Virtualized log viewport (`.lines`, `CAPACITY = 6000`, `VISIBLE = 1800`, `ROW_ESTIMATE = 22`, `OVERSCAN = 18`, `STICK_DISTANCE = 48`, bg `var(--panel)`, top border `var(--edge)`, selectable text):
      - Empty state: `EmptyState` (`compact`, `scene="sleep"`, `console.idle` / `console.empty`).
      - Log rows (`grid-template-columns: 3px 64px minmax(0, 1fr)`, `gap: 12px`, `padding: 1.5px 18px`): `2.5px` severity bar (`error`/`warn`), `time` (`HH:MM:SS`, `var(--faint)`), `<pre>` with parsed `§`/`&`/ANSI colored/bold spans, tooltip `title={line.source}` (`ConsoleWindow.svelte:263-277,376-452`).
      - Floating `"Jump to end"` (`.jump.btn.primary`, `right: 24px; bottom: 16px; height: 32px`) shown when `!following` (`ConsoleWindow.svelte:279-281,454-461`).
- **`Profiler.svelte`** (`src/features/console/Profiler.svelte:1-225`):
  - Polls `process_sample` every `1000ms` while document visible; retains 60-sample rolling history + session peak memory (`Profiler.svelte:8-48`).
  - Idle state (`sample === null`): `EmptyState` (`compact`, `scene="sleep"`, `profiler.idle` / `profiler.idleHint`) (`Profiler.svelte:121-123`).
  - Live state: 2-column grid (`minmax(150px, 1fr) auto`, top border `var(--edge)`, column divider `var(--edge)`):
    - Left card (`Memory`): `Label`, `48px` GB readout + `20px` `GB`, allocated & peak subtitles, smooth cubic-Bezier SVG area/line chart (`viewBox 0 0 60 100`, ceiling `max(limit, peak) * 1.05`) (`Profiler.svelte:50-75,90-101`).
    - Right card (`CPU`): `Label`, `48px` integer `%` readout, hint `"of the whole processor"`, smooth cubic-Bezier SVG area/line chart (ceiling `max(25, ...cpu) * 1.2`) (`Profiler.svelte:76,103-113`).
    - Bottom 3-column `<dl>` (`padding: 16px 22px 4px`, top border `var(--edge)`): `Play time`, `Disk read`, `Disk write` (`20px`, `weight: 600`, `tabular-nums`) (`Profiler.svelte:115-119,204-224`).

---

## 7. Complete Asset Inventory

- **13 Era Background Artworks** (`src/assets/backgrounds/*.webp`, mapped in `src/render/art.ts:1-50`):
  1. `deep-freeze.webp` (`26.4`, default)
  2. `wilderness-bound.webp` (`26.3`)
  3. `chaos-cubed.webp` (`26.2`)
  4. `tiny-takeover.webp` (`26.1`)
  5. `mounts-of-mayhem.webp` (`1.21.11`)
  6. `copper-age.webp` (`1.21.9`)
  7. `chase-the-skies.webp` (`1.21.6`)
  8. `spring-to-life.webp` (`1.21.5`)
  9. `garden-awakens.webp` (`1.21.4`)
  10. `tricky-trials.webp` (`1.21`)
  11. `anniversary.webp` (`1.19`)
  12. `java-edition.webp` (`1.17`, fallback)
  13. `nether-update.webp` (`1.16`)
- **App Icon & Logo**: `icon.svg` (isometric 3-face cube, duplicated inline in `src/features/settings/Setup.svelte:71-77`) and platform icons in `src-tauri/icons/*`.
- **Shared SVG Icons** (`src/ui/icons.ts:1-13`, `src/ui/Icon.svelte:1-22`, `viewBox="0 0 16 16"`, `size = round(7 * scale + 2)`, `stroke-width = 24 / size`): `close`, `plus`, `download`, `folder`, `check`, `chevron`, `minimize`, `maximize`.
- **Component-Inline SVGs**:
  - `Navbar.svelte:29-47`: update tray-arrow, console terminal rect+prompt, settings two-slider toggles (`24x24`, `stroke-width: 1.8`).
  - `Island.svelte:100,108-111,116`: console `18x18` prompt, progress ring `26x26` (`r=11`), cancel `12x12` cross.
  - `ContentTab.svelte:255-258,301-305`: search magnifier (`18x18`), animated-lid trash can (`20x20`).
  - `InstallButton.svelte:17-21`: progress ring (`32x32`, `r=13`) + downward arrow (`20x20`).
  - `InstanceDrawer.svelte:103-106`: gear icon (`20x20`).
  - `InstanceLook.svelte:33`: check mark (`12x12`).
  - `NewInstance.svelte:95,101`: left/right chevrons (`12x12`).
  - `ProfileMenu.svelte:85,126`: dropdown caret (`12x12`), Microsoft 4-pane logo (`21x21`).
  - `DropOverlay.svelte:29`: download-to-tray arrow (`24x24`).
- **Fonts**: Geist Variable, Unbounded Variable, JetBrains Mono Variable (`src/styles/fonts.css`, `src/styles/mono.css`, `vendetta-2/assets/fonts/*.ttf`).
- **Bundled In-Game Dark Theme Resource Pack** (`src-tauri/theme/`, 16 files embedded via `include_bytes!` in `src-tauri/src/game/theme.rs:16-33`).
- **OAuth Completion HTML**: `src-tauri/src/auth/completed.html` (embedded in `src-tauri/src/auth/oauth.rs:20`).
- **Runtime Client-Jar Assets** (via `game/textures.rs`):
  - Block textures for all blocks in `blockCatalog` (`src/render/blocks.ts:40-163`), `block/birch_planks`, `block/item_frame`, `block/oak_planks`, `block/lime_wool`, `block/red_wool`, `block/destroy_stage_0..9`.
  - Sign texture `gui/signs/oak` (`src/render/textures.ts:308`).
  - Entity textures: `entity/player/{wide,slim}/{steve,alex,ari,efe,kai,makena,noor,sunny,zuri}` (`src/render/textures.ts:24,144`), `entity/ghast/ghast`, `entity/ghast/happy_ghast` (`src/ui/Mascot.svelte:79`).
  - Bitmap pixel font layout `assets/minecraft/font/include/default.json` and referenced font PNG atlases (`src-tauri/src/game/textures.rs:24`, `src/render/pixelfont.ts:90-92`).
- **Localization**: `pl` (default) and `en`, 340 message keys (`src/i18n/pl.ts:1-345`, `src/i18n/en.ts:1-345`, `src/i18n/translate.svelte.ts:1-31`, `src/i18n/describe.ts:1-33`) + locale-aware number/time formatters (`src/utils/format.ts:1-46`).

---

## 8. Complete IPC Contract (Commands, Events & Plugins)

### 8.1 Commands (68 total, `src/ipc/api.ts:36-129`, `src-tauri/src/commands/mod.rs:19-88`)
- **Accounts (8)** (`src-tauri/src/commands/accounts.rs:10-55`):
  - `sign_in() -> Accounts`
  - `cancel_sign_in() -> ()`
  - `prism_profile() -> Option<String>`
  - `import_prism_account() -> Accounts`
  - `add_demo_profile(name: String) -> Accounts`
  - `rename_account(id: String, name: String) -> Accounts`
  - `select_account(id: String) -> Accounts`
  - `sign_out(id: String) -> Accounts`
- **Console (4)** (`src-tauri/src/commands/console.rs:9-35`):
  - `open_console(instance: String) -> ()`
  - `console_target() -> Option<String>`
  - `console_lines(instance: String) -> Vec<ConsoleLine>`
  - `clear_console(instance: String) -> ()`
- **Content (10)** (`src-tauri/src/commands/content.rs:47-194`):
  - `instance_content(id: String) -> Vec<ContentItem>`
  - `set_content_enabled(id: String, file: String, enabled: bool) -> ()`
  - `remove_content(id: String, file: String) -> Instance`
  - `reveal_content(instance: String, file: String) -> ()`
  - `install_content(instance: String, projectId: String, versionId: Option<String>) -> Instance`
  - `content_updates(instance: String) -> Vec<ContentUpdate>`
  - `update_content(instance: String, file: String, versionId: String) -> Instance`
  - `content_requirements(instance: String) -> HashMap<String, Vec<String>>`
  - `classify_files(paths: Vec<PathBuf>) -> Vec<DroppedFile>`
  - `import_content(instance: String, paths: Vec<PathBuf>) -> usize`
- **Discover (7)** (`src-tauri/src/commands/discover.rs:9-59`):
  - `search_projects(query: SearchQuery) -> SearchPage`
  - `project_details(id: String) -> ProjectDetails`
  - `pack_contents(versionId: String) -> Vec<PackEntry>`
  - `content_categories() -> Vec<CategoryTag>`
  - `install_pack(projectId: String, versionId: String) -> Instance`
  - `open_modrinth_project(projectId: String) -> ()`
  - `open_curseforge(kind: String) -> ()`
- **Game & Textures (7)** (`src-tauri/src/commands/game.rs:10-52`):
  - `play(id: String) -> ()`
  - `cancel_task(id: String) -> ()`
  - `process_sample(instance: String) -> Option<Sample>`
  - `reveal_game_log(id: String) -> ()`
  - `game_textures(names: Vec<String>) -> Response` (little-endian length-prefixed binary bundle)
  - `game_font() -> String`
  - `skin_texture(url: String) -> Response` (raw PNG bytes)
- **Instances & Versions (19)** (`src-tauri/src/commands/instances.rs:36-281`):
  - `snapshot() -> Snapshot`
  - `list_instances() -> Vec<Instance>`
  - `select_instance(id: String) -> ()`
  - `create_instance(name: String, gameVersion: String, loader: Option<LoaderKind>) -> Instance`
  - `rename_instance(id: String, name: String) -> Instance`
  - `set_instance_memory(id: String, megabytes: Option<u32>) -> Instance`
  - `set_instance_look(id: String, block: Option<String>, background: Option<String>) -> Instance`
  - `set_instance_notes(id: String, notes: String) -> Instance`
  - `set_instance_hooks(id: String, hooks: Hooks) -> Instance`
  - `delete_instance(id: String) -> ()`
  - `open_instance_dir(id: String) -> ()`
  - `duplicate_instance(id: String, name: String, parts: Vec<Part>) -> Instance`
  - `export_instance(id: String, format: ExportFormat) -> ()`
  - `import_instance(path: PathBuf) -> Instance`
  - `list_versions() -> VersionCatalog`
  - `loader_versions(kind: LoaderKind, gameVersion: String) -> Vec<String>`
  - `lwjgl_versions(gameVersion: String) -> LwjglVersions`
  - `check_compatibility(id: String, gameVersion: String, loader: Option<LoaderKind>) -> Compatibility`
  - `change_versions(id: String, gameVersion: String, loader: Option<Loader>, lwjgl: Option<String>) -> Instance`
- **Library (4)** (`src-tauri/src/commands/library.rs:33-75`):
  - `instance_worlds(id: String) -> Vec<World>`
  - `instance_screenshots(id: String) -> Vec<Screenshot>`
  - `open_library_item(id: String, folder: "saves" | "screenshots", name: String) -> ()`
  - `trash_library_item(id: String, folder: "saves" | "screenshots", name: String) -> ()`
- **Settings (6)** (`src-tauri/src/commands/settings.rs:10-48`):
  - `get_settings() -> Settings`
  - `save_settings(settings: GlobalSettings) -> Settings`
  - `complete_setup() -> Settings`
  - `memory_advice() -> MemoryAdvice`
  - `instances_path() -> String`
  - `open_instances_dir() -> ()`
- **System (3)** (`src-tauri/src/commands/system.rs:9-22`):
  - `app_version() -> String`
  - `reveal_window() -> ()`
  - `open_microsoft_setup() -> ()`

### 8.2 Backend-to-Frontend Events (5 total, `src-tauri/src/app/events.rs:1-5`, `src/ipc/api.ts:102-128`)
1. `"task-state"`: `{ instance: string, state: TaskState }` (`src-tauri/src/runner/tasks.rs:41-45,154-156`)
2. `"content-progress"`: `{ projectId: string, done: u64, total: u64 }` (`src-tauri/src/commands/content.rs:39-45,97-104`)
3. `"console-lines"`: `{ instance: string, lines: ConsoleLine[] }` emitted to `"console"` window in chunks of 250 (`src-tauri/src/console/mod.rs:25,38-42,238-247`)
4. `"console-target"`: `instance: string` emitted on console open or launch reset (`src-tauri/src/commands/console.rs:15`, `src-tauri/src/console/mod.rs:160-163`)
5. `"settings-changed"`: `Settings` emitted on `save_settings` and `complete_setup` (`src-tauri/src/commands/settings.rs:23,31`)

### 8.3 Tauri Runtime APIs Used Directly by UI
- Drag & drop events: `getCurrentWebview().onDragDropEvent` (`enter`, `leave`, `drop`) (`src/app/App.svelte:77-89`).
- Native file dialog: `@tauri-apps/plugin-dialog` `open(...)` for importing mods/packs (`jar`, `zip`) and modpack archives (`mrpack`, `zip`) (`src/features/instance/ContentTab.svelte:16,92-96`, `src/features/dialogs/NewInstance.svelte:2,65`).
- Asset protocol: `convertFileSrc` for local world icons (`saves/*/icon.png`) and screenshots (`screenshots/*.png`) (`src/features/instance/InstanceWorlds.svelte:3,46`, `src/features/instance/InstanceScreenshots.svelte:3,44`, `src-tauri/tauri.conf.json:30-36`).
- Window controls (non-macOS): `minimize()`, `toggleMaximize()`, `close()` (`src/features/shell/WindowControls.svelte:4-18`).
- Clipboard: `navigator.clipboard.writeText` in console copy (`src/features/console/ConsoleWindow.svelte:205`).
- Backend Tauri coupling to decouple in Phase 1 (exact 4 files):
  1. `src-tauri/src/error.rs:20-22,105` (`tauri::Error`, `tauri_plugin_opener::Error`)
  2. `src-tauri/src/runner/mod.rs:10,18,30,60,101,147,192,204-206,224-227` (`AppHandle`, `WebviewWindow`, `tauri::async_runtime::spawn`, minimize/unminimize hook)
  3. `src-tauri/src/runner/tasks.rs:5,8,53,76,154-156` (`AppHandle`, `Emitter` for `task-state`)
  4. `src-tauri/src/console/mod.rs:11,19,99,107,160-163,239-246,250-252` (`AppHandle`, `Emitter`, `windows::console` check for `console-lines` / `console-target`)
