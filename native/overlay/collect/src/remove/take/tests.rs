//! Every AI's delete over scratch homes. The bin is a folder of the test's
//! own: nothing here reaches the machine's Recycle Bin or Trash.

use super::super::shell;
use super::*;
use chatq_core::time::Flavour;
use chatq_core::time::Zone;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

const ID: &str = "aaaaaaaa-1111-4222-8333-000000000001";
const OTHER: &str = "bbbbbbbb-1111-4222-8333-000000000002";
const KID: &str = "cccccccc-1111-4222-8333-000000000003";

struct Sandbox {
    dir: PathBuf,
    env: RemoveEnv,
    places: Places,
    seams: RemoveSeams,
    /// what went into the bin, in order: the names
    binned: Arc<Mutex<Vec<String>>>,
}

fn scratch(name: &str) -> Sandbox {
    let exe = std::env::current_exe().expect("exe");
    let dir = exe
        .parent()
        .expect("dir")
        .join("tmp")
        .join(format!("take-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("bin")).expect("scratch");
    let mut env = RemoveEnv::new(
        &dir.join("data"),
        dir.join("claude"),
        Flavour::Core,
        Zone::Fixed(chrono::FixedOffset::east_opt(0).expect("utc")),
    );
    env.env.codex_home = dir.join("codex");
    env.env.copilot_home = dir.join("copilot");
    env.env.user_home = dir.clone();
    env.close_wait = Duration::from_millis(50);
    env.close_poll = Duration::from_millis(10);
    let places = Places {
        gemini: dir.join("gemini"),
        code_user: dir.join("code"),
        agy: None,
    };
    let binned = Arc::new(Mutex::new(Vec::new()));
    let (seen, bin) = (binned.clone(), dir.join("bin"));
    let mut seams = RemoveSeams::real();
    seams.procs = Arc::new(|| Some(Vec::new()));
    // an hour on, so that no file of the test reads as just written
    seams.now = Arc::new(|| chrono::Utc::now() + chrono::Duration::hours(1));
    seams.takes = Arc::new(|_| true);
    seams.bin = Arc::new(move |p: &Path, _: &[&Path]| {
        let mut seen = seen.lock().expect("bin");
        let name = p.file_name().expect("name").to_string_lossy().into_owned();
        fs::rename(p, bin.join(format!("{}-{name}", seen.len())))?;
        seen.push(name);
        Ok(())
    });
    seams.keep = seams.bin.clone();
    Sandbox {
        dir,
        env,
        places,
        seams,
        binned,
    }
}

impl Sandbox {
    fn file(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.dir.join(rel);
        fs::create_dir_all(p.parent().expect("dir")).expect("dir");
        fs::write(&p, text).expect("write");
        p
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.dir.join(rel)).expect(rel)
    }

    fn run(&self, ai: Ai, id: &str, path: &Path) -> Taken {
        let chat = Chat {
            ai,
            id,
            path,
            title: "t",
        };
        delete(&self.env, &self.seams, &self.places, &chat, None)
    }

    fn names(&self) -> Vec<String> {
        self.binned.lock().expect("bin").clone()
    }

    /// The process ends right after `at`.
    fn die_at(&mut self, at: &'static str) {
        self.seams.step = Some(Arc::new(move |s: &str| {
            assert!(s != at, "killed at {s}");
        }));
    }
}

// ---------------------------------------------------------------- Claude

fn claude_box(name: &str) -> (Sandbox, PathBuf) {
    let b = scratch(name);
    let chat = b.file(
        &format!("claude/projects/p/{ID}.jsonl"),
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n",
    );
    b.file(&format!("claude/projects/p/{ID}/sub.txt"), "x");
    b.file(
        "claude/history.jsonl",
        &format!(
            "{{\"display\":\"a\",\"sessionId\":\"{ID}\",\"pastedContents\":{{\"1\":{{\"contentHash\":\"abc123\"}},\"2\":{{\"contentHash\":\"def456\"}}}}}}\n\
             {{\"display\":\"b\",\"sessionId\":\"{OTHER}\",\"pastedContents\":{{\"1\":{{\"contentHash\":\"def456\"}}}}}}\n"
        ),
    );
    b.file("claude/paste-cache/abc123.txt", "only mine");
    b.file("claude/paste-cache/def456.txt", "shared");
    b.file(
        "claude/projects/p/sessions-index.json",
        &format!("{{\"version\":1,\"entries\":[{{\"sessionId\":\"{ID}\"}},{{\"sessionId\":\"{OTHER}\"}}]}}"),
    );
    (b, chat)
}

fn claude_clean(b: &Sandbox, chat: &Path) {
    assert!(!chat.exists());
    assert_eq!(
        b.read("claude/history.jsonl"),
        format!(
            "{{\"display\":\"b\",\"sessionId\":\"{OTHER}\",\"pastedContents\":{{\"1\":{{\"contentHash\":\"def456\"}}}}}}\n"
        )
    );
    assert!(b.dir.join("claude/paste-cache/def456.txt").exists());
    assert_eq!(
        b.read("claude/projects/p/sessions-index.json"),
        format!("{{\"version\":1,\"entries\":[{{\"sessionId\":\"{OTHER}\"}}]}}")
    );
}

#[test]
fn claude_goes_to_the_bin_with_its_history_entries_and_own_pastes() {
    let (b, chat) = claude_box("claude");
    let got = b.run(Ai::Claude, ID, &chat);
    assert_eq!((got.gone, got.notes), (true, Vec::<String>::new()));
    claude_clean(&b, &chat);
    assert!(!b.dir.join("claude/paste-cache/abc123.txt").exists());
    let names = b.names();
    assert!(names.contains(&format!("{ID}.jsonl")), "{names:?}");
    assert!(names.contains(&"abc123.txt".to_string()), "{names:?}");
}

#[test]
fn claude_keeps_history_while_another_folder_has_the_same_id() {
    let (b, chat) = claude_box("claude-twin");
    b.file(&format!("claude/projects/q/{ID}.jsonl"), "{}\n");
    let before = b.read("claude/history.jsonl");
    assert!(b.run(Ai::Claude, ID, &chat).gone);
    assert_eq!(b.read("claude/history.jsonl"), before);
}

#[test]
fn a_bin_that_refuses_keeps_the_chat_and_its_history() {
    let (mut b, chat) = claude_box("claude-nobin");
    let before = b.read("claude/history.jsonl");
    b.seams.takes = Arc::new(|_| false);
    let got = b.run(Ai::Claude, ID, &chat);
    assert!(!got.gone);
    assert!(got.why.expect("why").contains("nothing deleted"));
    assert!(chat.exists());
    assert_eq!(b.read("claude/history.jsonl"), before);
    assert!(b.names().is_empty());
}

#[test]
fn a_kill_after_each_step_of_a_claude_delete() {
    for at in [
        "tombstone",
        "binned",
        "removed",
        "history-written",
        "history-swapped",
    ] {
        let (mut b, chat) = claude_box(&format!("claude-kill-{at}"));
        b.die_at(at);
        let died = catch_unwind(AssertUnwindSafe(|| b.run(Ai::Claude, ID, &chat)));
        assert!(died.is_err(), "no step {at}");
        let history = b.read("claude/history.jsonl");
        assert!(history.contains(OTHER), "{at}: the other chat's line");
        // the chat is in its place or in the bin
        assert!(
            chat.exists() || b.names().contains(&format!("{ID}.jsonl")),
            "{at}"
        );
        b.seams.step = None;
        let again = b.run(Ai::Claude, ID, &chat);
        if at == "tombstone" {
            assert!(again.gone, "{at}: {again:?}");
            claude_clean(&b, &chat);
        } else {
            // gone already: said, and nothing else is touched
            assert!(!again.gone, "{at}");
            assert!(again.why.expect("why").contains("not on disk"), "{at}");
        }
    }
}

#[test]
fn the_shell_keeps_a_chat_with_a_queued_prompt_until_drop_jobs() {
    let (b, chat) = claude_box("claude-jobs");
    let job = b.file(
        "data/queue/20261208-025821-0001.json",
        &format!(
            "{{\"id\":\"20261208-025821-0001\",\"seq\":1,\"state\":\"queued\",\"sessionId\":\"{ID}\",\"title\":\"t\",\"promptFile\":\"\"}}"
        ),
    );
    let c = Chat {
        ai: Ai::Claude,
        id: ID,
        path: &chat,
        title: "t",
    };
    let kept = shell::delete(&b.env, &b.seams, &b.places, &c, false, true);
    assert!(!kept.taken.gone);
    assert!(kept.taken.why.expect("why").contains("#1 queued"));
    assert!(chat.exists() && job.exists());
    let done = shell::delete(&b.env, &b.seams, &b.places, &c, true, true);
    assert!(done.taken.gone, "{:?}", done.taken);
    assert!(!chat.exists() && !job.exists());
}

#[test]
fn the_shell_keeps_a_working_chat() {
    let (mut b, chat) = claude_box("claude-busy");
    b.seams.alive = Some(Arc::new(|_| true));
    b.file(
        "claude/sessions/7.json",
        &format!(
            "{{\"pid\":7,\"sessionId\":\"{ID}\",\"status\":\"busy\",\"kind\":\"interactive\",\"entrypoint\":\"claude-vscode\"}}"
        ),
    );
    let c = Chat {
        ai: Ai::Claude,
        id: ID,
        path: &chat,
        title: "t",
    };
    let got = shell::delete(&b.env, &b.seams, &b.places, &c, false, true);
    assert!(!got.taken.gone);
    assert!(got.taken.why.expect("why").contains("is working"));
    assert!(chat.exists());
}

#[test]
fn an_archive_moves_the_chat_and_leaves_history() {
    let (b, chat) = claude_box("claude-archive");
    let before = b.read("claude/history.jsonl");
    let c = Chat {
        ai: Ai::Claude,
        id: ID,
        path: &chat,
        title: "t",
    };
    let got = shell::archive_claude(&b.env, &b.seams, &c, false);
    assert!(got.taken.gone, "{:?}", got.taken);
    assert!(!chat.exists());
    assert_eq!(b.read("claude/history.jsonl"), before);
    assert!(b.dir.join("claude/paste-cache/abc123.txt").exists());
}

// ---------------------------------------------------------------- Codex

fn rollout(b: &Sandbox, sub: &str, id: &str, meta: &str) -> PathBuf {
    b.file(
        &format!("codex/{sub}/rollout-2026-12-01T10-00-00-{id}.jsonl"),
        &format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\"{meta}}}}}\n"),
    )
}

