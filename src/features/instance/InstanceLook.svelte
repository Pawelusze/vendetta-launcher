<script lang="ts">
  import type { Instance } from "../../ipc/api";
  import { backgroundFor, backgrounds } from "../../render/art";
  import { automaticBlock, blockCatalog, blockName, type BlockDef } from "../../render/blocks";
  import { t } from "../../i18n/translate.svelte";
  import { instances } from "../../state/instances.svelte";
  import { preloadBlocks } from "../../render/textures";
  import BlockThumb from "../../ui/BlockThumb.svelte";
  import EmptyState from "../../ui/EmptyState.svelte";
  import Segmented from "../../ui/Segmented.svelte";

  let { instance }: { instance: Instance } = $props();

  let view = $state<"art" | "block">("art");
  let query = $state("");

  $effect(() => {
    if (view === "block") preloadBlocks();
  });

  const automatic = $derived(automaticBlock(instance.id, instance.gameVersion));
  const automaticArt = $derived(backgroundFor(instance.gameVersion, null));
  const filter = $derived(query.trim().toLowerCase());
  const shown = $derived(blockCatalog.filter((block) => blockName(block).toLowerCase().includes(filter)));
  const current = $derived(blockCatalog.find((block) => block.id === instance.block) ?? automatic);

  const chooseBlock = (block: string | null) => instances.setLook(instance.id, block, instance.background);
  const chooseBackground = (key: string | null) => instances.setLook(instance.id, instance.block, key);
</script>

{#snippet tick()}
  <span class="tick" aria-hidden="true">
    <svg viewBox="0 0 12 12"><path d="M3 6.2 5.1 8.3 9 4" /></svg>
  </span>
{/snippet}

{#snippet blockTile(block: BlockDef, id: string | null, label: string)}
  {@const active = instance.block === id}
  <button class="block" class:active title={label} aria-pressed={active} onclick={() => chooseBlock(id)}>
    <span class="stand"><BlockThumb {block} size={44} /></span>
    {#if active}{@render tick()}{/if}
  </button>
{/snippet}

<div class="look">
  <Segmented
    bind:value={view}
    label={t("drawer.look")}
    options={[
      { value: "art", label: t("look.background") },
      { value: "block", label: t("look.block") },
    ]}
  />

  {#if view === "art"}
    <div class="arts">
      <button class="art" class:active={!instance.background} aria-pressed={!instance.background} onclick={() => chooseBackground(null)}>
        <img src={automaticArt} alt="" loading="lazy" decoding="async" />
        <span class="label"><b>{t("look.auto")}</b><em>{t("look.autoHint", { version: instance.gameVersion })}</em></span>
        {#if !instance.background}{@render tick()}{/if}
      </button>
      {#each backgrounds as art (art.key)}
        {@const active = instance.background === art.key}
        <button class="art" class:active aria-pressed={active} onclick={() => chooseBackground(art.key)}>
          <img src={art.url} alt="" loading="lazy" decoding="async" />
          <span class="label"><b>{art.label}</b></span>
          {#if active}{@render tick()}{/if}
        </button>
      {/each}
    </div>
  {:else}
    <div class="current">
      <span class="pedestal"><BlockThumb block={current} size={56} /></span>
      <span class="current-text">
        <b>{instance.block ? blockName(current) : t("look.auto")}</b>
        <em>{instance.block ? t("look.chosenHint") : t("look.autoHint", { version: instance.gameVersion })}</em>
      </span>
      {#if instance.block}
        <button class="btn outline small" onclick={() => chooseBlock(null)}>{t("look.useAuto")}</button>
      {/if}
    </div>
    <input class="find" type="search" placeholder={t("look.search")} bind:value={query} />
    {#if shown.length === 0}
      <EmptyState compact scene="question" title={t("look.noBlock")} hint={t("empty.searchHint")} />
    {:else}
      <div class="blocks">
        {#if !filter}{@render blockTile(automatic, null, t("look.auto"))}{/if}
        {#each shown as block (block.id)}
          {@render blockTile(block, block.id, blockName(block))}
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  .look {
    display: grid;
    gap: 12px;
    padding: 4px 0 16px;
  }

  .current {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
    border-radius: var(--r-m);
    background: var(--well);
    box-shadow: var(--rim);
  }

  .pedestal {
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
  }

  .current-text {
    display: grid;
    flex: 1;
    gap: 3px;
    min-width: 0;
  }

  .current-text b {
    font-size: var(--size-lg);
    font-weight: 600;
  }

  .current-text em {
    color: var(--muted);
    font-size: var(--size-sm);
    font-style: normal;
  }

  .find,
  .find:focus {
    height: 36px;
    padding: 0 14px;
    border-radius: var(--r-pill);
    corner-shape: round;
    font-size: var(--size-base);
  }

  .arts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
  }

  .art {
    position: relative;
    display: block;
    aspect-ratio: 16 / 10;
    overflow: hidden;
    border-radius: var(--r-m);
    background: var(--well);
    box-shadow: var(--rim);
    text-align: left;
    transition:
      transform 220ms var(--ease),
      box-shadow 140ms var(--ease);
  }

  .art img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 400ms var(--ease);
  }

  .art::after {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, transparent 45%, rgb(0 0 0 / 70%) 100%);
    content: "";
  }

  .art:hover {
    transform: translateY(-2px);
  }

  .art:hover img {
    transform: scale(1.05);
  }

  .art.active {
    box-shadow: 0 0 0 2px var(--text);
  }

  .label {
    position: absolute;
    z-index: 1;
    right: 10px;
    bottom: 8px;
    left: 10px;
    display: grid;
  }

  .label b,
  .label em {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .label b {
    font-size: var(--size-md);
    font-weight: 500;
  }

  .label em {
    color: var(--soft);
    font-size: var(--size-xs);
    font-style: normal;
  }

  .tick {
    position: absolute;
    z-index: 2;
    top: 8px;
    right: 8px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    corner-shape: round;
    background: var(--text);
    color: #111;
    box-shadow: 0 2px 6px rgb(0 0 0 / 35%);
    animation: pop 260ms cubic-bezier(0.3, 1.6, 0.5, 1);
  }

  .tick svg {
    width: 12px;
    height: 12px;
    fill: none;
    stroke: #111;
    stroke-width: 1.75;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .blocks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(64px, 1fr));
    gap: 8px;
  }

  .block {
    position: relative;
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: 10px 6px;
    border-radius: var(--r-m);
    background: var(--well);
    box-shadow: var(--rim);
    transition: background-color 140ms var(--ease);
  }

  .block:hover {
    background: var(--well-hover);
  }

  .block.active {
    box-shadow:
      var(--rim),
      0 0 0 2px var(--accent);
  }

  .stand {
    transition: transform 260ms cubic-bezier(0.3, 1.5, 0.5, 1);
  }

  .block:hover .stand {
    transform: translateY(-3px) rotate(-3deg);
  }

  .block .tick {
    top: 6px;
    right: 6px;
    width: 16px;
    height: 16px;
  }

  .block .tick svg {
    width: 10px;
    height: 10px;
  }

  @keyframes pop {
    from {
      transform: scale(0.4);
      opacity: 0;
    }
  }
</style>
