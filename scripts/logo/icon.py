import numpy as np
from PIL import Image
import render

N = 2048
color, cover = render.render()
logo = Image.fromarray((np.dstack([color, cover]) * 255).astype(np.uint8), "RGBA")

# macOS squircle: 824/1024 of the canvas, superellipse exponent 5.
body = int(N * 824 / 1024)
yy, xx = np.mgrid[0:body, 0:body].astype(np.float32)
u = (xx + 0.5) / body * 2 - 1
v = (yy + 0.5) / body * 2 - 1
shape = np.clip((1 - (np.abs(u) ** 5 + np.abs(v) ** 5)) * body / 6, 0, 1)
glow = np.exp(-(((u - 0.02) / 0.85) ** 2 + ((v + 0.05) / 0.75) ** 2))
top = np.clip(1 - (v + 1) / 2, 0, 1)
bg = np.array([0.055, 0.04, 0.045]) + glow[..., None] * np.array([0.2, 0.015, 0.035]) + top[..., None] ** 3 * 0.04
rim = np.clip(1 - np.abs((1 - (np.abs(u) ** 5 + np.abs(v) ** 5)) * body / 6 - 1.5) / 1.5, 0, 1) * np.clip(-v, 0, 1)
bg = bg + rim[..., None] * 0.12
plate = Image.fromarray((np.dstack([np.clip(bg, 0, 1), shape]) * 255).astype(np.uint8), "RGBA")

canvas = Image.new("RGBA", (N, N), (0, 0, 0, 0))
offset = (N - body) // 2
canvas.alpha_composite(plate, (offset, offset))
# Fit the mark's own bounds, not its padded canvas, so it fills the plate the way Dock icons do.
trimmed = logo.crop(logo.getbbox())
fit = body * 0.8 / max(trimmed.size)
mark = trimmed.resize((round(trimmed.width * fit), round(trimmed.height * fit)), Image.LANCZOS)
canvas.alpha_composite(mark, ((N - mark.width) // 2, (N - mark.height) // 2))
canvas.resize((1024, 1024), Image.LANCZOS).save("icon-1024.png")
logo.resize((1024, 1024), Image.LANCZOS).save("mark-1024.png")
