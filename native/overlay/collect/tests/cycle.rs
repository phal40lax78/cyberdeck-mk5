//! [cycle::pass](chatq_overlay_collect::cycle::pass) end to end on a fixture:
//! a data folder and a Claude home with transcripts and a sessions registry,
//! the process table, liveness and the clock replaced. What the pass must
//! take from the host rather than make its own way: background work as the
//! host's sliced pass reads it, and config.json only when PowerShell's
//! snapshot shows it read it again. Recent skips the shadow's own rows.
//! Memory and leaks come from the seams, on the pass's clock. Usage reads
//! Claude Code's cache here and takes PowerShell's live figures whole. The
//! host's own `header.sys` comes from its seam.

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::config::Plat;
use chatq_overlay_collect::cycle::{PassOut, PsInputs, pass};
use chatq_overlay_collect::diff::{MASKS, diff};
use chatq_overlay_collect::memory::ProcBytes;
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::types::{Ctx, Env, Pass, Seams, SysRead};
use chrono::{DateTime, FixedOffset, TimeDelta};
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const CWD: &str = r"D:\work\proj";
/// Claude's folder for [CWD]
const SLUG: &str = "D--work-proj";
const NOW: &str = "2026-10-20T03:00:00Z";
/// A snapshot's `at` past any config.json a test writes
const LATER: i64 = 4_000_000_000_000;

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
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("cycle")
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

    /// A chat Recent can list: a typed prompt in its folder.
    fn recent_chat(&self, id: &str) {
        self.transcript(id, &[user_line(id, "hello")], 0);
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

/// One pass at [NOW], the slice never past (one chat reads in any case).
fn run(ctx: &mut Ctx, fx: &Fixture, ps: &Value) -> PassOut {
    run_at(ctx, fx, ps, instant(NOW), &seams())
}

/// One pass at `now` over `seams`, as [run].
fn run_at(ctx: &mut Ctx, fx: &Fixture, ps: &Value, now: Instant, seams: &Seams) -> PassOut {
    let env = fx.env();
    let mut p = Pass::start(now, env.zone);
    p.slice_ms = i64::MAX;
    let inputs = PsInputs::from_snapshot(ps);
    let plat = Plat {
        windows: false,
        mac: false,
    };
    ctx.config
        .step(Some(&inputs), &fx.paths().core.config(), plat, env.fl);
    pass(ctx, &inputs, &fx.paths(), &p, seams, &env)
}

fn row<'a>(snap: &'a Value, id: &str) -> &'a Value {
    snap["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|r| r["sessionId"] == id)
        .unwrap_or_else(|| panic!("no row for {id} in {}", snap["rows"]))
}

fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|r| r["sessionId"].as_str().unwrap_or("").to_string())
        .collect()
}

fn write_config(data: &Path, cfg: Value) {
    fs::write(data.join("config.json"), cfg.to_string()).expect("config.json");
}

#[test]
fn background_past_one_passes_window_shows_as_the_hosts_sliced_pass_does() {
    let fx = Fixture::new("background-sliced");
    let id = sid(1);
    fx.session(101, &id);
    let start = json!({
        "type": "user", "timestamp": "2026-10-20T02:00:00Z", "sessionId": id,
        "toolUseResult": { "status": "async_launched", "agentId": "a1", "description": "dig" },
    });
    // the start in the first 8 MB, the transcript's end past them
    let p = fx.transcript(&id, &[user_line(&id, "go"), start], 9 * 1024 * 1024 + 4096);
    assert!(fs::metadata(&p).unwrap().len() > 9 * 1024 * 1024);
    let ps = json!({ "config": { "recent": 0 } });
    let mut ctx = Ctx::default();

    // a whole read would have found the agent out; the host's first pass
    // has not read to the end, so the chat is still idle
    let first = run(&mut ctx, &fx, &ps);
    let r = row(&first.snap, &id);
    assert_eq!(r["status"], "idle", "{r}");
    assert!(r.get("background").is_none(), "{r}");

    // the next pass reads the rest
    let second = run(&mut ctx, &fx, &ps);
    let r = row(&second.snap, &id);
    assert_eq!(r["status"], "busy", "{r}");
    assert_eq!(r["background"]["agents"], json!(1), "{r}");
}

#[test]
fn the_pass_runs_on_config_json_read_when_powershells_config_changes() {
    let fx = Fixture::new("watched-config");
    for n in 1..=4 {
        fx.recent_chat(&sid(n));
    }
    write_config(
        &fx.data(),
        json!({ "overlay": { "recent": 2 }, "autoContinue": "off" }),
    );
    let snap = |config: Value| json!({ "at": LATER, "config": config });
    let mut ctx = Ctx::default();

    // at the start, PowerShell's config, whatever the file says, and the
    // same while PowerShell's stays as it is
    let first = snap(json!({ "recent": 1, "autoContinue": "on" }));
    run(&mut ctx, &fx, &first);
    let s = run(&mut ctx, &fx, &first).snap;
    assert_eq!(ids(&s["recent"]).len(), 1, "{}", s["recent"]);
    assert_eq!(ids(&s["recentMore"]).len(), 3, "{}", s["recentMore"]);
    assert_eq!(s["config"], first["config"]);
    assert_eq!(s["header"]["autoContinue"], "on");
    assert_eq!(s["header"]["autoOn"], json!(true));

    // PowerShell read it again: the shadow's own parse of the file
    let second = snap(json!({ "recent": 2, "autoContinue": "off" }));
    let s = run(&mut ctx, &fx, &second).snap;
    assert_eq!(ids(&s["recent"]).len(), 2, "{}", s["recent"]);
    assert_eq!(ids(&s["recentMore"]).len(), 2, "{}", s["recentMore"]);
    assert_eq!(s["config"]["recent"], json!(2));
    assert_eq!(s["config"]["width"], json!(380));
    assert_eq!(s["config"].as_object().map(|c| c.len()), Some(32));
    assert_eq!(s["header"]["autoContinue"], "off");
    assert_eq!(s["header"]["autoOn"], json!(false));

    // and compared, no longer masked
    let mut other = s.clone();
    other["config"]["recent"] = json!(1);
    other["header"]["autoContinue"] = json!("on");
    other["header"]["autoOn"] = json!(true);
    let got: Vec<String> = diff(&other, &s, MASKS)
        .into_iter()
        .map(|d| d.path)
        .collect();
    for p in ["config.recent", "header.autoContinue", "header.autoOn"] {
        assert!(got.iter().any(|u| u == p), "{p} in {got:?}");
    }
}

#[test]
fn recent_skips_live_chats_and_every_chat_the_shadow_has_a_row_for() {
    let fx = Fixture::new("recent-skip");
    let (live, ps_only, cut, plain) = (sid(1), sid(2), sid(3), sid(4));
    fx.session(201, &live);
    for id in [&live, &ps_only, &cut, &plain] {
        fx.recent_chat(id);
    }
    // PowerShell has a row for a chat the shadow has none for, and one
    // cut off, which the shadow makes its own row of
    let ps = json!({
        "config": { "recent": 5 },
        "rows": [
            { "key": format!("s:{ps_only}"), "sessionId": ps_only, "status": "idle" },
            { "key": format!("c:{cut}"), "sessionId": cut, "status": "cutoff", "stop": "overloaded" },
        ],
    });
    let mut ctx = Ctx::default();
    let out = run(&mut ctx, &fx, &ps);
    let s = &out.snap;
    let rows = ids(&s["rows"]);
    assert!(
        rows.contains(&live) && rows.contains(&cut) && !rows.contains(&ps_only),
        "{rows:?}"
    );
    let mut recent: Vec<String> = ids(&s["recent"])
        .into_iter()
        .chain(ids(&s["recentMore"]))
        .collect();
    recent.sort();
    assert_eq!(recent, [ps_only, plain], "{}", s["recent"]);
}

/// `sessions/<pid>.json` with the status given, as [Fixture::session] is idle.
fn session_as(fx: &Fixture, pid: i32, id: &str, status: &str) {
    fx.session(pid, id);
    let p = fx.home().join("sessions").join(format!("{pid}.json"));
    let mut e: Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
    e["status"] = json!(status);
    fs::write(p, e.to_string()).expect("a registry entry");
}

fn windows_seams() -> Seams {
    Seams {
        sender: std::sync::Arc::new(|_, _| Ok(())),
        is_windows: true,
        ..seams()
    }
}

#[test]
fn a_snoozed_chat_is_off_the_rows_counts_and_recent_and_recent_fills_its_place() {
    let fx = Fixture::new("snooze-hides");
    let (live, other, later) = (sid(1), sid(2), sid(3));
    fx.session(301, &live);
    fx.session(302, &other);
    // an idle chat has a row once it has a transcript
    fx.recent_chat(&live);
    fx.recent_chat(&other);
    let plain: Vec<String> = (10..14).map(sid).collect();
    for id in &plain {
        fx.recent_chat(id);
    }
    // the newest of the five, so it is in the shown Recent before the snooze
    let mut newest = user_line(&later, "hello");
    newest["timestamp"] = json!("2026-10-20T02:00:00Z");
    fx.transcript(&later, &[newest], 0);
    let ps = json!({ "config": { "recent": 2 } });
    let mut ctx = Ctx::default();
    let s = &run_at(&mut ctx, &fx, &ps, instant(NOW), &windows_seams()).snap;
    assert_eq!(ids(&s["rows"]).len(), 2, "{} {}", s["rows"], s["header"]);
    assert_eq!(s["counts"]["idle"], json!(2));
    assert_eq!(s["header"]["snoozed"], json!([]));
    let listed = |s: &Value| ids(&s["recent"]).len() + ids(&s["recentMore"]).len();
    assert_eq!(listed(s), 5);
    assert!(ids(&s["recent"]).contains(&later), "{}", s["recent"]);

    // a live chat and a recent one, both snoozed until long past this pass
    let far = instant(NOW).timestamp_millis() + 3_600_000;
    for (c, t) in [(&live, "Live one"), (&later, "Old one")] {
        ctx.snooze.add(c, t, far, "idle");
    }
    let s = &run_at(&mut ctx, &fx, &ps, instant(NOW), &windows_seams()).snap;
    assert_eq!(ids(&s["rows"]), [other], "{}", s["rows"]);
    assert_eq!(s["counts"]["idle"], json!(1), "{}", s["counts"]);
    let (recent, more) = (ids(&s["recent"]), ids(&s["recentMore"]));
    assert!(!recent.contains(&later) && !more.contains(&later));
    assert!(!recent.contains(&live) && !more.contains(&live));
    // the pool is refilled from the next chats: all four plain ones remain
    assert_eq!(recent.len(), 2, "{recent:?}");
    assert!(recent.iter().all(|r| plain.contains(r)), "{recent:?}");
    assert_eq!(listed(s), 4, "{recent:?} {more:?}");
    assert_eq!(
        s["header"]["snoozed"],
        json!([
            { "sessionId": live, "title": "Live one", "until": far },
            { "sessionId": later, "title": "Old one", "until": far },
        ])
    );
    // the snoozed list is the host's own: masked in the check's diff
    let mut moved = s.clone();
    moved["header"]["snoozed"] = json!([]);
    assert!(diff(s, &moved, MASKS).is_empty());
}

