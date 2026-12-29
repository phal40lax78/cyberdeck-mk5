//! down.rs's unit tests: what a person
//! reads (the `Why` texts, the lines in replies.log), the rounds of a cut on
//! Rust's own sizes, and the branches the vector cannot reach (D9's `ask`).
//! The counts, the replies.log lines and the sealed body are the vector's
//! (native/vectors/send-down.json).

use super::*;
use crate::reply::{LinkParts, Registered, link, update_full};
use crate::seal::{EXPAND_MAX, open_down};
use chatq_core::replyconfig::read_in;
use chrono::{DateTime, FixedOffset, Utc};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
const DID: &str = "abcdefghij";

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

/// Printable text that does not deflate: the sealed size follows the length.
fn noise(n: usize, seed: u64) -> String {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            char::from(33 + (x % 90) as u8)
        })
        .collect()
}

/// One request as the transport saw it.
#[derive(Clone, Debug)]
struct Call {
    method: Method,
    url: String,
    headers: Vec<(String, String)>,
    content_type: Option<String>,
    body: String,
    timeout: Duration,
}

/// Records every request and answers each with success, or with the text it
/// was told to refuse that verb with.
#[derive(Default)]
struct Rec {
    calls: RefCell<Vec<Call>>,
    refuse: RefCell<Vec<(Method, String)>>,
    /// what a POST to a relay's keep route is refused with
    relay_out: RefCell<Option<String>>,
}

impl Transport for Rec {
    fn send(&self, r: &Request) -> Result<crate::transport::Reply, String> {
        self.calls.borrow_mut().push(Call {
            method: r.method,
            url: r.url.to_string(),
            headers: r
                .headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            content_type: r.content_type.map(str::to_string),
            body: String::from_utf8(r.body.to_vec()).unwrap(),
            timeout: r.timeout,
        });
        let why = if r.url.contains("/keep?title=") {
            self.relay_out.borrow().clone()
        } else {
            let refuse = self.refuse.borrow();
            let hit = refuse.iter().find(|(m, _)| *m == r.method);
            hit.map(|(_, why)| why.clone())
        };
        match why {
            Some(why) => Err(why),
            None => Ok(crate::transport::Reply {
                status: 200,
                body: String::new(),
            }),
        }
    }
}

/// A data folder, a phone's config, a recording transport and the logs.
struct Fix {
    paths: Paths,
    rc: ReplyConfig,
    tr: Rec,
    culture: Culture,
    now: Instant,
    logged: Rc<RefCell<Vec<String>>>,
    ask: Rc<RefCell<Option<Value>>>,
    err_at: Option<Instant>,
}

impl Drop for Fix {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.paths.root);
    }
}

impl Fix {
    fn new(name: &str, more: Value) -> Fix {
        let root =
            std::env::temp_dir().join(format!("chatq-send-down-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        let paths = Paths::new(root.to_str().unwrap());
        let mut rp = json!({
            "on": true,
            "topic": {"value": "topic-one", "protected": false},
            "key": {"value": KEY, "protected": false},
        });
        for (k, v) in more.as_object().unwrap() {
            rp[k] = v.clone();
        }
        let now = utc("2026-10-15T12:00:00Z");
        let rc = read_in(&json!({ "reply": rp }), now, Flavour::Core, zone());
        // use_state reads reply.hours from here when the config has none
        fs::write(paths.config(), json!({ "reply": rp }).to_string()).unwrap();
        Fix {
            paths,
            rc,
            tr: Rec::default(),
            culture: Culture::invariant(),
            now,
            logged: Rc::default(),
            ask: Rc::default(),
            err_at: None,
        }
    }

    fn master(&self) -> Vec<u8> {
        self.rc
            .master
            .as_deref()
            .map_or(&[][..], |m| m.as_slice())
            .to_vec()
    }

    fn run<R>(&mut self, f: impl FnOnce(&Ctx, &mut Option<Instant>) -> R) -> R {
        let counter = Cell::new(0u8);
        let random = move |buf: &mut [u8]| {
            for b in buf {
                *b = counter.get();
                counter.set(counter.get().wrapping_add(1));
            }
        };
        let logged = self.logged.clone();
        let log = move |s: &str| logged.borrow_mut().push(s.to_string());
        let ask_cell = self.ask.clone();
        let ask = move |_: &Value| ask_cell.borrow().clone();
        let cx = Ctx {
            paths: &self.paths,
            rc: &self.rc,
            transport: &self.tr,
            now: self.now,
            fl: Flavour::Core,
            zone: zone(),
            culture: &self.culture,
            random: &random,
            log: &log,
            ask: &ask,
        };
        let mut err_at = self.err_at;
        let out = f(&cx, &mut err_at);
        self.err_at = err_at;
        out
    }

    fn calls(&self) -> Vec<Call> {
        self.tr.calls.borrow().clone()
    }

    /// What a call carried, opened as the page does.
    fn opened(&self, c: &Call) -> Value {
        let plain = open_down(&c.body, &self.master(), Some(DID), EXPAND_MAX).unwrap();
        serde_json::from_str(&plain).unwrap()
    }

    fn replies_log(&self) -> Vec<String> {
        fs::read_to_string(self.paths.log_dir().join("replies.log"))
            .unwrap_or_default()
            .lines()
            // the stamp, two spaces, the text
            .map(|l| l.split_once("  ").map_or(l, |(_, rest)| rest).to_string())
            .collect()
    }

    fn saved(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.paths.replies()).unwrap()).unwrap()
    }
}

fn part(t: &str, s: &str) -> Part {
    Part {
        t: t.into(),
        s: s.into(),
    }
}

fn body_with(parts: &[Part]) -> Value {
    json!({
        "v": 3, "kind": "reply", "ref": DID, "ts": 1, "event": "done", "title": "t",
        "at": null, "cut": 0,
        "parts": parts.iter().map(Part::to_json).collect::<Vec<_>>(),
    })
}

// --- the tail of the parts ---

#[test]
fn a_turn_within_max_is_kept_whole() {
    let parts = vec![part("text", "abc"), part("tool", "Bash ls")];
    let s = select_parts_tail(&parts, 10);
    assert_eq!(s.parts, parts);
    assert_eq!(s.cut, 0);
}

#[test]
fn the_front_goes_and_the_first_kept_part_is_cut() {
    let parts = vec![
        part("text", "aaaa"),
        part("tool", "bbbb"),
        part("text", "cccccc"),
    ];
    let s = select_parts_tail(&parts, 8);
    assert_eq!(s.parts, vec![part("tool", "bb"), part("text", "cccccc")]);
    assert_eq!(s.cut, 6);
}

#[test]
fn a_cut_never_lands_between_a_surrogate_pair() {
    // each emoji is two UTF-16 units; 3 units left would start on a low half
    let parts = vec![part("text", "\u{1F600}\u{1F600}")];
    let s = select_parts_tail(&parts, 3);
    assert_eq!(s.parts, vec![part("text", "\u{1F600}")]);
    assert_eq!(s.cut, 2);
    // an even room starts on a pair
    let s = select_parts_tail(&parts, 2);
    assert_eq!(s.parts, vec![part("text", "\u{1F600}")]);
}

#[test]
fn a_room_of_nothing_keeps_nothing() {
    let s = select_parts_tail(&[part("text", "abc")], 0);
    assert!(s.parts.is_empty());
    assert_eq!(s.cut, 3);
    // a negative room is none too
    assert!(
        select_parts_tail(&[part("text", "abc")], -5)
            .parts
            .is_empty()
    );
}

