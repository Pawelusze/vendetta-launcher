import type { Attachment } from "svelte/attachments";

interface Panel {
  node: HTMLElement;
  box: DOMRect | null;
  hover: number;
  radius: number;
  shade: number;
  track: boolean;
  aim: [number, number];
  aimTarget: [number, number];
  pointer: boolean;
  spot: number;
  spotTarget: number;
}

interface Layer {
  art: WebGLTexture;
  soft: WebGLTexture;
  aspect: number;
  exposure: number;
}

const MAX_PANELS = 12;
const MAX_RATIO = 2;
const FADE_MS = 520;
const LIGHT_STEP = 0.012;
const CACHED_LAYERS = 4;
const FOCUS_Y = 0.42;
const TARGET_LUMA = 0.2;
const DEFAULT_LIGHT: readonly [number, number] = [0.5, -0.87];
const GLINT_REST = 0.8;

function glide(panel: Panel, box: DOMRect, dtScale: number): boolean {
  const halfX = Math.max(box.width / 2, 1);
  const halfY = Math.max(box.height / 2, 1);
  if (!panel.pointer) {
    panel.aimTarget[0] = 0;
    panel.aimTarget[1] = halfY;
  }
  if (panel.aim[0] === 0 && panel.aim[1] === 0) {
    panel.aim[0] = panel.aimTarget[0];
    panel.aim[1] = panel.aimTarget[1];
  }
  const fromX = panel.aim[0] / halfX;
  const fromY = panel.aim[1] / halfY;
  const toX = panel.aimTarget[0] / halfX;
  const toY = panel.aimTarget[1] / halfY;
  const from = Math.atan2(fromY, fromX);
  let turn = Math.atan2(toY, toX) - from;
  turn = Math.atan2(Math.sin(turn), Math.cos(turn));
  const reach = Math.hypot(fromX, fromY);
  const reachTarget = Math.hypot(toX, toY);
  const baseRate = panel.pointer ? 0.21 : 0.096;
  const rate = 1 - Math.pow(1 - baseRate, dtScale);
  const angle = from + turn * rate;
  const radius = reach + (reachTarget - reach) * rate;
  panel.aim[0] = Math.cos(angle) * radius * halfX;
  panel.aim[1] = Math.sin(angle) * radius * halfY;
  const spotRate = 1 - Math.pow(1 - 0.144, dtScale);
  panel.spot += (panel.spotTarget - panel.spot) * spotRate;
  return Math.abs(turn) > 0.003 || Math.abs(reachTarget - reach) > 0.003 || Math.abs(panel.spot - panel.spotTarget) > 0.005;
}

const VERTEX = `
attribute vec2 corner;
void main() { gl_Position = vec4(corner, 0.0, 1.0); }`;

