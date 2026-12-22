import type { BlockDef } from "./blocks";
import { gameTextures, loadBlock, loadSkin, releaseBlock, type BlockFaces, type Skin } from "./textures";

type Matrix = Float32Array;
type Vec3 = readonly [number, number, number];

interface FaceTextures {
  top: WebGLTexture;
  front: WebGLTexture;
  right: WebGLTexture;
  status: WebGLTexture | null;
  sign: WebGLTexture | null;
  signEdge: WebGLTexture | null;
  signSide: "front" | "right" | null;
}

interface PlayerModel {
  key: string;
  buffer: WebGLBuffer;
  texture: WebGLTexture;
  parts: Record<PartName, { first: number; count: number }>;
  armWidth: number;
}

interface PlayerPose {
  anchor: Matrix;
  parts: [PartName, Matrix][];
}

type PartName = "head" | "body" | "armRight" | "armLeft" | "legRight" | "legLeft";

interface SceneOptions {
  size: number;
  floor: number;
}

const TILT = (27 * Math.PI) / 180;
const SPIN = (-42 * Math.PI) / 180;
const CUBE_HALF_HEIGHT = 0.5 * (Math.cos(TILT) + Math.sin(TILT) * (Math.sin(-SPIN) + Math.cos(SPIN)));
const FLOATS_PER_VERTEX = 6;
const SHADOW_SPREAD = 0.82;
const HOP_MS = 340;
const HOP_HEIGHT = 0.42;
const DEGREE = Math.PI / 180;
const CRACK_STAGES = 10;
const RESTING_FRAME_MS = 33;
const SETTLED = 0.001;
const MIRROR_SCALE = 0.55;
const MIRROR_BLUR = 0.075;
const STATUS_HALF_WIDTH = 0.115;
const STATUS_DEPTH = 0.14;
const STATUS_FIRST = 24;
const STATUS_SIDES = 12;
const SIGN_HALF_WIDTH = 0.45;
const SIGN_BOTTOM = -0.185;
const SIGN_TOP = 0.265;
const SIGN_DEPTH = 0.095;
const SIGN_FRONT_FACE = 42;
const SIGN_FRONT_EDGES = 48;
const SIGN_RIGHT_FACE = 60;
const SIGN_RIGHT_EDGES = 66;
const BODY_YAW = 24 * DEGREE;
const HEAD_YAW = 8 * DEGREE;
const UNIFORMS = ["matrix", "dim", "shadow", "reflection", "ramp", "bevel", "ghost", "mirrorRange", "crack"] as const;

type Uniforms = Record<(typeof UNIFORMS)[number], WebGLUniformLocation | null>;

const VERTEX = `
attribute vec3 position;
attribute vec2 uv;
attribute float shade;
uniform mat4 matrix;
varying vec2 vUv;
varying float vShade;
varying float vHeight;
void main() {
  vUv = uv;
  vShade = shade;
  vHeight = position.y;
  gl_Position = matrix * vec4(position, 1.0);
}`;

const FRAGMENT = `
precision mediump float;
uniform sampler2D image;
uniform float dim;
uniform bool shadow;
uniform float reflection;
uniform vec3 ramp;
uniform float bevel;
uniform float ghost;
uniform vec2 mirrorRange;
uniform float crack;
varying vec2 vUv;
varying float vShade;
varying float vHeight;
void main() {
  if (shadow) {
    float fade = 1.0 - smoothstep(0.12, 0.5, length(vUv - 0.5));
    gl_FragColor = vec4(0.0, 0.0, 0.0, 0.13 * fade * dim);
    return;
  }
  if (ghost > 0.0) {
    float edge = min(min(vUv.x, 1.0 - vUv.x), min(vUv.y, 1.0 - vUv.y));
    float line = 1.0 - smoothstep(0.012, 0.03, edge);
    vec2 middle = abs(vUv - 0.5);
    float bar = max(
      (1.0 - smoothstep(0.016, 0.03, middle.x)) * (1.0 - smoothstep(0.16, 0.175, middle.y)),
      (1.0 - smoothstep(0.016, 0.03, middle.y)) * (1.0 - smoothstep(0.16, 0.175, middle.x))
    );
    float front = 1.0 - step(0.01, abs(vShade - 0.8));
    float strength = (0.035 + line * 0.42 + bar * front * 0.7) * vShade * ghost * dim;
    if (reflection > 0.0) strength *= reflection * pow(clamp(0.5 - vHeight, 0.0, 1.0), 1.5);
    strength = min(strength, 1.0);
    gl_FragColor = vec4(vec3(0.96) * strength, strength);
    return;
  }
  vec4 color = texture2D(image, vUv);
  if (crack > 0.0) {
    if (color.a < 0.1) discard;
    gl_FragColor = vec4(0.0, 0.0, 0.0, 0.64 * dim);
    return;
  }
  if (color.a < 0.5) discard;
  if (reflection > 0.0) {
    float near = clamp(mirrorRange.x - vHeight * mirrorRange.y, 0.0, 1.0);
    gl_FragColor = vec4(color.rgb * vShade * dim, max(near, 0.004));
    return;
  }
  float lift = mix(ramp.z, 1.0, smoothstep(0.0, 1.0, (vHeight - ramp.x) / ramp.y));
  float rim = min(min(vUv.x, 1.0 - vUv.x), min(vUv.y, 1.0 - vUv.y));
  float polish = 1.0 + bevel * (1.0 - smoothstep(0.0, 0.045, rim));
  gl_FragColor = vec4(color.rgb * vShade * lift * polish * dim, 1.0);
}`;

const MIRROR_VERTEX = `
attribute vec2 corner;
varying vec2 vUv;
void main() {
  vUv = corner * 0.5 + 0.5;
  gl_Position = vec4(corner, 0.0, 1.0);
}`;

