//! `chatqd watch`: start-up and exit around the loop (SPEC 1.1, 4.1, 4.4).

mod awake;
mod boardact;
mod boardlist;
mod lane;
#[path = "loop.rs"]
mod looping;
// the CLI a dead watcher left running, ended at the next start
mod orphan;
// the overlay's exe, run for the board's list and open
mod panelexe;
pub(crate) mod probe;
// what a run's permission tick does through the live host
mod permittick;
mod reply;
mod replyact;
// what a watcher that stopped mid-run left, put right as the loop starts
mod repair;
// the post-run journal's restart path, before that repair
mod resume;
// the native run: a cell the loop starts and drives for every job it runs
pub(crate) mod run;
// the native run's live seam and Ios
mod runio;
pub(crate) use runio::presence_of;
mod spawn;
mod wait;

use crate::pager::{self, Pager};
use crate::seams::Seams;
use crate::send::ChatqdTransport;
use crate::{VERSION, sys};
use awake::KeepAwake;
use chatq_core::clifind::{cmp_version, parse_version};
use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::fsx::{read_json, save_text, try_lock};
use chatq_core::launch::{
    ack_pending, ack_pending_id, claim_fuse_alert, record_strike, write_last,
};
use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
use chatq_core::state::WatchState;
use chatq_core::time::Flavour;
use chrono::Utc;
use looping::{Exit, Host};
use serde_json::Value;
use std::fs::{self, File};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

/// `watch --root R --script S --ps P [--culture C] [--launch-id I]` (SPEC
/// 4.1).
pub struct Args {
    pub root: String,
    pub script: String,
    pub ps: String,
    pub culture: Option<String>,
}

/// The `--launch-id` of the launch that started this process, which acks by
/// it (docs/m7-spec.md 6.1). Not a field of [Args], whose literals the tests
/// of other modules build: `parse` keeps it here, once.
static LAUNCH_ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The id this launch was started with, if any.
pub fn launch_id() -> Option<&'static str> {
    LAUNCH_ID.get().map(String::as_str)
}

/// This launch's ack (docs/m7-spec.md 6.1): by `--launch-id` when it was
/// given, else by pid, as a launcher from before the id does.
fn ack(p: &Paths, pid: u32) -> bool {
    match launch_id() {
        Some(id) => ack_pending_id(p, id, pid),
        None => ack_pending(p, pid),
    }
}

impl Args {
    pub fn parse(a: &[String]) -> Option<Args> {
        let (mut root, mut script, mut ps, mut culture) = (None, None, None, None);
        let mut launch_id = None;
        let mut it = a.iter();
        while let Some(k) = it.next() {
            let v = it.next()?.clone();
            match k.as_str() {
                "--root" => root = Some(v),
                "--script" => script = Some(v),
                "--ps" => ps = Some(v),
                "--culture" => culture = Some(v),
                "--launch-id" => launch_id = Some(v),
                _ => return None,
            }
        }
        let args = Args {
            root: root?,
            script: script?,
            ps: ps?,
            culture,
        };
        if let Some(id) = launch_id {
            let _ = LAUNCH_ID.set(id);
        }
        Some(args)
    }
}

/// What every part of the watcher reads and nothing changes.
pub struct Ctx {
    pub args: Args,
    pub p: Paths,
    pub pid: u32,
    /// how the `--ps` PowerShell's edition reads a zoneless stamp
    pub fl: Flavour,
    pub culture: Culture,
    pub seams: Seams,
}

impl Ctx {
    /// A line of the watcher's log; never throws.
    pub fn wlog(&self, text: &str) {
        let _ = add_log_line(&self.p.log_dir(), "watcher.log", text, Utc::now());
    }

    /// chatqd.log: chatqd's own diagnostics, same line format and roll.
    pub fn dlog(&self, text: &str) {
        let _ = add_log_line(&self.p.log_dir(), "chatqd.log", text, Utc::now());
    }
}

/// A watcher for a one-shot that rang the phone (`permit-hook`), so that the
/// answer is read: the decision and the command are a respawn's
/// ([spawn::respawn]).
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn start_watcher(root: &str, seams: Seams) {
    let p = Paths::new(root);
    let ps = host_ps();
    let ctx = Ctx {
        args: Args {
            root: root.to_string(),
            script: p.loader().to_string_lossy().into_owned(),
            ps: ps.clone(),
            culture: None,
        },
        pid: std::process::id(),
        fl: Flavour::from_exe(&ps),
        culture: Culture::invariant(),
        seams,
        p,
    };
    spawn::respawn(&ctx);
}

