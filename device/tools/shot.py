"""Saves the device's screen as a PNG over the USB cable (dev build only).

Usage: python shot.py <port> <out.png> [command ...]
Each command ("boot", "tap 233 300") is sent first, with a moment to settle.
"""
import base64
import re
import struct
import sys
import time
import zlib

import serial

SETTLE_S = 0.8
SHOT_S = 20


def send(port, text):
    port.write((text + "\n").encode())
    port.flush()


def read_rows(port):
    """The rows of one shot, by number, and the screen's size."""
    rows, size, buf = {}, None, b""
    end = time.monotonic() + SHOT_S
    while time.monotonic() < end:
        buf += port.read(65536)
        *lines, buf = buf.split(b"\n")
        for line in lines:
            text = line.decode("ascii", "replace").strip()
            if m := re.fullmatch(r"shot: (\d+) (\d+)", text):
                size = int(m[1]), int(m[2])
            elif text == "shot: end":
                return rows, size
            elif size and (m := re.fullmatch(r"#(\d+) ([A-Za-z0-9+/=]+)", text)):
                try:
                    row = base64.b64decode(m[2], validate=True)
                except ValueError:
                    continue
                if len(row) == size[0] * 2:
                    rows[int(m[1])] = row
    return rows, size


def png(rows, width, height):
    """RGB565 rows to a PNG, grey outside the round glass."""
    raw, r = bytearray(), width / 2
    for y in range(height):
        raw.append(0)
        for x, (v,) in enumerate(struct.iter_unpack("<H", rows[y])):
            if (x + 0.5 - r) ** 2 + (y + 0.5 - r) ** 2 > r * r:
                raw += b"\x60\x60\x60"
            else:
                raw += bytes(((v >> 11) * 255 // 31, (v >> 5 & 63) * 255 // 63, (v & 31) * 255 // 31))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(raw))) + chunk(b"IEND", b"")


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    port = serial.Serial()
    port.port, port.baudrate, port.timeout = sys.argv[1], 115200, 0.1
    # both lines low, so opening the port does not reset the chip
    port.dtr = port.rts = False
    port.open()
    with port:
        for command in sys.argv[3:]:
            send(port, command)
            time.sleep(SETTLE_S)
        port.reset_input_buffer()
        send(port, "shot")
        rows, size = read_rows(port)
    if not size:
        sys.exit("no shot came: is the dev build (esp32s3-175c-dev) on the device?")
    if len(rows) != size[1]:
        sys.exit(f"{size[1] - len(rows)} of {size[1]} rows were lost, try again")
    with open(sys.argv[2], "wb") as f:
        f.write(png(rows, *size))
    print(f"{sys.argv[2]}: {size[0]}x{size[1]}")


main()
