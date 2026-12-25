//! native/vectors/overlay-request.json (tests/vectors/overlay-request.ps1):
//! the open and watch requests the chip's native open writes, Read-ChatRunState,
//! the hostPids Show-ChatFresh takes of a run state, and the running job of a
//! chat ([chatq_overlay_collect::request]).
//!
//! A case's files are made under a folder of its own in CARGO_TARGET_TMPDIR,
//! which stands for the data folder. The clock is pinned and the zone UTC. A
//! request's answer is the file, parsed, as the generator masks it: `id` as
//! `<id>`, `at` as `<at>` (asserted to parse, and to be the pinned clock), an
//! earlier request's `at` as the seconds before the clock, the keys in file
//! order under `<order>`, and under `<hostPidsText>` how `hostPids` is written.

#![cfg(windows)]

mod common;

use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_in};
use chatq_overlay_collect::judge::Old;
use chatq_overlay_collect::request::{
    NewChat, Open, Watch, read_run_state, read_run_state_for, run_hosts, running_job, write_new,
    write_open, write_watch,
};
use chrono::{Duration, FixedOffset, TimeZone, Utc};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// The generator's pinned clock.
fn pinned() -> Instant {
    Utc.with_ymd_and_hms(2026, 10, 15, 5, 0, 0).unwrap()
}

fn utc() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(0).unwrap())
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

