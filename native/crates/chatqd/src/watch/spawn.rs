//! The watcher chatqd starts after it lets go (SPEC 4.2): the version the
//! scripts on disk name, never chatqd's own compiled one. There is no other
//! engine: where none can be started, D/native/down.json says why, until a
//! chatqd holds the lock again. Queued prompts are files and stay.

use super::Ctx;
use crate::pager;
use crate::sys;
use chatq_core::fsx::save_text;
use chatq_core::jobstore::new_guid;
use chatq_core::json::to_pretty;
use chatq_core::launch::{
    self, Ask, NO_ANSWER, Probes, ack_pending_id, binary_path, claim_fuse_alert, fuse_blown,
    native_args, preflight, read_loader_version, record_strike, runnable, stable_path,
    write_pending_id,
};
use chatq_core::time::stamp_utc;
use chrono::Utc;
use serde_json::json;
use std::path::Path;
use std::time::{Duration, Instant};

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

/// `$HOME`, never the caller's folder: Windows will not delete or rename a
/// folder a long-lived process is in.
pub(super) fn home(ctx: &Ctx) -> String {
    crate::claudecli::home(&ctx.p.root)
}

/// Starts one launch, or records it when the `spawn` seam is on (SPEC 6.5).
/// A failure is logged to chatqd.log and its message returned.
fn start(
    ctx: &Ctx,
    exe: &str,
    args: &[String],
    before_run: &mut dyn FnMut(u32),
) -> Result<(), String> {
    let cwd = home(ctx);
    let record = json!({
        "engine": "native",
        "exe": exe,
        "args": args,
        "cmdline": sys::command_line(exe, args),
        "command": null,
        "cwd": cwd,
    });
    if ctx.seams.capture(&record) {
        return Ok(());
    }
    sys::launch(exe, args, &cwd, &ctx.p.logs, false, before_run)
        .map(|_| ())
        .map_err(|e| {
            ctx.dlog(&format!("cannot start the watcher {exe}: {e}"));
            e.to_string()
        })
}

/// How often a preflight that did not answer is asked: a scanner holding a
/// new exe lets it go.
const PREFLIGHT_TRIES: u32 = 3;

fn retried(mut once: impl FnMut() -> Result<(), String>) -> Result<(), String> {
    let mut got = once();
    for _ in 1..PREFLIGHT_TRIES {
        if !matches!(&got, Err(e) if e == NO_ANSWER) {
            break;
        }
        got = once();
    }
    got
}

/// How long the watcher goes on before it looks at its successor again.
const AGAIN: Duration = Duration::from_secs(300);

/// A hand-over asked for and not yet made: the watcher lets go only once the
/// one that follows can be started.
#[derive(Default)]
pub(super) struct Handover {
    next: Option<Instant>,
    said: bool,
}

impl Handover {
    /// Is it time to let go. `asked` is a request just taken; `ready` says
    /// whether the successor can start, and why not is `say`, once.
    pub fn due(
        &mut self,
        asked: bool,
        now: Instant,
        ready: impl FnOnce() -> Result<(), String>,
        say: impl FnOnce(&str),
    ) -> bool {
        if asked {
            self.next = Some(now);
        }
        if self.next.is_none_or(|at| now < at) {
            return false;
        }
        let Err(why) = ready() else {
            self.next = None;
            return true;
        };
        self.next = Some(now + AGAIN);
        if !std::mem::replace(&mut self.said, true) {
            say(&format!(
                "a newer copy was installed and cannot be started yet: {why}. This one goes on"
            ));
        }
        false
    }
}

/// Can [respawn] start a successor as things stand: the version read, a
/// binary of it there and answering. No strike is recorded for the look.
pub(super) fn ready(ctx: &Ctx) -> Result<(), String> {
    let version = read_loader_version(Path::new(&ctx.args.script))
        .ok_or("the scripts' version cannot be read")?;
    decided(ctx, &version, false).map(|_| ())
}

/// No watcher follows this one: said in watcher.log, where the user looks,
/// and kept in D/native/down.json for the overlay.
fn down(ctx: &Ctx, version: &str, why: &str) {
    ctx.wlog(&format!(
        "no watcher started: {why}. Queued prompts are kept - run chatdoctor"
    ));
    let v = json!({"version": version, "why": why, "at": stamp_utc(Utc::now())});
    let _ = save_text(&ctx.p.down(), &to_pretty(&v));
}

/// [launch::pick]'s answer where this very call found a strike.
const STRUCK: &str = "a strike was just recorded";

