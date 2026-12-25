//! native/vectors/held-files.json (tests/vectors/held-files.ps1) through
//! chatq_send::held: the hold of an alert for quiet hours (held.jsonl, the
//! report and error it leaves) and the held summary's claim and restore
//! (held-<random>.sending), with the push a stub that answers what the case
//! says. Each case runs in a data/ of its own, in KST at the case's clock.
//! The summary's text and the hold's report lines are unit tests of held.rs.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::fsx;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in};
use chatq_send::held::{Ctx, Hold, Pushed, held_summary, hold_alert};
use chrono::{FixedOffset, TimeDelta};
use common::{Case, Report, hex};
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::path::Path;
use std::time::SystemTime;

fn at(v: &Value, fl: Flavour, zone: Zone) -> Instant {
    let s = v.as_str().unwrap_or_else(|| panic!("a stamp, not {v}"));
    parse_stamp_in(s, fl, zone).unwrap_or_else(|| panic!("a stamp, not {s}"))
}

/// A held* file as the generator reads it back: its text with a byte order
/// mark dropped (ReadAllText), split at the line feeds, each line parsed
/// where it is JSON and as it is where not.
fn file_answer(path: &Path, now: Instant) -> Value {
    let bytes = fs::read(path).unwrap();
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let text = String::from_utf8_lossy(bytes).into_owned();
    let final_lf = text.ends_with('\n');
    let mut segs: Vec<&str> = text.split('\n').collect();
    if final_lf {
        segs.pop();
    }
    let lines: Vec<Value> = segs
        .iter()
        .map(|l| serde_json::from_str::<Value>(l).unwrap_or_else(|_| (*l).into()))
        .collect();
    let name = path.file_name().unwrap().to_string_lossy().to_lowercase();
    let age = if name.ends_with(".sending") {
        let m = fs::metadata(path).unwrap().modified().unwrap();
        let ms = (now - Instant::from(m)).num_milliseconds();
        json!((ms as f64 / 60000.0).round() as i64)
    } else {
        Value::Null
    };
    json!({
        "lines": lines, "finalLf": final_lf,
        "cr": text.contains('\r'), "ageMinutes": age,
    })
}

/// Every held* file in data/ but the lock, by ordinal name.
fn files_answer(p: &Paths, now: Instant) -> Value {
    let mut names: Vec<String> = fs::read_dir(&p.data)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().starts_with("held") && !n.eq_ignore_ascii_case("held.lock"))
        .collect();
    names.sort();
    let mut out = Map::new();
    for n in names {
        out.insert(n.clone(), file_answer(&Path::new(&p.data).join(&n), now));
    }
    Value::Object(out)
}

/// The names of the `held-*.sending` files in data/, in order.
fn claim_names(p: &Paths) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(&p.data)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            let l = n.to_lowercase();
            l.starts_with("held-") && l.ends_with(".sending")
        })
        .collect();
    v.sort();
    v
}

