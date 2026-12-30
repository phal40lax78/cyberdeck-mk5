//! What chatrm, chatarchive and chatclean take when nobody can be asked:
//! part of an id that several chats hold takes none of them, as part of a
//! title does, and a question with no console to answer it is a no. Also
//! what the reload request says of the chats at work. An answer typed into
//! a console is tests/sections/id-pick.ps1's.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chatq_core::live::transcript::slug;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

struct Home(PathBuf);

struct Ran {
    code: i32,
    /// what it printed, then its errors
    said: String,
}

impl Ran {
    /// How often it said there was no console to pick on.
    fn asked(&self) -> usize {
        self.said.matches("which one? not asked").count()
    }

    fn says(&self, text: &str) -> bool {
        self.said.contains(text)
    }
}

/// The one chat numbered `n` of the ids that begin with `head`.
fn id(head: &str, n: u32) -> String {
    format!("{head}00-0000-4000-8000-{n:012}")
}

fn by(target: &[&str]) -> Value {
    json!({"Target": target, "NoWait": true})
}

fn forced(target: &[&str]) -> Value {
    json!({"Target": target, "NoWait": true, "Force": true})
}

fn left(paths: &[&PathBuf]) -> usize {
    paths.iter().filter(|p| p.exists()).count()
}

/// Written `minutes` ago.
fn aged(path: &Path, minutes: u64) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(minutes * 60))
        .unwrap();
}

impl Home {
    fn new(name: &str) -> Home {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("id-pick-{name}"));
        let _ = fs::remove_dir_all(&root);
        for d in ["tool/data", "proj", "other"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        Home(root)
    }

    fn file(&self, path: PathBuf, text: &str) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn text(&self, rel: &str) -> String {
        self.0.join(rel).to_string_lossy().into_owned()
    }

    /// The command as it is run, its stdin a file at its end where `piped`,
    /// else none at all.
    fn run_on(&self, cmd: &str, args: &Value, piped: bool) -> Ran {
        let request = json!({
            "v": 1, "cmd": cmd, "args": args, "root": self.text("tool"),
            "cwd": self.text("proj"), "claude": self.text("claude"), "ps": "core",
        });
        let mut c = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        c.args(["--req", &URL_SAFE_NO_PAD.encode(request.to_string())])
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
            .env_remove("CHATQ_ANTIGRAVITY");
        if piped {
            let none = self.file(self.0.join("none.txt"), "");
            c.stdin(fs::File::open(none).unwrap());
        } else {
            c.stdin(Stdio::null());
        }
        let out = c.output().unwrap();
        Ran {
            code: out.status.code().unwrap_or(-1),
            said: format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        }
    }

    fn run(&self, cmd: &str, args: Value) -> Ran {
        self.run_on(cmd, &args, false)
    }

    /// A Claude chat of the folder `dir`, an hour old. No `prompt`: a ghost.
    fn chat_in(&self, dir: &str, id: &str, title: &str, prompt: Option<&str>) -> PathBuf {
        let cwd = self.text(dir);
        let mut text = String::new();
        if let Some(p) = prompt {
            let user = json!({"type": "user", "cwd": cwd, "sessionId": id,
                "message": {"role": "user", "content": p}});
            text += &format!("{user}\n");
        }
        let named = json!({"type": "ai-title", "aiTitle": title, "sessionId": id});
        text += &format!("{named}\n");
        let folder = self.0.join("claude").join("projects").join(slug(&cwd));
        let path = self.file(folder.join(format!("{id}.jsonl")), &text);
        aged(&path, 60);
        path
    }

    fn chat(&self, id: &str) -> PathBuf {
        self.chat_in("proj", id, &format!("Id pick {id}"), Some("id pick"))
    }

    fn codex(&self, id: &str) -> PathBuf {
        let meta = json!({"type": "session_meta", "payload": {"id": id, "cwd": self.text("proj")}});
        let user = json!({"type": "response_item", "payload": {"type": "message", "role": "user",
            "content": [{"type": "input_text", "text": format!("id pick {id}")}]}});
        let day = self.0.join("codex/sessions/2026/09/20");
        let path = self.file(
            day.join(format!("rollout-2026-09-20T10-00-00-{id}.jsonl")),
            &format!("{meta}\n{user}\n"),
        );
        // not one written a moment ago, which a delete keeps
        aged(&path, 60);
        path
    }
}

