//! The loop with runs side by side:
//! [looping::run] on the [Fake] host, whose runs end after the seconds each
//! is given and whose clock moves only as the look's turns move it. What the
//! look did to a run is in the fake's `notes` ("start #1", "turn 5",
//! "permit #1", "finish #1", ...), apart from the trail the vectors compare;
//! the steps and the records of the idle pass are in the trail as ever. The
//! limited post-run's block is written by the fake's finish; the merge of
//! two limited runs ending in one look needs a real post-run, which this
//! fake host does not make: it is chatq-core's tests/lane_rule.rs.

use super::*;
use crate::seams::Seams;
use crate::watch::{Args, Ctx};
use chatq_core::culture::Culture;
use chatq_core::paths::Paths;

use crate::cli::run::CHECK;

/// A queued Claude job for chat `sid`, the folder shared by every job.
fn chat(n: i64, sid: &str) -> Value {
    json!({"id": format!("j{n}"), "seq": n, "state": "queued", "title": format!("chat {n}"),
           "provider": "claude", "sessionId": sid, "cwd": "C:/repo", "kind": "new"})
}

/// The jobs on a fake with N slots, and how long the runs of each job last.
/// `passes` are the idle passes, in seconds from the start.
fn world(jobs: Vec<Value>, slots: u32, lasts: &[(&str, i64)], passes: &[i64]) -> Fake {
    let input = json!({
        "start": "2026-10-15T09:00:00.0000000Z", "utcOffsetMinutes": 0,
        "passes": passes, "jobs": jobs,
    });
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    h.slots = slots;
    h.lasts = lasts.iter().map(|(i, s)| ((*i).to_string(), *s)).collect();
    h
}

fn go(h: &mut Fake) -> Exit {
    run(h, &mut WatchState::default())
}

/// The runs started, in order.
fn runs(h: &Fake) -> Vec<&str> {
    let run = |s: &&str| s.starts_with("run #");
    h.trail.iter().map(String::as_str).filter(run).collect()
}

/// Where a note is, the first time.
fn at(h: &Fake, note: &str) -> usize {
    let found = h.notes.iter().position(|n| n == note);
    found.unwrap_or_else(|| panic!("no {note:?} in {:?}", h.notes))
}

/// The notes that begin with `prefix`.
fn notes<'a>(h: &'a Fake, prefix: &str) -> Vec<&'a str> {
    let mine = |n: &&str| n.starts_with(prefix);
    h.notes.iter().map(String::as_str).filter(mine).collect()
}

fn at_secs(h: &Fake, s: i64) -> Instant {
    h.start + TimeDelta::seconds(s)
}

#[test]
fn slots_fill_in_queue_order_one_a_turn_each_its_own_pass() {
    let jobs = (1..=3).map(|n| chat(n, &format!("s-{n}"))).collect();
    let lasts = [("j1", 60), ("j2", 60), ("j3", 60)];
    let mut h = world(jobs, 3, &lasts, &[0]);
    assert!(matches!(go(&mut h), Exit::Stopped));

    assert_eq!(runs(&h), ["run #1", "run #2", "run #3"], "{:?}", h.trail);
    // one fill a turn: a turn between any two starts
    for (a, b) in [("start #1", "start #2"), ("start #2", "start #3")] {
        let between = &h.notes[at(&h, a)..at(&h, b)];
        assert!(between.iter().any(|n| n.starts_with("turn")), "{between:?}");
    }
    // each its own pass, and the idle pass's pick is not counted twice: three
    // passes, a run in each
    let fired: Vec<Vec<&str>> = (h.passes.iter())
        .map(|(_, f)| {
            let run = |s: &&str| s.starts_with("run #");
            f.iter().map(String::as_str).filter(run).collect()
        })
        .collect();
    assert_eq!(
        fired,
        [["run #1"], ["run #2"], ["run #3"]],
        "{:?}",
        h.passes
    );
    // the keep-awake: once, before the first start, and none from the look
    let awake: Vec<&str> = (h.trail.iter())
        .map(String::as_str)
        .filter(|s| s.starts_with("awake"))
        .collect();
    assert_eq!(awake, ["awake on"]);
    assert_eq!(
        h.notes.iter().filter(|n| n.starts_with("finish")).count(),
        3
    );
}

