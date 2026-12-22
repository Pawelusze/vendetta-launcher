<script lang="ts">
  import { t } from "../../i18n/translate.svelte";
  import { api, type Instance } from "../../ipc/api";
  import { onMount, tick } from "svelte";
  import { blockFor, GRASS, type BlockStatus } from "../../render/blocks";
  import { glassRenderer } from "../../render/glass";
  import { accounts } from "../../state/accounts.svelte";
  import { instances } from "../../state/instances.svelte";
  import { settings } from "../../state/settings.svelte";
  import { ui } from "../../state/ui.svelte";
  import { taskLabel } from "../../i18n/describe";
  import { placement, Scene } from "../../render/scene";
  import { skinOf } from "../../render/textures";
  import ActionBar from "./ActionBar.svelte";
  import Island from "./Island.svelte";
  import InstanceTags from "./InstanceTags.svelte";

  const WHEEL_STEP_MS = 170;
  const FLOOR = 74;
  const FOOTER = 96;
  const SETTINGS_WIDTH = 440;
  const PANEL_MARGIN = 12;
  const ISLAND_SIDES = 480;
  const DRAWER_MIN = 450;
  const DRAWER_MAX = 480;
  const UNIT_MAX = 270;
  const MAX_PIXEL_RATIO = 2;
  const REVEAL_LIMIT_MS = 160;
  const DRAWER_SHARE = 0.44;
  const SLIDE_MS = 560;

  const items = $derived(instances.list);
  const selected = $derived(instances.selected);
  const current = $derived(Math.max(0, items.findIndex((instance) => instance.id === selected?.id)));
  const blocks = $derived(items.length > 0 ? items.map((instance) => blockFor(instance, statusOf(instance.id))) : [GRASS]);
  const skin = $derived(skinOf(accounts.active));

  function statusOf(id: string): BlockStatus | undefined {
    const phase = instances.taskOf(id).phase;
    if (phase === "running") return "running";
    return phase === "failed" ? "crashed" : undefined;
  }

  const visible = $derived(ui.view === "home" && settings.current.setupDone !== false && !ui.creating);
  const task = $derived(selected ? instances.taskOf(selected.id) : null);
  const progress = $derived(selected ? instances.progressOf(selected.id) : null);
  const busy = $derived(selected ? instances.isBusy(selected.id) : false);
  const status = $derived(task ? taskLabel(task, progress) : "");

  let scene = $state<Scene>();
  let host = $state<HTMLElement>();
  let canvas = $state<HTMLCanvasElement>();
  let unit = $state(150);
  let stageWidth = $state(1200);
  let hovered = $state<string | null>(null);
  let menu = $state<{ instance: Instance; x: number; y: number } | null>(null);
  let renaming = $state<string | null>(null);
  let draft = $state("");
  let nameField = $state<HTMLInputElement>();
  let previous: string | undefined;
  let hostBox: DOMRect | null = null;
  let lastWheel = 0;

  const drawerOpen = $derived(ui.drawer && selected !== null);
  const drawerWidth = $derived(Math.max(DRAWER_MIN, Math.min(DRAWER_MAX, stageWidth * DRAWER_SHARE)));
  const panelWidth = $derived(
    drawerOpen ? drawerWidth : ui.settingsOpen ? Math.min(SETTINGS_WIDTH, stageWidth - PANEL_MARGIN * 2) : 0,
  );
  const shift = $derived(-panelWidth / 2);
  const islandRoom = $derived(panelWidth > 0 ? stageWidth - panelWidth - 56 : stageWidth - ISLAND_SIDES);

  onMount(() => {
    if (!canvas || !host) return;
    const active = new Scene(canvas);
    const updateBox = () => {
      if (host) hostBox = host.getBoundingClientRect();
    };
    const observer = new ResizeObserver(([entry]) => {
      if (!entry) return;
      const { width, height } = entry.contentRect;
      stageWidth = width;
      unit = Math.max(104, Math.min(UNIT_MAX, Math.min(width * 0.2, (height - FOOTER) * 0.235)));
      active.resize(width, height, Math.min(MAX_PIXEL_RATIO, window.devicePixelRatio), { size: unit, floor: FLOOR + FOOTER });
      updateBox();
    });
    observer.observe(host);
    window.addEventListener("resize", updateBox);
    scene = active;
    void reveal();
    return () => {
      window.removeEventListener("resize", updateBox);
      observer.disconnect();
      active.destroy();
    };
  });

  $effect(() => {
    if (!scene) return;
    const id = selected?.id;
    scene.setBlocks(blocks, current, previous === undefined);
    if (previous && id && previous !== id) scene.hop();
    previous = id;
    scene.showGhosts(items.length > 0);
  });

  $effect(() => {
    scene?.setSkin(skin);
  });

  $effect(() => {
    scene?.setProgress(progress);
  });

  $effect(() => {
    scene?.setShift(shift);
    scene?.setInset(panelWidth > 0 ? panelWidth + PANEL_MARGIN : 0);
    glassRenderer.touch(SLIDE_MS);
  });

  $effect(() => {
    if (visible) scene?.start();
    else scene?.stop();
  });

  async function reveal() {
    await tick();
    if (settings.current.setupDone !== false) {
      await Promise.race([
        glassRenderer.settled,
        new Promise((resolve) => setTimeout(resolve, REVEAL_LIMIT_MS)),
      ]);
    }
    document.documentElement.dataset.ready = "true";
    glassRenderer.flush();
    glassRenderer.touch(400);
    await api.revealWindow();
    setTimeout(() => instances.ensureCatalog(), 120);
  }

  function openMenu(event: MouseEvent, instance: Instance) {
    event.preventDefault();
    menu = { instance, x: event.clientX, y: event.clientY };
  }

  async function startRename() {
    if (!selected) return;
    ui.drawer = false;
    draft = selected.name;
    renaming = selected.id;
    await tick();
    nameField?.select();
  }

  function commitRename() {
    const id = renaming;
    renaming = null;
    const current = items.find((instance) => instance.id === id);
    if (id && current && draft.trim() && draft.trim() !== current.name) void instances.rename(id, draft);
  }

  function onRenameKey(event: KeyboardEvent) {
    if (event.key === "Enter") commitRename();
    if (event.key === "Escape") {
      event.stopPropagation();
      renaming = null;
    }
  }

  function place(offset: number) {
    const { shift: slide, scale, visible: shown } = placement(offset);
    return {
      transform: `translateX(calc(-50% + var(--shift) + var(--s) * ${slide})) scale(${scale})`,
      shown,
    };
  }

  function move(step: number) {
    const next = items[Math.min(items.length - 1, Math.max(0, current + step))];
    if (next) instances.select(next.id);
  }

  function onWheel(event: WheelEvent) {
    if ((event.target as HTMLElement).closest(".drawer")) return;
    const delta = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
    const now = performance.now();
    if (Math.abs(delta) < 4 || now - lastWheel < WHEEL_STEP_MS) return;
    lastWheel = now;
    move(Math.sign(delta));
  }

  function onKeydown(event: KeyboardEvent) {
    if (!visible || ui.creating || ui.settingsOpen || ui.profilesOpen || ui.duplicating) return;
    if (event.key === "Escape" && !event.defaultPrevented) ui.drawer = false;
    if ((event.target as HTMLElement).tagName === "INPUT") return;
    if (event.key === "ArrowRight") move(1);
    if (event.key === "ArrowLeft") move(-1);
  }

  function onPointerMove(event: PointerEvent) {
    if (!visible || ui.creating || !host || !scene) return;
    const box = hostBox ?? (hostBox = host.getBoundingClientRect());
    scene.point(event.clientX - box.left, box.bottom - event.clientY);
  }
