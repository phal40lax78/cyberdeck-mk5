//! What chatusage, chatcache and chatchanges print, from fake transcripts
//! on the machine's own clock. How a chat at work reads, and the harder
//! records, are cmd::cache's and cmd::changes' own tests.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chatq_core::live::transcript::slug;
use chrono::{DateTime, Duration, Local, NaiveTime, SecondsFormat, Utc};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Home(PathBuf);

fn stamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Each line with one space between its words, so a column's width is not
/// what is tested.
fn rows(said: &str) -> Vec<String> {
    said.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

fn has(said: &str, line: &str) -> bool {
    rows(said).iter().any(|l| l == line)
}

/// Whether one line of `said` holds each of `parts`.
fn holds(said: &str, parts: &[&str]) -> bool {
    rows(said)
        .iter()
        .any(|l| parts.iter().all(|p| l.contains(p)))
}

impl Home {
    fn new(name: &str) -> Home {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("usage-{name}"));
        let _ = fs::remove_dir_all(&root);
        for d in ["tool/data", "proj", "projOther", "projCold"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        Home(root)
    }

    fn text(&self, rel: &str) -> String {
        self.0.join(rel).to_string_lossy().into_owned()
    }

    /// The command in the folder `dir`: what it said, errors last.
    fn run_in(&self, dir: &str, cmd: &str, args: &Value) -> String {
        let request = json!({
            "v": 1, "cmd": cmd, "args": args, "root": self.text("tool"),
            "cwd": self.text(dir), "claude": self.text("claude"), "ps": "core",
        });
        let out = Command::new(env!("CARGO_BIN_EXE_chatq-cli"))
            .args(["--req", &URL_SAFE_NO_PAD.encode(request.to_string())])
            .env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("USERPROFILE", &self.0)
            .env("HOME", &self.0)
            .env("APPDATA", self.0.join("appdata"))
            .env("LOCALAPPDATA", self.0.join("local"))
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CODEX_HOME", self.0.join("codex"))
            .env("COPILOT_HOME", self.0.join("copilot"))
            .env("GEMINI_CLI_HOME", &self.0)
            .env("CHAT_CODE_USER", self.0.join("code"))
            .env_remove("CHATQ_ANTIGRAVITY")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    }

    fn run(&self, cmd: &str, args: Value) -> String {
        self.run_in("proj", cmd, &args)
    }

    /// A file of the project `dir`'s transcripts, written at `at`.
    fn write(&self, dir: &str, rel: &str, text: &str, at: DateTime<Utc>) {
        let folder = self.0.join("claude").join("projects");
        let path = folder.join(slug(&self.text(dir))).join(rel);
        put(&path, text);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(at.into())
            .unwrap();
    }
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn joined(lines: &[Value], end: &str) -> String {
    lines.iter().map(|l| format!("{l}{end}")).collect()
}

// --------------------------------------------------------------- chatusage

/// A reply's record: `tok` is input, output, cache write and cache read.
fn spent(n: u32, at: DateTime<Utc>, cwd: &str, tok: [u32; 4]) -> Value {
    json!({"type": "assistant", "isSidechain": false, "requestId": format!("req_{n}"),
        "timestamp": stamp(at), "cwd": cwd,
        "message": {"id": format!("msg_{n}"), "model": "claude-opus-5", "role": "assistant",
            "content": [{"type": "text", "text": "x"}],
            "usage": {"input_tokens": tok[0], "output_tokens": tok[1],
                "cache_creation_input_tokens": tok[2], "cache_read_input_tokens": tok[3]}}})
}

#[test]
fn chatusage_prints_a_line_a_day_and_a_total() {
    let t = Home::new("tokens");
    let now = Utc::now();
    let day = Local::now().date_naive();
    let noon = day
        .and_time(NaiveTime::from_hms_opt(12, 0, 0).unwrap())
        .and_local_timezone(Local)
        .unwrap()
        .with_timezone(&Utc);
    let (here, other) = (t.text("proj"), t.text("projOther"));
    let user = json!({"type": "user", "timestamp": stamp(noon), "cwd": here,
        "message": {"role": "user", "content": "\"usage\" of the \"assistant\""}});
    let one = spent(1, noon, &here, [100, 50, 1000, 2000]);
    let mut limit = spent(8, noon, &here, [0; 4]);
    limit["message"]["model"] = "<synthetic>".into();
    let mut lines = vec![user, one.clone(), one];
    lines.push(spent(2, noon + Duration::minutes(5), &here, [10, 5, 0, 0]));
    lines.push(spent(
        3,
        noon - Duration::days(1),
        &here,
        [200, 100, 0, 5000],
    ));
    lines.push(limit);
    // before the window, in a file written now
    lines.push(spent(7, noon - Duration::days(10), &here, [9000; 4]));
    t.write("proj", "chat1.jsonl", &joined(&lines, "\n"), now);
    // a subagent's counts, a file from before the window does not
    let mut side = spent(4, noon + Duration::minutes(9), &here, [1, 2, 3, 4]);
    side["isSidechain"] = true.into();
    let side = joined(&[side], "\n");
    t.write("proj", "chat1/subagents/agent-1.jsonl", &side, now);
    let then = now - Duration::days(20);
    let old = joined(&[spent(6, then, &here, [800_000, 1, 1, 1])], "\n");
    t.write("proj", "old.jsonl", &old, then);
    let more = spent(5, noon + Duration::minutes(1), &other, [1000, 500, 0, 0]);
    t.write("projOther", "chat2.jsonl", &joined(&[more], "\n"), now);

    let said = t.run("chatusage", json!({"Days": 7}));
    assert!(has(&said, "total 311 157 1.0k 7.0k 4"), "{said}");
    let today = format!("{} 111 57 1.0k 2.0k 3", day.format("%Y-%m-%d"));
    assert!(has(&said, &today), "{said}");
    assert!(said.contains("no cost"), "{said}");

    let args = json!({"Days": 7, "Provider": ["claude"], "AllProjects": true});
    let said = t.run("chatusage", args);
    assert!(
        rows(&said).iter().any(|l| l.starts_with("total 1.3k ")),
        "{said}"
    );
    let said = t.run("chatusage", json!({"Provider": ["codex"]}));
    assert!(
        said.contains("not read") && !said.contains("total"),
        "{said}"
    );
}

// --------------------------------------------------------------- chatcache

/// A project's chats by how long ago each replied.
struct Cache<'a> {
    home: &'a Home,
    now: DateTime<Utc>,
}

impl Cache<'_> {
    fn ago(&self, minutes: f64) -> DateTime<Utc> {
        self.now - Duration::milliseconds((minutes * 60_000.0) as i64)
    }

    /// A reply that read and made so much of the cache, `hour` of it for an
    /// hour.
    fn reply(&self, ago: f64, read: u32, made: u32, hour: u32) -> Value {
        json!({"type": "assistant", "isSidechain": false, "requestId": format!("req_{ago}"),
            "timestamp": stamp(self.ago(ago)),
            "message": {"id": format!("msg_{ago}"), "model": "claude-opus-5", "role": "assistant",
                "content": [{"type": "text", "text": "x"}],
                "usage": {"input_tokens": 6, "output_tokens": 40,
                    "cache_creation_input_tokens": made, "cache_read_input_tokens": read,
                    "cache_creation": {"ephemeral_5m_input_tokens": made - hour,
                        "ephemeral_1h_input_tokens": hour}}}})
    }

    fn user(&self, ago: f64, content: Value) -> Value {
        json!({"type": "user", "isSidechain": false, "timestamp": stamp(self.ago(ago)),
            "message": {"role": "user", "content": content}})
    }

    fn result(&self, ago: f64, text: &str) -> Value {
        self.user(ago, json!([{"type": "tool_result", "content": text}]))
    }

    /// A chat written `ago`: its prompt an hour before, then `replies`, each
    /// asked for by a tool's result at its own time unless a user record is
    /// before it.
    fn chat_in(&self, dir: &str, n: u32, title: &str, replies: &[Value], ago: f64, end: &str) {
        let id = format!("cc{n:06}-0000-4000-8000-{n:012}");
        let mut lines = vec![self.user(ago + 60.0, format!("ask for {title}").into())];
        let mut asked = false;
        for r in replies {
            if r["type"] == "assistant" && !asked {
                let mut ask = self.result(0.0, "ok");
                ask["timestamp"] = r["timestamp"].clone();
                ask["isSidechain"] = r["isSidechain"].clone();
                lines.push(ask);
            }
            lines.push(r.clone());
            asked = r["type"] == "user";
        }
        lines.push(json!({"type": "ai-title", "aiTitle": title}));
        let cwd = self.home.text(dir);
        for l in &mut lines {
            l["sessionId"] = id.clone().into();
            l["cwd"] = cwd.clone().into();
        }
        let text = joined(&lines, end);
        self.home
            .write(dir, &format!("{id}.jsonl"), &text, self.ago(ago));
    }

    fn chat(&self, n: u32, title: &str, replies: &[Value], ago: f64) {
        self.chat_in("proj", n, title, replies, ago, "\n");
    }
}

