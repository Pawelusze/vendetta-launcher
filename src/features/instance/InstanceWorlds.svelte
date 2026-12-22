<script lang="ts">
  import EmptyState from "../../ui/EmptyState.svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { api, type Instance, type World } from "../../ipc/api";
  import { t } from "../../i18n/translate.svelte";
  import Icon from "../../ui/Icon.svelte";

  let { instance }: { instance: Instance } = $props();

  let worlds = $state.raw<World[] | null>(null);
  let armed = $state<string | null>(null);
  let ticket = 0;

  const date = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });

  async function load(id = instance.id) {
    const current = ++ticket;
    const next = await api.instanceWorlds(id).catch(() => []);
    if (current === ticket) worlds = next;
  }

  $effect(() => {
    const id = instance.id;
    worlds = null;
    void load(id);
  });

  async function trash(world: World) {
    if (armed !== world.folder) {
      armed = world.folder;
      return;
    }
    armed = null;
    await api.trashLibraryItem(instance.id, "saves", world.folder).catch(() => {});
    await load();
  }
</script>

{#if worlds && worlds.length === 0}
  <EmptyState compact scene="globe" title={t("worlds.empty")} hint={t("empty.worldsHint")} />
{:else if worlds}
  <ul>
    {#each worlds as world (world.folder)}
      <li>
        {#if world.icon}
          <img class="framed" src={convertFileSrc(world.icon)} alt="" loading="lazy" decoding="async" />
        {:else}
          <span class="placeholder"></span>
        {/if}
        <span class="text">
          <b>{world.folder}</b>
          <em>{date.format(world.modified)}</em>
        </span>
        <button class="circle" aria-label={t("worlds.open")} title={t("worlds.open")} onclick={() => api.openLibraryItem(instance.id, "saves", world.folder)}>
          <Icon name="folder" />
        </button>
        <button class="circle danger" class:armed={armed === world.folder} aria-label={t("worlds.delete")} title={armed === world.folder ? t("common.confirm") : t("worlds.delete")} onclick={() => trash(world)} onblur={() => (armed = null)}>
          <Icon name="close" />
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 58px;
  }

  li + li {
    border-top: 1px solid var(--edge);
  }

  img,
  .placeholder {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: var(--r-s);
    image-rendering: pixelated;
  }

  .placeholder {
    background: var(--well);
    box-shadow: var(--rim);
  }

  .text {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  b {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  em {
    color: var(--muted);
    font-size: var(--size-sm);
    font-style: normal;
  }

  .danger.armed {
    color: var(--danger);
  }
</style>
