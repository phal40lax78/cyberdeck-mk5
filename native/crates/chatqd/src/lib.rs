//! chatqd, the native watcher (SPEC). `chatqd version --root <R>` answers the
//! launcher's preflight; `chatqd watch …` is the watcher; `chatqd vector …`
//! answers the live contract checks (SPEC 6.1); `chatqd run …` starts and
//! tracks runs (commands that outlive the chat); `chatqd push` sends the
//! phone's browser an alert; `chatqd outbox` sends the alerts in data/outbox;
//! `chatqd pair` takes a step of pairing a phone; `chatqd phone` reads and
//! saves the phone setup window's settings; `chatqd hub-run` and `chatqd
//! sidebar-run` are a run's own process where an Antigravity or a Codex
//! sidebar (Windows) holds the chat, `chatqd live-run` where a Claude chat is
//! open and at work, `chatqd offer-run` where another CLI's is open; `chatqd
//! tie` ends a run's CLI with a killed watcher on a Mac.
//!
//! A library, for two programs: chatqd itself (main.rs), which a Mac runs and
//! the tests here start, and the one Windows exe (native/overlay), which is
//! the watcher when `wants` says so.

#![deny(unsafe_op_in_unsafe_fn)]

// a run through the Codex sidebar, a process
#[cfg(windows)]
mod bridge;
// the probe's CLIs; watch/lane.rs uses them
#[allow(dead_code)]
pub mod claudecli;
mod cli;
// Copilot CLI's input box, typed into by a process of its own
mod copilotbox;
#[cfg(test)]
mod fakecli;
// the hooks' arms (native/SPEC.md 5.5.1): a Mac has the question's and a
// queued run's permission bridge; the rest are Windows'
#[cfg(any(windows, target_os = "macos"))]
mod hooks;
// a prompt offered to an open chat of another CLI, and that chat's hook
mod hooklivecli;
mod http;
// a run through an Antigravity server, a process
mod hubcli;
// chatnotify's side effects, for chatq-cli
pub mod notify;
// a prompt sent into an open chat, and its relay's hook
mod livecli;
// the outbox's sender, a one-shot
mod outboxcli;
// the dying pages: a push that writes no file (watch's panic and respawn)
mod pager;
// pairing a phone, a one-shot
mod paircli;
// the setup window's read, save, devices and ask, a one-shot
mod phonecli;
mod pushcli;
mod runs;
mod seams;
// chatq-send's transport and Env
mod send;
mod settled;
mod sys;
mod vector;
mod watch;

use chatq_core::launch::{TARGET, clear_fuse, read_loader_version};
use chatq_core::paths::Paths;
use std::process::ExitCode;

/// The compiled version, which build.rs holds equal to the loader's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Bad arguments: nothing a launcher builds, so only a person typing.
pub(crate) const USAGE: u8 = 64;

/// Whether this start of the one Windows exe is the watcher's: it was started
/// by the name chatqd, or with a word only the watcher has. `exe` is the
/// program's own path.
pub fn wants(exe: &std::path::Path, first: Option<&str>) -> bool {
    exe.file_stem()
        .is_some_and(|n| n.eq_ignore_ascii_case("chatqd"))
        || matches!(
            first,
            Some(
                "version"
                    | "watch"
                    | "unfuse"
                    | "vector"
                    | "run"
                    | "push"
                    | "outbox"
                    | "pair"
                    | "phone"
                    | "ask-hook"
                    | "permit"
                    | "permit-hook"
                    | "checkpoint-hook"
                    | "hub-run"
                    | "sidebar-run"
                    | "live-run"
                    | "live-hook"
                    | "offer-run"
                    | "offer-hook"
                    | "console-box"
                    | "tie"
            )
        )
}

/// The whole program, on this process's own arguments.
// Deferred: DEFERRED.md "Live-chat approvals on a Mac"
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") => version(&args[1..]),
        Some("watch") => match watch::Args::parse(&args[1..]) {
            Some(a) => {
                // a start by nohup alone gives it none on a Mac
                sys::own_session();
                watch::run(a)
            }
            None => ExitCode::from(USAGE),
        },
        Some("unfuse") => unfuse(&args[1..]),
        Some("vector") => vector::run(&args[1..]),
        Some("push") => pushcli::run(&args[1..]),
        Some("outbox") => outboxcli::run(&args[1..]),
        Some("pair") => paircli::run(&args[1..]),
        Some("phone") => phonecli::run(&args[1..]),
        // the answer's own code, which can be a command's (`wait`): past what
        // ExitCode holds
        Some("run") => std::process::exit(runs::run(&args[1..])),
        // Claude Code's hook and MCP server (native/SPEC.md 5.5.1, 5.5.2): on
        // another target the hook leaves the dialog alone and the server
        // is a failed one
        #[cfg(any(windows, target_os = "macos"))]
        Some("ask-hook") => hooks::ask_hook(&args[1..]),
        #[cfg(any(windows, target_os = "macos"))]
        Some("permit") => hooks::permit(&args[1..]),
        // a live chat's approval from the phone: Windows only
        #[cfg(windows)]
        Some("permit-hook") => hooks::permit_hook(&args[1..]),
        Some("live-run") => livecli::live_run(&args[1..]),
        Some("live-hook") => livecli::live_hook(),
        Some("offer-run") => hooklivecli::offer_run(&args[1..]),
        Some("offer-hook") => hooklivecli::offer_hook(&args[1..]),
        Some("console-box") => copilotbox::run(&args[1..]),
        // Windows has a job object for it
        #[cfg(unix)]
        Some("tie") => tie(&args[1..]),
        // off Windows it is an unknown word: 64, and no command names it there
        #[cfg(windows)]
        Some("checkpoint-hook") => hooks::checkpoint_hook(&args[1..]),
        // the run's own exit code, codex's where it ran headless: past what
        // ExitCode holds
        Some("hub-run") => std::process::exit(hubcli::hub_run(&args[1..])),
        #[cfg(windows)]
        Some("sidebar-run") => std::process::exit(bridge::sidebar_run(&args[1..])),
        // a live chat's approval is never held off Windows: the dialog stays
        #[cfg(not(windows))]
        Some("permit-hook") => ExitCode::SUCCESS,
        #[cfg(not(any(windows, target_os = "macos")))]
        Some("ask-hook") => ExitCode::SUCCESS,
        _ => ExitCode::from(USAGE),
    }
}

