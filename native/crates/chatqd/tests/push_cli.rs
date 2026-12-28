//! `chatqd push --root <R>`: PowerShell's alert on stdin, to the capture
//! seam. No push service is reached.

use chatq_core::paths::Paths;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn run(root: &PathBuf, seams: &PathBuf, stdin: &str) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_chatqd"))
        .args(["push", "--root"])
        .arg(root)
        .env("CHATQ_NATIVE_SEAMS", seams)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.code().unwrap(), said)
}

#[test]
fn an_alert_on_stdin_is_pushed_and_without_a_phone_it_says_so() {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-push-cli");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("capture")).unwrap();
    let paths = Paths::new(&dir.to_string_lossy());
    fs::create_dir_all(paths.config().parent().unwrap()).unwrap();
    let seams = dir.join("seams.json");
    fs::write(&seams, json!({"capture": dir.join("capture")}).to_string()).unwrap();
    let alert = json!({"title": "t", "text": "\u{d55c}", "url": "", "tag": "x",
        "event": "done", "quiet": false, "loud": false, "quick": true})
    .to_string();

    fs::write(paths.config(), "{}").unwrap();
    assert_eq!(
        run(&dir, &seams, &alert),
        (1, "push is not set up".to_string())
    );

    // RFC 8291 Appendix A's keys, nothing secret of anyone's
    let cfg = json!({"push": {"on": true,
        "key": {"value": "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw", "protected": false},
        "subs": [{"endpoint": "https://fcm.googleapis.com/fcm/send/cli",
            "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            "auth": {"value": "BTBZMqHH6r4Tts7J_aSIgg", "protected": false}}]}});
    fs::write(paths.config(), cfg.to_string()).unwrap();
    assert_eq!(run(&dir, &seams, &alert), (0, "sent".to_string()));
    let record: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("capture/push-1.json")).unwrap())
            .unwrap();
    assert_eq!(record["url"], "https://fcm.googleapis.com/fcm/send/cli");
    assert_eq!(record["headers"]["Content-Encoding"], "aes128gcm");

    assert_eq!(
        run(&dir, &seams, "no json"),
        (1, "the alert did not read".to_string())
    );
}
