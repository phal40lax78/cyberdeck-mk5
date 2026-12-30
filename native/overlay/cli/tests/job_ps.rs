//! The job `chatq` queues against the one its PowerShell writer left, as
//! recorded in tests/vectors/job-exe-ps.json before that writer was removed;
//! and what is left when the editor's tab is odd or chatq is ended part way.
//! The record's paths are Windows ones. The rest of `chatq` is chatq.rs's.
#![cfg(windows)]

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chatq_core::live::transcript::slug;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CARD: &str = "22222222-2222-4222-8222-222222222222";
const CODEX: &str = "01900000-0000-7000-8000-000000000001";
/// no title record, no sandbox and no model known
const PLAIN: &str = "abababab-0000-4000-8000-000000000001";
const NAMED: &str = "cdcdcdcd-0000-4000-8000-000000000002";
/// The editor's tab is typed into, under the header it opens with.
const APPEND: &str = "type \"%~dp0typed.bin\" >>\"%~1\"\r\n";
/// The editor saves the tab as a file of its own.
const REPLACE: &str = "copy /b /y \"%~dp0typed.bin\" \"%~1\" >nul\r\n";

struct Root(PathBuf);

fn write(path: &Path, text: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Every path under `dir`, a file's with what it holds.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    for e in fs::read_dir(dir).into_iter().flatten() {
        let p = e.unwrap().path();
        if p.is_dir() {
            all.extend(tree(&p));
            all.insert(p, None);
        } else {
            all.insert(p.clone(), Some(fs::read(&p).unwrap()));
        }
    }
    all
}

/// Each value of a record on a line, by its path in it.
fn flat(v: &Value, at: &str, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(format!("{at}='{s}'")),
        Value::Array(all) => {
            out.push(format!("{at}=[{}]", all.len()));
            for (i, x) in all.iter().enumerate() {
                flat(x, &format!("{at}[{i}]"), out);
            }
        }
        Value::Object(o) => {
            out.push(format!("{at}={{}}"));
            for (k, x) in o {
                flat(x, &format!("{at}.{k}"), out);
            }
        }
        plain => out.push(format!("{at}={plain}")),
    }
}

impl Root {
    fn new(name: &str) -> Root {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("job-{name}"));
        let _ = fs::remove_dir_all(&base);
        let r = Root(base);
        for d in [
            &r.data(),
            &r.proj(),
            &r.0.join("work/projA"),
            &r.0.join("home"),
        ] {
            fs::create_dir_all(d).unwrap();
        }
        write(&r.note(), "a note");
        r.editor(APPEND, "");

        let work = r.text("work\\projA");
        let proj = r.proj().to_string_lossy().into_owned();
        let user = |id: &str, cwd: &str, said: &str| {
            json!({"type": "user", "cwd": cwd, "sessionId": id,
                "timestamp": "2026-11-01T01:00:00.000Z",
                "message": {"role": "user", "content": said}})
        };
        let mut asked = user(CARD, &work, "redesign the selection card layout");
        asked["permissionMode"] = "acceptEdits".into();
        let reply = json!({"type": "assistant", "cwd": work, "sessionId": CARD,
            "timestamp": "2026-11-01T01:00:01.000Z",
            "message": {"model": "claude-opus-5", "id": "msg_1", "type": "message",
                "role": "assistant", "content": [{"type": "text", "text": "reply 1"}],
                "stop_reason": "end_turn"}});
        let title = json!({"type": "ai-title", "aiTitle": "선택 card UI redesign",
            "sessionId": CARD});
        r.claude(CARD, &work, &[asked, reply, title]);
        r.claude(
            PLAIN,
            &proj,
            &[user(PLAIN, &proj, "첫 질문 of a plain chat")],
        );
        let renamed = json!({"type": "custom-title", "customTitle": "named by hand",
            "sessionId": NAMED});
        let first = user(NAMED, &proj, "첫 질문 of a plain chat");
        r.claude(NAMED, &proj, &[first, renamed]);

