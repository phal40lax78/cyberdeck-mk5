//! The watcher chatqd starts after it lets go (SPEC 4.2, 4.4): the PS
//! watcher on a handoff, and on a respawn whichever the decision picks from
//! the scripts now on disk, never chatqd's own compiled version.

use super::Ctx;
use crate::pager;
use crate::sys::{self, Kind};
use chatq_core::config::read_config;
use chatq_core::jobstore::new_guid;
use chatq_core::launch::{
    self, Ask, Probes, ack_pending_id, binary_path, fuse_blown, native_args, preflight,
    ps_watcher_args, ps_watcher_command, read_loader_version, record_strike, runnable, stable_path,
    write_pending_id,
};
use chatq_core::provider::Cli;
use chrono::Utc;
use serde_json::json;
use std::path::Path;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

/// `$HOME`, never the caller's folder: Windows will not delete or rename a
/// folder a long-lived process is in.
pub(super) fn home(ctx: &Ctx) -> String {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env(var).unwrap_or_else(|| ctx.p.root.clone())
}

/// Starts one launch, or records it when the `spawn` seam is on (SPEC 6.5).
/// A failure is logged to chatqd.log and its message returned.
fn start(
    ctx: &Ctx,
    kind: Kind,
    exe: &str,
    args: &[String],
    command: Option<&str>,
    before_run: &mut dyn FnMut(u32),
) -> Result<(), String> {
    let cwd = home(ctx);
    let record = json!({
        "engine": if kind == Kind::Native { "native" } else { "ps" },
        "exe": exe,
        "args": args,
        "cmdline": sys::command_line(exe, args),
        "command": command,
        "cwd": cwd,
    });
    if ctx.seams.capture(&record) {
        return Ok(());
    }
    sys::launch(kind, exe, args, &cwd, &ctx.p.logs, false, before_run)
        .map(|_| ())
        .map_err(|e| {
            ctx.dlog(&format!("cannot start the watcher {exe}: {e}"));
            e.to_string()
        })
}

/// [Get-ChatqWatcherLaunch](src/watcher.ps1)'s command, started with the
/// starter's PowerShell. chatqd has already let go by now, so a failure here
/// leaves no watcher: it goes to watcher.log too, where the user looks,
/// in [Start-ChatqWatcherProcess](src/watcher.ps1)'s words.
pub fn launch_ps(ctx: &Ctx) {
    let cmd = ps_watcher_command(
        &ctx.args.script,
        &ctx.p.logs,
        env(Cli::Claude.exe_env()).as_deref(),
        env(Cli::Codex.exe_env()).as_deref(),
        env(Cli::Antigravity.exe_env()).as_deref(),
        env(Cli::CopilotCli.exe_env()).as_deref(),
    );
    let started = start(
        ctx,
        Kind::Ps,
        &ctx.args.ps,
        &ps_watcher_args(&cmd),
        Some(&cmd),
        &mut |_| {},
    );
    if let Err(e) = started {
        ctx.wlog(&format!("cannot start the watcher: {e}"));
    }
}

/// The decision (SPEC 4.2), [launch::decide] with this system's answers.
/// Every strike found there, and every refusal, makes this launch the PS
/// watcher's.
fn decide(ctx: &Ctx, version: &str) -> Result<String, String> {
    let p = &ctx.p;
    let probes = Probes {
        live_chatqd: &sys::is_chatqd,
        alive: &sys::alive,
    };
    let engine = env("CHATQ_ENGINE");
    let cfg = read_config(&p.config(), ctx.fl);
    let named = env("CHATQ_CHATQD");
    let bin = binary_path(p, version, named.as_deref());
    // the stable copy, which this chatqd may be running from: taken again
    // only when it says the loader's version now (SPEC 4.2)
    let stable = stable_path(p);
    let mut pre = |b: &Path| preflight(b, &p.root, version);
    let ask = Ask {
        engine_env: engine.as_deref(),
        cfg: &cfg,
        native_os: cfg!(any(windows, target_os = "macos")),
        bin: &bin,
        stable: named.is_none().then_some(stable.as_path()),
        runnable: &runnable,
        preflight: &mut pre,
        strike: true,
    };
    let d = launch::decide(p, version, Utc::now(), &probes, ask);
    for s in &d.strikes {
        ctx.dlog(&format!("fuse strike: {s}"));
    }
    d.native
}

