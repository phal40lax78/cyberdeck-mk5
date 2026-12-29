//! [boardscan::scan](chatq_overlay_collect::boardscan::scan): the one pass
//! behind `chatq-overlay --board-scan`, on a fixture. Its config is its own
//! whatever config.json says, it reads a transcript whole, and it leaves the
//! data folder as it found it.

use chatq_core::culture::Culture;
use chatq_core::phoneboard::{Convert, Source, convert};
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::boardscan::scan;
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::types::{Env, Seams};
use chrono::{DateTime, FixedOffset, TimeDelta};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const CWD: &str = r"D:\work\proj";
/// Claude's folder for [CWD]
const SLUG: &str = "D--work-proj";
const NOW: &str = "2026-10-20T03:00:00Z";

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .to_utc()
}

/// A session id as a transcript's name must be: 36 hex digits and dashes.
fn sid(n: u32) -> String {
    format!("00000000-0000-0000-0000-{n:012}")
}

/// A fresh folder for one test: `data/` and `claude/` under it.
/// A fresh folder for one test: `data/` and `claude/` under it.
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("boardscan")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).expect("clear the fixture");
        }
        fs::create_dir_all(root.join("data")).expect("the data folder");
        fs::create_dir_all(root.join("claude").join("sessions")).expect("the registry");
        Fixture { root }
    }

    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    fn home(&self) -> PathBuf {
        self.root.join("claude")
    }

    fn transcript_path(&self, id: &str) -> PathBuf {
        self.home()
            .join("projects")
            .join(SLUG)
            .join(format!("{id}.jsonl"))
    }

    /// A transcript of `lines`, then `filler` bytes of lines no area reads.
    fn transcript(&self, id: &str, lines: &[Value], filler: usize) -> PathBuf {
        let p = self.transcript_path(id);
        fs::create_dir_all(p.parent().unwrap()).expect("a project folder");
        let mut text = String::new();
        for l in lines {
            text.push_str(&l.to_string());
            text.push('\n');
        }
        let pad = format!(
            "{{\"type\":\"progress\",\"pad\":\"{}\"}}\n",
            "x".repeat(1000)
        );
        while text.len() < filler {
            text.push_str(&pad);
        }
        fs::write(&p, text).expect("a transcript");
        p
    }

    /// `sessions/<pid>.json`: an idle interactive chat.
    fn session(&self, pid: i32, id: &str) {
        let e = json!({
            "pid": pid, "sessionId": id, "cwd": CWD, "status": "idle",
            "kind": "interactive", "entrypoint": "claude-vscode",
            "startedAt": instant("2026-01-01T00:00:00Z").timestamp_millis(),
            "updatedAt": instant("2026-10-20T02:00:00Z").timestamp_millis(),
        });
        fs::write(
            self.home().join("sessions").join(format!("{pid}.json")),
            e.to_string(),
        )
        .expect("a registry entry");
    }

    fn paths(&self) -> OverlayPaths {
        OverlayPaths::from_data(&self.data().to_string_lossy())
    }

    fn env(&self) -> Env {
        Env {
            fl: Flavour::Desktop,
            zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
            culture: Culture::invariant(),
            claude_home: self.home(),
            codex_home: self.root.join("codex"),
            copilot_home: self.root.join("copilot"),
            user_home: self.root.clone(),
        }
    }
}

fn user_line(id: &str, text: &str) -> Value {
    json!({
        "type": "user", "cwd": CWD, "sessionId": id, "timestamp": "2026-10-20T01:00:00Z",
        "message": { "role": "user", "content": text },
    })
}

/// Every registry entry alive, no processes, the clock fixed, every folder
/// there.
fn seams() -> Seams {
    Seams {
        sender: std::sync::Arc::new(|_, _| Ok(())),
        clock: Box::new(|| instant(NOW)),
        procs: Box::new(|| Some(Vec::new())),
        foreground: Box::new(|| 0),
        alive: Some(Box::new(|_| true)),
        shell_child: None,
        folder: Some(Box::new(|_| true)),
        net_drive: Some(Box::new(|_| false)),
        machine: "TEST".into(),
        is_windows: false,
        commit: Box::new(|| None),
        sys: Box::new(|_| None),
        sums: Box::new(|| Ok(None)),
        code_logs: None,
    }
}

