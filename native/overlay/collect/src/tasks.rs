//! VS Code tasks as rows: what each window's extension wrote to
//! `data/tasks/<host pid>.json` ([writeTasks](extension/extension.js)), read
//! as the open tabs are ([crate::tabs]). The Rust host's own: PowerShell
//! makes no such row, and [crate::diff] leaves them out of its compare.
//!
//! A `task` row is no chat. It never has a `sessionId`, a provider, pids or a
//! path, so nothing that acts on a chat finds one through it; each such act
//! refuses the kind by name besides ([crate::remove::deletable]). What can be
//! asked of a task goes to its window, with [ask].

use crate::tabs::{HostFile, HostFilesCache, due, items, read_host_files};
use crate::types::{Env, Pass, Row, Seams};
use crate::words::{format_title, project_leaf, state_text, state_words};
use chatq_core::json::{get, to_ps_string};
use chatq_core::time::Instant;
use chrono::NaiveDateTime;
use serde_json::{Value, json};
use std::path::Path;

/// The kind of a task's row.
pub const KIND: &str = "task";

/// A running task younger than this, with nothing queued behind it, is not
/// shown: a quick one would only flicker.
const QUICK_MS: i64 = 2000;

/// The windows' files as last read, and when.
#[derive(Clone, Debug, Default)]
pub struct TaskState {
    pub at: Option<NaiveDateTime>,
    pub cache: HostFilesCache,
    pub files: Vec<HostFile>,
}

/// The 2 s read. Some(`tasks: <message>`) where it failed, for the log.
pub fn refresh(
    st: &mut TaskState,
    dir: &Path,
    pass: &Pass,
    seams: &Seams,
    env: &Env,
) -> Option<String> {
    if !due(st.at, pass.wall) {
        return None;
    }
    st.at = Some(pass.wall);
    let r = read_host_files(dir, &mut st.cache, pass.wall, env.fl, env.zone, seams);
    st.files = r.files;
    r.error.map(|m| {
        st.files.clear();
        format!("tasks: {m}")
    })
}

/// Every window's tasks put among the chats' rows, which come sorted: by the
/// same ranks, first in theirs. A window's stay together (a held one, then
/// what runs, then the queue in the order it will run), placed by the first:
/// by its own rank a queued one would stand under every idle chat. One being
/// started, with none before it, counts as running. One that ended stands by
/// its own: failed at the very top, ended well with the idle chats.
pub fn placed(chats: Vec<Row>, files: &[HostFile], now: Instant, env: &Env) -> Vec<Row> {
    let rank = |r: &Row| r.get("rank").and_then(Value::as_f64).unwrap_or(0.0);
    let mut out: Vec<(f64, bool, Row)> = Vec::new();
    for h in files {
        let rows = window_rows(h, now, env);
        let at = rows.first().map_or(0.0, |r| rank(r).min(1.0));
        out.extend(rows.into_iter().map(|r| {
            let at = if r.contains_key("exitCode") {
                rank(&r)
            } else {
                at
            };
            (at, true, r)
        }));
    }
    out.extend(chats.into_iter().map(|r| (rank(&r), false, r)));
    // stable: the chats keep their order, ties too
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    out.into_iter().map(|(_, _, r)| r).collect()
}

