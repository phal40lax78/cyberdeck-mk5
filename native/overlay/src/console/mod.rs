// The Slint console (docs/console-slint-spec.md), the Queue view: every
// job under its project, with its details in a box over the list's
// foot, the chats cut off, a search whose
// find opens that chat's card on the panel
// (app/compose.rs), and a form that queues a prompt into a new chat - a mode of
// this exe in a process of its own, as the WPF console's
// `Start-ChatConsoleHost` ran. It is the panel's second column: a tool window,
// topmost, as tall as the panel and flush beside it, which a click activates.
// The panel owns whether it is up and moves it
// ([app/dock.rs](native/overlay/src/app/dock.rs)).
//
//   chatq-overlay --console <data> --host-pid <pid> --open show|quiet
//
// The pure model: `model`, `state` and `testkit` hold what the WPF console decided
// without a window, ported and held to native/vectors/overlay-console.json.
// The process boundary: `wire` (stdin lines, console.lock, the word back
// in console-ui.json), `feed` (overlay.json read, held, stale), `sys` (Win32),
// `drive` (CHATQ_CONSOLE_DRIVE's grammar), and this file's run loop.
// The window: `view` (the window), `frame` (the rules of the window's
// frame, pure) and `window` (where it stands, its width and the height a box
// asks for, and the opacity and theme it follows). In it: `queue` (the jobs, the
// Remove that asks, the worker that reads them), `details` (the
// job picked, as lines), `target`, `list`, `chats`, `send` and the
// new chat's form, `compose` (a heading's +, the folder and its dialog, the prompt
// and its draft, When, Mode and Model, the preview), `clip` and `stage`
// (a paste, a drop, the staged files) and the job buttons' steps in `send`.
//
// Ends, and says why in the log's last line, `console <pid> stopped (<why>)`:
//   eof      stdin closed: the host told it to go, or is gone
//   host     --host-pid gone (looked for every 5 s)
//   back     a `back` line (the panel closed the column), or Alt+F4 with the
//            overlay stale, else Alt+F4 only asks for that line with the verb
//            `console-back`. Esc ends nothing: it shuts the box or form, else
//            clears the search
//   failed   a panic anywhere but in a one-shot job (worker.rs), which says
//            so in the window (exit code 1; every other end is 0)
//   running  console.lock is held by another console; this one wrote no word
// The last word, console-ui.json with `shown: false`, is written for all
// but `running`. A second console never touches the first's word.
//
// Test seams (K57), none of them real input: CHATQ_CLOAK keeps the window
// cloaked after its first paint (drawn, never seen); CHATQ_NOFRONT takes no
// foreground and activates nothing; CHATQ_CONSOLE_DRIVE=<file> is a test's
// drive lines. The file is read about every 100 ms, each line acted on once,
// the file then removed - written whole by a rename, so a half is never read.
// Its grammar (drive.rs), one line each:
//
//   set <field> <text>      a text box's text: search, prompt, folder, name, when,
//                           edit (the box's text over the job picked)
//   click <id>              an element's press, through the `press(id)` its
//                           TouchArea calls: the list's buttons
//                           (acts.rs): continue:<key>, dont:<key>, open:<key>,
//                           (<key> is a list line's key),
//                           dontjob:<job id>, continue-all, leave; and the
//                           queue's (queue.rs): job:<job id> (a job picked),
//                           remove:<job id>, cancel:<job id> (both ask
//                           first), sheetclose (the box shut), editsave
//                           (its pencil), boxsend (its paper plane); compose.rs's
//                           newin:<folder> and tasks.rs's queuein:<folder>
//                           (the two of a heading's +), and
//                           taskact:<stop|show|go|clear>:<key>
//                           (job:<key> picks a task too); and send.rs's, each a step:
//                           jobact:<what>[=<value>]:<job id> (what: now, first,
//                           turn, cancel, requeue, mode=<mode>, model=<model>,
//                           save=<text>; the job is what follows the last
//                           colon)
//   pointer down|move|up <x> <y>
//                           the left button at a point of the window, logical
//                           pixels, through Slint's dispatch_event, as a
//                           mouse's
//   dclick <x> <y>          down, up, down, up at the point
//   hit <x> <y>             WM_NCHITTEST asked of the real window at the
//                           point in pixels; the answer is `text hit`
//   dark yes|no|real        Windows dark or light for the theme `system`, or
//                           the real answer again
//   key <name>              Slint's own dispatch_event: ctrl+enter, esc,
//                           ctrl+v, tab, shift+tab, up, down, enter, space,
//                           and a text box's edit keys: backspace, delete,
//                           left, right, home, end, ctrl+a, ctrl+z, ctrl+y.
//                           (No ctrl+c or ctrl+x: Slint would write the real
//                           clipboard.)
//                           Tab goes round the stops of view.rs `stop-names`
//                           (prompt, folder, when, send, edit, search,
//                           queue, chats), those there now: the first four with the
//                           form open, edit with a job's box and its text,
//                           queue and chats with a line in them; Enter or Space
//                           presses the stop that has the keys; Up and Down in
//                           a list move its cursor (list.rs, queue.rs), Enter
//                           or Space picks the line the cursor is on
//   type <text>             each character of the rest of the line as a key
//                           typed into the box that has the keys, through the
//                           same dispatch_event a real key takes (the box's
//                           own edited callback, so the draft, search and
//                           the rest follow as they do for typing); a Hangul
//                           syllable arrives whole, as an IME's finished
//                           one does (a syllable mid-IME is not drivable).
//                           The line is trimmed: a space at its ends is
//                           `key space`
//   focus <box>             the keys to prompt, folder (a new chat's), when
//                           (its time field under In), edit, search or name
//   pick <key>              a chat picked, by its list line's key
//                           (session:<id>, recent:<id>), its snapshot row's
//                           key or its id: its card is asked of the panel
//                           (console-write.json, the word `write`), the
//                           console staying; none found says so (warn)
//   send <json>             Send, composed as its button composes it, into a
//                           new Claude chat: {"cwd", "title", "prompt", "when"
//                           (next|turn|in, next if none), "value" (In's time),
//                           "mode", "model", "files": [paths], "staged": true
//                           (the files staged with the prompt go too; a copy
//                           not done or failed refuses, as Send does)}; the
//                           form's boxes for what is not given (send.rs)
//   panic                   the console fails, as a bug would end it
//   drop <path>             a file or folder dropped on the window, as winit's
//                           DroppedFile brings it (stage.rs): a folder opens
//                           the form as its folder, a file is staged with the
//                           form's prompt, or turned away with the form shut;
//                           ignored while the folder dialog is up
//   clip <seam file>|real   the clipboard a Ctrl+V reads (stage.rs, clip.rs):
//                           the seam file's JSON - {"files": [paths]},
//                           {"text": true}, {"png": <file>}, {"bmp": <file>} -
//                           or `real`, the real clipboard again. Under a seam a
//                           paste never reaches the real clipboard: files and a
//                           picture are staged, text or nothing is swallowed.
//                           CHATQ_CONSOLE_COPY_SLOW=<ms> holds each copy back
//   dialog <path>|hold|cancel|real
//                           the folder dialog's seam (compose.rs): <path> is
//                           what the next Browse answers (and answers a held
//                           dialog); `hold` makes the next Browse a dialog that
//                           stays up, with no real window, until `dialog <path>`
//                           or `dialog cancel`; `cancel` is the next Browse
//                           answered with none picked; `real` is the real
//                           dialog again. With a drive file and no seam Browse
//                           refuses, so a test never shows a real dialog
//   text <id>               the element's text, written whole to
//                           <data>/drive-text/<id>.txt: status, status-tone,
//                           title, counts (the bottom line's right),
//                           chats, queue, sheet (form, details or
//                           empty: what floats over the list),
//                           search, prompt, folder, when, picked, shown,
//                           acts (open|held), rows (the snapshot's),
//                           paints; the buttons' (acts.rs): row-acts (a line a
//                           line with a button, tab-separated: key, go, open,
//                           the tip), head-acts (the Cut off header's
//                           tips: key, Continue all's, Leave them's),
//                           and row-tips; send.rs's:
//                           send (the last send: native or step, queued or
//                           refused, its job's id, tab-separated); the queue's
//                           (queue.rs): jobs (a line a job, tab-separated: id,
//                           #seq (`task` for a VS Code task, `cut` for a chat cut off), title, first, words, tone, picked, the bin's
//                           words: Remove, sure? or empty), groups (a line a
//                           project's heading: name, folder, how many rows),
//                           job (the id picked), job-head (the box's top line:
//                           #seq, title, words, tone, the bin's words, id and
//                           tip), job-lines (its lines:
//                           tone and text, or `buttons` and their labels, or
//                           `chips`, a run-as row: its label and its chips, the
//                           one in force starred), edit-shown (whether the
//                           box has a text), edit (its words),
//                           job-acts (each button: label, id, on|off, tip),
//                           job-arm (the job asking "sure?"), queue-reads; and
//                           the window's own (window.rs): rect,
//                           work, scale,
//                           opacity, alpha (the OS's), theme,
//                           palette, hit, zones (the boxes, the
//                           recent folders, a staged file's x and a hovered
//                           line's buttons join it as `when-box`,
//                           `row:<key>:open`),
//                           zone-tips (a line a zone, name, a tab, the tip
//                           its element holds); and the list's
//                           (list.rs): list (a line a line of the list,
//                           tab-separated: kind, key, title, project, clock,
//                           words, tone, unread), index (reading|read|
//                           none, chats, syncs), prompt-focus; and the
//                           polish wave's (K54, K55): focus (the Tab stop that
//                           has the keys, "" for none), cursor (the chat list's
//                           key), queue-cursor (the queue's job id),
//                           chats-view ("y h vh": where the list is scrolled,
//                           how tall its view is, and its whole height as
//                           Slint sizes it) and queue-view ("y h"), tips (a line a
//                           window tip, "id", a tab, its text; tips.rs),
//                           row-tips (what the window holds per chat line, tab-
//                           separated: key, Continue's or Don't continue's,
//                           Open's, Delete's, Continue all's, Leave them's);
//                           and the compose wave's (compose.rs): compose (the
//                           form's choices in force, tab-separated: new,
//                           claude, when, mode, model; `none` with it
//                           shut), name (the Name box), chips (a line a
//                           dropdown: row, the one on, its labels joined by `|`),
//                           hints, preview, preview-tone (dim|warn), send-label
//                           (Send|Queue), folders (the recent chips' folders, a
//                           line each), draft (the draft as the state would
//                           write it, JSON), draft-saves (how many times it was
//                           written), dialog (none, or `up held|real` and how
//                           many lines wait for it); and the attach wave's
//                           (stage.rs): staged (a line a chip: its words, `text`
//                           or `error`, and where its copy is, tab-separated),
//                           staged-warn (the warning of too many files, or
//                           empty), paste (what the last paste found: `files 2`,
//                           `png`, `bitmap`, `text`, `nothing` or `error`)
//
// Stdin lines: `show` (brought forward, with the keyboard), `quiet` (up
// without being activated), `back`, `reload`, `chat <session id>` (the first
// message waiting for that chat picked, its box open), `job <id>` (that job
// picked once the queue is read: the panel's See it on a permission asked for),
// `answer [stale]` and `say dim|warn|error <text>`, which puts the host's words
// in the status line.
// Two more seams, for the
// index (K51): CHATQ_CONSOLE_NOSYNC stops the console's own sync of an old
// index; CHATQ_CONSOLE_INDEX_SLOW=<ms> holds the index read back. And for
// Open and Watch (K25): CHATQ_CONSOLE_OPEN=<file> takes the open's command line
// instead of starting it (acts.rs; the native open too is not started),
// CHATQ_CONSOLE_OPEN_EXIT=<n> its exit code.
// And for the watcher a send or a job button asks for (send.rs):
// CHATQ_CONSOLE_WATCH=<file> takes the line `<wake> alive=<bool> spawned=<bool>`
// (and `launch <exe>` where one would have started) instead of starting one.
//
// That checks Slint's event path, not that a real key reaches a `TextInput`:
// the real keys are a T1 step by hand.