        let at = "2026-09-20T10:00:00.000Z";
        r.lines(
            &format!("codex/sessions/2026/09/20/rollout-2026-09-20T10-00-00-{CODEX}.jsonl"),
            &[
                json!({"timestamp": at, "type": "session_meta", "payload": {"session_id": CODEX,
                    "id": CODEX, "cwd": work, "originator": "codex_vscode"}}),
                json!({"timestamp": at, "type": "response_item", "payload": {"type": "message",
                    "role": "user", "content": [{"type": "input_text", "text": "add it"}]}}),
                json!({"timestamp": at, "type": "turn_context", "payload": {"cwd": work,
                    "approval_policy": "on-request", "model": "gpt-5.6",
                    "sandbox_policy": {"type": "workspace-write", "network_access": true}}}),
            ],
        );
        r.lines(
            "codex/session_index.jsonl",
            &[json!({"id": CODEX, "thread_name": "Codex gitignore thread", "updated_at": at})],
        );
        // titles the phone gave: only a chat with none of its own takes one
        let mark = json!({"title": "phone chat", "at": "2026-11-01T01:00:00.0000000Z"});
        let marks = json!({PLAIN: mark, NAMED: mark, CARD: mark});
        write(&r.data().join("held-titles.json"), marks.to_string());
        r
    }

    fn text(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    // Hangul and spaces in the root and in a project
    fn data(&self) -> PathBuf {
        self.0.join("job exe 한글 home/tool root/data")
    }

    fn proj(&self) -> PathBuf {
        self.0.join("job exe 한글 home").join("프로젝트 one")
    }

    fn note(&self) -> PathBuf {
        self.proj().join("note 한글.txt")
    }

    fn queue(&self) -> PathBuf {
        self.data().join("queue")
    }

    fn lines(&self, rel: &str, all: &[Value]) {
        let text: String = all.iter().map(|v| format!("{v}\n")).collect();
        write(&self.0.join(rel), text);
    }

    fn claude(&self, id: &str, cwd: &str, all: &[Value]) {
        self.lines(&format!("claude/projects/{}/{id}.jsonl", slug(cwd)), all);
    }

    /// What a tab does as it is opened, and what is typed in it.
    fn editor(&self, does: &str, typed: impl AsRef<[u8]>) {
        write(&self.0.join("ed/ed.cmd"), format!("@echo off\r\n{does}"));
        write(&self.0.join("ed/typed.bin"), typed);
    }

    fn command(&self, cmd: &str, args: &Value) -> Command {
        let root = self.data().parent().unwrap().to_string_lossy().into_owned();
        let request = json!({"v": 1, "cmd": cmd, "args": args, "cwd": self.text("work\\projA"),
            "root": root, "claude": self.text("claude"),
            "loader": env!("CARGO_PKG_VERSION"), "ps": "core"});
        let mut exe = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        let text = URL_SAFE_NO_PAD.encode(request.to_string());
        if text.len() <= 24_000 {
            exe.args(["--req", &text]);
        } else {
            // past what a command line holds, as the shell hands it over
            let file = self.data().join("native/req/long.json");
            write(&file, request.to_string());
            exe.arg("--req-file").arg(file);
        }
        exe.env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("CHATQ_EDITOR", self.text("ed\\ed.cmd"))
            .env("CHATQ_CLI_CLIPBOARD", self.0.join("clip.json"))
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CODEX_HOME", self.0.join("codex"))
            .env("COPILOT_HOME", self.0.join("copilot-cli"))
            .env("CHAT_CODE_USER", self.0.join("code"))
            .env_remove("ANTHROPIC_API_KEY")
            .env_remove("CHATQ_CLAUDE")
            .env_remove("CHATQ_CLI_TEST_STOP")
            .env_remove("CHATQ_CLI_TEST_SPAWN")
            .stdin(Stdio::null());
        for home in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "GEMINI_CLI_HOME",
        ] {
            exe.env(home, self.0.join("home"));
        }
        exe
    }

    /// `chatq` with `args`: the exit code and all that was said.
    fn run(&self, args: &Value) -> (i32, String) {
        said(self.command("chatq", args))
    }

    /// [Root::run] on a queue of no job.
    fn fresh(&self, args: &Value) -> (i32, String) {
        let _ = fs::remove_dir_all(self.queue());
        let _ = fs::remove_file(self.data().join("logs/jobs.log"));
        self.run(args)
    }

    fn jobs(&self) -> Vec<Value> {
        let files = tree(&self.queue());
        files
            .iter()
            .filter(|(p, _)| p.extension().is_some_and(|x| x == "json"))
            .map(|(_, text)| serde_json::from_slice(text.as_ref().unwrap()).unwrap())
            .collect()
    }

    fn job(&self) -> Value {
        let mut all = self.jobs();
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }

    fn prompt(&self, job: &Value) -> String {
        let file = self.queue().join(job["promptFile"].as_str().unwrap());
        chatq_core::board::remove_prompt_header(&fs::read_to_string(file).unwrap())
    }

    /// The one job as the record has it: its values, the prompt, the files
    /// and the line of jobs.log, with what no two runs share masked.
    fn left(&self) -> Vec<String> {
        let mut job = self.job();
        let prompt = self.prompt(&job);
        let files: Vec<String> = tree(&self.queue().join(job["id"].as_str().unwrap()))
            .iter()
            .map(|(p, holds)| {
                let name = p.file_name().unwrap().to_string_lossy();
                format!("{name}:{}", holds.as_ref().unwrap().len())
            })
            .collect();
        let log = fs::read_to_string(self.data().join("logs/jobs.log")).unwrap();
        let log = log.trim();
        let log = &log[log.find('#').unwrap()..];

        let masked = || json!("masked");
        job["id"] = masked();
        job["createdAt"] = masked();
        // a new chat's id is chosen at each call, and names its file
        if job["kind"] == "new"
            && let Some(sid) = job["sessionId"].as_str().map(String::from)
        {
            if let Some(path) = job["path"].as_str() {
                job["path"] = path.replace(&sid, "masked").into();
            }
            job["sessionId"] = masked();
        }
        if !job["first"].is_null() {
            job["first"] = masked();
        }
        for h in job["history"].as_array_mut().unwrap() {
            h["at"] = masked();
        }
        let mut out = Vec::new();
        flat(&job, "job", &mut out);
        out.push(format!("prompt='{prompt}'"));
        out.push(format!("files={}", files.join(",")));
        out.push(format!("log={log}"));

        let base = self.0.to_string_lossy().into_owned();
        let mut text = out.join("\n").replace('\r', "");
        for (from, to) in [
            (
                slug(&self.proj().to_string_lossy()),
                "<project-slug>".to_string(),
            ),
            (slug(&base), "<sb-slug>".to_string()),
            (base.clone(), "<sb>".to_string()),
            (base.replace('\\', "/"), "<sb>".to_string()),
        ] {
            text = text.replace(&from, &to);
        }
        let time =
            Regex::new(r"\d{4}-\d\d-\d\dT\d\d:\d\d(:\d\d(\.\d+)?)?(Z|[+-]\d\d:\d\d)?").unwrap();
        let text = time.replace_all(&text, "<time>");
        text.split('\n').map(cut).collect()
    }
}

