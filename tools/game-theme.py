import json, os, struct, sys, zlib

out = sys.argv[1]
widgets = os.path.join(out, "assets/minecraft/textures/gui/sprites/widget")
title = os.path.join(out, "assets/minecraft/textures/gui/title/background")
os.makedirs(widgets, exist_ok=True)
os.makedirs(title, exist_ok=True)

def png(path, width, height, pixel):
    rows = b"".join(b"\0" + b"".join(bytes(pixel(x, y)) for x in range(width)) for y in range(height))
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))
    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))

def metal(stops, y, height):
    t = y / (height - 1)
    for (start, a), (end, b) in zip(stops, stops[1:]):
        if start <= t <= end:
            k = (t - start) / (end - start) if end > start else 0
            return tuple(round(a[i] + (b[i] - a[i]) * k) for i in range(4))
    return stops[-1][1]

def plate(width, height, fill, top, edge):
    def pixel(x, y):
        left, right, up, down = x == 0, x == width - 1, y == 0, y == height - 1
        if (left or right) and (up or down):
            return (0, 0, 0, 0)
        if up:
            return top
        if left or right or down:
            return edge
        return metal(fill, y, height) if isinstance(fill, list) else fill
    return pixel

def widget(name, width, fill, top, edge):
    png(os.path.join(widgets, name + ".png"), width, 20, plate(width, 20, fill, top, edge))
    scaling = {"type": "nine_slice", "width": width, "height": 20, "border": 3}
    with open(os.path.join(widgets, name + ".png.mcmeta"), "w") as file:
        json.dump({"gui": {"scaling": scaling}}, file)

rest = ([(0, (52, 52, 54, 236)), (0.48, (22, 22, 23, 236)), (0.52, (11, 11, 12, 236)), (1, (30, 30, 32, 236))], (255, 255, 255, 70), (255, 255, 255, 26))
lit = ([(0, (82, 82, 86, 244)), (0.48, (38, 38, 40, 244)), (0.52, (22, 22, 24, 244)), (1, (48, 48, 52, 244))], (255, 255, 255, 220), (255, 255, 255, 110))
off = ((0, 0, 0, 110), (255, 255, 255, 18), (255, 255, 255, 10))
knob = ((235, 235, 245, 150), (255, 255, 255, 220), (255, 255, 255, 150))
knob_lit = ((245, 245, 247, 235), (255, 255, 255, 255), (255, 255, 255, 235))

widget("button", 200, *rest)
widget("button_highlighted", 200, *lit)
widget("button_disabled", 200, *off)
widget("slider", 200, *off)
widget("slider_highlighted", 200, *off)
widget("slider_handle", 8, *knob)
widget("slider_handle_highlighted", 8, *knob_lit)

def veil(x, y):
    t = y / 127
    return (0, 0, 0, round(255 * (0.42 + 0.36 * t * t)))

png(os.path.join(title, "panorama_overlay.png"), 16, 128, veil)

meta = {"pack": {"description": "Vendetta", "pack_format": 18, "supported_formats": {"min_inclusive": 18, "max_inclusive": 9999}, "min_format": 18, "max_format": 9999}}
with open(os.path.join(out, "pack.mcmeta"), "w") as file:
    json.dump(meta, file)