#[test]
fn chatcache_lists_the_warm_soonest_first_and_counts_the_cold() {
    let t = Home::new("cache");
    let c = Cache {
        home: &t,
        now: Utc::now(),
    };
    c.chat(
        1,
        "Cache A five minute",
        &[c.reply(3.0, 98_000, 2000, 0)],
        3.0,
    );
    // it only read 18 min ago, an earlier reply wrote the hour's cache
    let b = [
        c.reply(40.0, 10_000, 40_000, 40_000),
        c.reply(18.0, 50_000, 0, 0),
    ];
    c.chat(2, "Cache B kept one hour", &b, 18.0);
    c.chat(
        3,
        "Cache C wrote one hour",
        &[c.reply(10.0, 20_000, 3000, 3000)],
        10.0,
    );
    c.chat(4, "Cache D cold", &[c.reply(9.0, 6000, 1000, 0)], 9.0);
    c.chat(
        5,
        "Cache E long cold",
        &[c.reply(180.0, 6000, 1000, 0)],
        180.0,
    );
    c.chat(
        6,
        "Cache F twelve ago",
        &[c.reply(12.0, 30_000, 500, 0)],
        12.0,
    );
    // a subagent's reply and a limit's notice after the real one count for nothing
    let mut side = c.reply(2.0, 999_000, 1000, 1000);
    side["isSidechain"] = true.into();
    let mut limit = c.reply(1.0, 0, 0, 0);
    limit["message"]["model"] = "<synthetic>".into();
    let g = [c.reply(4.0, 70_000, 500, 0), side, limit];
    c.chat(7, "Cache G notices after", &g, 1.0);
    c.chat(8, "Cache H nothing cached", &[c.reply(1.0, 0, 0, 0)], 1.0);
    // more than a day ago: not even counted
    c.chat(
        9,
        "Cache I a day gone",
        &[c.reply(1800.0, 6000, 1000, 0)],
        1800.0,
    );
    // a tool input keyed a and A
    let keyed = |mut r: Value| {
        r["message"]["zz"] = json!({"a": 1, "A": 2});
        r
    };
    let k = [keyed(c.reply(2.0, 60_000, 800, 0))];
    c.chat(10, "Cache K keys a and A", &k, 2.0);
    // a long record before the reply: a read of the end starts inside it
    let l = [
        c.result(2.0, &"y".repeat(700_000)),
        c.reply(1.0, 80_000, 100, 0),
    ];
    c.chat(11, "Cache L long file", &l, 1.0);
    // the hour's cache, then more replies that only read it than are looked at
    let mut m = vec![c.reply(30.0, 10_000, 40_000, 40_000)];
    m.extend((0..25).map(|i| c.reply(29.0 - f64::from(i) * 0.5, 60_000, 0, 0)));
    c.chat(13, "Cache M long read run", &m, 17.0);
    c.chat(14, "Cache N no reply yet", &[], 2.0);
    c.chat(
        15,
        "Cache O on the second",
        &[c.reply(5.0, 4000, 1000, 0)],
        5.0,
    );
    c.chat(
        16,
        "Cache P nearly an hour",
        &[c.reply(59.0, 8000, 2000, 0)],
        59.0,
    );
    let q = [keyed(c.reply(2.0, 40_000, 500, 500))];
    c.chat_in("proj", 17, "Cache Q crlf lines", &q, 2.0, "\r\n");
    // a long answer: its cache counts from the request, not from its end
    let r = [
        c.user(3.0, "write it all out".into()),
        c.reply(1.0, 30_000, 2000, 0),
    ];
    c.chat(18, "Cache R long answer", &r, 1.0);
    let other = [c.reply(2.0, 9000, 100, 0)];
    c.chat_in("projOther", 12, "Cache other project", &other, 2.0, "\n");
    let cold = [c.reply(90.0, 5000, 100, 0)];
    c.chat_in("projCold", 30, "Cache long cold", &cold, 90.0, "\n");

    let said = t.run("chatcache", json!({}));
    assert!(said.contains("Codex is not covered"), "{said}");
    for parts in [
        ["warm ", "left (5m cache)", "Cache G"],
        ["warm 1m left (5m cache)", "100k", "Cache A"],
        ["warm 1m left (5m cache)", "32.0k", "Cache R"],
        ["warm 4", "m left (1h cache) 50.0k", "Cache B"],
        ["warm 4", "m left (1h cache) 23.0k", "Cache C"],
        ["warm 4", "m left (1h cache) 60.0k", "Cache M"],
        ["warm ", "left (5m cache) 60.8k", "Cache K"],
        ["warm ", "left (5m cache) 80.1k", "Cache L"],
        ["warm ", "left (1h cache) 40.5k", "Cache Q"],
    ] {
        assert!(holds(&said, &parts), "{parts:?} in {said}");
    }
    let at = |title: &str| said.find(title).unwrap();
    assert!(
        at("Cache G") < at("Cache A") && at("Cache A") < at("Cache B"),
        "{said}"
    );
    let cold = "  7 cold - a resume sends the whole prompt again";
    assert!(said.lines().any(|l| l.trim_end() == cold), "{said}");
    assert!(
        !said.contains("Cache D") && !said.contains("other project"),
        "{said}"
    );

    let said = t.run("chatcache", json!({"AllProjects": true}));
    assert!(
        holds(&said, &["projOther", "Cache other project"]),
        "{said}"
    );
    let said = t.run("chatcache", json!({"Provider": ["codex"]}));
    assert!(said.contains("Codex is not covered"), "{said}");
    assert!(!said.contains("warm") && !said.contains("cold"), "{said}");
    let said = t.run_in("projCold", "chatcache", &json!({}));
    assert!(said.contains("no chat has a warm cache"), "{said}");
    assert!(said.lines().any(|l| l.starts_with("  1 cold - ")), "{said}");
}