const MIRROR_FRAGMENT = `
precision mediump float;
uniform sampler2D mirror;
uniform vec2 texel;
uniform float spread;
varying vec2 vUv;
vec4 tapAt(vec2 o, vec2 scale) {
  vec4 t = texture2D(mirror, vUv + o * scale);
  float s = pow(t.a, 1.1);
  return vec4(t.rgb * s, s);
}
void main() {
  float near = texture2D(mirror, vUv).a;
  float radius = mix(spread, 0.5, smoothstep(0.0, 0.9, near));
  vec2 scale = vec2(radius, radius * 1.5) * texel;
  vec4 acc = vec4(0.0);
  acc += tapAt(vec2( 0.2041,  0.0000), scale);
  acc += tapAt(vec2(-0.2607,  0.2388), scale);
  acc += tapAt(vec2( 0.0398, -0.4547), scale);
  acc += tapAt(vec2( 0.3545,  0.4074), scale);
  acc += tapAt(vec2(-0.6104, -0.0493), scale);
  acc += tapAt(vec2( 0.4557, -0.5008), scale);
  acc += tapAt(vec2( 0.0972,  0.7295), scale);
  acc += tapAt(vec2(-0.6317, -0.4754), scale);
  acc += tapAt(vec2( 0.8404, -0.0468), scale);
  acc += tapAt(vec2(-0.5621,  0.6927), scale);
  acc += tapAt(vec2(-0.0890, -0.9310), scale);
  acc += tapAt(vec2( 0.7798,  0.5913), scale);
  gl_FragColor = acc / 12.0 * 0.27;
}`;

const BLIT_FRAGMENT = `
precision mediump float;
uniform sampler2D mirror;
varying vec2 vUv;
void main() {
  gl_FragColor = texture2D(mirror, vUv);
}`;

const identity = (): Matrix => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);

function setIdentity(out: Matrix): Matrix {
  out.fill(0);
  out[0] = 1;
  out[5] = 1;
  out[10] = 1;
  out[15] = 1;
  return out;
}

function mulInto(out: Matrix, a: Matrix, b: Matrix): Matrix {
  for (let column = 0; column < 4; column += 1) {
    const b0 = b[column * 4] ?? 0;
    const b1 = b[column * 4 + 1] ?? 0;
    const b2 = b[column * 4 + 2] ?? 0;
    const b3 = b[column * 4 + 3] ?? 0;
    for (let row = 0; row < 4; row += 1) {
      out[column * 4 + row] =
        (a[row] ?? 0) * b0 +
        (a[4 + row] ?? 0) * b1 +
        (a[8 + row] ?? 0) * b2 +
        (a[12 + row] ?? 0) * b3;
    }
  }
  return out;
}

function multiply(a: Matrix, b: Matrix): Matrix {
  return mulInto(new Float32Array(16), a, b);
}

function setTranslate(out: Matrix, x: number, y: number, z: number): Matrix {
  setIdentity(out);
  out[12] = x;
  out[13] = y;
  out[14] = z;
  return out;
}

function setScale(out: Matrix, value: number): Matrix {
  setIdentity(out);
  out[0] = value;
  out[5] = value;
  out[10] = value;
  return out;
}

function setRotateX(out: Matrix, angle: number): Matrix {
  setIdentity(out);
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  out[5] = c;
  out[6] = s;
  out[9] = -s;
  out[10] = c;
  return out;
}

function setRotateY(out: Matrix, angle: number): Matrix {
  setIdentity(out);
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  out[0] = c;
  out[2] = -s;
  out[8] = s;
  out[10] = c;
  return out;
}

const FLIP_Y_DOWN: Matrix = (() => {
  const m = identity();
  m[5] = -1;
  m[13] = -1;
  return m;
})();

const PLAYER_SHADOW_OFFSET: Matrix = (() => {
  const m = identity();
  m[0] = 0.48;
  m[5] = 0.48;
  m[10] = 0.48;
  m[13] = 0.742;
  return m;
})();

const VIEW = multiply(setRotateX(identity(), TILT), setRotateY(identity(), SPIN));

function pushQuad(
  target: number[],
  corners: readonly [Vec3, Vec3, Vec3, Vec3],
  uv: readonly [number, number, number, number],
  shade: number,
) {
  const [u0, v0, u1, v1] = uv;
  const uvs: [number, number][] = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
  for (const index of [0, 1, 2, 0, 2, 3]) {
    target.push(...(corners[index] as Vec3), ...(uvs[index] as [number, number]), shade);
  }
}

