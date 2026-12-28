//! [chatq_overlay_collect::codex_live] and
//! [chatq_overlay_collect::agy_live] over made stores, their locks and files
//! really held, and the three providers' rows put among the others. Who
//! holds a file is a made answer but in one test, which asks Windows. The
//! rollout and transcript lines are the programs' own shapes, cut to what is
//! read. Windows only: elsewhere there are no rows.

#![cfg(windows)]

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::agy_live::{self, AgyState};
use chatq_overlay_collect::codex_live::{self, CodexState};
use chatq_overlay_collect::copilot_cli::{self, CopilotState};
use chatq_overlay_collect::live_chats::{Dialect, placed};
use chatq_overlay_collect::snooze::SnoozeState;
use chatq_overlay_collect::types::{CiSet, Env, JobView, Pass, Proc, Row, Seams};
use chatq_overlay_collect::unread::{UnreadState, update_unread};
use chrono::{DateTime, FixedOffset, TimeDelta};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

const NOW: &str = "2026-12-24T15:40:00Z";
const A: &str = "01a2aaf4-0000-7000-8000-00000000000a";
const B: &str = "01a2aaf4-0000-7000-8000-00000000000b";
const C: &str = "01a2aaf4-0000-7000-8000-00000000000c";
const D: &str = "01a2aaf4-0000-7000-8000-00000000000d";
const E: &str = "01a2aaf4-0000-7000-8000-00000000000e";
// the fixture database's chats
const BUILD: &str = "11111111-1111-4111-8111-111111111111";
const PLANNED: &str = "22222222-2222-4222-8222-222222222222";
const ASKING: &str = "33333333-3333-4333-8333-333333333333";
const CHILD: &str = "44444444-4444-4444-8444-444444444444";
/// The processes: a Code with its extension host's child, and a shell's.
const CODE_CHILD: u32 = 102;
const TERM_CHILD: u32 = 201;
/// and one in a terminal inside VS Code
const PANE_CHILD: u32 = 104;

thread_local! {
    /// by a part of the file's path
    static HELD_BY: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
    static ASKS: Cell<u32> = const { Cell::new(0) };
}

fn holders(file: &Path) -> Vec<u32> {
    ASKS.set(ASKS.get() + 1);
    let file = file.to_string_lossy();
    HELD_BY.with_borrow(|h| {
        h.iter()
            .filter(|(part, _)| file.contains(part))
            .map(|x| x.1)
            .collect()
    })
}

fn held_by(part: &str, pid: u32) {
    HELD_BY.with_borrow_mut(|h| h.push((part.into(), pid)));
}

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s).unwrap().to_utc()
}

fn ms(s: &str) -> i64 {
    instant(s).timestamp_millis()
}

fn later(secs: i64) -> Instant {
    instant(NOW) + TimeDelta::seconds(secs)
}

fn filetime(s: &str) -> u64 {
    (ms(s) as u64 + 11_644_473_600_000) * 10_000
}

/// The made process table, every program started at `born`.
fn seams_at(born: &str) -> Seams {
    let created = Some(filetime(born));
    let p = |pid, parent, name: &str| Proc {
        pid,
        parent,
        name: name.into(),
        created,
    };
    let list = vec![
        p(100, 1, "Code"),
        p(101, 100, "Code"),
        p(CODE_CHILD, 101, "codex"),
        p(103, 101, "pwsh"),
        p(PANE_CHILD, 103, "codex"),
        p(200, 1, "pwsh"),
        p(TERM_CHILD, 200, "codex"),
    ];
    Seams {
        sender: std::sync::Arc::new(|_, _| Ok(())),
        procs: Box::new(move || Some(list.clone())),
        is_windows: true,
        ..Seams::real()
    }
}

fn seams() -> Seams {
    seams_at("2026-12-24T15:00:00Z")
}

struct Store {
    root: PathBuf,
}

impl Store {
    fn new(name: &str) -> Store {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("open_chats")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        HELD_BY.with_borrow_mut(Vec::clear);
        ASKS.set(0);
        Store { root }
    }

    fn env(&self) -> Env {
        Env {
            fl: Flavour::Core,
            zone: Zone::Fixed(FixedOffset::east_opt(0).unwrap()),
            culture: Culture::invariant(),
            claude_home: PathBuf::new(),
            codex_home: self.root.join("codex"),
            copilot_home: self.root.join("copilot"),
            user_home: self.root.clone(),
        }
    }

    // -------------------------------------------------------------- codex

    fn rollout_path(&self, id: &str) -> PathBuf {
        let mut d = self.root.join("codex");
        d.extend(["sessions", "2026", "12", "24"]);
        d.join(format!("rollout-2026-12-24T15-00-00-{id}.jsonl"))
    }

    fn lock(&self, id: &str) {
        let d = self.root.join("codex/thread-writer-locks");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(format!("{id}.lock")), "").unwrap();
    }

    /// A thread with a lock and a rollout of `lines`.
    fn thread(&self, id: &str, lines: &[String]) -> PathBuf {
        self.lock(id);
        let p = self.rollout_path(id);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, lines.join("\n") + "\n").unwrap();
        p
    }

    // -------------------------------------------------------- antigravity

    fn agy(&self, store: &str) -> PathBuf {
        self.root.join(".gemini").join(store)
    }

    fn transcript(&self, store: &str, id: &str, name: &str, lines: &[String]) -> PathBuf {
        let mut d = self.agy(store);
        d.extend(["brain", id, ".system_generated", "logs"]);
        fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        fs::write(&p, lines.join("\n") + "\n").unwrap();
        p
    }

    fn full(&self, store: &str, id: &str, lines: &[String]) -> PathBuf {
        self.transcript(store, id, "transcript_full.jsonl", lines)
    }

    /// The chat's presence lock, held as agy holds it.
    fn presence(&self, store: &str, id: &str) -> File {
        let d = self.agy(store).join("presence");
        fs::create_dir_all(&d).unwrap();
        OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(d.join(format!("{id}.lock")))
            .unwrap()
    }

    fn db(&self, store: &str) -> PathBuf {
        let d = self.agy(store);
        fs::create_dir_all(&d).unwrap();
        let p = d.join("conversation_summaries.db");
        fs::write(&p, include_bytes!("fixtures/agy-summaries.db")).unwrap();
        p
    }

    fn data(&self) -> PathBuf {
        let d = self.root.join("data");
        fs::create_dir_all(&d).unwrap();
        d
    }
}