/// Codex's and Antigravity's open chats are rows of the pass, counted, and
/// unread follows their turns.
#[cfg(windows)]
#[test]
fn open_codex_and_antigravity_chats_are_rows_with_their_dots() {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    let fx = Fixture::new("open-chats");
    let (codex, agy) = (sid(1), sid(2));
    let home = fx.root.join("codex");
    let locks = home.join("thread-writer-locks");
    let day = home.join("sessions").join("2026").join("10").join("20");
    fs::create_dir_all(&locks).unwrap();
    fs::create_dir_all(&day).unwrap();
    fs::write(locks.join(format!("{codex}.lock")), "").unwrap();
    let rollout = day.join(format!("rollout-2026-10-20T02-00-00-{codex}.jsonl"));
    let event = |kind: &str| {
        let line = json!({ "timestamp": "2026-10-20T02:00:00Z", "type": "event_msg",
            "payload": { "type": kind, "turn_id": "t" } });
        format!("{line}\n")
    };
    let meta = json!({ "timestamp": "2026-10-20T01:00:00Z", "type": "session_meta",
        "payload": { "id": codex, "cwd": CWD, "originator": "codex_vscode" } });
    fs::write(&rollout, format!("{meta}\n{}", event("task_started"))).unwrap();
    let mut held = fs::File::options()
        .append(true)
        .share_mode(1 | 2)
        .open(&rollout)
        .unwrap();
    let store = fx.root.join(".gemini").join("antigravity-cli");
    let mut logs = store.clone();
    logs.extend(["brain", &agy, ".system_generated", "logs"]);
    fs::create_dir_all(store.join("presence")).unwrap();
    fs::create_dir_all(&logs).unwrap();
    let asked = json!({ "type": "USER_INPUT", "source": "USER_EXPLICIT", "status": "DONE",
        "created_at": "2026-10-20T02:00:00Z",
        "content": "<USER_REQUEST>\ngo\n</USER_REQUEST>" });
    fs::write(logs.join("transcript_full.jsonl"), format!("{asked}\n")).unwrap();
    let _presence = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(store.join("presence").join(format!("{agy}.lock")))
        .unwrap();

    let mut ctx = Ctx::default();
    ctx.codex.holders = Some(|_| Vec::new());
    ctx.agy.holders = Some(|_| Vec::new());
    let ps = json!({ "at": LATER, "config": { "recent": 0 } });
    let now = instant(NOW);
    let out = run_at(&mut ctx, &fx, &ps, now, &windows_seams());
    assert_eq!(row(&out.snap, &codex)["provider"], "codex");
    assert_eq!(row(&out.snap, &codex)["status"], "busy");
    assert_eq!(row(&out.snap, &agy)["provider"], "antigravity");
    assert_eq!(out.snap["counts"]["busy"], 2);

    held.write_all(event("task_complete").as_bytes()).unwrap();
    let next = now + TimeDelta::seconds(3);
    let out = run_at(&mut ctx, &fx, &ps, next, &windows_seams());
    assert_eq!(row(&out.snap, &codex)["status"], "idle");
    assert_eq!(row(&out.snap, &codex)["unread"], true);
    assert_eq!(row(&out.snap, &agy)["unread"], false);

    // a turn stopped by hand leaves no dot: Codex's abort, agy's cancel
    held.write_all(event("task_started").as_bytes()).unwrap();
    run_at(
        &mut ctx,
        &fx,
        &ps,
        now + TimeDelta::seconds(6),
        &windows_seams(),
    );
    let aborted = json!({ "timestamp": "2026-10-20T02:00:00Z", "type": "event_msg",
        "payload": { "type": "turn_aborted", "turn_id": "t", "reason": "interrupted" } });
    held.write_all(format!("{aborted}\n").as_bytes()).unwrap();
    let cancelled = json!({ "type": "GENERIC", "source": "MODEL", "status": "CANCELED",
        "created_at": "2026-10-20T02:00:00Z" });
    fs::write(
        logs.join("transcript_full.jsonl"),
        format!("{asked}\n{cancelled}\n"),
    )
    .unwrap();
    let out = run_at(
        &mut ctx,
        &fx,
        &ps,
        now + TimeDelta::seconds(9),
        &windows_seams(),
    );
    for sid in [&codex, &agy] {
        assert_eq!(row(&out.snap, sid)["status"], "idle");
        assert_eq!(row(&out.snap, sid)["unread"], false);
    }
}

/// A window's tasks are rows among the chats', counted as none of them; a
/// file of a window that is gone makes none, and macOS reads no such file.
#[test]
fn vscode_tasks_are_rows_above_an_idle_chat() {
    let fx = Fixture::new("tasks");
    let id = sid(1);
    fx.session(321, &id);
    fx.recent_chat(&id);
    let dir = fx.data().join("tasks");
    fs::create_dir_all(&dir).expect("data/tasks");
    let start = instant(NOW).timestamp_millis() - 65_000;
    for pid in [7, 8] {
        let f = json!({ "v": 1, "pid": pid, "window": "web",
            "running": [{ "id": 1, "name": "Package", "start": start, "folder": "web", "cwd": CWD }],
            "queued": [{ "id": 2, "name": "Install", "folder": "web", "cwd": CWD }], "held": [] });
        fs::write(dir.join(format!("{pid}.json")), f.to_string()).expect("a task file");
    }
    let with = |is_windows| Seams {
        is_windows,
        procs: Box::new(|| {
            Some(vec![chatq_overlay_collect::types::Proc {
                pid: 7,
                ..Default::default()
            }])
        }),
        ..seams()
    };
    let ps = json!({ "config": { "recent": 0 } });
    let keys = |s: &Value| -> Vec<String> {
        let rows = s["rows"].as_array().expect("rows");
        let key = |r: &Value| r["key"].as_str().unwrap().to_string();
        rows.iter().map(key).collect()
    };
    let s = run_at(&mut Ctx::default(), &fx, &ps, instant(NOW), &with(true)).snap;
    assert_eq!(keys(&s), ["t:7:1", "t:7:2", &format!("s:{id}")]);
    assert_eq!(s["rows"][0]["stateText"], "running 1m");
    let c = &s["counts"];
    assert_eq!(
        (&c["idle"], &c["running"], &c["queued"]),
        (&json!(1), &json!(0), &json!(0))
    );
    let s = run_at(&mut Ctx::default(), &fx, &ps, instant(NOW), &with(false)).snap;
    assert_eq!(keys(&s), [format!("s:{id}")]);
}

#[test]
fn a_snoozed_chat_comes_back_in_the_pass_its_turn_ends() {
    let fx = Fixture::new("snooze-wakes");
    let id = sid(1);
    session_as(&fx, 311, &id, "busy");
    fx.recent_chat(&id);
    let ps = json!({ "config": { "recent": 0 } });
    let mut ctx = Ctx::default();
    let far = instant(NOW).timestamp_millis() + 3_600_000;
    let t0 = instant(NOW);
    let s = &run_at(&mut ctx, &fx, &ps, t0, &windows_seams()).snap;
    assert_eq!(ids(&s["rows"]), std::slice::from_ref(&id));
    ctx.snooze.add(&id, "Busy one", far, "busy");

    // still working: hidden, and the count says none
    let s = &run_at(&mut ctx, &fx, &ps, t0, &windows_seams()).snap;
    assert!(ids(&s["rows"]).is_empty(), "{}", s["rows"]);
    assert_eq!(s["counts"]["busy"], json!(0));
    assert_eq!(s["header"]["snoozed"][0]["sessionId"], json!(id));

    // the turn ends: the row is back in that pass, and nothing is snoozed
    session_as(&fx, 311, &id, "idle");
    let t1 = t0 + TimeDelta::seconds(30);
    let s = &run_at(&mut ctx, &fx, &ps, t1, &windows_seams()).snap;
    assert_eq!(ids(&s["rows"]), std::slice::from_ref(&id), "{}", s["rows"]);
    assert_eq!(s["header"]["snoozed"], json!([]));
    assert!(ctx.snooze.chats.is_empty());
}

/// A turn you stopped leaves no dot and its row says so; one that finished
/// has the dot; the next turn clears the word.
#[test]
fn a_turn_you_stopped_gets_no_unread_dot() {
    let fx = Fixture::new("stopped-by-hand");
    let (cut, done) = (sid(1), sid(2));
    let ends = |id: &str, last: Value| {
        fx.transcript(id, &[user_line(id, "go"), last], 0);
    };
    let reply = |id: &str| {
        json!({ "type": "assistant", "sessionId": id, "timestamp": "2026-10-20T01:01:00Z",
            "message": { "role": "assistant", "stop_reason": "end_turn",
                "content": [{ "type": "text", "text": "Finished." }] } })
    };
    let both = |s: &str| {
        session_as(&fx, 321, &cut, s);
        session_as(&fx, 322, &done, s);
    };
    ends(&cut, reply(&cut));
    ends(&done, reply(&done));
    both("busy");
    let ps = json!({ "config": { "recent": 0 } });
    let mut ctx = Ctx::default();
    let mut at = |s: i64| {
        let t = instant(NOW) + TimeDelta::seconds(s);
        run_at(&mut ctx, &fx, &ps, t, &windows_seams()).snap
    };
    at(0);

    ends(&cut, user_line(&cut, "[Request interrupted by user]"));
    both("idle");
    let s = at(30);
    assert_eq!(row(&s, &cut)["unread"], json!(false));
    assert_eq!(row(&s, &cut)["stoppedByHand"], json!(true));
    assert_eq!(row(&s, &done)["unread"], json!(true));
    assert!(row(&s, &done).get("stoppedByHand").is_none());
    assert_eq!(s["counts"]["unread"], json!(1));
    // a /model typed after the Stop changes nothing
    ends(&cut, user_line(&cut, "<command-name>/model</command-name>"));
    let s = at(60);
    assert_eq!(row(&s, &cut)["stoppedByHand"], json!(true));

    both("busy");
    assert!(row(&at(90), &cut).get("stoppedByHand").is_none());
}

