//! The question hook's requests on disk (`data/ask/*.req.json`): the read
//! both the hook and the watcher make of them, whether one's hook is still
//! there by its process, and the sweep a watcher's start makes.

use super::gates::alive_by_lock;
use super::request;
use crate::fsx;
use crate::fsx::list_dir;
use crate::jobs::ps_int;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::live::background::instant_of_filetime;
use crate::live::procs;
use crate::live::types::Proc;
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use chrono::TimeDelta;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Every `*.req.json` in `ask_dir` that
/// reads and has a `rid`, with its file.
pub fn read_requests(ask_dir: &Path, fl: Flavour) -> Vec<(PathBuf, Value)> {
    let Ok(rd) = list_dir(ask_dir) else {
        return Vec::new();
    };
    rd.into_iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".req.json")
        })
        .filter_map(|e| Some((e.path(), fsx::read_json(&e.path(), fl)?)))
        .filter(|(_, r)| truthy(get(Some(r), "rid")))
        .collect()
}

/// Whether the hook is alive by its process, for a request
/// without `lock`: the pid names a `powershell`, `pwsh` or `chatqd` of
/// `table`, started in [at - 2 min, at + 5 s]. Not the command line
/// (native/SPEC.md 5.5.6 D1). Off Windows and macOS no start is read, so none
/// is alive; PowerShell's `Get-CimInstance` fails on macOS too.
pub fn alive_by_process(req: &Value, table: &HashMap<u32, Proc>, fl: Flavour, zone: Zone) -> bool {
    let hook_pid = ps_int(get(Some(req), "hookPid"), fl).filter(|p| *p != 0);
    let at = date_of_in(get(Some(req), "at"), fl, zone);
    let (Some(pid), Some(at)) = (hook_pid.and_then(|p| u32::try_from(p).ok()), at) else {
        return false;
    };
    let Some(p) = table.get(&pid) else {
        return false;
    };
    if !["powershell", "pwsh", "chatqd"]
        .iter()
        .any(|n| ieq(&p.name, n))
    {
        return false;
    }
    let Some(start) = procs::start_of(pid).and_then(instant_of_filetime) else {
        return false;
    };
    start <= at + TimeDelta::seconds(5) && start >= at - TimeDelta::minutes(2)
}

