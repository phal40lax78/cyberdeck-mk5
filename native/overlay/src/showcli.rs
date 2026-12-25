// `--show-it`: the extension's Show it as a command of this exe, no
// PowerShell started. It prints what
// ConvertTo-ChatFreshVerdict prints, one line, and exits 0:
//
//   --show-it --root DIR --sid SID [--cwd DIR] [--home DIR] [--judge-only]
//             [--grace N] [--host-pid N] [--started-before TEXT]
//
// in any order. An absent flag is "not given". A flag that is present and
// bad (an unknown one, no value, `--grace` or `--host-pid` not a whole
// number above 0, `--started-before` that time::parse_stamp_in cannot
// read) exits 2 before anything is done, so the extension falls back to
// PowerShell; leaving it out would drop a filter that keeps the second
// check from ending the process of a tab just opened (D12).
//
// Exit codes (D5): 0 the verdict is on stdout; 2 nothing was ended and
// there is nothing on stdout, so PowerShell may judge in its place; 3 a
// process had been ended (or was about to be) when it failed, so no second
// judge may run. A panic counts as a failure. Windows PowerShell 5.1 is
// what it replays (D4): Flavour::Desktop, Zone::Local.

use std::ffi::OsString;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};

use chatq_core::fresh::{Fresh, FreshAsk, FreshSeams, Via, real_seams, show_it, verdict_json};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in};

/// `$script:ChatIdleSeconds`: the extension passes no `-Seconds` (D12).
const SECONDS: i64 = 60;

/// What the command line gave.
struct Args {
    root: String,
    sid: String,
    cwd: Option<String>,
    home: Option<String>,
    judge_only: bool,
    grace: Option<u32>,
    host_pid: Option<i32>,
    started_before: Option<Instant>,
}

/// Whether this run of the exe is one of ours (the arguments after the exe).
pub fn wants(argv: &[OsString]) -> bool {
    argv.first().and_then(|a| a.to_str()) == Some("--show-it")
}

/// The run: the verdict line on stdout, and the exit code.
pub fn run(argv: &[OsString]) -> i32 {
    let Some(a) = parse(argv) else {
        return 2;
    };
    let paths = Paths::new(&a.root);
    // two homes (D13): `CLAUDE_CONFIG_DIR` or ~/.claude for the project
    // folders, and the user's for the registry when no --home is given
    let env_home = chatq_overlay_collect::paths::claude_home();
    let user_home = chatq_overlay_collect::paths::user_home();
    let (line, code) = drive(|ended| {
        real_seams(&paths, &env_home, &user_home, Flavour::Desktop)
            .with(&a.sid, |s| check(&a, &paths, ended, s))
    });
    if let Some(line) = line {
        let _ = writeln!(std::io::stdout(), "{line}");
    }
    code
}

/// `value` is a whole decimal number above 0 (and fits `T`).
fn whole<T: FromStr + Default + PartialEq>(value: &str) -> Option<T> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse::<T>().ok().filter(|n| *n != T::default())
}

/// The arguments after the exe, None for any that is bad (D12).
fn parse(argv: &[OsString]) -> Option<Args> {
    let mut it = argv.iter().map(|a| a.to_str());
    if it.next()? != Some("--show-it") {
        return None;
    }
    let (mut root, mut sid, mut cwd, mut home) = (None, None, None, None);
    let (mut judge_only, mut grace, mut host_pid, mut started_before) = (false, None, None, None);
    while let Some(flag) = it.next() {
        // a value is never another flag
        let mut value = || it.next().flatten().filter(|v| !v.starts_with("--"));
        match flag? {
            "--root" => root = Some(value()?.to_string()),
            "--sid" => sid = Some(value()?.to_string()),
            "--cwd" => cwd = Some(value()?.to_string()),
            "--home" => home = Some(value()?.to_string()),
            "--judge-only" => judge_only = true,
            "--grace" => grace = Some(whole::<u32>(value()?)?),
            "--host-pid" => host_pid = Some(whole::<i32>(value()?)?),
            "--started-before" => {
                // Deferred: DEFERRED.md "Dates past the shapes the vectors pin"
                started_before = Some(parse_stamp_in(value()?, Flavour::Desktop, Zone::Local)?)
            }
            _ => return None,
        }
    }
    Some(Args {
        root: root.filter(|r| !r.is_empty())?,
        sid: sid?,
        cwd,
        home,
        judge_only,
        grace,
        host_pid,
        started_before,
    })
}

/// Show-ChatFresh's parameters for this command line, `-Via button`.
fn ask_of(a: &Args) -> FreshAsk<'_> {
    FreshAsk {
        via: Via::Button,
        sid: &a.sid,
        // absent is PowerShell's empty -Cwd
        cwd: a.cwd.as_deref().unwrap_or(""),
        title: "",
        config_dir: a.home.as_deref().unwrap_or(""),
        transcript: None,
        seconds: SECONDS,
        away: None,
        auto: false,
        handover_pids: &[],
        job_id: "",
        judge_only: a.judge_only,
        grace_seconds: a.grace.unwrap_or(0),
        host_pid: a.host_pid.unwrap_or(0),
        started_before: a.started_before,
    }
}

