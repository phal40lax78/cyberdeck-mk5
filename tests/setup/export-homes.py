"""The fixture homes for native/vectors/setup-export.json (maintenance-spec 9).

Loaded by tests/setup/make-export-vector.py, which lays each home out in a
sandbox, runs the frozen VSCode_init.py `export` over it and writes what comes
out. Everything here is synthetic: no real path, name or secret.

A home is {path-below-the-home: text}. A text may name the fixture's home with
a token, which the generator turns into the sandbox path in that form, and the
vector keeps as the token:

    <HOME>        C:\\Users\\fx          backslashes
    <HOME:slash>  C:/Users/fx            forward slashes
    <HOME:json>   C:\\\\Users\\\\fx      each backslash doubled (inside JSON text)
    <HOME:bash>   /c/Users/fx            Git Bash

The generator always makes `.claude/projects/` (an empty folder cannot be
named here), and the script needs `.vscode/extensions/extensions.json`.

CASES: name, history (the script's --with-history), home, and `by` when the
port differs on purpose: the D-row of maintenance-spec 11.2. The frozen
script's output is then changed by PORT_EDITS[by] in the generator, by hand.
"""

EXTENSIONS = """[
  {"identifier": {"id": "ms-python.python"}, "version": "2026.1.0"},
  {"identifier": {"id": "GitHub.copilot"}, "version": "1.0.0"},
  {"identifier": {"id": "anthropic.claude-code"}, "version": "2.0.0"},
  {"identifier": {"id": "ms-python.python"}, "version": "2026.0.0"}
]
"""

# Windows paths in a transcript are JSON-escaped; one project's first line says
# nothing about its folder, as a real transcript's often does.
WORK_APP = {
    ".claude/projects/C--work-app/memory/MEMORY.md": "- [User](user.md) - who they are\n",
    ".claude/projects/C--work-app/memory/user.md": "Likes short answers. \uc548\ub155\n",
    ".claude/projects/C--work-app/memory/node_modules/n.txt": "kept in a history copy only\n",
    ".claude/projects/C--work-app/a-first.jsonl": '{"type":"summary","summary":"no folder here"}\n',
    ".claude/projects/C--work-app/b-second.jsonl": (
        '{"type":"user","cwd":"<HOME:json>\\\\work\\\\app","message":"hello"}\n'
        '{"type":"user","cwd":"<HOME:json>\\\\other","message":"later"}\n'
    ),
    ".claude/projects/C--work-app/3f2a/subagents/x.jsonl": '{"type":"user","cwd":"<HOME:json>\\\\work\\\\app"}\n',
    # forward-slash cwd; the second project has memory but no transcript (null)
    ".claude/projects/C--slashy/memory/MEMORY.md": "- [Slashy](s.md) - note\n",
    ".claude/projects/C--slashy/c.jsonl": '{"cwd":"<HOME:slash>/slashy"}\n',
    ".claude/projects/C--no-transcript/memory/MEMORY.md": "- [Alone](a.md) - note\n",
    # a space after the colon is not what the script's pattern reads: null
    ".claude/projects/C--spaced/memory/MEMORY.md": "- [Spaced](s.md) - note\n",
    ".claude/projects/C--spaced/d.jsonl": '{"cwd": "<HOME:json>\\\\spaced"}\n',
    # transcripts and no memory: the script leaves it out of the manifest
    ".claude/projects/C--no-memory/e.jsonl": '{"cwd":"<HOME:json>\\\\nomem"}\n',
}

