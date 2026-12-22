<script lang="ts">
  import { icons, type IconName } from "./icons";

  let { name, scale = 2 }: { name: IconName; scale?: number } = $props();

  const size = $derived(Math.round(7 * scale + 2));
</script>

<svg viewBox="0 0 16 16" width={size} height={size} stroke-width={(1.5 * 16) / size} aria-hidden="true">
  <path d={icons[name]} />
</svg>

<style>
  svg {
    display: block;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