fn codex_box(name: &str) -> (Sandbox, PathBuf) {
    let b = scratch(name);
    let chat = rollout(&b, "sessions/2026/12/01", ID, "");
    b.file(
        "codex/history.jsonl",
        &format!(
            "{{\"session_id\":\"{ID}\",\"ts\":1,\"text\":\"a\"}}\n{{\"session_id\":\"{OTHER}\",\"ts\":2,\"text\":\"b\"}}\r\nnot json\n{{\"session_id\":\"{KID}\",\"ts\":3,\"text\":\"c\"}}\n"
        ),
    );
    b.file(
        "codex/session_index.jsonl",
        &format!(
            "{{\"id\":\"{OTHER}\",\"thread_name\":\"o\"}}\n{{\"id\":\"{ID}\",\"thread_name\":\"m\"}}\n"
        ),
    );
    (b, chat)
}

#[test]
fn codex_takes_the_thread_its_spawned_threads_and_their_entries() {
    let (b, chat) = codex_box("codex");
    let kid = rollout(
        &b,
        "sessions/2026/12/02",
        KID,
        &format!(",\"parent_thread_id\":\"{ID}\""),
    );
    let got = b.run(Ai::Codex, ID, &chat);
    assert_eq!((got.gone, got.why, got.notes), (true, None, vec![]));
    assert!(!chat.exists() && !kid.exists());
    assert_eq!(
        b.read("codex/history.jsonl"),
        format!("{{\"session_id\":\"{OTHER}\",\"ts\":2,\"text\":\"b\"}}\r\nnot json\n")
    );
    assert_eq!(
        b.read("codex/session_index.jsonl"),
        format!("{{\"id\":\"{OTHER}\",\"thread_name\":\"o\"}}\n")
    );
    assert_eq!(b.names().len(), 2);
}

#[test]
fn codex_keeps_a_chat_another_thread_needs() {
    let cases = [
        (
            "fork",
            format!(",\"history_base\":{{\"thread_id\":\"{ID}\"}}"),
            "forked chat",
        ),
        (
            "side",
            format!(",\"forked_from_id\":\"{ID}\",\"attached_thread\":true"),
            "side chat",
        ),
    ];
    for (name, meta, want) in cases {
        let (b, chat) = codex_box(&format!("codex-{name}"));
        rollout(&b, "archived_sessions", OTHER, &meta);
        let before = b.read("codex/history.jsonl");
        let got = b.run(Ai::Codex, ID, &chat);
        assert!(!got.gone, "{name}");
        assert!(got.why.expect("why").contains(want), "{name}");
        assert!(chat.exists() && b.names().is_empty(), "{name}");
        assert_eq!(b.read("codex/history.jsonl"), before, "{name}");
    }
}

#[test]
fn codex_keeps_a_chat_while_a_compressed_rollout_cannot_be_read() {
    let (b, chat) = codex_box("codex-zst");
    b.file(
        &format!("codex/sessions/2026/11/01/rollout-2026-11-01T10-00-00-{OTHER}.jsonl.zst"),
        "packed",
    );
    let got = b.run(Ai::Codex, ID, &chat);
    assert!(got.why.expect("why").contains("compressed"));
    assert!(chat.exists());
}

#[test]
fn codex_keeps_a_chat_it_has_open_or_has_just_written() {
    let (b, chat) = codex_box("codex-open");
    let lock = b.file(&format!("codex/thread-writer-locks/{ID}.lock"), "");
    let held = fs::OpenOptions::new().write(true).open(lock).expect("lock");
    held.try_lock().expect("held");
    let got = b.run(Ai::Codex, ID, &chat);
    assert!(got.why.expect("why").contains("open in Codex"));
    assert!(chat.exists());

    let (mut b, chat) = codex_box("codex-fresh");
    b.seams.now = Arc::new(chrono::Utc::now);
    let got = b.run(Ai::Codex, ID, &chat);
    assert!(got.why.expect("why").contains("last minute"));
    assert!(chat.exists());
}

#[test]
fn a_kill_after_each_step_of_a_codex_delete() {
    for at in [
        "tombstone",
        "binned",
        "removed",
        "history-written",
        "history-swapped",
    ] {
        let (mut b, chat) = codex_box(&format!("codex-kill-{at}"));
        let other = rollout(&b, "archived_sessions", ID, "");
        b.die_at(at);
        let died = catch_unwind(AssertUnwindSafe(|| b.run(Ai::Codex, ID, &chat)));
        assert!(died.is_err(), "no step {at}");
        assert!(b.read("codex/history.jsonl").contains(OTHER), "{at}");
        b.seams.step = None;
        // the next run is given whichever rollout is still found
        if let Some(left) = [&chat, &other].into_iter().find(|p| p.exists()) {
            let got = b.run(Ai::Codex, ID, left);
            assert!(got.gone, "{at}: {got:?}");
            assert!(!b.read("codex/history.jsonl").contains(ID), "{at}");
            assert!(!chat.exists() && !other.exists(), "{at}");
        }
        assert!(!b.names().is_empty(), "{at}");
    }
}

// ---------------------------------------------------------------- Gemini CLI

