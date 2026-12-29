#!/usr/bin/env python3
"""device/test/vectors_link.h from native/vectors/device-*.json,
device/test/vectors_pack.h from native/vectors/device-pack.json, and
device/test/vectors_answer.h from native/vectors/device-answer.json.

The firmware's test build (device/test/vectors_main.cpp) holds the C link code
and the pack reader (src/skin/pack.*) to the same bytes the Rust is held to
(desk-device-spec 13.1, "The C copies").

    python device/tools/vectors_to_c.py            writes the headers
    python device/tools/vectors_to_c.py --check    exit 1 if one is out of date

Bytes stay the vectors' lowercase hex, decoded on the device. A snap becomes
the text the C side must also make of its parsed struct (`dumpSnap`), so the
two read the same JSON independently. Standard library only; the output is the
same for the same cases.
"""

import base64
import json
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
VECTORS = os.path.join(HERE, "..", "..", "native", "vectors")
OUT = os.path.join(HERE, "..", "test", "vectors_link.h")
PACK_OUT = os.path.join(HERE, "..", "test", "vectors_pack.h")
ANSWER_OUT = os.path.join(HERE, "..", "test", "vectors_answer.h")

ACT_BITS = {"continue": 1, "dont": 2, "read": 4, "unread": 8, "snooze": 16,
            "open": 32, "archive": 64, "delete": 128}
# mood.rs's order
MOODS = ["idle", "ready", "pleased", "sad", "smug", "angry", "scared"]


def cases(name):
    with open(os.path.join(VECTORS, name + ".json"), "r", encoding="utf-8-sig") as f:
        return json.load(f)["cases"]


def lit(text):
    """A C string literal, ASCII only: other bytes as three octal digits."""
    out = []
    for b in text.encode("utf-8"):
        if b in (0x22, 0x5C):
            out.append("\\" + chr(b))
        elif 0x20 <= b < 0x7F and b != 0x3F:
            out.append(chr(b))
        else:
            out.append("\\%03o" % b)
    return '"' + "".join(out) + '"'


def flag(v):
    return "true" if v else "false"


def compact(v):
    return json.dumps(v, separators=(",", ":"), ensure_ascii=False)


def table(out, struct, fields, name, rows):
    """A struct type and its array. `fields` is [(C type, name)]."""
    if not rows:
        sys.exit("vectors_to_c: no %s cases" % name)
    out.append("struct %s {" % struct)
    out.extend("  %s %s;" % f for f in fields)
    out.append("};")
    out.append("static const %s %s[] = {" % (struct, name))
    for row in rows:
        assert len(row) == len(fields)
        out.append("    {" + ",\n     ".join(row) + "},")
    out.append("};")
    out.append("")


HANDSHAKE_OUT = [
    "hello", "welcome", "proof", "ready", "helloFrame", "welcomeFrame", "proofFrame", "readyFrame",
    "ka", "devProof", "pcProof", "ks", "encPc", "macPc", "encDev", "macDev",
]