/// The file as last written at `at`.
fn written(path: &Path, at: &str) {
    let at: DateTime<FixedOffset> = at.parse().unwrap();
    let f = OpenOptions::new().append(true).open(path).unwrap();
    f.set_modified(at.into()).unwrap();
}

/// Held for writing, as a program that writes it holds it.
fn hold(path: &Path) -> File {
    OpenOptions::new()
        .append(true)
        .share_mode(1 | 2)
        .open(path)
        .unwrap()
}

fn codex() -> CodexState {
    let mut st = CodexState::default();
    st.holders = Some(holders);
    st
}

fn agy_state() -> AgyState {
    let mut st = AgyState::default();
    st.holders = Some(holders);
    st
}

fn read(st: &mut CodexState, store: &Store, s: &Seams, now: Instant) -> Vec<Row> {
    let env = store.env();
    codex_live::refresh(st, &Pass::start(now, env.zone), s, &env);
    st.rows(&CiSet::new(), now, &env)
}

fn read_agy(st: &mut AgyState, store: &Store, s: &Seams, now: Instant) -> Vec<Row> {
    let env = store.env();
    let pass = Pass::start(now, env.zone);
    agy_live::refresh(st, &pass, s, &env, &store.data());
    st.rows(&CiSet::new(), now, &env)
}

fn of<'a>(rows: &'a [Row], id: &str) -> &'a Row {
    rows.iter()
        .find(|r| r["sessionId"] == id)
        .unwrap_or_else(|| panic!("no row for {id} in {rows:?}"))
}

// ------------------------------------------------------------ rollout lines

fn meta_with(id: &str, originator: &str, extra: Value) -> String {
    let mut payload = json!({ "id": id, "cwd": r"C:\work\web", "originator": originator,
        "source": "vscode", "parent_thread_id": null });
    for (k, v) in extra.as_object().unwrap() {
        payload[k] = v.clone();
    }
    json!({ "timestamp": "2026-12-24T15:00:01.000Z", "type": "session_meta",
        "payload": payload })
    .to_string()
}

fn meta(id: &str, originator: &str) -> String {
    meta_with(id, originator, json!({}))
}

fn child_of(id: &str, parent: &str) -> String {
    let source = json!({ "subagent": { "thread_spawn": { "parent_thread_id": parent } } });
    meta_with(
        id,
        "codex_vscode",
        json!({ "source": source, "parent_thread_id": parent }),
    )
}

fn event(kind: &str, turn: &str, at: &str) -> String {
    json!({ "timestamp": at, "type": "event_msg",
        "payload": { "type": kind, "turn_id": turn } })
    .to_string()
}

fn started(turn: &str, at: &str) -> String {
    event("task_started", turn, at)
}

fn complete(turn: &str, at: &str) -> String {
    event("task_complete", turn, at)
}

fn user(text: &str) -> String {
    json!({ "timestamp": "2026-12-24T15:30:00.000Z", "type": "response_item",
        "payload": { "type": "message", "role": "user",
            "content": [{ "type": "input_text", "text": text }] } })
    .to_string()
}

fn filler() -> String {
    json!({ "timestamp": "2026-12-24T15:31:00.000Z", "type": "response_item",
        "payload": { "type": "function_call_output", "output": "x".repeat(40_000) } })
    .to_string()
}

fn append(mut f: &File, text: &str) {
    f.write_all(text.as_bytes()).unwrap();
}

const T0: &str = "2026-12-24T15:30:00.000Z";
const T1: &str = "2026-12-24T15:31:00.000Z";
const T2: &str = "2026-12-24T15:32:00.000Z";

// ------------------------------------------------------------------- codex

#[test]
fn a_codex_thread_is_open_only_while_its_rollout_is_held() {
    let store = Store::new("codex-open");
    let s = seams();
    let mut st = codex();
    // no store at all
    assert!(read(&mut st, &store, &s, later(0)).is_empty());
    // a lock that never got a rollout, and a lock whose rollout is free
    store.lock(B);
    let p = store.thread(A, &[meta(A, "codex_vscode"), user("hi")]);
    assert!(read(&mut st, &store, &s, later(3)).is_empty());
    let w = hold(&p);
    let rows = read(&mut st, &store, &s, later(6));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["sessionId"], A);
    drop(w);
    assert!(read(&mut st, &store, &s, later(9)).is_empty());
    // held, with no lock to name it
    let other = store.thread(C, &[meta(C, "codex_vscode")]);
    fs::remove_file(
        store
            .root
            .join(format!("codex/thread-writer-locks/{C}.lock")),
    )
    .unwrap();
    let _w = hold(&other);
    assert!(read(&mut st, &store, &s, later(12)).is_empty());
}

