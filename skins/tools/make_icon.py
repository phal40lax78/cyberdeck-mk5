"""Make the extension's icon and the built-in tray still.

Writes extension/icon.png, the icon of the Marketplace, of Join alerts and
of the Claude Desktop pack, at 256 px, scaled from
icon-master.png beside this script: a circuit blade in a yellow plate,
standing in a cradle. The master was generated with Higgsfield from the
older icon; it holds no logo, no lettering and no game art.
To change the icon, replace the master and run this again.

Writes native/overlay/icon.ico from the same master, the icon of
chatq-overlay.exe and so of the Start menu's shortcut: each size Windows
asks for scaled on its own, since Windows shrinks a 256 px one badly.

Writes skins/default/stills/tray.png too, the built-in skin's tray still,
which the native panel's tray shows (trayicon.still_of). That one is
drawn from code (make_chip.chip): the same blade with fewer parts, clear
of the tray's state dot.

Usage: python -I -X utf8 skins/tools/make_icon.py
make_default.py writes the still as well, since it clears skins/default/
first.
"""
import os
import sys

from PIL import Image, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)            # -I leaves the script's folder off the path
import make_chip as mc             # noqa: E402

ROOT = mc.ROOT
MASTER = os.path.join(HERE, "icon-master.png")
N = 256                             # the Marketplace wants at least 128, never an SVG
MARGIN = 0.02                       # clear on each side, in parts of N
# 16, 24, 32 and 48 px at 100% to 400% display scaling
ICO_SIZES = (16, 20, 24, 28, 32, 36, 40, 48, 56, 60, 64, 72, 80, 96, 128, 256)


def icon(n=N):
    """The master, cut to what is drawn and centred in n px square."""
    img = Image.open(MASTER).convert("RGBA")
    # near-clear pixels carry leftover colour: clear them before measuring
    img.putalpha(img.getchannel("A").point(lambda a: 0 if a < 16 else a))
    img = img.crop(img.getchannel("A").getbbox())
    side = round(n * (1 - 2 * MARGIN))
    sc = side / max(img.size)
    img = img.resize((round(img.width * sc), round(img.height * sc)), Image.LANCZOS)
    out = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    out.paste(img, ((n - img.width) // 2, (n - img.height) // 2))
    return out


def write_ico():
    out = os.path.join(ROOT, "native", "overlay", "icon.ico")
    # a small one loses its lines to the scaling: some edge put back
    ims = [icon(n) if n > 64 else icon(n).filter(ImageFilter.UnsharpMask(0.6, 70, 0))
           for n in ICO_SIZES]
    ims[-1].save(out, sizes=[(n, n) for n in ICO_SIZES], append_images=ims[:-1])
    print("wrote " + out)


def main():
    out = os.path.join(ROOT, "extension", "icon.png")
    icon().save(out, optimize=True)
    print("wrote " + out)
    print("now put its git hash in the Join icon's address: ChatqJoinIcon in"
          " src/phone.ps1 and JOIN_ICON in the two Rust files")

    write_ico()
    mc.write_still()


if __name__ == "__main__":
    main()
