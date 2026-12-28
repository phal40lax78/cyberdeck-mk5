//! native/vectors/overlay-remove.json (tests/vectors/overlay-remove.ps1): the
//! panel's delete and archive, as the PowerShell step does them and the
//! host does them itself ([chatq_overlay_collect::remove]).
//!
//! A case's files are made under a folder of its own in CARGO_TARGET_TMPDIR,
//! which stands for the data folder, the Claude home at home/. The clock is
//! pinned, every registry entry is alive, and what Get-Process answers is
//! the case's `hosts` and `code`. An answer names a path as <D>/x, its
//! slashes forward and its stamps masked, as the generator masks them.
//!
//! A close request ([ask_close]) is answered by the seam `asked`, which writes
//! the case's `acks` (`stale` ones under another id) as a window would; the
//! request is kept and its `asked` shown with the id masked. The wait is the
//! case's `ackWait` ms, polled every 25 ms.
//!
//! Cases 9 and 10 of the arm (a prompt queued for the chat) are the step's:
//! they are checked to be sent there (`needs_step`), not run.
//!
//! Off Windows the made files and the index's paths have this system's
//! separators, and the cases with a file another process holds open are left
//! out: only Windows can refuse a move that way.

mod common;

use chatq_core::fsx::try_lock;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_in};
use chatq_overlay_collect::remove::store::{self, Reload, csv_records};
use chatq_overlay_collect::remove::{
    RemoveEnv, RemoveSeams, answer, claude_tab_label, close_tabs, deletable, guard, leftovers,
    needs_step, said,
};
use chatq_overlay_collect::types::Proc;
use chrono::{Duration, FixedOffset, TimeZone, Utc};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration as Wait;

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

fn has(v: &Value, k: &str) -> bool {
    v.get(k).is_some_and(|x| !x.is_null())
}

