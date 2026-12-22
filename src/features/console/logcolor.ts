export interface Segment {
  text: string;
  color: string | null;
  bold: boolean;
}

const LEGACY: Record<string, string> = {
  "0": "#6e6e73",
  "1": "#7aa2f7",
  "2": "#73daca",
  "3": "#2ac3de",
  "4": "#f7768e",
  "5": "#bb9af7",
  "6": "#ff9e64",
  "7": "#c0caf5",
  "8": "#787c99",
  "9": "#60a5fa",
  a: "#4ade80",
  b: "#67e8f9",
  c: "#f87171",
  d: "#f472b6",
  e: "#fde047",
  f: "#f4f4f6",
};
const ANSI = ["0", "4", "2", "6", "1", "5", "3", "7"];
const ANSI_BRIGHT = ["8", "c", "a", "e", "9", "d", "b", "f"];
const MARK = /[§&]([0-9a-fk-or])(?!=)|\u001b\[([0-9;]*)m/gi;

export function colorize(message: string): Segment[] | null {
  if (!message.includes("§") && !message.includes("&") && !message.includes("\u001b")) return null;
  const segments: Segment[] = [];
  let color: string | null = null;
  let bold = false;
  let position = 0;
  const flush = (end: number) => {
    if (end > position) segments.push({ text: message.slice(position, end), color, bold });
  };
  for (const match of message.matchAll(MARK)) {
    flush(match.index);
    position = match.index + match[0].length;
    const legacy = match[1]?.toLowerCase();
    if (legacy === "r") {
      color = null;
      bold = false;
    } else if (legacy === "l") {
      bold = true;
    } else if (legacy) {
      color = LEGACY[legacy] ?? color;
    }
    for (const part of match[2]?.split(";") ?? []) {
      const code = Number(part || 0);
      if (code === 0) {
        color = null;
        bold = false;
      } else if (code === 1) {
        bold = true;
      } else if (code === 22) {
        bold = false;
      } else if (code === 39) {
        color = null;
      } else if (code >= 30 && code <= 37) {
        color = LEGACY[ANSI[code - 30] ?? ""] ?? color;
      } else if (code >= 90 && code <= 97) {
        color = LEGACY[ANSI_BRIGHT[code - 90] ?? ""] ?? color;
      }
    }
  }
  flush(message.length);
  return segments;
}