const GB: f64 = 1_073_741_824.0;

/// What the memory seams were asked, `t` seconds past [NOW].
#[derive(Default)]
struct Asked {
    t: Cell<i64>,
    commits: Cell<u32>,
    walks: Cell<u32>,
}

/// [seams] on `asked`'s clock, with Windows' memory: a commit limit of
/// 10 GB with 0.5 left, and Code holding 3 GB while WINWORD (pid 7) grows
/// half a GB a minute from 1 GB.
fn memory_seams(asked: &Rc<Asked>) -> Seams {
    let (a, b, c) = (asked.clone(), asked.clone(), asked.clone());
    Seams {
        sender: std::sync::Arc::new(|_, _| Ok(())),
        clock: Box::new(move || instant(NOW) + TimeDelta::seconds(a.t.get())),
        commit: Box::new(move || {
            b.commits.set(b.commits.get() + 1);
            Some((10.0 * GB, 0.5 * GB))
        }),
        sums: Box::new(move || {
            c.walks.set(c.walks.get() + 1);
            let word = GB + 0.5 * GB * c.t.get() as f64 / 60.0;
            Ok(Some(vec![
                ProcBytes {
                    pid: 8,
                    name: "Code".into(),
                    bytes: 3.0 * GB,
                },
                ProcBytes {
                    pid: 7,
                    name: "WINWORD".into(),
                    bytes: word,
                },
            ]))
        }),
        ..seams()
    }
}

#[test]
fn the_pass_fills_memory_and_leaks_from_the_seams_on_one_clock() {
    let fx = Fixture::new("memory-leaks");
    // PowerShell's own header is not taken
    let ps = json!({
        "config": { "recent": 0, "memoryWarn": 90, "leakGB": 2 },
        "header": { "memory": null, "leaks": [] },
    });
    let asked = Rc::new(Asked::default());
    let seams = memory_seams(&asked);
    let mut ctx = Ctx::default();
    let mut said = Vec::new();
    let mut at = |t: i64, ctx: &mut Ctx| {
        asked.t.set(t);
        let out = run_at(ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(t), &seams);
        said.extend(out.said.clone());
        out
    };

    // the first pass: one walk, which memory's top programs share
    let s = at(0, &mut ctx).snap;
    assert_eq!(
        s["header"]["memory"],
        json!({ "percent": 95, "freeGB": 0.5, "top": ["Code 3 GB", "WINWORD 1 GB"] })
    );
    assert_eq!(s["header"]["leaks"], json!([]));
    assert_eq!(s["header"]["notes"][0]["kind"], "memory");
    assert_eq!((asked.commits.get(), asked.walks.get()), (1, 1));

    // the commit figures 10 s apart, the walk a minute apart
    for t in (2..=598).step_by(2) {
        let s = at(t, &mut ctx).snap;
        assert_eq!(asked.commits.get() as i64, t / 10 + 1, "at {t}s");
        assert_eq!(asked.walks.get() as i64, t / 60 + 1, "at {t}s");
        assert_eq!(s["header"]["leaks"], json!([]), "at {t}s");
    }

    // 10 minutes on, WINWORD grew 5 GB: a leak, and the top programs anew
    let s = at(600, &mut ctx).snap;
    assert_eq!(
        s["header"]["leaks"],
        json!([{ "name": "WINWORD", "grewGB": 5.0, "nowGB": 6.0, "pid": 7, "minutes": 10 }])
    );
    assert_eq!(
        s["header"]["memory"]["top"],
        json!(["WINWORD 6 GB", "Code 3 GB"])
    );
    for t in (602..=660).step_by(2) {
        at(t, &mut ctx);
    }
    assert_eq!((asked.commits.get(), asked.walks.get()), (67, 12));

    // each said once, with news for a host's tray
    assert_eq!(
        said,
        [
            "memory low: 95% used, 0.5 GB left - most: Code 3 GB, WINWORD 1 GB",
            "WINWORD grew 5 GB in 10 min, now 6 GB (pid 7) - it may be leaking",
        ]
    );
    assert_eq!(ctx.mem.news.as_ref().map(|m| m.percent), Some(95));
    assert_eq!(ctx.leaks.news.len(), 1);
}

#[test]
fn the_header_carries_sys_after_the_leaks() {
    let fx = Fixture::new("sys");
    let ps = json!({ "config": { "recent": 0 } });
    let asked = Rc::new(Cell::new(0));
    let (n, dir) = (asked.clone(), fx.data());
    let seams = Seams {
        sys: Box::new(move |d: &Path| {
            n.set(n.get() + 1);
            assert_eq!(d, dir);
            Some(SysRead {
                pct: 63,
                avail: 11.84 * GB,
                total: 31.86 * GB,
                disk: Some((412.64 * GB, 931.46 * GB)),
            })
        }),
        ..seams()
    };
    let mut ctx = Ctx::default();
    let h = run_at(&mut ctx, &fx, &ps, instant(NOW), &seams).snap["header"].clone();
    let keys: Vec<&str> = h
        .as_object()
        .expect("a header")
        .keys()
        .map(String::as_str)
        .collect();
    let at = |k: &str| {
        keys.iter()
            .position(|x| *x == k)
            .unwrap_or_else(|| panic!("no {k}"))
    };
    assert_eq!(at("sys"), at("leaks") + 1, "{keys:?}");
    let sys = h["sys"].as_object().expect("sys");
    assert_eq!(
        sys.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "memPct",
            "memFreeGB",
            "memTotalGB",
            "diskDrive",
            "diskFreeGB",
            "diskTotalGB"
        ]
    );
    assert_eq!(
        (&sys["memPct"], &sys["memFreeGB"], &sys["memTotalGB"]),
        (&json!(63), &json!(11.8), &json!(31.9))
    );
    assert_eq!(
        (&sys["diskFreeGB"], &sys["diskTotalGB"]),
        (&json!(412.6), &json!(931.5))
    );
    assert!(sys["diskDrive"].as_str().is_some_and(|d| !d.is_empty()));
    assert_eq!(asked.get(), 1);

    // the next pass, 4 s on, writes the same figures without a read
    let next = instant(NOW) + TimeDelta::seconds(4);
    let again = run_at(&mut ctx, &fx, &ps, next, &seams).snap["header"]["sys"].clone();
    assert_eq!((&again, asked.get()), (&h["sys"], 1));

    // no memory read: a null, and the old host's shape
    let blind = run(&mut Ctx::default(), &fx, &ps).snap;
    assert_eq!(blind["header"]["sys"], Value::Null);
}

#[test]
fn a_setting_powershell_cannot_cast_is_its_halfs_log_line_alone() {
    let fx = Fixture::new("memory-cast");
    let ps = json!({ "config": { "recent": 0, "memoryWarn": "lots", "leakGB": "much" } });
    let asked = Rc::new(Asked::default());
    let mut ctx = Ctx::default();
    let out = run_at(&mut ctx, &fx, &ps, instant(NOW), &memory_seams(&asked));
    let ours: Vec<&str> = out
        .logs
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("leak: ") || l.starts_with("memory: "))
        .collect();
    assert_eq!(
        ours,
        [
            "leak: Cannot convert value \"much\" to type \"System.Double\".",
            "memory: Cannot convert value \"lots\" to type \"System.Int32\".",
        ]
    );
    let h = &out.snap["header"];
    assert_eq!(
        (&h["memory"], &h["leaks"], &h["error"]),
        (&Value::Null, &json!([]), &Value::Null)
    );
    assert!(out.said.is_empty());
    assert_eq!((asked.commits.get(), asked.walks.get()), (0, 0));
}

#[test]
fn usage_reads_the_cache_and_takes_powershells_live_figure() {
    let fx = Fixture::new("usage");
    let fetched = instant(NOW).timestamp_millis() - 7 * 60_000;
    let cache = json!({ "numStartups": 3, "cachedUsageUtilization": {
        "utilization": { "limits": [
            { "kind": "session", "percent": 40, "resets_at": "2026-10-20T05:59:59.855Z", "severity": "normal" },
            { "kind": "weekly_all", "percent": 12.4, "resets_at": "2026-10-24T00:00:00Z" },
            { "kind": "weekly_scoped", "percent": 0, "scope": { "model": { "display_name": "Opus" } } },
        ] },
        "fetchedAtMs": fetched } });
    fs::write(fx.home().join(".claude.json"), cache.to_string()).expect(".claude.json");
    // as PowerShell's pass saved it: the cache newer than its last live
    // answer, which a 429 left waiting till 12:30; Codex's asked since
    let codex = json!({ "provider": "Codex", "source": "live", "at": fetched + 5 * 60_000,
        "stale": false, "why": null,
        "windows": [{ "label": "5h", "percent": 7, "resetsAt": null, "severity": "normal", "limited": false }],
        "spentAt": null, "plan": "plus", "home": "C:/u/.codex", "status": "11:58" });
    let claude = json!({ "provider": "Claude", "source": "cache", "at": fetched, "stale": false,
        "why": "rate-limited until 12:30",
        "windows": [
            { "label": "5h", "percent": 40, "resetsAt": 1_792_476_000_000_i64, "severity": "normal", "limited": false },
            { "label": "week", "percent": 12, "resetsAt": 1_792_800_000_000_i64, "severity": "normal", "limited": false },
        ],
        "spentAt": 1_792_458_000_000_i64, "plan": null, "home": null, "status": "cached 11:53, retry 12:30" });
    let ps = json!({
        "config": { "recent": 0, "liveUsage": true, "codexUsage": true, "copilotUsage": false },
        "header": {
            "usage": [claude, codex], "usageWhy": "rate-limited until 12:30",
            "usageText": "Claude 5h 40% \u{00B7} week 12%  \u{00B7}  Codex 5h 7%",
            "liveHold": 1_792_467_000_000_i64,
        },
    });
    let mut ctx = Ctx::default();
    let s = run(&mut ctx, &fx, &ps).snap;
    let h = &s["header"];
    assert_eq!(h["usage"], ps["header"]["usage"], "{}", h["usage"]);
    assert_eq!(h["usageText"], ps["header"]["usageText"]);
    assert_eq!(h["error"], Value::Null);
    let got: Vec<String> = diff(&ps, &s, MASKS)
        .into_iter()
        .map(|d| d.path)
        .filter(|p| p.starts_with("header.usage"))
        .collect();
    assert!(got.is_empty(), "{got:?}");

    // live usage off here: no why, so no wait either; Codex's live figure
    // is still PowerShell's
    let mut off = ps.clone();
    off["config"]["liveUsage"] = json!(false);
    let s = run(&mut Ctx::default(), &fx, &off).snap;
    assert_eq!(s["header"]["usage"][0]["why"], Value::Null);
    assert_eq!(s["header"]["usage"][0]["status"], "cached 11:53");
    assert_eq!(s["header"]["usage"][1], ps["header"]["usage"][1]);

    // a held Keychain goes through where it is held, else no key at all
    assert_eq!(h.get("keychainHeld"), None);
    let mut held = ps.clone();
    held["header"]["keychainHeld"] = json!("refused");
    let s = run(&mut Ctx::default(), &fx, &held).snap;
    assert_eq!(s["header"]["keychainHeld"], "refused");
    assert!(
        diff(&ps, &s, MASKS)
            .iter()
            .all(|d| d.path != "header.keychainHeld")
    );
}

