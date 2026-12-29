//! `cyberdeck -Print` through the built exe: a scratch data folder reads the
//! same, byte for byte, after it as before. No watcher, no network and no
//! home of the machine's: every usage ask is off and every home is scratch.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Every folder (None) and file (its bytes) under `dir`.
fn tree(dir: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.to_string_lossy().into_owned();
        if p.is_dir() {
            out.insert(name, None);
            tree(&p, out);
        } else {
            out.insert(name, Some(std::fs::read(&p).unwrap()));
        }
    }
}

fn write(base: &Path, rel: &str, text: &str) {
    let p = base.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn print_writes_nothing_under_data() {
    let base = std::env::temp_dir().join(format!("chatq-print-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    write(
        &base,
        "root/data/config.json",
        r#"{"liveUsage":false,"codexUsage":false,"copilotUsage":false,"antigravityUsage":false}"#,
    );
    write(
        &base,
        "root/data/queue/j1.json",
        r#"{"id":"j1","seq":1,"title":"a queued job","provider":"claude","cwd":"x","state":"queued","kind":"prompt","promptFile":"j1.md","createdAt":"2026-10-14T08:00:00.0000000Z"}"#,
    );
    write(&base, "root/data/queue/j1.md", "Run the tests.\n");
    write(&base, "root/data/overlay.json", "{}");
    write(
        &base,
        "claude/projects/p/11111111-1111-1111-1111-111111111111.jsonl",
        "{\"type\":\"user\",\"cwd\":\"x\",\"message\":{\"role\":\"user\",\"content\":\"hello there\"}}\n",
    );
    let text = |p: &str| base.join(p).to_string_lossy().into_owned();
    let request = serde_json::json!({
        "v": 1, "cmd": "cyberdeck", "args": {"Print": true, "Width": 100},
        "cwd": text("root"), "root": text("root"), "claude": text("claude"),
        "loader": env!("CARGO_PKG_VERSION"), "ps": "core",
    });
    let data = base.join("root").join("data");
    let mut before = BTreeMap::new();
    tree(&data, &mut before);

    let mut exe = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
    exe.args(["--req", &URL_SAFE_NO_PAD.encode(request.to_string())])
        .env("CHATQ_CLI_TEST_ROOT", &base);
    for home in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "CODEX_HOME",
        "COPILOT_HOME",
        "GEMINI_CLI_HOME",
    ] {
        exe.env(home, base.join("home"));
    }
    let got = exe.output().unwrap();

    let mut after = BTreeMap::new();
    tree(&data, &mut after);
    let said = String::from_utf8_lossy(&got.stdout);
    let err = String::from_utf8_lossy(&got.stderr);
    assert!(got.status.success(), "{said}{err}");
    assert!(said.contains("a queued job"), "{said}{err}");
    let changed: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert!(changed.is_empty(), "written: {changed:?}");
    let _ = std::fs::remove_dir_all(&base);
}
