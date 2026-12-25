//! The background scans kept over a restart
//! ([bgstore](native/overlay/collect/src/bgstore.rs)): Rust only, so in no
//! generated vector.

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::background::{BackgroundCache, ScanState, scan, update_background};
use chatq_overlay_collect::bgstore::Keeper;
use chatq_overlay_collect::types::{CiMap, Entry, Env, Pass, Seams, TextEntry, TextState};
use chrono::FixedOffset;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MB: usize = 1024 * 1024;
const AGENT: &str = r#"{"type":"user","timestamp":"2026-12-08T02:00:00.123Z","toolUseResult":{"status":"async_launched","agentId":"ag1","description":"a secret"}}"#;
const FLOW: &str = r#"{"type":"user","timestamp":"2026-12-08T02:01:00.000Z","toolUseResult":{"status":"async_launched","taskId":"wf1","taskType":"local_workflow","runId":"r1"}}"#;
const AGENT_ENDED: &str = r#"{"type":"user","message":"<task-notification><task-id>ag1</task-id><status>completed</status></task-notification>"}"#;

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

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bgstore-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("dir");
    dir
}

fn append(path: &Path, text: &str) {
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(path)
        .expect("open");
    f.write_all(text.as_bytes()).expect("append");
}

/// `path` scanned to its end, as the cache holds it.
fn scanned(path: &Path) -> CiMap<ScanState> {
    let mut st = ScanState::default();
    scan(&mut st, path, u64::MAX, &env());
    assert!(st.done);
    let mut scans = CiMap::new();
    scans.insert(path.to_string_lossy(), st);
    scans
}

fn load(file: &Path) -> (Keeper, CiMap<ScanState>) {
    Keeper::load(file.to_path_buf(), &env())
}

/// A transcript with both starts, its scans, and the file they are saved in.
fn saved(name: &str) -> (PathBuf, PathBuf, CiMap<ScanState>) {
    let dir = folder(name);
    let (log, file) = (dir.join("t.jsonl"), dir.join("data").join("scan.json"));
    fs::write(&log, format!("{AGENT}\n{FLOW}\n")).expect("write");
    let scans = scanned(&log);
    let (mut k, none) = load(&file);
    assert!(none.is_empty(), "no file yet");
    assert_eq!(k.step(&scans, Instant::now(), false), None);
    (log, file, scans)
}

fn ids(scans: &CiMap<ScanState>) -> Vec<String> {
    let all = scans.values().flat_map(|s| s.open.values());
    all.map(|s| s.id.clone()).collect()
}

#[test]
fn a_scan_comes_back_as_it_was_but_for_the_note() {
    let (_, file, scans) = saved("round");
    let (_, back) = load(&file);
    assert_eq!(back.len(), 1);
    let (a, b) = (
        scans.values().next().unwrap(),
        back.values().next().unwrap(),
    );
    assert_eq!((&a.path, a.offset, a.done), (&b.path, b.offset, b.done));
    let mut want: Vec<_> = a.open.values().cloned().collect();
    assert_eq!(want[0].note.as_deref(), Some("a secret"));
    want.iter_mut().for_each(|s| s.note = None);
    assert_eq!(want, b.open.values().cloned().collect::<Vec<_>>());
    assert!(!fs::read_to_string(&file).unwrap().contains("a secret"));
}

#[test]
fn what_was_appended_is_read_at_the_load() {
    let (log, file, _) = saved("append");
    append(&log, &format!("{AGENT_ENDED}\n"));
    let (_, back) = load(&file);
    assert_eq!(ids(&back), ["wf1"]);
    let st = back.values().next().unwrap();
    assert!(st.done);
    assert_eq!(st.offset, fs::metadata(&log).unwrap().len());
}

