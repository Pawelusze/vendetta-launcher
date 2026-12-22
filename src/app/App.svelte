<script lang="ts">
  import GlassBackdrop from "../features/shell/GlassBackdrop.svelte";
  import Navbar from "../features/shell/Navbar.svelte";
  import NoticeLine from "../features/shell/NoticeLine.svelte";
  import Stage from "../features/home/Stage.svelte";
  import { backgroundFor, defaultBackground } from "../render/art";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount } from "svelte";
  import { content } from "../state/content.svelte";
  import { instances } from "../state/instances.svelte";
  import { notices } from "../state/notices.svelte";
  import { settings } from "../state/settings.svelte";
  import { ui } from "../state/ui.svelte";
  import { api, type DroppedKind } from "../ipc/api";
  import { t } from "../i18n/translate.svelte";
  import { fallbackTint, tintOf } from "../render/tint";
  import type DiscoverComponent from "../features/discover/Discover.svelte";

  const EMPTY: Record<DroppedKind, number> = { instance: 0, mod: 0, resourcepack: 0, shader: 0, unknown: 0 };
  const CONTENT: readonly DroppedKind[] = ["mod", "resourcepack", "shader"];

  const art = $derived(
    instances.selected ? backgroundFor(instances.selected.gameVersion, instances.selected.background) : defaultBackground,
  );
  const veil = $derived(ui.view === "home" ? 1.14 : 0);

  let DiscoverView = $state.raw<typeof DiscoverComponent | null>(null);
  let dragging = $state(false);
  let counts = $state({ ...EMPTY });
  let tint = $state(fallbackTint);
  let ticket = 0;

  $effect(() => {
    if (ui.view === "discover" && !DiscoverView) {
      void import("../features/discover/Discover.svelte").then((module) => (DiscoverView = module.default));
    }
  });

  $effect(() => {
    if (!dragging) return;
    const source = art;
    let live = true;
    void tintOf(source).then((color) => live && (tint = color));
    return () => {
      live = false;
    };
  });

  async function classify(paths: string[]) {
    const current = ++ticket;
    const kinds = await api.classifyFiles(paths).catch(() => []);
    if (current !== ticket) return null;
    const next = { ...EMPTY };
    for (const kind of kinds) next[kind] += 1;
    counts = next;
    return kinds;
  }

  async function drop(paths: string[]) {
    const kinds = await classify(paths);
    dragging = false;
    if (!kinds) return;
    const contentFiles = paths.filter((_, index) => CONTENT.includes(kinds[index] ?? "unknown"));
    for (const [index, path] of paths.entries()) {
      if (kinds[index] === "instance") void instances.importArchive(path);
    }
    const target = instances.selected;
    if (contentFiles.length > 0 && target) {
      const added = await content.importFiles(target, contentFiles);
      notices.show(added > 0 ? t("drop.added", { count: added, name: target.name }) : t("drop.nothing"));
    } else if (kinds.every((kind) => kind === "unknown")) {
      notices.show(t("drop.nothing"));
    }
  }

  onMount(() => {
    const listening = getCurrentWebview().onDragDropEvent((event) => {
      const payload = event.payload;
      if (payload.type === "enter") {
        dragging = true;
        counts = { ...EMPTY };
        void classify(payload.paths);
      } else if (payload.type === "leave") {
        dragging = false;
        ticket++;
      } else if (payload.type === "drop") {
        void drop(payload.paths);
      }
    });
    return () => void listening.then((unlisten) => unlisten());
  });

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    if (ui.closeTopmost()) event.preventDefault();
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if dragging}
  {#await import("../features/shell/DropOverlay.svelte") then { default: DropOverlay }}
    <DropOverlay {tint} {counts} target={instances.selected?.name ?? null} />
  {/await}
{/if}

<GlassBackdrop {art} {veil} />

<div class="shell">
  <Navbar />
  <main>
    <div class="view" hidden={ui.view !== "home"}>
      <Stage />
    </div>
    {#if DiscoverView}
      <div class="view" hidden={ui.view !== "discover"}>
        <DiscoverView />
      </div>
    {/if}
  </main>
  <NoticeLine />
</div>

{#if ui.creating}
  {#await import("../features/dialogs/NewInstance.svelte") then { default: NewInstance }}
    <NewInstance />
  {/await}
{/if}

{#if ui.settingsOpen}
  {#await import("../features/settings/SettingsPanel.svelte") then { default: SettingsPanel }}
    <SettingsPanel />
  {/await}
{/if}

{#if ui.incompatible}
  {#await import("../features/dialogs/IncompatibleDialog.svelte") then { default: IncompatibleDialog }}
    <IncompatibleDialog />
  {/await}
{/if}

{#if ui.duplicating}
  {#await import("../features/dialogs/DuplicateDialog.svelte") then { default: DuplicateDialog }}
    <DuplicateDialog instance={ui.duplicating} />
  {/await}
{/if}

{#if settings.current.setupDone === false}
  {#await import("../features/settings/Setup.svelte") then { default: Setup }}
    <Setup />
  {/await}
{/if}

<style>
  .shell {
    position: relative;
    display: grid;
    grid-template-rows: 56px minmax(0, 1fr);
    height: 100%;
  }

  main {
    position: relative;
    min-height: 0;
    overflow: hidden;
  }

  .view {
    position: absolute;
    inset: 0;
  }

  .view[hidden] {
    display: none;
  }
</style>
