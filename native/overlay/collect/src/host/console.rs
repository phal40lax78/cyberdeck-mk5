//! The host's console, the queue beside the panel, in a process of its own:
//! this exe started with `--console <data> --host-pid <pid> --open
//! show|quiet` (docs/console-slint-spec.md 3.2) as the panel asks
//! (`queue-show`, `queue-quiet`), its stdin a pipe the host holds - or,
//! running, told on that stdin: `show`, `quiet`, `back`, `reload`, `chat
//! <session id>`, `job <id>`, `answer`, `say`. Before each show told, and after each
//! start as `show`, let bring its window forward (AllowSetForegroundWindow
//! for its pid alone; never under CHATQ_NOFRONT, never for `quiet`). Each
//! pass its word read back ([Console::update]): console-ui.json, only its own
//! process's - its news taken as the host's, once each by id, kept 15
//! minutes; whether it shows and its window, on a word under 30 s old (the
//! snapshot's `ui.console` and `ui.consoleWin`); whether something is under
//! way there, on a word under 10 s old, or while it starts, 20 s at most.
//! One that has gone is let go. It is started again if a show sent it was
//! never seen, or if it was asked for after its `back`; else it is said gone,
//! for the panel to close its column - unless it was told `back`, which is
//! its end as asked.
//! Told to go ([Console::stop]): its stdin closed, 3 s, then ended.
//!
//! The process has a console of its own that no window shows
//! (CREATE_NO_WINDOW).
//!
//! The console is [Exe] alone (the WPF one, a Windows PowerShell
//! process on the loader, and `CHATQ_CONSOLE`, which chose between them, are
//! gone). One that ends with a non-zero code before its first word is started
//! once more; a second end in a row is said, in overlay.log and as a balloon
//! ([ConsoleSpawn::ended_early], [Console::update],
//! docs/console-slint-spec.md 3.3), and the console is not started again
//! until it is asked for. There is no fallback.
//!
//! `phone` here too: the phone alerts pages of the native Settings window of
//! this exe (`--settings phone --root <root>`, docs/settings-window-spec.md
//! 3.7); a failure to start it, or its exit [SETTINGS_NO_WINDOW], is said in
//! data/logs/setup.log. There is no other phone window.

use super::HostLog;
use super::events::{Balloon, Events};
use super::life;
use crate::paths::OverlayPaths;
use crate::types::CiMap;
use crate::words::{ps_int64, text};
use chatq_core::fsx;
use chatq_core::json::{get, truthy};
use chatq_core::launch::{encode_command, join_path, ps_quote};
use chatq_core::provider::PROVIDERS;
use chatq_core::time::Flavour;
use serde_json::Value;
use std::io;
use std::path::Path;
use std::time::Duration;

/// Stop-ChatConsoleProcess's wait.
pub const STOP_WAIT: Duration = Duration::from_secs(3);
/// A console with no word yet is under way this long after its start.
pub const STARTING_MS: i64 = 20_000;
/// It shows only on a word under this old.
pub const SHOWN_MS: i64 = 30_000;
/// One told `back`, then asked for, that shows this long after stays.
const STAYED_MS: i64 = 5000;
/// Its news' ids, and its request's, are kept this long.
pub const SEEN_MS: i64 = 15 * 60_000;
/// What the launches carry from this process's environment, when set: the
/// providers' home variables, then their CLI ones (as overlay.ps1 lists them).
pub fn env_names() -> impl Iterator<Item = &'static str> {
    let homes = PROVIDERS.iter().filter_map(|p| p.home_env);
    let exes = PROVIDERS.iter().filter_map(|p| p.exe_env);
    homes.chain(exes).chain(["CHATQ_GH"])
}

/// The console's process.
pub trait ConsoleChild {
    fn pid(&self) -> u32;
    /// Its exit code once it has ended, without waiting.
    fn exited(&mut self) -> Option<i32>;
    /// One line on its stdin, flushed: false when it would not take it.
    fn line(&mut self, text: &str) -> bool;
    /// Told to go, its stdin closed; ended once `wait` is up.
    fn stop(&mut self, wait: Duration);
}

/// What starts the console and lets it come forward: [Exe], or a test's
/// stand-in.
pub trait ConsoleSpawn {
    /// A console asked for as `open` (`show` or `quiet`).
    fn spawn(&self, open: &str) -> io::Result<Box<dyn ConsoleChild>>;
    /// AllowSetForegroundWindow for `pid`: whether Windows took it, None
    /// where it is not asked (CHATQ_NOFRONT, off Windows) - nothing said.
    fn grant(&self, pid: u32) -> Option<bool>;
    /// The console just spawned ended with a non-zero code before it said
    /// anything, and so did the start before it ([Console::update]). The
    /// words to say, in overlay.log and as a balloon; none by default (a
    /// test's stand-in says what it is given).
    fn ended_early(&self) -> Option<String> {
        None
    }
}

/// A request the console's answer made: the watcher it asked for
/// (`$H.AskRequest`), for the reset ask's follow-up to take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub alive: bool,
    pub spawned: bool,
    /// when it was taken, epoch ms
    pub at_ms: i64,
}

/// A pass's look at the console: whether it shows and its window, whether
/// something is under way there, and whether its process went untold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub shown: bool,
    pub under_way: bool,
    /// its window's handle while it shows, else 0
    pub win: i64,
    /// its process ended without being told `back`, and none is started in
    /// its place
    pub gone: bool,
}

/// The console and what the host keeps of it (`$H.Con*`).
pub struct Console<'a> {
    spawn: &'a dyn ConsoleSpawn,
    proc: Option<Box<dyn ConsoleChild>>,
    /// `$H.ConAt`: its last start, epoch ms
    at_ms: Option<i64>,
    /// `$H.ConWant`: a show or quiet told it and not yet seen shown, and when
    want: Option<(String, i64)>,
    /// `$H.ConUi`: its last word, its own process's
    ui: Option<Value>,
    /// `$H.ConSeen`: its news' ids and its requests' keys, and their `at`
    seen: CiMap<i64>,
    /// the last `open` it was asked for, for an early end's second start;
    /// empty once told back, which is not started again
    open: String,
    /// this process was told `back`, so it is on its way out: its end is as
    /// asked, and an ask since then is owed a new one
    backed: bool,
    /// when this process was last told a show or a quiet
    asked_ms: i64,
    /// the chat a `queue-show` named and when, until seen shown: a console
    /// started in this one's place is told it again
    chat: Option<(String, i64)>,
    /// an early end has been started again, and no word since: the next
    /// early end is said and not started again (a console that cannot start
    /// is not asked forever)
    early_retried: bool,
    /// `$H.AskRequest`, as the console's word sets it
    pub request: Option<Request>,
}

