#!/usr/bin/env python3
"""Scene director: plays a scripted scene on the real overlay, for a demo
or a recording.

    python tools/overlay_scene.py <scene.json> --live [<data>] [--from <step-id>]
    python tools/overlay_scene.py [--live <data>] <one-shot options>
    python tools/overlay_scene.py <scene.json> [--check] [--from <step-id>]
                                  [--exe <path>] [--force] [--selftest]

Demo mode (docs/overlay-demo.md is the manual). --live plays the scene on the
overlay already running on <data> (default <repo>/data), as it is: its real
chats, usage, settings and skin. The scene's chats and usage, and a step's
chat, usage and ask, go as patches laid over the host's data (the overlay's
demo.rs), so the gauges, quests and the skin's events answer them through
the overlay's own code; the scene's chats are made-up rows keyed
"demo:<key>". Its skin, view and place are not applied. The overlay turns
the scene on at the first <data>/scene-in and off at the "end" line this
tool sends when the scene ends, on Ctrl+C, Q or Esc, or when its console is
closed (end_on_close), the patches then let go; Space pauses, R plays again
from the start. The tray's End demo ends it on the overlay and writes
"scene ended" to scene-out, and this tool stops (Director.watch_end). The
one-shot options send their lines and return (--live optional, default
<repo>/data): --say/--name/--mood, --usage, --limit, --chat, --fire,
--lines, --patch, --unpatch, --drive, --end.

Headless (no console keys, for a script or an agent): a live director
takes <data>/scene-ctl as the overlay takes scene-in, one word a line -
pause, resume, restart, stop, pick <id> - and writes where it is to
<data>/scene-status.json (Director.write_status; gone when it stops).
--pause, --resume, --restart, --stop and --pick ID write scene-ctl and
return once a director has taken it (a pick, once a wait has taken it);
--status prints scene-status.json as one line, or "no scene".
--trigger KEY plays one of the menu's triggers (--triggers lists them)
and returns when its last line is taken.

Without --live it makes a private data folder, <repo>/data/scene/<name>/, copies the skin
pack there, writes overlay-state.json and a synthetic overlay.json (rewritten
each second and at once on every state change), starts the overlay on it and
feeds it lines over the scene seam. The overlay's own host is not needed.

The seam (native/SPEC.md): the overlay polls the file named by
CHATQ_PANEL_SCENE (<data>/scene-in), takes it (renamed, read, deleted), and
acts on each line once. This tool writes the file whole, through a rename,
only once the last one has gone; one not taken in 5 s is an error (an overlay
build before 0.11.24 has no seam: pass --exe). Lines this tool writes:

    say <json>        {"name","text","replies":[{"id","label","primary"}],"mood"}
    mood <name> [ms]  hold a mood (ms, or until the next mood line); "-" lets go
    clear             cut the box
    end               the scene off, its patches gone, the skin's lines back
    patch <json>      data laid over the host's snapshot (live; demo.rs)
    unpatch           every patch let go
    lines on|off      the skin's own lines speak in the scene (off at first)
    fire <event> [w]  one event said now, about the row/window w names
    drive <line>      a pointer line of the overlay's test drive (hover <key>,
                      hover -, key key:delete, key key:archive, ...): the
                      fake pointer wins over the real one until hover - or end

A pick of scene reply <id> comes back as "scene <id>" in <data>/scene-out
("scene click" for a click on a box with no replies). Only scripted lines
speak while a scene runs; the real pointer, tray and hotkeys still work.
Without --live, the real overlay uses the same hotkeys: stop it first, or
--force.

Scene file (JSON):

    {
      "name":  "promo",                # data folder: <repo>/data/scene/<name>/
      "skin":  "path/to/skin-pack",    # folder with skin.json; relative to the scene file
      "view":  "character",            # or "panel" (state only: no say, no pick)
      "place": {"x": 1200, "y": 300},  # optional window place
      "chats": [                       # the rows at the start
        {"key": "api", "title": "Add retry", "project": "billing",
         "provider": "claude",         # claude | codex
         "status": "idle",             # idle busy running waiting needs-input queued cutoff
         "ago": 900,                   # seconds the status has held
         "prompt": "...", "stateText": "...",
         "resetsIn": 30,               # minutes; a cutoff row's reset
         "sessionId": "...", "cwd": "...",   # live: ARCHIVE needs a sessionId
         "card": {"Todos": [{"Text": "...", "State": "doing"}],    # live: the hover
                  "Turns": [{"Who": "YOU", "At": "13:02", "Text": "..."}]}}  # card's model
      ],
      "usage": [                       # the usage marks at the start
        {"provider": "claude", "windows": [
          {"label": "5h", "percent": 40, "resetsIn": 120, "limited": false}]}
      ],
      "steps": [ ... ]
    }

A step (every key is optional):

    "id":     "name"           # target of branch and goto; --from takes one
    "after":  2.0              # seconds after the previous step ends (default 0)
    "at":     30.0             # or: seconds from the start of the scene (the overlay up)
    "chat":   {"key": "api", "status": "busy", ...}   # or a list; a new key adds a chat
    "usage":  {"provider": "claude", "windows": [...]}  # or a list; replaces that provider's
    "ask":    {"count": 1, "titles": ["..."]}  # the limit ask in the header; null clears it
    "clear":  true             # cut the box first
    "say":    {"name": "LABEL", "text": "...", "replies": [{"id","label","primary"}], "mood": "smug"}
                               # a say's mood is a plain name, held to the next mood
    "mood":   "sad"            # or {"name": "sad", "ms": 4000}, or "-" to let go
                               # moods: idle ready pleased sad smug angry scared
    "wait":   "pick"           # until a reply is picked (or the box is clicked: id "click"),
                               # or a number of seconds
    "branch": {"yes": "id1", "no": "id2", "click": "id3"}   # after a pick, by reply id
    "goto":   "id"             # next step, when no branch took
    "end":    true             # the scene ends after this step
    "patch":  {...}            # live: a patch as is (demo.rs's keys); a header.reload
                               # entry with no seenAt gets now (stamped)
    "unpatch": true            # live: every patch let go
    "lines":  "on"             # live: the skin's own lines on or off
    "fire":   "u90"            # live: or "done billing" - an event said now
    "drive":  "hover demo:house"  # or a list of such lines, each sent as "drive <line>":
                               # hover <key> (a quest's card up), key key:delete (QUEST
                               # COMPLETE), key key:archive (QUEST FAILED), hover - (off).
                               # A made-up row's delete or archive stays off the host

The scene's "only": true (live) shows its own chats and none of yours.
Steps run in order. A step's state changes land in overlay.json first, then
its lines go out in this order: clear, say, mood, fire, drive. A pick that no branch names
goes on to the next step. When the steps run out, the tool keeps the overlay
fed until Ctrl+C (stdin closed, the overlay quits).

--check     validate the scene file and print a summary; no exe needed.
--from ID   apply the state changes of the steps before ID without a word
            (a drive line is no state: the earlier steps' are not replayed),
            then play from ID (a retake), the clock set to the time ID would
            have started (picks counted as 0 s).
--selftest  run with CHATQ_CLOAK, CHATQ_NOTRAY, CHATQ_NOFRONT and
            CHATQ_PANEL_DRIVE: each "pick" wait gets "say-pick 0" 1.5 s after
            it begins and must come back as reply 0's id, every delay is
            capped at 0.5 s, and the scene must reach its end within 120 s
            with every scene-in taken. Prints PASS or FAIL. Uses
            <name>-selftest as its data folder.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MOODS = ("idle", "ready", "pleased", "sad", "smug", "angry", "scared")
STATUSES = ("idle", "busy", "running", "waiting", "needs-input", "queued", "cutoff")
PROVIDERS = ("claude", "codex")
VIEWS = ("character", "panel")
SAFE = re.compile(r"^[A-Za-z0-9_.-]+$")
SKIN_ID = re.compile(r"^[a-z0-9-]+$")  # skin::load's
PICK = re.compile(r"^\S+ scene (\S+)\s*$")
STEP_KEYS = {"id", "after", "at", "chat", "usage", "ask", "clear", "say", "mood",
             "wait", "branch", "goto", "end", "patch", "unpatch", "lines", "fire", "drive"}
CHAT_KEYS = {"key", "title", "project", "provider", "status", "ago", "prompt",
             "stateText", "resetsIn", "sessionId", "cwd", "card"}
MAX_REPLIES = 4
PICK_TIMEOUT_SELFTEST = 20.0
DELAY_CAP_SELFTEST = 0.5
SELFTEST_PICK_AFTER = 1.5
SELFTEST_LIMIT = 120.0  # the whole play, so a looping scene fails
READY_TIMEOUT = 20.0    # the overlay up: its overlay-ui.json written
TAKE_TIMEOUT = 5.0      # a file put for the overlay taken
COUNTS = {"waiting": "waiting", "needs-input": "needsInput", "busy": "busy",
          "running": "running", "idle": "idle", "queued": "queued", "cutoff": "cutOff"}
EXE_NAME = "chatq-overlay.exe"
TRIPLE = "x86_64-pc-windows-msvc"


class SceneError(Exception):
    pass


class Ended(Exception):
    """The overlay's End demo (tray): the scene is off already."""


