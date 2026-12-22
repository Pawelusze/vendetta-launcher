import { api, type Account } from "../ipc/api";
import { blockCatalog, hash, type BlockDef, type BlockStatus } from "./blocks";
import { drawPixelText, measurePixelTextSync, PIXEL_LINE, preloadPixelFont } from "./pixelfont";

export interface Skin {
  key: string;
  url: string | null;
  path: string | null;
  slim: boolean;
}

export type FaceImage = HTMLCanvasElement | ImageBitmap;

export interface BlockFaces {
  top: FaceImage;
  front: FaceImage;
  right: FaceImage;
  status: FaceImage | null;
  sign: HTMLCanvasElement | null;
  signEdge: FaceImage | null;
  signSide: "front" | "right" | null;
}

const DEFAULT_SKINS = ["steve", "alex", "ari", "efe", "kai", "makena", "noor", "sunny", "zuri"];
const MAX_BLOCKS = 96;
const MAX_IMAGES = 192;

const images = new Map<string, Promise<ImageBitmap | null>>();
const blocks = new Map<string, Promise<BlockFaces | null>>();

const textDecoder = new TextDecoder();

const decode = (bytes: BlobPart): Promise<ImageBitmap> =>
  createImageBitmap(new Blob([bytes], { type: "image/png" }));

function rememberImage(key: string, promise: Promise<ImageBitmap | null>) {
  images.delete(key);
  images.set(key, promise);
  while (images.size > MAX_IMAGES) {
    const oldest = images.keys().next().value;
    if (oldest !== undefined) images.delete(oldest);
    else break;
  }
}

function unpackTextures(buffer: ArrayBuffer): Map<string, Uint8Array<ArrayBuffer>> {
  const found = new Map<string, Uint8Array<ArrayBuffer>>();
  const view = new DataView(buffer);
  let offset = 0;
  while (offset + 8 <= buffer.byteLength) {
    const nameLen = view.getUint32(offset, true);
    offset += 4;
    if (offset + nameLen + 4 > buffer.byteLength) break;
    const name = textDecoder.decode(new Uint8Array(buffer, offset, nameLen));
    offset += nameLen;
    const dataLen = view.getUint32(offset, true);
    offset += 4;
    if (offset + dataLen > buffer.byteLength) break;
    found.set(name, new Uint8Array(buffer, offset, dataLen));
    offset += dataLen;
  }
  return found;
}

// Coalesce concurrent same-tick texture requests into one IPC call.
let queuedNames: string[] = [];
let queuedResolvers = new Map<string, (value: ImageBitmap | null) => void>();

function flushTextureBatch() {
  const names = queuedNames;
  const resolvers = queuedResolvers;
  queuedNames = [];
  queuedResolvers = new Map();
  if (names.length === 0) return;

  void api
    .gameTextures(names)
    .then(unpackTextures)
    .then(
      (found) => {
        for (const name of names) {
          const resolve = resolvers.get(name);
          if (!resolve) continue;
          const bytes = found.get(name);
          if (!bytes) {
            resolve(null);
            continue;
          }
          void decode(bytes).then(resolve, () => {
            images.delete(name);
            resolve(null);
          });
        }
      },
      () => {
        for (const name of names) {
          images.delete(name);
          resolvers.get(name)?.(null);
        }
      },
    );
}

function requestTextures(names: string[]): Promise<ImageBitmap | null>[] {
  let scheduled = false;
  for (const name of names) {
    const existing = images.get(name);
    if (existing) {
      rememberImage(name, existing);
      continue;
    }
    const promise = new Promise<ImageBitmap | null>((resolve) => {
      queuedNames.push(name);
      queuedResolvers.set(name, resolve);
    });
    rememberImage(name, promise);
    scheduled = true;
  }
  if (scheduled && queuedNames.length > 0 && !batchScheduled) {
    batchScheduled = true;
    queueMicrotask(() => {
      batchScheduled = false;
      flushTextureBatch();
    });
  }
  return names.map((name) => images.get(name) ?? Promise.resolve(null));
}

let batchScheduled = false;

export const gameTextures = (names: string[]): Promise<(ImageBitmap | null)[]> =>
  Promise.all(requestTextures(names));