fn window_rows(h: &HostFile, now: Instant, env: &Env) -> Vec<Row> {
    let list = |k: &str| -> Vec<&Value> {
        items(get(Some(&h.data), k))
            .into_iter()
            .filter(|v| v.is_object())
            .collect()
    };
    let s = |v: &Value, k: &str| to_ps_string(get(Some(v), k));
    let names = |l: &[&Value]| l.iter().map(|t| s(t, "name")).collect::<Vec<_>>();
    let (running, queued) = (list("running"), list("queued"));
    let held: Vec<String> = items(get(Some(&h.data), "held"))
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    let mut out: Vec<Row> = Vec::new();
    let mut add =
        |id: &str, name: &str, of: &Value, status: &str, rank, since: Value, detail: String| {
            let has = |k: &str| id == s(of, "id") && get(Some(of), k) == Some(&json!(true));
            let stopping = has("stopping");
            let detail = if stopping { String::new() } else { detail };
            let cwd = s(of, "cwd");
            let leaf = project_leaf(&cwd, env.fl);
            let row = json!({
                "key": format!("t:{}:{id}", h.host_pid), "kind": KIND, "status": status,
                "rank": rank, "order": out.len(),
                "project": if leaf.is_empty() { s(of, "folder") } else { leaf },
                "title": format_title(name, 80), "cwd": cwd, "since": since,
                "window": s(&h.data, "window"),
                "detail": if detail.is_empty() { Value::Null } else { detail.into() },
            });
            let Value::Object(mut row) = row else {
                unreachable!("an object literal")
            };
            // how it ended, till it is read: well, as a finished chat, unread
            if let Some(code) = get(Some(of), "exitCode") {
                row.insert("exitCode".into(), code.clone());
                if status == "idle" {
                    row.insert("ended".into(), "done".into());
                    row.insert("unread".into(), true.into());
                }
            }
            row.insert("stateText".into(), state_text(&row, now, env.zone).into());
            row.insert("stateWords".into(), state_words(&row).into());
            // being started, it is past taking out of the queue: a stop
            for k in ["starting", "stopping"] {
                if has(k) {
                    row.insert(k.into(), true.into());
                    row.insert("stateWords".into(), k.into());
                }
            }
            out.push(row);
        };
    // a task that ended with a 0 that proves nothing: the queue waits for a
    // word. It has no folder of its own by then, so it is shown in the one
    // the next task is for
    if let (false, Some(&next)) = (held.is_empty(), queued.first()) {
        let who = held.join(" and ");
        let ask = format!("ended - go on with {}?", s(next, "name"));
        // under the question's own id: an answer to an older one is refused
        let id = format!("held-{}", s(&h.data, "heldId"));
        add(&id, &who, next, "waiting", 0, Value::Null, ask);
    }
    let then = names(&queued).join(", ");
    for t in &running {
        let start = get(Some(t), "start").and_then(Value::as_i64);
        let quick = start.is_some_and(|at| now.timestamp_millis() - at < QUICK_MS);
        if quick && queued.is_empty() {
            continue;
        }
        let detail = if then.is_empty() {
            String::new()
        } else {
            format!("then {then}")
        };
        let since = start.map_or(Value::Null, Value::from);
        add(&s(t, "id"), &s(t, "name"), t, "running", 1, since, detail);
    }
    let mut before = if running.is_empty() {
        held.join(" and ")
    } else {
        names(&running).join(" and ")
    };
    for t in &queued {
        let name = s(t, "name");
        let detail = if before.is_empty() {
            String::new()
        } else {
            format!("after {before}")
        };
        add(&s(t, "id"), &name, t, "queued", 4, Value::Null, detail);
        before = name;
    }
    // last, so that the rows before stay placed by what runs or waits
    for t in list("ended") {
        let Some(code) = get(Some(t), "exitCode").and_then(Value::as_i64) else {
            continue;
        };
        let end = get(Some(t), "end").cloned().unwrap_or(Value::Null);
        let (status, rank, detail) = if code == 0 {
            ("idle", 3, String::new())
        } else {
            ("cutoff", 0, format!("failed, exit {code}"))
        };
        add(&s(t, "id"), &s(t, "name"), t, status, rank, end, detail);
    }
    out
}