// ------------------------------------------------------------- chatchanges

const LEDGER: &str = "18181818-1818-4181-8181-181818181818";

/// The ledger chat's records, by minutes from its start.
struct Ledger {
    base: DateTime<Utc>,
    cwd: String,
}

impl Ledger {
    fn record(&self, min: i64, role: &str, content: Value) -> Value {
        let at = self.base + Duration::minutes(min);
        json!({"parentUuid": null, "isSidechain": false, "type": role,
            "message": {"role": role, "model": "claude-opus-5", "content": content},
            "timestamp": stamp(at), "cwd": self.cwd, "sessionId": LEDGER})
    }

    fn user(&self, min: i64, content: impl Into<Value>) -> Value {
        self.record(min, "user", content.into())
    }

    fn call(&self, min: i64, id: &str, name: &str, input: Value) -> Value {
        let used = json!([{"type": "tool_use", "id": id, "name": name, "input": input}]);
        self.record(min, "assistant", used)
    }

    fn edit(&self, min: i64, id: &str, file: &str) -> Value {
        let input = json!({"file_path": file, "old_string": "a", "new_string": "b"});
        self.call(min, id, "Edit", input)
    }

    fn write(&self, min: i64, id: &str, file: &str) -> Value {
        self.call(min, id, "Write", json!({"file_path": file, "content": "x"}))
    }