function cubeGeometry(): Float32Array {
  const data: number[] = [];
  const h = 0.5;
  const s = SHADOW_SPREAD;
  pushQuad(data, [[-s, -h, -s], [s, -h, -s], [s, -h, s], [-s, -h, s]], [0, 0, 1, 1], 1);
  pushQuad(data, [[-h, h, -h], [h, h, -h], [h, h, h], [-h, h, h]], [0, 0, 1, 1], 1);
  pushQuad(data, [[-h, h, h], [h, h, h], [h, -h, h], [-h, -h, h]], [0, 0, 1, 1], 0.8);
  pushQuad(data, [[h, h, h], [h, h, -h], [h, -h, -h], [h, -h, h]], [0, 0, 1, 1], 0.6);
  const w = STATUS_HALF_WIDTH;
  const out = h + STATUS_DEPTH;
  pushQuad(data, [[h, w, -w], [out, w, -w], [out, w, w], [h, w, w]], [0, 0, 1, 1], 1);
  pushQuad(data, [[h, w, w], [out, w, w], [out, -w, w], [h, -w, w]], [0, 0, 1, 1], 0.8);
  pushQuad(data, [[out, w, w], [out, w, -w], [out, -w, -w], [out, -w, w]], [0, 0, 1, 1], 0.6);

  const sw = SIGN_HALF_WIDTH;
  const sy0 = SIGN_BOTTOM;
  const sy1 = SIGN_TOP;
  const sout = h + SIGN_DEPTH;
  pushQuad(data, [[-sw, sy1, sout], [sw, sy1, sout], [sw, sy0, sout], [-sw, sy0, sout]], [0, 0, 1, 1], 0.8);
  pushQuad(data, [[-sw, sy1, h], [sw, sy1, h], [sw, sy1, sout], [-sw, sy1, sout]], [0, 0, 1, 0.16], 1);
  pushQuad(data, [[sw, sy1, sout], [sw, sy1, h], [sw, sy0, h], [sw, sy0, sout]], [0, 0, 0.16, 0.5], 0.6);

  pushQuad(data, [[sout, sy1, sw], [sout, sy1, -sw], [sout, sy0, -sw], [sout, sy0, sw]], [0, 0, 1, 1], 0.6);
  pushQuad(data, [[h, sy1, -sw], [sout, sy1, -sw], [sout, sy1, sw], [h, sy1, sw]], [0, 0, 0.16, 1], 1);
  pushQuad(data, [[h, sy1, sw], [sout, sy1, sw], [sout, sy0, sw], [h, sy0, sw]], [0, 0, 0.16, 0.5], 0.8);

  return new Float32Array(data);
}

interface BoxSpec {
  origin: Vec3;
  size: Vec3;
  uv: readonly [number, number];
  inflate?: number;
  mirror?: boolean;
}

function pushBox(target: number[], box: BoxSpec, textureHeight: number) {
  const [w, h, d] = box.size;
  const [u, v] = box.uv;
  const inflate = box.inflate ?? 0;
  const x0 = box.origin[0] - inflate;
  const x1 = box.origin[0] + w + inflate;
  const y0 = box.origin[1] - inflate;
  const y1 = box.origin[1] + h + inflate;
  const z0 = box.origin[2] - inflate;
  const z1 = box.origin[2] + d + inflate;

  const rect = (left: number, top: number, width: number, height: number) => {
    const start = (box.mirror ? left + width : left) / 64;
    const end = (box.mirror ? left : left + width) / 64;
    return [start, top / textureHeight, end, (top + height) / textureHeight] as const;
  };
  const leftStrip = box.mirror ? u + d + w : u;
  const rightStrip = box.mirror ? u : u + d + w;

  pushQuad(target, [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]], rect(u + d, v + d, w, h), 0.84);
  pushQuad(target, [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]], rect(u + 2 * d + w, v + d, w, h), 0.7);
  pushQuad(target, [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]], rect(leftStrip, v + d, d, h), 0.7);
  pushQuad(target, [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]], rect(rightStrip, v + d, d, h), 0.62);
  pushQuad(target, [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], rect(u + d, v, w, d), 1);
  pushQuad(target, [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]], rect(u + d + w, v, w, d), 0.5);
}

function playerGeometry(slim: boolean, textureHeight: number) {
  const modern = textureHeight === 64;
  const armWidth = slim ? 3 : 4;
  const data: number[] = [];
  const parts = {} as PlayerModel["parts"];

  const part = (name: PartName, boxes: BoxSpec[]) => {
    const first = data.length / FLOATS_PER_VERTEX;
    for (const box of boxes) pushBox(data, box, textureHeight);
    parts[name] = { first, count: data.length / FLOATS_PER_VERTEX - first };
  };
  const overlay = (box: BoxSpec, uv: readonly [number, number], inflate: number): BoxSpec[] =>
    modern ? [{ ...box, uv, inflate }] : [];

  const head: BoxSpec = { origin: [-4, 24, -4], size: [8, 8, 8], uv: [0, 0] };
  part("head", [head, ...overlay(head, [32, 0], 0.5)]);

  const body: BoxSpec = { origin: [-4, 12, -2], size: [8, 12, 4], uv: [16, 16] };
  part("body", [body, ...overlay(body, [16, 32], 0.25)]);

  const armRight: BoxSpec = { origin: [-4 - armWidth, 12, -2], size: [armWidth, 12, 4], uv: [40, 16] };
  part("armRight", [armRight, ...overlay(armRight, [40, 32], 0.25)]);

  const armLeftOrigin: Vec3 = [4, 12, -2];
  part(
    "armLeft",
    modern
      ? [
          { origin: armLeftOrigin, size: [armWidth, 12, 4], uv: [32, 48] },
          { origin: armLeftOrigin, size: [armWidth, 12, 4], uv: [48, 48], inflate: 0.25 },
        ]
      : [{ origin: armLeftOrigin, size: [armWidth, 12, 4], uv: [40, 16], mirror: true }],
  );

  const legRight: BoxSpec = { origin: [-4, 0, -2], size: [4, 12, 4], uv: [0, 16] };
  part("legRight", [legRight, ...overlay(legRight, [0, 32], 0.25)]);

  const legLeftOrigin: Vec3 = [0, 0, -2];
  part(
    "legLeft",
    modern
      ? [
          { origin: legLeftOrigin, size: [4, 12, 4], uv: [16, 48] },
          { origin: legLeftOrigin, size: [4, 12, 4], uv: [0, 48], inflate: 0.25 },
        ]
      : [{ origin: legLeftOrigin, size: [4, 12, 4], uv: [0, 16], mirror: true }],
  );

  return { data: new Float32Array(data), parts, armWidth };
}