// no result that must be looked at is dropped unsaid (tests may)
#![cfg_attr(not(test), deny(clippy::let_underscore_must_use, unused_must_use))]
// a test presses a button for what it does, not for its [Answered]
#![cfg_attr(test, allow(unused_must_use))]

mod acts;
mod chats;
pub(crate) mod clip;
pub(crate) mod compose;
mod details;
mod drive;
mod feed;
mod frame;
mod index;
mod keys;
mod list;
pub mod model;
pub(crate) mod queue;
pub(crate) mod send;
mod stage;
pub mod state;
#[cfg_attr(not(windows), path = "../mac/console_sys.rs")]
pub(crate) mod sys;
mod target;
mod tasks;
#[cfg(test)]
mod testkit;
mod tips;
mod view;
mod window;
mod wire;
mod worker;

use std::cell::{Cell, RefCell};
use std::io::BufRead;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use crate::win32::{HWND, RECT};
use chatq_overlay_collect::paths::OverlayPaths;
use serde_json::Value;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{CloseRequestResponse, ComponentHandle, Timer, TimerMode};

use crate::look::Look;
use crate::{brief, kit, open, selflog, ui, vstheme, win32};
use drive::Drive;
use feed::Feed;

/// What `--open` asks of the first start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// brought forward, with the keyboard
    Show,
    /// up without being activated: the panel coming back with its column
    Quiet,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    pub data: PathBuf,
    /// the host's pid, 0 for none: gone, and the console goes
    pub host_pid: u32,
    pub open: Open,
}

