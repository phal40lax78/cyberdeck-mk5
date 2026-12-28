// What the device link's tests share (test-only): a vector file read, a data
// folder, and a link key sealed by DPAPI the way the PowerShell side seals one.

use serde_json::Value;

/// One case of a native/vectors/device-*.json file.
pub struct Case {
    pub name: String,
    pub input: Value,
    pub expect: Value,
}

/// Every case of native/vectors/<name>.json, in the file's order. A case has
/// one `expect`, or an `expectByEdition` whose Desktop and Core answers are
/// asserted alike (no device vector depends on the PowerShell edition).
pub fn load(name: &str) -> Vec<Case> {
    let path = format!("{}/../vectors/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let file: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    let cases = file["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("{path}: no cases"));
    assert!(!cases.is_empty(), "{path}: no cases");
    cases
        .iter()
        .map(|c| {
            let name = c["name"].as_str().expect("a case has a name").to_string();
            let expect = match c.get("expect") {
                Some(e) => e.clone(),
                None => {
                    let by = &c["expectByEdition"];
                    assert_eq!(by["Desktop"], by["Core"], "{name}: the editions differ");
                    assert!(!by["Core"].is_null(), "{name}: no answer");
                    by["Core"].clone()
                }
            };
            Case {
                name,
                input: c["input"].clone(),
                expect,
            }
        })
        .collect()
}

/// A fresh data folder for one test, `<test exe dir>/data/device-<test>-test/
/// data` (the product's own rule, runtime files in a data/ next to the exe:
/// never %TEMP%), and its path. Another run's leftovers are removed first.
pub fn data_dir(test: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test exe");
    let root = exe
        .parent()
        .expect("a folder")
        .join("data")
        .join(format!("device-{test}-test"));
    let _ = std::fs::remove_dir_all(&root);
    let data = root.join("data");
    std::fs::create_dir_all(&data).expect("the test's data folder");
    data
}

/// data/device-skin-state.json with the day's morning and late lines already
/// said, so a test hears only its own.
pub fn quiet_clock(data: &std::path::Path, now: i64) {
    let day = |ms| crate::clock::local_wall(ms).format("%Y-%m-%d").to_string();
    let st = serde_json::json!({"dayMorn": day(now), "dayLate": day(now - 12 * 3_600_000)});
    put(data.join("device-skin-state.json"), &st);
}

/// A schema-1 data/overlay.json (render::snapshot's keys) with `rows`, for
/// the tests that need a file the host would write.
pub fn overlay(at: i64, rows: Vec<Value>) -> Value {
    serde_json::json!({
        "schema": 1, "version": "0.0.0", "pid": 1, "at": at,
        "header": {}, "counts": {}, "config": null, "commands": [],
        "rows": rows, "recent": [], "recentMore": [], "ui": {}, "events": [],
    })
}

/// A secret's `value` as ConvertFrom-SecureString writes it
/// (chatq_core::secret::protect).
pub fn protect(text: &str) -> String {
    chatq_core::secret::protect(text).expect("DPAPI seals for this user")
}

pub const JOB: &str = "20261216-101500-4f0c";
pub const PERMIT_RID: &str = "abcdefghij";
pub const AID: &str = "klmnopqrst";
pub const ASK_RID: &str = "uvwxyz2345";

fn put(path: std::path::PathBuf, v: &Value) {
    chatq_core::fsx::save_text(&path, &v.to_string()).expect("a test's file");
}

/// A permission request a running job asks and the watcher has pushed, open
/// for another hour: its three files.
pub fn permit(data: &std::path::Path) {
    let until = chatq_core::time::stamp_utc(chrono::Utc::now() + chrono::Duration::hours(1));
    let (tool, raw) = (
        "Bash",
        r#"{"command":"npm test","description":"run the tests"}"#,
    );
    let dir = data.join("permit").join(JOB);
    put(
        dir.join(format!("{PERMIT_RID}.req.json")),
        &serde_json::json!({
            "v": 1, "rid": PERMIT_RID, "run": "runrunrun2", "tool": tool, "inputRaw": raw,
            "digest": chatq_core::permitbridge::digest(PERMIT_RID, tool, raw),
            "until": until, "deviceKey": true,
        }),
    );
    put(
        dir.join(format!("{PERMIT_RID}.sent.json")),
        &serde_json::json!({"v": 1, "rid": PERMIT_RID, "aid": AID, "until": until}),
    );
    put(
        data.join("queue").join(format!("{JOB}.json")),
        &serde_json::json!({
            "id": JOB, "seq": 12, "title": "Fix the login", "cwd": "C:\\work\\web",
            "state": "running", "runId": "runrunrun2",
        }),
    );
}

pub const LIVE_RID: &str = "livelivel1";
pub const LIVE_AID: &str = "uvwxyzabcd";

/// A chat of the user's own asking for another hour (native/SPEC.md 5.5.9).
/// Its hook lives as long as the lock returned is held.
pub fn live(data: &std::path::Path) -> std::fs::File {
    let until = chatq_core::time::stamp_utc(chrono::Utc::now() + chrono::Duration::hours(1));
    let (tool, raw) = ("Bash", r#"{"command":"git push"}"#);
    let dir = data.join("permit-live");
    put(
        dir.join(format!("{LIVE_RID}.req.json")),
        &serde_json::json!({
            "v": 1, "rid": LIVE_RID, "state": "open", "session": "abc", "lock": true,
            "cwd": "C:\\work\\api", "title": "Tidy the notes", "tool": tool, "inputRaw": raw,
            "digest": chatq_core::permitbridge::digest(LIVE_RID, tool, raw),
            "until": until, "deviceKey": true,
        }),
    );
    put(
        dir.join(format!("{LIVE_RID}.sent.json")),
        &serde_json::json!({"v": 1, "rid": LIVE_RID, "aid": LIVE_AID, "until": until}),
    );
    chatq_core::fsx::try_lock(&dir.join(format!("{LIVE_RID}.lock"))).expect("the lock")
}

/// A question open for another hour. Its hook lives as long as the lock
/// returned is held.
pub fn ask(data: &std::path::Path) -> std::fs::File {
    let until = chatq_core::time::stamp_utc(chrono::Utc::now() + chrono::Duration::hours(1));
    put(
        data.join("ask").join(format!("{ASK_RID}.req.json")),
        &serde_json::json!({
            "v": 1, "rid": ASK_RID, "qh": "qhqhqhqhqhqhqhqhqhqhqh", "state": "open",
            "lock": true, "deviceKey": true, "session": "abc", "until": until,
            "questionsRaw": r#"[{"question":"Which?","options":[{"label":"a"}]}]"#,
        }),
    );
    chatq_core::fsx::try_lock(&data.join("ask").join(format!("{ASK_RID}.lock"))).expect("the lock")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_protected_key_opens_as_the_link_will_open_it() {
        let key = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
        let secret = json!({"value": protect(key), "protected": true});
        let opened = chatq_core::secret::unprotect(Some(&secret)).expect("opens for this user");
        assert_eq!(opened.as_str(), key);
    }
}
