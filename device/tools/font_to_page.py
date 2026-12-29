"""The phone page's font (src/sys/hotspot_font.h) from native/overlay/fonts, cut to
the letters of a keyboard. Needs fonttools and brotli (pip). From the repo's root:

    python device/tools/font_to_page.py
"""
import io
import pathlib

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = pathlib.Path(__file__).resolve().parents[2]
NAME = "Rajdhani-SemiBold.ttf"

options = subset.Options()
options.flavor = "woff2"
options.hinting = False
options.recalc_timestamp = False
font = TTFont(ROOT / "native/overlay/fonts" / NAME, recalcTimestamp=False)
cutter = subset.Subsetter(options)
cutter.populate(unicodes=range(0x20, 0x7F))
cutter.subset(font)
out = io.BytesIO()
subset.save_font(font, out, options)
data = out.getvalue()
rows = [", ".join("0x%02x" % b for b in data[i:i + 20]) for i in range(0, len(data), 20)]
(ROOT / "device/src/sys/hotspot_font.h").write_text(
    "// Made by tools/font_to_page.py from %s (OFL, NOTICE): not to be edited.\n"
    "#pragma once\n\n#include <stdint.h>\n\nnamespace spot {\n\nconstexpr uint8_t kFont[] = {\n    %s};\n\n}  // namespace spot\n"
    % (NAME, ",\n    ".join(rows)), encoding="utf-8", newline="\n")
print(len(data), "bytes")