#[test]
fn gemini_takes_the_session_and_its_log_entries() {
    let b = scratch("gemini");
    let chat = b.file(
        "gemini/tmp/p/chats/session-1.jsonl",
        &format!("{{\"sessionId\":\"{ID}\"}}\n"),
    );
    b.file(&format!("gemini/tmp/p/chats/{ID}/{KID}.jsonl"), "{}\n");
    b.file(&format!("gemini/tmp/p/logs/session-{ID}.jsonl"), "{}\n");
    b.file(&format!("gemini/tmp/p/tool-outputs/session-{ID}/o"), "x");
    b.file(&format!("gemini/tmp/p/{ID}/plan"), "x");
    b.file(
        "gemini/tmp/p/logs.json",
        &format!(
            "[\n  {{\"sessionId\":\"{ID}\",\"message\":\"a\"}},\n  {{\"sessionId\":\"{OTHER}\",\"message\":\"b\"}}\n]"
        ),
    );
    let got = b.run(Ai::Gemini, ID, &chat);
    assert_eq!((got.gone, got.notes), (true, Vec::<String>::new()));
    for gone in [
        format!("gemini/tmp/p/chats/{ID}"),
        format!("gemini/tmp/p/logs/session-{ID}.jsonl"),
        format!("gemini/tmp/p/tool-outputs/session-{ID}"),
        format!("gemini/tmp/p/{ID}"),
    ] {
        assert!(!b.dir.join(&gone).exists(), "{gone}");
    }
    let left: Value = serde_json::from_str(&b.read("gemini/tmp/p/logs.json")).expect("json");
    assert_eq!(left.as_array().map(Vec::len), Some(1));
    assert_eq!(left[0]["sessionId"], OTHER);
}

#[test]
fn gemini_leaves_what_a_resumed_session_shares() {
    let b = scratch("gemini-twin");
    let line = format!("{{\"sessionId\":\"{ID}\"}}\n");
    let chat = b.file("gemini/tmp/p/chats/session-1.jsonl", &line);
    b.file("gemini/tmp/p/chats/session-2.jsonl", &line);
    let plan = b.file(&format!("gemini/tmp/p/{ID}/plan"), "x");
    assert!(b.run(Ai::Gemini, ID, &chat).gone);
    assert!(plan.exists());
    assert_eq!(b.names(), ["session-1.jsonl"]);
}

// ---------------------------------------------------------------- VS Code

#[test]
fn copilot_takes_the_chat_and_its_editing_session_only() {
    let b = scratch("copilot");
    let chat = b.file("code/workspaceStorage/w/chatSessions/s1.json", "{}");
    let edits = b.file("code/workspaceStorage/w/chatEditingSessions/s1/state", "x");
    let other = b.file("code/workspaceStorage/w/chatSessions/s2.json", "{}");
    assert!(b.run(Ai::Copilot, "s1", &chat).gone);
    assert!(!chat.exists() && !edits.exists() && other.exists());
}

#[test]
fn a_chat_outside_its_ais_folder_is_kept() {
    let b = scratch("outside");
    let stray = b.file("elsewhere/workspaceStorage/w/chatSessions/s1.json", "{}");
    let got = b.run(Ai::Copilot, "s1", &stray);
    assert!(!got.gone && stray.exists());
}

#[test]
fn copilot_cli_is_never_touched() {
    let b = scratch("copilotcli");
    let chat = b.file(&format!("copilot/session-state/{ID}/events.jsonl"), "{}\n");
    let got = b.run(Ai::CopilotCli, ID, &chat);
    assert!(got.why.expect("why").contains("/session delete"));
    assert!(chat.exists() && b.names().is_empty());
}

// ---------------------------------------------------------------- Antigravity

#[cfg(windows)]
#[test]
fn an_owner_that_gives_no_answer_is_ended() {
    let mut cmd = std::process::Command::new("ping");
    cmd.args(["-n", "30", "127.0.0.1"]);
    let t = std::time::Instant::now();
    assert!(super::run_quiet(cmd, std::time::Duration::from_millis(300)).is_none());
    assert!(t.elapsed() < std::time::Duration::from_secs(10));
}

#[cfg(windows)]
fn agy_box(name: &str, store: &str) -> (Sandbox, PathBuf) {
    let b = scratch(name);
    let chat = b.file(
        &format!("gemini/{store}/brain/{ID}/.system_generated/logs/transcript.jsonl"),
        "{}\n",
    );
    for x in ["db", "db-wal"] {
        b.file(&format!("gemini/{store}/conversations/{ID}.{x}"), "x");
    }
    b.file(&format!("gemini/{store}/conversations/{OTHER}.db"), "x");
    (b, chat)
}

#[cfg(windows)]
#[test]
fn antigravity_bins_the_database_then_the_folder() {
    let (b, chat) = agy_box("agy", "antigravity-cli");
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert!(got.gone, "{got:?}");
    assert_eq!(got.notes, ["no agy CLI found: agy may still list it"]);
    assert_eq!(
        b.names(),
        [format!("{ID}.db"), format!("{ID}.db-wal"), ID.to_string()]
    );
    assert!(
        b.dir
            .join(format!("gemini/antigravity-cli/conversations/{OTHER}.db"))
            .exists()
    );
}

#[cfg(windows)]
#[test]
fn antigravity_keeps_the_whole_chat_while_its_database_will_not_go() {
    let (mut b, chat) = agy_box("agy-held", "antigravity-cli");
    b.seams.bin = Arc::new(|_: &Path, _: &[&Path]| Err(io::Error::other("held")));
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert!(got.why.expect("why").contains("database stays"));
    assert!(chat.exists());
}

#[cfg(windows)]
#[test]
fn antigravity_keeps_a_chat_agy_has_open() {
    use std::os::windows::fs::OpenOptionsExt;
    let (b, chat) = agy_box("agy-open", "antigravity-cli");
    let lock = b.file(&format!("gemini/antigravity-cli/presence/{ID}.lock"), "");
    let _held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(lock)
        .expect("held");
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert!(got.why.expect("why").contains("open in agy"));
    assert!(chat.exists() && b.names().is_empty());
}

#[cfg(windows)]
#[test]
fn a_kill_after_each_step_of_an_antigravity_delete() {
    for at in ["removed", "binned"] {
        let (mut b, chat) = agy_box(&format!("agy-kill-{at}"), "antigravity-cli");
        b.die_at(at);
        let died = catch_unwind(AssertUnwindSafe(|| b.run(Ai::Antigravity, ID, &chat)));
        assert!(died.is_err(), "no step {at}");
        b.seams.step = None;
        if chat.exists() {
            let got = b.run(Ai::Antigravity, ID, &chat);
            assert!(got.gone, "{at}: {got:?}");
        }
        assert!(b.names().contains(&ID.to_string()), "{at}");
    }
}

/// The sidebar's hub is asked, with the token of its own file, once the
/// files are in the bin.
#[cfg(windows)]
#[test]
fn a_sidebar_chat_is_dropped_by_the_running_hub() {
    let (b, chat) = agy_box("agy-hub", "antigravity");
    indexed(&b, &chat);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    b.file(
        &format!("gemini/antigravity/daemon/hub_{port}.json"),
        &format!(
            "{{\"subclientType\":\"hub\",\"pid\":{},\"httpPort\":{port},\"csrfToken\":\"tok\"}}",
            std::process::id()
        ),
    );
    let served = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().expect("accept");
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        while !String::from_utf8_lossy(&got).contains("cascadeId") {
            let n = s.read(&mut buf).expect("read");
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
            .expect("answer");
        String::from_utf8_lossy(&got).into_owned()
    });
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert_eq!((got.gone, got.notes), (true, Vec::<String>::new()));
    let asked = served.join().expect("served");
    assert!(asked.contains("DeleteCascadeTrajectory"), "{asked}");
    assert!(asked.contains("x-codeium-csrf-token: tok"));
    assert!(asked.contains(ID));
    let brain = b.dir.join(format!("gemini/antigravity/brain/{ID}"));
    let db = b
        .dir
        .join(format!("gemini/antigravity/conversations/{ID}.db"));
    assert!(!brain.exists() && !db.exists());
    assert!(!b.read("data/chat-index.csv").contains(ID));
    assert!(b.read("data/rewritten.txt").contains(ID));
}

// ---------------------------------------------------- what a delete must not lose