/// The decision (SPEC 4.2), [launch::decide] with this system's answers. No
/// engine word is read: there is one engine.
fn decide(ctx: &Ctx, version: &str, strike: bool) -> Result<String, String> {
    let p = &ctx.p;
    let probes = Probes {
        live_chatqd: &sys::is_chatqd,
        alive: &sys::alive,
    };
    let named = env("CHATQ_CHATQD");
    let bin = binary_path(p, version, named.as_deref());
    // the stable copy, which this chatqd may be running from: taken again
    // only when it says the loader's version now (SPEC 4.2)
    let stable = stable_path(p);
    let mut pre = |b: &Path| retried(|| preflight(b, &p.root, version));
    let none = json!({});
    let ask = Ask {
        engine_env: None,
        cfg: &none,
        native_os: cfg!(any(windows, target_os = "macos")),
        bin: &bin,
        stable: named.is_none().then_some(stable.as_path()),
        runnable: &runnable,
        preflight: &mut pre,
        strike,
    };
    let d = launch::decide(p, version, Utc::now(), &probes, ask);
    for s in &d.strikes {
        ctx.dlog(&format!("fuse strike: {s}"));
    }
    d.native
}

/// [decide], asked again after one strike: that is not the fuse's three, and
/// there is nothing else to start. The second look finds it already counted.
fn decided(ctx: &Ctx, version: &str, strike: bool) -> Result<String, String> {
    let got = decide(ctx, version, strike);
    if matches!(&got, Err(why) if why == STRUCK) && !fuse_blown(&ctx.p, version, Utc::now()) {
        return decide(ctx, version, strike);
    }
    got
}

/// A restart, or an empty exit with a reply window open: the decision on
/// the loader's version now, not chatqd's.
pub fn respawn(ctx: &Ctx) {
    let Some(version) = read_loader_version(Path::new(&ctx.args.script)) else {
        down(ctx, "", "the scripts' version cannot be read");
        pager::start_failed_page(pager::shared(), "of the new scripts");
        return;
    };
    let decision = decided(ctx, &version, true);
    follow(ctx, pager::shared(), &version, decision, &mut |bin| {
        let id = new_guid();
        let mut starter =
            |args: &[String], before_run: &mut dyn FnMut(u32)| start(ctx, bin, args, before_run);
        start_native(ctx, &version, &id, &mut starter)
    });
}

/// What [respawn] does with the decision: `native` starts chatqd from the
/// binary. Every end with no watcher pages once, by [pager], after [down] is
/// written (the page may wait for the network): a blown fuse in its own
/// words, anything else as a start that failed.
fn follow(
    ctx: &Ctx,
    pager: Option<&pager::Pager>,
    version: &str,
    decision: Result<String, String>,
    native: &mut dyn FnMut(&str) -> Result<(), String>,
) {
    match decision {
        Err(why) => {
            down(ctx, version, &why);
            if fuse_is_why(ctx, version, &why) {
                if pager.is_some() && claim_fuse_alert(&ctx.p, version, Utc::now()) {
                    pager::fuse_page(pager, version);
                }
            } else {
                pager::start_failed_page(pager, version);
            }
        }
        Ok(bin) => {
            if native(&bin).is_ok() {
                ctx.dlog(&format!("starting chatqd {version}"));
            } else {
                let _ = record_strike(&ctx.p, version, "start failed", None, Utc::now());
                down(ctx, version, "chatqd did not start");
                pager::start_failed_page(pager, version);
            }
        }
    }
}

