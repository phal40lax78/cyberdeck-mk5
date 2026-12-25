"""Demo mode's headless controls, dry (TESTING.md "Character view and
skins"): a live Director on a folder under data/, a thread standing in
for the overlay takes scene-in, and the CLI (--pause, --resume, --restart,
--stop, --pick, --status, --trigger) drives it through scene-ctl.

    py -I -X utf8 tests/scene-headless-check.py

No overlay, no window; the exit code is the count of failed checks."""
import argparse
import json
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import overlay_scene as os_  # noqa: E402

os_.overlay_running = lambda: True
FAILS = []


def check(cond, msg):
    print(("PASS " if cond else "FAIL ") + msg, flush=True)
    if not cond:
        FAILS.append(msg)


class FakeOverlay(threading.Thread):
    def __init__(self, data):
        super().__init__(daemon=True)
        self.data, self.got, self.stop = data, [], False

    def run(self):
        while not self.stop:
            self.got += os_.take_lines(self.data / "scene-in")
            time.sleep(0.01)

    def __enter__(self):
        self.start()
        return self

    def __exit__(self, *exc):
        # Stopped before the folder goes, on a failure too: a take_lines
        # still holding scene-in.taken open fails the cleanup, folder left.
        self.stop = True
        self.join(5)


def cli(data, *a):
    return os_.main(["--live", str(data), *a])


def live_args(data):
    return argparse.Namespace(live=str(data), selftest=False, start_from=None)


SCENE = {"name": "t", "steps": [
    {"id": "a", "say": {"text": "one"}, "wait": 0.6},
    {"id": "ask", "say": {"text": "pick", "replies": [{"id": "yes", "label": "Y"},
                                                       {"id": "no", "label": "N"}]},
     "wait": "pick", "branch": {"yes": "y", "no": "n"}},
    {"id": "n", "say": {"text": "no"}, "end": True},
    {"id": "y", "say": {"text": "yes"}, "wait": 30, "end": True},
]}


def play(data, scene=SCENE):
    p = data / "t.json"
    p.write_text(json.dumps(scene), encoding="utf-8")
    t = threading.Thread(target=os_.run_live, args=(os_.load_scene(p), p, 0, live_args(data)),
                         daemon=True)
    t.start()
    return t


def wait_for(pred, secs=5):
    end = time.monotonic() + secs
    while time.monotonic() < end:
        if pred():
            return True
        time.sleep(0.02)
    return False


def status(data):
    return os_.read_status(data)