const FRAGMENT = `
precision highp float;
#define MAX ${MAX_PANELS}
#define HORIZON 0.64
uniform vec2 res;
uniform vec2 invRes;
uniform float ratio;
uniform float blend;
uniform sampler2D art0;
uniform sampler2D soft0;
uniform sampler2D art1;
uniform sampler2D soft1;
uniform float veil;
uniform vec3 fit0;
uniform vec3 fit1;
uniform vec2 exposure;
uniform vec2 light;
uniform int count;
uniform vec4 rects[MAX];
uniform float glow[MAX];
uniform float radii[MAX];
uniform float shades[MAX];
uniform vec3 spots[MAX];

vec2 place(vec2 px, vec3 fit) {
  vec2 uv = px * invRes - 0.5;
  return vec2(uv.x * fit.x + 0.5, uv.y * fit.y + 0.5 - fit.z);
}

vec3 backdrop(vec2 px, float frost) {
  vec2 b = place(px, fit1);
  vec3 second = mix(texture2D(art1, b).rgb, texture2D(soft1, b).rgb, frost) * exposure.y;
  if (blend >= 0.999) return second;
  vec2 a = place(px, fit0);
  vec3 first = mix(texture2D(art0, a).rgb, texture2D(soft0, a).rgb, frost) * exposure.x;
  return mix(first, second, blend);
}

float luma(vec3 c) { return dot(c, vec3(0.3, 0.59, 0.11)); }

vec3 sky(vec2 px, float frost, float y) {
  vec2 q = (px - res * vec2(0.5, 0.36)) * invRes.y * vec2(0.68, 1.0);
  float falloff = smoothstep(0.76, 0.1, length(q));
  vec3 color = backdrop(px, frost);
  return mix(vec3(luma(color)), color, 1.12) * falloff * falloff * 0.7 * smoothstep(0.02, 0.16, y);
}

vec3 stage(vec2 px, float frost) {
  float y = px.y * invRes.y;
  if (y < HORIZON - 0.015) return sky(px, frost, y);
  float below = max(y - HORIZON, 0.0);
  vec2 mirrored = vec2(px.x + sin(px.y * 0.42) * below * 12.0, (HORIZON - below * 1.5) * res.y);
  float reach = 1.0 - smoothstep(0.0, 0.3, below);
  float span = smoothstep(0.7, 0.05, abs(px.x * invRes.x - 0.5));
  vec3 wet = backdrop(mirrored, mix(0.25, 1.0, smoothstep(0.0, 0.15, below))) * span * reach * 0.36;
  if (y > HORIZON + 0.05) return wet;
  return mix(sky(px, frost, y), wet, smoothstep(HORIZON - 0.015, HORIZON + 0.05, y));
}

void main() {
  vec2 px = vec2(gl_FragCoord.x, res.y * ratio - gl_FragCoord.y) / ratio;
  vec3 color = stage(px, 0.4) * veil;
  vec2 lit = light;

  for (int i = 0; i < MAX; i++) {
    if (i >= count) break;
    float presence = glow[i];
    if (presence <= 0.003) continue;
    vec2 p = px - rects[i].xy;
    vec2 h = rects[i].zw;
    vec3 spot = spots[i];
    float margin = spot.z > 0.003 ? 14.0 : 1.0;
    vec2 ap = abs(p);
    vec2 over = ap - h;
    if (over.x > margin || over.y > margin) continue;

    bool capped = radii[i] <= 0.0;
    float r = capped ? min(h.x, h.y) : min(radii[i], min(h.x, h.y));
    vec2 q = over + r;
    vec2 m = max(q, 0.0);
    float corner = capped ? length(m) : pow(m.x * m.x * m.x + m.y * m.y * m.y, 1.0 / 3.0);
    float d = min(max(q.x, q.y), 0.0) + corner - r;
    if (d > margin) continue;

    // Analytical SDF gradient replaces 4 finite-difference box() calls per pixel.
    vec2 s = vec2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
    vec2 grad;
    if (m.x > 0.0 || m.y > 0.0) {
      grad = s * (capped ? m : m * m);
    } else {
      float t = smoothstep(-0.6, 0.6, q.x - q.y);
      grad = s * vec2(t, 1.0 - t);
    }
    vec2 n = normalize(grad + 0.0001);
    float toward = dot(n, lit);
    float upper = pow(max(toward, 0.0), 5.0);
    float lower = pow(max(-toward, 0.0), 5.0);

    float shade = shades[i];
    vec3 glass;
    if (shade < 1.0) {
      float bezel = min(16.0, r * 0.9);
      float rise = 1.0 - clamp(-d / bezel, 0.0, 1.0);
      float quartic = rise * rise * rise * rise;
      float height = pow(max(1.0 - quartic, 0.0), 0.25);
      float slope = rise * rise * rise / pow(max(1.0 - quartic, 0.004), 0.75);
      vec3 surface = normalize(vec3(n * slope, 1.0));
      vec3 ray = refract(vec3(0.0, 0.0, -1.0), surface, 1.0 / 1.5);
      vec2 shift = ray.xy / max(-ray.z, 0.12) * (bezel * height + 8.0);
      float travel = length(shift);
      if (travel > bezel * 2.2) shift *= bezel * 2.2 / travel;

      glass = vec3(
        stage(px + shift * 0.97, 0.94).r,
        stage(px + shift, 0.94).g,
        stage(px + shift * 1.03, 0.94).b
      ) * veil * 1.3 * shade;
      glass = mix(vec3(luma(glass)), glass, 0.3) * 0.7 + vec3(0.018);

      float sheen = smoothstep(h.y * 0.05, h.y * 0.95, -p.y);
      float core = smoothstep(1.2, 0.2, abs(d + 0.75));
      glass += (vec3(0.054) + sheen * 0.05) * 0.25;
      glass += core * (0.07 + 0.3 * upper + 0.12 * lower);
    } else {
      float inside = clamp(-d / max(min(h.x, h.y), 1.0), 0.0, 1.0);
      vec3 depth = stage(px - n * 4.0, 0.94) * veil * 0.12;
      float wall = 1.0 - smoothstep(0.0, 0.5, inside);
      depth *= 1.0 - wall * (0.5 + 0.45 * upper);
      float lip = smoothstep(2.2, 0.0, abs(d + 0.8));
      if (spot.z <= 0.003) {
        glass = depth + vec3(0.7, 0.72, 0.78) * lip * (0.07 + 0.62 * lower) + vec3(0.6, 0.62, 0.68) * lip * upper * 0.06;
      } else {
        glass = depth + vec3(0.7, 0.72, 0.78) * lip * 0.07;
        vec2 qn = p / h;
        vec2 a = spot.xy / h;
        float reach = clamp(length(a), 0.0, 1.0);
        float facing = max(dot(normalize(qn + 0.0001), normalize(a + 0.0001)), 0.0);
        float glint = pow(facing, mix(10.0, 3.0, reach)) * spot.z * (0.55 + 0.45 * reach);
        float band = smoothstep(3.5, 0.0, abs(d + 1.4));
        float bloom = exp(-dot(p - spot.xy, p - spot.xy) / (2.0 * 34.0 * 34.0)) * spot.z;
        glass += vec3(1.0, 0.98, 0.96) * band * glint * 0.8 + vec3(0.88, 0.9, 0.95) * bloom * 0.07;
      }
    }

    color = mix(color, glass, smoothstep(0.7, -0.7, d) * presence);
    if (spot.z > 0.003 && d > -0.7) {
      vec2 qn = p / h;
      float facing = max(dot(normalize(qn + 0.0001), normalize(spot.xy / h + 0.0001)), 0.0);
      float halo = exp(-max(d, 0.0) / 2.5) * smoothstep(-0.7, 0.7, d);
      color += vec3(0.85, 0.88, 0.95) * halo * pow(facing, 6.0) * spot.z * presence * 0.22;
    }
  }

  float noise = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
  gl_FragColor = vec4(color + (noise - 0.5) / 255.0, 1.0);
}`;

