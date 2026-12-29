# Alerts

Part of the [README](../README.md#alerts).

Cyberdeck tells you how a queued prompt went - and, while you are away, how
the chats you run yourself are doing - with a desktop toast, a push to your
phone through Join or ntfy, or a command of your own. With a phone paired,
you can answer an alert from the phone.

**The setup window.** `chatnotify -Setup` opens all of it on the **Phone
alerts** pages of the overlay's Settings window - also **Chat Manager: Phone
alerts...** in VS Code's command palette, and **Settings...** in the
overlay's tray menu, then **Phone alerts** at the window's left. Below, the
setup window means these pages. There are three, **Connections**,
**Replies** and **Alerts**, as tabs at the top; a window just opened shows
Connections first:
- **Connections:** the services you connect once, in four short blocks
  (Join, ntfy, Cloudflare relay, Command), each caption beside its box.
  **Join:** paste the API key from <https://joinjoaomgcd.appspot.com> (the
  **Join API** button) - the key alone, or the whole push URL that page
  shows, whose key and device are taken out of it. **Find devices** (the
  magnifier, or Enter in the key box) asks Join which devices the key has, with Join's
  groups after them - all phones, all Android, every device, in the
  **Devices** list beside it. Pick one, then **Send test** (the paper plane). **ntfy:** a
  topic, server and token. **Cloudflare relay:** the **Worker** box
  (the relay for the phone's sends, set up under Pairing). **Command:** your own PowerShell command,
  run for every alert, and whether it is given the reply link too.
- **Replies:** **Reply from the phone** - ticked on a first setup, so
  **Save** also sends the pairing alert once Join is set; untick it for
  alerts only, and it stays off. Under it the pairing row: a line saying
  which phone is paired (or that taps on alerts open nothing until one is)
  and how long the watcher listens, with **Pair**, **QR** and **Forget**
  icons, and the answers to a pairing, each with **Confirm**
  ([Pairing](#pairing)). Then a **Phone may** list - **Approve tool calls
  from the phone**, **Answer Claude's questions from the phone**, **Show
  Claude's whole answer on the phone**, **Let the phone queue to any chat,
  or start one** - then **Pair at once when only Join carries the pairing
  alert** and **Listen all the time**, and last **Open in VS Code via
  tunnel**, the name of this PC's VS Code tunnel.
- **Alerts:** one list of the events, then **Read aloud**
  ([below](#read-aloud)); **At this PC** - `send`, or `quiet for 1 / 5 /
  10 / 15 / 30 min` after a key or the mouse, and your own number as one
  more choice when the config has another; **Quiet hours**, with a 24 h bar
  of the quiet span between its two times, and what **Still send** in them;
  **Usage at** *n* % - one box per threshold, up to three,
  each with an x to remove it (once there are two) and a + to add one
  ([usage heads-ups](#usage-heads-ups)); **VS Code tasks over** *n* **s**
  ([VS Code tasks](#vs-code-tasks)); and an **Also alert on** list -
  **Chats I run myself, when I'm away** ([below](#chats-you-run-yourself)),
  **When a limit resets with prompts queued**, **Desktop toast**.

**Devices**, **Read aloud**, the events, **Still send**, **Phone may** and
**Also alert on** are lists: the box shows what is chosen (`none`, the
names, or `all`; `nothing` for the last two, and short words such as `tool
calls, questions` for Phone may) and a click, or Space, Enter or Down on
it, opens the list, where a click or Space ticks a line and Esc or a click
outside closes it. A switch's longer explanation is in its tooltip, a
Phone may or Also alert on row's in the row's.

**Pages and dots.** A page with a change not yet saved shows a small dot
beside its name on its tab; one holding a field in error (one a
refused Save named, or a
warning already on screen: plain http for the ntfy server, a bad reply
relay) shows the dot in the error colour. **Phone alerts** at the left
has a dot while any of the three does. Changing page keeps what you typed.
Ctrl+Tab and Ctrl+Shift+Tab (or Ctrl+PageDown and Ctrl+PageUp) go to the
next or the previous page of the whole window. A refused Save, or anything
that sends you to a field, first shows the page that holds it, then puts the
cursor in it.

**Two settings start on in a first setup:** **Pair at once when only Join
carries the pairing alert** is ticked, and **At this PC** says `send`.
"First setup" means no Join key, no ntfy topic and no command yet (Pair at
once also needs that replies were never chosen); a config with any of the
three keeps what it has - an absent setting stays off - and `-TrustJoin` and `-WhilePresent` themselves still default to off.
They reach `data/config.json` with the first Save that writes anything.
With no channel set, one you switch off and save alone is on again when
the window next opens.

**Save** (Ctrl+S) writes `data/config.json` through the same code as the
switches below, so the two never disagree. **Send test** saves first, and
sends in the background, so the window stays live however slow the network
is; closing it with something unsaved asks first, in the window. One window
at a time. It is Windows only; elsewhere `chatnotify -Setup` prints the
switches that do the same.

**The window.** The window is drawn by `chatq-overlay.exe`
(`chatq-overlay.exe --settings phone --root <tool folder>`), with every
control above and four things more:
- **QR code**, beside **Pair phone** (a QR mark and a link, their
  tooltips naming them): saves, then draws the pairing link
  for the phone's camera under the Pair row, with `scan it with the
  phone's camera by 14:32, then Pair on the page that opens` ([By QR
  code](#by-qr-code));
- **Forget phone**, a bin (with a **Forget** / **Keep** question first),
  and **Cancel pairing**, an x, in the same row; the tooltip of each says what it does
  ([Forget and cancel](#forget-and-cancel));
- a countdown, `14:59 left to answer`, while a pairing waits, and after
  it `the pairing ran out at 14:32 - nobody confirmed`;
- a check, 20 seconds after a pairing starts, that something on this PC
  is listening for the answer: if not, `nothing on this PC is reading
  the answer yet - the watcher did not start`, with the watcher's reason
  or `data/logs/watcher.log`.

Its errors are in the window's own words, with no `chatnotify -...` switch
in them. There is no other phone setup window, and nothing is set to get it:
the tray's **Settings...**, the command palette and `chatnotify -Setup` all
reach it, and a second ask brings back the open window. The window takes its
colours from the panel's **Theme**.
When `chatq-overlay.exe` is missing (its download failed) no window
opens: `chatnotify -Setup` says `phone setup did not open: chatq-overlay.exe
is missing - chatnotify -? lists the same settings as switches`, and those
switches do everything the window does. When the process cannot start, the
line gives Windows' reason; when it cannot make its window (it ends with exit
69), the line says so and `data/logs/setup.log` says why. No other window
opens instead.

The window runs each action in chatq's own program (the same file as the
panel's). If it cannot start, or ends with no answer, the window says
`chatq's program did not start: <why>` or `it ended without saying how it
went`, and `data/logs/phone-setup.log` gets one line naming the action and
what happened.

```powershell
chatnotify -Setup                                   # all of it in a window (Windows)
chatnotify -ApiKey <Join key> -Device group.phone   # Join
chatnotify -Ntfy <long random topic>                # ntfy.sh, free
chatnotify -Command '<PowerShell>'                  # anything else
chatnotify -Test
chatnotify                                          # what is set up, and the phone's state
```

| channel | |
|---|---|
| desktop toast | on by default (`-Toast off`); nothing leaves the PC; skipped while Character view is up (the overlay is the alert there) - the phone, your command and `alerts.log` still get it |
| Join | keys at <https://joinjoaomgcd.appspot.com>, the **Join API** button; DPAPI-protected on Windows. The alerts about one chat are one notification on the phone, and carry Cyberdeck's icon |
| ntfy | published as JSON, so Hangul survives; the topic works as a password — pick a long random one, or your own server with `-NtfyServer` / `-NtfyToken` |
| Web Push | turned on from the reply page on the phone ([Web Push](#web-push)) |
| your command | runs with `$env:CHATQ_EVENT`, `CHATQ_TITLE`, `CHATQ_TEXT`, `CHATQ_PRIORITY`, `CHATQ_JOB` (the job's `#<seq>`; none for an alert the shared reply poll sends while two or more runs go), `CHATQ_PRESENT`; the text never goes on a command line; 30 s at most. With `-CommandLinks on` it is a phone channel as well: an alert that reaches the phone hands it the reply page's link as `$env:CHATQ_LINK` - one at the PC still runs it, with none - and it can carry a pairing, for a phone with neither Join nor ntfy over https |

| `chatnotify` switch | |
|---|---|
| `-Setup` | the setup window (Windows); elsewhere it prints these switches |
| `-ApiKey <key>` `-Device <id>` | Join. `-Device` takes a device id, a group (`group.phone`, `group.android`, `group.all`) or a device's name - or up to 5 ids and names, `-Device <id1>, <id2>`. Set it again to drop one. A whole push URL works, quoted or bare: Enter quotes a bare one, since PowerShell would stop at its first `&`. With `$ChatNoKeyBindings` or no PSReadLine, quote it yourself. With no phone paired it asks `pair the phone now...? (y/n)` in a console (a `y` sends the pairing alert in place of the test), else prints how to pair |
| `-Devices [-ApiKey <key>]` | the devices on the Join key saved, or on the one given, and Join's groups |
| `-Ntfy <topic>` `-NtfyServer <url>` `-NtfyToken <token>` | ntfy; offers to pair the phone, as `-ApiKey` does |
| `-Command '<PowerShell>'` | your own command on every alert; `''` removes it |
| `-CommandLinks on\|off` | give the command the reply link, `$env:CHATQ_LINK`, on an alert that reaches the phone; off by default, as the link is a key to the reply page and goes wherever your command sends it |
| `-Buttons on\|off` | [answers as buttons](#buttons-on-the-notification) on ntfy's notification; on by default. They open the reply page with the answer marked and save no tap; Join's notification has none |
| `-Push off` | drop every browser [Web Push](#web-push) goes to; it is turned on from the phone's page |
| `-Toast on\|off` | the desktop toast |
| `-QuietMinutes <n>` | how long since your last keyboard or mouse input the phone stays quiet; 5 by default, 0 never quiet |
| `-Events done, failed, 'needs input'` | only these reach the phone - of `started`, `needs input`, `done`, `failed`, `limited`, `overloaded`, `waiting`; `all` for every one. The toast, the command and `alerts.log` still get every event, and tests, replies and the pairing push always go |
| `-LiveAlerts on\|off` | alerts about [the chats you run yourself](#chats-you-run-yourself); on by default |
| `-WhilePresent on\|off` | send to the phone while you use the PC too, as soon as it happens; off by default ([details](#chats-you-run-yourself)) |
| `-Reply on\|off` | [answer alerts from the phone](#reply-from-the-phone); `on` with no phone paired starts a pairing |
| `-Pair` | pair a phone, afresh ([Pairing](#pairing)) |
| `-Pair -Qr` | pair by the phone's camera: the link drawn as a [QR code](#by-qr-code) in this console, no push; `-Qr` alone does the same |
| `-Confirm 123456` | confirm the code the phone shows |
| `-Forget` | this PC forgets the paired phone: it stops taking replies until it pairs again, and alerts already out stop opening a reply; its pairings with other PCs stay ([Forget and cancel](#forget-and-cancel)) |
| `-CancelPair` | end a pairing that waits: its alert or QR code stops working now; a phone that is paired stays |
| `-TrustJoin on\|off` | pair at once, no code, when Join alone carries the pairing alert - trusts Join's servers with control of the PC ([why](#pairing)); off by default |
| `-ReplyPage <https URL>` | serve the reply page from a copy of your own; `''` for the default again |
| `-UsageAt 75, 90` `-UsageAlerts on\|off` `-UsageReset on\|off` | [usage heads-ups](#usage-heads-ups): the thresholds (up to three), and the alerts around a reset |
| `-TaskAlerts on\|off` `-TaskMinSeconds <n>` | [VS Code tasks](#vs-code-tasks): an alert when a task ends; on by default, for a task that ran 30 seconds or more (0 to 86400) |
| `-QuietHours 00:00-07:00\|off` `-Urgent failed, 'needs input'` | [quiet hours](#quiet-hours), and what still comes through; `-Urgent none` for nothing |
| `-Reping <min>\|off` | [a second alert](#a-second-alert-for-a-question-left-waiting) for a queued job left needing your answer, 15 to 720 minutes after it stopped, and a last one as long after that; `off` by default |
| `-Say 'needs input', failed` `-SayLanguage auto\|en\|ko\|<code>` | [read aloud](#read-aloud) on the phone, through Join; `-Say none` for nothing |
| `-Permit on\|off` `-PermitWait <min>` `-PermitTools <names>` | [approve a queued run's tool call from the phone](#approve-a-tool-call-from-the-phone); off by default, 10 minutes to answer (1-25), `default` for the usual tools |
| `-PermitChats on\|off` | [approve a tool call of a chat you run yourself](#in-a-chat-you-run-yourself) from the phone; on by default once a phone is paired, held for as long as `-AskWait` says |
| `-Ask on\|off` `-AskWait <min>` `-Manual` | [answer Claude's questions from the phone](#answer-claudes-questions-from-the-phone) in a chat you run yourself; on by default (the watcher adds the plugin `chatq-ask` to Claude Code as it starts), held for the phone 240 minutes (5-720). `off` removes the plugin; `-Manual` prints the hook for your settings instead |
| `-FullText on\|off` | [Claude's whole answer](#the-whole-answer) on the page of a `done`, `needs input`, `failed` or `limited` alert; on by default |
| `-Compose on\|off` | [the board](#the-board-any-chat-from-the-phone): the phone may queue to any chat, act on the queue and start new chats; on by default |
| `-Listen alerts\|always` | when the PC reads the phone: while an alert is out (the default), or all the time while a phone is paired |
| `-NewMode <mode>` | the mode a chat started from the phone runs in, then brought down to `reply.maxMode`; `default` unless set |
| `-ReplyMaxMode keep\|<mode>` | the highest mode a phone reply runs a job in; `keep` (the default) runs it in the chat's own mode |
| `-Tunnel <name>\|off` | [an **Open in VS Code** link](#the-whole-pc-in-vs-code-through-a-tunnel) on the board, to this PC's VS Code Remote Tunnel; none by default |
| `-Relay <https address>\|off` | the phone's page sends and polls through your relay instead of ntfy.sh (**A relay for the phone's sends**, under the phone channel's limits); a change reaches the phone when it is paired again; none by default |
| `-Test` | a test alert, through everything set up, even while you are at the PC; says `taps on alerts open nothing until the phone is paired` when none is |
| `-Off` | Join, ntfy, Web Push and the command off; alerts still go to `alerts.log` and the toast |

A few settings are only in `data/config.json`:

| key | default | |
|---|---|---|
| `parallel` | no limit | at the top: the most queued jobs chatqd runs side by side, one per chat; left out, every chat's job runs at once; `1` runs one at a time; read at each pick, so a change needs no restart, and lowering it stops no run that is going. A value that is not a whole number counts as no limit, and `chatqd.log` says so |
| `push` | none | [Web Push](#web-push)'s key and browsers, written by the watcher when the phone's page turns it on |
| `join.perChat` | `true` | alerts about one chat share one notification on the phone, so `done` replaces `started`; `false` stacks them |
| `join.icon` | Cyberdeck's icon | the icon URL Join shows; `""` for none |
| `reply.hours` | `12` | how long an alert can be answered, and the watcher listens after it |
| `reply.maxMode` | `keep` | the highest permission mode a job a reply queues or requeues runs in; `keep` is no cap - the chat's own mode (`-ReplyMaxMode`) |
| `usage.soonMinutes` | `10` | how long before a reset the soon alert goes; `0` for none |
| `permit.on` | `false` | a queued run's permission prompt asks the phone (`-Permit`) |
| `permit.waitMinutes` | `10` | 1-25; then the call is denied (`-PermitWait`) |
| `permit.chats` | `true` | a permission prompt of a chat you run yourself asks the phone too, once one is paired (`-PermitChats`); any value but `true` turns it off |
| `permit.tools` | `Bash`, `PowerShell`, `Edit`, `Write`, `MultiEdit`, `NotebookEdit`, `WebFetch` | what the phone may approve; `mcp__server__*` for an MCP server's tools (`-PermitTools`) |
| `permit.maxPerRun` | `10` | how many calls one run may ask about |
| `ask.on` | `true` | the phone may answer Claude's questions in a chat you run yourself (`-Ask`) |
| `ask.waitMinutes` | `240` | 5-720; how long the hook holds a question for the phone - the dialog stays open either way (`-AskWait`) |
| `ask.maxOpen` | `5` | 1-20; questions held for the phone at once, one hidden `chatqd` process each |
| `reply.fullMax` | `30000` | the characters of a whole answer sent at most (2000 to 200000); over it the start is left out |
| `reply.downPerDay` | `150` | whole answers sent through ntfy.sh a day at most; boards, lists and acks stop 50 after that (at most 200). What a relay keeps is not counted |
| `reply.tunnel` | none | this PC's VS Code Remote Tunnel name, for the board's **Open in VS Code** link (`-Tunnel`) |

**The phone stays quiet while you are at the PC** — keyboard or mouse used in
the last 5 minutes (`-QuietMinutes`, 0 turns it off) — since the toast already
says it there. `chatnotify -Test` always goes through.

An alert about a chat is titled with the chat's name after the event's
mark, and its text leads with the event: **✅ Release notes** over `done · 4m
· 2 turns`. One whose text names no chat - usage, a test, most replies -
is titled `📊 Mk.5 · usage` over its text as it is. A chat's name
goes in the title only where the text already had it. A
[VS Code task](#vs-code-tasks)'s is titled with the task's name: **🏁 Try**
over `finished, 2m 14s · folder`, **❌ Package** when it failed.

| event | mark | priority | says |
|---|---|---|---|
| `started` | ▶️ | 0 | chat, mode, first line of the prompt; `open in VS Code: do not type in it until done` when a view of the chat is still open beside the run, `open in a terminal too: do not type there until done` for a terminal's ([the handover](guide-vscode.md#a-queued-run-takes-the-tabs-place)) |
| `needs input` | ❓ | 2 | chat, what was denied, the end of the reply; for a chat you run yourself, what it waits for and its folder |
| `done` | ✅ | 1 | chat, how long, the end of the reply (`asks:` when it ends on a question). Or [a VS Code task](#vs-code-tasks) that exited 0, with 🏁 in place of ✅: `finished, 2m 14s · folder` |
| `failed` | ❌ | 2 | chat, why — including a refused login, in the CLI's own words, or giving up. `folder gone - moved or renamed? queue it again` is always sent, even at the PC or in quiet hours: the job never runs in another folder, and the job's reason names the one the chat works in now. Or [a VS Code task](#vs-code-tasks) that exited with another code: `failed, exit 1, 41s · folder` |
| `limited` | ⏸️ | 0 | the limit came back mid-run; when it continues. Or a chat you run yourself the limit cut off, in place of its `done`: when [auto-continue](guide-queue.md#auto-continue) continues it, or priority 1 when nothing is queued |
| `overloaded` | ⚠️ | 0 | a 529, or a Codex 5xx or "at capacity"; what status.claude.com says, for Claude; a reminder after 6 h |
| `waiting` | ⏳ | 0 | a queued prompt's chat has been busy for 2 h - or held by an agent or workflow it started; Cyberdeck waits until it is free. Or, at priority 1, a queued run made no progress for 45 min: `quiet for 45 min, still running` ([no time limit](guide-queue.md#when-it-sends)) |
| `test` | 🔔 | 1 | `chatnotify -Test` or the window's **Send test** |
| `reply` | 💬 | 1 | the PC's answer to a reply from the phone, or to a pairing |
| `pair` | 🔗 | 2 | the pairing push |
| `usage` | 📊 | 0/1 | a window at a threshold, a reset coming with prompts queued, or one that came |
| `summary` | 🌙 | 1 | what quiet hours held |
| `permission` | 🔐 | 2 | chat, which kind of call, and by when - the call itself sealed in the link ([approve it](#approve-a-tool-call-from-the-phone)); a queued run's is always sent, even at the PC, a [chat you run yourself](#in-a-chat-you-run-yourself)'s only once you are away |

A Tasker profile finds the event at the start of the text, or after
`Mk.5 ·` in the title; Join's group is `chatq`. Alerts also
go to `data/logs/alerts.log`. What they carry — the chat title, the end of the
reply — passes through the push service's servers
([what else](#what-passes-through-whose-servers)).

`chatnotify` alone prints what is set up: Join and its device, ntfy, the
command, the toast and the quiet minutes, the events the phone gets, whether
the chats you run yourself alert and what stops them (quiet minutes 0, or
no overlay running), and whether replies
are on - the phone paired and since when, how long the watcher listens, the
last reply, and the answers to a pairing still waiting for their code.

## Web Push

The alerts can also go to the phone's browser itself, with no app: the PC
posts each one to the browser's own push service (Google's, Mozilla's,
Apple's or Windows'), encrypted so that only that browser reads it. It needs
the native program.

**Setting up.** Pair the phone ([Pairing](#pairing)), then turn push on from
the reply page on that phone - **Turn on**, beside the bell at the board's
foot - and allow its notifications. On an iPhone, add the page to the Home
Screen first: Safari gives push to installed pages only. The PC sends one
test push back. Up to 4 browsers; a fifth takes the oldest's place.

**What goes there.** What would go to Join or ntfy, under the same switches
(events, away, quiet hours, held summaries), with the same reply link; a
phone with push alone can still answer. One channel failing does not stop
another. A permission request of a chat you run yourself is replaced, once it
ends, by a line saying how. The pairing alert never goes this way.

**Turning it off.** From the page, or `chatnotify -Push off` on the PC for
every browser. Pairing again and forgetting the phone drop them too, so turn
it on again after either. A browser whose push service says it is gone is
dropped, and the log of what sent the alert says so once (`replies.log`,
`watcher.log`, `chatqd.log` or `permit.log`).

**What the PC keeps** is in `data/config.json`, `push`: its own signing key,
and each browser's address and secret, the key and the secrets protected as
the Join key is. No log line holds an address.

## Reply from the phone

Turn it on with `chatnotify -Reply on`, or **Reply from the phone** in the
setup window, and [pair the phone](#pairing). `-ApiKey`, `-Ntfy` and
`-CommandLinks on` offer to pair when no phone is paired (`pair the phone
now...? (y/n)` in a console, one line saying how otherwise), and
`chatnotify` and `-Test` say `taps on alerts open nothing until the phone is
paired` until it is. From then on every phone alert
carries a link: tap the notification, and a page opens on the phone with the chat's
title, the job's number and the event. Type the chat's next prompt, or pick
one of the acts the alert offers, and tap **Send**, the round button with the
paper plane: it stands beside the one thing it would send, and nothing goes
without a tap on it. **Status** is a link in the foot, one tap, and is
not among the acts below (it is the only one when nothing else is
offered):

| alert | what it offers |
|---|---|
| `done`, `limited`, `overloaded`, `waiting` | a message · Status |
| `limited`, a continue queued - auto-continue's, or a run of Cyberdeck's the limit cut | a message (goes after the continue) · Don't continue · Status |
| `needs input` | a message · Allow edits & continue (Claude) · Continue · Skip · Status |
| `failed` | a message · Retry · Skip · Status |
| `started` | a message (queued after this run) · Stop · Status |
| `test` | **Send a test reply** |
| about no chat - the PC's answer to Status, a test reply or a pairing | **Status** · Send a test reply |
| a chat you run yourself | a message · Status |
| `usage`, a reset coming | **Send now** · Status |
| `usage`, any other; `summary` | **Status** |

- **Send** is the one button. The message box is a bubble of your own, with
  Send at its right. Every other act is a bubble inside the **Messages**
  frame, at its foot, one under the other: tap one to pick it, and it lights
  and Send moves beside it. A tap in the box, or typing in it, picks the
  message again. (Panel draws the bubbles round and an up arrow for the
  plane.) Where there is one act and no message - a test alert, **Send now**,
  an answer to Claude's question - that bubble carries the name and Send, and
  one tap sends it. A permission request picks nothing for you: no Send shows
  until you pick. While Send is off a line under the box says why (under the
  **Messages** frame where there is no box; with **Deny** picked it is over
  the note box, where the keyboard does not cover Deny's question):
  `Type a message`, `Pick Allow or Deny`, `1 of 2 answered - question 2 has
  no answer`. The bubbles stay at the frame's foot while the talk scrolls;
  with the keyboard up they scroll with the talk instead. On a short phone
  the frame keeps room above them to read in, and the page scrolls.
  After an act the pick goes back to its
  default, so a second tap on Send does not repeat a Skip or a Stop.
  Sending the message queues the text as the chat's next prompt, as `chatq` would. A
  `needs input` job answered this way is skipped, "answered from the phone
  with #13". Links in the text are written so that none resolves: nothing in
  `data/queue` comes along with it. The same words for the same chat, while a
  job of that text is still queued or running, are queued once: the push says
  `the same reply is already queued as #22`. The same words after the first
  finished queue as before. After a Send, while the box still holds the
  words just sent, Send is off, an outline: the page does not
  send the same words twice. Under an answer, the message sent shows as one
  in the talk, with an hourglass while it goes and then a check; one that
  failed leaves again.
  Changing the words, or picking another act,
  turns it on again. A send that failed was not sent: the button shows a
  round arrow, and a tap on it tries again.
- A few short states show as marks instead of words: a turning arrow while a
  message goes (on Send; it stands still where the
  phone asks for less motion) and while earlier messages are fetched, a check
  and an hourglass once it has gone and the PC is still to answer, a check and
  *the PC answers with a push* after a message from an alert, a check after
  **Copy**, and a clock before a permission request's time. A screen reader
  reads the full words. A failure, a refusal and every other sentence stay in
  words.
- **Continue** and **Retry** queue the job again - as "continue" when its
  prompt already reached the chat, else with its prompt.
- **Allow edits & continue** queues a `needs input` Claude job again in
  `acceptEdits`, when its mode was below that.
- **Skip** skips a job queued, failed or waiting on input; **Stop** stops
  a running one. Picking the act and tapping Send are the two taps:
  there is no "Tap again" on these, and Send sends once, so a double tap
  does nothing more. **Don't
  continue** is a skip too: the continue auto-continue queued goes, and
  that cut-off is not queued again.
- **Status** (the link in the foot) answers with the status line, each
  open job and the usage, each window with the time left until it resets:
  `Claude 5h 42% (2h10m), week 18% (3d4h)`. A window whose limit the queue
  is waiting out reads `5h limited (2h10m)`. A figure 10 minutes old or
  more ends with when it was read, `as of 12:00`.
- **Send a test reply** answers with `reply reached <PC> after 3 s`: the
  whole way back, checked. `chatnotify -Test`, then a tap on the test
  alert, is the way to try it.

### Buttons on the notification

ntfy's notification shows the choices as buttons, so they are on the lock
screen: a `needs input` alert shows Continue, Allow edits and Skip (a Codex
chat has no Allow edits), a `failed` one Retry and Skip, a permission
request Allow once and Deny, a limit with a continue queued Don't continue,
and a usage heads-up that a reset is near Send now. A button opens the
alert's own page with that answer marked - its bubble outlined, and `Chosen
on the notification - pick Continue, then tap Send` - and you
pick it and tap Send there. The mark only marks: it picks nothing, focuses nothing and
sends nothing.
**The buttons save no taps.** Only the page holds the phone's key, and a
button that answered by itself would have to carry something the ntfy
server could read and anyone who reads the topic could use; Cyberdeck does not
do that. The gain is seeing the choices without opening the page, and the
page opening with one marked. The marked answer is sent the way any pick
is: pick it, then Send. If the page no longer
offers that answer (a permission's deadline passed, the job moved on), it
says `The notification's answer is not offered here now - pick one above`
and marks nothing.

ntfy only: Join's notification has no buttons, and neither has the pairing
push or any other alert. They need ntfy over https, a paired phone and
Reply on; `chatnotify` says `on, but none show` when it is missing. A push
that would pass 8000 bytes goes without its buttons, with its link.
`chatnotify -Buttons off` takes them away (`phoneButtons` in
`config.json`); `-Buttons on` brings them back. There is no control for it
in the setup window yet.

The page seals what you send on the phone - AES-256 and an HMAC-SHA256,
under a key made from the phone's own key and that alert's id - and posts it
to an ntfy.sh topic Cyberdeck made for this. The watcher polls that topic,
outbound only - nothing listens on the PC - does what the reply says, and
answers with a 💬 `reply` push, itself an alert with a link, so the
answer can be answered in turn. A push that only says a prompt was
queued (`queued #14 for ...`) carries no link: the page that sent it is
still open, and the run's `started` alert brings one.

**When it goes in.** A prompt sent from the phone waits while the chat is in
a turn, or has an agent or a workflow out, as any queued prompt does. It does
not wait for a background command, such as a test suite the chat started: it
runs beside the chat, whose tab and command are left as they are. The tab
does not show the answer until it is reloaded.

**In the chat's own mode.** A job a reply queues or requeues runs in its
old job's own mode, or else the chat's own, as it would at the PC - so a
chat in `auto` keeps `auto`, and Ultracode with it. `chatnotify
-ReplyMaxMode <mode>` (`reply.maxMode`) sets a cap instead, and the mode
is brought down to it; the ladder is `plan`, `default`, `manual`,
`acceptEdits`, `auto`, `dontAsk`, `bypassPermissions`, and `-ReplyMaxMode
keep` lifts the cap again. Nothing in a reply picks a mode, and the push
says so when one was brought down: `runs in acceptEdits, the phone's
limit`. Under a cap a Codex job never runs in a sandbox wider than
`workspace-write`: the sandbox it would run in - its own `-Sandbox`, else
the chat's - is brought down to that and set as the job's own, and the
chat's own word is left as read. The board's queue rows carry the job's
sandbox (or mode), so a job whose chat is not on the board still says
what it runs in.

**Only on what the phone was shown.** An alert keeps the chat and the job as
it showed them, and the chat's transcript length then. **Send**, **Retry**
and **Allow edits & continue** do nothing when the chat took a prompt since
- typed at the PC, queued there while Claude worked, or another job's; not
the phone's own - and those, **Skip** and **Stop** do nothing when the job
was queued again, run again or stopped again since: the push says `Radar viewer moved on at the
PC since that alert` or `#13 is needs-input now, not as that alert saw it`,
and its link is about the chat and the job as they are now, so a text that
still stands goes from there. A `needs input` job whose chat was answered at
the PC is closed then, "answered in the chat", as the overlay closes one.
**Send** from a `started` alert still goes while that run goes on, once it
ended, or once a limit or a dropped network put it back in the queue - not
once it stopped on a question the alert never showed. **Skip** and **Stop**
go by the job alone. Only what was written to the transcript after the
alert is read, so a long turn or a compaction after the prompt hides
nothing; the job's own prompts are its own, unless a person typed during
its run; a background task's notice is no one typing. A job's own mode
carries into a **Send** only while nothing went into its chat after it: then
the chat's own, as the PC left it, when lower -
`runs in plan, the chat's own at the PC`. A Codex chat is checked the same
way, from its rollout: a prompt typed into it at the PC after the alert is
the chat going on. Codex does not record who typed a prompt, so one sent
while a job of the phone's ran counts as that job's own.

**How long.** An alert can be answered for `reply.hours` (12), and 20 times.
Once one has gone out, the watcher listens that long: a running one from its
next pass, and when none runs one is started just to listen - and started
again by the next shell after a reboot. It polls every 15 s, and every 30 s
while a job runs, so a **Stop** reaches the run it is about. It never keeps
the PC awake to listen: a reply sent while the PC sleeps waits on ntfy.sh,
which keeps a message 12 hours, and is read when it wakes - if it is under
an hour old then. Later, it would land in a chat that went on without
it. `chatqrun -Stop` stops the listening too, until the next alert that can
be answered.

**Refusals.** A reply to an alert that expired, a reply the phone's clock
says was sent more than an hour ago - 10 for **Status** and a whole
answer asked again - and the 21st reply to one alert do nothing; the phone
is told so each time, with no link; of a too-old reply at most once per alert every 10 minutes, since an old message posted again looks the same. The same message posted again runs once. The
text is 8,000 characters at most (the page stops at about 2,900 bytes).
`chatnotify -Reply off` keeps the phone paired but makes every alert out
there dead, and stops the listening; `-Reply on` picks up again with no new
pairing, and nothing sent while it was off is ever run.
`data/logs/replies.log` says what became of each reply, for one that seemed
to go nowhere.

**The page** is `docs/reply.html`, one static file served by GitHub Pages at
<https://phal40lax78.github.io/cyberdeck-mk5/reply.html>: the
repository's **Settings → Pages** has it deploy from the `main` branch,
`/docs` folder. A fork that serves its own copy the same way points
`chatnotify -ReplyPage` at it.

The page wears the Character view's look: the quest tracker's rows and the
game's phone messages - corners cut, never rounded, a small tail on a
message. In the phone's **dark mode** it takes the HUD's palette too:
near-black, dark teal panels, yellow headers, your own messages in green
with a cyan Send, HUD red for a row's age and what is cut off, mint for
what works, in a condensed face from the
phone's own fonts (none is loaded).

### The whole answer

A `done`, `needs input`, `failed` or `limited` alert about a chat also
brings the chat's whole last turn: the page shows it above the box you answer in,
`Claude's answer - 14:02`, rather than the alert's 200 characters. Claude's
text, with code blocks, inline code, headings and bold drawn and tables
kept in columns, **split into messages as the game's phone has them**
(`CLAUDE · 14:02` heading the turn): each paragraph is a message of its own,
a heading goes in the message of what follows it (alone, if nothing does),
and a code block or a table is one message, never split; the tools and
notes sit between the messages. In a chat's view its newest prompt is the
message you sent, `YOU`, on the right, and so is what you answered
Claude's question in the chat (the option you picked, or what you typed
under Other, one answer a line). Each tool it used is one line,
`-> Bash git status`, and
three or more in a row folded into `-> 5 tools`, a tap away; a limit or a
529 as a note. Links stay text. It shows whole; there is no **Show all**
and no **Copy** button (select the text to copy it). For a job Cyberdeck ran it is that run, from its own
log; for a chat you run yourself, the transcript from your last prompt
on. A Codex or Antigravity job's alert brings its answer too, headed by
its own name; one of those chats you run yourself sends no alert, and its
last answer is read from the board.

On the alert's page (once its answer is there) and in a chat's view the
talk is always that box: the head at the
top, the reply box at the foot, and between them the talk, which fills
the rest of the screen, scrolls in place and opens at the newest
message. A code block there shows as one line, `[code, 3 lines]`.
**Pull down at the top of the talk**
(or tap **Earlier messages**) for the stretch before, about
`reply.fullMax` characters at a time, put above what you were reading;
again until `Start of the chat.` Where Claude Code compacted the chat, a
line gives its own words and time, `Conversation compacted · 13:02`.
Claude, Codex and Antigravity chats alike, but not while the keyboard is
up. A Codex or Antigravity chat shows your prompts, its answers and a line
per tool, with no compaction lines, and a Codex prompt loses its line
breaks. Each page is one
of the day's whole answers. On an alert's page the first page ends where
the alert's turn began, however the chat went on since, and paging uses
none of the alert's own answers.

Over `reply.fullMax` (30,000 characters) the start is left out, since the
conclusion is at the end, and the page says how much. The PC sends it just
before the push, so it is usually there as the page opens; the page looks
for 30 s, and then asks the PC for it itself, once, with no button: the PC
sends it again while the watcher listens - also once ntfy.sh has dropped it
(12 hours, or 3 for a long one), or the relay that kept it (12 hours). An alert that came without the whole answer
asks as it opens. This is the one thing the page sends without a tap: the
act `read`, sealed and bound to the alert, at most once per alert opened,
and it changes nothing on the PC. If it fails or the PC does not answer, the
page says so in words and does not ask again. The page keeps none of it: a
reload fetches it again.
Nothing is sent for other events, past the day's `reply.downPerDay` (150)
through ntfy.sh, or with `-FullText off` - **Show Claude's whole answer on the phone** in
the setup window.

### The board: any chat, from the phone

Open the reply page with no alert - a bookmark of
<https://phal40lax78.github.io/cyberdeck-mk5/reply.html>, or **Add
to Home screen** - on the paired phone, and it is the overlay, phone-sized,
under the PC's name. Where an icon stands for words here, a tooltip and a
screen reader give the words.
- usage, a line and a bar per window, with the time left until it resets
  (`42% (2h10m)`) and `as of` when the figure is 10 minutes old or more;
- a header per project (the chat's folder, else `OTHER`) with its chats
  under it, the project with the most urgent chat first and a project's
  waiting chats before its working, cut off and idle ones, then one line,
  `Also open:`, naming the open VS Code windows whose folder has no chat; then
  **Queue**, **Recent** and **Older chats**, in the overlay's order and
  colours, as the quest tracker's rows: a badge for the state - a yellow square with a `!` for
  work, a red empty box for a chat that waits on you or is cut off, a green
  one with a tick for a recent one, a dim empty one for the rest - the
  chat's folder as a small yellow line of capitals above its title, where
  it runs (VS Code or a terminal), its newest prompt, its age, the
  dot of a turn not seen yet, `quiet 14m` on one at work that has
  [gone quiet](guide-overlay.md#a-chat-gone-quiet), and the jobs riding on it; a job's
  number and when it sends, as `chatqlist` has it less the word `sends`
  before `after #13`; a job that needs input has the waiting mark beside its
  number, and a cut-off row has the cut mark before the time it comes back.
  A row that waits on you
  says **ANSWER** (a question or a permission) or **REPLY** in place of its
  age. A job whose chat is listed above is one line in **Queue**. A chat
  whose last answer you read here loses its dot in this tab until something
  new comes; the PC's own dot stays until **Mark read**;
- **All**, then the chats that need you and the queue, each its mark and a
  count, over the list when there is anything to pick; the tab's title
  counts the chats that wait, `(2) chatq board`;
- a search over the titles and folders, every word in any order, Hangul
  as typed;
- **Older chats** under them, a tap away: the PC's 30 newest Claude,
  Codex and Antigravity chats that the board does not show, each with the mode a message
  to it would run in - the cap with `(phone's limit)`, such as
  `acceptEdits (phone's limit)`, when a `reply.maxMode` set brings it down;
- at the foot, **+ New chat**, whether the PC listens - the wifi mark alone
  for all the time, the mark and `until 14:05` while an alert is out, and in
  words while it listens only when one is - and **Status**, whose answer
  shows under the header and stays, through the board's own refresh, until
  **Close**; and **Look**
  ([below](#the-pages-look)).

Tap a chat for its view: its folder, then one line with where it runs (and
the provider, when it is not Claude) and the mode a message
runs in - the chat's own, from its newest record, or the cap with
`(phone's limit)` when that is above a `reply.maxMode` set; for a chat
whose mode the PC could not read, `at most <cap>` under a cap and `the
chat's own mode` with none, the default - then, on the next line, what a
message would do (`a message goes next`; for a chat that is working, the run
mark and `goes when this turn ends`; for one cut off, the cut mark and its
reset or reason, with what auto-continue does), its newest prompt, a box with **Send** beside it -
the text queued as that chat's next prompt, as `chatq` would - and, at the
foot of the **Messages** frame, a bubble for what fits its state:
**Send now** (as `chatqrun <n> -Now`), **Skip**, **Stop**,
**Continue**, **Allow edits & continue**, **Retry**, **Continue at reset**
for a chat cut off with nothing queued - an answer for that cut-off, as the
overlay's Continue is, so a continue you then skip stays skipped -
**Don't continue** for a continue queued for it, and **Read the last
answer**. Skip and Stop take a second
tap. A job that needs input is left alone by a message: only Continue or
Allow answers it. **+ New chat** lists the folders Cyberdeck already knows -
the board's chats', the console's, the queue's - never a path typed on the
phone; pick one, name it or not - unnamed, it goes by `phone chat 14:02`
until Claude titles it, and its alerts from then on by Claude's title -
and it starts in `reply.newMode`
(`default`: anything that would ask is denied), brought down to
`reply.maxMode` once one is set. Each answer comes back on the page, and
anything that changed the queue also as the usual 💬 `reply` push -
a new chat's naming neither its title nor its folder, which the phone sent sealed.
A Send, a new chat or a continue queued gets that push with no link.
**Other chats** at the foot of an alert's page opens the board; **Board**
goes back to it.

A Claude chat's view also has buttons for the chat itself, under its name,
an icon each - a screen, a tick or an envelope, a box and a bin - and
**Sure?** in words on one that is armed:
- **Open on PC** opens it there, as a click on its row in the overlay does. A
  chat in a terminal has no such button;
- **Mark read** or **Mark unread** sets its dot at the PC. The overlay keeps
  the dots, so it must be running, and a chat in the middle of a turn has none
  to set;
- **Archive** puts it away; `chatrestore` at the PC brings it back;
- **Delete** deletes it, on a Windows PC into that PC's
  [Recycle Bin](guide-find-delete.md#deleting-a-chat).

Open and the marks take one tap. Archive and Delete need more, so that a stray
thumb does nothing: in the **HUD** look, **hold** the button until it fills; in
**Panel** and **Match the PC**, tap it, then tap **Sure?**. A tap in HUD only
says so. Neither is there while the chat works, is stopped at a question or a
permission at the PC, is open in a terminal, or has a prompt queued or running.
The PC checks all of that again, and that nobody typed in the chat since the
board came and nothing it started still runs in the background; otherwise it
keeps the chat and says why. An auto-continue queued for the chat goes with it.
A job that needs input does not hold its chat: it stays in the queue, where
**Skip** closes it. A request that reaches the PC more than 10 minutes late is dropped,
and an hour takes 10 archives and deletes at most. Codex, Antigravity and
Copilot chats have none of these buttons on the phone.

In the talk a code block is one line, `[code, 12 lines]`: a tap opens it, with
a **Copy code** of its own. **Copy**, at the end of the answer, takes all of it.

#### The page's look

**Look**, at the board's foot, is kept on the phone and holds for an alert's
page as well:
- **HUD**, the default: Character view's in a phone's dark mode, a plain light
  page in its light mode;
- **Panel**: Panel view's colours and round corners, dark or light as the
  phone is;
- **Match the PC**: the panel's **Theme** on the PC - Dark, Light, or VS
  Code's own colours, whatever the phone is in. With **System**, and until
  the PC has said its theme, it is Panel. The PC sends the theme in the
  sealed board, so a change at the PC shows with the next board; with two PCs
  it is the one whose board you saw last. Text is held to a readable contrast
  on every colour, as in the panel, so a faint theme comes out a little
  stronger here.

The board comes from `data/overlay.json` while the overlay keeps it fresh,
else from a look at the open chats, the queue and the tools' own usage
caches, and the page says `The overlay is not running - some rows may be
missing`. It asks on open, on the refresh button at its top, and every 30 s
while it is on the screen, for 10 minutes, then says `Paused - tap the
refresh button`; never in the background. The PC builds one board per 10 s
at most, and a second ask within that gets the same one again, unless the
phone changed the queue
since. With no overlay running, the look at the chats is kept for 40 s, as
it is the slower part, but the queue and each row's jobs are read again on
every ask, so a job just queued from the PC shows at once. A cut-off row
says what [auto-continue](guide-queue.md#auto-continue) will do about it - the cut
mark, then `13:00 · auto-continue queues it`; with no reset time to show, the
words, such as `cut off - limit over` - with the overlay running or not.

**The PC has to be listening.** It reads the phone while an alert is out,
as for a reply - usually the case while you are away and chats finish. For
any time, `chatnotify -Listen always`, or **Listen all the time** in the
setup window (Replies page): while a phone is paired, the watcher stays running
and asks ntfy.sh every 20 s - every 6 s for two minutes
after the phone asked for something, and your own relay's store, where you
have one, every 2 s for those two minutes. It never keeps the PC awake: a
sleeping PC answers when it wakes, if the board's ask is under 10 minutes
old and a change under 30. `chatqrun -Stop` ends it until the next shell
or overlay start. A PC that does not answer within 45 s gets the card `No
answer from the PC`, which says so.

**Its safeguards are the replies'.** Every message both ways is sealed and
checked; the phone never names a session, a job or a folder, only a
handle the board gave it, bound to one chat, job or folder for
`reply.hours` - a stale one is refused, `that list is out of date - refresh
it`, and the page asks for the board again. So is an act on what changed
since the board showed it, or since **Read the last answer** did: a send
or a continue into a chat that took a prompt at the PC - `that chat moved
on at the PC - the list is out of date, refresh it`; a job queued, run or
stopped again - `#12 is queued now - ...`; a job's chat typed into before
**Retry** or **Allow edits & continue** - `the chat of #12 moved on ...`,
or, when it waited on input, `#12 was answered in the chat at the PC and
is closed - ...`. The page goes back to a board asked for afresh - the
older chats too - and keeps the text for when the chat is opened again. In
an hour the PC takes 120
boards, 30 lists and statuses, 20 changes, 5 of them new chats, and 60
pages of earlier messages from the phone; a refusal is told once a minute at most, and one of a change is
pushed as well, with no link, so it reaches you with the page closed or
the phone locked. Everything it queues or
requeues runs within `reply.maxMode`, and `data/logs/replies.log` names
each act and handle, never a text, title or folder. `-Compose off` turns
the board off - status aside - and takes the chat list out of what the
shared site could ask for (below); so does **Let the phone queue to any
chat, or start one** in the setup window.

**ntfy.sh's free limits.** Answers go to a second topic, the down topic,
worked out from the phone's key each time and in no push, link or file.
One message each, raw-deflated before it is sealed, so most fit ntfy's
4 KB, which ntfy.sh keeps 12 hours; a longer one goes as one attachment,
kept 3 hours, 2 MB at most. ntfy.sh gives an address without an account
250 messages a day, shared with alerts sent through ntfy, so whole answers
stop at `reply.downPerDay` (150) and boards and acks 50 after that; the
board says `Few refreshes left today` when fewer than 20 remain.

A relay that keeps what the PC sends (**A relay for the phone's sends**,
below) takes these messages off ntfy.sh: what it keeps is not counted, and
a board it keeps warns of nothing. When it will not take one - it is down,
refuses, or has no store - `replies.log` says so (a line per 10 minutes),
and what you asked for (a board, a list, a status, an ack, earlier
messages, an answer asked by `read`) goes through ntfy.sh, counted as
above. A whole answer pushed with an alert does not: it is not sent, the
link says so, and the page asks for it when you open it. The page needs `DecompressionStream` - Chrome 103, Safari 16.4, Firefox 113 or
later - and says so where it is missing; the rest of the page still works.

The rest of what the channel lives within (checked 2026-09-26, ntfy.sh's
account endpoint and docs; re-check when it changes its free tier):
attachments 20 MB live per address and 350 MB a day of bandwidth; the
request rate is a burst of 60 and then one per 5 s (its FAQ says 10 s;
Cyberdeck designs for 10 s, so the hot poll of 6 s for two minutes lives off
the burst). ntfy.sh sends `Access-Control-Allow-Origin: *` on
`/<topic>/json` and `/file/...`, so the reply page fetches with mode
`cors` and credentials `omit` under its `connect-src https:` policy with
no change to it. The page inflates with an output cap of 4 MB.

**A relay for the phone's sends.** Since 2026-12-17 ntfy.sh refuses a
publish from a web page on another site (403 "blocked"), so the reply
page's sends to it fail while its polls still work; the page then says
the server refused the send. The way round is a relay of your own on
Cloudflare's free Workers (100,000 requests a day, no card): the phone's
page sends and polls through it, and it passes Cyberdeck's topics on to
ntfy.sh. With a store (below) it also holds what the PC sends the phone.
The PC only ever calls out - to ntfy.sh, and to the Worker for the store -
so nothing new runs or listens on it, which suits a locked-down workplace
PC.

1. Make a free account at https://dash.cloudflare.com/sign-up.
2. Workers & Pages, Create, **Start with Hello World!**; name it (say
   `chatq-relay`) and Deploy. A first Worker asks for a `workers.dev`
   subdomain; it is in every pairing link.
3. Edit code: replace the sample with the whole of
   [tools/relay/worker.js](../tools/relay/worker.js), and Deploy.
4. Open the Worker's address, `https://chatq-relay.<sub>.workers.dev`:
   it answers `{"error":"not found"}`, which is right.
5. Put that address in the setup window's **Worker** box (Connections page,
   under CLOUDFLARE RELAY) and Save, or run
   `chatnotify -Relay https://chatq-relay.<sub>.workers.dev`. Then pair
   the phone again (`chatnotify -Pair` says "the phone talks to the
   relay"); while a phone is paired, the window and `-Relay` say so when
   the address saved is not the one its pairing carried. An old pairing
   keeps ntfy.sh and stays refused, and nothing is kept for it. To go back,
   empty the box or run `-Relay off`, and pair again if the phone was paired
   through the relay.

Both refuse anything but an https address with no user, query or `#`
(`bad relay`); a bad value written into `reply.relay` by hand is
ignored, and the link names ntfy.sh. The
relay takes a POST of a sealed message (up to 4500 characters, sent on
as `text/plain` with no header of the phone's), the topic's poll (an
attachment's link moved to the relay) and `/file/<name>`; a topic not of
the PC's shape and every other path is 404, so it is no open proxy. It
holds no secret, sees the same sealed text ntfy.sh does, and with no store
keeps nothing. A login in front of it (Cloudflare Access) would stop the
page, which sends none. Its worst case is someone spending the day's free
requests, which stops replies until the next day - or, with a store,
pushing your answers out of it (below).

**The store: keep both ways off ntfy.sh.** ntfy.sh's 250 messages a day run
out with whole answers, and it limits the shared addresses a Worker calls
from, so a reply can be refused. A free D1 database bound to the Worker takes
both instead:

1. In the Cloudflare dashboard: **D1 SQL database**, **Create Database**;
   any name. There is no table to make and no SQL to run.
2. **Workers & Pages**, your Worker, **Bindings**, **Add binding**, **D1
   database**: Variable name `KEEP`, the database from step 1.
3. **Edit code**, replace everything with the new
   [tools/relay/worker.js](../tools/relay/worker.js), and **Deploy**.

No new pairing, if the relay address is the one the phone was paired with.
A relay set or changed after the pairing is not used by the PC until you
pair again. (A pairing made before this release is taken to be through
`reply.relay`: if you set the relay after pairing, pair again, or what is
kept there never reaches the phone.)

The PC POSTs each sealed message to `/<topic>/keep?title=<id>`, up to
1,900,000 bytes. The Worker answers the page's poll from the database when
it has one under that id, and asks ntfy.sh otherwise; a long one is served
from `/file/<name>`. A row is served for 12 hours and deleted at the next
store after that, and a topic holds 200 at most. Over all topics the store holds
200 MB and 2,000 messages, the oldest out first. Anyone who has the
Worker's address can store under a topic of the right shape; they read and
forge nothing, and cannot fill the database, but enough of them would push
your answers out early, or use up the day's free writes, and the PC is then
back on ntfy.sh, with no answers sent with alerts.

What the phone sends takes the same way. While replies are listened for, the
PC asks the Worker (`/<topic>/up`) each time it asks ntfy.sh. A message
posted within an hour of that is kept for it, and ntfy.sh never sees it;
otherwise, or when the database fails, the Worker sends it on to ntfy.sh,
which the PC still reads. So a PC that was off, or on an older version,
misses nothing. The PC's asking counts toward the Worker's 100,000 free
requests a day: 5,760 for a day at one every 15 seconds.

For two minutes after the phone asked for something, `chatqd.exe` also asks
the Worker alone every 2 s between those polls, and reads what it finds at
once: at most 7,200 such looks a UTC day (4 hours of use), then the 6 s
polls alone. The page looks in the store every second while it waits
(`&kept=1` on its poll, which the Worker never sends on to ntfy.sh), and
everywhere every 5 s, for what the PC had to send through ntfy.sh. After an
answer from the store it also asks for the next page of earlier messages
before you pull; each counts toward the 60 an hour. On the alert page it
does so only after the first page you asked for. A Worker that fails
is left alone for a minute, one with an older `worker.js` for 10, and
`replies.log` says "the relay could not be asked for replies" for the first.

To update it (a new release may change `worker.js`; the changelog says
so): Workers & Pages, your Worker, **Edit code**, paste the new file,
Deploy; its **Deployments** list shows the new version's time. ntfy.sh
limits requests by address, and every Worker calls it from addresses
Cloudflare shares among its customers, so other people's traffic can
slow what still goes there: all of it with no store, the fallback with one.
The page then says "ntfy.sh is rate limiting your relay
(<host>) - sending again in 60 s", waits a minute and sends the same
message again, 3 sends in all; after that it says to try again in a few
minutes. The page takes a 429 for ntfy.sh's: the Worker never answers
429 itself, and Cloudflare's own error page (a Worker over its 100,000
a day) is not expected to carry the CORS header, so the page would read
it as "Could not reach" (not seen; unchecked). The Worker's **Metrics**
count its answers by status. The phone counts its 429s and its next board act
tells the PC, which logs each report in `replies.log` and shows a toast
at most once a day. No Cloudflare setting raises ntfy.sh's limit; an
ntfy.sh account with a token in the Worker would (limits per account,
not per address), at the cost of a secret in the Worker - not built.

## The whole PC in VS Code, through a tunnel

VS Code's own [Remote Tunnels](https://code.visualstudio.com/docs/remote/tunnels)
open this PC's folders, files, diffs and terminal in a browser, at
`https://vscode.dev/tunnel/<name>`. That and Cyberdeck's alerts do different
halves of the same job, so they go together:

| | wakes the phone | what you can do there | what it needs |
|---|---|---|---|
| Cyberdeck's alerts and board | yes: Join or ntfy | answer, send, skip, stop, retry, allow, start a chat - Claude and Codex, queued runs too | a paired phone; no account of its own |
| a VS Code tunnel | no: its docs describe no push | everything VS Code does: edit, read a diff, run a terminal | `code tunnel` running, the PC awake, the same GitHub or Microsoft sign-in on the phone |
| Claude Code's Remote Control | yes: the Claude app | a Claude chat you run yourself, its permission prompts too | a Pro, Max, Team or Enterprise plan, and that chat's process running |

(The tunnel's and Remote Control's rows are from their own docs, checked
2026-12-14; neither was run for this.)

The board leaves out by design what a tunnel is for:
editing or browsing files, reading a diff, a terminal. So with a tunnel
on this PC, tell Cyberdeck its name:

```powershell
chatnotify -Tunnel my-pc      # the name code tunnel gave this PC; -Tunnel off takes it away
```

The setup window has it too: **Open in VS Code via tunnel**, last on the
Replies page; emptied, it is off.

The board's foot then has **Open in VS Code**, which opens
`https://vscode.dev/tunnel/my-pc` in a new tab. Each project's header
has **VS Code** too, and a chat's view **Open in VS Code**: those open
that chat's folder (`.../my-pc/c:/Users/you/proj`), where the Claude
Code panel lists the folder's chats. An alert wakes the phone, the board
does the quick thing, and the link is one tap to the rest.

- **Cyberdeck does not start the tunnel**, sign in to it or keep the PC
  awake for it. Start it yourself: `code tunnel`, or `code tunnel service
  install` to have it there after a restart. The link is only as good as
  the tunnel: with none running, vscode.dev says so.
- **The link opens a folder, not the chat.** vscode.dev's documented
  address takes a machine and a folder, nothing that names a file, a
  command or a chat. A chat with no folder, a Recent or queue row whose
  chat the board does not show, and a folder on a share (`\\pc\x`) get
  no link of their own; the foot's still opens the PC.
- **The name and the folders travel sealed.** They go on the board
  alone, through the down topic, never in a push's text or link, which
  Join and ntfy can read. The tap itself is an ordinary visit to vscode.dev, sent with no
  referrer; what you do there is under your GitHub or Microsoft sign-in,
  not the phone's pairing, so the phone's key gains nothing.
- **In the tunnel's window the Claude Code panel drew** on a phone
  (Android, Brave) when tried on 2026-12-15; reports in the panels'
  issue trackers through 2026 say it, or Codex's, may not on others. The
  terminal is the way that does not depend on them: `claude --resume`
  there.
- **The extension is not in that window.** It runs on the PC's own
  VS Code only (`extensionKind` `ui`, no web build); the board is the
  phone side.
- **Working at another computer through the tunnel**, this PC sees no
  keyboard or mouse, takes you for away, and sends the phone its alerts.
  That is meant: this PC's toast is not where you are.

## Approve a tool call from the phone

A queued Claude run that meets a permission prompt - a `git push`, an edit
outside what its mode allows - is told no, and the job is parked as
`needs input` until you are back. With `chatnotify -Permit on`, or
**Approve tool calls from the phone** in the Replies page's **Phone may** list,
the run asks the phone instead and waits:

1. A 🔐 `permission` push, titled with the chat: `permission · #12 asks
   to run a command - tap to see it and answer by 10:17`. It names the chat and the kind of call,
   never the command.
2. The page shows the call itself - the command (its first 8 lines),
   the file and what an edit replaces, or the URL - with Claude's own
   description, the folder and the time left (a clock, the hour to answer by
   and the time left, red and in seconds for the last two minutes). What looks like a secret
   (`TOKEN=...`, `--password ...`, a URL's password, `ghp_...`, a long
   random run) shows as `***` - but only a plain value: one holding `$( )`,
   a backtick, `|`, `;`, `&`, `<` or `>` is code, and is shown as it is.
   When anything was hidden or cut to fit, or the call writes text the page
   does not show (a file or new text past 200 characters, a `MultiEdit`'s
   later edits, a notebook cell's new source), the page says *Not all of
   this call is shown* - if you cannot tell what it does, Deny.
   Over the call, in red, is [what stands out in it](#what-stands-out-in-a-call).
3. **Allow once** (pick it, then Send) runs that one call as shown,
   and the run goes on within about 10 seconds. **Deny** - its box, for a note
   to Claude if you like, comes with the pick - tells Claude no; it goes on
   without it, and the job
   ends `done`, its alert saying `you denied Bash(git push)`.
4. Nobody answers within `permit.waitMinutes` (10): the call is denied, and
   the rest of that run is denied without asking. The job ends as before,
   `needs input`, `denied Bash(git push) - no answer from the phone`.
   `chatqlist` and the board say `running · asks the phone: Bash, until
   10:17` meanwhile.

**At the PC.** On Windows the same request can be answered in the Queue
window ([the console](guide-console.md#the-console)), so you need not reach
for the phone when you are at the desk. The panel says that a run asks, and
**See it** opens the window at that job; the panel itself answers nothing.
There the job's row shows the speech-box sign and `Bash, until 10:17`, and its box says
`Asks to run Bash, until 10:17` over **Allow once**, **Deny** and the whole
call. Unlike the phone's page, nothing in it is masked, and every space of it
is there. A character you would not see, one that would change how the rest
reads or one the window does not know the width of is written out as its code
(`\u{202e}`), and `↪` begins a line that only goes on from the one above. It
runs to 300 lines at most; a longer call says *Not all of this call is shown*.
**Allow once** takes two clicks, the button reading **Allow - sure?** for 5 s
after the first, and both must be on the same call; **Deny** takes one. The
phone is asked all the same, and whichever answer comes first wins: the
phone's later one is told `already answered`. A phone must still be paired,
since the PC's answer is sealed with the phone's key, which this PC keeps
sealed for your Windows user.

**Off by default, on purpose.** With permits off, a paired phone cannot
approve a call: it can send prompts, act on the queue, and open, mark, archive
and delete Claude chats, all of it only until `chatnotify -Compose off`. With
permits on, it can also make a command run on this PC. So:
- An Allow approves exactly the call on the page and nothing else: no
  "always allow", no changed input, no other mode, and no later call of the
  run. `reply.maxMode` is not in play - no job's mode is raised.
- The phone is never asked about `AskUserQuestion`, a plan, a tool not in
  `permit.tools`, an edit of Cyberdeck's own `data/` or of a Claude settings or
  MCP file, or a command that names the `data/` folder (best effort: a
  command can reach a folder without naming it). A path counts by every
  name it has - Git Bash's `/c/...`, the 8.3 short name, `\\?\`, an NTFS
  stream, `~` - and one that cannot be read counts as `data/`. Those are
  denied at once. A request whose file changed after the run asked is
  declined, never shown.
- The panel never allows. Its clicks and its commands can be written into a
  file in `data/`, which a run can write, so **Allow once** and **Deny** are
  in the Queue window alone. A program already running as you could open the
  phone's key and seal an answer of its own, as it could before.
- At most 10 asks a run, 3 waiting at once, 20 an hour, and nothing more in
  a run once one went unanswered. The first answer to an alert wins; any
  later one is told `already answered`.
- The page's site is shared by every `phal40lax78.github.io` page
  ([below](#what-passes-through-whose-servers)); serve the page from a
  site of your own (`chatnotify -ReplyPage`) before turning this on.

**When it asks.** Only for a queued Claude run - Cyberdeck runs Codex's `exec`
with approval `never`, so a Codex job never asks mid-run - in a mode that
prompts at all: `default`, `manual`, `acceptEdits` or `auto`. `dontAsk` and `bypassPermissions` never prompt,
and a `plan` run has no plan card to ask about: it ends `done`. Replies
must be on, a phone paired, and Join, ntfy over https or a command given
the link (`-CommandLinks on`) there to carry it. The phone is asked even while you are at the PC: a queued run has no
window to ask in, and the toast says so. Anything else, and the run denies
as it always did.

**How.** The run starts `claude -p` with `--permission-prompt-tool` and a
small MCP server of Cyberdeck's own, the bridge: `chatqd permit`, which
claude starts itself. The bridge does no network:
it writes each request into `data/permit/<job>/`, and the watcher - the one
process that sends pushes and polls the reply topic - sends the push and
hands the phone's sealed answer back. The bridge believes an allow only
when it opens that answer itself with the phone's key and it names that very
request, so nothing that can write into `data/` can allow anything - only
deny. The Queue window's answer is sealed with the same key and left in the
same place. A bridge that fails to start ends the run at its first prompt; the job
is queued once more without it (as `continue` when the prompt reached the
chat), and `chatnotify` says `the last run could not start the bridge`.
`data/logs/permit.log` is the bridge's side of every request, and
`data/logs/replies.log` the watcher's.

Not covered: answering with no phone paired, and approving a plan. (A
question in a chat you run yourself has
[its own section](#answer-claudes-questions-from-the-phone).)

### What stands out in a call

A request can carry up to four words: in red on the phone's page, in the Queue
window and on the desk device, and first of all on the panel's notice:

| Word | The call |
|---|---|
| `DELETES FILES` | removes files or folders (`rm`, `Remove-Item`, `del`, `find -delete`, `git clean -f`), or is a patch that deletes one. The temp folder does not count |
| `FORCE PUSH` | is a `git push` that may overwrite what is there (`--force`, `--force-with-lease`, `-f`, a `+` ref) |
| `INSTALLS` | installs a package or a program (`npm install`, `pip install`, `winget`, `cargo install`, `Install-Module`) |
| `OUTSIDE PROJECT` | reads or changes a file outside the chat's folder and its repository with the CLI's own file tools, or removes one there, by a command too. That repository's other worktrees count as inside, and so do the temp folder and the CLI's own notes |

- They are read from the whole call, so a word can stand over a part the page
  does not show. A command inside `$( )`, `bash -c`, `powershell -Command`,
  `cmd /c`, `xargs` or `find -exec` counts too.
- In the Queue window's list the word stands in place of the tool and the
  time; rest the pointer on it for those.
- **No word does not mean safe.** A script file, a program of your own, a
  `git reset --hard` or an MCP tool gets none, nor does a command that reads,
  copies or writes a file outside the project (`cp`, `cat`, `>`), and one can
  be written so that it is not seen. Read the call before you allow it.
- They change nothing: no call is held, allowed or denied for one, and the
  notification and the logs do not name them.
- The phone's page, the PC and the desk device all show them.

### In a chat you run yourself

A Claude Code chat you run yourself, in the VS Code panel or a terminal,
shows its permission prompt on the PC and waits there. Once a phone is
paired, the phone, the Queue window and the desk device can answer it too.

**On by default, from the pairing on.** An Allow on the phone makes a command
run on this PC, as a prompt sent from it does. `chatnotify -PermitChats off`,
or its box in the setup window, turns it off, and it stays off. The switch is
apart from `-Permit`, which is for queued runs and off by default.

chatq puts its hook in place the next time its watcher starts, and a chat
already open picks it up after the VS Code window reloads or the terminal
chat restarts. It needs the native program; `chatnotify` says whether it is
on.

- **The PC's prompt stays where it is**, and the first answer wins. Answer it
  at the desk as before; the phone's later answer changes nothing.
- **Allow once** or **Deny**, with a note for Claude if you like. No Always
  allow, no edited command, no other mode. The page shows the call as it does
  for a queued run, what looks like a secret hidden.
- **The phone is asked after 20 seconds, and only when you are away**, as
  other alerts go. [Quiet hours](#quiet-hours) hold it: during them the
  phone is not asked, unless `-Urgent` names `permission`. At most 20 such
  pushes an hour. The chat's
  `needs input` alert is not sent beside it.
- **The Queue window and the desk device can answer at once**, with no wait
  and no push. In the Queue window the requests are the **Your chats ask**
  rows.
- **A prompt answered somewhere else** says so on the page: `Answered at the
  PC`, `You are back - the prompt is on the PC`, `Too late - the prompt on the
  PC is still open`, `That chat has ended` or `Approvals were switched off`,
  with no Allow or Deny. It looks every 10 seconds while you have it open.
- **Nobody answers:** nothing is denied. The hook stops waiting after the
  time `-AskWait` sets (240 minutes by default, 5 to 720), and the prompt on
  the PC is still open.
- **Never offered:** an edit of Cyberdeck's own `data/` or of a Claude
  settings or MCP file, a command that names the `data/` folder, a plan, a
  question (that is
  [`-Ask`](#answer-claudes-questions-from-the-phone)), a tool not in
  `permit.tools`, an MCP call that names one of those files or does not fit
  the page whole, a chat in a mode above `reply.maxMode`, and more than 5
  requests at once.
- **A background agent's prompt** is held only while you are away (no input
  for `quietMinutes`, or a minute if that is 0, `phoneWhilePresent` or not),
  because Claude Code shows
  it only after the hook has finished. Your first touch of the keyboard or
  mouse lets it go, and the prompt comes up.

**Codex and GitHub Copilot CLI** chats have a second switch, off by default:
`chatnotify -PermitIn codex,copilotcli` (or one of them; `none` turns both
off). It works only while `-PermitChats` is on, and with the native program.

- These CLIs run the hook **before** they draw their prompt, so it is held
  only while you are away, as a background agent's is. At the desk the prompt
  comes up as before, and your first input while away lets it through.
- chatq adds one entry to that CLI's own hook file and keeps the rest, with a
  `.bak` beside it: `~/.codex/hooks.json`, or
  `~/.copilot/hooks/chatq-permit.json`. Restart the CLI. In Codex, open
  `/hooks` and trust the entry, or it does not run.
  With only the VS Code extension, run the `codex.exe` in its `bin` folder
  with `--no-daemon` for that.
- What is asked: shell commands (in Codex also patches and MCP tools). A
  patch shows each file it touches first; one with too many to show, a patch
  inside a shell command, and anything that names those CLIs' own files or
  Claude's settings, hooks or plugins stay with the PC.
- **A Codex chat set to "Approve for me"** (`approvals_reviewer` is
  `auto_review`, which Codex gives some accounts by itself) is left to
  Codex's own reviewer: nothing goes to the phone. Codex runs the hook before
  its reviewer, so a hold would only keep it waiting. The setting is read as
  the chat's last turn has it.
- **Copilot CLI: read this first.** Its hook runs before Copilot's own rules.
  A command Copilot would have run or refused without asking is held while you
  are away and sent to the phone too, and an Allow there runs it even past a
  deny rule of yours. An unattended `--allow-all` session stops at each
  command until you answer, the time runs out or you come back.
- **Antigravity** is not covered: its hook cannot tell whether it would ask.
- **Codex stops waiting before you do.** After about 30 seconds it tells its
  model that the command is still running, and the model may end its turn
  there. The request stays on the phone. Asked to wait, it waited minutes.
- Both were tried with a real phone, each driven by a program and not typed
  into in a terminal.

**What it needs:** Windows, Claude Code 2.1.341 or later, Cyberdeck's native
program (`chatqd`), a paired phone and a channel that carries the link, as
for a queued run. Cyberdeck adds a hook to Claude Code through the same
plugin as for questions. A chat that was already open gets it once its VS
Code window is reloaded (**Developer: Reload Window**), a terminal chat once
`claude` is started again. Antigravity chats are
not covered.

## Answer Claude's questions from the phone

When a chat asks a question with its `AskUserQuestion` tool - the dialog
with a header, one to four questions, and two to four options each with a
description - the phone can show it, and, if you turn that on, answer it.

**Seeing it** needs nothing turned on. It is for [the chats you run
yourself](#chats-you-run-yourself), and Cyberdeck reads it from the chat's
transcript, as the overlay already does:
- The board's row for that chat says `a question: <header>` (or `2
  questions: Reach, Repoint`) in place of `input needed`.
- The chat's card on the board, and the page of the `needs input` alert,
  show every question with every option and its whole description. A very
  long text is cut, and says so; an option's preview is not shown.
- The push itself never carries the question: it says `waiting on you: input
  needed (a question)`. The question travels only on the sealed
  down topic ([below](#what-passes-through-whose-servers)).
- With `-FullText off` the page still shows the question, and nothing else.
- The push goes as any `needs input` alert does: after 20 seconds of
  waiting, and only while you are away. The board shows the question
  whenever you look.

**Answering it** is on by default (`chatnotify -Ask off`, or
**Answer Claude's questions from the phone** in the Replies page's **Phone may**
list, turns it off). It needs replies on, a phone paired, and Join, ntfy
over https or a command given the link (`-CommandLinks on`) to carry it.
Answer in the question's card, not in the Send box below it: that box
queues a new prompt, and one sent behind a question asks again before it
goes, once the PC has answered. How it works:
1. Cyberdeck installs a small Claude Code hook, as the plugin `chatq-ask`,
   through Claude Code's own CLI (`claude plugin marketplace add`, `claude
   plugin install`). It never edits your Claude `settings.json`. It goes in
   the Claude home the overlay watches, and `chatnotify` says which. The
   plugin shows under `/plugin` in Claude Code, and `chatnotify -Ask off`
   removes it.
2. When a chat then asks, the hook runs beside the VS Code dialog, not in
   front of it: the dialog is there at once, as always. The hook holds the
   question for the phone for `ask.waitMinutes` (240).
3. On the phone, pick an option per question - or type your own under
   **Other** - and tap **Send**: the question has no button of its own.
   Where the answer is the only act, Send reads **Send answer**; beside
   others it is the **My answer** bubble, picked first. The PC
   reads it within about 20 seconds, the hook gives it to Claude, and the
   dialog closes.
4. **The first answer counts,** the PC's or the phone's. If you answer at the
   PC first, the phone's Send is told `already answered at the PC`.

**What it can and cannot do.**
- **An answer is text.** Claude gets it as your answer and goes on in the
  chat's own mode. No tool runs because of it, no permission is added, and
  no mode changes. The phone can pick an option or type a line, and never
  says no: there is no deny, and to say none of these, use **Other**.
- **The mode gate.** With a cap set (`reply.maxMode`), a chat in a mode
  above it cannot be answered from the phone: the card is read-only and
  says `that chat runs in bypassPermissions, above the phone's limit`. With
  none (`keep`, the default) every mode can be. The mode is checked again
  just before the answer goes in.
- **Believed only on the phone's own seal.** The hook opens the phone's
  sealed message itself with the phone's key, and it names that one chat and
  those exact questions. Nothing that can write into `data/` can answer for
  you. The permit bridge's limits apply: a process already running as you
  could use the key.
- **Not answerable, only shown,** and the card says why (`Answer it at the
  PC - ...`):
  - A question asked before the hook was loaded in that chat. Once the
    watcher has installed it (or after `-Ask on`), new chats have it;
    reload a VS Code window for the chats already open in it.
  - A terminal chat (`claude` in a console): `Answer it in the terminal.`,
    for now. The hook has not been checked against the terminal's own prompt.
  - A Claude Code older than 2.1.283, or too many questions on the phone
    at once: 5 held, and 30 an hour.
  - A queued run of Cyberdeck's: it is told to make the most reasonable choice
    and go on.
- **Late.** Past `ask.waitMinutes`, or once its chat's process is gone (a
  VS Code reload that restarts it), the card turns read-only: `the phone
  could answer until 14:02`. The dialog stays either way.

**Did it land?** This rests on how Claude Code takes a hook's answer, which
its documentation does not describe. So the watcher looks at the chat's
transcript after each answer it relayed, and says when it did not work:
- `<chat> did not take the answer from the phone - answer it at the PC`: the
  question is still open.
- `<chat> went on without your answer - check it at the PC`: the CLI took
  the go-ahead and dropped the answers.

`chatnotify` then says `the last answer from the phone did not land`, and
`data/logs/replies.log` has the line. A push names the chat, never the
question or the answer.

**What it costs.** Each held question is one hidden `chatqd` process, started
by Claude Code's hook; starting it delays nothing at the PC. At most 5 are
open at once (`ask.maxOpen`). The hook does no network: the watcher alone polls the
reply topic and sends pushes, as for permits. `data/logs/ask.log` is the
hook's side. Any failure of the hook leaves the dialog exactly as it was.

**`-Manual`** prints the hook for you to paste into your Claude settings
yourself, and turns `ask.on` on: `chatnotify -Ask on -Manual`. `chatnotify`
then says `on (a hook you added)`, or `on, but no hook found`. A Claude Code
policy that allows only managed hooks blocks both routes; then `-Ask on`
refuses and changes nothing, and an administrator can add what `-Manual`
prints to the managed settings.

**Turn it off** with `chatnotify -Ask off`: it removes the plugin and its
marketplace through Claude Code's CLI. Questions still show on the phone.
The page's site is shared like permits' ([above](#approve-a-tool-call-from-the-phone)):
serve it from your own (`chatnotify -ReplyPage`) before turning this on.

## Pairing

A reply needs the phone paired once. `chatnotify -Pair` - or **Pair
phone** in the setup window, or `-Reply on` with no phone paired, or the
first Save of the window (Reply from the phone starts ticked), or a `y` to
the question `-ApiKey`, `-Ntfy` or `-CommandLinks on` ask in a console -
sends one push, `tap to let this phone answer chatq alerts - within 15 min`:

1. **On the phone,** tap it. The page says **Pair this phone with chatq on**
   and your PC's name; tap **Pair**. The phone makes a key of its own, sends it to
   the PC sealed to a public key the push carried, and shows a six-digit
   code, `123 456`.
2. **On the PC,** confirm the same code (or skip it, with the trade
   below: `-TrustJoin on`). `chatnotify -Pair`, in a console
   that can ask, waits for the answer and asks,
   `Android - Chrome 128 answered - code 123 456` and
   `same code on the phone? (y/n)`; Ctrl+C stops waiting and leaves the
   pairing open. Later, `chatnotify -Confirm 123456`; in the window, the
   **Confirm** beside the answer with that code. A push saying
   `paired - Android - Chrome 128` follows.

**Why the code.** The pairing push goes where alerts go, and more than your
phone may read it: Join's servers log it, an ntfy topic is read by anyone
who has its name, and a command given the link (`-CommandLinks on`, for a
phone with neither Join nor ntfy over https) sends it wherever it sends.
Whoever reads it could answer it first, with a key
of their own. So an answer pairs nothing by itself: it waits, up to five of
them, each with the code of the key it carries, and the phone that is paired
is the one whose code you confirm. An answer whose code your phone does not
show is someone else's. `-Confirm` refuses a code two answers share - pair
again then.

**Skipping the code: `-TrustJoin on`.** `chatnotify -TrustJoin on` (or the
window's **Pair at once when only Join carries the pairing alert** on its
Replies page, ticked on a first setup) skips
the code, only when the pairing alert went through Join alone: no ntfy topic
and no command carried it. The first answer to it is then paired at once,
with nothing to compare or type. The trade: you trust Join's servers, and
whoever can read what they log, with control of this PC for the 15 minutes
the pairing is open. Whoever answers first is paired, and a paired phone can
queue prompts to Claude, approve tool calls of the chats you run yourself
unless `-PermitChats` is off, and those of queued runs with `-Permit on`. Every
device the Join `-Device` setting names gets the link, and the first to
answer pairs. The `paired - <label>` push names who was paired; if it is not
your phone, pair again. Off by default (`reply.trustJoin`). With any other
channel set up, the code is asked as before. A reply page served from your
own copy (`-ReplyPage`) still shows the code until it is updated; the PC
pairs all the same.

chatq's own program takes these steps. If it ends without saying how a pairing
started, `chatnotify` says so and does not start another: the phone paired
before may be cut off, so pair again.

### By QR code

`chatnotify -Pair -Qr` (or `-Qr` alone) pairs by the phone's camera
instead of a push: the same link is drawn as a QR code in the console,
black on white, with `scan this with the phone's camera by 14:32, then
Pair on the page that opens`. Scan it, tap **Pair** on the page, and
confirm the six-digit code at the PC as before (`-Confirm 123456`, or the
y/n that console asks); `-TrustJoin` does not apply, so the QR code always
asks for the code. `-Reply on -Qr` pairs this way only when no phone is
paired; a paired phone stays.

Treat the QR code on the screen as you treat the typed code. It carries the
same link the push does, so it holds no secret: whoever sees it can only
ask to pair, and an answer pairs only when you confirm its code, so confirm
only the code your own phone shows. It stops working after 15 minutes, once
a phone is paired, or when a newer pairing starts, and pairing it replaces
this PC's pairing as `-Pair` does.

It needs a console window that can show it: Windows Terminal, or a console
whose font draws a block character one column wide (not a Korean, Chinese
or Japanese console font), at least as wide as the code (about 90 columns,
more for a long `-ReplyPage`; zoom out with Ctrl+minus if not), and not
redirected. Each refusal says why and changes nothing - the phone paired
before still works - and `chatnotify -Pair` sends the push instead. A window
shorter than the code draws it anyway, with a line to zoom out. The camera
opens the phone's default browser: if the key lives in another browser,
open the page in that one, or taps on alerts there say `unpaired`. The
setup window has a **QR code** button (the QR mark) that
draws the same code in the window, with no console needed.

### Forget and cancel

`chatnotify -Forget` makes this PC forget the phone: its key, name and
pairing time go from `data/config.json`, the reply window is shut and every
alert already out stops opening a reply. Replies stay on and the topic stays,
so `chatnotify -Pair` pairs a phone again; the phone's pairings with other
PCs stay, and listening all the time (`-Listen always`) ends with the phone
and starts again at the next pairing. It prints `phone forgotten - chatnotify
-Pair pairs one again`, or `no phone was paired`.

`chatnotify -CancelPair` ends a pairing that waits: its alert and QR code
stop working now, and the answers waiting for confirmation go. A phone that
is paired stays; one that was replaced when the pairing started is not
brought back, so with no phone paired replies are closed until you pair
again. It prints `pairing cancelled` or `no pairing was waiting`. In the
setup window these are **Forget phone**, the bin, and **Cancel pairing**,
the x, in the Pair row.

**Pairing again replaces this PC's pairing.** Each `-Pair` makes a new reply
topic and drops the old phone's key at once, so the pairing the phone had
with this PC - or whoever held its key - stops working, and so does every
link already out there. The phone's pairings with other PCs stay. A phone
that is already paired with this PC says so before it pairs again: only
continue if you just pressed Pair phone on your PC, and it shows where
replies would go. The pairing needs a way to the phone that carries a link -
Join, or ntfy on an https server - and is refused, with nothing changed,
without one.

**One phone, several PCs.** The page keeps one pairing per PC, so a phone
can answer alerts from your desktop and your laptop. Pair each PC the
same way. A phone already paired with another PC asks **Pair this phone
with chatq on `<PC>` too**, names the PCs that stay, and wants a second tap
to pair. A PC is told by the name its pairing link carries (the machine
name): pairing a PC again replaces only that PC's pairing, and a PC with a
new name is added beside the others. An alert's link carries a short
mark, `i=`, that is made from the pairing's key and the alert's id, so the
page opens the alert with the key of the PC that sent it; it differs on every alert
and tells nobody which PC it was. It only picks among pairings the phone
holds, and a link that names none the phone holds says
`This phone is not paired with the PC that sent this` and sends nothing.
That also reads on an alert from before its PC was paired again: pairing
again ended it, and a newer alert from that PC works.

A link with no mark - one from a PC not yet updated -
goes to the one pairing if the phone has only one, and to the PC whose key
opens a permission request's card; otherwise the page asks **Which PC?**
with a row per pairing: its name, when it was paired and its code, which
tells two PCs of one name apart. Tap one, and the page remembers the
choice for that alert. Each row has a **Forget** (two taps), which clears
the phone's pairing with a PC you no longer use or have renamed; the PC
side is untouched. After a Forget in an alert's list, the PC that is left
stays a row to tap: the alert is not sent to it unasked. Opened bare, the page does the same, then opens the
board of the PC you tap; on the board, **Other PC** goes back to the list.
The board shows one PC at a time. A board opened from an alert is that
alert's PC.

A browser with no IndexedDB, the one that keeps the key in `localStorage`,
keeps one pairing only: another PC's pairing replaces it, and its card
says `This browser keeps only one pairing.`

## Chats you run yourself

Prompts queued with `chatq` go through the watcher, which alerts on them. A
chat you run straight in VS Code, or a terminal's `claude`, alerts the phone
too, from [the overlay](guide-overlay.md#the-overlay),
which reads every open chat's state on each pass anyway:
- `needs input` (priority 2) once a chat has waited on you for 20 seconds -
  a prompt answered at once never alerts - saying what it waits for, where
  that is known, and its folder. When it waits on a question, the alert's
  page and [the board](#the-board-any-chat-from-the-phone) show the
  question with its choices; you answer it at the PC, or from the phone with
  [`-Ask on`](#answer-claudes-questions-from-the-phone);
- `done` (priority 1) when a chat finishes a turn, with the end of its reply,
  and never for a turn you stopped yourself with Stop or Esc;
  a turn the limit cut off is `limited` instead, saying so and - with
  [auto-continue](guide-queue.md#auto-continue) on - what it does about it (`· never
  auto`), priority 1; when it queued a continue, the alert (priority 0) is
  about that job: `stopped by the usage limit · auto-continues 13:01`, with
  **Don't continue** on the page. An `-Events` list without `limited`
  drops the one with a continue queued and sends the other as a `done`.

Unless [`-PermitChats`](#in-a-chat-you-run-yourself) is off, a permission prompt
of a Claude Code chat can be allowed or denied from the phone as well; its
🔐 push takes the place of that chat's `needs input` one.

**Only while you are away:** no keyboard or mouse for `quietMinutes`. While
you are at the PC nothing is sent at all, not even the toast - the overlay
shows it. Once you are away they go whichever window is in front, the
chat's own VS Code window included. A `done` that finished while you were
still at the PC is not news by then, and is dropped; one that finished after
you left goes as soon as you count as away. With `quietMinutes` 0 you never
count as away, so none go - unless `phoneWhilePresent` is on. `"phoneWhilePresent": true` in `config.json`
- or **At this PC** set to `send` in `chatnotify -Setup` (Alerts page; so in a first setup), or
`chatnotify -WhilePresent on` - sends them at the PC too, as soon as they
happen - being at the PC is not watching that chat. It opens the phone gates only (these, the reset ask,
and the queue's own job alerts); a window still reloads only once you are
really away.

A chat that ends its turn with **background work still running** - a
workflow, an agent, a background command - is not done yet: its `done` goes
once that work has ended and the chat has stayed idle, and `overlay.log` says
`its background work still runs`. A command alone is waited for up to 20
minutes from its start, since a dev server never ends; where several run, the
oldest counts. A turn that ends on a question, or that a limit or an overload
cut off, alerts at once, and one you stopped still sends nothing.

When an alert is held back because you are at the PC, `data/logs/overlay.log`
says so once per chat and wait: `phone: no needs input alert for <chat> yet
- you are at the PC`, so a missing push does not look like Join not
sending. A chat already waiting when the alerts come on - the first phone
channel set, or `-LiveAlerts on` - is armed as if you had seen it start
waiting, so it alerts after its 20 seconds once you are away; a chat busy
then arms itself at its next change, and an overlay restart still starts
quiet.

Every phone alert - these and the queue's own - ends with a line of usage
and the chats at work, e.g. `Claude 5h 42% (2h10m), week 18% (3d4h) · 3
working, 1 waiting` - the reply page shows it under the title too. The usage
reads as **Status** answers it: each window with the time left until it
resets, `5h limited (2h10m)` for one the queue is waiting out, and
`as of 12:00` at the end of a figure 10 minutes old or more. Copilot's and
Antigravity's come from the overlay alone. The chats are
the overlay's count, background work included: a chat with a workflow,
background agent or background shell still running is working. A provider
at 0% in every window, with no limit being waited out, is not in use and
left out. Replies, pairing and permission pushes leave it off.

**Never** about a chat Cyberdeck itself is running a prompt in (that one alerts
through the watcher), a side chat, or twice for one chat and event within 3
minutes: a second `done` waits for them to end, and goes then if the chat is
still idle. An overlay that has just started sends nothing about chats already
waiting. `-Events` filters these as it filters the rest, and each carries a
reply link: **Send** queues the text for that chat, and it goes in once the
chat is idle - while the chat still waits on a prompt at the PC, the push
says it goes once that is answered there.

**The overlay has to be running** - on Windows it starts by itself - and
only the Windows overlay sends them; there are none on a Mac. The
overlay restarts on a newer copy by
itself within a minute or so ([it keeps up with its code](guide-overlay.md#the-overlay)).
One started by a copy older than that look has none: `cyberdeck -Stop`,
then `cyberdeck`, once. The alert is written to `data/outbox/` and a
hidden process sends it, so the panel waits on no network; `data/logs/outbox.log` says what became of each,
and one not sent within 30 minutes is dropped. The alerts of the queue's own
runs are there too, one line each: `done "<title>" sent - toast: shown, join:
sent`, or why the phone got none.
`chatnotify -LiveAlerts off`, or **Chats I run myself, when I'm away** in
the window's **Also alert on** list, keeps the phone to what the queue runs.

## Usage heads-ups

Three alerts under one event, `📊 Mk.5 · usage`:

| kind | when | says |
|---|---|---|
| threshold | a 5-hour or weekly window, Claude's, Codex's or Antigravity's, reaches `-UsageAt` (90%) | `Claude 5h at 91% · resets 13:00 · 3 queued` |
| soon | a limit resets in 10 minutes with prompts queued in it | `Claude resets 13:00 · 3 queued · they go then, 3 at once` - with **Send now**; `one at a time` where one chat goes at a time (`"parallel": 1`, or all in one chat), `2 at a time` where more are queued than the 2 that can go |
| reset | a limit reset with two or more prompts queued | `Claude limit reset · 3 queued · sending #12 now` |

- **Threshold** comes from [the overlay](guide-overlay.md#the-overlay), which already asks
  for the usage every few minutes - so Windows, with the overlay running;
  `chatnotify` says when it is not. Up to three thresholds (`-UsageAt 75,
  90`, or the **Usage at** boxes on the Settings window's **Phone alerts >
  Alerts** page:
  a + adds a box, the x on a box removes it, at three the + goes); at 95%
  with both new, one alert says 95%. A figure that is stale, over 30
  minutes old, or of a window already limited never alerts.
- **The character** says a line at the same thresholds, with or without
  the phone: the skin event `u90` when a window passes the highest
  threshold set, `u75` when it passes a lower one, each once a window and
  only the highest crossed in one look (docs/skin-pack.md). It follows
  `usage.at` alone, so `-UsageAlerts off` does not silence it, and with
  the default `[90]` there is no 75% line: it comes only where 75 is set.
  Like the character's other lines it is written to `data/logs/lines.log`.
- **Soon** and **reset** come from the watcher, on every OS. Soon goes only
  for a wait that was 30 minutes or more: the 15 minutes the watcher
  guesses when a check gives no reset time is not a reset. **Send now** on
  its page is `chatqrun -Now` from the phone: the watcher forgets its waits
  and checks the limit first, so nothing is typed into a chat while the
  limit still holds, and a chat busy at the PC is still left alone. It
  queues nothing and picks no mode.
- Each alert goes once - recorded in `data/usage-alerts.json` before it is
  sent. Like every alert, at the PC it is the toast; away, the phone.
- A `phoneEvents` list gets them only once `usage` is in it (`-Events`, or
  the window's **usage** box). `-UsageAlerts off` stops the thresholds,
  `-UsageReset off` the other two.

## VS Code tasks

A task from your own `tasks.json` (here Try and Package) that ends
alerts like a chat finishing, titled with the task's name: exit 0 is
`done`, marked 🏁 (**🏁 Try** over `finished, 2m 14s ·
Chat-Session-Agent-Mk5`), any other code `failed` (**❌ Package** over
`failed, exit 1, 41s · Chat-Session-Agent-Mk5`). It goes the way every alert does - toast,
phone, your command, `alerts.log` - and meets the same gates: the events
list (`done` and `failed`), quiet while you are at the PC, quiet hours
(`failed` is urgent by default).

- **Nothing for** a task you stopped (or ended with Ctrl+C), a background
  task (`isBackground`), or one that ran under the minimum: **30 seconds**,
  `chatnotify -TaskMinSeconds 60` (0 to 86400), or the **VS Code tasks over**
  *n* **s** row on the Settings window's **Phone alerts > Alerts** page. `-TaskAlerts off`,
  or untick the row, stops them all. The minimum and the switch are read
  when the alert is sent, so a change needs no reload. Ctrl+C is told by
  the exit code Windows has for it, -1073741510, which node and python
  give. PowerShell gives 1 (0 with `-File`), as a failed or finished
  script would, so such a task still alerts; run the script through
  [tools/task.ps1](../tools/task.ps1) and it does not:
  `"-Command", "& tools\\task.ps1 { & tools\\x.ps1 }"`.
- **The text** is the task's name (its codicon, as in `$(beaker) Try`, is
  left out), its workspace folder, the run time and the exit code. A task's
  terminal output is not available to an extension, so none of it is in the
  alert. A task that only depends on others alerts under the name of the
  one that ran.
- **How it gets there.** The extension writes a small file in
  `data/task-alerts/` when a task ends, and the overlay's once-a-minute
  extras pass sends it (so up to a minute late) and deletes it first, so it
  goes once. It is a file because Try restarts the overlay: the alert is
  sent when the overlay is back. One that waits over 30 minutes is dropped
  (`data/logs/overlay.log` says so), and turning the alerts on later sends
  no old ones.
- **Limits.** Windows only, with the overlay running (`chatnotify` says when
  it is not) and a `data/` folder; a task that started before the
  window's extension loaded, or in a window that then reloaded, has no
  alert. The run time is wall-clock, so a sleeping PC counts.

### Queue a task

Pick Package, then Install, then Publish, and each starts when the one
before it has ended well. While a task runs, the status bar shows **Queue a
task**; click it, or run **Chat Manager: Queue a task...** from the command
palette. On Windows a tile's menu on [the overlay](guide-overlay.md) has it
too, and so has [the console](guide-console.md), under the + of a project's heading. The list stays open for the next pick, and Esc closes it. With
nothing running, the first pick starts at once.

- **What is queued** is on the status bar item (**Then Install, Publish**)
  and, numbered, at the end of the list: pick an entry to take it out, or
  **Clear the queue**. The task that is running carries on.
- **It waits for every task in the window**, also one you started yourself,
  and any that fails or is stopped empties the queue. A notice names what
  did not run. Background tasks (`isBackground`) do not count.
- **A task that reloads the window goes last**, whenever you pick it, and
  asks first when a chat here is working. While tasks are queued, an update
  that waits for idle chats to reload the window waits for them too.
- **A PowerShell script run with `-File` holds the queue** when it ends, and
  a notice asks **Go on** or **Clear the queue**: Ctrl+C makes PowerShell
  end such a script with exit 0, as if it had finished. Run it with
  `-Command` and nothing is asked. [tools/task.ps1](../tools/task.ps1), a
  few lines to copy, also passes the script's own exit code on, and gives 1
  when the script could not start:

  ```json
  "args": ["-NoProfile", "-Command", "& tools\\task.ps1 { & tools\\x.ps1 }"]
  ```

- **Limits.** The list has the tasks of `tasks.json` that run something of
  their own; one that only depends on others, or runs in the background, is
  left out. The queue is this window's and is not saved: a reload drops it.
  A task that asks for an input (`inputs` in `tasks.json`) asks when its
  turn comes, and the queue waits for the answer; dismissed, it ends the
  queue.
  A task that never ends holds it (the item's tooltip names the task). After
  *Restart Extension Host* a task still running is not seen, and between two
  steps of a `dependsOn` task you started yourself the queue may go on early.

## Quiet hours

```powershell
chatnotify -QuietHours 00:00-07:00                  # this PC's clock
chatnotify -Urgent failed, 'needs input'            # what still comes through; none for nothing
chatnotify -QuietHours off                          # what was held goes now
```

In the window the phone's alerts are **held**, not dropped. `failed` still
comes through - a refused login or an unreachable service holds every
queued prompt all night - and whatever `-Urgent` names. When the window
ends, one `🌙 Mk.5 · summary` push lists what was held,
`held 00:00-07:00: 2 done, 1 needs input`, then a line each; the next
alert, the watcher or the overlay sends it, whichever comes first, and one
that does not go is tried again. The toast and `alerts.log` go on as ever,
and your command runs with `$env:CHATQ_QUIET` = `1`, so a Pushover or
Telegram command can hold itself. Tests, replies and the pairing push
always go, and so does a
[queued run's permission request](#approve-a-tool-call-from-the-phone): a
run waits on it, and a held one could only run out. A permission prompt of a
[chat you run yourself](#in-a-chat-you-run-yourself) is held, unless
`-Urgent` names `permission`: the phone is not asked in the window, and the
prompt waits on the PC. The summary answers no particular job - **Status** lists them,
and `chatqrun <n>` works at the PC.

## A second alert for a question left waiting

```powershell
chatnotify -Reping 30       # 15 to 720 minutes
chatnotify -Reping off      # the default
```

A queued job that stopped on `needs input` and was not answered sends
that alert again after the time set, worded `still waiting on you`, and
a last one as long after that; then no more. An answer typed at the PC,
a reply queued from the phone, or the job removed or run again stops it,
and a job that stops again starts afresh. A reminder more than three
hours overdue is skipped, so switching it on does not ping old jobs. The
watcher sends them and stays up for the next one
([Duties::reping](../native/crates/chatqd/src/watch/loop.rs)); one that falls due while another
job runs goes when that job ends. Presence and
[quiet hours](#quiet-hours) apply as to any alert. Only queued jobs: a
chat you run yourself gets no reminder.

## Read aloud

`chatnotify -Say 'needs input', failed` has Join speak a short line on the
phone for those events - `Parser rewrite needs input`, not the alert's
text; in Korean, `<title> 입력을 기다립니다`, for a chat with a Hangul title
(`-SayLanguage auto`, the default; `en`, `ko` or another language code force
one). It is off until you name events, because Join speaks through the
phone's speaker as well as headphones. Never in quiet hours, and never for
a reply, the pairing push or the summary; ntfy has no speech. `-Say test`
and `-Test` try it.

## Reply from Tasker

An alert's link takes one more thing, `&text=` with the words URL-encoded.
The page puts them in the box, says **Filled in from outside the page -
check it, then Send.**, and waits. **Send is still a tap in the browser, on
purpose:** a link that sent by itself could be opened by anything - another
app, a web page, a restored tab - and would send with your phone's key.
Only alerts that take a prompt use it: not a test, a usage alert or the
summary. The text is in the page's address until the page takes it out, at
once, and in whatever Tasker keeps; a browser may keep the address in its
history, so treat it like anything typed into the browser.

A Tasker profile turns that into a reply typed outside the browser.
**First check what was not confirmed:** that Join's own *Push Received*
event fires for Cyberdeck's pushes and names the link `%joinurl`.

1. **Check Join's event.** Profile → Event → Plugin → Join → *Push
   Received*; task: Flash `%jointitle | %joinurl`. Then `chatnotify -Test`
   with the phone away from the PC: the flash shows
   `🔔 Mk.5 · test | https://…/reply.html#v=2&a=…`. If the variable list (the
   tag icon in the task) names the URL differently, use that name below. If
   the event never fires for Cyberdeck's pushes, stop here.
2. **Filter.** Titles carry the chat's name, so filter on the link: the
   entry task starts with Stop If `%joinurl` !~ `*/reply.html#*`. Then
   Variable Set `%ChatqLink` to `%joinurl`, `%ChatqTitle` to `%jointitle`.

**Route B, Tasker alone:** then, in the same task,
- Input Dialog, title `%ChatqTitle` → `%input`;
- Variable Convert `%input` → *URL Encode*, into `%ChatqText`;
- Browse URL `%ChatqLink&text=%ChatqText`.

**Route A, a reply field in the notification (AutoNotification):**
3. AutoNotification → Notify: Title `%ChatqTitle`, Text `%jointext`, a
   *Reply* action with the command `chatqreply`, Id `chatq`. Join's own
   notification stays too; AutoNotification Cancel (app Join, title
   `%ChatqTitle`) drops it if you want one.
4. Profile → Event → Plugin → AutoNotification, Command filter
   `chatqreply`. Check with a Flash which variable holds what was typed
   (`%anreply` is the likely name).
5. Entry task: Variable Convert it → *URL Encode*, into `%ChatqText`, then
   Browse URL `%ChatqLink&text=%ChatqText`.

The link already ends inside its `#` part, so `&text=` joins it, and
nothing after `#` reaches any server. The page opens with the text in the
box: check it, tap **Send**. The phone's key stays in the page; Tasker
never sees it.

## What passes through whose servers

| | what it sees |
|---|---|
| Join | the alert's text and its link: the page's address, an alert id, a mark of eight letters that says which pairing sent it (new for every alert, made from the key and the id), the event, the job's number, the first 20 characters of the chat's title, which tool and the job's state. No key: without the phone's own, none of it answers an alert. Join's push is a GET, so its server logs have all of that. The pairing push carries more - the reply topic, a public key made for that pairing, and the PC's name - and still nothing that answers an alert |
| Join, read aloud | for the events you chose (`-Say`), a spoken line as well: the chat's title and what happened - shorter than the alert's text, which Join sees anyway |
| ntfy.sh | the reply topic, and what the phone posts to it: sealed, so ntfy.sh sees when a reply came and how long it is, never what it says. With ntfy as your alert channel too, its alert topic carries the alert text and the link, as Join does |
| the browser's push service, with [Web Push](#web-push) | that this PC pushed to that browser: its address there, when, how long the message is (it is encrypted to the browser, so never the title, text or link), how urgent, how long to keep it, a mark made from the alert's tag that lets a later one replace it, the PC's public signing key and the reply page's address, and the PC's IP address. The relay and Join have no part |
| your relay, with `reply.relay` | what ntfy.sh sees of the phone's side - both topics' names, the sealed posts and polls, their times and sizes - and the phone's IP address, which ntfy.sh then no longer sees. Never what a reply or an answer says. With a store (`KEEP`), Cloudflare also holds what the PC sends the phone, sealed, for up to 12 hours (an expired row is not served, and goes with the next store): the down topic's name, each message's id, time and length; ntfy.sh then sees none of those messages. With no store the relay keeps nothing. Cloudflare's own request logs are Cloudflare's |
| a permission request | Join, and an ntfy alert topic, get the chat's title, the kind of call (`asks to run a command`) and a card sealed for the phone: the command, Claude's description of it and the digest it must be answered with, AES-256 under an HMAC with keys from the phone's key and the alert's id - the other direction's own keys. Neither can read or change it. The answer goes back sealed through the reply topic, as every reply does |
| a question | Join, and an ntfy alert topic, get only `waiting on you: input needed (a question)`. The question and its options travel only on the sealed down topic, and your answer only as a sealed reply through the reply topic ([answer it](#answer-claudes-questions-from-the-phone)) |
| ntfy.sh, the down topic | what the PC sends the phone - [whole answers](#the-whole-answer), [boards](#the-board-any-chat-from-the-phone), acks: when each went and how long it is once compressed, never a title, folder, prompt or answer. A long answer's sealed file for 3 hours. Neither topic's name is in any push, and nothing but timing ties the two together. Join sees two more fields in each alert's link, `f=1` and `o=<time>` |
| vscode.dev, with `-Tunnel` | nothing from Cyberdeck: the tunnel's name goes to the phone on the sealed board only. A tap on **Open in VS Code** is your own visit to vscode.dev, with no referrer, under your GitHub or Microsoft sign-in |
| GitHub Pages | only that the page was loaded. It is one static file that loads nothing else and posts only to the reply topic; the part of the link after `#`, which says which alert, never leaves the phone. The phone keeps its key in the browser, in IndexedDB, as a key that will not export - in `localStorage` only where there is no IndexedDB, and the page says so |

**The page's site is shared.** A browser keeps the key per site, and every
`<user>.github.io` project page is one site: a script on another of that
account's pages, opened in the same browser, could use the key - not copy
it, but post replies with it. `chatnotify -ReplyPage <https URL>` serves
the page from a copy on a site of its own, a custom domain or a
`<name>.github.io` of its own. A phone paired on the old site has no key on
the new one, so pair it again there - every PC.

The same goes for reading: such a script could use the key to
ask for the board or an answer, and read what comes back, as the page
does. `-ReplyPage` is still the fix; `-Compose off` takes the board out of
it, and `-FullText off` the whole answers.
