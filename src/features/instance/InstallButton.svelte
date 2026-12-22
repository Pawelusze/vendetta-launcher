<script lang="ts">
  import Icon from "../../ui/Icon.svelte";

  const RING = 2 * Math.PI * 13;

  let {
    label,
    busy,
    progress,
    disabled,
    onclick,
  }: { label: string; busy: boolean; progress: number | null; disabled: boolean; onclick: () => void } = $props();
</script>

<button class="add" class:busy aria-label={label} disabled={disabled || busy} {onclick}>
  {#if busy}
    <svg class="ring" class:spinning={progress === null} viewBox="0 0 32 32" aria-hidden="true">
      <circle class="track" cx="16" cy="16" r="13" />
      <circle class="value" cx="16" cy="16" r="13" stroke-dasharray={RING} stroke-dashoffset={RING * (progress === null ? 0.72 : 1 - progress)} />
    </svg>
    <svg class="arrow" viewBox="0 0 20 20" aria-hidden="true"><path d="M10 5v9M6.6 10.6 10 14l3.4-3.4" /></svg>
  {:else}
    <Icon name="download" />
  {/if}
</button>

<style>
  .add {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    color: var(--muted);
    transition: color 140ms var(--ease);
  }

  .add:hover:enabled {
    color: var(--text);
  }

  .add.busy {
    color: var(--accent);
  }

  .ring {
    position: absolute;
    inset: -1px;
    width: calc(100% + 2px);
    height: calc(100% + 2px);
    transform: rotate(-90deg);
  }

  .ring circle {
    fill: none;
    stroke-width: 2.6;
  }

  .ring .track {
    stroke: var(--edge);
  }

  .ring .value {
    stroke: var(--accent);
    stroke-linecap: round;
    transition: stroke-dashoffset 260ms ease;
  }

  .ring.spinning {
    animation: spin 900ms linear infinite;
  }

  .arrow {
    width: 15px;
    height: 15px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    animation: nudge 1s ease-in-out infinite;
  }

  @keyframes nudge {
    50% {
      transform: translateY(1.5px);
    }
  }
</style>
