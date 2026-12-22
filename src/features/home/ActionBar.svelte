<script lang="ts">
  import { playTime, untilNextChange } from "../../utils/format";
  import { drawPixelText, type PixelColor } from "../../render/pixelfont";

  const GUI_SCALE = 2;

  let { label, color, startedAt }: { label: string; color: PixelColor; startedAt: number | null } = $props();

  let now = $state(Date.now());
  let width = $state(0);

  const elapsed = $derived(startedAt === null ? 0 : Math.max(0, now - startedAt));
  const text = $derived(startedAt === null ? label : `${label} (Time: ${playTime(elapsed)})`);

  $effect(() => {
    if (startedAt === null) return;
    const timer = setTimeout(() => (now = Date.now()), untilNextChange(elapsed));
    return () => clearTimeout(timer);
  });

  function draw(canvas: HTMLCanvasElement) {
    void drawPixelText(canvas, text, color).then((drawn) => {
      if (drawn) width = canvas.width * GUI_SCALE;
    });
  }
</script>

<canvas {@attach draw} width="1" height="12" style:width="{width}px" aria-label={text}></canvas>

<style>
  canvas {
    display: block;
    height: 24px;
    image-rendering: pixelated;
  }
</style>
