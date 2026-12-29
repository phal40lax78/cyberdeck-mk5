# Demo mode

Demo mode plays a scene on the overlay you already have running. Your
chats, gauges, settings and skin stay as they are. On top of that you can
make the character say anything, and you can trigger the events that
normally happen without you, such as a usage limit or a chat finishing.
That way you can record them without waiting for them.

The **Demo mode** button works in any install on Windows. It needs Python 3.8
or later, and nothing beyond Python's standard library: when Python is not there, the
button asks whether to install it, with winget. The commands below need a
copy of this repo too (a clone or the zip), because the tool is
`tools/overlay_scene.py`. Run them from the repo's folder.

## Start it

- **From the Settings window:** **Settings > Skin > Demo mode** opens a console of its own with a
  list of triggers, one key each (the same list as `--triggers`, below).
  From a copy of the repo, `py tools/overlay_scene.py --menu --live` opens
  the same console.
  **P** there plays a short example scene, `tools/scenes/example.json`,
  **0** goes back to the real data, and **Q**, **Esc** or Ctrl+C ends
  Demo mode. While the scene plays, its keys are:
  - **Space** pauses, and Space again resumes.
  - **R** plays the scene again from the start.
  - **Q**, **Esc** or Ctrl+C ends it, back to the list.

  Closing the console window ends it too. While a scene is on, the tray
  menu has an **End demo** item at its top level: it ends the scene, and the console's
  director stops with it.
- **Your own scene:** `py tools/overlay_scene.py my-scene.json --live`
- **One thing at a time:** the one-shot options below. Each one sends its
  lines and returns at once.
