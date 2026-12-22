<script lang="ts" module>
  export type MascotProp = "question" | "signal" | "box" | "globe" | "camera" | "sleep";

  interface GhastFaces {
    top: HTMLCanvasElement;
    front: HTMLCanvasElement;
    right: HTMLCanvasElement;
    tentacleFront: HTMLCanvasElement;
    tentacleSide: HTMLCanvasElement;
  }

  const faceCache = new WeakMap<ImageBitmap, GhastFaces>();

  function extractFace(image: ImageBitmap, sx: number, sy: number, sw: number, sh: number, shade: number): HTMLCanvasElement {
    const out = document.createElement("canvas");
    out.width = Math.max(1, Math.round(sw));
    out.height = Math.max(1, Math.round(sh));
    const ctx = out.getContext("2d");
    if (!ctx) return out;
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(image, sx, sy, sw, sh, 0, 0, out.width, out.height);
    if (shade < 1) {
      ctx.globalCompositeOperation = "source-atop";
      ctx.fillStyle = `rgb(0 0 0 / ${(1 - shade).toFixed(2)})`;
      ctx.fillRect(0, 0, out.width, out.height);
    }
    return out;
  }

  function facesFor(image: ImageBitmap): GhastFaces {
    let cached = faceCache.get(image);
    if (cached) return cached;
    const u = image.width / 64;
    cached = {
      top: extractFace(image, 16 * u, 0, 16 * u, 16 * u, 1),
      front: extractFace(image, 16 * u, 16 * u, 16 * u, 16 * u, 0.88),
      right: extractFace(image, 32 * u, 16 * u, 16 * u, 16 * u, 0.72),
      tentacleFront: extractFace(image, 2 * u, 2 * u, 2 * u, 8 * u, 0.85),
      tentacleSide: extractFace(image, 4 * u, 2 * u, 2 * u, 8 * u, 0.68),
    };
    faceCache.set(image, cached);
    return cached;
  }
</script>