// --- a tool's line ---

#[test]
fn a_tool_line_is_its_name_and_the_first_line_of_what_it_ran() {
    let b = json!({"name": "Bash", "input": {"command": "ls -la\nmore"}});
    assert_eq!(tool_line(&b), "Bash ls -la");
    let b = json!({"name": "Read", "input": {"file_path": "C:\\a.txt"}});
    assert_eq!(tool_line(&b), "Read C:\\a.txt");
    let b = json!({"name": "Grep", "input": {"pattern": "foo"}});
    assert_eq!(tool_line(&b), "Grep foo");
    // the command wins over the file; none leaves the name alone, trimmed
    let b = json!({"name": "X", "input": {"file_path": "f", "command": "c"}});
    assert_eq!(tool_line(&b), "X c");
    assert_eq!(tool_line(&json!({"name": "Task"})), "Task");
}

// --- a turn's text ---

fn write_transcript(fix: &Fix, name: &str, lines: &[&str]) -> std::path::PathBuf {
    let p = fix.paths.data.clone();
    let path = Path::new(&p).join(name);
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    path
}

const PROMPT: &str = r#"{"type":"user","message":{"role":"user","content":"do it"}}"#;
const OLD_ANSWER: &str =
    r#"{"type":"assistant","message":{"model":"m","content":[{"type":"text","text":"old"}]}}"#;
const WORKING: &str = r#"{"type":"assistant","timestamp":"2026-10-15T11:59:00.000Z","message":{"model":"m","content":[{"type":"text","text":"working"},{"type":"tool_use","name":"Bash","input":{"command":"ls\nmore"}}]}}"#;
const DONE: &str = r#"{"type":"assistant","timestamp":"2026-10-15T11:59:30.000Z","message":{"model":"m","content":[{"type":"text","text":"All done."}]}}"#;

#[test]
fn the_last_turn_is_what_follows_the_last_real_prompt() {
    let fix = Fix::new("turn", json!({}));
    let tool_result = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"x"}]}}"#;
    let side = r#"{"type":"assistant","isSidechain":true,"message":{"model":"m","content":[{"type":"text","text":"side"}]}}"#;
    let note = r#"{"type":"assistant","message":{"model":"<synthetic>","content":[{"type":"text","text":"limit reached"}]}}"#;
    let blank =
        r#"{"type":"assistant","message":{"model":"m","content":[{"type":"text","text":"  "}]}}"#;
    let path = write_transcript(
        &fix,
        "chat.jsonl",
        &[
            OLD_ANSWER,
            PROMPT,
            WORKING,
            tool_result,
            side,
            blank,
            note,
            DONE,
        ],
    );
    let t = turn_text(&path, 30000, Flavour::Core, zone()).unwrap();
    assert_eq!(
        t.parts,
        vec![
            part("text", "working"),
            part("tool", "Bash ls"),
            part("note", "limit reached"),
            part("text", "All done."),
        ]
    );
    assert_eq!(t.cut, 0);
    // the time of the last record that had one
    assert_eq!(t.at, Some(utc("2026-10-15T11:59:30Z")));
}