/// The last finish goes back to the idle pass, which picks the next job: at
/// N = 1 because no slot was free, and at N = 2 because the next job is a
/// chat the run had, which the look passed over with no `deferUntil`.
#[test]
fn no_pick_follows_the_last_finish_and_a_same_chat_job_waits_for_it() {
    for n in [1, 2] {
        let jobs = vec![chat(1, "S-A"), chat(2, "s-a")];
        let mut h = world(jobs, n, &[("j1", 30)], &[0, 100]);
        assert!(matches!(go(&mut h), Exit::Stopped));

        assert_eq!(runs(&h), ["run #1", "run #2"], "N={n}: {:?}", h.trail);
        // the second is the idle pass's, at its own time: no fill beside a
        // cell, and none after the finish
        let of = |s: &str| {
            h.passes
                .iter()
                .find(|(_, f)| f.iter().any(|r| r.as_str() == s))
        };
        assert_eq!(of("run #2").expect("a pass").0, 100, "N={n}");
        assert!(at(&h, "start #2") > at(&h, "finish #1"), "N={n}");
        // the skip is before the gate, so it asked for the first alone
        assert_eq!(h.confirmed, ["1", "2"], "N={n}");
        // and it left the job as it was
        let (j2, _) = &h.jobs[1];
        assert!(j2.get("deferUntil").is_none(), "N={n}: {j2}");
        assert_eq!(j2["state"], "queued");
    }
}

#[test]
fn the_wait_at_full_slots_is_check() {
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2")];
    let mut h = world(jobs, 2, &[("j1", 60), ("j2", 60)], &[0]);
    go(&mut h);
    // a turn that fills, then twelve checks to the end at 60 s, none spinning;
    // the rest (the drain, the turns that finish) wait for nothing
    assert_eq!(h.waits[0], Duration::ZERO);
    assert_eq!(h.waits[1..13], [CHECK; 12]);
    assert!(h.waits[13..].iter().all(|w| w.is_zero()), "{:?}", h.waits);
}

#[test]
fn a_lane_a_run_found_stopped_takes_no_fill_but_another_lane_does() {
    let codex = json!({"id": "j3", "seq": 3, "state": "queued", "title": "chat 3",
                       "provider": "codex", "sessionId": "s-3", "cwd": "C:/repo"});
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2"), codex];
    let mut h = world(jobs, 2, &[("j1", 100), ("j3", 200), ("j2", 10)], &[0]);
    h.limited.insert("1".into());
    go(&mut h);

    // job 2 is Claude's, the lane run 1 found limited: it waits for run 1
    assert_eq!(runs(&h), ["run #1", "run #3", "run #2"], "{:?}", h.trail);
    assert!(at(&h, "start #2") > at(&h, "finish #1"));
    let (j2, _) = &h.jobs[1];
    assert!(j2.get("deferUntil").is_none(), "{j2}");
}

/// A limited post-run's write is in W before the next pick, and
/// the pick reads W: the lane's next job is passed over, the other lane's is
/// not. Here the fake's finish writes the block (the post-run's own write,
/// and what a second run's end may and may not do to it, is chatq-core's
/// tests/lane_rule.rs).
#[test]
fn a_limited_post_run_blocks_the_next_pick_in_its_lane_not_the_other() {
    let codex = |n: i64| {
        json!({"id": format!("j{n}"), "seq": n, "state": "queued", "title": format!("chat {n}"),
               "provider": "codex", "sessionId": format!("s-{n}"), "cwd": "C:/repo"})
    };
    for n in [1, 2] {
        let jobs = vec![chat(1, "s-1"), codex(2), chat(3, "s-3"), codex(4)];
        let lasts = [("j1", 30), ("j2", 200), ("j4", 10)];
        let mut h = world(jobs, n, &lasts, &[0, 100, 400]);
        h.blocks.push(("1".into(), TimeDelta::hours(1)));
        assert!(matches!(go(&mut h), Exit::Stopped));

        // Claude's job 3 is passed over before the gate, whichever pass
        // walks it, and Codex's job 4 takes the slot that is free
        assert_eq!(
            runs(&h),
            ["run #1", "run #2", "run #4"],
            "N={n}: {:?}",
            h.trail
        );
        assert!(
            !h.confirmed.iter().any(|s| s == "3"),
            "N={n}: {:?}",
            h.confirmed
        );
        assert!(at(&h, "start #4") > at(&h, "finish #1"), "N={n}");
        let (j3, ran) = &h.jobs[2];
        assert!(!ran && j3["state"] == "queued", "N={n}: {j3}");
    }
}