function meanLuma(data: Uint8ClampedArray): number {
  let total = 0;
  for (let index = 0; index < data.length; index += 4) {
    total += 0.3 * (data[index] ?? 0) + 0.59 * (data[index + 1] ?? 0) + 0.11 * (data[index + 2] ?? 0);
  }
  return Math.max(0.01, total / (data.length / 4) / 255);
}

const UNIFORMS = [
  "res", "invRes", "ratio", "blend", "art0", "soft0", "art1", "soft1", "veil", "fit0", "fit1",
  "exposure", "light", "count", "rects", "glow", "radii", "shades", "spots",
] as const;

type Uniforms = Record<(typeof UNIFORMS)[number], WebGLUniformLocation | null>;

class GlassRenderer {
  private gl: WebGLRenderingContext | null = null;
  private u: Uniforms | null = null;
  private readonly panels = new Set<Panel>();
  private sortedPanels: Panel[] = [];
  private panelsDirty = true;
  private readonly cache = new Map<string, Promise<Layer | null>>();
  private readonly prefetched = new Map<string, Promise<HTMLImageElement | null>>();
  private readonly rects = new Float32Array(MAX_PANELS * 4);
  private readonly glow = new Float32Array(MAX_PANELS);
  private readonly radii = new Float32Array(MAX_PANELS);
  private readonly shades = new Float32Array(MAX_PANELS);
  private readonly spots = new Float32Array(MAX_PANELS * 3);
  private previous: Layer | null = null;
  private current: Layer | null = null;
  private boundPrevious: Layer | null = null;
  private boundCurrent: Layer | null = null;
  private readonly evicted = new Set<Layer>();
  private fadeStart = -Infinity;
  private veil = 1;
  private settle!: () => void;
  readonly settled = new Promise<void>((resolve) => (this.settle = resolve));
  private frameId = 0;
  private lastFrame = 0;
  private layoutUntil = 0;
  private animateUntil = 0;
  private rectsDirty = true;
  private readonly light: [number, number] = [DEFAULT_LIGHT[0], DEFAULT_LIGHT[1]];
  private width = 1;
  private height = 1;
  private ratio = 1;
  private tinyCanvas: HTMLCanvasElement | null = null;
  private lumaCanvas: HTMLCanvasElement | null = null;
  private paused = false;