- **With no console at all:** see [Drive it headless](#drive-it-headless).

A scene is on from the first line you send until `--end` (or the end of a
scene file, or Ctrl+C). While it is on:

- The character says only your lines. Its own lines, the clock's
  greetings and the replies to pokes stay silent, unless you turn
  `--lines on`.
- Your changes to the data (patches) stay until `--unpatch` or `--end`.
  The real host keeps updating everything you did not change.
- Your mouse, the tray and the hotkeys work as usual.

`--end` puts everything back: the box goes, the mood goes, every patch goes,
and the character's own lines come back. Going back to the real data is
not news, so it fires no events.

## On the desk device too

With a desk device paired, a scene plays on it as well: the same made-up
chats, gauges and alerts, the same boxes and moods, and its own lines hushed
or let speak as on the PC. There is nothing to turn on. `--end`, or closing
the overlay, gives it the real data back, within about 5 s if the overlay
was killed.

- Archive or delete a made-up chat on the device and it goes from both.
  Your real chats stay real there too: a tap on one acts on it.
- A line the character picks for an event (`--fire`, `--lines on`) can have
  other words on the device. For the same words on both, use `--say`.
- A box's reply buttons, the pointer lines (`--drive`), a made-up chat's
  objectives and messages, and the weekly report talk are on the PC only.

## Make it talk

```
py tools/overlay_scene.py --say "Target down. Happy slaughtering." --name Skippy --mood pleased
py tools/overlay_scene.py --mood angry
py tools/overlay_scene.py --mood -
py tools/overlay_scene.py --end
```

- A box stays up until the next `--say`, until you click it away, or until
  `--end`.
- Each line of the text is shown as its own turn.
- Moods: `idle`, `ready`, `pleased`, `sad`, `smug`, `angry`, `scared`.
  `-` lets the mood go back to normal.
- Replies and branches (buttons the viewer picks) need a scene file. See
  [Scene files](#scene-files).

## Trigger events

There are two ways.

1. **Change the data (a patch).** The overlay then reacts with its own code,
   exactly as it would to the real thing: the gauge moves, the quest
   changes, a new chat brings NEW QUEST, and the matching event fires. Use this
   when you want the picture to change.
2. **Fire the event directly.** The character says that event's line now,
   and nothing else changes. Use this for events that depend on time, not
   on data (the morning greeting, all chats idle for 5 minutes).

To hear the character's own line for an event, turn `--lines on` first.
`--fire` turns it on by itself. With the lines on, every event is said,
not left to chance: the dice, the cooldowns and the 45 s gap between lines
are skipped. A `--fire` also skips the event's daily limit and does not
count toward it; an event a patch sets off still has its limit.

### Usage

| You want | Command |
|---|---|
| A bar to move | `--usage claude 5h 62` (also `week`, and any window your gauge shows) |
| The 75% warning | `--lines on --usage claude 5h 76` |
| The 90% warning | `--lines on --usage claude 5h 91` |
| The weekly report talk | `--lines on --usage claude week 55` (each new 5% step), or `--fire weekly` |
| Usage run out | `--lines on --limit claude` (5h window at 100% and limited, every Claude chat cut off with a reset in 2 h) |
| A window resetting | a patch that moves the window's `resetsAt` forward past now, then `--fire reset 5h` for the line |
| The badge's level-up | a patch with `"usage":[{"provider":"Claude","window":"5h","resetsIn":0.1}]`: about 6 s on the 5 h reset comes and the `CL` badge plays it (when the week resets sooner, set its `resetsIn` instead) |
| All three bars | three `--usage` options in one command; each window is matched by provider and label |

`--usage` at 100 or more marks the window as limited (red). A window or
provider your gauge doesn't have is created.

### Chats

`--chat <words> <status>` changes every chat whose title, project or key
contains the words (any case).

| You want | Command |
|---|---|
| A chat starts working | `--chat billing busy` |
| A chat finishes (its row blinks, the done line) | `--chat billing busy`, then `--chat billing done` |
| A chat needs input | `--chat billing needs-input` |
| A chat is waiting | `--chat billing waiting` |
| A chat is queued | `--chat billing queued` |
| A chat is cut off by the limit | `--chat billing cutoff` |
| Long-running warnings (5, 20, 30 min) | a patch with `"status":"busy","ago":1300` on a chat that was not busy; or `--fire m20 billing` |
| A made-up chat | `--patch "{\"rows\":[{\"key\":\"demo:1\",\"title\":\"Ship it\",\"project\":\"web\",\"status\":\"busy\"}]}"` |
| Only made-up chats on show | the same with `"only":true` in the patch |

`done` means "goes idle". The blink and the done line only come when a chat
goes idle from working or waiting, so make it `busy` first. QUEST COMPLETE is
for a deleted chat, not a finished one.

### Other events

| You want | Command |
|---|---|
| The reload ask (its status box counts 30 s from `seenAt`) | `--patch "{\"header\":{\"reload\":[{\"pid\":1,\"window\":\"w\",\"seenAt\":<epoch ms now>}]}}"` |
| The memory status box (red above 90) | `--patch "{\"header\":{\"memoryPct\":92}}"` |
| The MEM box under 85% (a leak: `LEAK`, red icon, hover names the program) | `--patch "{\"header\":{\"notes\":[{\"kind\":\"leak\",\"tone\":\"warn\",\"text\":\"chrome grew 3 GB in 12 min\"}]}}"` |
| The `!` box (a watcher or error note: red full ring) | `--patch "{\"header\":{\"notes\":[{\"kind\":\"x\",\"tone\":\"error\",\"text\":\"boom\"}]}}"` |
| The limit ask with its countdown | `--patch "{\"header\":{\"ask\":{\"count\":1,\"keys\":[],\"titles\":[\"billing\"],\"deadline\":<epoch ms>}}}"` |
| Memory / disk talk | `--patch "{\"header\":{\"sys\":{\"memPct\":91,\"memFreeGB\":2.5,\"memTotalGB\":32,\"diskDrive\":\"C:\",\"diskFreeGB\":8,\"diskTotalGB\":500}}}" --lines on`, then click the character |
| A host notice card | `--patch "{\"header\":{\"notes\":[{\"kind\":\"memory\",\"tone\":\"warn\",\"text\":\"Memory 91%\"}]}}"` |
| Morning / late / welcome back | `--fire morning`, `--fire late`, `--fire back` |
| All chats idle | `--fire allidle` |
| A crash, a VS Code restart or a 529 | `--fire crash billing`, `--fire restart billing`, `--fire o529 billing` |
| Small talk | `--fire talk` |

`--fire` takes one of: `start queue resume perm ques wait done o529 crash
restart cut del m5 m20 m30 reset u75 u90 weekly reload allidle morning late back
talk poke drag unmask tokfirst tokheavy tokday taskdone taskfail`. The
words after the event name the chat (title, project or key) or the usage window (`5h`, `week`, or a provider) that the
line is about. With no words, it uses the first chat and the first
window. If the skin has no line for that event, nothing is said. The three
token events (`tokfirst tokheavy tokday`) say the token sums as the host
last wrote them (`header.tokens`); with none, a line that names a figure is
out of the draw. `taskdone` and `taskfail` are about a VS Code task that
ended so, or with none about the chat, with exit code 1.

## Drive it headless

Everything the consoles' keys do has a command too, so a script (or an
AI agent working for you) can run a whole take with no console and no
key presses. Each command returns within seconds with a line saying what
it did, and exit code 1 with an `error:` line when it could not. They
also steer a scene you started with **P** in the Demo mode console.

**Start a scene in the background.** With no console of its own, the
scene's log goes to whatever started it, and the keys are off:

```
py tools/overlay_scene.py tools/scenes/example.json --live
```

**Steer it** from another command line, while it plays:

| You want | Command | Console key |
|---|---|---|
| Where it is | `--status` | |
| Pause | `--pause` | Space |
| Go on | `--resume` | Space again |
| From the start again | `--restart` | R |
| End it, everything back | `--stop` | Q |
| Answer a box's replies | `--pick md` (the reply's id) | a click on the reply |
| Click a box with no replies | `--pick click` | a click on the box |