/// A blown fuse said to the phone by a one-shot (chatq-cli's `shell-start`),
/// once per blown fuse ([claim_fuse_alert]): the watcher's own dying page,
/// its channel read now.
pub(crate) fn fuse_alert(root: &str, version: &str) {
    let p = Paths::new(root);
    if !claim_fuse_alert(&p, version, Utc::now()) {
        return;
    }
    let fl = Flavour::from_exe(&host_ps());
    let logs = p.log_dir();
    let log = move |t: &str| {
        let _ = add_log_line(&logs, "chatqd.log", t, Utc::now());
    };
    log(&format!(
        "the watcher failed 3 times for {version} and is not started again"
    ));
    let pager = Pager::load(
        &read_config(&p.config(), fl),
        fl,
        Culture::invariant(),
        Arc::new(ChatqdTransport::new(Seams::load().alert_capture)),
        Arc::new(log),
    );
    pager::fuse_page(Some(&pager), version);
}

/// The PowerShell a one-shot names as its host: Windows PowerShell on
/// Windows, elsewhere pwsh at its usual places (a Mac app's PATH names
/// neither), as the overlay looks for it.
pub(crate) fn host_ps() -> String {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_default();
        return chatq_core::askplugin::windows_ps(&root);
    }
    ["/usr/local/bin/pwsh", "/opt/homebrew/bin/pwsh"]
        .into_iter()
        .find(|p| std::path::Path::new(p).is_file())
        .unwrap_or("pwsh")
        .to_string()
}

/// Lock tries, and the pause between them: a watcher handing over lets go
/// only as it exits, and a prober holds the lock for an instant.
const LOCK_TRIES: u32 = 5;
const LOCK_PAUSE: Duration = Duration::from_millis(200);

fn take_lock(p: &Paths) -> Option<File> {
    for t in 1..=LOCK_TRIES {
        if let Ok(f) = try_lock(&p.lock()) {
            return Some(f);
        }
        if t < LOCK_TRIES {
            sleep(LOCK_PAUSE);
        }
    }
    None
}

/// The old settings that asked for a PowerShell engine: config.json's
/// `watcher` and `hooks`, and any `CHATQ_ENGINE*` or `CHATQ_OPEN` of `env`.
fn ignored_ps_words(cfg: &Value, env: impl Iterator<Item = (String, String)>) -> Vec<String> {
    let is_ps = |v: &str| v.trim().eq_ignore_ascii_case("ps");
    let mut words: Vec<String> = ["watcher", "hooks"]
        .into_iter()
        .filter(|k| cfg[*k].as_str().is_some_and(is_ps))
        .map(|k| format!("config {k}"))
        .collect();
    let mut vars: Vec<String> = env
        .filter(|(k, v)| {
            let k = k.to_ascii_uppercase();
            (k.starts_with("CHATQ_ENGINE") || k == "CHATQ_OPEN") && is_ps(v)
        })
        .map(|(k, _)| k)
        .collect();
    vars.sort();
    words.append(&mut vars);
    words
}

/// The version rule of a restart: whoever finds a watcher older than itself
/// asks it to hand over after its current job; a newer one, or one whose
/// version does not read, is left alone.
fn ask_older_to_restart(p: &Paths, mine: &str) -> bool {
    let (Some(theirs), Some(mine)) = (holder_version(p), parse_version(mine)) else {
        return false;
    };
    cmp_version(&theirs, &mine).is_lt() && fs::write(p.restart(), "").is_ok()
}

/// The version of the watcher holding the lock: of the record whose pid
/// watcher.pid names: last.json while it says `holding`, else state.json. A
/// record a crashed watcher left has another pid.
fn holder_version(p: &Paths) -> Option<Vec<i64>> {
    let pid = fs::read_to_string(p.pid()).ok()?;
    let pid: u64 = pid.trim().parse().ok()?;
    let of = |file: std::path::PathBuf| {
        let v = read_json(&file, Flavour::Core)?;
        (v["pid"].as_u64() == Some(pid)).then_some(v)
    };
    let last = of(p.last()).filter(|v| v["state"] == "holding");
    let v = last.or_else(|| of(p.state()))?;
    parse_version(v["version"].as_str()?)
}

