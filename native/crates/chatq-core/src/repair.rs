//! What a watcher that died mid-run left behind, but for the job itself
//! ([crate::jobs::interrupt], [crate::runstate::end_left]) and the question
//! hook's requests ([crate::askhook::leftovers]):
//! [Remove-ChatqPermitLeftovers](src/permit.ps1).

use crate::jobs::{read_jobs, state_in};
use crate::json::{get, ieq, to_ps_string};
use crate::paths::Paths;
use crate::replystate::{self, use_state};
use crate::time::{Flavour, Instant, Zone};
use std::fs;

/// [Remove-ChatqPermitLeftovers](src/permit.ps1): `data/permit/<jobId>` of a
/// job that is not running goes, and whatever of its runs' alerts is still
/// open is `gone`. A folder that will not be deleted is let go. Err is why
/// data/replies.json was not saved: its open alerts stay, which harms
/// nothing, since an answer to one is taken only for a job still running
/// ([Invoke-ChatqPermitReply](src/permit.ps1)).
pub fn permit_leftovers(
    p: &Paths,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> Result<(), replystate::Error> {
    let dir = p.permit_dir();
    if !dir.exists() {
        return Ok(());
    }
    let running: Vec<(String, String)> = read_jobs(&p.queue_dir(), fl)
        .iter()
        .filter(|j| state_in(j, &["running"]))
        .map(|j| {
            let text = |n: &str| to_ps_string(get(Some(j), n));
            (text("id"), text("runId"))
        })
        .collect();
    for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type().is_ok_and(|t| t.is_dir()) && !running.iter().any(|(id, _)| ieq(id, &name))
        {
            let _ = fs::remove_dir_all(e.path());
        }
    }
    if !p.replies().exists() {
        return Ok(());
    }
    let runs: Vec<String> = running.into_iter().map(|(_, run)| run).collect();
    use_state(p, 0.0, now, fl, zone, |st| st.close_permits_but(&runs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::stamp_utc;
    use chrono::{TimeDelta, Utc};
    use serde_json::{Value, json};
    use std::path::Path;

    /// A fresh root under native/target/test-data (never %TEMP%).
    fn root(name: &str) -> Paths {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("repair-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Paths::new(&std::path::absolute(d).unwrap().to_string_lossy())
    }

    #[test]
    fn only_a_running_jobs_folder_and_open_alert_stay() {
        let p = root("permit");
        let now = Utc::now();
        let go = || permit_leftovers(&p, now, Flavour::Desktop, Zone::Local).unwrap();
        let expires = stamp_utc(now + TimeDelta::hours(2));
        let alert = |run: &str, state: &str| {
            json!({"at": stamp_utc(now), "expires": expires, "event": "permit", "uses": 0,
                "permit": {"rid": "r", "run": run, "state": state, "until": expires}})
        };
        let replies = json!({"alerts": {"aaaaaaaaaa": alert("run-a", "open"),
            "bbbbbbbbbb": alert("run-b", "open"), "cccccccccc": alert("run-b", "allowed"), "dddddddddd": alert("live", "open")}});
        fs::create_dir_all(p.queue_dir()).unwrap();
        fs::write(p.replies(), replies.to_string()).unwrap();
        // no data/permit: nothing is looked at
        go();
        assert_eq!(
            fs::read_to_string(p.replies()).unwrap(),
            replies.to_string()
        );

        for j in ["job-a", "job-b"] {
            fs::create_dir_all(p.permit_dir().join(j)).unwrap();
            fs::write(p.permit_dir().join(j).join("x.req.json"), "{}").unwrap();
        }
        fs::write(p.permit_dir().join("bridge-failed.json"), "{}").unwrap();
        let job = |id: &str, state: &str, run: &str| {
            let j = json!({"id": id, "seq": 1, "state": state, "runId": run});
            fs::write(p.queue_dir().join(format!("{id}.json")), j.to_string()).unwrap();
        };
        job("job-a", "running", "RUN-A");
        job("job-b", "failed", "run-b");
        go();
        assert!(p.permit_dir().join("job-a").join("x.req.json").exists());
        assert!(!p.permit_dir().join("job-b").exists());
        assert!(p.permit_dir().join("bridge-failed.json").exists());
        let v: Value = serde_json::from_slice(&fs::read(p.replies()).unwrap()).unwrap();
        let state = |a: &str| v["alerts"][a]["permit"]["state"].clone();
        assert_eq!(state("aaaaaaaaaa"), "open");
        assert_eq!(state("bbbbbbbbbb"), "gone");
        assert_eq!(state("cccccccccc"), "allowed");
        assert_eq!(
            state("dddddddddd"),
            "open",
            "a chat's own, its hook's to end"
        );
    }
}
