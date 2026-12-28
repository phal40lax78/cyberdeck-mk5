//! [Sync-ChatqAnsweredJobs](src/overlay-data.ps1), for a reader with no
//! overlay behind it (a phone's Status): a job parked on `needs-input` whose
//! chat you have gone on in is skipped before it is listed, as
//! [Close-ChatqAnsweredJobs](src/overlay-data.ps1) skips it. The overlay's
//! own pass works from what it has cached of each chat and is not this one.

use crate::jobs::{self, find_exact, state_in};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::paths::Paths;
use crate::tailscan::{find_tail_records, typed_at};
use crate::time::{Flavour, Instant, Zone, date_of_in};
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::Path;

/// `$script:ChatOverlayScanBudget`: how much of a transcript's end is read.
const SCAN_BUDGET: u64 = 16 * 1024 * 1024;

/// What the history and the result say of a job closed here.
const ANSWERED: &str = "answered in the chat";

/// When the newest thing typed into a Claude chat was sent, epoch ms, read
/// only from a transcript written since `end`. None for another provider, no
/// path, a file not there or not written since; Err where it does not read.
pub fn typed_since(job: &Value, end: Instant, fl: Flavour, zone: Zone) -> io::Result<Option<i64>> {
    let path = to_ps_string(get(Some(job), "path"));
    if path.is_empty() || !ieq(&to_ps_string(get(Some(job), "provider")), "claude") {
        return Ok(None);
    }
    let path = Path::new(&path);
    // a folder is no transcript, as `FileInfo.Exists` says of one
    let written = fs::metadata(path)
        .ok()
        .filter(fs::Metadata::is_file)
        .and_then(|m| m.modified().ok());
    if written.is_none_or(|w| Instant::from(w) <= end) {
        return Ok(None);
    }
    let read = find_tail_records(path, 0, SCAN_BUDGET, false, fl, zone)?;
    Ok(typed_at(&read))
}

/// Closes each of `jobs` answered in its chat. True when it closed one, so the
/// caller reads the queue again. A transcript or a write that fails ends it
/// and gives false, as PowerShell's `catch` returns none: the caller then
/// keeps its list, a little stale, though some may be closed already.
pub fn close_answered(p: &Paths, jobs: &[Value], fl: Flavour, zone: Zone, now: Instant) -> bool {
    close(p, jobs, fl, zone, now).unwrap_or(false)
}

fn close(p: &Paths, jobs: &[Value], fl: Flavour, zone: Zone, now: Instant) -> io::Result<bool> {
    let mut any = false;
    for j in jobs {
        if !state_in(j, &["needs-input"]) || !truthy(get(Some(j), "sessionId")) {
            continue;
        }
        let Some(end) = date_of_in(get(Some(j), "endedAt"), fl, zone) else {
            continue;
        };
        // Test-ChatqJobAnswered compares whole milliseconds; the job's own
        // prompt went in before it stopped, so never counts
        if typed_since(j, end, fl, zone)?.is_none_or(|t| t <= end.timestamp_millis()) {
            continue;
        }
        // Find-ChatqJob -Exact: an id that finds no one job is passed over
        let id = to_ps_string(get(Some(j), "id"));
        let now_queued = jobs::get_jobs(&p.queue_dir(), fl, zone);
        if find_exact(&now_queued, &id).is_none() {
            continue;
        }
        // one a reply moved since is left as it is
        let result = json!({"kind": "skipped", "reason": ANSWERED});
        let to = (&["needs-input"][..], "skipped", ANSWERED);
        let written = jobs::finish_job(p, &id, to, result, (fl, now, Some(zone)))?;
        any |= matches!(written, jobs::Written::Saved(_));
    }
    Ok(any)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs::File;

    /// The second job's transcript stops reading after the first job closed:
    /// nothing is reported closed, though one was. The lock is mandatory on
    /// Windows alone, so the case is not a vector's.
    #[test]
    fn a_transcript_that_fails_keeps_the_callers_list() {
        let root = std::env::temp_dir().join(format!("chatq-answered-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).expect("a scratch data/");
        let p = Paths::new(root.to_str().expect("a UTF-8 path"));
        fs::create_dir_all(p.queue_dir()).expect("a queue");
        let typed = r#"{"type":"user","message":{"role":"user","content":"go on"},"uuid":"u","timestamp":"2026-10-15T08:00:00.000Z"}"#;
        for n in [1, 2] {
            let transcript = root.join(format!("s{n}.jsonl"));
            fs::write(&transcript, format!("{typed}\n")).expect("a transcript");
            let job = json!({"id": format!("j{n}"), "seq": n, "title": "t", "provider": "claude",
                "state": "needs-input", "sessionId": "s", "path": transcript.to_str(),
                "endedAt": "2026-10-15T07:00:00.000Z", "history": []});
            fs::write(p.queue_dir().join(format!("j{n}.json")), job.to_string()).expect("a job");
        }
        let (fl, zone) = (Flavour::Desktop, Zone::Local);
        let jobs = jobs::get_jobs(&p.queue_dir(), fl, zone);
        let second = File::options()
            .read(true)
            .write(true)
            .open(root.join("s2.jsonl"))
            .expect("the second transcript");
        second.lock().expect("its lock");
        let now = Instant::from(std::time::SystemTime::now());
        assert!(!close_answered(&p, &jobs, fl, zone, now));
        let states: Vec<Value> = jobs::get_jobs(&p.queue_dir(), fl, zone)
            .iter()
            .map(|j| j["state"].clone())
            .collect();
        assert_eq!(states, [json!("skipped"), json!("needs-input")]);
        drop(second);
        let _ = fs::remove_dir_all(&root);
    }
}