#[test]
fn the_token_sums_the_host_holds_are_header_tokens_after_usage_text_and_else_absent() {
    let fx = Fixture::new("tokens");
    let ps = json!({ "config": { "recent": 0 }, "header": { "usageText": "Claude 5h 3%" } });
    let held = json!({ "at": 1, "priced": "2026-12-16", "skipped": 0, "unpriced": [],
        "today": { "tokens": 5, "turns": 1, "cost": 0.5, "saved": null },
        "hour": null, "project": null, "model": null });
    let pass_with = |tokens: Option<Value>| {
        let env = fx.env();
        let mut p = Pass::start(instant(NOW), env.zone);
        p.slice_ms = i64::MAX;
        let mut inputs = PsInputs::from_snapshot(&ps);
        inputs.tokens = tokens;
        let plat = Plat {
            windows: false,
            mac: false,
        };
        let mut ctx = Ctx::default();
        ctx.config
            .step(Some(&inputs), &fx.paths().core.config(), plat, env.fl);
        pass(&mut ctx, &inputs, &fx.paths(), &p, &seams(), &env).snap
    };
    let s = pass_with(Some(held.clone()));
    assert_eq!(s["header"]["tokens"], held);
    let keys: Vec<&str> = s["header"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let at = keys.iter().position(|k| *k == "usageText").unwrap();
    assert_eq!(keys[at + 1], "tokens");
    // none held: the key is not there, not null
    let s = pass_with(None);
    assert!(s["header"].get("tokens").is_none());
    // the PowerShell snapshot never has one, so a check day's diff masks it
    let (checked, theirs) = (pass_with(Some(held)), pass_with(None));
    assert!(!diff(&theirs, &checked, MASKS).is_empty());
    let mut masks = MASKS.to_vec();
    masks.extend_from_slice(chatq_overlay_collect::diff::CHECK_MASKS);
    assert!(diff(&theirs, &checked, &masks).is_empty());
}

// ---------------------------------------------------------------- the cut-off look

/// [run_at] with the pass making the cut-off rows itself, as the shadow asks.
fn run_native(ctx: &mut Ctx, fx: &Fixture, ps: &Value, now: Instant) -> PassOut {
    run_native_with(ctx, fx, ps, now, &seams())
}

/// [run_native] over `seams`.
fn run_native_with(
    ctx: &mut Ctx,
    fx: &Fixture,
    ps: &Value,
    now: Instant,
    seams: &Seams,
) -> PassOut {
    let env = fx.env();
    let mut p = Pass::start(now, env.zone);
    p.slice_ms = i64::MAX;
    let mut inputs = PsInputs::from_snapshot(ps);
    inputs.native_look = true;
    let plat = Plat {
        windows: false,
        mac: false,
    };
    ctx.config
        .step(Some(&inputs), &fx.paths().core.config(), plat, env.fl);
    pass(ctx, &inputs, &fx.paths(), &p, seams, &env)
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

fn native_config(cut_off: bool, auto: &str) -> Value {
    json!({ "config": { "recent": 0, "cutOff": cut_off, "autoContinue": auto } })
}

#[test]
fn the_native_look_makes_the_cut_off_rows_and_keeps_those_under_12_hours() {
    let fx = Fixture::new("native-look-keep");
    let (young, old, ahead, plain) = (sid(1), sid(2), sid(3), sid(4));
    cut_chat(&fx, &young, "2026-10-20T01:00:00Z", None);
    cut_chat(&fx, &old, "2026-10-19T10:00:00Z", None);
    // cut off 17 hours ago, its reset still ahead
    let ahead_secs = instant("2026-10-20T06:00:00Z").timestamp();
    cut_chat(&fx, &ahead, "2026-10-19T10:00:00Z", Some(ahead_secs));
    fx.recent_chat(&plain);
    touched(&fx.transcript_path(&plain));
    let ps = native_config(true, "off");
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));

    assert_eq!(ctx.cut.scan.len(), 3, "the look reads all three");
    assert_eq!(ctx.cut.reads, 4, "and the plain chat, which is no cut-off");
    let mut got = ids(&out.snap["rows"]);
    got.sort();
    assert_eq!(got, [young.clone(), ahead.clone()], "{}", out.snap["rows"]);
    assert_eq!(out.cutoff.len(), 2);
    assert_eq!(row(&out.snap, &young)["status"], "cutoff");
    assert_eq!(row(&out.snap, &ahead)["resetsAt"], json!(ahead_secs * 1000));
    assert_eq!(out.snap["counts"]["cutOff"], json!(2));
    assert_eq!(out.snap["header"]["error"], Value::Null);
}

#[test]
fn the_look_runs_for_the_ask_when_the_rows_are_off_and_not_when_nothing_wants_it() {
    let fx = Fixture::new("native-look-gate");
    let id = sid(1);
    cut_chat(&fx, &id, "2026-10-20T01:00:00Z", None);

    // rows off, the ask on (the default): read, but no row
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &native_config(false, "ask"), instant(NOW));
    assert_eq!(ctx.cut.scan.len(), 1);
    assert!(out.cutoff.is_empty() && ids(&out.snap["rows"]).is_empty());

    // nothing asks for it: not read, and what was read is let go
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &native_config(false, "off"), instant(NOW));
    assert_eq!(ctx.cut.reads, 0);
    assert!(ctx.cut.scan.is_empty() && out.cutoff.is_empty());
}

#[test]
fn the_look_is_a_minute_apart_and_reads_what_moved() {
    let fx = Fixture::new("native-look-cadence");
    let (first, second) = (sid(1), sid(2));
    cut_chat(&fx, &first, "2026-10-20T01:00:00Z", None);
    let ps = native_config(true, "off");
    let mut ctx = Ctx::default();
    run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(ctx.cut.reads, 1);

    // a chat cut off since is not seen within the minute
    cut_chat(&fx, &second, "2026-10-20T02:00:00Z", None);
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(30));
    assert_eq!(ctx.cut.reads, 1);
    assert_eq!(ids(&out.snap["rows"]), std::slice::from_ref(&first));

    // a minute on, it is: only the new transcript is read
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(61));
    assert_eq!(ctx.cut.reads, 2);
    let mut got = ids(&out.snap["rows"]);
    got.sort();
    assert_eq!(got, [first, second]);
}

#[test]
fn the_hosts_look_counts_its_minute_on_the_monotonic_clock_not_the_wall() {
    let fx = Fixture::new("native-look-mono");
    let ps = native_config(true, "off");
    let env = fx.env();
    let mut ctx = Ctx::default();
    // one pass of the host's own look, the wall at `wall_at` and the
    // monotonic clock at `mono_ms`; whether the cadence started a scan
    let mut scans = |wall_at: Instant, mono_ms: i64| {
        let mut p = Pass::start(wall_at, env.zone);
        p.slice_ms = i64::MAX;
        p.mono_ms = mono_ms;
        let mut inputs = PsInputs::from_snapshot(&ps);
        inputs.native_look = true;
        inputs.worker = true;
        let plat = Plat {
            windows: false,
            mac: false,
        };
        ctx.config
            .step(Some(&inputs), &fx.paths().core.config(), plat, env.fl);
        pass(&mut ctx, &inputs, &fx.paths(), &p, &seams(), &env)
            .scan
            .is_some()
    };
    let t = instant(NOW);
    assert!(scans(t, 1_000), "the first pass looks");
    // the wall set an hour forward within the minute: not a look
    assert!(!scans(t + TimeDelta::hours(1), 31_000));
    // the wall set a day back after the minute: still a look
    assert!(scans(t - TimeDelta::days(1), 61_000));
    // and a minute of the wall alone, with the monotonic clock held, is not
    assert!(!scans(t + TimeDelta::seconds(200), 62_000));
}

#[test]
fn the_native_look_takes_a_restarts_rows_from_powershell_only_while_the_crash_continue_runs() {
    let fx = Fixture::new("native-look-restart");
    let (ps_limit, restarted, mine) = (sid(1), sid(2), sid(3));
    cut_chat(&fx, &mine, "2026-10-20T01:00:00Z", None);
    let mut ps = native_config(true, "off");
    ps["rows"] = json!([
        { "key": format!("c:{ps_limit}"), "sessionId": ps_limit, "status": "cutoff", "stop": "overloaded" },
        { "key": format!("c:{restarted}"), "sessionId": restarted, "status": "cutoff", "stop": "restart" },
    ]);

    // where the pass does not run the look, PowerShell's rows are the rows
    let plain = run(&mut Ctx::default(), &fx, &ps);
    let mut got = ids(&plain.snap["rows"]);
    got.sort();
    assert_eq!(got, [ps_limit.clone(), restarted.clone()]);

    // with the crash continue on, the scan that continues is PowerShell's:
    // its restart rows stand
    let mut crash = ps.clone();
    crash["config"]["autoContinueCrash"] = json!(true);
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &crash, instant(NOW));
    let mut got = ids(&out.snap["rows"]);
    got.sort();
    assert_eq!(
        got,
        [restarted.clone(), mine.clone()],
        "{}",
        out.snap["rows"]
    );

    // with it off, the restart rows are the pass's own, from the notes: with
    // none, there are none
    let mut ctx = Ctx::default();
    ctx.hostwork.alive = Some(Box::new(|_, _| false));
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(
        ids(&out.snap["rows"]),
        std::slice::from_ref(&mine),
        "{}",
        out.snap["rows"]
    );

    // a note of a host that is gone, whose chat's last message owes an answer
    let theirs = sid(4);
    let t = fx.transcript(&theirs, &[user_line(&theirs, "go on")], 0);
    touched(&t);
    let host_work = fx.paths().host_work();
    fs::create_dir_all(&host_work).expect("host-work");
    let note = json!({
        "v": 1, "hostPid": 4242, "hostStart": "2026-10-20T00:00:00.0000000Z",
        "at": "2026-10-20T02:50:00.0000000Z",
        "chats": [{ "sessionId": theirs, "cwd": CWD, "file": t.to_string_lossy(), "why": "turn", "size": 1 }],
    });
    fs::write(host_work.join("4242.json"), note.to_string()).expect("a note");
    let mut ctx = Ctx::default();
    ctx.hostwork.alive = Some(Box::new(|_, _| false));
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    let mut got = ids(&out.snap["rows"]);
    got.sort();
    assert_eq!(got, [mine, theirs.clone()], "{}", out.snap["rows"]);
    assert_eq!(row(&out.snap, &theirs)["stop"], "restart");
    assert_eq!(ctx.restart.scan.len(), 1);

    // and the host still running: nothing was cut off
    let mut ctx = Ctx::default();
    ctx.hostwork.alive = Some(Box::new(|_, _| true));
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert!(ctx.restart.scan.is_empty());
    assert!(!ids(&out.snap["rows"]).contains(&theirs));

    // with cutOff off neither shows, as Update-ChatOverlayData's CutOff
    let mut off = native_config(false, "ask");
    off["rows"] = ps["rows"].clone();
    let out = run_native(&mut Ctx::default(), &fx, &off, instant(NOW));
    assert!(out.cutoff.is_empty() && ids(&out.snap["rows"]).is_empty());
}