/// A case's folder, empty, and its name without a `\\?\` prefix.
fn fresh(i: usize, fl: Flavour) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-remove")
        .join(format!("{i}-{}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    fs::create_dir_all(&d).unwrap();
    let c = fs::canonicalize(&d).unwrap();
    PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\"))
}

fn at(dir: &Path, rel: &str) -> PathBuf {
    dir.join(common::native(rel))
}

fn put(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

/// FILETIME of a Unix time in ms.
fn filetime(ms: i64) -> u64 {
    u64::try_from(ms * 10_000 + 116_444_736_000_000_000).unwrap()
}

/// data/chat-index.csv, its paths under `{D}` this system's.
fn put_index(dir: &Path, t: &str) {
    let t = common::native_template(t, false).replace("{D}", &dir.to_string_lossy());
    put(&dir.join("chat-index.csv"), t.as_bytes());
}

/// Set-NvOverlayRemoveFiles: what a case's input names, under `dir`.
fn make(inp: &Value, dir: &Path, now: Instant) {
    fs::create_dir_all(dir.join("home").join("projects")).unwrap();
    for f in inp["files"].as_array().into_iter().flatten() {
        let p = at(dir, s(&f["path"]));
        if let Some(parts) = f.get("parts").and_then(Value::as_array) {
            let mut b = Vec::new();
            for x in parts {
                match x.get("fill").and_then(Value::as_u64) {
                    Some(n) => b.extend(std::iter::repeat_n(b'x', n as usize)),
                    None => b.extend(s(&x["text"]).as_bytes()),
                }
            }
            put(&p, &b);
        } else {
            put(&p, s(&f["text"]).as_bytes());
        }
    }
    for e in inp["registry"].as_array().into_iter().flatten() {
        let o = json!({
            "pid": e["pid"], "sessionId": e["sessionId"], "cwd": e["cwd"],
            "status": e["status"], "kind": e["kind"], "entrypoint": e["entrypoint"],
        });
        put(
            &dir.join("home")
                .join("sessions")
                .join(format!("{}.json", e["pid"])),
            o.to_string().as_bytes(),
        );
    }
    for t in inp["tabs"].as_array().into_iter().flatten() {
        put(
            &dir.join("open-tabs").join(s(&t["name"])),
            s(&t["text"]).as_bytes(),
        );
    }
    for j in inp["jobs"].as_array().into_iter().flatten() {
        let mut o = json!({
            "id": j["id"], "seq": j["seq"], "kind": "prompt", "state": j["state"],
            "sessionId": j["sessionId"], "title": j["title"], "createdAt": "2026-10-15T04:00:00.000Z",
        });
        if has(j, "auto") {
            o["auto"] = j["auto"].clone();
        }
        put(
            &dir.join("queue").join(format!("{}.json", s(&j["id"]))),
            o.to_string().as_bytes(),
        );
    }
    if let Some(t) = inp.get("index").and_then(Value::as_str) {
        put_index(dir, t);
    }
    if let Some(d) = inp.get("dest").and_then(Value::as_str) {
        put(
            &dir.join("archive")
                .join("claude")
                .join(d)
                .join("manifest.json"),
            b"{}",
        );
    }
    if let Some(before) = inp.get("before").and_then(Value::as_array) {
        let reqs: Vec<String> = before
            .iter()
            .map(|b| {
                let t = now - Duration::milliseconds((b["agoSec"].as_f64().unwrap() * 1000.0) as i64);
                format!(
                    "{{\"id\":\"{}\",\"kind\":\"deleted\",\"cwd\":\"C:\\\\p\",\"title\":\"old\",\"busy\":false,\"away\":null,\"at\":\"{}\"}}",
                    s(&b["id"]),
                    stamp_in(t, utc())
                )
            })
            .collect();
        let text = match reqs.as_slice() {
            [one] => one.clone(),
            many => {
                let (last, early) = many.split_last().unwrap();
                format!(
                    "{},\"earlier\":[{}]}}",
                    last.trim_end_matches('}'),
                    early.join(",")
                )
            }
        };
        put(&dir.join("reload-request"), text.as_bytes());
    }
}

/// The seams a case's `hosts` and `code` make: Get-Process of the generator.
fn seams(inp: &Value, real: bool, dir: &Path) -> (RemoveSeams, Arc<Mutex<Option<Value>>>) {
    let mut procs = Vec::new();
    for h in inp["hosts"].as_array().into_iter().flatten() {
        procs.push(Proc {
            pid: h["pid"].as_u64().unwrap() as u32,
            parent: 0,
            name: "exthost".into(),
            created: h["startMs"].as_i64().map(filetime),
        });
    }
    if inp["code"].as_bool() == Some(true) {
        procs.push(Proc {
            pid: 1,
            parent: 0,
            name: "Code".into(),
            created: None,
        });
    }
    let acks = inp["acks"].as_array().cloned().unwrap_or_default();
    let kept = Arc::new(Mutex::new(None));
    let store = kept.clone();
    let ack_dir = dir.join("close-ack");
    let asked = move |req: &Value| {
        *store.lock().unwrap() = Some(req.clone());
        for a in &acks {
            let id = if a["stale"].as_bool() == Some(true) {
                "stale"
            } else {
                s(&req["id"])
            };
            let o = json!({ "id": id, "answer": a["answer"], "at": "2026-10-15T05:00:00.000Z" });
            put(
                &ack_dir.join(format!("{}.json", a["pid"])),
                o.to_string().as_bytes(),
            );
        }
    };
    let sm = RemoveSeams {
        procs: Arc::new(move || Some(procs.clone())),
        alive: Some(Arc::new(|_| true)),
        now: if real {
            Arc::new(Utc::now)
        } else {
            Arc::new(pinned)
        },
        asked: Some(Arc::new(asked)),
        bin: Arc::new(guard::remove),
    };
    (sm, kept)
}

fn env_of(inp: &Value, dir: &Path, fl: Flavour) -> RemoveEnv {
    RemoveEnv {
        close_wait: Wait::from_millis(inp["ackWait"].as_u64().unwrap_or(300)),
        close_poll: Wait::from_millis(25),
        ..RemoveEnv::new(dir, dir.join("home"), fl, utc())
    }
}

// --- the answer ---------------------------------------------------------------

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

/// ConvertTo-NvOverlayRemoveNorm.
fn norm(v: &Value, dir: &Path) -> Value {
    match v {
        Value::String(t) => {
            if is_stamp(t) {
                return json!("<o>");
            }
            let d = dir.to_string_lossy();
            let t = if t.len() >= d.len()
                && t.get(..d.len()).is_some_and(|h| h.eq_ignore_ascii_case(&d))
            {
                format!("<D>{}", &t[d.len()..])
            } else {
                t.clone()
            };
            json!(t.replace('\\', "/"))
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| norm(x, dir)).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, x)| (k.clone(), norm(x, dir))).collect())
        }
        x => x.clone(),
    }
}