class Restart(Exception):
    """R in the live console: the scene again from its start."""


KEYS_HELP = "keys: Space pause/resume, R restart, Q or Esc end (closing this window ends it too)"
QUIT_KEYS = ("q", "\x1b")
CTL_WORDS = ("pause", "resume", "restart", "stop")
STATUS_BEAT = 2.0    # scene-status.json written at least this often while a director runs
STATUS_STALE = 10.0  # one older is a director gone, its pid perhaps reused
END_LINES = ["clear", "mood -", "end"]
# one writer of scene-in at a time: the console-close handler's thread and
# the play's (put_file); reentrant, as a put's tick may put the drive file
SEND = threading.RLock()


# ---- reading and checking the scene file

def load_scene(path):
    try:
        text = Path(path).read_text(encoding="utf-8-sig")
    except OSError as e:
        raise SceneError(f"cannot read {path}: {e}")
    try:
        scene = json.loads(text)
    except ValueError as e:
        raise SceneError(f"{path}: not JSON: {e}")
    if not isinstance(scene, dict):
        raise SceneError(f"{path}: the top level must be an object")
    return scene


def skin_dir(scene, base):
    p = Path(str(scene.get("skin", "")))
    return p if p.is_absolute() else (base / p).resolve()


def as_list(v):
    if v is None:
        return []
    return v if isinstance(v, list) else [v]


def drive_ok(d):
    """A drive line: a non-empty string of one line (scene-in is lines)."""
    return isinstance(d, str) and bool(d.strip()) and "\n" not in d and "\r" not in d


def check_scene(scene, base, live=False):
    """(errors, warnings, info) for a scene dict; base is the scene file's folder.
    live: the live overlay's own data stands, so no name or skin is needed."""
    errs, warns = [], []
    info = {"skin_id": None, "max_chars": None}

    def err(m):
        errs.append(m)

    name = scene.get("name")
    if not live and (not isinstance(name, str) or not SAFE.match(name)):
        err('"name" must be a folder name of letters, digits, _ . -')

    if not scene.get("skin"):
        if not live:
            err('"skin" is missing')
    else:
        sd = skin_dir(scene, base)
        sj = sd / "skin.json"
        if not sj.is_file():
            err(f"skin folder has no skin.json: {sd}")
        else:
            try:
                m = json.loads(sj.read_text(encoding="utf-8-sig"))
                info["skin_id"] = m.get("id")
                # "default" is the built-in's id: the overlay wears its own
                if not isinstance(info["skin_id"], str) or not SKIN_ID.match(info["skin_id"]):
                    err("skin.json: id must be [a-z0-9-]+")
                    info["skin_id"] = None
                info["max_chars"] = m.get("maxChars")
            except ValueError as e:
                err(f"skin.json: not JSON: {e}")

    view = scene.get("view", "character")
    if view not in VIEWS:
        err(f'"view" must be one of {VIEWS}')
    place = scene.get("place")
    if place is not None and not (isinstance(place, dict) and
                                  all(isinstance(place.get(k), int) for k in ("x", "y"))):
        err('"place" must be {"x": int, "y": int}')

    chat_keys = set()

    def check_chat(c, where):
        if not isinstance(c, dict) or not isinstance(c.get("key"), str) or not c["key"]:
            err(f"{where}: a chat needs a string key")
            return
        for k in c:
            if k not in CHAT_KEYS:
                warns.append(f"{where}: unknown chat field {k!r}")
        if "status" in c and c["status"] not in STATUSES:
            err(f"{where}: status {c['status']!r} is not one of {STATUSES}")
        if "provider" in c and c["provider"] not in PROVIDERS:
            err(f"{where}: provider {c['provider']!r} is not one of {PROVIDERS}")
        for k in ("ago", "resetsIn"):
            if k in c and not isinstance(c[k], (int, float)):
                err(f"{where}: {k} must be a number")
        if "card" in c and not isinstance(c["card"], dict):
            err(f"{where}: card must be an object (the hover card's model: Todos, Turns)")

    def check_usage(u, where):
        if not isinstance(u, dict) or not isinstance(u.get("provider"), str):
            err(f"{where}: a usage entry needs a provider")
            return
        for w in as_list(u.get("windows")):
            if not isinstance(w, dict) or not isinstance(w.get("label"), str) \
                    or not isinstance(w.get("percent"), (int, float)):
                err(f"{where}: a window needs a label and a percent")

    for i, c in enumerate(as_list(scene.get("chats"))):
        check_chat(c, f"chats[{i}]")
        if isinstance(c, dict) and isinstance(c.get("key"), str):
            if c["key"] in chat_keys:
                err(f"chats[{i}]: key {c['key']!r} twice")
            chat_keys.add(c["key"])
    for i, u in enumerate(as_list(scene.get("usage"))):
        check_usage(u, f"usage[{i}]")

    steps = scene.get("steps")
    if not isinstance(steps, list) or not steps:
        err('"steps" must be a non-empty list')
        steps = []
    ids = {}
    for i, s in enumerate(steps):
        if isinstance(s, dict) and "id" in s:
            if not isinstance(s["id"], str) or not s["id"]:
                err(f"steps[{i}]: id must be a non-empty string")
            elif s["id"] in ids:
                err(f"steps[{i}]: id {s['id']!r} twice")
            else:
                ids[s["id"]] = i

    # the overlay knows these 7 only (skin::Mood), a skin lacking one
    # wearing its fallback
    def check_mood(m, where):
        name = m.get("name") if isinstance(m, dict) else m
        if name == "-" and not isinstance(m, dict):
            return
        if not isinstance(name, str) or name not in MOODS:
            err(f"{where}: unknown mood {name!r} (known: {list(MOODS)})")
        if isinstance(m, dict) and "ms" in m and not (isinstance(m["ms"], int) and m["ms"] > 0):
            err(f"{where}: ms must be a whole number above 0")

    for i, s in enumerate(steps):
        w = f"step {s.get('id', i) if isinstance(s, dict) else i}"
        if not isinstance(s, dict):
            err(f"steps[{i}] is not an object")
            continue
        for k in s:
            if k not in STEP_KEYS:
                warns.append(f"{w}: unknown key {k!r}")
        if "after" in s and "at" in s:
            err(f"{w}: after and at together")
        for k in ("after", "at"):
            if k in s and not (isinstance(s[k], (int, float)) and s[k] >= 0):
                err(f"{w}: {k} must be a number from 0")
        for c in as_list(s.get("chat")):
            check_chat(c, w)
        for u in as_list(s.get("usage")):
            check_usage(u, w)
        if s.get("ask") is not None and not isinstance(s["ask"], dict):
            err(f"{w}: ask must be an object or null")
        reply_ids = set()
        if "say" in s:
            say = s["say"]
            if not isinstance(say, dict) or not isinstance(say.get("text"), str) or not say["text"]:
                err(f"{w}: say needs a text")
            else:
                mc = info["max_chars"]
                if isinstance(mc, int) and len(say["text"]) > mc:
                    warns.append(f"{w}: say text is {len(say['text'])} chars, over the skin's {mc}")
                if "name" in say and not isinstance(say["name"], str):
                    err(f"{w}: say name must be a string")
                # a say's mood is a plain name, held to the next mood: the
                # overlay drops the whole box for any other (cue.rs said_of)
                if say.get("mood") is not None and (
                        not isinstance(say["mood"], str) or say["mood"] not in MOODS):
                    err(f"{w}: say mood {say['mood']!r} must be one of {list(MOODS)}; "
                        "for ms or '-', use the step's mood")
                reps = say.get("replies", [])
                if not isinstance(reps, list) or len(reps) > MAX_REPLIES:
                    err(f"{w}: replies must be a list of at most {MAX_REPLIES}")
                else:
                    for r in reps:
                        if not isinstance(r, dict) or not isinstance(r.get("id"), str) \
                                or not SAFE.match(r["id"]) or not isinstance(r.get("label"), str):
                            err(f"{w}: a reply needs an id (letters, digits, _ . -) and a label")
                        elif r["id"] == "click":
                            err(f"{w}: the reply id 'click' is the box click's")
                        elif r["id"] in reply_ids:
                            err(f"{w}: reply id {r['id']!r} twice")
                        else:
                            reply_ids.add(r["id"])
        if "mood" in s:
            check_mood(s["mood"], w)
        if "patch" in s and not isinstance(s["patch"], dict):
            err(f"{w}: patch must be an object")
        if "lines" in s and s["lines"] not in ("on", "off"):
            err(f'{w}: lines must be "on" or "off"')
        if "fire" in s and not (isinstance(s["fire"], str) and s["fire"].strip()):
            err(f"{w}: fire must be an event id, then words naming its chat or window")
        if "drive" in s and not all(drive_ok(d) for d in as_list(s["drive"])):
            err(f"{w}: drive must be a drive line, or a list of them (hover demo:house, "
                "key key:delete)")
        elif "drive" in s and not as_list(s["drive"]):
            err(f"{w}: drive is an empty list")
        if not live and any(k in s for k in ("patch", "unpatch", "lines", "fire")):
            warns.append(f"{w}: patch, unpatch, lines and fire act only with --live")
        wait = s.get("wait")
        if wait is not None and wait != "pick" and not (
                isinstance(wait, (int, float)) and not isinstance(wait, bool) and wait >= 0):
            err(f'{w}: wait must be "pick" or a number of seconds')
        # the box shows in Character view only (App::redraw_hud): in the
        # panel a say is never seen and a pick never comes
        if not live and view == "panel" and ("say" in s or wait == "pick"):
            err(f'{w}: say and "wait": "pick" need "view": "character"')
        if "branch" in s:
            br = s["branch"]
            if wait != "pick":
                err(f'{w}: branch needs "wait": "pick"')
            if not isinstance(br, dict):
                err(f"{w}: branch must be an object")
            else:
                for rid, target in br.items():
                    if not isinstance(target, str) or target not in ids:
                        err(f"{w}: branch {rid!r} goes to {target!r}, no such step")
                    if "say" in s and rid != "click" and rid not in reply_ids:
                        warns.append(f"{w}: branch {rid!r} is not a reply of this step's box")
        if "goto" in s:
            if not isinstance(s["goto"], str) or s["goto"] not in ids:
                err(f"{w}: goto {s['goto']!r}, no such step")
            if s.get("end"):
                err(f"{w}: goto and end together")
    return errs, warns, info


