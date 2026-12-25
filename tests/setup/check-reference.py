"""Tier 0 check of maintenance-spec 12.2 step 2.1, "The reference":

    py -3.12 -I -X utf8 tests/setup/check-reference.py [--work DIR]

 1. the frozen copies (VSCode_init.py, guard-wait.py) hold the pinned bytes, and
    equal their sources under ~/.claude when those are on this PC;
 2. make-export-vector.py run twice, in sandboxes of different depth, writes the
    same bytes as each other and as native/vectors/setup-export.json;
 3. the export vector holds only the <HOME> tokens: no drive path, no Git Bash
    path, no user or PC name, no CR, nothing the generator would not write;
 4. setup-import.json holds against the frozen script: its restore run
    in-process with winget, the privacy step and the PATH lookups stubbed over
    each case's folders, the printed facts and the tree it leaves equal to
    the vector's (a D1 case after taking the script's .pre-restore copies for the
    backup folder; a D2 case by its file names only: the script rewrites less).

The frozen script and hook are only read, never run by this check except
through the generator's sandboxes and the stubbed restore. The exit code is the
count of failures. Needs Python 3.12 (the script's rmtree uses onexc)."""
import argparse
import contextlib
import importlib.util
import io
import json
import os
import re
import shutil
import sys
import tempfile
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
PINNED = {
    "VSCode_init.py": "4b4cad71c68a451a7cbf42872398e8ec6d994fe395248f51a0685aacb18c59cd",
    "guard-wait.py": "19b81d228967065db92744865cae3a37520bdbe3f40e5968aae03bc5f883d220",
}
SOURCES = {
    "VSCode_init.py": Path.home() / ".claude" / "scripts" / "VSCode_init.py",
    "guard-wait.py": Path.home() / ".claude" / "hooks" / "guard-wait.py",
}
EXPORT_VECTOR = ROOT / "native" / "vectors" / "setup-export.json"
IMPORT_VECTOR = ROOT / "native" / "vectors" / "setup-import.json"
SPEC = ROOT / "docs" / "maintenance-spec.md"
FAILS = []


def check(cond, msg):
    print(("PASS " if cond else "FAIL ") + msg, flush=True)
    if not cond:
        FAILS.append(msg)


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def digest(path):
    return sha256(Path(path).read_bytes()).hexdigest()


def frozen_copies():
    for name, pinned in PINNED.items():
        got = digest(HERE / name)
        check(got == pinned, f"{name}: the frozen copy holds the pinned bytes")
        source = SOURCES[name]
        if source.exists():
            check(got == digest(source), f"{name}: SHA-256 equals the source at ~/.claude ({source.parent.name}/{name})")
        else:
            print(f"SKIP {name}: no source at ~/.claude on this PC")
    head = (HERE / "VSCode_init.py").read_bytes()[:3]
    check(head == b'"""', "VSCode_init.py: untouched, no header line added")


def export_vector(gen, work):
    committed = EXPORT_VECTOR.read_bytes()
    a = gen.make(work / "a").encode("utf-8")
    b = gen.make(work / "b-a-deeper-sandbox-path").encode("utf-8")
    check(a == b, "the generator run twice, in two sandboxes, gives identical bytes")
    check(a == committed, "the generator's bytes equal native/vectors/setup-export.json")

    text = committed.decode("utf-8")
    vec = json.loads(text)
    check(b"\r" not in committed, "setup-export.json: \\n endings only")
    check(json.dumps(vec, ensure_ascii=False, indent=2, sort_keys=True) + "\n" == text, "setup-export.json: sorted keys, two-space indent, one final newline")
    check(not gen.ABSOLUTE.search(text), "setup-export.json: no absolute path (drive or Git Bash form)")
    seen = set(re.findall(r"<HOME[^>]*>", text))
    check(seen <= set(gen.TOKENS), f"setup-export.json: only the four home tokens ({sorted(seen)})")
    check(seen == set(gen.TOKENS), "setup-export.json: every form of the home is exercised")
    leaks = [w for w in (os.environ.get("USERNAME"), os.environ.get("COMPUTERNAME"), str(work)) if w and w.lower() in text.lower()]
    check(not leaks, "setup-export.json: no user name, PC name or sandbox path")
    names = [c["name"] for c in vec["cases"]]
    check(len(names) == len(set(names)), "setup-export.json: case names are unique")
    spec_text = SPEC.read_text(encoding="utf-8")
    for case in vec["cases"]:
        by = case.get("by")
        if by:
            check(re.search(rf"^\| {by} \|", spec_text, re.M) is not None, f"setup-export.json: '{by}' is a D-row of maintenance-spec 11.2")
        entry_names = [e["name"] for e in case["expect"]["entries"]]
        check(entry_names == sorted(entry_names) and len(entry_names) == len(set(entry_names)), f"setup-export.json: entries sorted and unique: {case['name'][:40]}")
    check(f"sha256 {PINNED['VSCode_init.py']}" in vec["about"], "setup-export.json: about names the frozen script's SHA-256")