/// The step files and the carry.clixml an older chatqd left, a handoff.json
/// (SPEC 4.5) and what a run left of its own (stdin, stderr spool, the
/// `stDump` file): no run can be going before this chatqd has the
/// lock, and nothing reads them across a chatqd's start.
fn sweep_leftovers(p: &Paths) {
    let _ = fs::remove_file(p.native_file("carry.clixml"));
    let _ = fs::remove_file(p.handoff());
    let Ok(rd) = fs::read_dir(p.native_dir()) else {
        return;
    };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        // a run's own files: its stdin and stderr spool, and the dump the
        // `stDump` seam asks for. The journal, `run-<id>.post.json`, stays:
        // the restart path reads it.
        let run_file = n.starts_with("run-") && (n.ends_with(".stdin") || n.ends_with(".err"));
        let st_dump = n.starts_with("st-") && n.ends_with(".json");
        if (n.starts_with("step-") && n.ends_with(".json")) || run_file || st_dump {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub fn run(args: Args) -> ExitCode {
    start(args, None);
    ExitCode::SUCCESS
}

/// The watcher in the caller's own console: no launch to ack, no handover to
/// a newer copy, and no last.json, so a console closed on it is counted as
/// no crash. False where another watcher holds the lock. `held` runs once
/// this one holds it and has started.
pub fn foreground(args: Args, held: &mut dyn FnMut()) -> bool {
    start(args, Some(held))
}

fn start(args: Args, mut front: Option<&mut dyn FnMut()>) -> bool {
    let fg = front.is_some();
    // first, so everything this process starts inherits it (SPEC 2.5)
    sys::set_env("CHATQ_WATCHER", Some("1"));
    sys::set_env("PSExecutionPolicyPreference", None);
    sys::peek_message();
    let ctx = Ctx {
        p: Paths::new(&args.root),
        pid: std::process::id(),
        fl: Flavour::from_exe(&args.ps),
        culture: args
            .culture
            .as_deref()
            .and_then(Culture::from_arg)
            .unwrap_or_else(Culture::invariant),
        seams: Seams::load(),
        args,
    };
    let p = &ctx.p;
    let _ = fs::create_dir_all(&p.data);
    for line in ctx.seams.honoured() {
        ctx.dlog(&line);
    }
    let env = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v)));
    let env = env.map(|(k, v)| (k, v.to_string_lossy().into_owned()));
    let words = ignored_ps_words(&read_config(&p.config(), ctx.fl), env);
    if !words.is_empty() {
        let words = words.join(", ");
        ctx.dlog(&format!(
            "read as if absent, as this chatqd has no PowerShell engine: {words}"
        ));
    }
    let logs = p.log_dir();
    // the channel is opened now and kept in memory: a dying page then needs
    // no file, no child process and no DPAPI (the full-disk incident)
    let pager_logs = logs.clone();
    pager::install(Pager::load(
        &read_config(&p.config(), ctx.fl),
        ctx.fl,
        ctx.culture.clone(),
        Arc::new(ChatqdTransport::new(ctx.seams.alert_capture.clone())),
        Arc::new(move |t: &str| {
            let _ = add_log_line(&pager_logs, "chatqd.log", t, Utc::now());
        }),
    ));
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info
            .location()
            .map(|l| format!(" @ {}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let _ = add_log_line(
            &logs,
            "chatqd.log",
            &format!("chatqd panicked: {msg}{at}"),
            Utc::now(),
        );
        // any panic, a caught one too: a recoverable one costs a page at
        // most every 30 minutes. Waits at most pager::WAIT, on a thread
        // of its own, so the hook cannot hang on the network.
        pager::panic_page(pager::shared(), &msg, &at);
    }));

    let Some(lock) = take_lock(p) else {
        if fg {
            return false;
        }
        // another watcher has it: ack this launch, and leave last.json to
        // the one holding the lock (SPEC 4.2)
        ack(p, ctx.pid);
        if ask_older_to_restart(p, VERSION) {
            ctx.dlog("an older watcher holds the lock - asked to hand over - leaving");
        } else {
            ctx.dlog("another watcher holds the lock - leaving");
        }
        return true;
    };
    sweep_leftovers(p);
    // a watcher runs again: why none could be started is history
    let _ = fs::remove_file(p.down());
    if !fg {
        let _ = write_last(p, ctx.pid, VERSION, "holding", Utc::now());
        ack(p, ctx.pid);
    }

    let mut w = WatchState {
        started_at: chatq_core::time::stamp_utc(Utc::now()),
        ..Default::default()
    };
    let mut host = looping::Live::new(&ctx);
    host.foreground = fg;
    let exit = match catch_unwind(AssertUnwindSafe(|| {
        looping::start(&ctx, &mut w);
        if let Some(held) = front.as_mut() {
            held();
        }
        looping::run(&mut host, &mut w)
    })) {
        Ok(e) => e,
        Err(_) => {
            // every run's CLI dies with its cell, before anything hands over
            host.drop_runs();
            // the hook has logged it; a panic is a strike, and the next
            // chatqd carries on from the state saved below
            let _ = record_strike(p, VERSION, "panic", Some(ctx.pid), Utc::now());
            w.handoff = true;
            Exit::Restart
        }
    };

    // the PS loop's finally
    host.awake(false);
    let _ = fs::remove_file(p.pid());
    w.current = None;
    w.next = None;
    w.listening = false;
    // the exit has no run going, whatever a panic left in the host's set
    save_state(&ctx, &w, &[], host.slots());
    let state = match exit {
        Exit::Empty => "empty",
        Exit::Stopped => "stopped",
        Exit::Restart => "handed-over",
    };
    if !fg {
        let _ = write_last(p, ctx.pid, VERSION, state, Utc::now());
        // Once more: a launcher that learns the pid only after the start
        // (macOS) can write pending.json after the first ack.
        ack(p, ctx.pid);
    }
    drop(lock);
    ctx.wlog(&format!("watcher {} stopped", ctx.pid));

    // Last of all, once the lock, the pid file and the state are settled:
    // a successor started sooner would find this one still holding the lock.
    match exit {
        Exit::Restart => spawn::respawn(&ctx),
        Exit::Empty => {
            if looping::listen_after_empty(&mut host) {
                spawn::respawn(&ctx);
            }
        }
        Exit::Stopped => {}
    }
    true
}