#[test]
fn what_the_user_answered_claudes_question_is_a_you_part_in_its_place() {
    let fix = Fix::new("turn-ask", json!({}));
    let ans = |content: &str, tur: &str, extra: &str| {
        format!(
            r#"{{"type":"user"{extra},"message":{{"role":"user","content":[{content}]}},"toolUseResult":{tur}}}"#
        )
    };
    let ok = r#"{"type":"tool_result","tool_use_id":"t1","content":"Your questions have been answered"}"#;
    let two = ans(
        ok,
        r#"{"questions":[{"question":"B?","header":"b","options":[],"multiSelect":false},{"question":"A?","header":"a","options":[],"multiSelect":true}],"answers":{"A?":"x, y","B?":"  go on\nplease "},"annotations":{"A?":{"notes":"n"}}}"#,
        "",
    );
    // keyed to no question: the answers' own order, after the asked ones
    let loose = ans(ok, r#"{"answers":{"Z?":"z","Y?":"y"}}"#, "");
    // nothing shown: declined, errored, a side chat's, no answer, another result
    let declined = ans(ok, r#""User rejected tool use""#, "");
    let errored = ans(
        r#"{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"no"}"#,
        r#"{"answers":{"A?":"x"}}"#,
        "",
    );
    let side = ans(ok, r#"{"answers":{"A?":"x"}}"#, r#","isSidechain":true"#);
    let empty = ans(ok, r#"{"answers":{"A?":" "}}"#, "");
    let other = ans(ok, r#"{"stdout":"answers"}"#, "");
    let path = write_transcript(
        &fix,
        "chat.jsonl",
        &[
            PROMPT, WORKING, &two, &loose, &declined, &errored, &side, &empty, &other, DONE,
        ],
    );
    let t = turn_text(&path, 30000, Flavour::Core, zone()).unwrap();
    assert_eq!(
        t.parts,
        vec![
            part("text", "working"),
            part("tool", "Bash ls"),
            part("you", "go on\nplease\nx, y"),
            part("you", "z\ny"),
            part("text", "All done."),
        ]
    );
}

#[test]
fn a_turn_over_max_loses_its_front() {
    let fix = Fix::new("turn-cut", json!({}));
    let path = write_transcript(&fix, "chat.jsonl", &[PROMPT, WORKING, DONE]);
    // working(7) + "Bash ls"(7) + "All done."(9) = 23; 12 keeps the end
    let t = turn_text(&path, 12, Flavour::Core, zone()).unwrap();
    assert_eq!(
        t.parts,
        vec![part("tool", " ls"), part("text", "All done.")]
    );
    assert_eq!(t.cut, 23 - 12);
}

#[test]
fn no_file_no_turn() {
    let fix = Fix::new("turn-none", json!({}));
    let missing = Path::new(&fix.paths.data).join("nope.jsonl");
    assert!(turn_text(&missing, 100, Flavour::Core, zone()).is_none());
    assert!(turn_text(Path::new(""), 100, Flavour::Core, zone()).is_none());
    // an empty file has no tail
    let empty = Path::new(&fix.paths.data).join("empty.jsonl");
    fs::write(&empty, "").unwrap();
    assert!(turn_text(&empty, 100, Flavour::Core, zone()).is_none());
}

// --- a job's turn from its log ---

fn write_job_log(fix: &Fix, id: &str, lines: &[&str]) {
    fs::create_dir_all(fix.paths.log_dir()).unwrap();
    fs::write(
        fix.paths.log_dir().join(format!("{id}.jsonl")),
        lines.join("\n") + "\n",
    )
    .unwrap();
}

const INIT: &str = r#"{"type":"system","subtype":"init","model":"m"}"#;

#[test]
fn a_jobs_turn_is_its_last_run_from_its_own_log() {
    let mut fix = Fix::new("jobturn", json!({}));
    write_job_log(
        &fix,
        "j1",
        &[
            INIT,
            OLD_ANSWER,
            INIT,
            WORKING,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"  "}]}}"#,
            DONE,
        ],
    );
    let job = json!({"id": "j1", "endedAt": "2026-10-15T11:58:00Z"});
    let t = fix.run(|cx, _| job_turn_text(cx, &job, 30000)).unwrap();
    assert_eq!(
        t.parts,
        vec![
            part("text", "working"),
            part("tool", "Bash ls"),
            part("text", "All done."),
        ]
    );
    // the job's own end time, not the log's
    assert_eq!(t.at, Some(utc("2026-10-15T11:58:00Z")));
}

#[test]
fn a_job_with_no_end_says_when_its_log_was_written() {
    let mut fix = Fix::new("jobturn-at", json!({}));
    write_job_log(&fix, "j1", &[INIT, DONE]);
    let job = json!({"id": "j1"});
    let t = fix.run(|cx, _| job_turn_text(cx, &job, 30000)).unwrap();
    assert!(t.at.is_some());
}

#[test]
fn a_claude_job_with_no_log_falls_back_on_its_transcript() {
    let mut fix = Fix::new("jobturn-fall", json!({}));
    let path = write_transcript(&fix, "chat.jsonl", &[PROMPT, DONE]);
    let job = json!({"id": "j9", "provider": "Claude", "path": path.to_str().unwrap()});
    let t = fix.run(|cx, _| job_turn_text(cx, &job, 30000)).unwrap();
    assert_eq!(t.parts, vec![part("text", "All done.")]);
    // a Claude file read as another provider's shows nothing
    let job = json!({"id": "j9", "provider": "codex", "path": path.to_str().unwrap()});
    let t = fix.run(|cx, _| job_turn_text(cx, &job, 30000)).unwrap();
    assert!(t.parts.is_empty());
    // a job with no provider has no transcript to fall back on
    let job = json!({"id": "j9", "path": path.to_str().unwrap()});
    assert!(fix.run(|cx, _| job_turn_text(cx, &job, 30000)).is_none());
}

// --- Codex and Antigravity ---

#[test]
fn a_copilot_turn_is_what_follows_its_last_prompt() {
    let fix = Fix::new("copilot-turn", json!({}));
    let f = write_transcript(
        &fix,
        "events",
        &[
            r#"{"type":"user.message","data":{"content":"PLAIN hello","transformedContent":"<current_datetime>x</current_datetime>\n\nPLAIN hello"},"timestamp":"2026-12-24T15:31:48.208Z"}"#,
            r#"{"type":"user.message","data":{"content":"RUN it"},"timestamp":"2026-12-24T15:32:25.087Z"}"#,
            r#"{"type":"tool.execution_start","data":{"toolName":"powershell","arguments":{"command":"New-Item -ItemType File made-by-tool.txt","description":"make a file"}},"timestamp":"2026-12-24T15:32:25.152Z"}"#,
            r#"{"type":"assistant.message","data":{"content":"stub says RUN"},"timestamp":"2026-12-24T15:32:26.839Z"}"#,
        ],
    );
    let turn = turn_text_of(&f, 4000, "copilotcli", Flavour::Core, zone()).unwrap();
    assert_eq!(
        turn.parts,
        parts_of(&[
            (
                "tool",
                "powershell New-Item -ItemType File made-by-tool.txt"
            ),
            ("text", "stub says RUN"),
        ])
    );
}

/// The Codex rollout of the PowerShell contract, 21 lines, each stamped
/// 2026-12-20T10:00:NN.000Z with NN its index + 1.
fn codex_rollout() -> Vec<String> {
    let msg = |role: &str, kind: &str, texts: &[&str]| {
        let c: Vec<Value> = texts
            .iter()
            .map(|t| json!({"type": kind, "text": t}))
            .collect();
        json!({"type": "message", "role": role, "content": c})
    };
    let payloads: Vec<(&str, Value)> = vec![
        ("session_meta", json!({"id": "x"})),
        (
            "response_item",
            msg(
                "user",
                "input_text",
                &["<environment_context>cwd C:\\p</environment_context>"],
            ),
        ),
        (
            "response_item",
            msg("user", "input_text", &["first codex question 한글"]),
        ),
        ("response_item", json!({"type": "reasoning", "summary": []})),
        (
            "response_item",
            msg("assistant", "output_text", &["Looking around."]),
        ),
        (
            "response_item",
            json!({"type": "custom_tool_call", "name": "exec", "input": "ls -la\nsecond line"}),
        ),
        (
            "response_item",
            json!({"type": "custom_tool_call_output", "output": "x"}),
        ),
        ("event_msg", json!({"type": "token_count"})),
        (
            "response_item",
            msg("assistant", "output_text", &["First answer."]),
        ),
        (
            "response_item",
            msg("user", "input_text", &["last codex question"]),
        ),
        ("response_item", msg("developer", "input_text", &["rules"])),
        (
            "response_item",
            msg("assistant", "output_text", &["Checking one more thing."]),
        ),
        (
            "response_item",
            json!({"type": "custom_tool_call", "name": "exec", "input": "pwd"}),
        ),
        (
            "response_item",
            json!({"type": "function_call", "name": "shell", "arguments": "{\"command\":\"git status\\nmore\"}"}),
        ),
        (
            "response_item",
            json!({"type": "function_call", "name": "exec_command", "arguments": "{\"cmd\":\"dir\"}"}),
        ),
        (
            "response_item",
            json!({"type": "function_call", "name": "update_plan", "arguments": "{\"plan\":[]}"}),
        ),
        (
            "response_item",
            json!({"type": "local_shell_call", "action": {"command": ["bash", "-lc", "echo hi"]}}),
        ),
        (
            "response_item",
            json!({"type": "web_search_call", "action": {"query": "how to x"}}),
        ),
        (
            "response_item",
            json!({"type": "function_call_output", "output": "x"}),
        ),
        (
            "response_item",
            msg("assistant", "output_text", &["Done.", "All good."]),
        ),
        ("event_msg", json!({"type": "agent_message"})),
    ];
    payloads
        .into_iter()
        .enumerate()
        .map(|(i, (kind, payload))| {
            json!({"timestamp": format!("2026-12-20T10:00:{:02}.000Z", i + 1), "type": kind, "payload": payload})
                .to_string()
        })
        .collect()
}

/// The Antigravity transcript of the contract, 10 steps, created_at
/// 2026-12-21T09:00:NNZ with NN the index + 1, step_index out of order.
fn agy_transcript() -> Vec<String> {
    let steps: Vec<Value> = vec![
        json!({"type": "SYSTEM_MESSAGE", "content": "boot"}),
        json!({"type": "USER_INPUT", "content": "<USER_REQUEST>\nfirst agy question 한글\n</USER_REQUEST>\n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"}),
        json!({"type": "PLANNER_RESPONSE", "content": "Looking at it.", "thinking": "hmm",
               "tool_calls": [{"name": "run_command", "args": {"CommandLine": "\"ls -la\\nsecond\""}}]}),
        json!({"type": "GENERIC", "content": "result"}),
        json!({"type": "PLANNER_RESPONSE", "content": "First answer."}),
        json!({"type": "USER_INPUT", "content": "<USER_REQUEST>\nlast agy question\n</USER_REQUEST>"}),
        json!({"type": "PLANNER_RESPONSE", "content": "Checking.", "tool_calls": [
            {"name": "view_file", "args": {"AbsolutePath": "\"C:\\\\x\\\\a.txt\"", "StartLine": "1"}},
            {"name": "wait_ms", "args": {"n": 5}},
            {"name": "noop", "args": {}}]}),
        json!({"type": "GENERIC", "status": "ERROR", "error": "boom"}),
        json!({"type": "PLANNER_RESPONSE", "status": "CANCELED", "thinking": "only"}),
        json!({"type": "PLANNER_RESPONSE", "content": "The long answer, cut.", "truncated_fields": ["content"]}),
    ];
    steps
        .into_iter()
        .enumerate()
        .map(|(i, mut s)| {
            let o = s.as_object_mut().unwrap();
            o.insert("step_index".into(), json!(40 - i * 3));
            o.insert(
                "created_at".into(),
                json!(format!("2026-12-21T09:00:{:02}Z", i + 1)),
            );
            s.to_string()
        })
        .collect()
}

fn lines_of(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

fn parts_of(rows: &[(&str, &str)]) -> Vec<Part> {
    rows.iter().map(|(t, s)| part(t, s)).collect()
}

#[test]
fn a_codex_turn_is_what_follows_its_last_typed_prompt() {
    let fix = Fix::new("turn-codex", json!({}));
    let rollout = codex_rollout();
    let path = write_transcript(&fix, "rollout.jsonl", &lines_of(&rollout));
    let want = parts_of(&[
        ("text", "Checking one more thing."),
        ("tool", "exec pwd"),
        ("tool", "shell git status"),
        ("tool", "exec_command dir"),
        ("tool", "update_plan"),
        ("tool", "local_shell bash -lc echo hi"),
        ("tool", "web_search how to x"),
        ("text", "Done.\n\nAll good."),
    ]);
    // the provider's case does not matter
    for who in ["Codex", "codex", "CODEX"] {
        let t = turn_text_of(&path, 30000, who, Flavour::Core, zone()).unwrap();
        assert_eq!(t.parts, want);
        assert_eq!(t.cut, 0);
        // the last line that had parts, line 19
        assert_eq!(t.at, Some(utc("2026-12-20T10:00:20Z")));
    }
    // over max the front goes and the last part stays whole
    let t = turn_text_of(&path, 30, "Codex", Flavour::Core, zone()).unwrap();
    assert!(t.cut > 0);
    assert_eq!(t.parts.iter().map(|p| units(&p.s)).sum::<i64>(), 30);
    assert_eq!(t.parts.last().unwrap(), &part("text", "Done.\n\nAll good."));
}

#[test]
fn an_antigravity_turn_is_what_follows_its_last_typed_prompt() {
    let fix = Fix::new("turn-agy", json!({}));
    let transcript = agy_transcript();
    let path = write_transcript(&fix, "transcript.jsonl", &lines_of(&transcript));
    for who in ["Antigravity", "antigravity"] {
        let t = turn_text_of(&path, 30000, who, Flavour::Core, zone()).unwrap();
        assert_eq!(
            t.parts,
            parts_of(&[
                ("text", "Checking."),
                ("tool", "view_file C:\\x\\a.txt"),
                ("tool", "wait_ms 5"),
                ("tool", "noop"),
                ("text", "The long answer, cut."),
            ])
        );
        assert_eq!(t.cut, 0);
        assert_eq!(t.at, Some(utc("2026-12-21T09:00:10Z")));
    }
}

#[test]
fn a_file_read_as_another_providers_shows_nothing() {
    let fix = Fix::new("turn-wrong", json!({}));
    let path = write_transcript(&fix, "chat.jsonl", &[PROMPT, DONE]);
    for who in ["codex", "antigravity", "agy", "nobody"] {
        let t = turn_text_of(&path, 30000, who, Flavour::Core, zone()).unwrap();
        assert!(t.parts.is_empty());
    }
    // and a Codex rollout read as Claude's is no prompt and no parts either
    let rollout = codex_rollout();
    let path = write_transcript(&fix, "rollout.jsonl", &lines_of(&rollout));
    let t = turn_text_of(&path, 30000, "claude", Flavour::Core, zone()).unwrap();
    assert!(t.parts.is_empty());
}

#[test]
fn a_provider_in_any_case_reads_as_the_default_does_for_claude() {
    let fix = Fix::new("turn-claude-case", json!({}));
    let path = write_transcript(&fix, "chat.jsonl", &[OLD_ANSWER, PROMPT, WORKING, DONE]);
    let plain = turn_text(&path, 30000, Flavour::Core, zone());
    for who in ["Claude", "CLAUDE"] {
        assert_eq!(
            turn_text_of(&path, 30000, who, Flavour::Core, zone()),
            plain
        );
    }
}

#[test]
fn a_harness_message_is_no_codex_prompt_and_the_ide_block_is_taken_off() {
    let user = |text: &str| {
        json!({"timestamp": "2026-12-20T10:00:01.000Z", "type": "response_item",
               "payload": {"type": "message", "role": "user",
                           "content": [{"type": "input_text", "text": text}]}})
        .to_string()
    };
    let you = |text: &str| {
        let t = codex_talk(&user(text), Flavour::Core, zone());
        t.prompt.then(|| t.parts[0].s.clone())
    };
    assert_eq!(you("  two\n\n words  "), Some("two words".into()));
    assert_eq!(you("<environment_context>x</environment_context>"), None);
    assert_eq!(you("# AGENTS.md instructions for C:\\p"), None);
    assert_eq!(
        you("# Context from my IDE setup:\n## My request for Codex:\nfix it"),
        Some("fix it".into())
    );
    assert_eq!(you("   "), None);
}

#[test]
fn a_job_with_no_log_answers_from_its_codex_or_antigravity_transcript() {
    let mut fix = Fix::new("jobturn-other", json!({}));
    let rollout = codex_rollout();
    let cx_path = write_transcript(&fix, "rollout.jsonl", &lines_of(&rollout));
    let transcript = agy_transcript();
    let agy_path = write_transcript(&fix, "transcript.jsonl", &lines_of(&transcript));
    let job = json!({"id": "j7", "provider": "Codex", "path": cx_path.to_str().unwrap()});
    let t = fix.run(|cx, _| job_turn_text(cx, &job, 30000)).unwrap();
    assert_eq!(t.parts.len(), 8);
    assert_eq!(t.parts[0], part("text", "Checking one more thing."));
    let job = json!({"id": "j7", "provider": "antigravity", "path": agy_path.to_str().unwrap()});
    let t = fix.run(|cx, _| job_turn_text(cx, &job, 30000)).unwrap();
    assert_eq!(t.parts.len(), 5);
    assert_eq!(t.parts[0], part("text", "Checking."));
}

#[test]
fn a_log_with_only_an_init_is_no_turn() {
    let mut fix = Fix::new("jobturn-init", json!({}));
    write_job_log(&fix, "j1", &[INIT]);
    let job = json!({"id": "j1"});
    assert!(fix.run(|cx, _| job_turn_text(cx, &job, 30000)).is_none());
}

// --- one down message ---

fn header<'a>(c: &'a Call, name: &str) -> Option<&'a str> {
    c.headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

#[test]
fn a_short_answer_goes_inline_as_a_post() {
    let mut fix = Fix::new("inline", json!({}));
    let body = body_with(&[part("text", "All done.")]);
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert!(r.ok && !r.attached && r.error.is_none() && r.cut == 0);
    let calls = fix.calls();
    assert_eq!(calls.len(), 1);
    let c = &calls[0];
    assert_eq!(c.method, Method::Post);
    assert_eq!(r.bytes, c.body.len());
    assert!(c.body.starts_with(&format!("chatq3d.{DID}.")));
    // the topic is the key's, on the config's server
    let topic = down_topic(&fix.master()).unwrap();
    assert_eq!(c.url, format!("{}/{topic}", fix.rc.server));
    // the headers in the order the PowerShell writes them
    let names: Vec<&str> = c.headers.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(names, ["X-Title", "X-Firebase", "X-Cache", "X-Priority"]);
    assert_eq!(header(c, "X-Title"), Some(DID));
    assert_eq!(header(c, "X-Firebase"), Some("no"));
    assert_eq!(header(c, "X-Cache"), Some("yes"));
    assert_eq!(header(c, "X-Priority"), Some("1"));
    assert_eq!(c.content_type.as_deref(), Some("text/plain"));
    assert_eq!(c.timeout, Duration::from_secs(8));
    assert_eq!(fix.opened(c), body);
}

#[test]
fn a_long_answer_goes_as_one_attachment() {
    let mut fix = Fix::new("attach", json!({}));
    let body = body_with(&[part("text", &noise(4000, 1))]);
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert!(r.ok && r.attached);
    assert_eq!(r.cut, 0);
    let calls = fix.calls();
    assert_eq!(calls.len(), 1);
    let c = &calls[0];
    assert_eq!(c.method, Method::Put);
    assert!(c.body.len() > INLINE && r.bytes == c.body.len());
    let names: Vec<&str> = c.headers.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        names,
        [
            "X-Title",
            "X-Firebase",
            "X-Cache",
            "X-Priority",
            "X-Filename",
            "X-Message"
        ]
    );
    assert_eq!(header(c, "X-Filename"), Some(format!("{DID}.txt").as_str()));
    assert_eq!(header(c, "X-Message"), Some("chatq"));
    assert_eq!(fix.opened(c), body);
}

