<script lang="ts">
  import type { Snippet } from "svelte";
  import { dismiss } from "../utils/dismiss";

  const MARGIN = 8;

  let {
    label,
    x,
    y,
    width = 220,
    height,
    onclose,
    children,
  }: { label: string; x: number; y: number; width?: number; height: number; onclose: () => void; children: Snippet } = $props();

  const left = $derived(Math.min(x, window.innerWidth - width - MARGIN));
  const top = $derived(Math.min(y, window.innerHeight - height - MARGIN));
</script>

<div
  class="menu"
  role="menu"
  tabindex="-1"
  aria-label={label}
  {@attach dismiss(onclose)}
  style:left="{left}px"
  style:top="{top}px"
  style:width="{width}px"
>
  {@render children()}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 60;
    display: grid;
    padding: 6px;
    border-radius: var(--r-m);
    background: rgb(12 10 11 / 95%);
    box-shadow:
      inset 0 0 0 1px var(--edge-strong),
      0 16px 40px rgb(0 0 0 / 65%);
    -webkit-backdrop-filter: saturate(180%) blur(24px);
    backdrop-filter: saturate(180%) blur(24px);
    animation: menu-in 110ms ease-out;
  }

  .menu :global(button) {
    height: 34px;
    padding: 0 10px;
    border-radius: var(--r-s);
    color: var(--text);
    font-weight: 500;
    text-align: left;
  }

  .menu :global(button:hover:enabled) {
    background: var(--raised);
  }

  .menu :global(.danger) {
    color: var(--danger);
  }

  .menu :global(.danger:hover:enabled),
  .menu :global(.danger.armed) {
    background: rgb(248 113 113 / 12%);
  }

  .menu :global(.danger.armed) {
    font-weight: 600;
  }

  .menu :global(hr) {
    width: calc(100% - 16px);
    height: 0.5px;
    margin: 3px 8px;
    border: 0;
    background: var(--edge);
  }
</style>