/// A long line by its length, as the record has it (a hash follows there).
fn cut(line: &str) -> String {
    let n = line.encode_utf16().count();
    if n > 4000 {
        return format!("long:{n}");
    }
    match line.strip_prefix("long:").and_then(|l| l.split_once(':')) {
        Some((n, _)) => format!("long:{n}"),
        None => line.into(),
    }
}

fn said(mut command: Command) -> (i32, String) {
    let out = command.output().unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), said)
}

/// `args` for the card chat.
fn card(mut args: Value) -> Value {
    args["Target"] = json!([&CARD[..8]]);
    args
}

#[test]
fn a_job_is_the_one_powershell_left() {
    let t = Root::new("record");
    let record = include_str!("../../../../tests/vectors/job-exe-ps.json");
    let record: Value = serde_json::from_str(record.trim_start_matches('\u{FEFF}')).unwrap();
    let mut left: Vec<&String> = record["cases"].as_object().unwrap().keys().collect();
    let mut check = |name: &str, args: Value| {
        let (code, said) = t.fresh(&args);
        assert_eq!(code, 0, "{name}: {said}");
        let want: Vec<String> = record["cases"][name]
            .as_array()
            .unwrap_or_else(|| panic!("no such case: {name}"))
            .iter()
            .flat_map(|l| l.as_str().unwrap().split('\n').map(cut))
            .collect();
        assert_eq!(t.left(), want, "{name}");
        left.retain(|k| *k != name);
    };

    let (note, proj) = (t.note(), t.proj());
    let link = format!(
        "see [the note]({})",
        note.to_string_lossy().replace(' ', "%20")
    );
    let big = r#"긴 프롬프트 "quoted" <a> & \ "#.repeat(2000);
    check(
        "a prompt, Hangul and quotes in it",
        card(json!({"Prompt": "한글 \"따옴표\" <b> & 'x'"})),
    );
    check(
        "a chat found by words, with -First, -Model and -Mode",
        json!({"Target": ["card redesign"], "Prompt": "go", "First": true, "Model": "sonnet",
            "Mode": "plan"}),
    );
    check("-Continue", card(json!({"Continue": true})));
    check(
        "-Every",
        card(json!({"Prompt": "again", "Every": "daily 09:00"})),
    );
    check(
        "-WhenSpare",
        card(json!({"Prompt": "later", "WhenSpare": true, "SpareMinutes": 30})),
    );
    check(
        "a file",
        card(json!({"Prompt": "read it", "Attach": [note]})),
    );
    check("a linked file", card(json!({"Prompt": link})));
    check("a prompt over 32K", card(json!({"Prompt": big})));
    assert_eq!(t.prompt(&t.job()), big.trim());
    check("a Codex chat", json!({"Target": [CODEX], "Prompt": "go"}));
    check(
        "a chat with no title record, no sandbox and no model, a mark held for it",
        json!({"Target": [PLAIN], "Prompt": "go"}),
    );
    check(
        "a chat renamed by hand, a mark held for it",
        json!({"Target": [NAMED], "Prompt": "go"}),
    );
    check(
        "-New, named",
        json!({"Target": ["새 chat"], "New": proj, "Prompt": "build it", "Mode": "plan",
            "Model": "sonnet"}),
    );
    check(
        "-New, named by its first line, with a file",
        json!({"New": proj, "Prompt": "첫 줄\nand more", "Attach": [note], "First": true}),
    );
    for (name, provider) in [
        ("a new Antigravity chat", "antigravity"),
        ("a new Copilot CLI chat", "copilotcli"),
    ] {
        check(
            name,
            json!({"Target": ["a title"], "New": proj, "Prompt": "go", "Provider": [provider]}),
        );
    }

    let png = t.0.join("shot.png");
    write(&png, b"\x89PNG\x09\x09");
    for (name, holds, args) in [
        (
            "a pasted image",
            json!({"files": [], "png": png}),
            json!({"Prompt": "look", "Paste": true}),
        ),
        (
            "pasted files",
            json!({"files": [note]}),
            json!({"Prompt": "look", "Paste": true}),
        ),
        (
            "pasted text as the prompt",
            json!({"files": [], "text": "from the clipboard 한"}),
            json!({"Paste": true}),
        ),
    ] {
        write(&t.0.join("clip.json"), holds.to_string());
        check(name, card(args));
    }

    for (name, args, typed) in [
        ("a prompt", card(json!({})), "한글 \"from\" the <tab> &"),
        (
            "-Every and -WhenSpare",
            card(json!({"Every": "daily 09:00", "WhenSpare": true, "SpareMinutes": 30})),
            "again",
        ),
        (
            "a file and -First",
            card(json!({"Attach": [note], "First": true})),
            "read it",
        ),
        ("a linked file", card(json!({})), link.as_str()),
        (
            "a chat with no title record, a mark held for it",
            json!({"Target": [PLAIN]}),
            "go",
        ),
        (
            "-New, named, -Mode and -WhenSpare",
            json!({"Target": ["새 chat"], "New": proj, "Mode": "plan", "WhenSpare": true,
                "SpareMinutes": 30}),
            "build it",
        ),
        (
            "-New, named by its first line",
            json!({"New": proj}),
            "첫 줄\nand more",
        ),
        (
            "a new Copilot CLI chat",
            json!({"Target": ["a title"], "New": proj, "Provider": ["copilotcli"]}),
            "go",
        ),
    ] {
        t.editor(APPEND, typed);
        check(&format!("from the editor, {name}"), args);
    }
    assert!(left.is_empty(), "cases not run: {left:?}");
}