#[test]
fn a_rollout_written_after_its_lock_is_found_at_the_next_read() {
    let store = Store::new("codex-walk");
    let s = seams();
    let mut st = codex();
    store.lock(A);
    store.lock(B);
    assert!(read(&mut st, &store, &s, later(0)).is_empty());
    let p = store.thread(A, &[meta(A, "codex_vscode")]);
    let _w = hold(&p);
    // a new thread's is in the newest day's folder
    assert_eq!(read(&mut st, &store, &s, later(3)).len(), 1);
    // one in an older day waits for the next walk of all of `sessions`
    let mut newer = store.root.join("codex");
    newer.extend(["sessions", "2026", "12", "25"]);
    fs::create_dir_all(&newer).unwrap();
    let p = store.thread(B, &[meta(B, "codex_vscode")]);
    let _v = hold(&p);
    assert_eq!(read(&mut st, &store, &s, later(6)).len(), 1);
    assert_eq!(read(&mut st, &store, &s, later(11)).len(), 2);
}

#[test]
fn codex_turns_are_read_off_the_rollouts_end() {
    let store = Store::new("codex-turns");
    let s = seams();
    let mut st = codex();
    let p = store.thread(
        A,
        &[meta(A, "codex_vscode"), started("t1", T0), user("fix it")],
    );
    let w = hold(&p);
    let mut at = 0;
    let mut now = |st: &mut CodexState| {
        at += 3;
        let rows = read(st, &store, &s, later(at));
        let r = rows[0].clone();
        (
            r["status"].as_str().unwrap().to_string(),
            r["since"].as_i64().unwrap(),
            r["prompt"].clone(),
        )
    };
    assert_eq!(now(&mut st), ("busy".into(), ms(T0), "fix it".into()));
    // a half-written end is no end
    let end = complete("t1", T1);
    let (head, rest) = end.split_at(30);
    append(&w, head);
    assert_eq!(now(&mut st).0, "busy");
    append(&w, &format!("{rest}\n"));
    assert_eq!(now(&mut st), ("idle".into(), ms(T1), "fix it".into()));
    // the next turn: an earlier turn's late lines do not end it
    append(&w, &(started("t2", T1) + "\n"));
    append(&w, &(complete("t1", T2) + "\n"));
    append(&w, &(event("item_completed", "t1", T2) + "\n"));
    assert_eq!(now(&mut st).0, "busy");
    append(&w, &(event("turn_aborted", "t2", T2) + "\n"));
    assert_eq!(now(&mut st).0, "idle");
}

#[test]
fn a_long_codex_turn_is_busy_with_its_prompt() {
    let store = Store::new("codex-long");
    let s = seams();
    let mut lines = vec![meta(A, "codex_vscode"), started("t1", T0), user("long one")];
    lines.extend((0..8).map(|_| filler()));
    let p = store.thread(A, &lines);
    let w = hold(&p);
    // a first read widens until it holds the start
    let mut st = codex();
    let rows = read(&mut st, &store, &s, later(0));
    assert_eq!(
        (&rows[0]["status"], &rows[0]["prompt"]),
        (&json!("busy"), &json!("long one"))
    );
    // a later one goes on from what it had read
    for _ in 0..8 {
        append(&w, &(filler() + "\n"));
    }
    let rows = read(&mut st, &store, &s, later(3));
    assert_eq!(
        (&rows[0]["status"], &rows[0]["prompt"]),
        (&json!("busy"), &json!("long one"))
    );
    append(&w, &(complete("t1", T1) + "\n"));
    assert_eq!(read(&mut st, &store, &s, later(6))[0]["status"], "idle");
}

#[test]
fn a_turn_begun_before_its_program_started_reads_idle() {
    let store = Store::new("codex-dead");
    let p = store.thread(A, &[meta(A, "codex_vscode"), started("t1", T0)]);
    let _w = hold(&p);
    held_by(A, CODE_CHILD);
    let rows = read(
        &mut codex(),
        &store,
        &seams_at("2026-12-24T15:35:00Z"),
        later(0),
    );
    assert_eq!(rows[0]["status"], "idle");
    let rows = read(&mut codex(), &store, &seams(), later(0));
    assert_eq!(rows[0]["status"], "busy");
}

#[test]
fn codex_rows_say_where_they_are_and_who_runs_them() {
    let store = Store::new("codex-where");
    let s = seams();
    // the holder decides, over what the thread was begun in
    let a = store.thread(A, &[meta(A, "codex-tui")]);
    let b = store.thread(B, &[meta(B, "codex_vscode")]);
    let c = store.thread(C, &[meta(C, "codex_vscode")]);
    let d = store.thread(D, &[meta(D, "codex-tui")]);
    let e = store.thread(E, &[meta(E, "codex-tui")]);
    let _held = [hold(&a), hold(&b), hold(&c), hold(&d), hold(&e)];
    held_by(A, CODE_CHILD);
    held_by(B, TERM_CHILD);
    held_by(E, PANE_CHILD);
    let mut st = codex();
    let rows = read(&mut st, &store, &s, later(0));
    let told = |id: &str| {
        let r = of(&rows, id);
        (r["where"].clone(), r["pids"].clone())
    };
    assert_eq!(told(A), (json!("vscode"), json!([CODE_CHILD])));
    assert_eq!(told(B), (json!("terminal"), json!([TERM_CHILD])));
    assert_eq!(told(C), (json!("vscode"), json!([])));
    assert_eq!(told(D), (json!("terminal"), json!([])));
    assert_eq!(told(E), (json!("terminal"), json!([PANE_CHILD])));
    let r = of(&rows, A);
    assert_eq!(r["key"], format!("s:{A}"));
    assert_eq!(r["provider"], "codex");
    assert_eq!(r["kind"], "session");
    assert_eq!(r["project"], "web");
    assert_eq!(r["path"], a.to_string_lossy().as_ref());
    assert_eq!((&r["status"], &r["rank"]), (&json!("idle"), &json!(3)));
    // who holds a chat is asked when it is first seen, not every read
    assert_eq!(ASKS.get(), 5);
    read(&mut st, &store, &s, later(3));
    assert_eq!(ASKS.get(), 5);
    // the program's start, else the rollout's first time
    let live = st.live(store.env().zone, &[]);
    let since = |id: &str| live.iter().find(|l| l.sid == id).unwrap().since;
    assert_eq!(since(A), instant("2026-12-24T15:00:00Z").naive_utc());
    assert_eq!(since(C), instant("2026-12-24T15:00:01Z").naive_utc());
    assert!(live.iter().all(|l| l.dialect == Dialect::Codex));
}

