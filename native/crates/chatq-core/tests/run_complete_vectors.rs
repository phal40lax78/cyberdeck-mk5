//! native/vectors/run-complete.json: [runpost::finish] against
//! src/watcher.ps1's Complete-ChatqJobRun and the `finally` of Invoke-ChatqJob,
//! under both PowerShells.
//!
//! The PowerShell side runs the real function over a plan and a world the case
//! scripts, with every leaf stood in for (the generator,
//! tests/vectors/run-complete.ps1, lists them). [Scripted] stands in for the
//! same leaves through [PostIo], and for the lane's own readers through
//! [LaneIo], so the real [lane::enter_outage] and [lane::block_login] run on
//! this side as the real Enter-ChatqOutage and Block-ChatqLogin do on the
//! other. What is compared is the whole of what the post-run does: the calls
//! in order, the alerts, the job and the outcome as they end, W, the cancel
//! file and the permit failure's file.
//!
//! The case's data folder is made as the case lists it (`files`), and the
//! answer has it as `%D%`. The job's saves are not in the answer, since
//! PowerShell makes several where the native post-run makes one:
//! this runner holds that one write to the job the
//! answer gives, and to no write at all where the post-run threw before it
//! had changed anything.
//!
//! The same cases run once more through the journal
//! ([chatq_core::journal::post]): the journal passes every call to the
//! Io and takes no step of its own, so the answer is the same, with W as the
//! journal leaves it in chatqd's own.

#![cfg(windows)]

mod common;
#[path = "common/rcworld.rs"]
mod rcworld;

use chatq_core::journal::{self, Ended, Env};
use chatq_core::runpost::{self, Post};
use chatq_core::state::WatchState;
use chatq_core::time::Flavour;
use common::{Report, load};
use rcworld::{MemFiles, PID, alert_view, hide, seeded, text, view, world};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;

/// What a run's end came to: the answer the case holds, and what only this
/// side can say, the job's writes.
struct Got {
    answer: Value,
    /// what is wrong with the writes, if anything
    notes: Vec<String>,
}

/// Complete-ChatqJobRun and Invoke-ChatqJob's `finally`, over a data folder
/// of the case's own, plain or through the journal.
fn complete(dir: &Path, fl: Flavour, input: &Value, time_sep: &str, journaled: bool) -> Got {
    let mut wd = world(dir, fl, input, time_sep);
    let (post, w): (Post, WatchState) = if journaled {
        let mut live = seeded(input.get("w"));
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
            Map::new(),
        );
        assert!(
            files.0.borrow().is_empty(),
            "the journal is deleted when the post-run is done"
        );
        let post = match out.ended {
            Ended::Done(p) | Ended::Caught(p) => p,
            Ended::Dropped(why) => panic!("the journal dropped the post-run: {why}"),
        };
        (post, live)
    } else {
        let post = runpost::finish(&mut wd.io, &mut wd.w, &wd.plan, &wd.ran);
        (post, wd.w.clone())
    };
    let (io, cancel, data) = (wd.io, wd.cancel, wd.data);
    let threw = post.caught.is_some();
    let ended = io.ended.clone().expect("the run's end was written");

    // the one write: the job as the run ends, and none where nothing was moved
    let mut notes = Vec::new();
    if threw {
        if !io.writes.is_empty() {
            notes.push(format!(
                "{} writes of a job the run threw on",
                io.writes.len()
            ));
        }
    } else if io.writes.len() != 1 {
        notes.push(format!("{} writes of the job, not one", io.writes.len()));
    } else {
        let (written, took) = &io.writes[0];
        if *written != ended {
            notes.push("the one write is not the job as the run ended".to_string());
        }
        if !took.is_empty() {
            let why = text(
                written["history"].as_array().unwrap().last().unwrap(),
                "why",
            );
            if !why.ends_with(&format!(" - {took}")) {
                notes.push(format!("the history entry ends {why:?}, not with {took:?}"));
            }
        }
    }

    let failure = fs::read_to_string(io.fail_path())
        .ok()
        .map(|t| serde_json::from_str::<Value>(&t).expect("the failure file reads"));
    let answer = json!({
        "outcome": if threw { "threw" } else { "done" },
        "calls": io.calls,
        "alerts": post.alerts.iter().map(alert_view).collect::<Vec<_>>(),
        "job": ended,
        "out": post.out,
        "w": view(&w),
        "timeSep": time_sep,
        "cancelFileGone": !cancel.exists(),
        "permitFailure": failure,
    });
    Got {
        answer: hide(&answer, &data),
        notes,
    }
}

fn check_every_case(journaled: bool) {
    let cases = load("run-complete");
    let dir = if journaled {
        "run_complete_vectors_journaled"
    } else {
        "run_complete_vectors"
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data")
        .join(dir);
    let mut report = Report::new("run-complete.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            let sep = case.expect(fl)["timeSep"].as_str().unwrap().to_string();
            let got = complete(
                &root.join(format!("{i:03}-{}", common::edition(fl))),
                fl,
                &case.input,
                &sep,
                journaled,
            );
            for n in &got.notes {
                report.fail(case, fl, n);
            }
            report.check(case, fl, &got.answer);
        }
    }
    report.finish();
}

#[test]
fn every_run_end_as_powershell_makes_it() {
    check_every_case(false);
}

/// The journal takes no step of its own: through it, every case answers as
/// before, W included.
#[test]
fn every_run_end_through_the_journal_as_powershell_makes_it() {
    check_every_case(true);
}

#[test]
fn the_vector_holds_each_row_of_the_table() {
    let mut kinds = std::collections::BTreeSet::new();
    let mut calls = std::collections::BTreeSet::new();
    let mut threw = 0;
    for case in load("run-complete") {
        kinds.insert(
            case.input["out"]["kind"]
                .as_str()
                .unwrap_or("")
                .to_lowercase(),
        );
        let a = case.expect(Flavour::Core);
        if a["outcome"] == "threw" {
            threw += 1;
        }
        for c in a["calls"].as_array().unwrap() {
            calls.insert(c["call"].as_str().unwrap().to_string());
        }
    }
    for k in [
        "done",
        "needs-input",
        "failed",
        "limited",
        "overloaded",
        "network",
        "auth",
    ] {
        assert!(kinds.contains(k), "no case of kind {k}");
    }
    // each leaf of the second half is asked by some case
    for c in [
        "Get-ChatqRunOutcome",
        "Close-ChatqPermitRun",
        "Write-ChatqPermitLog",
        "Get-ChatqLiveSessions",
        "Get-ChatqRunTook",
        "Repair-ChatListed",
        "Get-ChatqIdleSeconds",
        "Show-ChatFresh",
        "Write-ChatReloadRequest",
        "Get-ChatqWorktreeStatus",
        "Write-ChatqJobLog",
        "Write-ChatqRunEnded",
    ] {
        assert!(calls.contains(c), "no case that calls {c}");
    }
    assert!(threw >= 5, "{threw} cases that throw");
}