fn job(b: &Sandbox, n: u32, sid: &str, extra: &str) -> PathBuf {
    b.file(
        &format!("data/queue/20261208-025821-000{n}.json"),
        &format!(
            "{{\"id\":\"20261208-025821-000{n}\",\"seq\":{n},\"state\":\"queued\",\"sessionId\":\"{sid}\",\"title\":\"t\",\"promptFile\":\"\"{extra}}}"
        ),
    )
}

/// The job is what it was: queued, and no mark of having been set aside.
fn still_queued(job: &Path) {
    let v: Value = serde_json::from_str(
        fs::read_to_string(job)
            .expect("the job")
            .trim_start_matches('\u{feff}'),
    )
    .expect("json");
    assert_eq!(v["state"], "queued", "{v}");
    assert!(v.get("heldBy").is_none() && v.get("why").is_none(), "{v}");
}

fn chat_of<'a>(ai: Ai, id: &'a str, path: &'a Path) -> Chat<'a> {
    Chat {
        ai,
        id,
        path,
        title: "t",
    }
}

#[test]
fn drop_jobs_gives_the_prompt_back_when_the_delete_keeps_the_chat() {
    let (mut b, chat) = claude_box("drop-held");
    let job = job(&b, 1, ID, "");
    b.seams.bin = Arc::new(|_: &Path, _: &[&Path]| Err(io::Error::other("held")));
    let c = chat_of(Ai::Claude, ID, &chat);
    let got = shell::delete(&b.env, &b.seams, &b.places, &c, true, true);
    assert!(!got.taken.gone && chat.exists(), "{:?}", got.taken);
    still_queued(&job);
}

#[test]
fn drop_jobs_gives_the_prompt_back_when_the_archive_keeps_the_chat() {
    let (b, chat) = claude_box("drop-archive");
    let job = job(&b, 1, ID, "");
    // something else is where the archive would go
    b.file(&format!("data/archive/claude/{ID}/stray.txt"), "x");
    let c = chat_of(Ai::Claude, ID, &chat);
    let got = shell::archive_claude(&b.env, &b.seams, &c, true);
    assert!(!got.taken.gone && chat.exists(), "{:?}", got.taken);
    still_queued(&job);
}

#[test]
fn drop_jobs_gives_the_prompt_back_when_codex_will_not_archive() {
    let (b, chat) = codex_box("drop-codex");
    let job = job(&b, 1, ID, "");
    let c = chat_of(Ai::Codex, ID, &chat);
    let exe = b.dir.join("no-codex-here.exe");
    let got = super::super::putaway::archive_codex(&b.env, &b.seams, Some(&exe), &c, "g", true);
    assert!(!got.taken.gone, "{:?}", got.taken);
    still_queued(&job);
}

#[test]
fn a_chat_kept_for_one_job_gives_the_set_aside_one_back() {
    let (b, chat) = claude_box("set-aside");
    let auto = job(&b, 1, ID, ",\"auto\":true");
    job(&b, 2, ID, "");
    let c = chat_of(Ai::Claude, ID, &chat);
    let got = shell::delete(&b.env, &b.seams, &b.places, &c, false, true);
    assert!(got.taken.why.expect("why").contains("#2 queued"));
    still_queued(&auto);
}

#[test]
fn a_job_on_the_thread_holds_a_row_that_names_a_later_rollout() {
    let b = scratch("thread-job");
    let chat = b.file(
        &format!("codex/sessions/2026/12/01/rollout-2026-12-01T10-00-00-{ID}_{OTHER}.jsonl"),
        "{\"type\":\"session_meta\",\"payload\":{}}\n",
    );
    job(&b, 1, ID, "");
    let c = chat_of(Ai::Codex, OTHER, &chat);
    let got = shell::delete(&b.env, &b.seams, &b.places, &c, false, true);
    assert!(!got.taken.gone && chat.exists(), "{:?}", got.taken);
}

#[test]
fn an_archived_chats_history_entries_stay() {
    let (b, chat) = claude_box("claude-archived-twin");
    b.file(&format!("data/archive/claude/{ID}/manifest.json"), "{}");
    let before = b.read("claude/history.jsonl");
    assert!(b.run(Ai::Claude, ID, &chat).gone);
    assert_eq!(b.read("claude/history.jsonl"), before);
}

#[test]
fn a_stub_written_back_during_an_archive_does_not_cost_the_transcript() {
    let (mut b, chat) = claude_box("archive-stub");
    let text = fs::read_to_string(&chat).expect("chat");
    let extra = b.dir.join(format!("claude/projects/p/{ID}/sub.txt"));
    let (stub, stub_extra) = (chat.clone(), extra.clone());
    b.seams.step = Some(Arc::new(move |s: &str| {
        if s != "taken" {
            return;
        }
        for p in [&stub, &stub_extra] {
            if !p.exists() {
                fs::create_dir_all(p.parent().expect("dir")).expect("dir");
                fs::write(p, "stub").expect("stub");
            }
        }
    }));
    let c = chat_of(Ai::Claude, ID, &chat);
    let got = shell::archive_claude(&b.env, &b.seams, &c, false);
    assert!(got.taken.gone, "{:?}", got.taken);
    let files = b.dir.join(format!("data/archive/claude/{ID}/files"));
    assert_eq!(
        fs::read_to_string(files.join(format!("0-{ID}.jsonl"))).expect("archived"),
        text
    );
    // the extra went in too, and the manifest still names it
    let manifest = b.read(&format!("data/archive/claude/{ID}/manifest.json"));
    assert!(manifest.contains(&format!("1-{ID}")), "{manifest}");
}

#[test]
fn a_move_writes_over_nothing_that_came_to_its_place() {
    let b = scratch("move-new");
    for same in [true, false] {
        let from = b.file(&format!("{same}/from.txt"), "mine");
        let to = b.file(&format!("{same}/to.txt"), "theirs");
        assert!(super::super::archive::move_new(&from, &to, same).is_err());
        assert_eq!(fs::read_to_string(&to).expect("to"), "theirs", "{same}");
        assert!(from.exists(), "{same}");
        let dir = b.file(&format!("{same}/fromdir/a"), "mine");
        let theirs = b.file(&format!("{same}/todir/b"), "theirs");
        let (from, to) = (dir.parent().expect("dir"), theirs.parent().expect("dir"));
        assert!(super::super::archive::move_new(from, to, same).is_err());
        assert!(theirs.exists() && dir.exists(), "{same}");
        assert!(!to.join("a").exists(), "{same}");
        let free = b.dir.join(format!("{same}/free"));
        super::super::archive::move_new(from, &free, same).expect("moved");
        assert!(free.join("a").exists() && !from.exists(), "{same}");
    }
}

#[test]
fn a_paste_the_bin_would_not_keep_stays() {
    let (mut b, chat) = claude_box("paste-nobin");
    b.seams.takes = Arc::new(|p: &Path| !p.ends_with("abc123.txt"));
    let got = b.run(Ai::Claude, ID, &chat);
    assert!(got.gone, "{got:?}");
    assert!(b.dir.join("claude/paste-cache/abc123.txt").exists());
    assert!(!b.names().contains(&"abc123.txt".to_string()));
    assert!(got.notes[0].contains("would not take it"), "{got:?}");
}

#[test]
fn a_chat_written_again_as_it_went_is_said_as_gone() {
    for ai in [Ai::Claude, Ai::Gemini] {
        let (mut b, path) = match ai {
            Ai::Claude => claude_box("recreated-claude"),
            _ => {
                let b = scratch("recreated-gemini");
                let p = b.file("gemini/tmp/p/chats/session-1.jsonl", "{}\n");
                (b, p)
            }
        };
        let (bin, stub) = (b.seams.bin.clone(), path.clone());
        b.seams.bin = Arc::new(move |p: &Path, roots: &[&Path]| {
            bin(p, roots)?;
            if p == stub {
                fs::write(p, "stub")?;
            }
            Ok(())
        });
        let got = b.run(ai, ID, &path);
        assert!(got.gone, "{}: {got:?}", ai.name());
    }
}

