//! The host's three native duties as [Live] does them (docs/m7-spec.md 3.3,
//! 4.2, 5.4): the stray sweep's lines, the block scan's reads and its failure
//! line, and the auto scan's wiring. What each reads is pinned in chatq-core;
//! what is pinned here is the words chatqd.log and watcher.log get.

use super::*;
use crate::seams::Seams;
use crate::watch::Args;
use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::stray::Sweep;
use chatq_core::time::Flavour;
use std::fs;

fn ctx(name: &str) -> Ctx {
    let r = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/chatqd-duties")
        .join(name);
    let _ = fs::remove_dir_all(&r);
    fs::create_dir_all(&r).unwrap();
    let root = std::path::absolute(r)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    Ctx {
        p: Paths::new(&root),
        pid: 4242,
        fl: Flavour::Core,
        culture: Culture::invariant(),
        seams: Seams::default(),
        args: Args {
            root,
            script: "x.ps1".into(),
            ps: "pwsh".into(),
            culture: None,
        },
    }
}

fn log(c: &Ctx, name: &str) -> String {
    fs::read_to_string(c.p.log_dir().join(name)).unwrap_or_default()
}

#[test]
fn a_sweep_that_removed_something_says_so_in_the_watcher_log() {
    let c = ctx("sweep-removed");
    let s = Sweep {
        removed: vec!["a.png".into(), "pasted".into()],
        stopped: None,
    };
    stray_lines(&c, &s);
    let w = log(&c, "watcher.log");
    assert!(
        w.trim_end()
            .ends_with("removed 2 stray file(s) and folder(s) from data/queue"),
        "{w}"
    );
    assert_eq!(w.lines().count(), 1, "{w}");
    assert!(log(&c, "chatqd.log").is_empty());
}

#[test]
fn a_sweep_that_stopped_says_why_in_chatqd_log_alone() {
    let c = ctx("sweep-stopped");
    let s = Sweep {
        removed: Vec::new(),
        stopped: Some("a prompt could not be read"),
    };
    stray_lines(&c, &s);
    let d = log(&c, "chatqd.log");
    assert!(
        d.trim_end()
            .ends_with("stray sweep stopped: a prompt could not be read"),
        "{d}"
    );
    assert!(log(&c, "watcher.log").is_empty(), "PowerShell is silent");
}

#[test]
fn a_sweep_that_took_nothing_says_nothing() {
    let c = ctx("sweep-none");
    // no data/queue at all, then one with nothing a day old in it
    let mut h = Live::new(&c);
    h.stray_sweep();
    fs::create_dir_all(c.p.queue_dir()).unwrap();
    fs::write(c.p.queue_dir().join("pasted.png"), "x").unwrap();
    h.stray_sweep();
    assert!(log(&c, "watcher.log").is_empty());
    assert!(log(&c, "chatqd.log").is_empty());
    assert!(c.p.queue_dir().join("pasted.png").exists(), "not a day old");
}

/// A claude home with one transcript whose last record is a limit hit
/// `resets_at` says ends at that text, written now.
fn limited_home(c: &Ctx, resets_at: &str) -> String {
    let home = c.p.root.clone() + "/claude-home";
    let dir = Path::new(&home).join("projects").join("p1");
    fs::create_dir_all(&dir).unwrap();
    let at = Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ");
    let line = format!(
        "{{\"type\":\"assistant\",\"timestamp\":\"{at}\",\"quotaLimits\":{{\"status\":\"rejected\",\"resetsAt\":{resets_at},\"rateLimitType\":\"five_hour\"}}}}\n"
    );
    fs::write(dir.join("s.jsonl"), line).unwrap();
    home
}

#[test]
fn a_block_scan_takes_the_limit_and_stamps_the_lane() {
    let c = ctx("block-ok");
    let reset = Utc::now().timestamp() + 3600;
    let home = limited_home(&c, &reset.to_string());
    let job = json!({"id": "j1", "provider": "claude", "home": home});
    let ln = lane(&job);
    assert!(!ln.is_empty());
    let mut w = WatchState::default();
    Live::new(&c).block_scan(&job, &mut w).unwrap();
    let (_, b) = w
        .blocked
        .iter()
        .find(|(k, _)| ieq(k, &ln))
        .expect("a limit");
    assert_eq!(b.until.timestamp(), reset);
    assert_eq!(b.kind, json!("five_hour"));
    assert_eq!(b.source, json!("transcript"));
    assert!(b.at.is_some(), "the record's time, for the history rule");
    assert!(w.scanned_at.date(&ln).is_some());
    assert!(log(&c, "chatqd.log").is_empty());
}

