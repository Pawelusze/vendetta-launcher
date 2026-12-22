<script lang="ts" module>
  type Box = { u: number; v: number; w: number; h: number; d: number };
  type Part = { box: Box; x: number; y: number; z: number; inflate: number };
  type Face = { key: string; sx: number; sy: number; sw: number; sh: number; transform: string; width: number; height: number; shade: number };

  const averageCache = new WeakMap<ImageBitmap, string>();

  const faces = (box: Box, inflate: number, unit: number): Face[] => {
    const { u, v, w, h, d } = box;
    const W = (w + inflate * 2) * unit;
    const H = (h + inflate * 2) * unit;
    const D = (d + inflate * 2) * unit;
    return [
      { key: "front", sx: u + d, sy: v + d, sw: w, sh: h, width: W, height: H, shade: 1, transform: `translate(-50%, -50%) translateZ(${D / 2}px)` },
      { key: "back", sx: u + d * 2 + w, sy: v + d, sw: w, sh: h, width: W, height: H, shade: 0.62, transform: `translate(-50%, -50%) rotateY(180deg) translateZ(${D / 2}px)` },
      { key: "right", sx: u, sy: v + d, sw: d, sh: h, width: D, height: H, shade: 0.74, transform: `translate(-50%, -50%) rotateY(-90deg) translateZ(${W / 2}px)` },
      { key: "left", sx: u + d + w, sy: v + d, sw: d, sh: h, width: D, height: H, shade: 0.82, transform: `translate(-50%, -50%) rotateY(90deg) translateZ(${W / 2}px)` },
      { key: "top", sx: u + d, sy: v, sw: w, sh: d, width: W, height: D, shade: 1.12, transform: `translate(-50%, -50%) rotateX(90deg) translateZ(${H / 2}px)` },
      { key: "bottom", sx: u + d + w, sy: v, sw: w, sh: d, width: W, height: D, shade: 0.55, transform: `translate(-50%, -50%) rotateX(-90deg) translateZ(${H / 2}px)` },
    ];
  };
</script>