/// A continue and a prompt of two chats, in one folder, go together.
#[test]
fn a_prompt_goes_beside_a_continue_in_one_folder() {
    let mut cont = chat(1, "s-1");
    cont["kind"] = json!("continue");
    let jobs = vec![cont, chat(2, "s-2")];
    let mut h = world(jobs, 2, &[("j1", 60), ("j2", 60)], &[0]);
    go(&mut h);
    assert_eq!(runs(&h), ["run #1", "run #2"]);
    assert!(at(&h, "start #2") < at(&h, "finish #1"));
}

/// `-First` is the front of the queue: of the jobs that wait, the next free
/// slot is its, and no run is stopped for it.
#[test]
fn first_takes_the_next_free_slot_and_stops_no_run() {
    let at20 = "2026-10-15T09:00:20.0000000Z";
    let late = |n, sid: &str| {
        let mut j = chat(n, sid);
        j["notBefore"] = json!(at20);
        j
    };
    let mut first = late(3, "s-3");
    first["first"] = json!("2026-10-15T08:00:00.0000000Z");
    let jobs = vec![chat(1, "s-1"), late(2, "s-2"), first];
    let jobs = jobs::order_jobs(jobs, Flavour::Desktop, Zone::Local);
    let lasts = [("j1", 100), ("j2", 100), ("j3", 100)];
    let mut h = world(jobs, 2, &lasts, &[0]);
    go(&mut h);

    assert_eq!(runs(&h), ["run #1", "run #3", "run #2"], "{:?}", h.trail);
    assert!(
        at(&h, "start #3") < at(&h, "finish #1"),
        "no run was stopped"
    );
    assert!(at(&h, "start #2") > at(&h, "finish #1"));
}

/// A finish and a pick are two turns: the pick a finish makes room for is at
/// the next turn.
#[test]
fn a_pick_after_a_finish_comes_at_the_next_turn() {
    let jobs = (1..=3).map(|n| chat(n, &format!("s-{n}"))).collect();
    let mut h = world(jobs, 2, &[("j1", 10), ("j2", 100), ("j3", 10)], &[0]);
    go(&mut h);
    let finish = at(&h, "finish #1");
    assert!(h.notes[finish + 1].starts_with("turn"), "{:?}", h.notes);
    assert_eq!(h.notes[finish + 2], "start #3", "{:?}", h.notes);
}

/// Three runs that end in one look finish in three turns, one each, and the
/// turn that finishes waits for nothing.
#[test]
fn three_runs_ending_in_one_look_finish_in_three_turns() {
    let jobs: Vec<Value> = (1..=3).map(|n| chat(n, &format!("s-{n}"))).collect();
    let lasts = [("j1", 60), ("j2", 60), ("j3", 60)];
    for secs in [0, 7] {
        let mut h = world(jobs.clone(), 3, &lasts, &[0]);
        h.finish_secs = secs;
        go(&mut h);

        let from = at(&h, "finish #1");
        let after: Vec<&str> = h.notes[from..].iter().map(String::as_str).collect();
        let finishes: Vec<&&str> = after.iter().filter(|n| n.starts_with("finish")).collect();
        assert_eq!(finishes, [&"finish #1", &"finish #2", &"finish #3"]);
        // the wait is 0 while one waits to finish, and a turn is between
        let waits = &h.waits[h.waits.len() - 2..];
        assert_eq!(waits, [Duration::ZERO; 2], "{secs} s");
        for pair in ["finish #1", "finish #2"] {
            assert!(after[after.iter().position(|n| *n == pair).unwrap() + 1].starts_with("turn"));
        }
        // a look comes between them once CHECK has passed, but there is no
        // one to look at: a run whose stream has ended is judged by its
        // finish alone
        assert_eq!(
            after,
            ["finish #1", "turn 0", "finish #2", "turn 0", "finish #3"],
            "{secs} s"
        );
    }
}

/// A stop, a cancel or the deadline that comes after a run's stream ended
/// does not fail it: not at N = 1, where the run loop leaves at the end with no
/// look, nor beside a run whose finish holds the loop.
#[test]
fn a_run_that_has_ended_is_not_looked_at_or_stopped() {
    // N = 1: lines at 1 to 4 s keep the look off, `data/stop` comes at 5 s,
    // and the end at 6 s finds 6 s since the last look
    let mut h = world(vec![chat(1, "s-1")], 1, &[("j1", 6)], &[0, 100]);
    for s in 1..=4 {
        h.queue.push((at_secs(&h, s), Ev::Line(1, line("x"))));
    }
    h.queue.sort_by_key(|(t, _)| *t);
    h.stop_at = Some(at_secs(&h, 5));
    go(&mut h);
    assert!(notes(&h, "permit").is_empty(), "{:?}", h.notes);
    assert!(notes(&h, "by_stop").is_empty(), "{:?}", h.notes);

    // N = 2: both end together, the first one's finish takes 7 s, and the
    // stop comes in that time
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2")];
    let mut h = world(jobs, 2, &[("j1", 6), ("j2", 6)], &[0, 100]);
    h.finish_secs = 7;
    h.stop_at = Some(at_secs(&h, 8));
    go(&mut h);
    let after = &h.notes[at(&h, "finish #1")..];
    assert!(after.iter().all(|n| !n.starts_with("permit")), "{after:?}");
    assert!(after.iter().all(|n| !n.starts_with("by_stop")), "{after:?}");
}

