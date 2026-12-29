# Contributing

This repo is a mirror. It holds the whole source of the scripts, the
extension and the native program, and is made by a sync from a private
development repo, so a pull request here cannot be merged as it is. The
comments and some tests name design documents (`SPEC.md`, `docs/*-spec.md`,
`TESTING.md`) that stay in that repo.

To suggest a change, open an issue. If you have a patch, put it in the
issue: it is applied to the source by hand, and the next release carries
it.

## A useful bug report

- The output of `chatdoctor`.
- The version: run `chat` and read the last lines, or take it from the
  extension's page in VS Code.
- Your Windows (or macOS) and PowerShell versions (`$PSVersionTable`).
- What you did, what you expected and what happened.

Do not paste tokens or the contents of `~/.claude/.credentials.json`.

## Vulnerabilities

Do not report these as issues. See [SECURITY.md](SECURITY.md).