<script lang="ts">
  import type { Account } from "../../ipc/api";
  import { loadSkin, skinOf } from "../../render/textures";

  let { account, size = 160, onaverage }: { account: Account | null; size?: number; onaverage?: (color: string) => void } = $props();

  const unit = $derived(size / 20);
  const skin = $derived(skinOf(account));
  const arm = $derived(skin.slim ? 3 : 4);

  let image = $state<ImageBitmap | null>(null);
  let modern = $state(true);

  $effect(() => {
    const current = skin;
    let live = true;
    void loadSkin(current).then((loaded) => {
      if (!live) return;
      image = loaded;
      modern = !loaded || loaded.height >= 64;
      if (loaded && onaverage) onaverage(average(loaded));
    });
    return () => {
      live = false;
    };
  });

  function average(bitmap: ImageBitmap): string {
    const cached = averageCache.get(bitmap);
    if (cached) return cached;
    const canvas = document.createElement("canvas");
    canvas.width = 8;
    canvas.height = 12;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) return "rgb(60 60 70)";
    context.drawImage(bitmap, 20, 20, 8, 12, 0, 0, 8, 12);
    const data = context.getImageData(0, 0, 8, 12).data;
    let r = 0;
    let g = 0;
    let b = 0;
    let count = 0;
    for (let index = 0; index < data.length; index += 4) {
      if ((data[index + 3] ?? 0) < 128) continue;
      r += data[index] ?? 0;
      g += data[index + 1] ?? 0;
      b += data[index + 2] ?? 0;
      count++;
    }
    if (count === 0) return "rgb(60 60 70)";
    const red = r / count / 255;
    const green = g / count / 255;
    const blue = b / count / 255;
    const max = Math.max(red, green, blue);
    const min = Math.min(red, green, blue);
    const delta = max - min;
    let hue = 0;
    if (delta > 0) {
      if (max === red) hue = ((green - blue) / delta) % 6;
      else if (max === green) hue = (blue - red) / delta + 2;
      else hue = (red - green) / delta + 4;
    }
    const saturation = delta < 0.04 ? 0.18 : Math.max(0.5, delta / (1 - Math.abs(max + min - 1) || 1));
    const color = `hsl(${Math.round(((hue * 60) + 360) % 360)} ${Math.round(Math.min(0.8, saturation) * 100)}% 46%)`;
    averageCache.set(bitmap, color);
    return color;
  }

  const parts = $derived.by((): Part[] => {
    const a = arm;
    const list: Part[] = [
      { box: { u: 16, v: 16, w: 8, h: 12, d: 4 }, x: 0, y: 4, z: 0, inflate: 0 },
      { box: { u: 40, v: 16, w: a, h: 12, d: 4 }, x: -(4 + a / 2), y: 4, z: 0, inflate: 0 },
      { box: { u: modern ? 32 : 40, v: modern ? 48 : 16, w: a, h: 12, d: 4 }, x: 4 + a / 2, y: 4, z: 0, inflate: 0 },
      { box: { u: 0, v: 0, w: 8, h: 8, d: 8 }, x: 0, y: -6, z: 0, inflate: 0 },
      { box: { u: 32, v: 0, w: 8, h: 8, d: 8 }, x: 0, y: -6, z: 0, inflate: 0.5 },
    ];
    if (modern) {
      list.push(
        { box: { u: 16, v: 32, w: 8, h: 12, d: 4 }, x: 0, y: 4, z: 0, inflate: 0.25 },
        { box: { u: 40, v: 32, w: a, h: 12, d: 4 }, x: -(4 + a / 2), y: 4, z: 0, inflate: 0.25 },
        { box: { u: 48, v: 48, w: a, h: 12, d: 4 }, x: 4 + a / 2, y: 4, z: 0, inflate: 0.25 },
      );
    }
    return list;
  });

  const paint = (face: Face, bitmap: ImageBitmap | null) => (canvas: HTMLCanvasElement) => {
    const context = canvas.getContext("2d");
    if (!context) return;
    context.clearRect(0, 0, canvas.width, canvas.height);
    if (!bitmap) return;
    context.drawImage(bitmap, face.sx, face.sy, face.sw, face.sh, 0, 0, face.sw, face.sh);
    if (face.shade === 1) return;
    context.globalCompositeOperation = "source-atop";
    context.fillStyle =
      face.shade < 1 ? `rgb(0 0 0 / ${(1 - face.shade).toFixed(3)})` : `rgb(255 255 255 / ${(face.shade - 1).toFixed(3)})`;
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.globalCompositeOperation = "source-over";
  };
</script>

<div class="bust" style:width="{size}px" style:height="{size}px">
  <div class="stage">
    <div class="model">
      {#each parts as part, index (index)}
        {@const head = part.box.u === 0 || part.box.u === 32 && part.box.v === 0}
        <div class="part" style:transform="translate3d({part.x * unit}px, {part.y * unit}px, {part.z * unit}px)">
          <div class="spin" class:head>
          {#each faces(part.box, part.inflate, unit) as face (face.key)}
            <canvas
              {@attach paint(face, image)}
              width={face.sw}
              height={face.sh}
              style:width="{face.width}px"
              style:height="{face.height}px"
              style:transform={face.transform}
            ></canvas>
          {/each}
          </div>
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .bust {
    position: relative;
    overflow: hidden;
    perspective: 900px;
      -webkit-mask-image: linear-gradient(to bottom, black 62%, transparent 96%);
      mask-image: linear-gradient(to bottom, black 62%, transparent 96%);
  }

  .stage {
    position: absolute;
    top: 57%;
    left: 50%;
    transform-style: preserve-3d;
    animation: breathe 4.2s ease-in-out infinite;
  }

  .model {
    transform-style: preserve-3d;
    transform: rotateX(-12deg) rotateY(-34deg);
  }

  .part,
  .spin {
    position: absolute;
    top: 0;
    left: 0;
    transform-style: preserve-3d;
  }

  .head {
    animation: look 7s ease-in-out infinite;
  }

  canvas {
    position: absolute;
    top: 0;
    left: 0;
    image-rendering: pixelated;
    backface-visibility: hidden;
  }

  @keyframes breathe {
    50% {
      transform: translateY(-1.5px);
    }
  }

  @keyframes look {
    0%,
    100% {
      rotate: y 0deg;
    }
    35% {
      rotate: y 14deg;
    }
    70% {
      rotate: y -10deg;
    }
  }
</style>
