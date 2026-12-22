<script lang="ts" module>
  import type { PackEntry } from "../../ipc/api";

  const MAX_CONTENTS = 30;
  const contents = new Map<string, PackEntry[]>();
</script>

<script lang="ts">
  import { t } from "../../i18n/translate.svelte";
  import { api, type Failure, type LoaderKind, type ProjectDetails, type SearchHit } from "../../ipc/api";
  import { content } from "../../state/content.svelte";
  import { describeFailure, loaderNames } from "../../i18n/describe";
  import { compactNumber } from "../../utils/format";
  import { glass } from "../../render/glass";
  import InstanceIcon from "../instance/InstanceIcon.svelte";
  import PackCover from "./PackCover.svelte";
  import Select from "../../ui/Select.svelte";

  let { hit, onclose }: { hit: SearchHit; onclose: () => void } = $props();

  let details = $state.raw<ProjectDetails | null>(null);
  let failure = $state<string | null>(null);
  let preview = $state<string | null>(null);
  let entries = $state.raw<PackEntry[]>([]);

  const packLoaders = Object.keys(loaderNames);
  const versions = $derived(
    (details?.versions ?? []).filter((version) => version.loaders.some((loader) => packLoaders.includes(loader))),
  );
  const options = $derived(
    versions.map((version) => ({
      value: version.id,
      label: version.versionType === "release" ? version.versionNumber : `${version.versionNumber} (${version.versionType})`,
    })),
  );
  let versionId = $derived((versions.find((version) => version.versionType === "release") ?? versions[0])?.id ?? "");
  const chosen = $derived(versions.find((version) => version.id === versionId));
  const loaders = $derived(
    (chosen?.loaders ?? []).flatMap((loader) => (loader in loaderNames ? [loaderNames[loader as LoaderKind]] : [])).join(", "),
  );
  const gallery = $derived(details?.project.gallery.map((image) => image.url) ?? []);
  const shownImage = $derived(preview ?? hit.featuredGallery ?? hit.gallery[0] ?? gallery[0] ?? null);
  const installing = $derived(content.isInstalling(hit.projectId));

  $effect(() => {
    const id = hit.projectId;
    let live = true;
    api.projectDetails(id).then(
      (loaded) => {
        if (live) details = loaded;
      },
      (error) => {
        if (live) failure = describeFailure(error as Failure);
      },
    );
    return () => {
      live = false;
    };
  });

  $effect(() => {
    const id = versionId;
    entries = contents.get(id) ?? [];
    if (!id || contents.has(id)) return;
    let live = true;
    void api.packContents(id).then(
      (loaded) => {
        contents.set(id, loaded);
        if (contents.size > MAX_CONTENTS) contents.delete(contents.keys().next().value ?? "");
        if (live) entries = loaded;
      },
      () => {},
    );
    return () => {
      live = false;
    };
  });

  async function install() {
    await content.installPack(hit.projectId, versionId);
    onclose();
  }
</script>

<svelte:window onkeydown={(event) => {
  if (event.key !== "Escape" || event.defaultPrevented) return;
  event.preventDefault();
  onclose();
}} />

