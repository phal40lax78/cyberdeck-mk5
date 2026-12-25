//! A Monitor as a background shell (FUTURE_WORK.md "A Monitor's row: Tier 1
//! not run"): Rust only, so not in the PowerShell-generated
//! native/vectors/overlay-background.json. Records are the minimal shapes
//! of real transcripts: a start, its events, its ends.

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::background::{ScanState, TaskKind, scan, step_line};
use chatq_overlay_collect::types::{CiMap, Env};
use chrono::FixedOffset;
use std::fs;
use std::path::PathBuf;

fn env() -> Env {
    Env {
        fl: Flavour::Core,
        zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("offset")),
        culture: Culture::invariant(),
        claude_home: PathBuf::new(),
        codex_home: PathBuf::new(),
        copilot_home: PathBuf::new(),
        user_home: PathBuf::new(),
    }
}

const START: &str = r#"{"type":"user","timestamp":"2026-12-08T02:00:00.000Z","toolUseResult":{"taskId":"bm1","timeoutMs":1800000,"persistent":false}}"#;
const EVENT: &str = r#"{"type":"attachment","attachment":{"prompt":"<task-notification>\n<task-id>bm1</task-id>\n<status>running</status>\n<summary>Monitor event: \"watch\"</summary>\n<event>line</event>\n</task-notification>","origin":{"kind":"task-notification"}},"timestamp":"2026-12-08T02:05:00.000Z"}"#;
const ENDED: &str = r#"{"type":"attachment","attachment":{"prompt":"<task-notification>\n<task-id>bm1</task-id>\n<status>completed</status>\n<summary>Monitor \"watch\" stream ended</summary>\n</task-notification>","origin":{"kind":"task-notification"}},"timestamp":"2026-12-08T02:10:00.000Z"}"#;
const STOP: &str = r#"{"type":"user","timestamp":"2026-12-08T02:10:00.000Z","toolUseResult":{"message":"Successfully stopped task","task_id":"bm1","task_type":"local_bash"}}"#;

fn ids(open: &CiMap<chatq_overlay_collect::background::Start>) -> Vec<(String, TaskKind)> {
    open.values().map(|s| (s.id.clone(), s.kind)).collect()
}

fn run(lines: &[&str]) -> Vec<(String, TaskKind)> {
    let env = env();
    let mut open = CiMap::new();
    for l in lines {
        step_line(&mut open, l, &env);
    }
    ids(&open)
}

#[test]
fn a_monitor_start_is_a_shell_and_its_events_end_nothing() {
    let shell = vec![("bm1".to_string(), TaskKind::Shell)];
    assert_eq!(run(&[START]), shell);
    assert_eq!(run(&[START, EVENT, EVENT]), shell);
}

#[test]
fn a_monitor_ends_on_its_stream_ended_or_a_task_stop() {
    assert!(run(&[START, EVENT, EVENT, ENDED]).is_empty());
    assert!(run(&[START, EVENT, STOP]).is_empty());
}

#[test]
fn the_scan_takes_a_monitor_start_by_its_timeout_word() {
    let dir = std::env::temp_dir().join(format!("chatq-monitor-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("t.jsonl");
    let env = env();

    fs::write(&path, format!("{START}\n{EVENT}\n{EVENT}\n")).expect("write");
    let mut st = ScanState::default();
    scan(&mut st, &path, 8 * 1024 * 1024, &env);
    assert_eq!(ids(&st.open), vec![("bm1".to_string(), TaskKind::Shell)]);

    fs::write(&path, format!("{START}\n{EVENT}\n{ENDED}\n")).expect("write");
    let mut st = ScanState::default();
    scan(&mut st, &path, 8 * 1024 * 1024, &env);
    assert!(st.open.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

/// update_background over one idle chat whose transcript is `lines`, with
/// `shells` shell processes under its pid (None: the machine cannot tell).
/// Its row: (count, shells), none where the chat has no work out.
fn row(lines: &[&str], shells: Option<i32>) -> Option<(i32, i32)> {
    use chatq_overlay_collect::background::{BackgroundCache, update_background};
    use chatq_overlay_collect::types::{Entry, Pass, Seams, TextEntry, TextState};
    use serde_json::json;

    let dir = std::env::temp_dir().join(format!(
        "chatq-monitor-update-{}-{}",
        std::process::id(),
        shells.map_or(-1, i64::from)
    ));
    fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("sid1.jsonl");
    fs::write(&path, lines.join("\n") + "\n").expect("write");
    let env = env();
    let now = chrono::Utc::now();
    let mut seams = Seams::real();
    seams.clock = Box::new(move || now);
    seams.shell_child = Some(Box::new(move |_| shells));
    let live = vec![Entry {
        pid: 10,
        session_id: "sid1".into(),
        status: "idle".into(),
        kind: "interactive".into(),
        // mid-November 2026: before the transcript's records
        started_at: Some(json!(1_796_000_000_000i64 - 1_000_000_000)),
        ..Entry::default()
    }];
    let mut texts = TextState::default();
    texts.text.insert(
        "sid1",
        TextEntry {
            path: Some(path),
            ..TextEntry::default()
        },
    );
    let mut pass = Pass::start(now, env.zone);
    pass.slice_ms = i64::MAX;
    let mut cache = BackgroundCache::default();
    let out = update_background(&mut cache, &live, &live, &texts, &pass, true, &seams, &env);
    let r = out.get("sid1").map(|b| (b.count, b.shells));
    let _ = fs::remove_dir_all(&dir);
    r
}

#[test]
fn a_monitor_with_no_end_stays_while_its_shell_runs_and_goes_when_it_does_not() {
    let lines = [START, EVENT, EVENT];
    assert_eq!(row(&lines, Some(1)), Some((1, 1)), "its bash child runs");
    assert_eq!(row(&lines, Some(0)), None, "expired or stopped: no child");
    assert_eq!(row(&lines, None), Some((1, 1)), "cannot tell: kept");
    assert_eq!(row(&[START, EVENT, ENDED], Some(1)), None, "it ended");
}