const gameTexture = async (name: string): Promise<ImageBitmap | null> =>
  (await requestTextures([name]))[0] ?? null;

export const skinOf = (account: Account | null): Skin => {
  if (account?.skin) {
    return { key: account.skin, url: account.skin, path: null, slim: account.slim };
  }
  const seed = account ? hash(account.id) : 0;
  const slim = account ? seed % 2 === 1 : false;
  const name = DEFAULT_SKINS[account ? seed % DEFAULT_SKINS.length : 0] ?? "steve";
  const path = `entity/player/${slim ? "slim" : "wide"}/${name}`;
  return { key: path, url: null, path, slim };
};

export function loadSkin(skin: Skin): Promise<ImageBitmap | null> {
  if (skin.path) return gameTexture(skin.path);
  const url = skin.url ?? "";
  const cached = images.get(url);
  if (cached) {
    rememberImage(url, cached);
    return cached;
  }
  const loaded = api.skinTexture(url).then(decode, () => {
    images.delete(url);
    return null;
  });
  rememberImage(url, loaded);
  return loaded;
}

function surface(size: number, readFrequently = false): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = readFrequently ? canvas.getContext("2d", { willReadFrequently: true }) : canvas.getContext("2d");
  if (!context) throw new Error("2d context unavailable");
  return [canvas, context];
}

function tinted(image: ImageBitmap, color: string): HTMLCanvasElement {
  const size = image.width;
  const [canvas, context] = surface(size, true);
  context.drawImage(image, 0, 0, size, size, 0, 0, size, size);
  const pixels = context.getImageData(0, 0, size, size);
  const r = parseInt(color.slice(1, 3), 16) / 255;
  const g = parseInt(color.slice(3, 5), 16) / 255;
  const b = parseInt(color.slice(5, 7), 16) / 255;
  const data = pixels.data;
  for (let index = 0; index < data.length; index += 4) {
    data[index] = (data[index] ?? 0) * r;
    data[index + 1] = (data[index + 1] ?? 0) * g;
    data[index + 2] = (data[index + 2] ?? 0) * b;
  }
  context.putImageData(pixels, 0, 0);
  return canvas;
}

function frame(image: ImageBitmap): HTMLCanvasElement {
  const size = image.width;
  const [canvas, context] = surface(size);
  context.drawImage(image, 0, 0, size, size, 0, 0, size, size);
  return canvas;
}

const FRAMED_SIZE = 256;
const FRAME_SHARE = 0.6;

const loadIcon = (url: string): Promise<HTMLImageElement | null> =>
  new Promise((resolve) => {
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    image.src = url;
  });

async function framedFace(
  face: FaceImage,
  draw: (context: CanvasRenderingContext2D, x: number, size: number, padding: number) => void,
): Promise<FaceImage> {
  const [wood, leather] = await gameTextures(["block/birch_planks", "block/item_frame"]);
  if (!wood || !leather) return face;

  const [canvas, context] = surface(FRAMED_SIZE);
  context.imageSmoothingEnabled = false;
  context.drawImage(face, 0, 0, FRAMED_SIZE, FRAMED_SIZE);

  const outer = Math.round(FRAMED_SIZE * FRAME_SHARE);
  const start = Math.round((FRAMED_SIZE - outer) / 2);
  const border = Math.round(outer * 0.09);
  const inner = outer - border * 2;

  context.fillStyle = "rgb(0 0 0 / 38%)";
  context.fillRect(start + 5, start + 7, outer, outer);
  context.drawImage(wood, start, start, outer, outer);
  context.fillStyle = "rgb(255 255 255 / 20%)";
  context.fillRect(start, start, outer, 4);
  context.fillRect(start, start, 4, outer);
  context.fillStyle = "rgb(0 0 0 / 32%)";
  context.fillRect(start, start + outer - 4, outer, 4);
  context.fillRect(start + outer - 4, start, 4, outer);

  context.drawImage(leather, start + border, start + border, inner, inner);
  context.fillStyle = "rgb(0 0 0 / 34%)";
  context.fillRect(start + border, start + border, inner, 4);
  context.fillRect(start + border, start + border, 4, inner);

  draw(context, start + border, inner, Math.round(border * 0.8));
  return canvas;
}

