"""Combine game screenshots into one captioned contact sheet (docs/screenshots/overview.jpg).

Usage: python3 tools/make_montage.py <out.jpg> <cols> <png> [<png> ...]
Each caption is the file name without its prefix (tod_a_ etc.) and extension.
"""

import os
import re
import sys

from PIL import Image, ImageDraw, ImageFont


def main():
    out, cols, files = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
    tw = 640
    ims = []
    for f in files:
        im = Image.open(f).convert("RGB")
        im = im.resize((tw, round(im.height * tw / im.width)), Image.LANCZOS)
        ims.append((im, f))
    th = max(im.height for im, _ in ims)
    pad, cap = 8, 30
    rows = (len(ims) + cols - 1) // cols
    sheet = Image.new("RGB", (cols * tw + (cols + 1) * pad, rows * (th + cap) + (rows + 1) * pad), (24, 22, 28))
    draw = ImageDraw.Draw(sheet)
    font_path = os.path.join(os.path.dirname(__file__), "..", "game", "assets", "fonts", "body.ttf")
    font = ImageFont.truetype(font_path, 20)
    for i, (im, f) in enumerate(ims):
        r, c = divmod(i, cols)
        x = pad + c * (tw + pad)
        y = pad + r * (th + cap + pad)
        sheet.paste(im, (x, y))
        name = re.sub(r"^(tod_[a-z]_|shot_|\d+_)", "", os.path.splitext(os.path.basename(f))[0]).replace("_", " ")
        draw.text((x + 4, y + th + 4), name, fill=(235, 228, 210), font=font)
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    sheet.save(out, quality=86, optimize=True)
    print(out, sheet.size, f"{os.path.getsize(out) / 1e3:.0f} kB")


if __name__ == "__main__":
    main()
