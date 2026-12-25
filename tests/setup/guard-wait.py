#!/usr/bin/env python3
"""PreToolUse(Bash|Monitor) guard: every wait is a background wait.

Why: a wait that wakes the model costs a whole turn each time it wakes,
the full context read again. On 2026-12-10 one Monitor tailing a test log
woke a chat 51 times at ~235k context each: 11.9M tokens to watch tests
pass. A background command wakes the chat once, when it ends.

Denies:
  1. Monitor, always: each matching line is a model turn.
  2. A foreground Bash that waits: a polling loop (while/until/for with a
     sleep), tail -f/-F/--follow, Get-Content -Wait, Wait-Process/-Job/
     -Event, inotifywait, watch, `chatqd run wait`, `chatrun -Wait`, or a
     sleep/Start-Sleep/timeout /t of 10 s or more.
The same commands with run_in_background: true pass: they notify once.

Output: a PreToolUse deny decision (stdout JSON) when matched; nothing
otherwise. Always exits 0.
"""
import json
import re
import sys

REASON_TAIL = (
    "Wait in the background instead: run the command itself (or "
    "`chatqd.exe run wait <id>` for a chatrun, or a script that loops until "
    "the condition holds and then exits) as Bash with run_in_background: "
    "true. You are notified once, when it exits; meanwhile do other work or "
    "end the turn. Never poll, and never use Monitor."
)

WAITS = [
    (r"(\b(while|until)\b|\bfor\s+\w+\s+in\b|\b(for|foreach|do)\s*[({])"
     r"[\s\S]*\b(sleep|Start-Sleep)\b", "a polling loop"),
    (r"\btail\b[^|;&\n]*\s(-[a-zA-Z]*[fF]\b|--follow)", "tail -f"),
    (r"\bGet-Content\b[^|;&\n]*\s-Wait\b", "Get-Content -Wait"),
    (r"\bWait-(Process|Job|Event)\b", "a Wait- cmdlet"),
    (r"\binotifywait\b", "inotifywait"),
    (r"(^|[;&|(\s])watch\s+-?\w", "watch"),
    (r"\bchatqd(\.exe)?\b[^|;&\n]*\brun\s+wait\b", "chatqd run wait"),
    (r"\bchatrun\b[^|;&\n]*\s-Wait\b", "chatrun -Wait"),
]

SLEEPS = [
    r"\bsleep\s+([\d.]+)\s*([smhd]?)\b",
    r"\bStart-Sleep\b[^|;&\n]*?(?:-Seconds\s+|-s\s+|\s)([\d.]+)()",
    r"\btimeout(?:\.exe)?\s+/t\s+([\d.]+)()",
]
UNIT = {"": 1, "s": 1, "m": 60, "h": 3600, "d": 86400}


def deny(reason):
    print(json.dumps({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": reason,
        }
    }))
    sys.exit(0)


def main():
    try:
        data = json.load(sys.stdin)
    except Exception:
        return
    tool = data.get("tool_name") or ""
    inp = data.get("tool_input") or {}

    if tool == "Monitor":
        deny("Blocked: Monitor wakes the model on every event, a full turn "
             "each (11.9M tokens once, to watch tests pass). " + REASON_TAIL)

    if tool != "Bash" or inp.get("run_in_background") is True:
        return
    cmd = inp.get("command") or ""

    for pat, what in WAITS:
        if re.search(pat, cmd, re.IGNORECASE):
            deny(f"Blocked: this foreground command waits ({what}). " + REASON_TAIL)

    for pat in SLEEPS:
        for m in re.finditer(pat, cmd, re.IGNORECASE):
            try:
                secs = float(m.group(1)) * UNIT[(m.group(2) or "").lower()]
            except (ValueError, KeyError):
                continue
            if secs >= 10:
                deny(f"Blocked: this foreground command sleeps {secs:g} s. "
                     + REASON_TAIL)


main()
sys.exit(0)
