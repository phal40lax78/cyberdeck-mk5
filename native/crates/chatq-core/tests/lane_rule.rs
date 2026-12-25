//! The lane rule of runs that end side by side:
//! [runpost::finish] over the world of run-complete.json's
//! cases, with runs overlapping, each case's W given what an earlier run's
//! end left. None of it is PowerShell's: its watcher runs one at a time and
//! finds nothing to keep, so run-complete.json's rows (which hold a later
//! limit and a stepped outage, to show the table) are answered by worlds that
//! say runs do not overlap, and a test here shows the same rows answered the
//! old way beside the new.

#![cfg(windows)]

mod common;
#[path = "common/rcworld.rs"]
mod rcworld;

use chatq_core::journal::{self, Ended, Env};
use chatq_core::lane::Alert;
use chatq_core::runpost::{self, Post};
use chatq_core::state::{Blocked, WatchState};
use chatq_core::time::Flavour;
use common::load;
use rcworld::{MemFiles, PID, seeded, utc, world};
use serde_json::{Map, Value, json};
use std::path::Path;

const FIVE_HOUR_END: &str = "2026-10-15T05:00:00.0000000Z";
const LONGER_END: &str = "2026-10-15T06:00:00.0000000Z";

/// What a run's end left: its alerts, its W, the job as it ended, and what
/// it said to watcher.log.
struct End {
    alerts: Vec<Alert>,
    w: WatchState,
    job: Value,
    logs: Vec<String>,
    outage_page_read: bool,
}

fn base(name: &str) -> (Value, String) {
    let case = load("run-complete")
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name:?}"));
    let sep = case.expect(Flavour::Core)["timeSep"]
        .as_str()
        .unwrap()
        .to_string();
    (case.input, sep)
}

/// One run's end over `input`, in W `from` if given, runs overlapping or not.
fn finish(
    input: &Value,
    sep: &str,
    from: Option<&WatchState>,
    overlap: bool,
    journaled: bool,
) -> End {
    finish_with(input, sep, from, overlap, journaled.then(Map::new))
}

/// [finish], the journal's `world` given where it is walked.
fn finish_with(
    input: &Value,
    sep: &str,
    from: Option<&WatchState>,
    overlap: bool,
    journal_world: Option<Map<String, Value>>,
) -> End {
    let journaled = journal_world.is_some();
    // one folder per test: world() clears it, and the tests run in threads
    let test = std::thread::current()
        .name()
        .unwrap_or("main")
        .replace("::", "_");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/lane_rule")
        .join(test);
    let mut wd = world(
        &dir.join(if journaled { "j" } else { "p" }),
        Flavour::Core,
        input,
        sep,
    );
    wd.io.overlap = overlap;
    if let Some(w) = from {
        wd.w = w.clone();
    }
    let (post, w): (Post, WatchState) = if journaled {
        let mut live = from.cloned().unwrap_or_else(|| seeded(input.get("w")));
        let files = MemFiles::default();
        let env = Env {
            paths: &wd.io.paths.clone(),
            version: "1.3.31",
            pid: PID,
            files: &files,
            die_at: None,
        };
        let out = journal::post(
            &env,
            &mut wd.io,
            &mut live,
            wd.plan.clone(),
            wd.ran,
            journal_world.unwrap_or_default(),
        );
        match out.ended {
            Ended::Done(p) | Ended::Caught(p) => (p, live),
            Ended::Dropped(why) => panic!("the journal dropped the post-run: {why}"),
        }
    } else {
        let post = runpost::finish(&mut wd.io, &mut wd.w, &wd.plan, &wd.ran);
        (post, wd.w.clone())
    };
    assert!(post.caught.is_none(), "{:?}", post.caught);
    let calls: Vec<String> = wd.io.calls.iter().map(|c| c["call"].to_string()).collect();
    let logs = wd
        .io
        .calls
        .iter()
        .filter(|c| c["call"] == "Write-ChatqWatchLog")
        .map(|c| c["text"].as_str().unwrap().to_string())
        .collect();
    End {
        alerts: post.alerts,
        w,
        job: wd.io.ended.clone().expect("the run's end was written"),
        logs,
        outage_page_read: calls.iter().any(|c| c.contains("Get-ChatqClaudeStatus")),
    }
}

fn block_of<'a>(w: &'a WatchState, lane: &str) -> &'a Blocked {
    &(w.blocked.iter())
        .find(|(k, _)| k == lane)
        .unwrap_or_else(|| panic!("no block of {lane}"))
        .1
}

fn history_why(job: &Value) -> String {
    job["history"].as_array().unwrap().last().unwrap()["why"]
        .as_str()
        .unwrap()
        .to_string()
}