/// Writes the watcher's state file; never throws. `runs` is the
/// running jobs' ids in start order and `slots` the N in force.
pub fn save_state(ctx: &Ctx, w: &WatchState, runs: &[String], slots: u32) {
    // the text native/vectors/state.json pins
    let text = w.to_text(ctx.pid, VERSION, Utc::now(), runs, slots);
    let _ = save_text(&ctx.p.state(), &text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn strings(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_takes_an_optional_launch_id_and_still_refuses_unknown_flags() {
        let base = ["--root", "R", "--script", "S", "--ps", "P"];
        assert!(launch_id().is_none());
        let none = Args::parse(&strings(&base)).unwrap();
        assert_eq!((none.root.as_str(), none.culture), ("R", None));
        assert!(launch_id().is_none(), "no flag, no id");
        assert!(Args::parse(&strings(&[&base[..], &["--bogus", "x"]].concat())).is_none());
        assert!(Args::parse(&strings(&[&base[..], &["--launch-id"]].concat())).is_none());
        assert!(launch_id().is_none(), "a refused line sets nothing");
        let with = Args::parse(&strings(
            &[&base[..], &["--culture", "ko-KR", "--launch-id", "a1b2"]].concat(),
        ))
        .unwrap();
        assert_eq!(with.culture.as_deref(), Some("ko-KR"));
        assert_eq!(launch_id(), Some("a1b2"));
    }

    /// Only a holder that is older is asked to hand over.
    #[test]
    fn only_an_older_watcher_is_asked_to_restart() {
        let r = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-older");
        let _ = fs::remove_dir_all(&r);
        let p = Paths::new(&r.to_string_lossy());
        fs::create_dir_all(p.native_dir()).unwrap();
        let asked = |want: bool, what: &str| {
            assert_eq!(ask_older_to_restart(&p, "1.6.10"), want, "{what}");
            assert_eq!(p.restart().exists(), want, "{what}");
            let _ = fs::remove_file(p.restart());
        };
        fs::write(p.pid(), "7\r\n").unwrap();
        for (theirs, state, want) in [
            ("1.6.9", "holding", true),
            ("1.6.10", "holding", false),
            ("1.7.0", "holding", false),
            ("not a version", "holding", false),
            ("1.6.9", "stopped", false),
        ] {
            write_last(&p, 7, theirs, state, Utc::now()).unwrap();
            asked(want, &format!("chatqd {theirs} {state}"));
        }
        // a chatqd that crashed left its record; a PowerShell watcher holds
        // the lock now
        write_last(&p, 3, "1.6.0", "holding", Utc::now()).unwrap();
        asked(false, "a stale record alone");
        for (theirs, want) in [("1.6.10", false), ("1.6.9", true)] {
            let state = format!("{{\"pid\":7,\"version\":\"{theirs}\"}}");
            fs::write(p.state(), state).unwrap();
            asked(want, &format!("PowerShell {theirs}"));
        }
    }

    #[test]
    fn the_old_ps_settings_are_named_once_and_nothing_else_is() {
        let cfg = serde_json::json!({"watcher": "PS", "hooks": "native"});
        let env = [
            ("CHATQ_ENGINE_HOOKS", " ps "),
            ("CHATQ_OPEN", "ps"),
            ("CHATQ_ENGINE", "native"),
            ("OTHER", "ps"),
        ];
        let env = env.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        assert_eq!(
            ignored_ps_words(&cfg, env),
            ["config watcher", "CHATQ_ENGINE_HOOKS", "CHATQ_OPEN"]
        );
    }

    #[test]
    fn a_start_sweeps_what_runs_and_steps_left() {
        let r = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-sweep");
        let _ = fs::remove_dir_all(&r);
        let p = Paths::new(&r.to_string_lossy());
        fs::create_dir_all(p.native_dir()).unwrap();
        // an older version's handoff and cache go; a run's journal stays
        for n in [
            "carry.clixml",
            "handoff.json",
            "run-j1.stdin",
            "run-j1.err",
            "st-j1.json",
            "run-j1.post.json",
        ] {
            fs::write(p.native_file(n), "x").unwrap();
        }
        sweep_leftovers(&p);
        for n in [
            "carry.clixml",
            "handoff.json",
            "run-j1.stdin",
            "run-j1.err",
            "st-j1.json",
        ] {
            assert!(!p.native_file(n).exists(), "{n} is a leftover");
        }
        assert!(
            p.native_file("run-j1.post.json").exists(),
            "the journal stays for the restart path"
        );
    }

    /// What state.json says of the runs: the
    /// set and N the host holds, `current` W's when a run has it, and an
    /// empty set at the exit.
    #[test]
    fn state_json_holds_the_set_of_runs_and_n() {
        let r = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-runs");
        let _ = fs::remove_dir_all(&r);
        let root = r.to_string_lossy().into_owned();
        let mut ctx = Ctx {
            p: Paths::new(&root),
            pid: 4242,
            fl: Flavour::Desktop,
            culture: Culture::invariant(),
            seams: Seams::default(),
            args: Args {
                root,
                script: "x.ps1".into(),
                ps: "ps.exe".into(),
                culture: None,
            },
        };
        fs::create_dir_all(&ctx.p.data).unwrap();
        let saved = |ctx: &Ctx| -> serde_json::Value {
            serde_json::from_str(&fs::read_to_string(ctx.p.state()).unwrap()).unwrap()
        };
        // no seam, no config.json: no limit; the rest at 1
        assert_eq!(looping::Live::new(&ctx).slots(), chatq_core::board::NO_CAP);
        ctx.seams.parallel = Some(1);
        let mut w = WatchState::default();
        let mut host = looping::Live::new(&ctx);
        assert_eq!(host.slots(), 1);

        // no run: the idle pass's save
        host.save_state(&w);
        assert_eq!(saved(&ctx)["runs"], serde_json::json!([]));
        assert_eq!(saved(&ctx)["slots"], 1);
        assert_eq!(saved(&ctx)["current"], serde_json::Value::Null);

        // a run, with W naming it as the pre-run does
        host.runs.push("j1".into());
        w.current = Some("j1".into());
        host.save_state(&w);
        assert_eq!(saved(&ctx)["runs"], serde_json::json!(["j1"]));
        assert_eq!(saved(&ctx)["current"], "j1");

        // the post-run cleared W's current while the run is still in the set
        w.current = None;
        host.save_state(&w);
        assert_eq!(saved(&ctx)["current"], "j1");

        // the exit, with whatever a panic left in the set
        host.runs.push("j2".into());
        save_state(&ctx, &w, &[], host.slots());
        let s = saved(&ctx);
        assert_eq!(s["runs"], serde_json::json!([]));
        assert_eq!(s["current"], serde_json::Value::Null);
        assert_eq!(s["slots"], 1);
    }
}
