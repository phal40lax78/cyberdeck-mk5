"""Build the Ferris skin pack (data/skins/ferris/) from nothing but code.

Ferris the crab, the Rust mascot, is in the public domain (rustacean.net,
Karen Rustad Tolva); this drawing of him is ours, made here with PIL, and
CC0. One sprite atlas per mood, 24 frames of 320x256 at 15 fps, 6 per row.
His lines are EVENTS, STATUS and DIALOG below, set into
the shape of skins/default/lines.json, so every event the default says he
says too, with the same slots.

Usage: python -I -X utf8 skins/tools/make_ferris.py [out-dir]
Writes {skin.json,lines.json,LICENSE,stills/tray.png,moods/<mood>.png,
moods/<mood>.json} to out-dir, data/skins/ferris/ if none is given. Run it again after an
edit: it replaces the folder. The format is docs/skin-pack.md.
"""
import json
import math
import os
import re
import shutil
import sys

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)            # -I leaves the script's folder off the path
from make_default import MOODS, write_json  # noqa: E402
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "data", "skins", "ferris")

FW, FH = 320, 256                   # one frame, atlas pixels
SS = 4                              # supersampling factor for the drawing
FRAMES, FPS, COLS = 24, 15, 6
INK = (20, 12, 8, 255)              # eyes, mouth, brows
PUPIL = (35, 48, 60, 255)            # a dot with no fill of its own
SHADOW = (0, 0, 0, 60)
EDGE = (150, 40, 0, 255)            # outline
WHITE = (255, 255, 255, 255)
BODY = {                            # shell tint per mood
    "idle": (247, 76, 0), "ready": (247, 80, 0), "pleased": (250, 92, 10),
    "sad": (214, 86, 40), "smug": (247, 76, 0), "angry": (226, 40, 16),
    "scared": (240, 98, 30),
}


def s(v):
    return int(round(v * SS))


def line(d, pts, w, fill=PUPIL):
    d.line([(s(x), s(y)) for x, y in pts], fill=fill, width=s(w), joint="curve")
    r = s(w) / 2
    for x, y in (pts[0], pts[-1]):  # round caps
        d.ellipse([s(x) - r, s(y) - r, s(x) + r, s(y) + r], fill=fill)


def arc_pts(cx, cy, rx, ry, a0, a1, n=14):
    return [(cx + rx * math.cos(math.radians(a0 + (a1 - a0) * i / n)),
             cy + ry * math.sin(math.radians(a0 + (a1 - a0) * i / n))) for i in range(n + 1)]


def dot(d, x, y, rx, ry, fill=PUPIL):
    d.ellipse([s(x - rx), s(y - ry), s(x + rx), s(y + ry)], fill=fill)


def blink_open(t, at):
    """1 = open, 0 = shut; a short blink centred on loop position `at`."""
    d = abs(((t - at + 0.5) % 1.0) - 0.5)
    return 1.0 if d > 0.045 else max(0.08, d / 0.045)


def shell(cx, cy, rx, ry, spikes=9, depth=9.0):
    """The body outline: a squat oval whose upper half carries a row of spikes."""
    pts = []
    n = 180
    for k in range(n):
        a = 2 * math.pi * k / n
        x, y = math.cos(a), math.sin(a)
        r = 1.0
        if y < 0:                   # top half (screen y up): a triangle wave of spikes
            u = (a - math.pi) / math.pi * spikes
            tri = 1 - 2 * abs((u % 1.0) - 0.5)
            r += depth / ry * tri * min(1.0, -y * 3)
        pts.append((s(cx + rx * x * r), s(cy + ry * (y if y < 0 else y * 0.8) * r)))
    return pts


def claw(d, x, y, r, gap_dir, gap, fill):
    """A pincer: a disc with a wedge cut out, the wedge `gap` degrees wide."""
    d.pieslice([s(x - r), s(y - r), s(x + r), s(y + r)],
               gap_dir + gap / 2, gap_dir + 360 - gap / 2, fill=fill, outline=EDGE, width=s(3))


