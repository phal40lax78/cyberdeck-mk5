//! What the native pre-run and post-run reach of the live chats: the
//! [RunLive] seam, one method per `live::` call a run makes that touches the
//! world (a file, the process table, the registry), each over
//! [chatq_core::live] and nothing more.
//! What PowerShell decides with them (Resolve-ChatqLiveAction,
//! Get-ChatShowHold, the late window, ...) is the run's own, written over these
//! methods; the `live::` functions that are pure
//! ([chatq_core::live::background::print_live], `vscode_owned`) are called
//! where they are wanted, with no method of their own.
//!
//! The seam is [LiveSeams]: the process table, the entry-level alive check
//! (`ChatqAliveSeam`), the pid-level one (`Get-Process`) and the parent
//! lookup (`ChatParentSeam`). Unset, each is the real one. The parent-name
//! audit feeds a chain of `claude` under `chatqd` through the
//! table, so `live::registry` and `live::stop` read it as they read a real
//! one.
//!
//! The post-run's leaves are here too: the config and
//! the idle clock, the late window, the new chat's path and title, the
//! listed-again check, the landed prompt, the last turn. Each is
//! [chatq_core::runlive] or [chatq_core::transcript] over what the methods
//! above read.
//!
//! The handover's own `HandoverIo` is [handover::RunHandover], over the
//! methods above.
//!
//! `PreIo` and `PostIo` for chatqd are [pre] and [post], over [world].

use super::Ctx;
use super::spawn::home;
use crate::seams::Seams;
use chatq_core::config::read_config;
use chatq_core::fresh::{Fresh, FreshAsk, FreshSeams, after_run};
use chatq_core::fsx::read_json;
use chatq_core::json::ps_return;
use chatq_core::live::background::{
    BackgroundCache, Start, entry_start, file_time, read_open, read_text_at, select_open, wall_of,
};
use chatq_core::live::idleended::{HostStarts, add_idle_ended};
use chatq_core::live::index::read_tail;
use chatq_core::live::procs;
use chatq_core::live::registry::{
    RegistryCache, live_sessions, read_registry, registry_dir, still_there,
};
use chatq_core::live::signals::{Request, read_requests, write_request};
use chatq_core::live::stop::{Judged, Lookup, Parent, StopAsk, StopSeams, lookup_in, stop};
use chatq_core::live::tail::{Chunk, open_read, read_chunk_in};
use chatq_core::live::transcript::find_transcript_in;
use chatq_core::live::types::{CiMap, Entry, Proc};
use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
use chatq_core::prelive::{self, LiveAction};
use chatq_core::runlive::{self, Listed, ShowArgs};
use chatq_core::runstate;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::transcript::{self, Last};
use chrono::{NaiveDateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A fresh process table, or None where it cannot be read.
pub type Table = Box<dyn Fn() -> Option<Vec<Proc>>>;
/// `ChatqAliveSeam`: whether an entry is alive.
pub type AliveEntry = Box<dyn Fn(&Entry) -> bool>;
/// `ChatParentSeam`: what an entry's process runs under.
pub type ParentLookup = Box<dyn Fn(&Entry) -> Lookup>;

/// What a test (or a twin's seam file) puts in place of the
/// machine. Every field unset is the real thing.
#[derive(Default)]
pub struct LiveSeams {
    /// the process table every method reads: [procs::table]
    pub table: Option<Table>,
    /// `ChatqAliveSeam`: the answer for every registry entry, in place of
    /// the whole liveness check
    pub alive_entry: Option<AliveEntry>,
    /// `Get-Process -Id`'s answer for a pid: [procs::alive]
    pub alive_pid: Option<Box<dyn Fn(u32) -> bool>>,
    /// `ChatParentSeam`: a parent in place of the process table's
    pub lookup: Option<ParentLookup>,
    /// `ChatqIdleSeam`: the user's idle seconds in place of
    /// `GetLastInputInfo`; the inner None is an idle clock that cannot be
    /// read
    pub idle: Option<Box<dyn Fn() -> Option<f64>>>,
    /// `ChatShellChildSeam`: how many shells run under a pid, in place of
    /// the process table's; the inner None is a count that cannot be told.
    /// Only a test sets it: no twin seam names it.
    pub shell_child: Option<Box<dyn Fn(i32) -> Option<i32>>>,
    /// `ChatHandoverOff`: no run hands over to a window
    pub handover_off: bool,
    /// `ChatHandoverAckSeconds` and `ChatHandoverPollMs`: the handover's
    /// waits in place of the real ones
    pub handover_waits: Option<chatq_core::handover::Waits>,
}

/// The live chats as the native run reads and writes them.
pub struct RunLive<'a> {
    p: &'a Paths,
    fl: Flavour,
    zone: Zone,
    /// `$script:ChatClaudeHome`: `CLAUDE_CONFIG_DIR`, else `~/.claude`
    env_home: PathBuf,
    /// `$HOME`
    user_home: PathBuf,
    /// `$env:COMPUTERNAME`
    machine: String,
    seams: LiveSeams,
}

