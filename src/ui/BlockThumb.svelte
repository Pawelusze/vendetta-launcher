<script lang="ts">
  import type { BlockDef } from "../render/blocks";
  import { loadBlock, type BlockFaces } from "../render/textures";

  const CANVAS = 72;
  const HALF_WIDTH = 32;
  const HALF_DEPTH = 18;
  const HEIGHT = 35;

  let { block, size = 36 }: { block: BlockDef; size?: number } = $props();

  function paint(target: HTMLCanvasElement, { top, front, right }: BlockFaces) {
    const context = target.getContext("2d");
    if (!context) return;
    const middle = CANVAS / 2;
    const roof = 0.5;
    const faces = [
      { image: top, shade: 0, x: [HALF_WIDTH, HALF_DEPTH], y: [-HALF_WIDTH, HALF_DEPTH], origin: [middle, roof] },
      { image: front, shade: 0.2, x: [HALF_WIDTH, HALF_DEPTH], y: [0, HEIGHT], origin: [middle - HALF_WIDTH, roof + HALF_DEPTH] },
      { image: right, shade: 0.4, x: [HALF_WIDTH, -HALF_DEPTH], y: [0, HEIGHT], origin: [middle, roof + HALF_DEPTH * 2] },
    ] as const;
    context.clearRect(0, 0, CANVAS, CANVAS);
    context.imageSmoothingEnabled = false;
    for (const { image, shade, x, y, origin } of faces) {
      const size = image.width;
      context.setTransform(x[0] / size, x[1] / size, y[0] / size, y[1] / size, origin[0], origin[1]);
      context.drawImage(image, 0, 0);
      context.fillStyle = `rgb(0 0 0 / ${shade})`;
      context.fillRect(0, 0, size, size);
    }
    context.setTransform(1, 0, 0, 1, 0, 0);
  }

  function draw(canvas: HTMLCanvasElement) {
    let live = true;
    void loadBlock(block).then((faces) => {
      if (live && faces) paint(canvas, faces);
    });
    return () => {
      live = false;
    };
  }
</script>

<canvas {@attach draw} width={CANVAS} height={CANVAS} style:width="{size}px" style:height="{size}px" aria-hidden="true"></canvas>

<style>
  canvas {
    flex: none;
    image-rendering: pixelated;
  }
</style>