/// `--console <data> [--host-pid <pid>] [--open show|quiet]`, the arguments
/// after the exe; None for any other run, and for no folder. A pid that is
/// not a number is none; any other `--open` is `show`.
pub fn args(mut argv: impl Iterator<Item = String>) -> Option<Args> {
    if argv.next().as_deref() != Some("--console") {
        return None;
    }
    let data = argv
        .next()
        .filter(|d| !d.is_empty() && !d.starts_with("--"))?;
    let rest: Vec<String> = argv.collect();
    let after = |flag: &str| {
        rest.windows(2)
            .find(|w| w[0] == flag)
            .map(|w| w[1].as_str())
    };
    Some(Args {
        data: PathBuf::from(data),
        host_pid: after("--host-pid")
            .and_then(|p| p.parse().ok())
            .unwrap_or(0),
        open: if after("--open").is_some_and(|o| o.eq_ignore_ascii_case("quiet")) {
            Open::Quiet
        } else {
            Open::Show
        },
    })
}

/// What the process runs, on the UI thread: the Slint callbacks, the timers
/// and the stdin thread's lines (handed over with
/// `slint::invoke_from_event_loop`) all reach it through [with_shell].
struct Shell {
    ui: view::ConsoleWindow,
    data: PathBuf,
    host_pid: u32,
    /// how the first show comes; a `show` line before the window says so here
    open: Cell<Open>,
    nofront: bool,
    keep_cloak: bool,
    drive: Option<PathBuf>,
    hwnd: Cell<Option<HWND>>,
    /// a show is waiting for Windows' focus to give its first box the keys
    focus_owed: Cell<bool>,
    /// the window has been shown, and not yet gone back
    shown: Cell<bool>,
    feed: RefCell<Feed>,
    /// the files of the data folder's root, as the collector names them
    paths: OverlayPaths,
    /// the chat list, the index, the pick and the To line (list.rs)
    list: RefCell<list::ListState>,
    /// what the buttons keep between clicks: the delete's ask, an open, a
    /// continue waiting (acts.rs)
    acts: RefCell<acts::ActState>,
    /// the queue's jobs and the details of the one picked (queue.rs)
    queue: RefCell<queue::QueueState>,
    /// the step a send or a job button runs (send.rs)
    send: RefCell<send::SendState>,
    /// the new chat's choices, its draft and the folder dialog (compose.rs)
    compose: RefCell<compose::ComposeState>,
    /// the files going with the prompt: pasted, dropped, copied, chips (stage.rs)
    stage: RefCell<stage::StageState>,
    /// CHATQ_CONSOLE_NOSYNC: the index is never synced, as a test of anything
    /// else wants ($script:ChatConsoleNoSync)
    no_sync: bool,
    /// the words of the snapshot's standing now on the status line
    standing: RefCell<Option<(String, &'static str)>>,
    /// the status line holds the standing's words, not an action's
    status_standing: Cell<bool>,
    snapshot_logged: Cell<bool>,
    picked: RefCell<String>,
    why: Cell<Option<&'static str>>,
    timers: RefCell<Vec<Timer>>,
    // ---- the window as the user handles it (window.rs) ----
    /// console-state.json as read, kept whole: the draft and folders stay
    /// as they were when the window's own keys are written back
    state: RefCell<Value>,
    /// the opacity as the window has it now, the panel's setting
    live: Cell<f64>,
    /// where the panel wants the column: overlay-ui.json's `queueAt` as last
    /// read, or the corner it opened at with none (window.rs)
    asked: Cell<Option<[i32; 4]>>,
    /// that file's time when it was last read
    asked_stamp: Cell<Option<SystemTime>>,
    /// the session whose waiting message `chat <id>` asked for, until a read
    /// of the queue begun after it has been drawn (queue.rs `chat_pick`)
    chat_asked: RefCell<Option<String>>,
    /// the job `job <id>` asked for, held as the chat is
    job_asked: RefCell<Option<String>>,
    /// whether Windows is dark, for the theme `system`; the seam's word if set
    sys_dark: Cell<bool>,
    dark_seam: Cell<Option<bool>>,
    /// VS Code's theme, for the theme `vscode` (vstheme.rs)
    vs: Cell<&'static vstheme::VsTheme>,
    /// the look the window is painted in
    painted: Cell<Option<&'static Look>>,
    /// where the controls that come in numbers last said they were, and
    /// the tip each holds (window.rs `Seen`)
    seen: RefCell<window::Seen>,
    hit: Cell<isize>,
    /// the work area and monitor last seen, and the one-second ticks
    screens: Cell<Option<(RECT, RECT)>>,
    ticks: Cell<u32>,
}

/// How a click was answered. Every handler [Shell::act] calls returns one, so
/// one with an early return that tells the user nothing does not compile.
#[must_use]
#[derive(Debug, PartialEq, Eq)]
enum Answered {
    /// words on the status line
    Said,
    /// something in the window changed
    Shown,
    /// work begun whose end speaks
    Begun,
    /// nothing, on purpose, and why
    Quiet(&'static str),
}

thread_local! {
    static SHELL: RefCell<Option<Rc<Shell>>> = const { RefCell::new(None) };
}

/// The foot line: the words, and the marks that say them in their place
/// where the words are a known brief form (brief::foot_mark).
fn put_status(ui: &view::ConsoleWindow, text: &str, tone: &str) {
    let (mark, words, files) = brief::foot_mark(tone, text).unwrap_or_default();
    ui.set_status(text.into());
    ui.set_status_tone(tone.into());
    ui.set_status_mark(mark.into());
    ui.set_status_words(words.into());
    ui.set_status_files(files.into());
}

/// Runs `f` on the shell, if there is one: a line that comes after the end
/// finds none. The borrow is let go first, so `f` may call back in.
fn with_shell(f: impl FnOnce(&Rc<Shell>)) {
    if let Some(s) = SHELL.with(|c| c.borrow().clone()) {
        f(&s);
    }
}

impl Shell {
    fn new(ui: view::ConsoleWindow, args: &Args) -> Shell {
        let now = Instant::now();
        Shell {
            ui,
            data: args.data.clone(),
            host_pid: args.host_pid,
            open: Cell::new(args.open),
            nofront: open::nofront(),
            keep_cloak: std::env::var_os("CHATQ_CLOAK").is_some(),
            drive: std::env::var_os("CHATQ_CONSOLE_DRIVE").map(PathBuf::from),
            focus_owed: Cell::new(false),
            hwnd: Cell::new(None),
            shown: Cell::new(false),
            feed: RefCell::new(Feed::new(&args.data, now)),
            paths: OverlayPaths::from_data(&args.data.to_string_lossy()),
            list: RefCell::new(list::ListState::new()),
            acts: RefCell::new(acts::ActState::new()),
            queue: RefCell::new(queue::QueueState::new()),
            send: RefCell::new(send::SendState::new()),
            compose: RefCell::new(compose::ComposeState::new()),
            stage: RefCell::new(stage::StageState::new()),
            no_sync: std::env::var_os("CHATQ_CONSOLE_NOSYNC").is_some(),
            standing: RefCell::new(None),
            status_standing: Cell::new(false),
            snapshot_logged: Cell::new(false),
            picked: RefCell::new(String::new()),
            why: Cell::new(None),
            timers: RefCell::new(Vec::new()),
            state: RefCell::new(state::read_state(
                std::fs::read_to_string(args.data.join("console-state.json"))
                    .ok()
                    .as_deref(),
            )),
            live: Cell::new(frame::opacity_of(0.0)),
            asked: Cell::new(None),
            asked_stamp: Cell::new(None),
            chat_asked: RefCell::new(None),
            job_asked: RefCell::new(None),
            sys_dark: Cell::new(win32::system_dark()),
            dark_seam: Cell::new(None),
            vs: Cell::new(vstheme::read(&args.data)),
            painted: Cell::new(None),
            seen: RefCell::new(window::Seen::new()),
            hit: Cell::new(0),
            screens: Cell::new(None),
            ticks: Cell::new(0),
        }
    }

