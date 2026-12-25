//! [Show-ChatFresh](src/live-chats.ps1) `-Via button` and `-Via run`: show a
//! chat up to date where it is open. [show_it] is the extension's Show it
//! (judge, then end what is left); [after_run] is a queued run's end (judge
//! only, then the reload request, `kind: "ran"`). [verdict_json] is
//! [ConvertTo-ChatFreshVerdict](src/live-chats.ps1)'s one line. The judgement
//! is [stop](crate::live::stop::stop), the busy check
//! [chat_idle](crate::live::chatidle::chat_idle). Vector:
//! native/vectors/show-fresh.json (tests/vectors/show-fresh.ps1).
//!
//! `-Via chip` is not here: the overlay collector's chip keeps it.
//!
//! The run takes its `live` list from the caller (a run's end has already
//! asked for it, and the vector records PowerShell's), and the button
//! builds its own from the registry, as `-RegistryOnly` does.

use crate::jobs;
use crate::json::{eq_str, get, ieq, to_ps_string};
use crate::live::background::{instant_of_filetime, print_live};
use crate::live::chatidle::chat_idle;
use crate::live::idleended::{HostStarts, add_idle_ended};
use crate::live::procs;
use crate::live::registry::{RegistryCache, live_sessions, read_registry, registry_dir};
use crate::live::signals::{Request, write_request};
use crate::live::stop::{Judged, Old, StopAsk, StopSeams, stop};
use crate::live::transcript::find_chat_transcript_path;
use crate::live::types::{Entry, Proc};
use crate::log::add_log_line;
use crate::paths::Paths;
use crate::time::{Flavour, Instant, Zone};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant as Mono};

/// The first job [Get-ChatqJobs](src/queue.ps1) lists that is running and
/// is this chat's: `state -eq 'running'` and `[string]sessionId -eq sid`.
/// ([Show-ChatFresh](src/live-chats.ps1) holds the condition inline.)
pub fn running_job(queue_dir: &Path, sid: &str, fl: Flavour, zone: Zone) -> Option<Value> {
    jobs::get_jobs(queue_dir, fl, zone).into_iter().find(|j| {
        eq_str(get(Some(j), "state"), "running")
            && ieq(&to_ps_string(get(Some(j), "sessionId")), sid)
    })
}

/// Which way in: `-Via`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// a queued run's end: judges only, writes the reload request
    Run,
    /// the extension's Show it
    Button,
}

impl Via {
    fn word(self) -> &'static str {
        match self {
            Via::Run => "run",
            Via::Button => "button",
        }
    }
}

/// Show-ChatFresh's parameters. A field marked "run only" or "button only"
/// is the other way's `$null`/default and is left as that.
pub struct FreshAsk<'a> {
    /// [show_it] and [after_run] each set their own way in, whatever this says
    pub via: Via,
    pub sid: &'a str,
    pub cwd: &'a str,
    /// `[string]$Title`: "" for none
    pub title: &'a str,
    /// `-ConfigDir`: "" for none
    pub config_dir: &'a str,
    /// run: the job's `path`, None when empty (the run then finds it); button: None
    pub transcript: Option<&'a str>,
    /// run: `$recent`; button: 60
    pub seconds: i64,
    /// run only: the caller's Test-ChatqUserAway
    pub away: Option<bool>,
    /// run only: the run was auto-continue's
    pub auto: bool,
    /// run only: the windows a handover asked
    pub handover_pids: &'a [i32],
    /// run only: the job's id
    pub job_id: &'a str,
    pub judge_only: bool,
    pub grace_seconds: u32,
    pub host_pid: i32,
    /// button only
    pub started_before: Option<Instant>,
}

/// `@{ Outcome; ExitCode; Busy; OldProcess; HostPids; Stopped; JudgedOnly }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fresh {
    pub outcome: &'static str,
    pub exit_code: i32,
    /// None is `$null`: not judged
    pub busy: Option<bool>,
    pub old_process: Old,
    /// the zeros dropped
    pub host_pids: Vec<i32>,
    /// the zeros dropped
    pub stopped: Vec<i32>,
    /// the `judge_only` switch alone: a run, though judged, reports false
    pub judged_only: bool,
}

