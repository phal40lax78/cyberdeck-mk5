//! The Rust host, `chatq-overlay --host <data>` (SPEC 3.10): the Windows
//! overlay's host, started by [Start-ChatOverlayProcess](src/overlay.ps1)
//! (and the macOS one's, by its own entry). It keeps the lock and
//! overlay.pid, overlay.log, a pass every 2 s with a look for a command
//! every 250 ms between, the snapshot saved to overlay.json at each, and the
//! panel as its child, its 3 starts in 10 minutes ([panel]).
//!
//! Its own: each pass under `catch_unwind`, a panic logged and the pass's
//! state started afresh, [PANICS] in a row an unclean end; a watchdog that ends the process when no pass has
//! come round in 60 s ([watchdog]); host-starts.json, whose third start of
//! one version in 10 minutes that never ended in order has the next start
//! give up, logged and not started again ([life::Starts]); a restart when
//! the loader on disk
//! says a new version, looked at once a minute and held still 5 s
//! ([life::VersionLook]) - no code-stamp poll - and
//! the memory restart, the host's own private memory looked at in place of
//! a heap compaction ([due]), each only while the panel says nothing is
//! under way. Every restart starts the next host through a launcher of this
//! exe ([life::relaunch], [launch]); a give-up, and a panel that will not stay up,
//! start nothing: `cyberdeck`, a new shell or the next version does.
//!
//! overlay-cmd's verbs as the PowerShell host reads and sorts them
//! ([verbs]): stop and restart; `reload`, config.json read again; the
//! panel's verbs handed on in the snapshot's `commands`, by id, until the
//! panel says it is done or 5 minutes pass; `hotkey` handed on with the
//! next pass at once; `opened`, an open's end, said back ([says]); the row
//! menu's `read`, `unread`, `snooze` and `unsnooze`, each carried out at once
//! ([crate::snooze]; `archive` runs as a step, below). The
//! host's news goes to the panel as the snapshot's `events` ([events]):
//! those balloons and said markers, and the pass's memory and leak news.
//!
//! `close`, the panel's close by hand ([close]): said in a balloon, the
//! panel hidden (`ui.closing`) and the host's end 4 s on, in which the
//! overlay asked for again takes it back; meanwhile nothing else is taken,
//! no other balloon goes, a restart is a stop and neither restart of the
//! host's own comes. A stop, or that close, is kept in overlay-state.json
//! against this sign-in once the panel has gone; every start lifts it.
//!
//! The verbs it acts on itself, each run as an overlay step ([act]):
//! `delete`, `archive`, `reload-answer`, `config`, `crash-on|off`, the switch
//! (`auto-*`) and `auto-chip` one at a time in the act lane (the chip is the
//! host's own code, the step only where the jobs folder will not list,
//! [crate::autochip]); what a step
//! said said again as the host's events, what it did
//! followed up in the pass's state, a step that fails or hangs logged and
//! never waited on. The panel's `card` is no step: the host answers it
//! itself on a thread of its own ([crate::card::worker]), the last asked
//! for winning, so a card never waits behind an act.
//!
//! The console, the queue beside the panel, in a process of its own
//! ([console]): whether it is open is the panel's to say, so it is started,
//! brought up or shut by the panel's `queue-show`, `queue-quiet` and
//! `queue-hide`, and a console asked for from outside - `console`,
//! `console-key`, `console-back`, `--open console` - is handed to the panel
//! as `queue on`, `queue key`, `queue off`, as the hotkey is handed on. One
//! whose process ends untold, or will not start, is a `queue off` too. The
//! close hides it, `reload` follows the config, and its word is read back
//! each pass: whether it shows and its window (`ui.console`,
//! `ui.consoleWin`), its news the host's, and under way as the panel's word
//! is.
//! `phone` starts the phone setup dialog ([console::phone]).
//!
//! Usage's asks ([usage]): Claude's endpoint, codex app-server and gh asked
//! when due, fetched in Rust on a thread of its own ([crate::usage_fetch]:
//! no step), with their backoffs and holds, `refresh` and its note, `ui.spin`, and the last
//! snapshot's figures and named wait taken back at the start. A Mac's host
//! asks too; its Claude login may come from the Keychain
//! ([crate::usage_fetch::claude]).
//!
//! The pass's own acts (H4): the jobs found answered in the chat closed
//! by an `answered-jobs` step; the host-work notes written to data/host-work
//! ([crate::hostwork]); the live alerts each sent by a `live-alert` job of its own,
//! (H5, [act::alert_job]), their memory kept through a panicked pass; the
//! usage heads-ups, tasks' alerts and held kick looked at once a minute
//! ([extras]) and done by the host ([crate::phonesteps::extras]).
//!
//! The cut-off look (H5, [look]): the pass decides by the cycle's cadence
//! (a minute apart, at once when a chat's state or the queue changes)
//! and the scan (transcripts, answered marks, restart notes, which it
//! writes where the cycle's look does) runs on a thread ([lookscan]) whose
//! result lands before the next pass: the cut-off rows, the states, the ask
//! and its announce are the pass's own. The two places the look writes the
//! job store, the crash continue and auto-continue's scan, go to a
//! `look-queue` job, only where the pass finds candidates
//! ([crate::lookqueue]); the host's own code does it ([crate::lookstep]),
//! the step only where its inputs will not read. The ask's answers,
//! `ask-go`/`ask-leave` and its timer's, are the host's own too (the ask in
//! `args.ask`; [crate::actions::ask_leave], [crate::lookstep::ask_go], which
//! watches the watcher it asked for), a continue an `ask-answer` step only
//! where the jobs folder will not list, and the watcher the console's answer
//! asked for is followed by `ask-watch`, also the host's; its phone alert the
//! host's own too, once you are away, a minute apart
//! ([crate::phonesteps::ask_phone]), an `ask-phone` step only where
//! config.json will not read; the start's reply
//! standing and watcher by a `startup` job, the host's own, a step only where
//! config.json, replies.json or reply.hours reads in PowerShell alone.
//!
//! A check day (H7, [check]): with `overlay.hostCheck` true the PowerShell
//! host's collector runs beside this one as a checker, its snapshot compared
//! with each of this host's and the differences logged to overlay-check.log.
//!
//! The desk device's link ([device], docs/desk-device-spec.md 5.1): this exe
//! as `--device <data>`, started while config.json's `device` block says on
//! with an id and a key, read at the start and at each `reload`. Started again
//! after an exit with a wait of its own (5 s, doubling to 5 minutes) and never
//! a reason for the host to end; told to go by its stdin closing.
//!
//! The dying pages ([dying], sent by [crate::pager]): the phone told, by a
//! path that writes no file and starts no PowerShell, when the data folder's
//! drive runs low, the snapshot cannot be saved, the panel hangs, or the host
//! ends badly - its watchdog, a panic, a give-up, passes that keep
//! panicking, a panel that will not stay up.

pub mod act;
pub mod check;
pub mod close;
pub mod console;
pub mod daily;
pub mod device;
pub mod due;
pub mod dying;
pub mod events;
pub mod extras;
pub mod launch;
pub mod life;
pub mod look;
pub mod lookscan;
pub mod panel;
pub mod says;
pub mod tokens;
pub mod usage;
pub mod verbs;
pub mod watchdog;

use crate::card;
use crate::config::{Plat, config_value, read_overlay_config};
use crate::cycle::{PsInputs, pass};
use crate::paths::OverlayPaths;
use crate::types::{Ctx, Env, Pass, Seams};
use chatq_core::fsx;
use life::{Commands, LOCK_GAP, LOCK_TRIES, Starts};
use panel::{Look, Panel, PanelSpawn};
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A pass every this long, as the PowerShell host's -IntervalMs.
pub const EVERY: Duration = Duration::from_secs(2);
/// Between passes, a look for a command this often (-WakeMs).
pub const WAKE: Duration = Duration::from_millis(250);
/// How often the loader's version is read.
const VERSION_EVERY: Duration = Duration::from_secs(60);
/// The sample line in overlay.log comes this often.
const HOURLY: Duration = Duration::from_secs(3600);
/// How long a new version must hold before the host restarts on it.
const VERSION_HOLD: Duration = Duration::from_secs(5);
/// How long something under way may hold a restart onto new code.
const CODE_WAIT_MAX: Duration = Duration::from_secs(10 * 60);
/// [Add-ChatqLogLine](src/queue.ps1)'s roll: past this, to overlay.log.1.
const ROLL: u64 = 1024 * 1024;
/// [Write-ChatOverlayLog](src/overlay-data.ps1)'s: the same line at most
/// once in this long.
const QUIET: Duration = Duration::from_secs(300);
/// Passes in a row that panic before the host ends unclean: they save no
/// snapshot, yet still come round, so the watchdog would never end it.
pub const PANICS: u32 = 5;

/// Why the host ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// another host holds the lock
    Running,
    /// the start found [life::FUSE_STARTS] unclean starts of this version
    /// in 10 minutes: logged, and not started
    GaveUp,
    Stop,
    /// the panel's close by hand, its 4 s up ([close]), or one with no
    /// sign-in to keep it against
    Close,
    /// asked for, or a new version on disk
    Restart,
    /// the memory restart: the run holds more than it should ([due])
    Memory,
    /// the panel will not stay up ([panel::Look::Fuse]), its why: an
    /// unclean end, a strike towards the next start's give-up, and nothing
    /// started in its place
    Panel(String),
    /// [PANICS] passes in a row panicked: an unclean end, a strike
    Panics,
    /// a test's passes ran out
    Max,
}

impl Why {
    /// The word in `overlay <pid> stopped (<word>)`, the PowerShell host's.
    pub fn word(&self) -> &'static str {
        match self {
            Why::Running => "running",
            Why::GaveUp => "gave up",
            Why::Stop => "stop",
            Why::Close => "close",
            Why::Restart | Why::Memory => "restart",
            Why::Panel(_) => "panel",
            Why::Panics => "panics",
            Why::Max => "max",
        }
    }
}

/// The next host's start ([life::relaunch]), the console handed on if
/// asked for and not yet opened.
pub type Relaunch = Box<dyn Fn(&OverlayPaths, bool) -> io::Result<()>>;

/// What the host runs on: the machine's own in [run], a test's stand-ins.
pub struct Rig<S: PanelSpawn> {
    pub seams: Seams,
    pub env: Env,
    pub plat: Plat,
    pub panel: S,
    pub relaunch: Relaunch,
    pub every: Duration,
    pub wake: Duration,
    /// the [watchdog], which ends the process
    pub watchdog: bool,
    /// passes before [Why::Max]; 0 for none
    pub max_passes: u32,
    /// the loader's version looked at once in this, and due once held
    /// still this long ([life::VersionLook])
    pub version_every: Duration,
    pub version_hold: Duration,
    /// a restart onto new code, or a memory restart, held by something
    /// under way is taken anyway after this ([life::CodeHold],
    /// [due::MemHold])
    pub code_wait_max: Duration,
    /// the `sample` line's period ([HOURLY])
    pub sample_every: Duration,
    /// the memory look as the host starts; None for a fresh one
    pub mem: Option<due::MemLook>,
    /// the host's private MB ([due::private_mb])
    pub private_mb: fn() -> Option<f64>,
    /// this sign-in's start, epoch ms ([crate::sys::procs::sign_in_at])
    pub sign_in: fn() -> Option<i64>,
    /// the acting verbs' steps ([act]); None runs none, each verb's
    /// failure logged
    pub steps: Option<act::Kit>,
    /// what starts the console and lets it come forward ([console])
    pub console: Box<dyn console::ConsoleSpawn>,
    /// what starts the phone setup dialog ([console::phone])
    pub phone: console::Phone,
    /// `--open console`: the console with the first pass after the start
    pub open: bool,
    /// usage's asks' fetch ([usage::Net]); None asks none, as in the tests
    /// that are not about it
    pub net: Option<usage::NetKit>,
    /// what the service badge reads the status pages with
    /// ([crate::service::Poll]); None reads none, as on the Mac and in the
    /// tests that are not about it
    pub service: Option<crate::service::Kit>,
    /// the token sums' thread ([tokens]) runs; off on the Mac and in the
    /// tests that are not about it, which would read the transcripts of
    /// their rig's Claude home
    pub tokens: bool,
    /// the host's own acts in the act lane ([look]): the start's step, the
    /// cut-off look, the ask's timer and phone alert. Off in the tests that
    /// are not about them, whose steps they would add to
    pub own: bool,
    /// what starts the PowerShell checker of a check day ([check]); None
    /// for none
    pub check: Option<check::Spawn>,
    /// what starts the daily history pass ([daily]); None for none, as off
    /// Windows, where the exe has no maintenance verbs
    pub daily: Option<daily::Spawn>,
    /// what starts the desk device's link ([device]); None for none, as off
    /// Windows. Its config.json block is read at the start and at each
    /// `reload`, and the link runs only while that asks for it
    pub device: Option<device::Spawn>,
    /// tests: a pass takes the answer of the native job and the look's scan
    /// it ran, waiting for their threads ([act::Lanes::settling],
    /// [lookscan::Scanner::settle]), so a rig's counted passes do not race
    /// those threads
    pub settle: bool,
    /// the dying pages ([crate::pager]): the phone told the host or the disk
    /// is going, with no file written and no PowerShell started
    pub pager: crate::pager::Pager,
    /// the free and total bytes of the drive under a folder
    /// ([crate::sys::mem::disk]), which the disk page looks at
    pub disk: fn(&std::path::Path) -> Option<(f64, f64)>,
    /// a panel hung this long is ended ([panel::HUNG_AFTER])
    pub panel_hung_after: Duration,
}

/// Runs the host over `data`, its panel this exe, `version` the exe's own
/// (which its build holds to the loader's), the console opened at once
/// where `open`. The exit code.
pub fn run(data: &str, version: &str, open: bool) -> i32 {
    let seams = Seams::real();
    let fl = crate::shadow::flavour(&seams);
    let plat = Plat {
        windows: seams.is_windows,
        mac: cfg!(target_os = "macos"),
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            let paths = OverlayPaths::from_data(data);
            HostLog::new(paths.overlay_log())
                .line(&format!("the Rust host cannot find its exe: {e}"));
            return 1;
        }
    };
    let daily = plat.windows.then(|| daily::os_spawn(exe.clone()));
    let device = plat
        .windows
        .then(|| device::os_spawn(exe.clone(), data.into()));
    let kit = act::Kit {
        spawn: act::AnySpawn::os(),
        ps: act::step_ps(&OverlayPaths::from_data(data).core.config(), fl),
        limit: crate::ostep::STEP_MAX,
    };
    let rig = Rig {
        seams,
        env: Env::real(fl),
        plat,
        panel: panel::Os {
            exe,
            data: data.into(),
        },
        relaunch: Box::new(life::relaunch),
        every: EVERY,
        wake: WAKE,
        watchdog: true,
        max_passes: 0,
        version_every: VERSION_EVERY,
        version_hold: VERSION_HOLD,
        code_wait_max: CODE_WAIT_MAX,
        sample_every: HOURLY,
        mem: None,
        private_mb: due::private_mb,
        sign_in: crate::sys::procs::sign_in_at,
        steps: Some(kit.clone()),
        console: Box::new(console::Exe::new(&OverlayPaths::from_data(data))),
        phone: Box::new(console::os_phone),
        open,
        // a Mac's too: the config says which providers (liveUsage is off
        // there by default)
        net: Some(usage::NetKit {
            fetch: std::sync::Arc::new(crate::usage_fetch::Real {
                version: version.to_string(),
                env: Env::real(fl),
            }),
            limits: crate::usage_fetch::Limits::REAL,
        }),
        // the PowerShell host (the Mac's) has no badge
        // Deferred: DEFERRED.md "The service badge without the Rust host"
        service: plat.windows.then(|| crate::service::Kit::real(version)),
        tokens: !plat.mac,
        own: true,
        // read once, at the start: a change needs a restart
        check: (plat.windows && check::wanted(&OverlayPaths::from_data(data).core.config(), fl))
            .then(|| check::os_spawn(&OverlayPaths::from_data(data))),
        daily,
        device,
        settle: false,
        pager: {
            let log = OverlayPaths::from_data(data).overlay_log();
            crate::pager::Pager::real(std::sync::Arc::new(move |l| {
                HostLog::new(log.clone()).line(l)
            }))
        },
        disk: crate::sys::mem::disk,
        panel_hung_after: panel::HUNG_AFTER,
    };
    // a panic anywhere in the host pages the phone, once; set here and not
    // in [host], whose tests panic on purpose
    dying::install_panic_hook(rig.pager.clone());
    host(data, version, rig);
    0
}

/// The host's whole life on `rig`: why it ended.
pub fn host<S: PanelSpawn>(data: &str, version: &str, rig: Rig<S>) -> Why {
    let paths = OverlayPaths::from_data(data);
    let me = std::process::id();
    let mut log = HostLog::new(paths.overlay_log());
    let _ = std::fs::create_dir_all(paths.data());
    // the pager's channel, before anything that may end the host unasked
    rig.pager
        .refresh(&paths.core.config(), Instant::now(), rig.env.fl);
    let Some(lock) = life::lock(&paths.lock(), LOCK_TRIES, LOCK_GAP) else {
        log.line(&format!("overlay {me} found one already running"));
        return Why::Running;
    };
    let now = (rig.seams.clock)();
    let at = now.timestamp_millis();
    let mut starts = Starts::read(&paths.host_starts());
    // The crash-loop guard: kept per version, so a new version starts
    // afresh, and by name (cyberdeck deletes host-starts.json) always
    // tried. Said, nothing started - no file written, no one to hand over to
    if let Some(retry) = starts.retry_at(version, at) {
        let until = chrono::DateTime::from_timestamp_millis(retry)
            .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
            .unwrap_or_default();
        log.line(&format!(
            "the Rust host ended unasked {} times in 10 minutes under {version} - not started again until {until}, the next version, or cyberdeck; the lines above say why{}",
            life::FUSE_STARTS,
            none_instead(rig.plat)
        ));
        drop(lock);
        // once per blown fuse, not once per launcher that tries: the page
        // that went is marked in the starts file, which a full drive may not
        // take (and then the next start pages again, the safe side)
        if starts.gave_up_paged != retry {
            if page_ended(&rig, &Why::GaveUp) == Some(crate::pager::Outcome::Sent) {
                let mut again = Starts::read(&paths.host_starts());
                again.gave_up_paged = retry;
                let _ = again.save(&paths.host_starts());
            }
        } else {
            log.line("the give-up page already went for this fuse");
        }
        return Why::GaveUp;
    }
    starts.add(me, version, at);
    if let Err(e) = starts.save(&paths.host_starts()) {
        log.line(&format!("host starts: {e}"));
    }
    let _ = fsx::write_ascii_line(&paths.pid(), &me.to_string());
    let _ = std::fs::remove_file(paths.cmd());
    log.line(&format!("overlay {me} started ({version}, rust)"));
    // a start lifts a close by hand, as the PowerShell host's does
    let _ = close::clear(&paths.state(), rig.env.fl);
    // and shows the panel, as the panel reads `hidden` as it starts - unless
    // the host before handed over with a stamp, a restart that keeps the hide
    // ([close::hand_off])
    let _ = close::start_shown(&paths.state(), at, rig.env.fl);

    let since = (rig.seams.clock)().timestamp_millis();
    let mut panel = Panel::new(&rig.panel, since).hung_after(rig.panel_hung_after);
    let mut sign = close::SignIn::new(rig.sign_in);
    let mut con = console::Console::new(rig.console.as_ref());
    // `$H.Open`: the console asked for, until the first pass after the
    // start asks the panel for it - else handed on to the next host
    let mut open = rig.open;
    let mut chk = rig.check.as_ref().map(|s| check::Check::new(s, &paths));
    // the desk device's link, wanted or not as config.json says now
    let mut dev = rig
        .device
        .as_ref()
        .map(|s| device::Link::new(s, device::read_want(&paths.core.config(), rig.env.fl)));
    let why = live(
        &paths, version, &rig, &mut panel, &mut con, &mut chk, &mut dev, &mut open, &mut log, at,
        &mut sign,
    );
    // a host that ends badly tells the phone first, before the stops below
    // (the panel's alone may take 5 s)
    let _ = page_ended(&rig, &why);
    // the checker first, then the console's process told to go, its draft
    // kept as its window goes, as the PowerShell host's finally
    if let Some(c) = chk.as_mut() {
        c.stop();
    }
    // the link closes its session with a `bye` (about a second) and exits
    if let Some(d) = dev.as_mut() {
        d.stop();
    }
    con.stop();
    panel.stop();
    // A stop, or the panel's close: kept against this sign-in once the panel
    // has gone, the file read now, as it saves its place as it goes - and
    // before the lock is let go, which cyberdeck -Stop waits for to say
    // whether the close was kept. None where the sign-in cannot be told.
    if matches!(why, Why::Stop | Why::Close)
        && let Some(at) = sign.at()
    {
        let _ = close::mark(&paths.state(), at, rig.env.fl);
    }
    // ended in order: no strike against the guard - but passes that keep
    // panicking are one, as a crash is, and a panel that will not stay up
    if !matches!(why, Why::Panics | Why::Panel(_)) {
        let mut starts = Starts::read(&paths.host_starts());
        starts.clean(me, at);
        if let Err(e) = starts.save(&paths.host_starts()) {
            log.line(&format!("host starts: {e}"));
        }
    }
    drop(lock);
    let _ = std::fs::remove_file(paths.pid());
    let memory = if why == Why::Memory {
        " - a memory restart, to give back what this run held"
    } else {
        ""
    };
    log.line(&format!("overlay {me} stopped ({}){memory}", why.word()));
    match &why {
        // the panel will not stay up: nothing is started in its place, and
        // the end counts against the guard
        Why::Panel(pw) => log.line(&format!(
            "the native panel gave up ({pw}) - the overlay stops; cyberdeck or the next shell starts it again{}",
            none_instead(rig.plat)
        )),
        Why::Restart | Why::Memory | Why::Panics => relaunch(&rig, &paths, open, &log),
        _ => {}
    }
    why
}

/// What a Mac's log adds where a host gives up: it has PowerShell's overlay,
/// which is not started by itself here, so no overlay runs.
fn none_instead(plat: Plat) -> &'static str {
    if plat.mac {
        ". No overlay runs now: PowerShell's is not started in its place (overlay.host ps brings it back)"
    } else {
        ""
    }
}

/// The dying page for a host ending as `why` ([dying::ended]; none for an
/// end in order), waited for at most [crate::pager::WAIT].
fn page_ended<S: PanelSpawn>(rig: &Rig<S>, why: &Why) -> Option<crate::pager::Outcome> {
    dying::ended(why).map(|p| rig.pager.page(p, crate::pager::WAIT))
}

