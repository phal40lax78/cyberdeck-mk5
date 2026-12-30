// `--index-sync` through the built exe, as chatqd runs it: every path with
// Hangul and spaces, and two chats of each provider it reads. The words of
// its command line are indexcli.rs's own tests.

use chatq_core::live::transcript::slug;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

const OURS: &str = "claude,codex,antigravity,gemini,copilotcli";
const AT: &str = "2026-09-21T10:00:00.000Z";
const NAMED: &str = "e2e2e2e2-0000-4000-8000-000000000001";

struct Rig {
    base: PathBuf,
    exe: PathBuf,
    /// the folder the chats with one are of
    cwd: String,
}

/// `text` at `path`, its folder made.
fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// One JSON object a line.
fn lines(path: &Path, all: &[Value]) {
    let text: String = all.iter().map(|v| format!("{v}\n")).collect();
    put(path, &text);
}

impl Rig {
    fn new() -> Rig {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("index exe 한글 home");
        let _ = fs::remove_dir_all(&base);
        // run from a folder of its own, never where it was built
        let exe = base.join("bin").join("chatq-overlay.exe");
        for d in [&base.join("bin"), &base.join("data")] {
            fs::create_dir_all(d).unwrap();
        }
        fs::copy(env!("CARGO_BIN_EXE_chatq-overlay"), &exe).unwrap();
        let cwd = base.join("work").join("ProjA");
        let cwd = cwd.to_string_lossy().into_owned();
        Rig { base, exe, cwd }
    }

    fn claude(&self, id: &str, title: &str, prompt: &str) {
        let path = self.base.join("claude home/projects").join(slug(&self.cwd));
        lines(
            &path.join(format!("{id}.jsonl")),
            &[
                json!({"type": "user", "cwd": self.cwd, "sessionId": id, "timestamp": AT,
                    "message": {"role": "user", "content": prompt}}),
                json!({"type": "ai-title", "aiTitle": title, "sessionId": id}),
            ],
        );
    }

    fn codex(&self, id: &str, cwd: Option<&str>) {
        let mut meta = json!({"session_id": id, "id": id, "originator": "codex_vscode"});
        if let Some(cwd) = cwd {
            meta["cwd"] = cwd.into();
        }
        let said = json!({"type": "message", "role": "user",
            "content": [{"type": "input_text", "text": format!("rollout {id}")}]});
        lines(
            &self.base.join(format!(
                "codex 홈/sessions/2026/09/21/rollout-2026-09-21T10-00-00-{id}.jsonl"
            )),
            &[
                json!({"timestamp": AT, "type": "session_meta", "payload": meta}),
                json!({"timestamp": AT, "type": "response_item", "payload": said}),
            ],
        );
    }

    fn gemini(&self, folder: &str, id: &str, prompt: &str, summary: Option<&str>) {
        let mut all = vec![
            json!({"sessionId": id, "projectHash": "ab".repeat(32), "startTime": AT,
                "lastUpdated": AT, "kind": "main"}),
            json!({"id": "m1", "timestamp": AT, "type": "user", "content": prompt}),
        ];
        if let Some(s) = summary {
            all.push(json!({"$set": {"summary": s}}));
        }
        let name = format!("session-2026-09-21T10-00-{}.jsonl", &id[..8]);
        let chats = self.base.join("gemini 홈/tmp").join(folder).join("chats");
        lines(&chats.join(name), &all);
    }

    fn copilot(&self, id: &str, prompt: &str, yaml: &str) {
        let dir = self.base.join("copilot cli 홈/session-state").join(id);
        lines(
            &dir.join("events.jsonl"),
            &[json!({"type": "user.message", "data": {"content": prompt}, "timestamp": AT})],
        );
        put(&dir.join("workspace.yaml"), yaml);
    }

    fn named(&self, name: &str, by_user: bool) -> String {
        let cwd = &self.cwd;
        format!("id: {NAMED}\ncwd: {cwd}\nname: {name}\nuser_named: {by_user}\n")
    }

    /// `store`: antigravity-cli's or the app's, both under the Gemini home.
    fn antigravity(&self, store: &str, id: &str, prompt: &str) {
        let text = format!("<USER_REQUEST>\n{prompt}\n</USER_REQUEST>");
        let logs = self.base.join("gemini 홈").join(store).join("brain");
        lines(
            &logs
                .join(id)
                .join(".system_generated/logs/transcript.jsonl"),
            &[
                json!({"step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
                "status": "DONE", "created_at": AT, "content": text}),
            ],
        );
    }

