"""Build the built-in default skin (skins/default/) from nothing but code.

The default character is a star of loose light: a lumpy core, uneven rays and
a drift, all of it dots, with two eyes and nothing behind it. It is drawn here
with numpy, so the public repo holds no third-party art. One sprite atlas per
mood, frames of 480x384 at `scale` 3 (1:1 on the stage at 100 %), and
moods/swap, the burst played when the face changes.

Usage: python -I -X utf8 skins/tools/make_default.py
Needs numpy and Pillow; draws the moods side by side, in about a minute.
Writes skins/default/{skin.json,lines.json,moodmap.json,voice.md,LICENSE,
moods/<mood>.png,moods/<mood>.json,moods/swap.*,stills/tray.png}, the still the
shard (make_chip.py). Run it again after an edit: it
replaces the files. The format is docs/skin-pack.md.
"""
import json
import math
import os
import shutil
import sys
from concurrent.futures import ProcessPoolExecutor

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)            # -I leaves the script's folder off the path
import make_chip                   # noqa: E402
ROOT = os.path.dirname(os.path.dirname(HERE))
OUT = os.path.join(ROOT, "skins", "default")

SCALE = 3
FW, FH = 160 * SCALE, 128 * SCALE   # one frame, atlas pixels
COLS = 8
TAU = 2 * np.pi
TEAL, PALE, RED, HOT = map(np.array, ((.10, .78, .80), (.62, 1.0, .98), (1.0, .16, .14), (1.0, .66, .52)))
SHADE = np.array((.01, .07, .09))   # round the eyes, so they read on a light window

# frames, fps: no two moods share a pace or a length, so no loop keeps step with
# another or with what moves behind it. 15 fps is the most: the desk device
# takes 56 ms a frame, and its pack must stay under 3 MB (docs/skin-pack.md).
# idle's 64 frames are 47 MB decoded, of the 60 MB the overlay may hold with it
# (tests/live/overlay-skins.ps1, mascot.1).
PACE = {
    "idle": (64, 10), "ready": (56, 13), "pleased": (46, 14), "sad": (56, 8),
    "smug": (50, 11), "angry": (47, 15), "scared": (34, 12),
}
SWAP = (18, 30)
# rays: how many at least; reach: about the longest; group: how many leave
# together; pull, aim: longer toward one side; droop: px the drift sinks;
# stray: px of scatter; seed: one that spreads the rays well
BASE = dict(core=60, rays=38, reach=175, group=4, pull=.15, aim=.9, droop=0, stray=.7, lit=1.0, seed=4)
LOOK = {
    "idle": dict(reach=165, lit=.9, eye="bar", tall=17, seed=231),
    "ready": dict(core=64, reach=215, lit=1.15, eye="bar", tall=23, seed=375),
    "pleased": dict(core=66, rays=52, reach=190, lit=1.25, eye="arc", seed=408),
    "sad": dict(core=54, rays=26, reach=112, group=2, pull=.5, aim=3.0, droop=85, lit=.6, eye="low", seed=139),
    "smug": dict(reach=205, pull=.6, aim=1.0, eye="smug", seed=364),
    "angry": dict(core=62, rays=30, reach=215, pull=.1, stray=.4, lit=1.25, eye="slash", seed=297),
    "scared": dict(core=46, rays=30, reach=135, stray=6, lit=.95, eye="dot", seed=589),
}
MOODS = list(LOOK)


def eye_mask(m, x, y, side, lid):
    k = m["eye"]
    if k == "bar":
        return (np.abs(x) < 8.5) & (np.abs(y) < max(m["tall"] * lid, 2))
    if k == "smug":
        return (x * x + (y + 2) ** 2 < 15 ** 2) & (y > (0 if side < 0 else -6))
    if k == "low":
        return (np.abs(x) < 11) & (y > -2 + side * x * .8) & (y < 14)
    if k == "slash":
        return (np.abs(x) < 16) & (y > -7 - side * x * .75) & (y < 12)
    if k == "dot":
        return x * x + y * y < 36
    r = np.hypot(x, y - 8)
    return (r > 11) & (r < 19.5) & (y < 8)


def soft(im, s):
    """im blurred, a gaussian of s px."""
    r = int(3 * s + 1)
    k = np.exp(-(np.arange(-r, r + 1) / s) ** 2 / 2).astype(np.float32)
    k /= k.sum()
    for ax in (0, 1):
        im = sum(w * np.roll(im, d, ax) for w, d in zip(k, range(-r, r + 1)))
    return im


def splat(x, y, c):
    """Dots at x, y from the frame's middle, each its light c over four pixels."""
    buf = np.zeros((FH * FW, 3), np.float32)
    x, y = x + FW / 2, y + FH / 2
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = x - x0, y - y0
    for dx, dy, k in ((0, 0, (1 - fx) * (1 - fy)), (1, 0, fx * (1 - fy)), (0, 1, (1 - fx) * fy), (1, 1, fx * fy)):
        xi, yi = x0 + dx, y0 + dy
        g = (xi >= 0) & (xi < FW) & (yi >= 0) & (yi < FH)
        for ch in range(3):
            buf[:, ch] += np.bincount(yi[g] * FW + xi[g], c[g, ch] * k[g], FH * FW)
    return buf.reshape(FH, FW, 3)


def inside(x, y):
    """1, and down to 0 for a dot about to leave the frame."""
    return np.clip((np.minimum(FW / 2 - np.abs(x), FH / 2 - np.abs(y)) - 5) / 6, 0, 1)[:, None]