/// Get-NvOverlayRemoveTree. A path is its components joined by `/`, never its
/// text with `\` rewritten: off Windows a `\` is part of a name, so an archived
/// file named `files\0-x` must not pass for `files/0-x`. On Windows `\` is a
/// separator and the two are one path, so only a run off Windows can see that.
fn tree(dir: &Path) -> Value {
    fn walk(d: &Path, root: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, root, out);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                if !(rel.starts_with("logs")
                    || rel.starts_with("signal.lock")
                    || rel.starts_with("index.lock"))
                {
                    out.push(rel);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort_by_key(|r| r.to_lowercase());
    json!(out)
}

fn read_text(p: &Path) -> Option<String> {
    let b = fs::read(p).ok()?;
    let t = String::from_utf8_lossy(&b).into_owned();
    Some(t.trim_start_matches('\u{FEFF}').to_string())
}

/// Get-NvOverlayRemoveIndex: Import-Csv's rows as Path, Id, Title; null for
/// no file.
fn index_rows(dir: &Path) -> Value {
    let Some(t) = read_text(&dir.join("chat-index.csv")) else {
        return Value::Null;
    };
    let recs = csv_records(&t);
    let Some((head, rows)) = recs.split_first() else {
        return json!([]);
    };
    let col = |n: &str| head.fields.iter().position(|f| f.eq_ignore_ascii_case(n));
    let rows: Vec<Value> = rows
        .iter()
        .filter(|r| !r.blank())
        .map(|r| {
            let f = |n: &str| {
                col(n)
                    .and_then(|i| r.fields.get(i))
                    .cloned()
                    .unwrap_or_default()
            };
            json!({ "Path": f("Path"), "Id": f("Id"), "Title": f("Title") })
        })
        .collect();
    norm(&json!(rows), dir)
}

/// Get-NvOverlayRemoveReload.
fn reload_of(dir: &Path) -> Value {
    let Some(t) = read_text(&dir.join("reload-request")) else {
        return Value::Null;
    };
    let o: Map<String, Value> =
        serde_json::from_str(&t).unwrap_or_else(|e| panic!("reload-request: {e}: {t}"));
    let mut keys = Map::new();
    for (k, v) in &o {
        let v = if k == "earlier" {
            Value::Array(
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
                                        json!((pinned() - when).num_milliseconds() as f64 / 1000.0)
                                            .as_f64()
                                            .map(|f| json!(f.round() as i64))
                                            .unwrap()
                                    } else {
                                        x.clone()
                                    };
                                    (q.clone(), x)
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            )
        } else if k == "id" && is_guid(s(v)) {
            json!("<guid>")
        } else {
            v.clone()
        };
        keys.insert(k.clone(), v);
    }
    keys.insert("<order>".into(), json!(o.keys().collect::<Vec<_>>()));
    norm(&Value::Object(keys), dir)
}

