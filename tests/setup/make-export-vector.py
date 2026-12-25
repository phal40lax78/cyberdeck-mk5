"""Make native/vectors/setup-export.json: the frozen VSCode_init.py's export,
run over the fixture homes of tests/setup/export-homes.py (maintenance-spec 9).

    py -3.12 -I -X utf8 tests/setup/make-export-vector.py [--out FILE] [--work DIR]

Tier 1 by the spec's own words: it needs Python 3.12 or later (the script's
rmtree uses `onexc`) and runs the script for real, but only over folders it
makes itself under --work (default: a new folder in the OS temp), and deletes
them. Run twice, on any PC, it writes the same bytes: no time, no sandbox path,
no PC name reaches the file.

Per case: lay the home out, run `export <out>` with USERPROFILE set to it and a
PATH holding no npm, list the zip, and write the cases with the home turned
back into the tokens of export-homes.py. The zip's `VSCode_init.py`,
`VSCode_init.cmd` and `manifest.json` are not entries: the port's zip has no
script or cmd (D16) and its manifest has more keys, so `manifest` holds the
script's three (home, history, projects) as data. Folder entries are left out.
"""
import argparse
import importlib.util
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
FROZEN = HERE / "VSCode_init.py"
DEFAULT_OUT = ROOT / "native" / "vectors" / "setup-export.json"
LEFT_OUT = {"manifest.json", "VSCode_init.py", "VSCode_init.cmd"}
# A path the vector must not hold: a drive, or Git Bash's /c/ form.
ABSOLUTE = re.compile(r"(?i)\b[a-z]:[\\/]|(?<![\w.])/[a-z]/(?=[\w.])")
TOKENS = ("<HOME:json>", "<HOME:slash>", "<HOME:bash>", "<HOME>")


def forms(home):
    """The home as each token spells it, longest token first."""
    drive, rest = os.path.splitdrive(home)
    tail = rest.replace("\\", "/")
    return {
        "<HOME:json>": home.replace("\\", "\\\\"),
        "<HOME:slash>": home.replace("\\", "/"),
        "<HOME:bash>": "/" + drive[:1].lower() + tail,
        "<HOME>": home,
    }


def expand(text, home):
    for token, value in forms(home).items():
        text = text.replace(token, value)
    return text


def tokenize(text, home):
    for token, value in forms(home).items():
        text = text.replace(value, token)
    return text


def walk_strings(node, fn):
    if isinstance(node, str):
        return fn(node)
    if isinstance(node, list):
        return [walk_strings(v, fn) for v in node]
    if isinstance(node, dict):
        return {walk_strings(k, fn): walk_strings(v, fn) for k, v in node.items()}
    return node


def rmtree(path):
    shutil.rmtree(path, onexc=lambda func, p, _: (os.chmod(p, stat.S_IWRITE), func(p)))


# What the port's export does differently on purpose, by D-row (maintenance-spec
# 11.2). Hand-written: the frozen script cannot produce these.
def port_d3(entries, manifest, case):
    manifest["projects"]["C--hist-only"] = "<HOME>\\hist"


def port_d4(entries, manifest, case):
    for path, text in case["home"].items():
        for item in (".claude/agents/", ".claude/commands/", ".claude/rules/", ".claude/keybindings.json"):
            if path.startswith(item):
                entries.append({"name": "claude/" + path[len(".claude/"):], "text": text})


def port_d5(entries, manifest, case):
    entries[:] = [e for e in entries if not e["name"].endswith(".pre-restore")]


def port_d27(entries, manifest, case):
    for e in entries:
        if e["name"] == "vscode-extensions.txt":
            e["text"] = "".join(l for l in e["text"].splitlines(True) if l.strip() != "redaechan.chat-session-agent-mk5")


PORT_EDITS = {"D3": port_d3, "D4": port_d4, "D5": port_d5, "D27": port_d27}