def print_summary(scene, errs, warns, info):
    steps = scene.get("steps") if isinstance(scene.get("steps"), list) else []
    print(f"scene {scene.get('name')!r}: skin {info['skin_id']!r}, view "
          f"{scene.get('view', 'character')}, {len(as_list(scene.get('chats')))} chats, "
          f"{len(steps)} steps")
    for i, s in enumerate(steps):
        if isinstance(s, dict):
            bits = [k for k in ("chat", "usage", "ask", "patch", "unpatch", "lines", "fire",
                                "drive", "clear", "say", "mood", "wait") if k in s]
            print(f"  {i + 1:2}. {str(s.get('id', '-')):<12} {' '.join(bits)}")
    for w in warns:
        print(f"warning: {w}")
    for e in errs:
        print(f"error: {e}")
    print("check: " + ("FAILED" if errs else "ok"))


# ---- files

def replace_file(src, dst):
    for n in range(10):
        try:
            os.replace(src, dst)
            return
        except PermissionError:
            if n == 9:
                raise
            time.sleep(0.02)


# ---- demo mode: the scene's state as patches (the overlay's app/demo.rs)

def chat_row(c):
    """A scene chat as a patch row: a made-up chat keyed demo:<key>."""
    r = {"key": "demo:" + c["key"]}
    for k in ("title", "project", "provider", "status", "prompt", "stateText", "ago", "resetsIn",
              "sessionId", "cwd", "card"):
        if k in c:
            r[k] = c[k]
    if c.get("status") == "cutoff":
        r["stop"] = "limit"
    return r


def usage_rows(u):
    out = []
    for w in as_list(u.get("windows")):
        o = {"provider": u["provider"], "window": w["label"], "percent": w["percent"],
             "limited": bool(w.get("limited", False))}
        if "resetsIn" in w:
            o["resetsIn"] = w["resetsIn"]
        out.append(o)
    return out


def state_patch(chats, usage, ask_set=False, ask=None, only=False):
    """One patch for chats, usage and the ask; None when there is nothing."""
    p = {}
    rows = [chat_row(c) for c in as_list(chats)]
    if rows:
        p["rows"] = rows
    us = [o for u in as_list(usage) for o in usage_rows(u)]
    if us:
        p["usage"] = us
    if ask_set:
        if ask is None:
            p["header"] = {"ask": None}
        else:
            a = {"count": 1, "keys": [], "titles": [], "at": int(time.time() * 1000)}
            a.update(ask)
            p["header"] = {"ask": a}
    if only:
        p["only"] = True
    return p or None


def patch_line(p):
    return "patch " + json.dumps(p, ensure_ascii=False, separators=(",", ":"))


def stamped(p):
    """A step's patch with now as each header.reload entry's missing
    seenAt: the reload box counts its 30 s from it (hud.status_boxes), and
    a scene file has no clock of its own."""
    h = p.get("header")
    rl = h.get("reload") if isinstance(h, dict) else None
    if not isinstance(rl, list):
        return p
    now = int(time.time() * 1000)
    rl = [dict(r, seenAt=now) if isinstance(r, dict) and "seenAt" not in r else r for r in rl]
    return dict(p, header=dict(h, reload=rl))


def demo_lines(step):
    """A live step's lines that come before its box: unpatch, its state and
    patch as patches, lines on|off."""
    out = []
    if step.get("unpatch"):
        out.append("unpatch")
    p = state_patch(step.get("chat"), step.get("usage"), "ask" in step, step.get("ask"))
    if p:
        out.append(patch_line(p))
    if isinstance(step.get("patch"), dict):
        out.append(patch_line(stamped(step["patch"])))
    if step.get("lines") in ("on", "off"):
        out.append(f"lines {step['lines']}")
    return out


def put_file(path, lines, tick=lambda: None):
    """Create path with the lines in one rename, once the overlay has taken the last.

    Never added to: a file the overlay is reading must not change under it.
    tick runs while it waits (the private run's snapshot kept fresh)."""
    with SEND:
        deadline = time.monotonic() + TAKE_TIMEOUT
        while path.exists():
            if time.monotonic() >= deadline:
                raise SceneError(f"the overlay has not taken {path.name} in {TAKE_TIMEOUT:.0f} s; "
                                 "is it running on this data folder? (a build before 1.0.1 takes "
                                 "no live scene-in; before 0.11.24 has no scene seam: pass --exe)")
            tick()
            time.sleep(0.02)
        text = "".join(l + "\n" for l in lines).encode("utf-8")
        tmp = path.with_name(path.name + ".tmp")
        tmp.write_bytes(text)
        os.rename(tmp, path)


def own_console():
    """Demo mode's console: the overlay starts it with stdin, stdout and
    stderr NUL (App::demo), so nothing printed would show and no key
    would be read. In a
    console window with neither stdin nor stdout a console, this takes the
    window's own CONIN$ and CONOUT$. A pipe or a file on either (a
    headless run, its log read by whoever started it) stays as it is."""
    if os.name != "nt":
        return
    import ctypes
    k = ctypes.windll.kernel32
    k.GetStdHandle.restype = ctypes.c_void_p
    k.GetConsoleMode.argtypes = (ctypes.c_void_p, ctypes.POINTER(ctypes.c_uint))
    k.GetFileType.argtypes = (ctypes.c_void_p,)
    mode = ctypes.c_uint()
    if not k.GetConsoleWindow():
        return
    for std in (-10, -11):  # STD_INPUT_HANDLE, STD_OUTPUT_HANDLE
        h = k.GetStdHandle(std)
        if k.GetConsoleMode(h, ctypes.byref(mode)) or k.GetFileType(h) in (1, 3):  # DISK, PIPE
            return
    sys.stdin = open("CONIN$", encoding="utf-8")
    sys.stdout = sys.stderr = open("CONOUT$", "w", encoding="utf-8", buffering=1)


def end_on_close(data):
    """The console's close button ends the scene too (Windows). Python makes
    only Ctrl+C a KeyboardInterrupt; a closed console kills the process
    without its finally, the scene left on. The handler runs on a thread of
    its own: it takes SEND for good, so the play sends nothing after, puts
    the end lines and returns, the process then killed. Keep the result
    referenced: a collected callback crashes the handler."""
    global _CLOSER
    if os.name != "nt":
        return None
    if _CLOSER is not None:  # once: the menu's scene plays through run_live
        return _CLOSER
    import ctypes
    from ctypes import wintypes

    def handler(ev):
        if ev not in (2, 5, 6):  # CTRL_CLOSE, CTRL_LOGOFF, CTRL_SHUTDOWN
            return False
        # Windows kills the process about 5 s after the close
        if SEND.acquire(timeout=2.0):
            try:
                put_file(data / "scene-in", END_LINES)
            except (SceneError, OSError):
                pass
        return True

    h = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.DWORD)(handler)
    ctypes.windll.kernel32.SetConsoleCtrlHandler(h, True)
    _CLOSER = h
    return h