/// A limited run (run-complete.json's 58, a reset in 2 hours) whose lane holds
/// `held`, in W of the case, or none.
fn limited(held: Option<&str>, resets: &str, landed: bool) -> (Value, String) {
    let (mut i, sep) = base("limited: the lane held a later limit, now this one");
    i["out"]["resetsAt"] = json!(resets);
    i["ans"]["landed"] = json!(landed);
    match held {
        Some(until) => i["w"]["blocked"][0]["v"]["Until"] = json!(until),
        None => i["w"]["blocked"] = json!([]),
    }
    (i, sep)
}

#[test]
fn a_run_with_a_shorter_limit_keeps_the_block_another_run_found() {
    let (i, sep) = limited(Some(LONGER_END), FIVE_HOUR_END, true);
    let end = finish(&i, &sep, None, true, false);
    let held = block_of(&end.w, "claude");
    assert_eq!(held.until, utc(LONGER_END), "the longer limit stands");
    assert_eq!(held.kind, json!("five_hour"));
    assert_eq!(held.source, json!("probe"), "its source, not the run's");
    assert!(held.at.is_some_and(|at| at < utc(FIVE_HOUR_END)));
    assert_eq!(end.logs.len(), 2);
    assert!(
        end.logs[0].starts_with("claude keeps its block until "),
        "{:?}",
        end.logs
    );
    assert!(end.logs[0].contains("a run's limit would end at"));
    assert!(end.logs[1].starts_with("#7 limited until"));
    // the job and its alert say when the lane lets it go, not the run's own
    let (j, _) = limited(None, LONGER_END, true);
    let longer = finish(&j, &sep, None, true, false);
    assert_eq!(history_why(&end.job), history_why(&longer.job));
    assert_eq!(end.alerts.len(), 1);
    assert_eq!(end.alerts[0].text, longer.alerts[0].text);
    assert_eq!(end.job["state"], "queued");
}

#[test]
fn the_same_run_without_the_rule_replaces_the_block_as_powershell_does() {
    let (i, sep) = limited(Some(LONGER_END), FIVE_HOUR_END, true);
    let end = finish(&i, &sep, None, false, false);
    let b = block_of(&end.w, "claude");
    assert_eq!(b.until, utc(FIVE_HOUR_END));
    assert_eq!(b.source, json!("run"));
    assert_eq!(end.logs.len(), 1);
}

#[test]
fn a_longer_limit_replaces_what_the_lane_holds() {
    let (i, sep) = limited(Some(FIVE_HOUR_END), LONGER_END, true);
    let end = finish(&i, &sep, None, true, false);
    let b = block_of(&end.w, "claude");
    assert_eq!(b.until, utc(LONGER_END));
    assert_eq!(b.source, json!("run"));
    assert_eq!(end.logs.len(), 1);
    // a block that has passed holds nothing
    let (i, sep) = limited(Some("2026-10-15T02:00:00.0000000Z"), FIVE_HOUR_END, true);
    let end = finish(&i, &sep, None, true, false);
    assert_eq!(block_of(&end.w, "claude").until, utc(FIVE_HOUR_END));
}

/// A limit of the same end is the same fact: the block's `kind`, `source`
/// and `at` are what the first run found, not rewritten by the second.
#[test]
fn a_limit_of_the_same_end_leaves_the_block_as_it_was() {
    let (i, sep) = limited(Some(FIVE_HOUR_END), FIVE_HOUR_END, true);
    let end = finish(&i, &sep, None, true, false);
    let held = block_of(&end.w, "claude");
    assert_eq!(held.until, utc(FIVE_HOUR_END));
    assert_eq!(held.source, json!("probe"));
    assert!(held.at.is_some_and(|at| at < utc(FIVE_HOUR_END)));
    assert_eq!(end.logs.len(), 2, "{:?}", end.logs);
    assert!(end.logs[0].starts_with("claude keeps its block until "));
}

#[test]
fn the_rule_holds_through_the_journal() {
    let (i, sep) = limited(Some(LONGER_END), FIVE_HOUR_END, true);
    let plain = finish(&i, &sep, None, true, false);
    let walked = finish(&i, &sep, None, true, true);
    assert_eq!(walked.w.to_w(), plain.w.to_w());
    assert_eq!(walked.logs, plain.logs);
    assert_eq!(block_of(&walked.w, "claude").until, utc(LONGER_END));
}

