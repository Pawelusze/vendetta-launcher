<script lang="ts" module>
  import { api, type CategoryTag, type SearchPage } from "../../ipc/api";

  const searchCache = new Map<string, { page: SearchPage; at: number }>();
  let cachedCategories: Promise<CategoryTag[]> | null = null;

  function loadCategories(): Promise<CategoryTag[]> {
    return (cachedCategories ??= api.contentCategories().catch((error) => {
      cachedCategories = null;
      throw error;
    }));
  }
</script>

<script lang="ts">
  import { open as pickFiles } from "@tauri-apps/plugin-dialog";
  import type { ContentItem, ContentKind, ContentUpdate, Instance, ModSide, SearchHit, SearchSort } from "../../ipc/api";
  import { hasMessage, t, type MessageKey } from "../../i18n/translate.svelte";
  import { content } from "../../state/content.svelte";
  import { instances } from "../../state/instances.svelte";
  import { typeahead } from "../../utils/typeahead";
  import EmptyState from "../../ui/EmptyState.svelte";
  import Label from "../../ui/Label.svelte";
  import Select from "../../ui/Select.svelte";
  import CategoryPicker from "./CategoryPicker.svelte";
  import ContentMenu from "./ContentMenu.svelte";
  import InstallButton from "./InstallButton.svelte";
  import InstanceIcon from "./InstanceIcon.svelte";

  let {
    instance,
    kind,
    sort = $bindable(),
    side = $bindable(),
  }: { instance: Instance; kind: ContentKind; sort: SearchSort; side: ModSide | "" } = $props();

  const SEARCH_DELAY_MS = 200;
  const UPDATE_DELAY_MS = 400;
  const IRIS_PROJECT = "YL57xq9U";
  const IRIS_LOADERS: readonly string[] = ["fabric", "quilt", "neoforge"];
  const COLLAPSED = 6;
  const CACHE_MS = 5 * 60 * 1000;
  const CACHE_LIMIT = 60;
  const SORTS: SearchSort[] = ["relevance", "downloads", "updated", "newest"];

  let text = $state("");
  let found = $state.raw<SearchHit[]>([]);
  let total = $state(0);
  let searching = $state(false);
  let failed = $state(false);
  let category = $state("");
  let expanded = $state(false);
  let tags = $state.raw<CategoryTag[]>([]);
  let settled = $state(false);
  let itemMenu = $state<{ item: ContentItem; x: number; y: number } | null>(null);
  let lastText = "";
  let generation = 0;

  void loadCategories().then(
    (loaded) => (tags = loaded),
    () => {},
  );

  const locked = $derived(instances.isBusy(instance.id));
  const needle = $derived(text.trim().toLowerCase());
  const owned = $derived(new Set(content.items.flatMap((item) => (item.projectId ? [item.projectId] : []))));
  const installed = $derived(
    content.items.filter((item) => item.kind === kind && item.title.toLowerCase().includes(needle)),
  );
  const available = $derived(found.filter((hit) => !owned.has(hit.projectId)));
  const needsIris = $derived(
    kind === "shader" && IRIS_LOADERS.includes(instance.loader?.kind ?? "") && !owned.has(IRIS_PROJECT),
  );
  const kindInstalled = $derived(content.items.filter((item) => item.kind === kind));
  const visibleInstalled = $derived(needle || expanded ? installed : installed.slice(0, COLLAPSED));
  const hiddenCount = $derived(installed.length - visibleInstalled.length);
  const categoryChips = $derived(
    tags
      .filter((tag) => tag.projectType === kind && (tag.header === "categories" || (kind !== "mod" && tag.header === "features")))
      .map((tag) => ({ value: tag.name, label: categoryLabel(tag.name) }))
      .sort((a, b) => a.label.localeCompare(b.label)),
  );

  function categoryLabel(name: string): string {
    const key = `category.${name}`;
    if (hasMessage(key)) return t(key);
    const words = name.replace(/-/g, " ");
    return words.charAt(0).toUpperCase() + words.slice(1);
  }

  async function importFiles() {
    const chosen = await pickFiles({
      multiple: true,
      directory: false,
      filters: [{ name: t("content.importFilter"), extensions: ["jar", "zip"] }],
    }).catch(() => null);
    const paths = Array.isArray(chosen) ? chosen : chosen ? [chosen] : [];
    await content.importFiles(instance, paths);
  }

  const sideOptions: { value: ModSide | ""; label: string }[] = $derived([
    { value: "", label: t("side.any") },
    { value: "client", label: t("side.client") },
    { value: "server", label: t("side.server") },
    { value: "both", label: t("side.both") },
  ]);
  const sortOptions = $derived(SORTS.map((value) => ({ value, label: t(`sort.${value}` as MessageKey) })));

  function show(page: SearchPage, offset: number) {
    found = offset === 0 ? page.hits : [...found, ...page.hits];
    total = page.totalHits;
    failed = false;
  }

  async function search(offset: number) {
    const ticket = ++generation;
    const query = {
      text: text.trim(),
      kind,
      gameVersion: instance.gameVersion,
      loader: instance.loader?.kind ?? null,
      sort,
      offset,
      category: category || null,
      side: side || null,
    };
    const key = JSON.stringify(query);
    const cached = searchCache.get(key);
    if (cached && performance.now() - cached.at < CACHE_MS) {
      show(cached.page, offset);
      settled = true;
      searching = false;
      return;
    }
    searching = true;
    try {
      const page = await api.searchProjects(query);
      searchCache.set(key, { page, at: performance.now() });
      if (searchCache.size > CACHE_LIMIT) searchCache.delete(searchCache.keys().next().value ?? "");
      if (ticket === generation) show(page, offset);
    } catch {
      if (ticket === generation) {
        found = [];
        failed = true;
      }
    } finally {
      if (ticket === generation) {
        searching = false;
        settled = true;
      }
    }
  }

  $effect(() => {
    void kind;
    void text;
    void category;
    void sort;
    void side;
    const typed = text !== lastText;
    lastText = text;
    settled = false;
    const timer = setTimeout(() => void search(0), typed ? SEARCH_DELAY_MS : 0);
    return () => clearTimeout(timer);
  });

  function sideTag(hit: SearchHit): MessageKey | null {
    if (hit.serverSide === "unsupported") return "side.tagClient";
    if (hit.clientSide === "unsupported") return "side.tagServer";
    if (hit.clientSide === "required" && hit.serverSide === "required") return "side.tagBoth";
    return null;
  }

  const notFound = $derived<MessageKey>(kind === "mod" ? "empty.mods" : kind === "shader" ? "empty.shaders" : "empty.resourcepacks");

  let updates = $state.raw<ContentUpdate[]>([]);
  let pending = $state<{ file: string; names: string[]; action: "toggle" | "remove" } | null>(null);
  let updating = $state<string[]>([]);
  let requirements = $state.raw<Record<string, string[]>>({});

  const projectKey = $derived(
    content.items
      .flatMap((item) => (item.kind === "mod" && item.projectId ? [item.projectId] : []))
      .sort()
      .join(","),
  );

  $effect(() => {
    if (!projectKey) return;
    const id = instance.id;
    let live = true;
    void api.contentRequirements(id).then(
      (found) => live && (requirements = found),
      () => {},
    );
    return () => {
      live = false;
    };
  });

  const updateFor = $derived(new Map(updates.map((update) => [update.file, update])));
  const kindUpdates = $derived(installed.filter((item) => updateFor.has(item.file)));

  $effect(() => {
    const id = instance.id;
    void content.items.length;
    let live = true;
    const timer = setTimeout(() => {
      void api.contentUpdates(id).then(
        (found) => live && (updates = found),
        () => {},
      );
    }, UPDATE_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  });

  function dependentsOf(item: ContentItem): string[] {
    const target = item.projectId;
    if (item.kind !== "mod" || !target) return [];
    return content.items
      .filter((other) => other.enabled && other.projectId && requirements[other.projectId]?.includes(target))
      .map((other) => other.title);
  }

  function guarded(item: ContentItem, action: "toggle" | "remove") {
    pending = null;
    const leaving = action === "remove" || item.enabled;
    const names = leaving ? dependentsOf(item) : [];
    if (names.length > 0) pending = { file: item.file, names, action };
    else run(item, action);
  }

  function run(item: ContentItem, action: "toggle" | "remove") {
    pending = null;
    if (action === "toggle") content.toggle(item);
    else void content.remove(item);
  }

  async function update(items: ContentItem[]) {
    for (const item of items) {
      const target = updateFor.get(item.file);
      if (!target) continue;
      updating = [...updating, item.file];
      const done = await content.update(instance.id, item.file, target.versionId);
      updating = updating.filter((file) => file !== item.file);
      if (done) updates = updates.filter((entry) => entry.file !== item.file);
    }
  }
</script>

<div class="command-bar">
  <svg class="search-icon" viewBox="0 0 18 18" aria-hidden="true">
    <circle cx="8" cy="8" r="5.2" />
    <path d="m12 12 3.6 3.6" />
  </svg>
  <input class="search" type="search" placeholder={t(kind === "mod" ? "content.searchMods" : kind === "shader" ? "content.searchShaders" : "content.searchPacks")} {@attach typeahead} bind:value={text} />
  <div class="bar-controls">
    <Select quiet bind:value={sort} options={sortOptions} label={t("drawer.sort")} />
    {#if kind === "mod"}
      <span class="bar-sep" aria-hidden="true"></span>
      <Select quiet bind:value={side} options={sideOptions} label={t("drawer.side")} />
    {/if}
  </div>
</div>
<div class="body">
  {#if locked}
    <p class="locked">{t("drawer.locked")}</p>
  {/if}
  {#if needsIris}
    <div class="row notice">
      <span class="text"><b>{t("drawer.needIris")}</b></span>
      <button class="btn primary" disabled={locked || content.isInstalling(IRIS_PROJECT)} onclick={() => content.install(instance, IRIS_PROJECT)}>
        {content.isInstalling(IRIS_PROJECT) ? t("common.installing") : t("common.install")}
      </button>
    </div>
  {/if}

  {#if kindInstalled.length > 0}
    <section class="group-section">
      <div class="section-head">
        <h4><Label text={t("content.installed")} /></h4>
        {#if kindUpdates.length > 0}
          <button class="btn primary small" disabled={locked || updating.length > 0} onclick={() => update(kindUpdates)}>{t("updates.all")} ({kindUpdates.length})</button>
        {/if}
      </div>
      {#each visibleInstalled as item (item.file)}
        <div class="row" class:off={!item.enabled} role="listitem" oncontextmenu={(event) => { event.preventDefault(); itemMenu = { item, x: event.clientX, y: event.clientY }; }}>
          <InstanceIcon seed={item.file} url={item.icon} size={34} />
          <span class="text">
            <b>{item.title}</b>
            {#if updateFor.has(item.file)}<em class="fresh">{t("updates.to", { version: updateFor.get(item.file)?.versionName ?? "" })}</em>{/if}
          </span>
          {#if updateFor.has(item.file)}
            <button class="btn outline small" disabled={locked || updating.includes(item.file)} onclick={() => update([item])}>{t("updates.one")}</button>
          {/if}
          <button class="switch" role="switch" aria-checked={item.enabled} aria-label={item.title} disabled={locked} onclick={() => guarded(item, "toggle")}><i></i></button>
          <button class="remove" aria-label={t("drawer.remove")} title={t("drawer.remove")} disabled={locked} onclick={() => guarded(item, "remove")}>
            <svg viewBox="0 0 20 20" aria-hidden="true">
              <path class="lid" d="M4.5 6h11M8 6V4.8c0-.6.5-1 1-1h2c.6 0 1 .4 1 1V6" />
              <path class="can" d="M5.8 6.6h8.4l-.6 8.3c-.1.8-.7 1.3-1.5 1.3H7.9c-.8 0-1.4-.5-1.5-1.3z" />
              <path d="M8.6 9.2v4.2M11.4 9.2v4.2" />
            </svg>
          </button>
        </div>
        {#if pending?.file === item.file}
          <div class="dependents">
            <span>{t("dependents.notice", { names: pending.names.join(", ") })}</span>
            <button class="btn outline small" onclick={() => (pending = null)}>{t("common.cancel")}</button>
            <button class="btn outline small danger" onclick={() => run(item, pending?.action ?? "remove")}>{t("dependents.confirm")}</button>
          </div>
        {/if}
      {:else}
        <p class="quiet">{t("empty.installedSearchHint")}</p>
      {/each}
      {#if hiddenCount > 0}
        <button class="more" onclick={() => (expanded = true)}>{t("content.showAll", { count: installed.length })}</button>
      {/if}
    </section>
  {/if}

  <section class="group-section">
    <div class="section-head">
      <h4><Label text={t("content.discover")} /></h4>
      {#if categoryChips.length > 0}
        <CategoryPicker bind:value={category} options={categoryChips} />
      {/if}
    </div>

    {#each available as hit (hit.projectId)}
      {@const tag = kind === "mod" ? sideTag(hit) : null}
      <div class="row">
        <InstanceIcon seed={hit.projectId} url={hit.iconUrl} size={34} />
        <span class="text">
          <span class="headline"><b>{hit.title}</b>{#if tag}<small>{t(tag)}</small>{/if}</span>
          <em>{hit.description}</em>
        </span>
        <InstallButton
          label={t("drawer.addItem", { name: hit.title })}
          busy={content.isInstalling(hit.projectId)}
          progress={content.progressOf(hit.projectId)}
          disabled={locked}
          onclick={() => content.install(instance, hit.projectId)}
        />
      </div>
    {/each}
    {#if found.length < total && found.length > 0}
      <button class="more" disabled={searching} onclick={() => search(found.length)}>{t("drawer.more")}</button>
    {/if}
    {#if !settled && available.length === 0}
      {#each [0, 1, 2, 3] as index (index)}
        <div class="row skeleton" style:--delay="{index * 90}ms" aria-hidden="true">
          <span class="ghost-icon"></span>
          <span class="text"><span class="bar"></span><span class="bar short"></span></span>
        </div>
      {/each}
    {/if}
    {#if settled && !searching && available.length === 0}
      {#if failed}
        <EmptyState compact scene="signal" title={t("empty.offline")} hint={t("empty.offlineHint")}>
          <button class="btn outline small" onclick={() => search(0)}>{t("common.retry")}</button>
        </EmptyState>
      {:else}
        <EmptyState compact scene="question" title={t(notFound)} hint={t("empty.searchHint")} />
      {/if}
    {/if}
  </section>

  <p class="source">
    {t("content.sourceLead")}<button class="link" onclick={() => api.openCurseforge(kind)}>CurseForge</button>{t("content.sourceMiddle")}<button class="link" disabled={locked} onclick={importFiles}>{t("content.sourceImport")}</button>{t("content.sourceTail")}
  </p>
</div>
{#if itemMenu}
  {@const target = itemMenu.item}
  <ContentMenu
    item={target}
    instance={instance.id}
    {locked}
    x={itemMenu.x}
    y={itemMenu.y}
    ontoggle={() => guarded(target, "toggle")}
    onremove={() => guarded(target, "remove")}
    onclose={() => (itemMenu = null)}
  />
{/if}

<style>
  .remove {
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--r-s);
    color: var(--faint);
    transition:
      color 140ms var(--ease),
      background-color 140ms var(--ease);
  }

  .remove:focus-visible {
    color: var(--danger);
  }

  .remove:hover:enabled {
    background: color-mix(in srgb, var(--danger) 14%, transparent);
    color: var(--danger);
  }

  .remove svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.67;
    stroke-linecap: round;
    stroke-linejoin: round;
    overflow: visible;
  }

  .remove .can {
    fill: currentColor;
    fill-opacity: 0.12;
  }

  .remove .lid {
    transform-origin: 15.5px 6px;
    transition: transform 200ms cubic-bezier(0.3, 1.6, 0.5, 1);
  }

  .remove:hover:enabled .lid {
    transform: rotate(14deg) translateY(-1px);
  }

  .command-bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    height: 40px;
    margin: 0 0 10px;
    padding: 0 6px 0 13px;
    border-radius: var(--r-m);
    background: rgb(255 255 255 / 3.5%);
    box-shadow: var(--rim);
    transition:
      background-color 140ms var(--ease),
      box-shadow 140ms var(--ease);
  }

  .command-bar:focus-within {
    background: rgb(255 255 255 / 5.5%);
    box-shadow: inset 0 0 0 1px var(--edge-focus);
  }

  .search-icon {
    flex: none;
    width: 15px;
    height: 15px;
    fill: none;
    stroke: var(--faint);
    stroke-width: 1.8;
    stroke-linecap: round;
    transition: stroke 140ms var(--ease);
  }

  .command-bar:focus-within .search-icon {
    stroke: var(--soft);
  }

  .search,
  .search:focus {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border-radius: 0;
    background: none;
    box-shadow: none;
    font-size: var(--size-md);
  }

  .bar-controls {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    padding-left: 8px;
    border-left: 1px solid var(--edge);
  }

  .bar-sep {
    width: 1px;
    height: 12px;
    margin: 0 2px;
    background: var(--edge);
  }

  .bar-controls :global(.trigger) {
    height: 26px;
    padding: 0 6px 0 8px;
    border-radius: var(--r-s);
    background: none;
    box-shadow: none;
    color: var(--muted);
    font-size: var(--size-xs);
    font-weight: 500;
    gap: 4px;
  }

  .bar-controls :global(.trigger:hover),
  .bar-controls :global(.trigger[aria-expanded="true"]) {
    background: var(--raised-hover);
    color: var(--text);
  }

  .headline {
    display: flex;
    align-items: baseline;
    gap: 7px;
    min-width: 0;
  }

  small {
    flex: none;
    padding: 1px 7px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--raised);
    box-shadow: var(--rim);
    color: var(--muted);
    font-size: var(--size-xs);
    font-weight: 500;
  }

  .group-section {
    display: grid;
    gap: 2px;
    margin-bottom: 14px;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 28px;
    margin-bottom: 6px;
  }

  h4 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
  }

  .skeleton {
    pointer-events: none;
  }

  .ghost-icon,
  .bar {
    display: block;
    border-radius: var(--r-s);
    background: var(--raised-hover);
    animation: shimmer 1.2s ease-in-out infinite;
    animation-delay: var(--delay);
  }

  .ghost-icon {
    flex: none;
    width: 34px;
    height: 34px;
  }

  .bar {
    width: 62%;
    height: 10px;
    margin: 3px 0;
  }

  .bar.short {
    width: 88%;
    height: 8px;
    background: var(--raised);
  }

  @keyframes shimmer {
    0%,
    100% {
      opacity: 0.45;
    }
    50% {
      opacity: 1;
    }
  }

  .source {
    margin: 4px 2px 6px;
    color: var(--muted);
    font-size: var(--size-sm);
    line-height: 1.5;
  }

  .source .link {
    font-weight: 600;
  }

  .quiet {
    margin: 4px 0 8px;
    color: var(--muted);
    font-size: var(--size-md);
  }

  .fresh {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }

  .fresh::before {
    width: 6px;
    height: 6px;
    flex: none;
    border-radius: 50%;
    corner-shape: round;
    background: var(--accent);
    content: "";
  }

  .locked {
    margin: 4px 0 8px;
    color: var(--warning);
    font-size: var(--size-sm);
  }

  .body {
    flex: 1;
    min-height: 0;
    margin-right: -10px;
    padding-right: 10px;
    overflow-y: auto;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 11px;
    min-height: 46px;
    padding: 5px 0;
    content-visibility: auto;
    contain-intrinsic-size: auto 56px;
  }

  .row.off :global(img),
  .row.off .text {
    opacity: 0.42;
  }

  .text {
    display: grid;
    flex: 1;
    min-width: 0;
  }

  b,
  em {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  b {
    font-weight: 500;
  }

  em {
    color: var(--muted);
    font-size: var(--size-sm);
    font-style: normal;
  }

  .notice .btn {
    flex: none;
  }

  .switch {
    position: relative;
    flex: none;
    width: 34px;
    height: 20px;
    border-radius: 6px;
    background: rgb(255 255 255 / 16%);
    transition: background-color 140ms var(--ease);
  }

  .switch[aria-checked="true"] {
    background: var(--accent);
  }

  .switch i {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 4px;
    background: var(--text);
    transition: transform 140ms var(--ease);
  }

  .switch[aria-checked="true"] i {
    background: var(--on-accent);
    transform: translateX(14px);
  }

  .more {
    display: block;
    margin: 14px auto 6px;
    color: var(--text);
    font-weight: 500;
  }

  .more:hover:enabled {
    text-decoration: underline;
  }

  .dependents {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 6px 0;
    padding: 10px 12px 10px 14px;
    border-radius: var(--r-m);
    background: var(--well);
    box-shadow: var(--rim);
    font-size: var(--size-md);
  }

  .dependents span {
    flex: 1;
    min-width: 0;
    color: var(--warning);
  }
</style>