/// The sweep: an open request past its deadline
/// becomes `timeout`, one whose hook is gone `gone` - rewritten, not deleted,
/// so the page and a late answer can still be told what became of it. A
/// request goes, with its answer and a stale lock, only once it is not open
/// and an hour past both its deadline and its last change. A file that will
/// not be written or deleted is let go.
pub fn sweep(ask_dir: &Path, now: Instant, fl: Flavour, zone: Zone) {
    let requests = read_requests(ask_dir, fl);
    if requests.is_empty() {
        return;
    }
    let mut table: Option<HashMap<u32, Proc>> = None;
    for (path, q) in requests {
        let date = |n: &str| date_of_in(get(Some(&q), n), fl, zone);
        let until = date("until");
        if ieq(&to_ps_string(get(Some(&q), "state")), "open") {
            let to = if until.is_some_and(|u| u <= now) {
                "timeout"
            } else {
                let alive = alive_by_lock(&q, ask_dir).unwrap_or_else(|| {
                    let table = table.get_or_insert_with(|| {
                        let all = procs::table().unwrap_or_default();
                        all.into_iter().map(|p| (p.pid, p)).collect()
                    });
                    alive_by_process(&q, table, fl, zone)
                });
                if alive {
                    continue;
                }
                "gone"
            };
            // as the file has it now: the hook may have answered since
            let moved = fsx::read_json(&path, fl)
                .and_then(|o| request::set_state(&o, to, &[], &stamp_utc(now), Some("open")));
            if let Some(o) = moved {
                let _ = fsx::save_text(&path, &request::text(&o));
            }
            continue;
        }
        let last = [until, date("changedAt"), date("at")]
            .into_iter()
            .flatten()
            .max();
        if last.is_none_or(|l| l + TimeDelta::hours(1) < now) {
            let rid = to_ps_string(get(Some(&q), "rid"));
            let _ = fs::remove_file(&path);
            let _ = fs::remove_file(ask_dir.join(format!("{rid}.ans.json")));
            let _ = fs::remove_file(ask_dir.join(format!("{rid}.lock")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serde_json::json;

    /// A fresh folder under native/target/test-data (never %TEMP%).
    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("ask-leftovers-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_request_without_a_lock_needs_a_process_of_the_right_name() {
        let me = std::process::id();
        let table: HashMap<u32, Proc> = procs::table()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.pid, p))
            .collect();
        let at = stamp_utc(Utc::now());
        let alive = |r: Value| alive_by_process(&r, &table, Flavour::Desktop, Zone::Local);
        // this test's own image is not powershell, pwsh or chatqd
        assert!(!alive(json!({"hookPid": me, "at": at})));
        assert!(!alive(json!({"hookPid": 2147483000, "at": at})));
        assert!(!alive(json!({"at": at})));
    }

    /// A PowerShell of the test's own, started just before the request, is
    /// its hook's process; the same one is not an older request's.
    #[cfg(windows)]
    #[test]
    fn a_live_powershell_started_about_then_is_the_hooks() {
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Start-Sleep 30"])
            .spawn()
            .unwrap();
        let table: HashMap<u32, Proc> = procs::table()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.pid, p))
            .collect();
        let alive = |at: Instant| {
            let r = json!({"hookPid": child.id(), "at": stamp_utc(at)});
            alive_by_process(&r, &table, Flavour::Desktop, Zone::Local)
        };
        let now = Utc::now();
        let got = (alive(now), alive(now + TimeDelta::minutes(10)));
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(got, (true, false));
    }

    #[test]
    fn the_sweep_moves_open_requests_on_and_deletes_old_ones() {
        let d = dir("sweep");
        let now = Utc::now();
        let ago = |m: i64| stamp_utc(now - TimeDelta::minutes(m));
        let put = |rid: &str, v: Value| {
            let mut v = v;
            v["rid"] = json!(rid);
            fs::write(d.join(format!("{rid}.req.json")), v.to_string()).unwrap();
        };
        put(
            "late",
            json!({"state": "open", "at": ago(9), "until": ago(1), "lock": true}),
        );
        put(
            "gone",
            json!({"state": "open", "at": ago(9), "until": ago(-9), "lock": true}),
        );
        put(
            "held",
            json!({"state": "open", "at": ago(9), "until": ago(-9), "lock": true}),
        );
        put(
            "noproc",
            json!({"state": "open", "at": ago(9), "until": ago(-9)}),
        );
        // done, its last change under an hour ago, then over it
        put(
            "fresh",
            json!({"state": "answered", "at": ago(200), "until": ago(90), "changedAt": ago(50)}),
        );
        put(
            "old",
            json!({"state": "answered", "at": ago(200), "until": ago(90), "changedAt": ago(70)}),
        );
        put("undated", json!({"state": "gone"}));
        for f in ["old.ans.json", "old.lock", "fresh.ans.json", "hook.json"] {
            fs::write(d.join(f), "{}").unwrap();
        }
        fs::write(d.join("norid.req.json"), "{\"state\":\"gone\"}").unwrap();
        fs::write(d.join("junk.req.json"), "no").unwrap();
        let held = fsx::try_lock(&d.join("held.lock")).unwrap();
        sweep(&d, now, Flavour::Desktop, Zone::Local);
        drop(held);
        let state = |rid: &str| {
            fsx::read_json(&d.join(format!("{rid}.req.json")), Flavour::Desktop)
                .map(|v| to_ps_string(v.get("state")))
        };
        assert_eq!(state("late").as_deref(), Some("timeout"));
        assert_eq!(state("gone").as_deref(), Some("gone"));
        assert_eq!(state("noproc").as_deref(), Some("gone"));
        assert_eq!(state("held").as_deref(), Some("open"));
        assert_eq!(state("fresh").as_deref(), Some("answered"));
        for f in [
            "old.req.json",
            "old.ans.json",
            "old.lock",
            "undated.req.json",
        ] {
            assert!(!d.join(f).exists(), "{f}");
        }
        for f in [
            "fresh.ans.json",
            "hook.json",
            "norid.req.json",
            "junk.req.json",
        ] {
            assert!(d.join(f).exists(), "{f}");
        }
    }
}