  attach(canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl", { alpha: false, antialias: false });
    if (!gl) {
      this.settle();
      return;
    }
    this.gl = gl;
    const program = this.link(gl);
    gl.useProgram(program);
    const u = Object.fromEntries(UNIFORMS.map((name) => [name, gl.getUniformLocation(program, name)])) as Uniforms;
    this.u = u;
    gl.uniform1i(u.art0, 0);
    gl.uniform1i(u.soft0, 1);
    gl.uniform1i(u.art1, 2);
    gl.uniform1i(u.soft1, 3);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const corner = gl.getAttribLocation(program, "corner");
    gl.enableVertexAttribArray(corner);
    gl.vertexAttribPointer(corner, 2, gl.FLOAT, false, 0, 0);
    document.addEventListener("visibilitychange", this.onVisibility);
    this.resize();
  }

  private readonly onVisibility = () => {
    if (document.visibilityState === "visible" && this.paused) {
      this.paused = false;
      this.schedule();
    }
  };

  prefetch(url: string) {
    if (this.cache.has(url) || this.prefetched.has(url)) return;
    const image = new Image();
    image.decoding = "async";
    image.src = url;
    this.prefetched.set(
      url,
      image.decode().then(
        () => image,
        () => null,
      ),
    );
  }

  resize() {
    const gl = this.gl;
    if (!gl) return;
    const canvas = gl.canvas as HTMLCanvasElement;
    this.width = window.innerWidth;
    this.height = window.innerHeight;
    this.ratio = Math.min(MAX_RATIO, window.devicePixelRatio);
    canvas.width = Math.round(this.width * this.ratio);
    canvas.height = Math.round(this.height * this.ratio);
    gl.viewport(0, 0, canvas.width, canvas.height);
    this.touch(120);
  }

  async setArt(url: string) {
    const layer = await this.load(url);
    if (!layer || layer === this.current) return;
    const oldPrevious = this.previous;
    this.previous = this.current ?? layer;
    this.current = layer;
    if (oldPrevious) this.releaseIfEvicted(oldPrevious);
    this.fadeStart = this.previous === this.current ? -Infinity : performance.now();
    this.settle();
    this.animate(FADE_MS + 40);
  }

  setVeil(value: number) {
    this.veil = value;
    this.animate(60);
  }

  register(panel: Panel) {
    this.panels.add(panel);
    this.panelsDirty = true;
    this.touch(420);
  }