/// Everything [show_it] and [after_run] reach outside themselves, over
/// [StopSeams]'s.
pub struct FreshSeams<'a> {
    pub stop: StopSeams<'a>,
    /// `Get-Date`
    pub now: &'a dyn Fn() -> Instant,
    /// `$script:ChatClaudeHome` (`CLAUDE_CONFIG_DIR`, else `~/.claude`): the
    /// `projects/<slug>` folder alone
    pub env_home: &'a Path,
    /// `$HOME`: the registry's home when no `config_dir` is given
    pub user_home: &'a Path,
}

/// `$codes` of Show-ChatFresh, the outcomes these two ways in give.
fn exit_code(outcome: &str) -> i32 {
    match outcome {
        "ok" => 0,
        "held" => 10,
        "running" => 15,
        "other" => 20,
        "missing" => 30,
        _ => 50, // bad
    }
}

/// The Show it button, `-Via button`. `Err` where a process table
/// could not be read: nothing has been ended or written by then, or `before_end`
/// has said otherwise.
// Deferred: DEFERRED.md "A `claude -p` that is not chatq's"
pub fn show_it(
    p: &Paths,
    ask: &FreshAsk,
    s: &mut FreshSeams,
    fl: Flavour,
    zone: Zone,
) -> Result<Fresh, String> {
    show_fresh(p, ask, Via::Button, None, s, fl, zone)
}

/// A queued run's end, `-Via run`. `live` is what
/// [Get-ChatqLiveSessions](src/live-chats.ps1) answers at the run's end
/// (the caller's, not asked for here). It ends nothing. `Err` only where the process table cannot be
/// read, before anything is written.
pub fn after_run(
    p: &Paths,
    ask: &FreshAsk,
    live: &[Entry],
    s: &mut FreshSeams,
    fl: Flavour,
    zone: Zone,
) -> Result<Fresh, String> {
    show_fresh(p, ask, Via::Run, Some(live), s, fl, zone)
}

/// [ConvertTo-ChatFreshVerdict](src/live-chats.ps1) under Windows PowerShell
/// 5.1: `{"busy":..,"oldProcess":"..","outcome":"..","hostPids":[..]}`, and
/// `"judged":"only"` when only judged. Compressed, ASCII.
pub fn verdict_json(f: &Fresh) -> String {
    let busy = match f.busy {
        None => "null",
        Some(true) => "true",
        Some(false) => "false",
    };
    let hosts: Vec<String> = f
        .host_pids
        .iter()
        .filter(|p| **p != 0)
        .map(i32::to_string)
        .collect();
    let judged = if f.judged_only {
        ",\"judged\":\"only\""
    } else {
        ""
    };
    format!(
        "{{\"busy\":{busy},\"oldProcess\":\"{}\",\"outcome\":\"{}\",\"hostPids\":[{}]{judged}}}",
        f.old_process.word(),
        f.outcome,
        hosts.join(",")
    )
}

/// `$SessionId -match '^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$'`
/// (`$` also takes a final line feed).
fn is_guid(sid: &str) -> bool {
    let sid = sid.strip_suffix('\n').unwrap_or(sid);
    let b = sid.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// `Get-ChatqHomeDir 'claude' $ConfigDir`: the config dir, else
/// `<user home>/.claude`. Never `CLAUDE_CONFIG_DIR`.
fn claude_home(config_dir: &str, user_home: &Path) -> PathBuf {
    if config_dir.is_empty() {
        user_home.join(".claude")
    } else {
        PathBuf::from(config_dir)
    }
}

/// Where a click's wait goes: each step's ms, logged on its line.
struct Laps {
    all: Vec<String>,
    since: Mono,
}

impl Laps {
    fn lap(&mut self, step: &str) {
        self.all
            .push(format!("{step} {}", self.since.elapsed().as_millis()));
        self.since = Mono::now();
    }
}

/// `$done` of Show-ChatFresh: the result, and past the id and folder check
/// the line in watcher.log. ASCII only: the id is checked, and no title goes
/// in.
struct Done<'a> {
    via: Via,
    sid: &'a str,
    judge_only: bool,
    log_it: bool,
    total: Mono,
}

