//! Copilot Chat's two files, and its chats listed out of a made VS Code user
//! folder.

use super::*;
use crate::copilot_chat::{CopilotChatState, refresh};
use std::time::Duration as Age;

/// The sample's `chatSessions` mutations: a commit that exited 0 and a push
/// that exited 1.
const SESSIONS: &str = include_str!("copilot-chat-sessions.jsonl");
const TRANSCRIPT: &str = include_str!("copilot-chat.jsonl");

const SID: &str = "11111111-2222-3333-4444-555555555555";
/// The workspace's folder and its URI, as this platform's VS Code writes them.
const SHOP: &str = if cfg!(windows) {
    "C:\\w\\shop"
} else {
    "/Users/x/shop"
};
const SHOP_URI: &str = if cfg!(windows) {
    "file:///c%3A/w/shop"
} else {
    "file:///Users/x/shop"
};

/// The samples' paths moved under [SHOP]: they are written as Windows has
/// them, and off it they would be outside the chat's folder.
fn moved(text: &str) -> String {
    if cfg!(windows) {
        return text.to_string();
    }
    text.replace(r"c:\\w\\shop\\", "/Users/x/shop/")
        .replace("/c:/w/shop", "/Users/x/shop")
}

/// A rig whose clock stands just after the records were written.
fn rig(name: &str) -> (Rig, CopilotChatState) {
    let mut r = Rig::new(name);
    r.now = "2026-12-25T02:12:00Z".parse().unwrap();
    r.feed.start = Some((r.now - Duration::hours(1)).timestamp_millis());
    let st = CopilotChatState::at(r.dir.join("User"));
    (r, st)
}

/// The chat's files in a workspace's storage: the transcript and the
/// `chatSessions` one, written as of the rig's clock.
fn store(r: &Rig, transcript: &str, sessions: &str) -> (PathBuf, PathBuf) {
    let ws = r.dir.join("User/workspaceStorage/0a1b");
    append(
        &ws.join("workspace.json"),
        &format!(r#"{{"folder":"{SHOP_URI}"}}"#),
    );
    let t = ws.join(format!("GitHub.copilot-chat/transcripts/{SID}.jsonl"));
    let s = ws.join(format!("chatSessions/{SID}.jsonl"));
    for (path, text) in [(&t, transcript), (&s, sessions)] {
        append(path, &moved(text));
        aged(r, path, 1);
    }
    (t, s)
}

/// `path` last written `minutes` before the rig's clock.
fn aged(r: &Rig, path: &Path, minutes: u64) {
    let at = SystemTime::from(r.now) - Age::from_secs(minutes * 60);
    let f = File::options().write(true).open(path).unwrap();
    f.set_modified(at).unwrap();
}

/// The listing anew, then a pass over what it listed.
fn pass(r: &mut Rig, st: &mut CopilotChatState) -> Value {
    r.mono += 10_000;
    let mut p = Pass::start(r.now, r.env.zone);
    p.mono_ms = r.mono;
    refresh(st, &p);
    r.also = st.live();
    r.pass()
}

/// The sample's push, exited 0, as a later line gives the part again.
fn pushed() -> String {
    let sample = moved(SESSIONS);
    let line = sample.lines().nth(8).unwrap();
    assert!(line.contains("\"exitCode\":1"));
    line.replace("\"exitCode\":1", "\"exitCode\":0").replace(
        " ! [rejected]        main -> main (fetch first)",
        "   1a2b3c4..5d6e7f8  main -> main",
    ) + "\n"
}

#[test]
fn both_files_are_read_together_and_a_command_that_exited_1_is_no_news() {
    let (mut r, mut st) = rig("cc-both");
    // the sample transcript's prompt, before its calls
    let asked = json!({ "type": "user.message",
        "data": { "content": "add hello.txt and commit it", "attachments": [] },
        "timestamp": "2026-12-25T02:04:35.019Z" });
    store(&r, &format!("{asked}\n{TRANSCRIPT}"), SESSIONS);
    let snap = pass(&mut r, &mut st);
    assert_eq!(
        verbs(&snap),
        [
            "created hello.txt",
            "deleted old.txt",
            "committed add hello"
        ]
    );
    let chat = &st.live()[0];
    assert_eq!(chat.cwd.to_lowercase(), SHOP.to_lowercase());
    assert_eq!(chat.title, "add hello.txt and commit it");
    assert_eq!(snap["pickups"][0]["key"], format!("s:{SID}"));
}

#[test]
fn a_commit_and_a_push_are_a_line_each_and_a_part_given_again_is_one() {
    let (mut r, mut st) = rig("cc-push");
    let (_, sessions) = store(&r, "", SESSIONS);
    assert_eq!(verbs(&pass(&mut r, &mut st)), ["committed add hello"]);
    append(&sessions, &pushed());
    append(&sessions, &pushed());
    aged(&r, &sessions, 1);
    let snap = pass(&mut r, &mut st);
    assert_eq!(verbs(&snap), ["committed add hello", "pushed main"]);
    let ids: Vec<String> = picks(&snap).into_iter().map(|p| p.0).collect();
    assert_eq!(ids, ["call_0__vscode-1", "call_1__vscode-1"]);
}

#[test]
fn a_file_rewritten_shorter_is_read_from_its_start() {
    let (mut r, mut st) = rig("cc-shorter");
    let (_, sessions) = store(&r, "", SESSIONS);
    assert_eq!(verbs(&pass(&mut r, &mut st)), ["committed add hello"]);
    // the whole chat in one line, the push now done
    let part = |line: &str| {
        let v: Value = serde_json::from_str(line).unwrap();
        v["v"][0].clone()
    };
    let commit = part(SESSIONS.lines().nth(6).unwrap());
    let push = part(pushed().trim());
    let whole = json!({ "kind": 0, "v": { "customTitle": "Ship it",
        "requests": [{ "response": [commit, push] }] } })
    .to_string()
        + "\n";
    assert!(whole.len() < SESSIONS.len());
    std::fs::write(&sessions, whole).unwrap();
    aged(&r, &sessions, 1);
    let snap = pass(&mut r, &mut st);
    assert_eq!(verbs(&snap), ["committed add hello", "pushed main"]);
    assert_eq!(st.live()[0].title, "Ship it");
}

#[test]
fn a_name_set_later_is_the_chats() {
    let (mut r, mut st) = rig("cc-name");
    let (_, sessions) = store(&r, TRANSCRIPT, SESSIONS);
    pass(&mut r, &mut st);
    let set = json!({ "kind": 1, "k": ["customTitle"], "v": "Say hello" });
    append(&sessions, &format!("{set}\n"));
    aged(&r, &sessions, 1);
    pass(&mut r, &mut st);
    assert_eq!(st.live()[0].title, "Say hello");
}

#[test]
fn a_terminals_escapes_do_not_hide_gits_line() {
    let (mut r, mut st) = rig("cc-escapes");
    let coloured = SESSIONS.replace("[main abc1234]", "\\u001b[?25l\\u001b[33m[main abc1234]");
    // no `-m`: the message is git's own line alone
    let coloured = coloured.replace("git commit -m \\\"add hello\\\"", "git commit");
    store(&r, "", &coloured);
    assert_eq!(verbs(&pass(&mut r, &mut st)), ["committed add hello"]);
}

#[test]
fn a_chat_is_listed_for_two_hours_after_either_file_was_written() {
    let (r, mut st) = rig("cc-old");
    let (transcript, sessions) = store(&r, TRANSCRIPT, SESSIONS);
    aged(&r, &transcript, 121);
    aged(&r, &sessions, 121);
    let mut p = Pass::start(r.now, r.env.zone);
    p.mono_ms = 0;
    refresh(&mut st, &p);
    assert!(st.live().is_empty());
    aged(&r, &sessions, 119);
    // not listed anew within 10 s
    p.mono_ms = 9_999;
    refresh(&mut st, &p);
    assert!(st.live().is_empty());
    p.mono_ms = 10_000;
    refresh(&mut st, &p);
    let live = st.live();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].path, transcript);
    assert_eq!(live[0].others, [sessions]);
}