/// A tab may be open for an hour, and -First goes by when the job came.
#[test]
fn a_job_from_the_editor_is_made_as_the_tab_closes() {
    let t = Root::new("slow");
    let slow = format!("ping -n 3 127.0.0.1 >nul\r\n{APPEND}echo x>\"%~dp0closed.txt\"\r\n");
    t.editor(&slow, "go");
    for args in [
        card(json!({"First": true})),
        json!({"Target": ["a title"], "New": t.proj(), "First": true}),
    ] {
        let (code, said) = t.fresh(&args);
        assert_eq!(code, 0, "{said}");
        let closed = fs::metadata(t.0.join("ed/closed.txt")).unwrap();
        let closed: DateTime<Utc> = closed.modified().unwrap().into();
        let job = t.job();
        for key in ["createdAt", "first"] {
            let at = DateTime::parse_from_rfc3339(job[key].as_str().unwrap()).unwrap();
            assert!(at >= closed, "{key}: closed {closed}, {job}");
        }
    }
}

#[test]
fn a_tab_is_read_in_the_encoding_it_was_saved_in() {
    let t = Root::new("encodings");
    let text = "a tab 한글";
    let wide = |bytes: fn(u16) -> [u8; 2]| -> Vec<u8> {
        let units = "\u{FEFF}a tab 한글";
        units.encode_utf16().flat_map(bytes).collect()
    };
    for (name, typed) in [
        ("UTF-16", wide(u16::to_le_bytes)),
        ("UTF-16 big-endian", wide(u16::to_be_bytes)),
        (
            "UTF-8 with its mark",
            format!("\u{FEFF}{text}").into_bytes(),
        ),
    ] {
        t.editor(REPLACE, typed);
        let (code, said) = t.fresh(&card(json!({})));
        assert_eq!(code, 0, "{name}: {said}");
        // read back as UTF-8, which is what the watcher reads
        assert_eq!(t.prompt(&t.job()), text, "{name}");
    }

    // a NUL is no text, and an empty tab a cancel: nothing stays behind
    t.editor(REPLACE, b"a\0b");
    let (_, said) = t.fresh(&card(json!({})));
    assert!(said.contains("nothing queued"), "{said}");
    assert!(t.jobs().is_empty());
    t.editor(APPEND, "");
    let (_, said) = t.fresh(&card(json!({})));
    assert!(said.contains("cancelled"), "{said}");
    assert_eq!(tree(&t.queue()), BTreeMap::new());
}

