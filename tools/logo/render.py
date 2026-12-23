"""Renders the Vendetta mark as liquid chrome: a 2D blade-V outline is turned into a height field, and its normals
reflect a synthetic studio environment that is coloured with a crimson ramp."""
import sys
import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

S = 2048


def bezier(p0, p1, p2, n=200):
    t = np.linspace(0, 1, n)[:, None]
    p0, p1, p2 = map(np.array, (p0, p1, p2))
    return (1 - t) ** 2 * p0 + 2 * (1 - t) * t * p1 + t ** 2 * p2


def cubic(p0, p1, p2, p3, n=240):
    t = np.linspace(0, 1, n)[:, None]
    p0, p1, p2, p3 = map(np.array, (p0, p1, p2, p3))
    return (1 - t) ** 3 * p0 + 3 * (1 - t) ** 2 * t * p1 + 3 * (1 - t) * t ** 2 * p2 + t ** 3 * p3


def outline():
    # Coordinates on a 1000 grid. A heavy left blade falls to a sharp point, and a long thin blade sweeps up to the
    # right from it, so the V reads as one slash.
    k = S / 1000
    pts = np.concatenate([
        cubic((168, 118), (205, 400), (330, 660), (478, 868)),     # left outer edge, down to the tip
        cubic((478, 868), (600, 700), (730, 450), (872, 160)),     # right outer edge, up to the far tip
        cubic((872, 160), (740, 300), (600, 470), (500, 610)),     # right inner edge, back to the crotch
        cubic((500, 610), (430, 500), (370, 300), (168, 118)),     # left inner edge, sweeping up to the left tip
    ]) * k + np.array([28, -6]) * k
    return [tuple(p) for p in pts]


def mask():
    big = Image.new("L", (S * 2, S * 2), 0)
    ImageDraw.Draw(big).polygon([(x * 2, y * 2) for x, y in outline()], fill=255)
    return np.asarray(big.resize((S, S), Image.LANCZOS), dtype=np.float32) / 255


def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


RAMP = np.array([
    (0.00, (4, 2, 3)),
    (0.18, (34, 3, 9)),
    (0.38, (118, 8, 26)),
    (0.56, (196, 22, 44)),
    (0.72, (240, 84, 92)),
    (0.86, (255, 178, 170)),
    (1.00, (255, 246, 240)),
], dtype=object)


def ramp(v):
    xs = np.array([p[0] for p in RAMP], dtype=np.float32)
    cs = np.array([p[1] for p in RAMP], dtype=np.float32) / 255
    out = np.empty(v.shape + (3,), np.float32)
    for c in range(3):
        out[..., c] = np.interp(v, xs, cs[:, c])
    return out


def render():
    cover = mask()
    inside = cover > 0.5
    # Inflate the outline like a balloon: a sum of blurs has no creases along the spine, so it reads as poured metal.
    height = np.zeros_like(cover)
    for sigma, weight in ((10, 0.6), (24, 1.0), (48, 1.4), (96, 1.6)):
        height += ndimage.gaussian_filter(cover, sigma) * weight * sigma
    height *= cover
    rng = np.random.default_rng(7)
    swirl = ndimage.gaussian_filter(rng.standard_normal((S, S)).astype(np.float32), 70) * 260
    height = height + swirl * ndimage.gaussian_filter(cover, 30)
    height = ndimage.gaussian_filter(height, 1.6)
    gy, gx = np.gradient(height)
    strength = 0.9
    n = np.stack([-gx * strength, -gy * strength, np.ones_like(gx)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    nx, ny, nz = n[..., 0], n[..., 1], n[..., 2]
    rx, ry, rz = 2 * nz * nx, 2 * nz * ny, 2 * nz * nz - 1

    # Studio: a big soft key top left, two long strip lights, a dim floor and ripples around the view axis.
    key = np.clip((-0.55 * rx - 0.62 * ry + 0.56 * rz), 0, 1) ** 2
    strip1 = np.exp(-((ry + 0.25 * rx + 0.32) / 0.07) ** 2)
    strip2 = np.exp(-((ry - 0.5 * rx - 0.55) / 0.05) ** 2) * 0.8
    radius = np.sqrt(rx * rx + ry * ry)
    ripples = (0.5 + 0.5 * np.cos(radius * 19)) ** 16 * smoothstep(0.12, 0.4, radius) * 0.45
    floor = smoothstep(0.1, 0.9, ry) * 0.18
    sky = smoothstep(0.05, -0.7, ry) * 0.35
    light = 0.16 + sky + key * 0.95 + strip1 * 0.85 + strip2 + ripples + floor
    horizon = 1 - 0.9 * np.exp(-((ry - 0.12 + 0.2 * rx) / 0.09) ** 2) - 0.6 * np.exp(-((rx + 0.45) / 0.07) ** 2)
    light = np.clip(light * horizon, 0, 1.4)
    color = ramp(np.clip(light / 1.15, 0, 1))

    # A thin-film shimmer where the light changes fastest, like the rainbow fringe on real chrome.
    ly, lx = np.gradient(light)
    edge = np.clip(np.sqrt(lx * lx + ly * ly) * 30, 0, 1)
    phase = light * 3.2 + 0.15
    film = 0.5 + 0.5 * np.cos(2 * np.pi * (phase[..., None] + np.array([0.0, 0.33, 0.67])))
    color = color * (1 - 0.35 * edge[..., None]) + film * 0.35 * edge[..., None] * np.clip(light, 0, 1)[..., None]
    fresnel = (1 - nz) ** 3
    color += fresnel[..., None] * np.array([1.0, 0.45, 0.42]) * 0.35
    return np.clip(color, 0, 1), cover


def background():
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32) / S
    glow = np.exp(-(((xx - 0.52) / 0.42) ** 2 + ((yy - 0.55) / 0.36) ** 2))
    bg = np.array([0.045, 0.035, 0.04]) + glow[..., None] * np.array([0.16, 0.012, 0.03])
    return bg


def main(out, size=1024, mode="scene"):
    color, cover = render()
    if mode == "alpha":
        rgba = np.dstack([color, cover])
        img = Image.fromarray((rgba * 255).astype(np.uint8), "RGBA")
    else:
        bg = background()
        img = Image.fromarray((np.clip(bg * (1 - cover[..., None]) + color * cover[..., None], 0, 1) * 255).astype(np.uint8))
    img.resize((size, size), Image.LANCZOS).save(out)


if __name__ == "__main__":
    main(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 1024, sys.argv[3] if len(sys.argv) > 3 else "scene")
