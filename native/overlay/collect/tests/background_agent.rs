//! A background agent's own command: its start is only in the agent's
//! transcript, its end only in the chat's. Rust only, so in no generated
//! vector. Records are the minimal shapes of real transcripts.

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::background::{BackgroundCache, update_background};
use chatq_overlay_collect::bgstore::Keeper;
use chatq_overlay_collect::types::{Entry, Env, Pass, Seams, TextEntry, TextState};
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

// the chat's own transcript
const LAUNCH: &str = r#"{"type":"user","timestamp":"2026-12-08T02:00:00.000Z","toolUseResult":{"status":"async_launched","agentId":"ag1","description":"wait"}}"#;
const WAITING: &str = r#"{"type":"attachment","attachment":{"prompt":"<task-notification>\n<task-id>ag1</task-id>\n<status>completed</status>\n<summary>Agent \"wait\" is waiting on its own background work</summary>\n</task-notification>"}}"#;
const RESUME: &str = r#"{"type":"user","timestamp":"2026-12-08T02:20:00.000Z","toolUseResult":{"success":true,"resumedAgentId":"ag1"}}"#;
const CMD_END: &str = r#"{"type":"attachment","attachment":{"prompt":"<task-notification>\n<task-id>bcmd1</task-id>\n<status>completed</status>\n<summary>Background command completed</summary>\n</task-notification>"}}"#;
const FINISHED: &str = r#"{"type":"attachment","attachment":{"prompt":"<task-notification>\n<task-id>ag1</task-id>\n<status>completed</status>\n<summary>Agent \"wait\" finished</summary>\n</task-notification>"}}"#;
const OWN_SHELL: &str = r#"{"type":"user","timestamp":"2026-12-08T02:00:30.000Z","toolUseResult":{"backgroundTaskId":"bmain"}}"#;

// the agent's: plain tool results, no toolUseResult
const MOVED: &str = r#"{"type":"user","isSidechain":true,"timestamp":"2026-12-08T02:01:00.000Z","message":{"role":"user","content":[{"tool_use_id":"t1","type":"tool_result","content":"Command did not complete within its 20s timeout and was moved to the background (ID: bcmd1). Output is being written to: x"}]}}"#;
const MOVED_LONG: &str = r#"{"type":"user","isSidechain":true,"timestamp":"2026-12-08T02:01:00.000Z","message":{"role":"user","content":[{"tool_use_id":"t6","type":"tool_result","content":"Command was moved to the background (ID: bcmd3) after running for 600s, the maximum for a foreground command. Output is being written to: x"}]}}"#;
const ASKED: &str = r#"{"type":"user","isSidechain":true,"timestamp":"2026-12-08T02:01:30.000Z","message":{"role":"user","content":[{"tool_use_id":"t2","type":"tool_result","content":[{"type":"text","text":"Command running in background with ID: bcmd2. Output is being written to: x"}]}]}}"#;
const QUOTED: &str = r#"{"type":"user","isSidechain":true,"timestamp":"2026-12-08T02:02:00.000Z","message":{"role":"user","content":[{"tool_use_id":"t3","type":"tool_result","content":"1\tCommand running in background with ID: bfake1. Output"},{"tool_use_id":"t4","type":"tool_result","content":"the log: Command did not complete within its 20s timeout and was moved to the background (ID: bfake2)."}]}}"#;
const STOPPED: &str = r#"{"type":"user","isSidechain":true,"timestamp":"2026-12-08T02:03:00.000Z","message":{"role":"user","content":[{"tool_use_id":"t5","type":"tool_result","content":"{\"message\":\"Successfully stopped task: bcmd1 (npm run dev)\",\"task_id\":\"bcmd1\",\"task_type\":\"local_bash\",\"command\":\"npm run dev\"}"}]}}"#;
const SAID: &str = r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"Command running in background with ID: bfake3."}]}}"#;
const DONE: &str = r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"waiting"}],"stop_reason":"end_turn"}}"#;
const ASKED_AGAIN: &str =
    r#"{"type":"user","isSidechain":true,"message":{"role":"user","content":"go on"}}"#;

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

