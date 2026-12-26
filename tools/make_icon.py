#!/usr/bin/env python3
"""Icon of the program: a chequered flag on a yellow tile (as `logo` in src/ui.rs).

Writes assets/icon/smk-editor.svg (Linux), .png (window) and .ico (Windows).
Needs Pillow."""
from pathlib import Path
from PIL import Image, ImageDraw

TILE, DARK = "#ffc63d", "#261c04"
CELL = 0.13
FLAG = [(0.22, 0.18, 0.07, 0.66)] + [
    (0.29 + CELL * i, 0.2 + CELL * j, CELL, CELL) for j in range(3) for i in range(4) if (i + j) % 2 == 0
]


def picture(n):
    big = 2048
    im = Image.new("RGBA", (big, big))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, big - 1, big - 1), big * 0.22, fill=TILE)
    for x, y, w, h in FLAG:
        # Whole pixels at the final size: small icons stay sharp.
        x0, y0, x1, y1 = (round(v * n) * big // n for v in (x, y, x + w, y + h))
        d.rectangle((x0, y0, x1 - 1, y1 - 1), fill=DARK)
    return im.resize((n, n), Image.BOX)


out = Path(__file__).resolve().parent.parent / "assets/icon"
rects = "".join(f'\n  <rect x="{x * 100:g}" y="{y * 100:g}" width="{w * 100:g}" height="{h * 100:g}" fill="{DARK}"/>' for x, y, w, h in FLAG)
(out / "smk-editor.svg").write_text(
    f'<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 100 100">\n  <rect width="100" height="100" rx="22" fill="{TILE}"/>{rects}\n</svg>\n'
)
picture(256).save(out / "smk-editor.png", optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
images = [picture(n) for n in sizes]
images[-1].save(out / "smk-editor.ico", sizes=[(n, n) for n in sizes], append_images=images[:-1])
