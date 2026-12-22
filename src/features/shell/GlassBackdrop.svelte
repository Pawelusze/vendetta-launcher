<script lang="ts">
  import { onMount } from "svelte";
  import { glassRenderer } from "../../render/glass";

  let { art, veil }: { art: string; veil: number } = $props();

  let canvas: HTMLCanvasElement;

  onMount(() => glassRenderer.attach(canvas));

  $effect(() => {
    void glassRenderer.setArt(art);
  });

  $effect(() => {
    glassRenderer.setVeil(veil);
  });
</script>

<svelte:window
  onresize={() => glassRenderer.resize()}
  onpointermove={(event) => glassRenderer.point(event.clientX, event.clientY)}
/>

<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
  }
</style>
