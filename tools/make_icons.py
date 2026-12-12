"""App icon of Everything Search, same family as Rust File Explorer / Rust Task Manager / Rust Video Player:
light gray rounded tile, one flat dark glyph: a magnifier.
Usage: python tools/make_icons.py [preview.png]   -> bar/assets and installer everythingsearch.ico"""
import os
import sys

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
S = 1024
SIZES = [(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)]
TOP, BOT, INK = (236, 237, 239, 255), (214, 216, 220, 255), (72, 76, 83, 255)


def glyph(small):
    """Magnifier mask; its visible box is centred on the tile. Small sizes get thicker strokes."""
    r, ring, pen, end = (208, 92, 108, 600) if small else (200, 76, 92, 580)
    k = 2  # supersample
    m = Image.new("L", (S * k, S * k), 0)
    d = ImageDraw.Draw(m)
    o = (S - end) / 2  # the glyph fills a square of side `end`
    c = o + r
    tip = o + end - pen / 2
    start = c + (r - ring / 2) * 0.7071
    p = pen / 2
    d.line([start * k, start * k, tip * k, tip * k], fill=255, width=int(pen * k))
    d.ellipse([(tip - p) * k, (tip - p) * k, (tip + p) * k, (tip + p) * k], fill=255)
    d.ellipse([o * k, o * k, (c + r) * k, (c + r) * k], fill=255)
    i = r - ring
    d.ellipse([(c - i) * k, (c - i) * k, (c + i) * k, (c + i) * k], fill=0)
    return m.resize((S, S), Image.LANCZOS)


def icon(px=256):
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    for y in range(S):
        f = y / (S - 1)
        gd.line([(0, y), (S, y)], fill=tuple(int(TOP[i] + (BOT[i] - TOP[i]) * f) for i in range(4)))
    tile = Image.new("L", (S, S), 0)
    ImageDraw.Draw(tile).rounded_rectangle([48, 48, S - 48, S - 48], radius=230, fill=255)
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    im.paste(grad, (0, 0), tile)
    im.paste(Image.new("RGBA", (S, S), INK), (0, 0), glyph(px <= 24))
    return im


if __name__ == "__main__":
    frames = [icon(s[0]).resize(s, Image.LANCZOS) for s in SIZES]
    for out in ("bar/assets", "installer"):
        frames[-1].save(os.path.join(HERE, "..", out, "everythingsearch.ico"), sizes=SIZES, append_images=frames[:-1])
    if len(sys.argv) > 1:
        sheet = Image.new("RGBA", (560, 620), (30, 34, 46, 255))
        ImageDraw.Draw(sheet).rectangle([0, 310, 560, 620], fill=(243, 243, 243, 255))
        for row in (0, 310):
            sheet.alpha_composite(frames[-1], (20, row + 10))
            x = 290
            for s, fr in zip(SIZES[:7], frames):
                sheet.alpha_composite(fr, (x, row + 160 - s[0]))
                x += s[0] + 8
        sheet.save(sys.argv[1])
