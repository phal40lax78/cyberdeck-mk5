# Security

## Reporting a vulnerability

Report it privately. On this repo's Security tab, choose "Report a
vulnerability", or go straight to
https://github.com/phal40lax78/cyberdeck-mk5/security/advisories/new.
Please do not open a public issue for it.

Only the latest release gets fixes.

## What the tool touches

- There is no telemetry and no update check of its own. It keeps its own
  files in `data/` in the tool folder; the line it adds to your PowerShell
  profile, its plugin in Claude Code and what you choose to Apply in
  Maintenance are outside it.
- It reads the chat files Claude Code, Codex and the other supported tools
  keep on your PC, and for the usage gauge the sign-in token Claude Code
  keeps in `~/.claude/.credentials.json`.
- It sends that token to Claude's usage endpoint at api.anthropic.com.
- Phone alerts are off until you set them up. Then the alert's title and
  text go to Join and to ntfy (ntfy.sh, or the server you set), and answers
  come back sealed through ntfy.sh.

The full list is under "Privacy" in the [README](README.md#privacy).
