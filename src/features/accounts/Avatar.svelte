<script lang="ts">
  import type { Account } from "../../ipc/api";
  import { loadSkin, skinOf } from "../../render/textures";

  let { account, size = 28 }: { account: Account | null; size?: number } = $props();

  function draw(canvas: HTMLCanvasElement) {
    void loadSkin(skinOf(account)).then((image) => {
      const context = canvas.getContext("2d");
      if (!image || !context) return;
      context.clearRect(0, 0, 8, 8);
      context.drawImage(image, 8, 8, 8, 8, 0, 0, 8, 8);
      if (image.height === 64) context.drawImage(image, 40, 8, 8, 8, 0, 0, 8, 8);
    });
  }
</script>

<canvas {@attach draw} width="8" height="8" style:width="{size}px" style:height="{size}px"></canvas>

<style>
  canvas {
    display: block;
    flex: none;
    border-radius: var(--r-s);
    background: var(--surface);
    image-rendering: pixelated;
  }
</style>