#[test]
fn a_gemini_chat_written_just_now_is_kept() {
    let mut b = scratch("gemini-busy");
    b.seams.now = Arc::new(chrono::Utc::now);
    let chat = b.file("gemini/tmp/p/chats/session-1.jsonl", "{}\n");
    let got = b.run(Ai::Gemini, ID, &chat);
    assert!(got.why.expect("why").contains("last minute"));
    assert!(chat.exists() && b.names().is_empty());
}

#[test]
fn copilot_never_takes_a_folder_its_file_name_points_at() {
    let b = scratch("copilot-dots");
    let chat = b.file("code/workspaceStorage/w/chatSessions/..json", "{}");
    let other = b.file("code/workspaceStorage/w/chatEditingSessions/s2/state", "x");
    assert!(b.run(Ai::Copilot, ".", &chat).gone);
    assert!(!chat.exists() && other.exists());
    assert_eq!(b.names(), ["..json"]);
}

#[test]
fn codex_keeps_the_history_of_a_thread_a_rollout_of_which_stayed() {
    let (mut b, chat) = codex_box("codex-part");
    let later = b.file(
        &format!("codex/sessions/2026/12/02/rollout-2026-12-02T10-00-00-{ID}_{KID}.jsonl"),
        "{\"type\":\"session_meta\",\"payload\":{}}\n",
    );
    let (bin, held) = (b.seams.bin.clone(), later.clone());
    b.seams.bin = Arc::new(move |p: &Path, roots: &[&Path]| {
        if p == held {
            return Err(io::Error::other("held"));
        }
        bin(p, roots)
    });
    let history = b.read("codex/history.jsonl");
    let got = b.run(Ai::Codex, ID, &chat);
    assert!(got.gone && got.partly, "{got:?}");
    assert!(later.exists() && !chat.exists());
    assert_eq!(b.read("codex/history.jsonl"), history);
}

#[test]
fn a_codex_chat_is_empty_only_if_every_rollout_it_would_take_is() {
    let (b, chat) = codex_box("codex-empty");
    let home = b.dir.join("codex");
    assert!(super::codex_empty(&home, &chat, Flavour::Core));
    let kid = rollout(
        &b,
        "sessions/2026/12/02",
        KID,
        &format!(",\"parent_thread_id\":\"{ID}\""),
    );
    assert!(super::codex_empty(&home, &chat, Flavour::Core));
    let mut text = fs::read_to_string(&kid).expect("kid");
    text.push_str("{\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[]}}\n");
    fs::write(&kid, text).expect("kid");
    assert!(!super::codex_empty(&home, &chat, Flavour::Core));
}

#[test]
fn codex_keeps_a_chat_while_a_fork_cannot_be_ruled_out() {
    let (b, chat) = codex_box("codex-unread");
    let bad = b.file(
        &format!("codex/sessions/2026/12/02/rollout-2026-12-02T10-00-00-{OTHER}.jsonl"),
        "not json\n",
    );
    let got = b.run(Ai::Codex, ID, &chat);
    assert!(got.why.expect("why").contains("cannot be ruled out"));
    fs::remove_file(bad).expect("remove");
    // a linked folder is not looked into
    let away = b.file("away/x", "x");
    let away = away.parent().expect("dir");
    let link = b.dir.join("codex").join("sessions").join("linked");
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(away)
            .output()
            .expect("mklink");
        assert!(made.status.success(), "{made:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(away, &link).expect("link");
    let got = b.run(Ai::Codex, ID, &chat);
    assert!(got.why.expect("why").contains("cannot be ruled out"));
    assert!(chat.exists() && b.names().is_empty());
    #[cfg(windows)]
    fs::remove_dir(&link).expect("unlink");
    #[cfg(unix)]
    fs::remove_file(&link).expect("unlink");
}

#[cfg(windows)]
#[test]
fn antigravity_takes_everything_it_names_by_the_chats_id() {
    let (b, chat) = agy_box("agy-all", "antigravity-cli");
    let pb = b.file(
        &format!("gemini/antigravity-cli/conversations/{ID}.pb"),
        "x",
    );
    let note = b.file(
        &format!("gemini/antigravity-cli/annotations/{ID}.pbtxt"),
        "x",
    );
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert!(got.gone && !pb.exists() && !note.exists(), "{got:?}");
}

#[cfg(windows)]
#[test]
fn antigravity_says_what_went_when_a_later_piece_stays() {
    let (mut b, chat) = agy_box("agy-wal", "antigravity-cli");
    let bin = b.seams.bin.clone();
    b.seams.bin = Arc::new(move |p: &Path, roots: &[&Path]| {
        if p.extension().is_some_and(|x| x == "db-wal") {
            return Err(io::Error::other("held"));
        }
        bin(p, roots)
    });
    let got = b.run(Ai::Antigravity, ID, &chat);
    let why = got.why.expect("why");
    assert!(why.contains("in the bin already"), "{why}");
    assert!(chat.exists() && got.notes.is_empty());
}

#[cfg(windows)]
#[test]
fn antigravity_looks_at_the_lock_again_before_the_first_move() {
    use std::os::windows::fs::OpenOptionsExt;
    let (mut b, chat) = agy_box("agy-late", "antigravity-cli");
    let lock = b.file(&format!("gemini/antigravity-cli/presence/{ID}.lock"), "");
    let held = Arc::new(Mutex::new(None));
    let keep = held.clone();
    b.seams.step = Some(Arc::new(move |s: &str| {
        if s == "fitted" {
            let f = fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&lock)
                .expect("held");
            *keep.lock().expect("lock") = Some(f);
        }
    }));
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert!(got.why.expect("why").contains("open in agy"));
    assert!(chat.exists() && b.names().is_empty());
}

// ------------------------------------------- what keeps a chat, nothing run

/// An agy of the test's own: a script that leaves a mark when it is run.
#[cfg(windows)]
fn fake_agy(b: &mut Sandbox) -> PathBuf {
    let exe = b.file("agy/agy.cmd", "@echo off\r\necho x>\"%~dp0ran.txt\"\r\n");
    b.places.agy = Some(exe);
    b.dir.join("agy/ran.txt")
}

#[cfg(windows)]
#[test]
fn antigravity_keeps_a_chat_a_queued_prompt_holds_and_runs_nothing() {
    let (mut b, chat) = agy_box("agy-queued", "antigravity-cli");
    let ran = fake_agy(&mut b);
    let job = job(&b, 1, ID, ",\"provider\":\"antigravity\"");
    let c = chat_of(Ai::Antigravity, ID, &chat);
    let got = shell::delete(&b.env, &b.seams, &b.places, &c, false, true);
    assert!(got.taken.why.expect("why").contains("#1 queued"));
    assert!(chat.exists() && b.names().is_empty() && !ran.exists());
    still_queued(&job);
}

#[cfg(windows)]
#[test]
fn antigravity_refuses_any_shape_but_agys_own_and_touches_nothing() {
    let (mut b, chat) = agy_box("agy-shape", "antigravity-cli");
    let ran = fake_agy(&mut b);
    let kept_as_is = |b: &Sandbox, id: &str, path: &Path, what: &str| {
        let got = b.run(Ai::Antigravity, id, path);
        assert!(!got.gone, "{what}: {got:?}");
        let why = got.why.expect("why");
        assert!(
            why.contains("not in a folder agy keeps its chats in - nothing deleted"),
            "{what}: {why}"
        );
    };
    // a home with no conversations folder
    let bare = b.file(
        &format!("gemini/antigravity/brain/{ID}/.system_generated/logs/transcript.jsonl"),
        "{}\n",
    );
    kept_as_is(&b, ID, &bare, "no conversations folder");
    kept_as_is(&b, OTHER, &chat, "an id that is not the folder");
    kept_as_is(&b, "", &chat, "no id at all");
    kept_as_is(&b, "*", &chat, "an id that is no GUID");
    kept_as_is(
        &b,
        ID,
        Path::new(r"C:\transcript.jsonl"),
        "a path too short for the layout",
    );
    let shallow = b.file(
        &format!("gemini/antigravity-cli/brain/{ID}/.system_generated/transcript.jsonl"),
        "{}\n",
    );
    kept_as_is(&b, ID, &shallow, "a transcript that is not in logs");
    assert!(chat.exists() && bare.exists() && shallow.exists());
    assert!(
        b.dir
            .join(format!("gemini/antigravity-cli/conversations/{ID}.db"))
            .exists()
    );
    assert!(b.names().is_empty() && !ran.exists());
}