#[test]
fn codex_exec_and_sub_agents_are_no_rows() {
    let store = Store::new("codex-subs");
    let s = seams();
    let paths = [
        store.thread(A, &[meta(A, "codex_vscode")]),
        store.thread(B, &[child_of(B, A)]),
        // a sub-agent's sub-agent goes to the topmost
        store.thread(C, &[child_of(C, B)]),
        // its parent is not open
        store.thread(D, &[child_of(D, "01a2aaf4-0000-7000-8000-0000000000ff")]),
        store.thread(E, &[meta(E, "codex_exec"), started("t", T0)]),
    ];
    let _held: Vec<File> = paths.iter().map(|p| hold(p)).collect();
    let mut st = codex();
    let rows = read(&mut st, &store, &s, later(0));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["sessionId"], A);
    assert!(st.entries().iter().all(|e| e.session_id == A));
    let zone = store.env().zone;
    let live = st.live(zone, &[]);
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].others, [paths[1].clone(), paths[2].clone()]);
    // the exec one is read only while a running job is in it
    let job = |state: &str| JobView {
        job: json!({ "state": state, "sessionId": E }),
        first: String::new(),
    };
    assert_eq!(st.live(zone, &[job("queued")]).len(), 1);
    let live = st.live(zone, &[job("running")]);
    assert_eq!(live.len(), 2);
    assert!(live.iter().any(|l| l.sid == E));
}

#[test]
fn a_thread_codex_exec_began_is_a_chat_once_someone_goes_on_with_it() {
    let store = Store::new("codex-exec-on");
    let p = store.thread(A, &[meta(A, "codex_exec")]);
    let _held = hold(&p);
    // the thread was begun at 15:00:01
    let rows = |pid: u32, born: &str| {
        HELD_BY.with_borrow_mut(Vec::clear);
        held_by(A, pid);
        read(&mut codex(), &store, &seams_at(born), later(0)).len()
    };
    assert_eq!(rows(TERM_CHILD, "2026-12-24T15:00:00Z"), 0);
    assert_eq!(rows(TERM_CHILD, "2026-12-24T15:30:00Z"), 1);
    assert_eq!(rows(CODE_CHILD, "2026-12-24T15:00:00Z"), 1);
}

#[test]
fn a_codex_title_is_the_threads_name_else_the_first_prompt() {
    let store = Store::new("codex-title");
    let s = seams();
    let p = store.thread(
        A,
        &[
            meta(A, "codex_vscode"),
            user("<environment_context>\n</environment_context>"),
            user("first ask"),
            user("second ask"),
        ],
    );
    let _w = hold(&p);
    let mut st = codex();
    let rows = read(&mut st, &store, &s, later(0));
    assert_eq!(rows[0]["title"], "first ask");
    assert_eq!(rows[0]["prompt"], "second ask");
    let index = store.root.join("codex/session_index.jsonl");
    let name = json!({ "id": A, "thread_name": "Named thread" });
    fs::write(&index, format!("{name}\n")).unwrap();
    assert_eq!(
        read(&mut st, &store, &s, later(3))[0]["title"],
        "Named thread"
    );
}

/// The one test that asks Windows who holds a file.
#[test]
fn a_really_held_rollout_names_its_holder() {
    let store = Store::new("codex-real");
    let p = store.thread(A, &[meta(A, "codex_vscode")]);
    // a child that writes the rollout as its stdout until it is ended
    let mut child = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .stdout(Stdio::from(File::options().append(true).open(&p).unwrap()))
        .spawn()
        .unwrap();
    let s = Seams {
        is_windows: true,
        ..Seams::real()
    };
    let mut st = CodexState::default();
    let rows = read(&mut st, &store, &s, instant(NOW));
    let pid = child.id();
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(rows.len(), 1);
    // where it is depends on what runs the tests: from VS Code it has a Code
    // above it
    assert_eq!(rows[0]["pids"], json!([pid]));
    assert!(read(&mut st, &store, &s, later(3)).is_empty());
}

// ------------------------------------------------------------- antigravity

fn step(kind: &str, source: &str, at: &str, extra: Value) -> String {
    let mut line = json!({ "source": source, "type": kind, "status": "DONE",
        "created_at": at });
    for (k, v) in extra.as_object().unwrap() {
        line[k] = v.clone();
    }
    line.to_string()
}

fn asked(text: &str) -> String {
    asked_at("2026-12-24T15:30:00Z", text)
}

fn asked_at(at: &str, text: &str) -> String {
    let content = format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nx");
    step(
        "USER_INPUT",
        "USER_EXPLICIT",
        at,
        json!({ "content": content }),
    )
}

fn answered() -> String {
    step(
        "PLANNER_RESPONSE",
        "MODEL",
        "2026-12-24T15:31:00Z",
        json!({}),
    )
}