_CLOSER = None


def tail_picks(path, offset):
    """(new offset, [pick ids]) from the complete lines of scene-out past offset."""
    try:
        with open(path, "rb") as f:
            f.seek(offset)
            data = f.read()
    except OSError:
        return offset, []
    end = data.rfind(b"\n") + 1
    out = []
    for line in data[:end].decode("utf-8", "replace").splitlines():
        m = PICK.match(line)
        if m:
            out.append(m.group(1))
    return offset + end, out


def take_lines(path):
    """The lines of a file put_file wrote, taken (renamed, read, deleted) as
    the overlay takes scene-in; [] when there is none."""
    taken = path.with_name(path.name + ".taken")
    try:
        os.replace(path, taken)
    except OSError:
        return []
    try:
        text = taken.read_text(encoding="utf-8")
    except OSError:
        text = ""
    taken.unlink(missing_ok=True)
    return [l.strip() for l in text.splitlines() if l.strip()]


def put_taken(path, lines, who):
    """put_file, then wait until it is taken; False (the file gone again) when
    it is not taken in TAKE_TIMEOUT."""
    put_file(path, lines)
    deadline = time.monotonic() + TAKE_TIMEOUT
    while path.exists():
        if time.monotonic() >= deadline:
            path.unlink(missing_ok=True)
            print(f"error: {who} has not taken {path.name} in {TAKE_TIMEOUT:.0f} s")
            return False
        time.sleep(0.02)
    return True


def pid_alive(pid):
    """True while a process of that id runs (Windows; elsewhere, kill 0)."""
    if os.name != "nt":
        try:
            os.kill(pid, 0)
            return True
        except OSError:
            return False
    import ctypes
    k = ctypes.windll.kernel32
    k.OpenProcess.restype = ctypes.c_void_p
    k.GetExitCodeProcess.argtypes = (ctypes.c_void_p, ctypes.POINTER(ctypes.c_ulong))
    k.CloseHandle.argtypes = (ctypes.c_void_p,)
    h = k.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not h:
        return False
    code = ctypes.c_ulong()
    ok = k.GetExitCodeProcess(h, ctypes.byref(code))
    k.CloseHandle(h)
    return bool(ok) and code.value == 259  # STILL_ACTIVE


def read_status(data):
    """The live director's scene-status.json; None when no director runs
    (no file, or one left by a director killed without its finally: its
    pid gone, or the file not written for STATUS_STALE s, a pid reused)."""
    path = data / "scene-status.json"
    for _ in range(25):  # a read can meet the director's replace (Windows)
        try:
            if time.time() - path.stat().st_mtime > STATUS_STALE:
                return None
            st = json.loads(path.read_text(encoding="utf-8"))
            break
        except FileNotFoundError:
            return None
        except (OSError, ValueError):
            time.sleep(0.02)
    else:
        return None
    if not isinstance(st, dict) or not pid_alive(int(st.get("pid", 0))):
        return None
    return st


def find_exe(arg):
    if arg:
        p = Path(arg)
        if not p.is_file():
            raise SceneError(f"--exe {arg}: no such file")
        return p
    built = ROOT / "native" / "overlay" / "target" / TRIPLE / "release" / EXE_NAME
    if built.is_file():
        return built
    staged = sorted((ROOT / "bin").glob(f"*/{TRIPLE}/{EXE_NAME}"),
                    key=lambda p: p.stat().st_mtime, reverse=True)
    if staged:
        return staged[0]
    raise SceneError(f"no {EXE_NAME} found ({built}); build it or pass --exe")


def overlay_running():
    try:
        out = subprocess.run(["tasklist", "/FI", f"IMAGENAME eq {EXE_NAME}", "/FO", "CSV", "/NH"],
                             capture_output=True, text=True, timeout=20).stdout
    except (OSError, subprocess.SubprocessError):
        print("warning: tasklist failed; cannot tell whether the real overlay runs")
        return False
    return EXE_NAME.lower() in out.lower()


# ---- the director