#[test]
fn a_refused_attachment_is_cut_to_go_inline() {
    let mut fix = Fix::new("cutinline", json!({}));
    fix.tr
        .refuse
        .borrow_mut()
        .push((Method::Put, "HTTP 413".into()));
    let text = noise(20000, 2);
    let body = body_with(&[part("text", &text)]);
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert!(r.ok && !r.attached, "{r:?}");
    let calls = fix.calls();
    assert_eq!(
        calls.iter().map(|c| c.method).collect::<Vec<_>>(),
        [Method::Put, Method::Post]
    );
    let post = &calls[1];
    assert!(post.body.len() <= INLINE);
    let sent = fix.opened(post);
    // the end stayed, and the cut says how much went
    let kept = sent["parts"][0]["s"].as_str().unwrap();
    assert!(text.ends_with(kept));
    assert_eq!(
        sent["cut"].as_i64().unwrap(),
        (text.len() - kept.len()) as i64
    );
    assert_eq!(r.cut, sent["cut"].as_i64().unwrap());
    // the refusal is logged once, in the words of the PowerShell
    assert_eq!(
        fix.replies_log(),
        [format!(
            "down: an attachment for {DID} was refused (HTTP 413) - cut to go inline"
        )]
    );
    assert_eq!(
        fix.logged.borrow().as_slice(),
        [format!(
            "phone: down: an attachment for {DID} was refused (HTTP 413) - cut to go inline"
        )]
    );
}

