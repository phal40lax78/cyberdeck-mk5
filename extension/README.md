# Cyberdeck Mk.5 - Command Every AI Agent

![A blank grey mannequin taps its temple and holds a cyan data shard in a dock up to the camera. The quickhack SH*T YOUR PANTS is locked: insufficient tokens available, 5h usage left 0%. It is queued to run at the reset, with MAKE NO MISTAKES and SAY THANK YOU behind it.](https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/docs/hero.png)

Every AI agent you run, on one board that stays on top of your desktop.
Usage meters for Claude Code, Codex and Copilot fill as you spend, and each
open Claude Code chat has a clock: how long it has worked, waited on you or
sat idle. Queue a prompt while the usage limit is hit and it runs at the
reset, even with VS Code closed. Your phone gets the questions and the
results, and you can answer from there. Find or delete any Claude Code,
Codex, Copilot, Gemini CLI or Antigravity chat from PowerShell;
this extension installs those commands and keeps them up to date.

<a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" height="20"></a>

![The overlay's panel: usage gauges for Claude and Codex at the top, then a tile for each chat with a seven-segment clock in its state's colour. Beside it, the card of the chat that waits: its last messages and what it asks](https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/docs/demo-overlay.png)

![Character view: the usage gauges as health bars at the top left, the chats as a quest log at the right, and the character asking a chat's question with two replies to pick from](https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/docs/demo-character.png)

![The Queue view, the column beside the panel: the queue under its projects, a chat the limit cut off at its top, and the box of the job that runs at the foot](https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/docs/demo-console.png)

- **Find any chat by part of its title** and Tab-complete it: `chatfind`, `chatrm`, `chatq`.
- **Delete one chat** and everything it leaves on disk - a Claude chat's tab here closes too, where it can be told for sure - or **archive** it (`chatarchive`) and bring it back later (`chatrestore`).
- **Queue prompts while the usage limit is hit.** At the reset each chat is resumed in turn, sent its prompt, and run to the end - with VS Code closed, too.
- **Tells you how it went:** a desktop toast, your phone through Join or ntfy, or a command of your own.
- **Shows every running chat at a glance:** `cyberdeck` keeps a small panel above every app, started with VS Code on Windows. Click a chat there to open it as a tab.
- **The panel and the commands are native programs:** this extension carries `chatq-overlay`, the panel drawn in Rust and [Slint](https://slint.dev), with its licence notices beside it; the same file is the watcher, installed as `chatqd` too; and `chatq-cli`, which answers the commands. It is the only overlay: a panel that will not start, or keeps exiting, stops the overlay and `overlay.log` says why, and without the extension the one-line installer downloads the same programs. `chatconsole` opens the console, which is the overlay's own program, and its process ends when the console closes, so the overlay does not keep the console's memory. The programs are not code-signed, so Windows may block them, and there is no fallback ([Windows blocks the program](https://github.com/phal40lax78/cyberdeck-mk5/blob/main/docs/guide-overlay.md#windows-blocks-the-program)).
- **Open chat...** in the command palette lists this window's Claude chats, newest first, with what runs each - open, working, a terminal, or a queued prompt - and opens the one you pick in a tab. A chat working elsewhere, in a terminal, or taking a queued prompt is never opened a second time - for a queued prompt, its live view opens instead. On Windows it tells which window holds a chat, and a chat in another window is handed to that window, which brings its tab forward. A chat Claude Code's own list hides after a `claude -p` run is listed again first, or offered in a terminal where it cannot be - never opened as a blank chat.
- **The queue in the status bar:** a clock and `3 · 16:05` - how many prompts wait and when the next one sends, as the board says it; a click opens the board.
- **A queued run takes the chat's tab's place.** A prompt going into a chat open idle in a tab here closes that tab - Claude Code ends its process itself - and opens the run's **live view** there; when the run ends, the view turns back into the chat, loaded from disk and up to date. The tab in front of you is taken too (a draft in it is lost); only a chat mid-turn makes the prompt wait for the turn's end. A tab that cannot be told apart is left, and you are told its view is stale until the run ends.
- **The live view** follows the run as it goes: Claude's text, each tool and how long it has run, results, subagents, edits, the todo being done, a permission waiting on your phone, and the end - with **Cancel**, **Log** and **Open chat**. Open it from the status bar item (a play mark and `#15`), **Watch the running queued prompt** in the command palette, the overlay's chip, or **Open chat...**. It follows your theme and survives a window reload.
- **Show it closes before it ends anything.** After a run that went in beside the chat's tab, **Show it** closes that tab, ends its process only if it outlived the close, and opens the chat again up to date. A tab it cannot be sure of is left alone, never left on a dead process. A chat that had Ultracode on, or an effort level for the session only, keeps it: Claude Code holds either only in the chat's process, so chatq hands both to the new tab's process as it starts. Where they did not go in within a minute - a tab only revealed, not started again, say - the notice names the `/effort` to type. In a remote window, where claude starts on the other machine, or with `chatManager.keepSessionSettings` off, the new tab's input box holds `/effort ultracode` (or the level) to send at once, as before.
- **Phone alerts...** in the command palette opens the overlay's Settings window on its Phone alerts pages, which set up alerts on your phone through Join - and answering them from the phone, with the phone paired once - with no terminal needed (Windows).
- **Continues what the usage limit cut off:** once the limit is over the overlay asks, and continues the chats it cut off on a click - the default - or, chosen, a chat the limit stopped gets "Continue from where you left off." by itself a minute after the reset. **Auto-continue cut-off chats...** in the command palette picks Continue, Ask or Leave, the same switch as `chatq -AutoContinue on|ask|off` and **Cut-off chats** in the overlay's Settings window, kept in `data/config.json` rather than a VS Code setting. After an automatic run the window offers to show the chat in words of its own.
- **Skin pack: import a .zip...** in the command palette (Windows only) adds a character's skin pack from a .zip to the overlay's `data/skins/` folder and has the running overlay wear it. A pack with the id of one you have asks before it replaces it, and keeps the old one in `data/skins/.replaced/`; a refusal says what to fix.
- **Skin pack: export as a .zip...** (Windows only) saves a pack you have as a .zip to share or keep, or the built-in skin as a starter of your own to import and edit: [Make your first skin](https://github.com/phal40lax78/cyberdeck-mk5/blob/main/docs/skin-pack.md#make-your-first-skin).
- **Uninstall everything...** in the command palette runs `chatuninstall -All` and then uninstalls this extension, asking first. It stops, and keeps the extension, if the tool folder is still there afterwards.

![chatrm after Tab: the whole title filled in, quoted, with its age and match count, beside the chat panel](https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/docs/demo-2-tab.png)

![chatq queueing a prompt for a chat picked by its title, to be sent when the usage limit resets](https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/docs/demo-queue.png)

![chatqlist showing two queued prompts, the usage and when the limit resets](https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/docs/demo-list.png)

## Install

Install from the Extensions view (search "Cyberdeck Mk.5") or run
`code --install-extension redaechan.chat-session-agent-mk5`. Phone alerts
are optional and need Join or ntfy.

## What it does on first start

1. It puts the PowerShell scripts in `~/Tools/Chat-Session-Agent-Mk5`
   (`chatManager.folder` moves it; one that cannot be written is said, and
   the default offered) - and the native programs, under `bin/`, where an
   update removes the old version's. Everything the
   tool writes goes in `data/` there - nothing in AppData.
2. It asks once before adding one line to your PowerShell profile, which loads
   the commands in every new terminal. The profile is backed up first.
   **Never** is remembered; **Chat Manager: Install terminal commands** asks
   again whenever you like.
3. If PowerShell's execution policy would stop that line from running, it
   offers to allow local scripts for your user (`RemoteSigned`), and changes
   nothing unless you click.
4. On Windows it starts the overlay as soon as step 1 is done, without
   waiting on step 2's question, and does so with every window after that
   unless it is running already. **Chat Manager: Overlay: start by
   itself...** in the command palette turns that On, VS Code only (with
   a VS Code window, never with a shell) or Off - Off also closes a
   running overlay - with no terminal needed.
   `cyberdeck -AutoStart off` in a terminal sets the same switch,
   `overlay.autoStart` in `data/config.json`, and leaves a running one
   up.

Updates come through VS Code. A window starts running a new version once
you click **Restart Extensions** or reload - and either ends every Claude
chat of that window, mid-answer or not. So the version still running says
when a new one is installed, names the chats a reload would stop, and
offers **Reload when they're idle**: a status-bar item (click it to
cancel) that reloads the window once every chat there has been idle for a
minute. The first window to reload replaces
the scripts in the tool folder and moves a running watcher and overlay
onto the new copy. Open a new terminal after an update: terminals already
open keep the old commands until they are reopened. A folder that is a git checkout is never written to.
If you installed the extension from a `.vsix` file, it is pinned and never
updates by itself: right-click it in the Extensions view and turn on
**Auto Update**.

Then open a new terminal and type `chat` for the list of commands.

## Requirements

- VS Code 1.75 or later.
- Windows, with Windows PowerShell 5.1 (every Windows has it) or PowerShell 7,
  or a Mac with PowerShell 7 (untested by hand on a Mac). Not Linux for now.
  The programs are for Windows x64 and macOS 11 or later.
- In a Remote, WSL or SSH window the extension still runs on your local PC:
  the tool folder and the overlay are the local PC's.
- Claude Code 2.1.259 or later for the queue; the Claude Code extension for
  showing a chat fresh.

## Settings

| setting | what it does |
|---|---|
| `chatManager.folder` | where the scripts and `data/` live; empty means `~/Tools/Chat-Session-Agent-Mk5`. A folder that cannot be written (a drive root, say) is said, with the default offered - **Use default** clears the setting - and the profile line meanwhile loads the default's copy; a status bar item stays until setup works |
| `chatManager.showFresh` | after a queued run, show the chat in a fresh tab of its own instead of reloading the window (on) |
| `chatManager.autoReloadAfterRun` | do that without asking when you are away and nothing else works (on) |
| `chatManager.autoReload` | reload without asking after a delete (off); a deleted chat's tab closes either way |
| `chatManager.watchRuns` | a queued prompt going into a chat open in a tab here takes the tab's place with its live view, and turns back into the chat when it ends (on). Off, the run goes in beside the tab, whose view is stale until the run ends. `"handover": false` in `data/config.json` turns it off for every window |
| `chatManager.keepSessionSettings` | a chat chatq closes and opens again - Show it, a chat put back after a queued run (for 30 minutes after the run, however it is opened), the live view's **Open chat** - keeps Ultracode and a session-only effort level: its new process starts with them (on). Off, the new tab's input box holds the `/effort` to send |

Settings under `chatManagerReload.*`, from the extension this one replaces,
are still read where the new ones are unset.

## Commands

All are in the command palette, under **Chat Manager**. The Maintenance
ones, token saver and chat history backup are Windows only.

| command | |
|---|---|
| Install terminal commands | adds the profile line again, or for the first time |
| Show log | opens this extension's log, the first place to look when setup or the overlay fails |
| Open chat... | lists this window's Claude chats and opens the one you pick |
| Overlay: open | starts the overlay after you closed it, or shows it |
| Overlay: start by itself... | On, VS Code only or Off |
| Phone alerts... | sets up alerts, and answers from the phone (Windows) |
| Auto-continue cut-off chats... | Continue, Ask or Leave |
| Watch the running queued prompt | opens the live view of the run |
| Show the queue | opens the board, as a click on the status bar item does |
| Queue a task... | lists the tasks of `tasks.json`; each one picked starts when the one before it ends well |
| Skin pack: import a .zip... | adds a skin pack to the overlay (Windows) |
| Skin pack: export as a .zip... | saves a skin pack, or the built-in skin as a starter (Windows) |
| Maintenance | opens the overlay's Settings window on its Export / Import page, under Maintenance (Windows) |
| Export setup | opens the Settings window on its Export / Import page, at the top (Windows) |
| Import setup | opens the Settings window on its Export / Import page, at the Import part (Windows) |
| Check setup | opens the Settings window on its Check page (Windows) |
| Setup view | opens the Settings window on its Setup view page (Windows) |
| Back up chat history now | runs one pass of the chat history backup and says how it went (Windows) |
| Chat history | opens the Settings window on its Chat history page (Windows) |
| Token saver | picks Off, Warn or Deny for waits that wake a chat again and again (Windows) |
| Uninstall everything... | the terminal half and the extension in one step |

No keyboard shortcuts are set; bind any command in Keyboard Shortcuts.

## Privacy

What the tool keeps for itself stays in `data/` in the tool folder; the
repo's README lists the few things it writes outside ("Where it looks, and
what it writes"). There is no telemetry and no update check of its own:
updates come through VS Code. The scripts reach the network in these places
only:

- **Phone alerts, if you set them up.** Join gets the alert's title and
  text - the chat's title, an excerpt of the reply - with your Join API
  key, and ntfy (ntfy.sh, or the server you set) gets the same and the
  reply link. Answering from the phone goes back sealed through ntfy.sh,
  and the reply page is served from GitHub Pages. Listening for an answer
  asks ntfy.sh every 20 s while a phone is paired.
- **A command of your own** gets the alert as `CHATQ_*` environment
  variables and sends it wherever your command does.
- **The usage gauge** asks Claude's usage endpoint at api.anthropic.com
  with the sign-in token Claude Code keeps in `.credentials.json`.
- **The Copilot gauge**, where the GitHub CLI is installed and signed in,
  asks GitHub for your Copilot quota through it
  (`gh api copilot_internal/user`); gh keeps its own token.
- **A queued run** reads the "Claude Code" status from status.claude.com
  before it retries a run that stopped on an overload error.
- **Queued prompts** run through your own `claude`, so they go where Claude
  Code sends them.

The desktop toast stays on the PC.

## Uninstalling

**Chat Manager: Uninstall everything...** in the command palette removes the
terminal half and the extension in one step: the profile line, the watcher, the
overlay, and the tool folder with its `data/`. Uninstalling the extension in
the Extensions view alone drops the profile line and stops the watcher and the
overlay at VS Code's next start, and keeps the tool folder; `chatinstall` puts
the line back. `chatuninstall` in a terminal does the same by hand (`-All` also
deletes the tool folder and its `data/`), and warns while the extension is
still installed.

## More

The full guide - every command, the overlay, the console, alerts, and how a
queued prompt is sent - is in the
[README on GitHub](https://github.com/phal40lax78/cyberdeck-mk5#readme).
Release notes: the Changelog tab, or
[CHANGELOG.md](https://github.com/phal40lax78/cyberdeck-mk5/blob/main/CHANGELOG.md).
Bugs and ideas:
[Issues](https://github.com/phal40lax78/cyberdeck-mk5/issues).
Licence: MIT, but for the Windows exe (`chatq-overlay.exe`, and `chatqd.exe`,
the same file), which is under GPL-3.0 as built, as it is made with
[Slint](https://slint.dev).