def run_restore(frozen_src, case, home_dir, tokens):
    """The frozen restore over one import case; returns (tree below the home, said lines, error)."""
    home = Path(home_dir) / "home"
    src = Path(home_dir) / "src"
    inp = case["input"]
    ex = lambda s: tokens.expand(s, str(home))
    for rel, text in inp["source"].items():
        p = src.joinpath(*rel.split("/"))
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(ex(text).encode("utf-8"))
    manifest = tokens.walk_strings(inp["manifest"], ex)
    (src / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
    for rel, text in inp["target"].items():
        p = home.joinpath(*rel.split("/"))
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(ex(text).encode("utf-8"))
    for rel in inp["dirs"]:
        home.joinpath(*rel.split("/")).mkdir(parents=True, exist_ok=True)
    home.mkdir(parents=True, exist_ok=True)
    ns = {"__name__": "frozen_vscode_init", "__file__": str(HERE / "VSCode_init.py")}
    exec(compile(frozen_src, str(HERE / "VSCode_init.py"), "exec"), ns)
    ns.update(HOME=str(home), CLAUDE=str(home / ".claude"), VSCODE=str(home / "AppData" / "Roaming" / "Code" / "User"),
              install_tools=lambda: None, privacy=lambda: None)
    out, error = io.StringIO(), None
    real_which = shutil.which
    shutil.which = lambda *_a, **_k: None
    try:
        with contextlib.redirect_stdout(out):
            ns["restore"](str(src), [list(m) for m in inp["maps"]])
    except BaseException as e:  # SystemExit included: the script may exit
        error = repr(e)
    finally:
        shutil.which = real_which
    lines = out.getvalue().splitlines()
    closing = [i for i, l in enumerate(lines) if l.startswith("Restored. Next:")]
    said = lines[: closing[0]] if closing else lines
    tree = {}
    for p in sorted(home.rglob("*")):
        if p.is_file():
            tree[p.relative_to(home).as_posix()] = p.read_bytes().decode("utf-8")
    return tree, said, error


def trees_differ(got, want):
    if got == want:
        return ""
    lines = [f"\n   only in the script's: {sorted(set(got) - set(want))}", f"\n   only in the vector's: {sorted(set(want) - set(got))}"]
    lines += [f"\n   {k}: script {got[k]!r} vector {want[k]!r}" for k in sorted(set(got) & set(want)) if got[k] != want[k]]
    return "".join(lines)


def import_vector(gen, work):
    committed = IMPORT_VECTOR.read_bytes()
    text = committed.decode("utf-8")
    vec = json.loads(text)
    check(b"\r" not in committed, "setup-import.json: \\n endings only")
    check(json.dumps(vec, ensure_ascii=False, indent=2, sort_keys=True) + "\n" == text, "setup-import.json: sorted keys, two-space indent, one final newline")
    leaks = [w for w in (os.environ.get("USERNAME"), os.environ.get("COMPUTERNAME"), str(work)) if w and w.lower() in text.lower()]
    check(not leaks, "setup-import.json: no user name, PC name or sandbox path")
    seen = set(re.findall(r"<HOME[^>]*>", text))
    check(seen == set(gen.TOKENS), "setup-import.json: every form of the home is exercised")
    frozen_src = (HERE / "VSCode_init.py").read_text(encoding="utf-8")
    frozen_src = frozen_src[: frozen_src.index("\nargs = [a for a in sys.argv[1:]")]
    for i, case in enumerate(vec["cases"]):
        label = f"setup-import.json: {case['name'][:60]}"
        sandbox = work / f"import-{i}"
        tree, said, error = run_restore(frozen_src, case, sandbox, gen)
        check(error is None, f"{label}: the frozen restore ran ({error})")
        home = str(sandbox / "home")
        ex = lambda s: gen.expand(s, home)
        expect = gen.walk_strings(case["expect"], ex)
        by = case.get("by")
        if any(l.startswith("Rewrote ") for l in said):
            # The script reads and writes settings.json in text mode: on Windows the whole file ends up CRLF.
            # The vector keeps the file's own endings (the port rewrites raw text, maintenance-spec 5.2.6).
            settings = tree.get(".claude/settings.json", "")
            check("\r\n" in settings, f"{label}: the script leaves a rewritten settings.json with CRLF on Windows (the vector keeps the file's endings)")
            tree[".claude/settings.json"] = settings.replace("\r\n", "\n")
        if by == "D1":
            kept = {k: v for k, v in tree.items() if not k.endswith(".pre-restore")}
            backed = {k[: -len(".pre-restore")]: v for k, v in tree.items() if k.endswith(".pre-restore")}
            merged = kept.get(".claude/projects/C--k/memory/MEMORY.md", "")
            check("\r\n" in merged, f"{label}: the script writes the merged MEMORY.md with CRLF on Windows (the port's \\n is D1's)")
            kept = {k: v.replace("\r\n", "\n") if k.endswith("MEMORY.md") else v for k, v in kept.items()}
            check(kept == expect["target"], f"{label}: tree after, less the script's .pre-restore copies" + trees_differ(kept, expect["target"]))
            check(backed == expect["backedUp"], f"{label}: the .pre-restore copies are the backedUp files")
        elif by == "D2":
            check(sorted(tree) == sorted(expect["target"]), f"{label}: same file names as the script leaves")
            check(tree[".claude/projects/C--k/s.jsonl"] == expect["target"][".claude/projects/C--k/s.jsonl"], f"{label}: the transcript is untouched by both")
        else:
            check(tree == expect["target"], f"{label}: the tree it leaves" + trees_differ(tree, expect["target"]))
        if "said" in expect:
            check(sorted(said) == sorted(expect["said"]), f"{label}: the printed facts" + ("" if sorted(said) == sorted(expect["said"]) else f"\n   script: {said}\n   vector: {expect['said']}"))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--work", default=None)
    args = ap.parse_args()
    if sys.version_info < (3, 12):
        raise SystemExit("needs Python 3.12 or later: py -3.12 -I -X utf8 tests/setup/check-reference.py")
    gen = load("make_export_vector", HERE / "make-export-vector.py")
    if args.work:
        Path(args.work).mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="setupref-", dir=args.work)).resolve()
    try:
        frozen_copies()
        export_vector(gen, work)
        import_vector(gen, work)
    finally:
        gen.rmtree(work)
    print(f"{len(FAILS)} failed")
    return len(FAILS)


if __name__ == "__main__":
    sys.exit(main())
