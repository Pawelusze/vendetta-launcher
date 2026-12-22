import { api } from "../ipc/api";
import { gameTextures } from "./textures";

export type PixelColor = "white" | "red" | "yellow" | "ink";

const COLORS: Record<PixelColor, { main: string; shadow: string | null }> = {
  white: { main: "#ffffff", shadow: "#3f3f3f" },
  red: { main: "#ff5555", shadow: "#3f1515" },
  yellow: { main: "#ffff55", shadow: "#3f3f15" },
  ink: { main: "#000000", shadow: null },
};
export const PIXEL_LINE = 12;
const BASELINE = 10;
const SPACE_ADVANCE = 4;
const SHADOW_OFFSET = 1;
const DEFAULT_HEIGHT = 8;
const EMPTY = "\u0000";

interface Provider {
  type?: string;
  file?: string;
  height?: number;
  ascent?: number;
  chars?: string[];
}

interface Glyph {
  atlas: number;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  drawWidth: number;
  drawHeight: number;
  top: number;
  advance: number;
}

interface PixelFont {
  atlases: ImageBitmap[];
  pixels: (Uint8ClampedArray | null)[];
  glyphs: Map<string, Glyph>;
  tinted: Map<string, (HTMLCanvasElement | undefined)[]>;
}

let pending: Promise<PixelFont | null> | undefined;

const textureName = (file: string) => file.replace(/^minecraft:/, "").replace(/\.png$/, "");

function lastInk(data: Uint8ClampedArray, stride: number, x: number, y: number, width: number, height: number): number {
  for (let column = width - 1; column >= 0; column -= 1) {
    for (let row = 0; row < height; row += 1) {
      if ((data[((y + row) * stride + x + column) * 4 + 3] ?? 0) > 0) return column;
    }
  }
  return -1;
}

function pixelsOf(font: PixelFont, slot: number): Uint8ClampedArray | null {
  const cached = font.pixels[slot];
  if (cached) return cached;
  const atlas = font.atlases[slot];
  if (!atlas) return null;
  const canvas = document.createElement("canvas");
  canvas.width = atlas.width;
  canvas.height = atlas.height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return null;
  context.drawImage(atlas, 0, 0);
  const { data } = context.getImageData(0, 0, atlas.width, atlas.height);
  font.pixels[slot] = data;
  return data;
}

function glyphAdvance(font: PixelFont, glyph: Glyph): number {
  if (glyph.advance >= 0) return glyph.advance;
  const atlas = font.atlases[glyph.atlas];
  const data = pixelsOf(font, glyph.atlas);
  if (!atlas || !data) {
    glyph.advance = SPACE_ADVANCE;
    return SPACE_ADVANCE;
  }
  const ink = lastInk(data, atlas.width, glyph.x, glyph.y, glyph.width, glyph.height);
  glyph.advance = Math.floor((ink + 1) * glyph.scale) + 1;
  return glyph.advance;
}

async function build(): Promise<PixelFont | null> {
  const layout = JSON.parse(await api.gameFont()) as { providers?: Provider[] };
  const providers = (layout.providers ?? []).filter((provider) => provider.type === "bitmap" && provider.file && provider.chars?.length);
  const atlases = await gameTextures(providers.map((provider) => textureName(provider.file ?? "")));
  const glyphs = new Map<string, Glyph>();
  const loaded: ImageBitmap[] = [];

  providers.forEach((provider, index) => {
    const atlas = atlases[index];
    const rows = (provider.chars ?? []).map((row) => Array.from(row));
    const columns = rows[0]?.length ?? 0;
    if (!atlas || columns === 0) return;
    const slot = loaded.push(atlas) - 1;
    const width = atlas.width / columns;
    const height = atlas.height / rows.length;
    const drawHeight = provider.height ?? DEFAULT_HEIGHT;
    const scale = drawHeight / height;
    const top = BASELINE - (provider.ascent ?? DEFAULT_HEIGHT - 1);
    const drawWidth = width * scale;
    rows.forEach((row, rowIndex) => {
      const y = rowIndex * height;
      row.forEach((character, column) => {
        if (character === EMPTY || character === " " || glyphs.has(character)) return;
        glyphs.set(character, {
          atlas: slot,
          x: column * width,
          y,
          width,
          height,
          scale,
          drawWidth,
          drawHeight,
          top,
          advance: -1,
        });
      });
    });
  });
  return glyphs.size > 0
    ? { atlases: loaded, pixels: new Array<Uint8ClampedArray | null>(loaded.length).fill(null), glyphs, tinted: new Map() }
    : null;
}

function tintedLayer(font: PixelFont, color: string, slot: number): HTMLCanvasElement | undefined {
  let layers = font.tinted.get(color);
  if (!layers) {
    layers = new Array<HTMLCanvasElement | undefined>(font.atlases.length);
    font.tinted.set(color, layers);
  }
  const cached = layers[slot];
  if (cached) return cached;
  const atlas = font.atlases[slot];
  if (!atlas) return undefined;
  const canvas = document.createElement("canvas");
  canvas.width = atlas.width;
  canvas.height = atlas.height;
  const context = canvas.getContext("2d");
  if (context) {
    context.drawImage(atlas, 0, 0);
    context.globalCompositeOperation = "source-in";
    context.fillStyle = color;
    context.fillRect(0, 0, canvas.width, canvas.height);
  }
  layers[slot] = canvas;
  return canvas;
}

const loadFont = (): Promise<PixelFont | null> => (pending ??= build().catch(() => null));

export const preloadPixelFont = (): Promise<PixelFont | null> => loadFont();

export function measurePixelTextSync(font: PixelFont | null, text: string): number {
  if (!font) return text.length * 6;
  let sum = 0;
  for (const character of text) {
    if (character === " ") {
      sum += SPACE_ADVANCE;
    } else {
      const glyph = font.glyphs.get(character);
      sum += glyph ? glyphAdvance(font, glyph) : SPACE_ADVANCE;
    }
  }
  return sum;
}

export async function drawPixelText(canvas: HTMLCanvasElement, text: string, color: PixelColor): Promise<boolean> {
  const font = await loadFont();
  const context = canvas.getContext("2d");
  if (!font || !context) return false;
  const characters = Array.from(text);
  const advanceOf = (character: string) => {
    if (character === " ") return SPACE_ADVANCE;
    const glyph = font.glyphs.get(character);
    return glyph ? glyphAdvance(font, glyph) : SPACE_ADVANCE;
  };
  let width = SHADOW_OFFSET;
  for (const character of characters) width += advanceOf(character);
  width = Math.ceil(width);
  if (canvas.width !== width || canvas.height !== PIXEL_LINE) {
    canvas.width = width;
    canvas.height = PIXEL_LINE;
  } else {
    context.clearRect(0, 0, width, PIXEL_LINE);
  }
  context.imageSmoothingEnabled = false;
  const { main, shadow } = COLORS[color];
  const passes: readonly (readonly [string, number])[] = shadow ? [[shadow, SHADOW_OFFSET], [main, 0]] : [[main, 0]];
  for (const [ink, offset] of passes) {
    let x = offset;
    for (const character of characters) {
      const glyph = font.glyphs.get(character);
      const layer = glyph ? tintedLayer(font, ink, glyph.atlas) : undefined;
      if (glyph && layer) {
        context.drawImage(layer, glyph.x, glyph.y, glyph.width, glyph.height, x, glyph.top + offset, glyph.drawWidth, glyph.drawHeight);
      }
      x += advanceOf(character);
    }
  }
  return true;
}