/// Show it over `s`. Its `before_end` is taken over to set `ended` (D5):
/// the real one does nothing, and `show_it` calls it just before each end.
fn check(
    a: &Args,
    paths: &Paths,
    ended: &'static AtomicBool,
    s: &mut FreshSeams,
) -> Result<Fresh, String> {
    s.stop.before_end = Box::leak(Box::new(move || ended.store(true, Ordering::SeqCst)));
    show_it(paths, &ask_of(a), s, Flavour::Desktop, Zone::Local)
}

/// Runs `call` and settles what to print and the exit code (D5): the
/// verdict line and 0 on success; otherwise, nothing and 2 before anything
/// was ended or 3 after, a panic as an error.
fn drive(call: impl FnOnce(&'static AtomicBool) -> Result<Fresh, String>) -> (Option<String>, i32) {
    // 'static so `check`'s hook, which the seams hold for as long as they
    // live, can set it; one byte, once per run
    let ended: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false)));
    match catch_unwind(AssertUnwindSafe(|| call(ended))) {
        Ok(Ok(fresh)) => (Some(verdict_json(&fresh)), 0),
        failed => {
            if let Ok(Err(e)) = failed {
                eprintln!("{e}");
            }
            (None, if ended.load(Ordering::SeqCst) { 3 } else { 2 })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::live::types::{Entry, Proc};
    use std::path::{Path, PathBuf};

    const SID: &str = "0123abcd-4567-89ab-cdef-0123456789ab";

    fn argv(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    fn base(extra: &[&str]) -> Vec<OsString> {
        let mut v = vec!["--show-it", "--root", "R", "--sid", SID];
        v.extend_from_slice(extra);
        argv(&v)
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("showcli-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_show_it_is_ours() {
        assert!(wants(&argv(&["--show-it", "--root", "R"])));
        assert!(!wants(&argv(&["--host", "d"])));
        assert!(!wants(&argv(&[])));
    }

    #[test]
    fn argv_order_does_not_matter() {
        let a = parse(&argv(&[
            "--show-it",
            "--grace",
            "8",
            "--judge-only",
            "--sid",
            SID,
            "--host-pid",
            "42",
            "--root",
            r"C:\t",
            "--cwd",
            r"C:\w",
            "--home",
            r"C:\h",
        ]))
        .unwrap();
        let b = parse(&argv(&[
            "--show-it",
            "--home",
            r"C:\h",
            "--cwd",
            r"C:\w",
            "--root",
            r"C:\t",
            "--host-pid",
            "42",
            "--sid",
            SID,
            "--judge-only",
            "--grace",
            "8",
        ]))
        .unwrap();
        for x in [&a, &b] {
            assert_eq!(
                (x.root.as_str(), x.sid.as_str(), x.cwd.as_deref()),
                (r"C:\t", SID, Some(r"C:\w"))
            );
            assert_eq!(x.home.as_deref(), Some(r"C:\h"));
            assert!(x.judge_only);
            assert_eq!((x.grace, x.host_pid), (Some(8), Some(42)));
        }
    }

    #[test]
    fn what_is_not_given_stays_not_given() {
        let a = parse(&base(&[])).unwrap();
        assert_eq!(
            (a.cwd, a.home, a.grace, a.host_pid),
            (None, None, None, None)
        );
        assert!(!a.judge_only && a.started_before.is_none());
    }

    #[test]
    fn an_unknown_flag_or_a_missing_value_is_2() {
        assert!(parse(&base(&["--bogus"])).is_none());
        assert!(parse(&base(&["--bogus", "x"])).is_none());
        assert!(parse(&base(&["extra"])).is_none());
        // no value at the end, and a flag where the value should be
        for flag in [
            "--cwd",
            "--home",
            "--grace",
            "--host-pid",
            "--started-before",
        ] {
            assert!(parse(&base(&[flag])).is_none(), "{flag}");
            assert!(parse(&base(&[flag, "--judge-only"])).is_none(), "{flag}");
        }
        assert!(parse(&argv(&["--show-it", "--root", "R"])).is_none());
        assert!(parse(&argv(&["--show-it", "--sid", SID])).is_none());
        assert!(parse(&argv(&["--show-it", "--root", "", "--sid", SID])).is_none());
    }

    #[test]
    fn a_bad_number_is_2_and_grace_8_is_8() {
        for bad in ["abc", "-5", "0", "", "1.5", "+3", "99999999999"] {
            assert!(
                parse(&base(&["--host-pid", bad])).is_none(),
                "host-pid {bad}"
            );
            assert!(parse(&base(&["--grace", bad])).is_none(), "grace {bad}");
        }
        assert_eq!(parse(&base(&["--grace", "8"])).unwrap().grace, Some(8));
        assert_eq!(
            parse(&base(&["--host-pid", "17"])).unwrap().host_pid,
            Some(17)
        );
    }

    #[test]
    fn started_before_is_read_as_an_instant() {
        assert!(parse(&base(&["--started-before", "garbage"])).is_none());
        assert!(parse(&base(&["--started-before", ""])).is_none());
        let a = parse(&base(&["--started-before", "2026-12-04T01:02:03.456Z"])).unwrap();
        assert_eq!(
            a.started_before.map(|t| t.timestamp_millis()),
            Some(1_796_346_123_456)
        );
    }

    #[test]
    fn the_seconds_are_sixty() {
        let a = parse(&base(&["--judge-only", "--grace", "3"])).unwrap();
        let ask = ask_of(&a);
        assert_eq!(ask.seconds, 60);
        assert_eq!((ask.via, ask.cwd, ask.config_dir), (Via::Button, "", ""));
        assert!(ask.judge_only && ask.transcript.is_none());
        assert_eq!(ask.grace_seconds, 3);
    }

    fn fresh() -> Fresh {
        Fresh {
            outcome: "ok",
            exit_code: 0,
            busy: Some(false),
            old_process: chatq_core::live::stop::Old::Live,
            host_pids: vec![4],
            stopped: Vec::new(),
            judged_only: false,
        }
    }

    #[test]
    fn an_answer_is_the_verdict_and_exit_0_whatever_the_outcome() {
        let (line, code) = drive(|_| Ok(fresh()));
        assert_eq!(line.as_deref(), Some(verdict_json(&fresh()).as_str()));
        assert_eq!(code, 0);
    }

    #[test]
    fn a_failure_before_ended_is_2_with_nothing_printed() {
        assert_eq!(drive(|_| Err("no table".into())), (None, 2));
        assert_eq!(drive(|_| panic!("before")), (None, 2));
    }

    #[test]
    fn ended_set_before_a_failure_is_3() {
        let end = |ended: &AtomicBool| ended.store(true, Ordering::SeqCst);
        assert_eq!(
            drive(|e| {
                end(e);
                Err("after".into())
            }),
            (None, 3)
        );
        assert_eq!(
            drive(|e| {
                end(e);
                panic!("after")
            }),
            (None, 3)
        );
    }

    /// Show it over fake seams whose process table cannot be read, on a
    /// folder with a chat in it, so the check goes as far as the table.
    fn over_no_table(name: &str, after: impl FnOnce(&mut FreshSeams, &AtomicBool)) -> i32 {
        let d = dir(name);
        let projects = d.join("projects").join("p");
        std::fs::create_dir_all(&projects).unwrap();
        std::fs::write(projects.join(format!("{SID}.jsonl")), "").unwrap();
        let d = d.to_string_lossy().into_owned();
        let a = parse(&base(&["--cwd", &d, "--home", &d])).unwrap();
        let paths = Paths::new(&d);
        let mut table = || None::<Vec<Proc>>;
        let alive = |_: i32| false;
        let mut registry = |_: &Path| Vec::<Entry>::new();
        let mut sleep = |_: u32| {};
        let mut kill = |_: i32| false;
        let mut before_end = || {};
        let mut log = |_: &str| {};
        let mut note = |_: i32, _: Option<Instant>| {};
        let now = chrono::Utc::now;
        let env_home = PathBuf::from(&d);
        let mut seams = FreshSeams {
            stop: chatq_core::live::stop::StopSeams {
                procs: &mut table,
                lookup: None,
                alive_seam: None,
                alive: &alive,
                machine: "M",
                registry: &mut registry,
                sleep: &mut sleep,
                stop: None,
                kill: &mut kill,
                before_end: &mut before_end,
                log: &mut log,
                note: &mut note,
                is_windows: true,
            },
            now: &now,
            env_home: &env_home,
            user_home: &env_home,
        };
        let (line, code) = drive(|ended| {
            let r = check(&a, &paths, ended, &mut seams);
            after(&mut seams, ended);
            r
        });
        assert_eq!(line, None);
        code
    }

    #[test]
    fn a_process_table_that_cannot_be_read_is_2() {
        let code = over_no_table("no-table", |_, ended| {
            assert!(!ended.load(Ordering::SeqCst));
        });
        assert_eq!(code, 2);
    }

    #[test]
    fn the_hook_before_an_end_sets_ended() {
        let code = over_no_table("hook", |s, ended| {
            assert!(!ended.load(Ordering::SeqCst));
            (s.stop.before_end)();
            assert!(ended.load(Ordering::SeqCst));
        });
        assert_eq!(code, 3);
    }
}