/// The close request the seam kept, its id masked, or null.
fn asked_of(kept: &Mutex<Option<Value>>, dir: &Path) -> Value {
    match kept.lock().unwrap().clone() {
        Some(mut v) => {
            v["id"] = json!("<guid>");
            norm(&v, dir)
        }
        None => Value::Null,
    }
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

/// The manifest of the one archived chat, or null.
fn manifest_of(dir: &Path) -> Value {
    let mut out = Value::Null;
    for d in fs::read_dir(dir.join("archive").join("claude"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Some(t) = read_text(&d.path().join("manifest.json")) {
            out = norm(&serde_json::from_str(&t).unwrap(), dir);
        }
    }
    out
}

fn tomb_of(dir: &Path) -> Value {
    let lines: Vec<Value> = read_text(&dir.join("rewritten.txt"))
        .unwrap_or_default()
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
        .filter_map(|l| l.split_once('\t'))
        .map(|(_, p)| json!(format!("<o>\t{}", norm(&json!(p), dir).as_str().unwrap())))
        .collect();
    json!(lines)
}

/// Holds a file open for reading only: it cannot be removed or moved, as
/// another process's open does.
#[cfg(windows)]
fn hold(inp: &Value, dir: &Path) -> Option<File> {
    use std::os::windows::fs::OpenOptionsExt;
    let rel = inp.get("hold")?.as_str()?;
    Some(
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(at(dir, rel))
            .unwrap(),
    )
}

/// Never asked for: [run] leaves those cases out.
#[cfg(not(windows))]
fn hold(_: &Value, _: &Path) -> Option<File> {
    None
}

fn lock(inp: &Value, dir: &Path) -> Option<File> {
    inp["lock"].as_bool().filter(|b| *b)?;
    Some(try_lock(&dir.join("signal.lock")).unwrap())
}

fn run(case: &Case, i: usize, fl: Flavour, rep: &mut Report) {
    let inp = &case.input;
    if !cfg!(windows) && has(inp, "hold") {
        return;
    }
    let kind = case.name.split([':', ' ']).next().unwrap();
    let got = match kind {
        "deletable" => json!(deletable(Some(&inp["row"]))),
        "say" => {
            let word = if inp["archive"].as_bool().unwrap() {
                "archive"
            } else {
                "delete"
            };
            let warn = inp["warn"].as_bool().unwrap_or(false);
            let m = said(
                word,
                "",
                inp["done"].as_bool().unwrap(),
                warn,
                s(&inp["say"]),
            );
            json!({
                "kind": m["said"], "text": m["text"], "tone": m["tone"],
                "keep": m["ms"].as_i64().unwrap() / 1000,
            })
        }
        "label" => json!(claude_tab_label(s(&inp["title"]))),
        _ => {
            let real = inp["real"].as_bool() == Some(true);
            let dir = fresh(i, fl);
            make(inp, &dir, if real { Utc::now() } else { pinned() });
            let env = env_of(inp, &dir, fl);
            let (sm, asked) = seams(inp, real, &dir);
            let sid = |n: i64| format!("aaaaaaaa-0000-4000-8000-{n:012x}");
            let transcript = |n: i64| {
                dir.join("home")
                    .join("projects")
                    .join("C--p-hc")
                    .join(format!("{}.jsonl", sid(n)))
            };
            match kind {
                "leftovers" => {
                    let l = leftovers::of(
                        &transcript(inp["n"].as_i64().unwrap()),
                        &dir.join("home"),
                        fl,
                    );
                    let l: Vec<Value> = l.iter().map(|p| json!(p.to_string_lossy())).collect();
                    json!({ "items": norm(&Value::Array(l), &dir) })
                }
                "closetabs" => {
                    let tabs = close_tabs(
                        &env,
                        &sm,
                        &sid(inp["n"].as_i64().unwrap()),
                        s(&inp["title"]),
                    )
                    .unwrap_or_else(|e| panic!("{}: {e}", case.name));
                    let mut left: Vec<String> = fs::read_dir(dir.join("open-tabs"))
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect();
                    left.sort_by_key(|n| n.to_lowercase());
                    json!({ "tabs": norm(&Value::Array(tabs), &dir), "left": left })
                }
                "reload" => {
                    if let Some(raw) = inp.get("raw").and_then(Value::as_str) {
                        put(&dir.join("reload-request"), raw.as_bytes());
                    }
                    let _lock = lock(inp, &dir);
                    let r = Reload {
                        kind: s(&inp["rkind"]),
                        cwd: s(&inp["cwd"]),
                        title: s(&inp["title"]),
                        busy: inp["busy"].as_bool().unwrap(),
                        close_tabs: inp["closeTabs"].as_array().cloned().unwrap_or_default(),
                    };
                    store::write_reload(
                        &env.reload_path,
                        &env.signal_lock,
                        &r,
                        (sm.now)(),
                        utc(),
                        fl,
                    );
                    reload_of(&dir)
                }
                "index" => {
                    if let Some(t) = inp.get("text").and_then(Value::as_str) {
                        put_index(&dir, t);
                    }
                    let before = fs::read(dir.join("chat-index.csv")).ok();
                    store::drop_index_row(&env.index_path, &transcript(inp["n"].as_i64().unwrap()));
                    let after = fs::read(dir.join("chat-index.csv")).ok();
                    json!({ "same": before == after, "rows": index_rows(&dir) })
                }
                "remove" => {
                    let row = Some(&inp["row"]).filter(|r| !r.is_null());
                    if case.name.starts_with("remove 9:") || case.name.starts_with("remove 10:") {
                        let sidv = row.map(|r| s(&r["sessionId"]).to_string()).unwrap();
                        assert!(
                            needs_step(&env.queue_dir, fl, &sidv),
                            "{}: the step's, with a prompt queued",
                            case.name
                        );
                        rep.pass();
                        return;
                    }
                    let _hold = hold(inp, &dir);
                    let _lock = lock(inp, &dir);
                    let mut log = Vec::new();
                    let a = answer(s(&inp["verb"]), row, &env, &sm, &mut |l| log.push(l));
                    let a = match a {
                        Ok(a) => a,
                        Err(e) => {
                            rep.fail(case, fl, format!("an error: {e}"));
                            return;
                        }
                    };
                    let say: Vec<Value> = a.say.into_iter().map(Value::Object).collect();
                    json!({
                        "done": a.done,
                        "say": norm(&Value::Array(say), &dir),
                        "files": tree(&dir),
                        "tomb": tomb_of(&dir),
                        "index": index_rows(&dir),
                        // jobs.log is the step's
                        "jobsLog": [],
                        "reload": reload_of(&dir),
                        "asked": asked_of(&asked, &dir),
                        "manifest": manifest_of(&dir),
                        "log": log.iter().map(|l| json!({ "text": l, "always": true })).collect::<Vec<_>>(),
                    })
                }
                k => panic!("{}: a kind '{k}'", case.name),
            }
        }
    };
    rep.check(case, fl, &got);
}

#[test]
fn overlay_remove_matches_powershell() {
    let mut rep = Report::new("overlay-remove");
    for (i, case) in load("overlay-remove").iter().enumerate() {
        for fl in case.flavours() {
            run(case, i, fl, &mut rep);
        }
    }
    rep.finish();
}

/// No process table is no knowledge of what works: the verb is refused as an
/// error (an unfinished delete), the chat's files untouched - never an empty
/// live list that skips the working, terminal and queued-prompt refusals.
#[test]
fn a_process_table_that_will_not_read_refuses_the_verb() {
    let fl = Flavour::Core;
    let dir = fresh(9000, fl);
    let sid = "aaaaaaaa-0000-4000-8000-000000000001";
    let inp = json!({
        "files": [{ "path": format!("home/projects/C--p-hc/{sid}.jsonl"), "text": "{}\n" }],
        // a registry entry whose process is not alive on this machine
        "registry": [{ "pid": 4_000_000, "sessionId": sid, "cwd": "C:/p/hc",
            "status": "busy", "kind": "interactive", "entrypoint": "claude-vscode" }],
    });
    make(&inp, &dir, pinned());
    let env = env_of(&inp, &dir, fl);
    let sm = RemoveSeams {
        procs: Arc::new(|| None),
        alive: None,
        now: Arc::new(pinned),
        asked: None,
        bin: Arc::new(guard::remove),
    };
    let row = json!({ "key": "k1", "kind": "session", "sessionId": sid, "status": "idle",
        "where": "panel", "cwd": "C:/p/hc", "title": "t" });
    let transcript = dir
        .join("home")
        .join("projects")
        .join("C--p-hc")
        .join(format!("{sid}.jsonl"));
    for verb in ["delete k1", "archive k1"] {
        let r = answer(verb, Some(&row), &env, &sm, &mut |_| {});
        assert!(r.is_err(), "{verb}: {r:?}");
        assert!(transcript.exists(), "{verb}: the chat stays");
    }
}

/// An Antigravity chat is kept here: chatrm deletes it through agy (1.6.8),
/// which this verb does not (DEFERRED.md, "The overlay's delete chip:
/// Claude chats only"). The verb finds no Claude transcript for its id and
/// touches no file of the chat's store, even one the id would name.
#[test]
fn an_antigravity_row_is_kept_and_its_store_untouched() {
    let fl = Flavour::Core;
    let dir = fresh(9001, fl);
    let sid = "6d758741-54bb-442e-98da-4c04cf254459";
    let inp = json!({
        "files": [{ "path": format!("agy/antigravity-cli/brain/{sid}/.system_generated/logs/transcript.jsonl"),
            "text": "{}\n" }],
    });
    make(&inp, &dir, pinned());
    let env = env_of(&inp, &dir, fl);
    let sm = RemoveSeams {
        procs: Arc::new(|| Some(Vec::new())),
        alive: None,
        now: Arc::new(pinned),
        asked: None,
        bin: Arc::new(guard::remove),
    };
    let row = json!({ "key": "k1", "kind": "session", "provider": "antigravity", "sessionId": sid,
        "status": "idle", "where": "panel", "cwd": "C:/p/hc", "title": "t" });
    let transcript = dir
        .join("agy")
        .join("antigravity-cli")
        .join("brain")
        .join(sid)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");
    assert!(transcript.exists(), "planted");
    for verb in ["delete k1", "archive k1"] {
        let r = answer(verb, Some(&row), &env, &sm, &mut |_| {}).expect("answered");
        assert!(!r.done, "{verb}: kept");
        assert!(transcript.exists(), "{verb}: the chat stays");
    }
}

/// The queue folder's job files of a case: a parked job, one waiting to run,
/// and one of another chat.
fn job_inp(sid: &str, with_chat: bool) -> Value {
    let job = |id: &str, seq: u32, state: &str, sess: &str| {
        json!({ "path": format!("queue/{id}.json"),
            "text": json!({ "id": id, "seq": seq, "state": state, "sessionId": sess,
                "title": "t", "promptFile": "" }).to_string() })
    };
    let mut files = vec![
        job("20261208-025821-0001", 1, "needs-input", sid),
        job("20261208-025821-0002", 2, "failed", sid),
        job("20261208-025821-0003", 3, "queued", sid),
        job("20261208-025821-0004", 4, "needs-input", "other"),
    ];
    if with_chat {
        files.push(json!({ "path": format!("home/projects/C--p-hc/{sid}.jsonl"), "text": "{}\n" }));
    }
    json!({ "files": files })
}

/// A VS Code task's row never reaches a chat's files: not with the id of a
/// chat on it, not under a parked job's key.
#[test]
fn a_task_row_deletes_and_archives_nothing() {
    let fl = Flavour::Core;
    let dir = fresh(9005, fl);
    let sid = "aaaaaaaa-0000-4000-8000-000000000004";
    let inp = job_inp(sid, true);
    make(&inp, &dir, pinned());
    let env = env_of(&inp, &dir, fl);
    let transcript = dir.join(format!("home/projects/C--p-hc/{sid}.jsonl"));
    let job = dir.join("queue").join("20261208-025821-0001.json");
    for key in ["t:7:1", "j:20261208-025821-0001"] {
        let row = json!({ "key": key, "kind": "task", "sessionId": sid, "status": "queued",
            "cwd": "C:/p/hc", "title": "Install" });
        for op in ["delete", "archive"] {
            let verb = format!("{op} {key}");
            let r = answer(&verb, Some(&row), &env, &quiet(), &mut |_| {}).expect("answered");
            assert!(!r.done, "{verb}");
            let said = json!(r.say).to_string();
            assert!(
                said.contains("a VS Code task, not a chat"),
                "{verb}: {said}"
            );
            assert!(transcript.exists() && job.exists(), "{verb}: files stay");
        }
    }
}

fn quiet() -> RemoveSeams {
    RemoveSeams {
        procs: Arc::new(|| Some(Vec::new())),
        alive: None,
        now: Arc::new(pinned),
        asked: None,
        bin: Arc::new(guard::remove),
    }
}

/// A delete that went through also drops the chat's parked jobs
/// (needs-input, failed), and only those: a queued one is the step's, another
/// chat's stays.
#[test]
fn a_delete_drops_the_chats_parked_jobs() {
    let fl = Flavour::Core;
    let dir = fresh(9002, fl);
    let sid = "aaaaaaaa-0000-4000-8000-000000000002";
    let inp = job_inp(sid, true);
    make(&inp, &dir, pinned());
    let env = env_of(&inp, &dir, fl);
    let row = json!({ "key": "k1", "kind": "session", "sessionId": sid, "status": "idle",
        "where": "panel", "cwd": "C:/p/hc", "title": "t" });
    let r = answer("delete k1", Some(&row), &env, &quiet(), &mut |_| {}).expect("answered");
    assert!(r.done, "deleted");
    let q = dir.join("queue");
    assert!(
        !q.join("20261208-025821-0001.json").exists(),
        "needs-input goes"
    );
    assert!(!q.join("20261208-025821-0002.json").exists(), "failed goes");
    assert!(q.join("20261208-025821-0003.json").exists(), "queued stays");
    assert!(
        q.join("20261208-025821-0004.json").exists(),
        "another chat's stays"
    );
}

/// A deleted chat's transcript and what it leaves go through the seam that is
/// the Recycle Bin outside a test. A transcript it does not take is kept with
/// all it has, never removed another way; a leftover it does not take is
/// removed.
#[test]
fn a_delete_goes_to_the_bin_and_a_kept_transcript_keeps_all() {
    let fl = Flavour::Core;
    let sid = "aaaaaaaa-0000-4000-8000-000000000006";
    let inp = json!({ "files": [
        { "path": format!("home/projects/C--p-hc/{sid}.jsonl"), "text": "{}\n" },
        { "path": format!("home/projects/C--p-hc/{sid}/subagents/a.jsonl"), "text": "{}\n" },
    ] });
    let row = json!({ "key": "k1", "kind": "session", "sessionId": sid, "status": "idle",
        "where": "panel", "cwd": "C:/p/hc", "title": "t" });
    for (n, takes_file) in [(9006, true), (9007, false)] {
        let dir = fresh(n, fl);
        make(&inp, &dir, pinned());
        let env = env_of(&inp, &dir, fl);
        let transcript = dir.join(format!("home/projects/C--p-hc/{sid}.jsonl"));
        let sidecar = transcript.with_extension("");
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        let sm = RemoveSeams {
            bin: Arc::new(move |p, roots| {
                log.lock().unwrap().push(p.to_path_buf());
                if takes_file && p.is_file() {
                    return guard::remove(p, roots);
                }
                Err(std::io::Error::other("not taken"))
            }),
            ..quiet()
        };
        let r = answer("delete k1", Some(&row), &env, &sm, &mut |_| {}).expect("answered");
        assert_eq!(r.done, takes_file);
        assert_eq!(transcript.exists(), !takes_file);
        assert_eq!(sidecar.exists(), !takes_file);
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), if takes_file { 2 } else { 1 }, "{asked:?}");
    }
}

