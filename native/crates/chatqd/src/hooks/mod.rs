//! The hooks' arms (native/SPEC.md 5.5.1 to 5.5.3): `chatqd ask-hook`,
//! `chatqd permit` and `chatqd checkpoint-hook`, which Claude Code starts
//! with piped stdio. All run as a GUI-subsystem exe, so nothing here creates a window or touches a
//! console; stdout carries only what the arm writes with [write_stdout].

pub mod ask;
#[cfg(windows)]
pub mod checkpoint;
pub mod permit;
#[cfg(windows)]
pub mod permit_live;

use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
#[cfg(windows)]
use chatq_core::permitcli;
#[cfg(windows)]
use chatq_core::provider::Cli;
use chrono::Utc;
#[cfg(windows)]
use std::cell::Cell;
use std::io::{self, Read, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::OnceLock;

/// Bad arguments, as in main: claude reports a failed MCP server.
const USAGE: u8 = 64;

/// [read_stdin]'s ceiling: 64 KiB reads until EOF or
/// until this many bytes are held.
const STDIN_HOLD: usize = 262_144;

/// Where the panic hook writes: the arm's `<log dir>` and log name, set
/// once the arm has read its `--root`.
static PANIC_LOG: OnceLock<(PathBuf, &'static str)> = OnceLock::new();

/// The panic goes to the arm's log and nothing to stderr, which Claude
/// Code would read. Set before anything else in the arm.
fn quiet_panics() {
    panic::set_hook(Box::new(|info| log_line(&format!("hook: panic: {info}"))));
}

/// One line in the arm's log as the PowerShell hooks write it:
/// `[<pid>] <text>` with each run of CR and LF collapsed to one space.
pub fn log_line(text: &str) {
    if let Some((dir, name)) = PANIC_LOG.get() {
        let _ = add_log_line(dir, name, &log_text(std::process::id(), text), Utc::now());
    }
}

fn log_text(pid: u32, text: &str) -> String {
    let mut out = format!("[{pid}] ");
    let mut in_break = false;
    for c in text.chars() {
        if c == '\r' || c == '\n' {
            if !in_break {
                out.push(' ');
            }
            in_break = true;
        } else {
            in_break = false;
            out.push(c);
        }
    }
    out
}

/// `--root <R>` and nothing else, or the value of `flag` in `args`.
fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// `chatqd ask-hook --root <R>`. Exit 0 always: a bad argv, a panic or an
/// error leaves the dialog alone (4.2, "Exit 0, always").
pub fn ask_hook(args: &[String]) -> ExitCode {
    guarded(args, "ask.log", ask::run);
    ExitCode::SUCCESS
}

/// `chatqd permit-hook --root <R> [--provider codex|copilotcli]` (native/
/// SPEC.md 5.5.9). Exit 0 always, as
/// the question's: the PC's prompt stays whatever happens here.
#[cfg(windows)]
pub fn permit_hook(args: &[String]) -> ExitCode {
    // none is Claude's; a word this does not know holds nothing
    let cli = match flag_value(args, "--provider") {
        None => Some(Cli::Claude),
        Some(p) => permitcli::named(p),
    };
    if let Some(cli) = cli {
        guarded(args, "permit.log", |root| permit_live::run(root, cli));
    }
    ExitCode::SUCCESS
}

/// `chatqd checkpoint-hook --root <R> --session <id> --sub 0|1`. 0 for a
/// call handled, whatever came of it; 64 for a bad argv, a panic or a gate
/// that cannot be written, and the command then runs the PowerShell hook.
/// Never 2, which Claude Code takes as blocking feedback.
#[cfg(windows)]
pub fn checkpoint_hook(args: &[String]) -> ExitCode {
    let handled = Cell::new(false);
    guarded(args, "ask.log", |root| {
        let sub = match flag_value(args, "--sub") {
            Some("0") => false,
            Some("1") => true,
            _ => return,
        };
        if let Some(session) = flag_value(args, "--session") {
            handled.set(checkpoint::run(root, session, sub));
        }
    });
    if handled.get() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(USAGE)
    }
}

/// `run` over the `--root` in `args`, a panic in it caught and logged to `log`.
fn guarded(args: &[String], log: &'static str, run: impl FnOnce(&str)) {
    quiet_panics();
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        let Some(root) = flag_value(args, "--root") else {
            return;
        };
        let _ = PANIC_LOG.set((Paths::new(root).log_dir(), log));
        run(root);
    }));
}

/// `chatqd permit --root <R> --job <id> --run <run> [--wait <n>]`. 64 for a
/// bad argv; the loop's own end is 0.
pub fn permit(args: &[String]) -> ExitCode {
    quiet_panics();
    let (Some(root), Some(job), Some(run)) = (
        flag_value(args, "--root"),
        flag_value(args, "--job"),
        flag_value(args, "--run"),
    ) else {
        return ExitCode::from(USAGE);
    };
    let wait = match flag_value(args, "--wait").map(str::parse::<u32>) {
        None => 0,
        Some(Ok(w)) => w,
        Some(Err(_)) => return ExitCode::from(USAGE),
    };
    let _ = PANIC_LOG.set((Paths::new(root).log_dir(), "permit.log"));
    permit::run(root, job, run, wait)
}

/// A hook's stdin: 64 KiB reads until EOF or until
/// [STDIN_HOLD] bytes are held, UTF-8 with U+FFFD for a bad sequence, a
/// leading U+FEFF trimmed.
pub fn read_stdin() -> String {
    let mut held = Vec::new();
    let mut buf = vec![0u8; 65_536];
    let mut stdin = io::stdin().lock();
    while held.len() < STDIN_HOLD {
        match stdin.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => held.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&held);
    // TrimStart([char]0xFEFF) takes every leading one
    text.trim_start_matches('\u{feff}').to_string()
}

/// `bytes` as one `write_all` and one `flush` on stdout, as raw bytes.
pub fn write_stdout(bytes: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(bytes)?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn argv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_flag_takes_the_word_after_it() {
        let a = argv(&["--root", "R", "--job"]);
        assert_eq!(flag_value(&a, "--root"), Some("R"));
        assert_eq!(flag_value(&a, "--job"), None);
        assert_eq!(flag_value(&a, "--run"), None);
    }

    #[test]
    fn a_panic_in_the_arm_is_caught_and_goes_to_the_log_alone() {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-hooks-panic");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_string_lossy().into_owned();
        // the only test that sets PANIC_LOG, so this root is the one it holds
        guarded(&argv(&["--root", &root]), "ask.log", |_| {
            panic!("boom\nsecond line")
        });
        let _ = panic::take_hook();
        let log = std::fs::read_to_string(Paths::new(&root).log_dir().join("ask.log")).unwrap();
        assert!(log.contains("] hook: panic: panicked at "), "{log}");
        assert!(log.contains("boom second line"), "{log}");
        // only this test's lines: another test's panic on its own thread,
        // while the hook is set, lands in the same log
        assert_eq!(
            log.lines().filter(|l| l.contains("boom")).count(),
            1,
            "{log}"
        );
    }

    #[test]
    fn a_log_line_is_one_line_with_the_pid() {
        assert_eq!(
            log_text(7, "hook: panic: panicked at f.rs:1:2:\r\nboom\n\nend"),
            "[7] hook: panic: panicked at f.rs:1:2: boom end"
        );
    }
}
