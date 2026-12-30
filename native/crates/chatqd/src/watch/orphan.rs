//! The CLI of a run whose chatqd died: killed or aborted, chatqd runs no Drop,
//! and a hub or sidebar run's CLI goes on in the chat with nobody reading it.
//! Any other ends with chatqd (`sys::Tie`), unless that could not be made.
//! While a run's CLI lives, `data/native/run-<id>.cli.json` names
//! it by its pid and its creation time, read while chatqd still held it. Both
//! together name one process for good, so a pid given to another process since
//! is told apart. The next chatqd to hold the lock ends what is still there
//! ([end_left]), before the
//! job is failed as interrupted and can be sent again beside it.

use super::looping::{Host, text_of};
use super::run::{HUB_CANCEL_WAIT, send_cancel};
use crate::sys;
use chatq_core::fsx::{read_json, save_text};
use chatq_core::live::procs;
use chatq_core::paths::Paths;
use chatq_core::time::Flavour;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const TAIL: &str = ".cli.json";

/// A run's CLI, as its file names it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Left {
    pid: u32,
    /// its creation time, a FILETIME
    start: u64,
    /// a hub or sidebar run's own `--cancel` line, without the exe: it is this
    /// program's, and no path to run is taken from a file
    cancel: Option<Vec<String>>,
}

impl Left {
    fn to_json(&self) -> Value {
        json!({"pid": self.pid, "start": self.start, "cancel": self.cancel})
    }

    fn from_json(v: &Value) -> Option<Left> {
        let cancel = v["cancel"].as_array().map(|a| {
            let word = |s: &Value| s.as_str().map(String::from);
            a.iter().filter_map(word).collect()
        });
        Some(Left {
            pid: u32::try_from(v["pid"].as_u64()?).ok()?,
            start: v["start"].as_u64()?,
            cancel,
        })
    }

    /// The very process is still there: never on the pid alone, and a start
    /// that cannot be read is no match.
    fn here(&self) -> bool {
        procs::alive(self.pid) && procs::start_of(self.pid) == Some(self.start)
    }
}

/// Notes the CLI just started, beside the run's `stdin`; the file, which the
/// run removes once the CLI has ended. None where the start cannot be read or
/// the file not written: the run goes on without.
pub fn note(stdin: &Path, pid: u32, cancel: Option<&[String]>) -> Option<PathBuf> {
    let left = Left {
        pid,
        start: procs::start_of(pid)?,
        cancel: cancel.map(<[String]>::to_vec),
    };
    let file = stdin.with_extension(&TAIL[1..]);
    save_text(&file, &left.to_json().to_string()).ok()?;
    Some(file)
}

/// Ends each CLI a dead chatqd left, and a hub or sidebar run's turn with it,
/// as a cancel does. One that cannot be ended keeps its file for the next
/// start. The caller holds the lock and has started no run.
pub fn end_left(h: &mut dyn Host, p: &Paths) {
    let Ok(rd) = fs::read_dir(p.native_dir()) else {
        return;
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_prefix("run-").and_then(|n| n.strip_suffix(TAIL)) else {
            continue;
        };
        let left = read_json(&e.path(), Flavour::Core).and_then(|v| Left::from_json(&v));
        if let Some(l) = left.filter(Left::here) {
            let job = h
                .job(id)
                .map_or_else(|| id.to_string(), |j| format!("#{}", text_of(&j, "seq")));
            sys::kill_tree(l.pid);
            if l.here() {
                h.wlog(&format!(
                    "{job}: its CLI (pid {}) still runs from a watcher that died, and could not be ended",
                    l.pid
                ));
                continue;
            }
            h.wlog(&format!(
                "{job}: its CLI (pid {}) still ran from a watcher that died - ended",
                l.pid
            ));
            if let Some(why) = l.cancel.as_deref().and_then(cancel) {
                h.dlog(&format!("{job}: its cancel {why}"));
            }
        }
        let _ = fs::remove_file(e.path());
    }
}

/// A run's `--cancel`, by this program; Some says what failed. A line that is
/// not one is not run.
fn cancel(args: &[String]) -> Option<String> {
    let word = args.first().map(String::as_str);
    if !matches!(word, Some("hub-run" | "sidebar-run"))
        || args.last().map(String::as_str) != Some("--cancel")
    {
        return Some("is not one".into());
    }
    match std::env::current_exe() {
        Ok(exe) => send_cancel(&exe.to_string_lossy(), args, HUB_CANCEL_WAIT),
        Err(e) => Some(format!("did not start: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_is_known_by_its_pid_and_its_start_together() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-orphan");
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let me = std::process::id();
        let file = note(&d.join("run-j1.stdin"), me, None).expect("this process has a start");
        assert_eq!(file, d.join("run-j1.cli.json"));
        let left = Left::from_json(&read_json(&file, Flavour::Core).unwrap()).unwrap();
        assert!(left.pid == me && left.here());
        // the pid of another process since: never ended
        let other = Left {
            start: left.start + 1,
            cancel: Some(vec!["hub-run".into(), "--cancel".into()]),
            ..left
        };
        assert_eq!(Left::from_json(&other.to_json()), Some(other.clone()));
        assert!(!other.here());
        // no process, so no start: nothing is noted
        assert_eq!(note(&d.join("run-j2.stdin"), 0, None), None);
    }

    #[test]
    fn only_a_runs_own_cancel_line_is_run() {
        let line = |v: &[&str]| cancel(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for bad in [
            &[][..],
            &["hub-run", "--id", "c1"],
            &["watch", "--cancel"],
            &["--cancel"],
        ] {
            assert_eq!(line(bad), Some("is not one".into()), "{bad:?}");
        }
    }
}