(ROOT / "data").mkdir(exist_ok=True)
with tempfile.TemporaryDirectory(prefix="scene-check-", dir=ROOT / "data") as d, \
        FakeOverlay(Path(d)) as ov:
    data = Path(d)

    # no director: status says no scene, controls fail at once
    check(cli(data, "--status") == 0, "--status with no director returns 0")
    check(cli(data, "--pause") == 1, "--pause with no director fails")
    check(cli(data, "--pause", "--say", "hi") == 1, "a steering option with a one-shot fails")

    # pause stretches step a's 0.6 s wait
    t = play(data)
    check(wait_for(lambda: (status(data) or {}).get("step") == "a"), "status shows step a")
    t0 = time.monotonic()
    time.sleep(0.1)
    check(cli(data, "--pause") == 0, "--pause taken")
    check(wait_for(lambda: (status(data) or {}).get("paused")), "status paused")
    check(cli(data, "--pick", "yes") == 1, "--pick while no wait is up fails")
    time.sleep(0.5)
    check(cli(data, "--resume") == 0, "--resume taken")
    check(wait_for(lambda: (status(data) or {}).get("pick") is not None), "status waits for a pick")
    took = time.monotonic() - t0
    check(1.0 < took < 1.8, f"pause stretched step a to {took:.2f} s (~1.1-1.3)")
    check(status(data)["pick"] == ["yes", "no"], "status lists the replies")
    check(cli(data, "--pick", "maybe") == 1, "--pick of an unknown id fails")
    check(cli(data, "--pause") == 0 and wait_for(lambda: status(data)["paused"]), "paused in the wait")
    check(cli(data, "--pick", "yes") == 1, "--pick while paused fails")
    check(cli(data, "--resume") == 0 and wait_for(lambda: not status(data)["paused"]),
          "resumed: status not paused")
    n = len(ov.got)
    check(cli(data, "--pick", "yes") == 0, "--pick yes taken")
    check(status(data)["pick"] is None, "status: no pick wait right after the pick")
    check(wait_for(lambda: (status(data) or {}).get("step") == "y"), "pick yes branched to y")
    check(wait_for(lambda: "clear" in ov.got[n:]),
          "a reply pick sends clear (the box ends as on a click)")
    # stop ends the director: end lines, status gone
    n = len(ov.got)
    check(cli(data, "--stop") == 0, "--stop taken")
    t.join(5)
    check(not t.is_alive(), "director stopped")
    wait_for(lambda: ov.got[-1:] == ["end"])
    check(ov.got[n:][-3:] == os_.END_LINES, f"stop sent the end lines: {ov.got[n:]}")
    check(not (data / "scene-status.json").exists(), "status file removed")
    check(cli(data, "--status") == 0 and status(data) is None, "--status: no scene after stop")

    # a status file left by a killed director: a live pid (ours) but old
    import os
    st = data / "scene-status.json"
    st.write_text(json.dumps({"pid": os.getpid(), "step": "x", "pick": None}), encoding="utf-8")
    check(status(data) is not None, "a fresh status with a live pid reads")
    old = time.time() - 30
    os.utime(st, (old, old))
    check(status(data) is None, "a status 30 s old is no scene (a reused pid)")
    st.unlink()

    # restart: the scene from step a again; stop while paused
    t = play(data)
    check(wait_for(lambda: (status(data) or {}).get("pick") is not None, 8), "reached the pick")
    check(cli(data, "--restart") == 0, "--restart taken")
    check(wait_for(lambda: (status(data) or {}).get("step") == "a"), "restart back at a")
    check(cli(data, "--pause") == 0 and wait_for(lambda: status(data)["paused"]), "paused again")
    check(cli(data, "--stop") == 0, "--stop while paused taken")
    t.join(5)
    check(not t.is_alive(), "stopped from a pause")

    # a click pick: no clear sent, branch "click" absent -> next step
    sc = {"name": "c", "steps": [{"id": "s", "say": {"text": "x"}, "wait": "pick"},
                                 {"id": "after", "say": {"text": "z"}, "wait": 30}]}
    t = play(data, sc)
    check(wait_for(lambda: (status(data) or {}).get("pick") == []), "a no-reply wait lists none")
    n = len(ov.got)
    check(cli(data, "--pick", "click") == 0, "--pick click taken")
    check(wait_for(lambda: (status(data) or {}).get("step") == "after"), "click went on")
    check("clear" not in ov.got[n:], "a click sends no clear")
    cli(data, "--stop")
    t.join(5)

    # an unknown ctl word is logged, not fatal
    t = play(data, sc)
    wait_for(lambda: status(data) is not None)
    os_.put_file(data / "scene-ctl", ["dance"])
    check(wait_for(lambda: not (data / "scene-ctl").exists()), "unknown word taken")
    check(t.is_alive(), "director still playing")
    cli(data, "--stop")
    t.join(5)
    wait_for(lambda: ov.got[-1:] == ["end"] and not (data / "scene-in").exists())

    # triggers: the list, and 3 = the 90% warning: lines on + 10, then 91
    snap = {"rows": [{"key": "s:1", "title": "Billing"}],
            "header": {"usage": [{"provider": "claude", "windows": [{"label": "5h"}]}]}}
    (data / "overlay.json").write_text(json.dumps(snap), encoding="utf-8")
    check(cli(data, "--triggers") == 0, "--triggers lists")
    n = len(ov.got)
    t0 = time.monotonic()
    check(cli(data, "--trigger", "3") == 0, "--trigger 3 sent")
    wait_for(lambda: len(ov.got) - n >= 3)  # the last file is put, not yet taken
    got = ov.got[n:]
    check(got[0] == "lines on" and '"percent":10' in got[1] and '"percent":91' in got[2],
          f"--trigger 3 lines: {got}")
    check(time.monotonic() - t0 >= 1.0, "--trigger kept the 1 s delay")
    check(cli(data, "--trigger", "zz") == 1, "--trigger of an unknown key fails")

    # drive lines: a step's "drive" (a string or a list) goes out last, after
    # its fire; --drive goes last before --end; --check wants non-empty lines
    sd = {"name": "d", "steps": [
        {"id": "d", "say": {"text": "x"}, "mood": "smug", "fire": "done",
         "drive": ["hover demo:house", "key key:delete"], "wait": 30},
        {"id": "e", "drive": "hover -", "end": True}]}
    n = len(ov.got)
    t = play(data, sd)
    check(wait_for(lambda: "drive key key:delete" in ov.got[n:]), "a step's drive lines taken")
    got = ov.got[n:]
    order = [next((i for i, l in enumerate(got) if l.startswith(w)), -1)
             for w in ("say ", "mood ", "fire ", "drive hover demo:house", "drive key key:delete")]
    check(order == sorted(order) and -1 not in order, f"drive lines last in the step: {got}")
    cli(data, "--stop")
    t.join(5)
    wait_for(lambda: ov.got[-1:] == ["end"] and not (data / "scene-in").exists())
    base = Path(".")
    for bad in ("", " ", [], [""], 5, ["hover a", None], "a\nb"):
        errs, _, _ = os_.check_scene({"steps": [{"drive": bad}]}, base, True)
        check(any("drive" in e for e in errs), f"--check refuses drive {bad!r}")
    for good in ("hover demo:house", ["hover demo:house", "key key:archive"]):
        errs, _, _ = os_.check_scene({"steps": [{"drive": good}]}, base, True)
        check(not errs, f"--check takes drive {good!r}: {errs}")
    n = len(ov.got)
    check(cli(data, "--drive", "hover demo:house", "--drive", "key key:delete", "--end") == 0,
          "--drive one-shot sent")
    wait_for(lambda: ov.got[-1:] == ["end"])
    check(ov.got[n:] == ["drive hover demo:house", "drive key key:delete", "end"],
          f"--drive lines go before --end: {ov.got[n:]}")
    check(cli(data, "--drive", "  ") == 1, "--drive of a blank line fails")
    # a retake's earlier steps replay no drive line
    check(not any(l.startswith("drive") for s_ in sd["steps"][:1] for l in os_.demo_lines(s_)),
          "--from replays no drive line")

print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL")
sys.exit(len(FAILS))
