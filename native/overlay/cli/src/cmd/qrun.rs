//! chatqrun: the watcher started or woken, a finished job queued again
//! (reset) or put first, the watcher stopped, and `-Foreground`
//! ([crate::cmd::watch]).

use crate::cmd::{qlist, queue::Ctx, watch};
use crate::out::{self, Colour};
use crate::req::{self, Request};
use crate::target::find_job;
use chatq_core::codexinfo::sandbox_sticks;
use chatq_core::jobs::{Updated, set_prop, state_in, update_job};
use chatq_core::json::{get, ieq, to_ps_string};
use chatq_core::requeue::{self, Judged, Known, Reset};
use chatq_core::runlaunch::convert_codex_sandbox;
use chatq_core::time::stamp_utc;
use chatq_core::{fsx, jobedit, launch, replystate};
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::respawn::{self, Respawn};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const FINISHED: [&str; 4] = ["failed", "needs-input", "done", "skipped"];

/// chatq's watcher start on a job it queued (a poke): whether one is up. Under
/// the test variable none is started.
pub(crate) fn ensure_watcher(c: &Ctx, ps: &str) -> bool {
    with_host(c, ps, |host| start_watcher(c, "poke", host))
}

/// `f` with what starting a watcher does here: under the test variable no
/// watcher is ever started, what would have been is written down.
fn with_host<R>(c: &Ctx, ps: &str, f: impl FnOnce(&Host) -> R) -> R {
    let real = || start_process(c, ps);
    let fake = || {
        let file = std::path::Path::new(&c.p.data).join("spawned.txt");
        let mut all = std::fs::read_to_string(&file).unwrap_or_default();
        all.push_str("watcher\n");
        std::fs::write(&file, all).is_ok()
    };
    let still = |_: Duration| {};
    let pause = |d| std::thread::sleep(d);
    let host = match req::test_root() {
        Some(_) => Host {
            launch: &fake,
            nap: &still,
        },
        None => Host {
            launch: &real,
            nap: &pause,
        },
    };
    f(&host)
}

pub fn run(r: &Request) -> i32 {
    let c = Ctx::new(r);
    if r.flag("Stop") {
        return stop(&c);
    }
    let mut code = 0;
    let reference = r.text("Ref");
    if !reference.is_empty() {
        let jobs = c.jobs();
        let Some(j) = find_job(&jobs, reference) else {
            out::error(&format!("  no job {reference}"));
            return 1;
        };
        match again(&c, j, r.text("Mode"), r.text("Sandbox"), r.flag("First")) {
            Again::Queued => {}
            Again::Moved => {
                c.write_board();
                return qlist::run(r);
            }
            Again::Refused => return 1,
        }
    }
    let now = r.flag("Now");
    if now && let Err(e) = launch::clear_fuse(&c.p) {
        out::error(&format!(
            "  the watcher's strikes could not be cleared: {}",
            e.kind()
        ));
    }
    if r.flag("Foreground") {
        if now {
            wake(&c, "now");
        }
        return watch::run(r);
    }
    // -Now travels as the watcher's one wake-up write: sent separately, the
    // poke that follows would overwrite it before the watcher read it
    let how = if now { "now" } else { "poke" };
    if c.jobs().iter().any(|j| state_in(j, &["queued"]))
        && !with_host(&c, r.text("Ps"), |host| start_watcher(&c, how, host))
    {
        out::error("  the watcher did not start - chatqrun -Foreground to see why");
        code = 1;
    }
    let listed = qlist::run(r);
    if code == 0 { listed } else { code }
}

/// What starting a watcher does to the machine.
struct Host<'a> {
    launch: &'a dyn Fn() -> bool,
    nap: &'a dyn Fn(Duration),
}

fn wake(c: &Ctx, what: &str) {
    // the data folder
    let _ = std::fs::create_dir_all(&c.p.data);
    if let Err(e) = fsx::write_ascii_line(&c.p.wake(), what) {
        out::error(&format!("  data/wake could not be written: {}", e.kind()));
    }
}