</script>

<svelte:window onkeydown={onKeydown} onpointermove={onPointerMove} />

<section
  class="stage"
  bind:this={host}
  style:--s="{unit}px"
  style:--floor="{FLOOR}px"
  style:--shift="{shift}px"
  onwheel={onWheel}
>
  <canvas bind:this={canvas} class:receded={ui.creating}></canvas>
  <div class="scene">
    {#each items as instance, index (instance.id)}
      {@const offset = index - current}
      {@const spot = place(offset)}
      {@const slotProgress = instances.progressOf(instance.id)}
      {@const slotStatus = statusOf(instance.id)}
      {@const slotTask = instances.taskOf(instance.id)}
      <button
        class="slot"
        aria-label={instance.name}
        tabindex={Math.abs(offset) > 2 ? -1 : 0}
        disabled={!spot.shown}
        style:transform={spot.transform}
        oncontextmenu={(event) => openMenu(event, instance)}
        onpointerenter={() => (hovered = instance.id)}
        onpointerleave={() => (hovered = null)}
        onclick={() => (offset === 0 ? ui.toggleDrawer() : instances.select(instance.id))}
      >
        {#if slotStatus}
          {#if slotStatus === "running" || hovered === instance.id}
            <span class="bar">
              <ActionBar
                label={slotStatus === "running" ? "Running" : "Crashed"}
                color={slotStatus === "running" ? "white" : "red"}
                startedAt={slotTask.phase === "running" ? slotTask.startedAt : null}
              />
            </span>
          {/if}
        {:else if offset === 0}
          <span class="hint">{drawerOpen ? t("common.close") : t("stage.manage")}</span>
        {/if}
        {#if slotProgress !== null && offset !== 0}
          <span class="track"><i style:transform="scaleX({slotProgress})"></i></span>
        {/if}
      </button>
    {/each}
    {#if items.length > 0}
      {#each [{ side: -1, offset: -1 - current }, { side: 1, offset: items.length - current }] as end (end.side)}
        {@const spot = place(end.offset)}
        <button
          class="slot"
          aria-label={t("stage.newInstance")}
          disabled={!spot.shown}
          style:transform={spot.transform}
          onpointerenter={() => scene?.hoverGhost(end.side)}
          onpointerleave={() => scene?.hoverGhost(0)}
          onclick={() => (ui.creating = true)}
        ></button>
      {/each}
    {/if}
  </div>

  <footer>
    {#if selected}
      <div class="identity" class:covered={panelWidth > 0} role="group" oncontextmenu={(event) => selected && openMenu(event, selected)}>
        {#if renaming === selected.id}
          <input
            class="name rename"
            type="text"
            maxlength="48"
            aria-label={t("menu.rename")}
            bind:this={nameField}
            bind:value={draft}
            onblur={commitRename}
            onkeydown={onRenameKey}
          />
        {:else}
          <button class="name hidden" title={t("menu.rename")} onclick={startRename}>{selected.name}</button>
        {/if}
        <button class="details hidden" onclick={() => ui.toggleDrawer()}>
          <InstanceTags instance={selected} />
        </button>
      </div>
      <div class="play" ontransitionend={() => glassRenderer.touch(60)}>
        <Island
          instance={selected}
          {task}
          {progress}
          {status}
          disabled={busy || accounts.signingIn}
          onplay={() => instances.play(selected.id)}
          oncancel={() => instances.cancel(selected.id)}
          room={islandRoom}
        />
      </div>
      <div></div>
    {:else}
      <div></div>
      <button class="start" onclick={() => (ui.creating = true)}>{t("stage.newInstance")}</button>
      <div class="side">
        <button onclick={() => ui.discover()}>{t("stage.installPack")}</button>
      </div>
    {/if}
  </footer>

  {#if menu}
    {#await import("../instance/InstanceMenu.svelte") then { default: InstanceMenu }}
      <InstanceMenu {...menu} onrename={startRename} onclose={() => (menu = null)} />
    {/await}
  {/if}

  {#if drawerOpen && selected}
    {#key selected.id}
      {#await import("../instance/InstanceDrawer.svelte") then { default: InstanceDrawer }}
        <InstanceDrawer instance={selected} width={drawerWidth} />
      {/await}
    {/key}
  {/if}
</section>

<style>
  .stage {
    position: relative;
    display: grid;
    grid-template-rows: minmax(0, 1fr) 96px;
    height: 100%;
    overflow: hidden;
  }

  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    transition: opacity 200ms ease-out;
  }

  canvas.receded {
    opacity: 0;
  }

  .scene {
    position: relative;
    z-index: 1;
    min-height: 0;
  }

  .slot {
    position: absolute;
    bottom: var(--floor);
    left: 50%;
    width: calc(var(--s) * 1.5);
    height: calc(var(--s) * 1.532);
    transform-origin: 50% 100%;
    transition: transform 380ms cubic-bezier(0.25, 0.75, 0.25, 1);
  }

  .slot:disabled {
    visibility: hidden;
  }

  .hint {
    position: absolute;
    bottom: -30px;
    left: 0;
    right: 0;
    width: max-content;
    margin-inline: auto;
    color: var(--text);
    font-size: var(--size-md);
    font-weight: 500;
    text-align: center;
    opacity: 0;
    transition: opacity 140ms var(--ease);
  }

  .bar {
    position: absolute;
    bottom: -36px;
    left: 0;
    right: 0;
    width: max-content;
    margin-inline: auto;
    animation: fade-in 140ms ease-out;
  }

  .slot:hover .hint,
  .slot:focus-visible .hint {
    opacity: 0.9;
  }

  .track {
    position: absolute;
    right: 18%;
    bottom: -8px;
    left: 18%;
    height: 2px;
    overflow: hidden;
    background: var(--surface);
  }

  .track i {
    display: block;
    height: 100%;
    background: var(--text);
    transform-origin: left;
  }

  footer {
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 24px;
    padding: 0 28px;
  }

  .identity {
    display: grid;
    justify-self: start;
    gap: 4px;
    max-width: 100%;
    min-width: 0;
    text-align: left;
  }

  .name {
    overflow: hidden;
    font-family: var(--display);
    font-size: clamp(22px, 2.8vw, 30px);
    font-weight: 600;
    letter-spacing: var(--tight);
    line-height: 1.12;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .identity.covered {
    visibility: hidden;
  }

  button.name {
    max-width: 100%;
    text-align: left;
  }

  .rename,
  .rename:focus {
    width: 100%;
    height: auto;
    padding: 0;
    border-radius: 0;
    background: none;
  }

  .details {
    max-width: 100%;
    text-align: left;
  }

  .play {
    position: relative;
    display: grid;
    place-items: center;
    height: 96px;
    transform: translateX(var(--shift));
    transition: transform 380ms cubic-bezier(0.25, 0.75, 0.25, 1);
  }

  .side {
    display: flex;
    justify-content: flex-end;
  }

  .side button {
    color: var(--muted);
    font-weight: 500;
  }

  .side button:hover {
    color: var(--text);
  }

  .start {
    padding: 10px 34px;
    font-size: var(--size-2xl);
    font-weight: 600;
  }

  .hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
