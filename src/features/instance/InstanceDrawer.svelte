<script lang="ts">
  import EmptyState from "../../ui/EmptyState.svelte";
  import { tick, untrack } from "svelte";
  import type { ContentKind, Instance, ModSide, SearchSort } from "../../ipc/api";
  import ContentTab from "./ContentTab.svelte";
  import { glass } from "../../render/glass";
  import { t, type MessageKey } from "../../i18n/translate.svelte";
  import { instances } from "../../state/instances.svelte";
  import { ui } from "../../state/ui.svelte";
  import Icon from "../../ui/Icon.svelte";
  import InstanceIcon from "./InstanceIcon.svelte";
  import InstanceLook from "./InstanceLook.svelte";
  import InstanceScreenshots from "./InstanceScreenshots.svelte";
  import InstanceSettings from "./InstanceSettings.svelte";
  import InstanceWorlds from "./InstanceWorlds.svelte";
  import Label from "../../ui/Label.svelte";
  import InstanceMenu from "./InstanceMenu.svelte";
  import Segmented from "../../ui/Segmented.svelte";

  let { instance, width }: { instance: Instance; width: number } = $props();

  type Tab = ContentKind | "worlds" | "screenshots" | "look" | "settings";

  const labels: Record<Tab, MessageKey> = {
    mod: "drawer.mods",
    resourcepack: "drawer.textures",
    shader: "drawer.shaders",
    worlds: "drawer.worlds",
    screenshots: "drawer.screenshots",
    look: "drawer.look",
    settings: "drawer.settings",
  };
  const tabs: Tab[] = ["mod", "resourcepack", "shader", "worlds", "screenshots", "look"];
  const isContent = (value: Tab): value is ContentKind => value === "mod" || value === "resourcepack" || value === "shader";

  let tab = $state<Tab>(untrack(() => (instance.loader !== null ? "mod" : "resourcepack")));
  let sort = $state<SearchSort>("relevance");
  let side = $state<ModSide | "">("");
  let renaming = $state(false);
  let draft = $state("");
  let nameField = $state<HTMLInputElement>();
  let menu = $state<{ x: number; y: number } | null>(null);

  const kind = $derived<ContentKind | null>(isContent(tab) ? tab : null);
  const modless = $derived(kind === "mod" && instance.loader === null);

  async function startRename() {
    draft = instance.name;
    renaming = true;
    await tick();
    nameField?.select();
  }

  function commitRename() {
    renaming = false;
    if (draft.trim() && draft.trim() !== instance.name) void instances.rename(instance.id, draft);
  }

  function onRenameKey(event: KeyboardEvent) {
    if (event.key === "Enter") nameField?.blur();
    if (event.key === "Escape") {
      event.preventDefault();
      draft = instance.name;
      renaming = false;
    }
  }

  function openMenu(event: MouseEvent) {
    event.preventDefault();
    menu = { x: event.clientX, y: event.clientY };
  }
</script>