fn utc(text: &str) -> DateTime<Utc> {
    text.parse().expect("a time")
}

fn append(path: &Path, text: &str) {
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open");
    f.write_all(text.as_bytes()).expect("append");
}

/// One idle chat and its one agent.
struct Chat {
    dir: PathBuf,
    main: PathBuf,
    agent: PathBuf,
    cache: BackgroundCache,
    now: DateTime<Utc>,
}

impl Chat {
    fn new(name: &str) -> Chat {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bgagent-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sid1").join("subagents")).expect("dir");
        Chat {
            main: dir.join("sid1.jsonl"),
            agent: dir.join("sid1").join("subagents").join("agent-ag1.jsonl"),
            dir,
            cache: BackgroundCache::default(),
            now: utc("2026-12-08T03:00:00Z"),
        }
    }

    fn main(&self, line: &str) {
        append(&self.main, &format!("{line}\n"));
    }

    fn agent(&self, line: &str) {
        append(&self.agent, &format!("{line}\n"));
    }

    /// The row with `shells` shell processes under the chat (None: the
    /// machine cannot tell): (count, agents, shells), none where nothing is out.
    fn row(&mut self, shells: Option<i32>) -> Option<(i32, i32, i32)> {
        let env = env();
        let now = self.now;
        let mut seams = Seams::real();
        seams.clock = Box::new(move || now);
        seams.shell_child = Some(Box::new(move |_| shells));
        let live = vec![Entry {
            pid: 10,
            session_id: "sid1".into(),
            status: "idle".into(),
            kind: "interactive".into(),
            // mid-November 2026: before the transcripts' records
            started_at: Some(json!(1_795_000_000_000i64)),
            ..Entry::default()
        }];
        let mut texts = TextState::default();
        texts.text.insert(
            "sid1",
            TextEntry {
                path: Some(self.main.clone()),
                ..TextEntry::default()
            },
        );
        let mut pass = Pass::start(now, env.zone);
        pass.slice_ms = i64::MAX;
        update_background(
            &mut self.cache,
            &live,
            &live,
            &texts,
            &pass,
            false,
            &seams,
            &env,
        )
        .get("sid1")
        .map(|b| (b.count, b.agents, b.shells))
    }
}

#[test]
fn an_agents_command_holds_the_row_until_it_ends() {
    let mut c = Chat::new("life");
    c.main(LAUNCH);
    assert_eq!(c.row(Some(0)), Some((1, 1, 0)), "launched");
    c.agent(MOVED);
    c.agent(DONE);
    c.main(WAITING);
    assert_eq!(c.row(Some(1)), Some((1, 0, 1)), "it waits on its command");
    c.main(RESUME);
    c.agent(ASKED_AGAIN);
    assert_eq!(c.row(Some(1)), Some((2, 1, 1)), "resumed, the command out");
    c.agent(DONE);
    c.main(WAITING);
    assert_eq!(c.row(Some(1)), Some((1, 0, 1)), "waits again");
    c.main(CMD_END);
    assert_eq!(c.row(Some(1)), None, "the command ended");
    c.main(FINISHED);
    assert_eq!(c.row(Some(1)), None, "finished");
}

#[test]
fn only_a_results_own_words_start_a_command() {
    let mut c = Chat::new("words");
    c.main(LAUNCH);
    c.main(WAITING);
    for l in [MOVED, ASKED, MOVED_LONG, QUOTED, SAID, DONE] {
        c.agent(l);
    }
    assert_eq!(c.row(Some(9)), Some((3, 0, 3)), "bcmd1 to bcmd3 alone");
}

/// A stop writes no notice: the agent's own record of it is the end, though
/// some other shell lives on under the chat.
#[test]
fn a_command_its_agent_stopped_is_over() {
    let mut c = Chat::new("stopped");
    c.main(LAUNCH);
    c.main(WAITING);
    c.agent(MOVED);
    assert_eq!(c.row(Some(1)), Some((1, 0, 1)));
    c.agent(STOPPED);
    c.agent(DONE);
    assert_eq!(c.row(Some(1)), None);
}