class Director:
    def __init__(self, scene, base, args):
        self.scene = scene
        self.args = args
        self.selftest = args.selftest
        self.live = args.live is not None
        info = check_scene(scene, base, self.live)[2]
        self.skin_src = skin_dir(scene, base)
        self.skin_id = info["skin_id"]
        if self.live:
            self.data = Path(args.live)
        else:
            name = scene["name"] + ("-selftest" if self.selftest else "")
            self.data = ROOT / "data" / "scene" / name
        self.steps = scene["steps"]
        self.index = {s["id"]: i for i, s in enumerate(self.steps) if "id" in s}
        self.chats = {}
        self.usage = {}
        self.ask = None
        self.proc = None
        self.log_f = None
        self.t0 = time.monotonic()
        self.next_snap = 0.0
        self.last_at = 0
        self.drive_at = None
        self.picks_seen = 0
        self.box = []       # the replies of the box up, as sent
        self.limit = None   # the selftest's end of play, monotonic
        self.out_at = 0     # scene-out read to here (live: the tray's End demo)
        self.shift = 0.0    # seconds paused in all, pump's deadlines moved by it
        self.keys = self.live and os.name == "nt" and sys.stdin.isatty()
        self.ctl_q = []     # scene-ctl lines taken, not yet acted on
        self.picks = []     # scene-ctl picks, for the pick wait up
        self.waiting = False  # a pick wait is up
        self.step = None    # the step playing, its id or #n (scene-status.json)
        self.paused = False
        self.picked = 0     # scene-ctl picks a wait took: a driver's proof its pick acted
        self.beat_at = 0.0  # monotonic: scene-status.json written again then (STATUS_BEAT)

    # -- log
    def log(self, msg):
        line = f"[{time.monotonic() - self.t0:6.1f}s] {msg}"
        print(line, flush=True)
        if self.log_f:
            self.log_f.write(line + "\n")
            self.log_f.flush()

    # -- state
    def apply_chat(self, c):
        now = int(time.time() * 1000)
        cur = self.chats.get(c["key"])
        new = cur is None
        if new:
            cur = {"key": c["key"], "title": c["key"], "project": c["key"], "provider": "claude",
                   "status": "idle", "prompt": "", "stateText": "", "since": now}
            self.chats[c["key"]] = cur
        old = cur["status"]
        for k in ("title", "project", "provider", "status", "prompt", "stateText"):
            if k in c:
                cur[k] = c[k]
        if "ago" in c:
            cur["since"] = now - int(c["ago"] * 1000)
        elif cur["status"] != old:
            cur["since"] = now
        if "resetsIn" in c:
            cur["resetsAt"] = now + int(c["resetsIn"] * 60000)
        elif cur["status"] == "cutoff" and "resetsAt" not in cur:
            cur["resetsAt"] = now + 30 * 60000

    def apply_usage(self, u):
        now = int(time.time() * 1000)
        wins = []
        for w in as_list(u.get("windows")):
            o = {"label": w["label"], "percent": w["percent"], "limited": bool(w.get("limited", False))}
            if "resetsIn" in w:
                o["resetsAt"] = now + int(w["resetsIn"] * 60000)
            wins.append(o)
        self.usage[u["provider"]] = {"provider": u["provider"], "windows": wins}

    def apply_ask(self, a):
        if a is None:
            self.ask = None
            return
        ask = {"count": 1, "keys": [], "titles": [], "at": int(time.time() * 1000)}
        ask.update(a)
        self.ask = ask

    def apply_state(self, step):
        """The step's chat, usage and ask changes; True when it had any."""
        had = False
        for c in as_list(step.get("chat")):
            self.apply_chat(c)
            had = True
        for u in as_list(step.get("usage")):
            self.apply_usage(u)
            had = True
        if "ask" in step:
            self.apply_ask(step["ask"])
            had = True
        return had

    def row(self, c):
        sid = str(uuid.uuid5(uuid.NAMESPACE_URL, "scene:" + c["key"]))
        kind = {"cutoff": "cutoff", "queued": "job"}.get(c["status"], "session")
        r = {"key": f"s:{sid}", "kind": kind, "provider": c["provider"], "status": c["status"],
             "where": "here", "sessionId": sid, "title": c["title"], "project": c["project"],
             "cwd": "C:\\scene\\" + c["project"], "prompt": c["prompt"], "stateText": c["stateText"],
             "since": c["since"]}
        if c["status"] == "cutoff":
            r["stop"] = "limit"
            r["resetsAt"] = c.get("resetsAt", 0)
        if c["status"] == "queued":
            r["sendAt"] = c["since"] + 30 * 60000
        return r

    def write_snapshot(self):
        if self.live:
            return  # the live host's overlay.json stands
        now = max(int(time.time() * 1000), self.last_at + 1)
        self.last_at = now
        header = {"usage": list(self.usage.values()), "reload": []}
        if self.ask:
            header["ask"] = self.ask
        # the tray's dot and tooltip read these, not the rows
        counts = {k: 0 for k in COUNTS.values()}
        counts.update(unread=0, auto=0)
        for c in self.chats.values():
            counts[COUNTS[c["status"]]] += 1
        snap = {"schema": 1, "version": "0.0.0", "pid": os.getpid(), "at": now,
                "header": header, "counts": counts, "config": {}, "commands": [],
                "rows": [self.row(c) for c in self.chats.values()], "recent": [], "recentMore": [],
                "events": [],
                "ui": {"spin": False, "console": False, "closing": False, "script": "",
                       "claudeHome": str(self.data / "claude"), "tabs": []}}
        tmp = self.data / "overlay.json.tmp"
        tmp.write_text(json.dumps(snap, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
        replace_file(tmp, self.data / "overlay.json")
        self.next_snap = time.monotonic() + 1.0

    # -- the data folder
    def prepare(self):
        d = self.data
        d.mkdir(parents=True, exist_ok=True)
        for n in ("scene-in", "scene-in.tmp", "scene-out", "drive", "drive.tmp", "overlay-cmd",
                  "overlay-ui.json"):
            try:
                (d / n).unlink()
            except FileNotFoundError:
                pass
        shutil.rmtree(d / "skins", ignore_errors=True)
        shutil.copytree(self.skin_src, d / "skins" / self.skin_id,
                        ignore=shutil.ignore_patterns(".git", "*.webm"))
        view = self.scene.get("view", "character")
        state = {"skin": self.skin_id, "disguise": view == "panel",
                 "hidden": False, "collapsed": False}
        if self.scene.get("place"):
            state["x"], state["y"] = self.scene["place"]["x"], self.scene["place"]["y"]
        (d / "overlay-state.json").write_text(json.dumps(state), encoding="utf-8")
        self.log_f = open(d / "scene.log", "w", encoding="utf-8")
        for c in as_list(self.scene.get("chats")):
            self.apply_chat(c)
        for u in as_list(self.scene.get("usage")):
            self.apply_usage(u)

    def start_exe(self, exe):
        env = dict(os.environ)
        env["CHATQ_PANEL_SCENE"] = str(self.data / "scene-in")
        if self.selftest:
            for k in ("CHATQ_CLOAK", "CHATQ_NOTRAY", "CHATQ_NOFRONT"):
                env[k] = "1"
            env["CHATQ_PANEL_DRIVE"] = str(self.data / "drive")
        self.write_snapshot()
        since = int(time.time() * 1000)
        flags = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0)
        self.proc = subprocess.Popen([str(exe), str(self.data), "--since", str(since)],
                                     stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                                     stderr=subprocess.DEVNULL, env=env, cwd=str(self.data),
                                     creationflags=flags)
        self.log(f"overlay started: {exe} (pid {self.proc.pid}), data {self.data}")

    def wait_ready(self):
        """Until the overlay is up, its overlay-ui.json written: the scene's clock starts then."""
        ui = self.data / "overlay-ui.json"
        self.pump(time.monotonic() + READY_TIMEOUT, ui.exists)
        if not ui.exists():
            raise SceneError(f"the overlay wrote no overlay-ui.json in {READY_TIMEOUT:.0f} s")

    def stop_exe(self):
        p = self.proc
        if not p:
            return None
        try:
            p.stdin.close()
        except OSError:
            pass
        try:
            return p.wait(timeout=10)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            return None

    # -- time
    def watch_end(self):
        """The overlay's End demo, `scene ended` in scene-out: Ended."""
        self.out_at, ids = tail_picks(self.data / "scene-out", self.out_at)
        if "ended" in ids:
            raise Ended()

    def key(self):
        """A key pressed in the console, lower case; None for none."""
        import msvcrt
        while msvcrt.kbhit():
            k = msvcrt.getwch()
            if k in ("\x00", "\xe0"):  # an arrow or F key: its second half
                msvcrt.getwch()
                continue
            return k.lower()
        return None

    def control(self):
        """The next control word: a console key (Space "toggle", R
        "restart", Q or Esc "stop") or a scene-ctl line (pause, resume,
        restart, stop); None for none. A scene-ctl pick goes to picks
        while a pick wait is up, and is dropped, logged, when none is."""
        if self.keys:
            k = self.key()
            if k in QUIT_KEYS:
                return "stop"
            if k == "r":
                return "restart"
            if k == " ":
                return "toggle"
        if time.monotonic() >= self.beat_at:
            self.write_status()
        if not self.ctl_q:
            self.ctl_q = take_lines(self.data / "scene-ctl")
        while self.ctl_q:
            verb, _, rest = self.ctl_q.pop(0).partition(" ")
            if verb == "pick" and rest.strip():
                pid = rest.strip()
                if not self.waiting or self.paused:
                    self.log(f"scene-ctl: pick {pid} dropped: "
                             + ("paused" if self.paused else "no pick wait up"))
                elif pid != "click" and pid not in [r["id"] for r in self.box]:
                    self.log(f"scene-ctl: pick {pid} dropped: not a reply of this box")
                else:
                    self.picks.append(pid)
                continue
            if verb in CTL_WORDS:
                return verb
            self.log(f"scene-ctl: {verb!r} is not one of {CTL_WORDS + ('pick',)}")
        return None

    def keys_tick(self):
        """Stop ends, restart restarts, a pause holds until resume (or Space
        again): the scene's clock, and pump's deadlines, moved by the pause.
        From the console's keys and scene-ctl alike (control)."""
        c = self.control()
        if c is None or c == "resume":
            return
        if c == "stop":
            raise KeyboardInterrupt
        if c == "restart":
            raise Restart()
        self.log("paused (Space or --resume resumes)")
        self.paused = True
        self.write_status()
        since = time.monotonic()
        try:
            while True:
                c = self.control()
                if c == "stop":
                    raise KeyboardInterrupt
                if c == "restart":
                    raise Restart()
                if c in ("toggle", "resume"):
                    break
                self.watch_end()
                time.sleep(0.05)
        finally:
            self.paused = False
            self.write_status()
        d = time.monotonic() - since
        self.t0 += d
        self.shift += d
        if self.drive_at is not None:
            self.drive_at += d
        self.log("resumed")

    def write_status(self):
        """Where a live play is, for --status and a headless driver:
        <data>/scene-status.json, written whole through a rename, at each
        change and every STATUS_BEAT s (control), so a file not written
        for STATUS_STALE s is a director gone (read_status)."""
        if not self.live:
            return
        self.beat_at = time.monotonic() + STATUS_BEAT
        st = {"pid": os.getpid(), "scene": self.scene.get("name", ""), "step": self.step,
              "paused": self.paused, "pick": [r["id"] for r in self.box] if self.waiting else None,
              "picked": self.picked, "t": round(time.monotonic() - self.t0, 1)}
        tmp = self.data / "scene-status.json.tmp"
        # Windows refuses the replace while a --status has the file open:
        # tried again, as a status lost stays wrong until the next step
        for _ in range(25):
            try:
                tmp.write_text(json.dumps(st), encoding="utf-8")
                os.replace(tmp, self.data / "scene-status.json")
                return
            except OSError:
                time.sleep(0.02)
        self.log("warning: scene-status.json not written")

    def tick(self):
        if self.live:
            self.watch_end()
            self.keys_tick()
        now = time.monotonic()
        if now >= self.next_snap:
            self.write_snapshot()
        if self.proc and self.proc.poll() is not None:
            raise SceneError(f"the overlay exited early (code {self.proc.returncode})")
        if self.limit is not None and now >= self.limit:
            raise SceneError(f"the scene did not end within {SELFTEST_LIMIT:.0f} s")
        if self.drive_at is not None and now >= self.drive_at:
            self.drive_at = None
            self.put(self.data / "drive", ["say-pick 0"])

    def pump(self, until, stop=None):
        """Keep the overlay fed until the monotonic time, or stop() says so;
        a pause (keys_tick) moves the time on by its length."""
        base = self.shift
        while True:
            self.tick()
            if stop and stop():
                return
            left = until + (self.shift - base) - time.monotonic()
            if left <= 0:
                return
            time.sleep(min(0.05, left))

    def delay(self, secs):
        return min(secs, DELAY_CAP_SELFTEST) if self.selftest else secs

    # -- the seam
    def put(self, path, lines):
        put_file(path, lines, self.tick)

    def say_line(self, say):
        o = {"name": say.get("name", ""), "text": say["text"]}
        if say.get("replies"):
            o["replies"] = [{"id": r["id"], "label": r["label"], "primary": bool(r.get("primary", False))}
                            for r in say["replies"]]
        if say.get("mood"):
            o["mood"] = say["mood"]
        return "say " + json.dumps(o, ensure_ascii=False, separators=(",", ":"))

    def lines_of(self, step):
        out = demo_lines(step) if self.live else []
        if step.get("clear"):
            out.append("clear")
        if "say" in step:
            out.append(self.say_line(step["say"]))
        if "mood" in step:
            m = step["mood"]
            if isinstance(m, dict):
                out.append(f"mood {m['name']}" + (f" {m['ms']}" if m.get("ms") else ""))
            else:
                out.append(f"mood {m}")
        if self.live and isinstance(step.get("fire"), str):
            out.append(f"fire {step['fire']}")
        # last: a hover or a key click acts on the rows the lines above made
        for d in as_list(step.get("drive")):
            out.append(f"drive {d}")
        return out

    # -- the play
    def silent(self, upto):
        for s in self.steps[:upto]:
            self.apply_state(s)

    def wait_pick(self, offset):
        cmd = self.data / "scene-out"
        found = []
        limit = time.monotonic() + PICK_TIMEOUT_SELFTEST if self.selftest else None
        if self.selftest:
            self.drive_at = time.monotonic() + SELFTEST_PICK_AFTER

        def got():
            nonlocal offset, ctl
            offset, ids = tail_picks(cmd, offset)
            found.extend(i for i in ids if i != "ended")  # the tray's, watch_end's
            if self.picks and not found:  # scene-ctl's (control)
                found.append(self.picks[0])
                ctl = True
            self.picks.clear()
            return bool(found)

        ctl = False
        self.waiting = True
        self.write_status()
        try:
            self.pump(limit if limit else float("inf"), got)
        finally:
            self.waiting = False
            self.picks.clear()
            if ctl:
                self.picked += 1
            self.write_status()
        if ctl and found[0] != "click":
            # as a click on a reply ends the box (stage.rs say_pick); a
            # click leaves it up
            self.put(self.data / "scene-in", ["clear"])
        if not found:
            raise SceneError("no pick within the selftest's time")
        if self.selftest and self.box and found[0] != self.box[0]["id"]:
            raise SceneError(f"picked {found[0]!r}; say-pick 0 is {self.box[0]['id']!r}")
        self.picks_seen += 1
        self.box = []
        return found[0]

    def planned(self, upto):
        """The scene's time at the start of step upto, played in order: the steps
        before it by their at, after and number waits (a pick's wait counts 0)."""
        t = 0.0
        for s in self.steps[:upto]:
            t = s["at"] if "at" in s else t + s.get("after", 0)
            if isinstance(s.get("wait"), (int, float)) and not isinstance(s["wait"], bool):
                t += s["wait"]
        return t

    def play(self, start):
        i = start
        reached_end = False
        while i is not None and i < len(self.steps):
            s = self.steps[i]
            now = time.monotonic()
            if "at" in s:
                wait = max(0.0, self.t0 + s["at"] - now)
            else:
                wait = s.get("after", 0)
            self.pump(now + self.delay(wait))
            offset = 0
            try:
                offset = (self.data / "scene-out").stat().st_size
            except OSError:
                pass
            label = s.get("id", f"#{i + 1}")
            self.step = label
            self.write_status()
            bits = []
            if self.apply_state(s):
                self.write_snapshot()
                bits.append("state")
            lines = self.lines_of(s)
            if lines:
                self.put(self.data / "scene-in", lines)
                bits += [l.split(" ", 1)[0] for l in lines]
            if s.get("clear"):
                self.box = []
            if "say" in s:
                self.box = s["say"].get("replies", [])
            say = s.get("say")
            if say:
                bits.append(repr(say["text"][:48]))
            nxt = i + 1
            w = s.get("wait")
            pick = None
            if w == "pick":
                bits.append("waiting for a pick")
                self.log(f"step {label}: {' '.join(bits)}")
                pick = self.wait_pick(offset)
                self.log(f"step {label}: picked {pick}")
            else:
                if isinstance(w, (int, float)):
                    bits.append(f"waiting {w}s")
                self.log(f"step {label}: {' '.join(bits)}")
                if isinstance(w, (int, float)):
                    self.pump(time.monotonic() + self.delay(w))
            if pick is not None and pick in s.get("branch", {}):
                nxt = self.index[s["branch"][pick]]
            elif "goto" in s:
                nxt = self.index[s["goto"]]
            if s.get("end"):
                reached_end = True
                break
            i = nxt
        else:
            reached_end = True
        return reached_end


ONE_SHOT = ("say", "mood", "end", "usage", "limit", "chat", "fire", "lines", "patch", "unpatch",
            "drive")


def one_shot_lines(args):
    """The one-shot options' lines, in a fixed order: the data first, the
    box last, so a say sees the data it speaks of."""
    lines = []
    if args.unpatch:
        lines.append("unpatch")
    if args.lines:
        lines.append(f"lines {args.lines}")
    for prov, win, pct in args.usage or []:
        lines.append(patch_line({"usage": [{"provider": prov, "window": win,
                                            "percent": int(pct), "limited": int(pct) >= 100}]}))
    for prov in args.limit or []:
        # the 5h window full and limited, and the provider's chats cut off:
        # the host's picture of a limit hit (the cut line, the red gauge)
        lines.append(patch_line({
            "usage": [{"provider": prov, "window": "5h", "percent": 100, "limited": True,
                       "resetsIn": 120}],
            "rows": [{"match": "", "provider": prov, "status": "cutoff", "stop": "limit",
                      "resetsIn": 120}]}))
    for m, status in args.chat or []:
        # "done" is a chat at work going idle: QUEST COMPLETE and the done
        # line come only from busy, running, waiting or needs-input
        status = {"done": "idle"}.get(status, status)
        if status not in STATUSES:
            raise SceneError(f"--chat: {status!r} is not done or one of {STATUSES}")
        lines.append(patch_line({"rows": [{"match": m, "status": status}]}))
    if args.patch:
        lines.append(patch_line(json.loads(args.patch)))
    for f in args.fire or []:
        lines.append("fire " + " ".join(f))
    if args.say is not None:
        o = {"name": args.name or "", "text": args.say}
        lines.append("say " + json.dumps(o, ensure_ascii=False, separators=(",", ":")))
    if args.mood:
        lines.append(f"mood {args.mood}")
    for d in getattr(args, "drive", None) or []:
        if not drive_ok(d):
            raise SceneError("--drive: a drive line, such as 'hover demo:house'")
        lines.append(f"drive {d.strip()}")
    if args.end:
        lines.append("end")
    return lines


def one_shot(args):
    """The one-shot options' lines on the live overlay, at once."""
    lines = one_shot_lines(args)
    sent = Path(args.live) / "scene-in"
    if not sent.parent.is_dir():
        print(f"error: no data folder {sent.parent}")
        return 1
    if not put_taken(sent, lines, "the overlay"):
        print("is it running on this data folder (a build from 1.0.1)?")
        return 1
    print("sent: " + ", ".join(l.split(" ", 1)[0] for l in lines))
    return 0


CTL = ("pause", "resume", "restart", "stop", "pick")


def ctl_shot(args):
    """--pause, --resume, --restart, --stop, --pick ID: one scene-ctl line
    to the live director, returned once it took it. A pick is checked
    against the wait up first (scene-status.json): no wait, or an id not
    among its replies (nor "click"), is an error."""
    data = Path(args.live)
    st = read_status(data)
    if st is None:
        print(f"error: no live scene is playing on {data}")
        return 1
    if args.pick is not None:
        ids = st.get("pick")
        if ids is None:
            print(f"error: step {st.get('step')} is not waiting for a pick")
            return 1
        if st.get("paused"):
            print("error: the scene is paused; --resume first")
            return 1
        if args.pick != "click" and args.pick not in ids:
            print(f"error: {args.pick!r} is not one of the replies {ids} (or click)")
            return 1
        line = f"pick {args.pick}"
    else:
        line = next(w for w in CTL_WORDS if getattr(args, w))
    if not put_taken(data / "scene-ctl", [line], "the director"):
        return 1
    if args.pick is not None:
        # taken is not acted on: the wait may have ended (a click) between
        # the check and the take; the director counts the picks it took
        n = st.get("picked", 0)
        deadline = time.monotonic() + TAKE_TIMEOUT
        while ((read_status(data) or {}).get("picked", n)) == n:
            if time.monotonic() >= deadline or read_status(data) is None:
                print(f"error: pick {args.pick} dropped: the pick wait ended before it came")
                return 1
            time.sleep(0.05)
    print(f"sent: {line}")
    return 0


def print_status(args):
    st = read_status(Path(args.live))
    if st is None:
        print("no scene")
        return 0
    state = "paused" if st.get("paused") else "playing"
    if st.get("pick") is not None:
        state += ", waiting for a pick: " + " ".join(st["pick"] + ["click"])
    print(f"scene {st.get('scene')!r}: step {st.get('step') or '(none yet)'}, {state}, "
          f"at {st.get('t')} s (pid {st.get('pid')})")
    return 0


def run_live(scene, scene_path, start, args):
    own_console()
    if not overlay_running():
        print(f"error: no {EXE_NAME} is running; --live plays on the running overlay")
        return 1
    dr = Director(scene, scene_path.parent, args)
    if not dr.data.is_dir():
        print(f"error: no data folder {dr.data}")
        return 1
    (dr.data / "scene-out").unlink(missing_ok=True)
    (dr.data / "scene-ctl").unlink(missing_ok=True)  # one left by a driver with no director
    closer = end_on_close(dr.data)  # noqa: F841 - held, see end_on_close
    if dr.keys:
        print(KEYS_HELP, flush=True)
    ended = False
    dr.write_status()
    try:
        while True:
            try:
                # the scene's chats and usage, and a retake's earlier steps'
                # state, as patches before the first step
                first = []
                p = state_patch(scene.get("chats"), scene.get("usage"),
                                only=bool(scene.get("only")))
                if p:
                    first.append(patch_line(p))
                for s in scene["steps"][:start]:
                    first += demo_lines(s)
                if first:
                    dr.put(dr.data / "scene-in", first)
                dr.t0 = time.monotonic() - dr.planned(start)
                dr.box = []
                dr.play(start)
                dr.log("scene ended")
                break
            except Restart:
                # the end lets every patch go; the next put turns it on again
                put_file(dr.data / "scene-in", END_LINES)
                dr.log("restart")
                dr.step = None
                dr.write_status()
    except Ended:
        ended = True
        dr.log("ended from the tray: the skin's lines are back")
    except KeyboardInterrupt:
        dr.log("interrupted")
    except SceneError as e:
        dr.log(f"error: {e}")
    finally:
        if not ended:
            try:
                put_file(dr.data / "scene-in", END_LINES)
                dr.log("scene off: the skin's lines are back")
            except (SceneError, KeyboardInterrupt) as e:
                dr.log(f"error: the end not sent: {e}")
        (dr.data / "scene-status.json").unlink(missing_ok=True)
    return 0


# ---- the trigger menu (Demo mode from the Settings window)

def menu_target(data):
    """(chat key, its title, provider, window) the menu's triggers are about: the
    host's first chat and its first gauge window, from overlay.json."""
    try:
        snap = json.loads((data / "overlay.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        snap = {}
    rows = snap.get("rows") or []
    usage = (snap.get("header") or {}).get("usage") or []
    key = rows[0].get("key", "") if rows else ""
    title = rows[0].get("title", key) if rows else ""
    prov, win = "claude", "5h"
    if usage and usage[0].get("windows"):
        prov, win = usage[0]["provider"], usage[0]["windows"][0]["label"]
    return key, title, prov, win


def shot(**kw):
    """one_shot_lines for these options alone."""
    a = argparse.Namespace(unpatch=False, lines=None, usage=None, limit=None, chat=None,
                           patch=None, fire=None, say=None, name=None, mood=None, end=False,
                           drive=None)
    for k, v in kw.items():
        setattr(a, k, v)
    return one_shot_lines(a)


def header_patch(h):
    return [patch_line({"header": h})]


def menu_items(key, prov, win):
    """[(key, section, label, [(seconds after the last, lines), ...])]. A
    status change goes from another status first, so the overlay sees it
    as news; a percent from 10, so it crosses its line."""
    def status(s, before="idle"):
        return [(0, shot(chat=[[key, before]])), (1.5, shot(chat=[[key, s]]))]

    def pct(p):
        return [(0, shot(usage=[[prov, win, "10"]])), (1.0, shot(usage=[[prov, win, str(p)]]))]

    def now_ms(extra=0):
        return int(time.time() * 1000) + extra

    return [
        ("1", "Usage", f"{prov} {win} bar to 62%", lambda: pct(62)),
        ("2", "Usage", "75% warning", lambda: pct(76)),
        ("3", "Usage", "90% warning", lambda: pct(91)),
        ("4", "Usage", "usage run out", lambda: [(0, shot(limit=[prov]))]),
        ("5", "Usage", "weekly report", lambda: [(0, shot(fire=[["weekly"]]))]),
        ("a", "Chat", "starts working", lambda: status("busy")),
        ("b", "Chat", "finishes (QUEST COMPLETE)", lambda: status("done", "busy")),
        ("c", "Chat", "needs input", lambda: status("needs-input")),
        ("d", "Chat", "waiting", lambda: status("waiting")),
        ("e", "Chat", "cut off by the limit", lambda: status("cutoff")),
        ("f", "Chat", "20-minute warning", lambda: [(0, shot(fire=[["m20", key]]))]),
        ("g", "Chat", "crash", lambda: [(0, shot(fire=[["crash", key]]))]),
        ("h", "Chat", "529 overloaded", lambda: [(0, shot(fire=[["o529", key]]))]),
        ("i", "Other", "reload ask", lambda: [(0, header_patch(
            {"reload": [{"pid": 1, "window": "w", "seenAt": now_ms()}]}))]),
        ("j", "Other", "memory box (92%)", lambda: [(0, header_patch({"memoryPct": 92}))]),
        ("k", "Other", "leak box", lambda: [(0, header_patch({"notes": [
            {"kind": "leak", "tone": "warn", "text": "chrome grew 3 GB in 12 min"}]}))]),
        ("l", "Other", "error ! box", lambda: [(0, header_patch({"notes": [
            {"kind": "x", "tone": "error", "text": "the watcher stopped"}]}))]),
        ("m", "Other", "limit ask countdown", lambda: [(0, header_patch({"ask": {
            "count": 1, "keys": [], "titles": ["demo"], "deadline": now_ms(5 * 60000)}}))]),
        ("n", "Lines", "morning", lambda: [(0, shot(fire=[["morning"]]))]),
        ("o", "Lines", "late night", lambda: [(0, shot(fire=[["late"]]))]),
        ("s", "Lines", "welcome back", lambda: [(0, shot(fire=[["back"]]))]),
        ("t", "Lines", "all chats idle", lambda: [(0, shot(fire=[["allidle"]]))]),
        ("u", "Lines", "small talk", lambda: [(0, shot(fire=[["talk"]]))]),
    ]


def print_menu(items, title):
    sec = None
    print(f"\nDemo mode: triggers on your real overlay (chat: {title or 'none'})")
    for k, s, label, _ in items:
        if s != sec:
            print(f"  {s}:")
            sec = s
        print(f"    {k}  {label}")
    print("  0  back to real data   p  play a scene   ?  this list   q/Esc  end",
          flush=True)


def run_menu(args):
    """Demo mode: one key, one trigger, on the overlay as it is. The scene
    goes on with the first trigger, the skin's lines on (every event said);
    0 lets every patch go; q, Esc, Ctrl+C or closing the window ends it."""
    own_console()
    if os.name != "nt":
        print("error: the trigger menu reads keys from a Windows console")
        return 1
    import msvcrt
    data = Path(args.live)
    if not overlay_running():
        print(f"error: no {EXE_NAME} is running; the menu triggers on the running overlay")
        return 1
    end_on_close(data)
    sent = data / "scene-in"
    out = data / "scene-out"
    out_at = out.stat().st_size if out.exists() else 0
    on = False
    queue = []  # [(monotonic due, lines)]
    key, title, prov, win = menu_target(data)
    items = menu_items(key, prov, win)
    by = {k: (label, f) for k, _, label, f in items}
    print_menu(items, title)

    def send(lines):
        nonlocal on
        if not on:
            lines = ["lines on"] + lines
        put_file(sent, lines)
        on = True

    try:
        while True:
            out_at, ids = tail_picks(out, out_at)
            if "ended" in ids:  # the tray's End demo: the scene is off
                on = False
                queue.clear()
                print("ended from the tray; a key starts again", flush=True)
            now = time.monotonic()
            while queue and queue[0][0] <= now:
                send(queue.pop(0)[1])
            if not msvcrt.kbhit():
                time.sleep(0.05)
                continue
            k = msvcrt.getwch()
            if k in ("\x00", "\xe0"):
                msvcrt.getwch()
                continue
            k = k.lower()
            try:
                if k in QUIT_KEYS:
                    break
                if k == "?":
                    print_menu(items, title)
                elif k == "0":
                    queue.clear()
                    if on:
                        send(["unpatch", "clear", "mood -"])
                    print("0  back to real data", flush=True)
                elif k == "p":
                    queue.clear()
                    print("p  a scene (q ends it, back to this menu)", flush=True)
                    scene_path = ROOT / "design" / "skippy" / "demo" / "promo.json"
                    if not scene_path.is_file():  # private: only the author's checkout has it
                        scene_path = ROOT / "tools" / "scenes" / "example.json"
                    pa = argparse.Namespace(**vars(args))
                    pa.selftest, pa.start_from = False, None
                    run_live(load_scene(scene_path), scene_path, 0, pa)
                    on = False
                    out_at = out.stat().st_size if out.exists() else 0
                    print_menu(items, title)
                elif k in by:
                    label, steps = by[k]
                    print(f"{k}  {label}", flush=True)
                    at = time.monotonic()
                    for delay, lines in steps():
                        at += delay
                        queue.append((at, lines))
                    queue.sort(key=lambda q: q[0])
            except SceneError as e:
                print(f"error: {e}", flush=True)
    except KeyboardInterrupt:
        pass
    if on:
        try:
            put_file(sent, END_LINES)
        except SceneError as e:
            print(f"error: the end not sent: {e}")
    print("Demo mode ended: the overlay is back to real data", flush=True)
    return 0


def run_trigger(args):
    """--trigger KEY: the menu's trigger KEY at once, its lines at their
    delays, the skin's lines turned on first as the menu's first key does;
    returns when its last line is taken. The scene stays on, as after a
    menu key: --unpatch or --end after. --triggers lists the keys."""
    data = Path(args.live)
    key, title, prov, win = menu_target(data)
    items = menu_items(key, prov, win)
    if args.triggers:
        sec = None
        for k, s, label, _ in items:
            if s != sec:
                print(f"{s}:")
                sec = s
            print(f"  {k}  {label}")
        print(f"(about chat {title or 'none'}, gauge {prov} {win})")
        return 0
    by = {k: (label, f) for k, _, label, f in items}
    k = args.trigger.lower()
    if k not in by:
        print(f"error: --trigger {args.trigger}: not one of {' '.join(by)} (--triggers lists them)")
        return 1
    if not data.is_dir():
        print(f"error: no data folder {data}")
        return 1
    label, steps = by[k]
    first = True
    for delay, lines in steps():
        time.sleep(delay)
        if not put_taken(data / "scene-in", (["lines on"] if first else []) + lines, "the overlay"):
            return 1
        first = False
    print(f"{k}  {label}: sent")
    return 0


def run(args):
    if args.live is None and (args.menu or args.status or args.trigger or args.triggers
                              or any(getattr(args, k) not in (None, False) for k in CTL)):
        args.live = str(ROOT / "data")
    steer = args.status or args.trigger or args.triggers or any(
        getattr(args, k) not in (None, False) for k in CTL)
    if steer and (args.scene or args.menu or any(getattr(args, k) for k in ONE_SHOT)):
        print("error: --pause, --resume, --restart, --stop, --pick, --status and --trigger(s) "
              "go alone, without a scene file, --menu or a one-shot option")
        return 1
    if args.menu:
        return run_menu(args)
    if args.status:
        return print_status(args)
    if any(getattr(args, k) not in (None, False) for k in CTL):
        return ctl_shot(args)
    if args.trigger or args.triggers:
        return run_trigger(args)
    if any(getattr(args, k) for k in ONE_SHOT):
        if args.live is None:
            args.live = str(ROOT / "data")
        return one_shot(args)
    if not args.scene:
        print("error: a scene file, or a one-shot option (--say, --usage, --fire, ...)")
        return 1
    if args.live is not None and args.selftest:
        print("error: --selftest runs its own overlay, not --live")
        return 1
    scene_path = Path(args.scene).resolve()
    scene = load_scene(scene_path)
    errs, warns, info = check_scene(scene, scene_path.parent, args.live is not None)
    if args.check:
        print_summary(scene, errs, warns, info)
        return 1 if errs else 0
    if errs:
        print_summary(scene, errs, warns, info)
        return 1
    start = 0
    if args.start_from:
        d = {s["id"]: i for i, s in enumerate(scene["steps"]) if "id" in s}
        if args.start_from not in d:
            print(f"error: --from {args.start_from}: no such step id")
            return 1
        start = d[args.start_from]
    if args.live is not None:
        return run_live(scene, scene_path, start, args)
    exe = find_exe(args.exe)
    if not (args.force or args.selftest) and overlay_running():
        print(f"error: {EXE_NAME} is already running; its hotkeys would clash. "
              "Stop it first, or pass --force.")
        return 1
    dr = Director(scene, scene_path.parent, args)
    dr.prepare()
    ok = False
    try:
        dr.silent(start)
        dr.start_exe(exe)
        dr.wait_ready()
        # the clock starts with the overlay up; a retake's at the time its
        # step would have reached
        dr.t0 = time.monotonic() - dr.planned(start)
        if args.selftest:
            dr.limit = time.monotonic() + SELFTEST_LIMIT
        ended = dr.play(start)
        dr.limit = None
        sent = dr.data / "scene-in"
        dr.pump(time.monotonic() + TAKE_TIMEOUT, lambda: not sent.exists())
        dr.log("scene ended" + ("" if args.selftest else "; Ctrl+C to quit"))
        if args.selftest:
            ok = ended
            if sent.exists():
                ok = False
                dr.log("FAIL: the overlay did not take the last scene-in")
            if dr.proc.poll() is not None:
                ok = False
                dr.log(f"FAIL: the overlay exited early (code {dr.proc.returncode})")
        else:
            dr.pump(float("inf"))
    except KeyboardInterrupt:
        dr.log("interrupted")
    except SceneError as e:
        dr.log(f"FAIL: {e}" if args.selftest else f"error: {e}")
    finally:
        code = dr.stop_exe()
        if args.selftest and code is None:
            ok = False
            dr.log("FAIL: the overlay did not quit on stdin closed")
        if dr.log_f:
            dr.log_f.close()
    if args.selftest:
        print("PASS" if ok else "FAIL")
        return 0 if ok else 1
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description="Play a scripted scene on the overlay.")
    ap.add_argument("scene", nargs="?", help="the scene JSON file")
    ap.add_argument("--live", nargs="?", const=str(ROOT / "data"), metavar="DATA",
                    help="play on the running overlay of this data folder (default <repo>/data)")
    ap.add_argument("--say", metavar="TEXT", help="live: put one box up with this text")
    ap.add_argument("--name", help="live: the --say box's name label")
    ap.add_argument("--mood", help="live: hold this mood ('-' lets go)")
    ap.add_argument("--end", action="store_true",
                    help="live: the scene off, its patches gone, the skin's lines back")
    ap.add_argument("--usage", nargs=3, action="append", metavar=("PROVIDER", "WINDOW", "PCT"),
                    help="live: that gauge window to PCT (100 or more: limited)")
    ap.add_argument("--limit", action="append", metavar="PROVIDER",
                    help="live: the provider's 5h window run out and its chats cut off")
    ap.add_argument("--chat", nargs=2, action="append", metavar=("MATCH", "STATUS"),
                    help="live: the chats whose title/project holds MATCH to STATUS")
    ap.add_argument("--fire", nargs="+", action="append", metavar="EVENT",
                    help="live: say this event now, then words naming its chat or window")
    ap.add_argument("--drive", action="append", metavar="LINE",
                    help="live: a pointer line of the overlay's drive, e.g. 'hover demo:house', "
                         "'key key:delete', 'hover -' (repeatable)")
    ap.add_argument("--lines", choices=("on", "off"), help="live: the skin's own lines in the scene")
    ap.add_argument("--patch", metavar="JSON", help="live: a raw patch (docs/overlay-demo.md)")
    ap.add_argument("--unpatch", action="store_true", help="live: every patch let go")
    ap.add_argument("--menu", action="store_true",
                    help="live: a key per trigger on the running overlay (Demo mode)")
    hl = ap.add_mutually_exclusive_group()
    hl.add_argument("--pause", action="store_true", help="live: pause the scene playing (headless Space)")
    hl.add_argument("--resume", action="store_true", help="live: resume a paused scene")
    hl.add_argument("--restart", action="store_true", help="live: play the scene again from its start")
    hl.add_argument("--stop", action="store_true", help="live: end the scene playing (headless Q)")
    hl.add_argument("--pick", metavar="ID", help="live: answer the pick wait up with reply ID (or click)")
    hl.add_argument("--status", action="store_true", help="live: where the scene playing is")
    hl.add_argument("--trigger", metavar="KEY", help="live: play the menu's trigger KEY (--triggers)")
    hl.add_argument("--triggers", action="store_true", help="live: list the menu's triggers")
    ap.add_argument("--check", action="store_true", help="validate the scene and stop")
    ap.add_argument("--from", dest="start_from", metavar="STEP", help="play from this step id")
    ap.add_argument("--exe", help="the overlay exe (default: the release build under native/overlay)")
    ap.add_argument("--force", action="store_true", help="start though another overlay runs")
    ap.add_argument("--selftest", action="store_true", help="play hidden and check it reaches the end")
    args = ap.parse_args(argv)
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, OSError):
        pass
    try:
        return run(args)
    except SceneError as e:
        print(f"error: {e}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