impl<'a> Console<'a> {
    pub fn new(spawn: &'a dyn ConsoleSpawn) -> Console<'a> {
        Console {
            spawn,
            proc: None,
            at_ms: None,
            want: None,
            ui: None,
            seen: CiMap::new(),
            open: String::new(),
            backed: false,
            asked_ms: 0,
            chat: None,
            early_retried: false,
            request: None,
        }
    }

    /// Whether a console process is held.
    pub fn running(&self) -> bool {
        self.proc.is_some()
    }

    /// One running told `open` (`show`, `quiet`), let come forward first
    /// for a show, a show owed until it says it shows; else - none, or one
    /// that would not take it, let go - one started, likewise. True once
    /// told or started; one that will not start is said.
    pub(super) fn start(&mut self, open: &str, now_ms: i64, log: &mut HostLog) -> bool {
        // a start the host asks for owes nothing to an early end before it
        self.early_retried = false;
        self.launch(open, now_ms, log)
    }

    /// The column shut: one running told `back`, nothing owed it any more,
    /// not started again should it end before its first word, and its end no
    /// news to the panel, which keeps the column open over a fold or a hide.
    pub(super) fn hide(&mut self) {
        self.want = None;
        self.chat = None;
        self.open.clear();
        self.backed = true;
        self.send("back");
    }

    /// The chat whose first waiting message the column picks, told and kept;
    /// `job:<id>` for the very job (a permission asked for, app/permits.rs).
    pub(super) fn pick(&mut self, chat: &str, now_ms: i64) {
        self.send(&pick_line(chat));
        self.chat = Some((chat.to_string(), now_ms));
    }

    /// [Console::start], and what [Console::update] starts again.
    fn launch(&mut self, open: &str, now_ms: i64, log: &mut HostLog) -> bool {
        if let Some(p) = self.proc.as_mut() {
            if p.exited().is_none() {
                let pid = p.pid();
                if open != "quiet" {
                    self.grant(pid, log);
                }
                if self.send(open) {
                    self.open = open.to_string();
                    self.asked_ms = now_ms;
                    self.want = Some((open.to_string(), now_ms));
                    return true;
                }
            }
            self.stop();
        }
        let c = match self.spawn.spawn(open) {
            Ok(c) => c,
            Err(e) => {
                log.line(&format!("console: its process did not start: {e}"));
                return false;
            }
        };
        let pid = c.pid();
        self.proc = Some(c);
        self.backed = false;
        self.at_ms = Some(now_ms);
        self.open = open.to_string();
        self.ui = None;
        self.want = None;
        if open != "quiet" {
            self.grant(pid, log);
        }
        log.quiet(&format!("console: started {pid} ({open})"));
        true
    }

    /// One line on its stdin: false when none runs,
    /// it has ended, or it would not take the line.
    pub fn send(&mut self, line: &str) -> bool {
        let Some(p) = self.proc.as_mut() else {
            return false;
        };
        p.exited().is_none() && p.line(line)
    }

    /// Told to go, if one runs.
    pub fn stop(&mut self) {
        if let Some(mut p) = self.proc.take() {
            p.stop(STOP_WAIT);
        }
        self.ui = None;
        self.want = None;
    }

    /// Its front granted: said either way,
    /// but where it is not asked.
    fn grant(&self, pid: u32, log: &mut HostLog) {
        if let Some(ok) = self.spawn.grant(pid) {
            let ok = if ok { "True" } else { "False" };
            log.quiet(&format!("console: front granted {pid} {ok}"));
        }
    }

    /// Each pass at
    /// `now_ms`: `path`'s word (console-ui.json) read as `fl` reads it.
    /// An `at` whose `[int64]` cast throws is passed over.
    pub(super) fn update(
        &mut self,
        now_ms: i64,
        path: &Path,
        fl: Flavour,
        events: &mut Events,
        log: &mut HostLog,
    ) -> Seen {
        let Some(pid) = self.proc.as_ref().map(|p| p.pid()) else {
            return Seen::default();
        };
        // what it sent is kept there 10 minutes, the watcher its answer
        // asked for as long as it runs: what is older than the 15 minutes
        // its ids are kept here is never taken, so nothing is taken again
        // once its id is let go
        let cut = now_ms - SEEN_MS;
        self.seen.retain(|_, at| *at >= cut);
        let ui = fsx::read_json(path, fl)
            .filter(|u| ps_int64(get(Some(u), "pid")) == Some(i64::from(pid)));
        if let Some(ui) = ui {
            let items: Vec<&Value> = match get(Some(&ui), "events") {
                Some(Value::Array(a)) => a.iter().collect(),
                None | Some(Value::Null) => Vec::new(),
                Some(v) => vec![v],
            };
            for e in items {
                let id = text(get(Some(e), "id"));
                let at = ps_int64(Some(get(Some(e), "at").unwrap_or(&Value::Null)));
                let Some(at) = at.filter(|a| *a >= cut) else {
                    continue;
                };
                if id.is_empty() || self.seen.contains_key(&id) {
                    continue;
                }
                self.seen.insert(id, at);
                let data: Vec<(String, Value)> = e
                    .as_object()
                    .map(|o| {
                        o.iter()
                            .filter(|(k, _)| {
                                !["id", "at", "kind"]
                                    .iter()
                                    .any(|n| k.eq_ignore_ascii_case(n))
                            })
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                let kind = text(get(Some(e), "kind"));
                events.news(&kind, data, now_ms, &mut |l| log.quiet(&l));
            }
            if let Some(rq) = get(Some(&ui), "request").filter(|r| truthy(Some(r))) {
                let at = ps_int64(Some(get(Some(rq), "at").unwrap_or(&Value::Null)));
                if let Some(at) = at.filter(|a| *a >= cut) {
                    let key = format!("request {at}");
                    if !self.seen.contains_key(&key) {
                        self.seen.insert(key, at);
                        self.request = Some(Request {
                            alive: truthy(get(Some(rq), "alive")),
                            spawned: truthy(get(Some(rq), "spawned")),
                            at_ms: now_ms,
                        });
                    }
                }
            }
            let ui_at = ps_int64(Some(get(Some(&ui), "at").unwrap_or(&Value::Null)));
            let up = truthy(get(Some(&ui), "shown"));
            let seen = |sent: &Option<(String, i64)>| matches!((sent, ui_at), (Some((_, t)), Some(at)) if up && at >= *t);
            if seen(&self.want) {
                self.want = None;
            }
            // shown still this long after the ask, it took its `back` back
            if self.backed
                && !self.open.is_empty()
                && up
                && ui_at.is_some_and(|at| at >= self.asked_ms + STAYED_MS)
            {
                self.backed = false;
            }
            // one on its way out has not kept the pick: the next is told
            if seen(&self.chat) && !self.backed {
                self.chat = None;
            }
            self.ui = Some(ui);
            self.early_retried = false;
        }
        if let Some(code) = self.proc.as_mut().and_then(|p| p.exited()) {
            // an end with a non-zero code before it said anything: it did
            // not start (a code of 0 is a second console's `running`, or
            // its stdin ended)
            // told `back` and not asked for since: the end the panel asked for
            let told = self.backed && self.open.is_empty();
            let early = code != 0 && self.ui.is_none() && !told;
            let want = self.want.take();
            let kept = self.open.clone();
            let backed = self.backed;
            log.quiet(&format!("console: {pid} ended ({code})"));
            self.stop();
            let mut again = want.map(|(open, _)| open);
            // asked for while on its way out, seen shown or not
            if backed && !kept.is_empty() {
                again.get_or_insert_with(|| kept.clone());
            }
            if early {
                log.line(&format!(
                    "console: {pid} ended ({code}) before its first word"
                ));
                // once: a show owed or the kept open, started again; a
                // second early end in a row leaves it, said
                if std::mem::replace(&mut self.early_retried, true) {
                    again = None;
                    if let Some(said) = self.spawn.ended_early() {
                        log.line(&format!("console: {said}"));
                        let mut b = Balloon::new(said);
                        b.icon = "Warning".into();
                        events.balloon(&b, now_ms, &mut |l| log.quiet(&l));
                    }
                } else if !kept.is_empty() {
                    again.get_or_insert(kept);
                }
            }
            if let Some(open) = again
                && self.launch(&open, now_ms, log)
                && let Some((chat, _)) = self.chat.clone()
            {
                self.send(&pick_line(&chat));
            }
            if self.proc.is_none() {
                self.chat = None;
            }
            return Seen {
                under_way: self.proc.is_some(),
                gone: self.proc.is_none() && !told,
                ..Seen::default()
            };
        }
        let u = self.ui.as_ref();
        let under_way = match u {
            Some(_) => life::under_way(u, now_ms),
            None => self.at_ms.is_some_and(|a| now_ms - a < STARTING_MS),
        };
        // shown only on a word under 30 s old: its 3 s timer keeps it new
        // through its own loops, so one older is a console that hangs, and
        // the panel stops drawing its column as open
        let age = u
            .and_then(|u| get(Some(u), "at"))
            .filter(|a| truthy(Some(a)))
            .and_then(|a| ps_int64(Some(a)))
            .map_or(i64::MAX, |a| now_ms.saturating_sub(a));
        let shown =
            u.is_some_and(|u| truthy(get(Some(u), "shown"))) && (-2000..SHOWN_MS).contains(&age);
        let win = u
            .filter(|_| shown)
            .and_then(|u| ps_int64(get(Some(u), "hwnd")));
        Seen {
            shown,
            under_way,
            win: win.unwrap_or(0),
            gone: false,
        }
    }
}

/// The stdin line that has the console pick what `queue-show` named: a chat's
/// session id, or `job:<id>` for one job.
fn pick_line(what: &str) -> String {
    match what.strip_prefix("job:") {
        Some(id) => format!("job {id}"),
        None => format!("chat {what}"),
    }
}

/// `$env:<name>='<value>'; ` for each of [env_names] `env` gives, empty or none
/// left out. The check host's ([Start-ChatOverlayCheckHost](src/overlay-host.ps1)
/// in [check](super::check)); the console is this exe and takes the
/// environment as it stands.
pub(super) fn env_lines(env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut pre = String::new();
    for n in env_names() {
        if let Some(v) = env(n).filter(|v| !v.is_empty()) {
            pre.push_str(&format!("$env:{n}={}; ", ps_quote(&v)));
        }
    }
    pre
}

/// Windows PowerShell's arguments after the exe ([life::powershell_exe]) for
/// `cmd`, the check host's.
pub fn console_args(cmd: &str) -> Vec<String> {
    ["-NoProfile", "-NonInteractive", "-STA", "-EncodedCommand"]
        .iter()
        .map(|s| s.to_string())
        .chain([encode_command(cmd)])
        .collect()
}

/// What starts the phone dialog's process on its command: the OS, or a
/// test's stand-in.
pub type Phone = Box<dyn Fn(&OverlayPaths, Flavour) -> io::Result<()>>;

/// The `phone` verb: nothing off Windows; a loader that is not there, or a
/// process that will not start, said in setup.log.
pub fn phone(paths: &OverlayPaths, fl: Flavour, windows: bool, start: &Phone) {
    if !windows {
        return;
    }
    let why = if !paths.script().exists() {
        Some(
            "cannot open phone setup: this process does not know where Chat-Session-Agent-Mk5.ps1 is"
                .to_string(),
        )
    } else {
        start(paths, fl)
            .err()
            .map(|e| format!("cannot open phone setup: {e}"))
    };
    if let Some(why) = why {
        window_log(&paths.core.logs, &why);
    }
}

/// One line in `logs`' setup.log, in the shape the Settings window writes its
/// starts and refusals ([settings::main](native/overlay/src/settings/mod.rs)).
fn window_log(logs: &str, what: &str) {
    let p = join_path(logs, "setup.log", '\\');
    let _ = std::fs::create_dir_all(logs);
    let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let _ = fsx::append(
        Path::new(&p),
        &format!("{at}\twindow\t{what}\tin-process\t0.0s\n"),
    );
}

/// CHATQ_NOFRONT set: no grant, as every test run sets it.
fn nofront() -> bool {
    std::env::var_os("CHATQ_NOFRONT").is_some_and(|v| !v.is_empty())
}

pub(super) fn env_now(n: &str) -> Option<String> {
    std::env::var(n).ok()
}

/// Windows PowerShell on `args`, no window, in the user's home.
pub(super) fn powershell(args: Vec<String>, stdin: std::process::Stdio) -> std::process::Command {
    hidden(
        std::process::Command::new(life::powershell_exe()),
        args,
        stdin,
    )
}

/// `c` on `args`, no window, in the user's home, its stdout and stderr nowhere.
fn hidden(
    mut c: std::process::Command,
    args: Vec<String>,
    stdin: std::process::Stdio,
) -> std::process::Command {
    use std::process::Stdio;
    c.args(args)
        .current_dir(crate::paths::user_home())
        .stdin(stdin)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW
        c.creation_flags(0x0800_0000);
    }
    c
}

/// The Settings window's title, as the native window sets it
/// ([settings::title](native/overlay/src/settings/mod.rs)) and a second start
/// restores it by: one constant for the host and the tests. Fixed, the same on
/// every page. A panel-only build (`SETTINGS_TITLE_CM`) is Chat Manager's.
pub const SETTINGS_TITLE: &str = "Cyberdeck Mk.5 - Settings";
pub const SETTINGS_TITLE_CM: &str = "Chat Manager - Settings";

/// The window's arguments after the exe for the phone pages: the root is the
/// data folder's parent, which the window checks for the loader.
pub fn phone_exe_args(root: &str) -> Vec<String> {
    ["--settings", "phone", "--root", root]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// The Settings window's exit code when it could make no window: it never
/// took its lock. [start_phone] says so in setup.log
/// ([settings::main](native/overlay/src/settings/mod.rs)).
pub const SETTINGS_NO_WINDOW: i32 = 69;

/// How a phone process is started: the OS's `Command::spawn`, or a test's
/// stand-in.
pub type PhoneSpawn = dyn Fn(&mut std::process::Command) -> io::Result<std::process::Child>;

/// The OS's phone alerts: this exe started on the Settings window's phone
/// pages and left. A window already open gets the ask from the new process,
/// which restores it and ends.
pub fn os_phone(paths: &OverlayPaths, _fl: Flavour) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    start_phone(paths, &exe, &|c| c.spawn(), &|pid| {
        os_grant(pid);
    })
    .map(drop)
}

/// [os_phone] on its seams. `grant`: the new process let take the front, as
/// the console's is ([os_grant]) - the open is the user's own click on the tray
/// or the panel, and Windows gives the front only to the process that click
/// went to, so without it the window opens behind the one in front. A spawn
/// error is the caller's to log; a process that ends with
/// [SETTINGS_NO_WINDOW] says so from a thread that owns the `Child` (returned,
/// for a test to join) - the host's loop never waits on it.
fn start_phone(
    paths: &OverlayPaths,
    exe: &Path,
    spawn: &PhoneSpawn,
    grant: &dyn Fn(u32),
) -> io::Result<std::thread::JoinHandle<()>> {
    let data = paths.data();
    let root = data
        .parent()
        .unwrap_or(&data)
        .to_string_lossy()
        .into_owned();
    let mut cmd = hidden(
        std::process::Command::new(exe),
        phone_exe_args(&root),
        std::process::Stdio::null(),
    );
    let logs = paths.core.logs.clone();
    let mut child = spawn(&mut cmd)?;
    grant(child.id());
    Ok(std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        if code == Some(SETTINGS_NO_WINDOW) {
            window_log(
                &logs,
                &format!("phone setup could not make its window (exit {SETTINGS_NO_WINDOW})"),
            );
        }
    }))
}