`--status` prints the scene, the step it is on, whether it is paused, and
the reply ids a pick waits for:

```
scene 'example': step ask, playing, waiting for a pick: md html click, at 4.2 s (pid 12345)
```

It prints `no scene` when nothing plays. `--pick` checks the id against
that list first, so a pick with no box waiting, a wrong id, or a paused
scene is an error and does nothing. It returns once the scene has taken
the pick, and is an error too if the wait ended first (someone clicked).
A reply picked this way ends the box, as a click on it does.

`--stop` is not `--end`. `--stop` ends the scene playing, and its
director then sends `--end`'s lines itself. `--end` alone turns the scene
off on the overlay, but a director still playing would turn it on again
with its next step.

**The pointer's part, with no mouse.** A `drive` line fakes the pointer, so
a scene can hover a quest and click the keys under its card. It wins over
your real mouse until `hover -` or the scene's end, which gives the mouse
back.

| You want | Command |
|---|---|
| A quest's card up (its objective tracker) | `--drive "hover demo:house"` (the quest's key; Character view) |
| Click DELETE: QUEST COMPLETE | `--drive "key key:delete"` (the card must be up first) |
| Click ARCHIVE: QUEST FAILED | `--drive "key key:archive"` |
| Stop hovering | `--drive "hover -"` |

