# The console

Part of the [README](../README.md#the-console).

`chatconsole` - or the queue button on the overlay's bar, **Open queue** in
the tray icon's menu, or **Ctrl+Alt+Shift+Q** - opens Cyberdeck's console, the
**Queue view**, as a second column flush beside the overlay's panel. The panel
stays. `chatconsole` starts the overlay if it is not running, and a hidden or
folded panel comes back for it.

- **Where it stands:** on the side of the panel with more room, as tall as the
  panel (at least 160), and it follows the panel as you drag it. In Character
  view it stands beside the quest list, or at the screen's top right with none
  up.
- **Width:** 400 at first. Drag its outer edge, the one away from the panel,
  for 340 to 640; the width is kept.
- **Open or closed is remembered.** Folding Panel view, hiding the panel or a
  full-screen app takes the column away, and it comes back with the panel.
  Folding Character view's quest list leaves it up.
- **More room:** where a job's box or the new-chat form needs more height than
  the column has, it grows downward, and goes back after.
- **Keyboard:** click in it to type. It has no taskbar button and is not in
  Alt+Tab, it stays on top, and the panel's cards are drawn over it.
- **Closing it:** the bar's button, **Close queue** in the tray menu, or
  Alt+F4. The hotkey closes it when it is in front and brings it forward when
  another window is. **Esc** never closes it: it shuts a job's box or the
  form, else clears the search.

It follows the panel's opacity and **Theme** (chosen in the Settings window).
How many jobs are queued and running, and how many chats are cut off, is at
the right of its bottom line: a clock, a triangle and a barred circle, each
with its number and the words as its tooltip. A green dot at the left says the
watcher runs (rest on it for the words); a watcher that is stopped or starting
says so beside the dot.

With the native panel (**The panel in Rust**, under
[The overlay](guide-overlay.md#the-overlay)), the column is the overlay's own
program run again (`chatq-overlay.exe --console`), with no PowerShell window
behind it: the overlay starts it as the column opens, and it ends as the column
goes. It is up in about 0.3 s cold and 0.2 s warm, and holds about 8 MB while
open. A job button or a send that it does not write itself still starts Windows
PowerShell behind it, about 2 s. If it cannot start, the overlay says so (a
balloon and a line in `overlay.log`, "the console could not start -
data/logs/overlay-console.log says why") after one more try, and the panel's
button goes back to closed.

It is the queue's window: a search box, and under it one list, the queue,
under its **projects**. A project has a heading as on the panel: its name, a
line, and a **+** at the right end. The projects are those
with something queued, waiting or running, in the queue's order, then the
other folders open in VS Code. A job that has ended
is listed only while its project is open in VS Code - the folder itself or
one above it - or while no VS Code window is open at all; a search finds the
rest.
The job you pick, or the form for a new chat, comes up in a box over the foot
of the list. Esc or a press beside it shuts it.

**Search**, at the top, looks in the queue and in every chat; every word must
be in the title, the prompt's first line or the project (`new:` still finds the
jobs that start a new chat). What it finds in the
queue comes first, with the projects it names, open or not. Under them are the
cut-off and open chats as the panel has them, then the newest Claude and Codex
chats of the index. A click on a chat opens its card on the panel, its message
box ready to type in; the column stays. Under the pointer a chat has
**Open** (or **Watch**), as the chip's.

Nothing in this window deletes a chat, by a button or a key: it is the queue's,
and a bin here only ever takes a job. [The panel](guide-overlay.md) and
[`chatrm`](guide-find-delete.md) delete chats.

**Chats cut off** - the ones the limit or a 529 stopped - are rows of the
queue too, the first of their project, with the time they come back at the
right. A click on one opens its card, as on a chat found. The buttons are
signs, each with a tooltip, a row's there under the pointer:
- **▶** on a chat continues that one;
- **▶▶** beside the search box is **Continue all** - queued ahead of the prompts
  waiting, and continued side by side (at most `parallel` at once, where it is
  set), in the list's order;
- **×** beside it is **Leave them**, there while the overlay asks about
  them. Continue here answers the ask for the chats that got a job, so the
  banner and the tray's items go;
- **×** on a chat is **Don't continue**, in place of ▶, where
  [auto-continue](guide-queue.md#auto-continue) will continue it - one click,
  since Continue undoes it. Such a job reads `auto-continues 13:01`, and its box
  says when the limit cut the chat off;
- **Open**, as on a chat found. There is no bin.

A chat's own auto-continue setting (**Default**, **Always** or **Never**) is
under **+** on its card.

Messages waiting for a chat are managed here alone. Its card says only how
many there are and when the first goes, in one line (`2 queued · next sends
13:01`, as [marks](guide-overlay.md#write-to-a-chat-from-its-card)); a click on
that line opens the column at the first of them.

**+** on a project's heading asks what to queue there: **New chat** or
**Queue a task...** (below, under VS Code's tasks).

**New chat** queues a prompt into a **new Claude chat** in
that project; the + pressed again shuts the form, and what you wrote is kept. The
form has the folder (**Browse**, a recent one, or drop a folder on the window
for another), a
name, or none for the prompt's first line, and the prompt. **Drop files** on
the window, or **paste a screenshot** or files copied in Explorer with
**Ctrl+V** - each becomes a chip you can × out, copied into
`data/console/draft/` straight away, so the original can move. The form stays
up while you are in another window. Then:
- **When** - **Next in line** puts it at the front, so it goes next: within
  seconds, or once a slot frees. **In turn** puts it behind what is queued.
  **After a delay** takes `90m`, `2h` or `1d` in the field beside it, and
  sends no earlier than that; for a clock time, use `chatq -At`. It is a list;
  with its box focused, the arrow keys step it without opening it.
- **Mode** and **Model**, two lists on one line - one of Cyberdeck's modes and
  opus, sonnet, haiku. The line under them says what the mode means with
  nobody there to answer.
- A line saying what the paper plane will do - within seconds; once the job
  running now ends; after the limit resets at 13:00.
- The **paper plane**, or **Ctrl+Enter**, queues it. The form shuts
  and the new job is picked in the queue.

(The **+** on the panel's divider is another one: it opens a new chat in VS
Code, there and then.)

Send makes the same job `chatq` makes, and the watcher runs it the same way:
in the background with `claude -p --resume`, into the chat's own history. A
chat open idle in a VS Code tab has the run take the tab's place with its
live view, and comes back up to date as the run ends; open anywhere else,
it shows the reply once that window shows it fresh - the extension does
it, or offers it. A **new chat** runs `claude -p --session-id <id> --name <name>` in
its folder: the id is chosen when it is queued, so a retry after a limit
continues that same chat and never starts a second one. VS Code's chat
list never shows a chat `claude -p` started (**Chats Claude Code hides**,
in [guide-vscode.md](guide-vscode.md)), so a window on that folder is only told it started:
a message from its job's box, or `claude --resume <id>` in a
terminal, reaches it, and the overlay's open chip offers the terminal. From a shell, `chatq -New <folder> [<name>]` queues the same job
([A new chat](guide-queue.md#a-new-chat)).

**The jobs** - those still to go and those that ended in the last
day, each saying where it stands as a sign and a short figure at the right, in
the state's colour. Rest on them for the words (`sends 13:01`, `after #9`,
`running since 12:04, with Ultracode, at effort max`, `waits for a background
command (since 14:02)`, `needs you - Edit denied`, `done 12:10`).

| Sign | The job | Beside it |
| --- | --- | --- |
| triangle | running | since when |
| clock | queued | when it sends, where that is known |
| turning arrow | a continue auto-continue has waiting | when |
| hourglass | held for something | what: the command, `its turn`, `leave its tab` |
| speech bubble | needs you | what it asks or was denied |
| check | done | when |
| cross | failed | why |
| barred circle | skipped, or a chat cut off | why, or when it comes back |

A **+** before a title says the job starts a new chat. A chat found by a search
carries the same signs for what it says of itself.

A job under the pointer shows a **bin** at its right, over its words, that
removes it - its prompt and files, never the chat. It asks first: the first
click turns it red with **sure?** beside it for 5 s, and the status line says
so; a second click in that time removes the job, and after it the bin is as it
was. The second half of a double-click is no answer, and says so. A click on
the bin does not pick the job. **Delete** in the queue list does the same to
the job the keys stand on, else the picked one, again without picking it, and
nothing on a chat's row. A continue removed while it waits is not queued again
for that reset ([auto-continue](guide-queue.md#auto-continue)). Every job has the bin but a running one (cancel it first) and a continue
auto-continue has waiting (**Don't continue** drops that).

**VS Code's tasks** ([Queue a task](guide-alerts.md#queue-a-task)) stand
above their project's jobs, marked `task` where a job has its number, with the
same signs: since when it runs and what follows (`12:04, then Install`), what
it comes after (`after Package`), or the question of one that holds its
queue. They share the list, not the order: a task waits only for the tasks of
its own window, a job only for jobs. A task that ends leaves the list. It has
no bin; pick it for what can be done now:
- running - **Stop** (Ctrl+C, as in its terminal) and **Show in VS Code**;
- queued - **Take it out**, and the others stay;
- holding its queue - **Go on** or **Clear the queue**.

**Queue a task...**, under the **+** of a project's heading, brings its VS Code
window to the front with its list of tasks open, to pick what runs next. It is
dim for a project with no VS Code window open on its folder. A window that has
not answered after 5 seconds is said on the status line.

Pick a job for its box. The top line has its number, its title and where it
stands, and at the right:
- a **bin** - over a running job it is **Cancel**, over a continue
  auto-continue has waiting it is **Don't continue**, over any other
  **Remove**. Cancel and Remove ask first, as a row's bin does.

Under it is a text box:
- a job still waiting has its prompt there. The **pencil** saves what you
  changed, and the job keeps its place. The **paper plane** (or Ctrl+Enter)
  sends the job now, in the words that stand there: to the front, and the
  limit is looked at again, so it goes if nothing holds it;
- over any other job, and over a continue, the box is empty: what you write
  goes to that job's chat with the paper plane, next in line. Over a continue
  with nothing written, the paper plane sends the continue now.

The box shuts when you go to another window, too. What you typed and did not
save or send is there again when you pick the job again, also after the
column has gone and come back. A change to a prompt whose job starts before
you save it is set aside, and the status line says so: it is never sent as a
message.

A running job that asks for a permission shows that first under the text,
below the line saying what runs it and where: what it asks and until when,
**Allow once** and **Deny**, and the whole call
([Approve a tool call from the phone](guide-alerts.md#approve-a-tool-call-from-the-phone)).

Under the text are a line with the provider and, at the right, the folder's
name (the whole path is its tooltip, with the mode of a job whose mode cannot
be changed any more); the files it sends, by name, with their size; the job's
outcome, the reply of a finished one, its last states (a dot in each state's
colour, the time and why); and what else can be done to it now. A button that is
a sign says its words as its tooltip:
- waiting - **When**, its place in the queue: **Now** (as the paper plane),
  **Next in line**
  (at the front, still waiting for a limit to reset) or **In turn** (behind
  what is queued). The list shows the one in force, and **Now** for as long
  as the window is open. **Now** does not stop a run or a chat's turn: a job
  held by one says so over the list, `waits for #2, which is running in this
  chat` or `waits for its chat, which is busy`. A job set for a time
  still ahead shows that time, **At 13:00** (**At 12-24 13:00** on another
  day), and any of the three choices drops it, saying so (a daily or weekly
  repeat that goes early is not sent again at that time). Once the job runs,
  its place is fixed, and a choice says so. Under it, for a Claude chat,
  **Mode** and **Model** as lists, the same as in the new chat's form
  (**Sandbox** for a Codex chat) - a pick changes them for this job before it
  sends. The three lists are marked by a clock, a shield and a chip, and share
  a line where the column is wide enough;
- running, for a Claude chat - **Watch in VS Code**, which
  opens the run's [live view](guide-vscode.md#a-queued-run-takes-the-tabs-place) in its
  window as the overlay's chip does;
- ended - **Requeue** (as "continue" if its prompt already reached the chat);
- waiting or ended, for a Claude chat that has a transcript - **Open in VS
  Code**, which opens it in its window as the overlay's open chip does.

An answer to the overlay's ask that comes after the cut-off chats changed -
from the tray, say - does nothing; the console redraws the list and its
status line says `the chats changed - here they are now`.

Three things the status line says as marks: an hourglass while a job is
being queued; a clock, the number and title once it is queued, with a page
mark and the count where files went; a bin and `#12 · the chat itself
stays` once it is removed. Its tooltip has the whole words. Anything that
went wrong, a file left out included, is words.

The column's width, recent folders, and the new chat's draft - the folder,
the name, the text, the files, the choices - are kept in
`data/console-state.json`, with what a job's box holds unsaved, so a restart
loses nothing; where it stands comes
from the panel. The width is kept in the screen's units, not its pixels, so a
column sized on a 150% monitor holds as much on a 100% one. Windows only
for now; on macOS `chatq`, `chatqlist` and `chatqrm` do the same from a
shell.
