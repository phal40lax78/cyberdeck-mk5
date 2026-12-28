//! chatqd, the native watcher (SPEC). `chatqd version --root <R>` answers the
//! launcher's preflight; `chatqd watch …` is the watcher; `chatqd vector …`
//! answers the live contract checks (SPEC 6.1); `chatqd run …` starts and
//! tracks runs (commands that outlive the chat); `chatqd push` sends the
//! phone's browser an alert PowerShell made; `chatqd job` writes a job for
//! the shell's chatq; `chatqd outbox` sends the alerts in data/outbox;
//! `chatqd pair` takes a step of pairing a phone; `chatqd phone` reads and
//! saves the phone setup window's settings.
//!
//! A library, for two programs: chatqd itself (main.rs), which a Mac runs and
//! the tests here start, and the one Windows exe (native/overlay), which is
//! the watcher when `wants` says so.

#![deny(unsafe_op_in_unsafe_fn)]

// the probe's CLIs; watch/lane.rs uses them
#[allow(dead_code)]
mod cli;
#[cfg(test)]
mod fakecli;
// the hooks' two arms: Windows only (native/SPEC.md 5.5.1)
#[cfg(windows)]
mod hooks;
mod http;
mod jobcli;
// the outbox's sender, a one-shot
mod outboxcli;
// the dying pages: a push that writes no file (watch's panic and respawn)
mod pager;
// pairing a phone, a one-shot
mod paircli;
// the setup window's read, save and devices, a one-shot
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

use chatq_core::launch::{TARGET, read_loader_version};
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
                    | "vector"
                    | "run"
                    | "push"
                    | "job"
                    | "outbox"
                    | "pair"
                    | "phone"
                    | "ask-hook"
                    | "permit"
                    | "permit-hook"
                    | "checkpoint-hook"
            )
        )
}

/// The whole program, on this process's own arguments.
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") => version(&args[1..]),
        Some("watch") => match watch::Args::parse(&args[1..]) {
            Some(a) => {
                // PowerShell's nohup start gives it none on a Mac
                sys::own_session();
                watch::run(a)
            }
            None => ExitCode::from(USAGE),
        },
        Some("vector") => vector::run(&args[1..]),
        Some("push") => pushcli::run(&args[1..]),
        Some("job") => jobcli::run(&args[1..]),
        Some("outbox") => outboxcli::run(&args[1..]),
        Some("pair") => paircli::run(&args[1..]),
        Some("phone") => phonecli::run(&args[1..]),
        // the answer's own code, which can be a command's (`wait`): past what
        // ExitCode holds
        Some("run") => std::process::exit(runs::run(&args[1..])),
        // Claude Code's hook and MCP server (native/SPEC.md 5.5.1, 5.5.2): on
        // another target the hook leaves the dialog alone and the server
        // is a failed one
        #[cfg(windows)]
        Some("ask-hook") => hooks::ask_hook(&args[1..]),
        #[cfg(windows)]
        Some("permit") => hooks::permit(&args[1..]),
        #[cfg(windows)]
        Some("permit-hook") => hooks::permit_hook(&args[1..]),
        // off Windows it is an unknown word: 64, and no command names it there
        #[cfg(windows)]
        Some("checkpoint-hook") => hooks::checkpoint_hook(&args[1..]),
        #[cfg(not(windows))]
        Some("ask-hook" | "permit-hook") => ExitCode::SUCCESS,
        _ => ExitCode::from(USAGE),
    }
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
    use super::wants;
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
            "vector",
            "run",
            "push",
            "job",
            "outbox",
            "pair",
            "phone",
            "ask-hook",
            "permit",
            "permit-hook",
            "checkpoint-hook",
        ] {
            assert!(wants(panel, Some(word)), "{word}");
        }
        assert!(!wants(panel, Some("C:/data")));
        assert!(!wants(panel, None));
        // a copy set aside by a later install, which nothing starts
        assert!(!wants(Path::new("C:/bin/chatqd.old-1.exe"), None));
    }
}