fn answer(case: &Case, fl: Flavour, dir: &Path) -> Value {
    let i = &case.input;
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let p = Paths::new(dir.to_str().unwrap());
    fs::create_dir_all(&p.data).unwrap();
    fs::write(p.config(), i["config"].to_string()).unwrap();
    let held_lock = Path::new(&p.data).join("held.lock");
    if let Some(t) = i.get("heldText").and_then(Value::as_str) {
        fs::write(p.held(), t).unwrap();
    } else if let Some(l) = i.get("held").and_then(Value::as_array) {
        let all: Vec<&str> = l.iter().map(|x| x.as_str().unwrap()).collect();
        fs::write(p.held(), all.join("\n") + "\n").unwrap();
    }

    let zone = Zone::Fixed(
        FixedOffset::east_opt(i["utcOffsetMinutes"].as_i64().unwrap() as i32 * 60).unwrap(),
    );
    let now = at(&i["now"], fl, zone);
    if let Some(cs) = i.get("claims").and_then(Value::as_array) {
        for c in cs {
            let path = Path::new(&p.data).join(c["name"].as_str().unwrap());
            let body = match c.get("text").and_then(Value::as_str) {
                Some(t) => t.to_string(),
                None => {
                    let all: Vec<&str> = c["lines"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_str().unwrap())
                        .collect();
                    all.join("\n") + "\n"
                }
            };
            fs::write(&path, body).unwrap();
            let when = now - TimeDelta::minutes(c["ageMinutes"].as_i64().unwrap());
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(SystemTime::from(when))
                .unwrap();
        }
    }
    let _lock = (i["lockHeld"] == true).then(|| fsx::try_lock(&held_lock).unwrap());

    let cfg = read_config(&p.config(), fl);
    let culture = Culture::invariant();
    let bytes = i
        .get("random")
        .and_then(Value::as_str)
        .map(hex)
        .unwrap_or_default();
    let random = |buf: &mut [u8]| buf.copy_from_slice(&bytes[..buf.len()]);
    let cx = Ctx {
        paths: &p,
        now,
        quiet_now: now,
        fl,
        zone,
        culture: &culture,
        random: &random,
    };
    let mut ans = Map::new();

    match i["op"].as_str().unwrap() {
        "hold" => {
            let job = i.get("job").filter(|j| !j.is_null());
            let h = hold_alert(
                &cx,
                &cfg,
                i["event"].as_str().unwrap(),
                i["text"].as_str().unwrap(),
                i["priority"].as_i64().unwrap() as i32,
                job,
                i["loud"] == true,
            );
            ans.insert("held".into(), matches!(h, Hold::Held { .. }).into());
            // the line goes only onto a report that holds one already
            // (`if ($script:ChatqAlertReport)`: an empty list is false), the
            // caller's rule: the case seeds it or not
            let mut report: Vec<String> = if i["seed"] == true {
                vec!["seed".into()]
            } else {
                Vec::new()
            };
            if let Some(line) = h.report().filter(|_| !report.is_empty()) {
                report.push(line);
            }
            ans.insert("report".into(), json!(report));
            ans.insert("lastError".into(), json!(h.error()));
        }
        "summary" => {
            let tried_start = i
                .get("triedAgoMinutes")
                .and_then(Value::as_i64)
                .map(|m| now - TimeDelta::minutes(m));
            let mut tried_at = tried_start;
            let sending = Cell::new(i["sending"] == true);
            let sent = RefCell::new(Vec::<Value>::new());
            let lock_box: RefCell<Option<File>> = RefCell::new(None);
            let stub = i.get("send").cloned().unwrap_or(Value::Null);
            // Send-ChatqAlert as the generator stubs it
            let mut send = |_text: &str| -> Pushed {
                sent.borrow_mut().push(json!({
                    "event": "summary", "priority": 1, "sending": sending.get(),
                    "claims": claim_names(&p), "held": p.held().exists(),
                }));
                if let Some(d) = stub.get("during").and_then(Value::as_array) {
                    let all: Vec<&str> = d.iter().map(|x| x.as_str().unwrap()).collect();
                    let mut body = fs::read_to_string(p.held()).unwrap_or_default();
                    body.push_str(&(all.join("\n") + "\n"));
                    fs::write(p.held(), body).unwrap();
                }
                if stub["lockDuring"] == true {
                    *lock_box.borrow_mut() = Some(fsx::try_lock(&held_lock).unwrap());
                }
                Pushed {
                    sent: stub["ok"] == true,
                    last_error: stub
                        .get("error")
                        .and_then(Value::as_str)
                        .filter(|e| !e.is_empty())
                        .map(str::to_string),
                }
            };
            let went = held_summary(
                &cx,
                &cfg,
                i["force"] == true,
                &mut tried_at,
                &sending,
                &mut send,
            );
            ans.insert("returned".into(), went.into());
            ans.insert("sent".into(), Value::Array(sent.borrow().clone()));
            let tried = match tried_at {
                None => "none",
                Some(t) if t == now => "now",
                Some(t) if Some(t) == tried_start => "unchanged",
                _ => "other",
            };
            ans.insert("triedAt".into(), tried.into());
        }
        op => panic!("no such op: {op}"),
    }
    ans.insert("files".into(), files_answer(&p, now));
    Value::Object(ans)
}

#[test]
fn every_case_leaves_the_files_powershell_leaves() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("held_files_vectors");
    let mut r = Report::new("held-files.json");
    for (n, case) in common::load("held-files").iter().enumerate() {
        for fl in case.flavours() {
            let dir = root.join(format!("{n:03}-{}", common::edition(fl)));
            r.check_ordered(case, fl, &answer(case, fl, &dir));
        }
    }
    r.finish();
}