/// Is a blown fuse why [decide] started nothing: its own answer for it, or
/// the strike this very call recorded when that was the third (the strike is
/// looked for first, so the fuse text never comes). The texts are
/// `launch::pick`'s, pinned by a test below.
fn fuse_is_why(ctx: &Ctx, version: &str, why: &str) -> bool {
    why.starts_with("the native watcher failed 3 times")
        || (why == STRUCK && fuse_blown(&ctx.p, version, Utc::now()))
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
        // another answer is not the fuse, though the fuse is blown
        let why = ask(Some("ps"), &mut pre).unwrap_err();
        assert!(!fuse_is_why(&ctx, "9.9.9", &why), "{why}");
        // the strike this very call recorded counts only when it was the third
        assert!(fuse_is_why(&ctx, "9.9.9", "a strike was just recorded"));
        assert!(!fuse_is_why(&ctx, "1.0.0", "a strike was just recorded"));
    }

    fn down_why(ctx: &Ctx) -> Option<String> {
        let t = fs::read_to_string(ctx.p.down()).ok()?;
        let v: serde_json::Value = serde_json::from_str(&t).unwrap();
        Some(v["why"].as_str().unwrap().to_string())
    }

    #[test]
    fn a_blown_fuse_starts_nothing_says_so_and_pages_once() {
        let ctx = ctx("fuse-page");
        blow_the_fuse(&ctx, "9.9.9");
        let wire = Fake::new();
        let pager = pager_over(&wire);
        let why = "the native watcher failed 3 times for 9.9.9";
        let run = || {
            follow(&ctx, Some(&pager), "9.9.9", Err(why.into()), &mut |_| {
                panic!("no start")
            })
        };
        run();
        assert_eq!(down_why(&ctx).as_deref(), Some(why));
        assert_eq!(wire.seen().len(), 1, "the page went");
        let body: serde_json::Value = serde_json::from_str(&wire.seen()[0].body).unwrap();
        assert_eq!(body["priority"], 5);
        let text = body["message"].as_str().unwrap();
        assert!(
            text.contains("9.9.9") && !text.contains("PowerShell"),
            "{text}"
        );
        // a second respawn inside half an hour pages no more
        run();
        assert_eq!(wire.seen().len(), 1);
        // and nothing else of the phone's is written for it
        assert!(!ctx.p.replies().exists() && !ctx.p.held().exists());
        assert!(!ctx.p.log_dir().join("alerts.log").exists());
    }

    /// The watcher lets go only for a successor that can start, looks again
    /// later, and says so once.
    #[test]
    fn a_hand_over_waits_for_a_successor_that_can_start() {
        let mut h = Handover::default();
        let t0 = Instant::now();
        let said = std::cell::RefCell::new(Vec::new());
        let say = |t: &str| said.borrow_mut().push(t.to_string());
        let not = || Err("no runnable chatqd".to_string());
        assert!(!h.due(false, t0, || panic!("not asked"), say));
        assert!(!h.due(true, t0, not, say));
        let soon = t0 + Duration::from_secs(1);
        assert!(!h.due(false, soon, || panic!("too soon"), say));
        assert!(!h.due(false, t0 + AGAIN, not, say));
        assert!(h.due(false, t0 + AGAIN + AGAIN, || Ok(()), say));
        assert_eq!(said.borrow().len(), 1);
    }

    #[test]
    fn a_preflight_that_did_not_answer_is_asked_three_times() {
        for (answer, asks) in [(NO_ANSWER, 3), ("exit Some(1), said ''", 1)] {
            let mut n = 0;
            let got = retried(|| {
                n += 1;
                Err(answer.to_string())
            });
            assert_eq!((got, n), (Err(answer.to_string()), asks));
        }
    }

    #[test]
    fn a_decision_that_is_not_the_fuse_pages_that_nothing_started() {
        let ctx = ctx("no-fuse-page");
        let wire = Fake::new();
        let pager = pager_over(&wire);
        let why = Err("no runnable chatqd at x".to_string());
        follow(&ctx, Some(&pager), "9.9.9", why, &mut |_| {
            panic!("no start")
        });
        assert_eq!(wire.seen().len(), 1);
        assert_eq!(down_why(&ctx).as_deref(), Some("no runnable chatqd at x"));
    }

    #[test]
    fn a_start_that_fails_strikes_says_so_and_pages_once() {
        let ctx = ctx("start-page");
        let wire = Fake::new();
        let pager = pager_over(&wire);
        let one = || {
            follow(
                &ctx,
                Some(&pager),
                "9.9.9",
                Ok("chatqd.exe".into()),
                &mut |bin| {
                    assert_eq!(bin, "chatqd.exe");
                    Err("no".to_string())
                },
            )
        };
        one();
        assert_eq!(down_why(&ctx).as_deref(), Some("chatqd did not start"));
        one();
        one();
        assert!(fuse_blown(&ctx.p, "9.9.9", Utc::now()), "three strikes");
        assert_eq!(wire.seen().len(), 1, "one page for three failures");
        assert!(!ctx.p.replies().exists() && !ctx.p.held().exists());
        assert!(!ctx.p.log_dir().join("alerts.log").exists());
    }

    #[test]
    fn a_start_that_works_pages_nothing() {
        let ctx = ctx("start-ok");
        let wire = Fake::new();
        let pager = pager_over(&wire);
        follow(
            &ctx,
            Some(&pager),
            "9.9.9",
            Ok("chatqd.exe".into()),
            &mut |_| Ok(()),
        );
        assert_eq!(wire.seen().len(), 0);
        assert_eq!(down_why(&ctx), None);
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