#[test]
fn part_of_two_chats_id_takes_neither_unless_forced() {
    let t = Home::new("two");
    let (a, b) = (t.chat(&id("abcde1", 1)), t.chat(&id("abcde1", 2)));
    for piped in [false, true] {
        let got = t.run_on("chatrm", &by(&["abcde1"]), piped);
        assert_eq!((left(&[&a, &b]), got.asked()), (2, 1), "{}", got.said);
        assert!(got.code == 1 && got.says("nothing deleted"), "{}", got.said);

        let got = t.run_on("chatarchive", &by(&["abcde1"]), piped);
        assert_eq!((left(&[&a, &b]), got.asked()), (2, 1), "{}", got.said);
        assert!(got.says("nothing archived"), "{}", got.said);
    }
    let got = t.run("chatrm", forced(&["abcde1"]));
    assert_eq!((left(&[&a, &b]), got.asked()), (0, 0), "{}", got.said);

    let (a, b) = (t.chat(&id("abcde8", 1)), t.chat(&id("abcde8", 2)));
    let got = t.run("chatarchive", forced(&["abcde8"]));
    assert_eq!((left(&[&a, &b]), got.asked()), (0, 0), "{}", got.said);
}

#[test]
fn a_claude_chat_and_a_codex_one_of_one_beginning_are_two() {
    let t = Home::new("providers");
    let a = t.chat(&id("abcde2", 1));
    let b = t.codex("abcde200-0000-7000-8000-000000000002");
    let got = t.run("chatrm", by(&["abcde2"]));
    assert_eq!((left(&[&a, &b]), got.asked()), (2, 1), "{}", got.said);
}

#[test]
fn an_id_only_one_chat_has_takes_it_unasked() {
    let t = Home::new("one");
    let only = t.chat(&id("abcde3", 1));
    let got = t.run("chatrm", by(&["abcde3"]));
    assert_eq!((left(&[&only]), got.asked()), (0, 0), "{}", got.said);

    let whole = id("abcde4", 1);
    let (a, b) = (t.chat(&whole), t.chat(&id("abcde4", 2)));
    let got = t.run("chatrm", by(&[&whole]));
    assert_eq!((left(&[&a]), left(&[&b])), (0, 1), "{}", got.said);
    assert_eq!(got.asked(), 0, "{}", got.said);

    let got = t.run("chatrm", by(&["abcde9"]));
    assert!(got.says("no transcript for abcde9"), "{}", got.said);
    assert_eq!((got.code, got.asked()), (1, 0), "{}", got.said);
}

#[test]
fn one_id_in_two_project_folders_is_one_chat() {
    let t = Home::new("folders");
    let whole = id("abcde5", 1);
    for target in [whole.as_str(), "abcde5"] {
        let a = t.chat(&whole);
        let b = t.chat_in("other", &whole, "Id pick twin", Some("id pick"));
        let got = t.run("chatrm", by(&[target]));
        assert_eq!((left(&[&a, &b]), got.asked()), (0, 0), "{}", got.said);
    }
}

/// Each target against the chats as they were, none taken twice.
#[test]
fn several_targets_are_matched_before_any_is_taken() {
    let t = Home::new("several");
    let whole = id("abcde6", 1);
    let (a, b) = (t.chat(&whole), t.chat(&id("abcde6", 2)));
    let got = t.run("chatrm", by(&[&whole, "abcde6"]));
    assert_eq!((left(&[&a]), left(&[&b])), (0, 1), "{}", got.said);
    assert_eq!(got.asked(), 1, "{}", got.said);
    assert!(!got.says("nothing deleted"), "{}", got.said);

    let a = t.chat(&whole);
    let got = t.run("chatrm", by(&[&whole, &whole]));
    assert_eq!(left(&[&a]), 0, "{}", got.said);
    let gone = |l: &&str| l.trim_start().starts_with("deleted ");
    assert_eq!(got.said.lines().filter(gone).count(), 1, "{}", got.said);
    assert!(!got.says("no transcript"), "{}", got.said);
}