def link(out):
    rows = {"handshake": [], "seal": [], "open": [], "head": [], "tamper": [], "welcome": []}
    for c in cases("device-link"):
        i, e, name = c["input"], c["expect"], lit(c["name"])
        op = i["op"]
        if op == "handshake":
            rows[op].append([name, lit(i["L"]), lit(i["np"]), lit(i["nd"])] + [lit(e[k]) for k in HANDSHAKE_OUT])
        elif op == "seal":
            rows[op].append([name, lit(i["enc"]), lit(i["mac"]), "%dULL" % i["counter"], lit(i["iv"]),
                             str(i["kind"]), lit(i["body"]), lit(e["frame"])])
        elif op == "open":
            rows[op].append([name, lit(i["enc"]), lit(i["mac"]), flag(i["from"] == "pc"), flag(i["ready"]),
                             "%dULL" % i["counter"], lit(i["frame"]), flag(e["ok"]), lit(e.get("end", "")),
                             lit(e.get("body", ""))])
        elif op == "head":
            rows[op].append([name, flag(i["from"] == "pc"), flag(i["ready"]), lit(i["head"]), flag(e["ok"]),
                             lit(e.get("end", ""))])
        elif op == "tamper":
            rows[op].append([name, lit(i["L"]), lit(i["np"]), lit(i["nd"]), flag(i["part"] == "hello"),
                             str(i["at"]), str(i["xor"]), lit(e["end"])])
        elif op == "welcome":
            rows[op].append([name, lit(i["text"]), flag(e["ok"]), lit(e.get("end", "")), lit(e.get("nd", ""))])
        else:
            sys.exit("vectors_to_c: device-link has a new op %r" % op)

    text = "const char*"
    table(out, "HandshakeCase",
          [(text, k) for k in ["name", "L", "np", "nd"] + HANDSHAKE_OUT],
          "kHandshake", rows["handshake"])
    table(out, "SealCase",
          [(text, "name"), (text, "enc"), (text, "mac"), ("uint64_t", "counter"), (text, "iv"),
           ("uint8_t", "kind"), (text, "body"), (text, "frame")], "kSeal", rows["seal"])
    table(out, "OpenCase",
          [(text, "name"), (text, "enc"), (text, "mac"), ("bool", "fromPc"), ("bool", "ready"),
           ("uint64_t", "counter"), (text, "frame"), ("bool", "ok"), (text, "end"), (text, "body")],
          "kOpen", rows["open"])
    table(out, "HeadCase",
          [(text, "name"), ("bool", "fromPc"), ("bool", "ready"), (text, "head"), ("bool", "ok"), (text, "end")],
          "kHead", rows["head"])
    table(out, "TamperCase",
          [(text, "name"), (text, "L"), (text, "np"), (text, "nd"), ("bool", "hello"), ("size_t", "at"),
           ("uint8_t", "flip"), (text, "end")], "kTamper", rows["tamper"])
    table(out, "WelcomeCase",
          [(text, "name"), (text, "text"), ("bool", "ok"), (text, "end"), (text, "nd")],
          "kWelcome", rows["welcome"])


def ble(out):
    """Frames cut to packets, and packets joined: the lists as hex, one item
    after another with a space between."""
    cuts, joins = [], []
    for c in cases("device-ble"):
        i, e, name = c["input"], c["expect"], lit(c["name"])
        if i["op"] == "cut":
            cuts.append([name, str(i["room"]), lit(" ".join(i["frames"])), lit(" ".join(e["packets"]))])
        elif i["op"] == "join":
            # an empty packet is no word of a list
            joins.append([name, lit(" ".join(p or "-" for p in i["packets"])), lit(e["bytes"]), lit(e["end"])])
        else:
            sys.exit("vectors_to_c: device-ble has a new op %r" % i["op"])
    text = "const char*"
    table(out, "CutCase", [(text, "name"), ("size_t", "room"), (text, "frames"), (text, "packets")], "kCut", cuts)
    table(out, "JoinCase", [(text, "name"), (text, "packets"), (text, "bytes"), (text, "end")], "kJoin", joins)