fn calls() -> String {
    step(
        "PLANNER_RESPONSE",
        "MODEL",
        "2026-12-24T15:31:00Z",
        json!({ "tool_calls": [{ "name": "run_command" }] }),
    )
}

fn result(status: &str) -> String {
    step(
        "GENERIC",
        "MODEL",
        "2026-12-24T15:31:00Z",
        json!({ "status": status }),
    )
}

#[test]
fn an_antigravity_chat_is_open_while_its_presence_lock_is_held() {
    let store = Store::new("agy-open");
    let s = seams();
    let mut st = agy_state();
    assert!(read_agy(&mut st, &store, &s, later(0)).is_empty());
    let lock = store.presence("antigravity-cli", A);
    // held, with no record yet
    assert!(read_agy(&mut st, &store, &s, later(3)).is_empty());
    let short = store.transcript("antigravity-cli", A, "transcript.jsonl", &[asked("go")]);
    let rows = read_agy(&mut st, &store, &s, later(6));
    assert_eq!(rows[0]["path"], short.to_string_lossy().as_ref());
    // the full record is the one read, and the short one stays the row's
    store.full("antigravity-cli", A, &[asked("go")]);
    let rows = read_agy(&mut st, &store, &s, later(9));
    assert_eq!(rows[0]["path"], short.to_string_lossy().as_ref());
    assert_eq!(rows[0]["provider"], "antigravity");
    assert_eq!(rows[0]["prompt"], "go");
    // no database: the prompt is the title, and the store says where
    assert_eq!(rows[0]["title"], "go");
    assert_eq!(
        (&rows[0]["where"], &rows[0]["pids"]),
        (&json!("terminal"), &json!([]))
    );
    drop(lock);
    assert!(read_agy(&mut st, &store, &s, later(12)).is_empty());
}

#[test]
fn an_antigravity_transcripts_last_line_says_what_it_does() {
    let store = Store::new("agy-last");
    let s = seams();
    let _lock = store.presence("antigravity-cli", A);
    let mut st = agy_state();
    let error = step("ERROR_MESSAGE", "SYSTEM", "2026-12-24T15:31:00Z", json!({}));
    let mut lines = vec![asked("go")];
    for (i, (line, want)) in [
        (None, "busy"),
        (Some(calls()), "busy"),
        (Some(result("DONE")), "busy"),
        (Some(answered()), "idle"),
        (Some(result("CANCELED")), "idle"),
        (Some(error), "idle"),
        (Some(asked("again")), "busy"),
    ]
    .into_iter()
    .enumerate()
    {
        lines.extend(line);
        store.full("antigravity-cli", A, &lines);
        let rows = read_agy(&mut st, &store, &s, later(3 * i as i64));
        assert_eq!(rows[0]["status"], want, "{i}");
    }
    // a half-written last line leaves the one before it
    let p = store.full("antigravity-cli", A, &[asked("go"), answered()]);
    append(&hold(&p), &calls()[..40]);
    assert_eq!(
        read_agy(&mut st, &store, &s, later(60))[0]["status"],
        "idle"
    );
}

#[test]
fn a_long_antigravity_turn_keeps_its_prompt() {
    let store = Store::new("agy-long");
    let s = seams();
    let _lock = store.presence("antigravity-cli", A);
    let big = step(
        "GENERIC",
        "MODEL",
        "2026-12-24T15:31:00Z",
        json!({ "content": "x".repeat(40_000) }),
    );
    let mut lines = vec![asked("long one")];
    lines.extend((0..8).map(|_| big.clone()));
    let p = store.full("antigravity-cli", A, &lines);
    let mut st = agy_state();
    let rows = read_agy(&mut st, &store, &s, later(0));
    assert_eq!(
        (&rows[0]["status"], &rows[0]["prompt"]),
        (&json!("busy"), &json!("long one"))
    );
    let w = hold(&p);
    for _ in 0..8 {
        append(&w, &(big.clone() + "\n"));
    }
    append(&w, &(answered() + "\n"));
    let rows = read_agy(&mut st, &store, &s, later(3));
    assert_eq!(
        (&rows[0]["status"], &rows[0]["prompt"]),
        (&json!("idle"), &json!("long one"))
    );
}

#[test]
fn a_line_older_than_its_program_leaves_it_idle() {
    let store = Store::new("agy-dead");
    let _lock = store.presence("antigravity-cli", A);
    store.full("antigravity-cli", A, &[asked("go")]);
    held_by(A, TERM_CHILD);
    let s = seams_at("2026-12-24T15:35:00Z");
    assert_eq!(
        read_agy(&mut agy_state(), &store, &s, later(0))[0]["status"],
        "idle"
    );
    // agy's times are to the second: one written as it started still counts
    let s = seams_at("2026-12-24T15:30:00.900Z");
    assert_eq!(
        read_agy(&mut agy_state(), &store, &s, later(0))[0]["status"],
        "busy"
    );
}

#[test]
fn a_prompt_the_database_settled_after_reads_idle() {
    let store = Store::new("agy-settled");
    // its rows say idle, as written at 15:00:00
    store.db("antigravity-cli");
    let _lock = store.presence("antigravity-cli", BUILD);
    // a turn that failed: the prompt stays the last line
    let p = store.full(
        "antigravity-cli",
        BUILD,
        &[asked_at("2026-12-24T14:59:59Z", "go")],
    );
    let s = seams_at("2026-12-24T14:00:00Z");
    let mut st = agy_state();
    assert_eq!(read_agy(&mut st, &store, &s, later(0))[0]["status"], "idle");
    // the next prompt is newer than the row, which is still to be written
    let w = OpenOptions::new().append(true).open(&p).unwrap();
    append(&w, &(asked_at("2026-12-24T15:00:05Z", "again") + "\n"));
    assert_eq!(read_agy(&mut st, &store, &s, later(3))[0]["status"], "busy");
}

