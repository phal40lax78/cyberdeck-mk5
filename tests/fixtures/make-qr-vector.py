#!/usr/bin/env python
"""Makes tests/fixtures/qr-vector.json: QR symbols a known encoder drew, for
the pure-PowerShell encoder in src/phone.ps1 (New-ChatqQrCode) to match bit
for bit. Run at development time only, like the make-*.js scripts; the test
reads the JSON and needs neither Python nor OpenCV.

The encoder is OpenCV's cv2.QRCodeEncoder (byte mode, error correction L,
one version per case); cv2.QRCodeDetector decodes every symbol back to its
text before it is written, so a vector is a symbol a reader accepts.

OpenCV's own mask choice is NOT the reference: over random texts its
automatic mask disagreed with the ISO 18004 penalty minimum now and then.
So each case records the mask OpenCV used (read back from the format bits),
and the test forces that mask. Which mask is the best one is tested apart,
by hand-computed penalties (tests/sections/phone.ps1).

    python tests/fixtures/make-qr-vector.py                  (writes the JSON)
    python tests/fixtures/make-qr-vector.py --decode <json>  (decodes dumped
        matrices: {"cases": [{"name", "text", "rows": ["0101..", ..]}]} -
        the proof, run on a PowerShell encoder's automatic masks, that a
        mask OpenCV did not pick still decodes)

Needs: pip install opencv-python
"""
import hashlib
import json
import os
import sys

import cv2
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, 'qr-vector.json')
BORDER = 2   # the white modules OpenCV draws around the symbol

# the valid format words: error correction L is 01, then the mask
def format_word(mask):
    data = (1 << 3) | mask
    rem = data
    for _ in range(10):
        rem = (rem << 1) ^ ((rem >> 9) * 0x537)
    return ((data << 10) | rem) ^ 0x5412


def filler(n, seed):
    # n printable ASCII bytes, the same on every run
    out = b''
    i = 0
    while len(out) < n:
        out += hashlib.sha256(('%s-%d' % (seed, i)).encode()).hexdigest().encode()
        i += 1
    return out[:n].decode('ascii')


def encode(text, version):
    p = cv2.QRCodeEncoder_Params()
    p.version = version
    p.correction_level = cv2.QRCODE_ENCODER_CORRECT_LEVEL_L
    p.mode = cv2.QRCODE_ENCODER_MODE_BYTE
    img = cv2.QRCodeEncoder.create(p).encode(text)
    return img


def to_rows(img):
    h, w = img.shape
    inner = img[BORDER:h - BORDER, BORDER:w - BORDER]
    return [''.join('1' if v == 0 else '0' for v in row) for row in inner]


def mask_of(rows):
    # the first copy of the format bits, in the order ISO 18004 lays them
    size = len(rows)
    def m(x, y):
        return int(rows[y][x])
    bits = 0
    for i in range(6):
        bits |= m(8, i) << i
    bits |= m(8, 7) << 6
    bits |= m(8, 8) << 7
    bits |= m(7, 8) << 8
    for i in range(9, 15):
        bits |= m(14 - i, 8) << i
    # the second copy
    b2 = 0
    for i in range(8):
        b2 |= m(size - 1 - i, 8) << i
    for i in range(8, 15):
        b2 |= m(8, size - 15 + i) << i
    assert bits == b2, 'the two format copies differ'
    for mask in range(8):
        if format_word(mask) == bits:
            return mask
    raise SystemExit('format bits %s are no error correction L word' % bin(bits))


def render(rows, scale=8, quiet=4):
    size = len(rows)
    img = np.full(((size + 2 * quiet) * scale,) * 2, 255, np.uint8)
    for y, row in enumerate(rows):
        for x, c in enumerate(row):
            if c == '1':
                y0 = (y + quiet) * scale
                x0 = (x + quiet) * scale
                img[y0:y0 + scale, x0:x0 + scale] = 0
    return img


def decode(rows):
    # OpenCV's detector is moody about a synthetic image: some scales of the
    # same symbol read and some do not, so a few scales and both detectors
    # are tried; what any of them reads is what it reads
    detectors = [cv2.QRCodeDetector(), cv2.QRCodeDetectorAruco()]
    for scale in (4, 6, 3, 5, 8, 10):
        img = render(rows, scale)
        for d in detectors:
            text, _, _ = d.detectAndDecode(img)
            if text:
                return text
    return ''


def pair_link():
    pv = json.load(open(os.path.join(HERE, 'pair-vector.json'), encoding='utf8'))
    return ('https://phal40lax78.github.io/cyberdeck-mk5/reply.html#v=2&m=pair'
            '&s=https%3A%2F%2Fntfy.sh&t=chatq-abcdefghijklmnopqrstuvwx&a=' + pv['pid'] +
            '&n=' + pv['modulus'] + '&x=' + pv['exponent'] + '&h=TEST-PC')


def make():
    cases = [
        ('20 bytes: version 2', filler(20, 'v2'), 2),
        ('154 bytes: version 7 to the last byte (version info, the terminator just fits)', filler(154, 'v7'), 7),
        ('155 bytes: version 8', filler(155, 'v8'), 8),
        ('300 bytes: version 11 (the 16-bit count, four blocks)', filler(300, 'v11'), 11),
        ('the pairing link of pair-vector.json: version 15 (two block sizes)', pair_link(), 15),
        ('858 bytes: version 20 to the last byte', filler(858, 'v20'), 20),
    ]
    out = []
    for name, text, version in cases:
        rows = to_rows(encode(text, version))
        size = 4 * version + 17
        assert len(rows) == size and all(len(r) == size for r in rows), name
        got = decode(rows)
        assert got == text, '%s: decodes to %r' % (name, got[:40])
        out.append({'name': name, 'text': text, 'version': version, 'mask': mask_of(rows), 'rows': rows})
    doc = {
        'encoder': 'opencv-python %s, QRCodeEncoder, byte mode, error correction L' % cv2.__version__,
        'cases': out,
    }
    with open(OUT, 'w', encoding='utf8', newline='\n') as f:
        json.dump(doc, f, indent=1)
        f.write('\n')
    print('wrote %s: %s' % (OUT, ', '.join('v%d mask %d' % (c['version'], c['mask']) for c in out)))


def decode_file(path):
    doc = json.load(open(path, encoding='utf8'))
    bad = 0
    for c in doc['cases']:
        got = decode(c['rows'])
        ok = got == c['text']
        bad += 0 if ok else 1
        print('%s  %s' % ('ok  ' if ok else 'FAIL', c['name']))
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    if len(sys.argv) == 3 and sys.argv[1] == '--decode':
        decode_file(sys.argv[2])
    else:
        make()