/// `$env:COMPUTERNAME`
pub(super) fn machine_name() -> String {
    let var = if cfg!(windows) {
        "COMPUTERNAME"
    } else {
        "HOSTNAME"
    };
    std::env::var(var).unwrap_or_default()
}

impl LiveSeams {
    /// The seam file's `idleSeconds`, `alive`, `handoverOff` and
    /// `handoverWait`: the idle clock answers the number, every
    /// registry entry and every `Get-Process` answers the bool, and the
    /// handover is off or waits as told.
    pub fn of(s: &Seams) -> LiveSeams {
        let mut out = LiveSeams::default();
        if let Some(secs) = s.idle_seconds {
            out.idle = Some(Box::new(move || Some(secs)));
        }
        if let Some(alive) = s.alive {
            out.alive_entry = Some(Box::new(move |_| alive));
            out.alive_pid = Some(Box::new(move |_| alive));
        }
        out.handover_off = s.handover_off;
        out.handover_waits = s.handover_wait;
        out
    }
}

impl<'a> RunLive<'a> {
    /// The watcher's own: the real machine, its two homes as PowerShell has
    /// them.
    pub fn from_ctx(ctx: &'a Ctx) -> RunLive<'a> {
        let user_home = PathBuf::from(home(ctx));
        let env_home = std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|d| !d.is_empty())
            .map_or_else(|| user_home.join(".claude"), PathBuf::from);
        RunLive::new(&ctx.p, ctx.fl, env_home, user_home, machine_name())
            .with_seams(LiveSeams::of(&ctx.seams))
    }