<script lang="ts">
  import { gameTextures } from "../render/textures";

  let { prop = "question", size = 112 }: { prop?: MascotProp; size?: number } = $props();

  const happy = $derived(prop === "globe" || prop === "camera" || prop === "sleep");

  const TENTACLES = [
    { gx: 3.5, gz: 3.5, len: 6.5, phase: 0.0 },
    { gx: 8.0, gz: 3.5, len: 8.0, phase: 1.1 },
    { gx: 12.5, gz: 3.5, len: 6.0, phase: 2.3 },
    { gx: 3.5, gz: 8.0, len: 9.0, phase: 0.7 },
    { gx: 8.0, gz: 8.0, len: 10.5, phase: 1.9 },
    { gx: 12.5, gz: 8.0, len: 8.5, phase: 3.1 },
    { gx: 3.5, gz: 12.5, len: 7.5, phase: 1.4 },
    { gx: 8.0, gz: 12.5, len: 9.5, phase: 2.7 },
    { gx: 12.5, gz: 12.5, len: 7.0, phase: 0.4 },
  ];

  function animate(target: HTMLCanvasElement) {
    const preferHappy = happy;
    const width = size;
    const height = Math.round(size * 1.32);
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    target.width = Math.round(width * dpr);
    target.height = Math.round(height * dpr);

    let live = true;
    let inView = true;
    let frameId = 0;
    let cleanupListeners: (() => void) | null = null;
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    const names = preferHappy ? ["entity/ghast/happy_ghast", "entity/ghast/ghast"] : ["entity/ghast/ghast"];
    void gameTextures(names).then((loaded) => {
      if (!live) return;
      const image = loaded.find((item): item is ImageBitmap => item !== null);
      if (!image) return;
      const faces = facesFor(image);
      const ctx = target.getContext("2d");
      if (!ctx) return;

      const unit = width * 0.0245;
      const ix = unit * 0.866;
      const iy = unit * 0.45;
      const iz = unit * 0.96;
      const cx = width / 2;
      const baseTopY = height * 0.12;
      const baseGlowY = baseTopY + 16 * iy + 8 * iz;
      const glow = ctx.createRadialGradient(cx, baseGlowY, 2, cx, baseGlowY, width * 0.48);
      glow.addColorStop(0, "rgb(255 255 255 / 9%)");
      glow.addColorStop(0.55, "rgb(255 255 255 / 2.5%)");
      glow.addColorStop(1, "rgb(255 255 255 / 0%)");

      const topScale = (16 / faces.top.width) * dpr;
      const topHScale = (16 / faces.top.height) * dpr;
      const frontScale = (16 / faces.front.width) * dpr;
      const frontHScale = (16 / faces.front.height) * dpr;
      const rightScale = (16 / faces.right.width) * dpr;
      const rightHScale = (16 / faces.right.height) * dpr;
      const tw = 2.0 * ix;
      const twSide = tw * 0.85;
      const frontOffX = -16 * ix;
      const frontOffY = 16 * iy;
      const rightOffY = 32 * iy;

      const paintFace = (
        face: HTMLCanvasElement,
        a: number,
        b: number,
        c: number,
        d: number,
        x: number,
        y: number,
      ) => {
        ctx.setTransform(a, b, c, d, x * dpr, y * dpr);
        ctx.drawImage(face, 0, 0);
      };

      const shouldRun = () => !reduced && inView && document.visibilityState === "visible" && document.hasFocus();

      const draw = (now: number) => {
        frameId = 0;
        if (!live) return;
        const t = reduced ? 0 : now / 1000;
        const sinBob = Math.sin(t * 2.0);
        const bob = sinBob * (unit * 0.75);
        const topOriginY = baseTopY + bob;

        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, width, height);
        ctx.imageSmoothingEnabled = false;

        ctx.save();
        ctx.translate(0, bob);
        ctx.fillStyle = glow;
        ctx.fillRect(0, -bob, width, height);
        ctx.restore();

        const shadowScale = 1 - sinBob * 0.06;
        ctx.fillStyle = "rgb(0 0 0 / 30%)";
        ctx.beginPath();
        ctx.ellipse(cx, height - 8, width * 0.22 * shadowScale, 4, 0, 0, Math.PI * 2);
        ctx.fill();

        const tPhase = t * 2.4;
        const baseY = topOriginY + 15.2 * iz;
        for (let i = 0; i < TENTACLES.length; i += 1) {
          const tentacle = TENTACLES[i]!;
          const sway = Math.sin(tPhase + tentacle.phase) * 0.14;
          const tx = cx + (tentacle.gx - tentacle.gz) * ix;
          const ty = baseY + (tentacle.gx + tentacle.gz) * iy;
          const th = tentacle.len * iz;

          ctx.save();
          ctx.translate(tx, ty);
          ctx.rotate(sway);
          ctx.drawImage(faces.tentacleFront, -tw, 0, tw, th);
          ctx.drawImage(faces.tentacleSide, 0, 0, twSide, th);
          ctx.restore();
        }

        paintFace(faces.top, ix * topScale, iy * topScale, -ix * topHScale, iy * topHScale, cx, topOriginY);
        paintFace(faces.front, ix * frontScale, iy * frontScale, 0, iz * frontHScale, cx + frontOffX, topOriginY + frontOffY);
        paintFace(faces.right, ix * rightScale, -iy * rightScale, 0, iz * rightHScale, cx, topOriginY + rightOffY);

        if (shouldRun()) {
          frameId = requestAnimationFrame(draw);
        }
      };

      const kick = () => {
        if (shouldRun() && !frameId && live) {
          frameId = requestAnimationFrame(draw);
        }
      };
      const io = new IntersectionObserver(([entry]) => {
        inView = entry?.isIntersecting ?? true;
        if (inView) kick();
        else if (frameId) {
          cancelAnimationFrame(frameId);
          frameId = 0;
        }
      });
      io.observe(target);
      document.addEventListener("visibilitychange", kick);
      window.addEventListener("focus", kick);
      cleanupListeners = () => {
        io.disconnect();
        document.removeEventListener("visibilitychange", kick);
        window.removeEventListener("focus", kick);
      };
      frameId = requestAnimationFrame(draw);
    });

    return () => {
      live = false;
      cancelAnimationFrame(frameId);
      cleanupListeners?.();
    };
  }
</script>

<canvas
  {@attach animate}
  class="mascot"
  style:width="{size}px"
  style:height="{Math.round(size * 1.32)}px"
  aria-hidden="true"
></canvas>

<style>
  .mascot {
    display: block;
    image-rendering: pixelated;
  }
</style>
