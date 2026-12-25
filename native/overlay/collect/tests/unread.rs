//! native/vectors/overlay-unread.json (tests/vectors/overlay-unread.ps1)
//! against unread.rs, tabs.rs and reloads.rs: the unread marks and chains
//! over scripted passes, the host files read from a real folder (the files
//! PowerShell removed are removed here too, after each look, as the shadow
//! leaves them for PowerShell to), the Reloads block, and the TabsAt rule.

mod common;

use chatq_core::json::to_ps_string;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::reloads::{self, ReloadState};
use chatq_overlay_collect::tabs::{self, HostFilesCache, TabsCache};
use chatq_overlay_collect::types::{Entry, OpenTab, Pass, Proc, ReloadAsk, Seams};
use chatq_overlay_collect::unread::{UnreadState, update_unread};
use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const EPOCH_TICKS: i64 = 116_444_736_000_000_000;

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn base() -> Instant {
    DateTime::parse_from_rfc3339("2026-03-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn at(sec: &Value) -> Instant {
    base() + TimeDelta::milliseconds((sec.as_f64().unwrap() * 1000.0).round() as i64)
}

fn ft_of_ms(ms: i64) -> u64 {
    (ms * 10_000 + EPOCH_TICKS) as u64
}

fn sorted(mut v: Vec<String>) -> Value {
    v.sort();
    json!(v)
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// Seams whose process table and window in front a test sets, counting
/// how often each is asked.
struct Fake {
    procs: Rc<RefCell<Option<Vec<Proc>>>>,
    front: Rc<Cell<i32>>,
    table_calls: Rc<Cell<i32>>,
    front_calls: Rc<Cell<i32>>,
    seams: Seams,
}

fn fake() -> Fake {
    let procs: Rc<RefCell<Option<Vec<Proc>>>> = Rc::default();
    let front: Rc<Cell<i32>> = Rc::default();
    let table_calls: Rc<Cell<i32>> = Rc::default();
    let front_calls: Rc<Cell<i32>> = Rc::default();
    let mut seams = Seams::real();
    {
        let (p, c) = (procs.clone(), table_calls.clone());
        seams.procs = Box::new(move || {
            c.set(c.get() + 1);
            p.borrow().clone()
        });
        let (f, c) = (front.clone(), front_calls.clone());
        seams.foreground = Box::new(move || {
            c.set(c.get() + 1);
            f.get()
        });
    }
    Fake {
        procs,
        front,
        table_calls,
        front_calls,
        seams,
    }
}

/// `[string]$p.Name -replace '\.exe$', ''`
fn strip_exe(n: &str) -> String {
    match n.len().checked_sub(4) {
        Some(i) if n.get(i..).is_some_and(|e| e.eq_ignore_ascii_case(".exe")) => n[..i].to_string(),
        _ => n.to_string(),
    }
}

fn raw(v: &Value) -> Option<Value> {
    (!v.is_null()).then(|| v.clone())
}

fn run_unread(input: &Value) -> Value {
    let f = fake();
    let mut st = UnreadState::default();
    let mut out = Vec::new();
    for p in arr(&input["passes"]) {
        f.table_calls.set(0);
        f.front_calls.set(0);
        f.front.set(p["foreground"].as_i64().unwrap() as i32);
        *f.procs.borrow_mut() = p["procs"].as_array().map(|l| {
            l.iter()
                .map(|x| Proc {
                    pid: x["pid"].as_u64().unwrap() as u32,
                    parent: x["parent"].as_u64().unwrap() as u32,
                    name: strip_exe(x["name"].as_str().unwrap()),
                    created: x["start"].as_str().map(|s| {
                        let t = DateTime::parse_from_rfc3339(s).unwrap();
                        ft_of_ms(t.timestamp_millis())
                    }),
                })
                .collect()
        });
        let live: Vec<Entry> = arr(&p["live"])
            .iter()
            .map(|e| Entry {
                session_id: to_ps_string(Some(&e["sessionId"])),
                // `[int]$e.pid`: a -5 the generator's call passes as a string
                pid: match &e["pid"] {
                    Value::String(s) => s.parse().unwrap(),
                    v => v.as_i64().unwrap() as i32,
                },
                proc_start: raw(&e["procStart"]),
                started_at: raw(&e["startedAt"]),
                status: to_ps_string(Some(&e["status"])),
                ..Entry::default()
            })
            .collect();
        // a pass's VS Code tabs, where it has them: { sessionId, front }
        let tabs: Vec<OpenTab> = p
            .get("tabs")
            .map(arr)
            .unwrap_or_default()
            .iter()
            .map(|t| OpenTab {
                session_id: to_ps_string(Some(&t["sessionId"])),
                front: t["front"].as_bool().unwrap(),
                shared: t.get("shared").and_then(Value::as_bool).unwrap_or(false),
                ..OpenTab::default()
            })
            .collect();
        update_unread(&mut st, &live, &tabs, &f.seams);
        for s in arr(&p["clear"]) {
            st.unread.remove(s.as_str().unwrap());
        }
        // the row menu's Mark unread
        for s in p.get("mark").map(arr).unwrap_or_default() {
            st.unread.insert(s.as_str().unwrap(), ());
        }
        out.push(json!({
            "unread": sorted(st.unread.keys().map(str::to_string).collect()),
            "chains": sorted(st.chains.iter().map(|(k, c)| {
                format!("{k}={}", c.iter().map(i32::to_string).collect::<Vec<_>>().join(">"))
            }).collect()),
            "lastStatus": sorted(st.last_status.iter().map(|(k, v)| format!("{k}={v}")).collect()),
            "tableCalls": f.table_calls.get(),
            "frontCalls": f.front_calls.get(),
        }));
    }
    Value::Array(out)
}

fn names(dir: &Path) -> Vec<String> {
    match std::fs::read_dir(dir) {
        Ok(l) => l
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn run_hostfiles(case: &Case, index: usize, fl: Flavour) -> Value {
    let input = &case.input;
    let dir: PathBuf = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-unread")
        .join(format!("{index}-{fl:?}"));
    let _ = std::fs::remove_dir_all(&dir);
    if input["folder"].as_bool().unwrap() {
        std::fs::create_dir_all(&dir).unwrap();
    }
    let f = fake();
    *f.procs.borrow_mut() = Some(Vec::new());
    let mut cache = HostFilesCache::default();
    let tabs_mode = input["mode"] == "tabs";
    let windows_mode = input["mode"] == "windows";
    let mut out = Vec::new();
    for lk in arr(&input["looks"]) {
        if let Some(hs) = lk.get("hosts") {
            *f.procs.borrow_mut() = Some(
                arr(hs)
                    .iter()
                    .map(|h| Proc {
                        pid: h["pid"].as_u64().unwrap() as u32,
                        name: "Code".into(),
                        created: h["startMs"].as_i64().map(ft_of_ms),
                        ..Proc::default()
                    })
                    .collect(),
            );
        }
        for w in lk.get("write").map(arr).unwrap_or_default() {
            let bytes = match w.get("hex") {
                Some(h) => common::hex(h.as_str().unwrap()),
                None => w["text"].as_str().unwrap().as_bytes().to_vec(),
            };
            std::fs::write(dir.join(w["name"].as_str().unwrap()), bytes).unwrap();
        }
        let wall = zone().wall(at(&lk["atSec"]));
        let (list, error, gone) = if tabs_mode {
            let (r, gone) = tabs::read_open_tabs(&dir, &mut cache, wall, fl, zone(), &f.seams);
            let (list, err) = match r {
                Ok(t) => (
                    t.iter()
                        .map(|t| {
                            let mut o = json!({ "SessionId": t.session_id, "Cwd": t.cwd, "Label": t.label,
                                "Window": t.window, "HostPid": t.host_pid, "Front": t.front });
                            if t.shared {
                                o["Shared"] = json!(true);
                            }
                            // a watch tab's own fields, left out where empty
                            // or none (the generator's hostfiles output)
                            for (k, v) in [
                                ("Provider", &t.provider),
                                ("Job", &t.job),
                                ("State", &t.state),
                                ("Title", &t.title),
                            ] {
                                if !v.is_empty() {
                                    o[k] = json!(v);
                                }
                            }
                            if let Some(e) = t.ended_at {
                                o["EndedAt"] = json!(e);
                            }
                            o
                        })
                        .collect(),
                    None,
                ),
                Err(e) => (Vec::new(), Some(e)),
            };
            (Value::Array(list), err, gone)
        } else if windows_mode {
            // Read-ChatOpenWindows: the same read, its folders instead of its tabs
            let r = tabs::read_host_files(&dir, &mut cache, wall, fl, zone(), &f.seams);
            match r.error {
                None => (
                    Value::Array(
                        tabs::windows_of(&r.files)
                            .iter()
                            .map(|w| json!({ "Window": w.window, "Cwd": w.cwd }))
                            .collect(),
                    ),
                    None,
                    r.would_remove,
                ),
                Some(e) => (json!([]), Some(e), r.would_remove),
            }
        } else {
            let (r, gone) =
                reloads::read_reload_pending(&dir, &mut cache, wall, fl, zone(), &f.seams);
            match r {
                Ok(a) => (reloads::reload_json(&a), None, gone),
                Err(e) => (json!([]), Some(e), gone),
            }
        };
        let removed: Vec<String> = gone
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        for p in &gone {
            std::fs::remove_file(p).unwrap();
        }
        assert!(
            removed.iter().all(|n| !names(&dir).contains(n)),
            "a file reported twice"
        );
        out.push(json!({ "out": list, "removed": sorted(removed), "error": error }));
    }
    let _ = std::fs::remove_dir_all(&dir);
    Value::Array(out)
}

fn run_reloads(input: &Value) -> Value {
    let mut st = ReloadState::default();
    let mut pending: Result<Vec<ReloadAsk>, String> = Ok(Vec::new());
    let mut out = Vec::new();
    for p in arr(&input["passes"]) {
        let now = zone().wall(at(&p["atSec"]));
        if let Some(r) = p.get("reloads") {
            pending = match r {
                Value::String(_) => Err("the pending folder broke".into()),
                v => Ok(serde_json::from_value(v.clone()).unwrap()),
            };
        }
        for a in p.get("answer").map(arr).unwrap_or_default() {
            let ago = TimeDelta::seconds(a["agoSec"].as_i64().unwrap());
            st.answered.insert(a["key"].as_str().unwrap(), now - ago);
        }
        let read = Cell::new(false);
        let log = reloads::select_reloads(&mut st, now, |_| {
            read.set(true);
            (pending.clone(), Vec::new())
        });
        let ages = |m: &chatq_overlay_collect::types::CiMap<chrono::NaiveDateTime>| {
            sorted(
                m.iter()
                    .map(|(k, t)| format!("{k}={}", (now - *t).num_seconds()))
                    .collect(),
            )
        };
        out.push(json!({
            "read": read.get(),
            "reload": reloads::reload_json(&st.shown),
            "notes": reloads::reload_notes(&st.shown),
            "seen": ages(&st.seen),
            "answered": ages(&st.answered),
            "log": log,
        }));
    }
    Value::Array(out)
}

/// The TabsAt block through [tabs::refresh_tabs] over a real folder: a
/// failing pass holds a file whose name is past an Int32, which makes the
/// read throw; the vector's error text is its own, so only its prefix and
/// presence are compared.
fn run_tabs_due(case: &Case, index: usize, fl: Flavour, rep: &mut Report) -> Option<Value> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-unread")
        .join(format!("{index}-{fl:?}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let big = dir.join("99999999999.json");
    let f = fake();
    let mut cache = TabsCache::default();
    let mut out = Vec::new();
    for p in arr(&case.input["passes"]) {
        if p.get("fail").and_then(Value::as_bool) == Some(true) {
            std::fs::write(&big, "{}").unwrap();
        } else {
            let _ = std::fs::remove_file(&big);
        }
        let pass = Pass::start(at(&p["atSec"]), zone());
        let read = tabs::due(cache.at, pass.wall);
        let err = tabs::refresh_tabs(&mut cache, &dir, &pass, fl, zone(), &f.seams);
        out.push((read, err));
    }
    let _ = std::fs::remove_dir_all(&dir);
    let want = case.expect(fl).clone();
    let mut got = Vec::new();
    for (i, (read, err)) in out.into_iter().enumerate() {
        let w = &want[i];
        let werr = w["error"].as_str();
        let same_err = match (werr, &err) {
            (None, None) => true,
            (Some(a), Some(b)) => a.starts_with("open tabs: ") && b.starts_with("open tabs: "),
            _ => false,
        };
        if !same_err {
            rep.fail(case, fl, format!("pass {i}: error {werr:?}, got {err:?}"));
            return None;
        }
        got.push(json!({ "read": read, "error": werr }));
    }
    Some(Value::Array(got))
}

#[test]
fn overlay_unread_vectors() {
    let mut rep = Report::new("overlay-unread");
    for (i, case) in common::load("overlay-unread").iter().enumerate() {
        for fl in case.flavours() {
            let got = match case.input["kind"].as_str().unwrap() {
                "unread" => run_unread(&case.input),
                "hostfiles" => run_hostfiles(case, i, fl),
                "reloads" => run_reloads(&case.input),
                "tabsDue" => match run_tabs_due(case, i, fl, &mut rep) {
                    Some(v) => v,
                    None => continue,
                },
                k => panic!("no kind {k}"),
            };
            rep.check_ordered(case, fl, &got);
        }
    }
    rep.finish();
}

#[test]
fn ui_tabs_is_always_a_list_of_two_keys() {
    assert_eq!(tabs::ui_tabs(&[]), json!([]));
    let t = chatq_overlay_collect::types::OpenTab {
        session_id: "s".into(),
        window: "w".into(),
        cwd: "c".into(),
        ..Default::default()
    };
    assert_eq!(
        tabs::ui_tabs(&[t]).to_string(),
        r#"[{"sessionId":"s","window":"w"}]"#
    );
}

#[test]
fn ui_windows_is_always_a_list_of_two_keys() {
    assert_eq!(tabs::ui_windows(&[]), json!([]));
    let w = chatq_overlay_collect::types::OpenWindow {
        window: "w".into(),
        cwd: "D:\\p".into(),
    };
    assert_eq!(
        tabs::ui_windows(&[w]).to_string(),
        r#"[{"window":"w","cwd":"D:\\p"}]"#
    );
}

/// A window with a folder and no tab is in `windows` and not in `tabs`,
/// from the one read, and the same folder in a second window is not twice.
#[test]
fn refresh_tabs_fills_windows_from_the_same_read() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-unread")
        .join("windows-refresh");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("100.json"),
        r#"{"window":"Empty","folders":["D:\\a"],"tabs":[]}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("200.json"),
        r#"{"window":"Other","folders":["d:/A/"],"tabs":[]}"#,
    )
    .unwrap();
    let f = fake();
    *f.procs.borrow_mut() = Some(
        [100u32, 200]
            .iter()
            .map(|&pid| Proc {
                pid,
                name: "Code".into(),
                ..Proc::default()
            })
            .collect(),
    );
    let mut cache = TabsCache::default();
    let pass = Pass::start(at(&json!(0)), zone());
    assert_eq!(
        tabs::refresh_tabs(&mut cache, &dir, &pass, Flavour::Desktop, zone(), &f.seams),
        None
    );
    assert!(cache.tabs.is_empty());
    assert_eq!(
        tabs::ui_windows(&cache.windows).to_string(),
        r#"[{"window":"Empty","cwd":"D:\\a"}]"#
    );
    let _ = std::fs::remove_dir_all(&dir);
}