#[test]
fn the_database_says_waiting_running_title_and_folder() {
    let store = Store::new("agy-db");
    let s = seams();
    store.db("antigravity-cli");
    let mut locks = Vec::new();
    for id in [BUILD, PLANNED, ASKING, CHILD] {
        locks.push(store.presence("antigravity-cli", id));
        store.full(
            "antigravity-cli",
            id,
            &[asked("from the record"), answered()],
        );
    }
    held_by(BUILD, CODE_CHILD);
    let mut st = agy_state();
    let rows = read_agy(&mut st, &store, &s, later(0));
    // the sub-agent's record goes to its parent
    assert_eq!(rows.len(), 3);
    let r = of(&rows, BUILD);
    assert_eq!(
        (&r["status"], &r["title"]),
        (&json!("idle"), &json!("Fix the build"))
    );
    assert_eq!(
        (&r["cwd"], &r["project"]),
        (&json!(r"c:\work\app"), &json!("app"))
    );
    assert_eq!(
        (&r["where"], &r["pids"]),
        (&json!("terminal"), &json!([CODE_CHILD]))
    );
    let r = of(&rows, PLANNED);
    assert_eq!(
        (&r["status"], &r["title"]),
        (&json!("busy"), &json!("add a test"))
    );
    assert_eq!(r["cwd"], r"c:\work\my x");
    assert_eq!(r["where"], "terminal");
    let r = of(&rows, ASKING);
    assert_eq!((&r["status"], &r["rank"]), (&json!("waiting"), &json!(0)));
    // neither title nor preview
    assert_eq!(r["title"], "from the record");
    let live = st.live(store.env().zone);
    let parent = live.iter().find(|l| l.sid == BUILD).unwrap();
    assert_eq!(parent.dialect, Dialect::Agy);
    assert_eq!(parent.others.len(), 1);
    assert!(parent.others[0].to_string_lossy().contains(CHILD));
    // with its parent closed it is a chat of its own
    locks.remove(0);
    let rows = read_agy(&mut st, &store, &s, later(3));
    assert_eq!(rows.len(), 3);
    of(&rows, CHILD);
}

#[test]
fn a_sub_agent_with_no_lock_is_read_with_its_parent() {
    let store = Store::new("agy-subs");
    store.db("antigravity-cli");
    let _lock = store.presence("antigravity-cli", BUILD);
    let records = [BUILD, CHILD].map(|id| {
        let p = store.full("antigravity-cli", id, &[asked("go"), answered()]);
        written(&p, "2026-12-24T14:59:00Z");
        p
    });
    held_by(BUILD, TERM_CHILD);
    let others = |born: &str| {
        let mut st = agy_state();
        let rows = read_agy(&mut st, &store, &seams_at(born), later(0));
        assert_eq!(rows.len(), 1);
        st.live(store.env().zone).remove(0).others
    };
    // its row was last written at 15:00
    let now = others("2026-12-24T15:00:00Z");
    assert_eq!(now.len(), 1);
    assert!(now[0].to_string_lossy().contains(CHILD));
    // an earlier run's is left out
    assert!(others("2026-12-24T15:00:05Z").is_empty());
    // but not one in a turn now, whose row still has an older date
    written(&records[1], "2026-12-24T15:00:10Z");
    assert_eq!(others("2026-12-24T15:00:05Z").len(), 1);
}

#[test]
fn what_a_killed_program_left_in_the_database_is_not_now() {
    let store = Store::new("agy-stale");
    store.db("antigravity-cli");
    let _locks = [PLANNED, ASKING].map(|id| {
        let p = store.full("antigravity-cli", id, &[asked("go"), answered()]);
        written(&p, "2026-12-24T15:00:00Z");
        held_by(id, TERM_CHILD);
        store.presence("antigravity-cli", id)
    });
    // the rows were last written at 15:00
    let told = |born: &str| {
        let rows = read_agy(&mut agy_state(), &store, &seams_at(born), later(0));
        [PLANNED, ASKING].map(|id| of(&rows, id)["status"].clone())
    };
    assert_eq!(told("2026-12-24T15:00:00Z"), ["busy", "waiting"]);
    assert_eq!(told("2026-12-24T15:00:05Z"), ["idle", "idle"]);
}

#[test]
fn an_antigravity_row_names_the_transcript_the_index_knows() {
    let store = Store::new("agy-path");
    let _lock = store.presence("antigravity-cli", A);
    let full = store.full("antigravity-cli", A, &[asked("go")]);
    let path = |st: &mut AgyState| {
        read_agy(st, &store, &seams(), later(0))[0]["path"]
            .as_str()
            .map(PathBuf::from)
    };
    assert_eq!(path(&mut agy_state()).as_ref(), Some(&full));
    let short = store.transcript("antigravity-cli", A, "transcript.jsonl", &[asked("go")]);
    let mut st = agy_state();
    assert_eq!(path(&mut st).as_ref(), Some(&short));
    assert_eq!(st.live(store.env().zone)[0].path, full);
}

#[test]
fn the_sidebars_chats_are_in_vs_code() {
    let store = Store::new("agy-sidebar");
    let _lock = store.presence("antigravity", A);
    store.full("antigravity", A, &[asked("go")]);
    held_by(A, TERM_CHILD);
    let rows = read_agy(&mut agy_state(), &store, &seams(), later(0));
    assert_eq!(rows[0]["where"], "vscode");
}