/// A device's name is no file to take in.
#[test]
fn a_link_that_cannot_be_taken_in_goes_as_written() {
    let t = Root::new("odd-link");
    let odd = "see [it](con.txt)";
    t.editor(APPEND, odd);
    for args in [json!({"Prompt": odd}), json!({})] {
        let (code, said) = t.fresh(&card(args));
        assert_eq!(code, 0, "{said}");
        assert_eq!(t.prompt(&t.job()), odd);
        assert!(said.contains("links go as written"), "{said}");
    }
}

#[test]
fn what_if_changes_no_byte_under_data() {
    let t = Root::new("what-if");
    t.editor(APPEND, "go");
    t.fresh(&card(json!({"Prompt": "one job first"})));
    t.job();
    let before = tree(&t.data());
    let proj = t.proj();
    for mut args in [
        card(json!({"Prompt": "go"})),
        card(json!({"Prompt": "go", "Attach": [t.note()]})),
        card(json!({})),
        json!({"Target": ["a title"], "New": proj, "Prompt": "go"}),
        json!({"Target": ["a title"], "New": proj, "Prompt": "go", "Provider": ["copilotcli"]}),
    ] {
        args["WhatIf"] = true.into();
        let (_, said) = t.run(&args);
        assert!(said.contains("-WhatIf: nothing queued"), "{args}: {said}");
        assert!(tree(&t.data()) == before, "{args} changed data/");
    }
}

#[test]
fn chatq_ended_part_way_leaves_a_whole_job_or_none() {
    let t = Root::new("ended");
    // how many rows chatqlist has for a job, by its number or for any
    let listed = |seq: &str| {
        let (_, said) = said(t.command("chatqlist", &json!({})));
        let row = Regex::new(&format!(r"(?m)^\s*{seq}\s")).unwrap();
        row.find_iter(&said).count()
    };

    // ended while the tab is open: the files are in, the job file is not
    t.editor(
        "set n=0\r\necho x>\"%~dp0open.txt\"\r\n:wait\r\n\
         if exist \"%~dp0go.txt\" exit /b 1\r\nset /a n+=1\r\nif %n% geq 60 exit /b 1\r\n\
         ping -n 2 127.0.0.1 >nul\r\ngoto wait\r\n",
        "",
    );
    let mut chatq = t
        .command("chatq", &card(json!({"Attach": [t.note()]})))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let began = Instant::now();
    while !t.0.join("ed/open.txt").exists() && began.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(50));
    }
    chatq.kill().unwrap();
    chatq.wait().unwrap();
    let half = tree(&t.queue());
    write(&t.0.join("ed/go.txt"), "");
    assert!(
        half.keys()
            .any(|p| p.to_string_lossy().contains("한글.txt")),
        "{half:?}"
    );
    assert!(t.jobs().is_empty());
    assert_eq!(listed(r"\d+"), 0);

    // the next one is whole, under a number of its own
    let (code, said) = t.run(&card(json!({"Prompt": "after the half one"})));
    assert_eq!(code, 0, "{said}");
    let job = t.job();
    assert!(job["seq"].as_i64().unwrap() > 1, "{job}");
    assert_eq!(t.prompt(&job), "after the half one");

    // ended with the job file written and no watcher woken
    let _ = fs::remove_dir_all(t.queue());
    let mut stopped = t.command("chatq", &card(json!({"Prompt": "before the wake"})));
    stopped.env("CHATQ_CLI_TEST_STOP", "before-wake");
    assert_eq!(stopped.output().unwrap().status.code(), Some(99));
    let job = t.job();
    assert_eq!(job["state"], "queued");
    assert_eq!(t.prompt(&job), "before the wake");
    assert_eq!(listed(&job["seq"].to_string()), 1);
}