/// The passes, until a stop, a restart, the close or the panel's give-up;
/// `start_ms`, the host's start (epoch ms), its events' ids' first half;
/// `open`, the console asked for, cleared once the panel is asked.
#[allow(clippy::too_many_arguments)]
fn live<S: PanelSpawn>(
    paths: &OverlayPaths,
    version: &str,
    rig: &Rig<S>,
    panel: &mut Panel<&S>,
    con: &mut console::Console,
    chk: &mut Option<check::Check>,
    dev: &mut Option<device::Link>,
    open: &mut bool,
    log: &mut HostLog,
    start_ms: i64,
    sign: &mut close::SignIn,
) -> Why {
    let fl = rig.env.fl;
    if chk.is_some() {
        log.line("check: on - the PowerShell checker beside this host");
    }
    // the daily history pass, looked at once an hour (Q10)
    let mut daily = rig.daily.as_ref().map(|s| daily::Daily::new(s, paths));
    // the hourly sample's turn, and its figures from the steps ended
    let mut hourly = Instant::now();
    let beat = watchdog::Beat::new();
    // the watchdog's word to usage's asks, as nothing is dropped where it
    // ends the process: a `security` and its dialog would outlive the host
    let asks_end: std::sync::Arc<std::sync::atomic::AtomicBool> = Default::default();
    if rig.watchdog {
        let end = asks_end.clone();
        let (wp, wlog) = (paths.clone(), paths.overlay_log());
        let pager = rig.pager.clone();
        watchdog::spawn(beat.clone(), watchdog::LIMIT, move |since| {
            HostLog::new(wlog).line(&format!(
                "no pass in {} s - starting the overlay again",
                since.as_secs()
            ));
            end.store(true, std::sync::atomic::Ordering::Relaxed);
            // told first, and from a thread of its own: the loop that is
            // stuck may be inside the pager, and nothing here may wait on
            // it for good
            let _ = pager.page_apart(dying::stale(since), crate::pager::WAIT);
            let _ = std::fs::remove_file(wp.pid());
            // the panel may still be running: its place is read as it is
            let _ = close::hand_off(&wp.state(), chrono::Utc::now().timestamp_millis(), fl);
            std::thread::sleep(usage::END_GRACE);
            let _ = life::relaunch(&wp, false);
            std::process::exit(1);
        });
    }
    // config.json, at the start and at each `reload`
    let mut ctx = Ctx::default();
    ctx.hostwork.dir = Some(paths.host_work());
    ctx.snooze = crate::snooze::SnoozeState::load(paths.snooze(), fl);
    let (mut keeper, scans) = crate::bgstore::Keeper::load(paths.background_scan(), &rig.env);
    ctx.background.scans = scans;
    ctx.alerts.want = true;
    // the pickup log holds what was done from the host's start on
    ctx.feed.start = Some(start_ms);
    ctx.config.mine = read_config(paths, rig).unwrap_or_else(|| {
        log.line("config: config.json cannot be read - the pass runs on none");
        serde_json::Value::Null
    });
    let mut cmds = Commands::default();
    let mut between = Between::default();
    // what the last host's panel had not seen, as the PowerShell host's
    // start reads it back
    let mut events = events::Events::new(paths.events(), start_ms);
    events.read_back(chrono::Utc::now().timestamp_millis(), fl);
    let mut mem = rig
        .mem
        .clone()
        .unwrap_or_else(|| due::MemLook::new(chrono::Local::now().naive_local()));
    // `$H.Snap`: the last pass's snapshot, where an open's row may still be
    let mut before: Option<serde_json::Value> = None;
    let mut passes = 0u32;
    let mut panics = 0u32;
    // the dying pages' memory: the drive's latch, the snapshot's failed saves
    let mut disk = dying::DiskWatch::default();
    let mut saves = dying::SaveWatch::default();
    let mut code = life::VersionLook::new(rig.version_every, rig.version_hold, Instant::now());
    let mut held = life::CodeHold::default();
    let mut mem_held = due::MemHold::default();
    // the panel's close by hand, while on its way ([close])
    let mut shut = close::Close::default();
    // the acting verbs' steps, after a gone host's step files are swept
    let me = std::process::id();
    // the edition the steps run as, which what the host does in a step's
    // place answers as
    let step_fl = crate::shadow::step_flavour(&act::step_ps(&paths.core.config(), fl));
    // a delete or an archive is the host's own, with no step to start
    // ([crate::remove]); the Always lines of its log are the host's
    let removing = crate::remove::RemoveEnv {
        queue_dir: paths.core.queue_dir(),
        ..crate::remove::RemoveEnv::new(
            &paths.data(),
            rig.env.claude_home.clone(),
            step_fl,
            rig.env.zone,
        )
    };
    // the settings, the switches and the answered jobs likewise
    // ([crate::actions]); the log is shared, so its quiet lines keep their
    // once in [QUIET]
    let mut acting = crate::actions::ActEnv::new(paths.core.clone(), step_fl, rig.env.zone);
    // a watcher gone with a job queued is started again by the host: in the
    // PowerShell its steps run in
    acting.respawn = crate::respawn::Respawn::real(act::step_ps(&paths.core.config(), fl));
    acting.outbox.spawn = rig.seams.sender.clone();
    // the `not queued` lines the look's pre-check and the step say once
    // between them ([crate::lookqueue::Said])
    acting.said = ctx.lookq.said.clone();
    let checking = acting.clone();
    let looking = rig.env.clone();
    let native_log = std::sync::Mutex::new(HostLog::new(paths.overlay_log()));
    let lanes = act::Lanes::new(rig.steps.as_ref(), version, me);
    let lanes = if rig.settle {
        lanes.settling(Duration::from_secs(10))
    } else {
        lanes
    };
    let mut lanes = Some(
        lanes.with_native(
            act::NativeRunner::new(move |op, job| {
                let hl = || native_log.lock().unwrap_or_else(|e| e.into_inner());
                match op {
                    act::NativeOp::Remove => act::remove_native(
                        job,
                        &removing,
                        &crate::remove::RemoveSeams::real(),
                        &mut |l| hl().line(&l),
                    ),
                    act::NativeOp::LookQueue => act::look_queue_native(
                        job,
                        &acting,
                        &looking,
                        &mut crate::actions::Out {
                            always: &mut |l| hl().line(&l),
                            quiet: &mut |l| hl().quiet(&l),
                        },
                    ),
                    act::NativeOp::Chip => act::chip_native(
                        job,
                        &acting,
                        &looking,
                        &mut crate::actions::Out {
                            always: &mut |l| hl().line(&l),
                            quiet: &mut |l| hl().quiet(&l),
                        },
                    ),
                    act::NativeOp::Continue => act::continue_native(
                        job,
                        &acting,
                        &looking,
                        &mut crate::actions::Out {
                            always: &mut |l| hl().line(&l),
                            quiet: &mut |l| hl().quiet(&l),
                        },
                    ),
                    act::NativeOp::AskGo => act::ask_go_native(
                        job,
                        &acting,
                        &looking,
                        &mut crate::actions::Out {
                            always: &mut |l| hl().line(&l),
                            quiet: &mut |l| hl().quiet(&l),
                        },
                    ),
                    op => act::act_native(
                        op,
                        job,
                        &acting,
                        &mut crate::actions::Out {
                            always: &mut |l| hl().line(&l),
                            quiet: &mut |l| hl().quiet(&l),
                        },
                    ),
                }
            })
            .with_needs_step(move |op, job| act::needs_step(op, job, &checking)),
        ),
    );
    // the card read in the host, whether or not there are steps: the
    // edition it answers as is the one the step it replaced ran on
    let cards = card::Worker::start(
        paths.card(),
        card::CardEnv {
            fl: step_fl,
            zone: rig.env.zone,
            claude_home: rig.env.claude_home.clone(),
            queue_dir: paths.core.queue_dir(),
        },
    );
    let mut extras = extras::Extras::default();
    // usage's asks, the last snapshot's figures and named wait taken back
    // before the first pass writes its own
    let mut asks = Asks::new(rig, paths);
    if let Some(n) = asks.net.as_mut() {
        n.end_by(asks_end);
    }
    // ... and the figures held then, whatever is asked here, for where
    // usage was last spent
    let last = fsx::read_json(&paths.overlay(), fl);
    ctx.usage.restore_spent(last.as_ref(), &asks.cx_home);
    if asks.net.is_some() || asks.svc.is_some() {
        let now_ms = chrono::Utc::now().timestamp_millis();
        if asks.net.is_some() {
            let cfg = usage::Cfg::of(&ctx.config.mine);
            let home = asks.cx_home.clone();
            asks.st
                .restore(last.as_ref(), cfg, &home, now_ms, rig.env.zone);
        }
        // the service badge's readings, not older than they are shown for
        if let Some(s) = asks.svc.as_mut() {
            s.restore(last.as_ref(), now_ms);
        }
    }
    if has_steps(&lanes)
        && let Some(table) = (rig.seams.procs)()
    {
        let gone = crate::ostep::sweep(paths, me, |pid| table.iter().any(|p| p.pid == pid));
        if !gone.is_empty() {
            log.line(&format!("swept {} step files a gone host left", gone.len()));
        }
    }
    // the switch set by a step since the last pass: config.json read again
    let mut switched = false;
    // on set while a close by hand was on its way: its notice, said once
    // none is (`$ctx.AutoSet`, which -OnCycle keeps while closing)
    let mut notice_later = false;
    // the snapshot's ui.console and ui.consoleWin, as the console last said
    let mut column = console::Seen::default();
    // the cut-off look and the reset ask ([look]); the start's step first,
    // as the PowerShell host's start stands the reply and asks the watcher
    let mut look = look::Look::default();
    look.scanner.settle = rig.settle.then_some(Duration::from_secs(10));
    if rig.own {
        queue(&mut lanes, act::startup_job(&rig.env), paths, log);
    }
    loop {
        // the pager's channel follows config.json (read again only as its
        // write time moves, at most every 10 s)
        rig.pager.refresh(&paths.core.config(), Instant::now(), fl);
        // the card thread's failures, quiet as the PowerShell catch's are
        for l in cards.logs() {
            log.quiet(&l);
        }
        let t0 = Instant::now();
        let now_ms = chrono::Utc::now().timestamp_millis();
        // the verbs as read, in order (`$ctx.Verbs`), and sorted
        let read = cmds.take(paths, now_ms, fl, &mut |l| log.quiet(&l));
        let mut b = verbs::group(read.clone());
        if std::mem::take(&mut switched) {
            b.switch_set();
        }
        // the switch, as Invoke-ChatOverlayCycle sets it at every pass, the
        // first too, and while a close by hand is on its way
        if let Some(a) = &b.auto {
            queue(&mut lanes, act::auto_job(a, shut.on()), paths, log);
        }
        // a config.json that throws as Get-ChatOverlayConfig reads it is
        // the PowerShell pass's error: the config kept, the rest of the pass
        // - its commands too - not run, no snapshot saved
        let mut runs = true;
        if b.reload {
            // the desk device's block, read apart from the typed config (which
            // overlay.json and its vectors carry): an op that changes it
            // appends a `reload`. A stop here can hold the pass up to
            // STOP_WAIT, usually a second, well inside the watchdog's minute
            if let Some(d) = dev.as_mut() {
                d.reload(
                    device::read_want(&paths.core.config(), fl),
                    Instant::now(),
                    &mut |l| log.line(&l),
                );
            }
            match read_config(paths, rig) {
                Some(c) => ctx.config.mine = c,
                None => {
                    log.quiet("pass: config.json cannot be read again - the pass is skipped");
                    runs = false;
                }
            }
        }
        let word = |v: &String| verbs::fold(v.split(' ').next().unwrap_or_default());
        let taken = [
            "hotkey",
            "opened",
            "close",
            "delete",
            "archive",
            "read",
            "unread",
            "snooze",
            "unsnooze",
            "card",
            "reload-answer",
            "config",
            "crash-on",
            "crash-off",
            "phone",
            "console",
            "console-key",
            "console-back",
            "console-ui",
            "queue-show",
            "queue-quiet",
            "queue-hide",
            "auto-chip",
            "continue",
        ];
        let not_yet = b
            .host
            .iter()
            .map(word)
            .filter(|w| !taken.contains(&w.as_str()));
        for w in not_yet {
            log.quiet(&format!("{w}: not taken by the Rust host yet"));
        }
        // the reset ask answered (the Mac's menu, a shell), as the cycle
        // takes it: with the switch on ask or on alone, a bare verb on the
        // keys the last snapshot carried; else left
        if runs
            && let Some(a) = &b.ask
            && look::ask_any(&ctx.config.mine)
        {
            let keys = a.keys.clone().unwrap_or_else(|| look.saved_keys.clone());
            let ask = look.answer_out();
            let job = act::ask_job(a.go, &keys, "mac", &ask, &rig.env);
            if !queue(&mut lanes, job, paths, log) {
                let at = (rig.seams.clock)();
                look.answer_back(true, false, &mut ctx.ask.timer, at);
            }
        }
        let mut snap = None;
        if runs {
            between.commands.hand_on(&b, now_ms);
            let shown = asks.pass(b.refresh, &mut ctx, rig, log);
            snap = one_pass(
                &mut ctx,
                paths,
                rig,
                &between.commands,
                &events,
                shut.on(),
                column,
                shown,
                &mut asks.busy,
                &mut lanes,
                &mut look,
                &mut saves,
                log,
            );
            panics = if snap.is_some() { 0 } else { panics + 1 };
            // a pass that panicked left no scans: the file keeps the last
            if snap.is_some()
                && let Some(e) =
                    keeper.step(&ctx.background.scans, Instant::now(), b.stop || b.restart)
            {
                log.quiet(&e);
            }
            // the ask the pass announced, said now its snapshot is saved
            for b in std::mem::take(&mut look.balloons) {
                events.balloon(&b, now_ms, &mut |l| log.line(&l));
            }
            // a check day: the checker's file compared with this snapshot
            if let (Some(c), Some(s)) = (chk.as_mut(), &snap) {
                let p = Pass::start((rig.seams.clock)(), rig.env.zone);
                c.step(s, &ctx, &p, fl, Instant::now());
            }
            if rig.own
                && let (Some(s), Some(l)) = (&snap, lanes.as_mut())
            {
                own_acts(&mut look, s, &mut ctx, l, paths, rig, log);
            }
            // the watcher the console's answer asked for, followed by a step
            if rig.own
                && has_steps(&lanes)
                && let Some(rq) = con.request.take()
            {
                queue(&mut lanes, act::watch_job(rq.alive, rq.spawned), paths, log);
            }
            // the phone extras, Windows only as the live alerts are, on
            // config.json whole as they read it
            let usage = snap.as_ref().and_then(|s| s.get("header")?.get("usage"));
            // with no steps, only after a pass that gave its snapshot: a pass
            // that keeps failing must not have its clock read out here too
            let may = has_steps(&lanes) || snap.is_some();
            if may && ctx.alerts.want && rig.seams.is_windows {
                let mono = Instant::now();
                let cfg = ctx.alerts.config(&paths.core.config(), mono, fl);
                let wall = (rig.seams.clock)();
                let zone = rig.env.zone;
                if let Some(keys) = extras.due(mono, usage, cfg, paths, now_ms, wall, zone) {
                    let u = usage.cloned().unwrap_or(serde_json::Value::Null);
                    queue(&mut lanes, act::extras_job(u, keys, &rig.env), paths, log);
                }
            }
        }
        beat.beat();
        // the drive under the data folder, 10 s apart: a page to the phone
        // while it can still go out
        disk.look(
            Instant::now(),
            || (rig.disk)(&paths.data()),
            crate::config::disk_limits(
                ctx.alerts.config(&paths.core.config(), Instant::now(), fl),
                fl,
            ),
            &crate::sysinfo::drive_of(&paths.data()),
            // not waited for: the pass goes on, and the pager's thread
            // tries a failed page again by itself
            |p| rig.pager.page(p, crate::pager::NO_WAIT),
        );
        // once an hour, check day or not: what Day B of H7 measures
        if hourly.elapsed() >= rig.sample_every {
            hourly = Instant::now();
            let figures = lanes.as_mut().map(|l| l.take_figures()).unwrap_or_default();
            log.line(&format!(
                "sample private={} threads={} {}",
                crate::sys::own_private_bytes().unwrap_or(0),
                crate::sys::own_threads().unwrap_or(0),
                crate::shadow::step_times(&figures)
            ));
        }
        // The first pass, as PowerShell's host runs it before its loop: the
        // first of stop, restart and close it carries ends the host before
        // the panel starts - a close with no balloon, kept as a stop's is
        if passes == 0 {
            let first = read.iter().find(|v| {
                ["stop", "restart", "close"]
                    .iter()
                    .any(|w| verbs::same(v, w))
            });
            if let Some(v) = first {
                return if verbs::same(v, "stop") {
                    Why::Stop
                } else if verbs::same(v, "restart") {
                    Why::Restart
                } else {
                    Why::Close
                };
            }
        }
        // after the pass, as PowerShell's loop looks: the pass's other
        // verbs have their ids and its snapshot is saved. A restart while a
        // close by hand is on its way is the stop it waits for: the next
        // host would lift the close just made
        if b.stop {
            return Why::Stop;
        }
        if b.restart {
            return if shut.on() { Why::Stop } else { Why::Restart };
        }
        // as -OnCycle: the panel's seen news and done commands dropped,
        // this pass's verbs taken in order, then the pass's memory news -
        // none of it after the first pass, which PowerShell runs before its
        // loop and so before -OnCycle: its other verbs are left, as there
        let after = passes > 0;
        let ui = fsx::read_json(&paths.ui(), fl);
        let at = chrono::Utc::now().timestamp_millis();
        if after {
            events.prune(ui.as_ref(), at, &mut |l| log.quiet(&l));
            between.commands.done(ui.as_ref());
        }
        // this pass's verbs, and --open's with the first
        let mut verbs_now = read.clone();
        if after && std::mem::take(open) {
            verbs_now.push("console".into());
        }
        for v in verbs_now.iter().filter(|_| after) {
            // Closing by hand: the overlay asked for again takes the close
            // back, the panel shown - the hotkey doing no more, as it would
            // unlock the panel just brought back; a console verb then goes
            // on to what it does. Nothing else is taken.
            if shut.on() {
                if !["show", "hotkey", "console", "console-key"]
                    .iter()
                    .any(|w| verbs::same(v, w))
                {
                    continue;
                }
                shut.undo(&mut events);
                between.wake_at = None;
                log.line("the close by hand taken back");
                between.pass_now = true;
                if verbs::same(v, "show") || verbs::same(v, "hotkey") {
                    between.commands.add("show", at);
                    continue;
                }
            }
            // the panel's x, the tray's Quit: the console hidden first, then
            // the close by hand, or the host's end at once where the sign-in
            // cannot be told - so no close is kept, and nothing is said
            if verbs::same(v, "close") {
                con.hide();
                if sign.at().is_none() {
                    return Why::Close;
                }
                log.line("closed by hand, until the next sign-in");
                let end = shut.start(Instant::now(), &mut events, at, &mut |l| log.quiet(&l));
                // the wait between passes ends with the 4 s
                between.wake_at = Some(end);
                between.pass_now = true;
                continue;
            }
            if verbs::same(v, "phone") {
                // always Core's command, the one that puts Windows
                // PowerShell's module path back: the dialog's 5.1 inherits
                // this host's environment, and a host started from pwsh 7
                // hands on pwsh's module path, whose
                // Microsoft.PowerShell.Security 5.1 cannot load - so no
                // secret saves (ConvertTo-SecureString). Under 5.1's own
                // environment the reset sets what was there already.
                let core = chatq_core::time::Flavour::Core;
                console::phone(paths, core, rig.plat.windows, &rig.phone);
                continue;
            }
            // the panel owns whether the queue column is open: the tray's
            // item, chatconsole, --open and the console's own Alt+F4 are
            // handed to it, as the shell's hotkey is
            let to_panel = match verbs::fold(v).as_str() {
                "console" => Some("queue on"),
                "console-key" => Some("queue key"),
                "console-back" => Some("queue off"),
                "hotkey" => Some("hotkey"),
                _ => None,
            };
            if let Some(c) = to_panel {
                between.commands.add(c, at);
                between.pass_now = true;
                continue;
            }
            // and the panel says what becomes of the console's process
            let (word, chat) = v.split_once(' ').unwrap_or((v, ""));
            let how = match verbs::fold(word).as_str() {
                "queue-show" => Some("show"),
                "queue-quiet" => Some("quiet"),
                "queue-hide" => {
                    con.hide();
                    continue;
                }
                _ => None,
            };
            if let Some(how) = how {
                if !con.start(how, at, log) {
                    // nothing to show: the column is not left open
                    between.commands.add("queue off", at);
                    between.pass_now = true;
                } else if !chat.is_empty() {
                    con.pick(chat, at);
                }
                continue;
            }
            // the card, read on its own thread: the row, what the host holds
            // for it and the job whose `j:<id>` is the row's key
            if let Some(rest) = v.strip_prefix("card ") {
                let (key, more) = card::ask_words(rest);
                let row = says::find_row(snap.as_ref(), key).cloned();
                let sid = crate::words::text(row.as_ref().and_then(|r| r.get("sessionId")));
                let rk = crate::words::text(row.as_ref().and_then(|r| r.get("key")));
                let text_in = ctx
                    .text
                    .text
                    .get(&sid)
                    .filter(|_| !sid.is_empty())
                    .map(|t| (t.path.clone(), t.prompt.clone(), t.typed_at));
                let job = ctx
                    .queue
                    .views
                    .iter()
                    .find(|j| {
                        format!("j:{}", crate::words::text(j.job.get("id")))
                            .eq_ignore_ascii_case(&rk)
                    })
                    .map(|j| j.job.clone());
                // the chat the console picked, on no row of the snapshot: its
                // row says where its transcript is, as a job's file does
                let (row, job) = match row {
                    Some(r) => (Some(r), job),
                    None => {
                        let r = card::written(paths)
                            .filter(|r| crate::words::text(r.get("key")) == key);
                        (r.clone(), r)
                    }
                };
                cards.ask(card::Ask {
                    key: key.to_string(),
                    row,
                    inp: card::source::SourceIn { text: text_in, job },
                    more,
                });
                continue;
            }
            // the Slint console's Continue ([Invoke-ChatConsoleContinue]
            // (src/console.ps1 (gone at C5)) as D28 has it done): the chats its keys name
            // found in this host's own look, the job an answer to the reset
            // ask, so the ask is kept out while it runs; none found is a
            // stale answer, the console redrawn
            if let Some(arg) = v.strip_prefix("continue ") {
                let wanted: Vec<String> = arg
                    .split(',')
                    .filter(|k| !k.is_empty())
                    .map(str::to_string)
                    .collect();
                let pick = look.choose(&wanted);
                if pick.items.is_empty() {
                    con.send("answer stale");
                    continue;
                }
                let items = pick.items.iter().map(crate::ask::step_row).collect();
                let ask = look.answer_out();
                let job = act::continue_job(
                    items,
                    &pick.keys,
                    &ask,
                    (pick.restart, pick.missing),
                    &rig.env,
                );
                if !queue(&mut lanes, job, paths, log) {
                    let at = (rig.seams.clock)();
                    look.answer_back(true, false, &mut ctx.ask.timer, at);
                }
                continue;
            }
            // a verb the host acts on, run as a step, said when it ends
            if let Some(j) = act::job(v, snap.as_ref(), &ctx, &rig.env) {
                queue(&mut lanes, j, paths, log);
                continue;
            }
            let w: Vec<&str> = v.split(' ').collect();
            // the row menu's, done here at once; the next pass shows it.
            // The `len` guards matter: this loop is not under catch_unwind,
            // and a bare verb gets past verbs::verb_of
            if matches!(w[0], "read" | "unread" | "snooze" | "unsnooze")
                && w.len() == if w[0] == "snooze" { 3 } else { 2 }
            {
                let now = (rig.seams.clock)();
                if row_menu_verb(
                    &w,
                    &mut ctx,
                    (snap.as_ref(), before.as_ref()),
                    (now, rig.env.zone, at),
                    &mut events,
                    log,
                ) {
                    between.pass_now = true;
                }
                continue;
            }
            if w[0] != "opened" || !verbs::fold(v).starts_with("opened ") {
                continue;
            }
            let Some(o) = says::opened(&w[1..], snap.as_ref(), before.as_ref()) else {
                continue;
            };
            if let Some(l) = &o.log {
                log.line(l);
            }
            if let Some(sid) = &o.read {
                ctx.unread.unread.remove(sid);
            }
            if let Some(bl) = &o.balloon {
                events.balloon(bl, at, &mut |l| log.quiet(&l));
            }
            events.said(&o.said, &o.about, at, &mut |l| log.quiet(&l));
            between.pass_now = true;
        }
        // the console told when the config was read again, as its look
        // follows it - a setting's own once its step has saved it
        if after && read.iter().any(|v| verbs::same(v, "reload")) {
            con.send("reload");
        }
        if steps_ended(
            &mut lanes,
            &mut ctx,
            &mut events,
            con,
            paths,
            rig,
            log,
            &mut switched,
            &mut notice_later,
            &mut extras,
            &mut look,
            shut.on(),
            &mut between.commands,
            &mut code,
        ) | asks.ended(&ctx, rig, log)
        {
            between.pass_now = true;
        }
        // the console's word: whether it shows and its window, for the
        // panel to hold the column by - and its process gone untold, so the
        // panel does not go on saying the column is open
        let cs = if after {
            let cs = con.update(at, &paths.console_ui(), fl, &mut events, log);
            if cs.gone {
                between.commands.add("queue off", at);
                between.pass_now = true;
            }
            if (cs.shown, cs.win) != (column.shown, column.win) {
                column = cs;
                between.pass_now = true;
            }
            cs
        } else {
            console::Seen::default()
        };
        if notice_later && !shut.on() {
            notice_later = false;
            queue(&mut lanes, act::notice_job(), paths, log);
        }
        if after && snap.is_some() {
            before = snap;
        }
        let who: Vec<&str> = [
            (life::under_way(ui.as_ref(), at), "the panel"),
            (shut.on(), "a close by hand"),
            (cs.under_way, "the console"),
        ]
        .into_iter()
        .filter_map(|(on, w)| on.then_some(w))
        .collect();
        // not while a close by hand is on its way, whose balloon would drop
        // this one's: the news kept, and said once the close is taken back
        if after && !shut.on() {
            events::show_memory(
                &mut events,
                ctx.mem.news.take(),
                std::mem::take(&mut ctx.leaks.news),
                at,
                &mut |l| log.quiet(&l),
            );
            for s in std::mem::take(&mut look.held_say) {
                act::say(&mut events, &s, at, &mut |l| log.quiet(&l));
            }
        }
        // the close's 4 s are up, the commands read once more
        if shut.due(Instant::now()) {
            return Why::Close;
        }
        // PowerShell's loop says a pass's error and goes on, so a close on
        // its way still ends as the close: here too, kept, rather than a
        // relaunch whose start would lift it
        if panics >= PANICS {
            log.line(&format!("{PANICS} passes in a row panicked - stopping"));
            return if shut.on() { Why::Close } else { Why::Panics };
        }
        if passes == 0 {
            if let Err(why) = panel.start(Instant::now()) {
                return Why::Panel(why);
            }
            if let Some(c) = chk.as_mut() {
                c.start(Instant::now());
            }
        } else {
            match panel.look(Instant::now()) {
                Look::Running => {}
                Look::Again(code) => {
                    log.line(&format!("the panel exited ({code}) - starting it again"))
                }
                Look::Hung(hung) => {
                    log.line(&format!(
                        "the panel did not answer for {} s - ended, starting it again",
                        hung.as_secs()
                    ));
                    // the host goes on: not waited for
                    rig.pager
                        .page(dying::panel_hung(hung), crate::pager::NO_WAIT);
                }
                Look::Fuse(why) => {
                    log.line("the panel keeps exiting - stopping");
                    return Why::Panel(why);
                }
            }
        }
        // the desk device's link: started when wanted, started again after an
        // exit with a wait of its own, never a reason for the host to end
        if let Some(d) = dev.as_mut() {
            d.look(Instant::now(), &mut |l| log.line(&l));
        }
        // not while a close by hand is on its way: the host ends in its 4 s
        if let Some(d) = daily.as_mut()
            && !shut.on()
        {
            d.look(Instant::now(), (rig.seams.clock)(), &mut |l| log.line(&l));
        }
        passes += 1;
        if rig.max_passes > 0 && passes >= rig.max_passes {
            return Why::Max;
        }
        // the limit read on a look only: the Rust host's own unless
        // config.json names overlay.restartMB (due::limit)
        let mem_due = mem
            .after_pass(chrono::Local::now().naive_local(), rig.private_mb, || {
                let restart_mb = crate::words::ps_int(chatq_core::json::get(
                    Some(&ctx.config.mine),
                    "restartMB",
                ));
                due::limit(
                    fsx::read_json(&paths.core.config(), fl).as_ref(),
                    restart_mb,
                )
            })
            .map(str::to_string);
        // neither restart while the panel says something is under way - each
        // said once, and taken anyway once held CODE_WAIT_MAX, as an
        // under-way that never clears kept a host on code every step refused
        // (and a pointer at rest, a grown one from giving its memory back).
        // Not looked at while a close by hand is on its way: the host ends
        // in its 4 s, and the next start looks
        let now = Instant::now();
        let due = if shut.on() {
            None
        } else {
            code.due(now, || life::new_version(paths, version))
        };
        match due {
            Some(v) => {
                let (go, line) = held.due(&v, &who, now, rig.code_wait_max);
                if let Some(l) = line {
                    log.line(&l);
                }
                if go {
                    return Why::Restart;
                }
            }
            None => held.clear(),
        }
        let (go, line) = mem_held.due(
            mem_due.is_some() && !shut.on(),
            &who,
            now,
            rig.code_wait_max,
        );
        if let Some(l) = line {
            log.line(&l);
        }
        if go {
            if let Some(why) = &mem_due {
                log.line(why);
            }
            return Why::Memory;
        }
        if std::mem::take(&mut between.pass_now) {
            continue;
        }
        let until = between
            .wake_at
            .map_or(t0 + rig.every, |w| w.min(t0 + rig.every));
        // a step's end, too, ends the wait: what it said goes at once
        while !cmds.waiting(paths) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            std::thread::sleep(left.min(rig.wake));
            if steps_ended(
                &mut lanes,
                &mut ctx,
                &mut events,
                con,
                paths,
                rig,
                log,
                &mut switched,
                &mut notice_later,
                &mut extras,
                &mut look,
                shut.on(),
                &mut between.commands,
                &mut code,
            ) | asks.ended(&ctx, rig, log)
            {
                break;
            }
        }
    }
}

/// What the loop keeps from one pass to the next for the panel
/// ([Invoke-ChatOverlayCollectLoop](src/overlay-data.ps1)'s $Ctx).
#[derive(Default)]
struct Between {
    /// the snapshot's `commands`
    commands: verbs::CommandList,
    /// the next pass at once, no wait: something for the panel to have now
    pass_now: bool,
    /// the wait between passes ends here if sooner (`$Ctx.WakeAt`), one past
    /// giving none, as PowerShell's; set to the close by hand's end and
    /// cleared by its undo, as Start-ChatOverlayHeadlessClose and
    /// Undo-ChatOverlayHeadlessClose do
    wake_at: Option<Instant>,
}

/// config.json as the passes read it ([Get-ChatOverlayConfig](src/overlay-data.ps1)):
/// at the host's start and at each `reload`; a file missing or unreadable
/// is the defaults. None where Get-ChatOverlayConfig would throw.
pub(crate) fn read_config<S: PanelSpawn>(
    paths: &OverlayPaths,
    rig: &Rig<S>,
) -> Option<serde_json::Value> {
    read_overlay_config(&paths.core.config(), rig.plat, rig.env.fl).map(|c| config_value(&c))
}

/// One pass and its snapshot saved, its `commands` and `events` the
/// host's, `ui.closing` whether a close by hand is on its way (the panel
/// hides meanwhile), `ui.console` and `ui.consoleWin` whether the console
/// shows and its window (`column`), usage's asks as `usage` shows them, the jobs it found
/// answered given to a step to close, under `catch_unwind`: the snapshot,
/// or None after a panic, which is said (once in [QUIET]), the pass's state
/// started afresh on the config it ran on. The pass's busy and Codex busy,
/// for the next asks, left in `busy`.
#[allow(clippy::too_many_arguments)]
fn one_pass<S: PanelSpawn>(
    ctx: &mut Ctx,
    paths: &OverlayPaths,
    rig: &Rig<S>,
    commands: &verbs::CommandList,
    events: &events::Events,
    closing: bool,
    column: console::Seen,
    usage: usage::Shown,
    busy: &mut (bool, bool),
    lanes: &mut Option<act::Lanes>,
    look: &mut look::Look,
    saves: &mut dying::SaveWatch,
    log: &mut HostLog,
) -> Option<serde_json::Value> {
    let mut header = serde_json::Map::new();
    header.insert("usageWhy".into(), usage.why);
    header.insert("liveHold".into(), usage.hold);
    header.insert("keychainHeld".into(), usage.keychain);
    let service = usage.service;
    let tokens = usage.tokens;
    // the scan that ended since the last pass lands in the context, where
    // the pass reads it as it reads the rest ([look::Look::scanner])
    let landed = rig.own && land(ctx, look, log);
    let ps = PsInputs {
        ui: serde_json::json!({ "closing": closing, "console": column.shown,
            "consoleWin": column.win, "spin": usage.spin }),
        header,
        usage: usage.adopted,
        ask_limited: rig.own,
        native_look: rig.own,
        worker: rig.own,
        scan_out: look.scanner.busy(),
        landed,
        look_errors: look.errors.clone(),
        ask_out: rig.own && look.ask_out(),
        tokens,
        ..PsInputs::default()
    };
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let p = Pass::start((rig.seams.clock)(), rig.env.zone);
        pass(ctx, &ps, paths, &p, &rig.seams, &rig.env)
    }));
    let mut out = match run {
        Ok(out) => out,
        Err(e) => {
            let msg = e
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            log.quiet(&format!("pass: panicked: {msg}"));
            // the live alerts' memory too: started afresh, a chat already
            // alerted about would be one change from its alert again
            let mine = std::mem::take(&mut ctx.config.mine);
            let dir = ctx.hostwork.dir.take();
            let alerts = std::mem::take(&mut ctx.alerts);
            // and the snoozed chats, or a panic would wake them all
            let snooze = std::mem::take(&mut ctx.snooze);
            // and the lines said, which the step holds the same set of
            let said = ctx.lookq.said.clone();
            // and where usage was last spent, the gauges' reason to show
            let spent = std::mem::take(&mut ctx.usage.spent);
            // the pickup log is read again from the host's start
            let started = ctx.feed.start;
            *ctx = Ctx::default();
            ctx.feed.start = started;
            ctx.lookq.said = said;
            ctx.usage.spent = spent;
            ctx.config.mine = mine;
            ctx.hostwork.dir = dir;
            ctx.alerts = alerts;
            ctx.snooze = snooze;
            return None;
        }
    };
    *busy = (out.busy, out.cx_busy);
    if rig.own {
        after_look(&mut out, ctx, look, paths, rig, lanes, log);
    }
    for l in &out.logs {
        log.quiet(l);
    }
    for l in &out.said {
        log.line(l);
    }
    if !out.answered.is_empty() {
        let ids = std::mem::take(&mut out.answered);
        act::answered_sent(ctx, &ids);
        // the close is native: only with no lanes at all is it not run
        if lanes.is_none() {
            act::answered_back(ctx, &ids, false, chrono::Local::now().naive_local());
        }
        queue(lanes, act::answered_job(ids), paths, log);
    }
    // each due alert to its job, which sends it
    for c in &out.alerts {
        let auto = ctx
            .auto
            .states
            .get(&c.sid)
            .map(|s| serde_json::json!({ "state": s.state, "at": s.at, "tag": s.tag }));
        let job = act::alert_job(c, ctx, auto.as_ref(), &rig.env);
        let follow = job.follow.clone();
        // refused here, it never reaches the lanes' lost jobs below, and the
        // pass has settled its chat already: offered again as they are
        if !queue(lanes, job, paths, log) {
            act::not_answered(ctx, &follow);
        }
    }
    // the answered jobs and live alerts dropped or never started, this
    // pass's or earlier
    if let Some(l) = lanes.as_mut() {
        for f in l.lost() {
            act::not_answered(ctx, &f);
            // a look-queue step never run: its set may be sent again
            if f == act::Follow::LookQueue {
                ctx.lookq.forget();
            }
            // an answer never sent leaves the ask as it was
            if f == act::Follow::AskAnswer {
                let at = (rig.seams.clock)();
                look.answer_back(true, false, &mut ctx.ask.timer, at);
            }
        }
    }
    // in their places in the snapshot, which render leaves empty: the
    // events as they stand before this pass's news, which the next carries;
    // and the service badge, its notes after the pass's own
    crate::service::stamp(&mut out.snap, service, rig.env.zone);
    out.snap["commands"] = commands.value();
    out.snap["events"] = events.value();
    // `pickups` and the rows' `sameFile`, each only when there is one
    ctx.feed
        .stamp(&mut out.snap, (rig.seams.clock)(), rig.env.zone);
    match serde_json::to_string(&out.snap) {
        Ok(text) => {
            match fsx::save_text(&paths.overlay(), &text) {
                Ok(()) => saves.saved(),
                Err(e) => {
                    log.quiet(&format!("save: {e}"));
                    // a full drive pages at once, any other failure on the
                    // third pass in a row: by the pager, which writes nothing,
                    // and which the pass does not wait for
                    if let Some(p) = saves.failed(&e) {
                        rig.pager.page(p, crate::pager::NO_WAIT);
                    }
                }
            }
        }
        Err(e) => log.quiet(&format!("save: {e}")),
    }
    Some(out.snap)
}