  unregister(panel: Panel) {
    this.panels.delete(panel);
    this.panelsDirty = true;
    this.touch(420);
  }

  markPanelsDirty() {
    this.panelsDirty = true;
  }

  point(x: number, y: number) {
    if (this.panels.size === 0) return;
    const nx = DEFAULT_LIGHT[0] + (x / this.width - 0.5) * 0.5;
    const ny = DEFAULT_LIGHT[1] + (y / this.height - 0.5) * 0.5;
    if (Math.hypot(nx - this.light[0], ny - this.light[1]) < LIGHT_STEP) return;
    this.light[0] = nx;
    this.light[1] = ny;
    this.schedule();
  }

  nudge() {
    this.schedule();
  }

  touch(ms: number) {
    this.rectsDirty = true;
    const until = performance.now() + ms;
    this.layoutUntil = Math.max(this.layoutUntil, until);
    this.animateUntil = Math.max(this.animateUntil, until);
    this.schedule();
  }

  animate(ms: number) {
    this.animateUntil = Math.max(this.animateUntil, performance.now() + ms);
    this.schedule();
  }

  flush() {
    if (!this.gl || !this.u || !this.current || !this.previous) return;
    if (this.frameId) {
      cancelAnimationFrame(this.frameId);
      this.frameId = 0;
    }
    this.frame(performance.now());
  }

  private load(url: string): Promise<Layer | null> {
    const pending =
      this.cache.get(url) ??
      this.decode(url).catch(() => {
        this.cache.delete(url);
        return null;
      });
    this.cache.delete(url);
    this.cache.set(url, pending);
    this.trimCache();
    return pending;
  }

  private releaseIfEvicted(layer: Layer) {
    if (!this.evicted.has(layer) || layer === this.current || layer === this.previous) return;
    this.evicted.delete(layer);
    if (this.boundCurrent === layer) this.boundCurrent = null;
    if (this.boundPrevious === layer) this.boundPrevious = null;
    this.gl?.deleteTexture(layer.art);
    this.gl?.deleteTexture(layer.soft);
  }

  private trimCache() {
    for (const [url, pending] of this.cache) {
      if (this.cache.size <= CACHED_LAYERS) return;
      this.cache.delete(url);
      void pending.then((layer) => {
        if (!layer) return;
        this.evicted.add(layer);
        this.releaseIfEvicted(layer);
      });
    }
  }

  private async decode(url: string): Promise<Layer | null> {
    const gl = this.gl;
    if (!gl) return null;
    let image: HTMLImageElement | null = null;
    const prefetched = this.prefetched.get(url);
    if (prefetched) {
      this.prefetched.delete(url);
      image = await prefetched;
    }
    if (!image) {
      image = new Image();
      image.decoding = "async";
      image.src = url;
      await image.decode();
    }

    const tinyWidth = 96;
    const tinyHeight = Math.max(1, Math.round((tinyWidth * image.naturalHeight) / image.naturalWidth));
    const tinyCanvas = (this.tinyCanvas ??= document.createElement("canvas"));
    tinyCanvas.width = tinyWidth;
    tinyCanvas.height = tinyHeight;
    const tinyContext = tinyCanvas.getContext("2d");
    if (!tinyContext) return null;
    tinyContext.imageSmoothingQuality = "medium";
    tinyContext.drawImage(image, 0, 0, tinyWidth, tinyHeight);

    const lumaWidth = 32;
    const lumaHeight = Math.max(1, Math.round((lumaWidth * image.naturalHeight) / image.naturalWidth));
    const lumaCanvas = (this.lumaCanvas ??= document.createElement("canvas"));
    lumaCanvas.width = lumaWidth;
    lumaCanvas.height = lumaHeight;
    const lumaContext = lumaCanvas.getContext("2d", { willReadFrequently: true });
    if (!lumaContext) return null;
    lumaContext.drawImage(tinyCanvas, 0, 0, lumaWidth, lumaHeight);
    const pixels = lumaContext.getImageData(0, 0, lumaWidth, lumaHeight).data;

    return {
      art: this.texture(gl, image),
      soft: this.texture(gl, tinyCanvas),
      aspect: image.naturalWidth / image.naturalHeight,
      exposure: Math.min(1, TARGET_LUMA / meanLuma(pixels)),
    };
  }