    /// The window's callbacks, the timers, and the window made and shown once
    /// Slint has made it.
    fn start(&self) {
        self.ui.window().on_close_requested(|| {
            with_shell(|s| s.close_asked(wire::send_verb));
            CloseRequestResponse::KeepWindowShown
        });
        tips::apply(&self.ui);
        self.wire_window();
        self.wire_list();
        self.wire_acts();
        self.wire_queue();
        self.wire_compose();
        self.wire_stage();
        // the draft the last console kept, before the first snapshot
        self.compose_restore();
        self.typed_restore();
        self.read_feed(false);
        self.queue_read();

        let mut timers = self.timers.borrow_mut();
        let mut every = |ms: u64, f: fn(&Shell)| {
            let t = Timer::default();
            t.start(TimerMode::Repeated, Duration::from_millis(ms), move || {
                with_shell(|s| f(s))
            });
            timers.push(t);
        };
        // overlay.json by its time about once a second (4.1)
        every(1000, |s| s.read_feed(false));
        // the word kept new, under the 30 s the host reads `shown` from
        every(3000, |_| wire::save());
        // what is under way, for the word (4.5): a delete, the index's sync
        every(1000, Shell::under_way_now);
        // the screens looked at, and Windows' theme for `system` (window.rs)
        every(1000, Shell::tick);
        // where the panel wants the column, and a resize that has ended
        every(250, Shell::dock_tick);
        // the index looked at and the list's clocks moved (list.rs)
        every(1000, Shell::list_tick);
        // the queue read again, and a Remove's "sure?" put back (queue.rs)
        every(queue::EVERY_MS, Shell::queue_read);
        every(1000, Shell::queue_tick);
        // a change of the draft written once it is a second old (K32)
        every(250, Shell::draft_tick);
        // a copy that has ended is seen, if its own wake-up was missed (K35)
        every(500, Shell::stage_poll);
        if self.host_pid != 0 {
            every(5000, Shell::watch_host);
        }
        if self.drive.is_some() {
            every(100, Shell::poll_drive);
        }
        drop(timers);

        let ui = self.ui.clone_strong();
        slint::spawn_local(async move {
            let w = ui.window().winit_window().await.expect("winit window");
            let hwnd = win32::hwnd_of(&w);
            with_shell(|s| s.made(hwnd));
        })
        .expect("the console's window is made");
    }