#[test]
fn a_window_with_no_folder_has_its_chat_listed_too() {
    let (mut r, mut st) = rig("cc-empty");
    // its transcript in a storage that names no folder
    let told = r.dir.join(format!(
        "User/workspaceStorage/2c3d/GitHub.copilot-chat/transcripts/{SID}.jsonl"
    ));
    append(&told, &moved(TRANSCRIPT));
    aged(&r, &told, 1);
    let dir = r.dir.join("User/globalStorage/emptyWindowChatSessions");
    let sessions = dir.join(format!("{SID}.jsonl"));
    append(&sessions, &moved(SESSIONS));
    aged(&r, &sessions, 1);
    let snap = pass(&mut r, &mut st);
    let shop = if cfg!(windows) { "c:/w/shop" } else { SHOP };
    assert_eq!(
        verbs(&snap),
        [
            format!("created {shop}/hello.txt"),
            format!("deleted {shop}/old.txt"),
            "committed add hello".to_string()
        ]
    );
    let chat = &st.live()[0];
    assert_eq!((chat.cwd.as_str(), &chat.path), ("", &told));
    assert_eq!(chat.others, [sessions]);
}

#[test]
fn with_no_code_folder_nothing_is_listed() {
    let (mut r, mut st) = rig("cc-none");
    let snap = pass(&mut r, &mut st);
    assert!(st.live().is_empty());
    assert!(snap.get("pickups").is_none());
}

#[test]
fn a_chat_with_no_row_marks_anothers_row_by_its_title_and_gets_none() {
    let (mut r, mut st) = rig("cc-mark");
    let t = r.chat("c", SHOP, 30);
    let hello = if cfg!(windows) {
        "c:\\w\\shop\\Hello.txt"
    } else {
        "/Users/x/shop/Hello.txt"
    };
    append(&t, &edit("e1", r.ago(1), hello));
    // the prompt alone of `chatSessions`: its commit would end the warning
    let asked: String = SESSIONS.lines().take(2).map(|l| format!("{l}\n")).collect();
    store(&r, TRANSCRIPT, &asked);
    let snap = pass(&mut r, &mut st);
    assert_eq!(snap["rows"].as_array().unwrap().len(), 1);
    assert_eq!(
        same(&snap, 0),
        &json!({ "file": "Hello.txt", "key": format!("s:{SID}"),
            "title": "commit and push" })
    );
}