  private texture(gl: WebGLRenderingContext, source: TexImageSource): WebGLTexture {
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    // RGBA avoids CPU RGB->RGBA swizzling inside ANGLE/Metal on macOS.
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return texture;
  }

  private schedule() {
    if (document.visibilityState === "hidden") {
      this.paused = true;
      return;
    }
    if (!this.frameId) this.frameId = requestAnimationFrame(this.frame);
  }

  private setFit(gl: WebGLRenderingContext, location: WebGLUniformLocation | null, layer: Layer) {
    const view = this.width / this.height;
    const x = view > layer.aspect ? 1 : view / layer.aspect;
    const y = view > layer.aspect ? layer.aspect / view : 1;
    gl.uniform3f(location, x, y, (0.5 - FOCUS_Y) * (1 - y));
  }

  private readonly frame = (now: number) => {
    this.frameId = 0;
    const gl = this.gl;
    const u = this.u;
    if (!gl || !u || !this.current || !this.previous) return;
    if (document.visibilityState === "hidden") {
      this.paused = true;
      this.lastFrame = 0;
      return;
    }

    const dt = this.lastFrame > 0 ? Math.min(50, Math.max(4, now - this.lastFrame)) : 16.667;
    this.lastFrame = now;
    const dtScale = dt / 16.667;
    const hoverRate = 1 - Math.pow(1 - 0.22, dtScale);

    const layoutMoving = now < this.layoutUntil;
    let moving = now < this.animateUntil;
    const progress = Math.min(1, (now - this.fadeStart) / FADE_MS);
    const blend = progress * progress * (3 - 2 * progress);
    if (progress < 1) {
      moving = true;
    } else if (this.previous !== this.current) {
      const oldPrevious = this.previous;
      this.previous = this.current;
      this.releaseIfEvicted(oldPrevious);
    }

    const remeasure = this.rectsDirty || layoutMoving;
    this.rectsDirty = false;

    if (this.panelsDirty) {
      this.sortedPanels = [...this.panels].sort((first, second) => second.radius - first.radius);
      this.panelsDirty = false;
    }

    let count = 0;
    for (const panel of this.sortedPanels) {
      if (count >= MAX_PANELS) break;
      if (remeasure || !panel.box) panel.box = panel.node.getBoundingClientRect();
      const box = panel.box;
      if (box.width <= 0 || box.height <= 0) continue;

      panel.hover += (1 - panel.hover) * hoverRate;
      if (1 - panel.hover > 0.01) moving = true;
      const grow = panel.hover * 1.5;
      const offset = count * 4;
      this.rects[offset] = box.x + box.width / 2;
      this.rects[offset + 1] = box.y + box.height / 2;
      this.rects[offset + 2] = box.width / 2 + grow;
      this.rects[offset + 3] = box.height / 2 + grow;
      this.glow[count] = panel.hover;
      this.radii[count] = panel.radius;
      this.shades[count] = panel.shade;
      if (panel.track && glide(panel, box, dtScale)) moving = true;
      this.spots[count * 3] = panel.aim[0];
      this.spots[count * 3 + 1] = panel.aim[1];
      this.spots[count * 3 + 2] = panel.spot;
      count += 1;
    }

    const lightLen = Math.hypot(this.light[0], this.light[1]) || 1;
    gl.uniform2f(u.res, this.width, this.height);
    gl.uniform2f(u.invRes, 1 / this.width, 1 / this.height);
    gl.uniform1f(u.ratio, this.ratio);
    gl.uniform1f(u.blend, blend);
    this.setFit(gl, u.fit0, this.previous);
    this.setFit(gl, u.fit1, this.current);
    gl.uniform2f(u.exposure, this.previous.exposure, this.current.exposure);
    gl.uniform2f(u.light, this.light[0] / lightLen, this.light[1] / lightLen);
    gl.uniform1f(u.veil, this.veil);
    gl.uniform1i(u.count, count);

    if (count > 0) {
      gl.uniform4fv(u.rects, this.rects);
      gl.uniform1fv(u.glow, this.glow);
      gl.uniform1fv(u.radii, this.radii);
      gl.uniform1fv(u.shades, this.shades);
      gl.uniform3fv(u.spots, this.spots);
    }

    if (this.boundPrevious !== this.previous) {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.previous.art);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, this.previous.soft);
      this.boundPrevious = this.previous;
    }
    if (this.boundCurrent !== this.current) {
      gl.activeTexture(gl.TEXTURE2);
      gl.bindTexture(gl.TEXTURE_2D, this.current.art);
      gl.activeTexture(gl.TEXTURE3);
      gl.bindTexture(gl.TEXTURE_2D, this.current.soft);
      this.boundCurrent = this.current;
    }

    gl.drawArrays(gl.TRIANGLES, 0, 3);
    if (moving) this.schedule();
    else this.lastFrame = 0;
  };

  private link(gl: WebGLRenderingContext): WebGLProgram {
    const program = gl.createProgram();
    const shaders: WebGLShader[] = [];
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
      const shader = gl.createShader(type);
      if (!shader) throw new Error("shader allocation failed");
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      shaders.push(shader);
    }
    gl.linkProgram(program);
    for (const shader of shaders) gl.deleteShader(shader);
    return program;
  }
}