/// Whether a watcher is up, one started where none is.
fn start_watcher(c: &Ctx, how: &str, host: &Host) -> bool {
    if c.alive() {
        wake(c, how);
        // it may have been on its way out - checked the queue, found
        // nothing, not yet let go of the lock
        (host.nap)(Duration::from_millis(1500));
        if c.alive() {
            return true;
        }
    } else if how == "now" {
        wake(c, how);
    }
    if !(host.launch)() {
        return false;
    }
    for _ in 0..40 {
        (host.nap)(Duration::from_millis(250));
        if c.alive() {
            return true;
        }
    }
    // an empty queue ends it at once, so not seeing it is not always a failure
    c.alive()
}

/// The watcher process started, by the host's own launch; why one was not
/// started is in chatqd.log.
fn start_process(c: &Ctx, ps: &str) -> bool {
    let ps = if ps.is_empty() {
        respawn::installed_ps()
    } else {
        ps.to_string()
    };
    let mut env = ActEnv::new(c.p.clone(), c.fl, c.zone);
    env.respawn = Respawn::real(ps);
    let culture = c.culture().clone();
    env.respawn.culture = Arc::new(move || culture.clone());
    // the shell's pipes are not for the watcher to hold open
    #[cfg(windows)]
    crate::cmd::keep_handles();
    respawn::start_process(&env)
}

/// `-Stop`
fn stop(c: &Ctx) -> i32 {
    // listening for phone replies stops too, and before data/stop is
    // written: while the window is open every new shell starts a watcher
    let closed = close_reply_window(c);
    let unclosed = "data/replies.json could not be written, so a new shell may start one to listen for phone replies";
    if !c.alive() {
        if closed {
            out::say("  the watcher is not running", Colour::DarkGray);
            return 0;
        }
        out::error(&format!("  the watcher is not running - {unclosed}"));
        return 1;
    }
    if let Err(e) = fsx::save_text(&c.p.stop(), "stop") {
        out::error(&format!(
            "  the watcher was not told to stop: data/stop could not be written ({})",
            e.kind()
        ));
        return 1;
    }
    let running: Vec<String> = c
        .jobs()
        .iter()
        .filter(|j| state_in(j, &["running"]))
        .map(|j| to_ps_string(get(Some(j), "seq")))
        .filter(|s| !s.is_empty())
        .collect();
    out::say(
        &format!("  {}", stop_say(&running, c.slots())),
        Colour::DarkGray,
    );
    0
}

/// What `stop` says.
fn stop_say(running: &[String], slots: u32) -> String {
    if slots <= 1 || running.is_empty() {
        return "stopping - within a few seconds".into();
    }
    let names: Vec<String> = running.iter().map(|s| format!("#{s}")).collect();
    let each = if names.len() == 1 { "" } else { "each of " };
    format!(
        "stopping - {each}{} ends first, within a few seconds",
        names.join(" ")
    )
}

/// The reply window closed: false where it is still open.
fn close_reply_window(c: &Ctx) -> bool {
    if !c.p.replies().exists() {
        return true;
    }
    replystate::use_state(&c.p, 0.0, c.now, c.fl, c.zone, |s| {
        s.open_until = None;
        s.standing = false;
    })
    .is_ok()
}

/// What [again] came to.
#[derive(Debug, PartialEq)]
enum Again {
    Queued,
    /// put first, nothing else to do
    Moved,
    Refused,
}