<aside class="drawer" style:width="{width}px" {@attach glass({ radius: 26, shade: 0.13 })}>
  <header role="group" aria-label={instance.name} oncontextmenu={openMenu}>
    <div class="title">
      <InstanceIcon seed={instance.id} url={instance.icon} size={46} />
      {#if renaming}
        <input
          class="rename"
          type="text"
          maxlength="48"
          aria-label={t("menu.rename")}
          bind:this={nameField}
          bind:value={draft}
          onblur={commitRename}
          onkeydown={onRenameKey}
        />
      {:else}
        <button class="name" title={t("menu.rename")} onclick={startRename}>
          <h2 aria-label={instance.name}><Label text={instance.name} scale={3} fit /></h2>
        </button>
      {/if}
    </div>
    <button class="close circle" aria-label={t("common.close")} onclick={() => (ui.drawer = false)}>
      <Icon name="close" />
    </button>
  </header>

  <div class="tabs">
    <Segmented plain bind:value={tab} label={instance.name} options={tabs.map((item) => ({ value: item, label: t(labels[item]) }))} />
    <button class="gear" class:active={tab === "settings"} aria-label={t("drawer.settings")} title={t("drawer.settings")} aria-pressed={tab === "settings"} onclick={() => (tab = "settings")}>
      <svg viewBox="0 0 20 20" aria-hidden="true">
        <path d="M16.11 8.48 L17.91 8.81 L17.91 11.19 L16.11 11.52 L15.40 13.25 L16.44 14.75 L14.75 16.44 L13.25 15.40 L11.52 16.11 L11.19 17.91 L8.81 17.91 L8.48 16.11 L6.75 15.40 L5.25 16.44 L3.56 14.75 L4.60 13.25 L3.89 11.52 L2.09 11.19 L2.09 8.81 L3.89 8.48 L4.60 6.75 L3.56 5.25 L5.25 3.56 L6.75 4.60 L8.48 3.89 L8.81 2.09 L11.19 2.09 L11.52 3.89 L13.25 4.60 L14.75 3.56 L16.44 5.25 L15.40 6.75Z" />
        <circle cx="10" cy="10" r="2.5" />
      </svg>
    </button>
  </div>

  {#if tab === "settings"}
    <div class="body"><InstanceSettings {instance} /></div>
  {:else if tab === "worlds"}
    <div class="body"><InstanceWorlds {instance} /></div>
  {:else if tab === "screenshots"}
    <div class="body"><InstanceScreenshots {instance} /></div>
  {:else if tab === "look"}
    <div class="body"><InstanceLook {instance} /></div>
  {:else if modless}
    <div class="body">
      <EmptyState scene="box" title={t("content.needsLoader")} hint={t("content.needsLoaderHint")} />
    </div>
  {:else if kind}
    {#key kind}
      <ContentTab {instance} {kind} bind:sort bind:side />
    {/key}
  {/if}
</aside>

{#if menu}
  <InstanceMenu {instance} x={menu.x} y={menu.y} manage={false} onrename={startRename} onclose={() => (menu = null)} />
{/if}

<style>
  .drawer {
    position: absolute;
    z-index: 3;
    top: 4px;
    right: 12px;
    bottom: 12px;
    display: flex;
    flex-direction: column;
    padding: 18px 18px 8px 22px;
    border-radius: var(--r-xl);
    animation: fade-in 200ms ease-out;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
  }

  .title {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }

  .name {
    flex: 1;
    min-width: 0;
    text-align: left;
  }

  .rename,
  .rename:focus {
    flex: 1;
    min-width: 0;
    height: 40px;
    font-size: var(--size-xl);
    font-weight: 600;
  }

  h2 {
    display: flex;
    margin: 0;
    overflow: hidden;
    line-height: 0;
  }

  .close {
    width: 30px;
    height: 30px;
    color: var(--muted);
    transition: color 140ms var(--ease);
  }

  .close:hover {
    color: var(--text);
  }

  .tabs {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-bottom: 8px;
    margin-bottom: 12px;
    border-bottom: 1px solid var(--edge);
  }

  .tabs :global(.segmented.plain) {
    flex: 1;
    justify-content: space-between;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .tabs :global(.segmented.plain::-webkit-scrollbar) {
    display: none;
  }

  .tabs :global(.segmented.plain button) {
    flex: none;
    padding: 0 4px;
    font-size: var(--size-xs);
    letter-spacing: var(--tight);
  }

  .tabs :global(.segmented.plain button:first-of-type) {
    padding-left: 0;
  }

  .gear {
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: 50%;
    corner-shape: round;
    color: var(--muted);
    transition:
      background-color 140ms var(--ease),
      color 140ms var(--ease);
  }

  .gear:hover {
    background: var(--raised);
    color: var(--text);
  }

  .gear.active {
    background: var(--raised);
    box-shadow: var(--rim);
    color: var(--text);
  }

  .gear svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.67;
    stroke-linejoin: round;
  }

  .body {
    flex: 1;
    min-height: 0;
    margin-right: -10px;
    padding-right: 10px;
    overflow-y: auto;
  }
</style>
