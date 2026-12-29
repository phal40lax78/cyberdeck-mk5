//! `GEMINI_CLI_HOME` names the folder that holds `.gemini`: Gemini CLI's and
//! Antigravity's chats are read there. The built program over scratch homes.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chatq_core::live::index::read_index;
use chatq_core::time::Flavour;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

const DOOM: &str = "aaaaaaaa-1111-4222-8333-000000000001";
const STAYS: &str = "bbbbbbbb-1111-4222-8333-000000000002";
const CLI: &str = "cccccccc-1111-4222-8333-000000000003";
const BAR: &str = "dddddddd-1111-4222-8333-000000000004";

/// Written an hour ago: a chat just written is one at work.
fn plant(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("dir")).expect("dir");
    fs::write(path, text).expect("write");
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_modified(SystemTime::now() - Duration::from_secs(3600)))
        .expect("aged");
}

#[test]
fn gemini_cli_home_holds_the_gemini_folder() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("gemini-home");
    let _ = fs::remove_dir_all(&root);
    let gemini = root.join("gm").join(".gemini");
    let text = |p: &Path| serde_json::to_string(&p.to_string_lossy()).expect("path");
    fs::create_dir_all(root.join("tool/data")).expect("data");
    plant(
        &gemini.join("projects.json"),
        &format!(
            "{{\"projects\":{{{}:\"proja\",{}:\"proja-mobile\"}}}}",
            text(&root.join("work").join("proja")),
            text(&root.join("work").join("proja-mobile"))
        ),
    );
    let chat = |slug: &str, id: &str| -> PathBuf {
        let p = gemini.join(format!(
            "tmp/{slug}/chats/session-2026-12-06T00-00-{}.jsonl",
            &id[..8]
        ));
        plant(
            &p,
            &format!(
                "{{\"sessionId\":\"{id}\"}}\n{{\"type\":\"user\",\"content\":\"a prompt\"}}\n"
            ),
        );
        p
    };
    let doom = chat("proja", DOOM);
    let stays = chat("proja-mobile", STAYS);
    let logs = gemini.join("tmp/proja/logs.json");
    plant(&logs, "[]");
    let agy: Vec<PathBuf> = [("antigravity-cli", CLI), ("antigravity", BAR)]
        .iter()
        .map(|(store, id)| {
            let p = gemini.join(format!(
                "{store}/brain/{id}/.system_generated/logs/transcript.jsonl"
            ));
            plant(&p, "{\"type\":\"USER_INPUT\",\"content\":\"hi\"}\n");
            p
        })
        .collect();
    let dbs = [
        gemini.join(format!("antigravity-cli/conversations/{CLI}.db")),
        gemini.join("antigravity-cli/conversation_summaries.db"),
    ];
    for db in &dbs {
        plant(db, "planted");
    }
    let planted: Vec<Vec<u8>> = agy
        .iter()
        .chain(&dbs)
        .map(|p| fs::read(p).expect("planted"))
        .collect();

    let request = format!(
        "{{\"v\":1,\"cmd\":\"chatrm\",\"args\":{{\"Target\":[\"{DOOM}\"],\"Force\":true,\"NoWait\":true}},\"root\":{},\"cwd\":{},\"claude\":{},\"ps\":\"core\"}}",
        text(&root.join("tool")),
        text(&root.join("proj")),
        text(&root.join("claude")),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_chatq-cli"))
        .args(["--req", &URL_SAFE_NO_PAD.encode(request)])
        .env("CHATQ_CLI_TEST_ROOT", &root)
        .env("USERPROFILE", &root)
        .env("HOME", &root)
        .env("APPDATA", root.join("appdata"))
        .env("LOCALAPPDATA", root.join("local"))
        .env("CLAUDE_CONFIG_DIR", root.join("claude"))
        .env("CODEX_HOME", root.join("codex"))
        .env("COPILOT_HOME", root.join("copilot"))
        .env("GEMINI_CLI_HOME", root.join("gm"))
        .env("CHAT_CODE_USER", root.join("code"))
        .env_remove("CHATQ_ANTIGRAVITY")
        .output()
        .expect("chatq-cli");
    let said = String::from_utf8_lossy(&out.stderr);

    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(!doom.exists() && stays.exists() && logs.exists(), "{said}");
    let index = fs::read(root.join("tool/data/chat-index.csv")).expect("index");
    let rows = read_index(&index, Flavour::Core).expect("rows");
    assert!(rows.iter().all(|r| r.id != DOOM), "{said}");
    let row = |id: &str| rows.iter().find(|r| r.id == id).expect("row");
    assert_eq!(row(STAYS).group, "proja-mobile");
    assert_eq!(
        row(STAYS).cwd.as_deref().map(Path::new),
        Some(root.join("work").join("proja-mobile").as_path())
    );
    for (id, path) in [(CLI, &agy[0]), (BAR, &agy[1])] {
        assert_eq!(Path::new(&row(id).path), path.as_path());
    }
    let now: Vec<Vec<u8>> = agy
        .iter()
        .chain(&dbs)
        .map(|p| fs::read(p).expect("still there"))
        .collect();
    assert_eq!(now, planted);
}
