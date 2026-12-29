"""Makes the firmware image the PC's program ships (docs/desk-device-spec.md 10.6).

    python device/tools/image.py <firmware.bin> [<out folder>]

<firmware.bin> is what `pio run -e esp32s3-175c` (the Character firmware) or
`-e esp32s3-175c-panel` (the Panel one) just built from this checkout: a plain
build, never a -dev one, which could be tapped over the cable. The out folder is
data/device-image by default, where tools/pack.ps1 looks. It gets

    chatq-device.bin    the app, as an update sends it
    chatq-device.json   fw, ui, proto, size, sha256, and `tree`, the git tree
                        of device/ it was built from

or, for the Panel firmware, chatq-device-panel.bin and .json. Run it once for
each of the two.

pack.ps1 packs it only while HEAD's device/ is that tree, so a change to the
firmware's source needs a new image, and nothing uncommitted may be in it.
"""

import hashlib
import json
import pathlib
import re
import subprocess
import sys

DESC = 32  # the app descriptor: after the image's and the first segment's headers
SLOT = 0x600000


def text(image, at, size):
    return image[at : at + size].split(b"\0")[0].decode("ascii", "replace")


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    repo = pathlib.Path(__file__).resolve().parents[2]
    image = pathlib.Path(sys.argv[1]).read_bytes()
    out = pathlib.Path(sys.argv[2]) if len(sys.argv) == 3 else repo / "data" / "device-image"

    def git(*args):
        return subprocess.run(
            ["git", "-C", str(repo), *args], check=True, capture_output=True, text=True
        ).stdout.strip()

    if git("status", "--porcelain", "--", "device"):
        sys.exit("image: device/ has uncommitted changes: commit them, build, then run this")
    source = (repo / "device" / "src" / "link" / "cable.h").read_text(encoding="utf-8")
    fw = re.search(r'#define CHATQ_FW "([^"]+)"', source).group(1)
    proto = int(re.search(r"kProto = (\d+);", source).group(1))

    if len(image) < DESC + 256 or image[0] != 0xE9 or image[12] != 9:
        sys.exit("image: not an ESP32-S3 app")
    if len(image) > SLOT:
        sys.exit("image: larger than its slot")
    if image[DESC : DESC + 4] != b"\x32\x54\xcd\xab" or text(image, DESC + 48, 32) != "chatq-device":
        sys.exit("image: not this firmware")
    said = text(image, DESC + 16, 32)
    if said != fw:
        sys.exit(f"image: it is firmware {said}, the source says {fw}: build it again")
    if b" reboot shot boot" in image:  # the `help` line of main.cpp
        sys.exit("image: this is the -dev build")

    uis = [u for u in ("character", "panel") if f"chatq-ui={u}\0".encode() in image]
    if len(uis) != 1:
        sys.exit("image: it does not say which of the two firmwares it is")
    name = "chatq-device" + ("-panel" if uis[0] == "panel" else "")

    out.mkdir(parents=True, exist_ok=True)
    facts = {
        "fw": fw,
        "ui": uis[0],
        "proto": proto,
        "size": len(image),
        "sha256": hashlib.sha256(image).hexdigest(),
        "tree": git("rev-parse", "HEAD:device"),
    }
    (out / f"{name}.bin").write_bytes(image)
    (out / f"{name}.json").write_text(json.dumps(facts) + "\n", encoding="utf-8")
    print(f"image: {uis[0]} firmware {fw}, {len(image)} bytes, {name}.bin in {out}")


main()
