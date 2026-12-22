<script lang="ts">
  import type { Snippet } from "svelte";
  import Mascot, { type MascotProp } from "./Mascot.svelte";

  let {
    scene,
    title,
    hint = "",
    compact = false,
    children,
  }: { scene: MascotProp; title: string; hint?: string; compact?: boolean; children?: Snippet } = $props();
</script>

<div class="empty-state" class:compact>
  <Mascot prop={scene} size={compact ? 96 : 116} />
  <strong>{title}</strong>
  {#if hint}<span>{hint}</span>{/if}
  {#if children}<div class="action">{@render children()}</div>{/if}
</div>

<style>
  .empty-state {
    display: grid;
    justify-items: center;
    gap: 6px;
    padding: 28px 16px 32px;
    text-align: center;
    animation: rise 420ms var(--ease) both;
  }

  .compact {
    padding: 18px 12px 22px;
  }

  strong {
    margin-top: 6px;
    color: var(--text);
    font-size: var(--size-base);
    font-weight: 500;
  }

  span {
    max-width: 300px;
    color: var(--muted);
    font-size: var(--size-md);
    line-height: 1.4;
  }

  .action {
    margin-top: 8px;
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
</style>