#[test]
fn a_block_scan_with_no_limit_only_stamps_the_lane() {
    let c = ctx("block-none");
    let home = c.p.root.clone() + "/empty-home";
    fs::create_dir_all(&home).unwrap();
    let job = json!({"id": "j1", "provider": "claude", "home": home});
    let mut w = WatchState::default();
    Live::new(&c).block_scan(&job, &mut w).unwrap();
    assert!(w.blocked.is_empty());
    assert!(w.scanned_at.date(&lane(&job)).is_some());
}

#[test]
fn a_block_scan_that_threw_logs_and_leaves_the_stamp_unset() {
    let c = ctx("block-err");
    // a reset PowerShell's [int64] cast refuses
    let home = limited_home(&c, "\"soon\"");
    let job = json!({"id": "j1", "provider": "claude", "home": home});
    let ln = lane(&job);
    let mut w = WatchState::default();
    let r = Live::new(&c).block_scan(&job, &mut w);
    let why = r.expect_err("the read threw");
    let d = log(&c, "chatqd.log");
    assert!(
        d.trim_end().ends_with(&format!("block scan {ln}: {why}")),
        "{d}"
    );
    assert_eq!(w.scanned_at.date(&ln), None);
    assert!(w.blocked.is_empty());
}

const SID: &str = "01010101-0b0b-40b0-80b0-0b0b0b0b0001";

/// A chat a limit cut off ten minutes ago, with the scan on.
fn cut_off_chat(c: &Ctx, claude_home: &Path) {
    let now = Utc::now();
    let since = chatq_core::time::stamp_utc(now - chrono::Duration::hours(1));
    fs::create_dir_all(&c.p.data).unwrap();
    fs::write(c.p.config(), r#"{"autoContinue":"on"}"#).unwrap();
    fs::write(
        c.p.auto_state(),
        format!(r#"{{"v":1,"since":"{since}","chats":{{}},"streak":{{}}}}"#),
    )
    .unwrap();
    let proj = Path::new(&c.p.root).join("proj");
    fs::create_dir_all(&proj).unwrap();
    let cwd = proj.to_string_lossy().replace('\\', "\\\\");
    let at = (now - chrono::Duration::minutes(10)).format("%Y-%m-%dT%H:%M:%S%.3fZ");
    let resets = (now + chrono::Duration::minutes(10)).timestamp();
    let dir = claude_home.join("projects").join("grp");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(format!("{SID}.jsonl")),
        format!(
            "{{\"type\":\"user\",\"timestamp\":\"{at}\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"Fix the build\"}}}}\n\
             {{\"type\":\"assistant\",\"uuid\":\"u1\",\"timestamp\":\"{at}\",\"cwd\":\"{cwd}\",\"error\":\"rate_limit\",\"quotaLimits\":{{\"resetsAt\":{resets}}},\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"limit\"}}]}}}}\n"
        ),
    )
    .unwrap();
}

#[test]
fn an_auto_scan_queues_the_continue_in_the_watchers_words_once() {
    let c = ctx("auto-queued");
    let claude_home = Path::new(&c.p.root).join("claude");
    cut_off_chat(&c, &claude_home);
    let mut env = auto_env_in(&c, claude_home, PathBuf::from(&c.p.root));
    env.procs = Arc::new(|| Some(Vec::new()));
    env.alive = Some(Arc::new(|_| true));
    let mut h = Live::new(&c);
    h.auto_scan_in(&env);
    let w = log(&c, "watcher.log");
    assert!(
        w.contains("auto-continue: queued #") && w.trim_end().ends_with(" for 01010101 (scan)"),
        "{w}"
    );
    let jobs = get_jobs(&c.p.queue_dir(), c.fl, Zone::Local);
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0]["auto"], true);
    // the same cut-off again: a job is queued for it, so nothing more
    h.auto_scan_in(&env);
    assert_eq!(log(&c, "watcher.log").lines().count(), 1);
    assert_eq!(get_jobs(&c.p.queue_dir(), c.fl, Zone::Local).len(), 1);
    assert!(log(&c, "chatqd.log").is_empty());
}

