//! native/vectors/outbox-send.json (tests/vectors/outbox-send.ps1) through
//! chatq_send::outbox: the whole sender over a data/ of the case's own, the
//! clock pinned and the zone UTC, with what it sends through a stub that
//! records what it was asked.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::fsx;
use chatq_core::json::get;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_send::outbox::{Cx, Outlet, send_all};
use chatq_send::{Alert, Outcome};
use chrono::{FixedOffset, TimeDelta, TimeZone, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

struct Stub<'a> {
    calls: Vec<Value>,
    send: &'a Value,
}

/// The fields that say which job and which chat, as the generator keeps them.
fn who(job: &Value) -> Value {
    let mut m = Map::new();
    for n in [
        "id",
        "seq",
        "state",
        "sessionId",
        "provider",
        "title",
        "path",
        "cwd",
        "home",
        "live",
        "task",
    ] {
        if let Some(v) = get(Some(job), n) {
            m.insert(n.into(), v.clone());
        }
    }
    m.into()
}

impl Outlet for Stub<'_> {
    fn theirs(&mut self, _next: Option<&Path>) -> Option<String> {
        None
    }

    fn summary(&mut self) {
        self.calls.push(json!({ "summary": true }));
    }

    fn send(&mut self, a: &Alert) -> Outcome {
        self.calls.push(json!({
            "event": a.event, "text": a.text, "priority": a.priority,
            "job": a.job.as_ref().map(who),
            "usageKind": a.usage_kind.clone().unwrap_or_default(),
            "seenAt": a.seen_at.unwrap().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
        }));
        Outcome {
            sent: self.send["sent"] == true,
            report: self.send["report"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect(),
            ..Outcome::default()
        }
    }
}

fn answer(case: &Case, fl: Flavour, dir: &Path) -> Value {
    let i = &case.input;
    let _ = fs::remove_dir_all(dir);
    let p = Paths::new(dir.to_str().unwrap());
    fs::create_dir_all(p.outbox_dir()).unwrap();
    let now: Instant = Utc.with_ymd_and_hms(2026, 10, 15, 5, 0, 0).unwrap();
    for j in i["jobs"].as_array().unwrap() {
        fs::create_dir_all(p.queue_dir()).unwrap();
        let name = format!("{}.json", j["id"].as_str().unwrap());
        fs::write(p.queue_dir().join(name), j.to_string()).unwrap();
    }
    for f in i["files"].as_array().unwrap() {
        let path = PathBuf::from(&p.data).join(f["path"].as_str().unwrap());
        fs::write(&path, f["text"].as_str().unwrap()).unwrap();
        let at = now - TimeDelta::minutes(f["ago"].as_i64().unwrap());
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::from(at))
            .unwrap();
    }
    let _locks: Vec<File> = i["locks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| fsx::try_lock(&Path::new(&p.data).join(l.as_str().unwrap())).unwrap())
        .collect();

    let log = RefCell::new(Vec::<String>::new());
    let cx = Cx {
        paths: &p,
        fl,
        zone: Zone::Fixed(FixedOffset::east_opt(0).unwrap()),
        now: &|| now,
        log: &|t| log.borrow_mut().push(t.to_string()),
    };
    let mut stub = Stub {
        calls: Vec::new(),
        send: &i["send"],
    };
    let sent = send_all(&cx, &mut stub).expect("nothing here is PowerShell's");
    let mut left: Vec<String> = fs::read_dir(p.outbox_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    json!({ "sent": sent, "calls": stub.calls, "left": left, "log": log.into_inner() })
}

#[test]
fn every_case_sends_what_powershell_sends() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("outbox_send_vectors");
    let mut r = Report::new("outbox-send.json");
    for (n, case) in common::load("outbox-send").iter().enumerate() {
        for fl in case.flavours() {
            let dir = root.join(format!("{n:03}-{}", common::edition(fl)));
            r.check(case, fl, &answer(case, fl, &dir));
        }
    }
    r.finish();
}