/// N lowered with runs going starts nothing new until the runs are below it.
#[test]
fn a_lowered_n_starts_nothing_new() {
    let mut j3 = chat(3, "s-3");
    j3["notBefore"] = json!("2026-10-15T09:00:30.0000000Z");
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2"), j3];
    let mut h = world(jobs, 3, &[("j1", 100), ("j2", 150), ("j3", 10)], &[0, 300]);
    h.lower = Some((at_secs(&h, 20), 1));
    go(&mut h);

    // job 3 was due at 30, beside two runs, and N was 1 by then; one run was
    // still going at 100, so it started with neither
    assert_eq!(runs(&h), ["run #1", "run #2", "run #3"], "{:?}", h.trail);
    assert!(at(&h, "start #3") > at(&h, "finish #2"), "{:?}", h.notes);
    let pass = h
        .passes
        .iter()
        .find(|(_, f)| f.iter().any(|r| r == "run #3"));
    assert_eq!(pass.expect("a pass").0, 300);
}

/// A `Failed` verdict beside a run fails the job and leaves the run going.
#[test]
fn a_failed_verdict_beside_a_run_fails_its_job_and_leaves_the_run() {
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2")];
    let mut h = world(jobs, 2, &[("j1", 100)], &[0]);
    let allowed = Gate::Allowed { was: None };
    h.verdicts = vec![
        ("1".into(), allowed),
        ("2".into(), Gate::Failed("no".into())),
    ];
    h.failed_as = Some(Written::Saved(chat(2, "s-2")));
    h.closes = true;
    go(&mut h);

    assert!(
        h.trail.contains(&"fail j2: no".to_string()),
        "{:?}",
        h.trail
    );
    assert_eq!(runs(&h), ["run #1"]);
    // run 1 was no part of it: it went on to its own end, alone
    assert!(h.cells.is_empty());
    assert_eq!(notes(&h, "finish"), ["finish #1"]);
}

/// 8.2: the shared poll's alerts carry the one run's `#<seq>`, and none beside
/// a second.
#[test]
fn the_shared_polls_alert_job_is_the_runs_at_one_and_none_at_two() {
    let mut j2 = chat(2, "s-2");
    j2["notBefore"] = json!("2026-10-15T09:00:45.0000000Z");
    let jobs = vec![chat(1, "s-1"), j2];
    let mut h = world(jobs, 2, &[("j1", 100), ("j2", 100)], &[0]);
    h.open = vec![1];
    go(&mut h);
    let tags: Vec<&str> = notes(&h, "poll")
        .iter()
        .map(|p| p.rsplit(' ').next().unwrap())
        .collect();
    assert_eq!(tags.first(), Some(&"#1"), "{tags:?}");
    assert!(tags.contains(&"-"), "{tags:?}");
    assert_eq!(tags.last(), Some(&"#2"), "{tags:?}");

    // at N = 1 it is the run's, as in a sequential run
    let mut h = world(vec![chat(1, "s-1")], 1, &[("j1", 100)], &[0]);
    h.open = vec![1];
    go(&mut h);
    let polls = notes(&h, "poll");
    assert!(polls.len() >= 3, "{polls:?}");
    assert!(polls.iter().all(|p| p.ends_with(" #1")), "{polls:?}");
}

/// Two runs that ask a permit are polled for at 5 s, and each is looked at
/// at every look.
#[test]
fn two_runs_asking_a_permit_are_each_looked_at_and_polled_at_five_seconds() {
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2")];
    let mut h = world(jobs, 2, &[("j1", 60), ("j2", 60)], &[0]);
    h.open = vec![1];
    h.asking = ["1", "2"].map(String::from).into();
    go(&mut h);
    let polls = notes(&h, "poll");
    assert!(polls.len() > 6, "{polls:?}");
    assert!(polls.iter().all(|p| *p == "poll 5 -"), "{polls:?}");
    assert_eq!(notes(&h, "permit #1").len(), notes(&h, "permit #2").len());
    assert!(notes(&h, "permit #1").len() >= 10);
}