/// [Exe]'s [ConsoleSpawn::grant]: AllowSetForegroundWindow for the console's pid.
fn os_grant(pid: u32) -> Option<bool> {
    if nofront() || !cfg!(windows) {
        return None;
    }
    Some(crate::sys::front::allow_set_foreground(pid))
}

/// The Slint console's arguments after the exe: `--console <data> --host-pid
/// <pid> --open show|quiet` (docs/console-slint-spec.md 3.2).
pub fn exe_args(data: &str, host_pid: u32, open: &str) -> Vec<String> {
    [
        "--console",
        data,
        "--host-pid",
        &host_pid.to_string(),
        "--open",
        open,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// The console: this very exe in `--console` mode, not the newest one
/// on disk ([life::relaunch]'s), for it must speak the running host's
/// protocol. Its environment is this process's, so [env_names] are carried
/// as they stand.
pub struct Exe {
    pub data: String,
}

impl Exe {
    pub fn new(paths: &OverlayPaths) -> Exe {
        Exe {
            data: paths.data().to_string_lossy().into_owned(),
        }
    }
}

impl ConsoleSpawn for Exe {
    fn spawn(&self, open: &str) -> io::Result<Box<dyn ConsoleChild>> {
        let args = exe_args(&self.data, std::process::id(), open);
        let c = hidden(
            std::process::Command::new(std::env::current_exe()?),
            args,
            std::process::Stdio::piped(),
        )
        .spawn()?;
        Ok(Box::new(c))
    }

    fn grant(&self, pid: u32) -> Option<bool> {
        os_grant(pid)
    }

    fn ended_early(&self) -> Option<String> {
        Some(ENDED_EARLY.into())
    }
}

/// What a console that could not start is said as, in overlay.log and as a
/// balloon (docs/console-slint-spec.md 3.3). The reason is in
/// data/logs/overlay-console.log, which the console itself writes.
pub const ENDED_EARLY: &str =
    "the console could not start - data/logs/overlay-console.log says why";

/// StreamWriter.WriteLine's end of line.
#[cfg(windows)]
const EOL: &str = "\r\n";
#[cfg(not(windows))]
const EOL: &str = "\n";

impl ConsoleChild for std::process::Child {
    fn pid(&self) -> u32 {
        self.id()
    }

    fn exited(&mut self) -> Option<i32> {
        super::panel::PanelChild::exited(self)
    }

    fn line(&mut self, text: &str) -> bool {
        use std::io::Write;
        let Some(i) = self.stdin.as_mut() else {
            return false;
        };
        i.write_all(format!("{text}{EOL}").as_bytes()).is_ok() && i.flush().is_ok()
    }

    fn stop(&mut self, wait: Duration) {
        super::panel::PanelChild::stop(self, wait);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// What the stand-in consoles did, each line `<pid> <text>`, as the
    /// PowerShell suite's HsConLines.
    #[derive(Default)]
    pub struct Record {
        pub lines: Vec<String>,
        pub spawns: Vec<String>,
        pub grants: Vec<u32>,
        /// the pid's process ended, by the test
        pub gone: Vec<u32>,
        /// the exit code of a pid that ended, where it was not 0
        pub codes: Vec<(u32, i32)>,
        /// how often [ConsoleSpawn::ended_early] was asked
        pub early_asked: u32,
    }

    pub struct Fake {
        pid: u32,
        rec: Rc<RefCell<Record>>,
    }

    impl ConsoleChild for Fake {
        fn pid(&self) -> u32 {
            self.pid
        }
        fn exited(&mut self) -> Option<i32> {
            let r = self.rec.borrow();
            r.gone.contains(&self.pid).then(|| {
                r.codes
                    .iter()
                    .find(|(p, _)| *p == self.pid)
                    .map_or(0, |(_, c)| *c)
            })
        }
        fn line(&mut self, text: &str) -> bool {
            self.rec
                .borrow_mut()
                .lines
                .push(format!("{} {text}", self.pid));
            true
        }
        fn stop(&mut self, _: Duration) {
            let mut r = self.rec.borrow_mut();
            r.lines.push(format!("{} closed", self.pid));
            r.gone.push(self.pid);
        }
    }

    /// Starts [Fake]s 4101, 4102, ... and grants each; or fails with
    /// `fail`.
    #[derive(Clone, Default)]
    pub struct Spawner {
        pub rec: Rc<RefCell<Record>>,
        pub fail: Option<String>,
        /// what [ConsoleSpawn::ended_early] says
        pub early: Option<String>,
    }

    impl ConsoleSpawn for Spawner {
        fn spawn(&self, open: &str) -> io::Result<Box<dyn ConsoleChild>> {
            if let Some(f) = &self.fail {
                return Err(io::Error::other(f.clone()));
            }
            let mut r = self.rec.borrow_mut();
            r.spawns.push(open.to_string());
            Ok(Box::new(Fake {
                pid: 4100 + r.spawns.len() as u32,
                rec: self.rec.clone(),
            }))
        }
        fn grant(&self, pid: u32) -> Option<bool> {
            self.rec.borrow_mut().grants.push(pid);
            Some(true)
        }
        fn ended_early(&self) -> Option<String> {
            self.rec.borrow_mut().early_asked += 1;
            self.early.clone()
        }
    }

    #[test]
    fn the_settings_titles_are_the_ones_the_native_window_sets() {
        assert_eq!(SETTINGS_TITLE, "Cyberdeck Mk.5 - Settings");
        assert_eq!(SETTINGS_TITLE_CM, "Chat Manager - Settings");
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = super::super::test_data().join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// console-ui.json as Save-ChatConsoleUi writes it.
    fn word(p: &Path, pid: u32, at: i64, shown: bool, busy: bool, events: Value, request: Value) {
        let v = serde_json::json!({ "pid": pid, "at": at, "shown": shown, "underWay": busy,
            "events": events, "request": request });
        std::fs::write(p, v.to_string()).unwrap();
    }

    const T: i64 = 1_800_000_000_000;

    #[test]
    fn asked_for_it_starts_is_let_come_forward_and_is_under_way_20_s() {
        let d = dir("collect-host-console-start");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        assert_eq!(c.update(T, &ui, fl, &mut ev, &mut log), Seen::default());
        assert!(!c.send("show"));
        assert!(c.start("show", T, &mut log));
        let r = s.rec.borrow();
        assert_eq!(r.spawns, ["show"]);
        assert_eq!(r.grants, [4101]);
        assert!(r.lines.is_empty());
        drop(r);
        let r1 = c.update(T, &ui, fl, &mut ev, &mut log);
        assert_eq!(
            r1,
            Seen {
                under_way: true,
                ..Seen::default()
            }
        );
        let r1b = c.update(T + 25_000, &ui, fl, &mut ev, &mut log);
        assert!(!r1b.under_way);
        let l = std::fs::read_to_string(d.join("overlay.log")).unwrap();
        assert!(l.contains("  console: started 4101 (show)\n"), "{l}");
        assert!(l.contains("  console: front granted 4101 True\n"), "{l}");
    }

    #[test]
    fn its_window_is_told_only_while_it_shows() {
        let d = dir("collect-host-console-window");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        c.start("quiet", T, &mut log);
        let mut said = |v: Value, at: i64| {
            std::fs::write(&ui, v.to_string()).unwrap();
            let r = c.update(at, &ui, fl, &mut ev, &mut log);
            (r.shown, r.win)
        };
        let shows =
            serde_json::json!({ "pid": 4101, "at": T, "shown": true, "hwnd": 3_214_567_u32 });
        assert_eq!(said(shows.clone(), T), (true, 3_214_567));
        // a word too old to believe, one that says hidden, and one that
        // names no window
        assert_eq!(said(shows, T + SHOWN_MS), (false, 0));
        let hidden = serde_json::json!({ "pid": 4101, "at": T, "shown": false, "hwnd": 77 });
        assert_eq!(said(hidden, T), (false, 0));
        let bare = serde_json::json!({ "pid": 4101, "at": T, "shown": true });
        assert_eq!(said(bare, T), (true, 0));
    }

    #[test]
    fn told_back_it_is_owed_nothing_and_an_early_end_is_not_started_again() {
        let d = dir("collect-host-console-hidden");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        // a show told to one running, shut before it was seen
        c.start("show", T, &mut log);
        c.start("show", T, &mut log);
        c.hide();
        assert_eq!(c.want, None);
        ends(&s, 4101, 1);
        let r = c.update(T, &ui, fl, &mut ev, &mut log);
        // the end the panel asked for: nothing to tell it
        assert!(!r.gone && !r.under_way);
        assert_eq!(s.rec.borrow().spawns, ["show"]);
        assert_eq!(
            s.rec.borrow().lines,
            ["4101 show", "4101 back", "4101 closed"]
        );
        // asked for again, its early end is started again as ever
        c.start("quiet", T, &mut log);
        ends(&s, 4102, 1);
        assert!(!c.update(T, &ui, fl, &mut ev, &mut log).gone);
        assert_eq!(s.rec.borrow().spawns, ["show", "quiet", "quiet"]);
    }

    #[test]
    fn its_word_its_own_alone_its_news_once_as_the_hosts_and_its_request_once() {
        let d = dir("collect-host-console-word");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 7);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        c.start("show", T, &mut log);
        word(
            &ui,
            9999,
            T,
            true,
            false,
            serde_json::json!([]),
            Value::Null,
        );
        let r2 = c.update(T, &ui, fl, &mut ev, &mut log);
        assert!(!r2.shown && r2.under_way);
        let e = serde_json::json!([{ "id": "c-1", "at": T, "kind": "balloon", "text": "from the console", "title": "Mk.5" }]);
        let rq = serde_json::json!({ "alive": true, "spawned": false, "at": T });
        word(&ui, 4101, T, true, true, e, rq);
        let r3 = c.update(T, &ui, fl, &mut ev, &mut log);
        assert!(r3.shown && r3.under_way);
        let got = c.request.take();
        assert_eq!(
            got,
            Some(Request {
                alive: true,
                spawned: false,
                at_ms: T
            })
        );
        let r4 = c.update(T + 1000, &ui, fl, &mut ev, &mut log);
        assert!(r4.shown);
        assert_eq!(c.request, None);
        // 16 minutes on, the same word still there: its ids let go, and
        // neither its news nor its request taken again
        c.update(T + 16 * 60_000, &ui, fl, &mut ev, &mut log);
        let r4b = c.update(T + 16 * 60_000, &ui, fl, &mut ev, &mut log);
        assert!(!r4b.shown);
        assert_eq!(c.request, None);
        let v = ev.value();
        let list = v.as_array().unwrap();
        assert_eq!(list.len(), 1, "{v}");
        assert_eq!(list[0]["kind"], "balloon");
        assert_eq!(list[0]["title"], "Mk.5");
        assert_eq!(list[0]["id"], "7-1");
        let keys: Vec<&str> = list[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["id", "at", "kind", "text", "title"]);
    }

    #[test]
    fn asked_again_while_it_runs_it_is_told_and_a_show_is_owed_until_seen() {
        let d = dir("collect-host-console-again");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        c.start("show", T, &mut log);
        // a word 11 s old: shown, nothing under way; 36 s old, not shown
        word(
            &ui,
            4101,
            T - 11_000,
            true,
            true,
            serde_json::json!([]),
            Value::Null,
        );
        let r5 = c.update(T, &ui, fl, &mut ev, &mut log);
        assert!(r5.shown && !r5.under_way);
        assert!(!c.update(T + 25_000, &ui, fl, &mut ev, &mut log).shown);
        // told quiet, it is not let come forward
        assert!(c.start("quiet", T, &mut log));
        assert_eq!(s.rec.borrow().grants, [4101]);
        assert!(c.start("show", T, &mut log));
        assert_eq!(c.want, Some(("show".into(), T)));
        let r = s.rec.borrow();
        assert_eq!(r.lines, ["4101 quiet", "4101 show"]);
        assert_eq!(r.spawns, ["show"]);
        assert_eq!(r.grants, [4101, 4101]);
        drop(r);
        // gone with a show owed: started again, once
        s.rec.borrow_mut().gone.push(4101);
        let r6 = c.update(T, &ui, fl, &mut ev, &mut log);
        assert!(!r6.shown && r6.under_way && !r6.gone);
        assert_eq!(c.proc.as_ref().map(|p| p.pid()), Some(4102));
        assert_eq!(s.rec.borrow().grants.last(), Some(&4102));
        s.rec.borrow_mut().gone.push(4102);
        let r7 = c.update(T, &ui, fl, &mut ev, &mut log);
        let gone = Seen {
            gone: true,
            ..Seen::default()
        };
        assert_eq!(r7, gone);
        assert!(!c.running());
        assert_eq!(s.rec.borrow().spawns, ["show", "show"]);
        // told to go: its stdin closed, and let go
        c.start("show", T, &mut log);
        c.stop();
        assert_eq!(s.rec.borrow().lines.last().unwrap(), "4103 closed");
        assert!(!c.running() && !c.send("back"));
        let l = std::fs::read_to_string(d.join("overlay.log")).unwrap();
        assert!(l.contains("  console: 4101 ended (0)\n"), "{l}");
    }

    #[test]
    fn a_shown_word_seen_after_the_show_pays_it() {
        let d = dir("collect-host-console-want");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        c.start("show", T, &mut log);
        c.start("show", T + 100, &mut log);
        // older than the show: still owed
        word(
            &ui,
            4101,
            T + 50,
            true,
            false,
            serde_json::json!([]),
            Value::Null,
        );
        c.update(T + 200, &ui, Flavour::Desktop, &mut ev, &mut log);
        assert!(c.want.is_some());
        word(
            &ui,
            4101,
            T + 150,
            true,
            false,
            serde_json::json!([]),
            Value::Null,
        );
        c.update(T + 200, &ui, Flavour::Desktop, &mut ev, &mut log);
        assert_eq!(c.want, None);
    }

    #[test]
    fn one_that_will_not_start_is_said_every_time() {
        let d = dir("collect-host-console-fail");
        let mut log = HostLog::new(d.join("overlay.log"));
        let s = Spawner {
            fail: Some("Access is denied.".into()),
            ..Spawner::default()
        };
        let mut c = Console::new(&s);
        assert!(!c.start("show", T, &mut log));
        assert!(!c.start("show", T, &mut log));
        assert!(!c.running());
        let l = std::fs::read_to_string(d.join("overlay.log")).unwrap();
        assert_eq!(
            l.matches("  console: its process did not start: Access is denied.\n")
                .count(),
            2,
            "{l}"
        );
    }

    #[test]
    fn exe_args_carry_data_host_pid_and_open() {
        assert_eq!(
            exe_args(r"C:\a b\data", 42, "quiet"),
            [
                "--console",
                r"C:\a b\data",
                "--host-pid",
                "42",
                "--open",
                "quiet"
            ]
        );
        assert_eq!(exe_args("d", 7, "show")[5], "show");
    }

    /// A console that ends with `code`, its pid's end told to `s`.
    fn ends(s: &Spawner, pid: u32, code: i32) {
        let mut r = s.rec.borrow_mut();
        r.codes.push((pid, code));
        r.gone.push(pid);
    }

    /// A fold, a hide or a close tells it `back`, and it ends: no `gone`, so
    /// the panel keeps the column open. The next one is watched as ever.
    #[test]
    fn the_end_a_back_asked_for_is_not_gone_and_a_later_crash_is() {
        let d = dir("collect-host-console-told");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        let none = serde_json::json!([]);
        c.start("quiet", T, &mut log);
        word(&ui, 4101, T, true, false, none.clone(), Value::Null);
        c.update(T, &ui, fl, &mut ev, &mut log);
        c.hide();
        ends(&s, 4101, 0);
        let r = c.update(T, &ui, fl, &mut ev, &mut log);
        assert!(!r.gone && !r.shown);
        assert!(!c.running());
        c.start("quiet", T, &mut log);
        word(&ui, 4102, T, true, false, none, Value::Null);
        assert!(c.update(T, &ui, fl, &mut ev, &mut log).shown);
        ends(&s, 4102, 1);
        assert!(c.update(T, &ui, fl, &mut ev, &mut log).gone);
        assert_eq!(s.rec.borrow().spawns, ["quiet", "quiet"]);
    }

    /// Asked for again while the old one is still on its way out, a new one
    /// is started and told the chat - whether or not the old one, holding
    /// `back` for a dialog, showed for the ask first.
    #[test]
    fn an_ask_before_the_old_one_ended_starts_a_new_one() {
        for old_showed in [false, true] {
            let d = dir(&format!("collect-host-console-reopen-{old_showed}"));
            let ui = d.join("console-ui.json");
            let mut log = HostLog::new(d.join("overlay.log"));
            let mut ev = Events::new(d.join("overlay-events.json"), 1);
            let s = Spawner::default();
            let mut c = Console::new(&s);
            let fl = Flavour::Desktop;
            let none = serde_json::json!([]);
            c.start("show", T, &mut log);
            word(&ui, 4101, T, true, false, none.clone(), Value::Null);
            c.update(T, &ui, fl, &mut ev, &mut log);
            c.hide();
            c.start("show", T + 1, &mut log);
            c.pick("ab", T + 1);
            word(
                &ui,
                4101,
                T + 2,
                old_showed,
                false,
                none.clone(),
                Value::Null,
            );
            c.update(T + 2, &ui, fl, &mut ev, &mut log);
            ends(&s, 4101, 0);
            let r = c.update(T + 3, &ui, fl, &mut ev, &mut log);
            assert!(!r.gone && r.under_way, "{old_showed}");
            assert_eq!(s.rec.borrow().spawns, ["show", "show"]);
            assert_eq!(s.rec.borrow().lines.last().unwrap(), "4102 chat ab");
            // the new one stays, and its own end untold is gone
            word(&ui, 4102, T + 4, true, false, none, Value::Null);
            assert!(c.update(T + 4, &ui, fl, &mut ev, &mut log).shown);
            ends(&s, 4102, 0);
            assert!(c.update(T + 5, &ui, fl, &mut ev, &mut log).gone);
        }
    }

    #[test]
    fn a_job_picked_is_told_as_a_job() {
        assert_eq!(pick_line("01a2-b3"), "chat 01a2-b3");
        assert_eq!(
            pick_line("job:20261216-101500-4f0c"),
            "job 20261216-101500-4f0c"
        );
    }

    /// One that held `back` for a dialog and took it back on the next ask
    /// stays: a crash long after is news, and the chat is not told again.
    #[test]
    fn one_that_stayed_after_a_back_is_watched_as_ever() {
        let d = dir("collect-host-console-stayed");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        let none = serde_json::json!([]);
        c.start("show", T, &mut log);
        c.hide();
        c.start("show", T + 1, &mut log);
        c.pick("ab", T + 1);
        let at = T + 1 + STAYED_MS;
        word(&ui, 4101, at, true, false, none, Value::Null);
        c.update(at, &ui, fl, &mut ev, &mut log);
        ends(&s, 4101, 1);
        assert!(c.update(at + 1, &ui, fl, &mut ev, &mut log).gone);
        assert_eq!(s.rec.borrow().spawns, ["show"]);
    }

    #[test]
    fn one_started_again_after_an_early_end_is_told_the_chat_again() {
        let d = dir("collect-host-console-early-chat");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        c.start("show", T, &mut log);
        c.pick("ab", T);
        ends(&s, 4101, 1);
        c.update(T, &ui, fl, &mut ev, &mut log);
        assert_eq!(
            s.rec.borrow().lines,
            ["4101 chat ab", "4101 closed", "4102 chat ab"]
        );
        // given up on: the next one asked for is told nothing of it
        ends(&s, 4102, 1);
        c.update(T, &ui, fl, &mut ev, &mut log);
        c.start("show", T, &mut log);
        ends(&s, 4103, 1);
        c.update(T, &ui, fl, &mut ev, &mut log);
        assert!(!s.rec.borrow().lines.iter().any(|l| l == "4104 chat ab"));
    }

    #[test]
    fn one_that_ends_before_its_first_word_is_started_again_once_and_said() {
        let d = dir("collect-host-console-early");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner {
            early: Some(ENDED_EARLY.into()),
            ..Spawner::default()
        };
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        // no show owed: the kept open, started again - and nothing said yet,
        // nor let come forward when it was asked for quiet
        c.start("quiet", T, &mut log);
        ends(&s, 4101, 1);
        let r = c.update(T, &ui, fl, &mut ev, &mut log);
        assert!(r.under_way && !r.gone);
        assert_eq!(s.rec.borrow().spawns, ["quiet", "quiet"]);
        assert_eq!(s.rec.borrow().early_asked, 0);
        assert!(s.rec.borrow().grants.is_empty());
        let l = std::fs::read_to_string(d.join("overlay.log")).unwrap();
        assert!(
            l.contains("  console: 4101 ended (1) before its first word\n"),
            "{l}"
        );
        assert!(!l.contains(ENDED_EARLY), "{l}");
        assert!(ev.value().as_array().is_none_or(|a| a.is_empty()));
        // the second end in a row is the one said, in the log and as a balloon
        ends(&s, 4102, 1);
        let r = c.update(T, &ui, fl, &mut ev, &mut log);
        assert!(!r.under_way && r.gone);
        assert_eq!(s.rec.borrow().spawns, ["quiet", "quiet"]);
        assert_eq!(s.rec.borrow().early_asked, 1);
        let l = std::fs::read_to_string(d.join("overlay.log")).unwrap();
        assert!(
            l.contains(
                "  console: the console could not start - data/logs/overlay-console.log says why\n"
            ),
            "{l}"
        );
        let v = ev.value();
        let list = v.as_array().unwrap();
        assert_eq!(list.len(), 1, "{v}");
        assert_eq!(
            list[0]["text"],
            "the console could not start - data/logs/overlay-console.log says why"
        );
        let mut log = HostLog::new(d.join("overlay.log"));
        // a show owed is the one started again
        let mut c = Console::new(&s);
        c.start("show", T, &mut log);
        c.start("show", T, &mut log);
        let pid = c.proc.as_ref().unwrap().pid();
        ends(&s, pid, 1);
        c.update(T, &ui, fl, &mut ev, &mut log);
        assert_eq!(s.rec.borrow().spawns.last().unwrap(), "show");
        assert_eq!(c.proc.as_ref().map(|p| p.pid()), Some(pid + 1));
    }

    #[test]
    fn one_that_ends_after_its_first_word_is_not_started_again() {
        let d = dir("collect-host-console-late");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        c.start("show", T, &mut log);
        word(
            &ui,
            4101,
            T,
            true,
            false,
            serde_json::json!([]),
            Value::Null,
        );
        ends(&s, 4101, 1);
        c.update(T, &ui, Flavour::Desktop, &mut ev, &mut log);
        assert_eq!(s.rec.borrow().spawns, ["show"]);
        assert_eq!(s.rec.borrow().early_asked, 0);
        assert!(!c.running());
    }

    #[test]
    fn an_exit_code_of_0_before_its_first_word_is_no_early_end() {
        let d = dir("collect-host-console-zero");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner::default();
        let mut c = Console::new(&s);
        c.start("show", T, &mut log);
        s.rec.borrow_mut().gone.push(4101);
        c.update(T, &ui, Flavour::Desktop, &mut ev, &mut log);
        assert_eq!(s.rec.borrow().spawns, ["show"]);
        assert_eq!(s.rec.borrow().early_asked, 0);
        assert!(!c.running());
    }

    #[test]
    fn two_early_ends_in_a_row_start_it_once_not_twice() {
        let d = dir("collect-host-console-twice");
        let ui = d.join("console-ui.json");
        let mut log = HostLog::new(d.join("overlay.log"));
        let mut ev = Events::new(d.join("overlay-events.json"), 1);
        let s = Spawner {
            early: Some(ENDED_EARLY.into()),
            ..Spawner::default()
        };
        let mut c = Console::new(&s);
        let fl = Flavour::Desktop;
        c.start("show", T, &mut log);
        ends(&s, 4101, 1);
        ends(&s, 4102, 1);
        c.update(T, &ui, fl, &mut ev, &mut log);
        c.update(T, &ui, fl, &mut ev, &mut log);
        assert_eq!(s.rec.borrow().spawns, ["show", "show"]);
        assert_eq!(s.rec.borrow().early_asked, 1);
        assert!(!c.running());
        // asked for again, it is started, and its early end started again once
        c.start("quiet", T, &mut log);
        ends(&s, 4103, 1);
        c.update(T, &ui, fl, &mut ev, &mut log);
        assert_eq!(s.rec.borrow().spawns, ["show", "show", "quiet", "quiet"]);
    }

    #[test]
    fn the_check_hosts_command_line_carries_the_homes_and_is_encoded() {
        let env = |n: &str| match n {
            "CHATQ_CLAUDE" => Some(r"C:\it's\claude.cmd".to_string()),
            "CODEX_HOME" => Some(String::new()),
            _ => None,
        };
        assert_eq!(
            env_lines(&env),
            "$env:CHATQ_CLAUDE='C:\\it''s\\claude.cmd'; "
        );
        assert_eq!(
            console_args("ab"),
            [
                "-NoProfile",
                "-NonInteractive",
                "-STA",
                "-EncodedCommand",
                "YQBiAA=="
            ]
        );
    }

    /// What [start_phone]'s seam saw, and a real process that ends with the
    /// exit code `code` (`cmd /C exit <code>`), or a spawn that fails.
    #[cfg(windows)]
    fn phone_seam(
        code: i32,
        fails: bool,
    ) -> (
        Box<PhoneSpawn>,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    ) {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let s = seen.clone();
        let spawn: Box<PhoneSpawn> = Box::new(move |c| {
            let args: Vec<String> = c
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            s.lock().unwrap().push(format!(
                "{} {}",
                c.get_program().to_string_lossy(),
                args.join(" ")
            ));
            if fails {
                return Err(io::Error::other("Access is denied."));
            }
            std::process::Command::new("cmd")
                .args(["/C", &format!("exit {code}")])
                .spawn()
        });
        (spawn, seen)
    }

    #[test]
    fn the_phone_exe_takes_the_root() {
        assert_eq!(
            phone_exe_args(r"C:\r"),
            ["--settings", "phone", "--root", r"C:\r"]
        );
    }

    #[cfg(windows)]
    fn phone_paths(name: &str) -> OverlayPaths {
        let d = dir(name);
        let paths = OverlayPaths::from_data(&d.join("data").to_string_lossy());
        std::fs::write(paths.script(), "").ok();
        paths
    }

    #[cfg(windows)]
    fn window_log_of(paths: &OverlayPaths) -> String {
        std::fs::read_to_string(join_path(&paths.core.logs, "setup.log", '\\')).unwrap_or_default()
    }

    #[cfg(windows)]
    #[test]
    fn os_phone_starts_the_exe_with_the_data_folder() {
        let paths = phone_paths("collect-host-phone-native");
        let exe = Path::new(r"C:\r\chatq-overlay.exe");
        let (spawn, seen) = phone_seam(0, false);
        let h = start_phone(&paths, exe, &*spawn, &|_| {}).unwrap();
        h.join().unwrap();
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        assert_eq!(
            seen[0],
            format!(
                r"C:\r\chatq-overlay.exe --settings phone --root {}",
                paths.data().parent().unwrap().display()
            )
        );
        assert_eq!(window_log_of(&paths), "");
    }

    /// The new window's process is let take the front, as the console's is:
    /// the grant gets the pid of the process just started, once; a spawn that
    /// fails grants nothing.
    #[cfg(windows)]
    #[test]
    fn the_phone_process_is_let_take_the_front() {
        let exe = Path::new(r"C:\r\chatq-overlay.exe");
        let pids = std::cell::RefCell::new(Vec::<u32>::new());
        let grant = |pid: u32| pids.borrow_mut().push(pid);
        let paths = phone_paths("collect-host-phone-grant");
        let (spawn, _) = phone_seam(0, false);
        let h = start_phone(&paths, exe, &*spawn, &grant).unwrap();
        h.join().unwrap();
        assert_eq!(pids.borrow().len(), 1);
        assert_ne!(pids.borrow()[0], 0);
        let (spawn, _) = phone_seam(0, true);
        assert!(start_phone(&paths, exe, &*spawn, &grant).is_err());
        assert_eq!(pids.borrow().len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_spawn_that_fails_is_the_callers_to_say() {
        let paths = phone_paths("collect-host-phone-spawnfail");
        let exe = Path::new(r"C:\r\chatq-overlay.exe");
        let (spawn, seen) = phone_seam(0, true);
        let e = start_phone(&paths, exe, &*spawn, &|_| {}).err().unwrap();
        assert_eq!(e.to_string(), "Access is denied.");
        // one try only: no other window opens instead
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert_eq!(window_log_of(&paths), "");
    }

    #[cfg(windows)]
    #[test]
    fn an_exit_69_is_said_once_and_starts_nothing_more() {
        let paths = phone_paths("collect-host-phone-69");
        let exe = Path::new(r"C:\r\chatq-overlay.exe");
        let (spawn, seen) = phone_seam(SETTINGS_NO_WINDOW, false);
        let h = start_phone(&paths, exe, &*spawn, &|_| {}).unwrap();
        h.join().unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1);
        let log = window_log_of(&paths);
        assert_eq!(
            log.matches(
                "\twindow\tphone setup could not make its window (exit 69)\tin-process\t0.0s\n"
            )
            .count(),
            1,
            "{log}"
        );
        // any other exit says nothing and starts nothing more
        let paths = phone_paths("collect-host-phone-exit1");
        let (spawn, seen) = phone_seam(1, false);
        let h = start_phone(&paths, exe, &*spawn, &|_| {}).unwrap();
        h.join().unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert_eq!(window_log_of(&paths), "");
    }

    #[test]
    fn phone_starts_its_window_and_says_a_failure_in_the_windows_log() {
        let d = dir("collect-host-phone");
        let data = d.join("data");
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        let calls = Rc::new(RefCell::new(0u32));
        let n = calls.clone();
        let ok: Phone = Box::new(move |_, _| {
            *n.borrow_mut() += 1;
            Ok(())
        });
        let log = || std::fs::read_to_string(join_path(&paths.core.logs, "setup.log", '\\'));
        // no loader there: said, nothing started
        phone(&paths, Flavour::Desktop, true, &ok);
        assert_eq!(*calls.borrow(), 0);
        assert!(
            log()
                .unwrap()
                .ends_with("\twindow\tcannot open phone setup: this process does not know where Chat-Session-Agent-Mk5.ps1 is\tin-process\t0.0s\n")
        );
        std::fs::create_dir_all(paths.script().parent().unwrap()).unwrap();
        std::fs::write(paths.script(), "").unwrap();
        phone(&paths, Flavour::Desktop, true, &ok);
        assert_eq!(*calls.borrow(), 1);
        // off Windows: nothing
        phone(&paths, Flavour::Desktop, false, &ok);
        assert_eq!(*calls.borrow(), 1);
        let bad: Phone = Box::new(|_, _| Err(io::Error::other("Access is denied.")));
        phone(&paths, Flavour::Desktop, true, &bad);
        assert!(
            log().unwrap().ends_with(
                "\twindow\tcannot open phone setup: Access is denied.\tin-process\t0.0s\n"
            )
        );
    }
}