export const glassRenderer = new GlassRenderer();

interface GlassOptions {
  radius: number;
  shade: number;
  track?: boolean;
}

export const glass =
  ({ radius, shade, track = false }: GlassOptions): Attachment<HTMLElement> =>
  (node) => {
    const panel: Panel = {
      node,
      box: null,
      hover: 0,
      radius,
      shade,
      track,
      aim: [0, 0],
      aimTarget: [0, 0],
      pointer: false,
      spot: track ? GLINT_REST : 0,
      spotTarget: track ? GLINT_REST : 0,
    };
    const follow = (event: PointerEvent) => {
      const box = (panel.box ??= node.getBoundingClientRect());
      panel.aimTarget[0] = event.clientX - (box.left + box.width / 2);
      panel.aimTarget[1] = event.clientY - (box.top + box.height / 2);
      panel.pointer = true;
      panel.spotTarget = 1;
      glassRenderer.nudge();
    };
    const leave = () => {
      panel.pointer = false;
      panel.spotTarget = GLINT_REST;
      glassRenderer.nudge();
    };
    if (track) {
      node.addEventListener("pointermove", follow);
      node.addEventListener("pointerenter", follow);
      node.addEventListener("pointerleave", leave);
    }
    const observer = new ResizeObserver(() => {
      const style = getComputedStyle(node);
      const css = parseFloat(style.borderTopLeftRadius) || 0;
      const half = Math.min(node.offsetWidth, node.offsetHeight) / 2;
      if (css > 0) {
        const nextRadius = css >= half || style.getPropertyValue("corner-shape").trim() === "round" ? 0 : css;
        if (nextRadius !== panel.radius) {
          panel.radius = nextRadius;
          glassRenderer.markPanelsDirty();
        }
      }
      panel.box = null;
      glassRenderer.touch(160);
    });
    observer.observe(node);
    glassRenderer.register(panel);

    return () => {
      observer.disconnect();
      node.removeEventListener("pointermove", follow);
      node.removeEventListener("pointerenter", follow);
      node.removeEventListener("pointerleave", leave);
      glassRenderer.unregister(panel);
    };
  };