/// A restart, or an empty exit with a reply window open: the decision on
/// the loader's version now, not chatqd's.
pub fn respawn(ctx: &Ctx) {
    let Some(version) = read_loader_version(Path::new(&ctx.args.script)) else {
        ctx.dlog("the scripts' version cannot be read - starting the PowerShell watcher");
        launch_ps(ctx);
        return;
    };
    follow(
        ctx,
        pager::shared(),
        &version,
        decide(ctx, &version),
        &mut |bin| {
            let id = new_guid();
            let mut starter = |args: &[String], before_run: &mut dyn FnMut(u32)| {
                start(ctx, Kind::Native, bin, args, None, before_run)
            };
            start_native(ctx, &version, &id, &mut starter)
        },
        &mut || launch_ps(ctx),
    );
}

/// What [respawn] does with the decision: `native` starts chatqd from the
/// binary, `ps` the PowerShell watcher. A blown fuse and a start that failed
/// each page once, by [pager], after the PowerShell watcher is started (the
/// successor first; the page may wait for the network).
fn follow(
    ctx: &Ctx,
    pager: Option<&pager::Pager>,
    version: &str,
    decision: Result<String, String>,
    native: &mut dyn FnMut(&str) -> Result<(), String>,
    ps: &mut dyn FnMut(),
) {
    match decision {
        Err(why) => {
            ctx.dlog(&format!("starting the PowerShell watcher: {why}"));
            ps();
            if fuse_is_why(ctx, version, &why) {
                pager::fuse_page(pager, version);
            }
        }
        Ok(bin) => {
            if native(&bin).is_ok() {
                ctx.dlog(&format!("starting chatqd {version}"));
            } else {
                let _ = record_strike(&ctx.p, version, "start failed", None, Utc::now());
                ctx.dlog("starting the PowerShell watcher: chatqd did not start");
                ps();
                pager::start_failed_page(pager, version);
            }
        }
    }
}

/// Is a blown fuse why [decide] picked the PowerShell watcher: its own
/// answer for it, or the strike this very call recorded when that was the
/// third (the strike is looked for first, so the fuse text never comes).
/// The texts are `launch::pick`'s, pinned by a test below.
fn fuse_is_why(ctx: &Ctx, version: &str, why: &str) -> bool {
    why.starts_with("the native watcher failed 3 times")
        || (why == "a strike was just recorded" && fuse_blown(&ctx.p, version, Utc::now()))
}

/// The start itself: given the argument line and the callback to run before
/// the child does.
type Starter<'a> = dyn FnMut(&[String], &mut dyn FnMut(u32)) -> Result<(), String> + 'a;

