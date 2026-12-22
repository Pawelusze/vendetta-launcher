const FALLBACK = "hsl(214 70% 52%)";
const SAMPLE_WIDTH = 24;
const SAMPLE_HEIGHT = 16;
const cache = new Map<string, Promise<string>>();

function toHsl(red: number, green: number, blue: number): string {
  const r = red / 255;
  const g = green / 255;
  const b = blue / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const delta = max - min;
  let hue = 0;
  if (delta > 0) {
    if (max === r) hue = ((g - b) / delta) % 6;
    else if (max === g) hue = (b - r) / delta + 2;
    else hue = (r - g) / delta + 4;
  }
  const lightness = (max + min) / 2;
  const saturation = delta === 0 ? 0 : delta / (1 - Math.abs(2 * lightness - 1));
  const degrees = Math.round((hue * 60 + 360) % 360);
  return `hsl(${degrees} ${Math.round(Math.min(0.78, Math.max(0.42, saturation)) * 100)}% 50%)`;
}

function measure(image: HTMLImageElement): string {
  const canvas = document.createElement("canvas");
  canvas.width = SAMPLE_WIDTH;
  canvas.height = SAMPLE_HEIGHT;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return FALLBACK;
  context.drawImage(image, 0, 0, SAMPLE_WIDTH, SAMPLE_HEIGHT);
  const pixels = context.getImageData(0, 0, SAMPLE_WIDTH, SAMPLE_HEIGHT).data;
  let red = 0;
  let green = 0;
  let blue = 0;
  let total = 0;
  for (let index = 0; index < pixels.length; index += 4) {
    const r = pixels[index] ?? 0;
    const g = pixels[index + 1] ?? 0;
    const b = pixels[index + 2] ?? 0;
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    const saturation = (max - min) / 255;
    const lightness = (max + min) / 510;
    const weight = saturation * saturation * Math.max(0.05, 1 - Math.abs(lightness - 0.5) * 1.7);
    red += r * weight;
    green += g * weight;
    blue += b * weight;
    total += weight;
  }
  if (total < 0.01) return FALLBACK;
  return toHsl(red / total, green / total, blue / total);
}

export function tintOf(url: string | null | undefined): Promise<string> {
  if (!url) return Promise.resolve(FALLBACK);
  const cached = cache.get(url);
  if (cached) return cached;
  const loading = new Promise<string>((resolve) => {
    const image = new Image();
    image.decoding = "async";
    image.onload = () => resolve(measure(image));
    image.onerror = () => resolve(FALLBACK);
    image.src = url;
  });
  cache.set(url, loading);
  return loading;
}

export const fallbackTint = FALLBACK;