#[test]
fn the_looks_error_stands_before_those_of_the_parts_that_run_in_powershell() {
    let fx = Fixture::new("native-look-error");
    let id = sid(1);
    let lines = [
        user_line(&id, "ask"),
        json!({
            "type": "assistant", "uuid": "u", "timestamp": "2026-10-20T01:00:00Z",
            "isApiErrorMessage": true, "error": "rate_limit",
            "message": { "role": "assistant", "content": "limit" },
            "quotaLimits": { "resetsAt": "abc" },
        }),
    ];
    touched(&fx.transcript(&id, &lines, 0));
    let ps = native_config(true, "off");
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("cut off: Cannot convert"), "{e}");
    assert!(ctx.cut.scan.is_empty());

    // a restart's error is PowerShell's while the crash continue runs there
    // (else the pass makes the restart rows itself, and PowerShell's error is
    // not its). Auto-continue's and the reset ask's are the pass's own now:
    // PowerShell's are not taken
    let mut with = ps.clone();
    with["header"] = json!({ "error": "reset ask: boom" });
    let out = run_native(&mut Ctx::default(), &fx, &with, instant(NOW));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("cut off: Cannot convert"), "{e}");
    let mut auto = ps.clone();
    auto["header"] = json!({ "error": "auto-continue: boom" });
    let out = run_native(&mut Ctx::default(), &fx, &auto, instant(NOW));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("cut off: Cannot convert"), "{e}");
    let mut crash = ps.clone();
    crash["config"]["autoContinueCrash"] = json!(true);
    crash["header"] = json!({ "error": "restart: boom" });
    let out = run_native(&mut Ctx::default(), &fx, &crash, instant(NOW));
    assert_eq!(out.snap["header"]["error"], "restart: boom");
    let mut own = ps.clone();
    own["header"] = json!({ "error": "restart: boom" });
    let out = run_native(&mut Ctx::default(), &fx, &own, instant(NOW));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("cut off: Cannot convert"), "{e}");

    // a PowerShell look's own error is no longer the pass's to repeat
    let mut theirs = ps.clone();
    theirs["header"] = json!({ "error": "cut off: elsewhere" });
    let out = run_native(&mut Ctx::default(), &fx, &theirs, instant(NOW));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("cut off: Cannot convert"), "{e}");
}

// ---------------------------------------------------------------- the restart look

/// A transcript of `id` whose last message owes an answer, and the note of
/// the gone host 4242 listing it, with the fields of `extra` over it.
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

/// A context whose host-work check finds every host gone.
fn ctx_hosts_gone() -> Ctx {
    let mut ctx = Ctx::default();
    ctx.hostwork.alive = Some(Box::new(|_, _| false));
    ctx
}

#[test]
fn the_restart_rows_come_from_the_host_work_notes_with_what_they_say() {
    let fx = Fixture::new("restart-rows");
    let id = sid(1);
    gone_host(&fx, &id, json!({ "cause": "oom" }));
    let mut ctx = ctx_hosts_gone();
    let out = run_native(&mut ctx, &fx, &native_config(true, "off"), instant(NOW));

    assert_eq!(out.cutoff.len(), 1, "{}", out.snap["rows"]);
    let c = &out.cutoff[0];
    assert_eq!(c.id, id);
    assert_eq!(c.why, "restart");
    assert_eq!(c.host_pid, 4242);
    assert!(c.mid && c.tasks.is_empty());
    assert_eq!(c.cause, "oom");
    assert_eq!(c.cwd, CWD);
    assert_eq!(c.limit_uuid, "h4242");
    assert_eq!(row(&out.snap, &id)["status"], "cutoff");
    // the row says why the host went, else only that a restart did
    assert_eq!(row(&out.snap, &id)["stop"], "oom");
    assert_eq!(out.snap["counts"]["cutOff"], json!(1));
}

#[test]
fn the_restart_look_reads_host_work_and_never_the_shadows_own_notes() {
    let fx = Fixture::new("restart-host-work");
    let id = sid(1);
    gone_host(&fx, &id, json!({}));
    let paths = fx.paths();
    assert!(paths.host_work().ends_with("host-work"));
    assert_ne!(paths.host_work(), paths.host_work_shadow());

    // the note moved to the shadow's folder is not read
    fs::create_dir_all(paths.host_work_shadow()).expect("the shadow's folder");
    fs::rename(
        paths.host_work().join("4242.json"),
        paths.host_work_shadow().join("4242.json"),
    )
    .expect("the note moves");
    let mut ctx = ctx_hosts_gone();
    let out = run_native(&mut ctx, &fx, &native_config(true, "off"), instant(NOW));
    assert!(ctx.restart.scan.is_empty() && out.cutoff.is_empty());

    // and the same note in host-work is
    fs::rename(
        paths.host_work_shadow().join("4242.json"),
        paths.host_work().join("4242.json"),
    )
    .expect("the note moves back");
    let mut ctx = ctx_hosts_gone();
    run_native(&mut ctx, &fx, &native_config(true, "off"), instant(NOW));
    assert_eq!(ctx.restart.scan.len(), 1);
}

#[test]
fn a_note_waiting_for_the_log_is_looked_at_again_within_the_minute() {
    let fx = Fixture::new("restart-again");
    let id = sid(1);
    gone_host(&fx, &id, json!({}));
    // a log of VS Code's with nothing of host 4242 yet: its exit is to come
    let log_dir = fx.root.join("code-logs").join("20261020T024900");
    fs::create_dir_all(&log_dir).expect("a log folder");
    let log = log_dir.join("main.log");
    fs::write(&log, "2026-10-20 02:49:30.000 [info] hello\n").expect("a log");
    fs::OpenOptions::new()
        .write(true)
        .open(&log)
        .expect("the log")
        .set_modified((instant(NOW) - TimeDelta::minutes(1)).into())
        .expect("a write time");
    let mut sm = seams();
    sm.code_logs = Some(vec![fx.root.join("code-logs")]);

    let ps = native_config(true, "off");
    let mut ctx = ctx_hosts_gone();
    let out = run_native_with(&mut ctx, &fx, &ps, instant(NOW), &sm);
    assert!(ctx.restart.scan.is_empty() && out.cutoff.is_empty());

    // 31 s on, inside the minute: looked at again for the 2 s it set itself,
    // and 30 s after the host was found gone the log is given up on
    let out = run_native_with(
        &mut ctx,
        &fx,
        &ps,
        instant(NOW) + TimeDelta::seconds(31),
        &sm,
    );
    assert_eq!(out.cutoff.len(), 1, "{}", out.snap["rows"]);
    assert_eq!(out.cutoff[0].cause, "");
}

#[test]
fn the_restart_looks_error_stands_after_the_cut_offs_and_before_powershells_and_the_scan_stays() {
    let fx = Fixture::new("restart-error");
    // a limit record the cut-off look cannot cast: its error comes first
    let bad = sid(1);
    let lines = [
        user_line(&bad, "ask"),
        json!({
            "type": "assistant", "uuid": "u", "timestamp": "2026-10-20T01:00:00Z",
            "isApiErrorMessage": true, "error": "rate_limit",
            "message": { "role": "assistant", "content": "limit" },
            "quotaLimits": { "resetsAt": "abc" },
        }),
    ];
    touched(&fx.transcript(&bad, &lines, 0));
    let id = sid(2);
    gone_host(&fx, &id, json!({}));
    let ps = native_config(true, "off");
    let mut ctx = ctx_hosts_gone();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("cut off: Cannot convert"), "{e}");
    assert_eq!(ctx.restart.scan.len(), 1);

    // a host pid that will not cast: the restart look's error overwrites it,
    // and the rows of the look before stand
    gone_host(&fx, &id, json!({ "hostPid": "abc" }));
    let later = instant(NOW) + TimeDelta::seconds(61);
    let out = run_native(&mut ctx, &fx, &ps, later);
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("restart: Cannot convert"), "{e}");
    assert_eq!(ctx.restart.scan.len(), 1);
    assert_eq!(ids(&out.snap["rows"]), std::slice::from_ref(&id));

    // and PowerShell's reset ask error is not taken after it
    let mut with = ps.clone();
    with["header"] = json!({ "error": "reset ask: boom" });
    let out = run_native(&mut ctx, &fx, &with, later + TimeDelta::seconds(61));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("restart: Cannot convert"), "{e}");
}

#[test]
fn while_the_crash_continue_runs_powershells_auto_error_is_still_not_taken() {
    let fx = Fixture::new("crash-auto-error");
    let id = sid(1);
    gone_host(&fx, &id, json!({}));
    let mut crash = native_config(true, "off");
    crash["config"]["autoContinueCrash"] = json!(true);
    let mut ctx = ctx_hosts_gone();
    // PowerShell's auto-continue error is the pass's to make, not taken
    let mut with = crash.clone();
    with["header"] = json!({ "error": "auto-continue: boom" });
    let out = run_native(&mut ctx, &fx, &with, instant(NOW));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(!e.starts_with("auto-continue: boom"), "{e}");
    // the borrowed restart's is taken, the reset ask's is not
    let mut ctx = ctx_hosts_gone();
    let mut with = crash.clone();
    with["header"] = json!({ "error": "restart: boom" });
    let out = run_native(&mut ctx, &fx, &with, instant(NOW));
    assert_eq!(out.snap["header"]["error"], "restart: boom");
    let mut ctx = ctx_hosts_gone();
    let mut with = crash;
    with["header"] = json!({ "error": "reset ask: boom" });
    let out = run_native(&mut ctx, &fx, &with, instant(NOW));
    assert_eq!(out.snap["header"]["error"], Value::Null);
}

