//! What no PowerShell answers: the files left to it, a file that changes
//! between [plan] and [sync], and a write that fails.

use super::*;
use std::fs;
use std::path::PathBuf;

const EXE: &str = r"C:\chat q\bin\chatqd.exe";

struct Homes {
    codex: PathBuf,
    copilot: PathBuf,
}

impl Homes {
    fn new(name: &str) -> Homes {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/permitclifile")
            .join(name);
        let _ = fs::remove_dir_all(&root);
        let h = Homes {
            codex: root.join("codex"),
            copilot: root.join("copilot"),
        };
        fs::create_dir_all(&h.codex).expect("codex");
        fs::create_dir_all(h.copilot.join("hooks")).expect("copilot");
        h
    }

    fn ctx(&self) -> Ctx<'_> {
        Ctx {
            codex_home: &self.codex,
            copilot_home: &self.copilot,
            root: r"C:\chat q",
            exe: Some(EXE),
            fl: Flavour::Desktop,
        }
    }
}

fn cfg(chats: bool) -> Value {
    json!({"permit": {"chats": chats, "chatsIn": ["codex", "copilotcli"]}})
}

#[test]
fn a_file_in_doubt_is_a_decline_and_nothing_is_written() {
    let deep = format!("{}{}", "[".repeat(80), "]".repeat(80));
    let cases: [(&str, Vec<u8>, &str); 8] = [
        ("utf8", vec![b'{', 0xFF, b'}'], "it is not UTF-8"),
        ("comma", br#"{"a":1,}"#.to_vec(), "it is not strict JSON"),
        ("comment", b"{} // mine".to_vec(), "it is not strict JSON"),
        (
            "keys",
            br#"{"a":1,"A":2}"#.to_vec(),
            "it has an empty key, or two that differ by case alone",
        ),
        (
            "empty-key",
            br#"{"x":{"":2}}"#.to_vec(),
            "it has an empty key, or two that differ by case alone",
        ),
        (
            "deep",
            format!("{{\"a\":{deep}}}").into_bytes(),
            "it is nested too deeply",
        ),
        (
            "item",
            br#"{"hooks":{"PermissionRequest":[1]}}"#.to_vec(),
            "an entry in it is no object",
        ),
        (
            "handler",
            br#"{"hooks":{"PermissionRequest":[{"hooks":["x"]}]}}"#.to_vec(),
            "a handler in it is no object",
        ),
    ];
    for (name, bytes, why) in cases {
        let h = Homes::new(&format!("doubt-{name}"));
        let file = h.ctx().file(Tool::Codex);
        fs::write(&file, &bytes).expect("hooks.json");
        let found = plan(&h.ctx(), true, &Tool::ALL);
        assert_eq!(found.err(), Some(Doubt(why)), "{name}");
        assert_eq!(fs::read(&file).expect("still there"), bytes, "{name}");
        assert!(!h.ctx().file(Tool::Copilot).exists(), "{name}");
    }
}

#[test]
fn chats_off_reads_no_further_than_a_file_with_nothing_of_chatq_s() {
    let h = Homes::new("off");
    fs::write(h.ctx().file(Tool::Codex), "{ broken").expect("hooks.json");
    assert!(plan(&h.ctx(), false, &Tool::ALL).is_ok());
    fs::write(h.ctx().file(Tool::Codex), "{ permit-hook").expect("hooks.json");
    assert_eq!(
        plan(&h.ctx(), false, &Tool::ALL).err(),
        Some(Doubt("it is not strict JSON"))
    );
}

#[cfg(windows)]
#[test]
fn a_file_that_is_a_link_is_a_decline() {
    let h = Homes::new("link");
    let real = h.codex.join("real");
    fs::create_dir_all(&real).expect("a folder");
    // a junction needs no privilege, and is a reparse point as a link is
    let file = h.ctx().file(Tool::Codex);
    let made = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        // cmd reads a "/" as the start of a switch
        .arg(file.to_string_lossy().replace('/', "\\"))
        .arg(real.to_string_lossy().replace('/', "\\"))
        .output()
        .expect("mklink");
    assert!(made.status.success(), "{made:?}");
    assert!(is_link(&file));
    assert_eq!(
        plan(&h.ctx(), true, &Tool::ALL).err(),
        Some(Doubt("it is a link"))
    );
    let synced = sync(&h.ctx(), &cfg(true), None, &mut Vec::new());
    assert!(is_link(&file), "not replaced: {synced:?}");
}

#[test]
fn a_file_that_went_doubtful_after_plan_is_left_and_marked_failed() {
    let h = Homes::new("changed");
    let file = h.ctx().file(Tool::Codex);
    let found = plan(&h.ctx(), true, &Tool::ALL).expect("no files yet");
    fs::write(&file, "{ half").expect("hooks.json");
    let synced = sync(&h.ctx(), &cfg(true), Some(&found), &mut Vec::new());
    assert_eq!(fs::read_to_string(&file).expect("there"), "{ half");
    let (tool, why) = synced.failed.expect("failed");
    assert_eq!(tool, Tool::Codex);
    assert!(
        why.ends_with("was left alone: it is not strict JSON"),
        "{why}"
    );
}

#[test]
fn what_plan_saw_already_is_not_a_failure() {
    let h = Homes::new("seen");
    fs::write(h.ctx().file(Tool::Codex), "[1]").expect("hooks.json");
    let found = plan(&h.ctx(), true, &Tool::ALL).expect("kept, not a doubt");
    let synced = sync(&h.ctx(), &cfg(true), Some(&found), &mut Vec::new());
    assert!(synced.failed.is_none(), "{synced:?}");
    assert!(
        synced
            .lines
            .iter()
            .any(|l| l.code == Some("permit-in-kept"))
    );
}

#[test]
fn a_write_that_fails_leaves_the_old_file_whole() {
    let h = Homes::new("write");
    let file = h.ctx().file(Tool::Codex);
    let old = "{\n  \"mine\": 1\n}\n";
    fs::write(&file, old).expect("hooks.json");
    // the swap's own file cannot be made: a folder holds its name
    let mut tmp = file.clone().into_os_string();
    tmp.push(".tmp");
    fs::create_dir_all(tmp).expect("in the way");
    let found = plan(&h.ctx(), true, &Tool::ALL).expect("reads fine");
    let synced = sync(&h.ctx(), &cfg(true), Some(&found), &mut Vec::new());
    assert_eq!(fs::read_to_string(&file).expect("there"), old);
    assert_eq!(synced.failed.map(|f| f.0), Some(Tool::Codex));
}

/// A read-only hook file leaves a read-only `.bak`, which the next change
/// copies over all the same, as `Copy-Item -Force` does.
#[test]
fn a_read_only_backup_is_written_over() {
    let h = Homes::new("bak-read-only");
    let file = h.ctx().file(Tool::Codex);
    let mine = "{\n  \"mine\": 1\n}\n";
    fs::write(&file, mine).expect("file");
    let bak = h.codex.join("hooks.json.bak");
    fs::write(&bak, "old").expect("bak");
    let mut p = fs::metadata(&bak).expect("meta").permissions();
    p.set_readonly(true);
    fs::set_permissions(&bak, p).expect("read-only");
    let ctx = h.ctx();
    let found = plan(&ctx, true, &Tool::ALL).expect("plan");
    let done = sync(&ctx, &cfg(true), Some(&found), &mut Vec::new());
    assert_eq!(done.failed, None, "{:?}", done.lines);
    assert_eq!(fs::read_to_string(&bak).expect("bak"), mine);
}