    /// The window exists, hidden: its hook, its place, the first show.
    fn made(&self, hwnd: HWND) {
        self.hwnd.set(Some(hwnd));
        // the search box, or an open form's prompt, takes the keys when Windows
        // gives the window its focus after a show (3.5), not when it is shown: a window not yet in
        // front would have them a moment too early. Only after a show, as
        // Initialize-ChatConsoleContent's Prompt.Focus: coming back to the window
        // by Alt+Tab leaves the keys where the user left them.
        self.ui.window().on_winit_window_event(|_, ev| {
            match ev {
                winit::event::WindowEvent::Focused(true) => {
                    slint::Timer::single_shot(Duration::ZERO, || {
                        with_shell(|s| {
                            if s.focus_owed.replace(false) {
                                s.ui.invoke_focus_show();
                            }
                        });
                    });
                }
                // the box over the list goes when the window is left
                winit::event::WindowEvent::Focused(false) => {
                    slint::Timer::single_shot(Duration::ZERO, || with_shell(|s| s.blur()));
                }
                // a file dropped on the window (K34), one event a file
                winit::event::WindowEvent::DroppedFile(p) => {
                    let p = p.clone();
                    slint::Timer::single_shot(Duration::ZERO, move || {
                        with_shell(|s| s.dropped(p));
                    });
                }
                _ => {}
            }
            EventResult::Propagate
        });
        sys::watch(hwnd);
        sys::make_tool(hwnd);
        // the cloak's paint hook, after the console's own: it is called first
        // and lifts the cloak once that one has counted the frame
        kit::sys::watch(hwnd, self.keep_cloak);
        self.place(hwnd);
        self.screens.set(Some(win32::monitor_of(hwnd)));
        self.look_now();
        // a box asked for before there was a window
        self.need_now();
        let open = self.open.get();
        self.present(hwnd, open == Open::Show);
        selflog::line(&format!(
            "console: window up for --open {}",
            match open {
                Open::Show => "show",
                Open::Quiet => "quiet",
            }
        ));
        // the first frame's figure (the spike's P9), once it has had time
        slint::Timer::single_shot(Duration::from_millis(1500), || {
            let (mb, _, _) = selflog::counts();
            selflog::line(&format!(
                "console: first frame {:.0} ms after spawn, {mb:.1} MB private, {} paints",
                sys::first_paint_ms().unwrap_or(f64::NAN),
                sys::paints()
            ));
        });
    }

    /// Shown, the first time cloaked until a frame is painted (3.6), and with
    /// `front` in front and with the keys: a minimized window restored and the
    /// foreground taken (3.5). Without, it is not activated. The word says it
    /// shows, and which window it is.
    fn present(&self, hwnd: HWND, front: bool) {
        if !self.shown.get() {
            kit::sys::cloak_until_painted(hwnd);
            self.ui.show().expect("the console's window shows");
        }
        if front {
            kit::sys::bring_forward(hwnd, self.nofront);
            // under CHATQ_NOFRONT nothing comes to the front, so no
            // `Focused(true)` comes either: the tests' prompt is given the keys
            // here, as Windows' focus gives them to a real console. A window
            // already in front gets no new `Focused(true)` either.
            if self.nofront || sys::in_front(hwnd) {
                self.focus_owed.set(false);
                self.ui.invoke_focus_show();
            } else {
                self.focus_owed.set(true);
            }
        }
        self.shown.set(true);
        wire::set_window(hwnd.0 as isize);
        wire::set_shown(true);
    }

    /// A line from the host (Invoke-ChatConsoleLine).
    fn line(&self, text: &str) {
        let Some(line) = wire::parse_line(text) else {
            return;
        };
        selflog::line(&format!(
            "console: line {}",
            text.split_whitespace().next().unwrap_or("")
        ));
        // the host has answered what a Continue sent: the next may go
        if matches!(line, wire::Line::Answer { .. } | wire::Line::Say { .. }) {
            self.acts.borrow_mut().heard();
        }
        // the column wanted again: a back still held no longer ends it
        if matches!(line, wire::Line::Show | wire::Line::Quiet) {
            self.back_withdrawn();
        }
        match line {
            wire::Line::Show => match self.hwnd.get() {
                Some(h) => self.present(h, true),
                // the first show is then this one
                None => self.open.set(Open::Show),
            },
            // the window is up from the start: there is nothing to bring
            wire::Line::Quiet => {}
            // held while the folder dialog is up, run once it has closed (4.6)
            wire::Line::Back => self.back_request(),
            wire::Line::Reload => self.read_feed(true),
            wire::Line::Answer { stale } => {
                self.read_feed(true);
                self.queue_read();
                if stale {
                    self.say("the chats changed - here they are now", "warn");
                }
            }
            wire::Line::Say { tone, text } => self.say(&text, tone),
            // picked once the queue has been read again (queue.rs)
            // the later of the two asked is the one picked
            wire::Line::Chat(id) => {
                *self.chat_asked.borrow_mut() = Some(id);
                self.job_asked.take();
                self.queue_read();
            }
            wire::Line::Job(id) => {
                *self.job_asked.borrow_mut() = Some(id);
                self.chat_asked.take();
                self.queue_read();
            }
        }
    }

    /// Alt+F4 and the window's own close: the panel owns whether the column is
    /// up, so it is asked (`console-back`) and the window stays until told
    /// `back`. With the overlay stale, or the verb not sent, there is nobody
    /// to tell it: it ends at once.
    fn close_asked(&self, send: impl FnOnce(&str) -> bool) {
        if self.host_acts_held() || !send("console-back") {
            self.back_request();
        }
    }

    /// The loop ends at the first reason it is given; [main] writes the last
    /// word and the log's last line once it has.
    fn end(&self, why: &'static str) {
        if self.why.get().is_none() {
            self.why.set(Some(why));
            // a dialog still up goes with the console: cancelled, and the
            // draft saved after it (4.6)
            self.dialog_cancel_for_end();
            // the window's size kept as it goes, as
            // Save-ChatConsoleDraft keeps it on every way out; a console
            // that never had a window has nothing to keep
            if self.hwnd.get().is_some() {
                self.save_state();
            }
        }
        if let Err(e) = slint::quit_event_loop() {
            selflog::line(&format!("console: the event loop not asked to end: {e}"));
        }
    }

    fn watch_host(&self) {
        if !sys::process_alive(self.host_pid) {
            selflog::line(&format!("console: its host {} is gone", self.host_pid));
            self.end("host");
        }
    }

    /// overlay.json read when it changed (or when the host has just answered,
    /// `force`), and what it stands as said on the status line (4.2).
    fn read_feed(&self, force: bool) {
        let new = self.feed.borrow_mut().read(force, Instant::now());
        if new {
            if !self.snapshot_logged.replace(true) {
                selflog::line(&format!(
                    "console: first snapshot, {} rows",
                    self.feed.borrow().rows()
                ));
            }
            self.snapshot_taken();
            // what Send will say follows the chat's state and the limits
            self.compose_now();
        }
        let said = self.feed.borrow().standing(ui::epoch_ms()).say();
        if *self.standing.borrow() == said {
            return;
        }
        let was = self.standing.replace(said.clone());
        // one log line a change of kind, not one a second of "N s"
        if was.is_none() != said.is_none()
            || was.as_ref().map(|w| w.1) != said.as_ref().map(|s| s.1)
        {
            selflog::line(&format!(
                "console: snapshot {}",
                said.as_ref().map_or("fresh", |s| s.0.as_str())
            ));
        }
        match said {
            Some((text, tone)) => {
                self.set_status(&text, tone);
                self.status_standing.set(true);
            }
            None => {
                if self.status_standing.replace(false) {
                    self.set_status("", "dim");
                }
            }
        }
    }