fn line(text: &str) -> Line {
    Line {
        text: text.into(),
        end: text.len() as u64 + 1,
    }
}

/// At N >= 2 the events queued behind a hold are taken before the look
/// judges the permit gate; at N = 1 there is no drain, and the look comes
/// between two lines.
#[test]
fn the_look_is_after_the_drain_at_two_and_between_lines_at_one() {
    let lines = |h: &mut Fake, keys: &[RunKey]| {
        for k in keys {
            h.queue.push((at_secs(h, 10), Ev::Line(*k, line("x"))));
        }
        h.queue.sort_by_key(|(t, _)| *t);
    };
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2")];
    let mut h = world(jobs, 2, &[("j1", 100), ("j2", 100)], &[0]);
    lines(&mut h, &[1, 1, 2]);
    go(&mut h);
    let shape = |h: &Fake| -> Vec<String> {
        let mine = |n: &&String| n.starts_with("line") || n.starts_with("permit");
        h.notes.iter().filter(mine).cloned().collect()
    };
    let got = shape(&h);
    let from = got.iter().position(|n| n == "line #1").unwrap();
    assert_eq!(
        got[from..from + 5],
        ["line #1", "line #1", "line #2", "permit #1", "permit #2"]
    );

    let mut h = world(vec![chat(1, "s-1")], 1, &[("j1", 100)], &[0]);
    lines(&mut h, &[1, 1]);
    go(&mut h);
    let got = shape(&h);
    let from = got.iter().position(|n| n == "line #1").unwrap();
    assert_eq!(got[from..from + 3], ["line #1", "permit #1", "line #1"]);
}

/// 4.2: at N = 2 a `-Now`, a poke, `held`, `reping`, `auto` and `stray`
/// are done beside a run; at N = 1 they wait for its end.
#[test]
fn the_between_runs_duties_run_beside_a_run_at_two_and_wait_at_one() {
    let mut queued = chat(2, "s-1");
    queued["deferUntil"] = json!("2026-10-15T20:00:00.0000000Z");
    let six_and_a_half_hours = 23_400;
    for n in [1, 2] {
        let mut h = world(
            vec![chat(1, "s-1"), queued.clone()],
            n,
            &[("j1", six_and_a_half_hours)],
            &[0],
        );
        h.held = true;
        h.reping_gate = true;
        h.wake_late = Some(at_secs(&h, 20));
        go(&mut h);

        let from = h.trail.iter().position(|s| s == "run #1").expect("a run");
        let to = from + h.trail[from..].iter().position(|s| s == "board").unwrap();
        let during = &h.trail[from..to];
        let did = |s: &str| during.iter().any(|d| d == s);
        let want = n == 2;
        for duty in [
            "log: woken: -Now",
            "clear deferUntil j2",
            "held summary",
            "reping",
            "auto",
            "stray",
        ] {
            assert_eq!(did(duty), want, "N={n} {duty}: {during:?}");
        }
    }
}

/// A poke is a walk: the look picks at once, where the walk's own time had
/// not come.
#[test]
fn a_poke_beside_a_run_walks_again_at_once() {
    let mut far = chat(2, "s-2");
    far["notBefore"] = json!("2026-10-15T09:50:00.0000000Z");
    for (poke, walks) in [(Some(20), true), (None, false)] {
        let mut h = world(vec![chat(1, "s-1"), far.clone()], 2, &[("j1", 400)], &[0]);
        h.wake_late = poke.map(|s| at_secs(&h, s));
        h.word = "poke";
        go(&mut h);
        let at_20s = h.passes.iter().any(|(at, _)| (20..=25).contains(at));
        assert_eq!(at_20s, walks, "{poke:?}: {:?}", h.passes);
    }
}

/// The walks the look made beside the run, by when: the passes after the
/// idle pass's, and with a run going each is a walk of the queue.
fn walks(h: &Fake, from: i64, to: i64) -> Vec<i64> {
    let at = h.passes.iter().map(|(at, _)| *at);
    at.skip(1).filter(|at| (from..to).contains(at)).collect()
}

