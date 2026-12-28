// `--launch`, `--relaunch` and `--start`: the overlay's launcher
// (collect/src/host/launch.rs) as modes of this exe, with no window.
//
//   --start <data>
//   --launch <data> [--open console]
//   --relaunch <data> --pid <pid> [--open console]
//
// Exit codes: 0 a good start, or handed to PowerShell; 1 `--launch` started
// nothing; 4 the host did not start, and overlay.log says why; 5 the launcher
// failed after the start; 64 bad usage.
//
// `--start` is a person's: the Start menu's shortcut (startmenu.rs). A
// running overlay is shown; else it is started as `cyberdeck` starts it, and
// one that does not come up is said in a box, since a click has no terminal
// to say it in.

use std::ffi::OsString;
use std::time::{Duration, Instant};

use chatq_core::fsx::lock_held;
use chatq_overlay_collect::host::launch;
use chatq_overlay_collect::paths::OverlayPaths;

use crate::cmdline;

const USAGE: i32 = 64;
/// How long `--start` waits for the overlay to hold its lock, once the
/// launcher is done: PowerShell may have been handed the start.
const UP_WAIT: Duration = Duration::from_secs(10);

/// What the command line gave.
#[derive(Debug, PartialEq, Eq)]
struct Args {
    data: String,
    /// The ending host `--relaunch` waits for; none for `--launch`.
    pid: Option<u32>,
    open: bool,
}

/// Whether this run of the exe is one of ours (the arguments after the exe).
pub fn wants(argv: &[OsString]) -> bool {
    argv.first()
        .is_some_and(|a| a == "--launch" || a == "--relaunch" || a == "--start")
}

/// The arguments after the exe. What follows them is let be, and `--open`
/// with another word is no console, as `--host`'s are.
fn parse(argv: &[OsString]) -> Option<Args> {
    let words: Vec<&str> = argv.iter().map(|a| a.to_str()).collect::<Option<_>>()?;
    let (data, pid, rest) = match words.as_slice() {
        ["--launch", data, rest @ ..] => (data, None, rest),
        ["--relaunch", data, "--pid", pid, rest @ ..] => (data, Some(pid.parse().ok()?), rest),
        _ => return None,
    };
    if data.is_empty() {
        return None;
    }
    Some(Args {
        data: data.to_string(),
        pid,
        open: rest
            .windows(2)
            .any(|w| w[0] == "--open" && w[1].eq_ignore_ascii_case("console")),
    })
}

/// `--start`'s run.
fn start(data: &str) -> i32 {
    let paths = OverlayPaths::from_data(data);
    if lock_held(&paths.lock()) {
        cmdline::send_to(&paths.cmd(), "show");
        return launch::DONE;
    }
    let code = launch::by_name(data);
    let until = Instant::now() + UP_WAIT;
    while code == launch::DONE && !lock_held(&paths.lock()) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
    if lock_held(&paths.lock()) {
        return launch::DONE;
    }
    #[cfg(windows)]
    if std::env::var_os("CHATQ_NOFRONT").is_none() {
        crate::picker::warn(
            "Cyberdeck Mk.5",
            &format!(
                "The overlay did not start. {} may say why.",
                paths.overlay_log().display()
            ),
        );
    }
    launch::NOT_STARTED
}

/// The run, and its exit code.
pub fn main(argv: &[OsString]) -> i32 {
    if argv.first().is_some_and(|a| a == "--start") {
        return match argv.get(1).and_then(|d| d.to_str()) {
            Some(d) if !d.is_empty() => start(d),
            _ => USAGE,
        };
    }
    match parse(argv) {
        Some(a) => match a.pid {
            Some(pid) => launch::relaunch(&a.data, pid, a.open),
            None => launch::launch(&a.data, a.open),
        },
        None => USAGE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_launchers_words_are_read_and_the_rest_is_usage() {
        assert!(wants(&words(&["--relaunch"])));
        assert!(!wants(&words(&["--host", "--relaunch"])));
        let read = |a: &[&str]| parse(&words(a)).map(|a| (a.data, a.pid, a.open));
        let d = r"C:\my tool\data";
        assert_eq!(
            read(&["--relaunch", d, "--pid", "12"]),
            Some((d.to_string(), Some(12), false))
        );
        assert_eq!(
            read(&["--relaunch", d, "--pid", "12", "--open", "CONSOLE"]),
            Some((d.to_string(), Some(12), true))
        );
        assert_eq!(
            read(&["--relaunch", d, "--pid", "12", "--open", "panel"]),
            Some((d.to_string(), Some(12), false))
        );
        assert!(wants(&words(&["--launch"])));
        assert_eq!(read(&["--launch", d]), Some((d.to_string(), None, false)));
        assert_eq!(
            read(&["--launch", d, "--open", "console"]),
            Some((d.to_string(), None, true))
        );
        for bad in [
            &["--relaunch"][..],
            &["--relaunch", d],
            &["--relaunch", "", "--pid", "12"],
            &["--relaunch", d, "--pid"],
            &["--relaunch", d, "--pid", "x"],
            &["--relaunch", d, "12"],
            &["--launch"],
            &["--launch", ""],
            &["--start"],
            &["--start", ""],
        ] {
            assert_eq!(main(&words(bad)), USAGE, "{bad:?}");
        }
    }

    #[test]
    fn the_hosts_relaunch_words_are_ones_this_reads() {
        use chatq_overlay_collect::host::life;
        let argv: Vec<OsString> = life::relaunch_words(r"C:\t\data", 7, true)
            .iter()
            .map(OsString::from)
            .collect();
        assert_eq!(
            parse(&argv),
            Some(Args {
                data: r"C:\t\data".into(),
                pid: Some(7),
                open: true
            })
        );
    }
}