    /// Whether the acts that go to the host are held off (4.2): the snapshot
    /// is stale. `config` asks it now; the rows still to come (`ask-leave`,
    /// `opened`, `continue`) ask this first too.
    fn host_acts_held(&self) -> bool {
        self.feed.borrow().standing(ui::epoch_ms()).host_acts_held()
    }

    fn set_status(&self, text: &str, tone: &str) {
        put_status(&self.ui, text, tone);
    }

    /// [Shell::say] as a click's whole answer.
    fn answer(&self, text: &str, tone: &str) -> Answered {
        self.say(text, tone);
        Answered::Said
    }

    /// Where an [Answered] ends up: a deliberate silence in the log.
    fn answered(&self, what: &str, a: Answered) {
        if let Answered::Quiet(why) = a {
            selflog::line(&format!("console: {what}: nothing said - {why}"));
        }
    }

    /// What the last action did, on the status line, in a tone of the
    /// palette: dim, warn or error (`Set-ChatConsoleStatus`).
    fn say(&self, text: &str, tone: &str) {
        self.status_standing.set(false);
        self.set_status(text, tone);
        selflog::line(&format!("console: said ({tone}) {text}"));
    }

    fn poll_drive(&self) {
        let Some(path) = &self.drive else { return };
        let Some(lines) = kit::drive::take(path) else {
            return;
        };
        for line in &lines {
            selflog::line(&format!(
                "console drive: {}",
                line.split(' ').next().unwrap_or("")
            ));
            match drive::parse(line) {
                Ok(d) => self.drive(d),
                Err(e) => selflog::line(&format!("console drive: {e}")),
            }
        }
        wire::save();
    }

    fn drive(&self, d: Drive) {
        match d {
            Drive::Set { field, text } => match field.as_str() {
                "search" => {
                    self.ui.set_search(text.into());
                    // a set does not call `edited`, as a key typed does
                    self.search_now();
                }
                // a set does not call `edited`, so each box's own follow-up is
                // done here: the draft is dirty, the preview reads the box
                "prompt" => {
                    self.ui.set_prompt(text.into());
                    self.draft_changed();
                }
                "folder" => {
                    self.ui.set_folder(text.into());
                    self.folder_edited();
                }
                "name" => {
                    self.ui.set_chat_name(text.into());
                    self.draft_changed();
                }
                "when" => {
                    self.ui.set_when(text.into());
                    self.when_edited();
                }
                // the box's text over the job picked (K47)
                "edit" => {
                    self.ui.set_edit_text(text.into());
                    self.draft_changed();
                }
                other => selflog::line(&format!("console drive: set {other}: no such box")),
            },
            // the folder dialog is up (K52): the window takes no input
            Drive::Click(id) if self.dialog_up() => {
                selflog::line(&format!(
                    "console drive: click {id}: the folder dialog is up"
                ));
            }
            Drive::Key(_) | Drive::Type(_) | Drive::Focus(_) if self.dialog_up() => {
                selflog::line("console drive: key: the folder dialog is up");
            }
            Drive::Click(id) => self.ui.invoke_press(id.into()),
            Drive::Key(p) => kit::drive::press(self.ui.window(), p.keys()),
            Drive::Type(text) => kit::drive::type_text(self.ui.window(), &text),
            Drive::Focus(b) => self.focus_box(&b),
            Drive::Pick(key) => {
                selflog::line(&format!("console drive: pick {key}"));
                self.answered("pick", self.pick(&key));
            }
            Drive::Send(json) => self.send_drive(&json),
            Drive::Panic => panic!("drive: panic"),
            Drive::Drop(p) => self.dropped(PathBuf::from(p)),
            Drive::Clip(word) => self.clip_drive(&word),
            Drive::Dialog(word) => self.dialog_drive(&word),
            Drive::Text(id) => self.write_text(&id),
            Drive::Pointer { kind, x, y } => self.pointer(kind, x, y),
            Drive::DoubleClick { x, y } => self.double_click(x, y),
            Drive::Hit { x, y } => self.hit(x, y),
            // only the seam: `system` finds it on its next read, as it
            // would find a change of Windows' own
            Drive::Dark(d) => self.dark_seam.set(d),
        }
    }

    /// The keys given to a box, as `focus <box>` names it (view.rs `focus-at`
    /// stops 0, 1, 2, 4 and 5; the name box has a function of its own).
    fn focus_box(&self, b: &str) {
        match b {
            "prompt" => self.ui.invoke_focus_at(0),
            "folder" => self.ui.invoke_focus_at(1),
            "when" => self.ui.invoke_focus_at(2),
            "edit" => self.ui.invoke_focus_at(4),
            "search" => self.ui.invoke_focus_at(5),
            "name" => self.ui.invoke_focus_name(),
            other => selflog::line(&format!("console drive: focus {other}: no such box")),
        }
    }

