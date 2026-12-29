//! When a Codex rollout reads as at work, by its records, its time and who
//! holds it.

use super::*;
use chrono::{DateTime, Utc};
use std::fs;

const WRITING: &str = "Codex is writing to it - archive it once the turn ends";

fn ago(secs: u64) -> String {
    DateTime::<Utc>::from(SystemTime::now() - Duration::from_secs(secs)).to_rfc3339()
}

fn event(secs: u64, payload: &str) -> String {
    format!(
        "{{\"timestamp\":\"{}\",\"type\":\"event_msg\",\"payload\":{payload}}}\n",
        ago(secs)
    )
}

fn started(secs: u64) -> String {
    event(secs, "{\"type\":\"task_started\",\"turn_id\":\"t\"}")
}

fn ended(secs: u64, how: &str) -> String {
    event(secs, &format!("{{\"type\":\"{how}\",\"turn_id\":\"t\"}}"))
}

struct Rollout {
    path: PathBuf,
}

impl Rollout {
    fn new(name: &str, text: &str) -> Rollout {
        let path =
            std::env::temp_dir().join(format!("chatq-busy-{}-{name}.jsonl", std::process::id()));
        fs::write(&path, text).expect("written");
        Rollout { path }
    }

    fn busy(&self) -> Option<&'static str> {
        codex_busy(&self.path, SystemTime::now())
    }

    /// as its codex does: open to write, shared
    fn held(&self) -> Option<&'static str> {
        let _codex = fs::OpenOptions::new()
            .append(true)
            .open(&self.path)
            .expect("held");
        self.busy()
    }
}

impl Drop for Rollout {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[test]
fn a_record_just_written_is_busy_and_a_file_only_touched_is_not() {
    let now = Rollout::new("now", &event(0, "{\"type\":\"agent_message\"}"));
    assert_eq!(now.busy(), Some(WRITING));
    let touched = Rollout::new("touched", &event(3600, "{\"type\":\"agent_message\"}"));
    assert_eq!(touched.busy(), None);
}

#[cfg(windows)]
#[test]
fn an_open_turn_is_busy_only_while_a_codex_holds_the_rollout() {
    let open = Rollout::new("open", &(ended(900, "task_complete") + &started(600)));
    assert!(open.held().expect("busy").contains("turn"));
    assert_eq!(open.busy(), None);
}

#[test]
fn a_turn_that_ended_or_was_aborted_is_not_busy() {
    for how in ["task_complete", "turn_aborted"] {
        let done = Rollout::new(how, &(started(600) + &ended(540, how)));
        assert_eq!(done.held(), None, "{how}");
    }
    // an older one a killed codex left open, then a later one that ended
    let later = Rollout::new(
        "later",
        &(started(900) + &started(600) + &ended(540, "task_complete")),
    );
    assert_eq!(later.held(), None);
}

#[test]
fn a_quoted_record_is_no_turn() {
    let quoted = Rollout::new(
        "quoted",
        &event(
            600,
            "{\"type\":\"agent_message\",\"message\":\"{\\\"type\\\":\\\"task_started\\\"}\"}",
        ),
    );
    assert_eq!(quoted.held(), None);
}

#[test]
fn a_turn_silent_for_half_a_day_is_a_killed_codex() {
    let stale = Rollout::new("stale", &started(13 * 3600));
    fs::OpenOptions::new()
        .append(true)
        .open(&stale.path)
        .and_then(|f| f.set_modified(SystemTime::now() - Duration::from_secs(13 * 3600)))
        .expect("aged");
    assert_eq!(stale.held(), None);
}

/// The look reads the last MiB: a start before it is not seen.
#[test]
fn a_start_before_the_tail_is_not_seen() {
    let filler = event(600, "{\"type\":\"agent_message\"}");
    let text = started(900) + &filler.repeat((1 << 20) / filler.len() + 10);
    let long = Rollout::new("long", &text);
    assert_eq!(long.held(), None);
}

/// Into a folder that is at home again: what is missing moves, what is the
/// same bytes counts as back, and what differs stays in the archive.
#[test]
fn restore_merges_into_a_folder_and_writes_over_nothing() {
    let root = std::env::temp_dir().join(format!("chatq-restore-{}", std::process::id()));
    let (from, to) = (root.join("arch"), root.join("home"));
    for (dir, name, text) in [
        (&from, "same.txt", "s"),
        (&from, "newer.txt", "old"),
        (&from, "sub/only.txt", "o"),
        (&to, "same.txt", "s"),
        (&to, "newer.txt", "new"),
    ] {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().expect("a parent")).expect("made");
        fs::write(p, text).expect("written");
    }
    let read = |p: PathBuf| fs::read_to_string(p).ok();
    assert!(!super::super::archive::restore_item(&from, &to));
    assert_eq!(read(to.join("sub/only.txt")).as_deref(), Some("o"));
    assert_eq!(read(to.join("newer.txt")).as_deref(), Some("new"));
    assert_eq!(read(from.join("newer.txt")).as_deref(), Some("old"));
    assert!(!from.join("same.txt").exists() && !from.join("sub").exists());
    fs::remove_file(from.join("newer.txt")).expect("gone");
    assert!(super::super::archive::restore_item(&from, &to));
    assert!(!from.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_rollouts_home_is_the_folder_over_its_sessions() {
    let home = |p: &str| codex_home_of(Path::new(p)).map(Path::to_path_buf);
    let want = Some(PathBuf::from("/acct2/.codex"));
    assert_eq!(
        home("/acct2/.codex/sessions/2026/09/20/rollout-x.jsonl"),
        want
    );
    assert_eq!(
        home("/acct2/.codex/archived_sessions/2026/09/20/rollout-x.jsonl"),
        want
    );
    assert_eq!(home("/acct2/.codex/rollout-x.jsonl"), None);
    assert_eq!(home(""), None);
}