#[test]
fn the_restart_look_is_dropped_when_nothing_serves_it_and_gated_on_the_rows_and_the_ask() {
    let fx = Fixture::new("restart-gate");
    let id = sid(1);
    gone_host(&fx, &id, json!({}));
    let at = |s: i64| instant(NOW) + TimeDelta::seconds(s);
    let mut ctx = ctx_hosts_gone();
    let on = native_config(true, "off");
    run_native(&mut ctx, &fx, &on, at(0));
    assert_eq!(ctx.restart.scan.len(), 1);

    // within the minute the scan stands, whatever the notes now say
    let note = fx.paths().host_work().join("4242.json");
    let text = fs::read_to_string(&note).expect("the note");
    fs::remove_file(&note).expect("the note goes");
    run_native(&mut ctx, &fx, &on, at(30));
    assert_eq!(ctx.restart.scan.len(), 1);
    // at the next look it is gone with the note
    run_native(&mut ctx, &fx, &on, at(61));
    assert!(ctx.restart.scan.is_empty());

    // nothing on: the scan is let go at once
    fs::write(&note, &text).expect("the note again");
    run_native(&mut ctx, &fx, &on, at(122));
    assert_eq!(ctx.restart.scan.len(), 1);
    ctx.config = Default::default();
    run_native(&mut ctx, &fx, &native_config(false, "off"), at(123));
    assert!(ctx.restart.scan.is_empty());

    // the ask alone serves it: read, but no row
    ctx.config = Default::default();
    let out = run_native(&mut ctx, &fx, &native_config(false, "ask"), at(184));
    assert_eq!(ctx.restart.scan.len(), 1);
    assert!(out.cutoff.is_empty());

    // a look due only for a chat set to always (neither the rows nor the ask)
    // reads no restart
    fs::write(
        fx.paths().core.auto_state(),
        json!({ "chats": { "x": { "auto": "always" } } }).to_string(),
    )
    .expect("auto-continue.json");
    ctx.config = Default::default();
    run_native(&mut ctx, &fx, &native_config(false, "off"), at(245));
    assert!(ctx.restart.scan.is_empty());

    // while the crash continue runs, a scan left from before does not return
    ctx.config = Default::default();
    run_native(&mut ctx, &fx, &on, at(306));
    assert_eq!(ctx.restart.scan.len(), 1);
    let mut crash = on.clone();
    crash["config"]["autoContinueCrash"] = json!(true);
    ctx.config = Default::default();
    run_native(&mut ctx, &fx, &crash, at(307));
    assert!(ctx.restart.scan.is_empty());
}

// ---------------------------------------------------------------- the auto states

/// A chat the limit cut off at 01:00, its reset at 04:00 (after [NOW]),
/// auto-continue's mode `mode` and its switch turned on the day before.
fn auto_fixture(name: &str, mode: &str) -> (Fixture, String) {
    let fx = Fixture::new(name);
    let id = sid(1);
    let reset = instant("2026-10-20T04:00:00Z").timestamp();
    cut_chat(&fx, &id, "2026-10-20T01:00:00Z", Some(reset));
    write_config(&fx.data(), json!({ "autoContinue": mode }));
    write_auto(&fx, json!({ "since": "2026-10-19T00:00:00Z" }));
    (fx, id)
}

fn write_auto(fx: &Fixture, body: Value) {
    fs::write(fx.data().join("auto-continue.json"), body.to_string()).expect("auto-continue.json");
}

/// `data/auto/<id>_lim-<id>.json`: the marker of the cut-off [cut_chat] makes.
fn write_marker(fx: &Fixture, id: &str, body: Value) {
    let dir = fx.paths().auto_dir();
    fs::create_dir_all(&dir).expect("data/auto");
    fs::write(dir.join(format!("{id}_lim-{id}.json")), body.to_string()).expect("a marker");
}

fn auto_state(out: &PassOut, id: &str) -> String {
    row(&out.snap, id)["auto"]["state"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[test]
fn the_auto_state_of_a_cut_off_row_is_ready_when_the_switch_is_on_and_nothing_stands_in_the_way() {
    let (fx, id) = auto_fixture("auto-ready", "on");
    let ps = native_config(true, "on");
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(auto_state(&out, &id), "ready", "{}", out.snap["rows"]);
    assert_eq!(out.snap["counts"]["auto"], json!(0));
    assert_eq!(out.snap["header"]["error"], Value::Null);
    assert!(ctx.auto.declined_raw.is_empty());
    assert!(ctx.auto.states.contains_key(&id));
}

#[test]
fn with_the_switch_off_the_rows_say_off_and_no_marker_is_read() {
    let (fx, id) = auto_fixture("auto-off", "off");
    write_marker(&fx, &id, json!({ "answer": "leave" }));
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &native_config(true, "off"), instant(NOW));
    assert_eq!(auto_state(&out, &id), "off", "{}", out.snap["rows"]);
    assert!(ctx.auto.markers.is_none());
    assert_eq!(out.snap["header"]["error"], Value::Null);

    // one chat set to always wants it all the same
    write_auto(
        &fx,
        json!({ "since": "2026-10-19T00:00:00Z", "chats": { id.clone(): { "auto": "always" } } }),
    );
    fs::remove_file(fx.paths().auto_dir().join(format!("{id}_lim-{id}.json"))).expect("rm");
    let out = run_native(&mut ctx, &fx, &native_config(true, "off"), instant(NOW));
    assert_eq!(auto_state(&out, &id), "ready", "{}", out.snap["rows"]);
}

#[test]
fn a_chat_set_to_never_says_never_and_a_streak_of_failures_says_stopped() {
    let (fx, id) = auto_fixture("auto-never-stopped", "on");
    write_auto(
        &fx,
        json!({ "since": "2026-10-19T00:00:00Z", "chats": { id.clone(): { "auto": "never" } } }),
    );
    let ps = native_config(true, "on");
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(auto_state(&out, &id), "never", "{}", out.snap["rows"]);

    // the file moved: read again, in the same context
    write_auto(
        &fx,
        json!({ "since": "2026-10-19T00:00:00Z", "streak": { id.clone(): 2 } }),
    );
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(auto_state(&out, &id), "stopped", "{}", out.snap["rows"]);
}

#[test]
fn a_chat_held_by_a_terminal_says_terminal() {
    let (fx, id) = auto_fixture("auto-terminal", "on");
    let e = json!({
        "pid": 4242, "sessionId": id, "cwd": CWD, "status": "idle",
        "kind": "interactive", "entrypoint": "cli",
        "startedAt": instant("2026-01-01T00:00:00Z").timestamp_millis(),
        "updatedAt": instant("2026-10-20T02:00:00Z").timestamp_millis(),
    });
    fs::write(fx.home().join("sessions").join("4242.json"), e.to_string()).expect("an entry");
    let out = run_native(
        &mut Ctx::default(),
        &fx,
        &native_config(true, "on"),
        instant(NOW),
    );
    assert_eq!(auto_state(&out, &id), "terminal", "{}", out.snap["rows"]);
}

#[test]
fn a_marker_in_data_auto_makes_the_row_declined_or_failed() {
    let ps = native_config(true, "on");
    for (name, body, state) in [
        (
            "auto-marker-leave",
            json!({ "answer": "leave" }),
            "declined",
        ),
        ("auto-marker-error", json!({ "error": "no luck" }), "failed"),
    ] {
        let (fx, id) = auto_fixture(name, "on");
        write_marker(&fx, &id, body);
        let mut ctx = Ctx::default();
        let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
        assert_eq!(auto_state(&out, &id), state, "{}", out.snap["rows"]);
        assert!(ctx.auto.declined_raw.is_empty(), "{name}");
    }
}

#[test]
fn a_marker_written_before_its_job_is_declined_and_raw_for_the_shadow_to_leave_alone() {
    let (fx, id) = auto_fixture("auto-marker-raw", "on");
    write_marker(&fx, &id, json!({ "at": "2026-10-20T02:59:00Z" }));
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &native_config(true, "on"), instant(NOW));
    assert_eq!(auto_state(&out, &id), "declined", "{}", out.snap["rows"]);
    assert!(ctx.auto.declined_raw.contains_key(&id));
    // the shadow drops what the pass differs on under this chat's row
    let path = format!("rows[c:{id}].auto.state");
    assert!(chatq_overlay_collect::diff::under_auto_raw(
        &path,
        &ctx.auto.declined_raw
    ));
    assert!(!chatq_overlay_collect::diff::under_auto_raw(
        "rows[s:someone-else].auto.state",
        &ctx.auto.declined_raw
    ));
}

#[test]
fn the_markers_are_read_again_only_on_a_look() {
    let (fx, id) = auto_fixture("auto-cadence", "on");
    let ps = native_config(true, "on");
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(auto_state(&out, &id), "ready");

    // the ask was answered since: not seen within the minute
    write_marker(&fx, &id, json!({ "answer": "leave" }));
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(30));
    assert_eq!(auto_state(&out, &id), "ready", "{}", out.snap["rows"]);

    // a minute on, the look reads them
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(61));
    assert_eq!(auto_state(&out, &id), "declined", "{}", out.snap["rows"]);
}

#[test]
fn a_config_that_cannot_be_cast_is_auto_continues_error_and_the_states_stay() {
    let (fx, id) = auto_fixture("auto-cast", "on");
    let ps = native_config(true, "on");
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(auto_state(&out, &id), "ready");

    write_auto(
        &fx,
        json!({ "since": "2026-10-19T00:00:00Z", "streak": { id.clone(): { "n": "abc" } } }),
    );
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(5));
    let e = out.snap["header"]["error"].as_str().unwrap_or_default();
    assert!(e.starts_with("auto-continue: Cannot convert"), "{e}");
    assert_eq!(auto_state(&out, &id), "ready", "the states as they were");
}

#[test]
fn a_cut_off_before_the_switch_was_turned_on_is_left_by_hand() {
    let (fx, id) = auto_fixture("auto-far", "on");
    write_auto(&fx, json!({ "since": "2026-10-20T02:00:00Z" }));
    let out = run_native(
        &mut Ctx::default(),
        &fx,
        &native_config(true, "on"),
        instant(NOW),
    );
    assert_eq!(auto_state(&out, &id), "far", "{}", out.snap["rows"]);
}