    /// The element `id`'s text, as `text <id>` writes it.
    fn text_of(&self, id: &str) -> Option<String> {
        let ui = &self.ui;
        Some(match id {
            "status" => ui.get_status().into(),
            "status-tone" => ui.get_status_tone().into(),
            "title" => "Queue view".into(),
            "counts" => ui.get_counts_text().into(),
            "chats" => ui.get_chats_note().into(),
            "queue" => ui.get_queue_note().into(),
            "sheet" => if ui.get_is_new() {
                "form"
            } else if ui.get_sheet_shown() {
                "details"
            } else {
                ""
            }
            .into(),
            "search" => ui.get_search().into(),
            "prompt" => ui.get_prompt().into(),
            "folder" => ui.get_folder().into(),
            "when" => ui.get_when().into(),
            "picked" => self.picked.borrow().clone(),
            "list" => self.list_text(),
            "index" => self.index_text(),
            "prompt-focus" => ui.get_prompt_focused().to_string(),
            // the Tab ring's stop that has the keys (view.rs `stop-names`),
            // "" for none; the lists' cursors; where each list is scrolled
            // to and how tall its view is
            "focus" => ui.get_stop().into(),
            "cursor" => self.list.borrow().cursor.clone(),
            "chats-view" => format!(
                "{} {} {}",
                ui.get_chats_y(),
                ui.get_chats_h(),
                ui.get_chats_vh()
            ),
            "queue-view" => format!("{} {}", ui.get_queue_y(), ui.get_queue_h()),
            // each tooltip of the window's own as Slint holds it (tips.rs)
            "tips" => tips::TABLE
                .iter()
                .map(|(id, _)| format!("{id}\t{}", tips::held(ui, id).unwrap_or_default()))
                .collect::<Vec<_>>()
                .join("\n"),
            "shown" => self.shown.get().to_string(),
            "acts" => if self.host_acts_held() {
                "held"
            } else {
                "open"
            }
            .into(),
            "rows" => self.feed.borrow().rows().to_string(),
            "paints" => sys::paints().to_string(),
            _ => {
                return self
                    .compose_text(id)
                    .or_else(|| self.acts_text(id))
                    .or_else(|| self.queue_text(id))
                    .or_else(|| self.send_text(id))
                    .or_else(|| self.stage_text(id))
                    .or_else(|| self.window_text(id));
            }
        })
    }

    fn write_text(&self, id: &str) {
        let name_ok = kit::drive::name_ok(id, &[]);
        let Some(text) = name_ok.then(|| self.text_of(id)).flatten() else {
            selflog::line(&format!("console drive: text {id}: no such element"));
            return;
        };
        if let Err(e) = kit::drive::write_text(&self.data, id, &text) {
            selflog::line(&format!("console drive: text {id}: not written: {e}"));
        }
    }
}

/// The console's process: `Args` as `--console` gave them; the exit code.
pub fn main(args: Args) -> i32 {
    let pid = std::process::id();
    // never longer than its host lives, so no run time of its own: the
    // panel's 100 years keep selflog's watchdog out of reach
    selflog::start(
        args.data.join("logs").join("overlay-console.log"),
        &format!(
            "console --host-pid {} --open {:?}",
            args.host_pid, args.open
        ),
        100 * 365 * 86_400,
        Duration::from_secs(60),
    );
    let lock = match wire::lock(&args.data) {
        Ok(l) => l,
        Err(_) => {
            selflog::line(&format!("console {pid} found one already running"));
            selflog::line(&format!("console {pid} stopped (running)"));
            return 0;
        }
    };
    wire::begin(&args.data, pid, lock);
    set_panic_hook();
    selflog::line(&format!(
        "console {pid} started ({}) for overlay {}",
        env!("CARGO_PKG_VERSION"),
        args.host_pid
    ));

    // The panel's column: not activated by its own show (a `show` asks for the
    // front itself, [Shell::present]), off the taskbar, and a drop target
    // (winit's OleInitialize and RegisterDragDrop, for this process only).
    // Topmost is the window's own `always-on-top` (view.rs).
    win32::backend()
        .with_winit_window_attributes_hook(move |attrs| {
            win32::window_attributes(attrs.with_active(false), true, false)
        })
        .select()
        .expect("winit backend with the software renderer");
    // after the backend is chosen: its fonts make Slint's own one first
    crate::han_fallbacks();

    let ui = view::ConsoleWindow::new().expect("the console's window");
    let shell = Rc::new(Shell::new(ui, &args));
    SHELL.with(|c| *c.borrow_mut() = Some(shell.clone()));
    shell.start();
    spawn_stdin();

    slint::run_event_loop_until_quit().expect("the console's event loop");
    // these two place a crash on the way out (app.rs, run)
    selflog::line("console: event loop returned");
    // the window's size was kept in Shell::end, before it went
    let why = shell.why.get().unwrap_or("back");
    SHELL.with(|c| c.borrow_mut().take());
    drop(shell);
    selflog::line("console: app dropped");
    wire::stop(why);
    0
}

/// A panic on any thread ends the console, its last word and its line
/// written: `failed`, and exit 1 for a host to see. Not an open's: the hook
/// runs before the unwind, so ending here would kill the console before
/// open_native::run's catch turns it into a fallback or its end. Nor a
/// one-shot job's ([worker::run]), for the same reason.
pub(crate) fn set_panic_hook() {
    let logged = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        logged(info);
        if crate::open_native::caught() || worker::caught() {
            return;
        }
        wire::stop("failed");
        std::process::exit(1);
    }));
}

