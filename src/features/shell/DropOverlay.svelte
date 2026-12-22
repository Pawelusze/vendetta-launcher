<script lang="ts">
  import type { DroppedKind } from "../../ipc/api";
  import { t } from "../../i18n/translate.svelte";

  let { tint, target, counts }: { tint: string; target: string | null; counts: Record<DroppedKind, number> } = $props();

  const content = $derived(counts.mod + counts.resourcepack + counts.shader);
  const parts = $derived(
    [
      counts.mod ? t("drop.mods", { count: counts.mod }) : "",
      counts.resourcepack ? t("drop.packs", { count: counts.resourcepack }) : "",
      counts.shader ? t("drop.shaders", { count: counts.shader }) : "",
      counts.instance ? t("drop.instances", { count: counts.instance }) : "",
    ].filter(Boolean),
  );
  const title = $derived(
    content > 0 && target
      ? t("drop.toInstance", { name: target })
      : counts.instance > 0
        ? t("drop.newInstance")
        : t("drop.unknown"),
  );
  const usable = $derived(counts.instance > 0 || (content > 0 && target !== null));
</script>

<div class="drop" class:usable style:--tint={tint} aria-hidden="true">
  <div class="card liquid">
    <span class="orb">
      <svg viewBox="0 0 24 24"><path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19h14" /></svg>
    </span>
    <strong>{title}</strong>
    {#if parts.length > 0}<span class="detail">{parts.join(", ")}</span>{/if}
  </div>
</div>

<style>
  .drop {
    position: fixed;
    z-index: 80;
    inset: 0;
    display: grid;
    place-items: center;
    background: color-mix(in oklab, var(--tint) 7%, rgb(0 0 0 / 38%));
    box-shadow:
      inset 0 0 0 2px color-mix(in oklab, var(--tint) 80%, white 20%),
      inset 0 0 140px color-mix(in oklab, var(--tint) 45%, transparent);
    pointer-events: none;
    animation: fade-in 180ms ease-out;
  }

  .drop:not(.usable) {
    --tint: rgb(140 140 150);
  }

  .card {
    display: grid;
    justify-items: center;
    gap: 8px;
    min-width: 280px;
    padding: 26px 34px 24px;
    border-radius: var(--r-xl);
    text-align: center;
    animation: rise 260ms cubic-bezier(0.2, 0.9, 0.3, 1.2);
  }

  .orb {
    display: grid;
    place-items: center;
    width: 58px;
    height: 58px;
    margin-bottom: 4px;
    border-radius: 50%;
    corner-shape: round;
    background: radial-gradient(circle at 50% 35%, color-mix(in oklab, var(--tint) 75%, white 25%), var(--tint));
    box-shadow: 0 10px 34px color-mix(in oklab, var(--tint) 55%, transparent);
    animation: bob 1.6s ease-in-out infinite;
  }

  .orb svg {
    width: 26px;
    height: 26px;
    fill: none;
    stroke: var(--text);
    stroke-width: 1.48;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  strong {
    font-size: var(--size-lg);
    font-weight: 600;
  }

  .detail {
    color: var(--muted);
    font-size: var(--size-md);
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(10px) scale(0.96);
    }
  }

  @keyframes bob {
    50% {
      transform: translateY(-4px);
    }
  }
</style>