/// A delete the panel refuses (the chat is busy) and an archive (not a
/// delete) drop no job: the parked jobs' files stay, the failed job's too.
#[test]
fn a_refused_delete_and_an_archive_drop_no_job() {
    let fl = Flavour::Core;
    let dir = fresh(9004, fl);
    let sid = "aaaaaaaa-0000-4000-8000-000000000004";
    let inp = job_inp(sid, true);
    make(&inp, &dir, pinned());
    let env = env_of(&inp, &dir, fl);
    let q = dir.join("queue");
    let row = |status: &str| {
        json!({ "key": "k1", "kind": "session", "sessionId": sid, "status": status,
            "where": "panel", "cwd": "C:/p/hc", "title": "t" })
    };
    let kept = |what: &str| {
        for n in ["0001", "0002", "0003", "0004"] {
            let f = q.join(format!("20261208-025821-{n}.json"));
            assert!(f.exists(), "{what}: job {n} stays");
        }
    };
    let r = answer("delete k1", Some(&row("busy")), &env, &quiet(), &mut |_| {}).expect("answered");
    assert!(!r.done, "a busy chat is kept");
    kept("a refused delete");
    let r = answer(
        "archive k1",
        Some(&row("idle")),
        &env,
        &quiet(),
        &mut |_| {},
    )
    .expect("answered");
    assert!(r.done, "archived");
    kept("an archive");
}