#[cfg(windows)]
#[test]
fn antigravity_keeps_a_chat_whose_brain_folder_is_a_link() {
    let (mut b, chat) = agy_box("agy-link", "antigravity-cli");
    let ran = fake_agy(&mut b);
    let brain = b.dir.join(format!("gemini/antigravity-cli/brain/{ID}"));
    let away = b.dir.join("away");
    fs::rename(&brain, &away).expect("moved");
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(brain.components().collect::<PathBuf>())
        .arg(&away)
        .output()
        .expect("mklink");
    assert!(made.status.success(), "a junction");
    let got = b.run(Ai::Antigravity, ID, &chat);
    let why = got.why.clone().unwrap_or_default();
    let stayed = chat.exists()
        && b.dir
            .join(format!("gemini/antigravity-cli/conversations/{ID}.db"))
            .exists();
    // the junction off first, so no later removal goes through it
    let _ = fs::remove_dir(&brain);
    assert!(
        !got.gone && why.contains("reached through a link"),
        "{got:?}"
    );
    assert!(stayed && b.names().is_empty() && !ran.exists());
}

/// An open-tabs file of a window that is up: it names `ID` as a tab and
/// shows the title's label. What it was asked to close is counted.
fn a_window_with_the_chat(b: &mut Sandbox, label: &str, tabs: &str) -> Arc<Mutex<u32>> {
    b.file(
        "data/open-tabs/4242.json",
        &format!("{{\"window\":\"w\",\"labels\":[\"{label}\"],\"tabs\":[{tabs}]}}"),
    );
    b.seams.procs = Arc::new(|| {
        Some(vec![chatq_core::live::types::Proc {
            pid: 4242,
            parent: 1,
            name: "Code".into(),
            created: None,
        }])
    });
    let asked = Arc::new(Mutex::new(0));
    let seen = asked.clone();
    b.seams.asked = Some(Arc::new(move |_: &serde_json::Value| {
        *seen.lock().expect("asked") += 1;
    }));
    asked
}

#[test]
fn a_codex_delete_carries_no_tabs_and_asks_no_window() {
    let (mut b, chat) = codex_box("codex-tabs");
    let tab = format!("{{\"sessionId\":\"{ID}\",\"label\":\"t\",\"cwd\":\"c\"}}");
    let asked = a_window_with_the_chat(&mut b, "t", &tab);
    let c = chat_of(Ai::Codex, ID, &chat);
    let got = shell::delete(&b.env, &b.seams, &b.places, &c, false, true);
    assert!(got.taken.gone, "{:?}", got.taken);
    assert!(got.tabs.is_empty() && got.left.is_empty(), "{:?}", got.tabs);
    assert_eq!(*asked.lock().expect("asked"), 0);
}

#[test]
fn a_chat_with_no_title_asks_no_window_to_close_it() {
    let (mut b, chat) = claude_box("claude-untitled");
    let asked = a_window_with_the_chat(&mut b, "Claude Code", "");
    let c = Chat {
        ai: Ai::Claude,
        id: ID,
        path: &chat,
        title: "",
    };
    let got = shell::delete(&b.env, &b.seams, &b.places, &c, false, true);
    assert!(got.taken.gone, "{:?}", got.taken);
    assert!(got.left.is_empty(), "{:?}", got.left);
    assert_eq!(*asked.lock().expect("asked"), 0);
}

// ------------------------------------------- the leftovers, and the archive

#[test]
fn claude_leftover_folders_go_through_the_bin_too() {
    let (b, chat) = claude_box("claude-leftovers");
    let history = b.file(&format!("claude/file-history/{ID}/a"), "x");
    let env = b.file(&format!("claude/session-env/{ID}/a"), "x");
    assert!(b.run(Ai::Claude, ID, &chat).gone);
    assert!(!history.exists() && !env.exists());
    // beside the chat, file-history and session-env
    let folders = b.names().iter().filter(|n| *n == ID).count();
    assert_eq!(folders, 3, "{:?}", b.names());
}

/// The live registry's one entry of the chat.
fn open_as(b: &mut Sandbox, status: &str, kind: &str, entrypoint: &str) {
    b.seams.alive = Some(Arc::new(|_| true));
    b.file(
        "claude/sessions/7.json",
        &format!(
            "{{\"pid\":7,\"sessionId\":\"{ID}\",\"status\":\"{status}\",\"kind\":\"{kind}\",\"entrypoint\":\"{entrypoint}\"}}"
        ),
    );
}

#[test]
fn an_archive_keeps_a_chat_that_is_open_or_at_work() {
    let tab = format!("{{\"sessionId\":\"{ID}\",\"label\":\"t\",\"cwd\":\"c\"}}");
    let cases = [
        (
            "no-tab",
            "idle",
            "interactive",
            "claude-vscode",
            false,
            "cannot be told apart",
        ),
        (
            "busy",
            "busy",
            "interactive",
            "claude-vscode",
            false,
            "is working",
        ),
        (
            "busy-tab",
            "busy",
            "interactive",
            "claude-vscode",
            true,
            "is working",
        ),
        ("print-tab", "idle", "print", "", true, "is working"),
    ];
    for (name, status, kind, entrypoint, tabbed, want) in cases {
        let (mut b, chat) = claude_box(&format!("archive-{name}"));
        open_as(&mut b, status, kind, entrypoint);
        if tabbed {
            a_window_with_the_chat(&mut b, "t", &tab);
        }
        let c = chat_of(Ai::Claude, ID, &chat);
        let got = shell::archive_claude(&b.env, &b.seams, &c, false);
        assert!(!got.taken.gone, "{name}");
        let why = got.taken.why.expect("why");
        assert!(why.contains(want), "{name}: {why}");
        assert!(chat.exists() && b.names().is_empty(), "{name}");
        assert!(
            !b.dir.join(format!("data/archive/claude/{ID}")).exists(),
            "{name}"
        );
    }
}

#[test]
fn an_archive_with_drop_jobs_drops_the_prompt_then_archives() {
    let (b, chat) = claude_box("archive-drop");
    let job = job(&b, 1, ID, "");
    let c = chat_of(Ai::Claude, ID, &chat);
    let got = shell::archive_claude(&b.env, &b.seams, &c, true);
    assert!(got.taken.gone, "{:?}", got.taken);
    assert!(!chat.exists() && !job.exists());
    let manifest = format!("data/archive/claude/{ID}/manifest.json");
    assert!(b.dir.join(manifest).exists());
}

// ---------------------------------------------------------------- restore

use super::super::putaway;

/// An archive of `id` cut off part way: its manifest, naming the transcript
/// and the folder beside it, with `home` and `arch` the files each has.
fn cut_off(b: &Sandbox, id: &str, home: &[(String, &str)], arch: &[(String, &str)]) {
    for (rel, text) in home {
        b.file(&format!("claude/projects/p/{rel}"), text);
    }
    for (rel, text) in arch {
        b.file(&format!("data/archive/claude/{id}/files/{rel}"), text);
    }
    let from = b.dir.join("claude").join("projects").join("p");
    let manifest = serde_json::json!({
        "v": 1, "provider": "claude", "id": id, "title": "half", "group": "p",
        "archivedAt": "2026-12-01T00:00:00Z",
        "items": [
            { "from": from.join(format!("{id}.jsonl")), "stored": format!("files\\0-{id}.jsonl"), "transcript": true },
            { "from": from.join(id), "stored": format!("files\\1-{id}"), "transcript": false },
        ],
    });
    b.file(
        &format!("data/archive/claude/{id}/manifest.json"),
        &manifest.to_string(),
    );
}

fn only_archive(b: &Sandbox) -> putaway::Archived {
    let mut all = putaway::archived(&b.env, &|_| None);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0)
}

