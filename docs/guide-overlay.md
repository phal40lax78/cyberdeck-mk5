# The overlay

Part of the [README](../README.md#the-overlay).

```powershell
cyberdeck                 # start it (or show it again)
cyberdeck -Stop           # closed until you next sign in (Windows)
cyberdeck -AutoStart off  # not with every shell and VS Code window (on Windows it is)
cyberdeck -Print          # the same, once, in this console
```

![The overlay's panel: the usage gauge of the provider nearest its limit at the top, then a tile for each chat with a seven-segment clock in its state's colour. Beside it, the card of the chat that waits: its last messages and what it asks](demo-overlay.png)

A small panel in the top-right corner that stays above other windows - on
Windows no wider than a chat's tile, about 150 units:

- **Usage at the top, live.** Claude's five-hour and weekly windows, and one
  model's weekly window once it is used; Codex's weekly (and five-hour, on a
  paid plan); Copilot's monthly chat and code quotas, or premium requests on
  a paid plan. On Windows one provider at a time has its gauge there, the
  one nearest its limit, by the fuller of its 5h and weekly windows (Copilot
  by the fullest it has). The panel keeps its height when that changes, so the
  tiles under it do not move. The gauge is a thin bar a window, filled to
  its percent, amber or red as Claude's own usage view would colour it -
  red at the limit, faint for a figure gone stale - and no words. Over
  them a thinner line fills as the time to the next
  reset runs out (the 5h window's while one is ahead, else the week's in its
  last 5 hours, on the 5h's scale - none, no line, with the 5h fully
  available; a provider with no 5h window counts to the week's), in
  Character view's EXP colour. The colour goes by your pace too:
  amber when your average pace so far would reach 90% by the reset, red when it
  would run out first - so a bar can be red at 40%; the pace never makes it
  milder. In Character view the percent takes that colour too, but for a 5h
  that would run out first: it and part of its health bar turn yellow (a
  percent already red for the use alone stays red). Rest the
  pointer on it and its card comes up, a row per window: its name (a
  model's week by the model's), a bar of the share used (memory cells in
  Character view), the percent, `out ~14:20` when it would run out before
  its reset, and on one row the reset mark, a turning arrow, with the time
  (the latest of a window at its limit, else the 5h one; Panel view's
  tooltip says `resets 14:20`). When the figure is from, stale or not, is
  said in its words over the rows. The other providers stand under it on the
  same card, each with its own rows, nearest its limit first. The pace is the
  average since the window opened, so a burst or an idle night skews it. A
  window says none under 10% used, in its first 20th (15 minutes of 5 hours,
  8 hours of a week), at its limit, with a stale figure, or when its length
  is not known, as a monthly one's. With two providers
  open, a mark at the left says whose: `Cl`, `Cx`, `Cp`, `Ag`. Those counted are
  the providers with a chat or job open now - Claude's while any chat
  is, Codex's while a Codex job is queued or runs, Antigravity's while an
  Antigravity chat is open (a week row and no 5h one) - and any provider
  whose usage was spent within the last 5 hours, wherever:
  claude.ai in the browser, the Antigravity sidebar, another PC on the same
  account (the overlay notes when a window's percent rose, in
  `data/overlay.json`'s `header.usage[].spentAt`). Copilot's has no rows,
  so it shows only when its usage was spent lately - collapsed too. In `cyberdeck -Print` it
  is a line each, `Claude  5h 41% · week 74% · Fable week 2%   22:22`,
  ending with when its figure is from; the window you wait on says when it
  resets - `5h 100% resets 13:00` - the latest reset of those at their
  limit, in red, else the 5 h window's, and the time goes once it passes.
  `cyberdeck -UsageView bars` makes those a bar and a reset countdown per
  window, and every provider shows there.
- **Every open Claude chat,** in the colour of what it is doing. Amber is
  waiting on you (a permission prompt, say) and goes to the top; green is
  working; grey is idle. On Windows a row is a tile in that colour alone,
  one a line, its border drawn in it, with a big seven-segment
  clock lit in it over the faint ghost of every segment: how long the chat
  has worked, waited on you or sat idle, in hours and minutes (`0h05`,
  `2h05`), moving by the minute; days and hours from a day (`1d03`). A
  tile whose chat needs you - amber, or cut off - has its ground washed in
  its colour, one at work a little, the rest none. The chat's project,
  title and words are on [its card](#the-overlay), which a rest on the row
  brings up. The words say only what the tile cannot: never `idle`,
  `working`, `running` or `needs you`, which its colour says, but a
  cut-off's reset, a queued prompt's place, what a chat waits on or works
  at - with no age, since the clock tells that. The tile is the row's
  **open**: under the pointer a ring lights round it ([Open a chat from
  its row](#the-overlay)), and the chip that rings it has **delete** as a
  small bin. No row there shows what you typed; the card does. In
  `cyberdeck -Print` a row is its project and title by a dot in its
  colour, its age in its words and its newest prompt under it - none with
  compact rows (`cyberdeck -Compact on`). A chat
  open in two windows is one row. A VS Code Claude tab with no process
  behind it - one a window's reload brought back, say - is an idle row too, not a Recent line. A tab
  carries no session id, so
  [the extension](guide-vscode.md#chats-open-in-vs-code-and-the-extension) matches it
  to its chat by its label, the title's first 24 characters, among each
  workspace folder's 200 newest chats: an untitled tab (`Claude Code`), a
  label two tabs of the window share and one two chats would give are
  left out, and so is a chat in another `CLAUDE_CONFIG_DIR` than the
  window's.
- **Work a chat sent to the background counts as working.** The turn that
  starts a workflow, a background agent or a background command ends at
  once, and Claude calls the chat idle while the work goes on. Its row stays
  green, and what is running and for how long is said: `workflow 12m`,
  `2 agents 3m`, `shell 5m`, or `background` for a mix - on Windows the
  words alone, on its card, as the tile's clock counts the time. It is judged as
  [Reloading safely](guide-find-delete.md#reloading-safely) judges it, in any folder, with
  background commands added: a shell counts while one of Claude's own shells
  still runs under the chat's `claude` process, so one ended from the task
  list stops counting at once. A dev server a chat started reads `shell`
  for as long as it runs, and so, on the native panel, does a Monitor
  until it ends or expires, and on Windows a command a background agent
  started, though the agent ended its turn to wait for it. Each transcript is read on from where the last
  look stopped, so this costs next to nothing between looks. On Windows where
  it stopped is kept in `data/background-scan.json`, so a restart reads on
  from there too; without that file each is read from its start, and a chat
  with a long one reads as idle until that is done. A slash command counts as the newest thing sent. Claude Code writes
  `/compact` down only once it ends, so while it runs a row's prompt line
  says a command is running rather than showing the prompt before it. At
  the tile's left, in its colour, a mark says where the chat runs: a
  window with its title bar for a VS Code panel, one with `>_` for a
  terminal's `claude`, and one with a play triangle while a queued prompt
  runs in it - `claude -p` registers as an SDK run (`sdk-cli`) - or a bare window when that is not known. A job or a
  cut-off chat, open nowhere, has a ring, with the triangle in it while
  the job runs. The phone's board says `a queued prompt` there.
- **Dots for what a chat has running,** on Windows only, under its tile's
  icon in the tile's colour: one for each agent, which slowly fades out and in, then a steady one
  for each background command, three at most and then a `+`. A workflow is one
  fading dot, however many agents it runs. In Character view they are the game's RAM cells, left of the row's clock in the quest
  list: an agent's is lit, glows and hops, and a command's is dimmer and stays put, four at most, with the `+` on their left.
  With **Animations** off nothing moves, and a command's dot is hollow instead.
  [The card](#the-overlay) names them. An agent that another agent waits for is not counted.
- **A dot for a turn you have not seen,** on Windows only. A chat
  that went from working or waiting to idle while you were elsewhere gets
  a dot - cyan in the dark look, blue in the light - on its tile's top
  right corner, and Panel view's folded panel and
  the tray icon's tooltip count them (`2 new`). A chat with a VS Code tab
  of its own goes by that tab: it gets the dot unless its tab was in
  front of a focused VS Code window as it finished, another tab of the
  same window in front counting as elsewhere, and its tab held in front
  for a second clears the dot - reading it in VS Code is reading it. A
  turn you stopped yourself, with Stop or Esc, gets no dot, and the
  character does not call it done. A
  tab the overlay cannot name (an untitled tab, or two tabs of one
  title) goes by the program, as a terminal's chat does: a chat whose
  window was in front as it finished gets none - any window of its VS
  Code counts, or for a terminal's `claude` any tab of the terminal that
  draws it. A console
  Windows handed off to Windows Terminal (its default-terminal setting)
  cannot be matched, so that chat gets the dot even with its tab in front.
  The chip clears the dot once its open sent the window its request -
  `ended 0`, `25`, `40` or `41` in `overlay.log` - or opened the chat
  itself (`22`, below); a chat turned away (one
  at work, `10`, a terminal's, or one someone's own `claude -p` is running
  in, `15`), a queued run's live view opened instead (`16` - it does not
  show the turn you missed), a chat Claude Code never lists (`21` - every
  one **+ New chat** made: its window offers it in a terminal instead of a
  tab, and the tray says so; `26`, `42` or `43` when that window was not
  brought forward either; `23` when no window took it and the console
  the overlay started for it failed), an open that failed before the request, or
  one with no answer in 60 seconds leaves it. A new turn, or its session ending, clears it too. The
  overlay keeps it in memory only, so a restart clears every dot. A
  Mark unread on the tab in front holds until you leave it and come back.
- **Chats the limit cut off,** in red, just under those waiting on you,
  their cards showing the cut mark and `resets 13:00`, or `529 - waits for
  Claude`. The tile's clock
  counts down to the reset (`-1h30`), and once that is past - or with none
  to wait for, as for a 529 - up from when it was cut off. One no window has
  open gets a row of its own: from the transcripts of the last week while
  its reset is ahead or under 12 hours ago, or while the cut-off is under
  12 hours old. A continue you queued for it takes the row's place. The
  console's Continue, or `chatq <title> -Continue`, queues one. With
  [auto-continue](guide-queue.md#auto-continue) on, its card says what it does with the
  chat, in few words - `#12 auto 13:01` (a continue queued, and when it
  goes: that continue stays on the red row), `resets 13:00 · never`,
  `· terminal`, `· skipped` (its continue taken back, or left at the
  ask), `· failed`, `· stopped`, `· by hand` (too old, or a reset days
  out) - under its name, and the same in full in the chip's tooltip; in the
  console and `cyberdeck -Print` on its row. Every tile is as wide, whatever its mark or
  clock.
- **Warnings in a strip above the panel, their words on a card.** On
  Windows the panel itself is a line of words only for `+N more`,
  `Recent` and `no chats open`: every notice is a line of its own in a
  strip over the panel's top edge - a glyph in its colour, a warning
  triangle for a warning, a ring with a cross for an error, a ring with
  `i` for what is only said, then the first line of its
  words, cut with an ellipsis where the panel's width runs out. The strip
  has no box and no ground, and it is not the panel's: a notice coming or
  going never changes the panel's height, and the panel's right area is
  not left blank. A thin rim from the other end of the scale round
  each glyph and word keeps a line readable over a light window or a
  busy wallpaper. Rest the pointer on a line and its card comes up
  beside it, as a chat's does, with a word in its colour - **MEMORY**,
  **LEAK**, **WATCHER**, **NEXT**, **ERROR**, **CONTINUE?**, **RELOAD?**,
  **ALLOW?**, **OPENING** - and the words in full, kept
  up as they change. **ALLOW?** is a queued run that
  [asks for a permission](guide-alerts.md#approve-a-tool-call-from-the-phone);
  its **see it** opens the Queue window at that job, where it is answered.
  With [approvals in your own
  chats](guide-alerts.md#in-a-chat-you-run-yourself) on, the Queue window
  also has **Your chats ask** rows, one per prompt that waits, with
  **Allow once** and **Deny**. The
  strip's order is those, the notes, the limit's ask, each reload's ask, then what the chip said. It stands above the panel, a few units clear of its edge, and
  under it where the screen's top is too near; it is there in Panel view,
  folded or not, and Character view has its own notes. `cyberdeck
  -Print` keeps its lines of words.
- <a id="a-service-incident-badge"></a>**A service-incident badge.** On
  Windows the overlay host asks status.claude.com about every 2 minutes
  (status.openai.com too while Codex's home folder exists) and, when
  Claude Code or Claude API (Codex: CLI or Codex API) is not operational,
  adds a note: a strip line with the word **STATUS** on its card -
  `Claude Code: partial outage - <title>`, then the incident's title,
  its state and `since HH:mm`, its link, and which page was read when.
  The component's own status decides: an open incident on a component
  that reads operational shows nothing, and a component in trouble with
  no incident shows the badge with no title and the page as its link.
  A major outage is red, a partial outage or degraded performance amber,
  maintenance dim; it is never filed as ERROR and never raises the red
  `!` box. It goes with the first good read where all is operational,
  10 minutes after the last reading (a failed read, the network down,
  never makes a badge and never clears one early), or when the setting is
  off. There is no click to open the link (the card shows it) and no
  alert, balloon or push. A failed read backs off 2, 4, 8, then 15
  minutes; a restart of the host takes the fresh readings back. The
  console has no badge yet and macOS none (FUTURE_WORK.md, DEFERRED.md
  "The service badge without the Rust host"). `cyberdeck -ServiceStatus
  on|off` ([qlist::service](../native/overlay/cli/src/cmd/qlist.rs),
  `chatqlist`, `chatdoctor`).
- **A chat state it does not know:** Claude Code writes down whether a chat
  works, waits or rests. If a later version uses another word for it, the
  chat counts as working, so nothing is sent into it by itself and its tab is
  not closed, and a strip line with the word **STATE** says `Claude Code says a
  chat is "<word>": not known here`, with Claude Code's version on its card.
  `chatdoctor` says the same. Update Cyberdeck then.
- **The ask, once the limit is over:** a line in the strip above the
  panel, in the cut-off red, its card saying `limit over at 13:00 · 3 chats
  it cut off can continue` and naming the chats, and those left to a
  terminal. **Continue 3** and **Leave them** are replies at the card's
  foot. Which chats, and what an
  answer writes: [When the limit is over](guide-queue.md#when-the-limit-is-over).
- **The queue.** A queued prompt rides on its chat's row (`#3 sends 13:01` on its card), or
  has a purple row of its own when that chat is not open, its tile's border
  dashed and its clock counting down to when it sends (`-0h12`) - dashes
  (`--:--`) when its words name no time, as `after #2` or `waits for a
  background command` do, and once the time is past; blue while it runs,
  the clock counting how long.
  One the watcher holds back says why where its send time would be:
  `waits for a background command (since 14:02)`, `waits for you to
  leave its tab` or `waits for its chat's turn to end`
  ([the handover](guide-vscode.md#a-queued-run-takes-the-tabs-place)).
  Prompts queued with no watcher running are called out. One parked on input
  turns its row amber - until you go on in that chat yourself, which answers
  it ([Needs input](guide-queue.md#when-it-sends)).
- **VS Code tasks,** on Windows only, among their folder's chats, with a
  spanner for a mark (in a hexagon in Character view). A running one is
  blue, its clock counting how long; one queued behind it is dashed
  purple, `--:--`; one is amber when a task ended and the queue asks in VS
  Code whether to go on. Rest on a tile for the task's name and what comes
  after it (`then Install`). The queued ones are in
  [the console's queue](guide-console.md) too. Tasks stand where a session in
  the same state would, first there: a running one above the chats at work,
  an amber one at the top, each with its queue right behind it.
  A task shows once it has run 2 seconds, or at once with
  another queued behind it; background tasks
  never show. **One that ended stays until you have read it:** passed, as
  `done` with the unread dot, among the idle chats; failed, red at the top
  with its exit code. One that passed is read once its terminal has been in
  front of a focused window for 4 seconds; a failed one waits for **Open**,
  **Mark read** or Delete. Running the task again or reloading the window
  clears either. One you stopped, one that passed in under 2 seconds, and
  one that passed with another queued behind it, or started within a second
  of it as the next step of a sequence, leave at once. A PowerShell task run
  with `-File` says 0 when Ctrl+C in its terminal stops it, so it stays as
  passed ([the same for its alert](guide-alerts.md#vs-code-tasks)). Tasks are
  not counted as chats. `cyberdeck -Print` lists
  each as a line that begins `[task]`. What you can do with one:
  - **Open** (its chip or menu) brings its VS Code window to the front, with
    the task's terminal. One that ended is read by it.
  - **Mark read** in its menu (**READ** under its card in Character view)
    takes one that ended off the overlay.
  - **Delete** (the bin, the swipe or the card's key) on a running task
    presses Ctrl+C in its terminal, and ends it if it still runs 10 seconds
    later. No alert is sent, and the tasks queued behind it do not run: VS
    Code names them. On a queued one it takes that task out of the queue,
    and the others stay - unless VS Code is starting it already (the card
    says `starting`): it is then ended as it begins, and those behind it
    do not run. On one that ended it only marks it read.
  - **Go on** and **Clear** on an amber one, replies at its card's foot in
    Panel view and keys under its card in Character view, answer the
    queue's question.
  - **Queue a task...** in its menu brings the VS Code window to the front
    with its [list of tasks](guide-alerts.md#queue-a-task) open, to pick
    what runs next. A chat's menu has it too while its folder is open in a
    VS Code window, so the first task can be started from there.

  In Panel view a wheel turns in the tile until VS Code has done it. With
  no answer in 5 seconds the foot says so.
- **Recent,** under all of those, faint: the newest Claude chats not open,
  one line each - a dot and how long ago, the project and title on its
  card - five by default, and
  more as [the panel is stretched](#the-overlay) past its open chats. Each
  opens as a tab from its chip, as an open row does. A side transcript, an
  empty one, the empty session Claude Code's `/clear` starts (the chat from
  before the clear stays; the new session is listed once it has a real
  prompt), and a chat whose folder is gone are never listed - a folder
  is looked for again every 3 minutes, and one on a network share or a
  mapped drive is never looked for, so it is listed - and lines the screen
  cannot hold are left off. The list is built again at most once
  a minute, and at once when a chat closes or the settings box's
  **Recent** changes. `cyberdeck -Print` lists them
  too, under the rows, and puts `>_` before a terminal's chat and `|>`
  before one a queued prompt runs in.

**It starts by itself** on Windows: with every new shell, as the watcher
comes back after a reboot, and when a VS Code window starts - the extension
starts it as the window opens, or on a first install the moment it has
copied the scripts, without waiting on its setup's profile question. One
already running is left alone. A shell started to run a command -
`powershell -Command`, `-File` or `-EncodedCommand` with no `-NoExit`, as
some programs run one at sign-in - is not a new shell here: it starts
nothing.
`cyberdeck -AutoStart off` keeps it to when you start it, and so does
**Chat Manager: Overlay: start by itself...** in VS Code's command palette
(On, VS Code only or Off; Off also closes a running overlay), with no
terminal needed. `cyberdeck -AutoStart vscode` (**VS Code only**) starts
it with every VS Code window and never with a shell. All of them set
`overlay.autoStart` in `data/config.json`. On macOS it starts that way
only after `cyberdeck -AutoStart on` or `vscode`.

**A close by hand holds until you next sign in,** on Windows. The menu's
**Exit** (the panel's × only without a tray icon), the tray's **Quit** and `cyberdeck -Stop` keep it closed: a new shell
or VS Code window leaves it so. The panel goes at once, and the tray says
`Closed until you next sign in. Cyberdeck Mk.5 in the Start menu brings it back sooner.`
4 seconds before the icon goes too. In those 4 seconds `cyberdeck`, the
hotkey, a click on the tray icon or the console takes the close back and
the panel stays; an update's restart meanwhile only ends it, the close
kept.

**To bring it back,** any of these lifts the close:

- **Cyberdeck Mk.5** in the Start menu, with no terminal and no VS Code
- **Chat Manager: Overlay: open** in VS Code's command palette
- `cyberdeck` or `chatconsole` in a terminal
- `cyberdeck -AutoStart on`, or **Overlay: start by itself...** set to On

The first three leave whether it starts by itself as it is, and the first
two show the overlay when it already runs. The overlay makes the Start menu's
shortcut once for a tool folder, so one you delete stays deleted, and
`chatuninstall` removes it. The hotkey cannot start a closed overlay: the
overlay itself listens for it.

The next sign-in lifts the close by itself, and so does `chatuninstall`,
so a reinstall starts the overlay again. The close is kept in `data/overlay-state.json` against when this
sign-in began (the start of Windows' `sihost.exe`), so a restart of the
PC, or signing out and in, is a new sign-in. Where that cannot be read,
and on macOS, nothing is kept and the close is the old one: until the
next shell. An update's restart, and the one below, are not a close.

**It keeps up with its code.** The overlay looks once a minute at the version
of the script beside it, and starts again on a newer one once that version
has stood 5 seconds, as `chatinstall` restarts it, hidden or collapsed as
it was. Not while the panel or the console is doing something, the settings
box is open, a slider or a drag has not come to rest, an open is under way,
or a full screen holds it off: it waits for those to end, 10 minutes at
most.

**A hide lasts until the overlay starts again.** The tray's Hide and the
hotkey keep the panel away while the overlay runs. A fresh start - a
sign-in, `cyberdeck`, a restart of the PC - always shows it, whatever
was hidden before. An update's restart, which is no start of yours, keeps
the hide: the overlay that restarts leaves a `handoff` time in
`data/overlay-state.json`, and the next one keeps the hide only if that is
under 2 minutes old.

**It steps aside for a full screen** on Windows: while a full screen app,
a game or a presentation has the screen - what Windows holds its own
notifications back for - the panel hides, and comes back once it ends.
Nothing is saved, and the tray's **Show**, the hotkey or `cyberdeck`
bring it back during it, until the next one.

**It says when memory runs short,** on Windows. A VS Code window that
runs out of memory dies, and takes every chat it ran with it
([When a reload cut chats off](guide-queue.md#when-a-reload-cut-chats-off)). So once
95% of what Windows can hand out - memory and page file together, its
commit limit - is in use, the strip's first line, an amber warning
triangle, says so on its card, naming the programs that hold the most:
`memory low: 96% used, 3.5 GB left - most: Code 9.8 GB, claude 3.1 GB`.
The tray says it once in a balloon, and not again within 15 minutes;
`overlay.log` gets a line as it goes low and as it comes back. It stays
low until 3 points under, so a figure on the line does not come and go,
and is looked at 10 seconds apart at most. `overlay.memoryWarn` sets the
percent; 0 turns it off.

**It says when a program keeps growing,** on Windows, memory low yet or
not: a level says nothing of a program taking half a GB a minute until
it is too late to close it. Once a minute it reads each process's
memory, and a process grown 2 GB or more since its figure 10 minutes
back is said - `WINWORD grew 6.1 GB in 10 min, now 15.8 GB (pid 33188) -
it may be leaking` - in `overlay.log`, in a tray balloon, and in an
amber line in the strip while it keeps growing. A card for it says the
growth in figures, `WINWORD +6.1 GB in 10m, now ...`. Each program once in 30 minutes. A
process each, not a program's sum, so more VS Code windows, chats or
compilers are not a leak; one not running 10 minutes back is not
counted. `overlay.leakGB` sets the amount; 0 turns it off.

**It starts again when it holds too much.** On Windows, at 100 MB or
more (`overlay.restartMB`), 50 MB over the least it held from 30 minutes
in and an hour up, the overlay restarts as it does for an update, once
nothing is under way, and `overlay.log` says why. Something under way
holds the restart for 10 minutes at most. That forgets the unread
dots, a reset ask's phone alert still waiting for you to be away, and
when the tray last spoke of memory. `overlay.restartMB` sets the figure;
0 turns it off. On a Mac it does not restart for memory at all: no real
Mac has been measured.

**It stays up when it cannot be updated.** When the overlay cannot save
its snapshot for 20 seconds (a full drive, another program holding
`data/overlay.json`), the panel keeps the last one and says `the overlay
has not updated since 23:12`: a line in the strip, the red `!` in
Character view. It goes with the next snapshot.

**It pages your phone when it, or the drive, is dying,** on Windows. A
full drive stops everything that writes: the overlay cannot save its
snapshot, and the phone alerts that go through a file fail
with it, just when you need to know. A dying page uses no file. The host
reads your ntfy topic or JOIN key and device from `config.json` (reading
works on a full drive), and sends straight through `curl.exe`, 5 seconds
at most per try; the overlay's own passes never wait for it, and a page
that failed is tried again, up to 5 times a minute apart. It pages when:

- the drive the `data/` folder is on has under 5 GB free (a heads-up),
  and again under 1 GB (urgent); looked at every 10 seconds, and let go
  once it is 1 GB over the limit it passed;
- the overlay cannot save its snapshot: at once when the drive is full,
  otherwise on the third pass in a row that fails;
- the overlay host gives up (3 unasked ends in 10 minutes), stops
  because its panel will not stay up, or ends after 5 passes in a row
  that panicked; its watchdog ends it after 60 seconds with no pass; or
  it panics (the first time in a run);
- the panel hung for a minute: the host asks Windows whether one of the
  panel's windows still answers (no file read, so a full drive does not
  blind it), ends one that has not for 60 seconds, pages, and starts it
  again; that counts as an exit towards the 3 in 10 minutes after which
  the host stops. A panel with no window at all (hung before it made its
  first, or after its last went) is not caught;
- chatqd panics, its native watcher fails 3 times and is given up on
  or it will not start.

A stop, a close, a restart for an update and the memory restart page
nothing. A dying page ignores quiet hours, being at the PC, `liveAlerts`
and the events list, which gate news; it needs only a ntfy topic or a
JOIN key with a device. It goes at the top priority, the first disk
warning one step below. On JOIN it carries Cyberdeck's icon
(`join.icon`, as an alert does) and its title starts with 🚨. One page of each kind in 30 minutes, kept in
memory (a host that starts again may page again, bounded by its 3 starts
in 10 minutes; the give-up page is marked in `host-starts.json` once sent,
so the shells that try to start a given-up host page no more). `overlay.log` (chatqd's: `chatqd.log`)
says `pager: ready (ntfy, join)` or `pager: no ntfy topic or Join key set
- a dying page cannot go out` as the channels change, and each page's
kind and result, never the topic, key, token or the page's text. The
overlay follows `config.json` as it changes; chatqd reads its channel
once, when it starts. `overlay.diskWarnGB` and `overlay.diskUrgentGB` set the two limits; 0
turns one off. Not covered: a process killed outright, or a power cut,
leaves nothing to page from (FUTURE_WORK.md, "Dying
pages: what they do not catch").

**It stays out of the way.** As a panel it never takes focus; only the
queue's column beside it ([guide-console.md](guide-console.md)) and a card's
message box take the keyboard. The panel takes every click on it, so what is under it is reached by
moving it, or hiding it. Along the top strip runs a bar, always there
while the panel is, with the buttons at its right end. Hold the bar
anywhere off its buttons
and drag to move the panel - the pointer shows the four-way arrow there,
and the plain one over a button, and a press on a button never drags. The
bar is drawn all but clear, so nothing hides the rows' look, and the
panel's opacity fades its buttons with the panel.

**Resize it by its top or bottom edge**: rest the pointer on the panel -
or on the bar, or just outside its edge - for a moment and the edges come;
a pointer just passing over on its way to the window underneath brings up
none. The width is fixed - as wide as a tile - so the sides and corners
size nothing. The pointer turns to the up-and-down arrows, and a line in
the accent colour marks the side it sizes. Outward, the edge first brings in the
open chats not drawn yet - past the row count, or cut by the screen's
foot - a row for each row's height of travel; once every open chat shows,
it adds Recent chats, newest first, a line for each line's height, up to
20, whatever Recent was set to, Off included. Past what there is, the
panel grows no further: it is never taller than what it has to show. Back
in takes Recent lines off first, then rows, down to one row; Recent can
go to none. The side across from the one you drag stays where it is: the
top edge grows the panel upward over its bottom, and by the screen's foot
brings back the rows, then the Recent lines, the foot had cut. Dragged
outward, it never ends with fewer rows, or Recent lines, than were set,
even with fewer chats open; with no chat open, dragging in takes Recent
lines away and leaves the row count as it was. Collapsed, there are no
edges. As you let go, the row count
(`maxRows`) and the Recent count (`recent`) are kept in `config.json`,
each only if it changed, and the panel's place in `overlay-state.json`.
`recent` is one setting: `cyberdeck -Print`
and the phone board show that many too. The edges reach 4 units out from
the panel and 3 in; while they are up, a click there lands on them, not on
the window underneath.

The bar's left end has a **grip**, six dots, and its tooltip reads `Grab to
drag`. The buttons, left to right, ending in the queue's and × as on any
window's caption:
- **collapse** (a chevron): folds the panel to how many chats wait, work or
  sit idle, with the usage gauges under it, and back. On Windows' native
  panel the counts are marks, three to a line: a shield for a permission
  asked, a speech box for waiting, a turning arrow for a reload asked, a dot
  for unread, a struck ring for cut off and can continue, a triangle for
  working and running together, a clock for queued and, last and dim, a moon
  for idle. A count of none is left out, `no chats open` stays in words, a
  rest on the marks says it all in words, and a click on them opens the next
  chat that needs you (**The next chat that needs you**, below) - a drag from
  them still moves the panel. Elsewhere it is one line of words.
  Character view folds only its quest list (**Character view**, below);
- **refresh** (a circular arrow): asks Claude, Codex and Copilot for usage
  now. It turns while it asks, and Claude's gauge's card - the gauge drawn
  while a Claude chat is open - reads `asking...`, then `checked 22:22:01`
  - or why it did not ask. The native panel has no such button: a click on a
  gauge asks (Character view, below). Codex is
  asked through `codex app-server`, a wait after a failure lifted; with
  `-CodexUsage off`, or no answer yet, its figure is what Codex wrote on
  its last run (`last run Mar 13`), and moves only when Codex runs;
- **settings** (the gear): a box of five rows - **Opacity** and
  **Rows** (1-30) on sliders; the theme as Dark, Light or System (System
  follows Windows' own light or dark mode); **Recent**, off, 5 or 10 - a
  count a stretch set to anything else lights none of them; and **Cut
  off**, Continue, Ask or Leave - whether the chats the limit cut off are
  [continued by themselves](guide-queue.md#auto-continue), [asked
  about](guide-queue.md#when-the-limit-is-over) once it is over, or only marked
  (`autoContinue`). A slider applies as it moves, and `config.json` gets
  it a moment after it rests. Opened, the sliders show what the panel has
  now, whatever changed it. The box opens above the panel, its right end at
  the bar's, where the screen has room for it there, else under the bar,
  over the rows; it keeps that side while it is open, and shuts once the
  pointer has been off both the panel and the box for 0.7 s. On a screen
  too short for it either way, it goes to the side with more room and the
  rest runs off the screen;
- **the queue** (the side-panel icon, a box with a line down it, that side
  filled while open; its tooltip is `Open the queue beside the panel` or
  `Close the queue`): opens or closes [the queue's
  column](guide-console.md#the-console) beside the panel;
- **×**: minimizes the panel to the tray, and says once, in a balloon,
  how to bring it back - click the tray icon, or the hotkey. It does not
  close the overlay: **Exit**, in the tray icon's menu (the panel's own
  menus too), does, until you next sign in, and `cyberdeck` starts it
  again sooner (see [a close by hand](#the-overlay) above). With no tray
  icon (`CHATQ_NOTRAY`, or Windows gave it none) the panel could not be
  brought back from the tray, so × closes the overlay.

The rest of the panel never takes a click. The bar, and the edges, are
small windows of their own: the bar shows and hides with the panel - to the
tray and back, out of a full screen's way and back - and the edges go when
the pointer leaves.

**Open a chat from its row.** On a Claude row the tile is the **open**,
and on a Recent line its dot and age, but the panel lets clicks through,
so they take none themselves. Move onto the row and rest the pointer
there for a moment - 400 ms, or what `cyberdeck -ChipDelay` set - and the
chip comes up over it, in a window of its own like the buttons, taking
no focus, in neither Alt+Tab nor the taskbar: a ring lights round the
tile in the accent's colour, its tooltip saying what a click does - open
the chat, or **watch** its run while a queued prompt runs in it - and
a tile has no bin for **delete**: it is swiped away (see Delete a chat from
its row). Press a tile and move it a few pixels up or down to drag the panel, as
from the bar; let go without moving and it opens. A pointer sweeping
across brings up nothing, and it shows once per visit to a row. The ring
comes up on the very tile the pointer rested on, so the first click
opens, however soon. Answers are not on the chip: a cut-off chat's, the
limit's ask's, a reload's and a held task queue's are replies in the
card, below, and need no wait - one lights under the pointer before it
can be clicked. From the click on, till the open ends, the row's mark (a
Recent line's dot) is a turning wheel in Panel view, hovered or not, and a
line in the strip above the panel says on its card - and
the chat's own card says too -
`opening '<title>'`, then `now tracking '<title>'` for 5 s (its window
left behind others too: that is no warning), or
why not, in amber, for 20 s - held, a terminal's, no `code`, no answer in 60 s. Under every
row, no row moves as it comes and goes - a second click lands where the
first did; at the screen's foot its coming takes a Recent line, or the
last row, as any row past the room would. The tray says
the same for all but a plain open. The open runs inside the overlay, so
the chat's window is usually in front within a second, and the wheel
stops once it is (the console's Open runs the same way). Clicked, it:
- asks the window that has the chat to open it in an editor tab of its
  own, or to bring forward the tab that already shows it
  ([the extension](guide-vscode.md#chats-open-in-vs-code-and-the-extension) does it). It
  ends no process. A new tab loads the chat from disk; a tab there already
  comes forward as it is, on the process it has. So a queued run that
  ended while that process lived is not in it yet: click the run's
  **Show it**, or close the tab and open the chat again;
- leaves a chat in the side bar where it is when it is working: nothing
  reaches the side bar's chat, and a tab would start a second process on
  it mid-answer. The window says so; click open again once it finishes. A
  working chat is opened only when exactly one Claude tab here carries its
  label and no other chat of its folder would, since a tab carries no
  session id: one of no title, one whose label another tab shares, and
  one whose title another chat of the folder has - or whose first 24
  characters it has, open or not - are left the same way until one of the
  two is renamed. On a Mac, where the window holding a chat cannot be
  told, so is any working chat with no tab of its own here. A chat idle in
  the side bar does get a tab, a second view with a second process, and
  the window says so and asks you to close the side bar's copy;
- unlocks the editor group holding the chat's tab, when it is the active
  group and holds Claude tabs alone. Claude Code locks the group it makes
  for its tabs (`claudeCode.lockEditorGroups`, on by default), and the next
  file you open would go to another group. A group holding other editors is
  left as it is, and so is every group when `claudeCode.lockEditorGroups`
  is set to `true` in any settings scope - that lock is your choice. Claude
  Code's own **Open in New Tab** still locks the group it starts;
  `"claudeCode.lockEditorGroups": false` in VS Code's settings stops that;
- asks at startup, while `claudeCode.preferredLocation` is unset in every
  settings scope, to set it to `panel` in your user settings, so Claude
  Code's own opens land in tabs too and no chat is held in the side bar.
  **Not now** asks again next start, **Don't ask again** stops it; a value
  you set yourself, `sidebar` too, is left alone;
- brings that window forward with `code -n <folder>`: VS Code raises its own
  window on that folder, or opens one, which shows the chat as it starts.
  `-n` keeps it from reusing an unrelated window. `code` is the one beside
  the VS Code that is running, else the one on PATH, else where VS Code's
  installers put it; `CHATQ_CODE` overrides all three. Nothing moves the
  pointer, types or activates a window;
- on a chat a queued prompt is running in, is **watch** - an eye in the
  console, the ring's tooltip on the panel - and opens the
  run's [live view](guide-vscode.md#a-queued-run-takes-the-tabs-place) instead - in the
  window its run took the tab of, else the one on its folder - and brings
  that window forward the same way. A tab would load the chat part way
  through the run, a second writer beside it. The tray says `its live
  view opens in VS Code`.

**On a cut-off row** the chip is the ring alone, and the card has the
answers, as two replies at its foot, whatever [auto-continue](guide-queue.md#auto-continue)
is set to: **Don't continue** while a continue it queued waits - it
removes that continue, and this cut-off is not queued again - else
**Continue from where you left off.**, which queues one you asked for.
With auto-continue off or asking, its card says only `resets 13:00` after
the cut mark, and the continue is still there. A chat a terminal's
`claude` holds gets no continue, in any mode: Claude Code's own wait
continues it there, and a continue queued too would be a second writer.
Nothing stands outside the panel for a cut-off row, so the card sits
beside the panel with only its usual gap. A reply is clicked when it goes
down and up on the same bubble, and takes no chat's unread dot away. The
tray says what was done.

**The other answers are replies in their cards too,** clicked the same way:
**Continue 3** and **Leave them** on the limit's ask, **Reload** (or
**Reload anyway**) and **Later** on a reload's line, **Go on** and
**Clear** on a held task queue. The card stays and the reply says it is
sending until the answer is taken; the ask's and a reload's card then goes
with its line.

**What a chat is doing, from its row.** On Windows, as the chip comes up
on a row, a card comes up just beside the panel: level with the row, on
the panel's right where it fits there, else on its left, and on the
screen. A usage gauge's card comes up there too. It goes as the chip
does, 500 ms after the pointer leaves the row and the card (back on either
within that, it stays). A queued prompt's own row
gets one too, and so does a line of the strip above the panel; none comes while the settings box
is open or the panel is being dragged, and in Panel
view folded only a gauge's or a strip line's does. Like the chip it takes no focus and is in neither Alt+Tab
nor the taskbar. It is read, and a click on it opens the chat - but for a
run of calls' chip and a reply, which do their own. It has the panel's look and opacity, and is shaped as a speech
bubble with its tail at the row's middle. It says:
- whose it is, the row being its tile alone: the chat's project, bold in
  the project colour, on a line of its own, and under it its title, two
  lines at most; under them, dim,
  what the row's words say that the line below does not - a queued
  prompt's place, say - then a rule;
- the git branch the chat's folder is on now, behind a branch mark: its name,
  or for a detached HEAD a commit mark, the commit's seven digits and
  `detached`;
- how full its context is: a mark of three lines, a bar filled with the share
  used, and `155k / 250k`; amber from 30% left, red from 10%. Two arrows
  squeezing a line, before the figures, say that the bar's end is where the
  chat compacts (`autoCompactWindow` set in Claude's settings); without them
  it is the model's whole window. Codex
  writes its window's size down; Claude Code does not, so it is taken from
  the model: 1M for Opus 5.5 and 5.6, Fable 5.1 and 5.2 and Haiku 5.5, 200k
  for Haiku 4.5. Another model's chat has the mark and `155k` alone, with no
  bar, until it has passed 200k itself. A turn can go past the point where
  Claude Code compacts, so the bar may stand full for a while; after a
  compaction there is no figure until the next answer. An Antigravity chat has
  the branch alone. The branch and the context share a line only where both
  fit. Character view draws the marks solid, keeps the context on a line of
  its own under the branch, and draws the bar as memory cells, the RAM pips
  of its gauge card, twenty of them; the mark of three lines stands only
  where no window size is known. In Panel view, resting the pointer on
  either says it in words
  (`branch main`, `38% left before compact (155k of 250k)`), and a click
  there opens the chat as one anywhere on the card does.
  Beside the branch is the mode the chat is in: Claude's `Default`, `Accept
  edits`, `Auto`, `Plan`, `Bypass`, `Manual` or `Don't ask`, Codex's `Read only`,
  `Workspace write` or `Full access`. It is red where nothing is asked before
  a call runs: `Bypass`, and full access with Codex's approvals at `never`. A
  running queued job says the mode of its run. A mode you change shows once the
  chat writes it down, at its next turn at the latest. Antigravity and Copilot
  CLI write none down for a chat you run yourself, so their cards say none;
- how far its todo list has got, while items are left: a cell a task, the
  done ones lit, then the task's name (Panel view's tooltip says
  `TASKS 1 of 3`). Past twelve tasks it is **TASKS** and words,
  `1 of 13 · Writing the card`;
- **RUNNING**, on a Claude chat with agents, workflows or commands out:
  `2 agents · 1 command`. Click it for a row each, the agents first: the name,
  the model and the tokens in its context (`Sonnet 5.6 · 88k`), and how long it
  has run, the chat's own model and tokens over them. Five rows at
  most, then `+N more`. Character view draws it as the **DAEMONS** of the
  game's breach screen: a slot each, with the model's two letters (`HK` Haiku,
  `SN` Sonnet, `OP` Opus, `FB` Fable, `AG` another, `WF` a workflow) or empty
  and dashed for a command, five and then `+N`. The rows take their room from
  the talk, so the card stays as tall. With nothing running the talk has the
  line's room too, so every chat's card is as tall. Click its top line to fold it;
  every card comes up with it folded. It only shows them: nothing here stops
  one;
- then the chat as it went, oldest first, in the phone's message
  bubbles in both views: Claude's at the left, yours at the right, each
  with its time beside it, small and faint: `14:05`, `Tue 14:05` within
  the week, `Oct 3` before. Your prompts are three lines at most,
  Claude's words five. Between them, in the order they happened, every
  tool call the card read (up to 40, the newest) in a small bubble of
  its own at the left, the tool and what the call said it was for (its
  `description`), else a file's name, else what it works on:
  `Bash  Show the changed files`. Two calls or more in a row are one chip,
  folded: `▸ 6 calls · Bash ×4 · Edit ×2 · Read`; click it to open the run
  out (`▾ 6 calls`, then a bubble each) and again to fold it. The click
  does not open the chat, and the runs fold again with the card;
- at the foot, the newest of it, what the chat does now. At work, a
  queued prompt's run too, it is one more small bubble after a mark, the
  tool call going and how long it has run: `▶ Bash  Run the tests · 0:42`,
  a file by its path from the chat's folder; or between calls
  `▶ Working · 2:10`, how long the chat has been at it. Else it is under a
  word in its state's colour: **WAITS**
  and what it waits on - `Allow Bash` and the command, `Asks` and the
  question (not where the card shows the question itself, as below),
  `Plan to approve` and the plan's first line - else the row's words; **FINISHED**, or
  **STOPPED** where you stopped it, and when; **QUEUED** and when it
  sends, these in one small faint line. A cut-off chat's has the cut mark
  in place of a word, then when it is back (`resets 13:00`) or, with no
  reset, why it was cut, and what auto-continue does with it, whole,
  wrapped where it is long (Panel view's tooltip over the mark says
  `CUT OFF`). A chat at work that has [gone quiet](#a-chat-gone-quiet) says
  `QUIET 14m` there in amber, then its call and when that began;
- under all of it, pinned at the card's foot and never scrolling with
  the talk, a cut-off chat's answers as replies not sent yet: sent
  bubbles at the right, one over the next, each as wide as its words.
  **Continue from where you left off.** - what a continue queues - when
  the chat can be continued; while one is queued, that bubble with a tick
  and `queued` and its send time beside it (`queued · 10:31`; no time
  while it waits on the queue or on Claude being back), and **Don't
  continue** under it. At rest they
  are dressed as Claude's bubbles; the one under the pointer lights, as
  a sent bubble with a stronger fill, and both words light the same: the
  colour says what is chosen, not what the words do. A queued one never
  lights and takes no click. A click does what the chip's word did, and
  the card stays: the bubble clicked shows as sent with an hourglass beside
  it (Panel view's tooltip says `sending…`), and none other takes a click, until the chat's state moves on and
  the replies are drawn again. A chat with nothing to answer adds
  nothing: the card is that much shorter;
- last, on an open chat's card, [the message
  box](#write-to-a-chat-from-its-card).

  Your prompt is what you typed: what VS Code sends with it - the file
  open in the editor, the lines selected - is left out, and so is a
  pasted picture; a picture alone shows no prompt, never an older one. A
  queued prompt's card shows what it will send.

#### A chat gone quiet

A chat at work can stop moving with nothing to say so: a dropped connection, a
call that never ends. Its tile stays green. So a chat at work in which nothing
has happened for longer than its running call should take is marked as quiet:

- **Panel view:** a hollow amber ring at the tile's top right, where the unread
  dot goes. The tile keeps its colour, its clock and its place.
- **Character view:** a `?` in the row's yellow quest badge.
- **Its card, in both:** `QUIET 14m` at the foot, the call it is in and when that
  began (`started 14:32`).
- **The phone's board** has `quiet 14m` on the row (Claude chats), and **the desk
  device** the `?` in the row's sign.

| What the chat is in | Quiet after |
|---|---|
| no call | 5 minutes |
| reading, searching or editing files | 2 minutes |
| a command | its own time limit, 2 minutes in Claude Code unless the call or your settings say otherwise, 30 in a queued run; 10 in the other CLIs |
| an agent | 5 minutes with nothing from the agent either, or the time limit of the command it runs |
| anything else, web and MCP among them | 5 minutes |
| a question, a prompt to allow, a wait of its own (`sleep`, a background task it watches) | never |

Of several calls at once the longest counts, and the time this PC slept does
not. It says quiet, not stuck: a slow call looks the same from outside. Nothing
is sent, stopped or reordered for it, and it makes no sound and no push. Look
at the chat, and stop it with Esc there if nothing comes. Windows only.

#### Write to a chat from its card

On Windows, in both views, a chat's card has a message box at its foot, as a
messenger has. Click it and type. **Enter** or the paper plane at the right
sends, **Shift+Enter** starts a new line. The message is queued for that
chat, next in line: a chat at rest gets it at once, one at work when its turn
ends. While you write, the card stays wherever the pointer goes. Esc, a click
on the panel or another program lets it go. What you wrote and did not send
is there when the card comes back, for each chat, until the overlay restarts.

**+** at the left unfolds the choices, over the talk, each a drop-down whose
list opens above it:

- **When:** `Next in line`, `In turn` (after what is queued already), or in
  30 minutes to a day.
- **Mode:** the chat's own, or one for this message. A line under the
  choices says what it means for a run nobody watches. A Codex chat has
  **Sandbox** here.
- **Model,** for a Claude chat: its own, Opus, Sonnet or Haiku.
- **Auto-continue,** for a Claude chat: **Default** (as the settings box has
  it), **Always** or **Never** continue this chat after a limit. It is the
  chat's own setting, kept as you pick it with nothing sent, and stays
  ([auto-continue](guide-queue.md#auto-continue)). **Never** also takes out a
  continue already queued.
- **Files:** **Add files...** opens a file dialog. Ctrl+V in the box takes
  copied files or a picture too. They are copied as you send; yours stay
  where they are.

With the choices folded, a pick that is not the default stands over the box
as a chip, and so does each file; click a file's to take it off. After a send
the picks are the defaults again.

**What is queued** for the chat is one quiet line over the box. Where it
says only when the first one goes, it is marks and figures, the queue's
mark and the count, then a play mark and the time, and Panel view's tooltip
says it in words (`1 queued · sends 13:01`, `3 queued · next sends 13:01`). Any
other stays words: `3 queued · next after #12`, a time with why it waits.
A click on it opens
[the queue's column](guide-console.md#the-console) at that chat's first
waiting message, where it can be edited, sent now or removed.

The line after a send is marks too, over the box: an hourglass while it
goes, then the queued mark and the job's number, and a page mark with the count where
files went. Panel view's tooltip says it in words (`queued #12 for 'Fix
the build' with 2 files (..)`). Anything else - a send that did not go, a
file left out - stays words.

A chat with no session yet has no box.

What looks like a secret in a call's words, a question or a plan shows
as `***`, as on [the phone's permission
page](guide-alerts.md#approve-a-tool-call-from-the-phone) - and so does the word after
`token`, `password`, `session` and the like, even in a question. Your
prompt and Claude's words are as written, and so are the words and choices of
[a question the card shows itself](#answer-a-question-from-its-card).
The card reads the end of the chat's
transcript as it comes up - the last 256 KB, or more while one line is
longer, up to 4 MB - and again on the panel's 2 s pass only while it
shows and the transcript grew. A Codex or Antigravity row's card shows its
talk and calls the same way, read from the file its job names, but no todo
list.

#### Answer a question from its card

When Claude asks you a question (`AskUserQuestion`), the chat's card shows
it, in both views. The question stands as Claude's words, and the choices
stand in one bubble of yours under it.

- **Tick.** Click a choice. Where a question takes one, another click moves
  the tick, and a click on the ticked one clears it. Where it takes several,
  each click ticks or clears. Several questions stand one under the other.
- **Send.** Once every question has a tick, press the bubble and hold for
  0.8 s. `Hold to send` stands over it and a gauge fills. Let go early, or
  move off the bubble, and nothing is sent. A card that has just come up or
  moved takes no press for 600 ms.
- **Type another answer.** The box says `Or type another answer`. Enter or
  the paper plane sends your words as the answer, 500 characters at most.
  With several questions, tick the others first: the words answer the one
  left. A message with files, or with a pick under **+**, is an ordinary
  queued message, and so are words you began before the question came.
- **Scroll.** Under a long talk the choices scroll with it, so the card is no
  taller for a question. Scroll up for the question's own words.
- **What you ticked** stays while the card is shut, until the question goes
  or the overlay restarts.
- **If it is not taken,** the card says why, and the tick or your words are
  still there.

It can be answered here for Claude in VS Code, with a phone paired and
`chatnotify -Ask on`, while chatq's ask hook holds the question
([the phone's answer](guide-alerts.md#answer-claudes-questions-from-the-phone)). The phone does not have to be at
hand, and can still answer. Its tap after yours is told `already answered
at the PC`.

Otherwise the card only shows the question and says why. For Claude in a
terminal and for Copilot CLI it says `Answer it in the terminal.` A question
with no choices, as Copilot CLI may ask, is its words alone, with no reason
said. Copilot Chat, Codex and Antigravity questions are not in the card. A
permission is not answered here.

**Delete a chat from its row.** In the Rust host's Panel view, swipe it
away: press a tile or a Recent line anywhere and drag it sideways, either
way. The row slides
within its place with the pointer, and the space it uncovers shows two
blocks side by side from the first move: a grey one with three dots beside
the row, uncovered first, and a red one outermost with a black bin, as Gmail
shows a swipe to delete. Past 45% of the panel's width both are whole; let go
there and the row stays open on the two blocks. Click the red one and the
chat is deleted, as `chatrm` does (on Windows into the
[Recycle Bin](guide-find-delete.md#deleting-a-chat)), with no second ask - the
click is the decision - and the row slides out and the rows below close up
(with Windows' animations off it just goes). Anything else shuts the open
row and springs it back, nothing deleted: a press elsewhere on the panel,
Esc, or a swipe on another row. Let go short of the red and it springs
back at once. A chat at work, waiting on you, open in a terminal, or with a
queued prompt running swipes open too, but its bin is faint (locked),
dragged or open: a click on it deletes nothing and says IN USE at the
panel's foot for 5 seconds. Moving mostly up or
down still drags the panel, and a press that does not move still opens
the chat. The tile has no bin, so the panel is narrower by it.

**The next chat that needs you.** On Windows' native panel, the title of a
project with a chat that needs you takes a click. It looks as any other
title does, with no mark and no count, for the rows under it say the same.
In Panel view the pointer turns to a hand over it, and the tooltip reads
`Open the next chat that needs you here`, with `All projects:
Ctrl+Alt+Shift+U` under it while the overlay holds that key.

- **A click on the title** opens that project's next one. The title of a
  project with nothing that needs you does nothing on a click; a drag from a
  title is the pull or the panel's move, as before, and a click that shuts an
  open row or slot does only that.
- **A click on the folded panel's marks**, or **Ctrl+Alt+Shift+U** from any
  program, does the same over every project.

It opens the chat that has waited for you longest, a queued prompt that needs
input among them; then the cut-off ones that will not go on by themselves, then
the finished ones you have not read. Again, it opens the next one, and a chat
that began to wait meanwhile comes first; past the last it begins again, as it
does after a minute's pause. The titles and the key walk one round together.
VS Code tasks, snoozed chats and those that only run or queue are left out.
Where none of them can be opened from here, the panel's foot says why, or a
balloon while the panel is hidden. Character view's titles take the same
click, and it has no tooltips. While its quest list is folded, each title with
a chat that needs you says so: after the name, the mark and count of the most
urgent kind there - a speech box for waiting, a struck ring for cut off, a dot
for finished and not read - in the colour of that view's rows of the kind
(yellow waiting, green cut off, red unread). A long name is cut short, never
the count.

**Start a new chat.** The Rust host's Panel view groups the chats by
folder, in Character view's order, under a faint divider naming the
folder, even when there is only one. A folder whose VS Code window has no
chats shows as a divider alone; with no room left, such a divider is left
out. Chats with no folder group under their project's name, or `OTHER`
with none; such a group cannot start a chat (its **+** is locked, and
Character view shows it no `(new chat)` row). Rest the pointer on a divider
and a **+** shows at its right end, with a tooltip; a folder with no chats
has it always. Click it and an empty Claude Code tab opens in that
folder's VS Code window, where you type the prompt. Or press a divider and
drag it up or down: a slot opens under it with a **+**, as a swipe opens a row's
menu. Let go past one row's height and it stays open, short of that it
springs back. Its **+** does the same. Esc or a press
elsewhere closes the slot. In Character view, rest the pointer on a
project's title, or on a thin zone just under its last chat, and a faint
`(new chat)` row shows there; its card has one key, **NEW CHAT**, and a
click on the card opens the tab. (A click on the title itself opens that
project's next chat that needs you, above.) While it opens, the row's box turns
into the open wheel. The row shows only where it fits. `code -n <folder>` brings the window forward, or
opens one. **Only a window on exactly that folder takes it:** a window on
a parent folder, or with several folders, does not, so a second window
opens on the folder itself, as when opening a chat. If no window takes
it in 30 seconds, the balloon says so (`24` in `overlay.log`, `no-taker`
in `watcher.log`; a window started later then opens nothing). With
VS Code's `code` command missing or failing it says so after about 3
seconds (`40`, `41`), and a folder gone from disk gives `50`. `27` is a
window that took it but reported no tab within 12 seconds (its Show log
says why). Esc is read whichever window has focus. One open runs at a
time. A chat started this way is an
ordinary Claude Code chat, listed and opened in tabs like any other. The
console's and the phone's **+ New chat** still queue a `claude -p` job.

The console keeps **delete**, the bin, at the row's right end - `chatrm`
without the typing. The first
click only asks: the bin turns red and **sure?** shows beside it for 4
seconds, and a second click on it deletes the chat and what it leaves
behind, as `chatrm` does. The second half of a double-click is no answer.
In the console the bin stays where it was clicked: **sure?** shows on its
side away from the row's edge, and **Delete** on the chat the keys stand
on does what a click on its bin does, twice to delete (a held key is one
press). On a chat at work, waiting on you, open in a terminal, or with a queued
prompt running in it, the bin is faint and takes no click - it stays in
its place, so it never moves. It is asked
again as the click lands: a chat that started working since, or that a
queued prompt holds, is kept (`chatrm -DropJobs` drops the prompt first). The
line at the panel's foot says what was done - a bin and the title for 5 s, its
tooltip the whole words - or why it was kept, in amber for 20 s. A VS Code tab
of the chat closes, and the window offers a reload, since its chat list is
cached, as after `chatrm` ([A deleted chat's tab](guide-find-delete.md#a-deleted-chats-tab));
the panel has no undo, and on Windows the chat is in the
[Recycle Bin](guide-find-delete.md#deleting-a-chat) - `chatarchive` is the way
to put a chat away and keep it.

**The row's menu.** Click the grey block's dots and a menu opens under
it, the row staying open: **Mark read** or **Mark unread** (the unread
dot, for a chat a process holds or a tab has open; one in the middle
of a turn has no dot to put on, but a dot on show can always be taken off,
also while the chat's background work runs), **Snooze**
(1 hour, 4 hours, or until tomorrow, 08:00), **Open**, **Queue a task...**
(only while a VS Code window has the chat's folder open), and **Archive**
(`chatarchive` for a Claude chat not in use; a chat open in a VS Code
window has its tab closed, as a delete does). What the row cannot take is
greyed, and its tip says why. Snooze and Archive slide the row out over
grey; Esc, a press outside or the dots again shut the menu and spring the
row back.

**Snooze.** A snoozed chat is off the panel's rows, the counts, the tray,
the HUD and the phone's board, and Recent fills its place, until it wakes:
when its time is up, when it starts waiting on you, or when it goes from
busy or waiting to idle. The list is `data/overlay-snooze.json`, so a
restart keeps it. As it goes, Character view's speech box and Panel view's
strip say it for 5 s as a mark and words: an hourglass, the title and the
time it wakes (`Fix the build · 14:05`, the day too where it is not
today). An archive and a delete show the same way, a box or a bin and the
title; why one was not done stays in words. A title too long for the
strip is cut, never the time. Panel view's tooltip has the whole line. Alerts and pushes for the chat still go out. The tray
menu's **Snoozed (n)** submenu lists them with when each wakes; a pick
brings that chat back now.

The tray says when it could not: someone's own `claude -p` running in that
chat, no job of Cyberdeck's (open it once it finishes), a chat open in a terminal whose window it cannot
show (below), a window that
also has other folders open (shown there, but not brought forward -
`code -n` would open a second one; which windows are on exactly one
folder is read from their titles, a profile's name after the folder's
allowed for), a chat not started yet, or no `code` command. For a chat
Claude Code never lists - every one **+ New chat** made - it says the
window offers it in a terminal instead of a tab, and the unread dot stays;
if that window was not brought forward either - other folders open, no
`code` command, or `code` failing - it says that too, as a warning.
Clicking that chat again while its window's offer waits opens the
terminal at once, from the chip, Watch, the picker or Show it. When no
VS Code window takes the open within about 10 s (3 s with no `code`),
the overlay opens the chat itself with `claude --resume` in a console
window in its folder, and says so (Windows only).

**A chat open in a terminal**, working or not, is never opened in VS Code
as well, or there would be two writers. The click shows the terminal
instead: its window comes forward and, in Windows Terminal, the chat's tab
is picked by its title. Where two tabs have that title neither is picked.
There is no window to show for a chat in VS Code's own terminal or in one
run as administrator; the tray then says where the chat is.

What you pick on the Settings window's General and Skin pages is kept in
`config.json`, like a setting made with `cyberdeck` (the skin pack in
`data/overlay-state.json`); a collapsed panel stays collapsed across restarts.

The panel takes the mouse always: a press on a tile or a Recent line opens it
or swipes it away, a press on its frame, bar or empty space drags it, and in
Character
view the character is always draggable; **Ctrl+Alt+Shift+O**
hides and shows it. The tray icon is the skin's face - the
default skin's shard (a leaning cyan data shard with a yellow plate, on a base plate; the extension's icon too), or the
pack picked in the native panel's **Skin** menu: its `stills/tray.png`, else its tray still
(`skin` in `data/overlay-state.json`) - with a dot at its bottom right in the
colour of the most urgent chat, ringed in cyan in the dark look; its tooltip, starting `Mk.5:`, counts
the chats - those the overlay asks about as `2 can
continue`, apart from the rest `cut off` - and gives Claude's 5 h
percent, with its reset when that is the window you wait on
(`5h 43%, resets 13:00`).
Left-click it to
hide or show the panel; right-click it for its menu.

The panel has one menu for both views. It opens from the tray icon,
from a right click on the panel, its bar or the character, and from the
gear in either view; the panel has no settings box. The overlay
draws the menu itself: a dark plate with a cut corner and a thin red
edge in Character view, the row under the pointer a red plate, and the
panel's look in the theme's colours in Panel view. Items show their tips, **Skin** and
**Snoozed** open submenus on hover, and a click on a head opens it too.
Up, Down, Left, Right, Enter and Esc work it; a click elsewhere, Esc,
losing focus, or the panel hiding closes it. The panel and the
character go on moving while it is open. From the top:
- the ask's two items, while there is one;
- **Open queue** (**Close queue** while it is open), in the tray icon's menu
  only, as the bar has a button for it;
- **Snoozed (n)** while a chat is snoozed;
- the two views, the one on show dotted, with the chord
  **Ctrl+Alt+Shift+D** beside them (the chord switches between them from
  anywhere);
- **Skin**: the skin packs alone, a quick switch, the worn one dotted;
- **End demo**, only while a demo scene runs;
- **Settings...**: the Settings window (below), which holds everything else;
- the version and the hotkey;
- **Exit**, last, after a separator: closes the overlay until you next
  sign in (the native panel's × hides it to the tray instead).

The panel-only build's menu has no views, no **Skin** and no **End demo**.

**The Settings window (Windows).** **Settings...** in the menu opens one
window, its pages listed at the left. **Phone alerts** and **Maintenance**
have several each, as tabs at the top:

- **General**: Theme (Dark, Light, System or VS Code, the default, below),
  Recent chats, Cut-off chats and **VS Code restarts** (Continue or Ask),
  dropdowns; sliders for the panel's opacity (30 to 100 %) and rows (1 to
  30); and **Animations** (On, the default; Off; or As Windows, which
  follows Windows' own Animation effects): the panel and your chats, where
  the Skin page is the character's. The panel-only build has a **Show lines
  in Panel view** tick in place of Animations. Under them, **Queued prompts
  into open chats**, a tick each for Antigravity, Codex and Copilot CLI
  ([what they do](guide-queue.md#into-another-chat-at-work));
- **Skin** (not in the panel-only build): the packs, each with its face, a
  **Remove pack** and an **Export pack** icon, and **Open folder**,
  **Refresh** and **Import pack...** (the plus) icons beside the heading
  (rest on an icon for its name); **Ferris**, a pack to download, or to
  update when yours is older; a **Show lines in Panel view** tick
  (off by default), which shows your skin's line in a card beside the panel
  instead of only a line in the strip above it; a **Character size** slider
  (50, 100, 150 or 200 %, default 150), which scales the character, its tags
  and the bar over it; a **HUD size** slider (the same four), which scales
  Character view's speech box, card, gauges and quests; and **Demo mode**;
- **Desk device**: the round touch display, if you have one (below);
- **Phone alerts**: **Connections**, **Replies** and **Alerts**
  ([guide-alerts.md](guide-alerts.md));
- **Maintenance**: **Export / Import**, one page with both parts,
  **Check**, **Chat history** (with **Back up now**) and **Setup view** (with
  the **Token saver** at its top), all described below.

Longer explanations are tooltips: rest on a setting's name or an icon. A
page's main button (**Export...**, **Import**, **Apply...**, **Back up
now**, or a phone page's **Save**) is at the bottom, beside **Close**; a save
that went through says `saved 14:05` there.

A pick on General or Skin applies at once. With no overlay running it is
saved to `config.json` and takes effect when the overlay starts; wearing a
pack, **Refresh** and **Demo mode** need a running one. Esc closes the
window, asking first where a change on the phone pages is not saved; Ctrl+S
saves those from any page, and Ctrl+Tab and Ctrl+Shift+Tab (or
Ctrl+PageDown and Ctrl+PageUp) go to the next or the previous page, those
on a tab too. A Save
that is turned down or fails, and a close asked for while a Save is on its
way, bring the phone page forward, which says why. A close while a
Maintenance job is writing, or a skin pack job is still open, waits
until it has ended. There is one window: asking for it again brings it
forward, and takes back a close that is waiting. It takes its colours from
the panel's **Theme**.

**The VS Code theme (Windows).** **Theme: VS Code** (`cyberdeck -Theme
vscode`), the default, draws the panel, the Queue view and the Settings window in the
colours of VS Code's colour theme, and changes them as it changes. The
extension writes what that theme is to `data/vscode-theme.json`, so it has
to be this version of the extension, running in your VS Code. The window
you used last decides: of two windows on two themes, the overlay takes the
one you focused last. With VS Code closed the last theme stays; with no
file yet, the stock dark look is drawn, and a line under **Theme** says `VS
Code has not sent its colours yet. In VS Code, run Developer: Reload
Window.` A theme you picked before VS Code became the default stays; **Dark**
is one pick away. It follows:
- the theme's background, text, borders, accent, hover and input colours,
  with your `workbench.colorCustomizations` over them;
- the theme VS Code switches to by itself with the OS's light, dark or high
  contrast setting;
- a high contrast theme's contrast border, as the lines and the accent.

Text too faint to read on its background is made lighter or darker until it
reads, and the state colours (waiting, busy, cut off and the rest) keep
their hues. A theme whose colours cannot be read, one that is not a `.json`
file among them, is drawn as the stock dark or light look, whichever it is.
It does not reach Character view, which keeps its own look.

**The desk device (Windows).** On the **Desk device** page, plug the device
into the PC by USB, type the 6-digit code its screen shows, the WiFi's name
and its password, press the **Pair** icon at the end of the password box,
then tap Accept on the device within 60 seconds (the page shows the way as
three numbered steps: USB, the tap for a code, the 6 digits). The WiFi must be 2.4 GHz, and best one the PC can reach the device on.
The password goes to the device over the cable; the PC does not keep it.
The device keeps the last four networks and joins the one it finds. A
code lives two minutes: tap the device's screen for a new one. **Check the
cable** says whether the device answers and what it has. Once it is paired
the page shows:

- how it is. Connected is one line of marks and figures: WiFi or Bluetooth
  and the address, the battery as a gauge with its percent, and the
  firmware's version (rest on it for the words and the signal). If it is not
  connected, the page says why, in words;
- **Skin**, on the device: the overlay's own (the default) or one pack. The
  **Send again** icon beside it sends it even if the device has it (not in
  the panel-only build, which has the built-in skin alone);
- **Rest after**, how long it is idle before its rest screen: Never, 5, 10 (the default), 30 or 60
  minutes;
- **Chatter**: how much the device's character says unasked. The
  overlay's own level (the default), Normal, Low or Off;
- **Connect over**: WiFi, or Bluetooth without it (the default), WiFi only or
  Bluetooth only. Bluetooth needs no pairing in Windows. It carries the
  chats, alerts and answers; a skin or a new firmware waits for the WiFi;
- **Address**, another one to try: empty as a rule. It is for a device on another
  network: the Tailscale name or address of a computer there, which the PC
  reaches the device through, or the device's own address if this PC has a
  route to it ([below](#desk-device-elsewhere)). Up to four go in it, with
  commas between. Press the icon at its end to save it. While the device is
  looked for, the page says why each computer did not bring it;
- a skin or a firmware on its way to the device, as its name, a bar and the
  percent;
- **Update firmware to ...**, while the device is connected and this version
  has a newer firmware for it. Press it, then tap Install on the device within
  60 seconds. The new firmware goes over the WiFi and the device restarts into
  it. Should it keep crashing in its first minute, the device goes back to the
  one before by itself, and the page says so. A device with firmware older
  than 0.2.0 needs this once over USB;
- **Firmware**, **Character** or **Panel**: which of the overlay's two views the
  device has, while it is connected over WiFi. Pick the other one and tap
  Install on the device within 60 seconds. Its pairing and WiFi stay, and later
  updates keep your choice. It shows once the device has firmware 0.5.0;
- **Add WiFi**, with the **Pair again** icon beside it: on the device,
  hold the character, then tap PAIR OR ADD WIFI for a code.
  With no cable or no PC at hand, a [phone](#desk-device-phone) can add one. The device
  asks you to accept only after you press the button here. A swipe on it
  goes back. It adds a network and keeps the others, four at most: a fifth
  drops the oldest, and the same name again replaces its password. This
  needs firmware 0.4.0; an older one swaps its one network;
- **Forget this device...**, the bin by the device's name. It asks first,
  under the name, with **Forget** and a **Keep it** icon. A device that is
  not connected then keeps its copy: use FORGET THIS PC on it too.

With phone replies set up, the device also asks what the phone is asked: a
permission in a queued run and Claude's questions. The page opens by itself.
Hold **Allow once** for a second, or tap **Deny**; tap an option, and
**Send** where several may be picked. When it says NOT ALL OF IT IS SHOWN,
read the rest at the PC before you allow it. A swipe closes the page without
an answer; a tap at the top of the main screen brings it back.

The character on the device speaks its own lines, as in Character view,
whichever view the PC is in. Its words are typed out; a tap shows them all at
once. Tap it to go on to the next words, and once more to dismiss them. With nothing said, a tap on it opens its question
menu, the one a click opens in Character view. Tap a question, and tap the
answer to hurry it. A swipe, BOOT or a tap on the character closes it, and
so does a minute with no question picked. The device and the PC's character
pick their lines apart, so one event may be spoken by both in different
words. While the PC is away, a tap has the
device say why.

<a id="using-the-desk-device"></a>
**Using the desk device.** The main screen has the character in the middle,
the usage nearest its limit at 10 o'clock, the alerts from 12 and the
chats down the right, each with its sign and its clock. With more than seven,
drag the chats up or down.

| To see | Do this |
|---|---|
| the chats' clocks, larger | tap a chat; tap again to set them back |
| the chats' titles | swipe left from the right half |
| one provider's usage, larger, with its reset | tap the gauge; swipe along the rim for the next one, tap again to set it back |
| every provider's usage at once, and the next reset | swipe in from the gauge; this reads the usage again. Swipe left to go back |
| the alerts, one at a time with its text | pull down from the top, or tap the alert boxes. Swipe sideways for the next one, tap the middle one to open it, swipe up to go back |
| a chat's card, with its last messages | tap the chat in the list of titles |
| the settings, the battery and the WiFi | pull up from the bottom, or hold the character |

The enlarged clocks and gauge shrink by themselves after 7 seconds. When a
provider's usage window begins anew, a line at the lower left says so.

To go back, swipe the page the way it came from, tap beside it or press BOOT.
Most pages close by themselves after a minute with no touch; a permission, a
question and an ask stay.

- **On a card**, drag to scroll, and drag along the right rim for the next
  chat. Pull down at the top of the talk for earlier messages, up to 5 pages.
  **OPEN** opens the chat on the PC. **READ** marks it read, and is
  **CONTINUE** where the chat can go on. Hold **ARCHIVE** or **DELETE** for a
  second. A dim key is one the chat does not offer.
- **An ask to continue at a limit** opens by itself, with its time as a bar. A
  window that wants a reload is a **RELOAD** box among the alerts, for 30
  seconds; tap it to answer.
- **Settings** is a list in groups, like the game's own; drag it for more. Tap
  the left or the right arrow of a choice for the one before or after, and hold
  an arrow of **Brightness** to run on. The rows that end something say
  **hold**: keep a finger there until the row has filled.
  - **Display**: brightness; **Night dimming**, which dims the screen from the
    hour you choose until 7; **Screen off**, after a time of your own or as the
    PC says; **Always on**, a clock in the dark screen's place; animations; the skin, when there is more than one.
  - **Alerts**: **Chime**, two notes when something asks for you, off until you
    choose how loud; mute for the phone alerts, where they are set up.
  - **Connection**: WiFi, Bluetooth or both; **Pair or add WiFi**, from the PC
    or from a phone; forgetting this PC.
  - **System**: **Reboot**, **Power off**, and the firmware, the PC and the
    free storage.

  The battery and the WiFi's strength are at the top. On USB power the battery
  has a bolt through it: it is yellow while it charges and cyan when it does
  not, as when it is full.
- **PWR** turns the screen off and on. Held for 4 seconds it turns the device
  off, as **Power off** in Settings does; press it for half a second to start
  it again. A tap on a dark screen only wakes it.
- **The screen dims** 30 seconds after the last touch and goes dark after the
  rest time, but not while a chat works or waits for you. With a time of your
  own under **Screen off** only your last touch counts. A permission, a
  question, an ask to continue, one more waiting chat or one that finishes
  lights it. The character says which one finished.
- **Always on** shows a dim clock where the screen would go dark: **Plugged
  in** only on USB power, **Always** on the battery too, which then lasts less
  long. It has the time, the next usage reset with the time left to it, and the
  battery as a ring along the rim. The first touch only brings the character
  back. PWR still turns the screen off. After a start the time shows once the
  PC has been reached; until then there is the battery alone.
- **Plugged in**, the device shows the battery's per cent in a ring for 3
  seconds; a touch ends it sooner.
- **Korean** titles and messages are drawn from firmware 0.2.1 on. A rare
  syllable (뷁) is still a small box.

**When the desk device is not connected**, a red bar runs while it joins the
WiFi and looks for the PC, about a minute at most. Then **CONNECTION LOST**
says why:

| It says | What to do |
|---|---|
| NO WIFI SET | pair it, or add one: **Add WiFi** on the Desk device page, or [a phone](#desk-device-phone). A paired device near the PC connects over Bluetooth meanwhile |
| PC AWAY | the PC is off or asleep, the overlay is closed, or the network keeps the two apart, as guest networks do. On another network than the PC's, see [below](#desk-device-elsewhere) |
| WIFI NOT FOUND, WIFI NOT ANSWERING, WIFI: ... | see that one of its networks is up and is 2.4 GHz; **Add WiFi** on the Desk device page gives it another, or a new password for one it has; so does [a phone](#desk-device-phone) |
| OVERLAY NOT ANSWERING | the PC is reached, but the overlay's chat list has stopped. Restart the overlay |

It keeps trying by itself, and over Bluetooth too where the PC has it: within
about a minute the box closes and the settings say **on Bluetooth**. Once the
WiFi answers again it goes back to it. The page on the PC says the PC's side of it, and
`data/logs/device.log` has both the connection's history and what the device
tells of its own crashes.

<a id="desk-device-phone"></a>
**A new WiFi from a phone.** With no cable or no PC at hand, a phone can add
a network to a device that is already paired. It needs firmware 0.5.0.

1. On the device, hold the character, then tap **Pair or add WiFi**. It opens
   a hotspot of its own and shows a QR code, with the code for the PC under it.
   The chats stop meanwhile.
2. Scan the code with the phone's camera and join. The page opens by itself,
   or from the phone's **Sign in** notice. If neither comes, the device shows a
   second code that opens it.
3. Choose the network, type its password and press **Join**. The phone and the
   device both say whether it worked, and if not, why.

The device keeps the new network with the others, four at most, then goes back
to the chats. The hotspot has a new password each time and closes after five
minutes, or with a swipe. It adds a WiFi and nothing else: pairing needs the
cable. The page is http, not https, so a full browser may warn; what you type
goes over the hotspot's own encryption. Only 2.4 GHz networks can be joined.

<a id="desk-device-elsewhere"></a>
**The device in another place.** The device can sit on another network than
the PC with the overlay. Three things take part: the **PC** with chatq and the
overlay; a **second computer** on the device's network, which needs no chatq;
and the **device**. The second computer passes the PC's connection on to the
device. Tailscale carries it: an app, free for personal use, that joins your
own computers into a private network of their own, called a tailnet, wherever
each one is. The second computer has to be on and awake, with Tailscale
running, whenever you want the device connected. On 2026-12-25 the device
was connected this way between two real networks.

1. At the PC, before the device leaves: **Add WiFi** with the other
   network's name and password. Skip this if both places use the same name
   and password: the device joins either. Once it is there, [a phone](#desk-device-phone)
   can add it too.
2. On the PC, open the **Desk device** page and note the device's name at its
   head: `chatq-` and five characters.
3. [Install Tailscale](https://tailscale.com/download) on the PC and on the
   second computer, and sign in on both with the same account, which puts
   them in one tailnet.
4. In Tailscale's admin console (its web page), under **Machines**, note the
   second computer's name, such as `other-pc`, or its address that starts
   with `100.`. In its menu there, pick **Disable key expiry**, or it drops
   out of the tailnet when its key runs out.
5. Let the second computer pass the connection on, in one of two ways:
   - **It already takes SSH from the PC**, with a key and no password typed:
     there is nothing to do. The overlay goes through it by itself.
   - **It does not:** open a terminal on it (PowerShell on Windows) and run
     this, with your device's name in place of `chatq-XXXXX`:

     ```
     tailscale serve --bg --tcp=47216 tcp://chatq-XXXXX.local:47216
     ```

     It means: whatever a computer of the tailnet sends to port 47216 here,
     pass on to the device. It stays set after a restart
     ([`tailscale serve`](https://tailscale.com/docs/reference/tailscale-cli/serve)).

   Either way, on Windows run `tailscale set --unattended=true` there, so it
   [stays connected with nobody signed in](https://tailscale.com/kb/1088/run-unattended),
   and set the computer never to go to sleep by itself.
6. On the PC, keep Tailscale on, type the second computer's name (or its
   `100.` address) in **Address** on the Desk device page and
   press the icon at its end. The name alone is enough. While connected that
   way, the page says `through` and that name. With a second computer in each
   of several places, type them all, with commas between.

If the page says that the computer **refuses this PC's sign-in**, your user
name there may be another one than here. Run `whoami` on that computer: the name
is the part after the backslash. Type it in the **Sign-in name** box, which
shows under the address, and save it; it is kept for that computer. If the name
is right, that computer does not have this PC's SSH key yet
([Microsoft's steps](https://learn.microsoft.com/en-us/windows-server/administration/openssh/openssh_keymanagement)).
If it says that the computer **shows another SSH key than before** and you did
set it up anew, delete its line from `data/device-ssh-hosts`, or from
`.ssh/known_hosts` in your user folder, and save the address again.

Both ways the device needs no fixed address, so nothing is set in the
other router. A guest network may keep devices apart, and then the second
computer does not reach the device either. Bluetooth does not reach that far,
so this goes over WiFi alone.

While the forward is on, every computer in your tailnet can reach the device's
port, unless your tailnet's access rules say otherwise. What is said there
stays sealed by the keys made at pairing, so only your PC can talk with the
device. Through SSH nothing is opened to them. To undo the forward, run this on
the second computer, and empty the box on the PC:

```
tailscale serve --tcp=47216 off
```

**Another way: a subnet route.** The second computer can instead give the
PC a route to the device's own address. It takes more setting up. Give the
device a fixed address in the other router (a DHCP reservation; below,
192.168.0.31). On the second computer run
`tailscale set --advertise-routes=192.168.0.31/32` (a Linux one needs IP
forwarding turned on first), then approve the route in the admin console
under that computer's **Edit subnet routes**
([setting up a subnet router](https://tailscale.com/docs/features/subnet-routers/how-to/setup)).
Type 192.168.0.31 in **Address**. Pick an address that nothing
on the PC's own network uses, the device itself when it is at home included,
or the two clash. On 2026-12-25 the device's rows came to the PC from another
network this way, both networks using the same address range; the session was
up 20 s after the address was saved.

**Demo mode** (**Settings... > Skin**, Windows only) needs Python 3.8 or
later, and asks
to install it with winget when it is not there. A console of its own lists triggers,
a key each, on this overlay as it is, with your real settings and skin;
**P** there plays an example scene, and Q or Ctrl+C ends it. From a copy of
the repo ([the manual](overlay-demo.md)) you can also make the character say anything and trigger what normally comes
by itself - a gauge moving, usage running out, a chat finishing - without
waiting for it: `py tools/overlay_scene.py --lines on --usage claude 5h 91`,
then `--end`. Every key has a command too (`--trigger 3`, `--triggers`,
`--pause`, `--resume`, `--restart`, `--stop`, `--pick yes`, `--status`), and
`--drive LINE` sends a pointer line such as `hover demo:house` or
`key key:delete`, so a script or an agent can run a whole take with no
console and no mouse.

Collapse, the queue and × (which hides the panel to the tray) are the
bar's buttons, a click on a gauge refreshes the usage, and the tray's
click and the hotkey hide and show the panel. `cyberdeck -Reset` moves it back to the top right.

**Skin packs as .zip files (Windows).** **Import pack...** on the Settings
window's **Skin** page opens a
Windows window for a .zip, checks it, adds the pack to the `data\skins\`
folder of the tool folder and puts it on the character; a pack that cannot
be taken is refused in a box that says why, and where fixing the zip helps,
offers the page that describes the format
([docs/skin-pack.md](skin-pack.md)). A pack with the id of one you
already have is replaced only if you say Yes, and the old one is kept in
`data\skins\.replaced\`; a folder you have been editing by hand (a `.git`,
drafts, videos, a README) is never replaced. **Export pack**, the icon at a pack's right on the same page, saves
that pack as a .zip to share or keep; **Sparky**'s, the built-in's,
saves the built-in skin as a starter named after the file you give it, to
import and then edit. **Remove pack**, the bin beside it, asks and then
moves the pack to `data\skins\.replaced\`; to have it back, move its folder
to `data\skins\` and take the time off its name. The character goes back to
Sparky if it wore that pack. **Download**, the ringed arrow at
**Ferris**, a crab free to copy and change, fetches that pack from this
project's GitHub (2.8 MB), checks it is the very file this version knows,
and wears it; nothing is fetched before you press it, and from then on
Ferris is a pack like the others. A Ferris older than the one this version
knows, or one that no longer loads, has the same ringed arrow on its row:
it **updates** it, keeps the old one in `data\skins\.replaced\` and says
`Updated Ferris to 1.1.0.` The VS Code extension has Import and Export as **Skin pack:
import a .zip...** and **Skin pack: export as a .zip...** in the command
palette (Windows only).

**Export and Import your setup (Windows).** The **Maintenance > Export /
Import** page of the Settings window has two parts, one under the other. The
**Export** part lists what goes in and what is left out and why, then asks
where to save one `.zip`, to carry to another PC. In it: your `~/.claude` items (`CLAUDE.md`,
`settings.json`, `ollama.md`, hooks, skills, output styles, scripts,
memory, plans, agents, commands, rules and `keybindings.json`), each
project's memory, VS Code's user `settings.json`, `keybindings.json` and
snippets, the list of VS Code extensions and of npm globals, Codex's
`config.toml`, Claude Code's plugins, marketplaces and user-scope MCP
servers as a list to reinstall, the tools you tick (installed with
winget) and Cyberdeck's own settings. Tick **Include chat history** to
carry the chats too, so `/resume` finds them; the window then warns that
memory and chats are private and hold whatever passed through a chat's
tools. Cyberdeck never uploads the zip. Logins (`.credentials.json`,
`~/.ssh`, Codex's `auth.json`), caches and per-PC state are never taken.

Secrets are never copied. A value under a secret-looking name (`KEY`,
`TOKEN`, `SECRET`, `PASSWORD`, `AUTH`, `CREDENTIAL`, `COOKIE`, `SESSION`)
in `settings.json`'s `env`, an MCP server's `env`, `headers` and
arguments, VS Code's `claudeCode.environmentVariables` and Codex's `env`
tables, and a token found anywhere in a JSON, JSONC or TOML file, is
replaced with `<removed by Chat Manager>`, and the plan names each one.
Any other file with a token in it (a script, `CLAUDE.md`, a memory file)
is left out and listed with the kind of match and its line, never the
match; **Include anyway** puts it back if you tick it. Cyberdeck's
phone pairing (`join`, `reply`) and every protected value stay behind.
On the Import part the files it would replace and the earlier imports are
one line each with their count: click it to open the list.
When the export is done the window shows the zip's SHA-256, and the
import's plan shows the same for the zip it reads, so you can compare the
two by eye.

The zip carries `chatq-overlay.exe`, an `Import.cmd` and a README, so a PC
with nothing installed can import it: unzip, then run `Import.cmd`, which
opens the window on the Import part with the folder chosen. Cyberdeck's
exe is not signed, so with Windows' Smart App Control on, Windows refuses
it before it runs; `Import.cmd` asks the exe its version first and, when
it gets no answer, says so on the console, with how to turn Smart App
Control off (Windows Security > App & browser control > Smart App Control
settings; some Windows builds cannot turn it back on without a reset), or
to restore the file if an antivirus took it. The reason is in
DEFERRED.md "Signing chatq-overlay.exe".

The **Import** part, below it, has **Choose .zip...**, with a folder icon
beside it, **Choose folder...**, for an export already extracted. Before anything
is written the page lists every file it would write, every value it would
set and every install it would run, with its command line; a zip that tries to write outside its own folder, or is damaged, is
refused whole. Import and Undo import refuse while VS Code or a `claude`
process runs. A project whose folder is not here has its old path, an
arrow and a field: type where your repo lives on this PC and its memory
moves there (`Import.cmd` takes `--map=OLD=NEW` too), and the old home path is
rewritten in the files it writes (VS Code's and Claude's settings, hook
scripts and so on), each listed. `MEMORY.md` indexes, and the plugin and
marketplace keys of Claude's `settings.json`, are merged, not replaced. What
Import would replace is first copied into one dated folder,
`data\backups\import-<time>\`, and **Undo import** puts it back. While a long
step runs, the window's footer shows it with a bar. Afterwards the files are
counted (new, replaced, merged, kept) and a list says what to do by hand: sign
in again, set the stripped keys, install anything it could not. An export from
your own script, `VSCode_init.py`, is read as well. **Import only a zip you
made yourself:** it carries hooks, scripts and settings that run as you.
`chatuninstall -All` refuses while `data\backups\import-*` exists, as it does
while the chat archive holds anything; `-Force` deletes them.

Import writes the Windows privacy and update values you ticked when they
do not stand yet (see **Check and Apply** below; a machine-wide one asks
Windows once, and some installers ask Windows themselves). The token saver
you chose is switched on after your choices are saved (see **The token saver**
below); if that step is refused, the choice stays saved and the line says so.
The VS Code extension opens the same
page with **Chat Manager: Maintenance** and **Chat Manager: Export setup**
(at the top) and **Chat Manager: Import setup** (at the Import part) in the
command palette. The Settings window has it under **Maintenance**.

**Chat history backup (Windows).** Claude Code deletes chats after
`cleanupPeriodDays` (30 unless you set it), and a wrong delete or a dead disk
takes the rest. **Back up now**, on the **Maintenance > Chat history**
page of the Settings window, copies what
changed in your chats since the last pass into a folder, a mirror: Claude's
`projects` (each chat's transcript, its subagent and tool-result folders and
its memory), the archive `chatrm` keeps, Codex's `sessions` and
`archived_sessions`, and, if you tick *Include rewind snapshots
(file-history)*, Claude's `file-history`. Logins (`.credentials.json`,
`.claude.json`, `auth.json`) are never copied, nothing is uploaded, and
Gemini CLI's chats are not in it (DEFERRED.md "History backup:
Gemini CLI chats"). The window says the outcome; the first pass copies it
all, a later one only what grew. A chat that was rewritten or cut shorter
in Claude never replaces the longer copy: the other version is kept once,
dated, under `.kept` in the mirror. A chat you deleted stays in the mirror,
marked gone. A pass over a chat Claude is writing copies it as it stands;
the next pass takes the rest.

The same **Chat history** page shows the folder in use behind a folder mark,
with icons to **Pick folder...**, to **Use the default folder** again
(`data\backups\history`) and to **Open folder**, a *Daily pass* tick, the
*rewind snapshots* tick, the last pass, and
your chats newest first. Each chat ends in a mark for how it stands against
Claude's own copy, and resting the pointer on it says it in words: a tick
(*in Claude*, *in Codex*), a box (*only in the backup*), a ring with a slash
(*shorter in Claude*), a faint cross (not restorable, and why). The daily pass
is off until you tick it; with it on, the overlay looks once an hour and
starts one pass when the last was over 24 hours ago. The VS Code extension has
**Chat Manager: Back up chat history now** and **Chat Manager: Chat history**,
and `chatq-overlay.exe backup run` does the pass from a command line.

**Pick a folder on another drive.** The default folder is in Cyberdeck's
`data` folder, so it protects against a wrong delete, not a dead disk, and
`chatuninstall -All` takes it with the rest (see below). **Do not pick a
synced folder** (OneDrive, Dropbox, Google Drive): the transcripts hold
whatever passed through a chat's tools, secrets included, and the sync
service would upload every one. The page warns, in the warning colour, when
the folder is under one; the pick still stands, it is yours.

**Restore.** The **Restore...** icon on a chat that is only in the backup, or
shorter in Claude, and **Restore all...** first show a plan, one row per chat with
what it would do; **Restore** then runs exactly that plan. A chat goes back
into the project folder your home path names (a repo that lives elsewhere on
this PC keeps its own key), with its subagent and tool-result files and its
modified time. A chat Claude has as long as the backup's copy, or longer, is
never written over (*Claude's copy is newer*); a shorter one is first moved to
`data\backups\restore-<time>\`. Chats show in the panel after a window
reload, as `chatrestore`'s do. A Codex chat goes back to the place it was
taken from, never over a file there, and its row says *unverified: Codex may
not list it*: whether Codex lists a session file put back by hand has not been
checked on a real PC. The archive's own copies (`chatq\archive` in the mirror)
are not restored by this button: the info mark on the page's *Archived chats*
heading says how
(copy the chat's folder into `data\archive`, then `chatrestore`).

`chatuninstall -All` refuses while `data\backups\history` holds a chat
transcript, as it does for the archive and the import backups, and says how
many of each; `-Force` deletes them. A mirror in a folder you picked is not
in `data` and is never touched.

**Check and Apply (Windows).** Open the **Maintenance > Check** page of the
Settings window (in VS Code: **Chat Manager: Check setup**). Nothing is
written by looking. It is one table of all the privacy and update values:
what is ticked is checked here and carried by Export, and **Take this PC's
values** on the Export part ticks the ones this PC already has. Beside each
ticked one is what is set now and what is wanted; what is set now is in the
warning colour where it is not as you chose it (*installed* shows as a tick
there and *not installed* as a cross, the word the mark's tooltip). Under
them, their ticks greyed because they are always checked, are other things
that drifted: `chatq-ask` (installed, or blocked by a managed-only hooks
policy), your hooks that name a script that is not there (read from
`~/.claude/settings.json` only; a relative path or one with a variable is not
judged), old `.pre-restore` copies left in Claude's and VS Code's folders, and
the chat history backup when its daily pass is on and the last one is over two
days old. The first two only report.

**Apply...** takes the rows that do not stand and first shows a plan: each
row's now and wanted, the files it would move, and whether Windows will ask
for permission. **Apply** then writes exactly that plan; if this PC changed
meanwhile it says so and plans again. Each item done then shows a tick and
its id, each failure its id and why. Before the first write the old values
go into `data\backups\apply-<time>\backup.json`. They are recorded, not
undone: **Undo import** does not put registry values, services or PlatformIO's
setting back (DEFERRED.md "Undo import: registry values").
Old `.pre-restore` copies are moved into `data\backups\pre-restore-<time>\`,
never deleted.

**Privacy and update values: each one is opt-in.** Nothing here is applied
unless you ticked it, and each tick changes only what its name says:
- Your user account, no prompt: `.NET CLI sends no telemetry` and `PowerShell
  7 sends no telemetry` (user environment variables), No tips and ads from your
  diagnostic data, No advertising ID, feedback prompts, ink and typing
  collection, app launch tracking, the language list, suggested content,
  the finish-setup nag, cloud search, and
  PlatformIO's telemetry (`pio settings set enable_telemetry No`; it needs
  `pio.exe` installed, else there is nothing to write).
- The whole PC, one **UAC** prompt: Diagnostic data at its minimum (Windows
  Home keeps "Required" whatever it says), activity history, location,
  error reports off (the registry
  value and the Windows Error Reporting service), the telemetry services
  (`DiagTrack`, `dmwappushservice`) disabled and stopped, and the update
  policy: Windows Update downloads updates but installs them, security
  updates included, only when you choose to, and does not restart while you
  are signed in. Windows 11 builds 26100 and later are reported to ignore
  part of that policy, and the row says so.

**The UAC step.** Cyberdeck does not run as administrator. When a plan
holds a machine-wide row, Apply starts `chatq-overlay.exe` once through
Windows' own permission prompt (its name is on the prompt) with the row names
and nothing else; that child writes only those catalog items and answers in a
file. Decline the prompt and the rows of your account still go in, the machine
rows are listed as not applied, and the outcome is *partly*. The child refuses
any name it does not know, and a backup folder that is a link.

**The setup view (Windows).** The **Maintenance > Setup view** page of the
Settings window (in VS Code: **Chat Manager: Setup view**): what Claude Code is set
up with on this PC, and where each thing comes from. Looking writes nothing and
runs only `claude plugin list` and `claude plugin marketplace list`; the
switches below change things only when you press **Switch**. Three
dropdowns are at its top: **Show**, which picks one of seven sections,
**Project** and **Token saver**. The sections:
- **Plugins**: each plugin and marketplace, with its scope and whether it is
  in effect; its **Details** icon shows what `claude plugin details` says.
- **Skills**: your own, the project's and those of enabled plugins.
- **Hooks**: each scope's hooks and each enabled plugin's, with event, matcher,
  command and timeout. Under a managed policy that allows managed hooks only,
  the others say *silenced by policy*.
- **MCP servers** (read from the files, not started), **Permissions** (allow,
  deny and ask rules), **VS Code** (your `claudeCode.*` and `chatManager.*`
  keys) and **Files** (each scope's `CLAUDE.md` and the memory files, each
  with an **Open in VS Code** icon: VS Code's `code` when it is found, else
  Explorer).

**Project** picks one of the folders your chats name, listed by folder name
and path, or none, which shows your user settings and the managed policy
only. Scopes rank managed, local,
project, user. A value that more than one scope sets is shown on each row:
the highest is in effect and says nothing more, the others say *overridden
by* the scope; a rule in one scope's allow and another's deny says *deny
wins*, and a thing that is off says *off*. Secrets are not
shown: a key, token or password in a server, a hook command or a VS Code key
shows as a mark. The managed policy is read from files under
`C:\Program Files\ClaudeCode`; one that arrives through the registry or the
server is not shown yet.

**Switches on the Setup page (Windows).** A **plugin**, an **MCP server** or a
**hook** of your user scope has a tick on its row; ticked is on. Ticking shows
what the switch would do and writes nothing; **Switch** under the section head
then does exactly that. The change is for **new chats; open ones after Reload
Window**.
- A **plugin** goes through `claude plugin disable` and `enable`; it stays
  installed.
- An **MCP server** is taken out with `claude mcp remove`, and its settings are
  kept in `data/setup/mcp-off.json` so **Switch** can add it back. That file
  holds the server's keys in full, because that is what puts it back.
- A **hook** is cut out of `settings.json` as text, so every other byte of the
  file stays. The file is copied first into `data/backups/settings-<time>`, and
  the hook is kept in `data/setup/hooks-off.json`. A `settings.json` that is not
  valid JSON (comments count) is refused and left alone.
- A switched-off server or hook stays in the list, marked *off*, so it can be
  switched back on.
- Not switchable, with no tick: Cyberdeck's own plugins (Check and the
  Token saver switch those), plugins and servers
  of a project, and plugins not installed here. **Skills are read-only**: a
  skill has no off switch of its own, and the one way that might work
  (`claude plugin disable <name>@skills-dir`) has not been seen to work on a
  real Claude Code, so a switch could report success and change nothing.
- **Export setup** carries what is switched off (the server's keys left out, as
  everywhere in an export) and **Import** puts it into this PC's
  `data/setup/`, merged by entry with this PC's own kept, so a server or hook
  you turned off arrives off, not lost.

**The token saver (Windows).** Every time a chat wakes up it re-reads its
whole context, so a wait that wakes it again and again costs more than the
work it waits for: once a Monitor tailing a test log woke one chat 51 times
and read 11.9 million tokens to watch tests pass. The saver stops that kind
of wait and steers the model to a background wait, which wakes the chat once
when it ends. It stops **Monitor** always, and a foreground **Bash** command
that polls (`while` or `until` with a `sleep`), follows a file (`tail -f`,
`Get-Content -Wait`), waits on a process (`Wait-Process`, `Wait-Job`,
`Wait-Event`), `inotifywait`, `watch`, `chatqd run wait`, `chatrun -Wait`, or
sleeps 10 seconds or more. The same command started with
`run_in_background: true` passes. Pick it in the **Token saver** dropdown at
the top of **Maintenance > Setup view** in the Settings window (Off, Warn,
Deny; in VS Code **Chat Manager: Token saver**).
- **Off** is the default, and nothing is installed for it.
- **Warn** (recommended) lets the call run and tells the model to wait in the
  background next time. Claude Code passes that note to the model on a call
  it lets through (checked with Claude Code 2.1.341).
- **Deny** refuses the call and says how to wait in the background. It has
  one known false positive: a command that merely names `while` and `sleep`
  as words (a commit message, a heredoc) is refused too, and there is no way
  past it for that call. Warn never refuses.

It is a hook in Cyberdeck's Claude Code plugin `chatq-ask`, the same plugin
the phone's questions and the checkpoint use, and it runs
`chatq-overlay.exe` from a copy kept at `bin\current\` in the tool folder, so
no release moves it. Turning it on from Off installs or updates the plugin and
a chat started after that has it; a chat that is open needs **Reload Window**.
Warn to Deny and back is taken at once by every chat that has the hook, and
Off silences it at once and takes it out of the plugin. If your Claude Code
policy allows managed hooks only, the plugin cannot hold it: your choice stays
saved and **Check setup** shows the difference. Check also notes another
PreToolUse hook that waits (yours or another plugin's) while the saver is on,
so you keep one. It reads no command text of yours and shows only the script's
file name. If the exe is blocked (see "Signing chatq-overlay.exe" in
DEFERRED.md), Claude Code reports a failed hook and the call
goes through: the saver does nothing until the exe can run. A plain
`chatuninstall` leaves the saver as it is, and says so; `chatuninstall -All`
removes `chatq-ask` and the saver's hook with it. It is also part of **Export
and Import**: the mode you chose travels in the zip and Import switches it on.

**Panel view** - the view the first time the panel starts,
for when someone else can see your screen - is the tile panel alone, no
character, and the panel and the tray look and speak as the plain
built-in skin whatever skin you picked (its lines too, unless **Show lines in
Panel view** on the Settings window's Skin page is on, below). **Character view** is the HUD
below with your skin, the built-in one included, and the skin says how
long Panel view was on. Both work with every skin, the view stays as
you left it across restarts, and picking a skin, from the menu's **Skin** or on
the Skin page, switches to Character view so the pick shows.
Its lines are a line in the strip above the panel unless **Show
lines in Panel view** is on; then the line shows in a card
beside the panel, toward the screen's middle, in the panel's frame with
its words only, every turn at once, one under the other, the card as tall
as they take (a click puts it away), and the strip's line steps aside
while it shows. The card keeps a line for its reading time, 30 s at the
most: one about a chat that waits goes back to the strip's line after
that, and stays there until the chat moves on.
The words are
your picked skin's voice, though everything else in Panel view stays the
built-in's, and they can name your chats.
Panel view folded says how many cut-off chats
auto-continue will continue, `3 cut off (1 auto)`: on Windows' native panel in
the tooltip of the folded marks, elsewhere in the line itself.
`cyberdeck -Unlock`, `-Lock`, `-Reset`,
`-Collapse`, `-Expand` and `-Refresh` do the same from a shell;
the native panel ignores `-Unlock` and `-Lock`.

**Character view.** In Character view, the native panel is not a
panel of tiles but a HUD with no frame: the skin's character in the
middle - the built-in skin's star, or your pack's - with no tags round
it (AUTO, ASK, the notes and MUTE live in the panel, the tray and the
notes) and the panel's bar of buttons along its top. To the right of the
bars (or alone, with no gauges) stand status boxes, a square tile
with two corners cut, an icon in it and a short text above it, its lit
share sweeping clockwise round its edge, in the order MEM, RLD, SVC, `!`:
**memory** when Windows' memory is above 85% used (the lit share the
share used, the text `NN%`, red above 90%) or while a program leaks (the
icon red, the text `LEAK` at or under 85%); a window's **reload ask** for
the 30 seconds it is up (the lit share the time gone, the text the
seconds left; the box goes when it is whole); the **service** box, a
pulse icon in a full ring with no text, while Claude Code or Claude API
(or Codex's CLI or API) is not operational on its status page, red only
for a major outage and never raising `!` ([the badge](#a-service-incident-badge));
and **`!`**, a red tile
with a warning triangle, for a stopped watcher or an error. Resting on a box brings its hover card, a
few words: memory's the share used as cells and a percent, then what
leaks, its growth in figures (`+6.1 GB in 10m`); the reload's the
window; `!`'s the note. While Character view shows, the overlay's own
tray balloons are dropped as well, logged as
`ui: balloon <kind> (character view, dropped)`; Panel view shows them.
Two windows of their own sit at the screen's edges, on the monitor the HUD is on, over whatever is there, and let
clicks through to what is under them; resting on a gauge card or a quest
brings its hover card, with keys under it; the keys' letters work on the
keyboard while the pointer is on the card or on what brought it up. A
gauge brings only its keys, ASK (F) among them: the gauge already says
the rest. **The gauge** is at the top left: one card, for the provider
nearest its limit. Rest the pointer on it and the other providers' cards open
under it, nearest their limit first, edge to edge; the first stays where it
is. They go when the pointer leaves the cards and their keys. A
card has a bar per window, its words at its right: a grey line on top,
the **EXP** line, lit cyan by the share of the 5 h window gone
(`resets at 10:53`; the 5 h reset while one is ahead, else the week's
only in the week's last 5 h, still on the 5 h scale, and no line - the
5 h fully available - otherwise; with no 5 h window, Antigravity's, the
week's reset on the week's scale). When that reset comes the badge levels up as the game's does: it punches, its
letters give way to a rising white chevron, then it floods cyan with
its letters dark, and after about 7 s fades back; a red bar with a cut corner,
**health**, the 5 h window's share left (`5H 70%`), with a yellow piece over
it, the game's adrenaline, while your pace would empty it before its reset -
longer the further over you would land, a quarter of the bar at 125 %, up to
all that is left; a row of 36 teal pips,
**RAM**, the week's (`WEEK 19%`); and a gold line, **stamina**, per model
week (`FABLE 60%`), none when there is none. When a share moves its bar
drops as the game's does: a pale block over the last 10 % lost closes to
a white sliver and fades, and the pips it took go red from the top, one
after another. At 0 % the health bar flatlines (`CRITICAL SYSTEM
FAILURE`, then a skull and `FLATLINED`), and when a 5 h window runs out
the whole screen plays the game's FLATLINED, with a menu: **REBOOT AT
RESET** (auto-continue on), **ASK PER CHAT** (auto-continue asks) or
**JACK OUT** (close, nothing changed). A click off the menu is JACK OUT;
after 60 s it closes by itself and the setting stays. The stamina line
starts under the badge, a gold bolt at its left. While usage is asked the cards
vanish and come back in, as the dialog options do. Red drawings stand
at each card's left, as in the game. **The quests** are at the right, below the top: a
yellow caps header with a crosshair per project (a chat's folder, else
its project, else `OTHER`; the project with the most urgent chat
first) and a row per chat under it - a badge and the title in up to two
lines, with the time Panel view's tile shows at its right in smaller red
figures, always. After those, a header alone stands for each folder of
a VS Code window that has no chat in the list (the `folders` of
`data/open-tabs/`, in [guide-vscode.md](guide-vscode.md)), so a window open on a project with no chat
still shows its name. A list taller than the screen ends in `+N more`,
cut by the same rule as Panel view's rows (`maxRows`, in the settings
table), and then draws no header alone. Recent lines are not in it.

**The quest list folds.** The bar's collapse button (the menu and
`cyberdeck -Collapse` too) folds this view's quest list and nothing else:
the character, the gauges, the pickup log and the notes stay. What is left is
one title per project with chats, in the same order - no rows, no
`(new chat)` row, no project without chats - each with what its chats need
(**The next chat that needs you**, above); a project that needs nothing is
the name alone. A click on a title with a mark opens that project's next
chat. Where the titles do not all fit, `+N more` counts the projects left
out. Picking a chat in the console, whose card stands by its row, unfolds the
list first. Panel view shares the setting: switching views keeps it.

The HUD curves like the game's: the gauges, the quest list, the speech box
and the bar of buttons are bent as if drawn on a curved visor. At the
middle of the screen they are flat; toward the left and right edges they
lean toward the screen's middle row, a little at a quarter of the way out
and about 9% at the edge. The text keeps its size and stays sharp, moving
in small steps instead of tilting, and everything stays on the screen. The
character is moved with the bend but not bent, and Panel view and the menus
are flat, and so is the hover card, which stands beside the row as it is
drawn. A click lands on what is drawn.

At start a red ring and loading bar stand low in the middle of the
screen the overlay is on until the first data is in (1.5 s at least); a `BREACHING...` chip takes
their place for a moment, then the HUD boots in. The HUD boots in on start and on show, a label that is new or changed
decodes out of random glyphs, and a finished job or a new alert tag
brings a short glitch; none of them plays with Windows' animations off,
or from a click. The hover card is in the HUD's style, with the HUD's
colours whatever the theme. A chat's card and a gauge's appear as the speech
box's dialog does, from the left, with Windows' animations on or off: the
titles play the line's appear, and a card that expands (or a gauge's
bars) plays the reply picker's entrance; a strip line's card slides in.
In Character view a chat's card heads like a quest tracker in the style
of Cyberpunk 2077's: the project as the quest title in yellow capitals,
the chat's title under it as the objective, in up to two lines. No word
names the chat's state; the badge left of the objective does: a yellow
filled `!` at work, a red empty box when it needs you or is cut off, a
green badge with a tick when done, a dim empty box and the objective in
the same red, unlit, queued or idle. Resting on
a row brings this head alone; moving the pointer onto the card expands
it with the chat's todo list, a row per todo, until the pointer leaves
the row and the card. The
one in progress is yellow with a filled badge
and a `!`, a pending one red with an empty outlined box, a done one
plain green. A todo that turns done blinks green for two seconds and
settles; a new one slides in from the right. Past seven rows the done
ones drop off first and `+N more` counts the rest. Panel view's card
keeps its tasks line.

Under that, in either view, the open card shows the chat's talk: up to
ten turns, your prompts and Claude's reply to each, as far back as the
transcript's last 256 KB reaches, as the phone's messages, Claude's at
the left and yours at the right, with the tool calls among them in time
order. The talk is always the same height, however few or many messages
and calls it holds: it opens on the newest, at its foot, with a scroll
bar at the right (in Character view the game's, a red thumb on a dim red
line); **turn the wheel over the card** to scroll back to older
turns, and down again to the newest. **Turn it up once more at the
top** for ten earlier messages, back to the chat's start: `Loading
earlier messages…`, then the earlier ones above what you were reading,
which stays where it was; `Start of chat` at the end. Scrolled back, a
rounded square button with a down chevron floats over the talk's lower
right (in Character view a cyan one, edged red, two corners cut as the card's
icon box); **click it** to go back to the newest.
The card keeps your place: leave the row, or hover other chats, and that
chat's card comes back where you left it, with the earlier messages you
loaded and the runs of calls you opened, until the overlay restarts. If
new messages came in meanwhile, it comes back that much nearer the
newest. What you answered Claude's question shows as your message, one
answer a line. Each message shows whole, its paragraphs
kept; a code block shows as one line, `[code, 3 lines]`. Where Claude
Code compacted the chat, a centred line gives its own words and time,
`Conversation compacted · 13:02`; the talk reads straight across it,
since a compaction keeps every earlier message in the transcript. A
Codex job has no transcript here, so no earlier talk.

A cut-off chat's card has its answers at its foot, under the talk and
what the chat is doing now, as the phone's reply options: sent bubbles
at the right, unsent, **Continue from where you left off.** and, while
that is queued, **Don't continue** under it. The one under the pointer
lights green and a small cyan disc with its place's number, 1 or 2,
stands left of it - a marker only, the number keys do nothing yet; a
click sends it. The keys stay under the card, as before.

**The quest list takes no click.** It is large, so the pointer goes
through it to whatever is under it, rests and all; resting on a quest
row still brings its card. **Click the card** to open the chat in VS
Code, as a tile's open does, and the row blinks again (a click on a
reply sends it instead). Under the card is
a row of keys in the game's style, a cyan disc with a letter and the
name in red capitals: **OPEN**, **READ** or **UNREAD**, **ARCHIVE** and
**DELETE** - Panel view's row menu without Snooze, and the bin. Delete
takes what the chat leaves behind too, no second ask. A key the
chat cannot take now (DELETE or ARCHIVE while it works, waits on you or
runs in a terminal; READ on a chat that is neither running nor open in
a VS Code tab) sends
nothing: it blinks three times, fast, and stays dim while the card is
up. A stage tag's card has the same keys.

The keys' letters are the game's and the keyboard's: **F** OPEN (ASK on
a gauge's card), **R** READ or UNREAD, **Z** ARCHIVE, **X** DELETE.
While the pointer rests on the card, those keys press them; anywhere
else they type as ever. ARCHIVE and DELETE are **held**, by the mouse or
the key, for 0.8 s, and have a dim ring with a notch at its top round
their discs: the ring lights from the notch round, and the chat goes as
it closes. Let go before, and nothing is done. If another program
already holds one of those letters as its own shortcut, that key does
not work on the card; the click and hold still do.

A deleted quest brings a **QUEST COMPLETE** banner at the screen's left
edge, a little above the middle, for about 8 seconds, as the game ends
a job: a red `CONNECTION` header types out, a gold data shard flies
together piece by piece, a green shield pops in large and settles, the
words type out behind a green block and the chat's title comes under
them in glowing green capitals (two lines at most); it holds, then
flickers out in steps, the shard and the header going last. With
Animations off the banner shows still for the same time. Only a quest's DELETE key brings it: a delete from
Panel view's bin, a refused key, or `chatrm` from a shell does not. It never
takes the pointer: a click on it lands on what is under it.

A chat new to the quest list brings a **NEW QUEST** banner in the same
place, for about 6 seconds, as the game starts a job: a red
`CONNECTION` header types out (its number is the chat's own, the same
each time), a gold data shard flies together piece by piece, a plus
pops in and an outlined shield closes round it, the words type out
behind a yellow block and the chat's title comes under them in white
capitals; it holds, then the title flickers out, a block eats the words,
a red bar eats the header back and the shard goes last. The chats there
when the overlay starts or Character view comes back bring none. With
Animations off it shows still for the same time.

The banners take turns, so none is cut short by the next: three at most,
the one on included, and past that the oldest still waiting is dropped. A
chat has one waiting at a time, its latest, and a new chat that has left the
list by its turn has none. While the overlay is hidden, as it is under
another app's full screen, they wait, and one that was on goes on from where
it stopped. A switch to Panel view ends them all.

**Two chats on one file.** When two running chats, of one provider or two,
have edited the same file, each has a small yellow triangle left of its
clock in the quest list (left of its cyan pips, when it has agents running).
Rest the pointer on the row: the card says `total.rs is also edited by` and
the other chat's title. It counts what the chats and their agents wrote with
their edit tools since they were started, not what a shell command changed.
Claude, Codex, Antigravity and Copilot chats all count, in VS Code or in a
terminal. A Copilot chat with no row
(the limits, at this page's end) marks the other chat only. A chat's edits
stop counting when it commits, or 2 hours after the last one. Copies of a
file in two worktrees are two files, and one in a folder the repo's
`.gitignore` names does not count.

**The pickup log.** At the screen's lower left, below the banners, a line
types out for each thing a running chat, or an agent of it, has done, whichever
of Claude, Codex, Antigravity and Copilot it is and wherever it runs:

| line | when |
|---|---|
| `COMMITTED:` | a commit, with its subject |
| `PUSHED:` | a push, with its branch |
| `CREATED:` | a new file it wrote, not one a command made |
| `FORCE PUSHED:` (red) | a push with force |
| `DELETED:` (red) | files a command removed, or a branch deleted on the remote |
| `INSTALLED:` (red) | packages or programs, by name |
| `OUTSIDE REPO:` (red) | a file it wrote outside its folder and that folder's repo, each once |
| `NEW 5H WINDOW:` | a provider's 5 hour window began anew; `NEW WINDOW:` for one that has none (Copilot, Antigravity). In Panel view too, where it is the log's only line |

Only what succeeded is there, and a command sent to the background only once
it has ended. A Copilot chat with no row can be up to a
minute late, as VS Code saves its commands' results that often, and resting on
its line brings no card. Files written or removed in the temp folder are
left out, and so are the plans and notes a program keeps in its own folder and
new files in a folder the repo's `.gitignore` names. The
newest is at the bottom, five at most; each stays 12 seconds and fades, and stays
longer while the pointer rests on the log. Resting on a line brings that
chat's card; the log takes no click. It gives way to the speech box when that
stands in its place, and what was done before the overlay started, or while
Character view was hidden, is not shown. With Animations off nothing types
or fades.

A quest archived with the ARCHIVE key under its card brings a **QUEST
FAILED** banner in the same place, for about 6 seconds, as the game fails
a job: NEW QUEST's banner in red, a cross in its shield. An archive from
Panel view's row menu brings none.

Rest the pointer on a quest row for its card, or on a tag for its
chip and card, as on a tile. The character's lines float beside it in a box with a line
to its mouth, `Name:` first in cyan and the words in a warm white (a
warning's name in red), typed out letter by letter; a click shows them all at
once, and the next one hurries the box on. With no line
up, the box says the host's status, or asks about the chats the limit
cut off with **Continue 2** and **Leave them** under it: click one, or
click the box once and then press **1** or **2** (or the up and down
arrows) and **Enter**. The HUD never takes the keyboard by itself - it
has the keys only after that click, and only while the box waits on a
choice; click any other window and the keys are that window's again.
The ask's hover card is the game's confirm dialog: the question, a timer
in its foot, and two answers, `1 CONTINUE 3` and `2 LEAVE THEM`, that only
show the keys - answer in the speech box. Right-click the
character for the menu (Panel view, Skin, Settings... and the rest). The
panel's bar of buttons stands along the HUD's top, always, in the HUD's
style: collapse, the gear (it opens the menu, which has
**Settings...**, as it does in Panel view), the queue's
button and close (which minimizes to the tray). Drag
the character to move the HUD; there is no lock to pin it. There is no edge to drag
for rows (the Settings window's General page has them); collapse folds the quest list alone (above). Switching to Character
view, or back to Panel view, is a short fade, always. With the Settings
window's **Animations** Off - or As Windows, and Windows' **Animation
effects** off (Settings, Accessibility, Visual effects) - the box comes
and goes at once and the HUD holds still. On, the default, ignores
Windows' setting. "Windows' animations off" below means either.

The line for **all chats idle** (nothing at work or waiting for 5 minutes)
is said at most 6 times a day, 45 minutes apart.

Click the character - press and let go without moving - and it talks with
you: its box shows up to five questions, gold ones about your work and blue
ones just for fun. Click a question, or click the box once and press its
number (**1** to **5**) and **Enter**. Usage reads every usage window with
when it resets, chats names the ones that need you, are cut off or are
working, and the machine reads its memory and the data folder's drive.
Tokens reads what you spent today, this week against last week, what the
prompt cache saved, the busiest hour, the top project and model, and the
next 30 days at this week's pace. The question you pick stays lit a moment and is cut, the box stays empty a
moment, and then the character talks on by itself, one box after another, without
asking anything more: a box is held as long as it takes to read, and a
click on it hurries it. When the talk's last box is done it
closes. Esc, a click anywhere else or another click on the character closes
it early, and a second click on the character opens the questions again.
The built-in skin asks the first four plainly; a skin pack can write its
own, with the user's own lines in them (docs/skin-pack.md, `dialog`).

The token figures are summed from the Claude transcripts by the native
host, so a host until its first sum is in has none, and the character says so. A cost is Anthropic's list
price for the same tokens: what they would cost on the API, a comparison
and never your bill, since a plan is a flat fee. The prices are built in; to
change one, or add a model the table lacks, put a `data/prices.json` in the
data folder (the shape is in docs/skin-pack.md, `tokens`). A model with no
price leaves its period's cost unsaid, and a prices.json that does not
parse leaves every cost unsaid until it is fixed. Unasked, the character
also says the day's first figure, a heavy day (twice the rest of the week's
mean day) and the day's end, each at most once a day. A skin pack's small
talk can name the same figures at random moments (docs/skin-pack.md,
`talk[]`).

Every line the character says by itself or at a poke is written to
`data/logs/lines.log`: the day and time, the skin and its version, the
event (`talk` for small talk) and the words as shown. Past 1 MB it is
erased and begun again. The words can name a chat by its title; a talk opened by a click
is not logged.

**How live "live" is.** Claude Code caches its usage in `~/.claude.json`, but
only when a window opens its usage view. So that copy can be hours old: on the
machine this was written on it said 55% while the account stood at 79%. The
overlay asks Claude's usage endpoint itself, the same one `/usage` asks:
- every five minutes while any chat is working;
- every fifteen while all are idle, since nothing moves the figure then;
- straight after a window resets;
- when you press refresh, click a usage gauge (native panel), or run
  `cyberdeck -Refresh`.

In the native panel, a click on a gauge asks - press and let go without
moving; drag from it and the panel moves instead. That is Panel view; in
Character view the gauge cards let clicks through, and the ASK key under
a gauge card's hover card asks. While the ask is out Panel view's
gauges' fills pulse, fading between about half and full over a second, and
stand still when the answer is in; Character view's gauge cards vanish
and come back in instead. A gauge's hover says it is a click to ask.

The endpoint is meant for a `/usage` opened now and then. Asked once a minute,
it refused after about an hour, and then said to wait 48 minutes. When it
says how long to wait, the overlay waits that long and says so (`13:25, retry
14:13` at the end of Claude's line on its gauge's card), refresh or not, since asking early only
earns another refusal. The last live figure and that wait survive a
restart. Meanwhile it shows the newest figure it has: its own last answer, or
Claude Code's cached one, with its age.

It uses the login Claude Code saved. The token is read for that one request and
is never stored, logged or refreshed: a refresh would sign Claude Code out. If
the login has expired, the overlay shows the cached figure with its age until
Claude Code next runs and renews it. `cyberdeck -LiveUsage off` keeps it to
the cache.

Codex's figure is asked live too, of `codex app-server` - the server the
Codex panel itself runs - with `account/rateLimits/read`. That starts no
model turn and spends nothing: codex reads its own login and asks, so the
overlay never sees a token, and the login file is left as it was. It is
asked every five minutes while a Codex job of Cyberdeck's runs or a Codex chat
wrote in the last five, every fifteen while Codex is idle, straight after a
window resets, and on refresh. The line ends in the time it was asked, not
`last run`, and the snapshot carries the plan (`free`, `plus`...); a free
plan's one window is a month, and reads `month`. Each Codex home is asked
under its own name. The newest usage snapshot in the session files Codex
wrote to last - it writes one every turn - stays the fallback: shown when it
is newer than the last answer, or when there is none. With no `codex`, no
Codex home, or a codex older than the app-server floor, the overlay asks
again only every half hour or on refresh, and says nothing; another failure
waits 2, 4, 8, 16, then 30 minutes and is logged; a codex updated in place
is seen on the next ask. `cyberdeck -CodexUsage off` never starts it, and
ends an ask already out. `chatqlist`, the phone and the alerts take the
overlay's live figure where it is newer than the rollout's, and only when it
was asked under their own Codex home - the overlay keeps the `CODEX_HOME` of
the shell that started it; the limit check asks for itself
([When it sends](guide-queue.md#when-it-sends)).

Copilot's comes from GitHub, through the GitHub CLI: `gh api
copilot_internal/user`, the answer VS Code's own Copilot status shows, every
fifteen minutes and on refresh. `gh` keeps its own login, so the overlay never
sees a token. With no `gh`, or one not logged in (`gh auth login`), there is
simply no Copilot line; `cyberdeck -CopilotUsage off` stops asking. That
endpoint is GitHub's own, not a documented one, so it may change under it.

Antigravity's comes from its CLI: `agy usage --json`, every 15 minutes
(three times `usageSeconds`, which is 300), again once the bucket's reset
has passed, and on refresh. It starts no model turn and no chat, and agy
uses its own login, so the overlay never sees a token. Only the weekly
bucket is kept, as `week`; the figure is the percent used (100 less the
percent left) and the reset, to the nearest minute. The overlay reads
nothing else of agy's answer (no chat names or ids) and logs only a fixed
word: with no `agy` there is no line and nothing logged, and the next look
is 30 minutes away; a failure holds the next ask for 2, 4, 8, 16, then
30 minutes (Codex's steps) but never asks sooner than the 15 minute
cadence, so the gaps are 15, 15, 15, 16, then 30 minutes. It logs
`antigravity usage: agy did not start`, `agy gave no answer in 20 s`,
`agy exited <n>` or `no usage in its answer`, never agy's own text. A stuck agy is ended with its whole process tree after 20
seconds. The agy is the one in `CHATQ_ANTIGRAVITY`, else
`~/.gemini/bin/agy.exe`. `cyberdeck -AntigravityUsage off` never starts
it, and ends an ask already out. The same figure is what holds a queued
Antigravity job when the week is used up ([Antigravity
chats](guide-find-delete.md#antigravity-chats)).

**What it costs.** One process, `chatq-overlay.exe`, which starts itself
again at 100 MB on Windows unless `overlay.restartMB` says otherwise.
It reads a file again only once that file has changed, and a transcript only from
where it last stopped. The first look at a 20 MB chat reads the last 256 KB.

Settings live in `data/config.json` under `overlay`. `cyberdeck -Theme`,
`-Opacity`, `-Width`, `-Rows`, `-Compact`, `-ChipDelay`, `-Recent`,
`-UsageView`, `-Hotkey`, `-ConsoleHotkey`, `-NextHotkey`, `-AutoStart`, `-LiveUsage`,
`-CopilotUsage`, `-CodexUsage` and `-AntigravityUsage` set theirs and apply
them at once; after editing the file by hand, `cyberdeck -Stop` and start it again. `-Width`, `-Rows`,
`-ChipDelay` and `-Recent` refuse a value out of range and save nothing
from that line, as `-Opacity` does; one out of range in the file is held
to the range.

**The panel and host in Rust.** On Windows and macOS the overlay is
`chatq-overlay`, `chatq-overlay.exe` on Windows (native/SPEC.md 3.10 and 8): one
process that collects the chats, carries out what you click and draws the
panel in Rust and Slint, with the character's art in Character view
(up to 45 MiB for the built-in skin and 64 MiB for a pack, and 17 MiB more
while the built-in's burst between faces plays; held only while that view
shows it). It is the only overlay there is. The console and the Settings
window are the exe's own. Measured on this PC, the console's process takes
about 8 MB while it is open ([the Rust overlay on a
Mac](#the-rust-overlay-on-a-mac) says what differs there).

The VS Code extension carries the exe once, with its licence notices, and
puts it at `bin/<version>/x86_64-pc-windows-msvc/` beside `data/`, the
version being the script's, under two names: `chatq-overlay.exe`, and
`chatqd.exe`, the native watcher, byte for byte the same file, which is the
watcher when started by that name. Other versions' folders there are removed
at the next update, keeping any an exe still runs from. A copy of each name
also goes to `bin/current/x86_64-pc-windows-msvc/`, the one path a firewall
rule for `chatqd.exe` needs; a copy a running process holds is set aside as
`chatqd.old-<n>.exe` or `chatq-overlay.old-<n>.exe`. The commands' program,
`chatq-cli.exe`, is carried and placed the same way. The programs are not
signed, so Windows, an antivirus or a firewall may stop them
([Windows blocks the program](#windows-blocks-the-program)); one that blocks
this file takes the panel and the watcher together, and there is no fallback.
The panel-only Chat Manager package carries the watcher too.

A git checkout has no `bin/` of its own, and the overlay does not start
a cargo build of its own: it runs the exe staged at `bin/<version>/`. Build
and stage it from the repo's root with `powershell -File native\stage.ps1`,
which builds the exe and puts it there under both names. The overlay then
runs from that file, so stop it before you stage again: Windows will not let the
script replace a running exe. After a version bump there is no overlay
until it is staged again.

**No exe for the version, no overlay.** An install whose download failed
([install.ps1](../install.ps1) says so; run it again) or files copied by
hand and `chatinstall` have no exe, and a checkout
not staged since a version bump, or a `bin/` that holds only another
version's, has none for this one. Nothing starts: `data/logs/overlay.log`
gets one line a version, and one more where the reason changes
(`data/native/panel-missing.json` keeps both),
with `native\stage.ps1`'s command, or the extension to install, or the path to put
`chatq-overlay.exe` at; `cyberdeck` and `chatinstall` print the same
line, and the automatic start with a shell or VS Code window stays quiet
about it. Auto-continue, live phone alerts and the usage heads-ups run in
the host, so they stop with it.

**A host or panel that fails gives up.** A Rust host that ends unasked 3
times in 10 minutes under one version logs the time it may start again and
starts nothing; a native panel that will not start, or exits 3 times in 10
minutes, stops the host with a line saying so (an antivirus or AppLocker
blocking the exe, which is unsigned, looks like that). A
new shell or VS Code window tries again once the 10 minutes have passed,
the next version starts with a clean count, and `cyberdeck` by name
always tries. A start that dies before it takes the lock is one line in
`overlay.log` and no more. A look for cut-off chats that fails, or is not
done in 30 s, is given up and made again within a minute. The panel's notes
say so until one works, and the host keeps running.

**The Brain is on its way** for the native panel, and the panel does not
load it yet. Skins it does load: a skin pack - the mascot's faces, lines and
voice - goes in `data/skins/<id>/` and comes out by deleting that
folder; its format is [docs/skin-pack.md](skin-pack.md), and
`skins/default/` is Sparky, the one built in. The Brain,
`chatq-brain.exe` in `data/brain/` ([native/brain/README.md](../native/brain/README.md)),
asks Google's Gemini a few questions about a chat's last turns - did the
assistant do more than asked, is a reply unread, is a prompt too thin -
with your Gemini API key in `data/brain/gemini-key`, at about $0.17 per
1,000 questions. `data/brain/brain.json` can pick Claude Haiku instead
(key in `data/brain/anthropic-key`) or a local llama.cpp model the menu
downloads; Gemini stays the default, as the local models were slower and
weaker on this PC. When the model does not answer in time, that question
is dropped, with nothing said.

One setting the overlay reads sits at the top of `data/config.json`, not
under `overlay`, like `liveIdle`: `autoContinue`, `"ask"` (the default),
`"on"` or `"off"` - whether, once the limit is over, the overlay asks to
continue the chats it cut off ([When the limit is over](guide-queue.md#when-the-limit-is-over)),
Cyberdeck continues each by itself ([Auto-continue](guide-queue.md#auto-continue)), or they
are only marked. The settings box's **Cut off** row, the Settings window's **Cut-off chats**, or
`chatq -AutoContinue ask|on|off` sets it and tells a running overlay.
`false` reads as `"off"`; anything else, `true` included, as `"ask"`: only
the word `"on"` turns the automatic mode on. Beside it, `autoContinueCrash`:
whether the chats a VS Code restart cut off - a reload, a closed window, a
crash, out of memory - are continued by themselves, with no ask ([When a
reload cut chats off](guide-queue.md#when-a-reload-cut-chats-off)). `true`
(or `"on"`) does, `false` (or `"off"`) asks about them, and with no key it
is on unless `autoContinue` is `"off"`. **VS Code restarts** (Continue or
Ask) on the Settings window's General page sets it.

```powershell
cyberdeck -Rows 12              # up to 12 chats before "+N more"
cyberdeck -Compact on           # no prompt lines (-Print)
cyberdeck -ChipDelay 250        # the open chip and card after a 250 ms rest
cyberdeck -Recent 10            # ten chats not open under the rest; 0 for none
```

| key | default | |
|---|---|---|
| `width` | 380 | 260–800, `cyberdeck -Width 460`; kept from older versions. The panel is as wide as a tile, whatever this says |
| `maxRows` | 8 | 1–30; the rest become `+3 more · 2 idle`, and so do the rows that would run past the screen's bottom from wherever the panel sits. The oldest idle chats go first, whichever folder they are in; each folder's newest stays longer than those, and a chat that needs you, is cut off, is at work or has finished unread stays longest. The panel's top or bottom edge (kept as you let go), the settings box or the slider on the Settings window's General page, or `cyberdeck -Rows 12` |
| `opacity` | 0.94 | 0.3–1; the settings box's slider, the slider on the Settings window's General page (by 5 %), or `cyberdeck -Opacity 85`. In Character view it fades the gauge and quest windows, the tags and the bar, never the character |
| `hudSize` | 150 | 50–200 (%); the **HUD size** slider on the Settings window's Skin page stops at 50, 100, 150 and 200. Scales Character view's HUD (card, speech box, gauges, quests, pickup log, QUEST COMPLETE, NEW QUEST and QUEST FAILED banners) against the monitor's scale; 150 is the game's size. Panel view, menus and chips are not scaled |
| `characterSize` | 150 | 50–200 (%); **Character size** on the Skin page, the same four. Scales Character view's stage (the character and its tags), as `hudSize` does the HUD; the bar over it stays at the default size |
| `animations` | `on` | `on`, `off` or `windows`; **Animations** on the Settings window's General page. Whether the native panel moves: `on` whatever Windows says, `off` never, `windows` as Windows' own Animation effects. The look switch's short fade plays either way |
| `panelLines` | `off` | `on` or `off`; **Show lines in Panel view** on the Settings window's Skin page (General in a panel-only build, which has no Skin page). `on` shows your picked skin's line (in Panel view too, where the rest stays the built-in's) in a card beside the tile panel in Panel view, folded or not, every part of the line at once; a click on it puts it away. Character view is not changed, its quest list folded or not. Lines can name your chats |
| `theme` | `vscode` | `vscode` follows VS Code's colour theme ("The VS Code theme", above); a theme already picked stays, and a word not known draws `dark`. `dark` is the cyber look: blue-black with cyan lines, project names and accent (a faint cyan under the pointer), warm white text, gold for what waits on you and warns, red for cut off and errors, mint green for work in Panel view (cyan in Character view), the chats' titles in a condensed face (Bahnschrift) in the console; `light` is the plain one and `system` follows the OS; `cyberdeck -Theme system` |
| `prompts` | `true` | `false`: compact rows - in `-Print` no prompt lines, one line a chat, good for screen sharing. The panel's row is its tile alone either way. `cyberdeck -Compact on` |
| `chipDelayMs` | 400 | 100–3000; how long the pointer rests on a row before its open chip and card come (the short card; it expands when the pointer moves onto it); `cyberdeck -ChipDelay 250` |
| `recent` | 5 | 0–20; how many chats not open the Recent list shows, 0 for none - in the panel, `-Print` and the phone board alike; the panel's top or bottom edge stretched past the open chats (kept as you let go), the settings box (off, 5, 10) or the Settings window's General page, or `cyberdeck -Recent 10` |
| `hotkey` | `Ctrl+Alt+Shift+O` | `cyberdeck -Hotkey Ctrl+Win+F9`; `none` for no key |
| `consoleHotkey` | `Ctrl+Alt+Shift+Q` | opens the queue's column, or brings it forward when another window covers it; again while it is in front, closes it; `cyberdeck -ConsoleHotkey none` for no key |
| `nextHotkey` | `Ctrl+Alt+Shift+U` | opens the next chat that needs you (**The next chat that needs you**, above); `cyberdeck -NextHotkey none` for no key. Held by another program, a balloon says so, and the clicks on a project's title and on the folded panel still work |
| `cutOff` | `true` | `false`: no cut-off rows; the scan for them still runs while `autoContinue` asks, or auto-continue is on for anything, and stops with all off |
| `autoStart` | `true` on Windows, `false` on macOS | with every new shell and VS Code window; `"vscode"`: with every VS Code window, never a shell; `cyberdeck -AutoStart on\|off\|vscode`, or **Chat Manager: Overlay: start by itself...** in VS Code's command palette |
| `usageView` | `lines` | `-Print`: `bars` for a bar and reset countdown per window; `cyberdeck -UsageView bars`. The panel draws a gauge, its figures on its card, whatever this says |
| `liveUsage` | `true`, `false` on macOS | `cyberdeck -LiveUsage off` |
| `copilotUsage` | `true` | `cyberdeck -CopilotUsage off`: no Copilot line, and `gh` never run for it |
| `codexUsage` | `true` | `cyberdeck -CodexUsage off`: Codex's line only from its rollouts, and `codex app-server` never started for it |
| `antigravityUsage` | `true` | `cyberdeck -AntigravityUsage off`: no Antigravity line, and `agy` never run for usage; a queued Antigravity job is then never held for a used-up week |
| `serviceStatus` | `true` | Windows: the overlay asks status.claude.com (and status.openai.com with Codex installed) about every 2 minutes and shows a badge when a component Cyberdeck runs is not operational ([the badge](#a-service-incident-badge)). `cyberdeck -ServiceStatus off`: nothing is asked. Read from the file at start and whenever it changes, so the switch needs no restart |
| `usageSeconds` | 300 | how often usage is asked while a chat works - Codex's while Codex works (three times that while idle, and for Copilot and Antigravity); 60 at least |
| `memoryWarn` | 95 | 0–99; the percent of Windows' commit limit in use at which the panel and the tray say memory runs short ([it says so](#the-overlay)); 0 for never (the status box's percent is still read, and shows above 85) |
| `leakGB` | 2 | 0–64, parts of a GB too; how much one process grows in 10 minutes before the panel and the tray say it keeps growing, memory low or not ([it says so](#the-overlay)); 0 for never |
| `restartMB` | 100 (Windows; a Mac does not restart for memory) | 0–4096; the overlay's own private MB at which it starts again, given 50 MB over where the run settled and an hour up, and held 10 minutes at most by something under way ([it says so](#the-overlay)); 0 for never |
| `diskWarnGB` | 5 | 0–100000, parts of a GB too; the free space on the drive `data/` is on under which the host pages the phone that the disk is low (the Rust host, Windows; [it says so](#the-overlay)); 0 for never. Read from the file every 10 seconds; not in the snapshot or the settings windows |
| `diskUrgentGB` | 1 | as `diskWarnGB`, for the urgent page: the drive is nearly full and the overlay's files cannot be saved; 0 for never |
| `askAutoSeconds` | 0 | 0–3600; the cut-off ask left unanswered this many seconds continues the chats by itself ([When the limit is over](guide-queue.md#when-the-limit-is-over)); 0 for never |

- **Claude, Codex, Antigravity and Copilot chats get live rows** while they
  are open, in VS Code or in a terminal; on macOS Codex's and Antigravity's do not. What each
  tells differs:
  - *Codex* does not write down that it waits for your approval, so such a
    chat reads as working. In some Codex chats in VS Code the pickup log has
    commits and pushes but not every delete and install: their records do not
    say whether those succeeded.
  - *Copilot in VS Code* has a row when VS Code runs the chat in its agent
    host, as it does new ones by default. Inline and terminal chats, those
    begun with **Local** picked and older versions' have none: nothing says
    one is open. What they do is still in the pickup log.
  - *A Codex, Antigravity or Copilot chat open in VS Code* has no open on
    its row, unless a queued run's watch tab shows it. One in a terminal
    brings its terminal forward.
  - *The unread dot* is for them all; alerts, Recent and the cut-off rows
    are Claude's alone.
- **A full screen app or a presentation** hides it on Windows until it
  ends ([it steps aside](#the-overlay)); a game Windows does not report as
  full screen draws over it, as it does over anything.
- **macOS** (untested by hand): the same overlay,
  [in Rust](#the-rust-overlay-on-a-mac), with no Settings window. Live
  usage reads the login from the keychain there, and the first read by
  another program asks for your password, so it stays off until
  `cyberdeck -LiveUsage on`.

#### The Rust overlay on a Mac

It is the only overlay on a Mac, and untested by hand on one: it has started,
drawn and quit on GitHub's Mac, and nobody has used it. The VS Code extension
carries `chatq-overlay` and `install.ps1` downloads it, both into
`bin/<version>/universal-apple-darwin/`. A checkout builds its own, with
Rust, Apple's command line tools and both targets
(`rustup target add aarch64-apple-darwin x86_64-apple-darwin`):

```sh
sh native/stage-mac.sh --watcher
```

Without `--watcher` there is no `chatqd`, and nothing runs the queue. Run the
script again after an update. A copy that was downloaded in a
browser is quarantined by macOS: `xattr -d com.apple.quarantine <file>`.

A delete there puts the chat in the Trash or keeps it, as `chatrm` does.
There is no Settings window: set things with `cyberdeck`'s
switches or in `data/config.json`.

Where the program cannot be started there is **no overlay**: `cyberdeck`
says why in one line, and `data/logs/overlay.log` has the same.

- `The overlay's program is missing: <path>. Reinstall the extension, or run install.ps1 again.`
- `<path> is not executable. Run: chmod 755 <path>`
- `macOS did not run <path>. If it was downloaded in a browser, run: xattr -d com.apple.quarantine <path>`
- `<path> is version A, this copy is B.`, and to reinstall
- `The overlay did not start (<why>). See data/logs/overlay.log`

A panel that keeps exiting, and a host that ended unasked 3 times in 10
minutes, leave no overlay too. The log says so; `cyberdeck` tries again.

It does not restart for memory, and there is no service badge.

With `-LiveUsage on`, macOS may ask whether `security` may use
`Claude Code-credentials`, or ask you to unlock the Keychain. The overlay
waits 2 minutes. After Deny, or with no answer, it does not ask again until
you press refresh or turn live usage off and on. With `CLAUDE_CONFIG_DIR`
naming a folder other than `~/.claude`, the Keychain is not read.

## Windows blocks the program

The programs are not signed. If Windows will not run one (an antivirus,
AppLocker or Smart App Control), the commands say so and do nothing, and
there is no fallback. `chatdoctor` names the file. Allow it in your security
software, or stay on the version that works (`CHAT_MANAGER_VERSION`).