    fn result(&self, min: i64, id: &str, text: &str, failed: bool) -> Value {
        let mut b = json!({"tool_use_id": id, "type": "tool_result", "content": text});
        if failed {
            b["is_error"] = true.into();
        }
        self.record(min, "user", json!([b]))
    }
}

/// An edit that failed, a file made, a MultiEdit, a prompt with a reminder
/// beside it, a command's echo, a notebook, a path outside the project, one
/// file under two spellings, a subagent's edit and a call written twice.
fn ledger(t: &Home) {
    let l = Ledger {
        base: Utc::now() - Duration::hours(3),
        cwd: t.text("proj"),
    };
    let at = |dir: &str, leaf: &str| t.text(&format!("proj/{dir}/{leaf}"));
    let native = |p: String| {
        if cfg!(windows) {
            p.replace('/', "\\")
        } else {
            p
        }
    };
    let file = |dir: &str, leaf: &str| native(at(dir, leaf));
    let (a, b, c) = (
        file("src", "a.ps1"),
        file("src", "b.ps1"),
        file("src", "c.ps1"),
    );
    let (made, made2) = (file("docs", "new.md"), file("docs", "new2.md"));
    let spelled = if cfg!(windows) {
        let turned = made2.replace('\\', "/");
        let (drive, rest) = turned.split_at(1);
        let flipped = if drive.chars().all(char::is_uppercase) {
            drive.to_lowercase()
        } else {
            drive.to_uppercase()
        };
        flipped + rest
    } else {
        made2.clone()
    };
    let part = |text: &str| json!({"type": "text", "text": text});
    let many = json!([{"old_string": "1", "new_string": "2"}, {"old_string": "3", "new_string": "4"},
        {"old_string": "5", "new_string": "6"}]);
    let updated = "The file has been updated successfully.";
    let twice = l.edit(21, "toolu_30", &a);
    let mut keyed = l.edit(33, "toolu_c1", &b);
    keyed["message"]["zz"] = json!({"a": 1, "A": 2});
    let lines = [
        l.call(0, "toolu_00", "Read", json!({"file_path": a})),
        l.user(1, "add the parser\nand its second line, which is not shown"),
        l.edit(2, "toolu_10", &a),
        l.result(2, "toolu_10", updated, false),
        l.edit(3, "toolu_11", &a),
        l.result(3, "toolu_11", "String to replace not found in file.", true),
        l.write(4, "toolu_12", &made),
        l.result(
            4,
            "toolu_12",
            "File created successfully at: docs/new.md",
            false,
        ),
        l.call(
            5,
            "toolu_13",
            "MultiEdit",
            json!({"file_path": b, "edits": many}),
        ),
        l.result(5, "toolu_13", "Applied 3 edits.", false),
        l.user(10, "what does it do?"),
        l.call(11, "toolu_20", "Read", json!({"file_path": b})),
        l.user(
            20,
            json!([
                part("fix the rest"),
                part("<system-reminder>a hook said so</system-reminder>")
            ]),
        ),
        twice.clone(),
        twice,
        l.result(21, "toolu_30", updated, false),
        l.write(22, "toolu_31", &c),
        l.result(
            22,
            "toolu_31",
            "The file /x/src/c.ps1 has been updated successfully.",
            false,
        ),
        l.call(
            23,
            "toolu_32",
            "NotebookEdit",
            json!({"notebook_path": file("nb", "x.ipynb"), "new_source": "s", "cell_id": "c1"}),
        ),
        l.edit(24, "toolu_33", "C:/Users/someone/plans/p.md"),
        l.call(
            25,
            "toolu_34",
            "Bash",
            json!({"command": "sed -i s/a/b/ src/a.ps1"}),
        ),
        l.user(
            28,
            "<command-name>/model</command-name><command-args>opus</command-args>",
        ),
        l.user(30, "ship it"),
        l.write(31, "toolu_40", &spelled),
        l.result(
            31,
            "toolu_40",
            "File created successfully at: docs/new2.md",
            false,
        ),
        l.edit(32, "toolu_41", &made2),
        keyed,
        json!({"type": "ai-title", "aiTitle": "Changes ledger", "sessionId": LEDGER}),
    ];
    let now = Utc::now();
    t.write(
        "proj",
        &format!("{LEDGER}.jsonl"),
        &joined(&lines, "\n"),
        now,
    );
    // the subagent's own transcript: an edit in the third turn, and one
    // before the first prompt, which no turn owns
    let mut sub = [l.edit(-5, "toolu_s0", &a), l.edit(26, "toolu_s1", &a)];
    for s in &mut sub {
        s["isSidechain"] = true.into();
    }
    let dir = format!("{LEDGER}/subagents/workflows/wf_1");
    t.write(
        "proj",
        &format!("{dir}/agent-a1.jsonl"),
        &joined(&sub, "\n"),
        now,
    );
    let journal = "{\"event\":\"x\",\"name\":\"Edit\"}\n";
    t.write("proj", &format!("{dir}/journal.jsonl"), journal, now);
}