def dump(s):
    """The twin of dumpSnap in vectors_main.cpp: the fields the device keeps."""
    # the vectors stay within the struct's limits, so nothing here cuts
    assert len(s["rows"]) <= 128 and len(s["usage"]) <= 6 and len(s["reload"]) <= 3 and len(s["notes"]) <= 3
    lines = ["snap %d %d %s %s %d" % (s["at"], s["stale"], s["mood"], s["watcher"], s["more"])]
    lines.append("counts " + " ".join(str(s["counts"][k]) for k in (
        "waiting", "busy", "idle", "running", "queued", "needsInput", "cutOff", "unread")))
    for u in s["usage"]:
        assert len(u["w"]) <= 3
        exp = u["exp"] or {"reset": 0, "len": 0}
        back = -1 if u["back"] is None else u["back"]
        lines.append("usage %s %d %d %d %d %d" % (u["p"], u["old"], u["asof"] or 0, exp["reset"], exp["len"], back))
        for w in u["w"]:
            lines.append("w %s|%d|%d|%s|%d" % (w["l"], w["pct"], w["reset"] or 0, w["sev"], w["lim"]))
    for r in s["rows"]:
        assert len(r["k"]) <= 400
        bits = 0
        for a in r["acts"]:
            bits |= ACT_BITS[a]
        lines.append("row %s|%s|%s|%s|%s|%s|%d|%d|%d|%s|%s|%d|%d|%d" % (
            r["k"], r["kind"], r["st"], r["t"], r["f"], r["d"], r["since"] or 0, r["new"], bits,
            r["sg"], r["mk"], r["ck"]["from"] or 0, r["ck"]["to"] or 0, r.get("q", 0)))
    ask = s["ask"]
    if ask is not None:
        assert len(ask["titles"]) <= 5
        lines.append("ask %d %d %s" % (ask["count"], ask.get("deadline") or 0, ask["say"]))
        lines.extend("title " + t for t in ask["titles"])
    for r in s["reload"]:
        assert len(r["k"]) <= 128
        lines.append("reload %s|%s|%s|%s|%d" % (r["k"], r["text"], r["state"], r["window"], r["seen"]))
    lines.extend("note %s|%s|%s|%s|%d|%d" % (n["w"], n["t"], n["tone"], n["fig"], n["lit"], n["red"]) for n in s["notes"])
    return "".join(line + "\n" for line in lines)


def snapshots(out):
    rows = []
    for c in cases("device-snapshot"):
        op = c["input"]["op"]
        if op == "build":
            snaps = [c["expect"]]
        elif op == "reads":
            snaps = [s for s in c["expect"]["snaps"] if s is not None]
        else:
            sys.exit("vectors_to_c: device-snapshot has a new op %r" % op)
        for n, s in enumerate(snaps):
            name = c["name"] if len(snaps) == 1 else "%s #%d" % (c["name"], n + 1)
            rows.append([lit(name), lit(compact(s)), lit(dump(s))])
    text = "const char*"
    table(out, "SnapCase", [(text, "name"), (text, "json"), (text, "dump")], "kSnap", rows)


def acts(out):
    """Each act a device could write, as writeAct must write it, and each ack."""
    writes, acks = {}, {}
    for c in cases("device-acts"):
        for spec in c["input"]["acts"]:
            a = spec["act"]
            words = [a.get(k, "") for k in ("verb", "key", "arg")]
            if not isinstance(a.get("n"), int) or "verb" not in a or not all(isinstance(w, str) for w in words):
                continue  # not a message the writer can make
            body = {"t": "act", "n": a["n"], "verb": words[0]}
            if words[1]:
                body["key"] = words[1]
            if words[2]:
                body["arg"] = words[2]
            writes.setdefault(compact(body), [lit(c["name"]), "%dU" % a["n"]] + [lit(w) for w in words])
        for e in c["expect"]:
            k = e["ack"]
            if k is not None:
                acks.setdefault(compact(k), [lit(c["name"]), "%dLL" % k["n"], flag(k["ok"]), lit(k["say"])])
    text = "const char*"
    table(out, "ActCase",
          [(text, "name"), ("uint32_t", "n"), (text, "verb"), (text, "key"), (text, "arg"), (text, "json")],
          "kAct", [row + [lit(body)] for body, row in writes.items()])
    table(out, "AckCase",
          [(text, "name"), ("int64_t", "n"), ("bool", "ok"), (text, "say"), (text, "json")],
          "kAck", [row + [lit(body)] for body, row in acks.items()])


