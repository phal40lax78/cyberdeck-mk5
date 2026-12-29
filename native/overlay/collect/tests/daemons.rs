//! What a chat has out, one by one ([chatq_overlay_collect::daemons]): the
//! row's list, in its turn or not, and the names, models and tokens of the
//! card. Rust only, so in no generated vector. Records are the minimal shapes
//! of real transcripts.

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::background::{BackgroundCache, update_work};
use chatq_overlay_collect::daemons::{Daemon, Foreground, card};
use chatq_overlay_collect::types::{Entry, Env, Pass, Seams, TextEntry, TextState};
use chatq_overlay_collect::words::model_words;
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const SHELL_CALL: &str = r#"{"type":"assistant","message":{"role":"assistant","model":"claude-opus-5-6","content":[{"type":"tool_use","id":"toolu_sh","name":"Bash","input":{"command":"cargo test","description":"Run  the\ntests","run_in_background":true}}]}}"#;
const SHELL: &str = r#"{"type":"user","timestamp":"2026-12-08T02:00:30.000Z","toolUseResult":{"backgroundTaskId":"bsh1"},"message":{"role":"user","content":[{"tool_use_id":"toolu_sh","type":"tool_result","content":"Command running in background with ID: bsh1."}]}}"#;
const LAUNCH: &str = r#"{"type":"user","timestamp":"2026-12-08T02:00:00.000Z","toolUseResult":{"status":"async_launched","agentId":"ag1","description":"wait"}}"#;
const FLOW: &str = r#"{"type":"user","timestamp":"2026-12-08T02:00:10.000Z","toolUseResult":{"status":"async_launched","taskId":"wf1","workflowName":"review-changes","runId":"wf_1"}}"#;
const CALL: &str = r#"{"type":"assistant","message":{"role":"assistant","model":"claude-opus-5-6","content":[{"type":"tool_use","id":"toolu_fg","name":"Agent","input":{}}]}}"#;
const ANSWER: &str = r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_fg","type":"tool_result","content":"done"}]}}"#;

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

fn append(path: &Path, line: &str) {
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("open");
    writeln!(f, "{line}").expect("append");
}

struct Chat {
    main: PathBuf,
    agents: PathBuf,
    cache: BackgroundCache,
    foreground: Foreground,
    now: DateTime<Utc>,
}

