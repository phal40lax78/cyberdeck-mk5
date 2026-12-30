# Find and delete

Part of the [README](../README.md#find-and-delete).

Claude Code, Copilot Chat, Codex, Gemini CLI and Antigravity's CLI keep every chat on disk, and none offers a
per-chat delete: `claude project purge` works a whole project at a time, and
archiving in VS Code only hides a chat. `chatrm` deletes one chat, whichever
tool wrote it.

Type any part of a title — no quotes, no id, no exact spelling — then press Tab:

![The prompt reading "chatrm upload", with the Tab key drawn under it, beside the chat panel's session list, which holds a chat named "Flaky upload test"](demo-1-type.svg)

Tab fills in the whole argument, quoted for you, with the chat's age and which
match it is: `(1d)` since it was last touched, `#1/1` the only chat that matched.
Then Enter:

![The same prompt, now reading "chatrm 'Flaky upload test' (1d) #1/1", with the Enter key drawn under it](demo-2-tab.svg)

![The chat reported deleted, followed by a note that the session list is cached and needs a window reload, while the panel still lists the chat](demo-3-deleted.svg)

The panel still lists it until the window reloads — VS Code caches the session
list (**Ctrl+Shift+P → Developer: Reload Window**, or the
[extension](guide-vscode.md#chats-open-in-vs-code-and-the-extension) offers a button). A tab
the chat had open closes at once, with the extension
([A deleted chat's tab](#a-deleted-chats-tab)). After the reload it is gone
from the list too:

![The panel's session list after a window reload, no longer listing the deleted chat](demo-4-reloaded.svg)

## Tab

Tab fills in the **whole argument**, not the word under the cursor — for
`chatrm`, `chatarchive`, `chatfind` and `chatq` alike:

```
chatrm gitign<Tab>     chatrm 'Gitignore file' (21d) #1/2
(down)                 chatrm 'Gitignore rules' (5d) #2/2
```

Tab/down for the next match, Shift+Tab/up for the previous, Enter runs it,
Ctrl+Space opens the full list. Hex matches ids. Subagent chats are left out
unless `-All`, and `chatq` is never offered a Copilot chat. Opt out with
`$ChatNoKeyBindings = $true` before the dot-source.

## Deleting a chat

Titles match on **substring**, so part of a title is a search, not a choice —
`chatrm Haiku` matches *Haiku ChatGPT Opus Astra*. So a fragment never deletes
on its own:

- **Part of a title:** Enter fills the match in, the way Tab would, and has to be
  pressed again on the full title. Where no key handler reaches — a script,
  `-NoProfile`, no VT — it asks first: `delete? y / Enter = yes`
  with VT, and with no VT, redirected input or `-NonInteractive` a `(y/N)`
  that anything but `y` or `yes` answers with no.
- **A whole title** deletes. Typing all of it is the decision.
- **A whole id** deletes. It names one chat; a Claude transcript of it in two
  project folders goes from both.
- **Part of an id** (6 or more characters) deletes when one chat holds it. When
  several do, from any provider, they are walked as a title's matches are, and
  one or none is taken. If a file that the part matches cannot be read just
  then, it is named and the part takes nothing: type a whole id.
- **`-Force`** skips all of the above, and takes every chat that part of an id
  matches that it can read.

Esc backs out. Two chats sharing a title and an age are the one case where the
line adds the project and size, since nothing else tells them apart. With no VT
it falls back to a numbered list and a typed y/N.

A deleted chat goes to the **Recycle Bin** (the Trash on a Mac, untested by
hand on a Mac), from `chatrm`, the panel and the boards alike, or it is kept
with the reason: no delete is permanent. To have it back, open the bin, select
the chat's `<id>.jsonl` and the folders and files deleted with it, and choose
Restore. A chat on a drive whose bin is turned off or that has none, such as a
network drive, or a file too large or too deep for the bin, keeps the whole
chat.

The chat's own entries also leave the AI's prompt history and session index;
every other line stays as it was. What is taken out is kept nowhere, so
restoring from the bin does not bring those lines back. A file that would not
move stays on disk and is named, and the chat is reported `deleted in part`,
exit 1.

`chatrm` removes the transcript and everything it leaves behind — for Claude the sidecar folder (subagents, tool results),
`file-history`, `session-env`, `tasks`, `debug`, the security, telemetry and todo
files, a background job's folder, and its plan file when no other chat in the
project shares it; for Copilot `chatEditingSessions`. The inventory follows
[claude-chats-delete](https://github.com/ataleckij/claude-chats-delete)'s. The
leftovers go only once the transcript is really gone: a chat whose transcript
another process holds open is kept whole, `held open by another process`. A
Mac does not hold a file against this, so there the window goes on writing to
the file in the Trash.

A Codex chat goes with every rollout of its thread and the threads it spawned.
It is kept while a fork or a side chat needs its history (`delete the fork
first`), while any rollout cannot be read or there is a link under `sessions`,
and while it was written to in the last minute.

A chat with a prompt queued for it by `chatq` is kept, and the job named;
`-DropJobs` drops the jobs, once the chat is really gone.

## Scope

Titles match chats of the directory you are standing in — Claude by its project
slug, Codex, Gemini CLI and Antigravity by the whole folder the chat ran in, Copilot by the
folder name — so a sibling repo never answers for this one, not even `D:\b\app`
for `D:\a\app` with Codex. `-AllProjects` widens it. Ids skip scoping: a whole id is one chat.

## The chat index

Searches and Tab read `data/chat-index.csv`. `chatfind`, `chatindex` and
`chatrm` bring it up to date first, reading again only the chats whose file
changed. `chatq-cli` reads all of them, VS Code Copilot's and Antigravity's
included. A VS Code Copilot session saved as `.jsonl` is not listed.

## Gemini CLI chats

Gemini CLI's chats (`~/.gemini/tmp/<project>/chats/session-*.jsonl`, from its
v0.39 on) are found by `chatfind`, listed by `chatproviders` and `chatdigest`,
and deleted by `chatrm`, with `-Provider gemini` to narrow any of them. A
chat's title is the summary Gemini CLI wrote for it, else its first message;
its folder is the project's, read from `~/.gemini/projects.json` or the
`.project_root` file in its tmp folder. `GEMINI_CLI_HOME` is the folder that
holds `.gemini`, as it is for the CLI. Only the files at the top of `chats/`
count: a subagent's, a half-written one and the older `.json` sessions are
left out, as is a project folder named by a hash, which has no path to
show (it is listed with `-AllProjects`, under the group `gemini`).

It is read-only so far. `chatrm` deletes the file with its subagents' files,
logs and tool outputs, its index row and its lines in `logs.json`, and leaves
checkpoints and `shell_history`. `chatarchive` keeps the chat and says so;
`chatq` cannot queue a prompt into one, and the overlay does not show it.
Gemini CLI holds no lock on a chat, so one written to in the last minute is
kept: delete it once its turn ends.

## Antigravity chats

The chats of Antigravity's CLI, `agy` (`~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript.jsonl`),
and of its VS Code sidebar (below) are found by `chatfind`, listed by `chatproviders` and `chatdigest`, with
`-Provider antigravity` to narrow any of them. `chatrm` deletes one, and
`chatarchive` keeps one (an Antigravity chat is never archived). Its files
(the `brain\<id>` folder, `conversations\<id>.*` and
`annotations\<id>.pbtxt`) go to the bin first. Then agy, or the sidebar's hub,
is asked to drop its own entry (`agy conversations clean --yes <id>`); that
delete of its database is for good, but by then the database is in the bin.
Where it cannot, the chat is still deleted and Cyberdeck says agy or the
sidebar may still list it. It keeps the chat, with its reason, where agy has
it open (`open in agy - close it there first`), where it cannot tell whether
agy does, and where the folder is not exactly the one agy lays out
(`brain\<id>` with a GUID name, beside a `conversations` folder). A chat with
a prompt queued for it is kept as any chat is (`-DropJobs`). A
chat's title is the one agy gave it, else its first prompt (a `--mode plan` chat's `/plan ` is left off);
its folder is the first one `conversation_summaries.db` names, else the one
`cache/last_conversations.json` says it was last in. That db is read through
the system's own SQLite (`winsqlite3.dll` on Windows,
`libsqlite3.dylib` on a Mac), from a copy under `data/` that is deleted at
once, so agy's file is never opened; with no folder found the chat is listed
under the group `antigravity` (shown with `-AllProjects`), and a chat the db
marks killed is left out. `GEMINI_CLI_HOME` moves Cyberdeck's reads, as it does
for Gemini CLI; `agy` itself ignores it. Two stores are read, the same
way, and a chat is told apart by the folder it lives in: the CLI's
(`~/.gemini/antigravity-cli/`) and the VS Code sidebar's
(`~/.gemini/antigravity/`, the hub the extension runs). Both are found by
`chatfind`, listed by `chatproviders`, read through their own
`conversation_summaries.db`, queued into and deleted. New chats are always
made in the CLI's store.

**Queueing into one.** `chatq <title|id> -Prompt <text>` queues into an Antigravity
CLI chat as into a Claude or Codex one. The watcher runs `agy -p <prompt>
--output-format stream-json --conversation <id>` in the chat's folder:

- **Which agy:** `CHATQ_ANTIGRAVITY`, else `~/.gemini/bin/agy.exe` - never
  one on PATH, nor the VS Code extension's copy, which keeps the sidebar's
  store. `chatinstall` and `chatproviders` name it.
- **A sidebar chat.** While the sidebar's hub runs, a job for one of its
  chats is not given to `agy`: a CLI turn into such a chat reaches the disk
  but never the open sidebar, which keeps showing its cached copy. Cyberdeck
  sends the prompt through the hub's own local API (a helper,
  [hubcli::hub_run](../native/crates/chatqd/src/hubcli.rs), that the watcher
  starts in agy's place) and follows
  the turn there, so the sidebar shows it as it happens. No `agy` is needed
  for this, and the chat can stay open in the sidebar; a turn you are running
  there takes the prompt between two of its steps, but for a `/command`,
  which waits it out. The hub keeps the chat's own model: a job with a
  mode other than `default`, a `-Model` or an effort is refused, "the
  Antigravity sidebar runs this chat - chatq sends it no mode, model or
  effort". Cancelling the job stops the sidebar's turn too, but only once the
  prompt was sent, and never a turn of yours that it was sent into or still
  waits out. With no hub running, the job is the CLI's
  `agy -p ... --app_data_dir=antigravity`, after the presence lock as for any
  chat.
- **Mode:** `default` passes no `--mode`, so your own agy preset decides;
  `plan` and `acceptEdits` pass `--mode plan` and `--mode accept-edits`.
  `bypassPermissions` and a Codex sandbox are refused. `-Model` passes
  `--model`.
- **Sign-in:** `GEMINI_API_KEY` and `GOOGLE_API_KEY` are cleared for the
  run, so it is agy's own login that runs, not a key the watcher's shell
  happened to have.
- **The prompt** rides on the command line (agy reads none on stdin): one
  past about 32,000 characters fails "prompt too long for one Windows
  command line". Windows only for now.
- **The outcome** is agy's `result` event: `SUCCESS` with exit 0 is done,
  unless agy refused an action itself (a write outside the folders it may
  touch): then the job needs input, "denied Edit" in agy's own word for
  the action, as a Claude run's denial does.
  Anything else fails with the result's `error`, else agy's `AGY_ERROR`
  line, else its first stderr line; a `--print-timeout` reads "timed out";
  a dropped connection is retried as a network failure. agy's limit and
  sign-in texts have not been seen yet, so no run is read as limited or
  signed out, and no probe turn is asked before one.
- **Never a chat agy has open.** agy lets a second process write into a
  chat beside the first. So before each run Cyberdeck tries to open the
  chat's `presence/<id>.lock`, which any agy holding the chat keeps open
  with no sharing. While that fails, the job waits (`open in another
  Antigravity session - close it there`), as told in [A queued run takes the tab's place](guide-vscode.md#a-queued-run-takes-the-tabs-place).
  A sidebar chat whose hub runs is the exception: the hub holds its lock
  while the chat is open, and the job goes in through the hub.
- **What it did:** the console's **Log** and the job's VS Code watch tab
  show the run as it goes: its start (`session <id> · <folder> ·
  Antigravity`), each reply, each tool with its command or file (a failed
  one with agy's error), and the end (`SUCCESS · 3 turns`, after
  `timed out`, the error, or what agy refused). Its run-start line names
  the chat's model, as a Codex one does.

**A new chat.** `chatq -New <folder> -Provider antigravity -Prompt <text>`
queues a prompt for an agy chat that does not exist yet. Its first run is
`agy -p` with no `--conversation`: agy makes the chat and names it in its
first line, and the job takes that id at once, so a run cut short later
is resumed into the chat it made, never started twice. The queued line
says so (`its first run makes the chat; agy --conversation <id> opens it
once chatq has the id`). As for a Claude one: the editor without
`-Prompt`, `-Mode` (`default`, `plan`, `acceptEdits`), `-Model`, `-At` /
`-In`, `-First`, `-Attach`, `-Paste`. Not `-Worktree`, which is Claude's
alone, and not one `-New` for two providers. The console's and the
phone's **+ New chat** stay Claude's.

**Usage and its limit.** The overlay asks `agy usage --json` for the
week's figure: no model turn, no chat, about 5 seconds. It shows as
`Antigravity week 10%` among the usage lines, and as a gauge with an `Ag`
mark while an Antigravity chat is open or its week was spent within the
last 5 hours, in the sidebar too ([the overlay](guide-overlay.md#the-overlay)). A
queued Antigravity job waits while that week is used up: `chatqlist` and
the board read `Antigravity limited until Thu 18:00 (weekly)`, and it goes
a minute after the reset. The [usage reserve](guide-queue.md#a-usage-reserve) holds it
too, on the `week` share. This needs the overlay running and its figure
under 30 minutes old: with the overlay closed nothing is held, and a run
that hits agy's limit fails with agy's own words. agy's limit,
sign-in and 429 texts have not been seen yet, so a run that ends that way
is not read as limited.

**Deleting a sidebar chat.** As for a CLI chat, its files go to the bin
first. While the hub runs, `chatrm` then asks it to drop its entry
(`DeleteCascadeTrajectory`); with no hub it runs
`agy --app_data_dir=antigravity conversations clean --yes <id>`. If neither
can, the chat is deleted all the same and the sidebar may still list it. A
chat open in the sidebar holds its lock, so it is kept as any open chat is.

**Not yet:** the overlay's delete chip for an Antigravity chat; and
Antigravity in `chatqlist`'s, the phone's and the alerts' usage line (the
overlay's gauge and the block only). The phone lists no Antigravity chat to
open; a queued Antigravity job shows in its queue.

## Copilot CLI chats

The chats of GitHub's Copilot CLI (`~/.copilot/session-state/<id>/events.jsonl`,
or under `COPILOT_HOME`) are found by `chatfind` and listed by `chatproviders`
and `chatdigest`, with `-Provider copilotcli` to narrow any of them;
`-Provider copilot` is VS Code's Copilot Chat, another store. A chat's title
is the name Copilot gave it, else its first prompt, and its folder the one in
the chat's `workspace.yaml`. Cyberdeck writes nothing in that store, so `chatrm`
and `chatarchive` keep such a chat and say `delete it in Copilot CLI with
/session delete`.

**On the overlay** (Windows) a chat open in the CLI is a row of its own: working,
waiting for you with what it asks, or idle. Its card shows the talk, a click
shows its terminal, and the message box queues a prompt into it. A chat you
closed leaves the list. A Copilot chat VS Code runs in its agent host is kept
in the same store and is a row too, with no terminal to show; delete it in VS
Code.

**Queueing into one.** `chatq <title|id> -Prompt <text>` runs `copilot
--resume=<id>` in the chat's folder with the prompt on its input:

- **Which copilot:** `CHATQ_COPILOTCLI`, else the first on PATH, past the
  one VS Code puts there, which only offers to install the CLI. `chatinstall`
  and `chatproviders` name it.
- **Mode:** `default` passes nothing; `plan` passes `--plan` and
  `bypassPermissions` passes `--allow-all-tools`. Any other is refused. With
  nobody to ask, Copilot denies what it would have asked for: the job then
  needs input, "denied" and the tool. `-Model` and an effort are passed on.
- **Attached files** are opened to it with `--add-dir`.
- **Never a chat that is open.** While a `copilot` has the chat open the job
  waits (`the chat is open in Copilot CLI`), tries again by itself, and one alert
  says to close it there.
- **A limit** makes its queue wait 15 minutes and try again, then 30, 60, 120
  and every 240 minutes while the limit is still on: Copilot does not say when
  it resets, and each try adds a turn to the chat. The limit alert comes once,
  at the first. **A lapsed sign-in** is tried every 15 minutes: sign in with
  `copilot`, then `/login`. Only a stand-in for GitHub's server has been seen
  to answer either way.

**A new chat:** `chatq -New <folder> -Provider copilotcli -Prompt <text>`, as
for Claude. The id is chosen when you queue, and `copilot --resume=<id>` opens
the chat after its first run.

**Not yet:** a usage gauge, auto-continue, a worktree, `-WhenSpare`, the
checkpoint before a limit, and Allow from the phone.

## Ghosts

A chat still listed in the panel is one the window is tracking, and the window
writes it back as an empty stub when it reloads. A `FileSystemWatcher` takes that
stub back the moment it lands, and `data/rewritten.txt` remembers the delete for
shells that were not open at the time, for 7 days. Either only removes a file
still a stub, so resuming that chat for real keeps it. Archived chats are
filtered out of that list and never tracked, so they stay deleted first time.
`chatclean` sweeps whatever slips past, in a checkbox list (space toggles, `a`
selects all) so the ghosts go in one pass; `-Force` skips the list and
deletes every ghost found.

## A deleted chat's tab

A Claude chat open in a VS Code tab kept that tab after `chatrm`, on a
chat no longer on disk. So before a Claude chat goes - by `chatrm`,
`chatclean` or the overlay's delete - Cyberdeck reads every window's
`data/open-tabs/` file and names, in its reload request, each window that
has the chat as a tab. That window closes it, whatever its folder and
even when it is the tab in front, and its reload offer reads *Deleted "Old
chat" and closed its tab. Reload to refresh the chat list?* The reload is
still asked for: Claude Code's chat list is cached.

A tab is known only by its label, so the window closes one only when it
is sure, right before the close: one Claude tab there has that label, no
other chat of the folder would carry it, and the chat is not working or
waiting on you - `chatrm` does not ask that itself. Anything less sure
leaves the tab, and one notice names the chats whose tabs were left:
close them yourself.

**A label two chats share** is asked. When no window's file lists the chat
but a window's file lists its label, the delete asks that window to reveal
the chat's own panel and close the tab that comes forward. It waits up to
4 s, and only in this case. A chat that is working is never closed. If the
window cannot be sure, the delete still goes ahead and says so: its tab in
that window may still be open, close it there.

Left without a word:

- a tab the window's file never listed and whose label it does not list
  either - an untitled one, or a chat older than its folder's newest
  200 ([Tabs with no process](guide-vscode.md#chats-open-in-vs-code-and-the-extension));
- every tab, when the window only sees the request as it starts, or over
  2 minutes after it was written;
- a chat in the side bar, and Codex and Copilot tabs.

`chatarchive` closes nothing: it refuses a chat open in a window.

## Reloading safely

A reload restarts every extension in the window, so one taken mid-answer loses
that answer — and every workflow and background agent that chat started dies
with it. While a VS Code window is up, every delete ends by waiting for a safe
moment — nothing in the project's chats written for a minute — and then says
`all project chat is idle - safe to reload now`. The wait blocks the shell;
Ctrl+C stops it, and `-NoWait` only says whether now is safe and returns. The window's Reload offer says the same (see
[the extension](guide-vscode.md#chats-open-in-vs-code-and-the-extension)).
Showing a queued run's chat fresh is no reload: the chat opens in an editor
tab of its own, and nothing else in the window restarts. It still acts
without asking only on the same judgement.

What counts as a chat still working, in this project:
- **Claude says so.** `claude agents --json` lists every chat open in a window as
  `busy` or `waiting` (a permission prompt).
- **Work sent to the background.** The turn that starts a workflow or a
  background agent ends at once, so the chat can read as finished while the
  work goes on. Its transcript is searched for a start with no
  `<task-notification>` after it. Not every end sends one, so three more
  count as ends: a `TaskStop` of that task; for a workflow, its run record
  in `workflows/` beside the transcript, which Claude Code writes as the run
  ends - through Claude Code 2.1.283 an interrupt of the turn that started
  it killed it silently, while 2.1.291 lets it run on to its report; for an
  agent, its own transcript ending its turn. Only starts since the chat's
  process began count, because anything older died with an earlier process.
  A background shell does not count: it may be a server that never stops.
- **The transcript itself**, for Codex and for chats Claude does not list.
  A turn written in the last minute counts - by the time the record
  carries, not the file's date: a window reloading, or a chat's process
  starting or ending, writes records with no turn in them (its cost, its
  mode) to every chat it had open, which read as work for a minute after
  a delete. So does an unanswered `tool_use`, because a chat parked on a
  permission prompt writes nothing.

The extension asks the same of one window's chats, wherever their folders,
right before it reloads the window, for a queued run or for a new version
of itself ([When Cyberdeck itself
updates](guide-vscode.md#chats-open-in-vs-code-and-the-extension)).

## A digest of the day

```powershell
chatdigest                  # the chats that moved in the last day
chatdigest -Since 12h       # or 90m, or a time like 09:00
```

The chats that did anything since then, newest first: their project,
whether each is working, waits on you or is idle, the last prompt typed
and what the queue's jobs for it did (from `data/logs/jobs.log`). One
screen, eight chats; a count says how many more there were.
`-AllProjects` and `-Provider` work as `chatfind`'s do
([digest::digest](../native/overlay/cli/src/cmd/digest.rs)).