ITEMS = {
    ".claude/CLAUDE.md": "# Rules\nBe brief.\n",
    ".claude/settings.json": (
        '{\n'
        '  "permissions": {"additionalDirectories": ["<HOME:json>\\\\work"]},\n'
        '  "hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", '
        '"command": "python <HOME:slash>/.claude/hooks/guard.py"}]}]},\n'
        '  "statusLine": {"type": "command", "command": "bash <HOME:bash>/.claude/statusline.sh"}\n'
        '}\n'
    ),
    ".claude/ollama.md": "Use the spare model for bulk text.\n",
    ".claude/hooks/guard.py": "print('guard')\n",
    ".claude/hooks/data/guard.log": "runtime log, pruned\n",
    ".claude/hooks/__pycache__/guard.pyc": "bytecode, pruned\n",
    ".claude/skills/demo/SKILL.md": "---\nname: demo\n---\nA skill.\n",
    ".claude/skills/demo/node_modules/x/index.js": "pruned\n",
    ".claude/skills/demo/.venv/pyvenv.cfg": "pruned\n",
    ".claude/skills/demo/venv/pyvenv.cfg": "pruned\n",
    ".claude/skills/demo/data/cache.txt": "pruned at parity, a skill's data/ too\n",
    ".claude/output-styles/terse.md": "Short.\n",
    ".claude/scripts/run.py": "print('run')\n",
    ".claude/scripts/data/usage.log": "pruned\n",
    ".claude/memory/note.md": "A note outside any project.\n",
    ".claude/plans/p.md": "# Plan\n",
    # never in the script's list: stay behind
    ".claude/.credentials.json": '{"claudeAiOauth": {"accessToken": "FAKE-NOT-A-TOKEN"}}\n',
    ".claude/history.jsonl": '{"display":"x"}\n',
    ".claude/plugins/installed_plugins.json": "{}\n",
    ".claude/sessions/s.json": "{}\n",
    ".codex/auth.json": '{"tokens": "FAKE"}\n',
    "AppData/Roaming/Code/User/settings.json": '{\n  "editor.fontSize": 14\n}\n',
    "AppData/Roaming/Code/User/keybindings.json": "[]\n",
    "AppData/Roaming/Code/User/snippets/python.json": '{"p": {"prefix": "p", "body": "print()"}}\n',
    "AppData/Roaming/Code/User/snippets/nested/x.code-snippets": "{}\n",
    "AppData/Roaming/Code/User/tasks.json": "{}\n",
    ".codex/config.toml": "telemetry = false\n",
    ".vscode/extensions/extensions.json": EXTENSIONS,
}

CASES = [
    {
        # one file at least: with nothing to copy the script never makes its output folder and raises
        "name": "bare home: one file and an empty extension list",
        "history": False,
        "home": {".claude/CLAUDE.md": "x\n", ".vscode/extensions/extensions.json": "[]\n"},
    },
    {
        "name": "items, vscode and codex; the pruned dirs and what stays behind",
        "history": False,
        "home": ITEMS,
    },
    {
        "name": "memory only: projects name their folder from the first transcript line",
        "history": False,
        "home": {**WORK_APP, ".vscode/extensions/extensions.json": "[]\n"},
    },
    {
        "name": "history: every project folder whole, unfiltered",
        "history": True,
        "home": {**WORK_APP, ".vscode/extensions/extensions.json": "[]\n"},
    },
    {
        "name": "D3 a project with history and no memory is named in projects",
        "by": "D3",
        "history": True,
        "home": {
            ".claude/projects/C--hist-only/f.jsonl": '{"cwd":"<HOME:json>\\\\hist"}\n',
            ".claude/projects/C--has-memory/memory/MEMORY.md": "- [M](m.md) - note\n",
            ".claude/projects/C--has-memory/g.jsonl": '{"cwd":"<HOME:json>\\\\has"}\n',
            ".vscode/extensions/extensions.json": "[]\n",
        },
    },
    {
        "name": "D4 agents, commands, rules and keybindings of ~/.claude are carried",
        "by": "D4",
        "history": False,
        "home": {
            ".claude/agents/reviewer.md": "---\nname: reviewer\n---\n",
            ".claude/commands/ship.md": "Ship it.\n",
            ".claude/rules/style.md": "Tabs.\n",
            ".claude/keybindings.json": "{}\n",
            ".claude/CLAUDE.md": "# Rules\n",
            ".vscode/extensions/extensions.json": "[]\n",
        },
    },
    {
        "name": "D5 pre-restore leftovers are never exported",
        "by": "D5",
        "history": False,
        "home": {
            ".claude/CLAUDE.md": "# Rules\n",
            ".claude/CLAUDE.md.pre-restore": "# Older\n",
            ".claude/skills/demo/SKILL.md.pre-restore": "old\n",
            ".claude/skills/demo/SKILL.md": "new\n",
            ".vscode/extensions/extensions.json": "[]\n",
        },
    },
    {
        "name": "D27 Chat Manager's own extension id is left out of the list",
        "by": "D27",
        "history": False,
        "home": {
            ".claude/CLAUDE.md": "x\n",
            ".vscode/extensions/extensions.json": (
                '[{"identifier": {"id": "redaechan.chat-session-agent-mk5"}},'
                ' {"identifier": {"id": "ms-python.python"}}]\n'
            ),
        },
    },
]
