Chat Manager setup export

This folder is a copy of one PC's Claude Code and VS Code setup, made by
Chat Manager's Maintenance. Nothing in it has been applied to this PC.

To bring it to a PC: extract the whole zip into a folder, then double-click
Import.cmd. A window shows everything the import would write, and nothing is
written until you press Import there. Windows may ask you to unblock the zip
first; if it says it blocked chatq-overlay.exe, Import.cmd tells you what to do.

What it holds: Claude's settings, skills, hooks and memory; each project's
memory; VS Code's settings, keybindings, snippets and extension list; Codex's
config.toml; the plugins and MCP servers of Claude Code; Chat Manager's own
portable settings; the tools you ticked.

What it never holds: logins (.credentials.json, auth.json, ~/.ssh), and the
values whose name says they are secret (a KEY, TOKEN, SECRET, PASSWORD, AUTH,
CREDENTIAL, COOKIE or SESSION) or that look like one (sk-..., ghp_...). Chat
Manager took those out and listed them in manifest.json under "stripped" and
"leftOut"; the import's to-do list names each one to set again.