#[test]
fn the_database_is_read_once_until_it_moves() {
    let store = Store::new("agy-cache");
    let s = seams();
    let db = store.db("antigravity-cli");
    let mut st = agy_state();
    // no chat open: not read
    read_agy(&mut st, &store, &s, later(0));
    assert_eq!(st.reads, 0);
    let _locks = [BUILD, PLANNED].map(|id| {
        store.full("antigravity-cli", id, &[asked("go")]);
        store.presence("antigravity-cli", id)
    });
    for i in 1..4 {
        assert_eq!(read_agy(&mut st, &store, &s, later(3 * i)).len(), 2);
    }
    assert_eq!(st.reads, 1);
    let f = File::options().append(true).open(&db).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    drop(f);
    read_agy(&mut st, &store, &s, later(20));
    assert_eq!(st.reads, 2);
    // agy writes into the -wal: an empty one changes nothing SQLite reads
    fs::write(db.with_file_name("conversation_summaries.db-wal"), "").unwrap();
    let rows = read_agy(&mut st, &store, &s, later(23));
    assert_eq!(st.reads, 3);
    assert_eq!(of(&rows, BUILD)["title"], "Fix the build");
    // the scratch copies are gone
    assert_eq!(fs::read_dir(store.data()).unwrap().count(), 0);
}

// -------------------------------------------------------------- together

fn row(v: Value) -> Row {
    v.as_object().unwrap().clone()
}

#[test]
fn the_three_providers_rows_take_their_place_among_the_others() {
    let env = Store::new("placed").env();
    let mine = |provider: &str, sid: &str| {
        row(
            json!({ "key": format!("s:{sid}"), "kind": "session", "provider": provider,
            "sessionId": sid, "status": "idle", "chat": "idle", "rank": 3, "job": null }),
        )
    };
    let job = |provider: &str, sid: &str, status: &str| {
        row(
            json!({ "key": format!("j:{sid}"), "kind": "job", "provider": provider,
            "sessionId": sid, "status": status, "rank": 4,
            "job": { "seq": 7, "state": status, "eta": null, "wait": null } }),
        )
    };
    let tab = row(
        json!({ "key": "s:t", "kind": "session", "provider": "codex", "sessionId": "t",
        "status": "idle", "rank": 3, "tab": true, "watchJob": "wd1", "ended": "done" }),
    );
    // the same id in another provider is another chat
    let claude = row(
        json!({ "key": "s:q", "kind": "session", "provider": "claude", "sessionId": "q",
        "status": "idle", "rank": 3 }),
    );
    let out = placed(
        vec![
            job("antigravity", "r", "running"),
            job("codex", "q", "queued"),
            job("copilotcli", "w", "queued"),
            claude,
            tab,
        ],
        vec![
            mine("codex", "t"),
            mine("antigravity", "r"),
            mine("codex", "q"),
            mine("copilotcli", "w"),
            mine("antigravity", "q"),
        ],
        instant(NOW),
        &env,
    );
    let of = |provider: &str, sid: &str| {
        out.iter()
            .find(|r| r["provider"] == provider && r["sessionId"] == sid)
    };
    let t = of("codex", "t").unwrap();
    assert_eq!(
        (&t["watchJob"], &t["ended"]),
        (&json!("wd1"), &json!("done"))
    );
    assert_eq!(t["stateWords"], "done");
    assert!(t.get("tab").is_none());
    // the running job's row stands, the chat's own left out
    assert_eq!(of("antigravity", "r").unwrap()["kind"], "job");
    // a queued job rides on the chat's row, and its row goes
    for (provider, sid) in [("codex", "q"), ("copilotcli", "w")] {
        let r = of(provider, sid).unwrap();
        assert_eq!(
            (&r["kind"], &r["job"]["seq"]),
            (&json!("session"), &json!(7))
        );
    }
    assert!(of("antigravity", "q").unwrap()["job"].is_null());
    assert!(of("claude", "q").is_some());
    assert_eq!(out.len(), 6);
}

#[test]
fn unread_and_snooze_take_the_open_chats() {
    let store = Store::new("unread");
    let s = seams();
    let p = store.thread(A, &[meta(A, "codex_vscode"), started("t1", T0)]);
    let w = hold(&p);
    held_by(A, CODE_CHILD);
    // no holder found: the finished turn is still told
    let _lock = store.presence("antigravity-cli", B);
    let t = store.full("antigravity-cli", B, &[asked("go")]);
    let (mut cx, mut ag) = (codex(), agy_state());
    let entries = |cx: &CodexState, ag: &AgyState| {
        let mut e = cx.entries();
        e.extend(ag.entries());
        e
    };
    read(&mut cx, &store, &s, later(0));
    let rows = read_agy(&mut ag, &store, &s, later(0));
    let busy = entries(&cx, &ag);
    let told: Vec<_> = busy
        .iter()
        .map(|e| (e.pid, e.session_id.as_str(), e.status.as_str()))
        .collect();
    assert_eq!(told, [(CODE_CHILD as i32, A, "busy"), (0, B, "busy")]);
    let mut unread = UnreadState::default();
    update_unread(&mut unread, &busy, &[], &s);
    append(&w, &(complete("t1", T1) + "\n"));
    append(&hold(&t), &(answered() + "\n"));
    read(&mut cx, &store, &s, later(3));
    read_agy(&mut ag, &store, &s, later(3));
    update_unread(&mut unread, &entries(&cx, &ag), &[], &s);
    assert!(unread.unread.contains_key(A) && unread.unread.contains_key(B));
    let env = store.env();
    assert_eq!(cx.rows(&unread.unread, later(3), &env)[0]["unread"], true);

    let mut snooze = SnoozeState::load(store.root.join("snooze.json"), env.fl);
    snooze.add(B, "go", ms(NOW) + 3_600_000, "busy");
    assert!(snooze.hides(&rows[0]));
}