def run_case(case, work, index):
    """Lay the case out under work/<index>, run the script, return (entries, manifest) with the home tokenized."""
    base = work / str(index)
    home = str(base / "home")
    nobin = base / "nobin"
    nobin.mkdir(parents=True)
    for rel, text in case["home"].items():
        target = Path(home, *rel.split("/"))
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(expand(text, home).encode("utf-8"))
    Path(home, ".claude", "projects").mkdir(parents=True, exist_ok=True)
    out = base / "export" / "Setup"
    env = {"USERPROFILE": home, "PATH": str(nobin), "SYSTEMROOT": os.environ.get("SYSTEMROOT", r"C:\Windows")}
    cmd = [sys.executable, "-I", "-X", "utf8", str(FROZEN), "export", str(out)]
    if case["history"]:
        cmd.append("--with-history")
    done = subprocess.run(cmd, env=env, capture_output=True, text=True, encoding="utf-8")
    if done.returncode != 0:
        raise SystemExit(f"the frozen script failed on {case['name']!r}:\n{done.stdout}{done.stderr}")
    tok = lambda s: tokenize(s, home)
    entries, manifest = [], None
    with zipfile.ZipFile(str(out) + ".zip") as z:
        for name in sorted(z.namelist()):
            if name.endswith("/"):
                continue
            rel = name.split("/", 1)[1]
            data = z.read(name)
            if rel == "manifest.json":
                manifest = walk_strings(json.loads(data.decode("utf-8")), tok)
            elif rel not in LEFT_OUT:
                entries.append({"name": rel, "text": tok(data.decode("utf-8"))})
    manifest = {k: manifest[k] for k in ("home", "history", "projects")}
    return entries, manifest


def make(work):
    """The vector's text; work is a folder this makes its sandboxes in (cleaned after)."""
    if sys.version_info < (3, 12):
        raise SystemExit("make-export-vector.py needs Python 3.12 or later: the script's rmtree uses onexc. Run: py -3.12 -I -X utf8 ...")
    spec = importlib.util.spec_from_file_location("export_homes", HERE / "export-homes.py")
    homes = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(homes)
    work = Path(os.path.abspath(work))
    work.mkdir(parents=True, exist_ok=True)
    sandbox = Path(tempfile.mkdtemp(prefix="setupvec-", dir=work))
    cases = []
    try:
        for i, case in enumerate(homes.CASES):
            entries, manifest = run_case(case, sandbox, i)
            if case.get("by"):
                PORT_EDITS[case["by"]](entries, manifest, case)
                entries.sort(key=lambda e: e["name"])
            out = {"name": case["name"]}
            if case.get("by"):
                out["by"] = case["by"]
            out["input"] = {"history": case["history"], "home": case["home"]}
            out["expect"] = {"entries": entries, "manifest": manifest}
            cases.append(out)
    finally:
        rmtree(sandbox)
    about = (
        "The export of VSCode_init.py (frozen copy tests/setup/VSCode_init.py, sha256 "
        + sha256(FROZEN.read_bytes()).hexdigest()
        + ", the copy at ~/.claude/scripts on 2026-12-11) run over each input home with USERPROFILE set to it "
        "and a PATH without npm; made by tests/setup/make-export-vector.py from tests/setup/export-homes.py, "
        "then frozen (hand edits name their D-row). input: {history, home:{path below the home: text}}; "
        "the generator also makes an empty .claude/projects/. In every text the fixture home is a token: "
        "<HOME> backslashes, <HOME:slash> forward slashes, <HOME:json> each backslash doubled, <HOME:bash> "
        "the Git Bash form (the drive as a lower-case folder); the test puts its sandbox's home back, in the same form, in input and expect alike. "
        "expect.entries: every file of the zip by its name below the top folder, sorted, with its UTF-8 text, "
        "except manifest.json (its script keys home, history, projects are expect.manifest), VSCode_init.py "
        "and VSCode_init.cmd (the port has neither, D16); no folder entries; no times. A case with by is where "
        "the port differs on purpose: its expect is the port's, the script's output with that D-row's change. "
        "Line endings are the script's on Windows: vscode-extensions.txt, which it writes in text mode, ends "
        "its lines with CRLF; copied files keep their bytes"
    )
    return json.dumps({"about": about, "cases": cases}, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(DEFAULT_OUT))
    ap.add_argument("--work", default=None, help="folder for the sandboxes (default: a new one in the OS temp)")
    args = ap.parse_args()
    own = args.work is None
    work = tempfile.mkdtemp(prefix="setupvec-work-") if own else args.work
    try:
        text = make(work)
    finally:
        if own:
            rmtree(work)
    found = ABSOLUTE.search(text)
    if found:
        raise SystemExit(f"the vector holds an absolute path: {text[max(0, found.start() - 40):found.end() + 40]!r}")
    with open(args.out, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(f"wrote {args.out}: {text.count(chr(10))} lines")


if __name__ == "__main__":
    main()