/// A walk resumed by a chatqd whose switch reads off (`parallel` changed
/// between its starts) takes the calls the journal's walk took: the journal
/// holds the switch, and the inner Io's is not asked.
#[test]
fn the_journal_holds_the_switch_a_resume_walks_by() {
    let (i, sep) = limited(Some(LONGER_END), FIVE_HOUR_END, true);
    let kept = finish(&i, &sep, None, true, true);
    // the journal said overlap, the Io now says not
    let world = Map::from_iter([("overlap".to_string(), json!(true))]);
    let resumed = finish_with(&i, &sep, None, false, Some(world));
    assert_eq!(resumed.logs, kept.logs);
    assert_eq!(resumed.w.to_w(), kept.w.to_w());
    assert_eq!(block_of(&resumed.w, "claude").until, utc(LONGER_END));
    // and one that never said it, as an older chatqd's, is walked the old way
    let off = finish_with(&i, &sep, None, false, Some(Map::new()));
    assert_eq!(block_of(&off.w, "claude").until, utc(FIVE_HOUR_END));
}

/// A limited run blocks its own lane and no other: the block another lane
/// holds is not touched, nor merged with.
#[test]
fn a_limited_run_blocks_its_lane_and_leaves_the_other_alone() {
    let (mut i, sep) = limited(None, FIVE_HOUR_END, true);
    i["w"]["blocked"] = json!([{"k": "codex", "v": {
        "Until": LONGER_END, "Type": "weekly", "Source": "probe",
        "At": "2026-10-15T02:50:00.0000000Z"}}]);
    let end = finish(&i, &sep, None, true, false);
    assert_eq!(end.w.blocked.len(), 2);
    let mine = block_of(&end.w, "claude");
    assert_eq!(mine.until, utc(FIVE_HOUR_END));
    assert_eq!(mine.source, json!("run"));
    let other = block_of(&end.w, "codex");
    assert_eq!(other.until, utc(LONGER_END));
    assert_eq!(other.source, json!("probe"));
    assert_eq!(end.logs.len(), 1, "{:?}", end.logs);
}

/// Two limited runs end in one look: the later reset stays whichever ended
/// first, each run alerts when its prompt landed, and the other lane is not
/// blocked.
#[test]
fn two_limited_runs_in_one_look_keep_the_later_reset_and_alert_each_only_if_landed() {
    for (first, second) in [(LONGER_END, FIVE_HOUR_END), (FIVE_HOUR_END, LONGER_END)] {
        for (landed_a, landed_b) in [(true, true), (true, false), (false, true), (false, false)] {
            let (a, sep) = limited(None, first, landed_a);
            let a = finish(&a, &sep, None, true, false);
            let (b, _) = limited(None, second, landed_b);
            let b = finish(&b, &sep, Some(&a.w), true, false);
            let held = block_of(&b.w, "claude");
            assert_eq!(held.until, utc(LONGER_END), "{first} then {second}");
            assert_eq!(b.w.blocked.len(), 1, "no other lane is blocked");
            assert_eq!(a.alerts.len(), usize::from(landed_a));
            assert_eq!(b.alerts.len(), usize::from(landed_b));
            let nulled = |w: &WatchState| w.last_allowed.date("claude").is_none();
            assert!(nulled(&a.w) && nulled(&b.w));
        }
    }
}

/// No reset of its own: the run's end reads the lane's files and the lane's
/// own block, and a longer block is not cut by it either.
#[test]
fn a_limit_with_no_reset_does_not_shorten_what_the_lane_holds() {
    let (mut i, sep) = limited(Some(LONGER_END), FIVE_HOUR_END, true);
    i["out"]["resetsAt"] = Value::Null;
    i["ans"]["lastTurn"] = Value::Null;
    i["ans"]["block"] = json!({"until": FIVE_HOUR_END});
    i["out"]["limitType"] = json!("seven_day");
    let end = finish(&i, &sep, None, true, false);
    let held = block_of(&end.w, "claude");
    assert_eq!(held.until, utc(LONGER_END));
    // force_block answered the held end: the block is not rewritten with
    // this run's kind and at
    assert_eq!(held.source, json!("probe"));
    assert_eq!(held.kind, json!("five_hour"));
}

/// The same run with no reset, the lane holding a block of the end the
/// page also gives: the held block keeps its source.
#[test]
fn a_limit_with_no_reset_and_the_same_end_keeps_the_held_source() {
    let (mut i, sep) = limited(Some(FIVE_HOUR_END), FIVE_HOUR_END, true);
    i["out"]["resetsAt"] = Value::Null;
    i["ans"]["lastTurn"] = Value::Null;
    i["ans"]["block"] = Value::Null;
    i["out"]["limitType"] = json!("seven_day");
    let end = finish(&i, &sep, None, true, false);
    let held = block_of(&end.w, "claude");
    assert_eq!(held.until, utc(FIVE_HOUR_END));
    assert_eq!(held.source, json!("probe"));
    assert_eq!(held.kind, json!("five_hour"));
}