#[test]
fn a_restore_of_an_archive_cut_off_part_way_leaves_the_chat_whole() {
    let main = (format!("{ID}.jsonl"), "t");
    let side = (format!("{ID}/a.txt"), "a");
    let stored = (format!("0-{ID}.jsonl"), "t");
    let stored_side = (format!("1-{ID}/a.txt"), "a");
    let cases = [
        // the manifest written, nothing moved yet
        ("none", vec![main.clone(), side.clone()], vec![]),
        // the transcript moved, its folder not
        ("main", vec![side.clone()], vec![stored.clone()]),
        // copies made, the originals still there
        ("copied", vec![main, side], vec![stored, stored_side]),
    ];
    for (name, home, arch) in cases {
        let b = scratch(&format!("cut-{name}"));
        cut_off(&b, ID, &home, &arch);
        let row = only_archive(&b);
        assert_eq!(
            (row.id.as_str(), row.title.as_str(), row.provider.as_str()),
            (ID, "half", "claude")
        );
        let got = putaway::restore(&b.env, &b.seams, None, &row);
        assert_eq!(got, Ok(None), "{name}");
        assert_eq!(
            b.read(&format!("claude/projects/p/{ID}.jsonl")),
            "t",
            "{name}"
        );
        assert_eq!(
            b.read(&format!("claude/projects/p/{ID}/a.txt")),
            "a",
            "{name}"
        );
        assert!(
            !b.dir.join(format!("data/archive/claude/{ID}")).exists(),
            "{name}"
        );
    }
}

#[test]
fn a_restore_into_a_folder_that_is_there_says_what_stayed() {
    let b = scratch("cut-merge");
    cut_off(
        &b,
        ID,
        &[(format!("{ID}/a.txt"), "newer")],
        &[
            (format!("0-{ID}.jsonl"), "t"),
            (format!("1-{ID}/a.txt"), "old"),
            (format!("1-{ID}/sub/b.txt"), "only here"),
        ],
    );
    let got = putaway::restore(&b.env, &b.seams, None, &only_archive(&b));
    let note = got.expect("restored").expect("a note");
    assert!(note.contains("not put back"), "{note}");
    assert_eq!(
        b.read(&format!("claude/projects/p/{ID}/sub/b.txt")),
        "only here"
    );
    assert_eq!(b.read(&format!("claude/projects/p/{ID}/a.txt")), "newer");
    let kept = format!("data/archive/claude/{ID}/files/1-{ID}/a.txt");
    assert_eq!(b.read(&kept), "old");
}

/// A codex of the test's own: what it was told, and in which home.
fn fake_codex(b: &Sandbox) -> PathBuf {
    if cfg!(windows) {
        return b.file(
            "fake/codex.cmd",
            "@echo off\r\n>>\"%~dp0ran.txt\" echo %*\r\n>>\"%~dp0ran.txt\" echo %CODEX_HOME%\r\n",
        );
    }
    let exe = b.file(
        "fake/codex",
        "#!/bin/sh\necho \"$*\" >>\"$(dirname \"$0\")/ran.txt\"\necho \"$CODEX_HOME\" >>\"$(dirname \"$0\")/ran.txt\"\n",
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).expect("mode");
    }
    exe
}

#[test]
fn a_codex_archive_and_restore_go_to_the_rollouts_own_home() {
    let mut b = scratch("codex-away");
    let chat = b.file(
        &format!("acct2/sessions/2026/12/01/rollout-2026-12-01T10-00-00-{ID}.jsonl"),
        "{\"type\":\"session_meta\",\"payload\":{}}\n",
    );
    let exe = fake_codex(&b);
    let home = b.dir.join("acct2");
    let c = chat_of(Ai::Codex, ID, &chat);
    let got = putaway::archive_codex(&b.env, &b.seams, Some(&exe), &c, "g", false);
    assert!(got.taken.gone, "{:?}", got.taken);
    let manifest = format!("data/archive/codex/{ID}/manifest.json");
    assert!(b.dir.join(&manifest).exists());
    // whatever the home is by now
    b.env.env.codex_home = b.dir.join("elsewhere");
    let row = only_archive(&b);
    assert_eq!((row.id.as_str(), row.provider.as_str()), (ID, "codex"));
    assert_eq!(row.home, home);
    let back = putaway::restore(&b.env, &b.seams, Some(&exe), &row);
    assert_eq!(back, Ok(None));
    assert!(!b.dir.join(&manifest).exists());
    let ran = b.read("fake/ran.txt");
    let ran: Vec<&str> = ran.lines().map(str::trim).collect();
    let home = home.to_string_lossy();
    assert_eq!(
        ran,
        [
            format!("archive {ID}").as_str(),
            &*home,
            format!("unarchive {ID}").as_str(),
            &*home
        ]
    );
}

#[test]
fn the_archive_lists_the_asked_homes_rollouts_alone() {
    let b = scratch("codex-listed");
    let name = |id: &str| format!("archived_sessions/rollout-2026-12-01T10-00-00-{id}.jsonl");
    b.file(&format!("codex/{}", name(ID)), "{}\n");
    b.file(&format!("acct2/{}", name(OTHER)), "{}\n");
    let row = only_archive(&b);
    assert_eq!(row.id, ID);
    assert_eq!(row.home, b.env.env.codex_home);
}

// ------------------------------------------------- agy's own entry, after

/// The index with a row for `chat` and one for another.
#[cfg(windows)]
fn indexed(b: &Sandbox, chat: &Path) {
    b.file(
        "data/chat-index.csv",
        &format!(
            "\"Path\",\"Id\"\r\n\"{}\",\"{ID}\"\r\n\"other\",\"{OTHER}\"\r\n",
            chat.display()
        ),
    );
}

/// An agy of the test's own: its arguments kept, `then` the rest of it.
#[cfg(windows)]
fn agy_that(b: &mut Sandbox, then: &str) -> PathBuf {
    let exe = b.file(
        "agy/agy.cmd",
        &format!("@echo off\r\n>\"%~dp0ran.txt\" echo %*\r\n{then}\r\n"),
    );
    b.places.agy = Some(exe);
    b.dir.join("agy/ran.txt")
}

#[cfg(windows)]
fn args_of(ran: &Path) -> String {
    let text = fs::read_to_string(ran).expect("agy ran");
    text.replace('"', "").trim().to_string()
}

#[cfg(windows)]
#[test]
fn antigravity_has_agy_drop_its_entry_once_the_files_are_binned() {
    let (mut b, chat) = agy_box("agy-clean", "antigravity-cli");
    let ran = agy_that(&mut b, "exit /b 0");
    indexed(&b, &chat);
    let last = b.file(
        "gemini/antigravity-cli/cache/last_conversations.json",
        "{\"a\":1}",
    );
    let other = b.file(
        &format!("gemini/antigravity-cli/brain/{OTHER}/.system_generated/logs/transcript.jsonl"),
        "{}\n",
    );
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert_eq!((got.gone, got.notes), (true, Vec::<String>::new()));
    assert_eq!(args_of(&ran), format!("conversations clean --yes {ID}"));
    let index = b.read("data/chat-index.csv");
    assert!(!index.contains(ID) && index.contains(OTHER), "{index}");
    assert!(b.read("data/rewritten.txt").contains(ID));
    assert!(other.exists());
    assert_eq!(fs::read_to_string(last).expect("kept"), "{\"a\":1}");
    let db = format!("gemini/antigravity-cli/conversations/{OTHER}.db");
    assert!(b.dir.join(db).exists());
}

#[cfg(windows)]
#[test]
fn antigravity_says_a_failed_clean_without_agys_words() {
    let (mut b, chat) = agy_box("agy-failed", "antigravity-cli");
    agy_that(
        &mut b,
        "echo error: someone@agy-marker.example 1>&2\r\nexit /b 2",
    );
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert!(got.gone && !chat.exists(), "{got:?}");
    assert_eq!(
        got.notes,
        ["agy may still list it: it did not drop its own entry"]
    );
    let data = b.dir.join("data");
    for f in fs::read_dir(&data).expect("data").flatten() {
        let text = fs::read(f.path()).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&text).contains("agy-marker"));
    }
}

