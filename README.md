<h1 align="center">
  <img src="docs/icon-192.png" alt="" width="72" valign="middle"> Cyberdeck Mk.5 - Command Every AI Agent
</h1>

<p align="center">
  <b>Keep VS Code and your terminals. Add one board over all of them.</b><br>
  Claude Code &middot; Codex &middot; GitHub Copilot &middot; Gemini CLI &middot; Antigravity
</p>

<p align="center">
  <a href="#quick-start"><b>Install</b></a> &middot;
  <a href="docs/guide-overlay.md">Overlay</a> &middot;
  <a href="docs/guide-queue.md">Queue</a> &middot;
  <a href="docs/guide-alerts.md">Phone</a> &middot;
  <a href="#commands">Commands</a> &middot;
  <a href="#privacy">Privacy</a> &middot;
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <a href="https://marketplace.visualstudio.com/items?itemName=redaechan.chat-session-agent-mk5"><img src="https://vsmarketplacebadges.dev/version-short/redaechan.chat-session-agent-mk5.svg" alt="Marketplace version"></a>
  <a href="https://github.com/phal40lax78/cyberdeck-mk5/releases"><img src="https://img.shields.io/github/v/release/phal40lax78/cyberdeck-mk5" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/phal40lax78/cyberdeck-mk5" alt="Licence: MIT"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4" alt="Windows 10 or 11"></a>
  <a href="#requirements"><img src="https://img.shields.io/badge/PowerShell-5.1%20%7C%207-5391FE?logo=powershell&logoColor=white" alt="PowerShell 5.1 or 7"></a>
  <a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" height="20"></a>
</p>

![A blank grey mannequin taps its temple and holds a cyan data shard in a dock up to the camera. The quickhack SH*T YOUR PANTS is locked: insufficient tokens available, 5h usage left 0%. It is queued to run at the reset, with MAKE NO MISTAKES and SAY THANK YOU behind it.](docs/hero.png)

Every AI agent you run, on one board that stays on top of your desktop.
Usage meters for Claude Code, Codex and Copilot fill as you spend, and each
open Claude Code chat has a clock: how long it has worked, waited on you or
sat idle. Queue a prompt while the usage limit is hit and it runs at the
reset, even with VS Code closed. Your phone gets the questions and the
results, and you can answer from there. Find or delete any Claude Code,
Codex, Copilot, Gemini CLI or Antigravity chat from PowerShell.

The overlay needs Windows 10 or 11 on x64, or a Mac with macOS 11 or later.
The commands run under PowerShell 5.1 or 7 (7 on a Mac). Macs are untested
by hand, and Linux is not supported yet.

<table>
<tr>
<td width="50%" valign="middle">

### Every running chat at a glance

A small panel stays on top. Each open chat is a tile in its state's
colour, and its big clock says how long it has worked, waited on you or sat
idle. Usage is live at the top. It starts by itself, and a click opens the
chat as a tab in VS Code.

[The overlay →](docs/guide-overlay.md)

</td>
<td width="50%">
  <img src="docs/demo-overlay.png" alt="The overlay's panel: the usage gauge of the provider nearest its limit at the top, then a tile for each chat with a seven-segment clock in its state's colour. Beside it, the card of the chat that waits: its last messages and what it asks" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Prompts that wait for the reset