#[test]
fn the_pass_makes_no_auto_state_of_its_own_while_the_look_is_powershells() {
    let (fx, _) = auto_fixture("auto-borrowed", "on");
    let mut ctx = Ctx::default();
    // not native: nothing of the pass's own is made or kept
    run(&mut ctx, &fx, &native_config(true, "on"));
    assert!(ctx.auto.states.is_empty());
    assert!(ctx.auto.markers.is_none());
}

// ---------------------------------------------------------------- the reset ask

/// `native_config` with the ask's mode and its timer at 30 s.
fn ask_config(mode: &str) -> Value {
    let mut c = native_config(true, mode);
    c["config"]["askAutoSeconds"] = json!(30);
    c
}

/// The key of the cut-off [cut_chat] makes of `id`.
fn cut_key_of(id: &str) -> String {
    format!("{id}_lim-{id}")
}

/// A chat cut off at 02:00, its limit over at `reset`.
fn reset_chat(fx: &Fixture, id: &str, reset: &str) {
    cut_chat(
        fx,
        id,
        "2026-10-20T02:00:00Z",
        Some(instant(reset).timestamp()),
    );
}

fn ask_of(out: &PassOut) -> &Value {
    &out.snap["header"]["ask"]
}

fn now_ms() -> i64 {
    instant(NOW).timestamp_millis()
}

#[test]
fn the_ask_is_made_from_the_native_limit_rows_five_minutes_after_the_reset() {
    let fx = Fixture::new("ask-made");
    let (ready, early) = (sid(1), sid(2));
    // 5 minutes to the second before NOW, and a second less
    reset_chat(&fx, &ready, "2026-10-20T02:55:00Z");
    reset_chat(&fx, &early, "2026-10-20T02:55:01Z");
    let out = run_native(&mut Ctx::default(), &fx, &ask_config("ask"), instant(NOW));
    let a = ask_of(&out);
    assert_eq!(a["keys"], json!([cut_key_of(&ready)]), "{a}");
    assert_eq!(a["count"], 1);
    assert_eq!(a["restart"], 0);
    assert_eq!(a["cause"], "");
    assert_eq!(a["left"], json!([]));
    assert_eq!(a["titles"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        a["resetsAt"],
        json!(instant("2026-10-20T02:55:00Z").timestamp_millis())
    );
    let keys: Vec<&str> = a.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "count", "resetsAt", "keys", "restart", "cause", "titles", "left", "deadline"
        ]
    );
    // the switch off: no ask
    let out = run_native(&mut Ctx::default(), &fx, &ask_config("off"), instant(NOW));
    assert_eq!(*ask_of(&out), Value::Null);
}

#[test]
fn no_ask_while_the_usage_is_at_its_limit() {
    let fx = Fixture::new("ask-limited");
    let id = sid(1);
    reset_chat(&fx, &id, "2026-10-20T02:00:00Z");
    let mut ps = ask_config("ask");
    ps["config"]["liveUsage"] = json!(true);
    let ahead = now_ms() + 3_600_000;
    ps["header"] = json!({ "usage": [{ "provider": "Claude", "source": "live", "at": now_ms(),
        "stale": false, "why": null, "plan": null, "home": null, "status": "11:58",
        "windows": [{ "label": "5h", "percent": 100, "resetsAt": ahead, "severity": "high", "limited": true }] }] });
    let out = run_native(&mut Ctx::default(), &fx, &ps, instant(NOW));
    assert_eq!(*ask_of(&out), Value::Null);
    // its reset behind: the chats could go
    ps["header"]["usage"][0]["windows"][0]["resetsAt"] = json!(now_ms() - 1000);
    let out = run_native(&mut Ctx::default(), &fx, &ps, instant(NOW));
    assert_eq!(ask_of(&out)["keys"], json!([cut_key_of(&id)]));
}

#[test]
fn the_answered_marks_are_read_at_the_look_only() {
    let fx = Fixture::new("ask-marks");
    let id = sid(1);
    reset_chat(&fx, &id, "2026-10-20T02:00:00Z");
    let ps = ask_config("ask");
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(ask_of(&out)["keys"], json!([cut_key_of(&id)]));
    assert!(ctx.ask.asked.as_ref().is_some_and(|a| a.is_empty()));

    // answered since: not seen within the minute...
    write_marker(&fx, &id, json!({ "answer": "leave" }));
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(30));
    assert_eq!(ask_of(&out)["keys"], json!([cut_key_of(&id)]));
    // ...and at the next look it is
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(61));
    assert_eq!(*ask_of(&out), Value::Null);
    assert!(
        ctx.ask
            .asked
            .as_ref()
            .is_some_and(|a| a.contains_key(&cut_key_of(&id)))
    );
}

#[test]
fn a_held_chat_is_named_in_the_asks_left() {
    let fx = Fixture::new("ask-held");
    let (held, free) = (sid(1), sid(2));
    reset_chat(&fx, &held, "2026-10-20T02:00:00Z");
    reset_chat(&fx, &free, "2026-10-20T02:00:00Z");
    let e = json!({
        "pid": 4242, "sessionId": held, "cwd": CWD, "status": "idle",
        "kind": "interactive", "entrypoint": "cli",
        "startedAt": instant("2026-01-01T00:00:00Z").timestamp_millis(),
        "updatedAt": instant("2026-10-20T02:00:00Z").timestamp_millis(),
    });
    fs::write(fx.home().join("sessions").join("4242.json"), e.to_string()).expect("an entry");
    let out = run_native(&mut Ctx::default(), &fx, &ask_config("ask"), instant(NOW));
    let a = ask_of(&out);
    assert_eq!(a["keys"], json!([cut_key_of(&free)]), "{a}");
    assert_eq!(a["left"].as_array().map(Vec::len), Some(1), "{a}");
}

#[test]
fn with_auto_continue_on_only_the_restart_chats_are_asked() {
    let fx = Fixture::new("ask-on");
    let (limit, restarted) = (sid(1), sid(2));
    reset_chat(&fx, &limit, "2026-10-20T02:00:00Z");
    gone_host(&fx, &restarted, json!({ "cause": "crash" }));
    let mut ctx = ctx_hosts_gone();
    let out = run_native(&mut ctx, &fx, &ask_config("on"), instant(NOW));
    let a = ask_of(&out);
    assert_eq!(a["restart"], 1, "{a}");
    assert_eq!(a["count"], 1, "{a}");
    assert_eq!(a["cause"], "crash");
    assert_eq!(a["resetsAt"], Value::Null);
}

#[test]
fn the_restart_rows_join_the_ask_with_their_cause() {
    let fx = Fixture::new("ask-restart");
    let (limit, restarted) = (sid(1), sid(2));
    reset_chat(&fx, &limit, "2026-10-20T02:00:00Z");
    gone_host(&fx, &restarted, json!({ "cause": "oom" }));
    let mut ctx = ctx_hosts_gone();
    let out = run_native(&mut ctx, &fx, &ask_config("ask"), instant(NOW));
    let a = ask_of(&out);
    assert_eq!(
        (a["count"].as_i64(), a["restart"].as_i64()),
        (Some(2), Some(1)),
        "{a}"
    );
    assert_eq!(a["cause"], "oom");
    assert_eq!(a["keys"][1], json!(cut_key_of(&limit)));
    assert_eq!(
        a["resetsAt"],
        json!(instant("2026-10-20T02:00:00Z").timestamp_millis())
    );
}

#[test]
fn the_deadline_is_the_shadows_own_without_powershells_ask() {
    let fx = Fixture::new("ask-deadline-own");
    let id = sid(1);
    reset_chat(&fx, &id, "2026-10-20T02:00:00Z");
    let ps = ask_config("ask");
    let mut ctx = Ctx::default();
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert_eq!(ask_of(&out)["deadline"], json!(now_ms() + 30_000));
    // counted from the first pass that had the ask
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW) + TimeDelta::seconds(10));
    assert_eq!(ask_of(&out)["deadline"], json!(now_ms() + 30_000));
    // no seconds, no deadline
    let mut off = ps.clone();
    off["config"]["askAutoSeconds"] = json!(0);
    let out = run_native(&mut Ctx::default(), &fx, &off, instant(NOW));
    assert!(ask_of(&out).get("deadline").is_none(), "{}", ask_of(&out));
}

#[test]
fn the_deadline_is_powershells_when_the_keys_match() {
    let fx = Fixture::new("ask-deadline-ps");
    let id = sid(1);
    reset_chat(&fx, &id, "2026-10-20T02:00:00Z");
    let mut ps = ask_config("ask");
    ps["header"] = json!({ "ask": { "count": 1, "keys": [cut_key_of(&id)], "restart": 0, "deadline": 12345 } });
    let out = run_native(&mut Ctx::default(), &fx, &ps, instant(NOW));
    assert_eq!(ask_of(&out)["deadline"], json!(12345));
}

#[test]
fn the_deadline_is_the_shadows_own_when_the_keys_differ() {
    let fx = Fixture::new("ask-deadline-differ");
    let id = sid(1);
    reset_chat(&fx, &id, "2026-10-20T02:00:00Z");
    for keys in [json!(["other_key"]), json!([cut_key_of(&id), "more_key"])] {
        let mut ps = ask_config("ask");
        ps["header"] =
            json!({ "ask": { "count": 1, "keys": keys, "restart": 0, "deadline": 12345 } });
        let out = run_native(&mut Ctx::default(), &fx, &ps, instant(NOW));
        assert_eq!(ask_of(&out)["deadline"], json!(now_ms() + 30_000), "{keys}");
    }
}

#[test]
fn a_status_word_not_known_is_said_in_one_note_while_a_live_chat_has_it() {
    let fx = Fixture::new("state-word");
    session_as(&fx, 301, &sid(1), "compacting");
    session_as(&fx, 302, &sid(2), "compacting");
    fx.recent_chat(&sid(1));
    let note = |fx: &Fixture| -> Vec<Value> {
        let out = run_native(&mut Ctx::default(), fx, &ask_config("off"), instant(NOW));
        let notes = out.snap["header"]["notes"].as_array().expect("notes");
        notes
            .iter()
            .filter(|n| n["kind"] == "state")
            .cloned()
            .collect()
    };
    let got = note(&fx);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["tone"], "warn");
    assert_eq!(
        got[0]["text"],
        "Claude Code says a chat is \"compacting\": not known here\nTaken as working, so nothing is sent into it by itself. Update Cyberdeck."
    );
    session_as(&fx, 301, &sid(1), "shell");
    session_as(&fx, 302, &sid(2), "idle");
    assert!(note(&fx).is_empty());
}