/// A job queued beside a run writes no wake: with a slot free, the look
/// walks for it at its next turn, not at the walk's own time (15 minutes
/// after one that found nothing) or the run's end.
#[test]
fn a_job_queued_beside_a_run_starts_at_the_next_look() {
    let mut h = world(vec![chat(1, "s-1")], 2, &[("j1", 400)], &[0]);
    h.arrivals = vec![(at_secs(&h, 20), chat(2, "s-2"))];
    go(&mut h);
    let started = h.passes.iter().find(|(_, f)| f.contains(&"run #2".into()));
    let (at, _) = started.unwrap_or_else(|| panic!("no run #2: {:?}", h.passes));
    assert!((20..=25).contains(at), "started at {at} s: {:?}", h.passes);
}

/// What the walk saw and could not start is not walked for at every look:
/// only a job it did not see makes the look walk, once.
#[test]
fn a_queued_job_that_cannot_start_walks_once_not_at_every_look() {
    // j2 has j1's chat: it waits for j1's end, whatever else is queued
    for (arrives, walked) in [(true, vec![20]), (false, vec![])] {
        let jobs = vec![chat(1, "s-1"), chat(2, "s-1")];
        let mut h = world(jobs, 2, &[("j1", 400)], &[0]);
        if arrives {
            h.arrivals = vec![(at_secs(&h, 20), chat(3, "s-1"))];
        }
        go(&mut h);
        let before_the_end = walks(&h, 1, 400);
        assert_eq!(before_the_end, walked, "{arrives}: {:?}", h.passes);
        assert_eq!(runs(&h), ["run #1"], "{arrives}: {:?}", h.trail);
    }
}

/// The walk still has the job's own due time to go by: one due later is
/// walked for when it comes, not before.
#[test]
fn a_job_queued_beside_a_run_and_due_later_waits_for_its_time() {
    let mut late = chat(2, "s-2");
    late["notBefore"] = json!("2026-10-15T09:10:00.0000000Z");
    let mut h = world(vec![chat(1, "s-1")], 2, &[("j1", 1000)], &[0]);
    h.arrivals = vec![(at_secs(&h, 20), late)];
    go(&mut h);
    // one walk for the arrival, then none until its time
    assert_eq!(walks(&h, 1, 600), [20], "{:?}", h.passes);
    let started = h.passes.iter().find(|(_, f)| f.contains(&"run #2".into()));
    let (at, _) = started.unwrap_or_else(|| panic!("no run #2: {:?}", h.passes));
    assert!(
        (600..=605).contains(at),
        "started at {at} s: {:?}",
        h.passes
    );
}

/// A job the walk saw is not the same after it ran and came back queued
/// under its id (no wake, no run ending here), nor after its time is moved
/// earlier: either walks at the next look.
#[test]
fn a_seen_job_that_came_back_or_was_edited_earlier_walks_again() {
    let mut late = chat(2, "s-2");
    late["notBefore"] = json!("2026-10-15T09:30:00.0000000Z");
    let back = json!({"attempts": 1, "startedAt": "2026-10-15T09:00:20.0000000Z"});
    let earlier = json!({"notBefore": "2026-10-15T09:05:00.0000000Z"});
    for (edit, walked) in [
        (Some(back), vec![20]),
        (Some(earlier), vec![20]),
        (None, vec![]),
    ] {
        let mut h = world(vec![chat(1, "s-1"), late.clone()], 2, &[("j1", 400)], &[0]);
        if let Some(fields) = edit {
            h.edits = vec![(at_secs(&h, 20), "j2".into(), fields)];
        }
        go(&mut h);
        assert_eq!(walks(&h, 1, 250), walked, "{:?}", h.passes);
    }
}

/// 4.2: `data/stop` sets `by_stop` on every run, and no pick runs while it
/// waits, though a slot is free: the idle pass takes the stop after the last
/// finish.
#[test]
fn a_stop_cancels_every_run_and_no_pick_runs_while_it_waits() {
    for ignored in [false, true] {
        let mut late = chat(3, "s-3");
        late["notBefore"] = json!("2026-10-15T09:00:50.0000000Z");
        let jobs = vec![chat(1, "s-1"), chat(2, "s-2"), late];
        let mut h = world(jobs, 3, &[("j1", 100), ("j2", 100)], &[0, 300]);
        h.stop_at = Some(at_secs(&h, 20));
        h.ignore_stop = ignored;
        let exit = go(&mut h);

        assert!(matches!(exit, Exit::Stopped), "{ignored}");
        assert_eq!(runs(&h), ["run #1", "run #2"], "{ignored}: {:?}", h.trail);
        assert_eq!(notes(&h, "by_stop"), ["by_stop #1", "by_stop #2"]);
        assert_eq!(notes(&h, "finish").len(), 2);
        assert!(h.cells.is_empty());
        // runs stopped end at the stop; the runs that went on, at their ends
        let ended = (h.now - h.start).num_seconds();
        assert_eq!(ended, if ignored { 100 } else { 20 }, "{ignored}");
    }
}