Queue them while the usage limit is hit. At the reset each chat is resumed
in turn, sent its prompt, and run to the end, with VS Code closed too. A
chat open in a VS Code tab has the run
[take the tab's place](docs/guide-vscode.md#a-queued-run-takes-the-tabs-place),
live.

[The queue →](docs/guide-queue.md)

</td>
<td width="50%">
  <img src="docs/demo-queue.svg" alt="chatq queueing a prompt for a chat picked by its title, to be sent a minute after the five-hour limit resets" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### The whole queue beside the panel

Run the queue, continue the chats the limit cut off, search every chat and
start new ones. Write to a chat from its card, files and all, sent next or in
turn.

[The console →](docs/guide-console.md)

</td>
<td width="50%">
  <img src="docs/demo-console.png" alt="The Queue view, the column beside the panel: the queue under its projects, a chat the limit cut off at its top, and the box of the job that runs at the foot" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Or let a character say it

The gauges become health bars, the chats a quest log, and a character asks
the chat's question with the replies to pick from. Its look is a skin pack:
import one, or make your own.

[Skin packs →](docs/skin-pack.md)

</td>
<td width="50%">
  <img src="docs/demo-character.png" alt="Character view: the usage gauge as health bars at the top left, the chats as a quest log at the right, and the character asking a chat's question with two replies to pick from" width="100%">
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Find it, delete it, bring it back

Any part of a title finds the chat, and Tab completes it. Delete one chat
and everything it leaves on disk, and its VS Code tab closes too. Or archive
it and restore it later.

[Find and delete →](docs/guide-find-delete.md)

</td>
<td width="50%">
  <img src="docs/demo-2-tab.svg" alt="chatrm after Tab: the whole title filled in, quoted, with its age and match count, beside the chat panel" width="100%">
</td>
</tr>
</table>

**Also in the box:**

- **[Answer from your phone](docs/guide-alerts.md#reply-from-the-phone):** Claude's questions, a reply to a chat, or a new prompt, from the alert.
- **[Alerts](docs/guide-alerts.md):** a desktop toast, your phone through Join or ntfy, or a command of your own.
- **[Picks up what the limit cut off](docs/guide-queue.md#auto-continue):** once it is over, the panel asks and continues those chats on a click, or, chosen, continues each by itself a minute after the reset.
- **Waits out `API Error: 529 Overloaded`** by watching status.claude.com, and resumes as soon as Claude Code is back.
- **[A git worktree for a chat](docs/guide-queue.md#a-chat-in-a-worktree)**, on a branch of its own, when two chats work in one repo.
- **[A desk device](#the-desk-device)** that shows the chats and the usage.

One PowerShell script and the `src/` folder it loads give the commands, and
native programs do the work: `chatq-cli` answers them, `chatqd` runs the queue
and `chatq-overlay` draws the panel (the last two are one file). Nothing to
build, and everything it writes stays in one `data/` folder beside it.

## Quick start

1. Install the VS Code extension:
   ```powershell
   code --install-extension redaechan.chat-session-agent-mk5
   ```
2. Open a new terminal and type `chat` for the command list.
3. Run `chatdoctor` to confirm every part is in place.

No VS Code? One line in PowerShell does the same
([From a terminal](#from-a-terminal)).

## Install

### From VS Code

Install **Cyberdeck Mk.5 - Command Every AI Agent** from the
[Marketplace](https://marketplace.visualstudio.com/items?itemName=redaechan.chat-session-agent-mk5),
or search for it in the Extensions view.

On its first start it puts the scripts in `~/Tools/Chat-Session-Agent-Mk5`,
asks once before adding the line that loads them to your PowerShell profile,
and from then on VS Code's own extension updates keep the scripts up to date
too. [What it does, step by step](extension/README.md). Then open a new
terminal and type `chat`.

### From a terminal

Without the extension:

```powershell
iex (irm https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/install.ps1)
```

Then type `chat`. The commands are live in the shell you ran that in, and the
line the installer writes into `$PROFILE` brings them back in every new one. It
downloads the repo as one zip and copies `Chat-Session-Agent-Mk5.ps1` and `src/`
to `~/Tools/Chat-Session-Agent-Mk5`. It also downloads the programs from the
same version's release into `bin/` there: the on-top panel (`chatq-overlay`),
the watcher (`chatqd`, the same file) and the commands' program (`chatq-cli`),
on Windows and on a Mac (untested by hand on a Mac). Set
`$env:CHAT_MANAGER_DIR` first to put it somewhere else, and
`$env:CHAT_MANAGER_VERSION` (such as `'1.2.3'`) to install that release
instead of the newest. The first install builds the search index, which takes
a few seconds.

The programs are checked against the release's `SHA256SUMS`, but are not
signed, so Windows or an antivirus may stop them
([Windows blocks the program](docs/guide-overlay.md#windows-blocks-the-program)).
There is no fallback. If one cannot be downloaded or run, the installer says
so; an update that cannot put or run the new programs leaves the version that
worked, and on a new install the commands say the program is missing. Run the
installer again to try again.

### From files you already have

Load the script and install. It loads its parts from
`src/` beside it, so copy the two together; without them it says which are
missing and loads nothing. Copies bring no programs: those come from the
extension, `install.ps1`, or `native\stage.ps1` in a checkout, and without
them `chatinstall` writes no index.

```powershell
. "$HOME\Tools\Chat-Session-Agent-Mk5\Chat-Session-Agent-Mk5.ps1"
chatinstall
```

The leading dot matters: `. file.ps1` loads the commands into this shell, while
`& file.ps1` runs them into a scope that is thrown away. The script notices and
prints the line you meant - though a double-clicked window closes too fast to
read it.

- **No typing the path:** type a dot and a space, then drag the `.ps1` out of
  Explorer onto the window - or shift+right-click it, **Copy as path**, and
  paste. Quotes matter only once the path has a space, and Copy as path adds
  them.
- **The `.ps1`, never its folder.** A folder gives `The term '...' is not
  recognized`: a folder is not a command.
- **That first line will not run?** The execution policy is Restricted. Run
  `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` once (Windows only).
- **A folder of its own.** Not `.claude`, `.codex` or `.vscode`: those tools
  rewrite them on update and clear them on reinstall, index and all. Not a
  folder shared with other scripts, where a second `data/` lands on this one.
- **Moving it** is fine: move `src/` and `data/` with it and re-run
  `chatinstall`, which repoints the profile line instead of leaving a dead one.
- **`$PROFILE` is per host:** `Documents\WindowsPowerShell` for 5.1,
  `Documents\PowerShell` for pwsh, and a redirected Documents moves both. Install
  once in each shell you use.
- **Another machine:** do not copy `data/chat-index.csv`. It holds absolute
  paths from the old one, and rebuilds itself on the first search.

### Updating

With the extension, VS Code does it. VS Code fetches a new
version by itself, and a window starts running it once you click **Restart
Extensions** or reload. Either ends the Claude chats of that window, so the
version still running says the new one is there and which chats a reload
would stop, and can wait until they are idle
("When Cyberdeck itself updates" in
[docs/guide-vscode.md](docs/guide-vscode.md)).
The first window to do so puts the new scripts in place. An extension installed from a `.vsix` file is pinned and never
updates by itself: right-click it in the Extensions view and turn on **Auto
Update**. Without the extension, run the one-liner again. It says `updated 0.2.0 -> 0.3.0` or `unchanged`; an
`unchanged` right after a push is GitHub serving the old copy for a few
minutes. Either way a background watcher that is running switches to the new
copy after its current job, and a running overlay restarts on it at once. Open
a new terminal after an update. The
extension never writes into a folder that is a git checkout; it says when the
scripts there are another version than itself.

### Checking the install

```powershell
chatdoctor
```

One line per check, `ok`, `warn` or `fail`: the profile line, the
watcher, `chatqd`, `chatq-cli`, the overlay, the status words of live chats,
the providers' service status, the `claude`, `codex` and `agy` CLIs, a saved
Claude login, the phone channel, `data/`, the chat index, the queue and the
VS Code extension.
Under each warn or fail is the command that mends it. It only looks: no
network, no CLI is run, and no phone topic, key or login is printed, only
whether it is there
([doctor::run](native/overlay/cli/src/cmd/doctor.rs); the profile line and
whether `chatq-cli` starts are [Get-ChatDoctorChecks](src/discoverability.ps1)'s).

## Privacy

There is no telemetry and no update check of its own. What it keeps for
itself is in `data/` in the tool folder; what it writes outside is listed in
[Where it looks, and what it writes](#where-it-looks-and-what-it-writes).
The network is used in these places:

- **The installer** downloads this repo as a zip from GitHub.
- **A skin pack's Download or update** (Windows) in Settings > Skin gets that
  pack from this repo at raw.githubusercontent.com, when you press it.
- **Phone alerts, if you set them up.** Join or ntfy gets the alert's title
  and text, the chat's title and an excerpt of the reply. Answers from the
  phone go back sealed through ntfy.sh, and the reply page is served from
  GitHub Pages. With Web Push turned on from that page, the browser's push
  service gets each alert encrypted to the browser.
- **Your own relay, if you deploy one.** It is a Cloudflare Worker of yours; it
  holds no secret. With a database bound to it, it keeps what the PC and the
  phone send each other, sealed, for up to 12 hours.
- **The usage gauge** asks api.anthropic.com with the sign-in token Claude
  Code keeps in `~/.claude/.credentials.json`.
- **The Codex, Antigravity and Copilot gauges** ask through your own
  `codex`, `agy` and `gh`.
- **The service badge** (Windows, on unless you turn it off) asks
  status.claude.com, and status.openai.com while Codex's home folder
  exists, about every 2 minutes. `cyberdeck -ServiceStatus off` stops it.
- **A queued run** reads status.claude.com before it retries after an
  overload error, and runs through your own `claude`, `codex` or `agy`.
- **The desk device, if you pair one.** The overlay sends your chats' titles,
  their text on a card and the usage to it, sealed, over your own network.
- **A command of your own** gets the alert as `CHATQ_*` environment variables.

Your chats are read in place on this PC. The desktop toast stays on it.
[What passes through whose servers](docs/guide-alerts.md#what-passes-through-whose-servers) says
what each server sees.

## Contents

- [Quick start](#quick-start) · [Install](#install) · [Privacy](#privacy)
- [Commands](#commands)
- [Find and delete](#find-and-delete)
- [Archive and restore](#archive-and-restore)
- [Queue prompts for when the limit resets](#queue-prompts-for-when-the-limit-resets)
- [Runs](#runs)
- [Alerts](#alerts)
- [The overlay](#the-overlay)
- [The console](#the-console)
- [The desk device](#the-desk-device)
- [Chats open in VS Code, and the extension](#chats-open-in-vs-code-and-the-extension)
- [Codex](#codex)
- [Cyberdeck in Claude Desktop](#cyberdeck-in-claude-desktop)
- [Where it looks, and what it writes](#where-it-looks-and-what-it-writes)
- [How it compares](#how-it-compares)
- [Things to know](#things-to-know)
- [Uninstall](#uninstall) · [Requirements](#requirements) · [Code signing policy](#code-signing-policy) · [Licence](#licence)

## Commands

| | |
|---|---|
| `chatfind "text"` | find chats by title or message; emits objects |
| `chatdigest [-Since 12h] [-AllProjects]` | what each chat did since then: working, waiting, idle, the last prompt, the queue's jobs ([a digest of the day](docs/guide-find-delete.md#a-digest-of-the-day)) |
| `chatusage [-Days 7] [-ByProject] [-AllProjects]` | the tokens spent per day or per project, from the Claude transcripts ([usage by day](docs/guide-queue.md#usage-by-day)) |
| `chatchanges ["title"] [-Turns 5] [-Since 09:00]` | the files each turn of a chat changed, newest last: the prompt, then each file with its edits ([the files a turn changed](docs/guide-queue.md#the-files-a-turn-changed)) |
| `chatcache [-AllProjects]` | which chats' prompt cache is still warm, the time left and the tokens in it ([the prompt cache's clock](docs/guide-queue.md#the-prompt-caches-clock)) |
| `chatdoctor` | check the install, one line per check, and the command that mends each warn or fail ([checking the install](#checking-the-install)) |
| `chatprompts [-Save <name> [text]] [-Remove <name>] [<name>]` | keep prompts by name: list them, print one, save one (no text: the editor), drop one ([saved prompts](docs/guide-queue.md#saved-prompts)) |
| `chatrm <id>` / `chatrm "title"` | delete a chat (into the Recycle Bin, or the Trash on a Mac) |
| `chatarchive <id>` / `chatarchive "title"` / `chatrestore [<title>]` | put a chat away / list the archive, bring one back |
| `chatarchive -OlderThan <days> [-WhatIf]` | put away the Claude chats idle that long, before Claude Code's own cleanup deletes them |
| `chatclean [-Provider claude\|copilot\|codex] [-Force]` | delete ghost chats left behind by the VS Code list (`-Force`: no checkbox list, delete every ghost found); list again chats Claude Code hid |
| `chatq <title\|id> [-Prompt s]` | queue a prompt for that chat; without `-Prompt` an editor tab opens |
| `chatq <title> -Continue` | queue *"Continue from where you left off."* for a chat the limit cut off |
| `chatq -New <folder> [<name>] [-Prompt s]` | queue a prompt for a [new chat](docs/guide-queue.md#a-new-chat) in that folder |
| `chatq -New <folder> [<name>] -Worktree [-Prompt s]` | the new chat works in a git worktree of its own, on a branch of its own, beside the repo ([a chat in a worktree](docs/guide-queue.md#a-chat-in-a-worktree)) |
| `chatq -AutoContinue ask\|on\|off` | once the limit is over, ask to continue what it cut off (the default); [continue each by itself](docs/guide-queue.md#auto-continue); or only mark them |
| `chatq -Reserve '5h=20,week=15'` / `off` | keep that much of each usage window free: queued jobs wait past it ([a usage reserve](docs/guide-queue.md#a-usage-reserve)) |
| `chatq -Checkpoint 90` / `off` | near the usage limit, chats at work write a handoff note that the continue after the reset quotes ([a checkpoint before the limit](docs/guide-queue.md#a-checkpoint-before-the-limit)) |
| `chatq -LiveIn all` / `none` / `codex,copilotcli` | which of Antigravity, Codex and Copilot CLI take a queued prompt into an open chat: all, until you say otherwise ([how](docs/guide-queue.md#into-another-chat-at-work)) |
| `chatq <title> -Prompt s -WhenSpare [30]` | run it only in the last 30 minutes (5 to 120) of the 5h window, while quota is left ([jobs for spare quota](docs/guide-queue.md#jobs-for-spare-quota)) |
| `chatq <title> -Prompt s -Every 'weekdays 09:00'` | send the prompt again on a schedule: `2h`, `daily 09:00`, `mon,thu 09:00` ([a prompt that repeats](docs/guide-queue.md#a-prompt-that-repeats)) |
| `chatq <title> -Use <name>` | queue a [saved prompt](docs/guide-queue.md#saved-prompts) by name, where `-Prompt` would go: `-New`, `-Every`, `-In` and `-At` too |
| `chatq <title> -AutoContinue always\|never\|default` | one chat's own [auto-continue](docs/guide-queue.md#auto-continue) |
| `chatq <title> -Attach a.png, b.pdf` / `-Paste` | send files, a screenshot or the clipboard with the prompt |
| `chatq <n>` | open queued prompt *n* in the editor — edits count until it is sent |
| `chatqlist [-Board] [-All]` | what is queued, when it sends, what ran, the usage |
| `chatqlist -Worktrees` | the worktrees Cyberdeck made: branch, what each holds, its job's state |
| `chatqrm <n> [-Force]` / `chatqrm -Finished` | drop a job; `-Force` cancels a running one / drop every job that is done, skipped, failed or needs input |
| `chatqrm -Worktrees` | remove the clean worktrees of finished jobs; a branch with commits stays |
| `chatqrun [<n>] [-Now] [-First] [-Foreground] [-Stop] [-Mode <m>] [-Sandbox <s>]` | requeue *n* (in a mode, or in a sandbox for a Codex job), move it up, stop waiting and try now, run the watcher in this console to watch, stop the watcher (a run under way ends cancelled, with no alert) |
| `chatqlog <n> [-Raw]` | what a run did |
| `chatrun "<command>" [-Name <n>] [-Cwd <dir>]` | run a long command in the background, hidden, past this chat and this shell; not `chatqrun`, which starts the queue ([runs](#runs)) |
| `chatrun -Wait <ref>` / `-Stop <ref>` | say nothing until a run ends, then how it ended, with its own exit code / end it and the processes it started |
| `chatruns [-All] [-Json]` | the runs that are open and those that ended in the last day; `-All` every one still kept |
| `chatnotify [-Setup] [-Pair] [-Test]` | desktop, phone and command alerts, and replies from the phone; `-Setup` has all of it in a window (Windows) |
| `cyberdeck [-Stop] [-Collapse] [-Refresh] [-Console] [-Theme dark\|light\|system\|vscode] [-Print]` | every open chat, the queue and live usage in a panel that stays on top; `-Console` opens the queue's column; every other flag (`-Unlock`/`-Lock`, `-Reset`, `-AutoStart`, `-Opacity`, `-Rows`, `-Recent` ...) is in [the overlay's guide](docs/guide-overlay.md) |
| `chatconsole` | the console, a column beside the panel: the queue, cut-off chats to continue, search, new chats (Windows) |
| `chatproviders` / `chatindex [-Provider claude\|copilot\|codex\|gemini\|antigravity] [-Force]` | which tools were found, and the `claude` / `codex` / `agy` each runs with: its path, version, and whether it came off PATH or is the VS Code extension's copy / rebuild the index; `-Force` discards the cache and re-reads every transcript |
| `chatinstall [-Force] [-NoRestart]` / `chatuninstall [-All [-Force]]` | add to, or drop from, your profile; `-Force` rewrites the line anyway / with `-All`, deletes the archive too; `-NoRestart` leaves a running watcher and overlay alone |
| `chat` | cheat sheet |

`chatrm` and `chatarchive` flags: `-Force` `-AllProjects` `-NoWait`
`-DropJobs` `-Provider claude|copilot|codex|gemini|antigravity`. `chatrm` and `chatarchive`
wait by default until the project's chats are quiet; `-NoWait` returns at
once. `chatfind` takes `-Provider`, `-AllProjects`, `-Deep` (match
anywhere in the transcript) and `-All` (include subagent transcripts).

Verb-noun names work too, for `Get-Command` and Tab: `Find-Chat` =
`chatfind`, `Remove-Chat` = `chatrm`, `Get-ChatProvider` =
`chatproviders`, `Update-ChatIndex` = `chatindex`.

`chatq` flags: `-WhatIf` (show the pick only), `-Mode auto|acceptEdits|…`
(a Claude chat), `-Sandbox read-only|workspace-write|danger-full-access`
(a Codex chat), `-Model <name>`, `-First`, `-At 13:00` / `-In 2h`, `-AllProjects`,
`-Provider claude|codex|antigravity`, `-Attach <files>`, `-Paste`, `-New <folder>`, and
`-AutoContinue on|ask|off|always|never|default`, which goes alone.
A `-Model` holding a space, `"` or `%` is refused as it is queued: no
model's name has one, and npm's `claude.cmd` runs through cmd.exe, which
cannot pass a `"` or a
`%name%` at all. Anything else cmd would act on - `& | < > ^ ( )` - is
quoted for it. A job whose data folder path holds a `"` or a `%name%`
fails with the reason when its turn comes; the jobs behind it go on.

```powershell
chatfind commit | Select-Object Provider, Title, Id, Age
```

## Find and delete

Claude Code, Copilot Chat, Codex, Gemini CLI and Antigravity's CLI keep every chat on disk, and none offers a
per-chat delete (Copilot CLI has its own, `/session delete`): `claude project purge` works a whole project at a time, and
archiving in VS Code only hides a chat. `chatrm` deletes one chat, whichever
tool wrote it.

Type any part of a title — no quotes, no id, no exact spelling — then press Tab:

![The prompt reading "chatrm upload", with the Tab key drawn under it, beside the chat panel's session list, which holds a chat named "Flaky upload test"](docs/demo-1-type.svg)

The full guide is [docs/guide-find-delete.md](docs/guide-find-delete.md). In it:

- [Tab](docs/guide-find-delete.md#tab)
- [Deleting a chat](docs/guide-find-delete.md#deleting-a-chat)
- [Scope](docs/guide-find-delete.md#scope)
- [Gemini CLI chats](docs/guide-find-delete.md#gemini-cli-chats)
- [Antigravity chats](docs/guide-find-delete.md#antigravity-chats)
- [Copilot CLI chats](docs/guide-find-delete.md#copilot-cli-chats)
- [Ghosts](docs/guide-find-delete.md#ghosts)
- [A deleted chat's tab](docs/guide-find-delete.md#a-deleted-chats-tab)
- [Reloading safely](docs/guide-find-delete.md#reloading-safely)
- [A digest of the day](docs/guide-find-delete.md#a-digest-of-the-day)

## Archive and restore

```powershell
chatarchive 'Old experiment'         # out of the way, not gone
chatrestore                          # what is archived
chatrestore 'Old experiment'         # back where it was
chatarchive -OlderThan 25 -WhatIf    # which chats have sat idle over 25 days
chatarchive -OlderThan 25            # put those away, asked once
```

- **Before Claude Code's own cleanup:** Claude Code deletes a chat left
  idle longer than `cleanupPeriodDays` in its `settings.json`, 30 days
  unless set. `chatarchive -OlderThan <days>` puts away every Claude chat
  of this project (all projects with `-AllProjects`) whose transcript has
  not been written in that many days. Claude Code's cleanup never looks
  in `data/archive`. It says the cleanup's days first, lists the chats
  oldest first, and asks once for the whole list; `-Force` skips the
  question and `-WhatIf` only lists them. A title narrows the list. Each
  chat goes as `chatarchive` would put it away alone, so one open in a
  window or with a job queued is kept, saying why. Claude chats only.

- **Claude:** the transcript and its leftovers move into
  `data/archive/claude/<id>/`, with a manifest of where each came from.
  `chatrestore` moves them back — replacing the empty stub the window may have
  written there meanwhile, never a real chat — and the panel shows it after a
  window reload. A chat still open in a window is not archived: it would go on
  writing to the old path.
- **Codex:** through Codex's own `codex archive` / `codex unarchive`, since Codex
  keeps thread state in its own databases. `chatrestore` lists what
  chatarchive archived, and threads in Codex's `archived_sessions` folder when it has one.
  A thread at work is kept, as an open Claude chat is: one whose rollout got a
  record in the last minute ("Codex is writing to it"), or whose last turn
  started and has not ended — a turn waiting on an approval or inside a long
  command writes nothing for minutes. Codex keeps no list another process can
  read of which threads its panel has open, so a thread open there but idle
  is archived all the same. A turn left open by a codex that was killed - a
  job stopped, a window reloaded mid-turn - does not hold the thread: on
  Windows a rollout no codex holds open has no turn going, a later turn
  ends it, and anywhere a rollout untouched for 12 hours has none. `codex archive` runs on the
  Codex home the thread's rollout is under, and the archive keeps that home
  for `chatrestore` - not whatever `CODEX_HOME` says by then.
- **Copilot:** VS Code archives those itself, from its chat list. Cyberdeck never
  touches that list (`hiddenSessionIds`).

`chatuninstall -All` refuses while the archive holds anything — it is the only
copy — unless `-Force`.

## Queue prompts for when the limit resets

The VS Code panel queues a message you send while Claude is working. What it
won't do is hold one you send while the subscription limit is used up: that is
refused with *"You've hit your session limit"* and dropped. So you wait, and at
the reset you go round every chat typing again. `chatq` is the queue for that
moment:

```
PS> chatq 'Parser rewrite and plugin unification' -Prompt 'Also update the changelog'
  -> 'Parser rewrite and plugin unification' (2h)  claude · exact title
     auto (as the chat last ran) · D:\src\parser
  queued #1  sends 13:01 (five_hour limit resets 13:00)
```

The full guide is [docs/guide-queue.md](docs/guide-queue.md). In it:

- [Long prompts, files and screenshots](docs/guide-queue.md#long-prompts-files-and-screenshots)
- [A new chat](docs/guide-queue.md#a-new-chat)
- [How it picks the chat](docs/guide-queue.md#how-it-picks-the-chat)
- [When it sends](docs/guide-queue.md#when-it-sends)
- [A usage reserve](docs/guide-queue.md#a-usage-reserve)
- [Jobs for spare quota](docs/guide-queue.md#jobs-for-spare-quota)
- [The files a turn changed](docs/guide-queue.md#the-files-a-turn-changed)
- [The prompt cache's clock](docs/guide-queue.md#the-prompt-caches-clock)
- [A chat in a worktree](docs/guide-queue.md#a-chat-in-a-worktree)
- [A checkpoint before the limit](docs/guide-queue.md#a-checkpoint-before-the-limit)
- [Usage by day](docs/guide-queue.md#usage-by-day)
- [A prompt that repeats](docs/guide-queue.md#a-prompt-that-repeats)
- [Saved prompts](docs/guide-queue.md#saved-prompts)
- [When the limit is over](docs/guide-queue.md#when-the-limit-is-over)
- [When a reload cut chats off](docs/guide-queue.md#when-a-reload-cut-chats-off)
- [Auto-continue](docs/guide-queue.md#auto-continue)
- [Status](docs/guide-queue.md#status)
- [The watcher](docs/guide-queue.md#the-watcher)

## Runs

`chatrun` starts a command hidden and lets go of it: it goes on when the
chat that asked, the terminal or the Claude Code session ends. It is for a
build, a test suite or a download that the shell that started it would
cut off. Not `chatqrun`, which starts the queue.

```powershell
chatrun "powershell -NoProfile -File tests\run-tests.ps1" -Name tests
chatruns                 # what runs, and what ended in the last day
chatrun -Wait tests      # silent until it ends, then how it ended
chatrun -Stop tests      # end it and the processes it started
```

`chatrun` answers with the run's number, its id (`20261206-101500-a3f1`),
its name and folder, where its output goes (`data\runs\<id>.log`) and the
two commands that wait for it and stop it. A run is named by its number
while it is open, by its id, or by its name (the newest run of that name).
A number is handed out again as runs end, so what a script keeps is the id.

- **States.** `starting`, `running`, `done` (exit 0), `failed` (any other
  exit, or it did not start), `stopped`, and `lost`: no exit code was
  recorded, because the PC restarted or `chatqd run` was killed.
  Nothing is started again by itself. A run whose supervisor is gone but
  whose command still goes reads `running` with a line saying no exit code
  will be recorded.
- **The exit code of `chatrun -Wait`** is the run's own; 130 for a stopped
  run, 255 for one that is lost, with "exit code unknown" in the line;
  1 for no such run. The shell stays alive: nothing calls `exit`.
- **The folder** is this shell's, unless `-Cwd` names another. The command
  runs through `cmd.exe /d /s /c`, in one line, so `%` and `!` are cmd's.
  Its output, stdout and stderr together, goes to `data\runs\<id>.log`,
  raw as the command wrote it: a command that writes Korean in cp949 is
  read as it is.
- **What is kept.** The newest 20 ended runs, and their logs while all of
  them take less than 200 MB; the oldest logs go first, the records stay.
  A run still going is never touched. `chatruns -Json` prints the same
  rows as JSON.
- **Free text** (the command, the name, the folder) goes to chatqd in
  environment variables, not on a command line, so Windows PowerShell 5.1
  does not change its quotes, a trailing backslash or Korean text.

**From an agent's Bash call.** The command line below needs no PowerShell
and no quoting. Start the run, take the id from its answer, and wait for
it as a background task, so the session hears when it ends, with its exit
code and the last 20 lines of its output:

```bash
"<root>/bin/current/x86_64-pc-windows-msvc/chatqd.exe" run start "cargo build --release" --name build
"<root>/bin/current/x86_64-pc-windows-msvc/chatqd.exe" run wait 20261206-101500-a3f1   # run_in_background
```

`run start` prints this second line itself (`chatqd.exe run wait <id>`,
with the full path), ready to copy. From PowerShell
the same is `chatrun -Wait <id>`, and from a shell that starts one for a
command, `powershell -NoProfile -Command '. "<root>\Chat-Session-Agent-Mk5.ps1"; chatrun -Wait <id>; exit $LASTEXITCODE'`
(single quotes, so Git Bash leaves `$LASTEXITCODE` alone; loading the
loader that way starts no watcher). `chatqd.exe run` takes `start <command>
[--name n] [--cwd d]`, `list [--all] [--json]` and `stop|wait <ref>`.

Things to know:

- **chatqd is a Windows-subsystem program with no console**, so it prints
  only into a pipe: a Bash call, Git Bash, and PowerShell, which
  `chatrun` and `chatruns` always give one. A plain `cmd.exe` prompt shows
  nothing and does not wait: `chatqd.exe run list | more` there.
- **It needs the chatqd of this version**, which the extension and the
  one-line installer install, or `native\stage.ps1` stages in a checkout.
  With none, `chatrun` says `runs need chatqd: native\stage.ps1`; with
  another version it says which one, and `run held`, a live run's
  supervisor, goes on regardless. A chatqd older than runs exits 64 with
  no text for `run`: stage a new one. Runs are Windows only for now.
- **A run outlives the session** by being started apart from it, and by
  asking Windows to let it leave the job object a session may be in. If
  the host forbids that, `chatrun` adds `this run dies with its session`
  to its answer, and the run ends with the session.
- **`taskkill /T` is what ends a run**: a process the command started and
  that has since lost its parent is not found.
- **A command's own windows still open**, and the files it writes (a cargo
  `target`, a build's output) are not under `data\`, and are yours to
  clean up. Only the log and the record are Cyberdeck's.
- **A secret typed in a command is kept** in `data\runs\<id>.json` as
  typed; Cyberdeck does not hide it. A run keeps the environment of the shell
  that started it, `ANTHROPIC_API_KEY` included.
- **`-Go` and `-Refuse`** answer a run that something else asked Cyberdeck to
  start and that waits for a yes. Nothing asks yet, so today they say
  there is none.
- **The run's end** is not alerted yet: `chatrun -Wait`, or `chatruns`,
  is how you find out.

## Alerts

Cyberdeck tells you how a queued prompt went - and, while you are away, how
the chats you run yourself are doing - with a desktop toast, a push to your
phone through Join, ntfy or the browser's Web Push, or a command of your own. With a phone paired,
you can answer an alert from the phone.

`chatnotify -Setup` opens all of it on the **Phone alerts** pages of the
overlay's Settings window. A relay for the phone's
sends, a Cloudflare Worker of your own, is set up under
[The board: any chat, from the phone](docs/guide-alerts.md#the-board-any-chat-from-the-phone).
To serve the reply page from a site of your own (`chatnotify -ReplyPage`),
see [What passes through whose servers](docs/guide-alerts.md#what-passes-through-whose-servers).

The full guide is [docs/guide-alerts.md](docs/guide-alerts.md). In it:

- [Web Push](docs/guide-alerts.md#web-push)
- [Reply from the phone](docs/guide-alerts.md#reply-from-the-phone)
  - [Buttons on the notification](docs/guide-alerts.md#buttons-on-the-notification)
  - [The whole answer](docs/guide-alerts.md#the-whole-answer)
  - [The board: any chat, from the phone](docs/guide-alerts.md#the-board-any-chat-from-the-phone)
- [The whole PC in VS Code, through a tunnel](docs/guide-alerts.md#the-whole-pc-in-vs-code-through-a-tunnel)
- [Approve a tool call from the phone](docs/guide-alerts.md#approve-a-tool-call-from-the-phone)
  - [In a chat you run yourself](docs/guide-alerts.md#in-a-chat-you-run-yourself)
- [Answer Claude's questions from the phone](docs/guide-alerts.md#answer-claudes-questions-from-the-phone)
- [Pairing](docs/guide-alerts.md#pairing)
  - [By QR code](docs/guide-alerts.md#by-qr-code)
  - [Forget and cancel](docs/guide-alerts.md#forget-and-cancel)
- [Chats you run yourself](docs/guide-alerts.md#chats-you-run-yourself)
- [Usage heads-ups](docs/guide-alerts.md#usage-heads-ups)
- [VS Code tasks](docs/guide-alerts.md#vs-code-tasks)
- [Quiet hours](docs/guide-alerts.md#quiet-hours)
- [A second alert for a question left waiting](docs/guide-alerts.md#a-second-alert-for-a-question-left-waiting)
- [Read aloud](docs/guide-alerts.md#read-aloud)
- [Reply from Tasker](docs/guide-alerts.md#reply-from-tasker)
- [What passes through whose servers](docs/guide-alerts.md#what-passes-through-whose-servers)

## The overlay

```powershell
cyberdeck                 # start it (or show it again)
cyberdeck -Stop           # closed until you next sign in (Windows)
cyberdeck -AutoStart off  # not with every shell and VS Code window (on Windows it is)
cyberdeck -Print          # the same, once, in this console
```

A small panel in the top-right corner that stays above other windows:
every open chat, the queue and live usage. **Settings...** in its tray menu
opens one window for the panel's choices, skin packs, phone alerts and
maintenance (Windows).

The full guide is [docs/guide-overlay.md](docs/guide-overlay.md). To put a
character of your own on it, see
[Make your first skin](docs/skin-pack.md#make-your-first-skin).

## The console

`chatconsole` - or the queue button on the overlay's bar, **Open queue** in
the tray menu, or **Ctrl+Alt+Shift+Q** - opens Cyberdeck's console as a column
beside the overlay's panel: the queue, cut-off chats, search and new chats
(Windows).

The full guide is [docs/guide-console.md](docs/guide-console.md).

## The desk device

A small round touch display for your desk that shows the overlay's chats,
usage and alerts and wears its skin, over your WiFi (Windows). It is a
Waveshare ESP32-S3-Touch-AMOLED-1.75C board with this repo's firmware.
Nothing of it is needed for the rest.

1. **Firmware.** The first one goes on over USB, from a build of your own:
   [device/README.md](device/README.md) says how ("Build", "The first flash").
   Later ones can come over WiFi.
2. **Pairing.** Keep it on USB, open **Settings... > Desk device** in the
   overlay's menu, type the code on its screen and your 2.4 GHz WiFi, press
   **Pair** and tap Accept on the device. After that it needs power only.

The character is in the middle, usage at 10 o'clock, alerts at 12 and up to
five chats down the right. Pull from the right for the chats' titles, from
the top for alerts, from the gauge for usage. Tap a chat for its card, with
Open, Read, Archive and Delete. Pull up from the bottom for the device's
settings, its battery and its WiFi. It speaks its own lines, and with phone replies set up it answers
permission requests and Claude's questions.

What it does not do: it needs the PC on, with the overlay running, on a
network that can reach it or within Bluetooth range. It has no sound, and you
cannot type a prompt on it.

How to use it is in
[docs/guide-overlay.md](docs/guide-overlay.md#using-the-desk-device), the
design in docs/desk-device-spec.md.

## Chats open in VS Code, and the extension

The panel shows one chat, but each VS Code window keeps a `claude` process alive
for every chat opened in it, and clicking one switches back to that process
rather than re-reading the transcript. The side bar also keeps each chat's
messages in its own page, and picking a chat again from its history shows
that copy - even once the process is gone. So a chat still alive in a window
won't show what Cyberdeck ran until the window shows it anew — the run *is* in the
transcript.

Only an extension inside VS Code can show a chat in a window anew:
**Cyberdeck Mk.5**, the Marketplace extension that also installs the
scripts ([Install](#install)), is that extension. It also starts
[the overlay](#the-overlay) as a window opens. Without it the terminal
commands work as ever, and only this part is missing.

The full guide is [docs/guide-vscode.md](docs/guide-vscode.md). In it:

- [A queued run takes the tab's place](docs/guide-vscode.md#a-queued-run-takes-the-tabs-place)

## Codex

- A thread is found by its name in `~/.codex/session_index.jsonl`, the name the
  panel shows.
- It is resumed with `codex exec resume <id>` in its own folder and sandbox
  mode, or the one `chatq -Sandbox` / `chatqrun -Sandbox` (**Sandbox** behind
  the **+** on the chat's card) gave the job: `read-only`, `workspace-write` or
  `danger-full-access`. The network flag goes only with `workspace-write`.
- A chat whose last turn recorded a sandbox no `codex exec` takes - the
  desktop app's `managed`, say - runs in `workspace-write`, and the job's
  history says so. Without that, `codex` would refuse the run at config load.
- **A wider sandbox sticks.** Codex writes the sandbox a run had into the
  chat's next turn, so a job given a wider one than the chat's leaves the
  chat in it, and later jobs for it run there too unless given `-Sandbox`.
  `chatq`, `chatqrun` and the card warn when that happens; nothing undoes it.
- The model and reasoning effort the chat last ran on are shown with the
  pick (`gpt-5.6 at effort medium (as the chat last ran)`) and in the job's
  history. They are shown only: the run is not given the effort, so it
  takes whatever `codex exec resume` picks.
- **Through the sidebar.** A thread VS Code's Codex sidebar has open is
  sent its prompt through the sidebar's queue, not `codex exec`
  ("A Codex chat open in VS Code's Codex sidebar" under
  [A queued run takes the tab's place](docs/guide-vscode.md#a-queued-run-takes-the-tabs-place)).
  The turn then
  runs on the sidebar's own model, sandbox and approval settings, not the
  chat's last ones; a turn that asks for approval waits for you there.
  Cancelling the job takes the prompt back if the sidebar has not begun
  it; a turn already begun runs on, and is stopped in the sidebar.
- `codex exec` never asks for approval, so a Codex job ends done or failed, never
  needs-input.

## Cyberdeck in Claude Desktop

`chatq.mcpb` is a Desktop Extension that lets Claude in Claude Desktop
(or any MCP client) read what Cyberdeck knows. No release carries
the file yet. Build it from a clone of this repo (it needs Rust) with
`powershell -NoProfile -File native\mcp.ps1` (it writes
`bin\<version>\chatq.mcpb`), then in Desktop open Settings, Extensions,
Install Extension and pick the file. The 'chatq folder' setting is where
Cyberdeck is installed, `~\Tools\Chat-Session-Agent-Mk5` unless you changed
it; with nothing installed there every tool says so in the chat.

Five tools, all read-only: `chat_board` (what chats are running: project,
title, state, counts), `usage` (each limit's percent and reset),
`find_chats` (words in a chat's title or first and last prompts, newest
first), `queue_list` (open and failed jobs; `all` adds finished ones),
`job_log` (the last entries of a run's log).

- The board and the usage are what the overlay last wrote; with the
  overlay stopped the answer carries a note saying so and when. The chat
  list is the index the last sync wrote, and only titles and prompt
  previews are searched, not transcripts.
- Nothing is sent anywhere, no file is written, and a chat cannot queue,
  delete or continue anything through it.
- Windows only for now.

## Where it looks, and what it writes

| | |
|---|---|
| Claude Code | `~/.claude/projects/<slug>/<uuid>.jsonl` (`CLAUDE_CONFIG_DIR` honoured) |
| Copilot Chat | `<Code user>/workspaceStorage/<hash>/chatSessions/<uuid>.json` |
| Codex | `~/.codex/sessions/**/rollout-*.jsonl` (`CODEX_HOME` honoured, as it was when the tool loaded: the index, the Codex usage and the archive all read that one home) |
| Gemini CLI | `~/.gemini/tmp/<project>/chats/session-*.jsonl` (`GEMINI_CLI_HOME` honoured as the folder that holds `.gemini`, as the CLI does); the project's folder is read from `~/.gemini/projects.json`, else the `.project_root` file in its tmp folder. Read-only: found, searched, listed and deleted, not archived or queued ([Gemini CLI chats](docs/guide-find-delete.md#gemini-cli-chats)) |
| Antigravity CLI | `~/.gemini/antigravity-cli/brain/<uuid>/.system_generated/logs/transcript.jsonl` (`GEMINI_CLI_HOME` honoured by Cyberdeck's reads, as the folder that holds `.gemini`); title and folder from `conversation_summaries.db` (read through the system's SQLite, from a copy), else the first prompt and `cache/last_conversations.json`. Found, searched and listed, queued into (a run is `agy -p ... --conversation <id>`, held while another agy has the chat open) and deleted by `chatrm` (its files go to the bin, then agy is asked to drop its entry); never archived ([Antigravity chats](docs/guide-find-delete.md#antigravity-chats)) |
| Antigravity (VS Code sidebar) | `~/.gemini/antigravity/brain/<uuid>/.system_generated/logs/transcript.jsonl`, the same layout and the same `conversation_summaries.db` reading as the CLI's; read like the CLI's, queued into through the sidebar's hub while it runs; deleted like the CLI's, the hub or `agy --app_data_dir=antigravity` asked to drop the entry ([Antigravity chats](docs/guide-find-delete.md#antigravity-chats)) |
| Copilot CLI | `~/.copilot/session-state/<uuid>/events.jsonl` (`COPILOT_HOME` honoured), with the title and folder from `workspace.yaml` beside it. Read only: found, listed, shown live and queued into (a run is `copilot --resume=<id>`, held while the chat is open in the CLI); not deleted or archived here ([Copilot CLI chats](docs/guide-find-delete.md#copilot-cli-chats)) |
| the CLIs | `claude` / `codex` on PATH, else the copy bundled in the VS Code extension; `CHATQ_CLAUDE` / `CHATQ_CODEX` override. PATH wins even when the copy there is older than the extension's - an npm install left behind, say - so `chatinstall` and `chatproviders` name the one picked, its version and where it came from, and warn when a PATH one is older than the extension's |
| running chats (overlay) | `~/.claude/sessions/<pid>.json`, the list Claude Code keeps of what runs; the `<pid>.<hash>.key` beside each is never opened. On Windows also the `inuse.<pid>.lock` in a Copilot CLI chat's folder; `~/.codex/thread-writer-locks/<id>.lock`, for its name, and whether the thread's rollout is held open; `presence/<id>.lock` in each Antigravity store. For the pickup log alone, VS Code's `workspaceStorage/<hash>/GitHub.copilot-chat/transcripts/` and `chatSessions/`. All read only |
| usage (overlay) | Claude's usage endpoint, with the login in `~/.claude/.credentials.json` (the keychain on macOS); the `cachedUsageUtilization` block of `~/.claude.json` as the fallback. Copilot's through `gh api copilot_internal/user` - `gh` with its own login (`CHATQ_GH` names another `gh`) |
| why a VS Code window went (overlay, Windows) | VS Code's own `main.log` in `%APPDATA%/Code/logs/<session>/` and `Code - Insiders`', read only - out of memory, a crash, or neither |

`<Code user>` is `%APPDATA%/Code/User` on Windows, `~/Library/Application
Support/Code/User` on macOS.

Everything it writes is in `data/` beside the script — the index
(`chat-index.csv`: a few seconds to build, a file re-read only
when its size or date changes; `chatindex -Force` rebuilds), tombstones,
the archive, the queue (each job a `queue/<id>.json` and its prompt as
`queue/#<n> <title>.md`) and its logs, the board, `config.json`,
auto-continue's `auto-continue.json` and the markers in `auto/` that it
and the reset ask share, the
overlay's `overlay.json` and `overlay-state.json`, and the console's
`console-state.json` and the files waiting to go in `console/draft/`, and
the extension's `reload-request` and `open-request` (and `signal.lock`,
held while either is written), the notes of each VS Code window's chats
at work in `host-work/`, the running job's
`run-states/` (a file for each job that has run, and `run-state`, the last
write, for older windows - not the long commands' `runs/`, which `chatruns`
lists) and the windows' answers to them in `run-ack/`, the reloads a
window asks about in `reload-pending/` and the overlay's answers in
`reload-answer/`, the Claude tabs each window has open in `open-tabs/`, the VS Code tasks
each runs or has queued, or that ended and are not read yet, in `tasks/`,
the chats a window's idle process was ended for in
`idle-ended.json`, the watcher's records in `native/`, and the installer's
`download/` while it unpacks. No scheduled task. Outside the folder it writes the one line in
`$PROFILE` and adds the plugin `chatq-ask` to Claude Code (on by default;
`chatnotify -Ask off` takes it out), and only what you choose besides:
**Apply** on the Settings window's **Check** page writes the Windows values you ticked (registry
values, user environment variables, services, the update policy),
**Import** writes into Claude's and VS Code's settings, you can agree to
`claudeCode.preferredLocation` in your user settings, and a chat history
backup goes to the folder you pick.

## How it compares

As of December 2026 — corrections welcome.

| | queues during a limit | picks by title | several chats in turn | phone alerts | waits out a 529 | find & delete | Windows |
|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| **this** | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Claude Code's own auto-continue | the open terminal session, reset within 24 h; a VS Code panel not seen doing it (2.1.283) | – | – | with Remote Control | opt-in (`CLAUDE_CODE_RETRY_WATCHDOG`) | delete, in the VS Code panel | ✓ |
| [claude-code-queue](https://github.com/JCSnap/claude-code-queue) | ✓ | by id | ✓ | – | – | – | ? |
| [claude-auto-resume](https://github.com/terryso/claude-auto-resume) | the last task, with `-c` | – | – | – | – | – | ✓ |
| `codex queue` (official) | – | exact name or id | – | – | – | – | ✓ |
| [claude-chats-delete](https://github.com/ataleckij/claude-chats-delete) | – | – | – | – | – | ✓ | – |
| [ClaudeSessionManager](https://github.com/rudycodes2812/ClaudeSessionManager) | – | – | – | – | – | ✓ | ✓ |

## Things to know

- **API keys:** `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `OPENAI_API_KEY` and
  `CODEX_API_KEY` are kept out of the runs, so they use your subscription.
- **Accounts:** a job queued from a shell with `CLAUDE_CONFIG_DIR` or
  `CODEX_HOME` set runs, and is limited, in that account. Changing
  `CODEX_HOME` in a shell after the tool loaded changes only the jobs queued
  from it: the chats listed, their usage and their archive stay on the home
  it loaded with - load it again to move them.
- **A limit on one model** (an Opus-only weekly limit) holds up no other model.
- **Plan mode:** a chat last in plan mode only produces a plan; `-Mode auto` lets
  it act.
- **Hooks:** your hooks, guards and `settings.json` allowlist apply to the runs,
  exactly as in the panel.
- **StrictMode** in your profile is fine; the commands turn it off for
  themselves only.
- **A shell's start:** the profile line loads only a stand-in for each
  command, the aliases and the keys, and the rest of the tool the first
  time you run a command or press Tab or Enter on its line. A queued job
  with no watcher, the phone's listening or the overlay to start is left to
  `chatq-cli`, which the shell starts and does not wait for. Until then `Get-Help` says the tool loads on first
  use, and on a parameter's name Ctrl+Space's menu - and Tab too, with
  `$ChatNoKeyBindings` set - offers only the common parameters.
- **Files held open:** transcripts are read `FileShare.ReadWrite | Delete`, since
  Codex holds every rollout open for the life of its window.

## Uninstall

```powershell
chatuninstall        # drop the profile line, stop the watcher and the overlay, keep the folder
chatuninstall -All   # and delete the folder - not while the archive, the history backup or an import backup holds a chat
chatuninstall -All -Force   # also deletes data/archive/, data/backups/history/ and the import backups
```

In VS Code, **Chat Manager: Uninstall everything...** is `chatuninstall -All`
plus the extension in one step, with the same refusals: a folder that is still
there afterwards stops it and the extension stays. Uninstalling the extension
in the Extensions view runs a plain `chatuninstall` at VS Code's next start and
keeps the folder. `chatuninstall` from a terminal warns while the extension is
still installed, since its next window would put the scripts back (`-All`) and
start the overlay. On Windows it drops the line from both Windows PowerShell's
and PowerShell 7's profile, whichever one you run it in.

With [`-Ask on`](docs/guide-alerts.md#answer-claudes-questions-from-the-phone), `chatuninstall
-All` removes the Claude Code plugin `chatq-ask` first - it runs a file in
the tool folder from every chat - and deletes nothing if it cannot: run
`chatnotify -Ask off`, then again. With `-Manual`, take the hook out of your
Claude settings first; it stops until you have. The token saver's hook is in
the same plugin, so with the saver on `-All` removes it too and its words name
the plugin, not the question hook; if the plugin cannot be removed, nothing is
deleted, and **Token saver > Off**, at the top of **Maintenance > Setup view**
in the overlay's Settings window, is the way to take the saver out first.

## Requirements

- Windows PowerShell 5.1 or PowerShell 7 on Windows, PowerShell 7 on a Mac.
  Windows and Mac only for now, not Linux; Macs are untested by hand.
- The commands need `chatq-cli`, the queue `chatqd` and the panel
  `chatq-overlay`; the VS Code extension carries them and the one-line
  installer downloads them. The panel needs Windows 10 or 11 on x64, or
  macOS 11 or later. It draws the console and the Settings window itself (no
  Settings window on a Mac). Without the exe there is no console, and
  `chatnotify -?` lists the phone settings as switches.
- Claude Code 2.1.259 or later for the queue (`--permission-prompts none`).

## Code signing policy

The programs are not signed, so Windows Smart App Control, where it is on, can
block them, and there is no fallback. Each release has a `SHA256SUMS` file to check the download against, and
[the build workflow](.github/workflows/build.yml) builds the programs from this
repo's source in public. What the tool sends, and where, is under
[Privacy](#privacy).

## Licence

MIT ([LICENSE](LICENSE)), for all the code here.

The Windows exe as released, `chatq-overlay.exe` and, the same file,
`chatqd.exe`, is under GPL-3.0, as it is made with
[Slint](https://slint.dev) under that licence: the native watcher on Windows
too. Its source is this repo at the release's tag. The licences of its parts are
in `THIRD-PARTY-NOTICES.html` beside it.
