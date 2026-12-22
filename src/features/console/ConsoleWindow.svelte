<script lang="ts">
  import "../../styles/mono.css";
  import EmptyState from "../../ui/EmptyState.svelte";
  import { onMount, tick } from "svelte";
  import { api, type ConsoleLine, type Instance, type TaskState } from "../../ipc/api";
  import { backgroundFor, defaultBackground } from "../../render/art";
  import { clockTime } from "../../utils/format";
  import { colorize, type Segment } from "./logcolor";
  import { setLocale, t } from "../../i18n/translate.svelte";
  import { typeahead } from "../../utils/typeahead";
  import Profiler from "./Profiler.svelte";
  import Segmented from "../../ui/Segmented.svelte";
  import GlassBackdrop from "../shell/GlassBackdrop.svelte";
  import Select from "../../ui/Select.svelte";

  type Filter = "all" | "warn" | "error";
  type View = "console" | "profiler";
  type PreparedLine = ConsoleLine & {
    formattedTime: string;
    parts: Segment[] | null;
    haystack: string;
  };

  const CAPACITY = 6000;
  const VISIBLE = 1800;
  const STICK_DISTANCE = 48;
  const ROW_ESTIMATE = 22;
  const OVERSCAN = 18;

  let instances = $state.raw<Instance[]>([]);
  let tasks = $state<Record<string, TaskState>>({});
  let target = $state("");
  let lines = $state.raw<PreparedLine[]>([]);
  let errorCount = $state(0);
  let warnCount = $state(0);
  let view = $state<View>("console");
  let filter = $state<Filter>("all");
  let search = $state("");
  let following = $state(true);
  let copied = $state(false);
  let list = $state<HTMLElement>();
  let scrollTop = $state(0);
  let viewportHeight = $state(0);
  let copiedTimer = 0;

  const prepare = (line: ConsoleLine): PreparedLine => ({
    ...line,
    formattedTime: line.timestamp ? clockTime(line.timestamp) : (line.time ?? ""),
    parts: colorize(line.message),
    haystack: `${line.source} ${line.message}`.toLowerCase(),
  });

  const isLive = (id: string) => {
    const phase = tasks[id]?.phase;
    return phase !== undefined && phase !== "idle" && phase !== "failed";
  };
  const live = $derived(instances.filter((instance) => isLive(instance.id)));
  const options = $derived(
    instances
      .filter((instance) => isLive(instance.id) || instance.id === target)
      .map((instance) => ({ value: instance.id, label: instance.name })),
  );
  const current = $derived(instances.find((instance) => instance.id === target));
  const title = $derived(current?.name ?? "");
  const art = $derived(current ? backgroundFor(current.gameVersion, current.background) : defaultBackground);
  const shown = $derived.by(() => {
    const needle = search.trim().toLowerCase();
    if (filter === "all" && !needle) return lines.slice(-VISIBLE);
    return lines
      .filter((line) => {
        if (filter !== "all" && line.level !== filter) return false;
        return !needle || line.haystack.includes(needle);
      })
      .slice(-VISIBLE);
  });
  const startIndex = $derived(Math.max(0, Math.floor(scrollTop / ROW_ESTIMATE) - OVERSCAN));
  const endIndex = $derived(Math.min(shown.length, Math.ceil((scrollTop + (viewportHeight || 600)) / ROW_ESTIMATE) + OVERSCAN));
  const visibleSlice = $derived(shown.slice(startIndex, endIndex));
  const topPad = $derived(startIndex * ROW_ESTIMATE);
  const bottomPad = $derived(Math.max(0, (shown.length - endIndex) * ROW_ESTIMATE));
  const views = $derived<{ value: View; label: string }[]>([
    { value: "console", label: t("console.log") },
    { value: "profiler", label: t("console.profiler") },
  ]);
  const withCount = (label: string, count: number) => (count ? `${label} ${count}` : label);
  const filters = $derived<{ value: Filter; label: string }[]>([
    { value: "all", label: t("console.all") },
    { value: "error", label: withCount(t("console.errors"), errorCount) },
    { value: "warn", label: withCount(t("console.warnings"), warnCount) },
  ]);

  function resetCounts(list: PreparedLine[]) {
    let errors = 0;
    let warns = 0;
    for (const line of list) {
      if (line.level === "error") errors += 1;
      else if (line.level === "warn") warns += 1;
    }
    errorCount = errors;
    warnCount = warns;
  }

  function appendLines(incoming: ConsoleLine[]) {
    const added = incoming.map(prepare);
    let errors = errorCount;
    let warns = warnCount;
    for (const line of added) {
      if (line.level === "error") errors += 1;
      else if (line.level === "warn") warns += 1;
    }
    const total = lines.length + added.length;
    const drop = Math.max(0, total - CAPACITY);
    if (drop > 0) {
      const dropFromOld = Math.min(drop, lines.length);
      for (let i = 0; i < dropFromOld; i += 1) {
        const level = lines[i]!.level;
        if (level === "error") errors -= 1;
        else if (level === "warn") warns -= 1;
      }
      const dropFromNew = drop - dropFromOld;
      for (let i = 0; i < dropFromNew; i += 1) {
        const level = added[i]!.level;
        if (level === "error") errors -= 1;
        else if (level === "warn") warns -= 1;
      }
      lines = dropFromOld === lines.length ? added.slice(dropFromNew) : [...lines.slice(dropFromOld), ...added];
    } else {
      lines = [...lines, ...added];
    }
    errorCount = errors;
    warnCount = warns;
  }

  async function load(id: string) {
    target = id;
    const loaded = id ? (await api.consoleLines(id)).map(prepare) : [];
    const trimmed = loaded.length > CAPACITY ? loaded.slice(-CAPACITY) : loaded;
    lines = trimmed;
    resetCounts(trimmed);
    following = true;
  }

  async function refresh() {
    const snapshot = await api.snapshot();
    instances = snapshot.instances;
    tasks = snapshot.tasks;
  }

  onMount(() => {
    const cleanup = [
      api.onConsoleLines((batch) => {
        if (batch.instance !== target || batch.lines.length === 0) return;
        appendLines(batch.lines);
      }),
      api.onConsoleTarget((id) => void load(id)),
      api.onSettings((settings) => setLocale(settings.language)),
      api.onTaskState((event) => {
        tasks[event.instance] = event.state;
        if (!instances.some((instance) => instance.id === event.instance)) void refresh();
      }),
    ];
    void (async () => {
      const [settings, snapshot, initialTarget] = await Promise.all([
        api.getSettings(),
        api.snapshot(),
        api.consoleTarget(),
      ]);
      setLocale(settings.language);
      instances = snapshot.instances;
      tasks = snapshot.tasks;
      await load(initialTarget ?? instances[0]?.id ?? "");
    })();
    return () => {
      clearTimeout(copiedTimer);
      cleanup.forEach((pending) => void pending.then((stop) => stop()));
    };
  });

  function scrollToEnd() {
    if (!list) return;
    list.scrollTop = list.scrollHeight;
    scrollTop = list.scrollTop;
  }

  $effect(() => {
    void shown;
    if (following) void tick().then(scrollToEnd);
  });

  function onScroll() {
    if (!list) return;
    scrollTop = list.scrollTop;
    following = list.scrollHeight - list.scrollTop - list.clientHeight < STICK_DISTANCE;
  }

  function jumpToEnd() {
    following = true;
    scrollToEnd();
  }

  async function copy() {
    const text = shown
      .map((line) => `[${line.formattedTime}] [${line.level}] ${line.source}: ${line.message}`)
      .join("\n");
    await navigator.clipboard.writeText(text);
    copied = true;
    clearTimeout(copiedTimer);
    copiedTimer = window.setTimeout(() => (copied = false), 1400);
  }

  function clear() {
    lines = [];
    errorCount = 0;
    warnCount = 0;
    if (target) void api.clearConsole(target);
  }
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    if (search) search = "";
    else if (view === "profiler") view = "console";
  }}