#[test]
fn an_end_read_before_the_start_still_ends_it() {
    let mut c = Chat::new("order");
    for l in [LAUNCH, WAITING, CMD_END] {
        c.main(l);
    }
    assert_eq!(c.row(Some(1)), None, "no agent transcript yet");
    c.agent(MOVED);
    c.agent(DONE);
    assert_eq!(c.row(Some(1)), None);
}

#[test]
fn a_line_still_being_written_waits_and_what_is_read_is_not_read_again() {
    let mut c = Chat::new("partial");
    c.main(LAUNCH);
    c.main(WAITING);
    let (head, tail) = MOVED.split_at(MOVED.len() / 2);
    append(&c.agent, head);
    assert_eq!(c.row(Some(9)), None);
    append(&c.agent, &format!("{tail}\n"));
    assert_eq!(c.row(Some(9)), Some((1, 0, 1)));
    // the read lines changed under the reader: it goes on from where it was
    let changed = MOVED.replace("bcmd1", "bcmd9") + "\n" + ASKED + "\n";
    fs::write(&c.agent, changed).expect("write");
    assert_eq!(c.row(Some(9)), Some((2, 0, 2)));
    let st = c.cache.scans.values().next().expect("a scan");
    assert_eq!(st.ran.keys().collect::<Vec<_>>(), ["bcmd1", "bcmd2"]);
}

#[test]
fn with_no_telling_of_shells_an_agents_command_is_not_shown() {
    let mut c = Chat::new("unknown");
    c.main(LAUNCH);
    c.main(WAITING);
    c.main(OWN_SHELL);
    c.agent(MOVED);
    c.agent(DONE);
    assert_eq!(c.row(None), Some((1, 0, 1)), "the chat's own shell alone");
    assert_eq!(c.row(Some(2)), Some((2, 0, 2)));
}

#[test]
fn a_command_whose_shell_is_gone_stays_gone() {
    let mut c = Chat::new("gone");
    c.main(LAUNCH);
    c.main(WAITING);
    c.agent(MOVED);
    c.agent(DONE);
    // just started: the process list may be older than it
    c.now = utc("2026-12-08T02:01:02Z");
    assert_eq!(c.row(Some(0)), None);
    assert_eq!(c.row(Some(1)), Some((1, 0, 1)), "not forgotten yet");
    // long out and no shell at all: no other shell brings it back
    c.now = utc("2026-12-08T03:00:00Z");
    assert_eq!(c.row(Some(0)), None);
    assert_eq!(c.row(Some(1)), None);
}

#[test]
fn a_restart_keeps_the_commands_and_the_ends() {
    let load = |c: &Chat| Keeper::load(c.dir.join("scan.json"), &env());
    let restart = |c: &mut Chat| {
        let (mut k, _) = load(c);
        let now = std::time::Instant::now();
        assert_eq!(k.step(&c.cache.scans, now, true), None);
        c.cache = BackgroundCache {
            scans: load(c).1,
            ..BackgroundCache::default()
        };
    };

    let mut c = Chat::new("restart");
    c.main(LAUNCH);
    c.main(WAITING);
    c.agent(MOVED);
    c.agent(DONE);
    assert_eq!(c.row(Some(1)), Some((1, 0, 1)));
    restart(&mut c);
    let st = c.cache.scans.values().next().expect("a scan");
    let read = fs::metadata(&c.agent).expect("agent").len();
    assert_eq!(
        st.logs.get("agent-ag1.jsonl"),
        Some(&read),
        "not read again"
    );
    assert_eq!(c.row(Some(1)), Some((1, 0, 1)));
    c.main(CMD_END);
    assert_eq!(c.row(Some(1)), None);
    // an end kept over a restart, its start not read before it
    restart(&mut c);
    c.agent(&MOVED.replace("02:01:00", "02:40:00"));
    c.agent(DONE);
    assert_eq!(c.row(Some(1)), None);
}