#[test]
fn off_windows_there_are_no_rows() {
    let store = Store::new("not-windows");
    let p = store.thread(A, &[meta(A, "codex_vscode")]);
    let _w = hold(&p);
    let _lock = store.presence("antigravity-cli", B);
    store.full("antigravity-cli", B, &[asked("go")]);
    let s = Seams {
        is_windows: false,
        ..seams()
    };
    assert!(read(&mut codex(), &store, &s, later(0)).is_empty());
    assert!(read_agy(&mut agy_state(), &store, &s, later(0)).is_empty());
}

// ------------------------------------------------------------------- cost

/// What one read of each costs over a store of 200 rollouts with 5 chats
/// open, and Restart Manager's first ask. Printed, not judged:
/// `-- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn what_a_read_costs() {
    let store = Store::new("cost");
    let s = Seams {
        is_windows: true,
        ..Seams::real()
    };
    let mut held = Vec::new();
    for i in 0..200 {
        let id = format!("01a2aaf4-0000-7000-8000-{i:012}");
        let mut lines = vec![meta(&id, "codex_vscode"), started("t", T0), user("go")];
        lines.extend((0..4).map(|_| filler()));
        let p = store.thread(&id, &lines);
        if i < 5 {
            held.push(hold(&p));
        }
    }
    let took = |what: &str, f: &mut dyn FnMut()| {
        let from = std::time::Instant::now();
        f();
        println!("{what}: {:.2} ms", from.elapsed().as_secs_f64() * 1000.0);
    };
    let first = store.rollout_path("01a2aaf4-0000-7000-8000-000000000000");
    took("Restart Manager, the first ask", &mut || {
        chatq_core::fsx::holders(&first);
    });
    took("Restart Manager, another", &mut || {
        chatq_core::fsx::holders(&first);
    });
    let mut cx = CodexState::default();
    took("codex, the first read", &mut || {
        assert_eq!(read(&mut cx, &store, &s, later(0)).len(), 5);
    });
    took("codex, the next read", &mut || {
        assert_eq!(read(&mut cx, &store, &s, later(3)).len(), 5);
    });
    store.db("antigravity-cli");
    for i in 0..200 {
        let id = format!("5{i:07}-0000-4000-8000-000000000000");
        store.full("antigravity-cli", &id, &[asked("go"), answered()]);
        if i < 5 {
            held.push(store.presence("antigravity-cli", &id));
        }
    }
    let mut ag = AgyState::default();
    took("antigravity, the first read", &mut || {
        assert_eq!(read_agy(&mut ag, &store, &s, later(0)).len(), 5);
    });
    took("antigravity, the next read", &mut || {
        assert_eq!(read_agy(&mut ag, &store, &s, later(3)).len(), 5);
    });
    let mut cp = CopilotState::default();
    let env = store.env();
    took("copilot (none open), a read", &mut || {
        copilot_cli::refresh(&mut cp, &Pass::start(later(0), env.zone), &s, &env);
    });
}

// ------------------------------------------------------------ real programs

/// The rows of the home a rig holds chats open in, printed: its `.codex`
/// and `.gemini`. Never the user's own: the home comes from the environment,
/// and nothing is read without it.
#[test]
#[ignore = "needs CHATQ_RIG_HOME, a rig's scratch home"]
fn the_rows_of_a_rigs_home() {
    let Some(home) = std::env::var_os("CHATQ_RIG_HOME").map(PathBuf::from) else {
        return;
    };
    let data = home.join("chatq-data");
    fs::create_dir_all(&data).unwrap();
    let env = Env {
        fl: Flavour::Core,
        zone: Zone::Local,
        culture: Culture::invariant(),
        claude_home: PathBuf::new(),
        codex_home: home.join(".codex"),
        copilot_home: PathBuf::new(),
        user_home: home,
    };
    let s = Seams {
        is_windows: true,
        ..Seams::real()
    };
    let (mut cx, mut ag) = (CodexState::default(), AgyState::default());
    let start = std::time::Instant::now();
    let mut said = String::new();
    let until = Duration::from_secs(
        std::env::var("CHATQ_RIG_SECONDS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
    );
    loop {
        let now = chrono::Utc::now();
        let pass = Pass::start(now, env.zone);
        let from = std::time::Instant::now();
        codex_live::refresh(&mut cx, &pass, &s, &env);
        let codex = from.elapsed().as_secs_f64() * 1000.0;
        let from = std::time::Instant::now();
        agy_live::refresh(&mut ag, &pass, &s, &env, &data);
        let agy = from.elapsed().as_secs_f64() * 1000.0;
        let mut rows = cx.rows(&CiSet::new(), now, &env);
        rows.extend(ag.rows(&CiSet::new(), now, &env));
        let now_said: String = rows
            .iter()
            .map(|r| {
                let short = |k: &str| r[k].to_string();
                format!(
                    "  {} {} {} where={} pids={} title={} prompt={}\n",
                    short("provider"),
                    short("sessionId"),
                    short("status"),
                    short("where"),
                    short("pids"),
                    short("title"),
                    short("prompt"),
                )
            })
            .collect();
        if now_said != said {
            println!(
                "at {:.1} s (codex {codex:.1} ms, antigravity {agy:.1} ms):\n{now_said}",
                start.elapsed().as_secs_f64()
            );
            said = now_said;
        }
        if start.elapsed() >= until {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