async function iconFace(face: FaceImage, url: string): Promise<FaceImage> {
  const icon = await loadIcon(url);
  if (!icon) return face;
  return framedFace(face, (context, x, size, padding) => {
    context.imageSmoothingEnabled = true;
    context.imageSmoothingQuality = "high";
    context.drawImage(icon, x + padding, x + padding, size - padding * 2, size - padding * 2);
  });
}

const TITLE_SCALE = 4;
const CAPTION_SCALE = 2;
const ROOMY_CAPTION_SCALE = 3;
const SIGN_LINE_WIDTH = 58;
const SIGN_BOARD = { x: 0, y: 0, width: 24, height: 12 };

async function wrapTitle(title: string): Promise<string[]> {
  const font = await preloadPixelFont();
  const measure = (text: string) => measurePixelTextSync(font, text);
  const words = title.trim().split(/\s+/).filter(Boolean);
  const lines: string[] = [];
  let current = "";
  for (const word of words) {
    const candidate = current ? `${current} ${word}` : word;
    if (measure(candidate) <= SIGN_LINE_WIDTH) {
      current = candidate;
      continue;
    }
    if (current) lines.push(current);
    current = word;
    while (measure(current) > SIGN_LINE_WIDTH) {
      let cut = current.length - 1;
      while (cut > 1 && measure(current.slice(0, cut)) > SIGN_LINE_WIDTH) cut--;
      lines.push(current.slice(0, cut));
      current = current.slice(cut);
    }
  }
  if (current) lines.push(current);
  if (lines.length <= 2) return lines;
  let last = lines[1] ?? "";
  while (last.length > 1 && measure(`${last}…`) > SIGN_LINE_WIDTH) last = last.slice(0, -1);
  return [lines[0] ?? "", `${last.trimEnd()}…`];
}

async function inked(text: string): Promise<HTMLCanvasElement | null> {
  const target = document.createElement("canvas");
  return (await drawPixelText(target, text, "ink")) ? target : null;
}

function signShadowFace(face: FaceImage): HTMLCanvasElement {
  const [canvas, context] = surface(FRAMED_SIZE);
  context.imageSmoothingEnabled = false;
  context.drawImage(face, 0, 0, FRAMED_SIZE, FRAMED_SIZE);
  const width = Math.round(FRAMED_SIZE * 0.9);
  const height = Math.round(FRAMED_SIZE * 0.45);
  const x = Math.round((FRAMED_SIZE - width) / 2);
  const y = Math.round(FRAMED_SIZE * 0.235);
  context.fillStyle = "rgb(0 0 0 / 34%)";
  context.fillRect(x + 4, y + 6, width, height);
  return canvas;
}

async function signBoard(sign: { title: string; caption: string }): Promise<{ face: HTMLCanvasElement; edge: FaceImage } | null> {
  const [board, planks] = await gameTextures(["gui/signs/oak", "block/oak_planks"]);
  if (!board && !planks) return null;
  const width = 256;
  const height = 128;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) return null;
  context.imageSmoothingEnabled = false;

  if (board) {
    const texel = board.width / 24;
    context.drawImage(
      board,
      SIGN_BOARD.x * texel,
      SIGN_BOARD.y * texel,
      SIGN_BOARD.width * texel,
      SIGN_BOARD.height * texel,
      0,
      0,
      width,
      height,
    );
  } else if (planks) {
    context.drawImage(planks, 0, 0, planks.width, planks.width / 2, 0, 0, width, height);
  }

  const titles = await Promise.all((await wrapTitle(sign.title)).map(inked));
  const caption = await inked(sign.caption);
  const roomy = titles.length <= 1 && (caption?.width ?? 0) * ROOMY_CAPTION_SCALE <= width - 24;
  const captionScale = roomy ? ROOMY_CAPTION_SCALE : CAPTION_SCALE;
  const titleHeight = PIXEL_LINE * TITLE_SCALE - 8;
  const captionHeight = PIXEL_LINE * captionScale - 4;
  const total = titles.length * titleHeight + (caption ? captionHeight + 4 : 0);
  let cursor = Math.round((height - total) / 2);
  for (const line of titles) {
    if (line) {
      const lineWidth = line.width * TITLE_SCALE;
      context.drawImage(line, Math.round((width - lineWidth) / 2), cursor, lineWidth, line.height * TITLE_SCALE);
    }
    cursor += titleHeight;
  }
  if (caption) {
    cursor += 4;
    const lineWidth = caption.width * captionScale;
    context.globalAlpha = 0.72;
    context.drawImage(caption, Math.round((width - lineWidth) / 2), cursor, lineWidth, caption.height * captionScale);
    context.globalAlpha = 1;
  }

  return { face: canvas, edge: planks ?? canvas };
}