#[test]
fn a_cut_adds_to_the_cut_already_there() {
    let mut fix = Fix::new("cutadd", json!({}));
    fix.tr.refuse.borrow_mut().push((Method::Put, "no".into()));
    let mut body = body_with(&[part("text", &noise(20000, 3))]);
    body["cut"] = 100.into();
    fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    let sent = fix.opened(&fix.calls()[1]);
    let kept = sent["parts"][0]["s"].as_str().unwrap().len() as i64;
    assert_eq!(sent["cut"].as_i64().unwrap(), 100 + 20000 - kept);
}

#[test]
fn a_board_too_long_loses_rows_by_halves_and_says_how_many() {
    let mut fix = Fix::new("rows", json!({}));
    fix.tr.refuse.borrow_mut().push((Method::Put, "no".into()));
    let rows: Vec<Value> = (0..40).map(|i| json!({"t": noise(200, i)})).collect();
    let body = json!({"v": 3, "kind": "board", "ref": DID, "recent": rows, "queue": [{"t": "q"}]});
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert!(r.ok, "{r:?}");
    let sent = fix.opened(fix.calls().last().unwrap());
    let left = sent["recent"].as_array().unwrap().len();
    assert!(left < 40 && left > 0);
    // "more" counts what went, and what stayed are the first rows
    assert_eq!(sent["more"].as_i64().unwrap(), (40 - left) as i64);
    assert_eq!(sent["recent"][0], body["recent"][0]);
    assert_eq!(sent["queue"], body["queue"]);
    // "more" is added last, after the keys that were there
    let keys: Vec<&str> = sent
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["v", "kind", "ref", "recent", "queue", "more"]);
}

#[test]
fn a_body_with_no_parts_and_no_rows_to_halve_is_too_long() {
    let mut fix = Fix::new("toolong", json!({}));
    fix.tr.refuse.borrow_mut().push((Method::Put, "no".into()));
    let body = json!({"v": 3, "kind": "x", "ref": DID, "title": noise(6000, 4)});
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert!(!r.ok);
    assert!(
        r.error
            .as_deref()
            .unwrap()
            .ends_with("characters sealed, too long to go inline")
    );
    // the PUT was the only request: nothing went inline
    assert_eq!(fix.calls().len(), 1);
}

#[test]
fn a_cut_that_stops_shrinking_ends_in_the_error_not_a_loop() {
    // PowerShell's [int]($max * 0.75) of 2 is 2 (half to even): it would
    // never leave this loop
    let mut fix = Fix::new("noshrink", json!({}));
    fix.tr.refuse.borrow_mut().push((Method::Put, "no".into()));
    let body = json!({
        "v": 3, "ref": DID, "title": noise(6000, 5), "cut": 0,
        "parts": [{"t": "text", "s": "ab"}],
    });
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert!(!r.ok);
    assert!(
        r.error
            .as_deref()
            .unwrap()
            .contains("too long to go inline")
    );
    assert_eq!(fix.calls().len(), 1);
}

#[test]
fn no_phone_paired_sends_nothing() {
    let mut fix = Fix::new("nophone", json!({}));
    fix.rc.master = None;
    let r = fix.run(|cx, e| send_down(cx, e, DID, body_with(&[part("text", "x")]), None));
    assert!(!r.ok);
    assert_eq!(r.error.as_deref(), Some("no phone paired"));
    assert!(fix.calls().is_empty());
    // nothing to log either: it is not a failure of the send
    assert!(fix.replies_log().is_empty());
}

#[test]
fn a_refused_post_is_the_errors_and_logged_once_per_ten_minutes() {
    let mut fix = Fix::new("posterr", json!({}));
    fix.tr
        .refuse
        .borrow_mut()
        .push((Method::Post, "The operation has timed out".into()));
    let body = body_with(&[part("text", "x")]);
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert!(!r.ok && r.bytes == 0);
    assert_eq!(r.error.as_deref(), Some("The operation has timed out"));
    assert_eq!(
        fix.replies_log(),
        [format!(
            "down: {DID} not sent - The operation has timed out"
        )]
    );
    // nine minutes on: not logged again
    fix.now += TimeDelta::minutes(9);
    fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert_eq!(fix.replies_log().len(), 1);
    // eleven: again
    fix.now += TimeDelta::minutes(2);
    fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert_eq!(fix.replies_log().len(), 2);
}

#[test]
fn a_failure_with_no_words_is_no_failure() {
    // `if ($err)`: an empty message counts as sent
    let mut fix = Fix::new("emptyerr", json!({}));
    fix.tr
        .refuse
        .borrow_mut()
        .push((Method::Post, String::new()));
    let r = fix.run(|cx, e| send_down(cx, e, DID, body_with(&[part("text", "x")]), None));
    assert!(r.ok);
}

