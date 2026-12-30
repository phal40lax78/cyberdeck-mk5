// `--board-scan` through the built exe, as chatqd runs it, beside real
// processes: an open chat, a tab with none, a cut-off chat and a queued job
// are its rows, and the data folder stays as it was. What the rows say is
// collect/tests/boardscan.rs's, on a process list of its own.
#![cfg(windows)]

use chatq_core::live::procs::start_of;
use chatq_core::live::transcript::slug;
use serde_json::{Value, json};
use std::fs;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// No test: this exe under the name of claude.exe, an open chat's process.
/// It ends by itself.
#[test]
fn stand_in() {
    if std::env::var_os("CHATQ_TEST_STAND_IN").is_some() {
        std::thread::sleep(Duration::from_secs(60));
    }
}

/// The process a test started, ended with it.
struct Kid(Child);

impl Drop for Kid {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn sid(n: u32) -> String {
    format!("b5b5b5b5-0000-4000-8000-{n:012}")
}

/// Every path under `dir`, a file's with its length and write time. A
/// folder's write time is left out: NTFS brings it up to date late.
fn listing(dir: &Path) -> Vec<String> {
    let mut all = Vec::new();
    for e in fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let (p, m) = (e.path(), e.metadata().unwrap());
        if m.is_dir() {
            all.push(p.display().to_string());
            all.extend(listing(&p));
        } else {
            let at = m.modified().unwrap();
            all.push(format!("{} {} {at:?}", p.display(), m.len()));
        }
    }
    all.sort();
    all
}

#[test]
fn the_exe_writes_its_scan_and_nothing_in_the_data_folder() {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("board scan");
    let _ = fs::remove_dir_all(&base);
    let (home, data) = (base.join("home"), base.join("tool").join("data"));
    let (claude, work) = (home.join(".claude"), base.join("work"));
    let cwd = work.to_string_lossy().into_owned();
    let chats = claude.join("projects").join(slug(&cwd));
    for d in [
        &data.join("queue"),
        &data.join("open-tabs"),
        &claude.join("sessions"),
        &chats,
        &work,
    ] {
        fs::create_dir_all(d).unwrap();
    }

    let now = chrono::Utc::now();
    let ago = |hours: i64| (now - chrono::Duration::hours(hours)).to_rfc3339();
    let chat = |id: &str, title: &str, hours: i64, more: &[Value]| {
        let mut all = vec![
            json!({"type": "user", "cwd": cwd, "sessionId": id, "timestamp": ago(hours),
                "message": {"role": "user", "content": "go"}}),
            json!({"type": "ai-title", "aiTitle": title, "sessionId": id}),
        ];
        all.extend_from_slice(more);
        let text: String = all.iter().map(|v| format!("{v}\n")).collect();
        let path = chats.join(format!("{id}.jsonl"));
        fs::write(&path, text).unwrap();
        let at = now - chrono::Duration::hours(hours);
        let f = fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(at.into()).unwrap();
    };
    let (open, tab, cut, old) = (sid(1), sid(2), sid(3), sid(4));
    chat(&open, "Scan waiting chat", 1, &[]);
    chat(&tab, "Scan tab chat", 3, &[]);
    let resets = (now + chrono::Duration::hours(2)).timestamp();
    let limit = json!({"type": "assistant", "uuid": "lim-1", "sessionId": cut, "cwd": cwd,
        "timestamp": ago(1), "isApiErrorMessage": true, "error": "rate_limit",
        "quotaLimits": {"status": "rejected", "resetsAt": resets, "rateLimitType": "five_hour"},
        "message": {"model": "<synthetic>", "role": "assistant",
            "content": [{"type": "text", "text": "You've hit your session limit"}]}});
    chat(&cut, "Scan cut chat", 1, &[limit]);
    chat(&old, "Scan recent chat", 5, &[]);

    // the open chat's process
    let exe = base.join("claude.exe");
    fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let kid = Kid(Command::new(&exe)
        .args(["--exact", "stand_in"])
        .env("CHATQ_TEST_STAND_IN", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap());
    let pid = kid.0.id();
    let ms = chrono::Utc::now().timestamp_millis();
    let entry = json!({"pid": pid, "sessionId": open, "cwd": cwd, "status": "waiting",
        "waitingFor": "permission", "kind": "interactive", "entrypoint": "claude-vscode",
        "startedAt": ms, "updatedAt": ms});
    let sessions = claude.join("sessions");
    fs::write(sessions.join(format!("{pid}.json")), entry.to_string()).unwrap();

    // a tab with no process, in a window this test's process stands for
    let me = std::process::id();
    let began = (start_of(me).unwrap() - 116_444_736_000_000_000) / 10_000;
    let tabs = json!({"v": 1, "pid": me, "started": began, "window": "side", "folders": [],
        "tabs": [{"sessionId": tab, "cwd": cwd, "label": "Scan tab chat"}]});
    let file = data.join("open-tabs").join(format!("{me}.json"));
    fs::write(file, tabs.to_string()).unwrap();
    let job = json!({"id": "20261015-100000-0001", "seq": 1, "state": "queued",
        "kind": "continue", "provider": "claude", "title": "Scan queued job", "sessionId": old,
        "cwd": cwd, "path": "", "createdAt": ago(0), "attempts": 0, "history": []});
    let file = data.join("queue").join("20261015-100000-0001.json");
    fs::write(file, job.to_string()).unwrap();

    let before = listing(&data);
    let out = base.join("board-scan.json");
    let done = Command::new(env!("CARGO_BIN_EXE_chatq-overlay"))
        .args(["--board-scan", "--format", "1", "--data"])
        .arg(&data)
        .arg("--claude-home")
        .arg(&claude)
        .arg("--codex-home")
        .arg(home.join(".codex"))
        .arg("--gemini-home")
        .arg(home.join(".gemini"))
        .arg("--copilot-home")
        .arg(home.join(".copilot"))
        .arg("--out")
        .arg(&out)
        .env("USERPROFILE", &home)
        .env("HOME", &home)
        .env("APPDATA", home.join("appdata"))
        .env("LOCALAPPDATA", home.join("appdata"))
        .env_remove("CLAUDE_CONFIG_DIR")
        .env("CODEX_HOME", home.join(".codex"))
        .env("GEMINI_CLI_HOME", &home)
        .env("COPILOT_HOME", home.join(".copilot"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stderr);
    assert_eq!(done.status.code(), Some(0), "{said}");
    assert_eq!(listing(&data), before);

    let snap: Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
    let rows = snap["rows"].as_array().unwrap();
    let row = |key: &str, is: &str| {
        let found = rows.iter().find(|r| r[key] == is);
        found.unwrap_or_else(|| panic!("no row of {is} in {}", snap["rows"]))
    };
    let waiting = row("sessionId", &open);
    assert_eq!(waiting["status"], "waiting", "{waiting}");
    assert_eq!(waiting["pids"], json!([pid]), "{waiting}");
    assert_eq!(row("sessionId", &tab)["tab"], true);
    assert_eq!(row("sessionId", &cut)["status"], "cutoff");
    assert_eq!(snap["cutInfo"][&cut], json!(resets * 1000));
    assert_eq!(row("title", "Scan queued job")["status"], "queued");
}