<div class="backdrop" role="presentation" onclick={(event) => event.target === event.currentTarget && onclose()}>
  <div class="sheet" {@attach glass({ radius: 26, shade: 0.13 })} role="dialog" aria-modal="true" aria-label={hit.title}>
    <div class="scroll">
      <PackCover image={shownImage} icon={hit.iconUrl} color={hit.color} eager />
      {#if gallery.length > 1}
        <div class="thumbs">
          {#each gallery as image (image)}
            <button class:active={image === shownImage} onclick={() => (preview = image)} aria-label={t("sheet.preview")}>
              <img class="framed" src={image} alt="" loading="lazy" decoding="async" />
            </button>
          {/each}
        </div>
      {/if}

      <header>
        <InstanceIcon seed={hit.projectId} url={hit.iconUrl} size={52} />
        <div>
          <h2>{hit.title}</h2>
          <p class="by">{hit.author}<span>{compactNumber(hit.downloads)}</span></p>
        </div>
      </header>

      <p class="description">{hit.description}</p>

      {#if failure}
        <p class="failure">{failure}</p>
      {:else if details && versions.length === 0}
        <p class="failure">{t("sheet.noVersion")}</p>
      {:else if details}
        <div class="choices">
          <div class="row">
            <span>{t("sheet.packVersion")}</span>
            <div class="picker"><Select bind:value={versionId} {options} label={t("sheet.packVersion")} /></div>
          </div>
          <div class="row">
            <span>Minecraft</span>
            <b>{chosen?.gameVersions.join(", ") ?? ""}</b>
          </div>
          {#if loaders}
            <div class="row">
              <span>{t("sheet.loader")}</span>
              <b>{loaders}</b>
            </div>
          {/if}
        </div>
      {/if}

      {#if entries.length > 0}
        <section class="contents">
          <h3 class="eyebrow">{t("sheet.contains", { count: entries.length })}</h3>
          <ul>
            {#each entries as entry (entry.id)}
              <li>
                <InstanceIcon seed={entry.id} url={entry.iconUrl} size={26} />
                <span>{entry.title}</span>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    </div>

    <footer>
      <button class="btn outline" onclick={() => api.openModrinthProject(hit.projectId)}>{t("sheet.redirect")}</button>
      <button class="btn primary" disabled={!versionId || installing} onclick={install}>
        {installing ? t("common.installing") : t("common.install")}
      </button>
    </footer>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    z-index: 25;
    inset: 0;
    display: flex;
    justify-content: flex-end;
    padding: 56px 12px 12px;
  }

  .sheet {
    display: flex;
    flex-direction: column;
    width: min(500px, 100%);
    overflow: hidden;
    border-radius: var(--r-xl);
    animation: fade-in 140ms ease-out;
  }

  .scroll {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    min-height: 0;
    padding: 14px 14px 8px;
    overflow-y: auto;
  }

  .scroll > :global(.cover) {
    flex: none;
    max-height: 36vh;
  }

  .thumbs {
    display: flex;
    flex: none;
    gap: 6px;
    overflow-x: auto;
  }

  .thumbs button {
    flex: none;
    width: 76px;
    height: 44px;
    overflow: hidden;
    border-radius: var(--r-s);
    opacity: 0.55;
    transition: opacity 140ms var(--ease);
  }

  .thumbs button.active,
  .thumbs button:hover {
    opacity: 1;
  }

  .thumbs img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  header {
    display: flex;
    align-items: center;
    gap: 13px;
    padding: 0 6px;
  }

  h2 {
    margin: 0;
    font-size: var(--size-xl);
    font-weight: 600;
  }

  .by {
    display: flex;
    gap: 10px;
    margin: 1px 0 0;
    color: var(--muted);
    font-size: var(--size-md);
  }

  .description {
    margin: 0;
    padding: 0 6px;
    color: var(--soft);
    line-height: 1.45;
    user-select: text;
    -webkit-user-select: text;
  }

  .failure {
    margin: 0;
    padding: 0 6px;
    color: var(--danger);
  }

  .choices {
    display: grid;
    padding: 0 6px;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 40px;
  }

  .row span {
    color: var(--muted);
    font-weight: 500;
  }

  .row b {
    padding-right: 6px;
    font-weight: 500;
  }

  .picker {
    width: 230px;
  }

  .contents {
    display: grid;
    gap: 10px;
    padding: 0 6px;
  }

  h3 {
    margin: 0;
  }

  ul {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 9px 14px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 9px;
    min-height: 26px;
    content-visibility: auto;
    contain-intrinsic-size: auto 26px;
  }

  li span {
    overflow: hidden;
    font-size: var(--size-md);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  footer {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
    padding: 10px 16px 16px;
  }
</style>