impl Chat {
    fn new(name: &str) -> Chat {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("daemons-{name}"));
        let _ = fs::remove_dir_all(&dir);
        let agents = dir.join("sid1").join("subagents");
        fs::create_dir_all(&agents).expect("dir");
        Chat {
            main: dir.join("sid1.jsonl"),
            agents,
            cache: BackgroundCache::default(),
            foreground: Foreground::default(),
            now: Utc::now(),
        }
    }

    fn main(&self, line: &str) {
        append(&self.main, line);
    }

    /// An agent's two files: its meta and one answer.
    fn agent(&self, id: &str, meta: Value) {
        let meta_path = self.agents.join(format!("agent-{id}.meta.json"));
        fs::write(meta_path, meta.to_string()).expect("meta");
        append(
            &self.agents.join(format!("agent-{id}.jsonl")),
            r#"{"type":"assistant","isSidechain":true,"message":{"role":"assistant","model":"claude-haiku-4-5-20251001","content":[],"usage":{"input_tokens":2,"cache_creation_input_tokens":30,"cache_read_input_tokens":400,"output_tokens":5000}}}"#,
        );
    }

    /// The ids listed for a chat in `status`, and the idle chat's count.
    fn out(&mut self, status: &str) -> (Vec<Daemon>, Option<i32>) {
        let env = env();
        let now = self.now;
        let mut seams = Seams::real();
        seams.clock = Box::new(move || now);
        seams.shell_child = Some(Box::new(|_| Some(9)));
        let live = vec![Entry {
            pid: 10,
            session_id: "sid1".into(),
            status: status.into(),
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
        let (bg, mut lists) = update_work(
            &mut self.cache,
            &mut self.foreground,
            &live,
            &live,
            &texts,
            &pass,
            false,
            &seams,
            &env,
        );
        (
            lists.remove("sid1").unwrap_or_default(),
            bg.get("sid1").map(|b| b.count),
        )
    }

    fn ids(&mut self, status: &str) -> Vec<String> {
        self.out(status).0.into_iter().map(|d| d.id).collect()
    }

    fn card(&mut self) -> Value {
        let (list, _) = self.out("busy");
        card(&json!({ "daemons": list }), &self.main, Flavour::Core).unwrap_or(Value::Null)
    }
}

#[test]
fn a_chat_in_its_turn_lists_its_work_and_is_no_background_row() {
    let mut c = Chat::new("busy");
    assert_eq!(c.out("busy"), (vec![], None));
    c.main(LAUNCH);
    c.main(SHELL);
    let (mut list, count) = c.out("busy");
    list.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(count, None, "its row says it works already");
    assert_eq!(
        serde_json::to_value(&list).expect("json"),
        json!([
            {"id": "ag1", "kind": "agent", "since": 1_796_695_200_000i64},
            {"id": "bsh1", "kind": "shell", "since": 1_796_695_230_000i64},
        ])
    );
    let (list, count) = c.out("idle");
    assert_eq!((list.len(), count), (2, Some(2)));
}

#[test]
fn a_foreground_agent_is_listed_until_its_result() {
    let mut c = Chat::new("foreground");
    c.agent("fg1", json!({"toolUseId": "toolu_fg", "spawnDepth": 1}));
    assert!(c.ids("busy").is_empty(), "its call is not written yet");
    c.main(CALL);
    assert_eq!(c.ids("busy"), ["fg1"]);
    assert!(c.ids("idle").is_empty(), "no chat waits when idle");
    // another record that names the call says nothing of its end
    c.main(r#"{"type":"progress","data":{"id":"toolu_fg"},"x":{"tool_use_id":"toolu_fg"}}"#);
    assert_eq!(c.ids("busy"), ["fg1"]);
    c.main(ANSWER);
    assert!(c.ids("busy").is_empty());
}

#[test]
fn an_agent_that_is_over_or_another_agents_is_not_listed() {
    let mut c = Chat::new("over");
    c.main(CALL);
    c.agent("a", json!({"toolUseId": "toolu_fg", "finished": true}));
    c.agent("b", json!({"toolUseId": "toolu_fg", "spawnDepth": 2}));
    assert!(c.ids("busy").is_empty());
    // a call never found is not looked for again after its minute
    let mut c = Chat::new("lost");
    c.main(SHELL_CALL);
    c.agent("a", json!({"toolUseId": "toolu_fg"}));
    c.now += chrono::Duration::minutes(5);
    assert!(c.ids("busy").is_empty());
    c.main(CALL);
    assert!(c.ids("busy").is_empty());
}

#[test]
fn a_background_agent_is_listed_once() {
    let mut c = Chat::new("once");
    c.main(CALL);
    c.agent("ag1", json!({"toolUseId": "toolu_fg"}));
    assert_eq!(c.ids("busy"), ["ag1"], "its start is not written yet");
    c.main(LAUNCH);
    assert_eq!(c.ids("busy"), ["ag1"]);
}

#[test]
fn the_card_names_each_with_its_model_and_tokens() {
    let mut c = Chat::new("card");
    c.main(r#"{"type":"assistant","message":{"model":"claude-opus-5-6","content":[],"usage":{"input_tokens":1,"cache_read_input_tokens":223000,"output_tokens":999}}}"#);
    c.main(r#"{"type":"assistant","isSidechain":true,"message":{"model":"claude-sonnet-5-6","content":[],"usage":{"input_tokens":7}}}"#);
    c.main(r#"{"type":"assistant","message":{"model":"<synthetic>","content":[],"usage":{"input_tokens":0}}}"#);
    for l in [SHELL_CALL, SHELL, LAUNCH, FLOW] {
        c.main(l);
    }
    c.agent(
        "ag1",
        json!({"description": "Wait for it", "model": "haiku"}),
    );
    let m = c.card();
    assert_eq!(m["Chat"], json!({"Model": "Opus 5.6", "Tokens": 224_000}));
    let by = |id: &str| {
        let list = m["List"].as_array().expect("a list");
        list.iter().find(|d| d["Id"] == id).expect("one").clone()
    };
    let a = by("ag1");
    assert_eq!(a["Name"], "Wait for it");
    assert_eq!(
        (&a["Model"], &a["Tokens"]),
        (&json!("Haiku 4.5"), &json!(5432))
    );
    let s = by("bsh1");
    assert_eq!(
        (&s["Name"], &s["Kind"]),
        (&json!("Run the tests"), &json!("shell"))
    );
    assert_eq!((&s["Model"], &s["Tokens"]), (&Value::Null, &Value::Null));
    assert_eq!(by("wf1")["Name"], "review-changes");
}

#[test]
fn a_command_with_no_words_is_named_by_itself_with_no_secret() {
    let mut c = Chat::new("command");
    c.main(
        &SHELL_CALL
            .replace(r#","description":"Run  the\ntests""#, "")
            .replace(
                "cargo test",
                "curl -H 'Authorization: Bearer sk-ant-1111111' x",
            ),
    );
    c.main(SHELL);
    let m = c.card();
    let name = m["List"][0]["Name"].as_str().expect("a name").to_string();
    assert!(name.starts_with("curl -H"), "{name}");
    assert!(!name.contains("1111"), "{name}");
}

#[test]
fn an_agents_own_command_is_named_from_its_transcript() {
    let mut c = Chat::new("owned");
    c.main(LAUNCH);
    let log = c.agents.join("agent-ag1.jsonl");
    append(&log, SHELL_CALL);
    append(
        &log,
        r#"{"type":"user","isSidechain":true,"timestamp":"2026-12-08T02:01:30.000Z","message":{"role":"user","content":[{"tool_use_id":"toolu_sh","type":"tool_result","content":"Command running in background with ID: bcmd2. Output is being written to: x"}]}}"#,
    );
    let m = c.card();
    let list = m["List"].as_array().expect("a list");
    let cmd = list.iter().find(|d| d["Id"] == "bcmd2").expect("it");
    assert_eq!(cmd["Name"], "Run the tests");
}

/// Claude Code names a running task again after each compaction, and a result
/// may quote it: neither is its start.
#[test]
fn a_later_mention_does_not_hide_the_name() {
    let mut c = Chat::new("mention");
    for l in [FLOW, SHELL_CALL, SHELL, LAUNCH] {
        c.main(l);
    }
    for id in ["wf1", "bsh1"] {
        c.main(&format!(
            r#"{{"type":"attachment","attachment":{{"type":"task_status","taskId":"{id}","status":"running"}}}}"#
        ));
        c.main(&format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"t9","type":"tool_result","content":"x"}}]}},"toolUseResult":{{"file":{{"taskId":"{id}"}}}}}}"#
        ));
    }
    let log = c.agents.join("agent-ag1.jsonl");
    append(&log, SHELL_CALL);
    for said in [
        "Command running in background with ID: bcmd2.",
        "the log: ID: bcmd2",
    ] {
        append(
            &log,
            &format!(
                r#"{{"type":"user","isSidechain":true,"timestamp":"2026-12-08T02:01:30.000Z","message":{{"role":"user","content":[{{"tool_use_id":"toolu_sh","type":"tool_result","content":"{said}"}}]}}}}"#
            ),
        );
    }
    let m = c.card();
    let list = m["List"].as_array().expect("a list");
    let name = |id: &str| list.iter().find(|d| d["Id"] == id).expect("one")["Name"].clone();
    assert_eq!(name("wf1"), "review-changes");
    assert_eq!(name("bsh1"), "Run the tests");
    assert_eq!(name("bcmd2"), "Run the tests");
}

/// A start far back in a long transcript, past the first windows read.
#[test]
fn a_name_far_back_is_found() {
    let mut c = Chat::new("far");
    c.main(SHELL_CALL);
    c.main(SHELL);
    let filler = format!(r#"{{"type":"system","x":"{}"}}"#, "y".repeat(100_000));
    for _ in 0..30 {
        c.main(&filler);
    }
    assert_eq!(c.card()["List"][0]["Name"], "Run the tests");
}

#[test]
fn a_row_with_nothing_out_has_no_part_on_the_card() {
    let c = Chat::new("none");
    assert_eq!(card(&json!({}), &c.main, Flavour::Core), None);
    assert_eq!(card(&json!({"daemons": []}), &c.main, Flavour::Core), None);
}

#[test]
fn a_model_is_said_by_name() {
    for (id, said) in [
        ("claude-opus-5-6", "Opus 5.6"),
        ("claude-haiku-4-5-20251001", "Haiku 4.5"),
        ("claude-fable-5", "Fable 5"),
        ("sonnet", "Sonnet"),
        ("gpt-5.5", "gpt-5.5"),
        ("", ""),
    ] {
        assert_eq!(model_words(id), said);
    }
}