/// The native start (docs/m7-spec.md 6.1): the child's argument line carries
/// `--launch-id <id>`, and pending.json is written with that id and the pid
/// between `CREATE_SUSPENDED` and `ResumeThread`, so it is there before the
/// child can ack.
fn start_native(ctx: &Ctx, version: &str, id: &str, starter: &mut Starter) -> Result<(), String> {
    let a = &ctx.args;
    let mut args = native_args(&a.root, &a.script, &a.ps, a.culture.as_deref());
    args.extend(["--launch-id".to_string(), id.to_string()]);
    let p = &ctx.p;
    let mut wrote = None;
    let mut pending = |pid: u32| {
        wrote = Some(pid);
        let _ = write_pending_id(p, id, Some(pid), version, Utc::now());
    };
    let started = starter(&args, &mut pending);
    if started.is_err()
        && let Some(pid) = wrote
    {
        // a child ended before it ran never acks: its pending record goes,
        // or this one failure would be a second strike later
        ack_pending_id(p, id, pid);
    }
    started
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pager::{Pager, fake::Fake};
    use crate::seams::Seams;
    use crate::watch::Args;
    use chatq_core::culture::Culture;
    use chatq_core::paths::Paths;
    use chatq_core::time::Flavour;
    use std::fs;

    fn ctx(name: &str) -> Ctx {
        let r = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/chatqd-spawn")
            .join(name);
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(&r).unwrap();
        let root = std::path::absolute(r)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        Ctx {
            p: Paths::new(&root),
            pid: 4242,
            fl: Flavour::Core,
            culture: Culture::invariant(),
            seams: Seams::default(),
            args: Args {
                root,
                script: "x.ps1".into(),
                ps: "pwsh".into(),
                culture: Some("ko-KR".into()),
            },
        }
    }

    fn pending(ctx: &Ctx) -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(ctx.p.pending()).unwrap()).unwrap()
    }

    #[test]
    fn the_respawn_writes_the_id_before_the_start_and_the_line_carries_it() {
        let ctx = ctx("writes-id");
        let mut seen = None;
        let mut starter = |args: &[String], before_run: &mut dyn FnMut(u32)| {
            before_run(777);
            // the record is on disk while the child is still suspended
            seen = Some((args.to_vec(), pending(&ctx)));
            Ok(())
        };
        start_native(&ctx, "9.9.9", "id-1", &mut starter).unwrap();
        let (args, rec) = seen.unwrap();
        let n = args.len();
        assert_eq!(&args[n - 2..], ["--launch-id", "id-1"]);
        assert_eq!(&args[n - 4..n - 2], ["--culture", "ko-KR"]);
        assert_eq!(rec["id"], "id-1");
        assert_eq!(rec["pid"], 777);
        assert_eq!(rec["version"], "9.9.9");
        // started: the record stays for the child's ack
        assert!(ctx.p.pending().exists());
    }

    #[test]
    fn a_failed_start_removes_its_own_record_by_id() {
        let ctx = ctx("fails");
        let mut starter = |_: &[String], before_run: &mut dyn FnMut(u32)| {
            before_run(5);
            Err("no".to_string())
        };
        assert!(start_native(&ctx, "9.9.9", "id-2", &mut starter).is_err());
        assert!(!ctx.p.pending().exists());
    }

    /// A pager over a fake wire whose config also says every gate is shut:
    /// quiet hours, away, no live alerts, no phone events.
    fn pager_over(wire: &std::sync::Arc<Fake>) -> Pager {
        let cfg = json!({
            "ntfy": { "topic": { "value": "t", "protected": false } },
            "quietMinutes": 0, "liveAlerts": false, "phoneEvents": [], "away": true,
        });
        Pager::load(
            &cfg,
            Flavour::Core,
            Culture::invariant(),
            wire.clone(),
            std::sync::Arc::new(|_: &str| {}),
        )
    }

    /// Every file under `dir` except the logs, which are chatqd's own record
    /// and not the alert path's.
    fn files(dir: &Path) -> Vec<String> {
        fn walk(dir: &Path, out: &mut Vec<String>) {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = e.path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|n| n != "logs") {
                        walk(&path, out);
                    }
                } else {
                    out.push(path.to_string_lossy().into_owned());
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, &mut out);
        out.sort();
        out
    }

    fn blow_the_fuse(ctx: &Ctx, version: &str) {
        for _ in 0..3 {
            record_strike(&ctx.p, version, "start failed", None, Utc::now()).unwrap();
        }
        assert!(fuse_blown(&ctx.p, version, Utc::now()));
    }

    /// `launch::pick`'s texts are what [fuse_is_why] reads: the decision's
    /// own answer for a blown fuse is taken, and any other is not.
    #[test]
    fn the_fuse_is_told_from_the_decisions_other_answers() {
        let ctx = ctx("fuse-text");
        blow_the_fuse(&ctx, "9.9.9");
        let probes = Probes {
            live_chatqd: &|_| false,
            alive: &|_| false,
        };
        let bin = Path::new("chatqd.exe");
        let cfg = json!({});
        let mut pre = |_: &Path| Ok(());
        let ask = |engine: Option<&'static str>,
                   pre: &mut dyn FnMut(&Path) -> Result<(), String>| {
            launch::decide(
                &ctx.p,
                "9.9.9",
                Utc::now(),
                &probes,
                Ask {
                    engine_env: engine,
                    cfg: &cfg,
                    native_os: true,
                    bin,
                    stable: None,
                    runnable: &|_| true,
                    preflight: pre,
                    strike: false,
                },
            )
            .native
        };
        let why = ask(None, &mut pre).unwrap_err();
        assert!(fuse_is_why(&ctx, "9.9.9", &why), "{why}");
        // the engine set to ps is not the fuse, though the fuse is blown
        let why = ask(Some("ps"), &mut pre).unwrap_err();
        assert!(!fuse_is_why(&ctx, "9.9.9", &why), "{why}");
        // the strike this very call recorded counts only when it was the third
        assert!(fuse_is_why(&ctx, "9.9.9", "a strike was just recorded"));
        assert!(!fuse_is_why(&ctx, "1.0.0", "a strike was just recorded"));
    }

    #[test]
    fn a_blown_fuse_starts_the_ps_watcher_then_pages_once_and_writes_no_alert_file() {
        let ctx = ctx("fuse-page");
        blow_the_fuse(&ctx, "9.9.9");
        let before = files(Path::new(&ctx.p.data));
        let wire = Fake::new();
        let pager = pager_over(&wire);
        let order = std::cell::RefCell::new(Vec::new());
        let why = || Err("the native watcher failed 3 times for 9.9.9".to_string());
        let run = |order: &std::cell::RefCell<Vec<&'static str>>| {
            follow(
                &ctx,
                Some(&pager),
                "9.9.9",
                why(),
                &mut |_| panic!("no native start"),
                &mut || order.borrow_mut().push("ps"),
            )
        };
        run(&order);
        assert_eq!(*order.borrow(), ["ps"]);
        assert_eq!(wire.seen().len(), 1, "the page went");
        let body: serde_json::Value = serde_json::from_str(&wire.seen()[0].body).unwrap();
        assert_eq!(body["priority"], 5);
        assert!(body["message"].as_str().unwrap().contains("9.9.9"));
        // a second respawn inside half an hour pages no more
        run(&order);
        assert_eq!(wire.seen().len(), 1);
        assert_eq!(*order.borrow(), ["ps", "ps"]);
        // no replies.json, held.jsonl, alert log or any other file
        assert_eq!(files(Path::new(&ctx.p.data)), before);
        assert!(!ctx.p.replies().exists() && !ctx.p.held().exists());
        assert!(!ctx.p.log_dir().join("alerts.log").exists());
    }

    #[test]
    fn a_decision_that_is_not_the_fuse_pages_nothing() {
        let ctx = ctx("no-fuse-page");
        let wire = Fake::new();
        let pager = pager_over(&wire);
        let mut ps = 0;
        follow(
            &ctx,
            Some(&pager),
            "9.9.9",
            Err("the engine is set to ps".into()),
            &mut |_| panic!("no native start"),
            &mut || ps += 1,
        );
        assert_eq!((ps, wire.seen().len()), (1, 0));
    }

    #[test]
    fn a_start_that_fails_strikes_starts_ps_and_pages_once() {
        let ctx = ctx("start-page");
        let wire = Fake::new();
        let pager = pager_over(&wire);
        let before = files(Path::new(&ctx.p.data));
        let mut ps = 0;
        let mut one = || {
            follow(
                &ctx,
                Some(&pager),
                "9.9.9",
                Ok("chatqd.exe".into()),
                &mut |bin| {
                    assert_eq!(bin, "chatqd.exe");
                    Err("no".to_string())
                },
                &mut || ps += 1,
            )
        };
        one();
        one();
        assert_eq!(ps, 2);
        assert_eq!(wire.seen().len(), 1, "one page for two failures");
        let body: serde_json::Value = serde_json::from_str(&wire.seen()[0].body).unwrap();
        assert_eq!(body["priority"], 5);
        // the only files the failure wrote are its fuse strike and the
        // lock that strike is written under
        let after = files(Path::new(&ctx.p.data));
        let new: Vec<_> = after.iter().filter(|f| !before.contains(f)).collect();
        assert!(
            new.iter()
                .all(|f| f.ends_with("fuse.json") || f.ends_with("launch.lock")),
            "{new:?}"
        );
        assert!(!ctx.p.replies().exists() && !ctx.p.held().exists());
        assert!(!ctx.p.log_dir().join("alerts.log").exists());
    }

    #[test]
    fn a_start_that_works_pages_nothing() {
        let ctx = ctx("start-ok");
        let wire = Fake::new();
        let pager = pager_over(&wire);
        let mut ps = 0;
        follow(
            &ctx,
            Some(&pager),
            "9.9.9",
            Ok("chatqd.exe".into()),
            &mut |_| Ok(()),
            &mut || ps += 1,
        );
        assert_eq!((ps, wire.seen().len()), (0, 0));
    }

    #[test]
    fn ack_by_id_deletes_only_a_matching_record_and_an_idless_one_goes_by_pid() {
        let ctx = ctx("acks");
        let p = &ctx.p;
        let now = Utc::now();
        write_pending_id(p, "mine", Some(10), "v", now).unwrap();
        assert!(!ack_pending_id(p, "other", 10), "another id, same pid");
        assert!(p.pending().exists());
        assert!(ack_pending_id(p, "mine", 99));
        assert!(!p.pending().exists());

        // an older launcher's record: no id, acked by pid
        chatq_core::launch::write_pending(p, 10, "v", now).unwrap();
        assert!(!ack_pending_id(p, "mine", 11));
        assert!(p.pending().exists());
        assert!(ack_pending_id(p, "mine", 10));
        assert!(!p.pending().exists());
    }
}