#[test]
fn a_bad_message_id_is_the_seals_throw_and_never_reaches_the_net() {
    let mut fix = Fix::new("badid", json!({}));
    let r = fix.run(|cx, e| send_down(cx, e, "Not-An-Id", body_with(&[part("text", "x")]), None));
    assert!(!r.ok);
    assert_eq!(r.error.as_deref(), Some("a message id is 10 of [a-z2-7]"));
    assert!(fix.calls().is_empty());
    assert_eq!(
        fix.replies_log(),
        ["down: Not-An-Id not sent - a message id is 10 of [a-z2-7]"]
    );
}

// --- the day's count ---

fn counts(fix: &Fix) -> (i64, i64) {
    let d = &fix.saved()["down"];
    (d["full"].as_i64().unwrap(), d["other"].as_i64().unwrap())
}

#[test]
fn whole_answers_stop_at_the_cap_and_the_others_fifty_more() {
    let mut fix = Fix::new("count", json!({"downPerDay": 2}));
    assert!(fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
    assert!(fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
    assert!(!fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
    assert_eq!(counts(&fix), (2, 0));
    // the others: 52 less the 2 whole answers
    for _ in 0..50 {
        assert!(fix.run(|cx, _| add_down_count(cx, DownKind::Other)));
    }
    assert!(!fix.run(|cx, _| add_down_count(cx, DownKind::Other)));
    assert_eq!(counts(&fix), (2, 50));
    assert_eq!(fix.saved()["down"]["day"], "2026-10-15");
}

#[test]
fn the_day_is_the_local_date_and_a_new_one_starts_the_count_over() {
    let mut fix = Fix::new("day", json!({"downPerDay": 1}));
    // 15:30 UTC is 00:30 the next day in +9
    fix.now = utc("2026-10-15T15:30:00Z");
    assert!(fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
    assert_eq!(fix.saved()["down"]["day"], "2026-10-16");
    assert!(!fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
    fix.now = utc("2026-10-16T15:30:00Z");
    assert!(fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
    assert_eq!(counts(&fix), (1, 0));
}

#[test]
fn a_cap_that_is_not_above_zero_is_150() {
    let mut fix = Fix::new("cap", json!({}));
    for _ in 0..150 {
        assert!(fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
    }
    assert!(!fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
}

#[test]
fn a_registry_that_cannot_be_saved_counts_as_none_left() {
    let mut fix = Fix::new("countfail", json!({}));
    fs::write(fix.paths.replies(), "{ not json").unwrap();
    assert!(!fix.run(|cx, _| add_down_count(cx, DownKind::Full)));
}

// --- the whole answer ---

fn chat(fix: &Fix) -> Value {
    let path = write_transcript(fix, "chat.jsonl", &[PROMPT, WORKING, DONE]);
    json!({"sessionId": "s1", "title": "fix the build", "path": path.to_str().unwrap()})
}

#[test]
fn a_whole_answer_goes_with_what_the_page_needs() {
    let mut fix = Fix::new("text", json!({}));
    let job = chat(&fix);
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false));
    assert_eq!(
        r,
        ReplyText {
            sent: true,
            why: None
        }
    );
    let calls = fix.calls();
    assert_eq!(calls.len(), 1);
    let sent = fix.opened(&calls[0]);
    let keys: Vec<&str> = sent
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "v", "kind", "ref", "ts", "event", "title", "at", "cut", "parts"
        ]
    );
    assert_eq!(sent["v"], 3);
    assert_eq!(sent["kind"], "reply");
    assert_eq!(sent["ref"], DID);
    assert_eq!(sent["ts"], 1_792_065_600_000_i64);
    assert_eq!(sent["event"], "done");
    assert_eq!(sent["title"], "fix the build");
    assert_eq!(sent["at"], "2026-10-15T11:59:30.0000000Z");
    assert_eq!(sent["cut"], 0);
    assert_eq!(sent["parts"][2], json!({"t": "text", "s": "All done."}));
    // counted once, and noted as sent inline
    assert_eq!(counts(&fix), (1, 0));
    let note = &fix.saved()["downSent"][DID];
    assert_eq!(note["attached"], false);
}

#[test]
fn a_chat_run_by_hand_in_codex_or_antigravity_answers_whole_too() {
    let mut fix = Fix::new("text-other", json!({}));
    let rollout = codex_rollout();
    let path = write_transcript(&fix, "rollout.jsonl", &lines_of(&rollout));
    let job = json!({"sessionId": "s1", "title": "t", "provider": "Codex", "path": path.to_str().unwrap()});
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false));
    assert!(r.sent);
    let sent = fix.opened(&fix.calls()[0]);
    assert_eq!(sent["at"], "2026-12-20T10:00:20.0000000Z");
    assert_eq!(
        sent["parts"][0],
        json!({"t": "text", "s": "Checking one more thing."})
    );
    assert_eq!(sent["parts"].as_array().unwrap().len(), 8);
}

#[test]
fn it_says_why_nothing_went() {
    let mut fix = Fix::new("why", json!({}));
    let job = chat(&fix);
    let why = |fix: &mut Fix, event: &str, job: Option<&Value>| {
        let r = fix.run(|cx, e| send_reply_text(cx, e, DID, event, job, false));
        assert!(!r.sent);
        r.why.unwrap()
    };
    assert_eq!(
        why(&mut fix, "started", Some(&job)),
        "a started alert has no answer to send"
    );
    assert_eq!(
        why(&mut fix, "done", None),
        "that alert is not about a chat"
    );
    assert_eq!(
        why(&mut fix, "done", Some(&json!({"title": "no session"}))),
        "that alert is not about a chat"
    );
    // a chat with no transcript yet
    let nothing = json!({"sessionId": "s1", "path": "C:/no/such.jsonl"});
    assert_eq!(
        why(&mut fix, "done", Some(&nothing)),
        "the chat has no answer to send"
    );
    // an alert for a chat with neither a log nor a path
    let bare = json!({"sessionId": "s1"});
    assert_eq!(
        why(&mut fix, "failed", Some(&bare)),
        "the chat has no answer to send"
    );
    assert!(fix.calls().is_empty());
    assert!(!fix.paths.replies().exists());
}

#[test]
fn the_events_with_an_answer_are_matched_without_case() {
    let mut fix = Fix::new("events", json!({}));
    let job = chat(&fix);
    for e in ["Done", "NEEDS INPUT", "Failed", "Limited"] {
        let r = fix.run(|cx, err| send_reply_text(cx, err, DID, e, Some(&job), false));
        assert!(r.sent, "{e}");
    }
}

#[test]
fn replies_off_or_whole_answers_off_each_have_their_words() {
    let mut fix = Fix::new("off", json!({}));
    let job = chat(&fix);
    fix.rc.links = false;
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false));
    assert_eq!(r.why.as_deref(), Some("replies are off on the PC"));
    fix.rc.links = true;
    fix.rc.full = false;
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false));
    assert_eq!(
        r.why.as_deref(),
        Some("whole answers are off on the PC - chatnotify -FullText on")
    );
    assert!(fix.calls().is_empty());
}

