# Chats open in VS Code, and the extension

Part of the [README](../README.md#chats-open-in-vs-code-and-the-extension).

The panel shows one chat, but each VS Code window keeps a `claude` process alive
for every chat opened in it, and clicking one switches back to that process
rather than re-reading the transcript. The side bar also keeps each chat's
messages in its own page, and picking a chat again from its history shows
that copy - even once the process is gone. So a chat still alive in a window
won't show what Cyberdeck ran until the window shows it anew — the run *is* in the
transcript.

- **The chat is busy** (you are typing in it, or Claude's own auto-continue is
  running it): Cyberdeck waits, checking every 5 minutes. So it does while the
  chat's own process has an agent or a workflow out, or a background
  command running ([When it sends](guide-queue.md#when-it-sends)).
- **The chat is idle in a tab of a window with the extension:** the run
  takes the tab's place. The window closes the tab - Claude Code ends that
  process itself - and shows the run's live view there; as the run ends,
  the chat comes back in its place, loaded from disk
  ([below](#a-queued-run-takes-the-tabs-place)).
- **The chat is idle anywhere else** - the side bar, a tab that could not
  be told apart, a window with no extension or the handover off: it runs
  beside it, and asks that window to show the chat fresh — or shows it by
  itself (below). The old idle process is ended by **Show it**, which the
  window runs by itself for a chat it has open, and only once the chat's
  tab is closed, so the next message starts from the transcript on disk.
  The run's end never ends it. With `"liveIdle": "stop"` in
  `data/config.json` it is ended before the run instead - after the
  handover was asked, and only if it is still there.

Nothing outside VS Code can show a chat in a window: the window reload and
the Claude Code extension's own command for opening a chat by its id run
from inside an extension only. **Cyberdeck Mk.5**,
the Marketplace extension that also installs the scripts
([Install](../README.md#install)), is that extension; `extension/` is its source. It also starts
[the overlay](guide-overlay.md#the-overlay) as a window opens. Without it the terminal
commands work as ever, and only this part is missing.

**After a queued run into a chat the window still holds** - one that ran
beside it, with no handover - the window is
asked to **show that chat fresh**. The request names the chat, so it goes to
the window whose Claude process held it, wherever that window's folder is;
failing that, to the window on the job's folder. The chat opens in an
editor tab of its own, loaded from disk; terminals, editors, other chats and
other extensions keep running. If the chat already has a tab, that tab only
comes forward with the old view, so it is closed and opened again - only
when it is certainly that chat's tab: the one Claude Code brings forward
for the chat's id, labelled with the chat's title, or with the title as
Claude shortens it on a tab (the first 24 characters and `…` once it is
over 25). A chat with no title is never certain, since every such tab
reads "Claude Code"; and where nothing new came forward - the tab in front
was in front already - neither is a label another Claude tab shares, or
another chat of the folder would carry, open or not - two chats whose
titles begin alike - since closing the wrong tab would cut off the other
chat. Nor is a chat that began to work meanwhile. If it is not certain,
the tab and its process are left as they are, and you are told to close
the tab and open the chat again. Where the window had the
chat outside its tabs - in the side bar - it says that copy is stale now
and can be closed. The tab's group is unlocked as the chip's is.

**It shows the chat by itself** while the run's word on it is at most 20
seconds old, in two cases:
- **The chat is open here on an idle process** — its tab, or the side bar:
  the window does **Show it** (below) as if you had clicked it, at the PC or
  not, and whatever other chats do, since it touches that chat alone. Left
  stale, the tab would fork the chat: a message typed into it goes on from
  the tab's own memory, and the run's turn stays on a branch that tab never
  shows.
- **You are away** — nobody has used the PC for `quietMinutes` (5, the same
  clock that decides whether the phone gets an alert) — and the window is on
  exactly that folder. A chat nothing holds by then opens in a tab, whatever
  other chats do; where only a reload shows it, it reloads only while no
  other chat in the folder is working or was written in that time.

So you come back to a window that already shows the run. It asks instead:
- at the PC, for a chat no process here holds — you may be typing in that
  very window; an idle clock that cannot be read, or `quietMinutes` 0,
  counts as at the PC;
- in a window with more than one folder, or opened on a parent folder — only
  the chat's own folder was judged;
- before a reload, after a chat in the folder was written in the last
  `quietMinutes` — someone may be driving it from the phone, which the idle
  clock never sees.

Asking, it offers **Show it**. The click checks the chats again, right then
- a line in the status bar says so while it runs - and **closes before it
ends anything**. The check only judges. For a chat open here on an idle
process, the chat's own tab is brought forward by its id and closed, and
Claude Code ends that process itself as its tab goes. A process still
there 8 seconds later is ended then - only one of this window's, started
before the click. Then the chat opens again in the tab's place, loaded from
disk. A tab it cannot be sure of is left open with its process under it,
and nothing is ended. Where the chat had no tab here - it was in the side
bar - a new tab comes up, and the side bar's copy is said to be stale.
After VS Code restarts its extensions (**Developer: Restart Extension
Host**, or **Restart Extensions** after an update) Claude Code reopens the
tabs it lost by itself, and such a tab looks the same as the new one. Most
come back within 5 to 10 seconds; one behind other tabs comes back only
once you select it, and one whose chat is busy elsewhere is tried again
every minute or so. So for 30 seconds after a restart a new tab ends
nothing, and the notice says to close the side bar's copy if there is one.
A tab Claude Code reopens later than that is not caught. A restart is told
from a reload as Claude Code tells it - the window's session id is the
same as at the last start.
Where the old process could not be ended, only a reload shows the run, and
it offers **Reload**. If the chat itself was still working as the run
ended, or the check finds it working, it warns instead, with **Reload
anyway** for once that finishes; where only a reload would show the run,
another chat in the folder working gets the same warning - a reload now
would cut it off. A chat open here only closes its own tab, so other
chats' work does not hold it up. If a queued prompt is going into the chat by the time you click, or
goes in while Show it works, its live view opens instead; that run's own
end puts the chat back.

On Windows Show it's checks run in the overlay's exe
(`chatq-overlay.exe --show-it`) with no PowerShell started, and say the
same as PowerShell's. The extension's output has one line per check,
`Show it check: native` or `Show it check: PowerShell (<why>)`: PowerShell
runs where the exe is not there, cannot answer before it ended anything
(it exits 2 on an argument it cannot read, or a process list it cannot
get), or is from before this check (exit 101, remembered until VS Code's
extension host restarts). A check that ended a process and then failed is
not run again. When `taskkill` cannot end the process and it is still
running, the check says `kept` and the log `could not end idle chat
process`, where PowerShell said `ended`.

| | |
|---|---|
| `CHATQ_SHOWIT=ps` | every Show it check runs in PowerShell. Read from VS Code's own environment when its extension host starts, so it takes effect only after VS Code is **restarted** with it set; `CHATQ_SHOWIT` unset, or any other value, is the native check |

**Never ended:** only a VS Code window's `claude` is ever ended - its entry in
`~/.claude/sessions/` says `claude-vscode` and its parent process is
`Code.exe` - and never one busy, waiting, or with a workflow or background
agent in flight. Whose that work is comes from the transcript, where every
record names its writer: a workflow the window's own chat started holds it,
even one started while a queued run went on; one a finished queued run
(`claude -p`) left behind died with that run and holds nothing. A chat a
terminal's `claude` holds is not shown in VS Code at all, since that would
make two writers; the alert and the window say to type in the terminal. Nor
is one a queued prompt or any `claude -p` is going into right now. Never
before its tab is closed, where it has one here: Show it closes first, and
the end of a queued run ends nothing, away or not. Ending a
process, or closing its tab, ends the background shells it runs too - a dev
server a chat started goes with it. The handover leaves the tab of a chat
with one running under its process - on Windows, where they can be
counted.

**Never beside a run:** after a request to show a chat, the next queued run
into it waits 30 seconds while the window shows it, and so does the next
run after one that took the chat's tab, while the window puts the chat
back. And a window that opened the chat while a run went into it - loaded
part way through - gets the same Show it after the run as one that held it
from before.

`chatManager.showFresh: false`, or no Claude Code extension, makes it reload
the window instead. `chatManager.autoReloadAfterRun: false` makes it
always ask. `chatManager.watchRuns: false` turns the handover off in one
window, and `"handover": false` at the top of `data/config.json` for every
window ([below](#a-queued-run-takes-the-tabs-place)). A window opened after the run already shows it, and neither asks
nor acts. `chatManager.keepSessionSettings: false` stops Ultracode and a
session-only level being carried into a chat Cyberdeck opens again, and puts
the `/effort` to send in its input box instead. The overlay's [open chip](guide-overlay.md#the-overlay) asks through a file of its
own, `data/open-request`, and never falls back to a reload, whatever
`showFresh` says: it gets a tab, or the tab already showing the chat, and
nothing for a chat working outside the tabs; with no Claude Code extension
the window says it cannot open the chat there. The one exception is a chat
whose **Show it** that window offered after a run and nobody took - **Not
now**, or the notice left alone: its tab still shows the chat from before
the run, so while that tab's process still idles in the window the chip
goes Show it's way, closing the tab and opening the chat again from disk.
Where Show it would ask to reload instead - the chat working by then, or
its check failing - the chip opens as ever. The window forgets such an
offer as it reloads, as Show it runs, as a run takes the chat's tab, when
a newer run's request for the chat comes, or when the chip finds no
process holding the chat (its tab closed) or one working in it (typed
into since, so a reopen would show the same). Where no window can be
told apart, as on a Mac, the chip opens as ever. Once the chip has gone
Show it's way, that run's notice still in the notification centre does
nothing more if its **Show it** is clicked. Two
requests inside one of the window's 2-second looks - a delete right after
a queued run, two clicks of the chip - are both acted on: each file holds
the newest request, whole, and the few written in the minute before it,
and each window remembers the last ids it took. An extension older than
this reads the newest alone; the first look after
updating from one takes what the file carries up to the last request
that one took as seen, so nothing it acted on is asked again. A command the extension
runs for any of these - an open, a tab closed, a reload - is given 15
seconds; one that never answers is logged under **Chat Manager: Show log**
and taken as failed, and the next show still runs.

**Chats Claude Code hides.** Claude Code leaves a chat out of its session
lists - the side bar's history, and `claude --resume`'s - when it takes it
for one an SDK started: when the first `entrypoint` in its transcript's
first 64 KB, or with none there the last one in its last 64 KB, is
`sdk-cli`, `sdk-ts` or `sdk-py`. Nor will it open such a chat in a tab:
asked to, it starts a blank chat. Cyberdeck's runs are `claude -p`, which
stamps `sdk-cli`, so a chat whose first prompt was a pasted screenshot -
64 KB with no entrypoint in it - fell out of the list after one queued
prompt or phone reply. It is mended as the run ends, and again as the
chip, **Open chat...** or **Show it** opens it: one line goes at its end,
`{"type":"chatq-listed","entrypoint":"claude-vscode","sessionId":...}`, a
type Claude Code's loaders pass over, as Claude Code's own rename adds a
line there. The file keeps its write time. Not while a process is busy or
waiting in the chat, as its entry in `~/.claude/sessions/` says; nor where
the line cannot be written. Either way the window says so rather than open
a blank tab. A chat hidden by a watcher that died
mid-run, and neither run into nor opened since: `chatclean` lists it
again, and every other such Claude chat with it. A chat whose first
records say an SDK started it - every one **+ New chat** made, or your
own `claude -p` - can never be listed; instead of a blank tab, the window
offers it in a terminal, `claude --resume <id>`, once it checks nothing
else runs the chat by then.

**Chat Manager: Open chat...** in the command palette does what the chip
does, without the overlay. It lists this window's Claude chats - the
transcripts in its folders' project folders under `~/.claude/projects/`
(or `CLAUDE_CONFIG_DIR`), newest first, 200 at most - each by its title as
Claude would give it: a rename, else Claude's own title, else the first
prompt typed. A rename or a title is looked for in a transcript's last
256 KB, and where that holds none, in its first 256 KB too, as `chatfind`'s
index does - so a long chat renamed early keeps its name. Beside each, how
long ago it was written and what runs it, from `~/.claude/sessions/`:
**open** in VS Code, **working**, **in a terminal**, or **a queued prompt
running**; in a window of several folders, the folder too. Side
transcripts and empty ones are left out. On Windows each process those
entries name is looked at too, in one PowerShell for all of them, beside
the titles' reads: an entry whose pid is now some other process's - a
claude that crashed, its pid handed on - runs nothing, so its chat reads
closed; and a panel's process says its window, by its parent, the window's
extension host, as for the chip - **open in this window**, **working in
another window**. The list comes up at once; titles not read within a
quarter of a second show the chat's id and are filled in as they come, and
titles are kept until a file changes. A `$(` in a title shows as typed,
never as an icon. Picked, what runs the chat is read again, then:
- **in a terminal**: not opened - type there, or close it first;
- **a queued prompt running** - Cyberdeck's, from its handover to its end:
  its [live view](#a-queued-run-takes-the-tabs-place) opens instead. Any
  other print-mode run, someone's own `claude -p`: not opened, since a
  second copy would start mid-run; open it once that run finishes. A
  print-mode run is told by its registry entry's SDK `entrypoint`
  (`sdk-cli`), since Claude Code registers it as `interactive`;
- **working**: only its one tab here is brought forward. With none, it is
  not opened here, since a second copy would start mid-answer. Working in
  another window, it is handed to that window through `data/open-request`,
  as the chip hands one: there its tab comes forward, or that window says
  it works outside its tabs. Switch to it yourself - one window cannot
  raise another. Working in this window's side bar, or where that cannot
  be told, it is refused: open it once it finishes;
- **open** and idle, with its one tab here: that tab comes forward. With
  none, it is open elsewhere, and a second copy here would answer on its
  own, so it asks first - **Open here too** or **Cancel**, and where it is
  open in another window, **Show it there** first, which hands it to that
  window as above. Gone from that window by the time you answer - to this
  window's side bar, say - Show it there does nothing and says so, since a
  second copy here was not asked for; closed meanwhile, so nothing holds it
  any more, it opens here from disk, as a closed chat does, that being the
  only place left to show it;
- **closed**: a new tab, loaded from disk.

Its one tab here is one Claude tab of its label, as for the chip, and only
while no other chat of its folder would carry that label - the same title,
or the same first 24 characters, open or not. Otherwise that tab may be the
other chat's, so the chat counts as having no tab here: working, it is
refused; idle, it asks. Renaming one of the two tells them apart. The
chats looked at are the newest 200 of each of the window's folders and of
the chat's own, and a look not done in 1.5 seconds counts as shared. What
runs the chat is read once more after **Open here too**, which may sit
unanswered for minutes, and again right before the open, which may wait
behind another show: a chat that began to work, or that a terminal took,
meanwhile is refused as it would have been at once, and one a queued
prompt took opens its live view.
The tab's group is unlocked as the chip's is, and the log says what was
picked and how it ended. Off Windows no process is looked at: the
registry's word stands, and a chat open elsewhere is asked about with no
**Show it there**.

The Claude Code extension also opens a chat from a
`vscode://anthropic.claude-code/open?session=<id>` link, but VS Code asks
before letting an outside program open one - a dialog on every run - so Cyberdeck
goes through this extension instead.

**After a delete or an archive in its folder,** *that* window — matched by
its workspace folder — offers a **Reload** button. A window
that had a deleted chat as a tab closes it first, and an offer in that
window says so ([A deleted chat's tab](guide-find-delete.md#a-deleted-chats-tab)); a reload
asked for meanwhile, by a newer request, waits for the close. If a chat in the project was still working when the delete ran
([what counts](guide-find-delete.md#reloading-safely)), it warns instead: *A chat in this workspace
is still working, and reloading now would cut it off*, with **Reload anyway**.
`chatManager.folder` points it elsewhere if the script does not live in
`~/Tools/Chat-Session-Agent-Mk5` (a per-PC setting: Settings Sync leaves
it out); `chatManager.autoReload` skips the question
after a delete — never while a chat is working, and never after a queued run
or a new chat, which have rules of their own.

A new chat a queued run started is only said: the window on its folder names
it, and offers no reload - Claude Code's list leaves out a chat `claude -p`
started, so a reload would cut off what works there and show nothing
(**Chats Claude Code hides**, above).

**Every reload looks at the window's chats first.** The script's word on a
request is of one folder, given as the request went out; a reload ends
every chat of the window, whatever its folder, and one may have begun
since. So right before a reload the window takes by itself - after a delete
with `autoReload`, or after a queued run - and before a plain **Reload**
you click, the window asks the script which of its own chats work (below).
One working, and it says which and asks, with **Reload anyway**. A look
that fails stops a reload the window would take by itself, and lets one you
clicked go ahead. **Reload anyway**, the answer to a warning, is taken as
it is within a minute; clicked later - the warning is no dialog, and can
wait for hours - the window's chats are looked at again, and a chat the
warning did not name that is working by then is asked about first.

**A reload asked for shows on the overlay too.** VS Code's notice slides
into the notification centre after a few seconds, easy to miss. So while
any of Cyberdeck's reload questions is unanswered in a window, the overlay
(Windows) has a dim line in the strip above the panel, its card saying **RELOAD?** and
*projA needs a reload - "Old chat" deleted - the chat list still shows
it*, then the notice's own words, which its tooltip has too. At the
card's foot are two replies:
**Reload** - **Reload anyway** where the notice's button is that - which
is the notice's button, clicked, with the same checks; and **Later**,
which takes it off the overlay and leaves the notice to answer in VS
Code. The window reads the answer within 2 s. Left unanswered, the
line goes by itself 30 s after it came, as **Later** would, the
notice still waiting in VS Code. VS Code cannot take a
notice down, so one answered from the overlay stays up; its button still
does what it says. Answered in VS Code, the
line goes at the next look. Folded in Panel view, it counts it (`1 reload
asked`), and so does the tray's tooltip; `cyberdeck -Print` and the
macOS panel show it as a line, with no chip. The window lists its
questions in `data/reload-pending/<its extension host's pid>.json` and
reads the answer from `data/reload-answer/`; a file a crashed window
left is dropped some 10 s after its process goes.

**Tabs with no process show on the overlay too.** A Claude tab a reload
brought back can have no `claude` process behind it, so the Claude
registry the overlay reads does not list it, and its chat sat in Recent
as if closed. So each window lists its Claude tabs in
`data/open-tabs/<its extension host's pid>.json` - `{v:1, pid, started,
window, folders, tabs:[{sessionId, cwd, label, shared}]}`, `folders` being
the window's workspace folders - and the overlay, reading it
every 2 s, gives each tab whose chat no process holds an idle row of its
own, on the phone board too. A tab carries no session id, only its
label - the title's first 24 characters - so a label's chats are listed
only when as many chats among each workspace folder's 200 newest give it
as Claude tabs of the window have it. Two chats of one label, each open in
a tab, are both listed, marked `shared`: which tab is whose is not known,
so a delete asks the window for the tab. An untitled `Claude Code` tab, and
a label more or fewer chats give than tabs have it, are left out. The window looks 2 s after
activation and after the tabs change, and every 30 s besides, since a
chat's title can come after its tab's label; it writes only when the
list changed, and removes the file when the window has neither a
workspace folder nor a listed tab, and as the window closes (a window
with a folder and no tab keeps its file, `tabs` empty). A look that cannot read the chats within 1.5 s leaves the
file as it was and looks again 2 s on, with what it read kept; late
again, it waits for the 30 s look. Activation also clears the files of
windows that are gone, as the overlay does, some 10 s on, for any whose
process is gone or was started again since. A Cyberdeck job's watch tab
(the one with **Log** and **Open chat**) is listed the same way once the
job has ended, by the job's own chat id and under the tab's title: the
run's process goes with its end, so the chat would otherwise drop to Recent
while its tab was still open. The row stays until you close the watch
tab, and says how the job ended in place of "idle" ("done 5m",
"failed"). The window's entry for it carries the job's provider, id,
state, title and end time (`provider`, `job`, `state`, `title`,
`endedAt`). A Codex job's watch tab gives its chat a row the same way,
titled with the job's title; opening that row brings the watch tab
forward, and it cannot be deleted from the overlay nor is it on the
phone board, since Cyberdeck has no Codex chat to open or delete. While a
job is queued or running only its job row shows. These rows act on
nothing a process would: auto-continue, the unread dot and the background count never
look at them.

**The tasks a window runs are listed for the overlay.** While a VS Code
task runs, is queued, or has ended and is not read yet, the window (on
Windows) lists it in `data/tasks/<its extension host's pid>.json`: names,
folders, times and exit codes, never the command. Background tasks are left
out. The file goes when none is left, and as the window closes. The panel shows them
([The overlay](guide-overlay.md#the-overlay), "VS Code tasks"). What you
click there comes back in `data/task-request`: only the window it names
acts on it, once, and only within 10 seconds.

**The colour theme is written for the overlay.** A window writes what VS
Code's colour theme is to `data/vscode-theme.json` - its kind, its name and
the few colours the overlay draws with - as it activates, as the theme or a
theme setting changes, and as it takes the focus. It writes only while it
has the focus, so the window you used last is the one followed (one without
it writes only where there is no file yet), and only when the file would
change. The file stays as VS Code closes. A theme you only look at in VS
Code's theme list is not written until you pick it, as VS Code tells an
extension no more of it than dark, light or high contrast. On the way through
the list the overlay can still show, for a moment, your preferred theme of
that kind: for a high contrast theme, and with `window.autoDetectColorScheme`
on, where the switch could be the OS's own. An overlay draws with it when its
Theme is VS Code ([The overlay](guide-overlay.md#the-overlay), "The VS Code
theme").

**When Cyberdeck itself updates.** A new version of the extension runs in a
window only after that window reloads - and a reload ends every `claude`
process the Claude extension started there: a turn in flight, a permission
prompt waiting, a workflow or a background agent, in every Claude tab of
the window, and a Claude session driving other agents loses them all. So the version still running
watches for the new one - VS Code's own event, and its list of installed
extensions (`~/.vscode/extensions/extensions.json`) changing, which also
tells the same version installed again - and says so once per install:

- **Nothing working here:** *Cyberdeck Mk.5 0.9.0
  is installed - reload the window to load it*, with **Reload the window** and
  **Later**. The chats are looked at again as you click, since the notice
  may have waited for hours; one working by then gets the question below.
- **Chats working here:** *... Loading it reloads this window, which stops
  the 2 chats working here: "Refactor the parser" and "Nightly build"
  (background work running)*, with **Reload when they're idle**, **Reload
  now** and **Later**.

**Reload when they're idle** puts *Chat Manager: reloads when 2 chats are
idle* in the status bar - a click there cancels it - and looks again every
25 seconds. Once every chat of the window has been idle for a minute
straight, and no queued prompt is going into one of them - a Cyberdeck job
running counts even into a chat no process of the window holds any more,
and so does any `claude -p` going into a chat whose idle process here
Cyberdeck ended, or whose tab a queued run's handover closed (noted in
`data/idle-ended.json` for seven days, and while that window lives) -
it reads the Claude registry once more, and then reloads the window
(**Developer: Reload Window**), which loads the new version; terminals
survive it. Not **Developer: Restart Extension Host**: that starts the
extensions again from the ones VS Code already had, and a version
installed from the command line never loads through it. A window that
came back up that way, older than the version installed, gets the same
notice about five seconds after it starts (not in a VS Code profile
other than the default one). A reload that
fails is said, with **Try again**. The wait is kept in memory only: a
window closed meanwhile does nothing. **Later** does nothing, and the same
install is not said again; the next reload loads it. VS Code's own
**Restart Extensions** button, in the Extensions view, asks nothing - it
is VS Code's, not Cyberdeck's. If the tool folder's scripts are older than
0.9.0 (a git checkout, say), the chats cannot be looked at: the log and
the status bar say so. A reload that goes ahead under working chats -
**Reload now**, say - leaves the last look's note behind, and the overlay
then offers to continue what it cut off
([When a reload cut chats off](guide-queue.md#when-a-reload-cut-chats-off)).

A chat is this window's when its `claude` process runs under this window's
extension host, the process a reload ends - its parents, read from one
Windows process list, lead there - and working when it is busy, waiting on
a prompt, has a workflow or background agent it started still out, has a
queued prompt or any `claude -p` going into it, or had a turn written to
its transcript in the last minute - named *(written in the last minute)*
in the notice: the judgement Cyberdeck makes of a folder before
it calls a reload safe ([Reloading safely](guide-find-delete.md#reloading-safely)), made of
one window. A background shell still does not count - it is as often a
server that never ends - but a chat whose shell the reload ended is
offered to continue afterwards. Off Windows the parents cannot be read, and every
VS Code chat counts as this window's, other windows' too, so a reload
there waits on them as well.

## A queued run takes the tab's place

A chat open idle in a VS Code tab cannot be sent a prompt from outside:
Claude Code's command that opens a chat by its id only fills in a new
tab's input, and a tab already open refuses it. So the run takes
the tab's place.

As a job starts into a chat idle in a tab of a window with the extension,
the watcher asks that window - through `data/run-states/<jobId>.json`, and
the one slot `data/run-state` older windows read - to hand the tab
over, and waits 3 seconds for its answer in `data/run-ack/`. The window
opens the run's live view in the tab's group, then closes the chat's tab;
Claude Code ends that process itself, and the watcher gives it 15 seconds
to leave before the run goes in (`watcher.log`: `handover 7dcbfa13: tab
closed after 2.1 s`). Nothing is killed. When the run ends - done, needs
input, failed, cancelled, back in the queue at the limit or after a 529 -
the live view turns back into the chat's tab, loaded from disk: at once
while the view is the tab in front, or nobody is at the PC; otherwise the
view shows how it ended, with **Open chat**. A live view you closed
meanwhile: away, the chat opens again where its tab was; at the PC, the
window asks. Away is judged as the run ends, not as it starts: a prompt
queued for the night opens its chat again by itself only if nobody has
come back by the time it is done.

- **The tab in front of you too.** A chat's tab in front of
  a focused window is closed like any other: a window left focused cannot
  tell you at the PC from nobody there. A draft typed into the
  tab goes with it. A window not yet reloaded to this version still
  waits for you to leave the tab, and its job reads `waits for you to
  leave its tab`.
- **Never a chat mid-turn.** A job whose chat is working in its tab as
  the run would start waits, reads `waits for its chat's turn to end`,
  and looks again after a minute, then 2, then every 5; the window asks
  the watcher to look again as the turn ends. It counts toward the 2-hour
  alert and the 24-hour give-up as a busy chat does.
- **A Codex chat open in VS Code's Codex sidebar.** Once you open a Codex
  chat in the sidebar, the extension keeps it, and a run of its own would
  be refused. So on Windows the job is put in the sidebar's own queue
  instead, as `codex queue` would, and the sidebar runs it there with no
  click: you see the turn in the sidebar, and the job reads its reply as
  for any run. A chat busy in the sidebar is waited out first. If the
  sidebar has not taken it within 20 seconds, chatq takes it back
  out of the queue and runs it as before, so it is never sent twice. A
  job with an image, a `-Model` or its own `-Sandbox` cannot go through
  the queue and runs as before. When that run is refused, the job goes
  back in the queue, its try not counted, and reads `held by VS Code's
  Codex extension - reload its window`; one alert says so. It looks again
  after a minute, then 2, then every 5, with the same 2-hour alert and
  24-hour give-up. Reload the window and it goes in within 5 minutes.
- **An Antigravity chat another agy has open.** A chat an interactive
  `agy` (or any other agy process) has open holds its presence lock; the
  job is not started, stays in the queue with its try not counted, and
  reads `open in another Antigravity session - close it there`; one alert
  says so. The same 1, 2, then 5-minute looks, 2-hour alert and 24-hour
  give-up ("an open Antigravity session held it for 24 h"). Close that
  session and it goes in within 5 minutes. A sidebar chat the hub has open
  is the case a hub run is for: while the hub runs, the presence lock is
  not looked at and the prompt goes into the open chat through the hub.
  Where no hub runs, the lock is looked at as for a CLI chat.
- **Never a tab it cannot be sure of.** The tab is found by its label, as
  the chip finds one: opening the chat by its id where it has no tab here
  would start a second process on it mid-run. A chat of no title, two
  tabs of one label, or a label another chat of the folder would carry:
  the run goes in beside the tab, its live view opens beside it, and the
  window says the old view is stale - do not type there until the run
  ends.
- **A tab behind others in its group** is closed with no live view put
  over what you were looking at; a notice says so, with **Watch**.
- **A chat with a background command running** under its process - a dev
  server - keeps its tab, since closing it would end the server. The run
  waits for the command 20 minutes at most, then goes in beside the tab,
  with the same stale warning ([When it sends](guide-queue.md#when-it-sends)).
- **Off:** `chatManager.watchRuns: false` in one window, or `"handover":
  false` at the top of `data/config.json` for every window. The run goes
  in beside the tab, its live view beside it, and the old view is said to
  be stale. An extension older than this one does not answer; after 3
  seconds the run goes in beside the tab.
- **Beside a view of the chat, the alert says so.** Whenever the run goes
  in with the chat still open - beside a tab, in the side bar, in a
  window with no extension, or in a terminal - the `started` alert ends
  `open in VS Code: do not type in it until done` (`open in a terminal
  too: do not type there until done`). A message typed there starts a
  second agent on the chat, working on the same files. A tab the
  handover closed leaves nothing to type in, and the alert says nothing.

**The live view** is an editor tab of its own, `▶ #15 <title>` - a tick
once it is done, a square once it stopped otherwise - that follows the
run's log, `data/logs/<id>.jsonl`, as it is written:
- a header: `#15`, the chat's title, how long it has run and when it last
  wrote, `Ultracode` and `effort max` for a run started with them, and
  the prompt's first lines - or
  `continue (after the limit)`;
- Claude's text; each tool with what it was given - a command's first
  line, the file, the pattern - and a clock while it runs; results cut to
  3 lines; a subagent's rows indented under it; an edit's `+2 -1`; errors
  in the error colour;
- the todo being done, pinned: `Now: run the tests (3/7)`;
- a permission the run asks the phone for: `waits for your answer on the
  phone: Bash, until 14:05`, in the warning colour;
- the end, with **Open chat** - none for Codex, which no Claude tab shows.
  A run back in the queue at the limit says `stopped at the limit - back
  in the queue, continues at 14:05`, and its next run fills the same view.

**Cancel** asks first, in a dialog, and stops the run as the console's
Cancel does; **Log** opens the whole log. It takes VS Code's theme, comes
back after a window reload, and keeps the last 5000 rows - **Log** has the
rest, and the pinned todo stays the latest however far back it came; a
log over 2 MB is read from its last 2 MB, and the header says so.

It opens from: the handover; a status bar item in every window on the
job's folder, a play mark and `#15` (`#9 #11` where two of this window's
go side by side) - a bell and `#15`, in the warning colour, while the
phone is asked, and its tooltip has the words; **Chat Manager: Watch the
running queued prompt** in the command palette; the overlay's chip on the
chat's row, which reads **watch** then; the console's **Watch in VS
Code**; **Chat Manager: Open chat...** on that chat; and **Show it** on a
chat a run has gone into.

**What could surprise you:**
- **Ultracode and a session-only effort are carried over.** Claude Code
  keeps them only in the chat's process, so a tab Cyberdeck closes and opens
  again - the chat put back after a run, Show it, or the live view's
  **Open chat** - is a new process. Cyberdeck hands that process both as it
  starts, so the tab comes up with them on, the effort chip saying so,
  and nothing to type; the log says `carried`. A run that ends while
  you are here, with its live view closed or behind other tabs, leaves
  the chat unopened - Cyberdeck asks, or the view offers **Open chat** - and
  for 30 minutes the chat takes them however it is opened again: from
  Claude Code's **Session history** or its side bar too, not only from
  Cyberdeck's button. The same 30 minutes hold for a run into a
  chat no tab had open, such as one continued after a VS Code restart:
  opened in the window on its folder, the chat takes what the run had. Else
  only what that tab's process had comes along: Ultracode switched on before
  a VS Code restart or a Claude Code update, with no run and no switch since,
  is gone already and stays so.
  Where they did not go in
  within a minute - a tab only revealed, not started again (one here
  whose process had exited), or a Claude Code that starts claude another
  way - the window then names the `/effort ultracode` or `/effort max` to
  type (Ctrl+Enter with `claudeCode.useCtrlEnterToSend`). A remote window
  (WSL, SSH) starts claude on the other machine, out of its reach, so
  there nothing is carried and the new tab's input box holds that command
  at once, as with `chatManager.keepSessionSettings: false`: press Enter
  there; with both lost, type
  `/effort <level>` after it - typed, it leaves Ultracode on, where the
  tab's effort menu would save a level below max as every new session's
  default. A switch made in the tab's effort menu with no prompt since is
  not seen: Claude Code writes it to the transcript only with the next
  prompt. The queued run itself kept them ([When it
  sends](guide-queue.md#when-it-sends)).
- **A draft in a tab behind others** goes with the tab when the handover
  closes it. The tab in front of you waits; one behind it does not.
- **A chat opened again mid-run** from Claude Code's own session list
  loads part way through the run. As the run ends, the window shows it
  fresh through Show it rather than opening a second tab.
- **A run beside a tab** leaves that tab stale until the run ends, and
  the warning comes once a run - a job run again after the limit is
  warned about again.
- **A live view VS Code keeps but never shows again** - a tab behind
  others after a window reload - holds the chat's put-back until it is
  shown or closed, for 10 minutes at most from when the window sees the
  run ended. Then the chat is put back as for a closed view: opened where
  its tab was if nobody is at the PC, else asked. The tab, shown later,
  says how the run ended.
- **No extension, or the handover off or failed:** the end of a run does
  not end the tab's process, so with no extension - or with
  `chatManager.autoReloadAfterRun: false`, which only asks - the tab
  stays live and stale until **Show it**.
- **The next run into the same chat** waits 30 seconds after a run that
  took its tab ends, while the window puts the chat back.