def talk(out):
    """The lines and the question menu (device-talk.json): each PC body with
    what a reader of it gets, as text (`dumpSay`, `dumpTalk`), and each device
    body."""
    with open(os.path.join(VECTORS, "device-talk.json"), "r", encoding="utf-8-sig") as f:
        v = json.load(f)
    say = []
    for c in v["say"]:
        w = c["want"]
        dump = "say %d %d %d %s %s %s\n" % (w["id"], w["holdMs"], w["endMs"], w["mood"], w["pri"], w["name"])
        say.append([lit(c["body"]), lit(dump + "".join("box %s\n" % b for b in w["boxes"]))])
    menu = []
    for c in v["talk"]:
        w = c["want"]
        dump = "talk %d %d %s %s|%s\n" % (w["n"], w["lit"], w["mood"], w["name"], w["text"])
        menu.append([lit(c["body"]), lit(dump + "".join("row %d %s\n" % (r["main"], r["t"]) for r in w["rows"]))])
    text = "const char*"
    table(out, "SayCase", [(text, "json"), (text, "dump")], "kSay", say)
    table(out, "SayEndCase", [(text, "json"), ("int64_t", "id")], "kSayEnd",
          [[lit(c["body"]), "%dLL" % c["id"]] for c in v["sayEnd"]])
    table(out, "TalkCase", [(text, "json"), (text, "dump")], "kTalk", menu)
    table(out, "TalkEndCase", [(text, "json")], "kTalkEnd", [[lit(c["body"])] for c in v["talkEnd"]])
    table(out, "SaidCase", [("int64_t", "id"), (text, "how"), (text, "json")], "kSaid",
          [["%dLL" % c["id"], lit(c["how"]), lit(c["body"])] for c in v["said"]])
    table(out, "TalkOutCase", [(text, "what"), ("int64_t", "n"), ("int", "row"), (text, "json")], "kTalkOut",
          [[lit(c["do"]), "%dLL" % c.get("n", -1), str(c.get("row", -1)), lit(c["body"])] for c in v["talkOut"]])


def make():
    out = [
        "// Generated by device/tools/vectors_to_c.py from native/vectors/device-*.json.",
        "// Do not edit; run it again.",
        "#pragma once",
        "",
        "#include <stddef.h>",
        "#include <stdint.h>",
        "",
    ]
    link(out)
    ble(out)
    snapshots(out)
    acts(out)
    talk(out)
    return "\n".join(out)


def worn(moods, fallback, want):
    """The face rule (spec 9.5); "-" when the pack has none of them."""
    for m in (want, fallback.get(want), "ready", "idle"):
        if m in moods:
            return m
    return "-"


def pack_dump(e):
    """The twin of dumpPack in vectors_main.cpp: what the reader keeps."""
    lines = ["pack %s %s %s" % (e["id"], e["src"], e["box"][1:].lower())]
    for m in MOODS:
        if m in e["moods"]:
            c = e["moods"][m]
            lines.append("mood %s %d %d %d %d" % (m, c["first"], c["frames"], c["fps"], c["play"] == "pingpong"))
    if e["swap"]:
        lines.append("swap %d %d %d" % tuple(e["swap"][k] for k in ("first", "frames", "fps")))
    lines.extend("frame %d %d" % (f["at"], f["size"]) for f in e["frames"])
    lines.extend("face %s %s" % (m, worn(e["moods"], e["fallback"], m)) for m in MOODS)
    return "".join(line + "\n" for line in lines)


def small_pack(moods, fallback):
    """A pack that has these moods, one frame for all, for a face case (which
    gives no file of its own). The hash is zeros: the reader does not read it."""
    clip = {"first": 0, "frames": 1, "fps": 1, "play": "loop"}
    text = compact({"v": 1, "id": "face", "moods": {m: clip for m in moods}, "fallback": fallback}).encode("utf-8")
    head = b"CQSK" + struct.pack("<HHII", 1, 0, len(text), 1)
    table = struct.pack("<II", len(head) + len(text) + 8, 1)
    return head + text + table + b"x" + bytes(32)