/// The host's lines on stdin, read on a thread and handed to the UI thread;
/// the end of stdin is `eof`. A line that is not UTF-8 is read as lossy text:
/// it is no verb, so nothing.
fn spawn_stdin() {
    // raw-thread: lives as long as the console and has no end to tell; a panic
    // on it ends the console, as it should
    std::thread::Builder::new()
        .name("console-stdin".into())
        .spawn(|| {
            let stdin = std::io::stdin();
            for line in stdin.lock().split(b'\n') {
                let Ok(line) = line else { break };
                let text = String::from_utf8_lossy(&line).into_owned();
                if let Err(e) = slint::invoke_from_event_loop(move || with_shell(|s| s.line(&text)))
                {
                    selflog::line(&format!("console: a line not delivered: {e}"));
                }
            }
            if let Err(e) = slint::invoke_from_event_loop(|| with_shell(|s| s.end("eof"))) {
                selflog::line(&format!("console: eof not delivered: {e}"));
            }
        })
        .expect("the console's stdin thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The drive file is taken, its lines run in order (a set, the keys and
    /// typed text through Slint's own events) and the readback written.
    #[test]
    fn the_drive_file_is_run_and_its_readback_written() {
        let dir = crate::scratch::scratch("console", "drive-run");
        let args = Args {
            data: dir.join("data"),
            host_pid: 0,
            open: Open::Show,
        };
        let (ui, win) = crate::scene::golden::component(|| view::ConsoleWindow::new().unwrap());
        win.set_size(slint::PhysicalSize::new(544, 680));
        ui.show().unwrap();
        win.dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
        win.draw_if_needed(|_| {});
        let mut shell = Shell::new(ui, &args);
        let file = dir.join("drive.txt");
        shell.drive = Some(file.clone());
        std::fs::write(
            &file,
            "\u{feff}set search ab\r\nfocus search\r\n\r\nkey end\r\ntype cd\r\n\
             key backspace\r\ntext search\r\ntext a:b\r\n",
        )
        .unwrap();
        shell.poll_drive();
        assert!(!file.exists(), "read once");
        let out = args.data.join("drive-text");
        assert_eq!(
            std::fs::read_to_string(out.join("search.txt")).unwrap(),
            "abc"
        );
        assert_eq!(std::fs::read_dir(out).unwrap().count(), 1);
        shell.ui.hide().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn args_of(a: &[&str]) -> Option<Args> {
        args(a.iter().map(|s| s.to_string()))
    }

    /// Alt+F4 asks the panel and keeps the window; with nobody to ask - the
    /// overlay stale, or the verb not sent - it ends.
    #[test]
    fn a_close_asks_for_back_and_ends_only_with_nobody_to_ask() {
        let dir = crate::scratch::scratch("console", "close-asked");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let args = Args {
            data: data.clone(),
            host_pid: 0,
            open: Open::Quiet,
        };
        let shell = || {
            let (ui, _win) =
                crate::scene::golden::component(|| view::ConsoleWindow::new().unwrap());
            Shell::new(ui, &args)
        };
        let mut sent = Vec::new();
        let s = shell();
        s.close_asked(|v| {
            sent.push(v.to_string());
            true
        });
        assert_eq!(sent, ["console-back"]);
        assert_eq!(s.why.get(), None, "it stays until told back");
        s.line("back");
        assert_eq!(s.why.get(), Some("back"));
        let s = shell();
        s.close_asked(|_| false);
        assert_eq!(s.why.get(), Some("back"), "the verb did not go");
        std::fs::write(
            data.join("overlay.json"),
            r#"{"schema":1,"at":1000,"header":{},"rows":[],"events":[]}"#,
        )
        .unwrap();
        let s = shell();
        s.read_feed(true);
        s.close_asked(|_| panic!("a stale overlay is not asked"));
        assert_eq!(s.why.get(), Some("back"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `job <id>` and `chat <id>` are each held for the next read of the
    /// queue, and the later one is what is picked.
    #[test]
    fn a_job_asked_for_is_held_and_the_later_ask_wins() {
        let dir = crate::scratch::scratch("console", "job-asked");
        let args = Args {
            data: dir.join("data"),
            host_pid: 0,
            open: Open::Quiet,
        };
        let (ui, _win) = crate::scene::golden::component(|| view::ConsoleWindow::new().unwrap());
        let shell = Shell::new(ui, &args);
        shell.line("chat abc");
        shell.line("job j2");
        assert_eq!(shell.job_asked.borrow().as_deref(), Some("j2"));
        assert!(shell.chat_asked.borrow().is_none());
        shell.line("chat abc");
        assert!(shell.job_asked.borrow().is_none());
        assert_eq!(shell.chat_asked.borrow().as_deref(), Some("abc"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `back` held for the folder dialog is withdrawn by a `show` or a
    /// `quiet` that comes before the dialog closes: the console stays.
    #[test]
    fn a_held_back_is_withdrawn_by_a_later_show_or_quiet() {
        let dir = crate::scratch::scratch("console", "back-withdrawn");
        let args = Args {
            data: dir.join("data"),
            host_pid: 0,
            open: Open::Quiet,
        };
        for line in ["show", "quiet"] {
            let (ui, _win) =
                crate::scene::golden::component(|| view::ConsoleWindow::new().unwrap());
            let shell = Shell::new(ui, &args);
            shell.compose.borrow_mut().dialog = Some(compose::Dialog { held: true });
            shell.line("back");
            assert_eq!(shell.compose.borrow().waiting.len(), 1, "held");
            shell.line(line);
            assert!(shell.compose.borrow().waiting.is_empty(), "{line}");
            assert_eq!(shell.ui.get_status(), "");
            shell.dialog_done(Ok(None));
            assert_eq!(shell.why.get(), None, "{line}: it stays");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The host's `show` may come before the window does: the first show is
    /// then with the keyboard.
    #[test]
    fn a_show_before_the_window_is_the_first_show() {
        let dir = crate::scratch::scratch("console", "early-show");
        let args = Args {
            data: dir.join("data"),
            host_pid: 0,
            open: Open::Quiet,
        };
        let (ui, _win) = crate::scene::golden::component(|| view::ConsoleWindow::new().unwrap());
        let shell = Shell::new(ui, &args);
        shell.line("quiet");
        assert_eq!(shell.open.get(), Open::Quiet);
        shell.line("show");
        assert_eq!(shell.open.get(), Open::Show);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_console_takes_its_folder_its_hosts_pid_and_how_it_opens() {
        assert_eq!(
            args_of(&[
                "--console",
                r"C:\t\data",
                "--host-pid",
                "4101",
                "--open",
                "quiet"
            ]),
            Some(Args {
                data: PathBuf::from(r"C:\t\data"),
                host_pid: 4101,
                open: Open::Quiet
            })
        );
        // the flags may come in either order, and are optional
        assert_eq!(
            args_of(&["--console", "d", "--open", "show", "--host-pid", "7"]),
            Some(Args {
                data: PathBuf::from("d"),
                host_pid: 7,
                open: Open::Show
            })
        );
        let bare = args_of(&["--console", "d"]).unwrap();
        assert_eq!((bare.host_pid, bare.open), (0, Open::Show));
        let odd = args_of(&["--console", "d", "--host-pid", "x", "--open", "other"]).unwrap();
        assert_eq!((odd.host_pid, odd.open), (0, Open::Show));
        assert_eq!(args_of(&["--console", "QUIET"]).unwrap().open, Open::Show);
        assert_eq!(
            args_of(&["--console", "d", "--open", "QUIET"])
                .unwrap()
                .open,
            Open::Quiet
        );
    }

    #[test]
    fn any_other_run_is_not_the_console_and_no_folder_is_none() {
        assert_eq!(args_of(&["--host", "d"]), None);
        assert_eq!(args_of(&[r"C:\t\data", "--since", "5"]), None);
        assert_eq!(args_of(&["--console"]), None);
        assert_eq!(args_of(&["--console", ""]), None);
        assert_eq!(args_of(&["--console", "--host-pid", "5"]), None);
        assert_eq!(args_of(&[]), None);
    }
}
