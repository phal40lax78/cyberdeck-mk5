//! `chatqd watch`: start-up and exit around the loop (SPEC 1.1, 4.1, 4.4).

mod awake;
mod boardact;
mod boardlist;
mod lane;
#[path = "loop.rs"]
mod looping;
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
mod spawn;
mod step;
mod wait;

use crate::pager::{self, Pager};
use crate::seams::Seams;
use crate::send::ChatqdTransport;
use crate::{VERSION, sys};
use awake::KeepAwake;
use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::fsx::{save_text, try_lock};
use chatq_core::json::to_pretty;
use chatq_core::launch::{ack_pending, ack_pending_id, record_strike, write_last};
use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
use chatq_core::state::WatchState;
use chatq_core::time::Flavour;
use chrono::Utc;
use looping::{Exit, Host};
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
    /// how the starter's PowerShell reads a zoneless stamp
    pub fl: Flavour,
    pub culture: Culture,
    pub seams: Seams,
}

impl Ctx {
    /// [Write-ChatqWatchLog](src/watcher.ps1): never throws.
    pub fn wlog(&self, text: &str) {
        let _ = add_log_line(&self.p.log_dir(), "watcher.log", text, Utc::now());
    }

    /// chatqd.log: chatqd's own diagnostics, same line format and roll.
    pub fn dlog(&self, text: &str) {
        let _ = add_log_line(&self.p.log_dir(), "chatqd.log", text, Utc::now());
    }
}

/// A watcher for a one-shot that rang the phone (`permit-hook`), as
/// [Send-ChatqAlert](src/alerts.ps1) starts one, so that the answer is read:
/// the decision and the command are a respawn's ([spawn::respawn]).
#[cfg(windows)]
pub(crate) fn start_watcher(root: &str, seams: Seams) {
    let p = Paths::new(root);
    let ps = chatq_core::askplugin::windows_ps(&std::env::var("SystemRoot").unwrap_or_default());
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

/// Step exchanges, the PS cache a step left behind, a handoff no PS watcher
/// took (SPEC 4.5) and what a run left of its own (stdin, stderr spool, the
/// `stDump` file): no step or run can be going before this chatqd has the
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
    let logs = p.log_dir();
    // the channel is opened now and kept in memory: a dying page then needs
    // no file, no PowerShell and no DPAPI (the full-disk incident)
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
        // another watcher has it: ack this launch, and leave last.json to
        // the one holding the lock (SPEC 4.2)
        ack(p, ctx.pid);
        ctx.dlog("another watcher holds the lock - leaving");
        return ExitCode::SUCCESS;
    };
    sweep_leftovers(p);
    let _ = write_last(p, ctx.pid, VERSION, "holding", Utc::now());
    ack(p, ctx.pid);

    let mut w = WatchState {
        started_at: chatq_core::time::stamp_utc(Utc::now()),
        ..Default::default()
    };
    let mut host = looping::Live::new(&ctx);
    let exit = match catch_unwind(AssertUnwindSafe(|| {
        looping::start(&ctx, &mut w);
        looping::run(&mut host, &mut w)
    })) {
        Ok(e) => e,
        Err(_) => {
            // every run's CLI dies with its cell, before anything hands over
            host.drop_runs();
            // the hook has logged it; a panic is a strike, and the PS
            // watcher carries on from the state saved below (SPEC 4.4)
            let _ = record_strike(p, VERSION, "panic", Some(ctx.pid), Utc::now());
            w.handoff = true;
            Exit::Handoff("chatqd panicked".into())
        }
    };

    // the PS loop's finally
    host.awake(false);
    let _ = fs::remove_file(p.pid());
    w.current = None;
    w.next = None;
    w.listening = false;
    if matches!(exit, Exit::Handoff(_)) {
        write_handoff(&ctx, &w);
    }
    // the exit has no run going, whatever a panic left in the host's set
    save_state(&ctx, &w, &[], host.slots());
    let state = match exit {
        Exit::Empty => "empty",
        Exit::Stopped => "stopped",
        Exit::Restart | Exit::Handoff(_) => "handed-over",
    };
    let _ = write_last(p, ctx.pid, VERSION, state, Utc::now());
    // Once more: a launcher that learns the pid only after the start (PS
    // Start-Process, macOS) can write pending.json after the first ack.
    ack(p, ctx.pid);
    drop(lock);
    ctx.wlog(&format!("watcher {} stopped", ctx.pid));

    // Last of all, once the lock, the pid file and the state are settled:
    // a successor started sooner would find this one still holding the lock.
    match exit {
        Exit::Handoff(why) => {
            spawn::launch_ps(&ctx);
            ctx.dlog(&format!("handing over to the PowerShell watcher: {why}"));
        }
        Exit::Restart => spawn::respawn(&ctx),
        Exit::Empty => {
            if looping::listen_after_empty(&mut host) {
                spawn::respawn(&ctx);
            }
        }
        Exit::Stopped => {}
    }
    ExitCode::SUCCESS
}

/// [Save-ChatqWatchState](src/watcher.ps1): never throws. `runs` is the
/// running jobs' ids in start order and `slots` the N in force.
pub fn save_state(ctx: &Ctx, w: &WatchState, runs: &[String], slots: u32) {
    // the text native/vectors/state.json pins
    let text = w.to_text(ctx.pid, VERSION, Utc::now(), runs, slots);
    let _ = save_text(&ctx.p.state(), &text);
}

/// D/native/handoff.json (SPEC 4.4): W and its caches, for the PS watcher a
/// handoff starts to carry on with. carry.clixml stays beside it. Written
/// before the state save, so a state.json saying `handoff` finds it there.
fn write_handoff(ctx: &Ctx, w: &WatchState) {
    let _ = save_text(&ctx.p.handoff(), &to_pretty(&w.to_handoff(ctx.pid)));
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

    #[test]
    fn a_handoff_leaves_w_for_the_ps_watcher() {
        let r = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-handoff");
        let _ = fs::remove_dir_all(&r);
        let root = r.to_string_lossy().into_owned();
        let ctx = Ctx {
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
        let mut w = WatchState {
            started_at: "2026-10-18T01:02:03.0000000Z".into(),
            ..Default::default()
        };
        w.add_usage_sent("claude|session|x");
        fs::create_dir_all(ctx.p.native_dir()).unwrap();
        fs::write(ctx.p.native_file("carry.clixml"), "<Objs/>").unwrap();
        write_handoff(&ctx, &w);
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(ctx.p.handoff()).unwrap()).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(v["watcherPid"], 4242);
        assert_eq!(v["w"]["handoff"], true);
        let back = WatchState::from_w(&v["w"]).unwrap();
        assert_eq!(back.usage_sent(), ["claude|session|x"]);
        assert!(
            ctx.p.native_file("carry.clixml").exists(),
            "the carry stays"
        );
        // and a run's own leftovers, which only its journal outlives
        for n in [
            "run-j1.stdin",
            "run-j1.err",
            "st-j1.json",
            "run-j1.post.json",
        ] {
            fs::write(ctx.p.native_file(n), "x").unwrap();
        }
        // and the next chatqd's start takes both away
        sweep_leftovers(&ctx.p);
        assert!(!ctx.p.handoff().exists());
        assert!(!ctx.p.native_file("carry.clixml").exists());
        for n in ["run-j1.stdin", "run-j1.err", "st-j1.json"] {
            assert!(!ctx.p.native_file(n).exists(), "{n} is a run's leftover");
        }
        assert!(
            ctx.p.native_file("run-j1.post.json").exists(),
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