fn overloaded() -> (Value, String) {
    let (mut i, sep) = base("overloaded: Claude, the page says major outage");
    i["w"] = json!({"blocked": [], "outage": [], "lastAllowed": [], "probeFails": [],
                    "scannedAt": [], "authAlerted": []});
    (i, sep)
}

#[test]
fn two_overloaded_runs_step_the_backoff_once() {
    let (i, sep) = overloaded();
    let a = finish(&i, &sep, None, true, false);
    let o = &a.w.outage[0].1;
    assert_eq!((o.attempts, a.alerts.len()), (1, 1));
    assert!(a.outage_page_read);
    let (next, probe) = (o.next_check, o.last_probe);

    // the second run began before the outage's last probe: the same fact
    let b = finish(&i, &sep, Some(&a.w), true, false);
    let o = &b.w.outage[0].1;
    assert_eq!((o.attempts, o.next_check, o.last_probe), (1, next, probe));
    assert!(b.alerts.is_empty(), "no second alert, no reminder");
    assert!(!b.outage_page_read, "no page read for it");
    assert_eq!(b.logs.len(), 1, "{:?}", b.logs);
    assert!(b.logs[0].contains("already in an outage"), "{:?}", b.logs);
    assert_eq!(b.job["state"], "queued");

    // without the rule it is stepped twice, as a sequential run would if two ended so
    let c = finish(&i, &sep, Some(&a.w), false, false);
    assert_eq!(c.w.outage[0].1.attempts, 2);
}

#[test]
fn a_run_that_began_after_the_outages_last_probe_steps_it() {
    let (i, sep) = overloaded();
    let a = finish(&i, &sep, None, true, false);
    let mut w = a.w.clone();
    // the last probe was before this run began (02:55)
    w.outage[0].1.last_probe = utc("2026-10-15T02:50:00.0000000Z");
    let b = finish(&i, &sep, Some(&w), true, false);
    let o = &b.w.outage[0].1;
    assert_eq!(o.attempts, 2);
    assert_eq!(o.last_probe, utc("2026-10-15T03:00:00.0000000Z"));
    assert!(b.alerts.is_empty(), "alerted once already");
}

#[test]
fn a_login_failure_over_a_later_limit_keeps_it_and_still_sends_its_one_alert() {
    let (mut i, sep) = base("auth: a limit the lane held is replaced");
    i["w"]["blocked"][0]["v"]["Until"] = json!(LONGER_END);
    let a = finish(&i, &sep, None, true, false);
    let held = block_of(&a.w, "claude");
    assert_eq!(held.until, utc(LONGER_END));
    assert_eq!(held.kind, json!("five_hour"));
    assert_eq!(held.source, json!("probe"));
    assert_eq!(a.w.auth_alerted, ["claude"], "set_auth still ran");
    assert_eq!(a.alerts.len(), 1);
    assert_eq!(a.alerts[0].event, "failed");
    assert!(a.w.last_allowed.date("claude").is_none());
    assert!(a.logs.iter().any(|l| l.contains("keeps its block until")));
    assert_eq!(a.job["state"], "queued");

    // a second login failure: the block still stands, and no second alert
    let b = finish(&i, &sep, Some(&a.w), true, false);
    assert_eq!(block_of(&b.w, "claude").until, utc(LONGER_END));
    assert!(b.alerts.is_empty());

    // a limit that ends sooner than the login wait is replaced by it
    let (mut j, sep) = base("auth: a limit the lane held is replaced");
    j["w"]["blocked"][0]["v"]["Until"] = json!("2026-10-15T03:10:00.0000000Z");
    let c = finish(&j, &sep, None, true, false);
    assert_eq!(block_of(&c.w, "claude").kind, json!("login needed"));

    // and PowerShell's world replaces the longer one
    let d = finish(&i, &sep, None, false, false);
    assert_eq!(block_of(&d.w, "claude").kind, json!("login needed"));
}

#[test]
fn the_vectors_rows_this_rule_would_change_are_the_ones_it_is_off_for() {
    // 58: a later limit held; 95: an outage stepped since the run began;
    // 134: a longer limit held under a login failure. run-complete.json keeps
    // them as PowerShell answers them, which only a world where runs do not
    // overlap can.
    for (name, held) in [
        ("limited: the lane held a later limit, now this one", true),
        ("overloaded: the outage was entered, no second alert", false),
        ("auth: a limit the lane held is replaced", true),
    ] {
        let (i, sep) = base(name);
        let (on, off) = (
            finish(&i, &sep, None, true, false),
            finish(&i, &sep, None, false, false),
        );
        assert_ne!(on.w.to_w(), off.w.to_w(), "{name}");
        assert_eq!(held, on.logs.iter().any(|l| l.contains("keeps its block")));
    }
}