#[test]
fn an_auto_scan_with_the_switch_off_does_nothing() {
    let c = ctx("auto-off");
    let claude_home = Path::new(&c.p.root).join("claude");
    cut_off_chat(&c, &claude_home);
    fs::write(c.p.config(), r#"{"autoContinue":"ask"}"#).unwrap();
    let mut env = auto_env_in(&c, claude_home, PathBuf::from(&c.p.root));
    env.procs = Arc::new(|| Some(Vec::new()));
    Live::new(&c).auto_scan_in(&env);
    assert!(log(&c, "watcher.log").is_empty());
    assert!(get_jobs(&c.p.queue_dir(), c.fl, Zone::Local).is_empty());
}

#[test]
fn an_auto_scan_that_cannot_read_the_process_table_logs_and_skips() {
    let c = ctx("auto-procs");
    let claude_home = Path::new(&c.p.root).join("claude");
    cut_off_chat(&c, &claude_home);
    let mut env = auto_env_in(&c, claude_home, PathBuf::from(&c.p.root));
    env.procs = Arc::new(|| None);
    Live::new(&c).auto_scan_in(&env);
    let w = log(&c, "watcher.log");
    assert!(
        w.trim_end()
            .ends_with("auto-continue: the process table could not be read"),
        "{w}"
    );
    assert!(get_jobs(&c.p.queue_dir(), c.fl, Zone::Local).is_empty());
}

#[test]
fn a_foreground_watcher_never_hands_over_on_the_restart_file() {
    let c = ctx("restart-foreground");
    fs::create_dir_all(c.p.restart().parent().unwrap()).unwrap();
    fs::write(c.p.restart(), "now").unwrap();
    let mut h = Live::new(&c);
    h.foreground = true;
    assert!(!h.take_restart());
    assert!(!h.restart_waiting());
    assert!(c.p.restart().exists(), "left for a watcher of its own");
    h.foreground = false;
    assert!(h.restart_waiting());
}

#[test]
fn an_antigravity_job_waits_on_the_overlays_figure_until_its_reset_and_a_minute() {
    let c = ctx("agy-block");
    let now = Utc::now();
    let reset = now + chrono::TimeDelta::days(3);
    let write = |limited: bool, stale: bool| {
        let v = serde_json::json!({"schema": 1, "header": {"usage": [{
            "provider": "Antigravity", "source": "live", "stale": stale,
            "at": now.timestamp_millis() - 120_000,
            "windows": [{"label": "week", "percent": 100,
                "resetsAt": reset.timestamp_millis(), "limited": limited}]
        }]}});
        fs::create_dir_all(c.p.overlay().parent().unwrap()).unwrap();
        fs::write(c.p.overlay(), v.to_string()).unwrap();
    };
    let job = serde_json::json!({"id": "ag-block", "seq": 9001, "provider": "antigravity"});

    write(true, false);
    let mut w = WatchState::default();
    block_scan_of(&c, &job, &mut w, now).unwrap();
    let (_, b) = w
        .blocked
        .iter()
        .find(|(k, _)| k == "antigravity")
        .expect("the lane is blocked");
    assert!((b.until - reset).num_seconds().abs() < 1);
    assert_eq!(b.kind, "weekly");
    assert!(w.scanned_at.date("antigravity").is_some());
    let due = gates::due_time(Some(b.until), None, None, &job, now, c.fl, Zone::Local);
    assert_eq!(due, Some(b.until + chrono::TimeDelta::seconds(60)));

    for (limited, stale) in [(true, true), (false, false)] {
        write(limited, stale);
        let mut w = WatchState::default();
        block_scan_of(&c, &job, &mut w, now).unwrap();
        assert!(w.blocked.is_empty(), "limited {limited} stale {stale}");
    }
}
