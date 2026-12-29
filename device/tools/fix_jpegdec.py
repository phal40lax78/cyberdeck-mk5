# A fix to JPEGDEC 1.8.5, made in the fetched copy before each build
# (platformio.ini, extra_scripts). JPEGDecodeMCU loads 32 bits on a 32-bit
# chip and tops them up at 16 used; a long Huffman code can then leave fewer
# than the coefficient's own bits, which are read as zeros. The block comes out
# too light or too dark: 106 blocks in 78 of the 168 frames the default skin had then.
# Upstream's master had the same lines on 2026-12-23.
import os

Import("env")  # noqa: F821

OLD = """            if (pZig < pEnd2 && usHuff)
            {
                ulCode = ulBits << ulBitOff;
"""
NEW = """            if (pZig < pEnd2 && usHuff)
            {
                if (ulBitOff + usHuff > REGISTER_WIDTH) // chatq: device/tools/fix_jpegdec.py
                {
                    pBuf += (ulBitOff >> 3);
                    ulBitOff &= 7;
                    ulBits = MOTOLONG(pBuf);
                }
                ulCode = ulBits << ulBitOff;
"""

path = os.path.join(
    env.subst("$PROJECT_LIBDEPS_DIR"), env.subst("$PIOENV"), "JPEGDEC", "src", "jpeg.inl"  # noqa: F821
)
with open(path, encoding="utf-8", errors="surrogateescape", newline="") as f:
    text = f.read()
eol = "\r\n" if "\r\n" in text else "\n"
old, new = OLD.replace("\n", eol), NEW.replace("\n", eol)
if text.count(new) != 2:
    if text.count(old) != 2:
        raise SystemExit("fix_jpegdec.py: jpeg.inl is not the one this fix is for")
    with open(path, "w", encoding="utf-8", errors="surrogateescape", newline="") as f:
        f.write(text.replace(old, new))
    print("fix_jpegdec.py: jpeg.inl fixed")