/// A case's folder, empty, and its name without a `\\?\` prefix.
fn fresh(i: usize, fl: Flavour) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-request")
        .join(format!("{i}-{}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    fs::create_dir_all(&d).unwrap();
    let c = fs::canonicalize(&d).unwrap();
    PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\"))
}

fn put(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

/// Set-NvOverlayRequestFiles: what a case's input names, under `dir`.
fn make(inp: &Value, dir: &Path) {
    if let Some(before) = inp.get("before").and_then(Value::as_array) {
        let mut reqs: Vec<Value> = before
            .iter()
            .map(|b| {
                let t = pinned()
                    - Duration::milliseconds((b["agoSec"].as_f64().unwrap() * 1000.0) as i64);
                json!({ "id": b["id"], "kind": "open", "sessionId": "s0", "cwd": "C:\\p",
                    "title": "old", "at": stamp_in(t, utc()) })
            })
            .collect();
        let mut top = reqs.pop().unwrap();
        if !reqs.is_empty() {
            top["earlier"] = Value::Array(reqs);
        }
        put(&dir.join("open-request"), top.to_string().as_bytes());
    }
    if let Some(text) = inp.get("text").and_then(Value::as_str) {
        let mut b = Vec::new();
        for _ in 0..inp.get("bom").and_then(Value::as_u64).unwrap_or(0) {
            b.extend([0xEF, 0xBB, 0xBF]);
        }
        b.extend(text.as_bytes());
        put(&dir.join("run-state"), &b);
    }
    for j in inp["jobs"].as_array().into_iter().flatten() {
        let o = json!({
            "id": j["id"], "seq": j["seq"], "kind": j.get("kind").unwrap_or(&json!("prompt")),
            "state": j["state"], "sessionId": j["sessionId"], "createdAt": j["createdAt"],
        });
        put(
            &dir.join("queue").join(format!("{}.json", s(&j["id"]))),
            o.to_string().as_bytes(),
        );
    }
}

/// `YYYY-MM-DDTHH:mm:ss.fffffff` and `Z` or an offset: an 'o' stamp.
fn is_stamp(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() != 28 && b.len() != 33 {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && b[10] == b'T'
        && digits(11..13)
        && b[13] == b':'
        && digits(14..16)
        && b[16] == b':'
        && digits(17..19)
        && b[19] == b'.'
        && digits(20..27)
        && (b.len() == 28 && b[27] == b'Z'
            || b.len() == 33
                && matches!(b[27], b'+' | b'-')
                && digits(28..30)
                && b[30] == b':'
                && digits(31..33))
}

fn is_guid(t: &str) -> bool {
    let p: Vec<&str> = t.split('-').collect();
    p.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(&p).all(|(n, x)| {
            x.len() == *n
                && x.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// How `hostPids` is written in the file, Get-NvOverlayRequestFile's
/// `"hostPids":(\[[^\]]*\]|[^,}]*)`.
fn host_pids_text(text: &str) -> Value {
    const KEY: &str = "\"hostPids\":";
    let Some(at) = text.find(KEY) else {
        return Value::Null;
    };
    let rest = &text[at + KEY.len()..];
    let end = if rest.starts_with('[') {
        rest.find(']').map_or(rest.len(), |i| i + 1)
    } else {
        rest.find([',', '}']).unwrap_or(rest.len())
    };
    json!(&rest[..end])
}

/// Get-NvOverlayRequestFile.
fn request_of(dir: &Path, fl: Flavour, case: &Case) -> Value {
    let text = fs::read_to_string(dir.join("open-request")).expect("the request was written");
    assert!(
        !text.starts_with('\u{FEFF}'),
        "{}: no BOM, JSON.parse takes none",
        case.name
    );
    let o: Map<String, Value> = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{}: open-request: {e}: {text}", case.name));
    let mut keys = Map::new();
    for (k, v) in &o {
        let v = match k.as_str() {
            "id" if is_guid(s(v)) => json!("<id>"),
            "at" if is_stamp(s(v)) => {
                let when = parse_stamp_in(s(v), fl, utc()).expect("`at` parses");
                assert_eq!(when, pinned(), "{}: `at` is the clock's", case.name);
                json!("<at>")
            }
            "earlier" => Value::Array(
                v.as_array()
                    .unwrap()
                    .iter()
                    .map(|e| {
                        Value::Object(
                            e.as_object()
                                .unwrap()
                                .iter()
                                .map(|(q, x)| {
                                    let x = if q == "at" {
                                        let when =
                                            parse_stamp_in(s(x), Flavour::Core, utc()).unwrap();
                                        json!((pinned() - when).num_seconds())
                                    } else {
                                        x.clone()
                                    };
                                    (q.clone(), x)
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            ),
            _ => v.clone(),
        };
        keys.insert(k.clone(), v);
    }
    keys.insert("<order>".into(), json!(o.keys().collect::<Vec<_>>()));
    keys.insert("<hostPidsText>".into(), host_pids_text(&text));
    Value::Object(keys)
}

fn pids(v: &Value) -> Vec<i32> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|p| p.as_i64().unwrap() as i32)
        .collect()
}

fn old_of(w: &str) -> Old {
    match w {
        "none" => Old::None,
        "held" => Old::Held,
        "other" => Old::Other,
        "live" => Old::Live,
        w => panic!("an old process '{w}'"),
    }
}

fn run(case: &Case, i: usize, fl: Flavour, rep: &mut Report) {
    let inp = &case.input;
    let dir = fresh(i, fl);
    make(inp, &dir);
    let req = dir.join("open-request");
    let lock = dir.join("signal.lock");
    let got = match s(&inp["kind"]) {
        "open" => {
            let host_pids = pids(&inp["hostPids"]);
            let file = inp["file"]
                .as_str()
                .filter(|f| !f.is_empty())
                .map(PathBuf::from);
            let r = Open {
                sid: s(&inp["sid"]),
                cwd: s(&inp["cwd"]),
                title: s(&inp["title"]),
                home: s(&inp["home"]),
                old: old_of(s(&inp["old"])),
                host_pids: &host_pids,
                file: file.as_deref(),
            };
            let _ = write_open(&req, &lock, &r, pinned(), utc(), fl);
            request_of(&dir, fl, case)
        }
        "watch" => {
            let host_pids = pids(&inp["hostPids"]);
            let r = Watch {
                sid: s(&inp["sid"]),
                cwd: s(&inp["cwd"]),
                title: s(&inp["title"]),
                home: s(&inp["home"]),
                job_id: s(&inp["jobId"]),
                seq: &inp["seq"],
                host_pids: &host_pids,
            };
            write_watch(&req, &lock, &r, pinned(), utc(), fl);
            request_of(&dir, fl, case)
        }
        "runState" => {
            let got = read_run_state(&dir.join("run-state"), fl).filter(|v| !v.is_null());
            json!({ "found": got.is_some(), "state": got })
        }
        "runHosts" => {
            let rs = Some(&inp["rs"]).filter(|v| !v.is_null());
            json!(run_hosts(rs, s(&inp["jobId"])))
        }
        "runningJob" => match running_job(&dir.join("queue"), s(&inp["sid"]), fl, utc()) {
            Some(j) => json!({ "found": true, "id": j["id"], "seq": j["seq"] }),
            None => json!({ "found": false, "id": null, "seq": null }),
        },
        k => panic!("{}: a kind '{k}'", case.name),
    };
    rep.check(case, fl, &got);
}

#[test]
fn overlay_request_matches_powershell() {
    let mut rep = Report::new("overlay-request");
    for (i, case) in load("overlay-request").iter().enumerate() {
        for fl in case.flavours() {
            run(case, i, fl, &mut rep);
        }
    }
    rep.finish();
}

/// The request is the file whole, as a first one: no `earlier`, with the
/// lock free again after it.
#[test]
fn a_request_leaves_the_lock_free_and_no_earlier() {
    let fl = Flavour::Desktop;
    let dir = fresh(9000, fl);
    let r = Open {
        sid: "s",
        cwd: "C:\\p",
        title: "t",
        home: "",
        old: Old::None,
        host_pids: &[],
        file: None,
    };
    let id = write_open(
        &dir.join("open-request"),
        &dir.join("signal.lock"),
        &r,
        pinned(),
        utc(),
        fl,
    );
    let v: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("open-request")).unwrap()).unwrap();
    // the id the chip waits on is the one in the file
    assert_eq!(v["id"], id);
    assert!(v.get("earlier").is_none());
    assert_eq!(v["home"], Value::Null);
    assert_eq!(v["busy"], Value::Null);
    assert_eq!(v["hostPids"], json!([]));
    assert!(
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("signal.lock"))
            .is_ok()
    );
}

/// A new chat's request: the keys in the order the extension's
/// `checkNewChat` reads them, none of an open's, no PowerShell twin (so no
/// vector), the lock free after it, and an `open` written after it carried in
/// `earlier`, in the order the requests were written.
#[test]
fn a_new_chat_request_has_its_own_keys_and_carries_an_open() {
    let fl = Flavour::Desktop;
    let dir = fresh(9001, fl);
    let (req, lock) = (dir.join("open-request"), dir.join("signal.lock"));
    let first = write_new(
        &req,
        &lock,
        &NewChat { cwd: r"C:\Proj" },
        pinned(),
        utc(),
        fl,
    );
    let text = fs::read_to_string(&req).unwrap();
    assert!(
        !text.starts_with('\u{FEFF}'),
        "no BOM, JSON.parse takes none"
    );
    let o: Map<String, Value> = serde_json::from_str(&text).unwrap();
    assert_eq!(
        o.keys().collect::<Vec<_>>(),
        ["id", "kind", "cwd", "at"],
        "{text}"
    );
    assert_eq!(o["id"], first);
    assert!(is_guid(&first));
    assert_eq!(o["kind"], "newchat");
    // the folder as the row has it, case kept
    assert_eq!(o["cwd"], r"C:\Proj");
    assert_eq!(parse_stamp_in(s(&o["at"]), fl, utc()).unwrap(), pinned());
    for k in [
        "sessionId",
        "title",
        "home",
        "busy",
        "oldProcess",
        "hostPids",
        "file",
        "earlier",
    ] {
        assert!(!o.contains_key(k), "{k}: {text}");
    }
    assert!(
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock)
            .is_ok(),
        "the lock is free"
    );

    // an open written after the first newchat is carried too: `earlier` keeps
    // the order the requests were written in (the open's stamp is older than
    // the newchat's, so this pins write order, not timestamp order)
    let r = Open {
        sid: "s",
        cwd: r"C:\p",
        title: "t",
        home: "",
        old: Old::None,
        host_pids: &[],
        file: None,
    };
    let open_id = write_open(&req, &lock, &r, pinned() - Duration::seconds(5), utc(), fl);
    let second = write_new(
        &req,
        &lock,
        &NewChat { cwd: r"C:\Proj" },
        pinned(),
        utc(),
        fl,
    );
    assert_ne!(second, first);
    let v: Value = serde_json::from_str(&fs::read_to_string(&req).unwrap()).unwrap();
    assert_eq!(v["id"], second);
    let earlier: Vec<&str> = v["earlier"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| s(&e["id"]))
        .collect();
    assert_eq!(earlier, [first.as_str(), open_id.as_str()]);
    // and the other way: a newchat carried under an open stays a newchat
    assert_eq!(v["earlier"][0]["kind"], "newchat");
    assert_eq!(v["earlier"][1]["kind"], "open");
}

/// A run's state by job: its own file, else the slot if it names the job,
/// the job's id in any case - and the hosts of `run_hosts` from it, not from
/// another job's slot.
#[test]
fn a_run_state_is_read_by_job() {
    let fl = Flavour::Desktop;
    let dir = fresh(9002, fl);
    let (own, slot) = (
        r#"{"jobId":"j1","phase":"running","hostPids":[4100]}"#,
        r#"{"jobId":"j2","phase":"running","hostPids":[4200]}"#,
    );
    put(&dir.join("run-state"), slot.as_bytes());
    // no file of its own, and the slot names another job: none
    assert_eq!(read_run_state_for(&dir, "j1", fl), None);
    put(&dir.join("run-states").join("j1.json"), own.as_bytes());
    let got = read_run_state_for(&dir, "j1", fl);
    assert_eq!(
        got.as_ref().map(|v| v["hostPids"].clone()),
        Some(json!([4100]))
    );
    assert_eq!(run_hosts(got.as_ref(), "j1"), vec![4100]);
    // the slot names it, no file: the slot, whatever the id's case
    let got = read_run_state_for(&dir, "J2", fl);
    assert_eq!(run_hosts(got.as_ref(), "J2"), vec![4200]);
    // a file that is no object is no run-state: the slot, if it names the job
    put(&dir.join("run-states").join("j2.json"), b"[1]");
    let got = read_run_state_for(&dir, "j2", fl);
    assert_eq!(run_hosts(got.as_ref(), "j2"), vec![4200]);
    // a byte-order mark, as Read-ChatRunState trims it
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend(own.as_bytes());
    put(&dir.join("run-states").join("j3.json"), &bom);
    assert!(read_run_state_for(&dir, "j3", fl).is_some());
}
