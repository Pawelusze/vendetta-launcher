<script lang="ts">
  import EmptyState from "../../ui/EmptyState.svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { api, type Instance, type Screenshot } from "../../ipc/api";
  import { t } from "../../i18n/translate.svelte";
  import Icon from "../../ui/Icon.svelte";

  let { instance }: { instance: Instance } = $props();

  let shots = $state.raw<Screenshot[] | null>(null);
  let armed = $state<string | null>(null);
  let ticket = 0;

  async function load(id = instance.id) {
    const current = ++ticket;
    const next = await api.instanceScreenshots(id).catch(() => []);
    if (current === ticket) shots = next;
  }

  $effect(() => {
    const id = instance.id;
    shots = null;
    void load(id);
  });

  async function trash(shot: Screenshot) {
    if (armed !== shot.name) {
      armed = shot.name;
      return;
    }
    armed = null;
    await api.trashLibraryItem(instance.id, "screenshots", shot.name).catch(() => {});
    await load();
  }
</script>

{#if shots && shots.length === 0}
  <EmptyState compact scene="camera" title={t("screenshots.empty")} hint={t("empty.screenshotsHint")} />
{:else if shots}
  <div class="grid">
    {#each shots as shot (shot.name)}
      <figure>
        <button class="image" aria-label={shot.name} onclick={() => api.openLibraryItem(instance.id, "screenshots", shot.name)}>
          <img class="framed" src={convertFileSrc(shot.path)} alt="" loading="lazy" decoding="async" />
        </button>
        <button class="circle remove" class:armed={armed === shot.name} aria-label={t("screenshots.delete")} title={armed === shot.name ? t("common.confirm") : t("screenshots.delete")} onclick={() => trash(shot)} onblur={() => (armed = null)}>
          <Icon name="close" />
        </button>
      </figure>
    {/each}
  </div>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
  }

  figure {
    position: relative;
    margin: 0;
    content-visibility: auto;
    contain-intrinsic-size: auto 100px;
  }

  .image {
    display: block;
    width: 100%;
    overflow: hidden;
    border-radius: var(--r-m);
    aspect-ratio: 16 / 9;
    background: var(--well);
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: transform 140ms var(--ease);
  }

  .image:hover img {
    transform: scale(1.04);
  }

  .remove {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 28px;
    height: 28px;
    background: rgb(0 0 0 / 60%);
  }

  .remove.armed {
    color: var(--danger);
  }
</style>