/// A scan that ended since the last pass, landed in the context: its rows,
/// caches, restart state and answered marks, as the cycle's look leaves
/// them ([lookscan]). A scan that did not come back (past 30 s, or its
/// thread panicked) leaves the rows there were and says why in the error,
/// its caches lost. A scan that began before the last answer ended keeps
/// its caches and not its rows, and the look is due again at once. Whether
/// rows landed, for the pass.
fn land(ctx: &mut Ctx, look: &mut look::Look, log: &mut HostLog) -> bool {
    let Some((started, got)) = look.scanner.poll(crate::ostep::STEP_MAX) else {
        return false;
    };
    let r = match got {
        Ok(r) => r,
        Err(e) => {
            look.errors = vec![e];
            return false;
        }
    };
    if r.took_ms > look::SLOW_SCAN_MS {
        log.quiet(&format!("look: the scan took {} ms", r.took_ms));
    }
    ctx.cut.cache = r.cut_cache;
    ctx.cut.reads = r.reads;
    ctx.hostwork.alive = r.host_alive;
    if !look.takes(started) {
        let rows = std::mem::take(&mut ctx.restart.scan);
        ctx.restart = r.restart;
        ctx.restart.scan = rows;
        ctx.cut.cadence.now();
        return false;
    }
    let mut errors = Vec::new();
    match r.cut {
        Ok(rows) => ctx.cut.scan = rows,
        Err(e) => errors.push(e),
    }
    errors.extend(r.restart_err);
    look.errors = errors;
    ctx.restart = r.restart;
    ctx.ask.asked = Some(r.asked);
    if r.pending {
        ctx.cut.cadence.again(r.mono_ms + look::AGAIN_MS);
    }
    look.shown = None;
    true
}

/// What the host does with a pass's look: the ask it made kept for the
/// answers, the scan it asked for started, the ask announced, the
/// candidates it found sent to the `look-queue` step ([crate::lookqueue]).
fn after_look<S: PanelSpawn>(
    out: &mut crate::cycle::PassOut,
    ctx: &mut Ctx,
    look: &mut look::Look,
    paths: &OverlayPaths,
    rig: &Rig<S>,
    lanes: &mut Option<act::Lanes>,
    log: &mut HostLog,
) {
    look.cut = out.cutoff.clone();
    look.ask = out.ask.clone();
    match &out.ask {
        Some(a) => {
            look.saved_keys = a.keys.clone();
            look.ask_step = a.to_step_json(rig.env.zone);
        }
        None => {
            look.saved_keys.clear();
            look.ask_step = serde_json::Value::Null;
        }
    }
    if let Some(job) = out.scan.take()
        && let Err(e) = look.scanner.start(job)
    {
        log.quiet(&format!("look: {e}"));
        look.errors = vec![e];
    }
    if let Some(a) = &out.ask {
        announce(a, ctx, look, paths, rig, log);
    }
    if let Some(mut c) = out.look_queue.take() {
        for l in &c.logs {
            log.quiet(l);
        }
        // the host's own code needs no steps; a job that needs one anyway
        // ([act::needs_step]) where there is none is not queued, quietly: the
        // lane would drop it, log it and free the guard, each look again
        let free = lanes
            .as_ref()
            .is_some_and(|l| !l.has(|f| *f == act::Follow::LookQueue));
        if c.any() && free {
            let mut args = c.args();
            args["procs"] =
                serde_json::json!((rig.seams.procs)().map(|t| crate::ostep::procs_arg(&t)));
            args["claudeHome"] = rig.env.claude_home.to_string_lossy().into_owned().into();
            let job = act::look_queue_job(args);
            if lanes
                .as_ref()
                .is_some_and(|l| l.has_steps() || !l.native_needs_step(&job))
            {
                queue(lanes, job, paths, log);
            }
        }
        // the 5-minute guard and the crash rows taken out are settled only
        // by a job that is queued: one dropped, for a lane busy or stalled
        // or no steps, loses no continue
        if c.any()
            && lanes
                .as_ref()
                .is_some_and(|l| l.has(|f| *f == act::Follow::LookQueue))
        {
            c.queued(ctx);
        } else {
            c.restore(ctx);
        }
    }
}

/// An ask said once for each cut-off in it, across restarts too (the
/// `.shown` marks): the log's line, the balloon (made here, said by the
/// loop), the keys on the phone's list where it sends live alerts. As the
/// cycle's `$Ctx.AskNews` and the act-look step did.
fn announce<S: PanelSpawn>(
    a: &crate::ask::Ask,
    ctx: &Ctx,
    look: &mut look::Look,
    paths: &OverlayPaths,
    rig: &Rig<S>,
    log: &mut HostLog,
) {
    let dir = paths.auto_dir();
    let now = (rig.seams.clock)();
    let shown = look
        .shown
        .get_or_insert_with(|| crate::marks::keys(&dir, ".shown", now));
    let new: Vec<String> = a
        .keys
        .iter()
        .filter(|k| !shown.contains_key(k))
        .cloned()
        .collect();
    if new.is_empty() {
        return;
    }
    crate::marks::add_shown(&dir, &new);
    for k in &new {
        shown.insert(k.clone(), ());
    }
    let zone = rig.env.zone;
    let wall = zone.wall(now);
    let n = a.items.len();
    let ids: Vec<String> = a
        .items
        .iter()
        .map(|c| c.id.chars().take(8).collect())
        .collect();
    let at = a
        .resets_at
        .map(|r| crate::words::clock_time(r, wall))
        .unwrap_or_default();
    let after = if a.restart <= 0 {
        format!("the {at} reset")
    } else if a.restart >= n as i64 {
        "a VS Code restart".to_string()
    } else {
        format!("the {at} reset and a VS Code restart")
    };
    log.line(&format!(
        "ask: {n} cut-off chat{} can continue after {after} - {}",
        if n == 1 { "" } else { "s" },
        ids.join(" ")
    ));
    let j = a.to_json(zone);
    let names: Vec<String> = a
        .items
        .iter()
        .take(3)
        .map(|c| crate::words::format_title(&c.title, 40))
        .collect();
    let mut list = names.join(", ");
    if n > 3 {
        list += &format!(" and {} more", n - 3);
    }
    let mut b = events::Balloon::new(format!(
        "{} can continue: {list}. Click to see them.",
        crate::notes::ask_count(&j)
    ));
    b.title = format!("Mk.5 - {}", crate::notes::ask_head(&j, now, zone));
    b.ms = 10000;
    b.kind = "ask".into();
    b.keys = a.keys.clone();
    look.balloons.push(b);
    if ctx.alerts.want && rig.seams.is_windows {
        look.phone.add(&new);
    }
}

/// The host's own acts after a pass that saved its snapshot ([look]): the
/// ask continued at its deadline (overlay.askAutoSeconds), and its phone
/// alert once you are away.
#[allow(clippy::too_many_arguments)]
fn own_acts<S: PanelSpawn>(
    look: &mut look::Look,
    snap: &serde_json::Value,
    ctx: &mut Ctx,
    l: &mut act::Lanes,
    paths: &OverlayPaths,
    rig: &Rig<S>,
    log: &mut HostLog,
) {
    let fl = rig.env.fl;
    let mono = Instant::now();
    // the pass's clock, as the cycle's $now
    let now_ms = (rig.seams.clock)().timestamp_millis();
    let header = snap.get("header");
    let phone = ctx.alerts.want && rig.seams.is_windows;
    let deadline = header.and_then(|h| h.get("ask")?.get("deadline")?.as_i64());
    // the continue starts a watcher and PowerShell's answer to it, so with no
    // PowerShell it is left to the panel
    if l.has_steps() && deadline.is_some_and(|d| now_ms >= d) && look::ask_any(&ctx.config.mine) {
        let keys = look.saved_keys.clone();
        let ask = look.answer_out();
        l.add(
            act::ask_job(true, &keys, "timer", &ask, &rig.env),
            paths,
            &mut |s| log.line(&s),
        );
    }
    // the ask on the phone, once you are away; its other gates, Send-
    // ChatqResetAskAlert's 'off', here, so none of it starts a step
    if phone && !l.has(|f| matches!(f, act::Follow::AskPhone(_))) {
        let asked = look.saved_keys.clone();
        let cfg = ctx.alerts.config(&paths.core.config(), mono, fl).clone();
        let goes = crate::phone::channel(&cfg)
            && crate::phone::live_alerts_on(&cfg)
            && crate::phone::event_on(&cfg, "limited");
        if !goes {
            look.phone.clear();
        }
        let away =
            || crate::phone::phone_away(&cfg, fl, &crate::sys::idle_seconds).unwrap_or(false);
        if let Some(keys) = look.phone.due(&asked, mono, away) {
            let mut j = act::phone_job(keys, &look.ask_step, &rig.env);
            j.args["idleSeconds"] = crate::sys::idle_seconds().into();
            // with no steps, only what the host does itself: a config only
            // PowerShell reads leaves the keys for a later host
            if l.has_steps() || !l.native_needs_step(&j) {
                l.add(j, paths, &mut |s| log.line(&s));
            }
        }
    }
}

/// A verb's job to its lane ([act::Lanes::add]); with no steps to run it,
/// its failure logged. The lanes' own lines are logged every time, never
/// quieted: each is one job's or one stall turn's, and two drops of the
/// same verb read alike. Whether it was given to a lane.
fn queue(
    lanes: &mut Option<act::Lanes>,
    j: act::Job,
    paths: &OverlayPaths,
    log: &mut HostLog,
) -> bool {
    match lanes {
        // a native job needs no steps, but where it is the step's after all
        // ([act::needs_step]), as a chip's is for a jobs folder that will
        // not list
        Some(l) if l.has_steps() || (j.run != act::Run::Step && !l.native_needs_step(&j)) => {
            l.add(j, paths, &mut |s| log.line(&s));
            true
        }
        _ => {
            log.quiet(&format!("{}: helper step off - no steps here", j.prefix()));
            false
        }
    }
}

/// There are steps to run: the lanes were given a PowerShell. What
/// `lanes.is_some()` meant while only steps ran in them.
fn has_steps(lanes: &Option<act::Lanes>) -> bool {
    lanes.as_ref().is_some_and(|l| l.has_steps())
}

// Deferred: DEFERRED.md "The unread dot lives in the overlay's memory"
/// The row menu's `read`, `unread`, `snooze <key> <word>` and `unsnooze`,
/// each done at once with `w` its words: a dot cleared or set, a chat hidden
/// until its time ([crate::snooze]) and said so, or brought back. `rows`
/// are this pass's snapshot and the pass before's, `when` the clock, the
/// zone and the verb's epoch ms. Whether it changed anything - the next
/// pass is due then; one it refused is logged quietly.
fn row_menu_verb(
    w: &[&str],
    ctx: &mut Ctx,
    (snap, before): (Option<&serde_json::Value>, Option<&serde_json::Value>),
    (now, zone, at): (chatq_core::time::Instant, chatq_core::time::Zone, i64),
    events: &mut events::Events,
    log: &mut HostLog,
) -> bool {
    use crate::types::wall_of_ms;
    let (verb, key) = (w[0], w[1]);
    let short = |sid: &str| sid.chars().take(8).collect::<String>();
    if verb == "snooze" {
        let Some(row) = says::find_row(snap, key).or_else(|| says::find_row(before, key)) else {
            log.quiet(&format!("snooze: {key}: no chat row"));
            return false;
        };
        let field = |k: &str| crate::words::text(chatq_core::json::get(Some(row), k));
        let (sid, title) = (field("sessionId"), field("title"));
        let until = crate::snooze::until_of(w[2], now, zone);
        let (Some(until), false) = (
            until,
            sid.is_empty() || ["job", crate::tasks::KIND].contains(&field("kind").as_str()),
        ) else {
            log.quiet(&format!("snooze: {key}: no chat row to snooze"));
            return false;
        };
        let was = ctx
            .unread
            .last_status
            .get(&sid)
            .cloned()
            .unwrap_or_default();
        if let Some(e) = ctx.snooze.add(&sid, &title, until, &was) {
            log.line(&e);
        }
        log.line(&format!("snooze: {} for {}", short(&sid), w[2]));
        if let Some(u) = wall_of_ms(until, zone) {
            let s = says::snooze_say(&title, u, zone.wall(now));
            events.said(&s, key, at, &mut |l| log.quiet(&l));
        }
        return true;
    }
    let sid = says::sid_of(
        key,
        says::find_row(snap, key).or_else(|| says::find_row(before, key)),
    );
    if sid.is_empty() {
        log.quiet(&format!("{verb}: {key}, for a row with no chat"));
        return false;
    }
    match verb {
        "read" => {
            ctx.unread.unread.remove(&sid);
        }
        // live chats and open tabs: update_unread keeps no dot past both
        "unread"
            if ctx.unread.last_status.contains_key(&sid)
                || says::find_row(snap, key)
                    .is_some_and(|r| r.get("tab").and_then(|t| t.as_bool()) == Some(true)) =>
        {
            ctx.unread.unread.insert(sid.as_str(), ());
        }
        "unread" => {
            log.quiet(&format!("unread: {}: not a live chat", short(&sid)));
            return false;
        }
        _ => {
            if !ctx.snooze.chats.contains_key(&sid) {
                log.quiet(&format!("unsnooze: {}: not snoozed", short(&sid)));
                return false;
            }
            if let Some(e) = ctx.snooze.remove(&sid) {
                log.line(&e);
            }
        }
    }
    log.line(&format!("{verb}: {}", short(&sid)));
    true
}

/// The steps that ended carried into the host ([act::apply]): whether one
/// wants the next pass at once. A switch set is left in `switched`, and
/// what becomes of its notice in `notice_later`; a setting's step's end
/// tells the console `reload`, as the PowerShell host tells it after a
/// pass's `config`. The look's and the ask's ([own_ended]): their news
/// held while `closing`, a close by hand on its way; a stale answer
/// shows the panel opened out.
#[allow(clippy::too_many_arguments)]
fn steps_ended<S: PanelSpawn>(
    lanes: &mut Option<act::Lanes>,
    ctx: &mut Ctx,
    events: &mut events::Events,
    con: &mut console::Console,
    paths: &OverlayPaths,
    rig: &Rig<S>,
    log: &mut HostLog,
    switched: &mut bool,
    notice_later: &mut bool,
    extras: &mut extras::Extras,
    look: &mut look::Look,
    closing: bool,
    commands: &mut verbs::CommandList,
    code: &mut life::VersionLook,
) -> bool {
    let Some(l) = lanes.as_mut() else {
        return false;
    };
    let mut now = false;
    // every time, as in [queue]
    for mut e in l.poll(paths, &mut |s| log.line(&s)) {
        let at = chrono::Utc::now().timestamp_millis();
        if e.done.answer.reason().is_some_and(|r| life::refused(&r)) {
            code.soon();
        }
        if closing
            && matches!(
                e.job.follow,
                act::Follow::LookQueue | act::Follow::AskAnswer
            )
            && let chatq_core::step::Answer::Ok(a) = &mut e.done.answer
        {
            look.held_say.append(&mut a.say);
        }
        let r = act::apply(
            &e,
            ctx,
            events,
            at,
            &mut || read_config(paths, rig),
            &mut |s| log.quiet(&s),
        );
        if e.job.follow == act::Follow::Config {
            con.send("reload");
        }
        if let (act::Follow::Extras(keys), chatq_core::step::Answer::Ok(_)) =
            (&e.job.follow, &e.done.answer)
        {
            extras.weighed(keys);
        }
        now |= r.pass_now;
        *switched |= r.switch;
        if let Some(n) = r.notice {
            *notice_later = n;
        }
        if rig.own {
            own_ended(
                &e,
                look,
                ctx,
                (rig.seams.clock)(),
                crate::queue::slots(paths, &rig.env),
            );
        }
        if let Some(stale) = look.answered.take() {
            if stale {
                commands.add("show", at);
                commands.add("expand", at);
            }
            con.send(if stale { "answer stale" } else { "answer" });
            now = true;
        }
        // after its `answer`, which redraws: what the console's Continue did
        if let Some((warn, said)) = look.said.take() {
            con.send(&format!("say {} {said}", if warn { "warn" } else { "dim" }));
        }
    }
    now
}

/// A step's end followed up for the look ([look]): the look again at once
/// after a `look-queue` step that queued, an answer, a setting, a chip or a
/// crash verb carried out; the queue read again after the ones that change
/// it; an answer's end given to the ask ([look::Look::answer_back]); the
/// phone's keys done with unless it waits. `clock` is the pass's clock,
/// `slots` the N the watcher runs with (the words a Continue says).
fn own_ended(
    e: &act::Ended,
    look: &mut look::Look,
    ctx: &mut Ctx,
    clock: chatq_core::time::Instant,
    slots: u32,
) {
    use chatq_core::step::Answer;
    let done = matches!(&e.done.answer, Answer::Ok(a) if a.done);
    match &e.job.follow {
        act::Follow::LookQueue if done => {
            ctx.queue.sig = None;
            ctx.cut.cadence.now();
        }
        // a step that failed or gave no answer did nothing with its set: the
        // next landed scan may send it again. One that answered and queued
        // nothing keeps the guard: PowerShell disagreeing with Rust is no loop
        act::Follow::LookQueue if !matches!(&e.done.answer, Answer::Ok(_)) => ctx.lookq.forget(),
        act::Follow::AskAnswer => {
            let mut stale = false;
            if let Answer::Ok(a) = &e.done.answer {
                stale = chatq_core::json::truthy(a.request.get("stale"));
                look.answered = Some(stale);
            }
            let source = e.job.args.get("source").and_then(|s| s.as_str());
            let timer = source == Some("timer");
            look.answer_back(stale, timer, &mut ctx.ask.timer, clock);
            // the console's Continue says what it did, as the status line
            // of `Invoke-ChatConsoleContinue` does; a stale
            // answer is the console's own words
            if source == Some("console") && !stale {
                look.said = Some(match &e.done.answer {
                    Answer::Ok(a) => continue_said(&a.request, &e.job.args, slots),
                    other => (
                        true,
                        format!(
                            "the continue did not run - {}",
                            other.reason().unwrap_or_default()
                        ),
                    ),
                });
            }
            ctx.cut.cadence.now();
            ctx.queue.sig = None;
        }
        act::Follow::AskPhone(keys) => {
            if let Answer::Ok(a) = &e.done.answer {
                look.phone
                    .said(keys, &crate::words::text(a.request.get("said")));
            }
        }
        act::Follow::Auto | act::Follow::Crash | act::Follow::Config | act::Follow::Chip
            if done =>
        {
            ctx.cut.cadence.now();
        }
        _ => {}
    }
}

/// What the console's Continue says once its job has ended, as
/// `Invoke-ChatConsoleContinue` sets its status: the words
/// of [crate::words::continue_say] for what was queued and what had a job
/// already, then each failure, a key the pass no longer has among them;
/// warned when there is one. On one line, as the console reads it.
fn continue_said(
    request: &serde_json::Value,
    args: &serde_json::Value,
    slots: u32,
) -> (bool, String) {
    let n = |k: &str| request.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
    let mut fails: Vec<String> = request
        .get("fails")
        .and_then(|f| f.as_array())
        .map(|a| a.iter().map(|f| crate::words::text(Some(f))).collect())
        .unwrap_or_default();
    let missing = args.get("missing").and_then(|m| m.as_i64()).unwrap_or(0);
    if missing > 0 {
        fails.push(format!("{missing} not on the list any more"));
    }
    let say = crate::words::continue_say(
        n("queued"),
        n("had"),
        chatq_core::json::truthy(args.get("restart")),
        slots,
    );
    let said = if fails.is_empty() {
        say
    } else {
        format!("{say}; {}", fails.join("; "))
    };
    (!fails.is_empty(), said.replace(['\r', '\n'], " "))
}

/// Usage's asks in the loop: their state ([usage::UsageAsk]), their lane,
/// the homes they ask under, and the last pass's busy and Codex busy; and
/// the service badge's poll ([crate::service::Poll]), which has a lane of
/// its own; and the token sums' thread ([tokens::Tokens]), likewise.
struct Asks {
    st: usage::UsageAsk,
    net: Option<usage::Net>,
    svc: Option<crate::service::Poll>,
    tokens: Option<tokens::Tokens>,
    claude_home: String,
    cx_home: String,
    busy: (bool, bool),
}

impl Asks {
    fn new<S: PanelSpawn>(rig: &Rig<S>, paths: &OverlayPaths) -> Asks {
        let env = &rig.env;
        Asks {
            st: usage::UsageAsk::default(),
            net: rig.net.as_ref().map(usage::Net::new),
            svc: rig
                .service
                .as_ref()
                .map(|k| crate::service::Poll::new(k.clone(), paths.core.config())),
            tokens: rig.tokens.then(|| {
                tokens::Tokens::start(
                    env.claude_home.join("projects"),
                    paths.data(),
                    env.fl,
                    env.zone,
                    tokens::EVERY,
                )
            }),
            claude_home: env.claude_home.to_string_lossy().into_owned(),
            cx_home: chatq_core::blockscan::home_dir(
                "codex",
                &env.codex_home.to_string_lossy(),
                &env.user_home,
            ),
            busy: (false, false),
        }
    }

    /// The config's flags, all off with no lane to ask in.
    fn cfg(&self, ctx: &Ctx) -> usage::Cfg {
        let c = usage::Cfg::of(&ctx.config.mine);
        if self.net.is_some() { c } else { c.off() }
    }

    /// At a pass, before it runs, on the real clock (the pass's own may
    /// panic, which only its `catch_unwind` takes): a refresh asked for
    /// taken, the asks due
    /// started - one that does not start each asked provider's failure -
    /// and what the pass shows of them.
    fn pass<S: PanelSpawn>(
        &mut self,
        refresh: bool,
        ctx: &mut Ctx,
        rig: &Rig<S>,
        log: &mut HostLog,
    ) -> usage::Shown {
        let zone = rig.env.zone;
        let now = zone.wall(chrono::Utc::now());
        let cfg = self.cfg(ctx);
        if refresh {
            self.st.request(now, cfg, &mut ctx.usage);
        }
        let cred = || usage::cred_stamp(&rig.env.claude_home);
        self.st.relogin(now, cfg, cred);
        if let Some(n) = self.net.as_mut().filter(|n| n.free()) {
            let newest = ctx.usage.codex_files.first().map(|f| zone.wall(f.1));
            let (busy, cx_busy) = self.busy;
            let ask = self.st.due(now, cfg, busy, cx_busy, newest, zone);
            if ask.any()
                && let Err((unstarted, why)) = n.start(ask, &self.claude_home, &self.cx_home)
            {
                for l in self
                    .st
                    .take(now, cfg, unstarted, &Err(why), &self.cx_home, cred, zone)
                {
                    log.quiet(&l);
                }
            }
        }
        let mut shown = self.st.shown(now, cfg, zone);
        // the service badge: a poll started if one is due, what it holds
        if let Some(s) = self.svc.as_mut() {
            let now_ms = chrono::Utc::now().timestamp_millis();
            say(s.tick(now_ms, &self.cx_home), log);
            shown.service = s.value(now_ms);
        }
        // the token sums: the ones that ended taken in, the last good held
        if let Some(t) = self.tokens.as_mut() {
            t.poll(log);
            shown.tokens = t.value().cloned();
        }
        shown
    }

    /// The ask that ended since the last look taken in: whether one did,
    /// for the next pass at once.
    fn ended<S: PanelSpawn>(&mut self, ctx: &Ctx, rig: &Rig<S>, log: &mut HostLog) -> bool {
        // the status read first, ahead of the net lane's early return
        let svc = self.svc.as_mut().is_some_and(|s| {
            let got = s.land(chrono::Utc::now().timestamp_millis());
            let changed = got.changed;
            say(got, log);
            changed
        });
        let cfg = self.cfg(ctx);
        let Some(n) = self.net.as_mut() else {
            return svc;
        };
        let Some((ask, got)) = n.poll() else {
            return svc;
        };
        let zone = rig.env.zone;
        let now = zone.wall(chrono::Utc::now());
        let cred = || usage::cred_stamp(&rig.env.claude_home);
        for l in self.st.take(now, cfg, ask, &got, &self.cx_home, cred, zone) {
            log.quiet(&l);
        }
        true
    }
}

/// The loop's end, however it ends: an ask still out stopped with it.
impl Drop for Asks {
    fn drop(&mut self) {
        if let Some(n) = self.net.as_mut() {
            n.stop();
        }
        if let Some(s) = self.svc.as_mut() {
            s.stop();
        }
        if let Some(t) = self.tokens.as_mut() {
            t.stop();
        }
    }
}

/// What the service badge's poll said, to the log: a change of its trouble
/// as a line, a failed read quiet.
fn say(lines: crate::service::Lines, log: &mut HostLog) {
    for l in &lines.said {
        log.line(l);
    }
    for l in &lines.quiet {
        log.quiet(l);
    }
}

fn relaunch<S: PanelSpawn>(rig: &Rig<S>, paths: &OverlayPaths, open: bool, log: &HostLog) {
    // the panel has gone, so no write of its own meets this one. The real
    // clock, not the rig's seam: the next host's start reads the same
    let _ = close::hand_off(
        &paths.state(),
        chrono::Utc::now().timestamp_millis(),
        rig.env.fl,
    );
    if let Err(e) = (rig.relaunch)(paths, open) {
        log.line(&format!("the next overlay did not start: {e}"));
    }
}

/// data/logs/overlay.log, as [Write-ChatOverlayLog](src/overlay-data.ps1)
/// writes it through Add-ChatqLogLine: a local `o` stamp, two spaces, the
/// line; UTF-8, `\n`; moved to overlay.log.1 past 1 MB.
pub struct HostLog {
    path: PathBuf,
    seen: HashMap<String, Instant>,
}

impl HostLog {
    pub fn new(path: PathBuf) -> HostLog {
        HostLog {
            path,
            seen: HashMap::new(),
        }
    }

    /// Every time: Write-ChatOverlayLog -Always.
    pub fn line(&self, text: &str) {
        if let Some(d) = self.path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() > ROLL) {
            let mut old = self.path.clone().into_os_string();
            old.push(".1");
            let _ = std::fs::rename(&self.path, old);
        }
        let stamp = crate::shadow::stamp(&chrono::Local::now());
        let _ = fsx::append(&self.path, &format!("{stamp}  {text}\n"));
    }

    /// [HostLog::line] at most once in [QUIET].
    fn quiet(&mut self, text: &str) {
        let now = Instant::now();
        if self.seen.get(text).is_some_and(|t| now - *t < QUIET) {
            return;
        }
        if self.seen.len() >= 500 {
            self.seen.retain(|_, t| now - *t < QUIET);
        }
        self.seen.insert(text.to_string(), now);
        self.line(text);
    }
}

impl<S: PanelSpawn> PanelSpawn for &S {
    type Child = S::Child;
    fn spawn(&self, since: i64) -> io::Result<S::Child> {
        (**self).spawn(since)
    }
}