/// Left out, it would leave one match, which goes unasked.
#[cfg(windows)]
#[test]
fn a_chat_that_cannot_be_read_still_counts() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let t = Home::new("unread");
    let (a, b) = (t.chat(&id("abcde9", 1)), t.chat(&id("abcde9", 2)));
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&a)
        .unwrap();
    let names = |got: &Ran| {
        let mut lines = got.said.lines();
        lines.any(|l| l.contains("cannot read") && l.contains("000000000001.jsonl"))
    };
    let got = t.run("chatrm", by(&["abcde9"]));
    assert_eq!((left(&[&a, &b]), got.asked()), (2, 0), "{}", got.said);
    assert!(names(&got) && got.says("nothing deleted"), "{}", got.said);
    assert!(!got.says("no transcript"), "{}", got.said);

    let got = t.run("chatrm", forced(&["abcde9"]));
    assert_eq!((left(&[&a]), left(&[&b])), (1, 0), "{}", got.said);
    assert!(names(&got), "{}", got.said);
    drop(held);
}

/// A question that failed once fell through to the archive itself.
#[test]
fn a_question_nobody_can_answer_is_a_no() {
    let t = Home::new("no-ask");
    let old = t.chat_in(
        "proj",
        &id("fedcb1", 1),
        "Noask idle probe",
        Some("noask idle"),
    );
    aged(&old, 40 * 24 * 60);
    let part = t.chat_in(
        "proj",
        &id("fedcb2", 1),
        "Noask partial title probe",
        Some("noask part"),
    );
    for piped in [false, true] {
        let idle = json!({"Target": ["Noask idle probe"], "OlderThan": 25, "NoWait": true});
        let got = t.run_on("chatarchive", &idle, piped);
        assert!(old.exists() && got.says("nothing archived"), "{}", got.said);

        let got = t.run_on("chatrm", &by(&["Noask partial"]), piped);
        assert!(got.says("is part of this title"), "{}", got.said);
        assert!(part.exists() && got.says("nothing deleted"), "{}", got.said);
    }

    let ghost = t.chat_in("proj", &id("fedcb4", 1), "Noask ghost probe", None);
    for piped in [false, true] {
        let got = t.run_on("chatclean", &json!({"Provider": ["claude"]}), piped);
        assert!(got.says("1 ghost chats"), "{}", got.said);
        assert!(
            ghost.exists() && got.says("nothing deleted"),
            "{}",
            got.said
        );
    }
}

#[test]
fn the_reload_request_says_whether_a_chat_was_working() {
    let t = Home::new("reload");
    let host = id("abcdeb", 1);
    // written past the minute that is active on its own: what Claude says of
    // the chat decides
    let path = t.chat_in("proj", &host, "Host chat", Some("run the review"));
    // its turn is over
    let reply = json!({"type": "assistant", "cwd": t.text("proj"), "sessionId": host,
        "message": {"role": "assistant", "stop_reason": "end_turn",
            "content": [{"type": "text", "text": "done"}]}});
    let text = fs::read_to_string(&path).unwrap();
    aged(&t.file(path, &format!("{text}{reply}\n")), 2);
    let code = if cfg!(target_os = "macos") {
        "Electron"
    } else {
        "Code"
    };
    let procs = json!([{"pid": 1000, "parent": 1, "name": code},
        {"pid": 7, "parent": 1, "name": "claude"}]);
    t.file(t.0.join("procs.json"), &procs.to_string());
    for (status, busy) in [("busy", true), ("idle", false)] {
        let live = json!({"pid": 7, "sessionId": host, "cwd": t.text("proj"), "status": status,
            "kind": "interactive", "entrypoint": "claude-vscode"});
        t.file(t.0.join("claude/sessions/7.json"), &live.to_string());
        let gone = id("abcdec", 1);
        let path = t.chat(&gone);
        let got = t.run("chatrm", forced(&[&gone]));
        assert!(got.code == 0 && !path.exists(), "{}", got.said);
        let text = fs::read_to_string(t.0.join("tool/data/reload-request")).unwrap();
        let req: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            (&req["busy"], &req["kind"]),
            (&json!(busy), &json!("deleted"))
        );
    }
}