impl Done<'_> {
    fn call(
        &self,
        s: &mut FreshSeams,
        laps: &Laps,
        outcome: &'static str,
        busy: Option<bool>,
        judged: Option<&Judged>,
    ) -> Fresh {
        let nonzero = |v: &[i32]| v.iter().copied().filter(|p| *p != 0).collect::<Vec<_>>();
        let r = Fresh {
            outcome,
            exit_code: exit_code(outcome),
            busy,
            old_process: judged.map_or(Old::Kept, |j| j.old),
            host_pids: judged.map_or_else(Vec::new, |j| nonzero(&j.host_pids)),
            stopped: judged.map_or_else(Vec::new, |j| nonzero(&j.stopped)),
            judged_only: self.judge_only,
        };
        if self.log_it {
            let b = match busy {
                None => "unjudged",
                Some(true) => "true",
                Some(false) => "false",
            };
            let hp = if r.host_pids.is_empty() {
                "none".to_string()
            } else {
                r.host_pids
                    .iter()
                    .map(i32::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let sid8: String = self.sid.chars().take(8).collect();
            (s.stop.log)(&format!(
                "show ({}) {sid8}: {}, busy {b}, hosts {hp} -> {outcome} in {} ms ({})",
                self.via.word(),
                r.old_process.word(),
                self.total.elapsed().as_millis(),
                laps.all.join(", ")
            ));
        }
        r
    }
}

/// Show-ChatFresh, step for step. `live` is Some for a run: the
/// caller's list.
fn show_fresh(
    p: &Paths,
    ask: &FreshAsk,
    via: Via,
    live: Option<&[Entry]>,
    s: &mut FreshSeams,
    fl: Flavour,
    zone: Zone,
) -> Result<Fresh, String> {
    let total = Mono::now();
    let mut laps = Laps {
        all: Vec::new(),
        since: total,
    };
    let mut done = Done {
        via,
        sid: ask.sid,
        judge_only: ask.judge_only,
        log_it: false,
        total,
    };
    // 1. bad
    if !is_guid(ask.sid) || ask.cwd.is_empty() || !Path::new(ask.cwd).is_dir() {
        return Ok(done.call(s, &laps, "bad", None, None));
    }
    done.log_it = true;
    let reg_dir = registry_dir(ask.config_dir, s.user_home);
    let home = claude_home(ask.config_dir, s.user_home);

    // 2. find: only where no transcript was given
    let mut transcript: String = ask.transcript.unwrap_or_default().to_string();
    if transcript.is_empty() {
        if let Some(f) = find_chat_transcript_path(p, s.env_home, &home, ask.cwd, ask.sid, fl) {
            transcript = f.to_string_lossy().into_owned();
        }
        laps.lap("find");
    }
    // 3. missing
    if transcript.is_empty() && via != Via::Run {
        return Ok(done.call(s, &laps, "missing", None, None));
    }

    // 4. live: the registry, as the panel reads it every 2 s, not claude agents
    let live: Vec<Entry> = match live {
        Some(l) => l.to_vec(),
        None => {
            let table: HashMap<u32, Proc> = (s.stop.procs)()
                .ok_or_else(|| "the process table could not be read".to_string())?
                .into_iter()
                .map(|p| (p.pid, p))
                .collect();
            let reg = (s.stop.registry)(&reg_dir);
            live_sessions(reg, &table, zone, s.stop.alive_seam, s.stop.machine, fl)
        }
    };
    laps.lap("live");

    // 5. jobs and 6. running: a queued prompt going into it now, or any
    // print-mode claude, makes ending the window's process a second writer
    // beside the run. After a run its own process is gone.
    if via == Via::Button {
        let job = running_job(Path::new(&p.queue), ask.sid, fl, zone);
        laps.lap("jobs");
        if job.is_some() || print_live(&live, ask.sid) {
            let held = Judged {
                old: Old::Held,
                host_pids: Vec::new(),
                stopped: Vec::new(),
                terminal: false,
            };
            return Ok(done.call(s, &laps, "running", Some(true), Some(&held)));
        }
    }

    // 7. judge: only Show it ends a process, and only when it did not ask to
    // judge
    let judge_only = ask.judge_only || via == Via::Run;
    let t_path: Option<PathBuf> = (!transcript.is_empty()).then(|| PathBuf::from(&transcript));
    let j = stop(
        &live,
        &StopAsk {
            sid: ask.sid,
            transcript: t_path.as_deref(),
            registry_dir: &reg_dir,
            judge_only,
            grace_seconds: ask.grace_seconds,
            host_pid: ask.host_pid,
            started_before: ask.started_before,
        },
        &mut s.stop,
        fl,
        zone,
    )?;
    laps.lap("judge");

    // 8. busy: the chat itself held, or another in the folder working. From
    // the `live` taken before stop, never re-read after a kill. No lap of its
    // own: its time lands in the next.
    let busy = if j.old == Old::Held {
        Some(true)
    } else {
        let now = (s.now)();
        chat_idle(
            p,
            s.env_home,
            &home,
            ask.cwd,
            (!transcript.is_empty()).then_some(transcript.as_str()),
            ask.seconds,
            &live,
            &mut *s.stop.procs,
            now,
            fl,
            zone,
        )
        .map(|idle| !idle)
    };

    // 9. outcome
    let outcome = match j.old {
        Old::Held => "held",
        Old::Other => "other",
        _ => "ok",
    };

    // 10. the run's request
    if via == Via::Run {
        let data = Path::new(&p.data);
        write_request(
            &data.join("reload-request"),
            &data.join("signal.lock"),
            &Request {
                kind: "ran",
                cwd: ask.cwd,
                title: ask.title,
                busy,
                away: ask.away,
                session_id: ask.sid,
                config_home: ask.config_dir,
                old_process: j.old.word(),
                host_pids: &j.host_pids,
                handover_pids: ask.handover_pids,
                transcript: &transcript,
                auto: ask.auto,
                job_id: ask.job_id,
                close_tabs: Vec::new(),
            },
            (s.now)(),
            zone,
            fl,
        );
        laps.lap("request");
    }

    // 11. done
    Ok(done.call(s, &laps, outcome, busy, Some(&j)))
}

/// What [real_seams] holds, for [RealSeams::with] to lend as [FreshSeams].
pub struct RealSeams {
    data: PathBuf,
    logs: PathBuf,
    env_home: PathBuf,
    user_home: PathBuf,
    machine: String,
    fl: Flavour,
}

/// `$env:COMPUTERNAME`
fn machine_name() -> String {
    #[cfg(windows)]
    let var = "COMPUTERNAME";
    #[cfg(not(windows))]
    let var = "HOSTNAME";
    std::env::var(var).unwrap_or_default()
}

/// The seams of a real call: the Toolhelp table, `Get-Process`'s answer, the
/// taskkill of [kill_tree](procs::kill_tree), the registry on disk, a real
/// 250 ms sleep, watcher.log and idle-ended.json. `lookup` is None (the real
/// parent walk over a fresh table). `env_home` and `user_home` are the two
/// homes, kept apart.
pub fn real_seams(paths: &Paths, env_home: &Path, user_home: &Path, fl: Flavour) -> RealSeams {
    RealSeams {
        data: PathBuf::from(&paths.data),
        logs: PathBuf::from(&paths.logs),
        env_home: env_home.to_path_buf(),
        user_home: user_home.to_path_buf(),
        machine: machine_name(),
        fl,
    }
}

/// When each of `pids` that runs started: Get-ChatIdleEndedHosts over
/// `Get-Process -Id`. A pid not running is left out; a start that cannot be
/// read is None, and the note goes by its pid.
fn host_starts(pids: &[i32]) -> HostStarts {
    let Some(list) = procs::snapshot() else {
        return HostStarts::new();
    };
    pids.iter()
        .filter_map(|&p| {
            let id = u32::try_from(p).ok().filter(|id| *id > 0)?;
            list.iter()
                .any(|q| q.pid == id)
                .then(|| (p, procs::start_of(id).and_then(instant_of_filetime)))
        })
        .collect()
}

impl RealSeams {
    /// Runs `f` over [FreshSeams] that act on this machine. `sid` is the chat
    /// the call is about: the idle-ended note names it.
    pub fn with<R>(&self, sid: &str, f: impl FnOnce(&mut FreshSeams) -> R) -> R {
        let fl = self.fl;
        let mut table = procs::table;
        let alive = |pid: i32| u32::try_from(pid).is_ok_and(procs::alive);
        let mut registry =
            |dir: &Path| read_registry(dir, &mut RegistryCache::default(), fl).unwrap_or_default();
        let mut sleep = |ms: u32| std::thread::sleep(Duration::from_millis(u64::from(ms)));
        let mut kill = |pid: i32| u32::try_from(pid).is_ok_and(procs::kill_tree);
        let mut before_end = || {};
        let mut log = |text: &str| {
            let _ = add_log_line(&self.logs, "watcher.log", text, chrono::Utc::now());
        };
        let mut note = |host: i32, start: Option<Instant>| {
            add_idle_ended(
                &self.data,
                sid,
                host,
                start,
                chrono::Utc::now(),
                &mut |pids: &[i32]| host_starts(pids),
            );
        };
        let now = chrono::Utc::now;
        let mut seams = FreshSeams {
            stop: StopSeams {
                procs: &mut table,
                lookup: None,
                alive_seam: None,
                alive: &alive,
                machine: &self.machine,
                registry: &mut registry,
                sleep: &mut sleep,
                stop: None,
                kill: &mut kill,
                before_end: &mut before_end,
                log: &mut log,
                note: &mut note,
                is_windows: cfg!(windows),
            },
            now: &now,
            env_home: &self.env_home,
            user_home: &self.user_home,
        };
        f(&mut seams)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(busy: Option<bool>, old: Old, hosts: Vec<i32>, only: bool) -> Fresh {
        Fresh {
            outcome: "ok",
            exit_code: 0,
            busy,
            old_process: old,
            host_pids: hosts,
            stopped: Vec::new(),
            judged_only: only,
        }
    }

    #[test]
    fn the_verdict_line_is_powershells() {
        assert_eq!(
            verdict_json(&fresh(Some(false), Old::Live, vec![4242], true)),
            r#"{"busy":false,"oldProcess":"live","outcome":"ok","hostPids":[4242],"judged":"only"}"#
        );
        assert_eq!(
            verdict_json(&fresh(None, Old::None, vec![0, 7, 0, 9], false)),
            r#"{"busy":null,"oldProcess":"none","outcome":"ok","hostPids":[7,9]}"#
        );
        assert_eq!(
            verdict_json(&fresh(Some(true), Old::Held, Vec::new(), false)),
            r#"{"busy":true,"oldProcess":"held","outcome":"ok","hostPids":[]}"#
        );
    }

    #[test]
    fn a_guid_is_eight_four_four_four_twelve() {
        assert!(is_guid("aaaaaaaa-1111-4111-8111-000000000001"));
        assert!(is_guid("AAAAAAAA-1111-4111-8111-00000000000F\n"));
        assert!(!is_guid("aaaaaaaa-1111-4111-8111-00000000001"));
        assert!(!is_guid("aaaaaaaa-1111-4111-8111-00000000000g"));
        assert!(!is_guid("not-a-sid"));
        assert!(!is_guid(""));
    }

    #[test]
    fn the_exit_codes_are_showchatfreshs() {
        let codes: Vec<i32> = ["ok", "held", "running", "other", "missing", "bad"]
            .iter()
            .map(|o| exit_code(o))
            .collect();
        assert_eq!(codes, [0, 10, 15, 20, 30, 50]);
    }

    #[test]
    fn the_registry_home_is_the_config_dir_else_the_users() {
        let u = Path::new("/u");
        assert_eq!(claude_home("", u), Path::new("/u").join(".claude"));
        assert_eq!(claude_home("/c", u), PathBuf::from("/c"));
    }
}
