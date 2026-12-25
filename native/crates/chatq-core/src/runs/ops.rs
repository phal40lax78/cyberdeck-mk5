//! The commands of `chatqd run` that start no process of their own, from a
//! ref or a few words to the [Reply] chatqd prints, so chatqd's `run` only
//! parses, launches a supervisor and sleeps (a `wait` is [wait_step] in a
//! loop). Every function reads the store afresh and takes its own process
//! snapshot, at most one.

use super::cli::{Refusal, Reply};
use super::text::{self, WAIT_TAIL};
use super::{By, NewRun, Procs, Record, Row, find, load, log_path, tail_lines};
use crate::paths::Paths;
use crate::time::{Instant, Zone};

/// A ref's row, or the `no run` refusal.
fn row_of(rows: &[Row], r: &str) -> Result<Row, Reply> {
    find(rows, r)
        .cloned()
        .ok_or_else(|| Reply::refused(&Refusal::NoRun(r.trim().into())))
}

/// A ref's run id, or the `no run` refusal: `wait` resolves a seq or a name
/// once, since the seq stops naming the run when it ends.
pub fn resolve(p: &Paths, r: &str, now: Instant) -> Result<String, Reply> {
    row_of(&load(p, now, &Procs::new()), r).map(|row| row.rec.id)
}

/// `run start`: the record of a new run for chatqd to launch a supervisor
/// for. `cwd` is made absolute against the working folder; none is that
/// folder.
pub fn start(
    p: &Paths,
    command: &str,
    name: Option<&str>,
    cwd: Option<&str>,
    by: By,
    now: Instant,
    zone: Zone,
) -> Result<Record, Reply> {
    let cwd = match cwd.filter(|c| !c.is_empty()) {
        Some(c) => std::path::absolute(c),
        None => std::env::current_dir(),
    }
    .map(|c| c.to_string_lossy().into_owned())
    .unwrap_or_default();
    let new = NewRun {
        command,
        name,
        cwd: &cwd,
        by,
        ask: false,
    };
    super::create(p, &new, now, zone, &Procs::new()).map_err(|r| Reply::refused(&r))
}

/// `run list`: `exe` is chatqd's own path, forward slashes, for the `wait`
/// lines of the JSON.
pub fn list(p: &Paths, all: bool, json: bool, exe: &str, now: Instant) -> Reply {
    let rows = load(p, now, &Procs::new());
    if json {
        text::list_json_reply(&rows, all, now, exe)
    } else {
        text::list_reply(&rows, all, now)
    }
}

/// `run stop <ref>`, by `who`.
pub fn stop(p: &Paths, r: &str, who: By, now: Instant) -> Reply {
    let procs = Procs::new();
    let row = match row_of(&load(p, now, &procs), r) {
        Ok(row) => row,
        Err(reply) => return reply,
    };
    match super::stop(p, &row.rec.id, who, now, &procs) {
        Ok(how) => text::stop_reply(&row.rec, how),
        Err(e) => Reply::refused(&e),
    }
}

/// `run go <ref>`: the ask answered yes, `starting`, for chatqd to launch a
/// supervisor for; its answer is [text::start_reply].
pub fn go(p: &Paths, r: &str, now: Instant) -> Result<Record, Reply> {
    let procs = Procs::new();
    let row = row_of(&load(p, now, &procs), r)?;
    super::go(p, &row.rec.id, now, &procs).map_err(|e| Reply::refused(&e))
}

/// `run refuse <ref>`.
pub fn refuse(p: &Paths, r: &str, now: Instant) -> Reply {
    let procs = Procs::new();
    let row = match row_of(&load(p, now, &procs), r) {
        Ok(row) => row,
        Err(reply) => return reply,
    };
    match super::refuse(p, &row.rec.id, now, &procs) {
        Ok(rec) => text::refuse_reply(&rec),
        Err(e) => Reply::refused(&e),
    }
}

/// `run complete <word>`.
pub fn complete(p: &Paths, word: &str, now: Instant) -> Reply {
    text::complete_reply(&load(p, now, &Procs::new()), word)
}