/// `chatqrun -Foreground` (chatq-cli): the watcher in the caller's process,
/// `ps` and `culture` the shell's that asked (empty and None: this machine's).
/// False where another watcher holds the lock; `held` runs once this one
/// does.
pub fn foreground(root: &str, ps: &str, culture: Option<String>, held: &mut dyn FnMut()) -> bool {
    let args = watch::Args {
        root: root.to_string(),
        script: Paths::new(root).loader().to_string_lossy().into_owned(),
        ps: if ps.is_empty() {
            watch::host_ps()
        } else {
            ps.to_string()
        },
        culture,
    };
    watch::foreground(args, held)
}

/// A blown fuse's phone alert, once per blown fuse ([watch::fuse_alert]).
pub fn fuse_alert(root: &str, version: &str) {
    watch::fuse_alert(root, version);
}

/// `unfuse --root R`: the strike fuse cleared, for the callers who ask for a
/// watcher by hand. 1 where fuse.json cannot be removed.
fn unfuse(args: &[String]) -> ExitCode {
    match args {
        [flag, root] if flag == "--root" => match clear_fuse(&Paths::new(root)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        _ => ExitCode::from(USAGE),
    }
}

/// `tie --pid P --start T`, as [sys::Tie] starts it. Never a pid that
/// signals more than one process's group.
#[cfg(unix)]
fn tie(args: &[String]) -> ExitCode {
    if let [p, pid, s, start] = args
        && (p.as_str(), s.as_str()) == ("--pid", "--start")
        && let (Ok(pid @ 2..), Ok(start)) = (pid.parse(), start.parse())
    {
        sys::hold(pid, start);
        return ExitCode::SUCCESS;
    }
    ExitCode::from(USAGE)
}

/// SPEC 4.2 preflight: the compiled version, never the one read, so the
/// launcher's comparison catches a mismatch; 2 when the scripts under
/// `--root` say otherwise, 3 when they cannot be read.
fn version(args: &[String]) -> ExitCode {
    let [flag, root] = args else {
        return ExitCode::from(USAGE);
    };
    if flag != "--root" {
        return ExitCode::from(USAGE);
    }
    let head = format!("chatqd {VERSION} {TARGET}");
    match read_loader_version(&Paths::new(root).loader()) {
        Some(v) if v == VERSION => {
            println!("{head}");
            ExitCode::SUCCESS
        }
        Some(v) => {
            println!("{head}: the scripts are {v}");
            ExitCode::from(2)
        }
        None => {
            println!("{head}: the scripts cannot be read");
            ExitCode::from(3)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{unfuse, wants};
    use chatq_core::launch::{fuse_blown, record_strike};
    use chatq_core::paths::Paths;

    /// The word the callers of a watcher asked for by hand run.
    #[test]
    fn unfuse_clears_a_blown_fuse() {
        let r = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-unfuse");
        let _ = std::fs::remove_dir_all(&r);
        let root = r.to_string_lossy().into_owned();
        let p = Paths::new(&root);
        std::fs::create_dir_all(p.native_dir()).unwrap();
        let now = chrono::Utc::now();
        for _ in 0..3 {
            record_strike(&p, "9.9.9", "start failed", None, now).unwrap();
        }
        assert!(fuse_blown(&p, "9.9.9", now));
        let _ = unfuse(&["--root".to_string(), root]);
        assert!(!fuse_blown(&p, "9.9.9", now));
    }
    use std::path::Path;

    #[test]
    fn the_watcher_by_its_name_or_by_one_of_its_words() {
        let panel = Path::new("C:/bin/chatq-overlay.exe");
        for name in ["chatqd.exe", "ChatQD.EXE", "chatqd"] {
            let exe = Path::new("C:/bin").join(name);
            assert!(wants(&exe, None), "{name}");
            assert!(wants(&exe, Some("C:/data")), "{name}");
        }
        for word in [
            "version",
            "watch",
            "unfuse",
            "vector",
            "run",
            "push",
            "outbox",
            "pair",
            "phone",
            "ask-hook",
            "permit",
            "permit-hook",
            "checkpoint-hook",
            "hub-run",
            "sidebar-run",
            "live-run",
            "live-hook",
            "offer-run",
            "offer-hook",
            "console-box",
            "tie",
        ] {
            assert!(wants(panel, Some(word)), "{word}");
        }
        assert!(!wants(panel, Some("C:/data")));
        assert!(!wants(panel, None));
        // a copy set aside by a later install, which nothing starts
        assert!(!wants(Path::new("C:/bin/chatqd.old-1.exe"), None));
    }
}