#[cfg(windows)]
#[test]
fn antigravity_takes_a_chat_agy_no_longer_has() {
    let (mut b, chat) = agy_box("agy-gone", "antigravity-cli");
    for x in ["db", "db-wal"] {
        let db = format!("gemini/antigravity-cli/conversations/{ID}.{x}");
        fs::remove_file(b.dir.join(db)).expect("no database");
    }
    let ran = agy_that(&mut b, "echo conversation not found 1>&2\r\nexit /b 1");
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert_eq!((got.gone, got.notes), (true, Vec::<String>::new()));
    assert!(ran.exists() && !chat.exists());
}

#[cfg(windows)]
#[test]
fn antigravity_keeps_a_chat_whose_lock_cannot_be_looked_at() {
    let (mut b, chat) = agy_box("agy-unsure", "antigravity-cli");
    let ran = agy_that(&mut b, "exit /b 0");
    let lock = format!("gemini/antigravity-cli/presence/{ID}.lock");
    fs::create_dir_all(b.dir.join(lock)).expect("a folder for a lock");
    let got = b.run(Ai::Antigravity, ID, &chat);
    let why = got.why.expect("why");
    assert!(why.contains("could not tell whether agy has"), "{why}");
    assert!(why.contains("open - nothing deleted"), "{why}");
    assert!(chat.exists() && b.names().is_empty() && !ran.exists());
}

#[cfg(windows)]
#[test]
fn antigravity_keeps_a_chat_whose_folder_stays_and_takes_it_the_next_time() {
    let (mut b, chat) = agy_box("agy-folder", "antigravity-cli");
    let ran = agy_that(&mut b, "exit /b 0");
    indexed(&b, &chat);
    let bin = b.seams.bin.clone();
    let real = bin.clone();
    b.seams.bin = Arc::new(move |p: &Path, roots: &[&Path]| {
        if p.ends_with(ID) {
            return Err(io::Error::other("held"));
        }
        bin(p, roots)
    });
    let got = b.run(Ai::Antigravity, ID, &chat);
    let why = got.why.expect("why");
    assert!(!got.gone && chat.exists() && !ran.exists(), "{why}");
    assert!(why.contains("folder stays"), "{why}");
    assert!(why.contains("database is in the bin"), "{why}");
    assert!(b.read("data/chat-index.csv").contains(ID));
    b.seams.bin = real;
    let again = b.run(Ai::Antigravity, ID, &chat);
    assert!(again.gone && !chat.exists() && ran.exists(), "{again:?}");
    assert!(!b.read("data/chat-index.csv").contains(ID));
}

#[cfg(windows)]
#[test]
fn antigravity_takes_a_folder_with_a_read_only_file() {
    let (mut b, chat) = agy_box("agy-readonly", "antigravity-cli");
    agy_that(&mut b, "exit /b 0");
    let ro = b.file(
        &format!("gemini/antigravity-cli/brain/{ID}/.system_generated/ro.txt"),
        "x",
    );
    let mut perm = fs::metadata(&ro).expect("meta").permissions();
    perm.set_readonly(true);
    fs::set_permissions(&ro, perm.clone()).expect("read-only");
    let got = b.run(Ai::Antigravity, ID, &chat);
    // the bin is a folder here, so the file is to be had there
    let binned = b.names().iter().position(|n| n == ID).expect("binned");
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    let moved = b
        .dir
        .join(format!("bin/{binned}-{ID}/.system_generated/ro.txt"));
    fs::set_permissions(moved, perm).expect("writable again");
    assert_eq!((got.gone, got.notes), (true, Vec::<String>::new()));
    assert!(!ro.exists());
}

/// A hub of the test's own, answering one call with `status`; what it was
/// sent.
#[cfg(windows)]
fn fake_hub(b: &Sandbox, status: &'static str) -> std::thread::JoinHandle<String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    hub_file(b, port);
    std::thread::spawn(move || {
        let (mut s, _) = listener.accept().expect("accept");
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        while !String::from_utf8_lossy(&got).contains("cascadeId") {
            let n = s.read(&mut buf).expect("read");
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        write!(s, "HTTP/1.1 {status}\r\nContent-Length: 2\r\n\r\n{{}}").expect("answer");
        String::from_utf8_lossy(&got).into_owned()
    })
}

#[cfg(windows)]
fn hub_file(b: &Sandbox, port: u16) {
    b.file(
        &format!("gemini/antigravity/daemon/hub_{port}.json"),
        &format!(
            "{{\"subclientType\":\"hub\",\"pid\":{},\"httpPort\":{port},\"csrfToken\":\"tok\"}}",
            std::process::id()
        ),
    );
}

#[cfg(windows)]
#[test]
fn a_sidebar_chat_the_hub_does_not_drop_is_deleted_and_said() {
    for name in ["500", "dead"] {
        let (mut b, chat) = agy_box(&format!("agy-hub-{name}"), "antigravity");
        let ran = agy_that(&mut b, "exit /b 0");
        let served = if name == "500" {
            Some(fake_hub(&b, "500 Internal Server Error"))
        } else {
            // a port nobody listens on any more
            let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            hub_file(&b, l.local_addr().expect("addr").port());
            None
        };
        let got = b.run(Ai::Antigravity, ID, &chat);
        if let Some(t) = served {
            t.join().expect("served");
        }
        assert!(got.gone && !chat.exists(), "{name}: {got:?}");
        assert_eq!(
            got.notes,
            ["the Antigravity sidebar may still list it: it did not drop its own entry"],
            "{name}"
        );
        assert!(!ran.exists(), "{name}");
    }
}

#[cfg(windows)]
#[test]
fn a_sidebar_chat_with_no_hub_is_dropped_by_agy() {
    let (mut b, chat) = agy_box("agy-nohub", "antigravity");
    let ran = agy_that(&mut b, "exit /b 0");
    let got = b.run(Ai::Antigravity, ID, &chat);
    assert_eq!((got.gone, got.notes), (true, Vec::<String>::new()));
    assert_eq!(
        args_of(&ran),
        format!("--app_data_dir=antigravity conversations clean --yes {ID}")
    );
}

#[test]
fn a_restore_replaces_a_windows_stub_but_never_messages() {
    let message =
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"written since\"}}\n";
    let stub = format!("{{\"type\":\"ai-title\",\"aiTitle\":\"t\",\"sessionId\":\"{ID}\"}}\n");
    for (name, since, back) in [("stub", stub.as_str(), true), ("messages", message, false)] {
        let (b, chat) = claude_box(&format!("restore-{name}"));
        let was = fs::read_to_string(&chat).expect("chat");
        let history = b.file(&format!("claude/file-history/{ID}/a"), "x");
        let c = chat_of(Ai::Claude, ID, &chat);
        assert!(
            shell::archive_claude(&b.env, &b.seams, &c, false)
                .taken
                .gone
        );
        assert!(!chat.exists() && !history.exists(), "{name}");
        let row = only_archive(&b);
        assert_eq!((row.id.as_str(), row.provider.as_str()), (ID, "claude"));
        fs::write(&chat, since).expect("written back");
        let got = putaway::restore(&b.env, &b.seams, None, &row);
        let dir = b.dir.join(format!("data/archive/claude/{ID}"));
        if back {
            assert_eq!(got, Ok(None), "{name}");
            assert_eq!(fs::read_to_string(&chat).expect("back"), was);
            assert!(history.exists() && !dir.exists(), "{name}");
            let tombs = fs::read_to_string(b.dir.join("data/rewritten.txt")).unwrap_or_default();
            assert!(!tombs.contains(ID), "{tombs}");
        } else {
            let why = got.expect_err("kept");
            assert!(why.contains("Kept in the archive"), "{why}");
            assert_eq!(fs::read_to_string(&chat).expect("there"), since);
            assert!(!history.exists() && dir.join("manifest.json").exists());
        }
    }
}