#[test]
fn a_question_goes_alone_when_whole_answers_are_off() {
    // D9: the Env reads the question; this one is handed its answer
    let mut fix = Fix::new("ask", json!({}));
    let job = chat(&fix);
    fix.rc.full = false;
    let q = json!({"q": "Which one?", "options": ["a", "b"]});
    *fix.ask.borrow_mut() = Some(q.clone());
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "needs input", Some(&job), false));
    assert!(r.sent, "{r:?}");
    let sent = fix.opened(&fix.calls()[0]);
    assert_eq!(sent["parts"], json!([]));
    assert_eq!(sent["ask"], q);
    assert_eq!(sent["cut"], 0);
    assert_eq!(sent["at"], Value::Null);
    // counted with the boards, not the whole answers
    assert_eq!(counts(&fix), (0, 1));
}

#[test]
fn a_question_goes_along_with_the_answer() {
    let mut fix = Fix::new("askfull", json!({}));
    let job = chat(&fix);
    let q = json!({"q": "Which one?"});
    *fix.ask.borrow_mut() = Some(q.clone());
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "needs input", Some(&job), false));
    assert!(r.sent);
    let sent = fix.opened(&fix.calls()[0]);
    assert_eq!(sent["ask"], q);
    assert_eq!(sent["parts"].as_array().unwrap().len(), 3);
    assert_eq!(counts(&fix), (1, 0));
    // ask is the last key
    assert_eq!(sent.as_object().unwrap().keys().next_back().unwrap(), "ask");
}

#[test]
fn only_a_chat_run_by_hand_can_ask() {
    // a job chatq ran (it has an id) cannot, whatever the view says
    let mut fix = Fix::new("noask", json!({}));
    let path = write_transcript(&fix, "chat.jsonl", &[PROMPT, DONE]);
    write_job_log(&fix, "j1", &[INIT, DONE]);
    let job = json!({"id": "j1", "sessionId": "s1", "path": path.to_str().unwrap()});
    *fix.ask.borrow_mut() = Some(json!({"q": "?"}));
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "needs input", Some(&job), false));
    assert!(r.sent);
    assert!(fix.opened(&fix.calls()[0]).get("ask").is_none());
    // nor is a question asked of any other event
    let mut fix = Fix::new("noask2", json!({}));
    let job = chat(&fix);
    *fix.ask.borrow_mut() = Some(json!({"q": "?"}));
    fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false));
    assert!(fix.opened(&fix.calls()[0]).get("ask").is_none());
}

#[test]
fn a_job_chatq_ran_answers_from_its_own_log() {
    let mut fix = Fix::new("joblog", json!({}));
    write_job_log(&fix, "j1", &[INIT, DONE]);
    let job =
        json!({"id": "j1", "sessionId": "s1", "title": "T", "endedAt": "2026-10-15T11:58:00Z"});
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false));
    assert!(r.sent);
    let sent = fix.opened(&fix.calls()[0]);
    assert_eq!(sent["parts"], json!([{"t": "text", "s": "All done."}]));
    assert_eq!(sent["at"], "2026-10-15T11:58:00.0000000Z");
}

#[test]
fn a_send_the_server_refuses_is_not_noted_as_sent() {
    let mut fix = Fix::new("refused", json!({}));
    fix.tr
        .refuse
        .borrow_mut()
        .push((Method::Post, "HTTP 500".into()));
    let job = chat(&fix);
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false));
    assert_eq!(
        r,
        ReplyText {
            sent: false,
            why: Some("ntfy.sh did not take it".into())
        }
    );
    // it was counted before it went, and is not noted after
    assert_eq!(counts(&fix), (1, 0));
    assert!(
        fix.saved()
            .get("downSent")
            .is_none_or(|d| d.as_object().is_none_or(|o| o.is_empty()))
    );
}

#[test]
fn an_exhausted_day_says_so_on_the_phone_and_in_the_log() {
    let mut fix = Fix::new("daycap", json!({"downPerDay": 1}));
    let job = chat(&fix);
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, "aaaaaaaaaa", "done", Some(&job), false))
            .sent
    );
    let r = fix.run(|cx, e| send_reply_text(cx, e, "bbbbbbbbbb", "done", Some(&job), false));
    assert_eq!(
        r.why.as_deref(),
        Some("today's 1 whole answers are used (ntfy.sh's free limit)")
    );
    assert_eq!(
        fix.replies_log(),
        ["whole answer for bbbbbbbbbb not sent - the day's 1 are used (reply.downPerDay)"]
    );
    assert_eq!(fix.calls().len(), 1);
}

#[test]
fn an_alert_already_answered_is_not_counted_again() {
    let mut fix = Fix::new("recount", json!({"downPerDay": 1}));
    let job = chat(&fix);
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false))
            .sent
    );
    // the same alert, not asked for: sent again, and not counted
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false))
            .sent
    );
    assert_eq!(counts(&fix), (1, 0));
    assert_eq!(fix.calls().len(), 2);
}

#[test]
fn asked_again_an_inline_answer_is_left_for_three_hours() {
    let mut fix = Fix::new("again", json!({}));
    let job = chat(&fix);
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false))
            .sent
    );
    fix.now += TimeDelta::minutes(30);
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), true));
    // 12:00 UTC is 21:00 where the case runs
    assert_eq!(
        r.why.as_deref(),
        Some("it went at 21:00 and ntfy.sh still has it - reload the page")
    );
    assert!(!r.sent);
    assert_eq!(fix.calls().len(), 1);
    assert_eq!(
        fix.replies_log(),
        [format!(
            "read {DID} - the answer went inline at 21:00 and is still there - not sent again"
        )]
    );
    // three hours on, it goes again
    fix.now += TimeDelta::hours(3);
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), true))
            .sent
    );
    assert_eq!(fix.calls().len(), 2);
}

#[test]
fn asked_again_an_attachment_goes_again_at_once() {
    // ntfy.sh keeps an attachment 3 hours where it keeps an inline message 12
    let mut fix = Fix::new("again-attach", json!({}));
    let path = write_transcript(
        &fix,
        "chat.jsonl",
        &[
            PROMPT,
            &json!({"type":"assistant","message":{"model":"m","content":[{"type":"text","text":noise(4000, 6)}]}}).to_string(),
        ],
    );
    let job = json!({"sessionId": "s1", "title": "t", "path": path.to_str().unwrap()});
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false))
            .sent
    );
    assert_eq!(fix.saved()["downSent"][DID]["attached"], true);
    fix.now += TimeDelta::minutes(30);
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), true))
            .sent
    );
    assert_eq!(
        fix.calls().iter().map(|c| c.method).collect::<Vec<_>>(),
        [Method::Put, Method::Put]
    );
}

// --- reply.full ---

fn registered() -> Registered {
    Registered {
        aid: DID.into(),
        link: "stale".into(),
        usage_kind: Some("soon".into()),
        card: "CARD".into(),
        status: Some("5h 90%".into()),
    }
}

#[test]
fn the_link_is_made_again_with_f_and_the_time_once_the_answer_went() {
    let mut fix = Fix::new("update", json!({}));
    let job = chat(&fix);
    let mut reg = registered();
    fix.run(|cx, e| update_full(cx, e, &mut reg, "done", Some(&job)));
    let parts = LinkParts {
        usage_kind: Some("soon"),
        card: "CARD",
        full: true,
        at: fix.now.timestamp(),
        status: Some("5h 90%"),
    };
    assert_eq!(
        reg.link,
        link(&fix.rc, DID, "done", Some(&job), &parts, Flavour::Core)
    );
    assert!(reg.link.contains("&f=1&o=1792065600"));
    assert!(reg.link.contains("&w=1") && reg.link.contains("&r=CARD") && reg.link.contains("&s="));
}