def frame(mood, i, scale=1):
    t = i / FRAMES
    img = Image.new("RGBA", (FW * SS, FH * SS), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    tau = 2 * math.pi * t
    cx, bob = 160.0, 0.0
    lift = (0.0, 0.0)               # claw rise, left and right
    gap = (50.0, 50.0)              # pincer opening, degrees
    if mood == "idle":
        bob = 3.0 * math.sin(tau)
        lift = (2 * math.sin(tau), 2 * math.sin(tau + 1))
    elif mood == "ready":
        bob = 2.0 * math.sin(2 * tau)
        lift = (18.0, 18.0)
        gap = (60.0, 60.0)
    elif mood == "pleased":
        bob = -8.0 * abs(math.sin(2 * tau))
        lift = (28 + 10 * math.sin(4 * tau), 28 - 10 * math.sin(4 * tau))
        gap = (70.0, 70.0)
    elif mood == "sad":
        bob = 6.0 + 1.5 * math.sin(tau)
        lift = (-22.0, -22.0)
        gap = (12.0, 12.0)
    elif mood == "smug":
        bob = 1.5 * math.sin(tau)
        lift = (0.0, 30 + 4 * math.sin(2 * tau))
        gap = (30.0, 40 + 25 * abs(math.sin(2 * tau)))
    elif mood == "angry":
        cx += 2.5 * math.sin(tau * 6)
        bob = 1.0 * math.sin(tau * 3)
        snap = 8 + 62 * abs(math.sin(tau * 4))
        lift = (24.0, 24.0)
        gap = (snap, snap)
    elif mood == "scared":
        cx += 2.0 * math.sin(tau * 8)
        bob = 1.0 * math.sin(tau * 4)
        lift = (36.0, 36.0)
        gap = (8.0, 8.0)
    cy = 150.0 + bob
    body = BODY[mood] + (255,)

    # ground shadow stays put while the body bobs
    sh = 1.0 - 0.10 * (bob / 6.0)
    d.ellipse([s(160 - 92 * sh), s(238), s(160 + 92 * sh), s(250)], fill=SHADOW)

    # legs: three a side, under the shell
    for side in (-1, 1):
        for k, (dx, ex) in enumerate(((40, 70), (60, 92), (78, 112))):
            sway = 2 * math.sin(tau * 2 + k + side)
            line(d, [(cx + side * dx, cy + 26), (cx + side * (ex - 6), cy + 50 + sway),
                     (cx + side * ex, cy + 76 - k * 6)], 7, fill=EDGE)

    # arms and claws, behind the shell's edge
    for side, up, g in ((-1, lift[0], gap[0]), (1, lift[1], gap[1])):
        hx, hy = cx + side * 124, cy - 22 - up
        line(d, [(cx + side * 80, cy + 4), (cx + side * 108, hy + 22), (hx, hy)], 10, fill=EDGE)
        claw(d, hx, hy, 24, -90 + side * 35, g, body)

    # the shell
    d.polygon(shell(cx, cy, 96, 56), fill=body, outline=EDGE, width=s(4))

    ey, ex = cy - 18, (cx - 30, cx + 30)
    my = cy + 14
    o = blink_open(t, 0.55 if mood == "idle" else 0.3) if mood in ("idle", "ready", "sad", "smug", "angry") else 1.0

    def eyes(r=11.0, dy=0.0, pupil=True):
        for x in ex:
            dot(d, x, ey + dy, r, (r + 2) * o)
            if pupil and o > 0.5:
                dot(d, x + 3, ey + dy - 4, 3.5, 3.5, fill=WHITE)

    if mood == "idle":
        eyes()
        d.chord([s(cx - 12), s(my - 8), s(cx + 12), s(my + 8)], 0, 180, fill=INK)
    elif mood == "ready":
        eyes(12)
        d.chord([s(cx - 16), s(my - 10), s(cx + 16), s(my + 12)], 0, 180, fill=INK)
    elif mood == "pleased":
        for x in ex:
            line(d, arc_pts(x, ey + 6, 11, 11, 205, 335), 5, fill=INK)
        d.chord([s(cx - 22), s(my - 12), s(cx + 22), s(my + 18)], 0, 180, fill=INK)
        d.chord([s(cx - 10), s(my + 4), s(cx + 10), s(my + 16)], 0, 180, fill=(232, 90, 110, 255))  # tongue
    elif mood == "sad":
        eyes(10, 3)
        line(d, [(ex[0] - 12, ey - 14), (ex[0] + 10, ey - 20)], 4, fill=INK)
        line(d, [(ex[1] - 10, ey - 20), (ex[1] + 12, ey - 14)], 4, fill=INK)
        line(d, arc_pts(cx, my + 12, 13, 8, 205, 335), 4, fill=INK)
        ty = ey + 14 + 30 * ((t * 2) % 1.0)  # a tear that falls twice a loop
        a = int(255 * (1 - ((t * 2) % 1.0)))
        d.ellipse([s(ex[1] + 4), s(ty), s(ex[1] + 12), s(ty + 12)], fill=(130, 190, 240, a))
    elif mood == "smug":
        eyes(11, 0, pupil=False)
        for x in ex:
            d.rectangle([s(x - 14), s(ey - 16), s(x + 14), s(ey - 1)], fill=body)   # lid
            line(d, [(x - 13, ey - 1), (x + 13, ey - 1)], 3.5, fill=INK)
        line(d, [(cx - 14, my + 2), (cx + 4, my + 5), (cx + 18, my - 5)], 4.5, fill=INK)
    elif mood == "angry":
        eyes(10, 3)
        line(d, [(ex[0] - 16, ey - 18), (ex[0] + 12, ey - 6)], 5.5, fill=INK)
        line(d, [(ex[1] + 16, ey - 18), (ex[1] - 12, ey - 6)], 5.5, fill=INK)
        d.rectangle([s(cx - 16), s(my), s(cx + 16), s(my + 10)], fill=INK)
        for k in range(4):          # gritted teeth
            x = cx - 12 + k * 8
            d.rectangle([s(x), s(my + 2), s(x + 5), s(my + 8)], fill=WHITE)
    elif mood == "scared":
        for x in ex:
            dot(d, x, ey, 14, 15, fill=WHITE)
            d.ellipse([s(x - 14), s(ey - 15), s(x + 14), s(ey + 15)], outline=INK, width=s(3))
            dot(d, x + 1.5 * math.sin(tau * 2), ey, 4, 4)
        d.ellipse([s(cx - 8), s(my - 2), s(cx + 8), s(my + 16)], fill=INK)
        sw = (t * 2) % 1.0  # a sweat drop down the shell's side
        d.ellipse([s(cx + 70), s(cy - 30 + 24 * sw), s(cx + 80), s(cy - 14 + 24 * sw)],
                  fill=(130, 190, 240, int(255 * (1 - sw * 0.6))))
    return img.resize((FW * scale, FH * scale), Image.LANCZOS)


def atlas(mood):
    rows = math.ceil(FRAMES / COLS)
    sheet = Image.new("RGBA", (COLS * FW, rows * FH), (0, 0, 0, 0))
    for i in range(FRAMES):
        sheet.paste(frame(mood, i), ((i % COLS) * FW, (i // COLS) * FH))
    return sheet


# Ferris talks as a cheerful crab who knows Rust: one short joke at most, the
# fact always in it. An event's lines, and for some the ones for several chats
# at once or for a second reminder (the default's `extra`). A line with a cost
# has a twin without it, since a cost is not always known.
EVENTS = {
    "start": (["{chat} is off. Claws up!", "{chat} started. cargo run!", "{chat} is compiling its thoughts."],
              ["{count} chats started. A whole workspace!"]),
    "m5": (["{chat}: {minutes} minutes in. Still compiling.", "{chat}: {minutes} minutes. Release build, surely."], None),
    "m20": (["{chat}: {minutes} minutes. That is a lot of crates.",
             "{chat}: {minutes} minutes. I have scuttled the whole beach twice."], None),
    "m30": (["{chat}: {minutes} minutes. Worth a look?", "{chat}: {minutes} minutes. Maybe peek under the rock."], None),
    "wait": (["{chat} is waiting. You own this one.", "{chat} is blocked on you. Please .await it back."],
             ["{chat} is still waiting. Nobody else can borrow your answer."]),
    "perm": (["{chat} needs permission. Safe or unsafe?", "{chat} asks to borrow something. Your call."], None),
    "ques": (["{chat} has a question. Some(answer), please.", "{chat} asked you something. None is not an answer."], None),
    "done": (["{chat} finished. Ok(())!", "{chat} is done. Zero warnings from me.", "{chat} finished. Snip snip!"],
             ["{count} chats finished. All of them Ok!"]),
    "allidle": (["All chats are idle. Low tide.", "Nothing running. I will polish my shell."], None),
    "u75": (["{provider}: {percent}% used. The tide is coming in.", "{provider}: {percent}% used. Mind the capacity."], None),
    "u90": (["{provider}: {percent}% used. Nearly out of beach.", "{provider}: {percent}% used. Small allocations only."], None),
    "cut": (["{chat} was cut off by {provider}. Resets at {reset_time}.",
             "{provider} dropped {chat}. Back at {reset_time}."],
            ["{count} chats were dropped at once. Resets at {reset_time}."]),
    "reset": (["{provider} window has reset. Fresh water!", "{provider} reset. Memory freed, no leaks."], None),
    "queue": (["{chat}: queued prompt sent. Moved, not copied.", "{chat}: your queued prompt is away."], None),
    "resume": (["{chat} resumed. Right where it left off.", "{chat} is back out of its shell."], None),
    "reload": (["VS Code wants a reload, {minutes} minutes now. Time to molt.",
                "Reload needed, {minutes} minutes ago. New shell, same crab."], None),
    "crash": (["{chat} panicked at {time}.", "{chat} stopped at {time}. No unwinding this one."], None),
    "restart": (["VS Code restarted. {chat} stopped at {time}."],
                ["VS Code restarted. {count} chats stopped."]),
    "o529": (["{provider} is overloaded. Everyone wants the same rock.", "{provider} is overloaded. Retry, do not unwrap."], None),
    "poke": (["Careful, pincers! {waiting} chats are waiting.", "{waiting} chats are waiting. I counted on my claws."], None),
    "morning": (["Good morning, {time}. Shall we build something?", "{time}. The tide is out, the beach is ours."], None),
    "late": (["It is {time}. Even crabs go under the sand.", "{time}. The code will still compile tomorrow."], None),
    "del": (["{chat} deleted. Out of scope.", "{chat} dropped. Memory reclaimed."], None),
    "back": (["Away for {hours} hours. I kept your rock warm.", "{hours} hours! Your lifetime outlives my patience, just."], None),
    "mute": (["Muted. Into the shell I go."], None),
    "unmute": (["Unmuted. Claws up!"], None),
    "sulk": (["Unmuted. Again. Pick a lifetime."], None),
    "unmask": (["{minutes} min as a panel. Good to have legs again."], None),
    "taskdone": (["{chat} finished. Exit 0, my favourite number.", "{chat} finished. Clean build!"],
                 ["{count} tasks finished. All green!"]),
    "taskfail": (["{chat} failed, exit {code}. Read the message, it means well.", "{chat} failed, exit {code}. We fix it."], None),
    "tokfirst": (["First turn today. {tokens_week} this week, {trend} on last week's {last}.",
                  "First turn today. {tokens_week} this week, {cost_week} at list price.",
                  "First turn today. {tokens_week} this week so far."], None),
    "tokheavy": (["Big catch: {tokens_today} so far, {times} times a usual day, {cost_today} at list price.",
                  "Big catch: {tokens_today} so far, {times} times a usual day."], None),
    "tokday": (["Day done: {tokens_day} in {turns_day} turns, {cost_day} at list price. Into the sand.",
                "Day done: {tokens_day} in {turns_day} turns. Into the sand."], None),
}

STATUS = {
    "mood": "ready",
    "opening": "Scuttling over to {chat}.",
    "opened": "Now watching {chat}.",
    "denied": "{chat} cannot be opened from here. Private field.",
    "deleted": "{chat} deleted. Dropped cleanly.",
    "answer": "{chat}: answered.",
    "lock": {"on": "Locked. Pinned in place.", "off": "Unlocked.", "drag": "Locked. Unlock me to move."},
    "relocation": "Moved to the top.",
    "brain": {"drop": {"killer": "Brain unreachable. Using rules."}, "back": "Brain: {where}.",
              "start": "Brain: {where}.", "stop": "Brain: Off.", "latency": "Brain: {where}. {ms} ms."},
    "usage": {"asking": "Checking the tide.", "done": "Usage updated at {time}."},
    "queue": {"yes": "{count} chats queued.", "no": "Not queued.", "cont": "{chat}: will continue.",
              "nocont": "{chat}: will not continue."},
    "reload": {"yes": "{window}: reload requested.", "no": "Reload postponed."},
    "console": "Console opened.",
    "crash": {"on": "Auto-restart on.", "off": "Auto-restart off."},
}

# node: its opening words, and its lines by kind (the first that fills is said)
DIALOG_SAY = "Hello from the beach. What shall I dig up?"
DIALOG = {
    "usage": ("Let me check the tide.", {
        "window": ["{provider} {window}: {percent}% used, resets {reset_time}.", "{provider} {window}: {percent}% used."],
        "limited": ["{provider} {window}: high water, resets {reset_time}.", "{provider} {window}: high water, limit reached."],
        "none": ["No usage data. Option::None."]}),
    "gigs": ("Counting shells.", {
        "waiting": ["{count} waiting on you: {names}.", "{count} waiting on you."],
        "cutoff": ["{count} cut off: {names}.", "{count} cut off."],
        "working": ["{count} hard at work: {names}.", "{count} hard at work."],
        "quiet": ["{count} open, none working. Low tide."],
        "none": ["No chats open. An empty beach."]}),
    "deck": ("Looking under the rock.", {
        "memory": ["Memory: {percent}% used, {free} GB of {total} GB free. None leaked by me."],
        "disk": ["Drive {drive}: {free} GB of {total} GB free."],
        "none": ["No machine data."]}),
    "tokens": ("Weighing the catch.", {
        "today": ["Today: {tokens} tokens in {turns} turns, {cost} at list price.",
                  "Today: {tokens} tokens in {turns} turns."],
        "week_up": ["This week: {tokens} tokens, up {change}% on last week's {last}, {cost} at list price.",
                    "This week: {tokens} tokens, up {change}% on last week's {last}."],
        "week_down": ["This week: {tokens} tokens, down {change}% on last week's {last}, {cost} at list price.",
                      "This week: {tokens} tokens, down {change}% on last week's {last}."],
        "week_level": ["This week: {tokens} tokens, level with last week's {last}, {cost} at list price.",
                       "This week: {tokens} tokens, level with last week's {last}."],
        "week": ["This week: {tokens} tokens in {turns} turns, {cost} at list price.",
                 "This week: {tokens} tokens in {turns} turns."],
        "saved": ["The cache saved {saved} this week, on {cost} at list price. Zero-cost, almost.",
                  "The cache saved {saved} this week at list price."],
        "hour": ["Busiest hour this week: {hour}."],
        "project": ["Biggest crate this week: {project}, {share}% of tokens."],
        "model": ["Most used model: {model}, {share}% of tokens."],
        "month": ["Next 30 days at this pace: {cost} at list price."],
        "none": ["No token data. The net is empty."]}),
}

MAX_CHARS = 95
TRAY = [60, 50, 200, 200]           # the shell in a frame, square


def slots(texts):
    return set(re.findall(r"\{(\w+)\}", " ".join(texts)))


def bank():
    """The default's lines.json with Ferris's words in it. A missing event, a
    line past MAX_CHARS or a slot the default does not use there stops it."""
    with open(os.path.join(ROOT, "skins", "default", "lines.json"), encoding="utf-8") as f:
        b = json.load(f)

    def check(where, new, old):
        assert new and slots(new) <= slots(old), (where, slots(new) - slots(old))
        for t in new:
            assert len(t) <= MAX_CHARS, (where, len(t), t)
        return new

    assert {e["id"] for e in b["events"]} == set(EVENTS)
    for e in b["events"]:
        killer, extra = EVENTS[e["id"]]
        assert ("extra" in e) == (extra is not None), e["id"]
        e["killer"] = check(e["id"], killer, e["killer"])
        if extra:
            e["extra"][0]["killer"] = check(e["id"], extra, e["extra"][0]["killer"])

    def same_shape(where, new, old):
        if isinstance(old, dict):
            assert set(new) == set(old), where
            for k in old:
                same_shape(where + "." + k, new[k], old[k])
        else:
            check(where, [new], [old])

    same_shape("status", STATUS, b["status"])
    b["status"] = STATUS
    d = b["dialog"]
    d["say"] = DIALOG_SAY
    assert set(d["nodes"]) == set(DIALOG)
    for name, (say, kinds) in DIALOG.items():
        node = d["nodes"][name]
        assert set(node["lines"]) == set(kinds), name
        node["say"] = say
        for k, new in kinds.items():
            node["lines"][k] = check(name + "." + k, new, node["lines"][k])
    return b


LICENSE = """Ferris skin pack

Ferris the crab is the unofficial Rust mascot, released into the public
domain by Karen Rustad Tolva (https://rustacean.net).

This drawing of Ferris, the mood atlases, his lines and the manifest are
generated by
skins/tools/make_ferris.py and are dedicated to the public domain under
CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

Ferris is not an official Rust Foundation mark; the pack claims no
endorsement by the Rust project.
"""


def main(out):
    lines = bank()
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(os.path.join(out, "moods"))
    for m in MOODS:
        sheet = atlas(m)
        sheet.save(os.path.join(out, "moods", m + ".png"), optimize=True)
        write_json(os.path.join(out, "moods", m + ".json"),
                   {"frames": FRAMES, "fps": FPS, "w": FW, "h": FH, "cols": COLS, "play": "loop"})
        print(m, sheet.size, os.path.getsize(os.path.join(out, "moods", m + ".png")), "bytes")

    # his face, for the tray and for Settings > Skin (skins/packs/ferris.png)
    x, y, w, h = TRAY
    os.makedirs(os.path.join(out, "stills"))
    face = frame("ready", 0).crop((x, y, x + w, y + h)).resize((96, 96), Image.LANCZOS)
    face.save(os.path.join(out, "stills", "tray.png"), optimize=True)

    write_json(os.path.join(out, "skin.json"), {
        "format": 1,
        "id": "ferris",
        "name": "Ferris",
        "version": "1.1.0",
        "author": "Hae-chan Hong",
        "voice": "FERRIS",
        "tags": ["crab", "en"],
        "mascot": {"w": FW // 2, "h": FH // 2, "scale": 2, "anchor": [80, 84]},   # the mouth
        "colours": {"name": "#F74C00", "box": "#0B0B12", "primary": "#F74C00"},
        "moods": MOODS,
        "tray": {"mood": "ready", "frame": 0, "crop": TRAY},
        "fallback": {"smug": "ready", "angry": "ready", "scared": "ready", "pleased": "ready", "sad": "idle"},
        "modes": ["killer"],
        "maxChars": MAX_CHARS,
    })
    write_json(os.path.join(out, "lines.json"), lines)
    with open(os.path.join(out, "LICENSE"), "w", encoding="utf-8", newline="\n") as f:
        f.write(LICENSE)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else OUT)