/// 3.4: a stopped run is cut and killed at the look, not at its finish: with
/// finishes that take 7 s each, every run is stopped before the first finish
/// holds the loop, and a cancel file stops its run alone.
#[test]
fn a_stop_is_met_at_the_look_by_every_run_before_the_first_finish() {
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2"), chat(3, "s-3")];
    let lasts = [("j1", 100), ("j2", 100), ("j3", 100)];
    let mut h = world(jobs, 3, &lasts, &[0, 300]);
    h.stop_at = Some(at_secs(&h, 20));
    h.finish_secs = 7;
    go(&mut h);
    assert_eq!(
        notes(&h, "stopped"),
        ["stopped #1", "stopped #2", "stopped #3"]
    );
    assert!(at(&h, "stopped #3") < at(&h, "finish #1"), "{:?}", h.notes);

    // a cancel is one run's: the others go on to their ends
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2")];
    let mut h = world(jobs, 2, &[("j1", 100), ("j2", 100)], &[0, 300]);
    h.cancel.insert("j2".into());
    go(&mut h);
    assert_eq!(notes(&h, "stopped"), ["stopped #2"], "{:?}", h.notes);
    assert!(at(&h, "stopped #2") < at(&h, "finish #2"));
    assert!(at(&h, "finish #2") < at(&h, "finish #1"), "{:?}", h.notes);
}

/// 4.2: `data/restart` lets the runs go on, starts none, and is taken by the
/// idle pass once they have ended.
#[test]
fn a_restart_lets_the_runs_end_and_is_taken_after_them() {
    let mut late = chat(3, "s-3");
    late["notBefore"] = json!("2026-10-15T09:00:50.0000000Z");
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2"), late];
    let mut h = world(jobs, 3, &[("j1", 100), ("j2", 100)], &[0, 300]);
    h.restart_at = Some(at_secs(&h, 20));
    let mut w = WatchState::default();
    let exit = run(&mut h, &mut w);

    assert!(matches!(exit, Exit::Restart));
    assert!(w.handoff);
    assert_eq!(runs(&h), ["run #1", "run #2"], "{:?}", h.trail);
    assert!(notes(&h, "by_stop").is_empty());
    assert_eq!(notes(&h, "finish").len(), 2);
    assert!(h.cells.is_empty());
}

/// `Exit::Empty` is the idle pass's, taken with no run going: the fake holds
/// it to that where it logs `queue empty`.
#[test]
fn queue_empty_is_taken_only_after_the_last_run_ends() {
    let mut h = world(vec![chat(1, "s-1")], 2, &[("j1", 100)], &[0, 200]);
    let exit = go(&mut h);
    assert!(matches!(exit, Exit::Empty), "{:?}", h.trail);
    assert!(at(&h, "finish #1") > at(&h, "start #1"));
    let empty = h
        .trail
        .iter()
        .position(|s| s == "log: queue empty")
        .unwrap();
    let run = h.trail.iter().position(|s| s == "run #1").unwrap();
    assert!(empty > run);
}

/// The `parallel` seam is N where it is set, at least 1. With no seam and no
/// config.json there is no limit.
#[test]
fn n_is_the_parallel_seam_and_no_limit_without_one() {
    use chatq_core::board::NO_CAP;
    let mut c = Ctx {
        p: Paths::new("C:/none"),
        pid: 1,
        fl: Flavour::Core,
        culture: Culture::invariant(),
        seams: Seams::default(),
        args: Args {
            root: "C:/none".into(),
            script: "x.ps1".into(),
            ps: "pwsh".into(),
            culture: None,
        },
    };
    let all = [
        (None, NO_CAP),
        (Some(0), 1),
        (Some(1), 1),
        (Some(4), 4),
        (Some(9), 9),
        (Some(5000), NO_CAP),
    ];
    for (seam, n) in all {
        c.seams.parallel = seam;
        assert_eq!(super::super::n_in_force(&c), n, "{seam:?}");
    }
}