fn row<'a>(snap: &'a Value, id: &str) -> &'a Value {
    snap["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|r| r["sessionId"] == id)
        .unwrap_or_else(|| panic!("no row for {id} in {}", snap["rows"]))
}

/// The limit's synthetic message, as Claude Code writes it.
fn limit_line(id: &str, uuid: &str, at: &str, resets_secs: Option<i64>) -> Value {
    let mut v = json!({
        "type": "assistant", "uuid": uuid, "sessionId": id, "timestamp": at, "cwd": CWD,
        "isApiErrorMessage": true, "error": "rate_limit",
        "message": { "role": "assistant", "content": [{ "type": "text", "text": "You have hit your limit" }] },
    });
    if let Some(r) = resets_secs {
        v["quotaLimits"] = json!({ "resetsAt": r });
    }
    v
}

/// A transcript's write time, an hour before [NOW].
fn touched(p: &Path) {
    let fh = fs::OpenOptions::new()
        .write(true)
        .open(p)
        .expect("the transcript");
    fh.set_modified((instant(NOW) - TimeDelta::hours(1)).into())
        .expect("a write time");
}

/// A chat the limit cut off at `at`.
fn cut_chat(fx: &Fixture, id: &str, at: &str, resets_secs: Option<i64>) {
    let lines = [
        user_line(id, "ask"),
        limit_line(id, &format!("lim-{id}"), at, resets_secs),
    ];
    touched(&fx.transcript(id, &lines, 0));
}

fn gone_host(fx: &Fixture, id: &str, extra: Value) -> PathBuf {
    let t = fx.transcript(id, &[user_line(id, "go on")], 0);
    touched(&t);
    let host_work = fx.paths().host_work();
    fs::create_dir_all(&host_work).expect("host-work");
    let mut note = json!({
        "v": 1, "hostPid": 4242, "hostStart": "2026-10-20T00:00:00.0000000Z",
        "at": "2026-10-20T02:50:00.0000000Z",
        "chats": [{ "sessionId": id, "cwd": CWD, "file": t.to_string_lossy(), "why": "turn", "size": 1 }],
    });
    for (k, v) in extra.as_object().into_iter().flatten() {
        note[k] = v.clone();
    }
    fs::write(host_work.join("4242.json"), note.to_string()).expect("a note");
    t
}

fn scanned(fx: &Fixture) -> Value {
    scan(&fx.data().to_string_lossy(), &fx.env(), &seams())
}

/// Every path under `dir`, a file's with its length and write time. A
/// folder's write time is left out: NTFS brings it up to date late.
fn listing(dir: &Path) -> Vec<String> {
    let mut all = Vec::new();
    for e in fs::read_dir(dir).expect("a folder") {
        let e = e.expect("an entry");
        let m = e.metadata().expect("its facts");
        all.push(if m.is_dir() {
            e.path().display().to_string()
        } else {
            format!("{} {} {:?}", e.path().display(), m.len(), m.modified().ok())
        });
        if m.is_dir() {
            all.extend(listing(&e.path()));
        }
    }
    all.sort();
    all
}

#[test]
fn the_cut_off_rows_and_their_resets_show_whatever_config_json_turned_off() {
    let fx = Fixture::new("cut-off");
    let id = sid(1);
    let reset = instant("2026-10-20T06:00:00Z").timestamp();
    cut_chat(&fx, &id, "2026-10-20T01:00:00Z", Some(reset));
    fs::write(
        fx.data().join("config.json"),
        json!({ "overlay": { "cutOff": false, "autoContinue": "off" } }).to_string(),
    )
    .expect("config.json");
    let before = listing(&fx.data());

    let snap = scanned(&fx);
    assert_eq!(row(&snap, &id)["status"], "cutoff", "{}", snap["rows"]);
    assert_eq!(snap["cutInfo"][&id], json!(reset * 1000), "{}", snap);
    assert_eq!(snap["header"]["error"], Value::Null);
    assert_eq!(listing(&fx.data()), before, "nothing written");
}

