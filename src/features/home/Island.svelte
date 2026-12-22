<script lang="ts">
  import { api, type Instance, type ProcessSample, type TaskState } from "../../ipc/api";
  import { decimal, gigabytes } from "../../utils/format";
  import { t } from "../../i18n/translate.svelte";
  import { glass, glassRenderer } from "../../render/glass";
  import { accounts } from "../../state/accounts.svelte";
  import Avatar from "../accounts/Avatar.svelte";
  import Label from "../../ui/Label.svelte";

  const SAMPLE_MS = 1500;
  const BYTES_PER_MB = 1024 * 1024;
  const RING_RADIUS = 11;
  const RING = 2 * Math.PI * RING_RADIUS;
  const HOT = 85;
  const FULL_WIDTH = 576;

  let {
    instance,
    task,
    progress,
    status,
    disabled,
    onplay,
    oncancel,
    room,
  }: {
    instance: Instance;
    task: TaskState | null;
    progress: number | null;
    status: string;
    disabled: boolean;
    onplay: () => void;
    oncancel: () => void;
    room: number;
  } = $props();

  let sample = $state.raw<ProcessSample | null>(null);

  const phase = $derived(task?.phase ?? "idle");
  const running = $derived(phase === "running");
  const working = $derived(phase === "preparing" || phase === "downloading" || phase === "starting");
  const cancellable = $derived(phase === "preparing" || phase === "downloading");
  const width = $derived(Math.max(260, Math.min(FULL_WIDTH, room)));
  const showDisk = $derived(width >= 540);
  const showMemory = $derived(width >= 430);
  const cpu = $derived(sample ? Math.min(100, Math.round(sample.cpu)) : 0);
  const memory = $derived(sample ? sample.memory / BYTES_PER_MB : 0);
  const memoryShare = $derived(sample && sample.limit > 0 ? Math.min(1, sample.memory / sample.limit) : 0);
  const disk = $derived(sample ? sample.diskRead + sample.diskWrite : 0);

  function rate(bytes: number): string {
    const megabytes = bytes / BYTES_PER_MB;
    return megabytes >= 1 ? `${decimal(megabytes)} MB/s` : `${Math.round(bytes / 1024)} KB/s`;
  }

  $effect(() => {
    if (!running) {
      sample = null;
      return;
    }
    const id = instance.id;
    let live = true;
    const read = async () => {
      if (document.visibilityState === "hidden" || !document.hasFocus()) return;
      const next = await api.processSample(id).catch(() => null);
      if (live) sample = next;
    };
    void read();
    const timer = setInterval(read, SAMPLE_MS);
    window.addEventListener("focus", read);
    return () => {
      live = false;
      clearInterval(timer);
      window.removeEventListener("focus", read);
    };
  });

  $effect(() => {
    void phase;
    glassRenderer.touch(760);
  });
</script>