#[test]
fn a_transcript_not_the_one_scanned_is_not_taken_back() {
    // shorter than it was
    let (log, file, _) = saved("shrunk");
    fs::write(&log, format!("{AGENT}\n")).unwrap();
    assert!(load(&file).1.is_empty());
    // as long and longer, but other text before the offset
    let (log, file, scans) = saved("anew");
    let len = scans.values().next().unwrap().offset as usize;
    fs::write(&log, "x".repeat(len + 100)).unwrap();
    assert!(load(&file).1.is_empty());
    // gone
    let (log, file, _) = saved("gone");
    fs::remove_file(&log).unwrap();
    assert!(load(&file).1.is_empty());
}

#[test]
fn a_bad_file_or_other_rules_give_none() {
    let (_, file, _) = saved("bad");
    let good = fs::read_to_string(&file).unwrap();
    let mut v: Value = serde_json::from_str(&good).unwrap();
    v["rules"] = json!(0);
    for bad in ["", "not json", "[]", "{\"rules\":1}", &v.to_string()] {
        fs::write(&file, bad).unwrap();
        assert!(load(&file).1.is_empty(), "{bad}");
    }
    fs::write(&file, good).unwrap();
    assert_eq!(load(&file).1.len(), 1);
}

#[test]
fn saved_once_a_minute_and_as_the_host_ends_only_where_a_scan_moved() {
    let (log, file, scans) = saved("when");
    let t0 = Instant::now();
    let (mut k, _) = load(&file);
    let mut wrote = |scans: &CiMap<ScanState>, secs, ending| {
        let _ = fs::remove_file(&file);
        assert_eq!(k.step(scans, t0 + Duration::from_secs(secs), ending), None);
        file.exists()
    };
    assert!(wrote(&scans, 0, false), "the first pass");
    append(&log, &format!("{AGENT_ENDED}\n"));
    let moved = scanned(&log);
    assert!(!wrote(&moved, 59, false), "too soon");
    assert!(wrote(&moved, 60, false));
    assert!(!wrote(&moved, 120, false), "nothing moved");
    assert!(!wrote(&moved, 121, true), "nor as it ends");
    assert!(wrote(&scans, 122, true), "ending does not wait");
}

/// Two idle chats of 9 MB each with an agent out, the pass past its slice.
#[test]
fn the_first_pass_after_a_restart_has_every_chats_work() {
    let dir = folder("pass");
    let file = dir.join("scan.json");
    let filler = format!("{}\n", "x".repeat(1023)).repeat(9 * MB / 1024);
    let env = env();
    let now = chrono::Utc::now();
    let mut seams = Seams::real();
    seams.clock = Box::new(move || now);
    let mut live = Vec::new();
    let mut texts = TextState::default();
    for (i, sid) in ["sid1", "sid2"].into_iter().enumerate() {
        let path = dir.join(format!("{sid}.jsonl"));
        fs::write(&path, format!("{FLOW}\n{filler}")).expect("write");
        live.push(Entry {
            pid: 10 + i as i32,
            session_id: sid.into(),
            status: "idle".into(),
            kind: "interactive".into(),
            started_at: Some(json!(1_795_000_000_000i64)),
            ..Entry::default()
        });
        let entry = TextEntry {
            path: Some(path),
            ..TextEntry::default()
        };
        texts.text.insert(sid, entry);
    }
    let mut pass = Pass::start(now, env.zone);
    pass.fixed_elapsed = Some(400);
    let one = |cache: &mut BackgroundCache| {
        update_background(cache, &live, &live, &texts, &pass, false, &seams, &env).len()
    };
    let mut cache = BackgroundCache::default();
    assert_eq!(one(&mut cache), 0, "a fresh host has read 8 MB of one");
    let passes = 1 + (1..10).find(|_| one(&mut cache) == 2).expect("both");
    assert!(passes > 2, "{passes}");
    let (mut k, _) = load(&file);
    assert_eq!(k.step(&cache.scans, Instant::now(), true), None);

    let mut cache = BackgroundCache {
        scans: load(&file).1,
        ..BackgroundCache::default()
    };
    assert_eq!(one(&mut cache), 2);
    let _ = fs::remove_dir_all(&dir);
}
