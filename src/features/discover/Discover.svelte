<script lang="ts">
  import EmptyState from "../../ui/EmptyState.svelte";
  import Icon from "../../ui/Icon.svelte";
  import { t, type MessageKey } from "../../i18n/translate.svelte";
  import { api, type Failure, type SearchHit, type SearchSort } from "../../ipc/api";
  import { compactNumber } from "../../utils/format";
  import { instances } from "../../state/instances.svelte";
  import { ui } from "../../state/ui.svelte";
  import { describeFailure } from "../../i18n/describe";
  import { typeahead } from "../../utils/typeahead";
  import InstanceIcon from "../instance/InstanceIcon.svelte";
  import PackCover from "./PackCover.svelte";
  import ProjectSheet from "./ProjectSheet.svelte";
  import Segmented from "../../ui/Segmented.svelte";
  import Select from "../../ui/Select.svelte";

  const ALL_VERSIONS = "*";
  const SEARCH_DELAY_MS = 220;
  const ALL_CATEGORIES = "";
  const SORTS: SearchSort[] = ["relevance", "downloads", "updated", "newest"];
  const CATEGORY_TAGS = ["adventure", "kitchen-sink", "lightweight", "optimization", "technology", "magic", "quests", "multiplayer", "challenging", "combat"];

  let text = $state("");
  let field = $state<HTMLInputElement>();
  let sort = $state<SearchSort>("relevance");
  let version = $state(ALL_VERSIONS);
  let category = $state(ALL_CATEGORIES);
  let hits = $state.raw<SearchHit[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let failure = $state<string | null>(null);
  let sheet = $state<SearchHit | null>(null);
  let root = $state<HTMLElement>();
  let activated = $state(false);
  let generation = 0;

  $effect(() => {
    if (ui.view === "discover") {
      activated = true;
      instances.ensureCatalog();
    }
  });

  $effect(() => {
    if (ui.view !== "discover" || !field || sheet) return;
    const target = field;
    const frame = requestAnimationFrame(() => target.focus({ preventScroll: true }));
    return () => cancelAnimationFrame(frame);
  });

  const cover = $derived(sheet ? 512 : ui.settingsOpen ? 452 : 0);

  const sortOptions = $derived(SORTS.map((value) => ({ value, label: t(`sort.${value}` as MessageKey) })));
  const categoryOptions = $derived([
    { value: ALL_CATEGORIES, label: t("category.all") },
    ...CATEGORY_TAGS.map((tag) => ({ value: tag, label: t(`category.${tag}` as MessageKey) })),
  ]);

  const versionOptions = $derived([
    { value: ALL_VERSIONS, label: t("discover.anyVersion") },
    ...(instances.catalog?.versions ?? [])
      .filter((entry) => entry.kind === "release")
      .map((entry) => ({ value: entry.id, label: entry.id })),
  ]);

  const query = (offset: number) => ({
    text: text.trim(),
    kind: "modpack" as const,
    gameVersion: version === ALL_VERSIONS ? null : version,
    loader: null,
    sort,
    offset,
    category: category || null,
  });

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented || sheet || ui.view !== "discover") return;
    if (ui.settingsOpen || ui.profilesOpen) return;
    event.preventDefault();
    if (text) text = "";
    else ui.view = "home";
  }

  async function run(offset: number) {
    const ticket = ++generation;
    loading = true;
    try {
      const page = await api.searchProjects(query(offset));
      if (ticket !== generation) return;
      hits = offset === 0 ? page.hits : [...hits, ...page.hits];
      total = page.totalHits;
      failure = null;
    } catch (error) {
      if (ticket === generation) failure = describeFailure(error as Failure);
    } finally {
      if (ticket === generation) loading = false;
    }
  }

  $effect(() => {
    if (!activated) return;
    query(0);
    const timer = setTimeout(() => {
      root?.scrollTo({ top: 0 });
      void run(0);
    }, SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
  });

  function loadMore(sentinel: HTMLElement) {
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry?.isIntersecting && !loading && hits.length < total) void run(hits.length);
      },
      { root, rootMargin: "400px" },
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="discover" class:covered={cover > 0} style:--cover="{cover}px">
  <header>
    <input class="query" type="search" placeholder={t("discover.search")} {@attach typeahead} bind:this={field} bind:value={text} />
    <div class="filters">
      <Segmented bind:value={sort} options={sortOptions} label={t("discover.sort")} />
      <div class="selects">
        <Select bind:value={category} options={categoryOptions} label={t("drawer.category")} />
        <Select bind:value={version} options={versionOptions} label={t("discover.gameVersion")} />
      </div>
    </div>
  </header>

  <div class="results" bind:this={root}>
    {#if failure}
      <EmptyState scene="signal" title={t("empty.offline")} hint={t("empty.offlineHint")}>
        <button class="btn outline" onclick={() => run(0)}>{t("common.retry")}</button>
      </EmptyState>
    {:else}
      {#if !loading && hits.length === 0}
        <EmptyState scene="question" title={t("empty.packs")} hint={t("empty.searchHint")} />
      {/if}
      <ul class="list">
        {#each hits as hit (hit.projectId)}
          <li>
            <button class="row" onclick={() => (sheet = hit)}>
              <span class="thumb"><PackCover image={hit.featuredGallery ?? hit.gallery[0] ?? null} icon={hit.iconUrl} color={hit.color} /></span>
              <span class="text">
                <span class="title">
                  <InstanceIcon seed={hit.projectId} url={hit.iconUrl} size={22} />
                  <b>{hit.title}</b>
                  <em>{hit.author}</em>
                </span>
                <span class="description">{hit.description}</span>
                <span class="meta"><Icon name="download" scale={1.2} />{t("discover.downloads", { count: compactNumber(hit.downloads) })}</span>
              </span>
            </button>
            <button class="install" onclick={() => (sheet = hit)} aria-label={t("common.install")} title={t("common.install")}>
              <span class="label"><span class="arrow"><Icon name="download" scale={2.2} /></span></span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="sentinel" {@attach loadMore}></div>
  </div>
</div>

{#if sheet}
  <ProjectSheet hit={sheet} onclose={() => (sheet = null)} />
{/if}

<style>
  .discover {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    height: 100%;
  }

  .covered {
      -webkit-mask-image: linear-gradient(to left, transparent var(--cover), black calc(var(--cover) + 48px));
      mask-image: linear-gradient(to left, transparent var(--cover), black calc(var(--cover) + 48px));
  }

  header,
  .list {
    width: min(100%, 1120px);
    margin-inline: auto;
  }

  header {
    display: grid;
    gap: 12px;
    padding: 6px 28px 16px;
  }

  .query,
  .query:focus {
    height: 54px;
    padding: 0 24px;
    border-radius: var(--r-pill);
    corner-shape: round;
    color: var(--text);
    font-size: var(--size-xl);
    font-weight: 500;
  }

  .query::placeholder {
    color: var(--soft);
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .selects {
    display: grid;
    grid-template-columns: 170px 150px;
    gap: 8px;
  }

  .results {
    padding: 0 28px 28px;
    overflow-y: auto;
  }

  .list {
    display: grid;
    gap: 8px;
    margin-block: 0;
    padding: 0;
    list-style: none;
  }

  li {
    position: relative;
    display: flex;
    align-items: stretch;
    height: 104px;
    overflow: hidden;
    border-radius: var(--r-m);
    background: var(--raised);
    box-shadow: var(--rim);
    content-visibility: auto;
    contain-intrinsic-size: auto 104px;
    transition: box-shadow 160ms var(--ease);
  }

  li:hover {
    background: var(--raised-hover);
    box-shadow: inset 0 0 0 1px var(--edge-strong);
  }

  .row {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 0;
    text-align: left;
  }

  .thumb {
    position: relative;
    flex: none;
    align-self: stretch;
    width: 232px;
      -webkit-mask-image: linear-gradient(105deg, black 48%, transparent 86%);
      mask-image: linear-gradient(105deg, black 48%, transparent 86%);
  }

  .thumb :global(.cover) {
    width: 100%;
    height: 100%;
    aspect-ratio: auto;
    border-radius: 0;
  }

  .thumb::after {
    position: absolute;
    inset: 0;
    background: black;
    content: "";
    opacity: 0.16;
    transition: opacity 180ms var(--ease);
  }

  li:hover .thumb::after {
    opacity: 0;
  }

  .text {
    display: grid;
    flex: 1;
    gap: 4px;
    min-width: 0;
    padding-block: 12px;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .title b {
    overflow: hidden;
    font-size: var(--size-lg);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title em {
    flex: none;
    color: var(--muted);
    font-size: var(--size-md);
    font-style: normal;
  }

  .description {
    display: -webkit-box;
    overflow: hidden;
    color: var(--soft);
    font-size: var(--size-md);
    line-height: 1.4;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--muted);
    font-size: var(--size-sm);
    font-variant-numeric: tabular-nums;
  }

  .install {
    --skew: -14deg;
    position: relative;
    flex: none;
    width: 112px;
    margin-left: 16px;
    margin-right: -26px;
    overflow: hidden;
    background: rgb(255 255 255 / 5%);
    color: var(--text);
    transform: skewX(var(--skew));
    transform-origin: bottom left;
  }

  .install::before {
    position: absolute;
    inset: 0;
    background: var(--primary);
    content: "";
    transform: scaleX(0);
    transform-origin: right;
    transition: transform 260ms var(--ease);
  }

  .label {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    padding-right: 20px;
    color: var(--muted);
    transform: skewX(calc(var(--skew) * -1));
    transition: color 200ms var(--ease);
  }

  .arrow {
    display: block;
    transition: transform 260ms var(--ease);
  }

  li:hover .arrow {
    transform: translateY(2px);
  }

  .install:hover .arrow {
    animation: drop 900ms var(--ease) infinite;
  }

  @keyframes drop {
    0%,
    100% {
      transform: translateY(2px);
    }
    50% {
      transform: translateY(-2px);
    }
  }

  li:hover .install::before {
    transform: scaleX(1);
  }

  li:hover .label {
    color: var(--on-primary);
  }

  .install:hover::before {
    background: var(--primary-hover);
  }

  .install:active {
    filter: brightness(0.9);
  }

  .sentinel {
    height: 1px;
  }
</style>
