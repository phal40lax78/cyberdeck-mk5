"""Draw the tray logo, from code alone.

The extension icon's circuit blade (icon-master.png, make_icon.py) cut
down to what 16 px can hold: a cyan blade leaned a little right, notched
down its left edge, gold contacts across its top; a yellow plate over its
lower right with a green slot; a dark cradle under it, edged in green; a
thick dark outline round every part, which keeps it on a light ground. No
letters, no logo, no third-party art: drawn here with PIL under the repo's
MIT licence.

The tray shows it at 16 to 64 px under the state dot, which covers the
bottom right quarter (trayicon.picture), so it is set left and the dot
misses the blade. Drawn at SS times its size and box-scaled down.

Usage: python -I -X utf8 skins/tools/make_chip.py
Writes skins/default/stills/tray.png, the built-in skin's tray still
(docs/skin-pack.md). make_icon.py and make_default.py write that still
too (write_still).
"""
import os

from PIL import Image, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
STILL = os.path.join(ROOT, "skins", "default", "stills", "tray.png")

SS = 8                              # supersampling factor for the drawing
STILL_N = 128                       # the tray still: twice the largest tray icon

BLADE = (0, 240, 255, 255)          # the icon's cyan
BLADE_LO = (0, 150, 172, 255)       # its right side, in shade
BLADE_HI = (150, 250, 255, 255)     # its lit left edge
GOLD = (255, 186, 44, 255)          # the contacts
YELLOW = (252, 238, 10, 255)        # the plate
YELLOW_LO = (184, 162, 0, 255)      # its right side
GREEN = (57, 255, 20, 255)          # the slot and the cradle's edge
CRADLE = (66, 68, 76, 255)
LINE = (10, 6, 16, 255)             # the outline

# Upright, before the lean, in sixteenths of the icon's side, y down.
BOARD = [(2, 0), (7, 0), (8.4, 1.4), (8.4, 14), (2, 14), (2, 8.6), (1.2, 7.6),
         (1.2, 5.6), (2.1, 5.6), (2.1, 4.3), (1.2, 4.3), (1.2, 3.1),
         (2.1, 3.1), (2.1, 1.8), (1.2, 1.8), (1.2, 0.8)]
CONTACTS = [(2.9, 0, 4, 2.3), (4.5, 0, 5.6, 2.3), (6.1, 0, 7.2, 2.3)]
PLATE = [(6.4, 5), (8.8, 5), (8.8, 14), (4.2, 14), (4.2, 11), (5.1, 10), (5.1, 6.4)]
SLOT = (6.1, 7.4, 7.4, 12.2)
BASE = [(1, 13.3), (9, 13.3), (9.7, 14.2), (9.7, 16.2), (0.4, 16.2), (0.4, 14.2)]
EDGE = (1.4, 14.5, 8.7, 15.6)
JOIN = 0.35                         # the line between parts, each side of it
OUTLINE = 0.55                      # the line round the whole
TILT = -14                          # degrees, negative leans its top right
FIT = (0.01, 0.01, 0.64, 0.99)      # the box it is scaled into after: left of the dot


def chip(n):
    """The logo, n px square, straight RGBA on a clear ground."""
    w = n * SS
    u = w / 16                          # one sixteenth
    o = w // 2                          # drawn on a canvas twice the side, so the lean cuts nothing
    img = Image.new("RGBA", (w + 2 * o, w + 2 * o), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    def p(pts):
        return [(x * u + o, y * u + o) for x, y in pts]

    def box(b):
        return p([(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])])

    def lined(pts, fill):
        d.line(pts + pts[:2], fill=LINE, width=round(2 * JOIN * u), joint="curve")
        d.polygon(pts, fill=fill)

    lined(p(BOARD), BLADE)
    d.polygon(box((2.1, 0, 2.6, 14)), fill=BLADE_HI)
    d.polygon(p([(7.4, 0.4), (8.4, 1.4), (8.4, 14), (7.4, 14)]), fill=BLADE_LO)
    for c in CONTACTS:
        lined(box(c), GOLD)
    lined(p(PLATE), YELLOW)
    d.polygon(box((8.1, 5, 8.8, 14)), fill=YELLOW_LO)
    lined(box(SLOT), GREEN)
    lined(p(BASE), CRADLE)
    d.polygon(box(EDGE), fill=GREEN)

    img = img.rotate(TILT, resample=Image.BICUBIC)

    # the outline: the whole shape grown a little, in dark, under it
    alpha = img.getchannel("A")
    grown = alpha.filter(ImageFilter.GaussianBlur(OUTLINE * u / 2)).point(lambda a: 255 if a > 8 else 0)
    out = Image.new("RGBA", img.size, LINE)
    out.putalpha(grown)
    out.alpha_composite(img)

    # the whole of it, outline and all, scaled into its fit box and centred there
    out = out.crop(grown.getbbox())
    fx0, fy0, fx1, fy1 = FIT
    bw, bh = (fx1 - fx0) * w, (fy1 - fy0) * w
    sc = min(bw / out.width, bh / out.height)
    out = out.resize((round(out.width * sc), round(out.height * sc)), Image.LANCZOS)
    sq = Image.new("RGBA", (w, w), (0, 0, 0, 0))
    sq.paste(out, (round(fx0 * w + (bw - out.width) / 2), round(fy0 * w + (bh - out.height) / 2)))
    return sq.resize((n, n), Image.BOX)


def write_still(path=STILL, n=STILL_N):
    """The logo at n px as the PNG at path: the built-in skin's tray still."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    chip(n).save(path, optimize=True)
    print("wrote " + path)


if __name__ == "__main__":
    write_still()
