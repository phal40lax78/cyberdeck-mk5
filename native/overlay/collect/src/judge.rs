//! Who holds a chat, for the chip's native open: whether VS Code owns it and
//! the judging half of stopping its idle process, with the open background
//! tasks and print-mode liveness.
//! Vector: native/vectors/overlay-judge.json.
//!
//! The whole of the idle stop moved to [chatq_core::live::stop], so
//! chatqd and Show it can use it: [vscode_owned], [Parent], [parent_of],
//! [Lookup], [lookup_in], [Old] and [Judged] are re-exported here at their old
//! path, and [judge] is a wrapper over [stop] with `judge_only` set.

use std::path::Path;

use chatq_core::live::background::background_tasks;
pub use chatq_core::live::stop::{Judged, Lookup, Old, Parent, lookup_in, parent_of, vscode_owned};
use chatq_core::live::stop::{StopAsk, StopSeams, stop};
use chrono::NaiveDateTime;

use crate::types::{Entry, Env, Seams};

/// The count of background starts still open, as [background_tasks] reads them
/// with `skip_print` set. 0 where the transcript cannot be read.
pub fn background_open(transcript: &Path, since: NaiveDateTime, env: &Env) -> usize {
    background_tasks(transcript, since, true, env.fl, env.zone).len()
}

/// The idle stop's judge only, as the chip calls it. `live` is the
/// registry already filtered to processes that are alive. Nothing is ended,
/// written or logged, so the seams [stop] needs for that are left empty.
pub fn judge(
    live: &[Entry],
    sid: &str,
    transcript: Option<&Path>,
    lookup: &dyn Fn(&Entry) -> Lookup,
    seams: &Seams,
    env: &Env,
) -> Judged {
    let ask = StopAsk {
        sid,
        transcript,
        registry_dir: Path::new(""),
        judge_only: true,
        grace_seconds: 0,
        host_pid: 0,
        started_before: None,
    };
    let mut get_procs = || (seams.procs)();
    let alive = |pid: i32| u32::try_from(pid).is_ok_and(chatq_core::live::procs::alive);
    let mut registry = |_: &Path| Vec::new();
    let mut sleep = |_: u32| {};
    let mut kill = |_: i32| false;
    let mut nothing = || {};
    let mut log = |_: &str| {};
    let mut note = |_: i32, _| {};
    let mut s = StopSeams {
        procs: &mut get_procs,
        lookup: Some(lookup),
        alive_seam: None,
        alive: &alive,
        machine: &seams.machine,
        registry: &mut registry,
        sleep: &mut sleep,
        stop: None,
        kill: &mut kill,
        before_end: &mut nothing,
        log: &mut log,
        note: &mut note,
        is_windows: seams.is_windows,
    };
    // a lookup is given and judging reads no table of its own: no error to
    // report, and none to hide
    stop(live, &ask, &mut s, env.fl, env.zone).unwrap_or(Judged {
        old: Old::None,
        host_pids: Vec::new(),
        stopped: Vec::new(),
        terminal: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_process_judges_live_and_names_its_host() {
        let t: std::collections::HashMap<u32, crate::types::Proc> =
            [(11, 13, "claude", Some(200)), (13, 15, "Code", Some(100))]
                .into_iter()
                .map(|(pid, parent, name, created)| {
                    (
                        pid,
                        crate::types::Proc {
                            pid,
                            parent,
                            name: name.into(),
                            created,
                        },
                    )
                })
                .collect();
        let entry = |pid: i32| Entry {
            pid,
            ..Entry::default()
        };
        let live = [Entry {
            pid: 11,
            session_id: "s1".into(),
            status: "idle".into(),
            entrypoint: "claude-vscode".into(),
            ..Entry::default()
        }];
        let seams = Seams::real();
        let env = Env::real(chatq_core::time::Flavour::Desktop);
        let j = judge(&live, "S1", None, &|e| lookup_in(e, &t), &seams, &env);
        assert_eq!(j.old, Old::Live);
        assert_eq!(j.host_pids, [13]);
        // a process that is gone since the list was made holds nothing
        let j = judge(
            &live,
            "s1",
            None,
            &|_| lookup_in(&entry(17), &t),
            &seams,
            &env,
        );
        assert_eq!(j.old, Old::None);
    }
}
