<script lang="ts">
  import EmptyState from "../../ui/EmptyState.svelte";
  import Label from "../../ui/Label.svelte";
  import { api, type ProcessSample } from "../../ipc/api";
  import { gigabytes, playTime } from "../../utils/format";
  import { t } from "../../i18n/translate.svelte";

  const INTERVAL_MS = 1000;
  const HISTORY = 60;
  const BYTES_PER_MB = 1024 * 1024;
  const VIEW_HEIGHT = 100;

  let { instance }: { instance: string } = $props();

  let sample = $state.raw<ProcessSample | null>(null);
  let memory = $state.raw<number[]>([]);
  let cpu = $state.raw<number[]>([]);
  let peak = $state(0);

  const remember = (series: number[], value: number) => [...series.slice(1 - HISTORY), value];

  $effect(() => {
    const target = instance;
    sample = null;
    memory = [];
    cpu = [];
    peak = 0;
    let live = true;
    let timer = 0;
    const poll = async () => {
      if (!document.hidden) {
        const next = await api.processSample(target).catch(() => null);
        if (!live) return;
        sample = next;
        if (next) {
          memory = remember(memory, next.memory);
          cpu = remember(cpu, next.cpu);
          peak = Math.max(peak, next.memory);
        }
      }
      timer = window.setTimeout(() => void poll(), INTERVAL_MS);
    };
    void poll();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  });

  function curve(series: number[], ceiling: number): string {
    const points = series.map(
      (value, index) =>
        [HISTORY - series.length + index, VIEW_HEIGHT - (Math.min(value, ceiling) / ceiling) * VIEW_HEIGHT] as const,
    );
    return points
      .map(([x, y], index) => {
        const before = points[index - 1];
        if (!before) return `M${x} ${y.toFixed(1)}`;
        const middle = (before[0] + x) / 2;
        return `C${middle} ${before[1].toFixed(1)} ${middle} ${y.toFixed(1)} ${x} ${y.toFixed(1)}`;
      })
      .join("");
  }

  const area = (path: string, length: number) =>
    path ? `${path}L${HISTORY} ${VIEW_HEIGHT}L${HISTORY - length} ${VIEW_HEIGHT}Z` : "";

  const gb = (bytes: number) => gigabytes(bytes / BYTES_PER_MB);

  const rate = (bytes: number) => {
    const megabytes = bytes / BYTES_PER_MB;
    return megabytes >= 1 ? `${megabytes.toFixed(1)} MB/s` : `${Math.round(bytes / 1024)} KB/s`;
  };

  const memoryLine = $derived(sample ? curve(memory, Math.max(sample.limit, peak) * 1.05) : "");
  const cpuLine = $derived(curve(cpu, Math.max(25, ...cpu) * 1.2));
</script>

<svg class="defs" aria-hidden="true">
  <defs>
    <linearGradient id="profiler-fade" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="var(--accent)" stop-opacity="0.34" />
      <stop offset="1" stop-color="var(--accent)" stop-opacity="0" />
    </linearGradient>
  </defs>
</svg>

{#if sample}
  <div class="profiler">
    <article>
      <div class="figure">
        <h3><Label text={t("profiler.memory")} /></h3>
        <strong>{gb(sample.memory)}<small>GB</small></strong>
        <p>{t("profiler.allocated", { value: gb(sample.limit) })}</p>
        <p>{t("profiler.peak", { value: gb(peak) })}</p>
      </div>
      <svg viewBox="0 0 {HISTORY} {VIEW_HEIGHT}" preserveAspectRatio="none" aria-hidden="true">
        <path fill="url(#profiler-fade)" d={area(memoryLine, memory.length)} />
        <path class="stroke" d={memoryLine} />
      </svg>
    </article>

    <article>
      <div class="figure">
        <h3><Label text={t("profiler.cpu")} /></h3>
        <strong>{Math.round(sample.cpu)}<small>%</small></strong>
        <p>{t("profiler.cpuHint")}</p>
      </div>
      <svg viewBox="0 0 {HISTORY} {VIEW_HEIGHT}" preserveAspectRatio="none" aria-hidden="true">
        <path fill="url(#profiler-fade)" d={area(cpuLine, cpu.length)} />
        <path class="stroke" d={cpuLine} />
      </svg>
    </article>

    <dl>
      <div><dt>{t("profiler.time")}</dt><dd>{playTime(sample.uptimeMs)}</dd></div>
      <div><dt>{t("profiler.read")}</dt><dd>{rate(sample.diskRead)}</dd></div>
      <div><dt>{t("profiler.write")}</dt><dd>{rate(sample.diskWrite)}</dd></div>
    </dl>
  </div>
{:else}
  <EmptyState compact scene="sleep" title={t("profiler.idle")} hint={t("profiler.idleHint")} />
{/if}

<style>
  .defs {
    position: absolute;
    width: 0;
    height: 0;
  }

  .profiler {
    display: grid;
    flex: 1;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-template-rows: minmax(150px, 1fr) auto;
    gap: 0;
    min-height: 0;
    padding: 0 0 14px;
    border-top: 1px solid var(--edge);
    overflow-y: auto;
  }

  article {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    min-height: 0;
    overflow: hidden;
  }

  article + article {
    border-left: 1px solid var(--edge);
  }

  .figure {
    padding: 18px 22px 8px;
  }

  h3 {
    margin: 0 0 8px;
  }

  strong {
    display: block;
    font-family: var(--display);
    font-size: var(--size-4xl);
    font-weight: 600;
    letter-spacing: var(--tight);
    font-variant-numeric: tabular-nums;
    line-height: 1.1;
  }

  small {
    margin-left: 4px;
    color: var(--muted);
    font-size: var(--size-xl);
    font-weight: 600;
    letter-spacing: 0;
  }

  p {
    margin: 3px 0 0;
    color: var(--muted);
    font-size: var(--size-sm);
    font-variant-numeric: tabular-nums;
  }

  article svg {
    display: block;
    width: 100%;
    height: 100%;
    min-height: 0;
  }

  .stroke {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    vector-effect: non-scaling-stroke;
  }

  dl {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    margin: 0;
    padding: 16px 22px 4px;
    border-top: 1px solid var(--edge);
  }

  dt {
    color: var(--muted);
    font-size: var(--size-sm);
  }

  dd {
    margin: 2px 0 0;
    font-size: var(--size-xl);
    font-weight: 600;
    letter-spacing: var(--tight);
    font-variant-numeric: tabular-nums;
  }
</style>
