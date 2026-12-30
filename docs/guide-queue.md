# Queue prompts for when the limit resets

Part of the [README](../README.md#queue-prompts-for-when-the-limit-resets).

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

## Long prompts, files and screenshots

- **Long text, quotes, anything:** leave `-Prompt` off. An editor tab opens on
  the prompt file; paste anything into it — quotes, newlines, `$`, Hangul — then
  save and close it. `chatq <n>` reopens it, and edits count until it sends.
- **Files:** `-Attach a.png, spec.pdf, notes.txt`, with commas — after a space
  the next name would be read as part of the title — or `-Attach .\shots\*.png`.
  They are copied into the job (`data/queue/<id>/`) at once, so the originals
  can move or change; one missing or locked queues nothing.
- **The clipboard:** `-Paste` takes what is on it now — a screenshot, files
  copied in Explorer, or text, which becomes the prompt or goes under the one
  given. Windows only.
- **In the editor tab,** Ctrl+V pastes a screenshot into the prompt. VS Code
  saves it beside the prompt file, in `data/queue/`, and Cyberdeck moves it into the
  job. A link to any other file is left as it is: it names that file where it
  is, for the chat to open — or change — there, not a copy of it. A screenshot
  pasted into a tab you then cancelled has no job to go to: the watcher removes
  it once it is a day old and no prompt links to it — never sooner, since
  another shell's tab may be taking one at that moment.
- **Forgot one?** `chatq <n> -Attach shot.png` (or `-Paste`) adds to job *n*
  while it waits.

| | images (png, jpg, gif, webp) | other files |
|---|---|---|
| Claude | named under the prompt; Claude Code opens each with its Read tool and sees the picture | named under the prompt; it reads text, code and PDF |
| Codex | attached with `-i`, as if pasted into the chat | named under the prompt |

What goes under the prompt reads `Attached files - read each one:`, then the
paths. A "continue" sends none — they went with the prompt. `chatqlist` counts
them (`+2 files`); delete one from the job's folder to drop it, and `chatqrm`
removes them with the job. Over 10 files or 20 MB draws a warning: each one
costs context, and usage.

## A new chat

`-New` queues the prompt for a Claude chat that does not exist yet, in that
folder — `.` for the one you are in; a relative one is taken from where
PowerShell is:

```
PS> chatq -New . 'Release notes' -Prompt 'Draft the release notes from CHANGELOG.md'
  -> a new chat 'Release notes'  claude
     default (as a new chat starts) · D:\src\parser
     anything that would ask is denied unattended - -Mode auto or acceptEdits lets it edit
  queued #4  sends 13:01 (five_hour limit resets 13:00)
     its first run makes the chat; then chatq 3f9c2a1b writes to it, and claude --resume 3f9c2a1b-... opens it in a terminal
```

With permissions from the phone on and ready, that line reads "anything
that would ask goes to your phone" instead; on but not ready, it says
"is denied unattended" and why.

The name is optional: without it the prompt's first line names the chat.
Everything else is as for any chat — the editor without `-Prompt`,
`-Paste`, `-Attach`, `-Mode`, `-Model`, `-At` / `-In`, `-First`, `-WhatIf`.
Not with `-Continue`, which has nothing to continue, and never a Codex
chat. The first run is `claude -p --session-id <id> --name <name>`, so the
id is known from the start; VS Code's chat list does not show a chat
started that way, which is why Cyberdeck names the id to reach it by. The
console's **+ New chat** and the phone's do the same.

`-Provider antigravity` makes it an Antigravity CLI chat instead
([a new one](guide-find-delete.md#antigravity-chats)), and `-Provider
copilotcli` a Copilot CLI one ([the same](guide-find-delete.md#copilot-cli-chats)),
from the shell only.

## How it picks the chat

It picks when you queue, not when it sends — you are at the keyboard now and gone
later, so the pick is printed while a wrong one can still be undone
(`chatqrm <n>`).

1. **An id** (hex, at least 6 characters) is that chat.
2. **A title** is matched in this project first — *exact*, then *contains*, then
   *every word in any order* — and in every project only when this one has none.
3. **Nothing matches:** the candidates are this project's chats. It never guesses
   across projects, and standing in no project at all it refuses unless
   `-AllProjects`.
4. **Several candidates:** the newest wins, unless others were active within 5
   hours of it — one limit window — and then the most relevant one does: the
   cosine of character pairs between what you typed (and the prompt) and each
   chat's title and prompts. No model call, Hangul and English alike. The
   runner-up and both scores are printed.

A chat of VS Code's Copilot Chat is found but refused: nothing outside VS Code
can resume one. A [Copilot CLI](guide-find-delete.md#copilot-cli-chats) chat is
taken like any other.

## When it sends

- **The reset time** comes from the record Claude writes into the transcript it
  cut off, or from Codex's rate-limit snapshot.
- **A probe goes first:** a throwaway `ok` that saves no session, asked with the
  model the run will use. Sending the real prompt while still limited would
  plant it, and an error after it, in your chat. Codex's is asked at low
  effort, whatever `config.toml` sets - and only after the account's own
  figures, asked of `codex app-server` with no turn, leave it unclear: a
  window still full, or a limit the server says is reached, waits with no
  turn spent, and the watcher's log says `no turn spent`. Room left is
  never taken as a yes on its own: an overload, a refused login or one
  model's own limit shows only in a turn.
- **In queue order** — oldest first, `-First` starts next. Jobs of different
  chats go side by side, with no limit on how many, even in one folder. Many
  at once use a limit up faster, and two runs in one repo can meet over git's
  lock or the same files: `"parallel": N` at the top of `data/config.json`
  lets at most N go at once, and `"parallel": 1` one at a time. Two jobs for
  one chat go one after the other.
  A continue - `-Continue`, the console's **Continue**, the reset ask,
  the phone, [auto-continue](#auto-continue) - goes ahead of the prompts
  waiting: it only picks up work the limit cut off, so it never waits
  behind prompts queued for other chats. Several go in the order they
  were queued, and a job put first still goes ahead of them.
  A Claude job never waits behind a Codex limit, nor one account behind another.
  The chats one limit cut off, continued at its reset, go side by side - each
  says `sends 13:01`; past `parallel`, where it is set, or behind a job of the
  same chat, `after #n`.
- **In the permission mode the chat last used**, `-Mode` overriding it for one
  job, and on the chat's own model, `-Model` overriding that. Anything that would
  ask a question is denied, since nobody is there to answer. A Codex chat has
  a sandbox instead of a mode: `-Sandbox` picks one for the job, and `-Mode`
  on a Codex chat - or `-Sandbox` on a Claude one - is refused, nothing
  queued (see [Codex](../README.md#codex)).
- **With the chat's Ultracode and session-only effort.** Claude Code
  keeps Ultracode (workflows on every task), and an effort level set for
  the session only - max always, or a level `/effort` set `(this session
  only)` - in the running process alone, so a run started plain would
  drop them. Cyberdeck reads them from the chat's transcript and starts the
  run with them: Ultracode as `"ultracode": true` in the run's own
  settings, the level as `--effort`. Only on the chat's own model: never
  with `-Model`, never a new chat's first run, never Codex; and no level
  where `CLAUDE_CODE_EFFORT_LEVEL` is set - in the watcher's environment,
  or in the `env` of the user's or the project's settings - which outranks
  `--effort`. Ultracode only where nothing asks before a Workflow: auto or
  bypassPermissions mode, or a `Workflow` (or `Workflow(*)`) allow rule in
  the settings the run loads - the user's `settings.json` in the job's
  config dir, the project's `.claude/settings.json` and
  `.claude/settings.local.json`. Otherwise Claude Code asks before each
  Workflow and nobody can answer a run, so it goes without, and its
  history says why: `Ultracode left off (default mode asks before each
  Workflow)`, or `(the project settings deny Workflow)` for a deny or an
  ask rule, which hold it back in every mode. Plan mode leaves it off
  whatever allows it. The job's history, `watcher.log`, the console
  (`running since 12:04, with Ultracode, at effort max`, the tooltip of
  the running job's sign) and the live
  view say what the run was started with; as it ends, Cyberdeck reads what it
  took from the run's own records - an `ultra_effort_exit` it wrote, the
  effort on its first turn - and puts the job right: its end in the
  history then says `Ultracode not taken`, or `ran at effort high, not
  max`. A level saved as the default needs nothing: it comes back by
  itself.
- **Background work runs in the foreground.** A queued Claude run is
  `claude -p`, and print mode kills a background shell 5 seconds after the
  turn ends (Claude Code 2.1.283): a test suite the run sent to the
  background died unseen. So each run gets, unless the watcher's own
  environment sets it already, `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` - no
  `run_in_background`; the command runs in the turn - `BASH_MAX_TIMEOUT_MS`
  an hour and `BASH_DEFAULT_TIMEOUT_MS` 30 minutes, so a long suite fits,
  and `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS` an hour, how long print mode
  waits for a workflow or agent the run started (10 minutes by default).
  Work print mode stopped waiting for at that hour is cut off, and the
  alert names it: `cut off as the run ended: workflow away-run (run
  wf_8bfbfccc-95e)` - the run id resumes it from its cache.
- **A run has no time limit**, as a chat of your own has none. One that
  makes no progress for 45 minutes sends the `waiting` alert, `quiet for 45
  min, still running`, once each time it goes quiet, and goes on: a long
  command says nothing until it ends, and whether it hangs is yours to
  judge. `chatqcancel <n>` ends one that does. The line Claude Code writes
  every 30 seconds while a tool runs is no progress; a permission request
  open on the phone is no quiet run.
- **A hook's deny is no question.** A call one of your own PreToolUse
  hooks blocked - in the turn, or in an agent of a workflow it started -
  waits on nobody: the turn reads the hook's words and goes on. The run
  ends `done`, its alert saying `a hook blocked Workflow, Bash(...)`;
  only a permission rule's deny still makes it `needs input`. That holds
  for a hook that exits 2 and for one that answers JSON
  `permissionDecision: "deny"` too.
- <a id="into-a-chat-at-work"></a>**Into a chat at work.** A prompt for a
  Claude chat that is open in VS Code or a terminal, and busy with a turn, an
  agent or a background command, goes into the open chat at once. The chat
  reads it between two of its steps, as a message from another session, and
  does it in its own window: a permission it needs is asked there. The job
  runs until that turn ends, which includes what the chat was doing already,
  and its history says `sent into the open chat`. A small Haiku run passes
  the prompt on, for well under a cent.
  - **These wait for the chat instead,** as the next point says: a continue; a
    job with a mode, model or effort of its own; a `/command`; a prompt that
    names `CLAUDE.md`, `.claude` or `settings.json`, which a chat will not
    change for another session; a chat on Haiku, which often leaves such a
    message undone; a chat that bypasses permissions; one that
    waits for your answer; and one open twice, or with the name of another
    open chat. Antigravity, Codex and Copilot CLI chats have [their own
    rules](#into-another-chat-at-work).
  - **A prompt that did not get in** goes back to waiting, once: the history
    says why. One that may have got in is never sent again: the job is `needs
    input`, or `failed` where the chat was closed or stopped in the turn.
  - **The chat may still say no,** as it knows the prompt came through another
    session. The job is `done` all the same: its reply says what it did. A
    "yes" to something the chat asked in its text is the likeliest to be
    refused, as Claude Code tells a chat that such a message is never your
    consent. The `done` alert says so; type the yes in the chat itself.
  - **Cancelling** the job stops the watching. The chat has the prompt and
    goes on: stop it there.
  - With `parallel` set to 1, other jobs wait until that turn ends.
- <a id="into-another-chat-at-work"></a>**Into an open Antigravity, Codex or
  Copilot CLI chat.** The chat does the prompt in its own window. The job runs
  until that is done, and its history says `sent into the open chat`.
  Cancelling the job leaves the chat to finish.

  | The chat | at work | at rest |
  |---|---|---|
  | Antigravity, sidebar or terminal | before its next reply | at once |
  | Codex, sidebar or terminal | after its next command or other tool | not into the window: the job runs beside it, as [above](#into-a-chat-at-work) |
  | Copilot CLI | while a command of its runs, or as the turn ends | on Windows, typed into its input box; on a Mac the job waits until the chat is closed |

  - **Typing into Copilot CLI:** chatq pastes the prompt into the chat's input
    box, reads it back and presses Enter, with no window brought to the front.
    It does so only while the box is empty and nobody has touched the keyboard
    or mouse for two seconds; until then the job waits. If the box shows
    something else after the paste, the prompt is left there unsent and the job
    is `needs input`: look at the chat. A prompt that begins with `/`, `!`, `&`
    or `?` is not typed, as Copilot CLI reads those its own way.
  - **chatq's hook.** Codex, Copilot CLI as its turn ends, and an Antigravity
    chat whose own server cannot be reached take a prompt only from a hook. The
    watcher puts one of chatq's in that program's own hooks file as it starts,
    once you have used the program: `.gemini/config/hooks.json`,
    `.codex/hooks.json` or `.copilot/hooks/chatq-live.json` in your profile.
    The hook runs in every chat of yours there and adds something only to a
    chat a prompt is queued for.
    - **Codex: trust it once.** Start `codex`, type `/hooks` and pick chatq's.
      Codex runs no hook you have not trusted, and chatq does not do that for
      you.
    - **A chat that was open before the hook was there** has to be opened
      again. Until then its prompt waits, and the job's history says that
      chatq's hook does not run in it.
  - **Which programs** is `chatq -LiveIn all`, which it is until you change it,
    `chatq -LiveIn none`, or a list: `chatq -LiveIn antigravity,codex`. The
    hook of one left out is taken out of its file. The Settings window's
    General page has the same as three ticks, **Queued prompts into open
    chats**; what a tick could not do, and Codex's ask to trust the hook, are
    said in the window's bottom line.
  - A Codex turn that only writes its answer runs no tool, so it takes nothing.
    With `parallel` set to 1, other jobs wait until the chat is done.
  - **These still wait** for the turn to end, or for the terminal chat to be
    closed: a continue, while the chat is at work; a `/command`; a job with a
    mode, model or effort of its own; for Codex and Copilot CLI a prompt of
    more than about 9,000 characters (3,000 in Korean), which their hooks cut;
    and a prompt the chat did not take, which is tried once - it is taken back
    when the turn ends first, or after 10 minutes (Copilot CLI: 30) in which
    the chat wrote nothing, as in one long command.
  - **A "yes" may not count in Codex.** A plain piece of work was done every
    time it was tried. A bare "yes" to something the chat asked in its text was
    not always taken as your approval: type that one in the chat.
  - A picture attached for Codex goes in as the file's path.
  - A background command an Antigravity chat starts for the prompt is waited
    for too, 20 minutes at most.
- **Not while the chat's own work is out.** Where the prompt cannot go into
  the open chat, a chat whose own process - a
  VS Code tab, a terminal - still has an agent or a workflow it started
  waits, as a busy chat does: the work would wake the chat and write beside
  the run. So does one with a background command still running under its
  process, but 20 minutes from the command's start at most - a dev server
  never ends. Then the run goes in beside the chat, its tab left open,
  since closing it would end the server; a shell-only wait never counts
  toward the 24-hour give-up. A prompt you send from the phone does not wait
  for a background command at all: it goes in beside the chat at once, and
  waits only for a turn, an agent or a workflow. `chatqlist`, the overlay, the console and the
  phone's board say `waits for a background command (since 14:02)`, in
  the same words everywhere (the console behind its hourglass, as a
  tooltip, the command's name beside it). The job's history says each change of what
  it waits for - the command done and the chat busy with a turn instead
  too. `watcher.log` says why each waiting job waits, `#3 waits: for its
  chat, which is busy`, once until the reason changes and again after a
  **Now**.
- **Needs input:** a denied tool, or plan mode stopping at a plan, parks the job
  and the queue moves on. `chatqrun <n> -Mode acceptEdits` sends it a "continue"
  in a mode that allows it; `chatqrun <n> -Sandbox <word>` runs a Codex job
  again in that sandbox. Or answer it in the chat itself: once anything is
  typed there after the job stopped - in VS Code, a terminal, or by a later
  job - the overlay skips the job, `answered in the chat`, as a reply from
  the phone skips one, and nothing says it needs you any more. With the
  overlay off, `chatqlist` and the phone's **Status** do the same as they
  list: a job whose chat you went on in is skipped before it is shown.
- **A run that asks** does not stop at once where
  [permissions from the phone](guide-alerts.md#approve-a-tool-call-from-the-phone)
  are on: it waits, and its job shows the speech-box sign and
  `Bash, until 10:17` in the Queue window. Its box there shows the whole call with **Allow once** and
  **Deny**, so it can be answered at the PC as well as on the phone.
- **Your chats ask.** With [approvals in your own
  chats](guide-alerts.md#in-a-chat-you-run-yourself) on, a permission prompt
  of a Claude Code chat you run yourself has a row under **Your chats ask**
  in the Queue window, with the same box, **Allow once** and **Deny**. These
  are not queued jobs. The prompt in the chat stays, and the first answer
  wins.
- **A limit hit again mid-run** puts the job back; if its prompt had reached the
  chat, the retry is a "continue", never the prompt twice.
- **`API Error: 529 Overloaded`** (any 5xx) is Anthropic's side. The job goes back
  and Cyberdeck watches <https://status.claude.com> every minute, resuming the moment
  Claude Code is `operational` again; one the page never shows is retried after
  1, 2, 5 and 10 minutes, then every 15. One alert, and a reminder at 6 hours.
- **A Codex overload** - a 5xx ("exceeded retry limit, last status: 503"),
  "high demand", a model "at capacity" - goes back the same way, but with no
  status page read it is only tried again: after 1, 2, 5 and 10 minutes, then
  every 15, saying "when Codex is back". Only what the turn failed with counts,
  never codex's own log noise on stderr; the wording is codex-cli 0.159.2's,
  and an overload worded otherwise still fails the job.
- **A dropped connection** is retried after 1, 2 and 5 minutes, then fails.
- **A watcher killed mid-run** (in Task Manager, say) takes the run's program
  with it. For a chat in the Antigravity or Codex sidebar the turn goes on
  instead, until the watcher starts again and ends it. That
  start fails the job as `interrupted`, with an alert. It is not sent
  again on its own, as half of it may be done: `chatqrun <number>` sends it.
- **A refused login** — an expired login, or a subscription that ran out, which
  the API turns down the same way — holds that account's jobs, with one alert
  that quotes what Claude or Codex said: `Claude login refused: OAuth token has
  expired. (401)`. They go once the login works again; Cyberdeck looks every 15
  minutes.
- **A job that keeps breaking before any reply** gives up after `maxRetries` (5)
  tries in a row. A long task that gets through several limit windows moves on
  each time and is never stopped by this.

Chats you left cut off — by the limit or a 529 — show in `chatqlist`, and
`chatq <title> -Continue` queues one - or, once the limit is over, the
overlay [asks](#when-the-limit-is-over), or with
[auto-continue](#auto-continue) on it is done by itself. A continue Cyberdeck
queued itself is dropped if the chat moved on meanwhile, and so is a
`-Continue`; one you ask for again with `chatqrun <n>` is always sent.

## A usage reserve

```powershell
chatq -Reserve '5h=20,week=15'    # keep 20% of the 5h window and 15% of the week free
chatq -Reserve off
```

A reset can let several queued prompts and auto-continues go at once,
and they can spend a new window before you sit down. With a reserve,
queued jobs, auto-continues among them, wait while a window has used
its share: with `5h=20`, a job waits once the 5-hour window is at 80% or
more, until a minute after that window resets. `chatqlist` and the job's row
on the overlay say why: `17:01 (keeps 20% of 5h)`. Only the 5-hour and the weekly window count,
not a model's own week; for an Antigravity job, `week` is agy's weekly
bucket. A job sent now from the console or the panel
still goes; `chatqrun -Now` does not lift the reserve, but
`chatq -Reserve off` does.

The figure is the overlay's live usage. With the overlay closed, or its
figure stale or over 30 minutes old, nothing is held and the queue
works as without a reserve. The setting is `usage.reserve` in
`data/config.json`.

## Jobs for spare quota

```powershell
chatq 'Parser rewrite' -Prompt 'Run the full test suite and fix what fails' -WhenSpare
chatq 'Parser rewrite' -Prompt 'Update the changelog' -WhenSpare 45
```

A usage window that resets unused is quota thrown away. A job queued
with `-WhenSpare` stays queued until the last 30 minutes of the Claude
5-hour window (`-WhenSpare 45`: the last 45; 5 to 120), and goes then
only if that window still has quota left. `chatqlist` says
`waits for spare quota, from 14:20`. A window at or past 100 minus the
[reserve](#a-usage-reserve)'s 5h share is used up: the job waits for its
reset and a minute, then for the last minutes of the next window.
With `-Every`, each repeat waits for spare quota too.

The figure is the overlay's live usage, as the reserve's is, but a
reserve lets a job go with no figure and this does not: with the overlay
closed, or its figure stale or over 30 minutes old, or no 5-hour window
ahead, the job waits, `chatqlist` says why, and Cyberdeck looks again every
5 minutes. It never runs blind. Claude chats only: a Codex job is
refused, as Codex's limit is not read here, and so is an Antigravity one
(`-New -Provider antigravity -WhenSpare` says "nothing queued"). The minutes are read from
the line as typed, so a call from a splat or a wrapper has none to read
and gets 30, and says so
([spare::hold](../native/crates/chatq-core/src/spare.rs)).

## The files a turn changed

```powershell
chatchanges                          # this project's newest Claude chat, its last 5 turns that changed files
chatchanges 'Parser rewrite' -Turns 10
chatchanges -Since 09:00
```

For each turn, newest last: the time and the first line of the prompt,
then each file it edited, by its path from the chat's folder, with the
number of edits and `created` where a Write made it. A file a subagent
changed is counted, in the turn that was current when it did, marked
`(2 by subagent)` ([turns](../native/overlay/cli/src/cmd/changes.rs)). `-Since`
alone lists every turn since then. It reads the transcript's Edit,
MultiEdit, Write and NotebookEdit calls that the tool did not refuse, so
a file changed by a command - a Bash `sed`, a formatter, `git` - is not
on it, and a Codex chat is not read: the command says so.

## The prompt cache's clock

```powershell
chatcache                  # this project, the last 24 hours
chatcache -AllProjects
```

Claude keeps a chat's prompt cached for 5 minutes from the request that
brought its last reply, not from the reply, which a long answer writes
minutes later; 1 hour for a chat that writes the longer cache, and each
request that reads it starts the time again. Resumed while warm, the prompt comes back
cheap; once cold the whole of it is paid for again. The list is the
chats still warm, soonest to run out first: the time left, which cache
it is and the tokens in it, which a cold resume sends again; a chat at
work is shown as that, with no countdown, and the cold ones are
counted ([state](../native/overlay/cli/src/cmd/cache.rs)). Read from the
transcripts, so it is a good guess, not Claude's own clock. Claude only;
`-Provider codex` says so.

## A chat in a worktree

```powershell
chatq -New D:\src\site 'Fix the parser' -Prompt 'Make the failing parser tests pass' -Worktree
chatqlist -Worktrees
chatqrm -Worktrees
```

Two chats in one checkout edit each other's files. With `-Worktree` the
new chat's first run makes a git worktree beside the repo,
`D:\src\site.chatq-worktrees\12-fix-the-parser`, on a new branch
`chatq/12-fix-the-parser` from the HEAD of the folder's repository as it
is when the job runs, and the chat works there. Queueing says which
branch it starts from. The branch's name is the chat's title in
lowercase ASCII, cut to 30 characters; a title with none (a Korean one)
gives `chat`. The chat stays in the worktree: later prompts for it,
and an `-Every` series on it, run there too. A subfolder given to `-New`
is the chat's folder inside the worktree.

What a worktree holds is HEAD's files and nothing else. Uncommitted
changes in the checkout (queueing says how many stay out), untracked
and ignored files (`.env`, `node_modules`), submodules and LFS objects
are not set up or copied, with one exception: as with `claude --worktree`,
git-ignored files named by a `.worktreeinclude` at the repository's top
(gitignore syntax) are copied in, if the ignore rules in HEAD cover them.
Links are not followed, and `jobs.log` says what was copied and what was
not. Claude Code's own checks that keep a chat out
of the main checkout are not in force either: a prompt that names
absolute paths there can still edit it. VS Code lists each worktree in
Source Control.

When the job ends, its branch is named: under it in `chatqlist`, in
`jobs.log` (`its work: branch chatq/12-fix-the-parser - 2 commits, 1
uncommitted change`) and at the end of the done, failed and needs-input
alerts. A branch or folder name already taken gets `-2` up to `-9`. If
a retry comes before the chat exists, it reuses its worktree; if the
folder was deleted by hand meanwhile, a new one is made; if git cannot
make it, the job fails with `could not make its worktree: ...`.

Refused, with nothing queued: an existing chat (Claude Code files a
transcript under the folder it ran in, so a resumed chat cannot move to a
worktree and stay the same chat), git not on the PATH, a folder that is
not in a repository, a repository with no commit, one at a drive's root,
a subfolder that is not in HEAD, and `-Every` or `-Continue` with `-New`,
as without `-Worktree`.

Nothing is removed by itself. `chatqlist -Worktrees` has a row for each,
`#12 chatq/12-fix-the-parser  2 commits, clean  done  <path>`.
`chatqrm -Worktrees` removes those that are done with, run on its own, and
says what became of each branch: deleted if it never got a commit,
kept with its commits otherwise (they are yours to merge). One is kept
while its job, or any later job of its chat, is queued, running or needs
input, or failed before its chat was made (`chatqrun <n>` sends it again
there); while its chat is open; and while it holds an uncommitted change
or a copied file that has been changed there, the line naming the folder. Ignored files are not changes: they go with
the folder, and the line says how many. A folder deleted by hand is
pruned. `chatqrm <n>` of a job that made one says its worktree stays.
The work is in [init](../native/crates/chatq-core/src/worktree.rs) and
[remove_worktrees](../native/overlay/cli/src/cmd/qrm.rs). The list is
`data/worktrees.json`.

## A checkpoint before the limit

```powershell
chatq -Checkpoint 90
chatq -Checkpoint off
```

A chat cut off by the usage limit in the middle of a tool call often
resumes badly from "Continue from where you left off." With a checkpoint,
once the 5-hour or the weekly window is 90% used (50 to 99), each Claude
chat at work is told once per window, in the middle of its turn, to
write a short note as a message of its own - the task, what is done,
what is half done, the next step, 15 lines at most, not in a file. If
the limit then cuts it off, the continue sent after the reset quotes
the note and the time it was written, and says the work after it may be
half done. The watcher log says `continue quotes its checkpoint note
from 13:41`. A note you answered with a prompt of your own is stale and
not quoted; a chat that never wrote one gets the plain continue, and so
does a continue sent a second time.

It goes through a PostToolUse hook in the Claude Code plugin chatq-ask,
there only while the checkpoint is on, so nothing is paid for it when
off. New chats have the hook; a VS Code window needs a reload for the
chats open in it. A small bash check in front takes about 100 ms and
starts chatqd only to read the
usage figure, at most every 5 minutes, or once for a chat in a window
that is armed. The figure is the
overlay's: with the overlay closed, or its figure stale or over 30
minutes old, no chat is told. A subagent is never told, and nor is a
turn with no tool call, or one long call that runs into the limit. If a
chat ignores the request, or writes the note to a file, the plain
continue goes. Claude chats on Windows only; Codex is left alone. It
needs Git Bash, which Claude Code runs its hooks in: the command looks
at `CLAUDE_CODE_GIT_BASH_PATH`, then at the install folder of each git on
the PATH, and refuses, changing nothing, where none is found. It says
`checkpoint stays off` if the plugin cannot be installed. `-Checkpoint`
goes alone, as `-Reserve` does. The setting is `usage.checkpoint` in
`data/config.json`, its gate and told chats are under `data/checkpoint/`
([checkpoint::note](../native/crates/chatq-core/src/checkpoint.rs),
[checkpointhook::run](../native/crates/chatq-core/src/checkpointhook.rs)).

## Usage by day

```powershell
chatusage                          # this project, the last 7 days
chatusage -Days 30 -ByProject -AllProjects
```

The tokens spent each day: input, output, cache write, cache read and
turns, with a total line, read from the Claude transcripts, subagents
included, each message counted once
([usage_history_in](../native/crates/chatq-core/src/usagehist.rs)).
`-ByProject` gives a line per
project folder instead. Counts read compact (`1.3k`,
`2.4M`, [format_count](../native/crates/chatq-core/src/usagehist.rs)).
Tokens only, no cost:
prices change, so multiply by the one you pay. Codex chats are not
counted; `-Provider codex` says so.

## A prompt that repeats

```powershell
chatq 'card redesign' -Prompt 'weekly digest' -Every 'weekdays 09:00'
chatq 'card redesign' -Prompt 'check the build' -Every 2h -In 10m
```

The schedule is `2h` or `90m` (15 minutes or more), `daily 09:00`,
`weekdays 09:00` or `mon,thu 09:00`, on the local clock. `-In` or `-At`
set the first run. Each run that ends done or failed queues the next
copy, the same prompt for the same chat
([repeat::add](../native/crates/chatq-core/src/repeat.rs)). A run that came
late (the PC
slept) queues one copy for the next slot, not one per slot missed.

Cancelling a run, `chatqrm` on the waiting copy, or the chat going away
ends the series. Each new copy is a line in `jobs.log`, and `chatqlist`
shows `repeats every 2h` under it. Not with `-New`, `-Continue`,
`-Attach` or `-Paste`.

## Saved prompts

```powershell
chatprompts -Save review 'Review the diff since the last commit'
chatprompts -Save standup            # no text: the editor opens
chatprompts                          # the list: name, first line, day saved
chatprompts review                   # one, whole
chatprompts -Remove review
chatq 'card redesign' -Use review    # queue it
```

A name is 1 to 40 letters, digits, `.`, `_` or `-`; case does not matter,
and saving a name again overwrites it. They live in `data/prompts.json`
([prompts::read](../native/overlay/cli/src/cmd/prompts.rs)). `-Use` goes
wherever
`-Prompt` does (`-New`, `-In`, `-At`, `-Every`), not with `-Prompt`
itself, and Tab completes the names. A queued job keeps the text it was
queued with, so saving the name again changes no job already waiting.
A `-Every` series is the one exception: each repeat takes the saved
prompt's current text while the name exists
([repeat::add](../native/crates/chatq-core/src/repeat.rs)).

## When the limit is over

The overlay asks, once, whether to continue the chats the limit cut off.
Five minutes after the reset - room for Claude Code to continue a chat open
in a VS Code panel itself, and for a fresh usage figure - it counts them,
and one prompt offers all of them:

- **a toast** on Windows, `Mk.5 - limit over at 13:00`, naming the first
  three. A click on it opens [the console](guide-console.md#the-console) with the chats
  listed; it never answers by itself, since a toast is often clicked just
  to be rid of it;
- **a line** in the strip above the panel, a warning triangle in the
  cut-off red; rest the pointer on it and its card says
  `limit over at 13:00 · 3 chats it cut off can continue` and names them,
  with **Continue 3** and **Leave them** as replies at its foot;
- **the tray's menu**, at its top: **Continue 3 cut-off chats** and
  **Leave them**;
- **beside the console's search box**, with **Leave them** next to it
  **Continue all**;
- **the phone**, when you are away: one `limited` alert, answered at the
  PC ([Alerts](guide-alerts.md#alerts));
- **macOS** (untested by hand): a notification in place of the toast,
  which takes no click.

**Continue** queues *"Continue from where you left off."* for each chat,
the job `chatq <title> -Continue` makes, and starts the watcher, which
continues them all side by side, ahead of the prompts waiting (see
[When it sends](#when-it-sends)). **Leave
them** leaves them as they are: their rows stay red, and **Continue
all** in the console, or `chatq <title> -Continue`, still continues one.
Either way that cut-off is not asked about again; the same chat cut off by
a later limit is a new one.

**Answered by itself, if you want it:** `"askAutoSeconds": 30` under
`overlay` in `data/config.json` continues the chats when the ask has
waited 30 s with no answer, as **Continue** would; overlay.log says
`ask: no answer in 30 s`. The wait starts when the overlay first has the
ask as it is, so a chat joining it, or the overlay starting again,
starts it over. An ask with a chat a VS Code restart cut off in it is
never answered this way. The native panel's Character view shows the
wait as a red timer bar over its picker. 0, the default, never answers.

Left out, and why:
- **a 529** - it has no reset to wait for. [Auto-continue](#auto-continue),
  switched on, continues one once Claude is back;
- **a chat a terminal's `claude` holds** - Claude Code waits for the reset
  there itself, and a run beside it would make two writers. The banner's
  tooltip names it;
- **a chat with a job queued or running** - it goes anyway;
- **a reset over 12 hours ago**, and **a limit record with no reset time**
  (from older Claude Code) - left to you; the red row stays;
- **everything, while a 5 h or weekly window is still at its limit** - the
  chats could not go yet. The ask waits for that reset.

**Turning it off:** the settings box's **Cut off** → **Leave**, or
`chatq -AutoContinue off` (`ask` turns it back on). Either writes
`"autoContinue": "off"` at the top of `data/config.json`. Off, a cut-off
chat is only marked red. **Continue** there, or
`chatq -AutoContinue on`, is [auto-continue](#auto-continue): nothing is
asked, each is continued by itself. Nothing asks while no overlay runs,
and `cyberdeck -Print` shows the ask but never acts on it.

**What gets written:** one file per cut-off in `data/auto/` - named after
the chat's id and its limit record - holding the answer (`continue` or
`leave`), when, where it was given (`overlay`, `console`, `mac`), and the
job numbers; and an empty `.shown` beside it once the prompt was
announced, so a restarted overlay does not announce it again. Files over
8 days old are deleted. `overlay.log` gets a line for each ask and each
answer (`ask: continued 3 - #12 #13 #14`).

## When a reload cut chats off

A VS Code window that reloads while its chats work ends their `claude`
processes: an answer half written, a permission prompt gone, a workflow's
agents dead. So does one that runs out of memory or crashes, and once it
is open again nothing says which chats were stopped. Two looks leave a
note of the chats at work in `data/host-work/<window's host pid>.json`:
Cyberdeck's, right before a reload it offers - the update notice and its
**Reload now**, a reload after its **Later**, **Reload anyway** on
Cyberdeck's own reload - and the overlay's, which keeps one for every window
whose chats work, from what each pass reads anyway, so a window that goes
with no warning leaves one too. Within a minute of the window going the
overlay reads it and continues the chats by itself, with nothing to click
([below](#continued-by-themselves)). With **VS Code restarts** on **Ask**
it asks instead, as it asks when the limit is over:
`VS Code restarted · 2 chats it cut off can continue` - the same toast,
banner, tray items, console header and phone alert, and
`limit over at 13:00, and VS Code restarted` when there are both.

**Why it went** is read from VS Code's own log - `main.log` in its log
folders under `%APPDATA%\Code\logs`, and `Code - Insiders`' - and every
wording says it: the ask's `VS Code ran out of memory` or
`VS Code crashed`, the row's `cut off - VS Code ran out of memory`, and
the prompt that continues it. `VS Code restarted` is a reload, a window
closed, or a log that says neither. VS Code's line for a window out of
memory names no window and comes a few seconds before that window's
extension host goes, so Cyberdeck waits until 10 s after it, to see every
window that went then - and 5 s more, as VS Code writes its log later
still when it is short of memory itself. So a window's chats wait for
the log to be sure, 30 s at most, before they are continued or offered:
some 15 s after it goes for a window out of memory, as soon as the log
has its exit for a reload. Two windows that go together may swap causes, and
a window closed within 10 s after another ran out of memory says
restarted for both: the log does not say which window's memory ran out.

Windows only: a window's chats are told apart by walking each `claude`
process up to the window's extension host, and off Windows Cyberdeck cannot
read a process's parent, so no note is written there. The overlay's notes
need it running before the window goes. Continuing and asking both need
the overlay running. With `autoContinue` `off` and no choice made for
**VS Code restarts**, or that on **Ask**, the chats show only as red rows
(config `cutOff`, on by default), to continue from the console's
**Continue**.

A chat counts as cut off when its last message still owed an answer - a tool
running, a prompt or a tool's result with no reply - or when a workflow,
background agent or background command it started never reported back. A
command counts only if it was still running when the window went, and a
dev server counts as a build does: nothing tells them apart. Not one that had
finished its turn, one you had stopped yourself with Stop or Esc - even
with a workflow it started still running, which Claude Code 2.1.291 lets
go on past a Stop - one working again, one you wrote to since, one with a
job queued, or one whose process another window held all along. A chat
waiting on a question or a tool permission when the window went counts
as cut off, though Claude Code writes the same *interrupted* line a Stop
does: one written within 5 s before VS Code's own log says the window's
extension host exited (1 s after) is the restart's. A tab the
reload brought back counts as long as it sits idle. A window you closed
yourself while its chats worked is offered too, as restarted: Cyberdeck
cannot tell that close from a reload. A chat that had finished its turn
is still offered when a workflow, agent or command it started was running,
and stays offered once you open its tab again.

**Continue** queues a prompt that says what happened - *VS Code ran out
of memory while this chat worked, which ended its process mid-turn*; for
a crash, *VS Code crashed*; for a reload, *the VS Code window this chat
ran in restarted while it worked* - naming any workflow or agent that did
not finish, and saying so of a background command left running after the
turn, since `claude --resume` does not bring background work back -
and then Claude Code's own *Continue from where you left off*. It goes in
the chat's own mode, ahead of the prompts waiting, and is dropped if the
chat went on first. **Leave them** leaves them, and their rows go - unlike
a chat the limit cut off, which stays red. Either way the chat is not
asked about again. A note over 12 hours old is dropped, by the overlay or
by the extension's next look.

### Continued by themselves

Unless you turn it off, Cyberdeck not ask: it sends each of these chats its prompt as soon as the
overlay sees the window gone. That covers a reload, a closed window, a
crash and running out of memory, with no limit on how many chats go at
once, how long ago the window went (while its note is there, 12 hours) or
how often the same chat is continued. **VS Code restarts** on the Settings
window's General page (**Continue** or **Ask**) - config
`autoContinueCrash`, at the top of `data/config.json` - switches it. With
no choice made it is on, unless **Cut-off chats** is on **Leave**. Left
alone are only a chat with a job waiting, one set to never, one you
stopped yourself, and one open in a terminal meanwhile: a run beside that
`claude` would make two writers, so its red row stays for you.

- Closing VS Code on purpose while chats work does not stop them: they go
  on in the background. Stop a chat first, or set it to never, if you mean
  it to end.
- A chat that lost only a background command, a dev server say, is
  continued too.
- A tool you stopped by hand within 5 s before the window went looks the
  same as one the restart stopped, so that chat is continued.
- Work that brings VS Code down is sent back into it each time. Set that
  chat to never, or choose **Ask**.

Each one is marked answered in `data/auto/`, given by `crash`, and
`overlay.log` says `crash: continued 2 - #12 #13`.

Not found: a window that went while no overlay ran, unless Cyberdeck looked
just before - **Developer: Reload Window**, the Extensions view's
**Restart Extensions**, another extension's update, VS Code updating
itself, VS Code running out of memory. Those leave no note.

## Auto-continue

With the switch **on** - chosen; the default asks, above - Cyberdeck queues
*"Continue from where you left off."* by itself for a Claude chat the
usage limit cuts off, and it goes a minute after the limit resets. A chat
`529 Overloaded` cut off gets one too, which goes once Claude is back.
Only what is cut off from the moment it is turned on: older cut-offs are
shown, never queued. Each chat can also be set to always or never, whatever
the switch says.

```powershell
chatq -AutoContinue on                       # every chat the limit cuts off, by itself
chatq -AutoContinue ask                      # the default: ask once the limit is over
chatq -AutoContinue off                      # none - they are only marked
chatq 'Parser rewrite' -AutoContinue never   # this chat: never by itself
chatq 'Parser rewrite' -AutoContinue always  # this chat: even with the switch on ask or off
chatq 'Parser rewrite' -AutoContinue default # this chat: follow the switch
chatq 12 -AutoContinue never                 # the chat of job 12
```

The same switch is in the native panel's Settings window (**General > Cut-off
chats**: Continue, Ask or Leave) and **Chat Manager:
Auto-continue cut-off chats...** in VS Code: all of them set `autoContinue`
in `data/config.json`. A chat's own setting is in `data/auto-continue.json`,
which **Auto-continue** behind the **+** on [the chat's
card](guide-overlay.md#write-to-a-chat-from-its-card) sets too. The
phone can do neither: turning it on would widen what runs unattended, and
turning it off from a phone that may not be yours would be a quiet way to
stop work.

| chat | auto-continued? |
|---|---|
| not open anywhere - its tab, window or terminal closed | **yes** |
| open in a VS Code panel, idle | **yes**, 5 minutes after the reset: the panel may continue it itself, and then the queued one finds it moved on and is skipped |
| open in a terminal's `claude`, or held by any other process (a background session, a `claude -p`) | **no** while that holds it - Claude Code's own wait is there. Once that exits, the next look queues it |
| a side chat, a chat under another `CLAUDE_CONFIG_DIR`, a Codex, Copilot or Copilot CLI chat | no |
| cut off by a 529 | **yes**, once Claude is back - status.claude.com says Claude Code is operational, or 15 minutes after the 529 |
| cut off by its VS Code window's reload, crash or running out of memory | **yes**, at once, whatever this switch says - unless **VS Code restarts** is on **Ask** ([When a reload cut chats off](#when-a-reload-cut-chats-off)) |

**What it checks,** in order: the switch (or the chat's always or never);
that nothing but a VS Code panel holds it; that nothing is queued for it
already; that the cut-off is new enough - after the switch was turned on,
under 12 hours old, and its reset under 24 hours after it, so a weekly
limit days out is left to you, as Claude Code leaves it; that its reset -
for a 529, which has none, the 529 itself - has not passed by more than 30
minutes, which means you came back to it; that this cut-off was never
queued, or answered at the reset ask, before; and that fewer than 2
auto-continues in a row for this
chat failed. Each cut-off is queued once: a marker in `data/auto/` - the
same file the ask's answer is - made with an exclusive create before the
job, so the overlay and the watcher never both queue one, and a continue
you removed never comes back for that reset - the next time the limit cuts
that chat off, it is continued again. That holds for any continue still
waiting when you remove it: one auto-continue queued, one you queued, and a
prompt the limit or a 529 stopped mid-run, which waits as one.

**Who looks:** the overlay, once a minute (Windows and macOS), and the
watcher every 5 minutes while it runs. With neither running nothing is
auto-continued, and `chatqlist` says so. It is only about chats Cyberdeck did not
start: a prompt you queued that the limit cuts off mid-run still comes back
as a continue, whatever the switch says.

**It runs** as `-Continue` does: in the chat's own mode and model, ahead
of the prompts waiting, a minute after the reset (5 for a chat open in VS Code).
After a 529 there is no reset: the watcher waits as for a 529 of its own
job's, with no alert - the chat showed you that one - and sends it when
status.claude.com says Claude Code is operational, or tries 15 minutes
after the 529 - never within 5 minutes of it for a chat open in VS Code,
whose panel may retry it first. While it
waits, the other prompts for Claude on that account wait too, as they do
in any outage the watcher sees; a probe that says Claude is back ends it.
That wait starts only while the chat still stands where the 529 left it,
and ends as soon as it does not: a chat you retried in the panel, or a
continue you removed with Don't continue, holds nothing up.
A chat working again by then waits, and one you, or Claude Code's own wait,
continued meanwhile is skipped. One deleted or archived since is skipped
quietly, and `chatrm` drops a chat's auto-continue without `-DropJobs`,
where a job you queued still keeps the chat. Closing a chat's tab or window
does not cancel it - that is when it is most wanted.

**Taking one back:** the **Don't continue** reply in the chat's overlay
card, **Don't continue** in the console, **Don't continue** on the phone, or
`chatqrm <n>`. Continue - the card's reply, the console's,
`chatq <title> -Continue` - queues one again.

**What could surprise you:**
- **Turning it on** covers only what the limit cuts off from then on. The
  Windows overlay says what it does once in a balloon, and again for the
  first continue it queues.
- **The PC stays awake** until the reset, as it does for any job due within
  6 hours; a closed laptop lid still sleeps. One that slept past the reset
  runs the continue as it wakes; a cut-off only seen more than 30 minutes
  after its reset waits for you.
- **Typing in the chat as it runs:** a chat open in VS Code is held 5
  minutes past the reset, and its card says so all the time. Anything you
  send first makes it skip. Then the run takes the chat's tab's place, as
  any queued prompt's does ([the handover](guide-vscode.md#a-queued-run-takes-the-tabs-place)) -
  and waits only while that chat's turn is under way.
- **Plan mode, or bypassPermissions:** it continues in the mode the chat was
  in. `reply.maxMode` does not apply - no reply is involved.
- **Two that fail in a row** - each giving up after `maxRetries` tries that
  got no reply - and it stops for that chat, with a `failed` alert that says
  so, until a turn ends without the limit or you set the chat to always.

## Status

- **`chatqlist`** is one line per job, fitted to the terminal; a long prompt
  shows its first line and a size note. Above them, what everything waits on and
  how much of each window is used and the time left until it resets —
  `usage  Claude 5h 83% (2h10m) · week 41% (3d4h) (as of 12:10)` — read
  from Claude's and Codex's own caches, with their age, or for
  either the overlay's live figure where that is newer; Copilot's and
  Antigravity's are the overlay's figure alone. Those
  caches only refresh when the tool itself runs, so a reading 10 minutes old or more
  is marked `stale`, and the window that is blocked reads `limited`
  (`5h limited (2h10m)`) rather than a percentage from before the limit. A full
  one with no job waiting on it says when it resets
  (`5h 100%, resets 13:00 (25m)`), and one past its reset reads 0%.
  A window used fast enough to run out before it resets says when:
  `5h 62% (3h5m) - runs out ~14:20`,
  `week 71% (3d4h) - runs out ~Thu 18:00`. The
  pace is the average since the window opened (its reset less 5 hours,
  or less 7 days), taken from the reading's own time, so a stale reading
  says nothing; nor does a window under 10%, one with under 5% of its
  time gone (15 minutes of 5 hours, 8.4 hours of a week), one whose
  length is not known, as a monthly one's, or one already limited.
  When the overlay's [service badge](guide-overlay.md#the-overlay) reads a provider's
  status page with Claude Code or Claude API (or Codex's CLI or API) not
  operational, a line follows: `status  Claude Code: partial outage -
  <title> (since 13:40) · <link>`, red for a major outage, grey for
  maintenance, yellow otherwise, one a provider. Nothing when all is
  well, when no overlay runs or it does not ask, or when its last reading
  is over 10 minutes old ([qlist::service](../native/overlay/cli/src/cmd/qlist.rs), which
  asks no network: it reads the overlay's `data/overlay.json`).
  `chatdoctor` has the same as its `service status` line.
- **Job numbers** start again at #1 once no open job holds one. A failed job
  holds its number for 12 hours after it ended; after that a new job may
  take it. A finished job keeps its old number, so `chatq <n>` opens the
  open job when two share one. It keeps its prompt file too: the next job of
  that number and chat has `(2)` after the title in its file's name.
- **`chatq <n>`** opens the whole prompt; edit it until it is sent.
- **`data/logs/jobs.log`** keeps a line per job event — queued, every state it
  moves through, and removals — so a job that left the queue can still be
  accounted for.
- **`chatqlist -Board`** opens `data/queue.md`: **Ctrl+Shift+V** there for VS
  Code's preview, which follows every change the watcher writes.
- **In VS Code's status bar**, every window with the extension says how many
  prompts are queued and when the next one sends, in the board's words,
  after a clock: `3 · next`, `· after #15` (a run going now), `· 16:05`,
  `· Fri 09:00`, or `· when Claude is back` while every one waits on an
  overload. A wait is the job's own - its time, a retry, a hold - or its
  lane's limit and a minute, as the watcher saw it last. A job put off for
  a tab you are in, or for a background command, has no send time - the
  time it holds is only the watcher's next look - so, as on the board, it
  reads `· waits for you to leave its tab`,
  `· waits for its chat's turn to end`,
  `· waits for a background command` or, for a Codex job,
  `· held by VS Code's Codex extension - reload its window`, and only where no job has a real
  time to show; with the watcher
  down it reads `· watcher stopped` instead, since nothing sends until
  `chatqrun`, or a new shell, starts it. A click opens the board
  (**Chat Manager: Show the queue**). It reads `data/` every 5 seconds -
  each job file again only once it changed - and is gone while nothing is
  queued.

## The watcher

One per machine, chatqd: a hidden process that exits when the queue is empty
and is started again by the next shell after a reboot. It runs one job
per chat, all chats at once, or at most `parallel` jobs where
`data/config.json` sets it.
While a job is due within 6 hours, or waits for its own `-At`/`-In` however
far off, it keeps the machine from sleeping (the display still turns off,
and a closed lid still sleeps a laptop). A longer wait - a weekly limit days
out - lets it sleep, and the job runs when the machine wakes.
`chatqrun -Foreground` runs it in the console to watch.

chatqd is described in native/SPEC.md. The VS Code
extension and the one-line installer bring it as `chatqd.exe` on Windows, the
same file as the panel's exe, unsigned for now. The exe of this version is in
`bin/<version>/<target>/` beside `data/` (the extension's, the installer's or
a developer's build), or is one `CHATQ_CHATQD` names. It waits, wakes and
writes the board, runs each job from the checks before it to judging how it
ended, and sends the alerts. While the phone's reply window is open it
listens to the reply topic. A chatqd that dies while judging a run's end
leaves a note in `data/native/`, and the next one finishes the job from it.

If a firewall keeps `chatqd.exe` from connecting (Windows Firewall with
outbound connections blocked by default), phone replies are not read:
`watcher.log` says `a firewall blocks chatqd, so phone replies cannot be read
- allow chatqd.exe out`. An outbound allow rule for it mends that; the one
path for the rule is `bin/current/x86_64-pc-windows-msvc/chatqd.exe`, which
the extension and the installer keep at the running version.

A build that fails three times in a day is not started again for that version,
with one alert. `chatqrun -Now`, `chatinstall` or deleting
`data/native/fuse.json` lets it try again. Where Windows will not run the
program at all, see
[Windows blocks the program](guide-overlay.md#windows-blocks-the-program).

The two hooks Claude Code starts, the question hook and the permit bridge,
are chatqd's too (`chatqd ask-hook`, `chatqd permit`). A chat already open
keeps the hook it began with until its window reloads.