/// A kept delete (the chat is not on disk) drops no job, and an archive is
/// not a delete.
#[test]
fn a_job_row_whose_chat_is_gone_removes_the_job() {
    let fl = Flavour::Core;
    let dir = fresh(9003, fl);
    let sid = "aaaaaaaa-0000-4000-8000-000000000003";
    let inp = job_inp(sid, false);
    make(&inp, &dir, pinned());
    let env = env_of(&inp, &dir, fl);
    let q = dir.join("queue");
    let row = |id: &str| {
        json!({ "key": format!("j:{id}"), "kind": "job", "sessionId": sid, "status": "needs-input",
            "where": "", "cwd": "C:/p/hc", "title": "t" })
    };
    // a session row of the gone chat is kept, as it was: no job is touched
    let sess = json!({ "key": "k1", "kind": "session", "sessionId": sid, "status": "idle",
        "where": "panel", "cwd": "C:/p/hc", "title": "t" });
    let r = answer("delete k1", Some(&sess), &env, &quiet(), &mut |_| {}).expect("answered");
    assert!(!r.done, "kept");
    assert!(
        q.join("20261208-025821-0001.json").exists(),
        "a kept delete drops no job"
    );
    // the job row's bin removes the job
    let id = "20261208-025821-0001";
    let r = answer(
        &format!("delete j:{id}"),
        Some(&row(id)),
        &env,
        &quiet(),
        &mut |_| {},
    )
    .expect("answered");
    assert!(r.done, "the job is removed");
    assert!(!q.join(format!("{id}.json")).exists(), "its file is gone");
    assert!(
        q.join("20261208-025821-0002.json").exists(),
        "the other job stays"
    );
    // a queued job is not one this removes
    let id = "20261208-025821-0003";
    let r = answer(
        &format!("delete j:{id}"),
        Some(&row(id)),
        &env,
        &quiet(),
        &mut |_| {},
    )
    .expect("answered");
    assert!(!r.done, "a queued job is kept");
    assert!(q.join(format!("{id}.json")).exists());
}