export function placement(offset: number) {
  const distance = Math.abs(offset);
  const shift =
    distance < 1 ? distance * 1.62 : 1.62 + (distance - 1) * 1.08;
  const size = distance < 1 ? 1 - 0.42 * distance : Math.max(0.38, 0.58 - (distance - 1) * 0.1);
  const vanish = Math.max(0, Math.min(1, (3.2 - distance) / 0.6));
  return {
    shift: Math.sign(offset) * shift,
    scale: size * vanish,
    dim: Math.max(0.24, 1 - distance * 0.4),
    visible: vanish > 0,
  };
}

export class Scene {
  private readonly gl: WebGLRenderingContext;
  private readonly program: WebGLProgram;
  private readonly cube: WebGLBuffer;
  private readonly u: Uniforms;
  private readonly cracks: WebGLTexture[] = [];
  private progress: number | null = null;
  private shift = 0;
  private shiftTarget = 0;
  private inset = 0;
  private readonly attributes: [number, number, number][];
  private readonly mirrorProgram: WebGLProgram;
  private readonly mirrorTexel: WebGLUniformLocation | null;
  private readonly mirrorSpread: WebGLUniformLocation | null;
  private readonly mirrorCorner: number;
  private readonly blitProgram: WebGLProgram;
  private readonly blitCorner: number;
  private readonly fullscreen: WebGLBuffer;
  private readonly mirrorTexture: WebGLTexture;
  private readonly mirrorDepth: WebGLRenderbuffer;
  private readonly mirrorTarget: WebGLFramebuffer;
  private readonly mirrorBlurTexture: WebGLTexture;
  private readonly mirrorBlurTarget: WebGLFramebuffer;
  private mirrorWidth = 1;
  private mirrorHeight = 1;
  private readonly textures = new Map<string, FaceTextures>();
  private projection = identity();
  private width = 1;
  private height = 1;
  private options: SceneOptions = { size: 150, floor: 8 };
  private blocks: BlockDef[] = [];
  private target = 0;
  private view = 0;
  private player: PlayerModel | null = null;
  private skinKey: string | null = null;
  private withPlayer = false;
  private withGhosts = false;
  private hoveredGhost = 0;
  private hopStarted = -Infinity;
  private pointerX: number | null = null;
  private pointerY = 0;
  private yaw = 0;
  private pitch = 0;
  private lean = 0;
  private frameId = 0;
  private waitId = 0;
  private running = false;
  private lastFrame = 0;
  private mirrorDirty = true;
  private playerEasing = false;
  private readonly scratchA = identity();
  private readonly scratchB = identity();
  private readonly scratchC = identity();
  private readonly scratchMvp = identity();
  private readonly scratchModel = identity();
  private readonly scratchBlockResult = { model: identity(), size: 0, x: 0, y: 0, dim: 1, visible: false };
  private readonly poseAnchor = identity();
  private readonly poseStand = identity();
  private readonly poseHead = identity();
  private readonly poseArmRight = identity();
  private readonly poseArmLeft = identity();
  private readonly poseMirrorAnchor = identity();
  private readonly poseParts: [PartName, Matrix][];
  private readonly poseResult: PlayerPose;

  constructor(canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl", { alpha: true, antialias: true, premultipliedAlpha: true });
    if (!gl) throw new Error("WebGL unavailable");
    this.gl = gl;
    this.program = this.link(VERTEX, FRAGMENT);
    this.attributes = [
      [gl.getAttribLocation(this.program, "position"), 3, 0],
      [gl.getAttribLocation(this.program, "uv"), 2, 12],
      [gl.getAttribLocation(this.program, "shade"), 1, 20],
    ];
    this.mirrorProgram = this.link(MIRROR_VERTEX, MIRROR_FRAGMENT);
    this.mirrorTexel = gl.getUniformLocation(this.mirrorProgram, "texel");
    this.mirrorSpread = gl.getUniformLocation(this.mirrorProgram, "spread");
    this.mirrorCorner = gl.getAttribLocation(this.mirrorProgram, "corner");
    this.blitProgram = this.link(MIRROR_VERTEX, BLIT_FRAGMENT);
    this.blitCorner = gl.getAttribLocation(this.blitProgram, "corner");
    this.fullscreen = this.buffer(new Float32Array([-1, -1, 3, -1, -1, 3]));
    this.mirrorTexture = gl.createTexture();
    this.mirrorDepth = gl.createRenderbuffer();
    this.mirrorTarget = gl.createFramebuffer();
    this.mirrorBlurTexture = gl.createTexture();
    this.mirrorBlurTarget = gl.createFramebuffer();
    gl.useProgram(this.program);
    this.u = Object.fromEntries(UNIFORMS.map((name) => [name, gl.getUniformLocation(this.program, name)])) as Uniforms;
    this.cube = this.buffer(cubeGeometry());
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.clearColor(0, 0, 0, 0);
    this.poseParts = [
      ["head", this.poseHead],
      ["body", this.poseStand],
      ["armRight", this.poseArmRight],
      ["armLeft", this.poseArmLeft],
      ["legRight", this.poseStand],
      ["legLeft", this.poseStand],
    ];
    this.poseResult = { anchor: this.poseAnchor, parts: this.poseParts };
  }

  destroy() {
    this.stop();
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }

  resize(width: number, height: number, ratio: number, options: SceneOptions) {
    this.kick();
    const canvas = this.gl.canvas as HTMLCanvasElement;
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    this.gl.viewport(0, 0, canvas.width, canvas.height);
    this.width = width;
    this.height = height;
    this.options = options;
    this.resizeMirror(canvas.width, canvas.height);
    const depth = 1 / 8192;
    this.projection = new Float32Array([
      2 / width, 0, 0, 0,
      0, 2 / height, 0, 0,
      0, 0, -depth, 0,
      -1, -1, 0, 1,
    ]);
  }