/// What state.json holds at each save:
/// `current`, `runs` and `slots` as a reader sees them at a heartbeat
/// and at the tail of each finish. Op lists cannot see this: W's `current`
/// is never set here, so it is the last run of the set.
#[test]
fn state_json_names_the_runs_and_n_at_each_heartbeat_and_tail_at_two() {
    let jobs = vec![chat(1, "s-1"), chat(2, "s-2")];
    let mut h = world(jobs, 2, &[("j1", 200), ("j2", 100)], &[0]);
    go(&mut h);

    // each distinct (current, runs), in order, and N in all of them
    let mut seen: Vec<(Value, Value)> = Vec::new();
    for s in &h.states {
        assert_eq!(s["slots"], 2, "{s}");
        let one = (s["current"].clone(), s["runs"].clone());
        if seen.last() != Some(&one) {
            seen.push(one);
        }
    }
    // j2 ends first (100 s): the heartbeats and the tail after it name j1
    // alone, and no state ever names a run that has ended
    let both = (json!("j2"), json!(["j1", "j2"]));
    let alone = (json!("j1"), json!(["j1"]));
    assert_eq!(seen, [both, alone], "{:?}", h.states);
}

/// A whole CHECK with no event is a look whatever the clock says (the
/// `timed_out` of [looping::run]): a run times its tick on a steady clock, which
/// time sync does not slow. Here the clock gains 3 s of a 5 s wait; the look
/// still comes at every wait, where a look judged by the clock alone would
/// come at every second one.
#[test]
fn a_wait_the_clock_counts_short_is_still_a_look() {
    let mut h = world(vec![chat(1, "s-1")], 2, &[("j1", 60)], &[0]);
    h.drift = 2;
    go(&mut h);

    let to_end = &h.notes[..at(&h, "finish #1")];
    let turns = to_end.iter().filter(|n| *n == "turn 5").count();
    let looks = to_end.iter().filter(|n| *n == "permit #1").count();
    assert!(turns >= 15, "{turns} waits of CHECK in {to_end:?}");
    // the look that began the run is not a wait's
    assert!(
        looks + 1 >= turns && looks <= turns,
        "{looks} looks, {turns} waits"
    );
}

/// The `waits:` lines of watcher.log, in order.
fn waits(h: &Fake) -> Vec<&str> {
    let lines = h.trail.iter().filter_map(|s| s.strip_prefix("log: "));
    lines.filter(|s| s.contains(" waits: ")).collect()
}

/// A job passed over for the run in its chat says so once, not on each walk,
/// and again for a `-Now`; so does one a `-Now` finds every slot taken.
#[test]
fn a_job_that_waits_says_why_once_and_again_on_now() {
    let behind = |n| format!("#{n} waits: for #1, which is running in this chat");
    let jobs = vec![chat(1, "s-1"), chat(2, "s-1")];
    let mut h = world(jobs, 2, &[("j1", 400)], &[0]);
    // a job that arrives makes the look walk again
    h.arrivals = vec![(at_secs(&h, 20), chat(3, "s-1"))];
    go(&mut h);
    assert_eq!(waits(&h)[..2], [behind(2), behind(3)], "{:?}", h.trail);
    let before = waits(&h).iter().filter(|s| **s == behind(2)).count();
    assert_eq!(before, 1, "{:?}", h.trail);

    let jobs = vec![chat(1, "s-1"), chat(2, "s-1")];
    let mut h = world(jobs, 2, &[("j1", 400)], &[0]);
    h.wake_late = Some(at_secs(&h, 100));
    go(&mut h);
    let woken = h.trail.iter().position(|s| s == "log: woken: -Now");
    let woken = woken.expect("a -Now");
    let again = format!("log: {}", behind(2));
    let said = |s: &[String]| s.iter().filter(|s| **s == again).count();
    let (first, then) = h.trail.split_at(woken);
    assert_eq!((said(first), said(then)), (1, 1), "{:?}", h.trail);

    let jobs = (1..=3).map(|n| chat(n, &format!("s-{n}"))).collect();
    let mut h = world(jobs, 2, &[("j1", 400), ("j2", 400)], &[0]);
    h.wake_late = Some(at_secs(&h, 100));
    go(&mut h);
    let full = "#3 waits: for a free run slot";
    assert_eq!(waits(&h)[0], full, "{:?}", h.trail);
}

/// A `deferWhy` word this version does not know is said with the word, once.
#[test]
fn an_unknown_defer_word_is_said_as_it_is() {
    let mut job = chat(1, "s-1");
    job["deferUntil"] = json!("2026-10-15T20:00:00.0000000Z");
    job["deferWhy"] = json!("frozen");
    let mut h = world(vec![job], 1, &[], &[0, 60, 120]);
    go(&mut h);
    let said = "#1 waits: for a reason this version does not know: frozen";
    assert_eq!(waits(&h), [said], "{:?}", h.trail);
}