#[test]
fn a_link_for_an_answer_that_did_not_go_has_no_f() {
    let mut fix = Fix::new("update-no", json!({}));
    let job = json!({"sessionId": "s1", "path": "C:/no/such.jsonl"});
    let mut reg = registered();
    fix.run(|cx, e| update_full(cx, e, &mut reg, "done", Some(&job)));
    assert!(!reg.link.contains("f=1") && !reg.link.contains("&o="));
    assert!(
        reg.link
            .starts_with(&format!("{}#v=2&a={DID}", fix.rc.page))
    );
}

#[test]
fn an_alert_with_no_id_is_left_alone() {
    let mut fix = Fix::new("update-id", json!({}));
    let job = chat(&fix);
    let mut reg = registered();
    reg.aid = String::new();
    fix.run(|cx, e| update_full(cx, e, &mut reg, "done", Some(&job)));
    assert_eq!(reg.link, "stale");
    assert!(fix.calls().is_empty());
}

// --- a relay that keeps what goes to the phone (reply.relay) ---

const RELAY: &str = "https://relay.example.workers.dev";

fn relay_fix(name: &str, more: Value) -> Fix {
    let mut rp = more;
    rp["relay"] = RELAY.into();
    Fix::new(name, rp)
}

#[test]
fn a_relay_keeps_a_message_whole_and_nothing_is_counted() {
    let mut fix = relay_fix("relay-keeps", json!({}));
    let mut body = body_with(&[part("text", &noise(20000, 7))]);
    body["left"] = 7.into();
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), Some(DownKind::Full)));
    assert!(
        r.ok && r.kept && !r.spent && !r.attached && r.cut == 0,
        "{r:?}"
    );
    let calls = fix.calls();
    assert_eq!(calls.len(), 1);
    let topic = down_topic(&fix.master()).unwrap();
    assert_eq!(calls[0].method, Method::Post);
    assert_eq!(calls[0].url, format!("{RELAY}/{topic}/keep?title={DID}"));
    assert!(calls[0].headers.is_empty());
    assert_eq!(r.bytes, calls[0].body.len());
    // "left" counts ntfy.sh's day, which a kept one does not spend
    body.as_object_mut().unwrap().remove("left");
    assert_eq!(fix.opened(&calls[0]), body);
    assert!(!fix.paths.replies().exists());
}

#[test]
fn a_relay_that_will_not_keep_falls_back_only_when_asked() {
    let mut fix = relay_fix("relay-out", json!({"downPerDay": 1}));
    *fix.tr.relay_out.borrow_mut() = Some("HTTP 404".into());
    let mut body = body_with(&[part("text", "x")]);
    body["left"] = 7.into();
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), None));
    assert!(!r.ok && !r.kept && !r.spent, "{r:?}");
    assert_eq!(r.error.as_deref(), Some("HTTP 404"));
    assert_eq!(fix.calls().len(), 1);
    assert_eq!(
        fix.replies_log(),
        [format!("down: the relay did not keep {DID} - HTTP 404")]
    );
    assert!(!fix.paths.replies().exists());

    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), Some(DownKind::Full)));
    assert!(r.ok && !r.kept, "{r:?}");
    assert_eq!(counts(&fix), (1, 0));
    let last = fix.calls().pop().unwrap();
    let topic = down_topic(&fix.master()).unwrap();
    assert_eq!(last.url, format!("{}/{topic}", fix.rc.server));
    // ntfy.sh's day is what it spends, so it says what is left of it
    assert_eq!(fix.opened(&last), body);

    let before = fix.calls().len();
    let r = fix.run(|cx, e| send_down(cx, e, DID, body.clone(), Some(DownKind::Full)));
    assert!(!r.ok && r.spent, "{r:?}");
    assert_eq!(r.error.as_deref(), Some("the day's budget is used"));
    // the relay was tried, ntfy.sh was not
    assert_eq!(fix.calls().len(), before + 1);
}

#[test]
fn an_answer_the_relay_will_not_keep_goes_to_ntfy_only_when_asked_for() {
    let mut fix = relay_fix("relay-text", json!({"downPerDay": 1}));
    let job = chat(&fix);
    *fix.tr.relay_out.borrow_mut() = Some("HTTP 503".into());
    let r = fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), false));
    assert_eq!(
        r,
        ReplyText {
            sent: false,
            why: Some("the relay did not take it".into())
        }
    );
    assert_eq!(fix.calls().len(), 1);
    // neither counted nor noted: nothing was written
    assert!(!fix.paths.replies().exists());

    // the page asks by read
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, DID, "done", Some(&job), true))
            .sent
    );
    assert_eq!(counts(&fix), (1, 0));
    assert_eq!(fix.saved()["downSent"][DID]["attached"], false);
    // another alert's, with the day used: today's words
    let r = fix.run(|cx, e| send_reply_text(cx, e, "bbbbbbbbbb", "done", Some(&job), true));
    assert_eq!(
        r.why.as_deref(),
        Some("today's 1 whole answers are used (ntfy.sh's free limit)")
    );
}

#[test]
fn an_answer_the_relay_keeps_is_noted_as_an_attachment_is() {
    let mut fix = relay_fix("relay-kept-text", json!({"downPerDay": 1}));
    let job = chat(&fix);
    for aid in ["aaaaaaaaaa", "bbbbbbbbbb"] {
        assert!(
            fix.run(|cx, e| send_reply_text(cx, e, aid, "done", Some(&job), false))
                .sent
        );
        assert_eq!(fix.saved()["downSent"][aid]["attached"], true);
    }
    // so a read sends it again at once, at no cost
    fix.now += TimeDelta::minutes(30);
    assert!(
        fix.run(|cx, e| send_reply_text(cx, e, "aaaaaaaaaa", "done", Some(&job), true))
            .sent
    );
    assert_eq!(fix.calls().len(), 3);
    assert!(fix.calls().iter().all(|c| c.url.contains("/keep?title=")));
    let saved = fix.saved();
    assert!(saved.get("down").is_none_or(|d| d["full"] != 1), "{saved}");
}

#[test]
fn a_long_runs_turn_is_read_from_its_start() {
    let mut fix = Fix::new("jobturn-big", json!({}));
    let big = format!(
        r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","content":"{}"}}]}}}}"#,
        "x".repeat(1_100_000)
    );
    let reply = "y".repeat(45_000);
    let last = format!(
        r#"{{"type":"assistant","message":{{"model":"m","content":[{{"type":"text","text":"{reply}"}}]}}}}"#
    );
    let mut lines = vec![INIT, WORKING];
    lines.extend(std::iter::repeat_n(big.as_str(), 8));
    lines.push(&last);
    write_job_log(&fix, "j1", &lines);
    let job = json!({"id": "j1"});
    let t = fix.run(|cx, _| job_turn_text(cx, &job, 100_000)).unwrap();
    assert_eq!(
        t.parts,
        vec![
            part("text", "working"),
            part("tool", "Bash ls"),
            part("text", &reply),
        ]
    );
    assert_eq!(t.cut, 0);
}

#[test]
fn a_compact_boundary_shows_only_what_it_says() {
    let say = |line: &str| claude_earlier_parts(line, Flavour::Core, zone());
    assert_eq!(
        say(r#"{"type":"system","subtype":"compact_boundary","content":"Compacted"}"#),
        vec![part("cmp", "Compacted")]
    );
    assert!(say(r#"{"type":"system","subtype":"compact_boundary"}"#).is_empty());
    assert!(
        say(r#"{"type":"system","subtype":"compact_boundary","content":"Compacted","isSidechain":true}"#)
            .is_empty()
    );
}