Give the card about a second after the hover before a `key` line: the
overlay brings it up by the pointer's rest. In a scene file, put them in
steps with `after` between (see [Scene files](#scene-files)). The key
lines act as a click on the key; the real DELETE and ARCHIVE are held
for a moment, and these are not.

**The menu's triggers, one at a time.** `--triggers` lists the same keys
as the Demo mode console. `--trigger 3` plays key 3 (the 90% warning)
and returns when its last line has gone, a second or two later. Like a
key in the console, it turns the character's own lines on and leaves the
scene on: `--unpatch` gives the real data back, `--end` ends it.

```
py tools/overlay_scene.py --triggers
py tools/overlay_scene.py --trigger b
py tools/overlay_scene.py --end
```

The triggers are about the first chat and the first gauge window the
host shows, as in the console.

**How it works.** The director reads `data/scene-ctl`, one word a line
(`pause`, `resume`, `restart`, `stop`, `pick <id>`), and writes where it
is to `data/scene-status.json`, at each change and every 2 s. The
steering commands write the one and read the other. The status file goes
when the director stops; a `scene-ctl` nobody took is removed by the
command that wrote it, or by the next director. A director that was
killed leaves its status file behind; `--status` says `no scene` once
its process is gone or the file is 10 s old.

## All one-shot options

These can be combined in one command. They are sent in this order, so the
box always sees the data it talks about: `--unpatch`, `--lines`, `--usage`,
`--limit`, `--chat`, `--patch`, `--fire`, `--say`/`--name`, `--mood`,
`--drive`, `--end`.

| Option | Does |
|---|---|
| `--say TEXT` / `--name N` | a box with that text (and name label) |
| `--mood M` | hold a mood; `-` lets it go |
| `--usage P W PCT` | provider P's window W to PCT% (repeatable) |
| `--limit P` | provider P runs out (repeatable) |
| `--chat MATCH STATUS` | matching chats to STATUS, or `done` (repeatable) |
| `--fire EVENT [WORDS]` | say that event now (repeatable) |
| `--drive LINE` | a pointer line: `hover <key>`, `key key:delete`, `key key:archive`, `hover -` (repeatable; sent last, before `--end`) |
| `--lines on\|off` | the character's own lines during the scene |
| `--patch JSON` | a raw patch (see below) |
| `--unpatch` | every patch let go |
| `--end` | the scene off; everything back |
| `--pause`, `--resume`, `--restart`, `--stop`, `--pick ID`, `--status` | steer the scene playing ([Drive it headless](#drive-it-headless)); one at a time, not with the others |
| `--trigger KEY` / `--triggers` | one of the Demo mode console's triggers / their list |
| `--live DATA` | another data folder (default: this repo's `data`) |

## Patches

A patch is a JSON object. It is laid over the snapshot the host writes
(`data/overlay.json`), and the overlay draws the result as if the host had
written it. Patches pile up in order until `--unpatch`. Every key is
optional:

- `usage`: a list of `{provider, window, percent, limited, severity,
  resetsIn}`. Sets that window. `resetsIn` is in minutes from now.
- `rows`: a list of chats. Each one has either a `key` or a `match`.
  - **`key`:** the chat with that key. If none has it, a made-up chat is
    added.
  - **`match`:** every chat whose title, project or key contains the words.
    `""` matches every chat. Add a `provider` to narrow it to that
    provider's chats.
  - **The other fields** are set on the chat: `status`, `title`, `project`,
    `provider`, `prompt`, `stateText`, `detail` (`permission` or `question`
    for a needs-input chat), `stop` (`limit`, `overloaded`, `crash`),
    `unread`.
  - **Times:** `ago` is seconds since the status began. `resetsIn` is
    minutes. A `status` with no `ago` starts now, so the change counts as
    news.
  - **`remove`:** true takes the chat off.
- `only`: true shows only the chats your patches name, and no real pickup
  lines.
- `pickups`: a list of `{id, key, verb, what, red, ago}`, lines for the
  pickup log at the lower left (Character view). `verb` is `committed`,
  `pushed`, `forcePushed`, `created`, `deleted`, `installed` or `outside`;
  `red` true colours the line red; `ago` is seconds before now. While a scene
  is on the log shows only lines whose `key` starts with `demo:`, never a
  real chat's. `tools/scenes/pickups.json` shows four of them; it acts only
  with `--live`.
- `header`, `config`: set key by key on the snapshot's own. Header keys:
  `ask`, `reload`, `sys`, `notes`. Config keys: `hudSize`,
  `characterSize`, `theme`, `opacity`, `maxRows`, `animations`.

## Scene files

A scene is a JSON file of steps played in order. The full format is at the
top of `tools/overlay_scene.py`. With `--live`:

- The scene's `chats` and `usage` become patches when it starts. Its chats
  are made-up rows keyed `demo:<key>`. `"only": true` hides your real chats.
- A step's `chat`, `usage` and `ask` become patches too.
- A `header.reload` entry in a step's `patch` with no `seenAt` gets the
  time the step plays, so its status box counts its 30 s from then.
- A step can also have `patch` (a patch as above), `unpatch: true`,
  `lines: "on"` or `"off"`, `fire: "u90 5h"`, and `drive: "hover demo:house"`
  (or a list of such lines: `["key key:delete"]`). A drive line is a
  pointer line, see [Drive it headless](#drive-it-headless); `--check`
  wants each one to be a non-empty single line.
- Each step's lines go out in this order: unpatch, its state, patch,
  lines, clear, say, mood, fire, drive.
- `--from <step>` replays the state of the earlier steps first, then plays
  from that step. Use it for a retake. It replays no drive line, so a
  retake starts with the pointer where the real mouse is.

```json
{
  "name": "limit-demo",
  "only": true,
  "chats": [{"key": "api", "title": "Add retry", "project": "billing-api", "status": "busy", "ago": 60}],
  "usage": [{"provider": "claude", "windows": [{"label": "5h", "percent": 70, "resetsIn": 90}]}],
  "steps": [
    {"after": 2, "lines": "on", "usage": {"provider": "claude", "windows": [{"label": "5h", "percent": 91, "resetsIn": 60}]}},
    {"after": 8, "chat": {"key": "api", "status": "cutoff"},
     "usage": {"provider": "claude", "windows": [{"label": "5h", "percent": 100, "limited": true, "resetsIn": 60}]}},
    {"after": 8, "say": {"name": "Skippy", "text": "Out of juice. Again.", "mood": "sad"}, "wait": 5, "end": true}
  ]
}
```

`py tools/overlay_scene.py limit-demo.json --check --live` checks a scene
without playing it.

## Good to know

- **Made-up rows stay local.** While a scene is on, a delete, archive,
  read or any other verb about a made-up chat (a `demo:` key) is not sent
  to the host: it has no such chat. The row is still taken off the list,
  and stays off until `--unpatch` or `--end` (the scene adds a `remove`
  patch for it). Your real chats are not affected by it; a click on one
  of them still goes to the host, so click only the speech box during a
  take.
- **A made-up chat's keys.** The card's ARCHIVE needs the chat to be a
  Claude chat with a session: give the row `"provider": "claude"` (the
  default) and a non-empty `"sessionId"`. DELETE needs it not to be busy
  or waiting, and not to run in a terminal (`"where"` not `terminal` or
  `run`); the default row is idle, here. A scene's `chats` (and a step's
  `chat`) can set `sessionId` and `cwd`.
- **A made-up chat's card.** A real chat's card (its objectives, its
  last messages) is read from its transcript by the host; a made-up chat
  has none, so its card is the row's own `card` field:
  `{"Todos": [{"Text": "Move in", "State": "doing"}], "Turns": [{"Who":
  "YOU", "At": "13:02", "Text": "Can I stay?"}]}`. `State` is `todo`,
  `doing` or `done`; `Who` is `YOU`, `CLAUDE` (or the model's name) or
  `CALL`, a tool call in a small bubble, which has `Tool` and `What`
  in place of `Text`. A later step's
  `chat` with a new `card` moves the tracker, as the host's next answer
  would. Up to 7 objectives show; the card shows the last 2 turns.
- **Day limits.** Some events have a daily limit (all chats idle 6×, welcome
  back 2×, drag 4×). A `--fire` (and a menu key that fires) skips it and
  counts toward none. An event a patch sets off counts as a real one, and
  the counts are saved, so they also apply to the rest of your day.
- **Lines held back.** Events that happen while the lines are off wait,
  and can be said just after `--end`: small ones for a minute at most,
  warnings for up to 10.
- **Picks.** A viewer's pick goes to `data/scene-out` for the scene tool.
  The host never sees it.
- **Character view only.** The box and the replies show in Character view.
- **Build.** Demo mode needs an overlay build 1.0.1 or later. On an older
  one, the tool says the overlay took nothing within 5 s.