  private resizeMirror(width: number, height: number) {
    const gl = this.gl;
    this.mirrorWidth = Math.max(1, Math.round(width * MIRROR_SCALE));
    this.mirrorHeight = Math.max(1, Math.round(height * MIRROR_SCALE));
    gl.bindTexture(gl.TEXTURE_2D, this.mirrorTexture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, this.mirrorWidth, this.mirrorHeight, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.bindRenderbuffer(gl.RENDERBUFFER, this.mirrorDepth);
    gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT16, this.mirrorWidth, this.mirrorHeight);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.mirrorTarget);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.mirrorTexture, 0);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, this.mirrorDepth);
    gl.bindTexture(gl.TEXTURE_2D, this.mirrorBlurTexture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, this.mirrorWidth, this.mirrorHeight, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.mirrorBlurTarget);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.mirrorBlurTexture, 0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  setBlocks(blocks: BlockDef[], current: number, instant = false) {
    const sameOrder =
      this.target === current &&
      this.blocks.length === blocks.length &&
      blocks.every((block, index) => this.blocks[index]?.id === block.id);
    if (sameOrder && !instant) return;
    this.kick();
    this.blocks = blocks;
    this.target = current;
    this.evictUnused();
    if (instant) this.view = current;
    const first = Math.max(0, current - 4);
    const last = Math.min(blocks.length - 1, current + 4);
    for (let index = first; index <= last; index += 1) {
      const block = blocks[index];
      if (block) void this.prepare(block);
    }
  }

  private evictUnused() {
    const live = new Set(this.blocks.flatMap((block) => (block.base ? [block.id, block.base] : [block.id])));
    for (const [id, faces] of this.textures) {
      if (live.has(id)) continue;
      for (const texture of [faces.top, faces.front, faces.right, faces.status, faces.sign, faces.signEdge]) {
        if (texture) this.gl.deleteTexture(texture);
      }
      this.textures.delete(id);
      releaseBlock(id);
    }
  }

  showGhosts(shown: boolean) {
    this.kick();
    this.withGhosts = shown;
  }

  hoverGhost(side: number) {
    this.kick();
    this.hoveredGhost = side;
  }

  setProgress(progress: number | null) {
    this.kick();
    this.progress = progress;
    if (progress === null || this.cracks.length > 0) return;
    void gameTextures(Array.from({ length: CRACK_STAGES }, (_, stage) => `block/destroy_stage_${stage}`)).then(
      (images) => {
        if (this.cracks.length > 0 || images.some((image) => !image)) return;
        for (const image of images) if (image) this.cracks.push(this.texture(image));
      },
    );
  }

  setInset(pixels: number) {
    this.kick();
    this.inset = pixels;
  }

  setShift(pixels: number) {
    this.kick();
    this.shiftTarget = pixels;
  }

  hop() {
    this.kick();
    this.hopStarted = performance.now();
  }

  point(x: number, y: number) {
    this.kick();
    this.pointerX = x;
    this.pointerY = y;
  }

  setSkin(skin: Skin) {
    this.kick();
    void this.applySkin(skin);
  }

  private async applySkin(skin: Skin) {
    this.withPlayer = true;
    if (this.skinKey === skin.key) return;
    this.skinKey = skin.key;
    const image = await loadSkin(skin);
    if (!image || this.skinKey !== skin.key) return;
    const geometry = playerGeometry(skin.slim, image.height);
    if (this.player) {
      this.gl.deleteBuffer(this.player.buffer);
      this.gl.deleteTexture(this.player.texture);
    }
    this.player = {
      key: skin.key,
      buffer: this.buffer(geometry.data),
      texture: this.texture(image),
      parts: geometry.parts,
      armWidth: geometry.armWidth,
    };
    this.kick();
  }

  start() {
    if (this.running) return;
    this.running = true;
    this.lastFrame = performance.now();
    this.frameId = requestAnimationFrame(this.frame);
  }

  stop() {
    this.running = false;
    cancelAnimationFrame(this.frameId);
    clearTimeout(this.waitId);
    this.frameId = 0;
    this.waitId = 0;
    this.unpark();
  }

  private kick() {
    this.mirrorDirty = true;
    if (!this.running || this.frameId || this.waitId) return;
    this.unpark();
    this.lastFrame = performance.now();
    this.frameId = requestAnimationFrame(this.frame);
  }

  private park() {
    document.addEventListener("visibilitychange", this.resume);
    window.addEventListener("focus", this.resume);
  }

  private unpark() {
    document.removeEventListener("visibilitychange", this.resume);
    window.removeEventListener("focus", this.resume);
  }

  private readonly frame = (now: number) => {
    this.frameId = 0;
    if (document.visibilityState === "hidden") {
      this.park();
      return;
    }
    const waited = now - this.lastFrame;
    const budget = this.isResting(now) ? RESTING_FRAME_MS : 0;
    if (waited < budget) {
      this.waitId = window.setTimeout(() => {
        this.waitId = 0;
        if (this.running) this.frameId = requestAnimationFrame(this.frame);
      }, budget - waited);
      return;
    }
    const elapsed = Math.min(0.1, waited / 1000);
    this.lastFrame = now;
    this.view += (this.target - this.view) * (1 - Math.exp(-elapsed * 11));
    this.shift += (this.shiftTarget - this.shift) * (1 - Math.exp(-elapsed * 10));
    const gl = this.gl;
    const pose = this.withPlayer ? this.posePlayer(now, elapsed) : null;
    const active = !this.isResting(now) || this.playerEasing;
    if (this.mirrorDirty || active) {
      this.renderMirror(pose);
      this.mirrorDirty = active;
    }
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    this.compositeMirror();
    const canvas = gl.canvas as HTMLCanvasElement;
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(0, 0, this.visibleWidth(), canvas.height);
    this.bindVertices(this.cube);
    const first = Math.max(0, Math.floor(this.view) - 3);
    const last = Math.min(this.blocks.length - 1, Math.ceil(this.view) + 3);
    for (let index = first; index <= last; index += 1) {
      this.drawBlock(this.blocks[index]!, index - this.view);
    }
    if (this.withGhosts) {
      this.drawGhost(-1 - this.view, this.hoveredGhost === -1);
      this.drawGhost(this.blocks.length - this.view, this.hoveredGhost === 1);
    }
    if (pose) this.drawPlayer(pose);
    gl.disable(gl.SCISSOR_TEST);
    if (this.isResting(now) && (!document.hasFocus() || !pose)) this.park();
    else this.frameId = requestAnimationFrame(this.frame);
  };

  private readonly resume = () => {
    if (document.visibilityState === "hidden" || !document.hasFocus()) return;
    this.kick();
  };

  private isResting(now: number): boolean {
    return (
      Math.abs(this.target - this.view) < SETTLED &&
      Math.abs(this.shiftTarget - this.shift) < SETTLED &&
      now - this.hopStarted > HOP_MS &&
      this.progress === null
    );
  }

  private visibleWidth(): number {
    const canvas = this.gl.canvas as HTMLCanvasElement;
    return Math.max(0, Math.round(canvas.width * (1 - this.inset / this.width)));
  }

  private bindVertices(buffer: WebGLBuffer) {
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    const stride = FLOATS_PER_VERTEX * 4;
    for (const [location, size, offset] of this.attributes) {
      gl.enableVertexAttribArray(location);
      gl.vertexAttribPointer(location, size, gl.FLOAT, false, stride, offset);
    }
  }

  private blockModel(offset: number, out: Matrix = this.scratchModel) {
    const distance = Math.abs(offset);
    const shift = distance < 1 ? distance * 1.62 : 1.62 + (distance - 1) * 1.08;
    const scaleBase = distance < 1 ? 1 - 0.42 * distance : Math.max(0.38, 0.58 - (distance - 1) * 0.1);
    const vanish = Math.max(0, Math.min(1, (3.2 - distance) / 0.6));
    const visible = vanish > 0;
    const size = this.options.size * scaleBase * vanish;
    const x = this.width / 2 + this.shift + this.options.size * Math.sign(offset) * shift;
    const y = this.options.floor + CUBE_HALF_HEIGHT * size;
    if (visible) {
      setTranslate(this.scratchA, x, y, 0);
      setScale(this.scratchB, size);
      mulInto(this.scratchC, this.scratchA, this.scratchB);
      mulInto(out, this.scratchC, VIEW);
    }
    const result = this.scratchBlockResult;
    result.model = out;
    result.size = size;
    result.x = x;
    result.y = y;
    result.dim = Math.max(0.24, 1 - distance * 0.4);
    result.visible = visible;
    return result;
  }

  private drawBlock(block: BlockDef, offset: number) {
    const faces = this.facesFor(block);
    const { model, dim, visible } = this.blockModel(offset);
    if (!faces || !visible) return;
    const gl = this.gl;
    mulInto(this.scratchMvp, this.projection, model);
    gl.uniformMatrix4fv(this.u.matrix, false, this.scratchMvp);
    gl.uniform1f(this.u.dim, dim);
    gl.uniform3f(this.u.ramp, -0.5, 1, 0.66);
    gl.uniform1f(this.u.bevel, 0.07);

    gl.uniform1i(this.u.shadow, 1);
    gl.depthMask(false);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
    gl.uniform1i(this.u.shadow, 0);

    gl.depthMask(true);

    gl.bindTexture(gl.TEXTURE_2D, faces.top);
    gl.drawArrays(gl.TRIANGLES, 6, 6);
    gl.bindTexture(gl.TEXTURE_2D, faces.front);
    gl.drawArrays(gl.TRIANGLES, 12, 6);
    gl.bindTexture(gl.TEXTURE_2D, faces.right);
    gl.drawArrays(gl.TRIANGLES, 18, 6);
    if (faces.status) {
      gl.bindTexture(gl.TEXTURE_2D, faces.status);
      gl.drawArrays(gl.TRIANGLES, STATUS_FIRST, STATUS_SIDES + 6);
    }
    if (faces.sign && faces.signEdge && faces.signSide) {
      const faceStart = faces.signSide === "front" ? SIGN_FRONT_FACE : SIGN_RIGHT_FACE;
      const edgeStart = faces.signSide === "front" ? SIGN_FRONT_EDGES : SIGN_RIGHT_EDGES;
      gl.bindTexture(gl.TEXTURE_2D, faces.sign);
      gl.drawArrays(gl.TRIANGLES, faceStart, 6);
      gl.bindTexture(gl.TEXTURE_2D, faces.signEdge);
      gl.drawArrays(gl.TRIANGLES, edgeStart, 12);
    }

    if (Math.abs(offset) < 0.5 && this.progress !== null && this.cracks.length > 0) {
      const stage = Math.min(CRACK_STAGES - 1, Math.floor(this.progress * CRACK_STAGES));
      const texture = this.cracks[stage];
      if (texture) {
        gl.uniform1f(this.u.crack, 1);
        gl.depthMask(false);
        gl.bindTexture(gl.TEXTURE_2D, texture);
        gl.drawArrays(gl.TRIANGLES, 6, 18);
        gl.depthMask(true);
        gl.uniform1f(this.u.crack, 0);
      }
    }

    if (Math.abs(offset) < 0.5 && this.withPlayer) {
      mulInto(this.scratchA, model, PLAYER_SHADOW_OFFSET);
      mulInto(this.scratchMvp, this.projection, this.scratchA);
      gl.uniformMatrix4fv(this.u.matrix, false, this.scratchMvp);
      gl.uniform1i(this.u.shadow, 1);
      gl.depthMask(false);
      gl.drawArrays(gl.TRIANGLES, 0, 6);
      gl.depthMask(true);
      gl.uniform1i(this.u.shadow, 0);
    }
  }

  private drawGhost(offset: number, hovered: boolean) {
    const { model, dim, visible } = this.blockModel(offset);
    if (!visible) return;
    const gl = this.gl;
    gl.depthMask(false);
    gl.uniform1i(this.u.shadow, 0);
    gl.uniform1f(this.u.dim, Math.max(dim, 0.72));
    gl.uniform1f(this.u.ghost, hovered ? 1.8 : 1);

    mulInto(this.scratchA, model, FLIP_Y_DOWN);
    mulInto(this.scratchMvp, this.projection, this.scratchA);
    gl.uniformMatrix4fv(this.u.matrix, false, this.scratchMvp);
    gl.uniform1f(this.u.reflection, 0.5);
    gl.drawArrays(gl.TRIANGLES, 12, 12);

    mulInto(this.scratchMvp, this.projection, model);
    gl.uniformMatrix4fv(this.u.matrix, false, this.scratchMvp);
    gl.uniform1f(this.u.reflection, 0);
    gl.drawArrays(gl.TRIANGLES, 6, 18);

    gl.uniform1f(this.u.ghost, 0);
    gl.depthMask(true);
  }

  private pivotInto(out: Matrix, stand: Matrix, px: number, py: number, rotation: Matrix) {
    setTranslate(this.scratchA, px, py, 0);
    mulInto(this.scratchB, stand, this.scratchA);
    mulInto(this.scratchA, this.scratchB, rotation);
    setTranslate(this.scratchB, -px, -py, 0);
    mulInto(out, this.scratchA, this.scratchB);
  }

  private posePlayer(now: number, elapsed: number): PlayerPose | null {
    const player = this.player;
    if (!player) {
      this.playerEasing = false;
      return null;
    }
    const standing = this.blockModel(0, this.poseAnchor);

    const headX = this.width / 2 + this.shift;
    const headY = this.options.floor + standing.size * 1.8;
    const clamp = (value: number) => Math.max(-1, Math.min(1, value));
    const lookX = this.pointerX === null ? 0 : clamp((this.pointerX - headX) / (this.width / 2));
    const lookY = this.pointerX === null ? 0 : clamp((this.pointerY - headY) / (this.height / 2));
    const targetYaw = lookX * 44 * DEGREE + HEAD_YAW;
    const targetPitch = -lookY * 26 * DEGREE;
    const targetLean = lookX * 7 * DEGREE;
    const easing = 1 - Math.exp(-elapsed * 14);
    this.yaw += (targetYaw - this.yaw) * easing;
    this.pitch += (targetPitch - this.pitch) * easing;
    this.lean += (targetLean - this.lean) * easing;
    this.playerEasing =
      Math.abs(targetYaw - this.yaw) > 0.002 ||
      Math.abs(targetPitch - this.pitch) > 0.002 ||
      Math.abs(targetLean - this.lean) > 0.002;

    const hopProgress = Math.min(1, (now - this.hopStarted) / HOP_MS);
    const hop = hopProgress < 1 ? Math.sin(hopProgress * Math.PI) * HOP_HEIGHT : 0;
    const swing = Math.sin(now / 900) * 3.5 * DEGREE;
    const shoulderX = 4 + player.armWidth / 2;

    setTranslate(this.scratchA, 0, 0.5 + hop, 0);
    setScale(this.scratchB, 1 / 16);
    mulInto(this.scratchC, this.scratchA, this.scratchB);
    setRotateY(this.scratchA, BODY_YAW + this.lean);
    mulInto(this.poseStand, this.scratchC, this.scratchA);

    setRotateY(this.scratchA, this.yaw - this.lean);
    setRotateX(this.scratchB, this.pitch);
    mulInto(this.scratchC, this.scratchA, this.scratchB);
    this.pivotInto(this.poseHead, this.poseStand, 0, 24, this.scratchC);

    setRotateX(this.scratchC, swing);
    this.pivotInto(this.poseArmRight, this.poseStand, -shoulderX, 22, this.scratchC);

    setRotateX(this.scratchC, -swing);
    this.pivotInto(this.poseArmLeft, this.poseStand, shoulderX, 22, this.scratchC);

    return this.poseResult;
  }

  private drawPlayerParts(pose: PlayerPose, world: Matrix) {
    const player = this.player;
    if (!player) return;
    const gl = this.gl;
    this.bindVertices(player.buffer);
    gl.bindTexture(gl.TEXTURE_2D, player.texture);
    gl.uniform1i(this.u.shadow, 0);
    gl.uniform1f(this.u.dim, 1);
    for (const [name, local] of pose.parts) {
      const range = player.parts[name];
      mulInto(this.scratchA, world, local);
      mulInto(this.scratchMvp, this.projection, this.scratchA);
      gl.uniformMatrix4fv(this.u.matrix, false, this.scratchMvp);
      gl.drawArrays(gl.TRIANGLES, range.first, range.count);
    }
  }

  private drawPlayer(pose: PlayerPose) {
    const gl = this.gl;
    gl.uniform1f(this.u.reflection, 0);
    gl.uniform3f(this.u.ramp, 0, 32, 0.78);
    gl.uniform1f(this.u.bevel, 0);
    this.drawPlayerParts(pose, pose.anchor);
  }

  private renderMirror(pose: PlayerPose | null) {
    const gl = this.gl;
    const canvas = gl.canvas as HTMLCanvasElement;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.mirrorTarget);
    gl.viewport(0, 0, this.mirrorWidth, this.mirrorHeight);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.disable(gl.BLEND);
    gl.uniform1f(this.u.reflection, 1);
    gl.uniform1i(this.u.shadow, 0);
    gl.uniform1f(this.u.ghost, 0);
    gl.uniform2f(this.u.mirrorRange, 0.5, 1);
    this.bindVertices(this.cube);

    const first = Math.max(0, Math.floor(this.view) - 3);
    const last = Math.min(this.blocks.length - 1, Math.ceil(this.view) + 3);
    for (let index = first; index <= last; index += 1) {
      const block = this.blocks[index]!;
      const faces = this.facesFor(block);
      const { model, dim, visible } = this.blockModel(index - this.view);
      if (!faces || !visible) continue;
      gl.uniform1f(this.u.dim, dim);
      mulInto(this.scratchA, model, FLIP_Y_DOWN);
      mulInto(this.scratchMvp, this.projection, this.scratchA);
      gl.uniformMatrix4fv(this.u.matrix, false, this.scratchMvp);
      gl.bindTexture(gl.TEXTURE_2D, faces.front);
      gl.drawArrays(gl.TRIANGLES, 12, 6);
      gl.bindTexture(gl.TEXTURE_2D, faces.right);
      gl.drawArrays(gl.TRIANGLES, 18, 6);
      if (faces.status) {
        gl.bindTexture(gl.TEXTURE_2D, faces.status);
        gl.drawArrays(gl.TRIANGLES, STATUS_FIRST + 6, STATUS_SIDES);
      }
      if (faces.sign && faces.signEdge && faces.signSide) {
        const faceStart = faces.signSide === "front" ? SIGN_FRONT_FACE : SIGN_RIGHT_FACE;
        const edgeStart = faces.signSide === "front" ? SIGN_FRONT_EDGES : SIGN_RIGHT_EDGES;
        gl.bindTexture(gl.TEXTURE_2D, faces.sign);
        gl.drawArrays(gl.TRIANGLES, faceStart, 6);
        gl.bindTexture(gl.TEXTURE_2D, faces.signEdge);
        gl.drawArrays(gl.TRIANGLES, edgeStart, 12);
      }
    }

    if (pose) {
      gl.uniform2f(this.u.mirrorRange, 0.26, 0.26 / 32);
      mulInto(this.poseMirrorAnchor, pose.anchor, FLIP_Y_DOWN);
      this.drawPlayerParts(pose, this.poseMirrorAnchor);
    }

    // Run the 12-tap blur once at mirror resolution into mirrorBlurTarget; resting frames then blit in 1 tap.
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.mirrorBlurTarget);
    gl.disable(gl.DEPTH_TEST);
    gl.depthMask(false);
    gl.useProgram(this.mirrorProgram);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.fullscreen);
    gl.enableVertexAttribArray(this.mirrorCorner);
    gl.vertexAttribPointer(this.mirrorCorner, 2, gl.FLOAT, false, 0, 0);
    gl.bindTexture(gl.TEXTURE_2D, this.mirrorTexture);
    gl.uniform2f(this.mirrorTexel, 1 / this.mirrorWidth, 1 / this.mirrorHeight);
    gl.uniform1f(this.mirrorSpread, this.options.size * MIRROR_BLUR * (this.mirrorWidth / this.width));
    const reach = Math.min(1, (this.options.floor + this.options.size) / this.height);
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(0, 0, this.mirrorWidth, Math.ceil(this.mirrorHeight * reach));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.disable(gl.SCISSOR_TEST);

    gl.useProgram(this.program);
    gl.uniform1f(this.u.reflection, 0);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    gl.enable(gl.BLEND);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, canvas.width, canvas.height);
  }

  private compositeMirror() {
    const gl = this.gl;
    gl.useProgram(this.blitProgram);
    gl.disable(gl.DEPTH_TEST);
    gl.depthMask(false);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.fullscreen);
    gl.enableVertexAttribArray(this.blitCorner);
    gl.vertexAttribPointer(this.blitCorner, 2, gl.FLOAT, false, 0, 0);
    gl.bindTexture(gl.TEXTURE_2D, this.mirrorBlurTexture);
    const canvas = gl.canvas as HTMLCanvasElement;
    const reach = Math.min(1, (this.options.floor + this.options.size) / this.height);
    gl.enable(gl.SCISSOR_TEST);
    gl.scissor(0, 0, this.visibleWidth(), Math.ceil(canvas.height * reach));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.disable(gl.SCISSOR_TEST);
    gl.useProgram(this.program);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
  }

  private facesFor(block: BlockDef): FaceTextures | undefined {
    return this.textures.get(block.id) ?? (block.base ? this.textures.get(block.base) : undefined);
  }

  private async prepare(block: BlockDef) {
    if (this.textures.has(block.id)) return;
    const faces: BlockFaces | null = await loadBlock(block);
    if (!faces || this.textures.has(block.id) || !this.blocks.some((item) => item.id === block.id)) return;
    this.textures.set(block.id, {
      top: this.texture(faces.top),
      front: this.texture(faces.front),
      right: this.texture(faces.right),
      status: faces.status ? this.texture(faces.status) : null,
      sign: faces.sign ? this.texture(faces.sign) : null,
      signEdge: faces.signEdge ? this.texture(faces.signEdge) : null,
      signSide: faces.signSide,
    });    this.kick();
  }

  private texture(image: TexImageSource): WebGLTexture {
    const gl = this.gl;
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return texture;
  }

  private buffer(data: Float32Array): WebGLBuffer {
    const gl = this.gl;
    const buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    return buffer;
  }

  private link(vertex: string, fragment: string): WebGLProgram {
    const gl = this.gl;
    const program = gl.createProgram();
    const shaders: WebGLShader[] = [];
    for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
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