<div class="island" class:working class:running style:--running-width="{width}px" {@attach glass({ radius: 0, shade: 1, track: true })}>
  {#if running}
    <span class="lead">
      <span class="face"><Avatar account={accounts.active} size={32} /></span>
    </span>
    <span class="stats">
      <span class="figure"><Label text="CPU" color={cpu >= HOT ? "yellow" : "white"} />{cpu}%</span>
      {#if showMemory}
        <span class="figure"><Label text="RAM" color={memoryShare >= HOT / 100 ? "yellow" : "white"} />{gigabytes(memory)} GB</span>
      {/if}
      {#if showDisk}
        <span class="figure"><Label text={t("island.disk")} />{rate(disk)}</span>
      {/if}
    </span>
    <span class="actions">
      <button class="round" aria-label={t("nav.console")} title={t("nav.console")} onclick={() => api.openConsole(instance.id)}>
        <svg viewBox="0 0 18 18" aria-hidden="true"><path d="m4 5.5 3.5 3.5L4 12.5M10 12.5h4.5" /></svg>
      </button>
      <button class="end" title={t("stage.forceQuit")} onclick={oncancel}>
        <span class="square" aria-hidden="true"></span>{t("stage.end")}
      </button>
    </span>
  {:else if working}
    <span class="lead">
      <svg class="progress" class:spinning={progress === null} viewBox="0 0 26 26" aria-hidden="true">
        <circle class="track" cx="13" cy="13" r={RING_RADIUS} />
        <circle class="arc" cx="13" cy="13" r={RING_RADIUS} stroke-dasharray="{RING * (progress ?? 0.25)} {RING}" />
      </svg>
      <span class="label">{status}</span>
    </span>
    {#if cancellable}
      <button class="dismiss" aria-label={t("common.cancel")} title={t("common.cancel")} onclick={oncancel}>
        <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3 3l6 6M9 3l-6 6" /></svg>
      </button>
    {/if}
  {:else}
    <button class="play" {disabled} onclick={onplay}>{t("stage.play")}</button>
  {/if}
</div>

<style>
  .island {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 16px;
    width: 176px;
    height: 54px;
    padding: 0;
    overflow: hidden;
    border-radius: var(--r-pill);
    corner-shape: round;
    color: var(--text);
    transition:
      width 560ms cubic-bezier(0.34, 1.36, 0.5, 1),
      height 560ms cubic-bezier(0.34, 1.36, 0.5, 1),
      padding 400ms ease;
  }

  .island.working {
    justify-content: space-between;
    width: 300px;
    padding: 0 9px 0 14px;
  }

  .island.running {
    justify-content: space-between;
    width: var(--running-width);
    height: 62px;
    padding: 0 10px 0 14px;
  }

  .island > * {
    animation: appear 360ms ease-out 120ms both;
  }

  .play {
    width: 100%;
    height: 100%;
    border-radius: inherit;
    corner-shape: inherit;
    color: var(--text);
    font-family: var(--display);
    font-size: var(--size-xl);
    font-weight: 600;
    letter-spacing: var(--tight);
    transition: transform 140ms var(--ease);
  }

  .play:hover:enabled {
    transform: scale(1.04);
  }

  .play:active:enabled {
    transform: scale(0.97);
  }

  .play:disabled {
    opacity: 0.4;
  }

  .lead {
    display: flex;
    align-items: center;
    gap: 11px;
    min-width: 0;
  }

  .label {
    overflow: hidden;
    color: var(--text);
    font-size: var(--size-base);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .stats {
    display: flex;
    align-items: center;
    gap: 18px;
  }

  .figure {
    display: grid;
    justify-items: start;
    gap: 2px;
    white-space: nowrap;
    color: var(--text);
    font-size: var(--size-base);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    line-height: 1.1;
  }

  svg {
    flex: none;
  }

  .progress {
    width: 30px;
    height: 30px;
    transform: rotate(-90deg);
  }

  .face {
    display: grid;
    overflow: hidden;
    border-radius: var(--r-s);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .round {
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border-radius: 50%;
    corner-shape: round;
    background: var(--raised-hover);
    box-shadow: var(--rim);
    color: var(--soft);
    transition: color 140ms var(--ease);
  }

  .round:hover {
    color: var(--text);
  }

  .round svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .progress circle {
    fill: none;
    stroke: var(--accent);
    stroke-width: 3;
    stroke-linecap: round;
  }

  .arc {
    transition: stroke-dasharray 600ms ease;
  }

  .track {
    opacity: 0.2;
  }

  .progress.spinning {
    animation: spin 900ms linear infinite;
  }

  .end {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 42px;
    padding: 0 16px 0 14px;
    border-radius: var(--r-pill);
    corner-shape: round;
    background: var(--raised-hover);
    box-shadow: var(--rim);
    color: var(--danger);
    font-size: var(--size-base);
    font-weight: 500;
    transition: filter 140ms var(--ease);
  }

  .end:hover {
    filter: brightness(1.18);
  }

  .square {
    width: 10px;
    height: 10px;
    border-radius: var(--r-xs);
    background: currentColor;
  }

  .dismiss {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    corner-shape: round;
    background: var(--raised-hover);
    box-shadow: var(--rim);
    color: var(--soft);
    transition: filter 140ms var(--ease);
  }

  .dismiss:hover {
    filter: brightness(1.18);
  }

  .dismiss svg {
    width: 12px;
    height: 12px;
    stroke: currentColor;
    stroke-width: 1.5;
    stroke-linecap: round;
  }

  @keyframes appear {
    from {
      opacity: 0;
      transform: scale(0.94);
    }
  }
</style>