    pub fn new(
        p: &'a Paths,
        fl: Flavour,
        env_home: PathBuf,
        user_home: PathBuf,
        machine: String,
    ) -> RunLive<'a> {
        RunLive {
            p,
            fl,
            zone: Zone::Local,
            env_home,
            user_home,
            machine,
            seams: LiveSeams::default(),
        }
    }

    pub fn with_seams(mut self, seams: LiveSeams) -> RunLive<'a> {
        self.seams = seams;
        self
    }

    // ---------------------------------------------------------- processes

    /// The process table (`Get-ChatProcessTable`): the seam's, else
    /// [procs::table]. None where it cannot be read, never "nothing runs".
    pub fn process_table(&self) -> Option<Vec<Proc>> {
        match &self.seams.table {
            Some(t) => t(),
            None => procs::table(),
        }
    }

    /// `Get-Process -Id <pid>` finding one: [procs::alive], or the seam's.
    pub fn process_alive(&self, pid: u32) -> bool {
        match &self.seams.alive_pid {
            Some(f) => f(pid),
            None => procs::alive(pid),
        }
    }

    fn by_pid(&self) -> Result<HashMap<u32, Proc>, String> {
        self.process_table()
            .map(|t| t.into_iter().map(|p| (p.pid, p)).collect())
            .ok_or_else(|| "the process table could not be read".to_string())
    }

    /// `ChatqAliveSeam` as the `live::` functions take it.
    fn alive_entry(&self) -> Option<&dyn Fn(&Entry) -> bool> {
        self.seams.alive_entry.as_deref()
    }

    /// The table a registry check wants: none is read when the entry-level
    /// seam answers every entry, as PowerShell's seam skips Get-Process.
    fn table_for_entries(&self) -> Result<HashMap<u32, Proc>, String> {
        if self.alive_entry().is_some() {
            Ok(HashMap::new())
        } else {
            self.by_pid()
        }
    }

    // ----------------------------------------------------------- registry

    /// Read-ChatqSessionRegistry over `<home>/sessions`, read fresh:
    /// [read_registry]. `config_dir` is a job's `home` ("" for none). Err
    /// where PowerShell throws.
    pub fn registry(&self, config_dir: &str) -> Result<Vec<Entry>, String> {
        read_registry(
            &self.sessions_dir(config_dir),
            &mut RegistryCache::default(),
            self.fl,
        )
    }

    /// `<home>/sessions`, the registry's folder ([registry_dir])
    pub fn sessions_dir(&self, config_dir: &str) -> PathBuf {
        registry_dir(config_dir, &self.user_home)
    }

    /// Get-ChatqLiveSessions `-RegistryOnly`: the registry's entries whose
    /// process is alive ([live_sessions]). Without `-RegistryOnly`
    /// PowerShell first asks `claude agents --json`, which lists the same
    /// sessions; the native run never starts that: the registry behind it is the list.
    pub fn live_sessions(&self, config_dir: &str) -> Result<Vec<Entry>, String> {
        let reg = self.registry(config_dir)?;
        let table = self.table_for_entries()?;
        Ok(live_sessions(
            reg,
            &table,
            self.zone,
            self.alive_entry(),
            &self.machine,
            self.fl,
        ))
    }

    /// Get-ChatqStillThere: which of `pids` still hold the chat
    /// ([still_there]), asked every 250 ms by the handover.
    pub fn still_there(
        &self,
        config_dir: &str,
        sid: &str,
        pids: &[i32],
    ) -> Result<Vec<i32>, String> {
        if pids.iter().all(|&p| p == 0) {
            return Ok(Vec::new());
        }
        let table = self.table_for_entries()?;
        Ok(still_there(
            &registry_dir(config_dir, &self.user_home),
            sid,
            pids,
            &table,
            self.zone,
            self.alive_entry(),
            &self.machine,
            self.fl,
        ))
    }

    /// Get-ChatParentProcess: the window or shell a registry entry's claude
    /// runs under ([lookup_in] over the table), or the seam's. None where
    /// that cannot be told, and off Windows.
    pub fn parent_of(&self, e: &Entry) -> Result<Option<Parent>, String> {
        if let Some(seam) = &self.seams.lookup {
            return Ok(seam(e).parent);
        }
        if !cfg!(windows) {
            return Ok(None);
        }
        Ok(lookup_in(e, &self.by_pid()?).parent)
    }

    /// Get-ChatqEntryStart: when an entry's process started, as local wall
    /// time ([entry_start]).
    pub fn entry_start(&self, e: &Entry) -> NaiveDateTime {
        entry_start(e, &mut None, &mut || self.process_table(), self.zone)
    }

    // --------------------------------------------------------- background

    /// Read-ChatBackgroundOpen: every start a transcript has out
    /// ([read_open]). None where it cannot be read.
    #[allow(dead_code)] // the same call live_action makes; its test pins it
    pub fn background_open(&self, transcript: &Path) -> Option<CiMap<Start>> {
        read_open(transcript, self.fl, self.zone)
    }

    /// Select-ChatBackgroundOpen over what [background_open] gave
    /// ([select_open]): `since` is the chat's process start as local time,
    /// `session_dir` the folder beside the transcript.
    #[allow(dead_code)] // the same call live_action makes; its test pins it
    pub fn select_open(
        &self,
        open: &CiMap<Start>,
        since: NaiveDateTime,
        skip_print: bool,
        shells: bool,
        session_dir: Option<&Path>,
    ) -> Vec<Start> {
        select_open(
            open,
            since,
            skip_print,
            shells,
            session_dir,
            &mut BackgroundCache::default(),
            self.zone,
        )
    }

    // ---------------------------------------------------- stop and fresh

    /// The seams of one `live::stop` call, over this machine: its table,
    /// its liveness checks, the registry on disk, a real 250 ms sleep, the
    /// taskkill, watcher.log and idle-ended.json for `sid`.
    fn with_stop_seams<R>(
        &self,
        sid: &str,
        before_end: &mut dyn FnMut(),
        f: impl FnOnce(&mut FreshSeams<'_>) -> R,
    ) -> R {
        let fl = self.fl;
        let mut table = || self.process_table();
        let alive = |pid: i32| u32::try_from(pid).is_ok_and(|p| self.process_alive(p));
        let mut registry =
            |dir: &Path| read_registry(dir, &mut RegistryCache::default(), fl).unwrap_or_default();
        let mut sleep = |ms: u32| std::thread::sleep(Duration::from_millis(u64::from(ms)));
        let mut kill = |pid: i32| u32::try_from(pid).is_ok_and(procs::kill_tree);
        let mut log = |text: &str| {
            let _ = add_log_line(&self.p.log_dir(), "watcher.log", text, Utc::now());
        };
        let mut note = |host: i32, start: Option<Instant>| {
            add_idle_ended(
                Path::new(&self.p.data),
                sid,
                host,
                start,
                Utc::now(),
                &mut |pids: &[i32]| self.host_starts(pids),
            );
        };
        let now = Utc::now;
        f(&mut FreshSeams {
            stop: StopSeams {
                procs: &mut table,
                lookup: self.seams.lookup.as_deref(),
                alive_seam: self.alive_entry(),
                alive: &alive,
                machine: &self.machine,
                registry: &mut registry,
                sleep: &mut sleep,
                stop: None,
                kill: &mut kill,
                before_end,
                log: &mut log,
                note: &mut note,
                is_windows: cfg!(windows),
            },
            now: &now,
            env_home: &self.env_home,
            user_home: &self.user_home,
        })
    }

    /// Get-ChatIdleEndedHosts over `Get-Process -Id`: when each of `pids`
    /// that runs started. A pid not running is left out; a start that
    /// cannot be read is None.
    fn host_starts(&self, pids: &[i32]) -> HostStarts {
        let Some(list) = self.process_table() else {
            return HostStarts::new();
        };
        pids.iter()
            .filter_map(|&p| {
                let id = u32::try_from(p).ok().filter(|id| *id > 0)?;
                let row = list.iter().find(|q| q.pid == id)?;
                let start = row.created.or_else(|| procs::start_of(id));
                Some((
                    p,
                    start.and_then(chatq_core::live::background::instant_of_filetime),
                ))
            })
            .collect()
    }

    /// Stop-ChatIdleProcess ([stop]): `live` is the chat's entries already
    /// alive. With `judge_only` nothing is ended. `before_end` is called
    /// just before each kill. Err where the process table cannot be read.
    pub fn stop_idle(
        &self,
        live: &[Entry],
        ask: &StopAsk,
        before_end: &mut dyn FnMut(),
    ) -> Result<Judged, String> {
        self.with_stop_seams(ask.sid, before_end, |s| {
            stop(live, ask, &mut s.stop, self.fl, self.zone)
        })
    }

    /// Add-ChatIdleEnded: the window `host_pid` had the chat's idle process
    /// ended, or its tab closed ([add_idle_ended]). Never fails.
    pub fn idle_ended(&self, sid: &str, host_pid: i32, host_start: Option<Instant>) {
        add_idle_ended(
            Path::new(&self.p.data),
            sid,
            host_pid,
            host_start,
            Utc::now(),
            &mut |pids: &[i32]| self.host_starts(pids),
        );
    }

    /// Show-ChatFresh `-Via run` ([after_run]): `live` is what
    /// [live_sessions] answered at the run's end. It ends nothing and writes
    /// the run's reload request. Err only where the process table cannot be
    /// read, before anything is written.
    pub fn show_fresh_run(&self, ask: &FreshAsk, live: &[Entry]) -> Result<Fresh, String> {
        self.with_stop_seams(ask.sid, &mut || {}, |s| {
            after_run(self.p, ask, live, s, self.fl, self.zone)
        })
    }

    // ---------------------------------------------------- transcripts, signals

    /// Find-ChatOverlayTranscript: a chat's transcript by its id under
    /// `home` ([find_transcript_in]), its own folder's slug first.
    #[allow(dead_code)] // new_chat_path makes the same call; its test pins it
    pub fn find_transcript(&self, home: &Path, cwd: &str, sid: &str) -> Option<PathBuf> {
        find_transcript_in(home, cwd, sid, self.fl)
    }

    /// Read-ChatqTail: the last `size` bytes of a file, as PowerShell's
    /// GetString decodes them ([read_tail]). None where it will not open.
    #[allow(dead_code)] // kept as PowerShell's own call; its test pins it
    pub fn read_tail(&self, path: &Path, size: u64) -> Option<String> {
        read_tail(path, size, self.fl)
    }

    /// Read-ChatChunk and Read-ChatHeadTail: the head and tail of a file
    /// ([read_chunk_in]). None where it will not open.
    pub fn read_chunk(&self, path: &Path, size: u64) -> Option<Chunk> {
        read_chunk_in(path, size, self.fl)
    }

    /// Read-ChatTextAt: `count` bytes from `at`, as UTF-8, fewer where the
    /// file ends first. The file is opened as the extension's writer
    /// allows ([open_read]).
    #[allow(dead_code)] // kept as PowerShell's own call; its test pins it
    pub fn read_range(&self, path: &Path, at: u64, count: u64) -> io::Result<String> {
        read_text_at(&mut open_read(path)?, at, count)
    }

    /// Read-ChatRequests over `data/<file>` (`reload-request`,
    /// `open-request`): the requests a signal file carries, oldest first
    /// ([read_requests]).
    pub fn requests(&self, file: &str) -> Vec<Value> {
        read_requests(&Path::new(&self.p.data).join(file))
    }

    /// Write-ChatReloadRequest to `data/reload-request` ([write_request]):
    /// a run's `ran`, the new chat's offer. Never fails.
    pub fn reload_request(&self, q: &Request) {
        let data = Path::new(&self.p.data);
        write_request(
            &data.join("reload-request"),
            &data.join("signal.lock"),
            q,
            Utc::now(),
            self.zone,
            self.fl,
        );
    }

    // ------------------------------------------- the post-run's leaves

    /// Get-ChatqIdleSeconds: the seconds since the last keyboard or mouse
    /// input, the seam's (`idleSeconds`) or [chatq_core::idle::seconds]. None
    /// where it cannot be told.
    pub fn idle_seconds(&self) -> Option<f64> {
        match &self.seams.idle {
            Some(f) => f(),
            None => chatq_core::idle::seconds(self.fl),
        }
    }

    /// Get-ChatqConfig: config.json as PowerShell reads it, `{}` where it is
    /// not there ([read_config]).
    pub fn config(&self) -> Value {
        read_config(&self.p.config(), self.fl)
    }

    /// Test-ChatqUserAway over the config: nobody at the PC for
    /// `quietMinutes` ([runlive::user_away] over [RunLive::idle_seconds]). Err
    /// where the cast of `quietMinutes` throws.
    pub fn user_away(&self, cfg: &Value) -> Result<bool, String> {
        Ok(runlive::user_away(
            runlive::quiet_minutes(cfg)?,
            self.idle_seconds(),
        ))
    }

    /// What the run's Show-ChatFresh call is given besides the job's own
    /// fields: `-Seconds`, `-Away`, `-Auto`, `-HandoverPids`, `-JobId`
    /// ([runlive::show_args] over the config and the idle clock). `handover`
    /// is whether the run handed over, `host_pids` its windows.
    #[allow(dead_code)] // the post-run shows through the core call; its test pins it
    pub fn show_args(
        &self,
        job: &Value,
        cfg: &Value,
        handover: bool,
        host_pids: &[i32],
    ) -> Result<ShowArgs, String> {
        runlive::show_args(job, cfg, self.idle_seconds(), handover, host_pids)
    }

    /// The late window of Complete-ChatqJobRun: a window opened the chat
    /// while the run went on, over [RunLive::live_sessions] and
    /// [RunLive::entry_start] ([runlive::late_window]). `run_start` is local
    /// wall time. Err where the registry or the table cannot be read.
    pub fn late_window(
        &self,
        config_dir: &str,
        sid: &str,
        run_start: NaiveDateTime,
    ) -> Result<bool, String> {
        let live = self.live_sessions(config_dir)?;
        Ok(runlive::late_window(&live, sid, run_start, &mut |e| {
            self.entry_start(e)
        }))
    }

    /// Update-ChatqNewChatPath: the job's transcript by its session id
    /// ([runlive::new_chat_path] under `$script:ChatClaudeHome`). True where
    /// `path` and `group` changed.
    pub fn new_chat_path(&self, job: &mut Value) -> bool {
        runlive::new_chat_path(job, &self.env_home, self.fl)
    }

    /// Update-ChatqHeldTitle: a held title gives way to Claude's own
    /// ([runlive::held_title]). True where the title changed.
    pub fn held_title(&self, job: &mut Value) -> bool {
        runlive::held_title(job, self.p, self.fl)
    }

    /// Repair-ChatListed over the chat's live entries
    /// ([RunLive::live_sessions] of `config_dir`, `-RegistryOnly`): a chat
    /// Claude Code leaves out of its lists by its tail alone is listed again
    /// ([runlive::relist]). Err where the registry or the table cannot be
    /// read.
    pub fn relist(&self, path: &Path, sid: &str, config_dir: &str) -> Result<Listed, String> {
        let live = self.live_sessions(config_dir)?;
        Ok(runlive::relist(path, sid, &live, self.fl))
    }

    /// Test-ChatqPromptLanded: whether the chat's last 40 user records hold
    /// the prompt ([transcript::prompt_landed]); `since` is the run's start.
    pub fn prompt_landed(
        &self,
        path: &Path,
        prompt: &str,
        since: Option<Instant>,
        provider: &str,
    ) -> bool {
        transcript::prompt_landed(path, prompt, since, provider, self.fl, self.zone)
    }

    /// Get-ChatqLastTurn ([transcript::last_turn]): the transcript's last
    /// turn. None for a file with none, Err where PowerShell throws.
    pub fn last_turn(&self, path: &Path) -> Result<Option<Last>, String> {
        transcript::last_turn(path, self.fl, self.zone)
    }

    // ------------------------------------------- the pre-run's leaves

    /// Read-ChatRunState with no `-JobId`: the run-state of every job, as
    /// the watcher last wrote each ([runstate::read_all]).
    pub fn run_state(&self) -> Vec<Value> {
        runstate::read_all(self.p, self.fl, self.zone)
    }

    /// Get-ChatShowHold: until when a window may still be showing the chat
    /// fresh on a request just written for it, or None
    /// ([prelive::show_hold] over data/reload-request, data/open-request and
    /// every job's run-state).
    pub fn show_hold(&self, sid: &str, now: Instant) -> Option<Instant> {
        let mut requests = self.requests("reload-request");
        requests.extend(self.requests("open-request"));
        prelive::show_hold(
            sid,
            now,
            prelive::SHOW_HOLD_SECONDS,
            &requests,
            &self.run_state(),
            self.fl,
            self.zone,
        )
    }

    /// Get-ChatqAutoHold over the job's marker in data/auto
    /// ([prelive::auto_hold]): `live` is [RunLive::live_sessions] of the job's
    /// home.
    pub fn auto_hold(&self, job: &Value, live: &[Entry], now: Instant) -> Option<Instant> {
        let marker = prelive::auto_marker_path(&self.p.auto_dir(), job)
            .and_then(|m| ps_return(read_json(&m, self.fl), self.fl));
        prelive::auto_hold(job, marker.as_ref(), live, now, self.fl, self.zone)
    }

    /// Test-ChatqAutoTerminal ([prelive::auto_terminal]).
    pub fn auto_terminal(&self, job: &Value, live: &[Entry]) -> bool {
        prelive::auto_terminal(job, live)
    }

    /// Get-ChatShellChildCount of `pids`: the seam's answer
    /// (`ChatShellChildSeam`), else the shells under them in the process
    /// table ([prelive::shell_child_count]). None where that cannot be told.
    #[allow(dead_code)] // the same call live_action makes; its test pins it
    pub fn shell_children(&self, pids: &[i32]) -> Option<i32> {
        self.world(|w| w.shells_under(pids))
    }

    /// Resolve-ChatqLiveAction: what to do with a chat that may be live
    /// ([prelive::live_action]); `live` is [RunLive::live_sessions] of the
    /// job's home, `now` the pre-run's clock. The config is read for
    /// `liveIdle`; the transcript's background starts are `live::background`'s
    /// ([RunLive::background_open], [RunLive::select_open]) and the shells
    /// those of [RunLive::shell_children].
    pub fn live_action(&self, job: &Value, live: &[Entry], now: Instant) -> LiveAction {
        let cfg = self.config();
        self.world(|w| {
            prelive::live_action(job, live, now, &cfg, w, |p| {
                let (_, t) = file_time(p)?;
                Some(wall_of(t, self.zone))
            })
        })
    }

    /// The machine as [prelive] reads it: the table, the shell seam.
    fn world<R>(&self, f: impl FnOnce(&prelive::World<'_>) -> R) -> R {
        let table = || self.process_table();
        f(&prelive::World {
            fl: self.fl,
            zone: self.zone,
            table: &table,
            shell_child: self.seams.shell_child.as_deref(),
            is_windows: cfg!(windows),
        })
    }
}

pub mod handover;
mod post;
mod pre;
pub(crate) use pre::presence_of;
pub mod world;
// the run's Io, which watch/run.rs and the loop's host build
#[allow(unused_imports)]
pub use world::RunWorld;

#[cfg(test)]
mod tests;