#[test]
fn chatchanges_prints_each_turns_files() {
    let t = Home::new("changes");
    ledger(&t);
    let head = |n: &str| format!("Changes ledger · {n} with file changes");
    let named = |more: Value| {
        let mut args = json!({"Target": ["Changes ledger"]});
        for (k, v) in more.as_object().unwrap() {
            args[k] = v.clone();
        }
        t.run("chatchanges", args)
    };

    // no target: the newest Claude chat of this project
    let said = t.run("chatchanges", json!({}));
    assert!(has(&said, &head("3 turns")), "{said}");
    for line in [
        "src/a.ps1 1 edit",
        "docs/new.md created",
        "src/b.ps1 3 edits",
        "src/a.ps1 2 edits (1 by subagent)",
        "docs/new2.md created, 1 edit",
    ] {
        assert!(has(&said, line), "{line} in {said}");
    }
    let turn = |prompt: &str| {
        // MM-dd HH:mm, then the prompt's first line alone
        let of = |l: &String| {
            l.strip_suffix(prompt)
                .is_some_and(|d| d.len() == 12 && d.starts_with(|c: char| c.is_ascii_digit()))
        };
        rows(&said).iter().position(of)
    };
    let turns = [
        turn("add the parser"),
        turn("fix the rest"),
        turn("ship it"),
    ];
    assert!(turns[0].is_some() && turns.is_sorted(), "{turns:?} {said}");
    assert!(!said.contains("what does it do?"), "{said}");

    let said = named(json!({"Turns": 1}));
    assert!(has(&said, &head("1 turn")), "{said}");
    assert!(
        said.contains("ship it") && !said.contains("add the parser"),
        "{said}"
    );
    assert!(said.contains("  + 2 earlier turns changed files"), "{said}");

    let said = named(json!({"Since": "10m"}));
    assert!(has(&said, &head("0 turns")), "{said}");
    assert!(
        said.contains("no file changes recorded in that time"),
        "{said}"
    );
    let said = named(json!({"Since": "12h"}));
    assert!(has(&said, &head("3 turns")), "{said}");
    let said = named(json!({"Since": "12h", "Turns": 2}));
    assert!(has(&said, &head("2 turns")), "{said}");
    assert!(!said.contains("add the parser"), "{said}");
    assert!(said.contains("  + 1 earlier turn changed files"), "{said}");
    let said = t.run("chatchanges", json!({"Since": "soon"}));
    let why = "-Since 'soon': use 1d, 12h, 90m or a time like 09:00";
    assert!(has(&said, why), "{said}");
}

#[test]
fn chatchanges_of_a_codex_chat_says_it_is_not_read_yet() {
    let t = Home::new("changes-codex");
    let id = "01900000-0000-7000-8000-000000000001";
    let at = stamp(Utc::now() - Duration::hours(1));
    let lines = [
        json!({"timestamp": at, "type": "session_meta",
            "payload": {"session_id": id, "id": id, "cwd": t.text("proj"), "originator": "codex_vscode"}}),
        json!({"timestamp": at, "type": "response_item",
            "payload": {"type": "message", "role": "user",
                "content": [{"type": "input_text", "text": "add the codex gitignore"}]}}),
    ];
    let codex = t.0.join("codex");
    let day = codex.join("sessions/2026/09/20");
    let rollout = day.join(format!("rollout-2026-09-20T10-00-00-{id}.jsonl"));
    put(&rollout, &joined(&lines, "\n"));
    let named = json!({"id": id, "thread_name": "Codex gitignore thread", "updated_at": at});
    put(&codex.join("session_index.jsonl"), &format!("{named}\n"));
    let said = t.run("chatchanges", json!({"Target": ["Codex gitignore thread"]}));
    assert!(said.contains("Codex chats not yet"), "{said}");
}