/// One look of `run wait <ref>`: None while the run goes on, else the answer
/// with the run's exit code. chatqd looks every 2 s.
pub fn wait_step(p: &Paths, r: &str, now: Instant) -> Option<Reply> {
    let row = match row_of(&load(p, now, &Procs::new()), r) {
        Ok(row) => row,
        Err(reply) => return Some(reply),
    };
    if !text::wait_done(&row) {
        return None;
    }
    let tail = tail_lines(&log_path(p, &row.rec.id), WAIT_TAIL, None).unwrap_or_default();
    Some(text::wait_reply(&row, &tail, now))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::runs::cli::EXIT_REFUSED;
    use crate::runs::{Ending, State, Summary, ask_hash, write};
    use crate::time::{Flavour, parse_stamp};
    use chrono::Duration as Span;
    use std::fs;
    use std::path::Path;

    fn t0() -> Instant {
        parse_stamp("2026-12-06T01:15:00.0000000Z", Flavour::Core).unwrap()
    }

    fn kst() -> Zone {
        Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap())
    }

    fn root(name: &str) -> Paths {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-runs-ops")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let d = d.canonicalize().unwrap();
        Paths::new(d.to_string_lossy().trim_start_matches(r"\\?\"))
    }

    fn started(p: &Paths, cmd: &str, name: Option<&str>) -> Record {
        start(p, cmd, name, Some(r"C:\work"), By::Cli, t0(), kst()).unwrap()
    }

    #[test]
    fn a_start_is_a_record_or_one_refusing_line() {
        let p = root("start");
        let rec = started(&p, "echo hi", Some("hello"));
        assert_eq!(
            (rec.seq, rec.name.as_str(), rec.cwd.as_str()),
            (1, "hello", r"C:\work")
        );
        let e = start(&p, "a\nb", None, None, By::Cli, t0(), kst()).unwrap_err();
        assert_eq!(
            (e.lines, e.code),
            (vec!["a command is one line".to_string()], EXIT_REFUSED)
        );
        // no cwd is the working folder; a relative one is made absolute
        let here = std::env::current_dir().unwrap();
        let r = start(&p, "x", None, None, By::Cli, t0(), kst()).unwrap();
        assert_eq!(Path::new(&r.cwd), here);
        let r = start(&p, "x", None, Some("sub"), By::Cli, t0(), kst()).unwrap();
        assert_eq!(Path::new(&r.cwd), here.join("sub"));
        let e = start(&p, "x", None, Some(&p.data), By::Cli, t0(), kst()).unwrap_err();
        assert_eq!(e.lines, ["cwd is inside chatq's data folder"]);
    }

    #[test]
    fn list_stop_and_complete_find_a_run_by_its_ref() {
        let p = root("refs");
        let a = started(&p, "echo a", Some("alpha"));
        let l = list(&p, false, false, "x", t0());
        assert_eq!(l.lines.len(), 1);
        assert!(l.lines[0].starts_with("  #1  starting"), "{}", l.lines[0]);
        let j = list(&p, true, true, "C:/x/chatqd.exe", t0());
        assert!(
            j.lines[0].contains(&format!(
                "\"wait\":\"\\\"C:/x/chatqd.exe\\\" run wait {}\"",
                a.id
            )),
            "{}",
            j.lines[0]
        );
        assert_eq!(complete(&p, "al", t0()).lines, ["alpha"]);
        assert_eq!(
            complete(&p, "", t0()).lines,
            ["1".to_string(), a.id.clone(), "alpha".to_string()]
        );
        for r in ["1", "#1", "alpha", "ALPHA", a.id.as_str()] {
            // its supervisor is not there yet: it is asked to end
            assert_eq!(
                stop(&p, r, By::Cli, t0()).lines,
                ["  #1 alpha  stopping (its supervisor ends the tree within 1 s)"],
                "{r}"
            );
        }
        assert_eq!(stop(&p, "9", By::Cli, t0()).lines, ["no run 9"]);
        assert_eq!(
            refuse(&p, "alpha", t0()).lines,
            ["run #1 is not waiting for an answer (starting)"]
        );
        assert_eq!(go(&p, "9", t0()).unwrap_err().lines, ["no run 9"]);
        assert_eq!(wait_step(&p, "9", t0()).unwrap().lines, ["no run 9"]);
    }

    #[test]
    fn an_ask_is_answered_by_its_ref() {
        let p = root("ask");
        let ask = |cmd: &str| {
            let n = NewRun {
                command: cmd,
                name: None,
                cwd: r"C:\work",
                by: By::Mcp,
                ask: true,
            };
            super::super::create(&p, &n, t0(), kst(), &Procs::new()).unwrap()
        };
        let a = ask("make a");
        let b = ask("make b");
        assert_eq!(
            a.ask_hash.as_deref(),
            Some(ask_hash(r"C:\work", "make a").as_str())
        );
        let r = go(&p, "1", t0()).unwrap();
        assert_eq!((r.id.as_str(), r.state), (a.id.as_str(), State::Starting));
        assert_eq!(refuse(&p, "2", t0()).lines, ["  #2 make  refused"]);
        assert_eq!(super::super::read(&p, &b.id).unwrap().state, State::Refused);
        // refusing frees its seq
        assert_eq!(started(&p, "echo", None).seq, 2);
    }

    #[test]
    fn wait_looks_until_the_run_is_over_and_then_answers_with_its_code() {
        let p = root("wait");
        let rec = started(&p, "cmd /c exit 3", Some("t"));
        // a supervisor, to keep it going
        let mut running = rec.clone();
        running.state = State::Running;
        running.pid = Some(std::process::id());
        running.pid_start = crate::live::procs::start_of(std::process::id());
        write(&p, &running).unwrap();
        let sup = crate::fsx::try_lock(&super::super::lock_path(&p, &rec.id)).unwrap();
        fs::write(log_path(&p, &rec.id), "  ok    a\r\n  FAIL  b\r\nboom\r\n").unwrap();
        assert_eq!(wait_step(&p, &rec.id, t0() + Span::seconds(3)), None);
        // it ends: the final record, then the lock
        let mut fin = running.clone();
        fin.finish(
            Ending::Exit(3),
            t0() + Span::seconds(5),
            &Summary {
                ok: 1,
                fail: 1,
                last_line: "boom".into(),
            },
        );
        write(&p, &fin).unwrap();
        drop(sup);
        let r = wait_step(&p, "t", t0() + Span::seconds(9)).unwrap();
        assert_eq!(r.code, 3);
        assert_eq!(
            r.lines,
            [
                "  #1 t  failed  exit 3  5s  1 ok  1 FAIL",
                "  ok    a",
                "  FAIL  b",
                "boom"
            ]
        );
        // a second look says the same
        assert_eq!(wait_step(&p, &rec.id, t0() + Span::seconds(99)), Some(r));
    }

    #[test]
    fn a_ref_resolves_to_the_id_that_keeps_naming_the_run() {
        let p = root("resolve");
        let a = started(&p, "echo a", Some("alpha"));
        for r in ["1", "#1", "alpha", a.id.as_str()] {
            assert_eq!(resolve(&p, r, t0()), Ok(a.id.clone()), "{r}");
        }
        assert_eq!(resolve(&p, "9", t0()).unwrap_err().lines, ["no run 9"]);
    }
}