/>

<GlassBackdrop {art} veil={0.34} />

<div class="console">
  <header data-tauri-drag-region>
    <div class="identity" data-tauri-drag-region>
      {#if live.length >= 2}
        <div class="picker">
          <Select bind:value={() => target, (id) => void load(id)} {options} label={t("console.instance")} />
        </div>
      {:else}
        <span class="name" title={title}>{title}</span>
        {#if current}<span class="version">{current.gameVersion}</span>{/if}
      {/if}
    </div>
    <Segmented bind:value={view} options={views} label={t("console.instance")} />
    <div></div>
  </header>

  {#if view === "profiler"}
    <Profiler instance={target} />
  {:else}
    <div class="tools">
      <Segmented
        small
        bind:value={filter}
        label={t("console.all")}
        options={filters}
      />
      <input type="search" placeholder={t("common.search")} {@attach typeahead} bind:value={search} />
      <div class="actions">
        <button class="btn outline" onclick={copy}>{copied ? t("console.copied") : t("console.copy")}</button>
        <button class="btn outline" onclick={() => target && api.revealGameLog(target)}>{t("console.logFile")}</button>
        <button class="btn outline" onclick={clear}>{t("console.clear")}</button>
      </div>
    </div>

    <div class="lines" bind:this={list} bind:clientHeight={viewportHeight} onscroll={onScroll}>
      {#if shown.length === 0}
        <EmptyState compact scene="sleep" title={t("console.idle")} hint={t("console.empty")} />
      {:else}
        {#if topPad > 0}<div style:height="{topPad}px" aria-hidden="true"></div>{/if}
        {#each visibleSlice as line (line.id)}
          <div class="line {line.level}" title={line.source}>
            <i></i>
            <time>{line.formattedTime}</time>
            <pre>{#if line.parts}{#each line.parts as part, index (index)}<span class:strong={part.bold} style:color={part.color}>{part.text}</span>{/each}{:else}{line.message}{/if}</pre>
          </div>
        {/each}
        {#if bottomPad > 0}<div style:height="{bottomPad}px" aria-hidden="true"></div>{/if}
      {/if}
    </div>

    {#if !following}
      <button class="jump btn primary" onclick={jumpToEnd}>{t("console.bottom")}</button>
    {/if}
  {/if}
</div>

<style>
  .console {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    z-index: 1;
  }

  header {
    display: grid;
    flex: none;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 16px;
    min-height: 54px;
    padding: 0 18px;
  }

  :global(html[data-platform="mac"]) header {
    padding-left: 88px;
  }

  .identity {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .version {
    flex: none;
    color: var(--muted);
    font-size: var(--size-md);
  }

  .identity .name {
    display: block;
    overflow: hidden;
    font-size: var(--size-lg);
    font-weight: 600;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .picker {
    width: 180px;
  }

  .picker :global(.trigger) {
    height: 30px;
    padding-left: 0;
    color: var(--text);
    font-size: var(--size-md);
    font-weight: 500;
  }

  .tools {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    padding: 2px 18px 12px;
  }

  input,
  input:focus {
    flex: 1;
    min-width: 90px;
    height: 30px;
    padding: 0 12px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--well);
    box-shadow: var(--rim);
    font-size: var(--size-md);
  }

  .actions {
    display: flex;
    flex: none;
    gap: 6px;
  }

  .actions .btn {
    height: 30px;
    padding: 0 12px;
    font-size: var(--size-sm);
  }

  .lines {
    flex: 1;
    min-height: 0;
    padding: 10px 0 18px;
    overflow-y: auto;
    border-top: 1px solid var(--edge);
    background: var(--panel);
    font-family: var(--mono);
    font-size: var(--size-sm);
    line-height: 1.58;
    letter-spacing: -0.01em;
    user-select: text;
    -webkit-user-select: text;
  }

  .line {
    display: grid;
    grid-template-columns: 3px 64px minmax(0, 1fr);
    gap: 12px;
    padding: 1.5px 18px;
    color: var(--soft);
  }

  .line:hover {
    background: var(--raised);
  }

  .line.error {
    background: rgb(248 113 113 / 7%);
  }

  .line.warn {
    background: rgb(251 191 36 / 6%);
  }

  i {
    width: 2.5px;
    height: auto;
    margin: 2px 0;
    border-radius: var(--r-xs);
  }

  .error i {
    background: var(--danger);
  }

  .warn i {
    background: var(--warning);
  }

  time {
    color: var(--faint);
    font-variant-numeric: tabular-nums;
  }

  pre {
    margin: 0;
    font: inherit;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .error pre {
    color: var(--log-error);
  }

  .warn pre {
    color: var(--log-warning);
  }

  .strong {
    font-weight: 600;
  }

  .debug pre {
    color: var(--faint);
  }

  .jump {
    position: absolute;
    right: 24px;
    bottom: 16px;
    height: 32px;
    padding: 0 16px;
    font-size: var(--size-md);
  }
</style>