#[test]
fn no_row_is_made_of_a_restart_while_config_json_has_powershell_continue_them() {
    let fx = Fixture::new("restart");
    let id = sid(1);
    gone_host(&fx, &id, json!({ "cause": "oom" }));
    let before = listing(&fx.data());

    let snap = scanned(&fx);
    assert!(
        !snap["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .any(|r| r["status"] == "cutoff"),
        "{}",
        snap["rows"]
    );
    assert_eq!(listing(&fx.data()), before, "nothing written");
}

#[test]
fn an_agent_started_past_one_passes_8_mb_shows_in_the_one_pass() {
    let fx = Fixture::new("background-whole");
    let id = sid(1);
    fx.session(101, &id);
    let start = json!({
        "type": "user", "timestamp": "2026-10-20T02:00:00Z", "sessionId": id,
        "toolUseResult": { "status": "async_launched", "agentId": "a1", "description": "dig" },
    });
    // the start in the first 8 MB, the transcript's end past them
    fx.transcript(&id, &[user_line(&id, "go"), start], 9 * 1024 * 1024 + 4096);

    let snap = scanned(&fx);
    let r = row(&snap, &id);
    assert_eq!(r["status"], "busy", "{r}");
    assert_eq!(r["background"]["agents"], json!(1), "{r}");
}

/// The phone board of a scan's snapshot, as chatqd builds it.
fn board(snap: &Value) -> Value {
    let cut_info = snap["cutInfo"].as_object().cloned().unwrap_or_default();
    convert(&Convert {
        snap,
        source: Source::Scan {
            cut_info: &cut_info,
        },
        jobs: &[],
        eta: &[],
        now: instant(NOW),
        home: None,
        folders: &[],
        asks: &[],
        cap: "",
        fl: Flavour::Desktop,
        zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
    })
    .expect("a board")
    .body
}

/// `data/open-tabs/4242.json`, and seams whose process list has its host.
fn open_tabs(fx: &Fixture, file: Value) -> Seams {
    let dir = fx.data().join("open-tabs");
    fs::create_dir_all(&dir).expect("data/open-tabs");
    fs::write(dir.join("4242.json"), file.to_string()).expect("an open-tabs file");
    Seams {
        procs: Box::new(|| {
            Some(vec![chatq_overlay_collect::types::Proc {
                pid: 4242,
                ..Default::default()
            }])
        }),
        ..seams()
    }
}

#[test]
fn a_tab_with_no_process_is_an_idle_row_titled_from_its_transcript() {
    let fx = Fixture::new("tab-row");
    let id = sid(1);
    touched(&fx.transcript(&id, &[user_line(&id, "Parser work")], 0));
    fs::write(
        fx.data().join("config.json"),
        json!({ "overlay": { "recent": 5 } }).to_string(),
    )
    .expect("config.json");
    let with = open_tabs(
        &fx,
        json!({ "v": 1, "pid": 4242, "window": "projBoard",
            "tabs": [{ "sessionId": id, "cwd": CWD, "label": "tab label only" }] }),
    );

    let snap = scan(&fx.data().to_string_lossy(), &fx.env(), &with);
    let r = row(&snap, &id);
    assert_eq!(r["tab"], json!(true), "{r}");
    assert_eq!(r["status"], "idle", "{r}");
    assert_eq!(r["where"], "vscode", "{r}");
    assert_eq!(r["pids"], json!([]), "{r}");
    assert_eq!(r["project"], "proj", "{r}");
    assert!(r["title"].as_str().unwrap().starts_with("Parser"), "{r}");
    for list in ["recent", "recentMore"] {
        assert!(
            !snap[list]
                .as_array()
                .into_iter()
                .flatten()
                .any(|x| x["sessionId"] == id.as_str()),
            "{}",
            snap[list]
        );
    }
}

#[test]
fn the_boards_figure_is_stale_at_11_minutes_old_and_not_at_9() {
    for (minutes, stale) in [(9, false), (11, true)] {
        let fx = Fixture::new(&format!("usage-age-{minutes}"));
        let at = (instant(NOW) - TimeDelta::minutes(minutes)).timestamp_millis();
        fs::write(
            fx.home().join(".claude.json"),
            json!({ "cachedUsageUtilization": { "fetchedAtMs": at,
                "utilization": { "limits": [{ "kind": "session", "percent": 37 }] } } })
            .to_string(),
        )
        .expect(".claude.json");
        let body = board(&scanned(&fx));
        assert_eq!(body["usage"][0]["p"], "Claude", "{body}");
        assert_eq!(body["usage"][0]["stale"], json!(stale), "{minutes}: {body}");
    }
}

#[test]
fn each_window_keeps_its_reset_colour_and_the_watchers_limit() {
    let fx = Fixture::new("usage-windows");
    let ahead = "2026-10-23T00:00:00Z";
    fs::write(
        fx.home().join(".claude.json"),
        json!({ "cachedUsageUtilization": {
            "fetchedAtMs": (instant(NOW) - TimeDelta::minutes(1)).timestamp_millis(),
            "utilization": { "limits": [
                { "kind": "session", "percent": 80, "resets_at": ahead, "severity": "warning" },
                { "kind": "weekly_all", "percent": 42, "resets_at": ahead, "severity": "normal" },
                { "kind": "weekly_scoped", "percent": 100, "resets_at": "2026-10-20T02:00:00Z",
                    "severity": "critical", "scope": { "model": { "display_name": "Opus" } } },
            ] } } })
        .to_string(),
    )
    .expect(".claude.json");
    // the watcher's limit, read while a job is queued and its lock is held
    let queue = fx.data().join("queue");
    fs::create_dir_all(&queue).expect("the queue folder");
    let job = json!({ "id": "j1", "kind": "continue", "sessionId": sid(9), "state": "queued",
        "createdAt": "2026-10-20T02:30:00Z" });
    fs::write(queue.join("j1.json"), job.to_string()).expect("a job");
    fs::write(
        fx.data().join("state.json"),
        json!({ "listening": false, "blocked": { "claude":
            { "until": "2026-10-22T03:00:00Z", "type": "weekly_all" } } })
        .to_string(),
    )
    .expect("state.json");
    let _watcher = chatq_core::fsx::try_lock(&fx.paths().core.lock()).expect("the lock");

    let body = board(&scanned(&fx));
    let parts = body["usage"][0]["parts"].as_array().expect("parts");
    let said: Vec<String> = parts
        .iter()
        .map(|p| {
            format!(
                "{} {} {} {} {}",
                p["w"].as_str().unwrap_or_default(),
                p["pct"],
                p["reset"].as_str().is_some_and(|r| !r.is_empty()),
                p["sev"].as_str().unwrap_or_default(),
                p["limited"]
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            "5h 80 true warning false",
            "week 42 true critical true",
            "Opus week 0 false normal false",
        ],
        "{body}"
    );
    let reset = parts[0]["reset"].as_str().unwrap();
    assert!(reset.starts_with("2026-10-23T00:00:00"), "{reset}");
}

#[test]
fn an_empty_windows_folders_are_the_boards_windows() {
    let fx = Fixture::new("tab-folders");
    let with = open_tabs(
        &fx,
        json!({ "v": 1, "pid": 4242, "window": "projEmpty",
            "folders": [r"D:\work\projEmpty", r"D:\work\projOther"], "tabs": [] }),
    );

    let snap = scan(&fx.data().to_string_lossy(), &fx.env(), &with);
    let ui = snap["ui"]["windows"].as_array().expect("ui.windows");
    assert_eq!(ui.len(), 2, "{}", snap["ui"]);
    assert_eq!(ui[0]["window"], "projEmpty", "{}", snap["ui"]);

    let body = board(&snap);
    let windows = body["windows"].as_array().expect("windows");
    assert_eq!(windows.len(), 2, "{body}");
    assert_eq!(windows[0]["n"], "projEmpty", "{body}");
    assert_eq!(windows[0]["g"], "d:/work/projempty", "{body}");
    assert_eq!(windows[1]["n"], "projOther", "{body}");
    assert_eq!(windows[1]["g"], "d:/work/projother", "{body}");
    assert_eq!(
        body["dirs"]["d:/work/projother"], "D:/work/projOther",
        "{body}"
    );

    // a row with no folder says g ''
    let bare = board(
        &json!({ "rows": [{ "key": "s:x", "kind": "session", "chat": "idle",
        "sessionId": sid(2), "title": "No folder", "prompt": "no folder here", "project": "",
        "cwd": null, "since": 0 }], "recent": [] }),
    );
    assert_eq!(bare["open"].as_array().expect("open").len(), 1, "{bare}");
    assert_eq!(bare["open"][0]["g"], "", "{bare}");
    assert_eq!(bare["windows"], json!([]), "{bare}");
    assert_eq!(bare["dirs"], json!({}), "{bare}");
}