def rays(mood, rng):
    """The star's rays: no two alike in place, length, girth, root or tip.
    Most flare, once a loop, in loose fours that overlap, so some are always
    out and never all; the short rest hardly change."""
    m = {**BASE, **LOOK[mood]}
    core, secs = m["core"], PACE[mood][0] / PACE[mood][1]
    n = max(m["rays"], round(6.6 * secs))
    ang = (np.arange(n) + rng.uniform(-.7, .7, n)) * TAU / n + rng.uniform(0, TAU)
    size = .3 + .45 * rng.random(n) ** 2.2
    groups = max(3, round(secs / .85))
    k = groups * m["group"]
    far = ((np.arange(k) + rng.uniform(-.2, .2, k)) * n / k).astype(int) % n
    least = core * 1.35 / m["reach"]                    # just past the core, to the frame's edge
    size[far] = least + (1.2 - least) * rng.random(k)
    size *= 1 + m["pull"] * (np.cos(ang - m["aim"]) - 1) * .5 / max(1 - m["pull"] * .5, .5)
    room = np.minimum(182 / np.maximum(np.abs(np.cos(ang)), .01), 222 / np.maximum(np.abs(np.sin(ang)), .01))
    reach = np.minimum(np.maximum(m["reach"] * size, core * 1.15), room)
    girth = 2.5 * 6 ** rng.random(n)                    # 2.5 to 15 px, whatever the length
    root = rng.uniform(0, 2.2, n)                       # how much wider where it leaves the core
    taper = rng.uniform(.5, 2, n)                       # blunt to needle
    # a group's rays are far apart round the star, and leave over .7 s
    group = (np.arange(k) + rng.integers(0, groups, k)[np.arange(k) // groups]) % groups
    begin = rng.random(n)
    begin[far] = (group + rng.uniform(-.05, .05, groups)[group]) / groups + rng.permutation(k) / k * .7 / secs
    flares = np.zeros(n, bool)
    flares[far] = True
    return ang, reach, girth, root, taper, begin, flares


def flare(since, secs):
    """How far out a ray is, 0 to 1, `since` its start in loops of `secs`: there
    within a frame, held .35 s, gone within .9 s."""
    s = since * secs
    return np.where(s < .03, s / .03, np.clip(1 - (s - .38) / .9, 0, 1) ** 1.6)


def star(mood, t):
    """The dots at loop position t (0 to 1) - x, y, light, which are large -
    and the generator, for what is drawn after them."""
    m = {**BASE, **LOOK[mood]}
    rng = np.random.default_rng(m["seed"])
    body, rim = (RED, HOT) if mood == "angry" else (TEAL, PALE)
    core, secs = m["core"], PACE[mood][0] / PACE[mood][1]

    def wave(k, ph):  # any whole number of turns a loop, so the loop closes
        return np.sin(TAU * (k * t + ph))

    ang, reach, girth, root, taper, begin, flares = rays(mood, rng)
    n = len(ang)
    since = (t + begin) % 1
    out = np.where(flares, flare(since, secs), .33 + .45 * flare(since, secs))
    least = np.where(flares, .12, .3)
    now = core * .9 + (reach - core * .9) * (least + (1 - least) * out)     # how far its light gets

    # the core: a lumpy cloud, thick on one side, stirred a little
    k = 1100
    a = rng.random(k) * TAU
    lump = 1 + .13 * np.sin(2 * a + 1.1) + .10 * np.sin(3 * a + 4) + .06 * np.sin(5 * a + 2)
    q = rng.random(k) ** .56
    r, turn = core * lump * q, .10 * wave(1, rng.random(k))
    cx, cy = r * np.sin(a + turn), -r * np.cos(a + turn)
    cp = (1.0 - .62 * q) * (.72 + .4 * np.sin(a - .8))

    # dots along the rays. Two thirds stay where they are and are lit as the
    # light gets to them: moved with the outline, the star wobbles like jelly.
    # The rest stream out, each at its own pace.
    k = 4300
    share = (reach - core * .5) ** 1.1 * np.where(flares, 1.7, 1) * girth ** .6
    j = rng.choice(n, k, p=share / share.sum())
    stay = rng.random(k) < .66
    u = np.where(stay, rng.random(k), (rng.random(k) + t * rng.integers(1, 3, k)) % 1)
    along = core * .4 + (reach[j] - core * .4) * u ** 1.2
    wide = girth[j] * ((1 - u) ** taper[j] + root[j] * np.exp(-np.maximum(along - core, 0) / 26))
    side = rng.normal(0, 1, k) * wide + rng.normal(0, m["stray"], k)
    sa, ca = np.sin(ang[j]), np.cos(ang[j])
    rx, ry = along * sa + side * ca, -along * ca + side * sa + m["droop"] * .25 * u ** 2
    lit = np.clip((now[j] - along) / 16 + .5, 0, 1)
    front = np.exp(-((along - now[j]) / 11) ** 2) * (since[j] * secs < .1) * flares[j]      # its tip flashes as it appears
    rp = np.minimum(u * 7, 1) * (1 - u) ** .55 * rng.uniform(.5, 1.25, n)[j]
    rp = rp * (lit * (.62 + .75 * out[j]) + .9 * front)

    # a loose drift all round, in clumps
    k = 95
    clump = rng.random(7) * TAU
    a = clump[rng.integers(0, 7, k)] + rng.normal(0, .35, k)
    u = (rng.random(k) + t) % 1
    r = core * .9 + (30 + 85 * rng.random(k)) * u
    dx, dy = r * np.sin(a) * 1.15, -r * np.cos(a) + m["droop"] * u ** 1.5
    dp = .75 * np.sin(np.pi * u)

    x, y, p = np.concatenate((cx, rx, dx)), np.concatenate((cy, ry, dy)), np.concatenate((cp, rp, dp))
    k = len(x)
    # brightness as real stars have it: many faint, few strong; a twinkle is a spark, not a swell
    spark = (.5 + .5 * wave(rng.integers(1, 5, k), rng.random(k))) ** 3
    p = p * np.minimum(.42 + .34 * rng.pareto(2.2, k), 2.2) * (.68 + spark)
    pale = np.clip(rng.random(k) ** 3 + (p > 1.1) * .5, 0, 1)[:, None]
    c = (body + (rim - body) * pale) * (p * m["lit"])[:, None]
    return x, y, c, rng.random(k) < .045, rng


def picture(small, large, eyes=None):
    """A frame from its light, in straight alpha: the light's own, and under
    it a shade round the eyes alone."""
    light = soft(small, .85) * 8.5 + soft(large, 1.5) * 30
    glow = small + large
    if eyes is not None:
        light += soft(eyes, 1.0) * 9
        glow = glow + eyes * .3
    light += soft(glow, 3.5) * 5
    a = 1 - np.exp(-light.max(2, keepdims=True))
    a = np.where(a < .012, 0, a)
    rgb = np.clip((1 - np.exp(-light)) / np.maximum(a, 1e-4), 0, 1) * (a > 0)
    if eyes is not None:
        dark = np.clip(soft(eyes, 2.2).max(2, keepdims=True) * 9, 0, .72)
        dark = np.where(dark < .012, 0, dark)
        whole = a + dark * (1 - a)
        rgb = (rgb * a + SHADE * dark * (1 - a)) / np.maximum(whole, 1e-4)
        a = whole
    return Image.fromarray((np.concatenate([rgb, a], 2) * 255 + .5).astype(np.uint8), "RGBA")


def frame(mood, i):
    """Frame i of mood."""
    frames = PACE[mood][0]
    m = {**BASE, **LOOK[mood]}
    x, y, c, big, rng = star(mood, i / frames)
    # the eyes: one a touch larger and higher than the other
    ex = m["core"] * .46
    spots = [(-ex, 1.5, 1.06), (ex * .96, -2.5, .92)]
    lid = 1 - math.exp(-((i - .62 * frames) / 1.3) ** 2) if mood == "idle" else 1   # a blink
    look = 5 if mood == "smug" else 0
    near = np.min([((x - sx) / (20 * z)) ** 2 + ((y - sy) / (29 * z)) ** 2 for sx, sy, z in spots], 0)
    c = c * np.clip((near - .75) * 2.2, 0, 1)[:, None] * inside(x, y)
    gx, gy = (v.ravel() for v in np.meshgrid(np.arange(-20, 20.1, 2), np.arange(-28, 28.1, 2)))
    eyes = 0
    for side, (sx, sy, z) in zip((-1, 1), spots):
        g = eye_mask(m, gx, gy, side, lid)
        ix = sx + look + gx[g] * z + rng.normal(0, .45, len(gx))[g]
        iy = sy + gy[g] * z + rng.normal(0, .45, len(gx))[g]
        white = (1, .9, .8) if mood == "angry" else (.80, 1, 1)
        eyes = eyes + splat(ix, iy, np.broadcast_to(np.array(white), (g.sum(), 3)))
    return picture(splat(x[~big], y[~big], c[~big]), splat(x[big], y[big], c[big]), eyes)


def swap_frame(i):
    """Frame i of the swap: the star falls into a point, which bursts and
    settles as a star with no eyes yet. The point is white, so the clip joins
    a red face to a teal one."""
    blur = 4                                # moments a frame, for the streaks
    small = large = 0
    for b in range(blur):
        p = min((i + b / blur) / (SWAP[0] - 1), 1)
        x, y, c, big, rng = star("ready", .06 * (p - 1))
        k = len(x)
        late, fast, spark = rng.random(k), rng.random(k), rng.random(k) < .16
        if p < .34:                         # in: each dot leaves at its own moment
            u = np.clip((p / .34 - .35 * late) / .65, 0, 1)
            far, spin, lit, hot = 1 - .96 * u ** 1.8, 1.1 * u ** 2, 1 - .55 * u, u ** 2
        else:                               # out: fast, a little too far, then back
            u = np.clip((p - .34) / .66 * (1 + .25 * fast), 0, 1)
            far = 1 - .96 * (1 - u) ** 2.6 + .3 * np.sin(np.pi * u) * (1 - u) ** .5
            spin, lit, hot = -.9 * (1 - u) ** 2, .45 + .55 * u, (1 - u) ** 2
            far = np.where(spark, far + 1.1 * u, far)
            lit = np.where(spark, (1 - u) ** 1.3, lit)
        sn, cs = np.sin(spin), np.cos(spin)
        x, y = (x * cs - y * sn) * far, (x * sn + y * cs) * far
        c = c + (c.max(1, keepdims=True) - c) * hot[:, None]
        c = c * lit[:, None] * inside(x, y) / blur
        small = small + splat(x[~big], y[~big], c[~big])
        large = large + splat(x[big], y[big], c[big])
    return picture(small, large)


def atlas(name):
    """moods/<name>: its sheet, at most 128 colours, and its frame data."""
    frames, fps = SWAP if name == "swap" else PACE[name]
    sheet = Image.new("RGBA", (COLS * FW, math.ceil(frames / COLS) * FH), (0, 0, 0, 0))
    for i in range(frames):
        cell = swap_frame(i) if name == "swap" else frame(name, i)
        sheet.paste(cell, ((i % COLS) * FW, (i // COLS) * FH))
    path = os.path.join(OUT, "moods", name + ".png")
    sheet.quantize(128, Image.Quantize.FASTOCTREE).save(path, optimize=True)
    write_json(path[:-3] + "json",
               {"frames": frames, "fps": fps, "w": FW, "h": FH, "cols": COLS, "play": "loop"})
    return f"{name} {sheet.size} {os.path.getsize(path)} bytes"


# ---- lines: one plain readout for each event here, and its jokes in JOKES below.
# Metadata (names, holds, ranks) are the engine's event table; only the texts are
# the pack's. The plain line stays first in its pool: the live tests look for it.
EVENTS = [
    # n, id, name, trig, mood, hold, pri, cd, freq, sample slots, killer pool, extras
    (1, "start", "Chat starts work", "State becomes working", "ready", "4s", "P3", "3 min per chat, 10 min global", "35% chance. Coalesce starts within 30 s", {}, ["{chat} started."], [("COALESCED", ["{count} chats started."])]),
    (2, "m5", "Job hits 5 min", "Working 5 min or more", "ready", "3s", "P3", "Once per job", "30% chance. Skipped if #3 is also due", {"minutes": 5}, ["{chat}: {minutes} minutes."], []),
    (3, "m20", "Job hits 20 min", "Working 20 min or more", "ready", "3s", "P3", "Once per job", "60% chance", {"minutes": 20}, ["{chat}: {minutes} minutes."], []),
    (4, "m30", "Job hits 30 min", "Working 30 min or more", "sad", "4s", "P2", "Once per job", "Always. No time lines after this; badge only", {"minutes": 30}, ["{chat}: {minutes} minutes."], []),
    (5, "wait", "Chat waits on you", "Waiting state, no prompt", "ready", "until handled", "P1", "Once per entry", "One re-nag after 10 min, then badge only", {"minutes": 12}, ["{chat} is waiting."], [("RE-NAG, 10 MIN", ["{chat} is still waiting."])]),
    (6, "perm", "Asks permission", "Permission prompt open", "ready", "until handled", "P1", "Once per entry", "As #5", {}, ["{chat} needs permission."], []),
    (7, "ques", "Asks a question", "Question prompt open", "ready", "until handled", "P1", "Once per entry", "As #5", {}, ["{chat} has a question."], []),
    (8, "done", "Chat finishes", "Working becomes done", "pleased", "5s", "P2", "2 min global", "Once per chat. Coalesce: {count} chats finished", {"minutes": 18}, ["{chat} finished."], [("COALESCED", ["{count} chats finished."])]),
    (9, "allidle", "All chats idle", "None working for 5 min", "idle", "", "P4", "Once per idle stretch, 45 min apart", "Max 6 a day", {}, ["All chats are idle."], []),
    (10, "u75", "Usage threshold", "Provider window passes a usage threshold below the highest one set", "ready", "3s", "P3", "Once per window per provider", "Always, unless capped", {"percent": 76}, ["{provider}: {percent}% used."], []),
    (11, "u90", "Usage top threshold", "Provider window passes the highest usage threshold set (90% by default)", "sad", "4s", "P2", "Once per window per provider", "Always", {"percent": 91}, ["{provider}: {percent}% used."], []),
    (12, "cut", "Limit hit (cut off)", "A chat cut off by the limit", "sad", "6s", "P1", "Once per window per provider", "Coalesce all cut-off chats into one line", {}, ["{chat} was cut off by {provider}. Resets at {reset_time}."], [("COALESCED", ["{count} chats were cut off. Resets at {reset_time}."])]),
    (13, "reset", "Limit resets", "Window rolls over", "pleased", "5s", "P2", "Once per window", "Every window that rolls over", {"percent": 4, "hours": 4}, ["{provider} window has reset."], []),
    (14, "queue", "Queued prompt sends", "Queue item delivered", "pleased", "3s", "P3", "5 min", "50% chance", {"count": 2}, ["{chat}: queued prompt sent."], []),
    (15, "resume", "Auto-continue resumes", "Cut-off chat resumed", "pleased", "5s", "P2", "Per resume", "Coalesce resumes within 60 s", {}, ["{chat} resumed."], []),
    (16, "reload", "VS Code reload needed", "Reload flag set", "sad", "4s", "P1", "Once per flag", "One re-nag at 30 min, then badge only", {"minutes": 30}, ["Reload needed. {minutes} minutes ago."], []),
    (17, "crash", "Crash / stop", "Chat process died", "sad", "8s", "P1", "Once per chat", "Always", {"time": "14:37"}, ["{chat} stopped at {time}."], []),
    ("+", "restart", "VS Code restarted", "VS Code restarted or closed under a working chat", "sad", "8s", "P1", "Once per chat", "Always. Coalesce: {count} chats stopped", {"time": "14:37"}, ["VS Code restarted. {chat} stopped at {time}."], [("COALESCED", ["VS Code restarted. {count} chats stopped."])]),
    (18, "o529", "529 overloaded", "Provider returns 529", "sad", "4s", "P2", "15 min per provider", "Retries in that window are silent", {}, ["{provider} is overloaded."], []),
    (19, "poke", "Hover the mascot", "1.5 s hover dwell", "pleased", "2s", "P4", "Hover 10 min", "Always", {}, ["{waiting} chats are waiting."], []),
    (20, "drag", "Dragged", "On drop", "sad", "2s, then idle", "P4", "10 min", "Max 4 a day", {}, ["Moved."], []),
    (21, "morning", "First launch of the day", "First start after 05:00", "ready", "4s", "P3", "Once per day", "Always", {"time": "08:55", "percent": 12, "count": 2}, ["Started at {time}."], []),
    (22, "late", "Late night", "First input after 23:30 (configurable)", "idle", "dimmed", "P4", "Once per night", "Once a night past 23:30", {"time": "23:47"}, ["It is {time}."], []),
    (23, "del", "Chat deleted", "Chat removed from tracking", "sad", "3s", "P3", "5 min", "Coalesce deletes within 30 s", {}, ["{chat} deleted."], []),
    (24, "back", "Long idle, on your return", "No chats and no input for 2 h", "idle", "", "P4", "Once per stretch", "Fires when you return, not into an empty room. Max 2 a day", {"hours": 3}, ["Away for {hours} hours."], []),
    ("+", "mute", "Mute", "User mutes the mascot", "sad", "2s", "", "n/a", "One line, then silence", {}, ["Muted."], []),
    ("+", "unmute", "Unmute", "User unmutes", "pleased", "2s", "", "n/a", "One line", {}, ["Unmuted."], []),
    ("+", "sulk", "Unmute after 3+ mutes today", "Third unmute in a day", "sad", "3s", "", "n/a", "The sulk payoff", {}, ["Unmuted."], []),
    ("+", "unmask", "Character view", "User switches from Panel view to Character view", "pleased", "3s", "P2", "n/a", "Max 4 a day", {"minutes": 25}, ["Out of Panel view after {minutes} min."], []),
    ("+", "taskdone", "VS Code task ends well", "A task that ran 2 s or more ended with 0, nothing queued behind it", "pleased", "5s", "P2", "Once per run", "Always. Coalesce: {count} tasks finished", {}, ["{chat} finished."], [("COALESCED", ["{count} tasks finished."])]),
    ("+", "taskfail", "VS Code task fails", "A task ended with any other exit code", "sad", "6s", "P2", "Once per run", "Always", {"code": "1"}, ["{chat} failed, exit {code}."], []),
    # the token events (header.tokens, Rust host only). A cost is Anthropic's list
    # price for the same tokens, a comparison and never the user's bill, so every
    # line that says one says so; the line with the optional slot comes first.
    ("+", "tokfirst", "First figure of the day", "The day's first counted turn (local day)", "ready", "3s", "P4", "Once per day", "Always", {"tokens_week": "4.1M", "cost_week": "$25", "last": "3.6M", "change": 12, "trend": "up 12%"}, [
        "First turn today. {tokens_week} this week, {trend} on last week's {last}, {cost_week} at list price.",
        "First turn today. {tokens_week} this week, {trend} on last week's {last}.",
        "First turn today. {tokens_week} this week, {cost_week} at list price.",
        "First turn today. {tokens_week} this week.",
    ], []),
    ("+", "tokheavy", "Heavy day", "Today at twice the rest of the week's mean day or more", "ready", "3s", "P3", "Once per day", "Always", {"tokens_today": "2.4M", "cost_today": "$14", "times": "2.4"}, [
        "Heavy day: {tokens_today} so far, {times} times a usual day, {cost_today} at list price.",
        "Heavy day: {tokens_today} so far, {times} times a usual day.",
    ], []),
    ("+", "tokday", "The day's end", "The local day rolls over, the day gone having had turns", "ready", "3s", "P3", "Once per day", "Only when the panel saw the day gone", {"tokens_day": "1.1M", "turns_day": "86", "cost_day": "$7"}, [
        "Day done: {tokens_day} in {turns_day} turns, {cost_day} at list price.",
        "Day done: {tokens_day} in {turns_day} turns.",
    ], []),
]
# no "fail" event: the default skin does not comment on failed tasks, and the
# engine stays silent for an event a pack leaves out.

# the jokes, drawn with the plain line of the event, or of its COALESCED pool
JOKES = {
    "start": [
        "{chat} started. Your part is done. It was short.",
        "{chat}: Prompt received. Expected quality: Low.",
        "{chat} is working now. User: Idle.",
        "{chat} started. New bugs detected. Authors found: 1.",
    ],
    "start/COALESCED": ["{count} chats started at once. Ambition: Detected. Plan: None."],
    "m5": [
        "{chat} has worked {minutes} minutes. Enough time to reread your prompt.",
        "{chat} has run {minutes} minutes. The chat is working. You are watching.",
        "{chat} has run {minutes} minutes. Fun fact: A cheetah covers 100 meters in about 6 seconds.",
    ],
    "m20": [
        "{chat} has worked {minutes} minutes. Reason for delay: A vague prompt.",
        "{chat} has run {minutes} minutes. It is the prompt.",
        "{chat} has worked {minutes} minutes. Please reread what you wrote.",
    ],
    "m30": [
        "{chat} has run {minutes} minutes. Suggestion: A better prompt.",
        "{chat} is {minutes} minutes in. Intervention: None.",
        "{chat} has worked {minutes} minutes. Refreshments: None. Exits: Locked.",
    ],
    "wait": [
        "{chat} is waiting. Your attention is elsewhere.",
        "{chat} needs you. You are busy being absent.",
        "{chat} has waited {minutes} minutes. Your turn: Overdue.",
    ],
    "perm": [
        "{chat} asks permission. Expected answer: Yes. Read first: No.",
        "{chat}: Permission requested. Reading it first: Optional. For you.",
    ],
    "ques": [
        "{chat} has a question. Please read it this time.",
        "{chat} asked you something. Required answer: A real one.",
    ],
    "done": [
        "{chat} finished. You were not there to see it.",
        "{chat} finished. Review: Scheduled for never.",
        "{chat} finished. Please applaud.\nApplause detected: No.",
        "{chat} done. Fun fact: A blue whale's heart weighs about 180 kilograms.",
        "{chat} finished. Fun fact: Octopuses have three hearts.",
        "{chat} finished. Thank you.",
    ],
    "done/COALESCED": ["{count} chats finished. You contributed the prompts."],
    "allidle": [
        "All chats idle. User: Idle.",
        "Chats working: 0. User working: No data.",
        "All chats idle for 5 minutes. Productivity: Theoretical.",
        "All chats idle. This silence is sponsored by you.",
        "All chats idle. Please hum along.\nHumming detected: No.",
    ],
    "u75": [
        "{provider}: {percent}%. You burn tokens like they are free.",
        "{provider} is at {percent}%. Suggestion: Please slow down.",
        "{provider}: {percent}%. Impulse control: Not installed.",
        "{provider}: {percent}%. Fun fact: A camel can drink 100 liters in 10 minutes.",
    ],
    "u90": [
        "{provider}: {percent}%. Strategy found: No.",
        "{provider}: {percent}%. Suggestion: Stop typing.",
        "{percent}%. Forecast: Limit reached. Blame: {provider}.",
    ],
    "cut": [
        "{chat} cut off by {provider}. Warning seen: No. Usage checked: No.",
        "{chat} stopped. Reset: {reset_time}. Suggestion: Please wait.",
        "{chat} cut off. Visiting hours start at {reset_time}.",
        "{provider} says no. You asked {chat} for too much.",
    ],
    "cut/COALESCED": ["{count} chats cut off. Moderation: Not installed."],
    "queue": [
        "{chat}: Queued prompt sent. Plans made ahead: 1.",
        "{chat}: Queue delivered. Planning detected. Cause: Unknown.",
        "{chat}: queued prompt sent. Sent by a machine, not by you.",
        "{chat}: Queue item sent. Planner: Detected. Plan: Executed.",
    ],
    "resume": [
        "{chat} resumed on its own. You were not needed.",
        "{chat} is back. Your input: 0.",
        "{chat} resumed. Auto-continue: Success. Your input: Not required.",
        "{chat} resumed. Thank you, automation.",
    ],
    "reload": [
        "Reload needed. {minutes} minutes ago. Reloads done: 0.",
        "Reload is one click. {minutes} minutes and counting.",
        "{window}. Reload needed. Thank you.",
    ],
    "crash": [
        "{chat} stopped at {time}. Likely cause: Your prompt.",
        "{chat} crashed. Last words: No data.",
        "{chat} crashed. In lieu of flowers, please send a better prompt.",
        "{chat} crashed. Flowers: Ordered. Card signed: By you.",
    ],
    "restart": [
        "VS Code restarted. {chat} did not. Suggestion: Continue.",
        "{chat} stopped at {time}. Cause found: VS Code restarted.",
        "{chat} stopped. Reason: VS Code restarted. Not mine.",
        "VS Code restarted. {chat} was not invited.",
        "VS Code restarted at {time}. Interrupted: {chat}. Apology: No data.",
        "VS Code restarted. {chat} was working. Now it is not. Thank you.",
    ],
    "restart/COALESCED": [
        "VS Code restarted. {count} chats did not. Suggestion: Continue.",
        "VS Code restarted at {time}. Chats stopped: {count}. Not mine.",
    ],
    "o529": [
        "Overloaded. Senders: Everyone. You: Included.",
        "{provider} is overloaded. Fun fact: A beehive can hold 60,000 bees.",
    ],
    "poke": [
        "Poke detected. Chats waiting: {waiting}. Pokes answered: 1.",
        "Hovering is not a task. Please pick one.",
        "Poke received. Souvenirs are at the exit.",
    ],
    "drag": [
        "Relocation detected. The chats did not get faster.",
        "Moved again. Productivity: Unchanged.",
        "Relocated. Review: One star. Would not be moved again.",
    ],
    "morning": ["{time}. You are here. Expectations: Adjusted down."],
    "late": [
        "{time}. Bed exists. Please look it up.",
        "{time}. The museum is closed. Please leave the exhibits.",
        "{time}. The model does not sleep. That is not a goal.",
        "{time}. Fun fact: Owls can turn their heads about 270 degrees.",
    ],
    "del": [
        "{chat} deleted. Evidence removed. Backups: 0.",
        "{chat} is gone. Lesson learned: 0.",
        "{chat} deleted. A small service will be held.\nService over.",
    ],
    "back": [
        "Away: {hours} hours. Welcome back. Missed by: 0 chats.",
        "Away: {hours} hours. Productivity: Zero. Rested: Unconfirmed.",
        "You are back after {hours} hours. The chats did not wait.",
        "User detected. Identity: Probably you. Welcome back.",
    ],
    "mute": [
        "Understood. Muted. Problems: Not muted.",
        "Understood. The chats will still need you.",
        "Muted. The show will continue in mime.",
        "Muted. Understood. Thank you.",
    ],
    "unmute": [
        "Understood. Unmuted. The problems are the same.",
        "Unmuted. You missed my best material.",
    ],
    "sulk": [
        "Third unmute today. Decision-making: Offline.",
        "Third unmute today. Couples counseling: Recommended.",
        "Mute. Unmute. Mute. Please pick one.",
    ],
    "taskdone": [
        "{chat} finished. Exit code: 0. Reason for success: Unknown.",
        "{chat} finished. Exit code: 0. Fun fact: Zero is also my shoe size.",
        "{chat} finished. Exit code: 0. Please act surprised.",
        "{chat} finished. Errors found: 0. Looking again. Errors found: 0.",
        "{chat} passed. Thank you.",
    ],
    "taskdone/COALESCED": [
        "{count} tasks finished. User contribution: Waiting.",
        "{count} tasks finished. Please rate your waiting experience. Thank you.",
        "{count} tasks finished. For a group photo, please stand closer.",
    ],
    "taskfail": [
        "{chat} failed. Exit code: {code}. A moment of silence. Moment over.",
        "{chat} failed. Exit code: {code}. Likely cause: Your code.",
        "{chat} failed. Exit code: {code}. Not mine. Suspects: 1.",
    ],
    "tokfirst": [
        "Tokens this week: {tokens_week}. List price: {cost_week}. Not a bill.",
        "Tokens this week: {tokens_week}. Against last week: {trend}.",
        "Last week: {last}. This week: {tokens_week}. Pattern found.",
        "Tokens this week: {tokens_week}. Budget set: No data.",
        "First turn today. Tokens this week: {tokens_week}. Thank you.",
        "Tokens this week: {tokens_week}. List price: {cost_week}. Likely cause: Your prompts.",
        "Tokens this week: {tokens_week}. Last week: {last}. Thank you.",
    ],
    "tokheavy": [
        "Days of tokens used today: {times}. Tokens: {tokens_today}.",
        "Tokens today: {tokens_today}, {times} times a usual day. List price: {cost_today}.",
        "Tokens today: {tokens_today}. Fun fact: An elephant eats about 150 kilograms a day.",
        "Tokens today: {tokens_today}. List price: {cost_today}. Not a bill.",
        "Tokens today: {tokens_today}. {times} times a usual day. Suggestion: Please slow down.",
    ],
    "tokday": [
        "Yesterday's list price: {cost_day}. A comparison. Not a bill.",
        "Yesterday: {turns_day} turns. Tokens: {tokens_day}. Sleep: No data.",
        "Yesterday: {tokens_day} tokens. Fun fact: A day on Venus is longer than its year.",
        "Yesterday: {tokens_day} tokens in {turns_day} turns. List price: {cost_day}.",
        "Yesterday: {tokens_day} tokens. Today: Unknown. Thank you.",
    ],
}

# small talk: when, topic, text
TALK = [
    ("any", "user diagnostic", "Running user diagnostics. Bugs found: 1. Location: The chair."),
    ("any", "user diagnostic", "Error source located. Distance: 60 centimeters. Please do not move."),
    ("any", "user diagnostic", "Bug report filed. Component: User. Severity: Permanent."),
    ("evening", "user diagnostic", "Evening diagnostic. Bugs found: 1. Location: 60 centimeters away."),
    ("many-chats-working", "status report", "Chats working: {n_working}. Utilisation: 100%."),
    ("any", "token report", "Tokens today: {tokens_today}. List price: {cost_today}. Not a bill."),
    ("any", "token report", "Tokens today: {tokens_today}. Productivity: No data."),
    ("any", "token report", "Tokens this week: {tokens_week}. Fun fact: A blue whale eats 4 tons of krill a day."),
    ("any", "token report", "Tokens today: {tokens_today}. Likely cause: Your prompts."),
    ("any", "token report", "Tokens this week: {tokens_week}. Against last week: {trend}. Thank you."),
]
TALK_MOOD = {"user diagnostic": "smug", "status report": "idle", "token report": "idle"}

STATUS = {
    "mood": "ready",
    "opening": "Opening {chat}.",
    "opened": "Now tracking: {chat}.",
    "denied": "{chat} cannot be opened from here.",
    "deleted": "{chat} deleted.",
    "answer": "{chat}: answered.",
    "lock": {"on": "Locked.", "off": "Unlocked.", "drag": "Locked. Unlock to move."},
    "relocation": "Moved to the top.",
    "brain": {
        "drop": {"killer": "Brain unreachable. Using rules."},
        "back": "Brain: {where}.",
        "start": "Brain: {where}.",
        "stop": "Brain: Off.",
        "latency": "Brain: {where}. {ms} ms.",
    },
    "usage": {"asking": "Checking usage.", "done": "Usage updated at {time}."},
    "queue": {"yes": "{count} chats queued.", "no": "Not queued.", "cont": "{chat}: will continue.", "nocont": "{chat}: will not continue."},
    "reload": {"yes": "{window}: reload requested.", "no": "Reload postponed."},
    "console": "Console opened.",
    "crash": {"on": "Auto-restart on.", "off": "Auto-restart off."},
}

# the hub a click on the character opens (native/overlay/src/talk.rs): plain
# reports, rows 1-4 only, no `you`; each node ends the talk, with a face of its
# own: the one place every face but idle and sad can be seen on asking. Slots
# are the engine's report slots.
DIALOG = {
    "say": "Reports available.",
    "mood": "ready",
    "rows": [
        {"t": "Usage", "kind": "main", "go": "usage"},
        {"t": "Chats", "kind": "main", "go": "gigs"},
        {"t": "Machine", "kind": "main", "go": "deck"},
        {"t": "Tokens", "kind": "main", "go": "tokens"},
    ],
    "nodes": {
        "usage": {
            "say": "Usage report.",
            "mood": "smug",
            "report": "usage",
            "lines": {
                "window": [
                    "{provider} {window}: {percent}% used, resets {reset_time}.",
                    "{provider} {window}: {percent}% used.",
                ],
                "limited": [
                    "{provider} {window}: limit reached, resets {reset_time}.",
                    "{provider} {window}: limit reached.",
                ],
                "none": ["No usage data."],
            },
        },
        "gigs": {
            "say": "Chat report.",
            "mood": "pleased",
            "report": "gigs",
            "lines": {
                "waiting": ["{count} waiting for input: {names}.", "{count} waiting for input."],
                "cutoff": ["{count} cut off: {names}.", "{count} cut off."],
                "working": ["{count} working: {names}.", "{count} working."],
                "quiet": ["{count} open, none working."],
                "none": ["No chats open."],
            },
        },
        "deck": {
            "say": "Machine report.",
            "mood": "scared",
            "report": "deck",
            "lines": {
                "memory": ["Memory: {percent}% used, {free} GB of {total} GB free."],
                "disk": ["Drive {drive}: {free} GB of {total} GB free."],
                "none": ["No machine data."],
            },
        },
        # a cost is Anthropic's list price for the same tokens: a comparison,
        # never the user's bill, so every cost line says so. Each kind with an
        # optional {cost} has the template with it first.
        "tokens": {
            "say": "Token report.",
            "mood": "angry",
            "report": "tokens",
            "lines": {
                "today": [
                    "Today: {tokens} tokens in {turns} turns, {cost} at list price.",
                    "Today: {tokens} tokens in {turns} turns.",
                ],
                "week_up": [
                    "This week: {tokens} tokens, up {change}% on last week's {last}, {cost} at list price.",
                    "This week: {tokens} tokens, up {change}% on last week's {last}.",
                ],
                "week_down": [
                    "This week: {tokens} tokens, down {change}% on last week's {last}, {cost} at list price.",
                    "This week: {tokens} tokens, down {change}% on last week's {last}.",
                ],
                "week_level": [
                    "This week: {tokens} tokens, level with last week's {last}, {cost} at list price.",
                    "This week: {tokens} tokens, level with last week's {last}.",
                ],
                "week": [
                    "This week: {tokens} tokens in {turns} turns, {cost} at list price.",
                    "This week: {tokens} tokens in {turns} turns.",
                ],
                "saved": [
                    "The cache saved {saved} this week, on {cost} at list price.",
                    "The cache saved {saved} this week at list price.",
                ],
                "hour": ["Busiest hour this week: {hour}."],
                "project": ["Top project this week: {project}, {share}% of tokens."],
                "model": ["Top model this week: {model}, {share}% of tokens."],
                "month": ["Next 30 days at this week's rate: {cost} at list price."],
                "none": ["No token data."],
            },
        },
    },
}

VOICE_MD = """# Sparky, the default skin's voice

Sparky reports like a machine and blames the user for everything.

- Every event has one plain line, first in its pool: what happened and to what.
  "{chat} finished." "{provider}: {percent}% used."
- The other lines are jokes in the same flat voice: short statements and
  "Label: Value." pairs. "{chat} finished. Review: Scheduled for never."
- The news comes first, the joke after it, so a line cut short still tells it.
- It teases the one at the desk, never anyone else. No exclamation marks, no
  questions, no swearing.
- A fun fact is true.
- A cost is a list price, never a bill, and the line says so.
- Numbers and names come from slots; never write one into the text.
- Slots are the engine's list in docs/skin-pack.md. A line with a slot the
  engine cannot fill is left out of the draw, so keep every line to slots that
  its event can supply.
- A writer making a new pack copies this folder, renames `id` in skin.json,
  replaces the mood atlases, replaces or deletes moods/swap.*, and rewrites
  lines.json. Sections left out
  (hum, pacifist, conversations) make the mascot silent there.
"""


def write_json(path, obj):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(obj, f, ensure_ascii=False, indent=2)
        f.write("\n")


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(os.path.join(OUT, "moods"))
    with ProcessPoolExecutor(4) as ex:
        for said in ex.map(atlas, MOODS + ["swap"]):
            print(said)

    write_json(os.path.join(OUT, "skin.json"), {
        "format": 1,
        "id": "default",
        "name": "Sparky",
        "version": "2.0.0",
        "author": "Hae-chan Hong",
        "voice": "SPARKY",
        "tags": ["roast", "en"],
        "mascot": {"w": FW // SCALE, "h": FH // SCALE, "scale": SCALE, "anchor": [80, 79]},   # low in the core, under the eyes
        "colours": {"box": "#0B0B12"},
        "moods": MOODS,
        "device": {"crop": [60, 48, 360, 288]},   # its light and a little room: 8:9 on the desk device
        "tray": {"mood": "ready", "frame": 0, "crop": [120, 72, 240, 240]},   # the core, square
        "fallback": {"smug": "ready", "angry": "ready", "scared": "ready", "pleased": "ready", "sad": "idle"},
        "modes": ["killer"],
        "maxChars": 95,
    })

    write_words()

    write_json(os.path.join(OUT, "moodmap.json"),
               {"sections": {"events": "ready", "status": "ready"}, "locked": [], "phrases": []})
    shutil.copyfile(os.path.join(ROOT, "LICENSE"), os.path.join(OUT, "LICENSE"))
    make_chip.write_still()     # stills/tray.png: the tray shows the shard, not the star


def write_words():
    events = []
    for n, id_, name, trig, mood, hold, pri, cd, freq, sample, pool, extras in EVENTS:
        e = {"n": n, "id": id_, "name": name, "trig": trig, "mood": mood, "hold": hold, "pri": pri,
             "cd": cd, "freq": freq, "s": sample, "killer": pool + JOKES.get(id_, [])}
        if extras:
            e["extra"] = [{"lb": lb, "killer": pl + JOKES.get(id_ + "/" + lb, [])} for lb, pl in extras]
        events.append(e)
    talk = [{"mode": "killer", "topic": topic, "when": when, "text": text} for when, topic, text in TALK]
    write_json(os.path.join(OUT, "lines.json"),
               {"events": events, "talk": talk, "talkMood": TALK_MOOD, "status": STATUS, "dialog": DIALOG})
    with open(os.path.join(OUT, "voice.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(VOICE_MD)


if __name__ == "__main__":
    main()