/// The job of a number queued again, or moved to the front (`first`). `j` is
/// the job as it was listed: what is written is written over the file as it
/// is now, and only while that is still what was judged.
fn again(c: &Ctx, j: &Value, mode: &str, sandbox: &str, first: bool) -> Again {
    let text = |name: &str| to_ps_string(get(Some(j), name));
    let (id, seq, provider) = (text("id"), text("seq"), text("provider"));
    let codex = ieq(&provider, "codex");
    let file = c.p.queue_dir().join(format!("{id}.json"));
    let unsettled = || {
        out::error(&format!(
            "  #{seq} was left alone: it changed just now, or its file will not read - look at {}",
            file.display()
        ));
        Again::Refused
    };
    if codex && !mode.is_empty() {
        out::error(&format!(
            "  #{seq} is a Codex chat's - it runs in a sandbox: -Sandbox read-only, workspace-write or danger-full-access"
        ));
        return Again::Refused;
    }
    if !codex && !sandbox.is_empty() {
        let kind = if ieq(&provider, "antigravity") {
            "an Antigravity"
        } else if ieq(&provider, "copilotcli") {
            "a Copilot CLI"
        } else {
            "a Claude"
        };
        out::error(&format!(
            "  #{seq} is {kind} chat's - -Sandbox is for a Codex one; it takes -Mode"
        ));
        return Again::Refused;
    }
    if first && state_in(j, &["queued"]) {
        let moved = update_job(&c.p, &id, c.fl, |job| {
            if !state_in(job, &["queued"]) {
                return false;
            }
            set_prop(job, "first", json!(stamp_utc(c.now)));
            true
        });
        if !matches!(moved, Ok(Updated::Saved(_))) {
            return unsettled();
        }
        out::say(&format!("  #{seq} moved to the front"), Colour::Green);
        return Again::Moved;
    }
    let mode = if codex { sandbox } else { mode };
    let env = requeue::Env {
        p: &c.p,
        fl: c.fl,
        zone: c.zone,
        now: c.now,
    };
    let landed = match requeue::judge(&env, j, mode) {
        Judged::Landed(landed) => landed,
        Judged::Refused(why) => {
            out::error(&format!("  {why}"));
            return Again::Refused;
        }
        Judged::Step => return unsettled(),
    };
    let known = Known {
        job: j.clone(),
        landed,
    };
    match requeue::reset_job(&env, &id, mode, Some(&known)) {
        Ok(Reset::Queued(_)) => {}
        Ok(Reset::Refused(job)) => {
            out::error(&format!("  {}", requeue::refusal(&job)));
            return Again::Refused;
        }
        Ok(Reset::Step) | Err(_) => return unsettled(),
    }
    // a finished one put first is requeued there: stamped once it is queued,
    // so a refusal leaves the file as it was
    if first && state_in(j, &FINISHED) {
        let stamped = jobedit::set_first(&c.p, &id, c.fl, c.now);
        if !matches!(stamped, Ok(Updated::Saved(_))) {
            out::error(&format!(
                "  #{seq} could not be put first - chatqrun {seq} -First"
            ));
        }
    }
    let how = if landed {
        "as \"continue\" - the prompt already reached the chat"
    } else {
        "with its prompt"
    };
    out::say(&format!("  #{seq} queued again, {how}"), Colour::Green);
    if !sandbox.is_empty() {
        let chat = convert_codex_sandbox(&text("sandbox")).0;
        if sandbox_sticks(chat, sandbox) {
            out::say(
                &format!(
                    "     a sandbox picked sticks: the chat keeps {sandbox} after this run, not its {chat}, so later jobs for it run in {sandbox} too unless given -Sandbox"
                ),
                Colour::Yellow,
            );
        }
    }
    Again::Queued
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::queue::scratch::{self, Scratch};
    use crate::out::capture;
    use std::cell::{Cell, RefCell};

    fn said<T>(run: impl FnOnce() -> T) -> (T, String) {
        capture::start();
        let got = run();
        (got, capture::take())
    }

    fn ctx(s: &Scratch) -> Ctx {
        s.ctx(&s.request("chatqrun", json!({})))
    }

    fn listed(c: &Ctx, seq: &str) -> Value {
        find_job(&c.jobs(), seq).unwrap().clone()
    }

    fn file(s: &Scratch, id: &str) -> String {
        s.text(&format!("data/queue/{id}.json"))
    }

    #[test]
    fn a_failed_job_is_queued_again_with_its_prompt_and_the_new_mode() {
        let s = scratch::new("qrun-again");
        let id = s.job(1, "failed", json!({"noProgress": 3, "autoContinue": true}));
        let c = ctx(&s);
        let (got, text) = said(|| again(&c, &listed(&c, "1"), "plan", "", false));
        assert_eq!(got, Again::Queued, "{text}");
        assert!(text.contains("#1 queued again, with its prompt"), "{text}");
        let j = s.read(&id).unwrap();
        assert_eq!(j["state"], "queued");
        assert_eq!(j["mode"], "plan");
        assert_eq!(j["retryAs"], "full");
        assert_eq!(j["autoContinue"], false);
        assert_eq!(j["noProgress"], 0);
        assert!(j.get("first").is_none());
    }

    #[test]
    fn a_prompt_that_reached_its_chat_goes_as_continue_and_can_go_first() {
        let s = scratch::new("qrun-continue");
        let id = s.job(1, "needs-input", json!({}));
        let c = ctx(&s);
        let (_, text) = said(|| again(&c, &listed(&c, "1"), "", "", true));
        assert!(text.contains("as \"continue\""), "{text}");
        let j = s.read(&id).unwrap();
        assert_eq!(j["retryAs"], "continue");
        assert!(j["first"].is_string(), "{j}");
    }

    #[test]
    fn what_is_refused_leaves_the_file_as_it_was() {
        let cases: [(&str, Value, &str, &str, bool, &str); 6] = [
            (
                "running",
                json!({}),
                "",
                "",
                false,
                "is running - nothing to requeue",
            ),
            (
                "queued",
                json!({}),
                "",
                "",
                false,
                "is queued - nothing to requeue",
            ),
            (
                "failed",
                json!({"provider": "codex"}),
                "plan",
                "",
                true,
                "is a Codex chat's",
            ),
            (
                "failed",
                json!({}),
                "",
                "read-only",
                true,
                "is a Claude chat's",
            ),
            (
                "failed",
                json!({"provider": "copilotcli"}),
                "",
                "read-only",
                false,
                "is a Copilot CLI chat's",
            ),
            (
                "failed",
                json!({"provider": "antigravity"}),
                "auto",
                "",
                true,
                "takes -Mode default, plan or acceptEdits",
            ),
        ];
        for (i, (state, extra, mode, sandbox, first, want)) in cases.into_iter().enumerate() {
            let s = scratch::new(&format!("qrun-refused{i}"));
            let id = s.job(1, state, extra);
            let was = file(&s, &id);
            let c = ctx(&s);
            let (got, text) = said(|| again(&c, &listed(&c, "1"), mode, sandbox, first));
            assert_eq!(got, Again::Refused, "{want}: {text}");
            assert!(text.contains(want), "{want}: {text}");
            assert_eq!(file(&s, &id), was, "{want}");
        }
    }

    #[test]
    fn a_queued_job_put_first_is_only_stamped() {
        let s = scratch::new("qrun-first");
        let id = s.job(1, "queued", json!({}));
        let c = ctx(&s);
        let (got, text) = said(|| again(&c, &listed(&c, "1"), "", "", true));
        assert_eq!(got, Again::Moved, "{text}");
        let j = s.read(&id).unwrap();
        assert!(j["first"].is_string());
        assert_eq!(j["state"], "queued");
        assert_eq!(j["history"], json!([]));
    }

    #[test]
    fn a_job_that_changed_after_it_was_listed_is_left_alone() {
        for (was, now, first) in [
            ("queued", "running", true),
            ("failed", "running", false),
            ("failed", "queued", true),
        ] {
            let s = scratch::new(&format!("qrun-race-{was}-{now}"));
            let id = s.job(1, was, json!({}));
            let c = ctx(&s);
            let j = listed(&c, "1");
            // the watcher or another shell, between the list and the write
            s.job(1, now, json!({}));
            let held = file(&s, &id);
            let (got, text) = said(|| again(&c, &j, "", "", first));
            assert_eq!(got, Again::Refused, "{was} {now}: {text}");
            assert!(text.contains(&format!("{id}.json")), "{text}");
            assert_eq!(file(&s, &id), held, "{was} {now}");
        }
    }

    #[test]
    fn a_codex_job_requeued_wider_holds_the_new_sandbox() {
        let s = scratch::new("qrun-wider");
        let id = s.job(
            1,
            "failed",
            json!({"provider": "codex", "sandbox": "workspace-write"}),
        );
        let c = ctx(&s);
        let (got, text) = said(|| again(&c, &listed(&c, "1"), "", "danger-full-access", false));
        assert_eq!(got, Again::Queued, "{text}");
        let j = s.read(&id).unwrap();
        assert_eq!(j["state"], "queued");
        assert_eq!(j["mode"], "danger-full-access");
    }

    #[test]
    fn a_wider_sandbox_is_said_to_stick() {
        let s = scratch::new("qrun-stick");
        s.job(
            1,
            "failed",
            json!({"provider": "codex", "sandbox": "readOnly"}),
        );
        let c = ctx(&s);
        let (_, text) = said(|| again(&c, &listed(&c, "1"), "", "workspace-write", false));
        assert!(
            text.contains("keeps workspace-write after this run, not its read-only"),
            "{text}"
        );
    }

    fn hold(c: &Ctx) -> std::fs::File {
        fsx::try_lock(&c.p.lock()).expect("the watcher's lock")
    }

    #[test]
    fn a_running_watcher_is_woken_and_none_is_started_beside_it() {
        let s = scratch::new("qrun-wake");
        let c = ctx(&s);
        let held = hold(&c);
        let started = Cell::new(0);
        let launch = || {
            started.set(started.get() + 1);
            true
        };
        for how in ["poke", "now"] {
            let host = Host {
                launch: &launch,
                nap: &|_| {},
            };
            assert!(start_watcher(&c, how, &host));
            assert_eq!(s.text("data/wake").trim(), how);
        }
        assert_eq!(started.get(), 0);
        drop(held);
    }

    #[test]
    fn with_no_watcher_one_is_started_once_and_looked_for() {
        let s = scratch::new("qrun-start");
        let c = ctx(&s);
        let held = RefCell::new(None);
        let started = Cell::new(0);
        let launch = || {
            started.set(started.get() + 1);
            *held.borrow_mut() = Some(hold(&c));
            true
        };
        let host = Host {
            launch: &launch,
            nap: &|_| {},
        };
        assert!(start_watcher(&c, "poke", &host));
        assert_eq!(started.get(), 1);
        // a poke is for a watcher that is there
        assert!(!c.p.wake().exists());
        held.borrow_mut().take();
        let never = Host {
            launch: &|| false,
            nap: &|_| {},
        };
        assert!(!start_watcher(&c, "now", &never));
        assert_eq!(s.text("data/wake").trim(), "now");
    }

    #[test]
    fn stop_closes_the_reply_window_and_tells_a_running_watcher() {
        let s = scratch::new("qrun-stop");
        std::fs::write(
            s.root.join("data/replies.json"),
            r#"{"openUntil":"2099-01-01T00:00:00.0000000Z","standing":true}"#,
        )
        .unwrap();
        let c = ctx(&s);
        let (code, text) = said(|| stop(&c));
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("the watcher is not running"), "{text}");
        assert!(!c.p.stop().exists());
        let st: Value = serde_json::from_str(&s.text("data/replies.json")).unwrap();
        assert!(st["openUntil"].is_null() && st["standing"] != true, "{st}");
        let held = hold(&c);
        let (code, text) = said(|| stop(&c));
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("stopping - within a few seconds"), "{text}");
        assert!(s.text("data/stop").starts_with("stop"));
        drop(held);
    }

    #[test]
    fn a_stop_with_jobs_side_by_side_names_them() {
        let two = ["3".to_string(), "5".to_string()];
        assert_eq!(stop_say(&two, 1), "stopping - within a few seconds");
        assert_eq!(stop_say(&[], 2), "stopping - within a few seconds");
        assert_eq!(
            stop_say(&two[..1], 2),
            "stopping - #3 ends first, within a few seconds"
        );
        assert_eq!(
            stop_say(&two, 2),
            "stopping - each of #3 #5 ends first, within a few seconds"
        );
    }
}