#[test]
fn the_ask_note_is_in_the_notes() {
    let fx = Fixture::new("ask-note");
    let id = sid(1);
    reset_chat(&fx, &id, "2026-10-20T02:00:00Z");
    let out = run_native(&mut Ctx::default(), &fx, &ask_config("ask"), instant(NOW));
    let notes = out.snap["header"]["notes"].as_array().expect("notes");
    assert!(notes.iter().any(|n| n["kind"] == "ask"), "{notes:?}");
    // and none without the ask
    let out = run_native(&mut Ctx::default(), &fx, &ask_config("off"), instant(NOW));
    let notes = out.snap["header"]["notes"].as_array().expect("notes");
    assert!(notes.iter().all(|n| n["kind"] != "ask"));
}

#[test]
fn powershells_reset_ask_error_is_no_longer_taken() {
    let fx = Fixture::new("ask-error");
    let mut ps = ask_config("ask");
    ps["header"] = json!({ "error": "reset ask: boom" });
    let out = run_native(&mut Ctx::default(), &fx, &ps, instant(NOW));
    assert_eq!(out.snap["header"]["error"], Value::Null);
}

#[test]
fn the_host_still_takes_powershells_ask() {
    let fx = Fixture::new("ask-host");
    let id = sid(1);
    reset_chat(&fx, &id, "2026-10-20T02:00:00Z");
    let mut ps = ask_config("ask");
    let theirs = json!({ "count": 1, "resetsAt": 5, "keys": ["x_y"], "restart": 0, "cause": "",
        "titles": ["T"], "left": [], "deadline": 99 });
    ps["header"] = json!({ "ask": theirs, "error": "reset ask: boom" });
    let out = run(&mut Ctx::default(), &fx, &ps);
    assert_eq!(*ask_of(&out), theirs);
    assert_eq!(out.snap["header"]["error"], "reset ask: boom");
}

#[test]
fn a_queued_chat_is_not_asked() {
    let fx = Fixture::new("ask-busy");
    let (busy, free) = (sid(1), sid(2));
    reset_chat(&fx, &busy, "2026-10-20T02:00:00Z");
    reset_chat(&fx, &free, "2026-10-20T02:00:00Z");
    let queue = PathBuf::from(&fx.paths().core.queue);
    fs::create_dir_all(&queue).expect("the queue folder");
    let job = json!({ "id": "j1", "kind": "continue", "sessionId": busy, "state": "queued",
        "createdAt": "2026-10-20T02:30:00Z" });
    fs::write(queue.join("j1.json"), job.to_string()).expect("a job");
    let out = run_native(&mut Ctx::default(), &fx, &ask_config("ask"), instant(NOW));
    let a = ask_of(&out);
    assert_eq!(a["keys"], json!([cut_key_of(&free)]), "{a}");
}

#[test]
fn no_deadline_with_a_restart_in_the_ask() {
    let fx = Fixture::new("ask-no-deadline");
    let (limit, restarted) = (sid(1), sid(2));
    reset_chat(&fx, &limit, "2026-10-20T02:00:00Z");
    gone_host(&fx, &restarted, json!({ "cause": "crash" }));
    let mut ctx = ctx_hosts_gone();
    let out = run_native(&mut ctx, &fx, &ask_config("ask"), instant(NOW));
    let a = ask_of(&out);
    assert_eq!(a["restart"], 1, "{a}");
    assert!(a.get("deadline").is_none(), "{a}");
}

#[test]
fn with_the_crash_continue_on_powershells_restart_ask_is_taken() {
    let fx = Fixture::new("ask-borrowed");
    let id = sid(1);
    reset_chat(&fx, &id, "2026-10-20T02:00:00Z");
    let mut ps = ask_config("ask");
    ps["config"]["autoContinueCrash"] = json!(true);
    let theirs = json!({ "count": 2, "resetsAt": 5, "keys": ["r_1", cut_key_of(&id)],
        "restart": 1, "cause": "crash", "titles": ["T", "U"], "left": [] });
    ps["header"] = json!({ "ask": theirs });
    let out = run_native(&mut Ctx::default(), &fx, &ps, instant(NOW));
    assert_eq!(*ask_of(&out), theirs);

    // without a restart in it, the ask is the pass's own, the limit rows alone
    let own = json!({ "count": 1, "resetsAt": 5, "keys": [cut_key_of(&id)], "restart": 0,
        "cause": "", "titles": ["T"], "left": [] });
    ps["header"] = json!({ "ask": own });
    let out = run_native(&mut Ctx::default(), &fx, &ps, instant(NOW));
    let a = ask_of(&out);
    assert_eq!(a["keys"], json!([cut_key_of(&id)]), "{a}");
    assert_eq!(a["restart"], 0, "{a}");
    // its keys match PowerShell's, whose ask has no deadline: none
    assert!(a.get("deadline").is_none(), "{a}");
}

// ------------------------------------------------- tabs, unread and Recent

/// A window's tab on a chat no process runs is a row, titled from its
/// transcript and out of Recent; the tab closed, the row goes and the chat
/// is back in Recent.
#[test]
fn a_vscode_tab_with_no_process_is_a_row_and_back_in_recent_once_closed() {
    let fx = Fixture::new("tab-no-process");
    let id = sid(1);
    fx.recent_chat(&id);
    let dir = fx.data().join("open-tabs");
    fs::create_dir_all(&dir).expect("data/open-tabs");
    let window = |tabs: Value| {
        let f = json!({ "window": "w", "tabs": tabs });
        fs::write(dir.join("4242.json"), f.to_string()).expect("an open-tabs file");
    };
    window(json!([{ "sessionId": id, "cwd": CWD, "label": "the label" }]));
    let with = Seams {
        procs: Box::new(|| {
            Some(vec![chatq_overlay_collect::types::Proc {
                pid: 4242,
                ..Default::default()
            }])
        }),
        ..seams()
    };
    let ps = json!({ "config": { "recent": 5 } });
    let listed = |s: &Value| -> Vec<String> {
        ids(&s["recent"])
            .into_iter()
            .chain(ids(&s["recentMore"]))
            .collect()
    };
    let mut ctx = Ctx::default();
    let s = run_at(&mut ctx, &fx, &ps, instant(NOW), &with).snap;
    let r = row(&s, &id);
    assert_eq!(r["pids"], json!([]));
    assert_eq!(r["tab"], json!(true));
    assert_eq!(r["where"], "vscode");
    assert_eq!(r["title"], "hello");
    assert!(listed(&s).is_empty(), "{}", s["recent"]);

    window(json!([]));
    let s = run_at(
        &mut ctx,
        &fx,
        &ps,
        instant(NOW) + TimeDelta::seconds(3),
        &with,
    )
    .snap;
    assert!(ids(&s["rows"]).is_empty(), "{}", s["rows"]);
    assert_eq!(listed(&s), [id]);
}

#[test]
fn recent_more_entries_are_aged_as_recents_are() {
    let fx = Fixture::new("recent-more-aged");
    for n in 1..=3 {
        fx.recent_chat(&sid(n));
        touched(&fx.transcript_path(&sid(n)));
    }
    let ps = json!({ "config": { "recent": 1 } });
    let s = run(&mut Ctx::default(), &fx, &ps).snap;
    let more = s["recentMore"].as_array().expect("recentMore");
    assert_eq!(more.len(), 2, "{}", s["recentMore"]);
    for r in s["recent"].as_array().expect("recent").iter().chain(more) {
        let since = r["since"].as_i64().expect("since");
        let secs = (instant(NOW).timestamp_millis() - since) / 1000;
        assert!((3600..86_400).contains(&secs), "{r}");
        assert_eq!(r["stateText"], format!("{}h", secs / 3600), "{r}");
    }
}

#[test]
fn no_chat_is_marked_unread_off_windows() {
    let fx = Fixture::new("unread-off-windows");
    let id = sid(1);
    fx.transcript(&id, &[user_line(&id, "go")], 0);
    let ps = json!({ "config": { "recent": 0 } });
    let mut ctx = Ctx::default();
    session_as(&fx, 321, &id, "busy");
    run_at(&mut ctx, &fx, &ps, instant(NOW), &seams());
    session_as(&fx, 321, &id, "idle");
    let s = run_at(
        &mut ctx,
        &fx,
        &ps,
        instant(NOW) + TimeDelta::seconds(30),
        &seams(),
    )
    .snap;
    assert_eq!(row(&s, &id)["unread"], json!(false));
    assert_eq!(s["counts"]["unread"], json!(0));
}

/// A look made for no host (a print or a peek: no worker) reads the cut-offs
/// and queues no continue, with auto-continue and the crash continue both on.
#[test]
fn a_look_that_is_no_hosts_queues_no_continue() {
    let (fx, _) = auto_fixture("no-host-no-queue", "on");
    gone_host(&fx, &sid(2), json!({ "cause": "oom" }));
    let mut ctx = ctx_hosts_gone();
    let mut ps = native_config(true, "on");
    ps["config"]["autoContinueCrash"] = json!(true);
    let out = run_native(&mut ctx, &fx, &ps, instant(NOW));
    assert!(!out.cutoff.is_empty(), "the look ran");
    assert!(out.look_queue.is_none());
    let queued = fs::read_dir(fx.data().join("queue")).map_or(0, |d| d.count());
    assert_eq!(queued, 0);
}

/// Live alerts are the Windows host's alone: a context no host made (a
/// print) wants none, and off Windows (the Mac collector) none are made.
#[test]
fn only_the_windows_hosts_pass_makes_live_alerts() {
    let alerts = |name: &str, want: bool, is_windows: bool| {
        let fx = Fixture::new(name);
        let id = sid(1);
        fx.transcript(&id, &[user_line(&id, "go")], 0);
        write_config(
            &fx.data(),
            json!({ "ntfy": "made-up", "phoneWhilePresent": true }),
        );
        let ps = json!({ "config": { "recent": 0 } });
        let mut ctx = Ctx::default();
        if want {
            ctx.alerts.want = true;
        }
        let mut found = 0;
        for (sec, status) in [(0, "busy"), (1, "idle"), (8, "idle")] {
            session_as(&fx, 321, &id, status);
            let with = Seams {
                is_windows,
                clock: Box::new(move || instant(NOW) + TimeDelta::seconds(sec)),
                ..seams()
            };
            let at = instant(NOW) + TimeDelta::seconds(sec);
            found += run_at(&mut ctx, &fx, &ps, at, &with).alerts.len();
        }
        found
    };
    assert_eq!(alerts("alerts-host", true, true), 1);
    assert_eq!(alerts("alerts-no-host", false, true), 0);
    assert_eq!(alerts("alerts-mac", true, false), 0);
}
