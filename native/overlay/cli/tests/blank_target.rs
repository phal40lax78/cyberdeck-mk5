//! A blank target is part of every title: chatrm and chatarchive would take
//! every chat for it, unasked under -Force. The built program over scratch
//! homes; its bin under the test root is a folder there.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::path::Path;
use std::process::Command;

fn run(root: &Path, cmd: &str, args: &str) -> (i32, String) {
    let text = |p: &Path| serde_json::to_string(&p.to_string_lossy()).expect("path");
    let request = format!(
        "{{\"v\":1,\"cmd\":\"{cmd}\",\"args\":{args},\"root\":{},\"cwd\":{},\"claude\":{},\"ps\":\"core\"}}",
        text(&root.join("tool")),
        text(&root.join("proj")),
        text(&root.join("claude")),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_chatq-cli"))
        .args(["--req", &URL_SAFE_NO_PAD.encode(request)])
        .env("CHATQ_CLI_TEST_ROOT", root)
        .env("USERPROFILE", root)
        .env("HOME", root)
        .env("APPDATA", root.join("appdata"))
        .env("LOCALAPPDATA", root.join("local"))
        .env("CLAUDE_CONFIG_DIR", root.join("claude"))
        .env("CODEX_HOME", root.join("codex"))
        .env("COPILOT_HOME", root.join("copilot"))
        .env("GEMINI_CLI_HOME", root)
        .env("CHAT_CODE_USER", root.join("code"))
        .output()
        .expect("chatq-cli");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_blank_target_takes_nothing() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("blank-target");
    let _ = std::fs::remove_dir_all(&root);
    let chat = root.join("claude/projects/p/aaaaaaaa-1111-4222-8333-000000000001.jsonl");
    std::fs::create_dir_all(chat.parent().expect("dir")).expect("dir");
    std::fs::create_dir_all(root.join("tool/data")).expect("data");
    std::fs::write(
        &chat,
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n",
    )
    .expect("chat");
    for (cmd, target, code) in [
        ("chatrm", "[\"\"]", 1),
        ("chatrm", "[\"  \"]", 1),
        ("chatrm", "[\"hi\",\"\"]", 1),
        ("chatarchive", "[\"\"]", 1),
        ("chatrestore", "[\"\"]", 0),
        ("chatrestore", "[\"\",\"hi\"]", 0),
    ] {
        let force = if cmd == "chatrestore" {
            ""
        } else {
            ",\"Force\":true,\"NoWait\":true"
        };
        let (got, said) = run(&root, cmd, &format!("{{\"Target\":{target}{force}}}"));
        assert!(chat.exists(), "{cmd} {target} took the chat: {said}");
        assert!(said.contains("usage:"), "{cmd} {target}: {said}");
        assert_eq!(got, code, "{cmd} {target}: {said}");
    }
}