/// Where the host's tests keep their folders: `test-data/<pid>` in the
/// target folder of the test binary running them. It was one
/// native/target/test-data for every run, so two runs at once (two
/// sessions) wiped each other's folder of the same name as a test began: a
/// switch read "ask" for "on", a lock was held. The folders of runs over
/// an hour ago are swept as a run first asks.
#[cfg(test)]
pub(crate) fn test_data() -> PathBuf {
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let exe = std::env::current_exe().expect("the test binary's path");
        let deps = exe.parent().expect("the deps folder");
        let all = deps.parent().expect("the target folder").join("test-data");
        let hour = Duration::from_secs(3600);
        for e in std::fs::read_dir(&all).into_iter().flatten().flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|a| a > hour));
            if old
                && e.file_name()
                    .to_string_lossy()
                    .bytes()
                    .all(|b| b.is_ascii_digit())
            {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        all.join(std::process::id().to_string())
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::time::Flavour;
    use panel::PanelChild;
    use serde_json::Value;
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    fn look_queue_ended(answer: chatq_core::step::Answer<act::Acted>) -> act::Ended {
        act::Ended {
            job: act::look_queue_job(serde_json::json!({})),
            done: crate::ostep::Done {
                n: 1,
                op: "look-queue".into(),
                code: 0,
                ms: 1,
                peak: None,
                cpu: None,
                answer,
                killed: None,
            },
            stall: false,
        }
    }

    /// A look-queue step that failed or gave no answer did nothing with its
    /// set, so it may be sent again at the next landed scan; one that
    /// answered and queued nothing keeps the 5-minute guard.
    #[test]
    fn a_look_queue_step_that_failed_frees_its_set_and_one_that_queued_nothing_does_not() {
        use chatq_core::step::Answer;
        let look = &mut look::Look::default();
        let clock = chrono::Utc::now();
        for (answer, freed) in [
            (Answer::Failed("x".into()), true),
            (Answer::NoAnswer(-1), true),
            (Answer::Ok(act::Acted::default()), false),
        ] {
            let mut ctx = Ctx::default();
            ctx.lookq.record("k", 0);
            own_ended(&look_queue_ended(answer), look, &mut ctx, clock, 1);
            assert_eq!(ctx.lookq.allows("k", 1_000), freed);
        }
    }

    struct Child {
        exit: bool,
        /// the verb written again at each look, and how often
        again: Option<(PathBuf, &'static str, Rc<RefCell<u32>>)>,
        cmd: PathBuf,
        /// one written at each look, in turn ("" for none that look)
        later: Rc<RefCell<std::collections::VecDeque<&'static str>>>,
        /// one run at each look, in turn ([Scripted::hooks])
        hooks: Hooks,
        /// its place saved as it goes ([Scripted::place])
        place: Option<(PathBuf, &'static str)>,
        /// what Windows says of its windows ([Scripted::hung])
        hung: bool,
    }

    /// A test's checks and writes, one a look: a pass's hook, as the
    /// PowerShell suite's HsConPlan.
    type Hooks = Rc<RefCell<std::collections::VecDeque<Box<dyn FnOnce()>>>>;

    fn write_verb(cmd: &Path, v: &str) -> io::Result<()> {
        fsx::append(
            cmd,
            &format!("{} {v}\n", life::utc_stamp(chrono::Utc::now())),
        )
    }

    impl PanelChild for Child {
        fn exited(&mut self) -> Option<i32> {
            if let Some((cmd, v, n)) = &self.again {
                write_verb(cmd, v).unwrap();
                *n.borrow_mut() += 1;
            }
            let next = self.later.borrow_mut().pop_front();
            if let Some(v) = next.filter(|v| !v.is_empty()) {
                write_verb(&self.cmd, v).unwrap();
            }
            let hook = self.hooks.borrow_mut().pop_front();
            if let Some(h) = hook {
                h();
            }
            self.exit.then_some(3)
        }
        fn stop(&mut self, _: Duration) {
            if let Some((p, text)) = &self.place {
                std::fs::write(p, text).unwrap();
            }
        }
        fn hung(&mut self) -> bool {
            self.hung
        }
    }

    /// A panel that, as it starts, writes `verb` for the host - at each
    /// look too where `again`, and `later`'s in turn - or exits at once;
    /// its starts counted.
    struct Scripted {
        cmd: PathBuf,
        verb: Option<&'static str>,
        exit: bool,
        again: Option<Rc<RefCell<u32>>>,
        later: Rc<RefCell<std::collections::VecDeque<&'static str>>>,
        hooks: Hooks,
        /// overlay-state.json as the panel writes it as it is told to go
        place: Option<(PathBuf, &'static str)>,
        /// Windows calls its window not responding
        hung: bool,
        starts: Rc<RefCell<u32>>,
    }

    impl PanelSpawn for Scripted {
        type Child = Child;
        fn spawn(&self, _: i64) -> io::Result<Child> {
            *self.starts.borrow_mut() += 1;
            if let Some(v) = self.verb {
                write_verb(&self.cmd, v)?;
            }
            let again = match (self.verb, &self.again) {
                (Some(v), Some(n)) => Some((self.cmd.clone(), v, n.clone())),
                _ => None,
            };
            Ok(Child {
                exit: self.exit,
                again,
                cmd: self.cmd.clone(),
                later: self.later.clone(),
                hooks: self.hooks.clone(),
                place: self.place.clone(),
                hung: self.hung,
            })
        }
    }

    struct Setup {
        data: PathBuf,
        paths: OverlayPaths,
        /// how many times the next host was started
        relaunched: Rc<RefCell<u32>>,
        /// each relaunch's `open`
        opened_on: Rc<RefCell<Vec<bool>>>,
        starts: Rc<RefCell<u32>>,
        /// the stand-in consoles ([console::tests::Spawner])
        console: console::tests::Spawner,
    }

    fn setup(name: &str) -> Setup {
        let d = test_data().join(name);
        let _ = std::fs::remove_dir_all(&d);
        let data = d.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(d.join("claude")).unwrap();
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        Setup {
            data,
            paths,
            relaunched: Rc::default(),
            opened_on: Rc::default(),
            starts: Rc::default(),
            console: console::tests::Spawner::default(),
        }
    }

    fn rig(s: &Setup, verb: Option<&'static str>, exit: bool, max: u32) -> Rig<Scripted> {
        let root = s.data.parent().unwrap();
        let env = Env {
            claude_home: root.join("claude"),
            codex_home: root.join("codex"),
            copilot_home: root.join("copilot"),
            user_home: root.to_path_buf(),
            ..Env::real(Flavour::Desktop)
        };
        let r = s.relaunched.clone();
        let o2 = s.opened_on.clone();
        Rig {
            seams: Seams {
                // the machine's own process table, memory walk and window
                // lookups cost more the more tests run at once, and no
                // test here is about them
                procs: Box::new(|| Some(Vec::new())),
                foreground: Box::new(|| 0),
                commit: Box::new(|| None),
                sums: Box::new(|| Ok(None)),
                sys: Box::new(|_| None),
                // no sender of the machine's: a test that wants to see one
                // asked for records it ([senders])
                sender: std::sync::Arc::new(|_, _| Ok(())),
                ..Seams::real()
            },
            env,
            plat: Plat {
                windows: cfg!(windows),
                mac: false,
            },
            panel: Scripted {
                cmd: s.paths.cmd(),
                verb,
                exit,
                again: None,
                later: Rc::default(),
                hooks: Rc::default(),
                place: None,
                hung: false,
                starts: s.starts.clone(),
            },
            relaunch: Box::new(move |_, o| {
                *r.borrow_mut() += 1;
                o2.borrow_mut().push(o);
                Ok(())
            }),
            every: Duration::from_millis(40),
            wake: Duration::from_millis(10),
            watchdog: false,
            max_passes: max,
            version_every: VERSION_EVERY,
            version_hold: VERSION_HOLD,
            code_wait_max: CODE_WAIT_MAX,
            sample_every: HOURLY,
            mem: None,
            private_mb: || None,
            sign_in: || None,
            steps: None,
            console: Box::new(s.console.clone()),
            phone: Box::new(|_, _| Ok(())),
            open: false,
            net: None,
            service: None,
            tokens: false,
            own: false,
            check: None,
            daily: None,
            device: None,
            settle: true,
            pager: crate::pager::Pager::offline(),
            disk: |_| None,
            panel_hung_after: panel::HUNG_AFTER,
        }
    }

    fn log(s: &Setup) -> String {
        std::fs::read_to_string(s.paths.overlay_log()).unwrap_or_default()
    }

    /// The panel's next look held until `ready`. A native job runs on a
    /// thread of its own, and a pass that said something is followed by the
    /// next at once, so a rig's few passes can all be over before the job
    /// has written (a loaded machine): the one look the job was queued
    /// before waits, and the passes after it have its end to take.
    fn hold_look_until(r: &Rig<Scripted>, ready: impl Fn() -> bool + 'static) {
        r.panel.hooks.borrow_mut().push_back(Box::new(move || {
            let t = Instant::now();
            while !ready() && t.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(5));
            }
        }));
    }

    /// `path` holds JSON where `field` of it is `want`.
    fn json_says(path: &Path, field: impl Fn(&Value) -> &Value, want: Value) -> bool {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| *field(&v) == want)
    }

    #[test]
    fn a_stop_ends_it_in_order_its_files_gone_and_no_relaunch() {
        let s = setup("collect-host-stop");
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, Some("stop"), false, 0),
        );
        assert_eq!(why, Why::Stop);
        let snap: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.overlay()).unwrap()).unwrap();
        assert_eq!(snap["pid"], serde_json::json!(std::process::id()));
        assert!(snap["at"].is_i64());
        assert!(!s.paths.pid().exists());
        assert!(!s.paths.cmd().exists());
        assert!(!fsx::lock_held(&s.paths.lock()));
        assert_eq!(*s.relaunched.borrow(), 0);
        let st = Starts::read(&s.paths.host_starts());
        assert_eq!(st.starts.len(), 1);
        assert!(st.starts[0].clean);
        assert_eq!(st.starts[0].version, "0.11.22");
        let l = log(&s);
        let me = std::process::id();
        assert!(
            l.contains(&format!("  overlay {me} started (0.11.22, rust)\n")),
            "{l}"
        );
        assert!(
            l.contains(&format!("  overlay {me} stopped (stop)\n")),
            "{l}"
        );
    }

    /// A rig whose check day is on, its checker the console tests' stand-in.
    fn check_rig(s: &Setup, max: u32) -> Rig<Scripted> {
        use console::ConsoleSpawn;
        let mut r = rig(s, None, false, max);
        let sp = s.console.clone();
        r.check = Some(Box::new(move || sp.spawn("check")));
        r
    }

    fn check_log(s: &Setup) -> String {
        std::fs::read_to_string(s.paths.check_log()).unwrap_or_default()
    }

    #[test]
    fn a_check_day_starts_the_checker_after_the_panel_and_stops_it_with_the_host() {
        let s = setup("collect-host-check-day");
        let r = check_rig(&s, 3);
        let starts = r.panel.starts.clone();
        // the checker's file a gone one left is not compared
        std::fs::create_dir_all(s.paths.check_json().parent().unwrap()).unwrap();
        std::fs::write(s.paths.check_json(), "{}").unwrap();
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(*starts.borrow(), 1);
        let rec = s.console.rec.borrow();
        assert_eq!(rec.spawns, ["check"]);
        // told to go with the host, its file removed
        assert!(
            rec.lines.contains(&"4101 closed".to_string()),
            "{:?}",
            rec.lines
        );
        assert!(!s.paths.check_json().exists());
        assert!(log(&s).contains("  check: on - the PowerShell checker beside this host\n"));
        assert!(
            check_log(&s).contains("  check: started 4101\n"),
            "{}",
            check_log(&s)
        );
        // no check day: no checker
        let s = setup("collect-host-check-off");
        assert_eq!(
            host(
                &s.data.to_string_lossy(),
                "0.11.22",
                rig(&s, None, false, 3)
            ),
            Why::Max
        );
        assert!(s.console.rec.borrow().spawns.is_empty());
        assert!(!s.paths.check_log().exists());
    }

    #[test]
    fn a_sample_line_is_logged_each_period_check_day_or_not() {
        for (name, on) in [
            ("collect-host-sample-off", false),
            ("collect-host-sample-on", true),
        ] {
            let s = setup(name);
            let mut r = if on {
                check_rig(&s, 4)
            } else {
                rig(&s, None, false, 4)
            };
            r.sample_every = Duration::ZERO;
            host(&s.data.to_string_lossy(), "0.11.22", r);
            let l = log(&s);
            assert!(l.contains("  sample private="), "{l}");
            assert!(l.contains(" threads="), "{l}");
            // the default period is an hour: none in a short run
            let s = setup(name);
            let r = if on {
                check_rig(&s, 3)
            } else {
                rig(&s, None, false, 3)
            };
            host(&s.data.to_string_lossy(), "0.11.22", r);
            assert!(!log(&s).contains("  sample private="), "{}", log(&s));
        }
    }

    #[test]
    fn the_daily_pass_is_started_by_the_first_pass_once_chosen_and_not_otherwise() {
        use daily::tests::{Day, Spawner};
        for (name, on) in [
            ("collect-host-daily-on", true),
            ("collect-host-daily-off", false),
        ] {
            let s = setup(name);
            Day {
                paths: s.paths.clone(),
            }
            .choose(on);
            let sp = Spawner::default();
            let mut r = rig(&s, None, false, 3);
            r.daily = Some(sp.spawn());
            assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
            let root = s.paths.core.root.clone();
            let started = sp.starts.borrow();
            if on {
                // once: the next look is an hour on
                assert_eq!(
                    *started,
                    [["backup", "run", "--quiet", "--root", root.as_str()]]
                );
                assert!(
                    log(&s).contains("  backup: the daily pass started\n"),
                    "{}",
                    log(&s)
                );
            } else {
                assert!(started.is_empty());
                assert!(!log(&s).contains("backup:"), "{}", log(&s));
            }
        }
        // a rig with no pass to start (the default) starts none
        let s = setup("collect-host-daily-none");
        assert_eq!(
            host(
                &s.data.to_string_lossy(),
                "0.11.22",
                rig(&s, None, false, 3)
            ),
            Why::Max
        );
        assert!(!log(&s).contains("backup:"), "{}", log(&s));
    }

    #[test]
    fn a_checker_snapshot_that_differs_is_logged_in_overlay_check_log() {
        let s = setup("collect-host-check-diff");
        let r = check_rig(&s, 7);
        std::fs::create_dir_all(s.paths.check_json().parent().unwrap()).unwrap();
        // the checker's word, fresh at each look the panel is given
        for _ in 0..5 {
            let p = s.paths.check_json();
            r.panel.hooks.borrow_mut().push_back(Box::new(move || {
                let at = chrono::Utc::now().timestamp_millis();
                std::fs::write(
                    &p,
                    serde_json::json!({ "pid": 77, "at": at, "zzz": 1 }).to_string(),
                )
                .unwrap();
            }));
        }
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let l = check_log(&s);
        assert_eq!(l.matches("  diff zzz ps=1 rust=(none)\n").count(), 1, "{l}");
        // the host's own log stays free of it
        assert!(!log(&s).contains("zzz"), "{}", log(&s));
    }

    #[test]
    fn a_restart_starts_the_next_through_the_launcher() {
        let s = setup("collect-host-restart");
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, Some("restart"), false, 0),
        );
        assert_eq!(why, Why::Restart);
        assert_eq!(*s.relaunched.borrow(), 1);
        assert!(Starts::read(&s.paths.host_starts()).starts[0].clean);
    }

    #[test]
    fn a_restart_stamps_the_handoff_for_the_next_start_and_a_stop_does_not() {
        let s = setup("collect-host-handoff");
        // a hide by hand, as the panel saved it, shown by a fresh start
        std::fs::write(s.paths.state(), r#"{"x":5,"hidden":true}"#).unwrap();
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, None, false, 1),
        );
        assert_eq!(why, Why::Max);
        assert!(json_says(
            &s.paths.state(),
            |v| &v["hidden"],
            serde_json::json!(false)
        ));
        // a restart, the panel hidden by hand while it ran and saving its
        // place as it is told to go: the hide kept, stamped for the next start
        let before = chrono::Utc::now().timestamp_millis();
        let mut r = rig(&s, Some("restart"), false, 0);
        r.panel.place = Some((s.paths.state(), r#"{"x":5,"hidden":true}"#));
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Restart);
        let st: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.state()).unwrap()).unwrap();
        assert_eq!(st["x"], 5);
        assert_eq!(st["hidden"], true);
        assert!(st["handoff"].as_i64().unwrap() >= before, "{st}");
        // the next start, the stamp fresh: the hide kept, the stamp gone
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, None, false, 1),
        );
        assert_eq!(why, Why::Max);
        let st: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.state()).unwrap()).unwrap();
        assert_eq!(st, serde_json::json!({ "x": 5, "hidden": true }));
        // a stop: no stamp
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, Some("stop"), false, 0),
        );
        assert_eq!(why, Why::Stop);
        assert!(json_says(&s.paths.state(), |v| &v["handoff"], Value::Null));
    }

    #[test]
    fn an_ask_verb_with_no_steps_is_answered_by_the_host() {
        let s = setup("collect-host-other-verb");
        let mut r = rig(&s, Some("ask-go k1"), false, 5);
        let again = Rc::new(RefCell::new(0u32));
        r.panel.again = Some(again.clone());
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Max);
        // asked at the start and at each look after: taken many times
        assert!(*again.borrow() >= 3, "{}", again.borrow());
        // there is no ask: each is stale, the host's own, and says nothing
        let l = log(&s);
        assert!(!l.contains("helper step off"), "{l}");
        assert!(!l.contains("ask: "), "{l}");
        assert!(queued_jobs(&s).is_empty());
        assert!(!l.contains("not taken"), "{l}");
        // nor is it the panel's
        assert_eq!(snap(&s)["commands"], serde_json::json!([]));
    }

    #[test]
    fn an_ask_verb_with_the_switch_off_is_left_unsaid() {
        let s = setup("collect-host-ask-off");
        std::fs::write(s.paths.core.config(), r#"{"autoContinue":"off"}"#).unwrap();
        let (r, ins) = step_rig(&s, "ask-go k1", 4, ostep_max(), |_| act::fake::Plan {
            out: act::fake::answer(true, serde_json::json!([])),
            ends: Some(Duration::ZERO),
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(
            ins.borrow().iter().all(|i| i["op"] != "ask-answer"),
            "{:?}",
            ins.borrow()
        );
        assert!(!log(&s).contains("reset ask"), "{}", log(&s));
    }

    /// A chat the usage limit cut off, its reset an hour behind: the
    /// transcript the scan reads, its id, and the key of the ask about it.
    fn limit_chat(s: &Setup) -> (String, String) {
        limit_chat_ago(s, 70, 60, "C:\\w")
    }

    /// [limit_chat], cut off `cut` minutes ago, its reset `reset` minutes
    /// behind, in the folder `cwd`.
    fn limit_chat_ago(s: &Setup, cut: i64, reset: i64, cwd: &str) -> (String, String) {
        let id = "a1000000-0000-4000-8000-000000000001".to_string();
        let dir = s.data.parent().unwrap().join("claude/projects/g");
        std::fs::create_dir_all(&dir).unwrap();
        let now = chrono::Utc::now();
        let line = serde_json::json!({
            "type": "assistant", "uuid": "u1", "cwd": cwd, "isApiErrorMessage": true,
            "timestamp": (now - chrono::Duration::minutes(cut))
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            "message": { "role": "assistant",
                "content": [{ "type": "text", "text": "You've hit your usage limit" }] },
            "quotaLimits": { "resetsAt": (now - chrono::Duration::minutes(reset)).timestamp() },
        });
        std::fs::write(dir.join(format!("{id}.jsonl")), format!("{line}\n")).unwrap();
        let key = format!("{id}_u1");
        (id, key)
    }

    /// A rig whose own acts run, its steps answering as `plan` says, its
    /// clock `ahead` seconds on.
    fn own_rig(
        s: &Setup,
        verb: &'static str,
        max: u32,
        plan: impl Fn(&Value) -> act::fake::Plan + 'static,
    ) -> (Rig<Scripted>, act::fake::Ins, Rc<std::cell::Cell<i64>>) {
        let (mut r, ins) = step_rig(s, verb, max, ostep_max(), plan);
        r.own = true;
        let ahead = Rc::new(std::cell::Cell::new(0i64));
        let a = ahead.clone();
        r.seams.clock = Box::new(move || chrono::Utc::now() + chrono::Duration::seconds(a.get()));
        (r, ins, ahead)
    }

    fn ops(ins: &act::fake::Ins) -> Vec<String> {
        ins.borrow()
            .iter()
            .map(|i| crate::words::text(i.get("op")))
            .collect()
    }

    /// Steps that all answer done, and nothing else.
    fn all_done(_: &Value) -> act::fake::Plan {
        act::fake::Plan {
            out: act::fake::answer(true, serde_json::json!([])),
            ends: Some(Duration::ZERO),
        }
    }

    #[test]
    fn the_start_stands_the_reply_then_the_scan_lands_in_the_pass() {
        let s = setup("collect-host-look");
        let (id, key) = limit_chat(&s);
        let (r, ins, _) = own_rig(&s, "hide", 10, all_done);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // no step at all: the look is the host's own, and so is a start with
        // no reply standing to keep
        assert_eq!(ops(&ins), Vec::<String>::new());
        // what the scan found in the snapshot as the cycle's: the row, the ask
        let sn = snap(&s);
        assert_eq!(sn["header"]["ask"]["keys"], serde_json::json!([key]));
        let rows = sn["rows"].as_array().unwrap();
        assert!(
            rows.iter()
                .any(|r| r["status"] == "cutoff" && r["sessionId"] == id.as_str()),
            "{rows:?}"
        );
        assert_eq!(sn["header"]["error"], Value::Null);
    }

    /// [limit_chat] in a folder that is there, so that a continue queues, and
    /// data/watcher.lock held, so that the watcher reads as running and none
    /// is waited for. The lock holds while the file lives.
    fn askable_chat(s: &Setup) -> (String, String, std::fs::File) {
        let work = s.data.parent().unwrap().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let (id, key) = limit_chat_ago(s, 70, 60, &work.to_string_lossy());
        let lock = chatq_core::fsx::try_lock(&s.paths.core.lock()).expect("the watcher's lock");
        (id, key, lock)
    }

    /// The host's own continue of `id`, from `source`: the one job, its
    /// marker, its log line and its balloon.
    fn continued_by_the_host(s: &Setup, id: &str, key: &str, source: &str) {
        let jobs = queued_jobs(s);
        assert_eq!(jobs.len(), 1, "{jobs:?}");
        assert_eq!(jobs[0]["sessionId"], id);
        assert_eq!(jobs[0]["kind"], "continue");
        let marker = s.paths.auto_dir().join(format!("{key}.json"));
        let m: Value = serde_json::from_str(&std::fs::read_to_string(marker).unwrap()).unwrap();
        assert_eq!(m["answer"], "continue");
        assert_eq!(m["source"], source);
        assert_eq!(m["seq"], serde_json::json!([jobs[0]["seq"]]));
        let l = log(s);
        let line = format!("ask: continued 1 - #{}\n", jobs[0]["seq"]);
        assert_eq!(l.matches(&line).count(), 1, "{l}");
        let ev = snap(s)["events"].clone();
        assert!(
            ev.as_array().unwrap().iter().any(|e| e["text"]
                == "queued 1 continue ahead of the prompts waiting - it goes when its limit is over"),
            "{ev}"
        );
    }

    #[test]
    fn a_minute_on_the_scan_runs_again_and_a_bare_go_answers_the_keys_shown() {
        let s = setup("collect-host-look-go");
        let (id, key, _lock) = askable_chat(&s);
        let (r, ins, ahead) = own_rig(&s, "hide", 12, all_done);
        let a = ahead.clone();
        let hooks: Vec<Box<dyn FnOnce()>> = vec![
            Box::new(|| {}),
            Box::new(|| {}),
            Box::new(move || a.set(61)),
        ];
        r.panel.hooks.borrow_mut().extend(hooks);
        r.panel
            .later
            .borrow_mut()
            .extend(["", "", "", "", "ask-go"]);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // the host's own: no step
        assert_eq!(ops(&ins), Vec::<String>::new());
        continued_by_the_host(&s, &id, &key, "mac");
        assert!(!log(&s).contains("ask: no answer"), "{}", log(&s));
    }

    #[test]
    fn the_ask_is_continued_at_its_deadline_by_its_timer() {
        let s = setup("collect-host-ask-timer");
        std::fs::write(
            s.paths.core.config(),
            r#"{"overlay":{"askAutoSeconds":30}}"#,
        )
        .unwrap();
        let (id, key, _lock) = askable_chat(&s);
        let (r, ins, ahead) = own_rig(&s, "hide", 12, all_done);
        let a = ahead.clone();
        let hooks: Vec<Box<dyn FnOnce()>> = vec![
            Box::new(|| {}),
            Box::new(|| {}),
            Box::new(|| {}),
            Box::new(move || a.set(31)),
        ];
        r.panel.hooks.borrow_mut().extend(hooks);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(ops(&ins), Vec::<String>::new());
        continued_by_the_host(&s, &id, &key, "timer");
        let l = log(&s);
        assert_eq!(
            l.matches("ask: no answer in 30 s - continuing them (overlay.askAutoSeconds)")
                .count(),
            1,
            "{l}"
        );
    }

    /// A continue the lane cannot take - the step's, for a jobs folder that
    /// will not list, with no steps here - leaves the ask as it was.
    #[test]
    fn an_ask_continue_that_cannot_be_queued_puts_the_ask_back() {
        let s = setup("collect-host-ask-go-not-queued");
        let (_, key) = limit_chat(&s);
        unlistable_queue(&s);
        let mut r = rig(&s, None, false, 12);
        r.own = true;
        // once the ask is in the header
        r.panel
            .later
            .borrow_mut()
            .extend(["", "", "", "", "ask-go"]);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let l = log(&s);
        assert_eq!(
            l.matches("reset ask: helper step off - no steps here")
                .count(),
            1,
            "{l}"
        );
        assert_eq!(snap(&s)["header"]["ask"]["keys"], serde_json::json!([key]));
        assert!(!s.paths.auto_dir().join(format!("{key}.json")).exists());
    }

    /// The phone's alert is the host's own, with a PowerShell or with none;
    /// a config.json only PowerShell reads has the step, and with no steps
    /// the keys wait.
    #[test]
    fn the_ask_announced_goes_to_the_phone_once_and_not_with_no_channel() {
        let ok: &[u8] = br#"{"ntfy":"topic","phoneWhilePresent":true}"#;
        let none: &[u8] = br#"{"phoneWhilePresent":true}"#;
        // a byte that is no UTF-8: it reads, only repaired
        let lossy: &[u8] = b"{\"ntfy\":\"topic\",\"phoneWhilePresent\":true,\"x\":\"\xff\"}";
        for (name, cfg, steps, sent, stepped) in [
            ("collect-host-ask-phone", ok, true, 1, 0),
            ("collect-host-ask-nophone", none, true, 0, 0),
            ("collect-host-ask-phone-none", ok, false, 1, 0),
            ("collect-host-ask-phone-ps", lossy, true, 0, 1),
            ("collect-host-ask-phone-ps-none", lossy, false, 0, 0),
        ] {
            let s = setup(name);
            std::fs::write(s.paths.core.config(), cfg).unwrap();
            let (_, key) = limit_chat(&s);
            let (mut r, ins, _) = own_rig(&s, "hide", 10, |i| act::fake::Plan {
                out: match i["op"].as_str() {
                    Some("ask-phone") => Some(
                        serde_json::json!({ "v": 1, "ok": true, "error": null, "w": null,
                            "result": { "done": true, "say": [], "request": { "said": "sent" } } })
                        .to_string(),
                    ),
                    _ => act::fake::answer(true, serde_json::json!([])),
                },
                ends: Some(Duration::ZERO),
            });
            if !steps {
                r.steps = None;
            }
            // the ask's phone alert is the Windows host's alone, on any runner
            r.seams.is_windows = true;
            let _started = senders(&mut r);
            assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
            let ins = ins.borrow();
            let ph: Vec<&Value> = ins.iter().filter(|i| i["op"] == "ask-phone").collect();
            assert_eq!(ph.len(), stepped, "{name}: {ins:?}");
            if stepped == 1 {
                assert_eq!(ph[0]["args"]["keys"], serde_json::json!([key]));
                assert_eq!(ph[0]["args"]["ask"]["keys"], serde_json::json!([key]));
            }
            let l = log(&s);
            assert_eq!(
                l.matches("phone: reset alert for 1 chat handed to the outbox")
                    .count(),
                sent,
                "{name}: {l}"
            );
            let files = std::fs::read_dir(s.paths.data().join("outbox")).map_or(0, |d| d.count());
            assert_eq!(files, sent, "{name}");
            assert!(!l.contains("phone: helper step off"), "{name}: {l}");
        }
    }

    #[test]
    fn an_ask_is_announced_once_in_the_log_a_balloon_and_a_shown_mark() {
        let s = setup("collect-host-ask-announce");
        let (_, key) = limit_chat(&s);
        let (r, _, _) = own_rig(&s, "hide", 10, all_done);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let l = log(&s);
        assert_eq!(
            l.matches("ask: 1 cut-off chat can continue after the ")
                .count(),
            1,
            "{l}"
        );
        assert!(l.contains(" reset - a1000000\n"), "{l}");
        assert!(s.paths.auto_dir().join(format!("{key}.shown")).is_file());
        let ev = std::fs::read_to_string(s.paths.events()).unwrap();
        assert_eq!(ev.matches("can continue: ").count(), 1, "{ev}");
        assert!(ev.contains("1 chat it cut off can continue: "), "{ev}");
    }

    /// The job files in the queue folder, parsed.
    fn queued_jobs(s: &Setup) -> Vec<Value> {
        let Ok(rd) = std::fs::read_dir(s.paths.core.queue_dir()) else {
            return Vec::new();
        };
        let mut v: Vec<Value> = rd
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
            .filter_map(|f| serde_json::from_str(&std::fs::read_to_string(f.path()).ok()?).ok())
            .collect();
        v.sort_by_key(|j| crate::words::text(j.get("id")));
        v
    }

    #[test]
    fn a_landing_with_a_candidate_writes_the_continue_in_the_host_and_starts_no_step() {
        let s = setup("collect-host-look-queue-native");
        std::fs::write(s.paths.core.config(), r#"{"autoContinue":"on"}"#).unwrap();
        // on since 3 hours: the chat was cut off after, and is not late
        let since = (chrono::Utc::now() - chrono::Duration::hours(3))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        std::fs::write(
            s.paths.core.auto_state(),
            serde_json::json!({ "v": 1, "since": since, "noticed": true, "told": false,
                "chats": {}, "streak": {} })
            .to_string(),
        )
        .unwrap();
        // in a folder that exists, as the job's `cwd` must
        let work = s.data.parent().unwrap().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let (id, _) = limit_chat_ago(&s, 10, 5, &work.to_string_lossy());
        let (r, ins, ahead) = own_rig(&s, "hide", 14, all_done);
        let a = ahead.clone();
        // a minute on, and two: the look comes again, within the 5 minutes
        let hooks: Vec<Box<dyn FnOnce()>> = vec![
            Box::new(|| {}),
            Box::new(|| {}),
            Box::new(|| {}),
            Box::new(move || a.set(61)),
            Box::new(|| {}),
            Box::new(|| {}),
        ];
        r.panel.hooks.borrow_mut().extend(hooks);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // no step at all: not the look-queue's, nor any other
        assert_eq!(ops(&ins), Vec::<String>::new());
        // the job is written, once: the look that comes a minute on finds
        // the chat busy and a marker standing, and the same set is not sent
        // again within 5 minutes (lookqueue::Guard)
        let jobs = queued_jobs(&s);
        assert_eq!(jobs.len(), 1, "{jobs:?}");
        assert_eq!(jobs[0]["sessionId"], id.as_str());
        assert_eq!(jobs[0]["state"], "queued");
        let l = log(&s);
        assert_eq!(l.matches("auto-continue: queued #").count(), 1, "{l}");
        assert!(
            l.contains(&format!("queued #{} for a1000000", jobs[0]["seq"])),
            "{l}"
        );
        assert!(!log(&s).contains("not taken"), "{}", log(&s));
    }

    /// A config the host's own look-queue will not rest a write on: its read
    /// repairs a lone surrogate, though the pass reads it well enough to find
    /// the candidate.
    #[test]
    fn a_look_queue_whose_config_will_not_read_is_the_step_with_the_same_args() {
        let s = setup("collect-host-look-queue-step");
        std::fs::write(
            s.paths.core.config(),
            r#"{"autoContinue":"on","stamp":"\ud83dx"}"#,
        )
        .unwrap();
        let (id, _) = limit_chat(&s);
        let (r, ins, _) = own_rig(&s, "hide", 10, all_done);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let ins = ins.borrow();
        let look: Vec<&Value> = ins.iter().filter(|i| i["op"] == "look-queue").collect();
        assert_eq!(look.len(), 1, "{ins:?}");
        let args = &look[0]["args"];
        assert_eq!(args["auto"][0]["id"], id.as_str());
        assert_eq!(args["crash"], serde_json::json!([]));
        assert!(
            args["procs"].is_array() || args["procs"].is_null(),
            "{args}"
        );
        assert_eq!(
            args["claudeHome"],
            s.data
                .parent()
                .unwrap()
                .join("claude")
                .to_string_lossy()
                .as_ref()
        );
        // the step's, so nothing written by the host
        assert!(queued_jobs(&s).is_empty());
    }

    /// With no steps, a look-queue that is the step's after all is not
    /// queued: not dropped by the lane, logged and sent again each look.
    #[test]
    fn a_look_queue_that_is_the_steps_with_no_steps_here_is_left_quietly() {
        let s = setup("collect-host-look-queue-no-steps");
        std::fs::write(
            s.paths.core.config(),
            r#"{"autoContinue":"on","stamp":"\/Date(1700000000000)\/"}"#,
        )
        .unwrap();
        limit_chat(&s);
        let mut r = rig(&s, Some("hide"), false, 10);
        r.own = true;
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let l = log(&s);
        assert!(!l.contains("cut off: helper step off"), "{l}");
        assert!(queued_jobs(&s).is_empty());
    }

    fn snap(s: &Setup) -> Value {
        serde_json::from_str(&std::fs::read_to_string(s.paths.overlay()).unwrap()).unwrap()
    }

    /// The ids in the snapshot's `commands`, each `verb`.
    fn command_ids(s: &Setup, verb: &str) -> Vec<i64> {
        let snap = snap(s);
        let list = snap["commands"].as_array().unwrap();
        for c in list {
            assert_eq!(c["verb"], verb, "{c}");
            assert!(c["at"].is_i64(), "{c}");
        }
        list.iter().map(|c| c["id"].as_i64().unwrap()).collect()
    }

    #[test]
    fn a_panels_verb_is_handed_on_by_id_and_dropped_once_done() {
        let s = setup("collect-host-commands");
        // the panel has done 1 and 2: dropped after the pass they came in
        // (the order and the 5 minutes: verbs.rs's tests and the vector)
        std::fs::write(s.paths.ui(), r#"{ "done": [1, 2] }"#).unwrap();
        let mut r = rig(&s, Some("hide"), false, 6);
        r.panel.again = Some(Rc::default());
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Max);
        let ids = command_ids(&s, "hide");
        assert!(!ids.is_empty(), "{ids:?}");
        assert!(ids.iter().all(|i| *i > 2), "{ids:?}");
        assert!(ids.windows(2).all(|w| w[0] < w[1]), "{ids:?}");
        assert!(!log(&s).contains("not taken"));
    }

    #[test]
    fn an_opens_end_is_said_back_to_the_panel_in_the_next_snapshot() {
        let s = setup("collect-host-opened");
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, Some("opened s:abc 0"), false, 3),
        );
        assert_eq!(why, Why::Max);
        let ev = snap(&s)["events"].clone();
        let list = ev.as_array().unwrap();
        assert_eq!(list.len(), 1, "{ev}");
        assert_eq!(list[0]["kind"], "said");
        assert_eq!(list[0]["text"], "now tracking '(empty)'");
        assert_eq!(list[0]["about"], "s:abc");
        assert!(list[0]["id"].as_str().unwrap().ends_with("-1"));
        // the file holds what the panel has not seen
        let file: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.events()).unwrap()).unwrap();
        assert_eq!(file, ev);
        let l = log(&s);
        assert_eq!(l.matches("  open: abc ended 0\n").count(), 1, "{l}");
        assert!(!l.contains("not taken"), "{l}");
    }

    /// One row menu verb on `snap` at the real clock.
    fn menu_verb(s: &Setup, ctx: &mut Ctx, snap: &Value, w: &[&str]) -> bool {
        let mut log = HostLog::new(s.paths.overlay_log());
        let mut ev = events::Events::new(s.paths.events(), 1);
        let now = chrono::Utc::now();
        row_menu_verb(
            w,
            ctx,
            (Some(snap), None),
            (now, chatq_core::time::Zone::Local, now.timestamp_millis()),
            &mut ev,
            &mut log,
        )
    }

    #[test]
    fn an_unread_sets_a_live_chats_dot_and_a_read_clears_it() {
        let s = setup("collect-host-row-read");
        let snap = serde_json::json!({ "rows": [
            { "key": "s:a1", "kind": "session", "sessionId": "a1", "title": "T" }] });
        let mut ctx = Ctx::default();
        // a chat not live has no dot to set; a key of no chat is logged
        assert!(!menu_verb(&s, &mut ctx, &snap, &["unread", "s:a1"]));
        assert!(!ctx.unread.unread.contains_key("a1"));
        assert!(!menu_verb(&s, &mut ctx, &snap, &["read", "j:1"]));
        assert!(log(&s).contains("  read: j:1, for a row with no chat\n"));
        ctx.unread.last_status.insert("a1", "idle".to_string());
        assert!(menu_verb(&s, &mut ctx, &snap, &["unread", "s:a1"]));
        assert!(ctx.unread.unread.contains_key("a1"));
        assert!(menu_verb(&s, &mut ctx, &snap, &["read", "s:a1"]));
        assert!(!ctx.unread.unread.contains_key("a1"));
        assert!(log(&s).contains("  unread: a1\n"));
    }

    /// A chat open in a tab, no process holding it, takes a dot by hand.
    #[test]
    fn an_unread_sets_a_tab_chats_dot() {
        let s = setup("collect-host-row-unread-tab");
        let snap = serde_json::json!({ "rows": [
            { "key": "s:t1", "kind": "session", "sessionId": "t1", "title": "T", "tab": true }] });
        let mut ctx = Ctx::default();
        assert!(menu_verb(&s, &mut ctx, &snap, &["unread", "s:t1"]));
        assert!(ctx.unread.unread.contains_key("t1"));
    }

    #[test]
    fn a_snooze_with_no_row_is_logged_and_changes_nothing() {
        let s = setup("collect-host-snooze-none");
        let snap = serde_json::json!({ "rows": [
            { "key": "j:1", "kind": "job", "sessionId": "", "title": "A job" },
            { "key": "j:2", "kind": "job", "sessionId": "x", "title": "A job" },
            { "key": "s:a1", "kind": "session", "sessionId": "a1", "title": "T" }] });
        let mut ctx = Ctx::default();
        ctx.snooze.path = Some(s.paths.snooze());
        for key in ["s:ghost", "j:1", "j:2"] {
            assert!(
                !menu_verb(&s, &mut ctx, &snap, &["snooze", key, "1h"]),
                "{key}"
            );
        }
        assert!(ctx.snooze.chats.is_empty());
        assert!(!s.paths.snooze().exists());
        assert!(log(&s).contains("  snooze: s:ghost: no chat row\n"));
        // a chat with a row is snoozed, and a bare unsnooze of another is not
        assert!(menu_verb(&s, &mut ctx, &snap, &["snooze", "s:a1", "4h"]));
        assert!(s.paths.snooze().exists());
        assert!(!menu_verb(&s, &mut ctx, &snap, &["unsnooze", "s:other"]));
        assert_eq!(ctx.snooze.chats.len(), 1);
        assert!(menu_verb(&s, &mut ctx, &snap, &["unsnooze", "S:A1"]));
        assert!(ctx.snooze.chats.is_empty());
    }

    #[test]
    fn a_snooze_hides_its_recent_line_a_restart_keeps_it_and_unsnooze_brings_it_back() {
        let s = setup("collect-host-snooze");
        let id = "00000000-0000-0000-0000-000000000077";
        let root = s.data.parent().unwrap();
        let t = root
            .join("claude")
            .join("projects")
            .join("D--work-proj")
            .join(format!("{id}.jsonl"));
        std::fs::create_dir_all(t.parent().unwrap()).unwrap();
        let line = serde_json::json!({ "type": "user", "cwd": "D:\\work\\proj", "sessionId": id,
            "timestamp": "2026-10-20T01:00:00Z",
            "message": { "role": "user", "content": "hello" } });
        std::fs::write(&t, format!("{line}\n")).unwrap();
        std::fs::write(s.paths.core.config(), r#"{"overlay":{"recent":3}}"#).unwrap();
        let lines = |s: &Setup| {
            let sn = snap(s);
            [&sn["recent"], &sn["recentMore"]]
                .iter()
                .flat_map(|l| l.as_array().unwrap().clone())
                .filter(|r| r["sessionId"] == id)
                .count()
        };
        let run = |s: &Setup, later: &[&'static str]| {
            // passes enough for the verb to be taken and the pass after it
            let mut r = rig(s, None, false, 10);
            r.seams.folder = Some(Box::new(|_| true));
            r.panel.later = Rc::new(RefCell::new(later.iter().copied().collect()));
            assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        };
        // a look to find the chat, then the snooze
        run(&s, &[]);
        assert_eq!(lines(&s), 1, "{}", snap(&s)["recent"]);
        run(
            &s,
            &[
                "",
                "",
                "",
                "snooze recent:00000000-0000-0000-0000-000000000077 1h",
                // bare verbs get past the loop's guard, and the read
                // and unread of the chat are taken, not logged as missing
                "snooze",
                "read",
                "read s:00000000-0000-0000-0000-000000000077",
                "unread s:00000000-0000-0000-0000-000000000077",
            ],
        );
        assert_eq!(lines(&s), 0, "{}", snap(&s)["recent"]);
        let file: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.snooze()).unwrap()).unwrap();
        assert_eq!(file[id]["title"], "hello");
        let until = file[id]["until"].as_i64().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        assert!((until - now - 3_600_000).abs() < 60_000, "{until} {now}");
        let sn = snap(&s);
        assert_eq!(sn["header"]["snoozed"][0]["sessionId"], id);
        let said = sn["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["kind"] == "said" && e["about"] == format!("recent:{id}").as_str())
            .unwrap_or_else(|| panic!("no said in {}", sn["events"]));
        assert!(
            said["text"]
                .as_str()
                .unwrap()
                .starts_with("snoozed 'hello' until "),
            "{said}"
        );
        assert!(!log(&s).contains("not taken"), "{}", log(&s));
        // a restart reads the file back
        run(&s, &[]);
        assert_eq!(lines(&s), 0);
        assert_eq!(snap(&s)["header"]["snoozed"][0]["sessionId"], id);
        // unsnoozed by the tray's key
        run(
            &s,
            &[
                "",
                "",
                "",
                "unsnooze s:00000000-0000-0000-0000-000000000077",
            ],
        );
        assert_eq!(lines(&s), 1, "{}", snap(&s)["recent"]);
        assert_eq!(snap(&s)["header"]["snoozed"], serde_json::json!([]));
        let file: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.snooze()).unwrap()).unwrap();
        assert_eq!(file, serde_json::json!({}));
    }

    #[test]
    fn a_snapshot_has_the_pickups_and_the_rows_that_share_a_file() {
        let s = setup("collect-host-feed");
        let home = s.data.parent().unwrap().join("claude");
        let (reg, proj) = (
            home.join("sessions"),
            home.join("projects").join("D--work-proj"),
        );
        std::fs::create_dir_all(&reg).unwrap();
        std::fs::create_dir_all(&proj).unwrap();
        // past the host's start, which is taken as it runs
        let at = (chrono::Utc::now() + chrono::Duration::seconds(5))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let call = |id: &str, name: &str, input: serde_json::Value| {
            let ask = serde_json::json!({ "type": "assistant", "message": { "content": [
                { "type": "tool_use", "id": id, "name": name, "input": input }] } });
            let answer = serde_json::json!({ "type": "user", "timestamp": at,
                "message": { "content": [{ "type": "tool_result", "tool_use_id": id }] } });
            format!("{ask}\n{answer}\n")
        };
        let ids = [
            "00000000-0000-0000-0000-000000000081",
            "00000000-0000-0000-0000-000000000082",
        ];
        for (n, id) in ids.iter().enumerate() {
            let pid = 5000 + n;
            let entry = serde_json::json!({ "pid": pid, "sessionId": id, "status": "idle",
                "kind": "interactive", "entrypoint": "claude-vscode", "cwd": "D:\\work\\proj",
                "name": "n", "startedAt": chrono::Utc::now().timestamp_millis() - 60_000 });
            std::fs::write(reg.join(format!("{pid}.json")), entry.to_string()).unwrap();
            let mut text = call(
                &format!("edit{n}"),
                "Edit",
                serde_json::json!({ "file_path": "D:\\work\\proj\\total.rs" }),
            );
            if n == 0 {
                text += &call(
                    "rm0",
                    "Bash",
                    serde_json::json!({ "command": "rm old.txt" }),
                );
            }
            std::fs::write(proj.join(format!("{id}.jsonl")), text).unwrap();
        }
        let mut r = rig(&s, None, false, 3);
        r.seams.alive = Some(Box::new(|_| true));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let sn = snap(&s);
        assert_eq!(sn["pickups"][0]["id"], "rm0", "{sn}");
        assert_eq!(sn["pickups"][0]["what"], "old.txt");
        assert_eq!(sn["pickups"][0]["key"], format!("s:{}", ids[0]));
        let rows = sn["rows"].as_array().unwrap();
        for (mine, other) in [(0, 1), (1, 0)] {
            let row = rows.iter().find(|r| r["sessionId"] == ids[mine]);
            let same = &row.unwrap_or_else(|| panic!("no row in {sn}"))["sameFile"];
            assert_eq!(same["file"], "total.rs", "{sn}");
            assert_eq!(same["key"], format!("s:{}", ids[other]));
        }
    }

    /// One pass a host: the first reads 8 MB of the idle chat's transcript,
    /// and the next goes on from there.
    #[test]
    fn a_restart_goes_on_with_the_background_scan_the_last_host_kept() {
        let s = setup("collect-host-background-scan");
        let id = "00000000-0000-0000-0000-000000000078";
        let home = s.data.parent().unwrap().join("claude");
        let (reg, proj) = (
            home.join("sessions"),
            home.join("projects").join("D--work-proj"),
        );
        std::fs::create_dir_all(&reg).unwrap();
        std::fs::create_dir_all(&proj).unwrap();
        let me = std::process::id();
        let entry = serde_json::json!({ "pid": me, "sessionId": id, "status": "idle",
            "kind": "interactive", "entrypoint": "claude-vscode", "cwd": "D:\\work\\proj",
            "name": "n", "startedAt": 1_795_000_000_000i64 });
        std::fs::write(reg.join(format!("{me}.json")), entry.to_string()).unwrap();
        let start = serde_json::json!({ "type": "user", "timestamp": "2026-12-08T02:01:00.000Z",
            "toolUseResult": { "status": "async_launched", "taskId": "wf1",
                "taskType": "local_workflow", "runId": "r1" } });
        let filler = format!("{}\n", "x".repeat(1023)).repeat(8 * 1024 + 512);
        std::fs::write(
            proj.join(format!("{id}.jsonl")),
            format!("{start}\n{filler}"),
        )
        .unwrap();
        let status = || {
            let mut r = rig(&s, None, false, 1);
            r.seams.alive = Some(Box::new(|_| true));
            assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
            let sn = snap(&s);
            let rows = sn["rows"].as_array().unwrap();
            let row = rows.iter().find(|r| r["sessionId"] == id);
            row.unwrap_or_else(|| panic!("no row in {sn}"))["status"].clone()
        };
        assert_eq!(status(), "idle", "not read to its end yet");
        assert_eq!(status(), "busy", "read on from where that host was");
        std::fs::remove_file(s.paths.background_scan()).unwrap();
        assert_eq!(status(), "idle", "with no file, from its start");
    }

    #[test]
    fn the_last_hosts_news_is_read_back_but_what_is_old_or_seen() {
        let s = setup("collect-host-events-back");
        let now = chrono::Utc::now().timestamp_millis();
        let old = now - events::KEEP_MS - 1000;
        std::fs::write(
            s.paths.events(),
            format!(
                r#"[{{"id":"1-1","at":{now},"kind":"balloon"}},{{"id":"1-2","at":{old},"kind":"balloon"}},{{"id":"1-3","at":{now},"kind":"said"}},{{"at":{now}}}]"#
            ),
        )
        .unwrap();
        std::fs::write(s.paths.ui(), r#"{ "seen": ["1-3"] }"#).unwrap();
        // the seen one dropped after the second pass, the first -OnCycle,
        // so gone from the third's snapshot
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, None, false, 3),
        );
        assert_eq!(why, Why::Max);
        let ev = snap(&s)["events"].clone();
        let ids: Vec<&str> = ev
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["1-1"]);
    }

    /// A run two hours old, settled at 100 MB, its next memory look due.
    fn mem_due_rig(s: &Setup, max: u32) -> Rig<Scripted> {
        let now = chrono::Local::now().naive_local();
        let mut r = rig(s, None, false, max);
        r.mem = Some(due::MemLook {
            at: now - chrono::TimeDelta::minutes(1),
            st: crate::restart::RestartState {
                started_at: Some(now - chrono::TimeDelta::hours(2)),
                settled: Some(100.0),
                mem_restart: None,
            },
        });
        r.private_mb = || Some(400.0);
        r
    }

    /// The panel's word that something is under way, fresh.
    fn under_way_now(s: &Setup) {
        let now = chrono::Utc::now().timestamp_millis();
        std::fs::write(
            s.paths.ui(),
            format!(r#"{{ "underWay": true, "at": {now} }}"#),
        )
        .unwrap();
    }

    #[test]
    fn a_memory_restart_is_said_ends_clean_and_starts_the_next_through_the_launcher() {
        let s = setup("collect-host-memory");
        let why = host(&s.data.to_string_lossy(), "0.11.22", mem_due_rig(&s, 0));
        assert_eq!(why, Why::Memory);
        assert_eq!(*s.relaunched.borrow(), 1);
        assert!(Starts::read(&s.paths.host_starts()).starts[0].clean);
        let l = log(&s);
        let me = std::process::id();
        assert!(
            l.contains("  private 400 MB, over the Rust host's 100 MB and 300 over where this run settled - restarting to give it back\n"),
            "{l}"
        );
        assert!(
            l.contains(&format!(
                "  overlay {me} stopped (restart) - a memory restart, to give back what this run held\n"
            )),
            "{l}"
        );
        assert!(!l.contains("the code on disk"), "{l}");
    }

    #[test]
    fn a_memory_restart_waits_while_the_panel_says_something_is_under_way() {
        let s = setup("collect-host-memory-under-way");
        under_way_now(&s);
        let why = host(&s.data.to_string_lossy(), "0.11.22", mem_due_rig(&s, 3));
        assert_eq!(why, Why::Max);
        assert_eq!(*s.relaunched.borrow(), 0);
        let l = log(&s);
        assert!(!l.contains("restarting to give it back"));
        assert_eq!(
            l.matches("  the memory restart is due - waiting: the panel under way\n")
                .count(),
            1,
            "{l}"
        );
    }

    #[test]
    fn a_memory_restart_held_past_its_bound_is_taken_anyway() {
        let s = setup("collect-host-memory-held");
        under_way_now(&s);
        let mut r = mem_due_rig(&s, 6);
        r.code_wait_max = Duration::ZERO;
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Memory);
        assert_eq!(*s.relaunched.borrow(), 1);
        let l = log(&s);
        assert_eq!(
            l.matches(" - waiting: the panel under way\n").count(),
            1,
            "{l}"
        );
        assert_eq!(
            l.matches("  the memory restart is due - held 0 min by the panel, restarting anyway\n")
                .count(),
            1,
            "{l}"
        );
    }

    #[test]
    fn restart_mb_in_config_json_holds_the_rust_host_to_it() {
        let s = setup("collect-host-memory-restart-mb");
        std::fs::write(s.paths.core.config(), r#"{"overlay":{"restartMB":500}}"#).unwrap();
        // 400 MB is over the Rust host's 100, but not over the 500 chosen
        let why = host(&s.data.to_string_lossy(), "0.11.22", mem_due_rig(&s, 3));
        assert_eq!(why, Why::Max);
        assert_eq!(*s.relaunched.borrow(), 0);
        assert!(!log(&s).contains("restarting to give it back"));
    }

    /// The loader on disk at 0.11.23, looked at every pass, due at once.
    fn new_version_rig(s: &Setup, max: u32) -> Rig<Scripted> {
        std::fs::write(s.paths.script(), "$script:ChatVersion = '0.11.23'\n").unwrap();
        let mut r = rig(s, None, false, max);
        r.version_every = Duration::ZERO;
        r.version_hold = Duration::ZERO;
        r
    }

    #[test]
    fn a_new_version_on_disk_is_seen_then_restarted_on() {
        let s = setup("collect-host-new-version");
        let why = host(&s.data.to_string_lossy(), "0.11.22", new_version_rig(&s, 5));
        assert_eq!(why, Why::Restart);
        assert_eq!(*s.relaunched.borrow(), 1);
        let l = log(&s);
        assert_eq!(
            l.matches("  the code on disk is 0.11.23 - restarting on it\n")
                .count(),
            1,
            "{l}"
        );
        // the first pass sees it, the second takes it
        assert_eq!(*s.starts.borrow(), 1);
    }

    #[test]
    fn a_new_version_waits_while_something_is_under_way_said_once() {
        let s = setup("collect-host-new-version-under-way");
        under_way_now(&s);
        let why = host(&s.data.to_string_lossy(), "0.11.22", new_version_rig(&s, 4));
        assert_eq!(why, Why::Max);
        assert_eq!(*s.relaunched.borrow(), 0);
        let l = log(&s);
        assert_eq!(
            l.matches(
                "  the code on disk is 0.11.23 - waiting: the panel under way
"
            )
            .count(),
            1,
            "{l}"
        );
        assert!(!l.contains("restarting"), "{l}");
    }

    #[test]
    fn a_new_version_held_past_its_bound_is_restarted_on_anyway() {
        let s = setup("collect-host-new-version-held");
        under_way_now(&s);
        let mut r = new_version_rig(&s, 6);
        r.code_wait_max = Duration::ZERO;
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Restart);
        assert_eq!(*s.relaunched.borrow(), 1);
        let l = log(&s);
        assert_eq!(
            l.matches(
                " - waiting: the panel under way
"
            )
            .count(),
            1,
            "{l}"
        );
        assert_eq!(
            l.matches(
                "  the code on disk is 0.11.23 - held 0 min by the panel, restarting anyway
"
            )
            .count(),
            1,
            "{l}"
        );
    }

    #[test]
    fn a_step_refusing_the_version_has_the_code_looked_at_at_once() {
        let s = setup("collect-host-refused");
        std::fs::write(
            s.paths.script(),
            "$script:ChatVersion = '0.11.23'
",
        )
        .unwrap();
        // a standing over a replies.json only PowerShell reads is the start's
        // step
        std::fs::write(
            s.paths.core.config(),
            r#"{"reply":{"on":true,"topic":"t","key":"k","listen":"always"}}"#,
        )
        .unwrap();
        std::fs::write(s.paths.core.replies(), "[1]").unwrap();
        let (mut r, _, _) = own_rig(&s, "hide", 8, |i| act::fake::Plan {
            out: if i["op"] == "startup" {
                Some(
                    r#"{"v":1,"ok":false,"error":"version 0.11.23 is not 0.11.22","w":null,"result":null}"#
                        .into(),
                )
            } else {
                act::fake::answer(true, serde_json::json!([]))
            },
            ends: Some(Duration::ZERO),
        });
        // its own cadence would not look in this run
        r.version_every = Duration::from_secs(3600);
        r.version_hold = Duration::ZERO;
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Restart);
        let l = log(&s);
        assert!(
            l.contains(
                "  the code on disk is 0.11.23 - restarting on it
"
            ),
            "{l}"
        );
    }

    #[test]
    fn without_a_refusal_the_code_waits_for_its_cadence() {
        let s = setup("collect-host-not-refused");
        std::fs::write(
            s.paths.script(),
            "$script:ChatVersion = '0.11.23'
",
        )
        .unwrap();
        let mut r = rig(&s, None, false, 8);
        r.version_every = Duration::from_secs(3600);
        r.version_hold = Duration::ZERO;
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(!log(&s).contains("the code on disk"));
    }

    #[test]
    fn a_reload_of_a_config_that_throws_skips_the_pass_said_once() {
        let s = setup("collect-host-reload-throws");
        // [int]'abc' throws in Get-ChatOverlayConfig
        std::fs::write(
            s.paths.core.config(),
            r#"{ "overlay": { "width": "abc" } }"#,
        )
        .unwrap();
        let mut r = rig(&s, Some("reload"), false, 4);
        r.panel.again = Some(Rc::default());
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Max);
        let l = log(&s);
        assert_eq!(
            l.matches("pass: config.json cannot be read again - the pass is skipped")
                .count(),
            1,
            "{l}"
        );
    }

    /// The desk device's link follows config.json's `device` block: started
    /// by the first pass while it is on, told to go at the `reload` that finds
    /// it off, and told to go with the host; a rig with no seam starts none.
    #[test]
    fn the_desk_devices_link_follows_the_config_block() {
        let block = |on: bool| {
            serde_json::json!({"device": {"on": on, "id": "abcdefghij",
                "key": {"value": "00", "protected": true}}})
            .to_string()
        };
        let s = setup("collect-host-device");
        std::fs::write(s.paths.core.config(), block(true)).unwrap();
        let (starts, stub) = (Rc::new(RefCell::new(0u32)), panel::tests::Stub::default());
        let mut r = rig(&s, None, false, 8);
        {
            let (starts, stub) = (starts.clone(), stub.clone());
            r.device = Some(Box::new(move || {
                *starts.borrow_mut() += 1;
                Ok(Box::new(stub.clone()))
            }));
        }
        // the third look writes a `reload`, and config.json says off by then
        let cfg = s.paths.core.config();
        r.panel.later.borrow_mut().extend(["", "", "reload"]);
        {
            let mut h = r.panel.hooks.borrow_mut();
            h.push_back(Box::new(|| {}));
            h.push_back(Box::new(|| {}));
            h.push_back(Box::new(move || std::fs::write(cfg, block(false)).unwrap()));
        }
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(*starts.borrow(), 1, "{}", log(&s));
        assert_eq!(*stub.stopped.borrow(), 1, "{}", log(&s));
        let l = log(&s);
        assert!(l.contains("  device: the link started\n"), "{l}");
        assert!(
            l.contains("  device: turned off - stopping the link\n"),
            "{l}"
        );
        // the host's end tells a link still running to go
        let s = setup("collect-host-device-stop");
        std::fs::write(s.paths.core.config(), block(true)).unwrap();
        let stub = panel::tests::Stub::default();
        let mut r = rig(&s, None, false, 3);
        {
            let stub = stub.clone();
            r.device = Some(Box::new(move || Ok(Box::new(stub.clone()))));
        }
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(*stub.stopped.borrow(), 1);
        // no seam, no link, and nothing said of one
        let s = setup("collect-host-device-none");
        std::fs::write(s.paths.core.config(), block(true)).unwrap();
        assert_eq!(
            host(
                &s.data.to_string_lossy(),
                "0.11.22",
                rig(&s, None, false, 3)
            ),
            Why::Max
        );
        assert!(!log(&s).contains("device:"), "{}", log(&s));
    }

    #[test]
    fn the_hotkey_goes_to_the_panel_and_is_not_logged() {
        let s = setup("collect-host-hotkey");
        let mut r = rig(&s, Some("hotkey"), false, 4);
        r.panel.again = Some(Rc::default());
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Max);
        assert!(!command_ids(&s, "hotkey").is_empty());
        assert!(!log(&s).contains("not taken"));
    }

    /// config.json with an ntfy topic that opens, and `overlay` as given,
    /// and the rig's pager over a wire that takes every page: what the
    /// dying pages are proved on, no network.
    fn tapped_rig(
        s: &Setup,
        verb: Option<&'static str>,
        exit: bool,
        max: u32,
        overlay: Value,
    ) -> (Rig<Scripted>, Arc<dying::tests::Tap>) {
        let cfg = serde_json::json!({
            "ntfy": { "topic": { "value": "dying-topic", "protected": false } },
            "overlay": overlay,
        });
        std::fs::write(s.paths.core.config(), cfg.to_string()).unwrap();
        let (pager, tap) = dying::tests::tapped();
        let mut r = rig(s, verb, exit, max);
        r.pager = pager;
        (r, tap)
    }

    /// The pages a tap took, as (title, priority).
    fn titles(tap: &dying::tests::Tap) -> Vec<(String, i64)> {
        tap.pages()
            .iter()
            .map(|p| {
                (
                    p["title"].as_str().unwrap().into(),
                    p["priority"].as_i64().unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn a_host_that_ends_badly_pages_the_phone_before_it_goes() {
        // the panel will not stay up
        let s = setup("collect-host-page-panel");
        let (r, tap) = tapped_rig(&s, None, true, 0, serde_json::json!({}));
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert!(matches!(why, Why::Panel(_)), "{why:?}");
        let pages = tap.pages();
        assert_eq!(pages.len(), 1, "{pages:?}");
        assert_eq!(
            (pages[0]["title"].as_str(), pages[0]["priority"].as_i64()),
            (Some("Overlay stopped: its panel will not stay up"), Some(5))
        );
        assert_eq!(pages[0]["topic"], "dying-topic");
        assert!(
            pages[0]["message"]
                .as_str()
                .unwrap()
                .contains("it exited 3 times in 10 minutes"),
            "{pages:?}"
        );
        // two more give-ups in a row, then the start that gives up
        let _ = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            tapped_rig(&s, None, true, 0, serde_json::json!({})).0,
        );
        let _ = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            tapped_rig(&s, None, true, 0, serde_json::json!({})).0,
        );
        let (r, tap) = tapped_rig(&s, None, true, 0, serde_json::json!({}));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::GaveUp);
        assert_eq!(titles(&tap), [("Overlay host gave up".to_string(), 5)]);
        // the next launcher to try while the fuse holds pages no more
        let (r, tap) = tapped_rig(&s, None, true, 0, serde_json::json!({}));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::GaveUp);
        assert_eq!(titles(&tap), []);
        assert!(log(&s).contains("the give-up page already went for this fuse"));
        // cyberdeck deletes the file: a fuse blown again pages again
        std::fs::remove_file(s.paths.host_starts()).unwrap();
        for _ in 0..3 {
            let _ = host(
                &s.data.to_string_lossy(),
                "0.11.22",
                tapped_rig(&s, None, true, 0, serde_json::json!({})).0,
            );
        }
        let (r, tap) = tapped_rig(&s, None, true, 0, serde_json::json!({}));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::GaveUp);
        assert_eq!(titles(&tap), [("Overlay host gave up".to_string(), 5)]);
    }

    #[test]
    fn passes_that_keep_panicking_page_the_phone_before_the_relaunch() {
        let s = setup("collect-host-page-panics");
        let (mut r, tap) = tapped_rig(&s, None, false, 0, serde_json::json!({}));
        let calls = Rc::new(RefCell::new(0u32));
        let c = calls.clone();
        r.seams.clock = Box::new(move || {
            *c.borrow_mut() += 1;
            assert!(*c.borrow() <= 2, "a pass's clock failed");
            chrono::Utc::now()
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Panics);
        assert_eq!(*s.relaunched.borrow(), 1);
        assert_eq!(titles(&tap), [("Overlay host panicking".to_string(), 5)]);
    }

    #[test]
    fn an_end_in_order_pages_nothing() {
        for (name, verb, want) in [
            ("stop", "stop", Why::Stop),
            ("restart", "restart", Why::Restart),
            ("close", "close", Why::Close),
        ] {
            let s = setup(&format!("collect-host-page-quiet-{name}"));
            let (r, tap) = tapped_rig(&s, Some(verb), false, 0, serde_json::json!({}));
            assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), want);
            assert_eq!(titles(&tap), [], "{name}");
        }
        // a run that only came to the end of its passes, too
        let s = setup("collect-host-page-quiet-max");
        let (r, tap) = tapped_rig(&s, None, false, 2, serde_json::json!({}));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(titles(&tap), []);
    }

    #[test]
    fn a_panel_hung_for_its_time_is_paged_ended_and_counted_towards_the_fuse() {
        let s = setup("collect-host-page-hung");
        let (mut r, tap) = tapped_rig(&s, None, false, 0, serde_json::json!({}));
        r.panel.hung = true;
        r.panel_hung_after = Duration::from_millis(100);
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(
            why,
            Why::Panel("it hung and was ended, 3 starts in 10 minutes".into())
        );
        assert_eq!(*s.starts.borrow(), 3);
        // nothing started in its place, as for an exit
        assert_eq!(*s.relaunched.borrow(), 0);
        // the hang once (the second is the pager's limit), then the end
        assert_eq!(
            titles(&tap),
            [
                ("Overlay panel hung".to_string(), 5),
                ("Overlay stopped: its panel will not stay up".to_string(), 5)
            ]
        );
        let l = log(&s);
        assert_eq!(
            l.matches("the panel did not answer for 0 s - ended, starting it again")
                .count(),
            2,
            "{l}"
        );
        // a hung host start is a strike, as a panel that exits is
        assert!(!Starts::read(&s.paths.host_starts()).starts[0].clean);
    }

    #[test]
    fn a_panel_that_answers_is_never_ended() {
        let s = setup("collect-host-page-not-hung");
        let (mut r, tap) = tapped_rig(&s, None, false, 12, serde_json::json!({}));
        r.panel_hung_after = Duration::from_millis(100);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(*s.starts.borrow(), 1);
        assert_eq!(titles(&tap), []);
    }

    /// 100 GB drive with this much free.
    const DRIVE: f64 = 1_073_741_824.0;

    #[test]
    fn a_drive_under_its_limits_pages_the_phone_once_with_the_config_json_limits() {
        // 3 GB free: under the default warn of 5, over the urgent 1
        let s = setup("collect-host-page-disk-low");
        let (mut r, tap) = tapped_rig(&s, None, false, 4, serde_json::json!({}));
        r.disk = |_| Some((3.0 * DRIVE, 100.0 * DRIVE));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let pages = tap.pages();
        assert_eq!(titles(&tap).len(), 1, "{pages:?}");
        assert_eq!(pages[0]["priority"], 4);
        assert!(
            pages[0]["title"]
                .as_str()
                .unwrap()
                .starts_with("Disk low on "),
            "{pages:?}"
        );
        assert!(
            pages[0]["message"]
                .as_str()
                .unwrap()
                .contains(" has 3.0 GB free of 100.0 GB"),
            "{pages:?}"
        );
        // 0.5 GB: urgent
        let s = setup("collect-host-page-disk-urgent");
        let (mut r, tap) = tapped_rig(&s, None, false, 4, serde_json::json!({}));
        r.disk = |_| Some((0.5 * DRIVE, 100.0 * DRIVE));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let pages = tap.pages();
        assert_eq!(pages.len(), 1, "{pages:?}");
        assert_eq!(pages[0]["priority"], 5);
        assert!(
            pages[0]["title"]
                .as_str()
                .unwrap()
                .starts_with("Disk nearly full on "),
            "{pages:?}"
        );
        // diskWarnGB 2 and diskUrgentGB 0.25 put 3 GB over both
        let s = setup("collect-host-page-disk-limits");
        let (mut r, tap) = tapped_rig(
            &s,
            None,
            false,
            4,
            serde_json::json!({ "diskWarnGB": 2, "diskUrgentGB": 0.25 }),
        );
        r.disk = |_| Some((3.0 * DRIVE, 100.0 * DRIVE));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(titles(&tap), []);
        // both 0: off
        let s = setup("collect-host-page-disk-off");
        let (mut r, tap) = tapped_rig(
            &s,
            None,
            false,
            4,
            serde_json::json!({ "diskWarnGB": 0, "diskUrgentGB": 0 }),
        );
        r.disk = |_| Some((0.1 * DRIVE, 100.0 * DRIVE));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(titles(&tap), []);
    }

    #[test]
    fn a_snapshot_that_cannot_be_saved_pages_on_the_third_pass_in_a_row() {
        let s = setup("collect-host-page-save");
        // a folder where overlay.json goes: every save fails
        std::fs::create_dir_all(s.paths.overlay()).unwrap();
        let (r, tap) = tapped_rig(&s, None, false, 2, serde_json::json!({}));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(titles(&tap), []);
        let (r, tap) = tapped_rig(&s, None, false, 3, serde_json::json!({}));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let pages = tap.pages();
        assert_eq!(pages.len(), 1, "{pages:?}");
        assert_eq!(pages[0]["title"], "Overlay cannot save its snapshot");
        assert!(
            pages[0]["message"]
                .as_str()
                .unwrap()
                .contains("3 passes in a row"),
            "{pages:?}"
        );
    }

    #[test]
    fn a_panel_that_keeps_exiting_stops_the_host_and_starts_nothing() {
        let s = setup("collect-host-panel-fuse");
        let why = host(&s.data.to_string_lossy(), "0.11.22", rig(&s, None, true, 0));
        assert_eq!(why, Why::Panel("it exited 3 times in 10 minutes".into()));
        assert_eq!(*s.starts.borrow(), 3);
        // no one to start in its place, and no file left saying so
        assert_eq!(*s.relaunched.borrow(), 0);
        assert!(!s.paths.core.native_file("panel-fuse.json").exists());
        // not an ordinary end: a strike towards the next start's give-up
        let st = Starts::read(&s.paths.host_starts());
        assert!(!st.starts[0].clean);
        assert!(!fsx::lock_held(&s.paths.lock()));
        let l = log(&s);
        assert_eq!(
            l.matches("the panel exited (3) - starting it again")
                .count(),
            2,
            "{l}"
        );
        assert!(
            l.contains(
                "the native panel gave up (it exited 3 times in 10 minutes) - the overlay stops; cyberdeck or the next shell starts it again"
            ),
            "{l}"
        );
    }

    #[test]
    fn a_macs_give_up_says_no_overlay_runs() {
        let s = setup("collect-host-mac-gave-up");
        let mac = || {
            let mut r = rig(&s, None, true, 0);
            r.plat = Plat {
                windows: false,
                mac: true,
            };
            r
        };
        for _ in 0..3 {
            let why = host(&s.data.to_string_lossy(), "0.11.22", mac());
            assert!(matches!(why, Why::Panel(_)), "{why:?}");
        }
        assert_eq!(
            host(&s.data.to_string_lossy(), "0.11.22", mac()),
            Why::GaveUp
        );
        let l = log(&s);
        let said = ". No overlay runs now: PowerShell's is not started in its place";
        assert_eq!(l.matches(said).count(), 4, "{l}");
        assert!(l.contains(&format!("the lines above say why{said}")), "{l}");
        assert_eq!(*s.relaunched.borrow(), 0);
    }

    #[test]
    fn three_panel_give_ups_in_a_row_have_the_fourth_start_give_up() {
        let s = setup("collect-host-panel-guard");
        for _ in 0..3 {
            let why = host(&s.data.to_string_lossy(), "0.11.22", rig(&s, None, true, 0));
            assert!(matches!(why, Why::Panel(_)), "{why:?}");
        }
        let why = host(&s.data.to_string_lossy(), "0.11.22", rig(&s, None, true, 0));
        assert_eq!(why, Why::GaveUp);
        assert_eq!(*s.relaunched.borrow(), 0);
    }

    #[test]
    fn three_unclean_starts_have_the_next_give_up_for_that_version_alone() {
        let s = setup("collect-host-fuse");
        let now = chrono::Utc::now().timestamp_millis();
        let mut st = Starts::default();
        for (i, ago) in [(1, 300_000), (2, 200_000), (3, 100_000)] {
            st.add(i, "0.11.22", now - ago);
        }
        st.save(&s.paths.host_starts()).unwrap();
        // another version's strikes are not this one's: it runs
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.23",
            rig(&s, None, false, 1),
        );
        assert_eq!(why, Why::Max);
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, None, false, 1),
        );
        assert_eq!(why, Why::GaveUp);
        // nothing started in its place, and no file written
        assert_eq!(*s.relaunched.borrow(), 0);
        assert!(!s.paths.core.native_file("host-fuse.json").exists());
        // no pass ran, no panel started, nothing left held
        assert_eq!(*s.starts.borrow(), 1);
        assert!(!fsx::lock_held(&s.paths.lock()));
        assert!(!s.paths.pid().exists());
        let l = log(&s);
        assert!(
            l.contains("the Rust host ended unasked 3 times in 10 minutes under 0.11.22 - not started again until "),
            "{l}"
        );
        assert!(
            l.contains(", the next version, or cyberdeck; the lines above say why"),
            "{l}"
        );
        // it is no new start: the count stays, so the way back is the clock
        // (or cyberdeck deleting the file)
        let st = Starts::read(&s.paths.host_starts());
        assert_eq!(st.starts.len(), 4);
        // deleted by name, a start runs
        std::fs::remove_file(s.paths.host_starts()).unwrap();
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, None, false, 1),
        );
        assert_eq!(why, Why::Max);
    }

    #[test]
    fn an_unclean_end_is_a_strike() {
        let s = setup("collect-host-strike");
        // a start the host never marked clean, as a crash leaves it
        let mut st = Starts::default();
        st.add(9, "0.11.22", chrono::Utc::now().timestamp_millis() - 1000);
        st.save(&s.paths.host_starts()).unwrap();
        host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, Some("stop"), false, 0),
        );
        let st = Starts::read(&s.paths.host_starts());
        assert_eq!(
            st.unclean("0.11.22", chrono::Utc::now().timestamp_millis()),
            1
        );
        assert_eq!(st.starts.len(), 2);
    }

    #[test]
    fn a_held_lock_leaves_the_host_out() {
        let s = setup("collect-host-held");
        let held = life::lock(&s.paths.lock(), 1, LOCK_GAP).unwrap();
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, None, false, 1),
        );
        assert_eq!(why, Why::Running);
        assert!(!s.paths.pid().exists());
        assert!(!s.paths.host_starts().exists());
        assert!(log(&s).contains("found one already running"));
        drop(held);
    }

    #[test]
    fn a_pass_that_panics_is_said_and_the_next_runs() {
        let s = setup("collect-host-panic");
        let mut r = rig(&s, None, false, 3);
        let calls = Rc::new(RefCell::new(0u32));
        let c = calls.clone();
        // the host's start reads the clock twice; the first pass's read panics
        r.seams.clock = Box::new(move || {
            *c.borrow_mut() += 1;
            assert!(*c.borrow() != 3, "a pass's clock failed");
            chrono::Utc::now()
        });
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Max);
        let l = log(&s);
        assert!(l.contains("pass: panicked: a pass's clock failed"), "{l}");
        assert!(
            s.paths.overlay().exists(),
            "a later pass saved its snapshot"
        );
        assert_eq!(*s.starts.borrow(), 1);
    }

    #[test]
    fn passes_that_keep_panicking_end_it_unclean_said_once() {
        let s = setup("collect-host-panics");
        let mut r = rig(&s, None, false, 0);
        let calls = Rc::new(RefCell::new(0u32));
        let c = calls.clone();
        // past the host's start's two reads, every pass's read panics
        r.seams.clock = Box::new(move || {
            *c.borrow_mut() += 1;
            assert!(*c.borrow() <= 2, "a pass's clock failed");
            chrono::Utc::now()
        });
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Panics);
        assert_eq!(*s.relaunched.borrow(), 1);
        // a strike: the start is left unclean
        let st = Starts::read(&s.paths.host_starts());
        assert_eq!(
            st.unclean("0.11.22", chrono::Utc::now().timestamp_millis()),
            1
        );
        let l = log(&s);
        assert_eq!(
            l.matches("pass: panicked: a pass's clock failed").count(),
            1,
            "{l}"
        );
        assert!(l.contains("5 passes in a row panicked - stopping"), "{l}");
        assert!(l.contains("stopped (panics)"), "{l}");
        assert!(!s.paths.overlay().exists());
        assert!(!fsx::lock_held(&s.paths.lock()));
    }

    /// A rig whose panel writes `verb` as it starts and `later` one a look,
    /// in a sign-in that began at 42.
    fn close_rig(
        s: &Setup,
        verb: Option<&'static str>,
        later: &[&'static str],
        max: u32,
    ) -> Rig<Scripted> {
        let mut r = rig(s, verb, false, max);
        r.panel.later.borrow_mut().extend(later);
        r.sign_in = || Some(42);
        r
    }

    fn state(s: &Setup) -> Value {
        serde_json::from_str(&std::fs::read_to_string(s.paths.state()).unwrap()).unwrap()
    }

    /// The balloons in overlay-events.json, by their `click`.
    fn balloons(s: &Setup) -> Vec<String> {
        let Ok(text) = std::fs::read_to_string(s.paths.events()) else {
            return Vec::new();
        };
        let ev: Value = serde_json::from_str(&text).unwrap();
        ev.as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "balloon")
            .map(|e| e["click"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn a_close_is_said_held_4_s_and_kept_over_the_panels_place() {
        let s = setup("collect-host-close");
        // a new version due from the second pass on: held by the close
        let mut r = new_version_rig(&s, 0);
        r.panel.verb = Some("close");
        r.sign_in = || Some(42);
        // the panel saves its place as it is told to go: the mark goes
        // over that
        r.panel.place = Some((s.paths.state(), r#"{"x":9,"skin":"k"}"#));
        let t0 = Instant::now();
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Close);
        assert!(t0.elapsed() >= close::HOLD, "{:?}", t0.elapsed());
        assert_eq!(
            state(&s),
            serde_json::json!({ "x": 9, "skin": "k", "closedSignIn": 42 })
        );
        assert_eq!(snap(&s)["ui"]["closing"], true);
        assert_eq!(balloons(&s), ["close"]);
        let ev: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.events()).unwrap()).unwrap();
        assert_eq!(ev[0]["ms"], 4000);
        assert_eq!(
            ev[0]["text"],
            "Closed until you next sign in. Cyberdeck Mk.5 in the Start menu brings it back sooner."
        );
        assert_eq!(*s.relaunched.borrow(), 0);
        assert!(Starts::read(&s.paths.host_starts()).starts[0].clean);
        let l = log(&s);
        let me = std::process::id();
        assert_eq!(
            l.matches("  closed by hand, until the next sign-in\n")
                .count(),
            1,
            "{l}"
        );
        assert!(
            l.contains(&format!("  overlay {me} stopped (close)\n")),
            "{l}"
        );
        assert!(!l.contains("the code on disk"), "{l}");
        assert!(!l.contains("not taken"), "{l}");
    }

    #[test]
    fn a_show_in_the_4_s_takes_the_close_back_and_nothing_else_is_taken() {
        let s = setup("collect-host-close-show");
        let r = close_rig(&s, None, &["close", "opened s:abc 0", "show"], 7);
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Max);
        let l = log(&s);
        assert_eq!(
            l.matches("  the close by hand taken back\n").count(),
            1,
            "{l}"
        );
        // the open's end, while closing: not said
        assert!(!l.contains("open: abc"), "{l}");
        let snap = snap(&s);
        assert_eq!(snap["ui"]["closing"], false);
        assert!(
            snap["events"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["kind"] != "said")
        );
        // the panel's own show, and the one the undo sends
        assert_eq!(command_ids(&s, "show").len(), 2);
        assert!(!s.paths.state().exists());
    }

    #[test]
    fn the_hotkey_in_the_4_s_takes_the_close_back_as_a_show_alone() {
        let s = setup("collect-host-close-hotkey");
        let r = close_rig(&s, None, &["close", "hotkey"], 6);
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Max);
        assert_eq!(command_ids(&s, "show").len(), 1);
        assert_eq!(snap(&s)["ui"]["closing"], false);
        assert!(log(&s).contains("  the close by hand taken back\n"));
    }

    #[test]
    fn a_restart_while_closing_is_the_stop_and_keeps_the_close() {
        let s = setup("collect-host-close-restart");
        let r = close_rig(&s, None, &["close", "restart"], 0);
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Stop);
        assert_eq!(*s.relaunched.borrow(), 0);
        assert_eq!(state(&s), serde_json::json!({ "closedSignIn": 42 }));
        assert!(log(&s).contains("stopped (stop)"));
    }

    #[test]
    fn a_close_in_the_first_pass_ends_it_before_the_panel_with_no_balloon() {
        let s = setup("collect-host-close-first");
        let mut r = close_rig(&s, None, &[], 0);
        // past the host's start's removal of overlay-cmd: its second read
        let (cmd, calls) = (s.paths.cmd(), Rc::new(RefCell::new(0u32)));
        r.seams.clock = Box::new(move || {
            *calls.borrow_mut() += 1;
            if *calls.borrow() == 2 {
                // the first of stop, restart and close decides
                write_verb(&cmd, "Close").unwrap();
                write_verb(&cmd, "stop").unwrap();
            }
            chrono::Utc::now()
        });
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Close);
        assert_eq!(*s.starts.borrow(), 0);
        assert!(balloons(&s).is_empty());
        assert_eq!(state(&s), serde_json::json!({ "closedSignIn": 42 }));
        assert!(!log(&s).contains("closed by hand"));
    }

    #[test]
    fn the_first_passes_other_verbs_are_left_as_powershells_first_pass_leaves_them() {
        let s = setup("collect-host-first-verbs");
        let mut r = close_rig(&s, None, &[], 3);
        let (cmd, calls) = (s.paths.cmd(), Rc::new(RefCell::new(0u32)));
        r.seams.clock = Box::new(move || {
            *calls.borrow_mut() += 1;
            if *calls.borrow() == 2 {
                write_verb(&cmd, "hotkey").unwrap();
                write_verb(&cmd, "opened s:abc 0").unwrap();
            }
            chrono::Utc::now()
        });
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Max);
        assert_eq!(snap(&s)["commands"], serde_json::json!([]));
        assert!(!log(&s).contains("open: abc"), "{}", log(&s));
    }

    #[test]
    fn passes_that_keep_panicking_while_closing_end_it_as_the_close_kept() {
        let s = setup("collect-host-close-panics");
        let mut r = close_rig(&s, None, &["close"], 0);
        // once the close's balloon is out, every pass's read panics
        let ev = s.paths.events();
        r.seams.clock = Box::new(move || {
            let closing = std::fs::read_to_string(&ev).is_ok_and(|t| t.contains("\"close\""));
            assert!(!closing, "a pass's clock failed");
            chrono::Utc::now()
        });
        let why = host(&s.data.to_string_lossy(), "0.11.22", r);
        assert_eq!(why, Why::Close);
        // ended by the panics, not by the close's own hold ([close::HOLD]):
        // the log below says which. Not timed: HOLD counts from the balloon,
        // and the whole run, its passes before it too, is what a clock sees
        assert_eq!(*s.relaunched.borrow(), 0);
        assert_eq!(state(&s), serde_json::json!({ "closedSignIn": 42 }));
        let l = log(&s);
        assert!(l.contains("passes in a row panicked - stopping"), "{l}");
        assert!(l.contains("stopped (close)"), "{l}");
    }

    #[test]
    fn a_close_with_no_sign_in_ends_it_at_once_with_nothing_kept() {
        let s = setup("collect-host-close-no-sign-in");
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            rig(&s, Some("close"), false, 0),
        );
        assert_eq!(why, Why::Close);
        assert!(balloons(&s).is_empty());
        assert!(!s.paths.state().exists());
        let l = log(&s);
        assert!(!l.contains("closed by hand"), "{l}");
        assert!(l.contains("stopped (close)"), "{l}");
    }

    #[test]
    fn a_start_lifts_the_close_keeping_the_rest_and_a_stop_keeps_it() {
        let s = setup("collect-host-close-lifted");
        std::fs::write(s.paths.state(), r#"{"x":5,"closedSignIn":7,"y":[1]}"#).unwrap();
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            close_rig(&s, None, &[], 1),
        );
        assert_eq!(why, Why::Max);
        assert_eq!(
            state(&s),
            serde_json::json!({ "x": 5, "closedSignIn": null, "y": [1] })
        );
        // none to lift: the file not written
        let text = r#"{ "x":5 }"#;
        std::fs::write(s.paths.state(), text).unwrap();
        host(
            &s.data.to_string_lossy(),
            "0.11.22",
            close_rig(&s, None, &[], 1),
        );
        assert_eq!(std::fs::read_to_string(s.paths.state()).unwrap(), text);
        // a stop: kept against this sign-in
        let why = host(
            &s.data.to_string_lossy(),
            "0.11.22",
            close_rig(&s, Some("stop"), &[], 0),
        );
        assert_eq!(why, Why::Stop);
        assert_eq!(state(&s), serde_json::json!({ "x": 5, "closedSignIn": 42 }));
    }

    #[test]
    fn the_log_moves_to_dot_1_past_1_mb() {
        let s = setup("collect-host-log-roll");
        let p = s.paths.overlay_log();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, vec![b'x'; ROLL as usize + 1]).unwrap();
        let mut l = HostLog::new(p.clone());
        l.quiet("one");
        l.quiet("one");
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(text.matches("  one\n").count(), 1);
        assert!(p.with_extension("log.1").exists());
    }

    // --- the acting verbs' steps ([act]), on fake steps ----------------------

    /// A rig whose panel writes `verb`, its steps the fake's `plan`.
    fn step_rig(
        s: &Setup,
        verb: &'static str,
        max: u32,
        limit: Duration,
        plan: impl Fn(&Value) -> act::fake::Plan + 'static,
    ) -> (Rig<Scripted>, act::fake::Ins) {
        let mut r = rig(s, Some(verb), false, max);
        let (sp, ins) = act::fake::spawn(plan);
        r.steps = Some(act::fake::kit(sp, limit));
        (r, ins)
    }

    #[test]
    fn a_delete_runs_native_and_what_it_said_goes_to_the_panel() {
        let s = setup("collect-host-act-delete");
        let (r, ins) = step_rig(&s, "delete s:abc", 6, ostep_max(), |_| act::fake::Plan {
            out: act::fake::answer(
                false,
                serde_json::json!([{ "kind": "said", "about": "s:abc", "ms": 20000, "said": "delete",
                    "text": "Nothing deleted - that chat is not on the panel any more.", "tone": "warn" }]),
            ),
            ends: Some(Duration::ZERO),
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // the host's own code takes it ([crate::remove]), the row gone: no
        // step is asked, and it says what the step said
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        let ev = snap(&s)["events"].clone();
        let list = ev.as_array().unwrap();
        assert_eq!(list.len(), 1, "{ev}");
        assert_eq!(list[0]["kind"], "said");
        assert_eq!(list[0]["tone"], "warn");
        assert_eq!(list[0]["ms"], 20000);
        assert!(list[0]["id"].as_str().unwrap().ends_with("-1"));
        assert!(!log(&s).contains("not taken"), "{}", log(&s));
    }

    #[test]
    fn an_archive_runs_native_and_what_it_said_goes_to_the_panel() {
        let s = setup("collect-host-act-archive");
        let (r, ins) = step_rig(&s, "archive s:abc", 6, ostep_max(), |_| act::fake::Plan {
            out: act::fake::answer(
                false,
                serde_json::json!([{ "kind": "said", "about": "s:abc", "ms": 20000, "said": "archive",
                    "text": "Nothing archived - that chat is not on the panel any more.", "tone": "warn" }]),
            ),
            ends: Some(Duration::ZERO),
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        let ev = snap(&s)["events"].clone();
        let list = ev.as_array().unwrap();
        assert_eq!(list.len(), 1, "{ev}");
        assert_eq!(list[0]["kind"], "said");
        assert_eq!(list[0]["said"], "archive");
        assert_eq!(list[0]["tone"], "warn");
        assert!(!log(&s).contains("not taken"), "{}", log(&s));
    }

    fn ostep_max() -> Duration {
        crate::ostep::STEP_MAX
    }

    /// A file where the jobs folder is: the chip's inputs will not read, so
    /// it is the step's after all ([act::needs_step]).
    fn unlistable_queue(s: &Setup) {
        let q = s.paths.core.queue_dir();
        let _ = std::fs::remove_dir_all(&q);
        std::fs::create_dir_all(q.parent().unwrap()).unwrap();
        std::fs::write(&q, "").unwrap();
    }

    #[test]
    fn a_chips_answer_is_the_hosts_own_and_its_balloon_goes_to_the_panel() {
        let s = setup("collect-host-act-chip-native");
        let (id, _) = limit_chat(&s);
        let verb: &'static str = Box::leak(format!("auto-chip c:{id} dont").into_boxed_str());
        let (r, ins, _) = own_rig(&s, verb, 10, all_done);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // no step at all: the row is on the panel, the continue it names is not
        assert_eq!(ops(&ins), Vec::<String>::new());
        let ev = snap(&s)["events"].clone();
        assert!(
            ev.as_array()
                .unwrap()
                .iter()
                .any(|e| e["text"] == "That continue is gone already."),
            "{ev}"
        );
        let l = log(&s);
        assert!(
            l.contains("  auto-continue: don't continue a1000000 from the chip\n"),
            "{l}"
        );
        assert!(!l.contains("not taken"), "{l}");
    }

    #[test]
    fn with_no_steps_a_chip_is_still_answered_by_the_host() {
        let s = setup("collect-host-act-chip-nosteps");
        let (id, _) = limit_chat(&s);
        let verb: &'static str = Box::leak(format!("auto-chip c:{id} dont").into_boxed_str());
        let mut r = rig(&s, Some(verb), false, 10);
        r.own = true;
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let l = log(&s);
        assert!(
            l.contains("  auto-continue: don't continue a1000000 from the chip\n"),
            "{l}"
        );
        assert!(!l.contains("helper step off"), "{l}");
    }

    #[test]
    fn a_chip_with_an_unlistable_jobs_folder_is_the_step_and_its_balloon_goes_to_the_panel() {
        let s = setup("collect-host-act-chip");
        unlistable_queue(&s);
        let (r, ins) = step_rig(&s, "auto-chip s:abc dont", 6, ostep_max(), |_| {
            act::fake::Plan {
                out: act::fake::answer(
                    true,
                    serde_json::json!([{ "kind": "balloon", "text": "That continue is gone already.",
                    "title": "", "ms": 6000, "icon": "Info", "click": "", "keys": [] }]),
                ),
                ends: Some(Duration::ZERO),
            }
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let ins = ins.borrow();
        let chips: Vec<&Value> = ins.iter().filter(|i| i["op"] == "auto-chip").collect();
        assert_eq!(chips.len(), 1, "{ins:?}");
        assert_eq!(chips[0]["args"]["verb"], "auto-chip s:abc dont");
        let ev = snap(&s)["events"].clone();
        assert!(
            ev.as_array()
                .unwrap()
                .iter()
                .any(|e| e["text"] == "That continue is gone already."),
            "{ev}"
        );
        assert!(!log(&s).contains("not taken"), "{}", log(&s));
    }

    // --- the Slint console's Continue (`continue <keys>`) -------------------

    /// A limit chat in a folder that exists (the job's `cwd` must), `verb`
    /// the console's Continue on it as the 5th pass takes it, its console
    /// asked for from the start: the rig, the chat's id and the ask's key.
    fn continue_rig(
        s: &Setup,
        verb: impl Fn(&str) -> String,
    ) -> (Rig<Scripted>, act::fake::Ins, String, String) {
        let work = s.data.parent().unwrap().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let (id, key) = limit_chat_ago(s, 70, 60, &work.to_string_lossy());
        let verb: &'static str = Box::leak(verb(&id).into_boxed_str());
        let (r, ins, _) = own_rig(s, "hide", 14, all_done);
        r.panel
            .later
            .borrow_mut()
            .extend(["queue-show", "", "", "", verb]);
        (r, ins, id, key)
    }

    const SAYS_ONE: &str =
        "say dim queued 1 continue ahead of the prompts waiting - it goes when its limit is over";

    #[test]
    fn continue_queues_and_answers_the_ask() {
        let s = setup("collect-host-continue");
        let (r, ins, id, key) = continue_rig(&s, |id| format!("continue c:{id}"));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // the host's own code: no step
        assert_eq!(ops(&ins), Vec::<String>::new());
        let jobs = queued_jobs(&s);
        assert_eq!(jobs.len(), 1, "{jobs:?}");
        assert_eq!(jobs[0]["sessionId"], id.as_str());
        assert_eq!(jobs[0]["kind"], "continue");
        // the ask's chat marked continued, by the console, with its job's number
        let m: Value = serde_json::from_str(
            &std::fs::read_to_string(s.paths.auto_dir().join(format!("{key}.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(m["answer"], "continue");
        assert_eq!(m["source"], "console");
        assert_eq!(m["seq"], serde_json::json!([jobs[0]["seq"]]));
        // the console is told it was answered, then what was done
        let c = s.console.rec.borrow().lines.clone();
        let (a, say) = (
            c.iter().position(|l| l == "4101 answer"),
            c.iter().position(|l| *l == format!("4101 {SAYS_ONE}")),
        );
        assert!(a.is_some() && say.is_some() && a < say, "{c:?}");
        assert!(!c.iter().any(|l| l.contains("stale")), "{c:?}");
        let l = log(&s);
        assert!(
            l.contains("  ask: continued from the console - 1 of 1\n"),
            "{l}"
        );
        // and the ask is made no more
        assert_eq!(snap(&s)["header"]["ask"], Value::Null);
        assert!(!l.contains("not taken"), "{l}");
    }

    #[test]
    fn continue_finds_the_chat_among_the_asks_items_with_the_rows_off() {
        let s = setup("collect-host-continue-rows-off");
        std::fs::write(s.paths.core.config(), r#"{"overlay":{"cutOff":false}}"#).unwrap();
        let (r, ins, id, key) = continue_rig(&s, |id| format!("continue c:{id}"));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(ops(&ins), Vec::<String>::new());
        let jobs = queued_jobs(&s);
        assert_eq!(jobs.len(), 1, "{jobs:?}");
        assert_eq!(jobs[0]["sessionId"], id.as_str());
        assert!(s.paths.auto_dir().join(format!("{key}.json")).is_file());
        let c = s.console.rec.borrow().lines.clone();
        assert!(c.contains(&"4101 answer".to_string()), "{c:?}");
        assert!(c.contains(&format!("4101 {SAYS_ONE}")), "{c:?}");
    }

    #[test]
    fn continue_names_the_asks_key_as_well() {
        let s = setup("collect-host-continue-ask-key");
        let (r, _, id, key) = continue_rig(&s, |_| String::new());
        // the ask's own key, not the row's
        r.panel.later.borrow_mut().clear();
        let verb: &'static str = Box::leak(format!("continue {key}").into_boxed_str());
        r.panel
            .later
            .borrow_mut()
            .extend(["queue-show", "", "", "", verb]);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let jobs = queued_jobs(&s);
        assert_eq!(jobs.len(), 1, "{jobs:?}");
        assert_eq!(jobs[0]["sessionId"], id.as_str());
    }

    #[test]
    fn continue_of_a_key_the_pass_does_not_have_is_answered_stale() {
        let s = setup("collect-host-continue-stale");
        let (r, ins, _, _) = continue_rig(&s, |_| "continue c:no-such-chat".into());
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(ops(&ins), Vec::<String>::new());
        assert!(queued_jobs(&s).is_empty());
        let c = s.console.rec.borrow().lines.clone();
        assert!(c.contains(&"4101 answer stale".to_string()), "{c:?}");
        assert!(!c.iter().any(|l| l.contains(" say ")), "{c:?}");
        // the ask is still there to answer
        assert_ne!(snap(&s)["header"]["ask"], Value::Null);
    }

    #[test]
    fn a_continue_with_an_unlistable_jobs_folder_is_the_ask_answer_step() {
        let s = setup("collect-host-continue-step");
        let work = s.data.parent().unwrap().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let (id, key) = limit_chat_ago(&s, 70, 60, &work.to_string_lossy());
        unlistable_queue(&s);
        let verb: &'static str = Box::leak(format!("continue c:{id}").into_boxed_str());
        let (r, ins, _) = own_rig(&s, "hide", 14, |i| act::fake::Plan {
            out: match i["op"].as_str() {
                Some("ask-answer") => Some(
                    serde_json::json!({ "v": 1, "ok": true, "error": null, "w": null,
                        "result": { "done": true, "say": [],
                            "request": { "stale": false, "queued": 1, "watcher": "up" } } })
                    .to_string(),
                ),
                _ => act::fake::answer(true, serde_json::json!([])),
            },
            ends: Some(Duration::ZERO),
        });
        r.panel
            .later
            .borrow_mut()
            .extend(["queue-show", "", "", "", verb]);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let ins = ins.borrow();
        let go: Vec<&Value> = ins.iter().filter(|i| i["op"] == "ask-answer").collect();
        assert_eq!(go.len(), 1, "{ins:?}");
        assert_eq!(go[0]["args"]["answer"], "continue");
        assert_eq!(go[0]["args"]["source"], "console");
        assert_eq!(go[0]["args"]["keys"], serde_json::json!([key]));
        assert_eq!(go[0]["args"]["ask"]["keys"], serde_json::json!([key]));
        // what the step queued, said as the host says its own
        let c = s.console.rec.borrow().lines.clone();
        assert!(c.contains(&format!("4101 {SAYS_ONE}")), "{c:?}");
    }

    /// The column hides nothing of the panel, so a stale answer shows the
    /// panel opened out with the console up too.
    #[test]
    fn a_stale_answer_shows_the_panel_with_the_console_up() {
        let s = setup("collect-host-continue-step-stale");
        let work = s.data.parent().unwrap().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let (id, _) = limit_chat_ago(&s, 70, 60, &work.to_string_lossy());
        unlistable_queue(&s);
        let verb: &'static str = Box::leak(format!("continue c:{id}").into_boxed_str());
        let (r, _, _) = own_rig(&s, "hide", 14, |i| act::fake::Plan {
            out: match i["op"].as_str() {
                Some("ask-answer") => Some(
                    serde_json::json!({ "v": 1, "ok": true, "error": null, "w": null,
                        "result": { "done": true, "say": [],
                            "request": { "stale": true } } })
                    .to_string(),
                ),
                _ => act::fake::answer(true, serde_json::json!([])),
            },
            ends: Some(Duration::ZERO),
        });
        r.panel
            .later
            .borrow_mut()
            .extend(["queue-show", "", "", "", verb]);
        let ui = s.paths.console_ui();
        r.panel.hooks.borrow_mut().extend([
            Box::new(|| {}) as Box<dyn FnOnce()>,
            Box::new(move || con_word(&ui, 4101, true)),
        ]);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let c = s.console.rec.borrow().lines.clone();
        assert!(c.contains(&"4101 answer stale".to_string()), "{c:?}");
        assert_eq!(queued_commands(&s.paths, "show").len(), 1);
        assert_eq!(queued_commands(&s.paths, "expand").len(), 1);
    }

    #[test]
    fn what_a_continue_says_is_the_words_then_each_failure_on_one_line() {
        let args = |restart: bool, missing: i64| serde_json::json!({ "restart": restart, "missing": missing });
        let req = |q: i64, h: i64, f: &[&str]| serde_json::json!({ "stale": false, "queued": q, "had": h, "fails": f });
        assert_eq!(
            continue_said(&req(2, 1, &[]), &args(false, 0), 1),
            (
                false,
                "queued 2 continues ahead of the prompts waiting - one at a time, each when its limit is over; 1 had one already".into()
            )
        );
        // a restart's chats have no limit to wait for
        assert_eq!(
            continue_said(&req(1, 0, &[]), &args(true, 0), 1),
            (
                false,
                "queued 1 continue ahead of the prompts waiting".into()
            )
        );
        // up to N chats go at once: the words are board::go_words's
        assert_eq!(
            continue_said(&req(2, 0, &[]), &args(false, 0), 3).1,
            "queued 2 continues ahead of the prompts waiting - 2 at once, each when its limit is over"
        );
        assert_eq!(
            continue_said(&req(5, 0, &[]), &args(true, 0), 3).1,
            "queued 5 continues ahead of the prompts waiting - 3 at a time"
        );
        // a failure, a chat gone, and a title with a line break in it
        assert_eq!(
            continue_said(&req(0, 0, &["a\nb: not found"]), &args(false, 1), 1),
            (
                true,
                "queued 0 continues; a b: not found; 1 not on the list any more".into()
            )
        );
    }

    /// The rig's senders recorded: each launch asked of the machine.
    fn senders(r: &mut Rig<Scripted>) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
        let seen: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let s = seen.clone();
        r.seams.sender = std::sync::Arc::new(move |l, _| {
            s.lock()
                .unwrap()
                .push(l.command.clone().unwrap_or_default());
            Ok(())
        });
        seen
    }

    #[test]
    fn alerts_held_have_the_sender_started_on_windows_with_or_without_steps() {
        for steps in [true, false] {
            let s = setup(if steps {
                "collect-host-act-extras"
            } else {
                "collect-host-act-extras-none"
            });
            std::fs::write(s.paths.data().join("held.jsonl"), "{}\n").unwrap();
            let (mut r, ins) = step_rig(&s, "hide", 4, ostep_max(), |_| act::fake::Plan {
                out: act::fake::answer(true, serde_json::json!([])),
                ends: Some(Duration::ZERO),
            });
            if !steps {
                r.steps = None;
            }
            r.seams.is_windows = true;
            let started = senders(&mut r);
            let seen = started.clone();
            hold_look_until(&r, move || !seen.lock().unwrap().is_empty());
            assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
            // once in the passes: a minute between
            let started = started.lock().unwrap();
            assert_eq!(started.len(), 1, "{steps}: {started:?}");
            assert!(started[0].contains("Send-ChatqOutbox"), "{started:?}");
            assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
            assert!(
                log(&s).contains("the sender started for the summary"),
                "{}",
                log(&s)
            );
        }
    }

    #[test]
    fn a_config_only_powershell_reads_has_the_phone_extras_step_or_says_there_is_none() {
        for steps in [true, false] {
            let s = setup(if steps {
                "collect-host-act-extras-ps"
            } else {
                "collect-host-act-extras-ps-none"
            });
            std::fs::write(s.paths.data().join("held.jsonl"), "{}\n").unwrap();
            std::fs::write(s.paths.core.config(), "[1, 2]").unwrap();
            let (mut r, ins) = step_rig(&s, "hide", 4, ostep_max(), |_| act::fake::Plan {
                out: act::fake::answer(true, serde_json::json!([])),
                ends: Some(Duration::ZERO),
            });
            if !steps {
                r.steps = None;
            }
            r.seams.is_windows = true;
            let started = senders(&mut r);
            assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
            assert!(started.lock().unwrap().is_empty(), "{steps}");
            let ins = ins.borrow();
            let x: Vec<&Value> = ins.iter().filter(|i| i["op"] == "phone-extras").collect();
            assert_eq!(x.len(), usize::from(steps), "{ins:?}");
            if steps {
                assert!(x[0]["args"]["claudeHome"].is_string());
            }
            assert_eq!(
                log(&s).contains("phone: helper step off - no steps here"),
                !steps,
                "{}",
                log(&s)
            );
        }
    }

    #[test]
    fn alerts_held_through_quiet_hours_start_no_step() {
        // quiet hours from config.json as a whole, which the overlay's own
        // config leaves out: round the clock but a minute ahead
        let s = setup("collect-host-act-extras-quiet");
        std::fs::write(s.paths.data().join("held.jsonl"), "{}\n").unwrap();
        let now = chrono::Local::now();
        let at = |m| {
            (now + chrono::Duration::minutes(m))
                .format("%H:%M")
                .to_string()
        };
        // the minute outside them is 12 hours off, not the next one, which
        // the test could be in by the time its passes are over
        let cfg =
            serde_json::json!({ "quietHours": { "from": at(12 * 60 + 1), "to": at(12 * 60) } });
        std::fs::write(s.paths.core.config(), cfg.to_string()).unwrap();
        let (mut r, ins) = step_rig(&s, "hide", 4, ostep_max(), |_| act::fake::Plan {
            out: act::fake::answer(true, serde_json::json!([])),
            ends: Some(Duration::ZERO),
        });
        r.seams.is_windows = true;
        let started = senders(&mut r);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(started.lock().unwrap().is_empty());
        let ins = ins.borrow();
        assert!(!ins.iter().any(|i| i["op"] == "phone-extras"), "{ins:?}");
    }

    #[test]
    fn a_due_live_alert_is_the_hosts_own_and_its_memory_outlives_a_panicked_pass() {
        // the same with a PowerShell and with none
        for (name, steps) in [
            ("collect-host-act-alert", true),
            ("collect-host-act-alert-none", false),
        ] {
            a_due_live_alert(name, steps, false);
        }
    }

    /// The step's after all, and no PowerShell to run it: not queued, and so
    /// offered again as a lost job is.
    #[test]
    fn a_live_alert_refused_as_it_is_queued_is_offered_again() {
        a_due_live_alert("collect-host-act-alert-refused", false, true);
    }

    fn a_due_live_alert(name: &str, steps: bool, refused: bool) {
        let s = setup(name);
        let (mut r, ins) = step_rig(&s, "hide", 1, ostep_max(), |_| act::fake::Plan {
            out: act::fake::answer(true, serde_json::json!([])),
            ends: Some(Duration::ZERO),
        });
        r.seams.is_windows = true;
        r.seams.alive = Some(Box::new(|_| true));
        // the clock 30 s on from the start at each step of the test, and
        // one read that panics
        let ahead = Rc::new(std::cell::Cell::new(0i64));
        let boom = Rc::new(std::cell::Cell::new(false));
        let (a, b) = (ahead.clone(), boom.clone());
        r.seams.clock = Box::new(move || {
            assert!(!b.get(), "a pass's clock failed");
            chrono::Utc::now() + chrono::Duration::seconds(a.get())
        });
        std::fs::write(
            s.paths.core.config(),
            r#"{"ntfy":"topic","phoneWhilePresent":true}"#,
        )
        .unwrap();
        let reg = s.data.parent().unwrap().join("claude").join("sessions");
        std::fs::create_dir_all(&reg).unwrap();
        let entry = |status: &str| {
            let e = serde_json::json!({ "pid": 4242, "sessionId": "a1", "status": status,
                "kind": "interactive", "entrypoint": "claude-vscode", "cwd": "C:\\w", "name": "n" });
            std::fs::write(reg.join("4242.json"), e.to_string()).unwrap();
        };
        let mut ctx = Ctx::default();
        ctx.alerts.want = true;
        ctx.config.mine = read_config(&s.paths, &r).unwrap();
        let (tx, ran) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let native = act::NativeRunner::new(move |op, j| {
            tx.lock().unwrap().send((op, j.args.clone())).unwrap();
            Ok(act::Acted {
                done: true,
                say: Vec::new(),
                request: serde_json::json!({ "outcome": "sent" }),
            })
        });
        // true once: the job's inputs do not read this pass, and do the next
        let once = std::sync::atomic::AtomicBool::new(refused);
        let native = native
            .with_needs_step(move |_, _| once.swap(false, std::sync::atomic::Ordering::SeqCst));
        let kit = r.steps.as_ref().filter(|_| steps);
        let mut lanes =
            Some(act::Lanes::new(kit, "0.11.22", std::process::id()).with_native(native));
        let mut log = HostLog::new(s.paths.overlay_log());
        let cmds = verbs::CommandList::default();
        let ev = events::Events::new(s.paths.events(), 1);
        let mut busy = (false, false);
        let mut look = look::Look::default();
        let mut go = |ctx: &mut Ctx, r: &Rig<Scripted>, lanes: &mut Option<act::Lanes>| {
            one_pass(
                ctx,
                &s.paths,
                r,
                &cmds,
                &ev,
                false,
                console::Seen::default(),
                usage::Shown::default(),
                &mut busy,
                lanes,
                &mut look,
                &mut dying::SaveWatch::default(),
                &mut log,
            )
        };
        // the first pass notes the chat busy; it waits on you
        entry("busy");
        assert!(go(&mut ctx, &r, &mut lanes).is_some());
        entry("waiting");
        ahead.set(30);
        assert!(go(&mut ctx, &r, &mut lanes).is_some());
        // a pass that panics keeps the alerts' memory, and the snoozed chats
        // with the file they save to
        ctx.snooze.path = Some(s.paths.snooze());
        ctx.snooze.add("a1", "T", i64::MAX, "waiting");
        boom.set(true);
        assert!(go(&mut ctx, &r, &mut lanes).is_none());
        boom.set(false);
        assert!(ctx.snooze.chats.contains_key("a1"));
        assert!(ctx.snooze.path.is_some());
        ctx.snooze.remove("a1");
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        assert!(ran.try_recv().is_err());
        // 20 s waiting: needs input, to the host's own job
        ahead.set(60);
        assert!(go(&mut ctx, &r, &mut lanes).is_some());
        if refused {
            assert!(ran.try_recv().is_err());
            let said = std::fs::read_to_string(s.paths.overlay_log()).unwrap_or_default();
            assert!(
                said.contains("phone: helper step off - no steps here"),
                "{said}"
            );
            // past the 3 minutes between two of one event
            ahead.set(60 + 200);
            assert!(go(&mut ctx, &r, &mut lanes).is_some());
        }
        let (op, a) = ran.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(op, act::NativeOp::LiveAlert);
        assert!(ran.try_recv().is_err());
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        assert_eq!(
            (&a["sessionId"], &a["event"], &a["jobId"]),
            (
                &serde_json::json!("a1"),
                &serde_json::json!("needs input"),
                &Value::Null
            )
        );
        assert_eq!(a["entries"][0]["Cwd"], "C:\\w");
        assert_eq!(a["entries"][0]["Name"], "n");
    }

    #[test]
    fn the_switch_set_by_the_host_has_the_next_pass_read_the_config_again() {
        let s = setup("collect-host-act-auto");
        let (r, ins) = step_rig(&s, "auto-on", 6, ostep_max(), |_| act::fake::Plan {
            out: None,
            ends: None,
        });
        // the notice's mark is the job's last write
        let state = s.paths.core.auto_state();
        hold_look_until(&r, move || {
            json_says(&state, |v| &v["noticed"], true.into())
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // the host's own code ([crate::actions]): no step is asked
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        assert_eq!(snap(&s)["config"]["autoContinue"], "on");
        let l = log(&s);
        assert!(l.contains("  auto-continue on from overlay-cmd\n"), "{l}");
        assert!(!l.contains("not taken"), "{l}");
        // the switch turned on: since is now, and the notice said once
        let st: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.core.auto_state()).unwrap())
                .unwrap();
        assert!(st["since"].is_string(), "{st}");
        assert_eq!(st["noticed"], true);
        let ev = snap(&s)["events"].to_string();
        assert_eq!(ev.matches("chatq now continues chats").count(), 1, "{ev}");
    }

    #[test]
    fn a_setting_saved_by_the_host_is_read_again() {
        let s = setup("collect-host-act-config");
        let (r, ins) = step_rig(&s, "config maxRows 7", 5, ostep_max(), |_| {
            act::fake::Plan {
                out: None,
                ends: None,
            }
        });
        let config = s.paths.core.config();
        hold_look_until(&r, move || {
            json_says(&config, |v| &v["overlay"]["maxRows"], 7.into())
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        assert_eq!(snap(&s)["config"]["maxRows"], 7);
    }

    #[test]
    fn a_step_that_hangs_is_killed_logged_once_and_the_passes_go_on() {
        let s = setup("collect-host-act-hang");
        // a chip is the one acting verb a step still answers, where its jobs
        // folder will not list
        unlistable_queue(&s);
        let (mut r, ins) = step_rig(
            &s,
            "auto-chip s:abc dont",
            12,
            Duration::from_millis(100),
            |_| act::fake::Plan {
                out: None,
                ends: None,
            },
        );
        r.panel.again = Some(Rc::default());
        // 30 ms a pass at least: a fast PC takes all 12 in 40 ms, before
        // the first step is past its 100
        for _ in 0..12 {
            let slow = || std::thread::sleep(Duration::from_millis(30));
            r.panel.hooks.borrow_mut().push_back(Box::new(slow));
        }
        // the passes never waited on it: all 12 are taken though its steps
        // never end. Not timed: a pass takes what the machine gives it (some
        // 300 ms with the whole suite running), and a step that was waited
        // on would be killed at its 100 ms all the same
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(
            ins.borrow().len() >= 2,
            "a chip answer at each pass, one at a time"
        );
        let l = log(&s);
        assert_eq!(
            l.matches("  panel auto-chip: helper step ran past 100 ms\n")
                .count(),
            1,
            "{l}"
        );
        assert!(!l.contains("not taken"), "{l}");
        // no killed step's file left: at most the In of the last one
        // started (act steps 1, 4, 7, ...), still running as the host ended
        let last = 3 * ins.borrow().len() - 2;
        let left: Vec<String> = std::fs::read_dir(s.paths.core.native_dir())
            .map(|d| {
                d.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|f| f.starts_with("ostep-"))
                    .collect()
            })
            .unwrap_or_default();
        let ok = format!("ostep-{}-{last}.in.json", std::process::id());
        assert!(left.iter().all(|f| *f == ok), "{left:?}, not only {ok}");
    }

    #[test]
    fn crash_off_then_on_each_run_in_the_host_with_no_crash_switch_of_the_hosts() {
        let s = setup("collect-host-act-crash");
        let mut r = rig(&s, None, false, 6);
        r.panel.later.borrow_mut().extend(["crash-off", "crash-on"]);
        let (sp, ins) = act::fake::spawn(|_| act::fake::Plan {
            out: None,
            ends: None,
        });
        r.steps = Some(act::fake::kit(sp, ostep_max()));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        // nothing of this pass's config in either: each compares with
        // config.json as the one before left it, so a quick on after an off
        // is never taken for nothing to do
        let l = log(&s);
        let on = l.find("  crash continue on from the panel\n");
        let off = l.find("  crash continue off from the panel\n");
        assert!(off.is_some() && on > off, "{l}");
        let cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.core.config()).unwrap()).unwrap();
        assert_eq!(cfg["autoContinueCrash"], true);
    }

    #[test]
    fn the_switch_set_on_while_closing_says_its_notice_once_the_close_is_taken_back() {
        let s = setup("collect-host-act-notice");
        let mut r = close_rig(&s, None, &["close", "auto-on", "", "show"], 12);
        let (sp, ins) = act::fake::spawn(|_| act::fake::Plan {
            out: None,
            ends: None,
        });
        r.steps = Some(act::fake::kit(sp, ostep_max()));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        // set while closing, the notice left; said once the close was taken
        // back
        let ev = std::fs::read_to_string(s.paths.events()).unwrap();
        assert_eq!(ev.matches("chatq now continues chats").count(), 1, "{ev}");
        assert!(log(&s).contains("  the close by hand taken back\n"));
        assert!(log(&s).contains("  auto-continue on from overlay-cmd\n"));
    }

    #[test]
    fn the_switch_set_on_while_closing_then_off_leaves_no_notice() {
        let s = setup("collect-host-act-notice-off");
        let mut r = close_rig(&s, None, &["close", "auto-on", "auto-off", "", "show"], 12);
        let (sp, ins) = act::fake::spawn(|_| act::fake::Plan {
            out: None,
            ends: None,
        });
        r.steps = Some(act::fake::kit(sp, ostep_max()));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        let ev = std::fs::read_to_string(s.paths.events()).unwrap_or_default();
        assert!(!ev.contains("chatq now continues chats"), "{ev}");
        let cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.core.config()).unwrap()).unwrap();
        assert_eq!(cfg["autoContinue"], "off");
    }

    // --- the console ([console]), on stand-in consoles ----------------------

    /// console-ui.json as the console's process writes it, now.
    fn con_word(p: &Path, pid: u32, shown: bool) {
        let at = chrono::Utc::now().timestamp_millis();
        let v = serde_json::json!({ "pid": pid, "at": at, "shown": shown, "underWay": false,
            "events": [], "hwnd": 3_214_567 });
        std::fs::write(p, v.to_string()).unwrap();
    }

    fn con_lines(s: &console::tests::Spawner) -> String {
        s.rec.borrow().lines.join(",")
    }

    /// The ids in the snapshot's `commands` under `paths` that say `verb`.
    fn queued_commands(paths: &OverlayPaths, verb: &str) -> Vec<i64> {
        let snap: Value =
            serde_json::from_str(&std::fs::read_to_string(paths.overlay()).unwrap()).unwrap();
        snap["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["verb"] == verb)
            .map(|c| c["id"].as_i64().unwrap())
            .collect()
    }

    /// The snapshot's `ui.console` and `ui.consoleWin` under `paths`.
    fn console_in(paths: &OverlayPaths) -> (Value, Value) {
        let snap: Value =
            serde_json::from_str(&std::fs::read_to_string(paths.overlay()).unwrap()).unwrap();
        (
            snap["ui"]["console"].clone(),
            snap["ui"]["consoleWin"].clone(),
        )
    }

    /// The host over `r` with `hooks`, one a pass, all of which must run.
    fn run_hooks(s: &Setup, r: Rig<Scripted>, hooks: Vec<Box<dyn FnOnce()>>) {
        let count = hooks.len();
        r.panel.hooks.borrow_mut().extend(hooks);
        let hk = r.panel.hooks.clone();
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(
            hk.borrow().is_empty(),
            "{} of {count} hooks ran",
            count - hk.borrow().len()
        );
    }

    #[test]
    fn each_queue_verb_of_the_panel_reaches_the_console_a_pass_at_a_time() {
        let s = setup("collect-host-console");
        let r = close_rig(&s, None, &[], 9);
        let (c, cmd) = (s.console.clone(), s.paths.cmd());
        let say = |verbs: &'static [&'static str]| {
            let cmd = cmd.clone();
            move || {
                for v in verbs {
                    write_verb(&cmd, v).unwrap();
                }
            }
        };
        let mut hooks: Vec<Box<dyn FnOnce()>> = Vec::new();
        // 1: a restore
        hooks.push(Box::new(say(&["queue-quiet"])));
        // 2: started, not let come forward; then a chat's queued line
        {
            let (c, say) = (c.clone(), say(&["queue-show ab12-cd"]));
            hooks.push(Box::new(move || {
                assert_eq!(c.rec.borrow().spawns, ["quiet"]);
                assert!(c.rec.borrow().grants.is_empty());
                assert_eq!(con_lines(&c), "");
                say();
            }));
        }
        // 3: brought up with the keyboard, the chat named, no second
        // process; then the panel is hidden
        {
            let (c, say) = (c.clone(), say(&["queue-hide"]));
            hooks.push(Box::new(move || {
                assert_eq!(con_lines(&c), "4101 show,4101 chat ab12-cd");
                assert_eq!(c.rec.borrow().grants, [4101]);
                assert_eq!(c.rec.borrow().spawns.len(), 1);
                say();
            }));
        }
        // 4: told back; then the panel is up again
        {
            let (c, say) = (c.clone(), say(&["queue-quiet"]));
            hooks.push(Box::new(move || {
                assert_eq!(c.rec.borrow().lines.last().unwrap(), "4101 back");
                say();
            }));
        }
        // 5: told quiet; then the verbs that act on the panel alone, and a
        // reload
        {
            let c = c.clone();
            let say = say(&["lock", "hide", "collapse", "reset", "reload"]);
            hooks.push(Box::new(move || {
                assert_eq!(c.rec.borrow().lines.last().unwrap(), "4101 quiet");
                assert_eq!(c.rec.borrow().grants, [4101]);
                say();
            }));
        }
        // 6: none of those shut it; then the close
        {
            let (c, say) = (c.clone(), say(&["close"]));
            hooks.push(Box::new(move || {
                assert_eq!(c.rec.borrow().lines.len(), 5, "{}", con_lines(&c));
                assert_eq!(c.rec.borrow().lines[4], "4101 reload");
                say();
            }));
        }
        // 7: hidden with the panel
        {
            let c = c.clone();
            hooks.push(Box::new(move || {
                assert_eq!(c.rec.borrow().lines.last().unwrap(), "4101 back");
            }));
        }
        run_hooks(&s, r, hooks);
        // the host's end tells it to go
        assert_eq!(c.rec.borrow().lines.last().unwrap(), "4101 closed");
        assert_eq!(*s.relaunched.borrow(), 0);
        let l = log(&s);
        assert!(!l.contains("not taken"), "{l}");
        assert!(l.contains("  console: started 4101 (quiet)\n"), "{l}");
    }

    #[test]
    fn each_console_verb_from_outside_is_handed_to_the_panel() {
        let s = setup("collect-host-console-outside");
        let r = close_rig(
            &s,
            None,
            &[
                "console",
                "console-key",
                "console-back",
                "hotkey",
                "console-ui",
            ],
            8,
        );
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // one command each, in the order asked
        let ids: Vec<i64> = ["queue on", "queue key", "queue off", "hotkey"]
            .iter()
            .flat_map(|v| queued_commands(&s.paths, v))
            .collect();
        assert_eq!(ids, [1, 2, 3, 4]);
        // the panel starts it, not the host
        assert!(s.console.rec.borrow().spawns.is_empty());
        assert!(!log(&s).contains("not taken"));
    }

    #[test]
    fn the_snapshot_says_whether_the_console_shows_and_its_window() {
        let s = setup("collect-host-console-shown");
        let r = close_rig(&s, None, &["queue-quiet"], 9);
        let (ui, paths) = (s.paths.console_ui(), s.paths.clone());
        let none = (Value::from(false), Value::from(0));
        let mut hooks: Vec<Box<dyn FnOnce()>> = Vec::new();
        // 1: the verb written; 2: started, then its word that it shows
        hooks.push(Box::new(|| {}));
        {
            let (ui, p, none) = (ui.clone(), paths.clone(), none.clone());
            hooks.push(Box::new(move || {
                assert_eq!(console_in(&p), none);
                con_word(&ui, 4101, true);
            }));
        }
        // 3: (a snapshot is made before its pass's word); 4: shown, then
        // its word that it shows no more
        hooks.push(Box::new(|| {}));
        {
            let (ui, p) = (ui.clone(), paths.clone());
            hooks.push(Box::new(move || {
                assert_eq!(console_in(&p), (true.into(), 3_214_567.into()));
                con_word(&ui, 4101, false);
            }));
        }
        hooks.push(Box::new(|| {}));
        {
            let (p, none) = (paths.clone(), none.clone());
            hooks.push(Box::new(move || assert_eq!(console_in(&p), none)));
        }
        run_hooks(&s, r, hooks);
    }

    #[test]
    fn a_console_that_ends_untold_closes_the_panels_column() {
        let s = setup("collect-host-console-gone");
        let r = close_rig(&s, None, &["queue-show"], 9);
        let (c, ui, paths) = (s.console.clone(), s.paths.console_ui(), s.paths.clone());
        let mut hooks: Vec<Box<dyn FnOnce()>> = Vec::new();
        hooks.push(Box::new(|| {}));
        hooks.push(Box::new(move || con_word(&ui, 4101, true)));
        hooks.push(Box::new(|| {}));
        {
            let (c, p) = (c.clone(), paths.clone());
            hooks.push(Box::new(move || {
                assert!(queued_commands(&p, "queue off").is_empty());
                c.rec.borrow_mut().gone.push(4101);
            }));
        }
        hooks.push(Box::new(|| {}));
        {
            let p = paths.clone();
            hooks.push(Box::new(move || {
                assert_eq!(queued_commands(&p, "queue off").len(), 1);
                assert_eq!(console_in(&p), (false.into(), 0.into()));
            }));
        }
        run_hooks(&s, r, hooks);
        // said once, and not started again: no show was owed it
        assert_eq!(queued_commands(&s.paths, "queue off").len(), 1);
        assert_eq!(c.rec.borrow().spawns, ["show"]);
        let l = log(&s);
        assert!(l.contains("  console: started 4101 (show)\n"), "{l}");
        assert!(l.contains("  console: 4101 ended (0)\n"), "{l}");
    }

    /// The panel's `queue-hide` ends the console, which the host must not
    /// report as `queue off`: the panel would forget the column was open. So
    /// for a fold and unfold, and for a close and reopen quicker than the
    /// process's end. An end nobody asked for still is.
    #[test]
    fn a_console_told_back_ends_without_closing_the_panels_column() {
        let s = setup("collect-host-console-told-back");
        let r = close_rig(&s, None, &["queue-quiet"], 12);
        let (c, ui, paths) = (s.console.clone(), s.paths.console_ui(), s.paths.clone());
        let cmd = s.paths.cmd();
        let say = |verbs: &'static [&'static str]| {
            let cmd = cmd.clone();
            move || {
                for v in verbs {
                    write_verb(&cmd, v).unwrap();
                }
            }
        };
        let mut hooks: Vec<Box<dyn FnOnce()>> = Vec::new();
        hooks.push(Box::new(|| {}));
        // 2: shown; then folded
        {
            let (ui, say) = (ui.clone(), say(&["queue-hide"]));
            hooks.push(Box::new(move || {
                con_word(&ui, 4101, true);
                say();
            }));
        }
        // 3: told back, and it ends
        {
            let c = c.clone();
            hooks.push(Box::new(move || {
                assert_eq!(c.rec.borrow().lines, ["4101 back"]);
                c.rec.borrow_mut().gone.push(4101);
            }));
        }
        hooks.push(Box::new(|| {}));
        // 5: unfolded
        {
            let (p, say) = (paths.clone(), say(&["queue-quiet"]));
            hooks.push(Box::new(move || {
                assert!(queued_commands(&p, "queue off").is_empty());
                say();
            }));
        }
        // 6: closed and opened again before the process has ended
        {
            let (c, say) = (c.clone(), say(&["queue-hide", "queue-show"]));
            hooks.push(Box::new(move || {
                assert_eq!(c.rec.borrow().spawns, ["quiet", "quiet"]);
                say();
            }));
        }
        {
            let c = c.clone();
            hooks.push(Box::new(move || {
                c.rec.borrow_mut().gone.push(4102);
            }));
        }
        hooks.push(Box::new(|| {}));
        // 9: a third in its place; it ends with nobody having asked
        {
            let (c, p) = (c.clone(), paths.clone());
            hooks.push(Box::new(move || {
                assert_eq!(c.rec.borrow().spawns, ["quiet", "quiet", "show"]);
                assert!(queued_commands(&p, "queue off").is_empty());
                c.rec.borrow_mut().gone.push(4103);
            }));
        }
        hooks.push(Box::new(|| {}));
        {
            let p = paths.clone();
            hooks.push(Box::new(move || {
                assert_eq!(queued_commands(&p, "queue off").len(), 1);
            }));
        }
        run_hooks(&s, r, hooks);
    }

    #[test]
    fn a_console_that_will_not_start_closes_the_panels_column() {
        let s = setup("collect-host-console-no-start");
        let mut r = close_rig(&s, None, &["queue-show ab12"], 5);
        r.console = Box::new(console::tests::Spawner {
            fail: Some("Access is denied.".into()),
            ..console::tests::Spawner::default()
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(queued_commands(&s.paths, "queue off").len(), 1);
    }

    #[test]
    fn open_console_asks_the_panel_for_the_queue_once() {
        let s = setup("collect-host-console-open");
        let mut r = rig(&s, None, false, 6);
        r.open = true;
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(queued_commands(&s.paths, "queue on").len(), 1);
        assert!(s.console.rec.borrow().spawns.is_empty());
    }

    #[test]
    fn a_console_verb_in_the_4_s_takes_the_close_back_and_asks_for_the_queue() {
        let s = setup("collect-host-close-console");
        let r = close_rig(&s, None, &["close", "queue-quiet", "console"], 7);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let l = log(&s);
        assert_eq!(
            l.matches("  the close by hand taken back\n").count(),
            1,
            "{l}"
        );
        assert_eq!(queued_commands(&s.paths, "queue on").len(), 1);
        // the panel's restore, while closing: not taken
        assert!(s.console.rec.borrow().spawns.is_empty());
    }

    #[test]
    fn open_console_not_yet_asked_for_is_handed_on_with_a_restart() {
        let s = setup("collect-host-console-hand-on");
        let mut r = rig(&s, None, false, 0);
        r.open = true;
        // the first pass's restart ends it before the panel is asked
        let (cmd, calls) = (s.paths.cmd(), Rc::new(RefCell::new(0u32)));
        r.seams.clock = Box::new(move || {
            *calls.borrow_mut() += 1;
            if *calls.borrow() == 2 {
                write_verb(&cmd, "restart").unwrap();
            }
            chrono::Utc::now()
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Restart);
        assert_eq!(*s.relaunched.borrow(), 1);
        assert_eq!(*s.opened_on.borrow(), vec![true]);
        // asked for, it is the panel's to remember: nothing handed on
        let s = setup("collect-host-console-opened");
        let mut r = rig(&s, None, false, 0);
        r.open = true;
        r.panel.later.borrow_mut().extend(["", "restart"]);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Restart);
        assert_eq!(*s.opened_on.borrow(), vec![false]);
    }

    #[test]
    fn a_restart_hands_no_console_on() {
        let s = setup("collect-host-console-restart-shown");
        let r = close_rig(&s, None, &["queue-show"], 0);
        let (c, ui, cmd) = (s.console.clone(), s.paths.console_ui(), s.paths.cmd());
        r.panel.hooks.borrow_mut().extend([
            Box::new(|| {}) as Box<dyn FnOnce()>,
            Box::new(move || con_word(&ui, 4101, true)),
            Box::new(move || write_verb(&cmd, "restart").unwrap()),
        ]);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Restart);
        assert_eq!(*s.opened_on.borrow(), vec![false]);
        // its process ends with the host's
        assert_eq!(c.rec.borrow().lines.last().unwrap(), "4101 closed");
    }

    #[test]
    fn a_settings_step_tells_the_console_reload_as_it_ends() {
        let s = setup("collect-host-console-config");
        let (r, _) = step_rig(&s, "queue-show", 6, ostep_max(), |_| act::fake::Plan {
            out: act::fake::answer(true, serde_json::json!([])),
            ends: Some(Duration::ZERO),
        });
        r.panel.later.borrow_mut().extend(["config maxRows 7"]);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // the panel's `queue-show` as it starts; then a setting, saved by
        // its step
        assert!(
            con_lines(&s.console).contains("4101 reload"),
            "{}",
            con_lines(&s.console)
        );
    }

    #[test]
    fn two_early_ends_in_a_row_are_said_once_and_the_console_is_not_started_again() {
        let s = setup("collect-host-console-early-pass");
        let n = console::tests::Spawner {
            early: Some(console::ENDED_EARLY.into()),
            ..console::tests::Spawner::default()
        };
        let mut r = close_rig(&s, None, &["queue-show"], 8);
        r.console = Box::new(n.clone());
        let mut hooks: Vec<Box<dyn FnOnce()>> = Vec::new();
        hooks.push(Box::new(|| {}));
        // 2: the console started; it ends with no word
        {
            let n = n.clone();
            hooks.push(Box::new(move || {
                assert_eq!(n.rec.borrow().spawns, ["show"]);
                let mut r = n.rec.borrow_mut();
                r.codes.push((4101, 101));
                r.gone.push(4101);
            }));
        }
        // 3: started again, nothing said; it ends with no word again
        {
            let n = n.clone();
            hooks.push(Box::new(move || {
                assert_eq!(n.rec.borrow().spawns, ["show", "show"]);
                assert_eq!(n.rec.borrow().early_asked, 0);
                let mut r = n.rec.borrow_mut();
                r.codes.push((4102, 101));
                r.gone.push(4102);
            }));
        }
        // 4: said, and not started a third time
        {
            let n = n.clone();
            hooks.push(Box::new(move || {
                assert_eq!(n.rec.borrow().spawns, ["show", "show"]);
                assert_eq!(n.rec.borrow().early_asked, 1);
            }));
        }
        run_hooks(&s, r, hooks);
        let words = "the console could not start - data/logs/overlay-console.log says why";
        let l = log(&s);
        assert!(l.contains(&format!("  console: {words}\n")), "{l}");
        assert!(
            std::fs::read_to_string(s.paths.events())
                .unwrap()
                .contains(words)
        );
        assert_eq!(l.matches(words).count(), 1, "{l}");
        // the panel's column closed once, after the retry
        assert_eq!(queued_commands(&s.paths, "queue off").len(), 1);
    }

    #[test]
    fn phone_starts_the_dialog_and_is_not_logged_as_not_taken() {
        let s = setup("collect-host-phone-pass");
        let mut r = rig(&s, Some("phone"), false, 3);
        r.panel.again = Some(Rc::default());
        // a host started from Windows PowerShell: the dialog's module path
        // put back all the same, as the host cannot tell who started it
        r.env.fl = Flavour::Desktop;
        let n = Rc::new(RefCell::new(0u32));
        let m = n.clone();
        r.phone = Box::new(move |_, fl| {
            assert_eq!(fl, Flavour::Core);
            *m.borrow_mut() += 1;
            Ok(())
        });
        std::fs::write(s.paths.script(), "").unwrap();
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // not on the first pass, as -OnCycle; nothing off Windows
        assert_eq!(*n.borrow() >= 1, cfg!(windows), "{}", n.borrow());
        assert!(!log(&s).contains("not taken"));
    }

    #[test]
    fn with_no_steps_an_acting_verb_is_said_off_once() {
        let s = setup("collect-host-act-off");
        // the chip's answer is the one acting verb still a step, where its
        // jobs folder will not list
        unlistable_queue(&s);
        let mut r = rig(&s, Some("auto-chip s:abc dont"), false, 5);
        r.panel.again = Some(Rc::default());
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let l = log(&s);
        assert_eq!(
            l.matches("panel auto-chip: helper step off - no steps here")
                .count(),
            1,
            "{l}"
        );
    }

    #[test]
    fn with_no_steps_a_setting_is_still_saved_by_the_host() {
        let s = setup("collect-host-act-config-native");
        let r = rig(&s, Some("config maxRows 5"), false, 5);
        let config = s.paths.core.config();
        hold_look_until(&r, move || {
            json_says(&config, |v| &v["overlay"]["maxRows"], 5.into())
        });
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(s.paths.core.config()).unwrap()).unwrap();
        assert_eq!(cfg["overlay"]["maxRows"], 5);
        assert_eq!(snap(&s)["config"]["maxRows"], 5);
        let l = log(&s);
        assert!(l.contains("  settings: maxRows from the panel\n"), "{l}");
        assert!(!l.contains("helper step"), "{l}");
    }

    /// card.json once the card thread has written it: the host may have
    /// ended first, the thread does not hold its exit.
    fn card_json(s: &Setup) -> Value {
        let p = s.paths.card();
        let t = Instant::now();
        loop {
            if let Ok(x) = std::fs::read_to_string(&p)
                && let Ok(v) = serde_json::from_str(&x)
            {
                return v;
            }
            assert!(t.elapsed() < Duration::from_secs(10), "no card.json");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_card_is_written_with_no_steps() {
        let s = setup("collect-host-card-nosteps");
        let mut r = rig(&s, Some("card s:abc"), false, 5);
        r.panel.again = Some(Rc::default());
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let c = card_json(&s);
        assert_eq!(c["key"], "s:abc");
        // no such row in this rig's snapshot: the card is null
        assert_eq!(c["model"], Value::Null);
        assert!(c["at"].as_i64().unwrap() > 0);
        let l = log(&s);
        assert!(!l.contains("helper step off"), "{l}");
        assert!(!l.contains("panel card:"), "{l}");
    }

    /// A chat the console's search found, too old for any row: its card is
    /// read from the row the console wrote.
    #[test]
    fn a_card_of_the_consoles_pick_needs_no_row() {
        let s = setup("collect-host-card-written");
        let mut r = rig(&s, Some("card recent:abc"), false, 5);
        r.panel.again = Some(Rc::default());
        let row = serde_json::json!({ "key": "recent:abc", "kind": "recent",
            "provider": "claude", "status": "recent", "sessionId": "abc",
            "title": "An old chat", "project": "w", "cwd": "C:/w" });
        std::fs::write(s.paths.console_write(), row.to_string()).unwrap();
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let c = card_json(&s);
        assert_eq!(c["key"], "recent:abc");
        assert!(c["model"].is_object(), "{c}");
    }

    #[test]
    fn a_card_is_answered_while_an_act_step_runs() {
        let s = setup("collect-host-card-beside-act");
        unlistable_queue(&s);
        let (mut r, ins) = step_rig(
            &s,
            "auto-chip s:abc dont",
            6,
            Duration::from_secs(60),
            |_| act::fake::Plan {
                out: act::fake::answer(false, serde_json::json!([])),
                ends: Some(Duration::from_secs(30)),
            },
        );
        r.panel.later.borrow_mut().push_back("card s:abc");
        r.panel.again = Some(Rc::default());
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // the chip step is still running, and the card is there
        assert_eq!(ins.borrow().len(), 1);
        assert_eq!(card_json(&s)["key"], "s:abc");
    }

    // --- usage's asks ([usage]), on a fake fetch -------------------------------

    use crate::usage_fetch::{Ctx as FetchCtx, Fetch, Limits};
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The fetch the host asks, answering as the step did and noting what
    /// it was asked. `hang` names a provider that never answers in time:
    /// it waits, deaf to its deadline, for the host's stop.
    #[derive(Clone, Default)]
    struct Fake {
        calls: Arc<Mutex<Vec<String>>>,
        hang: Option<&'static str>,
        saw_stop: Arc<AtomicBool>,
    }

    impl Fake {
        fn note(&self, what: String, who: &str, ctx: &FetchCtx) {
            self.calls.lock().unwrap().push(what);
            if self.hang == Some(who) {
                while !ctx.stopped() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                self.saw_stop.store(true, Ordering::SeqCst);
                // an answer after the host is gone: dropped
            }
        }
    }

    impl Fetch for Fake {
        fn claude(&self, home: &str, ctx: &FetchCtx) -> Value {
            self.note(format!("claude {home}"), "claude", ctx);
            let w = serde_json::json!([{ "label": "5h", "percent": 40.0,
                "resetsAt": "2030-01-01T03:00:00.0000000Z", "severity": "normal" }]);
            serde_json::json!({ "ok": true, "status": 200, "windows": w, "why": null,
                "retryAfter": null, "auth": false })
        }

        fn copilot(&self, ctx: &FetchCtx) -> Value {
            self.note("copilot".into(), "copilot", ctx);
            crate::usage_fetch::fail_copilot("no GitHub CLI", true)
        }

        fn codex(&self, home: &str, ctx: &FetchCtx) -> Value {
            self.note(format!("codex {home}"), "codex", ctx);
            crate::usage_fetch::fail_codex("codex app-server: no codex CLI", true)
        }

        fn antigravity(&self, ctx: &FetchCtx) -> Value {
            self.note("antigravity".into(), "antigravity", ctx);
            crate::usage_fetch::fail_antigravity("no agy CLI", true)
        }
    }

    fn net_rig(s: &Setup, max: u32, fake: &Fake, limits: Limits) -> Rig<Scripted> {
        let mut r = rig(s, None, false, max);
        r.net = Some(usage::NetKit {
            fetch: Arc::new(fake.clone()),
            limits,
        });
        r
    }

    fn roomy() -> Limits {
        Limits {
            claude: Duration::from_secs(5),
            copilot: Duration::from_secs(5),
            codex: Duration::from_secs(5),
            antigravity: Duration::from_secs(5),
            grace: Duration::from_secs(1),
        }
    }

    fn calls(f: &Fake) -> Vec<String> {
        let mut c = f.calls.lock().unwrap().clone();
        c.sort();
        c
    }

    #[test]
    fn a_refresh_is_fetched_in_rust_and_its_answer_shown_with_no_step() {
        let s = setup("collect-host-usage-ask");
        let fake = Fake::default();
        let mut r = net_rig(&s, 8, &fake, roomy());
        r.panel.verb = Some("refresh");
        // a step lane that would show any step the asks started
        let (sp, ins) = act::fake::spawn(|_| act::fake::Plan {
            out: None,
            ends: Some(Duration::ZERO),
        });
        r.steps = Some(act::fake::kit(sp, ostep_max()));
        // the four fetches run on threads of their own: the pass after the
        // ask waits until all four have been asked
        let asked = fake.calls.clone();
        hold_look_until(&r, move || asked.lock().unwrap().len() >= 4);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // asked once, all four, with the homes: none is due again
        let root = s.data.parent().unwrap();
        let home = |n: &str| root.join(n).to_string_lossy().into_owned();
        assert_eq!(
            calls(&fake),
            [
                "antigravity".to_string(),
                "claude ".to_string() + &home("claude"),
                "codex ".to_string() + &home("codex"),
                "copilot".to_string()
            ]
        );
        assert!(ins.borrow().is_empty(), "{:?}", ins.borrow());
        let sn = snap(&s);
        let usage = sn["header"]["usage"].as_array().unwrap().clone();
        assert_eq!(usage.len(), 1, "{usage:?}");
        assert_eq!(usage[0]["provider"], "Claude");
        assert_eq!(usage[0]["source"], "live");
        assert_eq!(usage[0]["windows"][0]["percent"], 40);
        assert_eq!(sn["ui"]["spin"], false);
        // quiet: nothing logged
        assert!(!log(&s).contains("usage:"), "{}", log(&s));
    }

    #[test]
    fn a_slow_provider_is_its_own_failure_alone() {
        let s = setup("collect-host-usage-deadline");
        let fake = Fake {
            hang: Some("copilot"),
            ..Fake::default()
        };
        // the others answer the moment their thread runs, which a loaded
        // machine can be late to: only Copilot's time is the short one it
        // has to pass
        let limits = Limits {
            claude: Duration::from_secs(30),
            copilot: Duration::from_millis(100),
            codex: Duration::from_secs(30),
            antigravity: Duration::from_secs(30),
            grace: Duration::from_millis(50),
        };
        let r = net_rig(&s, 14, &fake, limits);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let sn = snap(&s);
        // Claude's answer kept and shown, no why of its own
        assert_eq!(sn["header"]["usage"][0]["provider"], "Claude");
        assert_eq!(sn["header"]["usageWhy"], Value::Null);
        assert_eq!(sn["ui"]["spin"], false);
        // Copilot's failure said once; Codex's and Antigravity's quiet ones
        // not at all
        let l = log(&s);
        assert_eq!(
            l.matches(
                "  copilot usage: gh gave no answer in 20 s
"
            )
            .count(),
            1,
            "{l}"
        );
        assert!(!l.contains("codex usage:"), "{l}");
        assert!(!l.contains("antigravity usage:"), "{l}");
        assert!(!l.contains("  usage:"), "{l}");
    }

    #[test]
    fn an_ask_out_turns_the_refresh_icon_and_is_stopped_with_the_host() {
        let s = setup("collect-host-usage-spin");
        let fake = Fake {
            hang: Some("claude"),
            ..Fake::default()
        };
        let r = net_rig(&s, 4, &fake, roomy());
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert_eq!(snap(&s)["ui"]["spin"], true);
        // the host's end told the fetch to stop, none outlives it
        let t = Instant::now();
        while !fake.saw_stop.load(Ordering::SeqCst) && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            fake.saw_stop.load(Ordering::SeqCst),
            "the fetch was not stopped"
        );
    }

    #[test]
    fn with_no_net_lane_nothing_is_asked_and_a_refresh_is_taken() {
        let s = setup("collect-host-usage-none");
        let mut r = rig(&s, Some("refresh"), false, 3);
        let (sp, ins) = act::fake::spawn(|_| act::fake::Plan {
            out: None,
            ends: Some(Duration::ZERO),
        });
        // the act lanes run, the Mac's way: no usage step among them
        r.steps = Some(act::fake::kit(sp, ostep_max()));
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(ins.borrow().iter().all(|i| i["op"] != "usage"));
        let l = log(&s);
        assert!(!l.contains("refresh: not taken"), "{l}");
    }

    /// What the service badge asks: the status pages' bodies from the
    /// fixtures, each asked page noted once its body is read (a test waits
    /// on the notes, so the answer is the next thing the thread sends).
    struct StatusGet {
        asked: Arc<Mutex<Vec<String>>>,
        /// Claude's `summary.json`
        file: &'static str,
        /// OpenAI's `components.json`
        openai: &'static str,
    }

    impl crate::service::Get for StatusGet {
        fn get(&self, host: &str, path: &str) -> Result<crate::sys::http::Reply, String> {
            let name = match (host, path) {
                ("status.claude.com", _) => self.file,
                (_, "/api/v2/components.json") => self.openai,
                _ => "openai-summary.json",
            };
            let body = std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../tests/fixtures/status")
                    .join(name),
            )
            .map_err(|e| e.to_string())?;
            self.asked.lock().unwrap().push(format!("{host}{path}"));
            Ok(crate::sys::http::Reply {
                status: 200,
                retry_after: None,
                body,
            })
        }
    }

    fn service_rig(
        s: &Setup,
        max: u32,
        file: &'static str,
    ) -> (Rig<Scripted>, Arc<Mutex<Vec<String>>>) {
        service_rig_with(s, max, file, "openai-components-ok.json")
    }

    fn service_rig_with(
        s: &Setup,
        max: u32,
        file: &'static str,
        openai: &'static str,
    ) -> (Rig<Scripted>, Arc<Mutex<Vec<String>>>) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let mut r = rig(s, None, false, max);
        r.service = Some(crate::service::Kit {
            get: Arc::new(StatusGet {
                asked: asked.clone(),
                file,
                openai,
            }),
        });
        (r, asked)
    }

    /// The first look held until `n` pages are read: the poll's thread then
    /// has only its answer left to send, and the passes after the look take
    /// it in.
    fn hold_for_pages(r: &Rig<Scripted>, asked: &Arc<Mutex<Vec<String>>>, n: usize) {
        let asked = asked.clone();
        hold_look_until(r, move || asked.lock().unwrap().len() >= n);
    }

    #[test]
    fn the_token_sums_are_in_the_saved_snapshot_as_header_tokens_once_a_sum_is_in() {
        let s = setup("collect-host-tokens");
        let mut r = rig(&s, None, false, 40);
        r.tokens = true;
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let t = &snap(&s)["header"]["tokens"];
        assert!(t["at"].is_i64(), "{t}");
        assert_eq!(t["week"]["turns"], 0);
        assert_eq!(t["project"], serde_json::Value::Null);
        // the key follows usageText, as the contract has it
        let keys: Vec<String> = snap(&s)["header"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let at = keys.iter().position(|k| k == "usageText").unwrap();
        assert_eq!(keys[at + 1], "tokens");
        // off: no key at all
        let s = setup("collect-host-tokens-off");
        let r = rig(&s, None, false, 5);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(snap(&s)["header"].get("tokens").is_none());
    }

    #[test]
    fn a_service_incident_is_in_the_saved_snapshot_as_header_service_and_a_note() {
        let s = setup("collect-host-service");
        let (r, asked) = service_rig(&s, 30, "claude-summary-incident.json");
        hold_for_pages(&r, &asked, 1);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        // Claude's page alone: no Codex home here
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["status.claude.com/api/v2/summary.json"]
        );
        let sn = snap(&s);
        let v = &sn["header"]["service"];
        assert_eq!(v["on"], true);
        assert!(v["checkedAt"].is_i64());
        assert_eq!(v["providers"].as_array().unwrap().len(), 1);
        assert_eq!(v["providers"][0]["status"], "partial_outage");
        assert_eq!(v["providers"][0]["worst"], "Claude Code");
        let notes = sn["header"]["notes"].as_array().unwrap();
        let note = notes
            .iter()
            .find(|n| n["kind"] == "service")
            .expect("the note");
        assert_eq!(note["tone"], "warn");
        assert!(
            note["text"]
                .as_str()
                .unwrap()
                .starts_with("Claude Code: partial outage - Elevated errors on Claude Code\n"),
            "{note}"
        );
        // said once as a line, not as a failure
        let l = log(&s);
        assert_eq!(
            l.matches("  service: Claude Code partial_outage (1 incident)\n")
                .count(),
            1,
            "{l}"
        );
    }

    #[test]
    fn a_restart_shows_the_last_reading_again_and_asks_nothing_for_120_seconds() {
        let s = setup("collect-host-service-restore");
        let now = chrono::Utc::now().timestamp_millis();
        let reading = crate::service::Reading {
            provider: crate::service::Provider::Claude,
            at: now - 60_000,
            status: "major_outage".into(),
            worst: "Claude Code".into(),
            components: vec![("Claude Code".into(), "major_outage".into())],
            incidents: Vec::new(),
        };
        let last = serde_json::json!({ "header": { "service": {
            "on": true, "checkedAt": now - 60_000, "why": null, "providers": [reading.to_value()] } } });
        std::fs::write(s.paths.overlay(), last.to_string()).unwrap();
        let (r, asked) = service_rig(&s, 8, "claude-summary-ok.json");
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(
            asked.lock().unwrap().is_empty(),
            "{:?}",
            asked.lock().unwrap()
        );
        let sn = snap(&s);
        assert_eq!(sn["header"]["service"]["providers"][0]["at"], now - 60_000);
        let n = sn["header"]["notes"].as_array().unwrap();
        assert!(
            n.iter()
                .any(|n| n["kind"] == "service" && n["tone"] == "error"),
            "{n:?}"
        );
        // told already: no line of it
        assert!(!log(&s).contains("service:"), "{}", log(&s));
    }

    #[test]
    fn with_the_setting_off_nothing_is_asked_and_the_value_says_so() {
        let s = setup("collect-host-service-off");
        std::fs::write(
            s.paths.core.config(),
            "{\"overlay\":{\"serviceStatus\":false}}",
        )
        .unwrap();
        let (r, asked) = service_rig(&s, 6, "claude-summary-incident.json");
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(asked.lock().unwrap().is_empty());
        let sn = snap(&s);
        assert_eq!(
            sn["header"]["service"],
            serde_json::json!({ "on": false, "checkedAt": null, "why": null, "providers": [] })
        );
        let n = sn["header"]["notes"].as_array().unwrap();
        assert!(n.iter().all(|n| n["kind"] != "service"));
    }

    #[test]
    fn with_a_codex_home_both_pages_are_read_and_the_codex_note_is_saved() {
        let s = setup("collect-host-service-codex");
        // the rig's Codex home, under the test's own folder
        std::fs::create_dir_all(s.data.parent().unwrap().join("codex")).unwrap();
        let (r, asked) = service_rig_with(
            &s,
            30,
            "claude-summary-ok.json",
            "openai-components-cli-down.json",
        );
        // Claude's page, OpenAI's components and its incident titles
        hold_for_pages(&r, &asked, 3);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        let mut got = asked.lock().unwrap().clone();
        got.sort();
        assert_eq!(
            got,
            [
                "status.claude.com/api/v2/summary.json",
                "status.openai.com/api/v2/components.json",
                "status.openai.com/api/v2/summary.json",
            ]
        );
        let sn = snap(&s);
        let p = sn["header"]["service"]["providers"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(p.len(), 2, "{p:?}");
        assert_eq!(
            (p[0]["provider"].as_str(), p[0]["status"].as_str()),
            (Some("Claude"), Some("operational"))
        );
        assert_eq!(
            (p[1]["provider"].as_str(), p[1]["label"].as_str()),
            (Some("Codex"), Some("Codex CLI"))
        );
        let notes: Vec<&str> = sn["header"]["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["kind"] == "service")
            .filter_map(|n| n["text"].as_str())
            .collect();
        assert_eq!(notes.len(), 1, "only Codex is in trouble: {notes:?}");
        assert!(
            notes[0].starts_with("Codex CLI: partial outage"),
            "{notes:?}"
        );
        assert!(
            log(&s).contains("  service: Codex CLI partial_outage"),
            "{}",
            log(&s)
        );
    }

    #[test]
    fn turning_the_setting_off_while_the_host_runs_clears_the_badge_and_its_note() {
        let s = setup("collect-host-service-off-live");
        let (r, asked) = service_rig(&s, 14, "claude-summary-incident.json");
        hold_for_pages(&r, &asked, 1);
        // three looks on, the config is written as `cyberdeck -ServiceStatus
        // off` writes it: the badge was read and said by then
        let cfg = s.paths.core.config();
        let mut hooks = r.panel.hooks.borrow_mut();
        hooks.push_back(Box::new(|| {}));
        hooks.push_back(Box::new(|| {}));
        hooks.push_back(Box::new(move || {
            std::fs::write(&cfg, "{\"overlay\":{\"serviceStatus\":false}}").unwrap();
        }));
        drop(hooks);
        assert_eq!(host(&s.data.to_string_lossy(), "0.11.22", r), Why::Max);
        assert!(
            log(&s).contains("  service: Claude Code partial_outage (1 incident)\n"),
            "{}",
            log(&s)
        );
        let sn = snap(&s);
        assert_eq!(
            sn["header"]["service"],
            serde_json::json!({ "on": false, "checkedAt": null, "why": null, "providers": [] })
        );
        let n = sn["header"]["notes"].as_array().unwrap();
        assert!(n.iter().all(|n| n["kind"] != "service"), "{n:?}");
    }

    #[test]
    fn a_landed_status_read_asks_for_the_next_pass_even_with_a_net_lane_to_return_early() {
        let s = setup("collect-host-service-ended");
        let (mut r, asked) = service_rig(&s, 3, "claude-summary-incident.json");
        // a net lane that is idle (no usage flag is on): `ended` returns at
        // its `Some(net)` branches, which the status read is taken in ahead of
        r.net = Some(usage::NetKit {
            fetch: Arc::new(Fake::default()),
            limits: roomy(),
        });
        let mut asks = Asks::new(&r, &s.paths);
        let mut ctx = Ctx::default();
        let mut log = HostLog::new(s.paths.overlay_log());
        let shown = asks.pass(false, &mut ctx, &r, &mut log);
        assert!(
            shown.service["providers"].as_array().unwrap().is_empty(),
            "nothing read yet"
        );
        crate::service::tests::wait_asked(&asked, 1);
        let t = Instant::now();
        let mut got = false;
        while !got && t.elapsed() < Duration::from_secs(5) {
            got = asks.ended(&ctx, &r, &mut log);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            got,
            "the read that landed is a change: the next pass at once"
        );
        let now = chrono::Utc::now().timestamp_millis();
        let v = asks.svc.as_ref().unwrap().value(now);
        assert_eq!(v["providers"][0]["status"], "partial_outage");
        // taken in already: no change to ask a pass for
        assert!(!asks.ended(&ctx, &r, &mut log));
    }

    #[test]
    fn the_end_of_the_loop_tells_a_status_read_still_out_to_stop() {
        let s = setup("collect-host-service-drop");
        std::fs::create_dir_all(s.data.parent().unwrap().join("codex")).unwrap();
        let (kit, asked, release) = crate::service::tests::gate();
        let mut r = rig(&s, None, false, 3);
        r.service = Some(kit);
        let mut asks = Asks::new(&r, &s.paths);
        let mut ctx = Ctx::default();
        let mut log = HostLog::new(s.paths.overlay_log());
        let _ = asks.pass(false, &mut ctx, &r, &mut log);
        // Claude's page is out, OpenAI's (the Codex home is here) not yet asked
        crate::service::tests::wait_asked(&asked, 1);
        drop(asks);
        release.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["status.claude.com/api/v2/summary.json"],
            "OpenAI's page was asked after the host's end"
        );
    }

    #[test]
    fn with_no_service_kit_the_snapshot_has_no_service_field() {
        let s = setup("collect-host-service-none");
        assert_eq!(
            host(
                &s.data.to_string_lossy(),
                "0.11.22",
                rig(&s, None, false, 3)
            ),
            Why::Max
        );
        assert!(snap(&s)["header"].get("service").is_none());
    }
}