    fn csv(&self) -> Vec<u8> {
        fs::read(self.base.join("data/chat-index.csv")).unwrap_or_default()
    }

    /// The exit code and the one line said.
    fn sync(&self, format: &str, ask: &str) -> (i32, Value) {
        let out = Command::new(&self.exe)
            .args(["--index-sync", "--format", format, "--data"])
            .arg(self.base.join("data"))
            .arg("--claude-home")
            .arg(self.base.join("claude home"))
            .arg("--codex-home")
            .arg(self.base.join("codex 홈"))
            .arg("--gemini-home")
            .arg(self.base.join("gemini 홈"))
            .arg("--copilot-home")
            .arg(self.base.join("copilot cli 홈"))
            .args(["--provider", ask])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        assert_eq!(said.lines().count(), 1, "{said}");
        (
            out.status.code().unwrap_or(-1),
            serde_json::from_str(&said).unwrap(),
        )
    }
}

#[test]
fn the_exe_keeps_the_index_of_its_five_providers() {
    let r = Rig::new();
    r.claude(
        "d1d1d1d1-0000-4000-8000-000000000001",
        "한글 제목",
        "첫 질문",
    );
    r.claude(
        "d1d1d1d1-0000-4000-8000-000000000002",
        "A second chat",
        "one prompt",
    );
    let thread = "01900000-0000-7000-8000-00000000d101";
    r.codex(thread, Some(&r.cwd));
    r.codex("01900000-0000-7000-8000-00000000d102", None);
    lines(
        &r.base.join("codex 홈/session_index.jsonl"),
        &[json!({"id": thread, "thread_name": "스레드"})],
    );
    // projects.json is older than both chats, else the one of no folder is
    // read again on every sync
    let projects = r.base.join("gemini 홈/projects.json");
    lines(
        &projects,
        &[json!({"projects": {r.cwd.to_lowercase(): "proja"}})],
    );
    fs::File::options()
        .write(true)
        .open(&projects)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(30 * 86_400))
        .unwrap();
    r.gemini(
        "proja",
        "e1e1e1e1-0000-4000-8000-000000000001",
        "제미니 질문",
        Some("제미니 요약"),
    );
    r.gemini(
        "nowhere",
        "e1e1e1e2-0000-4000-8000-000000000002",
        "폴더 없는 제미니",
        None,
    );
    r.copilot(NAMED, "코파일럿 질문", &r.named("코파일럿 이름", false));
    let bare = "e2e2e2e2-0000-4000-8000-000000000002";
    r.copilot(bare, "폴더 없는 코파일럿", &format!("id: {bare}\n"));
    let agy = "e4e4e4e4-0000-4000-8000-000000000001";
    r.antigravity("antigravity-cli", agy, "한글 agy 질문");
    r.antigravity(
        "antigravity",
        "e4e4e4e4-0000-4000-8000-000000000002",
        "a sidebar prompt",
    );
    lines(
        &r.base
            .join("gemini 홈/antigravity-cli/cache/last_conversations.json"),
        &[json!({r.cwd.as_str(): agy})],
    );

    let (code, said) = r.sync("1", OURS);
    assert_eq!((code, &said["rows"]), (0, &json!(10)), "{said}");
    let csv = r.csv();
    assert!(csv.starts_with(b"\xEF\xBB\xBF"));
    let text = String::from_utf8(csv.clone()).unwrap();
    for title in ["한글 제목", "스레드", "제미니 요약", "코파일럿 이름"] {
        assert!(text.contains(title), "{title}: {text}");
    }

    // nothing changed: nothing read again, and the file as it was
    let (code, said) = r.sync("1", OURS);
    assert_eq!(
        (code, &said["fresh"], &said["wrote"]),
        (0, &json!(0), &json!(false)),
        "{said}"
    );
    assert!(r.csv() == csv);

    // a rename leaves the chat's own file alone: workspace.yaml says it
    put(
        &r.base
            .join("copilot cli 홈/session-state")
            .join(NAMED)
            .join("workspace.yaml"),
        &r.named("새 이름", true),
    );
    let (code, said) = r.sync("1", "copilotcli");
    assert_eq!((code, &said["wrote"]), (0, &json!(true)), "{said}");
    let csv = r.csv();
    let text = String::from_utf8(csv.clone()).unwrap();
    assert!(text.contains("새 이름"), "{text}");

    // another row format, or a provider it does not read
    for (format, ask) in [("99", OURS), ("1", "claude,nope")] {
        let (code, said) = r.sync(format, ask);
        assert_eq!(code, 3, "{said}");
        assert!(r.csv() == csv, "{format} {ask}: the index was written");
    }
}