/// `act` asked of the window whose task the row of `key` is: `stop`, `show`,
/// `read` (one that ended, taken off), `queue` (its list opened) or, of a held queue, `go` or `clear`. Written
/// whole to data/task-request for [onTaskRequest](extension/extension.js),
/// where only that window answers, within 10 s; the row, changed or gone, is
/// the answer.
pub fn ask(data: &Path, key: &str, act: &str) -> std::io::Result<()> {
    let task = |k: &str| -> Option<(u32, i64)> {
        let (pid, id) = k.strip_prefix("t:")?.split_once(':')?;
        let id = id.strip_prefix("held-").unwrap_or(id);
        Some((pid.parse().ok()?, id.parse().ok()?))
    };
    let Some((pid, id)) = task(key) else {
        return Err(std::io::Error::other("no task's key"));
    };
    write(data, json!({ "pid": pid, "act": act, "task": id }))
}

/// The list of tasks opened in the window named `window` with the folder
/// `cwd`: a chat's row knows no pid of it.
pub fn ask_queue(data: &Path, window: &str, cwd: &str) -> std::io::Result<()> {
    write(
        data,
        json!({ "act": "queue", "window": window, "cwd": cwd }),
    )
}

fn write(data: &Path, mut req: Value) -> std::io::Result<()> {
    req["v"] = 1.into();
    req["id"] = crate::remove::store::guid().into();
    req["at"] = chrono::Utc::now()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        .into();
    let f = data.join("task-request");
    let tmp = data.join("task-request.tmp");
    std::fs::write(&tmp, req.to_string())?;
    std::fs::rename(&tmp, &f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::text;

    const NOW: i64 = 1_772_323_200_000;

    fn made(data: Value) -> Vec<Row> {
        let now = chrono::DateTime::from_timestamp_millis(NOW).unwrap();
        let h = HostFile {
            host_pid: 7,
            data,
            ..HostFile::default()
        };
        window_rows(&h, now, &Env::real(chatq_core::time::Flavour::Core))
    }

    fn col(rows: &[Row], k: &str) -> Vec<String> {
        rows.iter().map(|r| text(r.get(k))).collect()
    }

    fn task(id: i64, name: &str) -> Value {
        json!({ "id": id, "name": name, "folder": "web", "cwd": "C:\\w\\web" })
    }

    fn ran(id: i64, name: &str, ago: i64) -> Value {
        let mut t = task(id, name);
        t["start"] = json!(NOW - ago);
        t
    }

    #[test]
    fn the_running_task_then_its_queue_in_order() {
        let r = made(json!({ "running": [ran(1, "Package", 65_000)],
            "queued": [task(2, "Install"), task(3, "Reload window")], "held": [] }));
        assert_eq!(col(&r, "key"), ["t:7:1", "t:7:2", "t:7:3"]);
        assert_eq!(col(&r, "status"), ["running", "queued", "queued"]);
        assert_eq!(
            col(&r, "detail"),
            [
                "then Install, Reload window",
                "after Package",
                "after Install"
            ]
        );
        assert_eq!(col(&r, "project"), ["web", "web", "web"]);
        assert_eq!(r[0]["since"], NOW - 65_000);
        assert!(r[1]["since"].is_null());
        assert_eq!(col(&r, "stateWords"), ["running", "queued", "queued"]);
    }

    /// Under 2 s nothing shows, unless something waits behind it.
    #[test]
    fn a_quick_task_is_not_shown() {
        let one = |ago, queued: Value| {
            made(json!({ "running": [ran(1, "Lint", ago)], "queued": queued })).len()
        };
        assert_eq!(one(1999, json!([])), 0);
        assert_eq!(one(2000, json!([])), 1);
        assert_eq!(one(10, json!([task(2, "Install")])), 2);
    }

    #[test]
    fn a_held_queue_asks_in_its_own_row() {
        let r = made(
            json!({ "running": [], "queued": [task(2, "Install")], "held": ["x.ps1"],
            "heldId": 5 }),
        );
        assert_eq!(col(&r, "key"), ["t:7:held-5", "t:7:2"]);
        assert_eq!(col(&r, "title"), ["x.ps1", "Install"]);
        assert_eq!(col(&r, "status"), ["waiting", "queued"]);
        assert_eq!(
            col(&r, "stateWords"),
            ["ended - go on with Install?", "queued"]
        );
        assert_eq!(col(&r, "detail")[1], "after x.ps1");
        assert_eq!(
            col(&r, "cwd")[0],
            "C:\\w\\web",
            "grouped with the next task"
        );
        // held alone, with nothing left to go on with
        assert!(made(json!({ "running": [], "queued": [], "held": ["x"] })).is_empty());
    }

    /// Among the chats by the same ranks, first in theirs, a window's queue
    /// right behind what it waits on; the chats keep their order.
    #[test]
    fn tasks_stand_among_the_chats_by_rank() {
        let chat = |key: &str, rank: Value| -> Row {
            let Value::Object(r) = json!({ "key": key, "rank": rank }) else {
                unreachable!("an object literal")
            };
            r
        };
        let chats = || {
            vec![
                chat("asks", json!(0)),
                chat("cut", json!(0.5)),
                chat("busy2", json!(1)),
                chat("busy1", json!(1)),
                chat("idle", json!(3)),
                chat("job", json!(4)),
            ]
        };
        let file = |pid, data: Value| HostFile {
            host_pid: pid,
            data,
            ..HostFile::default()
        };
        let now = chrono::DateTime::from_timestamp_millis(NOW).unwrap();
        let env = Env::real(chatq_core::time::Flavour::Core);
        let keys = |f: &[HostFile]| col(&placed(chats(), f, now, &env), "key").join(" ");
        let runs = json!({ "running": [ran(1, "Package", 9000)],
            "queued": [task(2, "Install")], "held": [] });
        let held = json!({ "running": [], "queued": [task(2, "Install")], "held": ["x"],
            "heldId": 5 });
        let starts = json!({ "running": [], "queued": [task(3, "Ask")], "held": [] });
        assert_eq!(
            keys(&[file(7, runs), file(8, held), file(9, starts)]),
            "t:8:held-5 t:8:2 asks cut t:7:1 t:7:2 t:9:3 busy2 busy1 idle job"
        );
        assert_eq!(keys(&[]), "asks cut busy2 busy1 idle job");
        // ended: each where its end puts it, the rest where it was
        let ends = json!({ "running": [ran(1, "Package", 9000)], "queued": [], "held": [],
            "ended": [ended(4, "Lint", 0), ended(5, "Test", 1)] });
        assert_eq!(
            keys(&[file(7, ends)]),
            "t:7:5 asks cut t:7:1 busy2 busy1 t:7:4 idle job"
        );
    }

    /// One the panel stops says so, and no more what comes after it.
    #[test]
    fn a_task_being_stopped_says_so() {
        let mut t = ran(1, "Package", 9000);
        t["stopping"] = json!(true);
        let r = made(json!({ "running": [t], "queued": [task(2, "Install")], "held": [] }));
        assert_eq!(col(&r, "stateWords"), ["stopping", "queued"]);
        assert_eq!(col(&r, "status"), ["running", "queued"]);
        assert_eq!(col(&r, "stopping"), ["True", ""]);
        assert_eq!(col(&r, "detail")[0], "");
        let mut t = task(2, "Install");
        t["starting"] = json!(true);
        let r = made(json!({ "running": [], "queued": [t.clone()], "held": [], "window": "Dev" }));
        assert_eq!(col(&r, "stateWords"), ["starting"]);
        assert_eq!(col(&r, "window"), ["Dev"]);
        t["stopping"] = json!(true);
        let r = made(json!({ "running": [], "queued": [t], "held": [] }));
        assert_eq!(col(&r, "stateWords"), ["stopping"]);
    }

    fn ended(id: i64, name: &str, code: i64) -> Value {
        let mut t = ran(id, name, 90_000);
        t["end"] = json!(NOW - 30_000);
        t["exitCode"] = json!(code);
        t
    }

    /// One that ended says how, from its end on; ended well it is unread.
    #[test]
    fn an_ended_task_stays_and_says_how_it_ended() {
        let r = made(
            json!({ "running": [ran(3, "Lint", 5000)], "queued": [], "held": [],
            "ended": [ended(1, "Package", 0), ended(2, "Install", 3), task(4, "No code")] }),
        );
        assert_eq!(col(&r, "key"), ["t:7:3", "t:7:1", "t:7:2"]);
        assert_eq!(col(&r, "status"), ["running", "idle", "cutoff"]);
        assert_eq!(col(&r, "stateWords"), ["running", "done", "failed, exit 3"]);
        assert_eq!(col(&r, "unread"), ["", "True", ""]);
        assert_eq!(r[1]["since"], NOW - 30_000);
        let c = crate::rows::counts(&r, &[]).to_value();
        assert!(
            c.as_object().unwrap().values().all(|n| n == 0),
            "not counted: {c}"
        );
    }

    /// The request names the window and the task of the row's key, a held
    /// queue by its question's id; no other row's key makes one.
    #[test]
    fn an_ask_names_the_window_and_the_task() {
        let d = std::env::temp_dir().join(format!("chatq-task-ask-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let read = || -> Value {
            serde_json::from_str(&std::fs::read_to_string(d.join("task-request")).unwrap()).unwrap()
        };
        ask(&d, "t:7:12", "stop").unwrap();
        let a = read();
        assert_eq!(
            (&a["pid"], &a["task"], &a["act"]),
            (&json!(7), &json!(12), &json!("stop"))
        );
        let at = chrono::DateTime::parse_from_rfc3339(a["at"].as_str().unwrap()).unwrap();
        assert!((chrono::Utc::now() - at.to_utc()).num_seconds().abs() < 60);
        ask(&d, "t:7:held-5", "go").unwrap();
        let b = read();
        assert_eq!(
            (&b["pid"], &b["task"], &b["act"]),
            (&json!(7), &json!(5), &json!("go"))
        );
        assert_ne!(a["id"], b["id"]);
        for key in ["s:abc", "t:7", "t:x:1", "t:7:held", "j:1", ""] {
            assert!(ask(&d, key, "stop").is_err(), "{key}");
        }
        assert_eq!(read(), b, "nothing written for those");
        // a chat's row: the window by name and folder, and no pid
        ask_queue(&d, "Dev", "C:\\w\\web").unwrap();
        let c = read();
        assert_eq!(
            (&c["act"], &c["window"], &c["cwd"], c.get("pid")),
            (&json!("queue"), &json!("Dev"), &json!("C:\\w\\web"), None)
        );
        assert!(c["at"].is_string() && c["id"] != b["id"]);
        assert!(!d.join("task-request.tmp").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// No row has what an act on a chat goes by, and none counts as a chat.
    #[test]
    fn no_row_can_be_taken_for_a_chat() {
        let r = made(json!({ "running": [ran(1, "Package", 9000)],
            "queued": [task(2, "Install")], "held": ["x"] }));
        assert_eq!(r.len(), 3);
        for r in &r {
            for k in [
                "sessionId",
                "provider",
                "pids",
                "path",
                "job",
                "auto",
                "unread",
                "where",
            ] {
                assert!(!r.contains_key(k), "{k}");
            }
            assert!(!crate::remove::deletable(Some(&Value::Object(r.clone()))));
        }
        let c = crate::rows::counts(&r, &[]).to_value();
        assert!(
            c.as_object().unwrap().values().all(|n| n == 0),
            "not counted: {c}"
        );
    }

    /// A file of another shape makes no row and no panic.
    #[test]
    fn a_file_of_another_shape_makes_nothing() {
        assert!(made(json!({})).is_empty());
        assert!(made(json!({ "running": "x", "queued": 3, "held": null })).is_empty());
        assert!(made(json!([1, 2])).is_empty());
    }
}