def pack():
    rows = {op: [] for op in ("good", "bad", "face", "frame_at")}
    for c in cases("device-pack"):
        i, e, name = c["input"], c["expect"], lit(c["name"])
        op = i["op"]
        if op == "good":
            rows[op].append([name, lit(base64.b64decode(i["pack"]).hex()), lit(pack_dump(e))])
        elif op == "bad":
            assert not e["ok"]
            rows[op].append([name, lit(base64.b64decode(i["pack"]).hex())])
        elif op == "face":
            rows[op].append([name, lit(small_pack(i["moods"], i["fallback"]).hex()), lit(i["want"]), lit(e["face"])])
        elif op == "frame_at":
            rows[op].append([name, flag(i["play"] == "pingpong"), str(i["frames"]), "%dULL" % i["step"],
                             str(e["frame"])])
        else:
            sys.exit("vectors_to_c: device-pack has a new op %r" % op)

    out = [
        "// Generated by device/tools/vectors_to_c.py from native/vectors/device-pack.json.",
        "// Do not edit; run it again.",
        "#pragma once",
        "",
        "#include <stdint.h>",
        "",
    ]
    text = "const char*"
    table(out, "GoodPackCase", [(text, "name"), (text, "pack"), (text, "dump")], "kGoodPack", rows["good"])
    table(out, "BadPackCase", [(text, "name"), (text, "pack")], "kBadPack", rows["bad"])
    table(out, "FaceCase", [(text, "name"), (text, "pack"), (text, "want"), (text, "face")], "kFace", rows["face"])
    table(out, "FrameAtCase",
          [(text, "name"), ("bool", "pingpong"), ("uint32_t", "frames"), ("uint64_t", "step"), ("uint32_t", "frame")],
          "kFrameAt", rows["frame_at"])
    return "\n".join(out)


def answers():
    rows = []
    for c in cases("device-answer"):
        i, e = c["input"], c["expect"]
        permit = i["op"] == "permit"
        picks = (i.get("picks", []) + [0] * 4)[:4]
        rows.append([lit(c["name"]), flag(permit), flag(i.get("allow", False)), lit(i["akey"]),
                     lit(i.get("mid", "")), lit(i["iv"]), lit(i["nonce"]), "%dLL" % i["ts"],
                     "{%s}" % ", ".join(map(str, picks)), "%dU" % i["n"], lit(compact(i["cards"])),
                     lit(e["raw"]), lit(e["ans"])])
    out = [
        "// Generated by device/tools/vectors_to_c.py from native/vectors/device-answer.json.",
        "// Do not edit; run it again.",
        "#pragma once",
        "",
        "#include <stdint.h>",
        "",
    ]
    text = "const char*"
    table(out, "AnswerCase",
          [(text, "name"), ("bool", "permit"), ("bool", "allow"), (text, "akey"), (text, "mid"), (text, "iv"),
           (text, "nonce"), ("int64_t", "ts"), ("uint8_t", "picks[4]"), ("uint32_t", "n"), (text, "cards"),
           (text, "raw"), (text, "ans")], "kAnswer", rows)
    return "\n".join(out)


def main(argv):
    if argv not in ([], ["--check"]):
        sys.exit("usage: vectors_to_c.py [--check]")
    stale = 0
    for path, text in ((OUT, make()), (PACK_OUT, pack()), (ANSWER_OUT, answers())):
        where = os.path.relpath(path, os.path.join(HERE, "..", "..")).replace(os.sep, "/")
        if argv:
            try:
                # text mode: a CRLF checkout compares equal
                with open(path, "r", encoding="utf-8") as f:
                    old = f.read()
            except OSError:
                old = None
            if old != text:
                print("%s is out of date: run device/tools/vectors_to_c.py" % where)
                stale = 1
            else:
                print("%s is current" % where)
        else:
            with open(path, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
            print("wrote %s" % where)
    return stale


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