const statusFace = (face: FaceImage): Promise<FaceImage> =>
  framedFace(face, (context, x, size) => {
    context.fillStyle = "rgb(0 0 0 / 42%)";
    context.fillRect(x + size * 0.22, x + size * 0.28, size * 0.56, size * 0.56);
  });

const STATUS_WOOL: Record<BlockStatus, string> = { running: "block/lime_wool", crashed: "block/red_wool" };

async function composeBlock(block: BlockDef): Promise<BlockFaces | null> {
  const names = [block.top, block.side, block.front ?? block.side, block.overlay].flatMap((name) =>
    name ? [`block/${name}`] : [],
  );
  const extras: string[] = [];
  if (block.status) extras.push(STATUS_WOOL[block.status], "block/birch_planks", "block/item_frame");
  if (block.icon) extras.push("block/birch_planks", "block/item_frame");
  const signSide: "front" | "right" | null = block.sign
    ? !block.icon
      ? "front"
      : !block.status
        ? "right"
        : null
    : null;
  if (block.sign && signSide) extras.push("gui/signs/oak", "block/oak_planks");

  const mainPromises = requestTextures(names);
  if (extras.length > 0) requestTextures(extras);
  const signPromise = block.sign && signSide ? signBoard(block.sign) : null;
  const woolPromise = block.status ? gameTexture(STATUS_WOOL[block.status]) : null;

  const [top, side, front, overlay] = await Promise.all(mainPromises);
  if (!top || !side || !front) return null;

  const tintedOverlay = overlay && block.tint ? tinted(overlay, block.tint) : null;
  const paintSide = (image: ImageBitmap): FaceImage => {
    if (!tintedOverlay) return image;
    const canvas = frame(image);
    canvas.getContext("2d")?.drawImage(tintedOverlay, 0, 0);
    return canvas;
  };
  const plainFront = paintSide(front);
  const [wool, builtSign] = await Promise.all([woolPromise, signPromise]);
  const [frontBase, rightBase] = await Promise.all([
    block.icon ? iconFace(plainFront, block.icon) : Promise.resolve(plainFront),
    wool ? statusFace(paintSide(side)) : Promise.resolve(paintSide(side)),
  ]);
  let frontFace: FaceImage = frontBase;
  let rightFace: FaceImage = rightBase;
  if (builtSign) {
    if (signSide === "front") frontFace = signShadowFace(frontFace);
    else if (signSide === "right") rightFace = signShadowFace(rightFace);
  }
  return {
    top: block.tint ? tinted(top, block.tint) : top,
    front: frontFace,
    right: rightFace,
    status: wool,
    sign: builtSign?.face ?? null,
    signEdge: builtSign?.edge ?? null,
    signSide: builtSign ? signSide : null,
  };
}

export function preloadBlocks() {
  const names = blockCatalog.flatMap((block) => [block.top, block.side, block.front, block.overlay]);
  requestTextures([...new Set(names.flatMap((name) => (name ? [`block/${name}`] : [])))]);
}

export function releaseBlock(id: string) {
  blocks.delete(id);
}

export function loadBlock(block: BlockDef): Promise<BlockFaces | null> {
  let loaded = blocks.get(block.id);
  if (loaded) {
    blocks.delete(block.id);
    blocks.set(block.id, loaded);
    return loaded;
  }
  loaded = composeBlock(block).then((faces) => {
    if (!faces) blocks.delete(block.id);
    return faces;
  });
  blocks.set(block.id, loaded);
  while (blocks.size > MAX_BLOCKS) {
    const oldest = blocks.keys().next().value;
    if (oldest !== undefined) blocks.delete(oldest);
    else break;
  }
  return loaded;
}
