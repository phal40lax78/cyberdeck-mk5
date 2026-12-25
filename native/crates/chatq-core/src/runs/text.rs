//! Every line `chatqd run` prints about runs (section 3 of the plan), as
//! pure functions of rows, so the wording is pinned here and chatqd prints.

use super::cli::{EXIT_OK, EXIT_STOPPED, EXIT_UNKNOWN, Reply};
use super::{Record, Row, State, Stopped};
use crate::paths::SEP;
use crate::time::Instant;
use chrono::Duration as Span;
use serde_json::{Value, json};

/// Ended runs `list` still shows without `--all`.
const RECENT_HOURS: i64 = 24;
/// The widest name a listing gives room for.
const NAME_WIDTH: usize = 24;
/// The width of the column before a row's last line.
const DETAIL_WIDTH: usize = 13;
/// Lines of the log after `wait`'s summary.
pub const WAIT_TAIL: usize = 20;

/// `28m31`, `45s`, `1h02m`.
pub fn elapsed(secs: i64) -> String {
    let s = secs.max(0);
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m{:02}", s / 60, s % 60)
    } else {
        format!("{}h{:02}m", s / 3600, s % 3600 / 60)
    }
}

/// `"<exe>" run wait <id>`: the line a background task runs, and what
/// `run start` prints. `exe` with forward slashes, so it runs under Git Bash.
pub fn wait_line(exe: &str, id: &str) -> String {
    format!("\"{exe}\" run wait {id}")
}

/// The answer of `run start` (and `go`), the run's name, where its log is and
/// how to wait for it or stop it. A run that did not leave its session's job
/// object dies with the session, and says so.
pub fn start_reply(rec: &Record, exe: &str) -> Reply {
    let mut lines = vec![
        format!("  run #{} {}  {}  ({})", rec.seq, rec.id, rec.name, rec.cwd),
        format!("  log   data{SEP}runs{SEP}{}.log", rec.id),
        format!(
            "  wait  chatrun -Wait {}     stop  chatrun -Stop {}",
            rec.id, rec.id
        ),
        format!("  task  {}", wait_line(exe, &rec.id)),
    ];
    if rec.breakaway == Some(false) {
        lines.push("  this run dies with its session".into());
    }
    Reply::ok(lines)
}

/// `run start` gave up waiting for `running`: the run goes on.
pub fn still_starting(rec: &Record) -> Reply {
    Reply::say(
        format!("run #{} is still starting: chatruns", rec.seq),
        super::cli::EXIT_STILL_STARTING,
    )
}

/// `run start`'s answer once it has looked at the record: the run is going
/// ([start_reply]), is not yet ([still_starting]), or never ran, where its
/// supervisor could not start the command (the record's last line says why).
pub fn started(rec: &Record, exe: &str) -> Reply {
    match (rec.state, rec.exit) {
        (State::Starting, _) => still_starting(rec),
        (State::Failed, None) => Reply::say(
            format!(
                "run #{} did not start: {}",
                rec.seq,
                rec.last_line.as_deref().unwrap_or("no reason was recorded")
            ),
            super::cli::EXIT_REFUSED,
        ),
        _ => start_reply(rec, exe),
    }
}

fn tag(rec: &Record) -> String {
    format!("#{} {}", rec.seq, rec.name)
}

/// The answer of `run stop`.
pub fn stop_reply(rec: &Record, how: Stopped) -> Reply {
    let t = tag(rec);
    Reply::say(
        match how {
            Stopped::Stopping => {
                format!("  {t}  stopping (its supervisor ends the tree within 1 s)")
            }
            Stopped::Stopped => format!("  {t}  stopped"),
            Stopped::AlreadyEnded => format!("  {t}  already ended"),
        },
        EXIT_OK,
    )
}

/// The answer of `run refuse`.
pub fn refuse_reply(rec: &Record) -> Reply {
    Reply::say(format!("  {}  refused", tag(rec)), EXIT_OK)
}

/// `run complete`: one candidate a line.
pub fn complete_reply(rows: &[Row], word: &str) -> Reply {
    Reply::ok(super::complete(rows, word))
}

fn counts(rec: &Record) -> Option<String> {
    let (ok, fail) = (rec.ok.unwrap_or(0), rec.fail.unwrap_or(0));
    (ok + fail > 0).then(|| format!("{ok} ok  {fail} FAIL"))
}

/// The state a row reads in a listing and a `wait` summary.
fn shown(r: &Row) -> String {
    if r.view.unwatched {
        "running".into()
    } else {
        r.state().word().into()
    }
}

/// What a row says besides its state.
fn detail(r: &Row) -> String {
    let rec = &r.rec;
    let exit = rec.exit.map(|e| format!("exit {e}"));
    match r.state() {
        State::Running if r.view.unwatched => {
            "its supervisor is gone: no exit code will be recorded".into()
        }
        State::Running | State::Starting => counts(rec).unwrap_or_default(),
        State::Asked => format!("waiting for you: chatrun -Go {}", rec.seq),
        State::Done | State::Failed => match (exit, counts(rec)) {
            (Some(e), Some(c)) if rec.state == State::Failed => format!("{e}  {c}"),
            (_, Some(c)) => c,
            (Some(e), None) => e,
            (None, None) => "did not start".into(),
        },
        State::Stopped => counts(rec).unwrap_or_else(|| "stopped".into()),
        State::Refused if rec.state == State::Asked => "not answered in time".into(),
        State::Refused => "refused".into(),
        State::Lost => "no exit code was recorded (restart, or chatqd run killed)".into(),
    }
}

/// The ended runs `list` keeps showing: those that ended within a day (a
/// run with no end known, by its start).
fn recent(r: &Row, now: Instant) -> bool {
    let at = r.rec.ended().or_else(|| r.rec.started());
    at.is_none_or(|t| now - t < Span::hours(RECENT_HOURS))
}

fn listed(rows: &[Row], all: bool, now: Instant) -> Vec<&Row> {
    rows.iter()
        .filter(|r| all || !r.finished() || r.view.unwatched || recent(r, now))
        .collect()
}

fn short(s: &str, width: usize) -> String {
    if s.chars().count() <= width {
        s.to_string()
    } else {
        s.chars().take(width - 1).chain(['…']).collect()
    }
}

/// `chatruns`: the open runs and the ended ones of the last day, newest first
/// (all of them with `all`), one line each.
pub fn list_reply(rows: &[Row], all: bool, now: Instant) -> Reply {
    let shown_rows = listed(rows, all, now);
    if shown_rows.is_empty() {
        return Reply::ok(vec!["  no runs".into()]);
    }
    let name_w = shown_rows
        .iter()
        .map(|r| r.rec.name.chars().count().min(NAME_WIDTH))
        .max()
        .unwrap_or(0);
    let lines = shown_rows
        .iter()
        .map(|r| {
            let seq = if r.open() {
                format!("#{}", r.rec.seq)
            } else {
                "#-".into()
            };
            let el = r.elapsed_secs(now).map_or("-".into(), elapsed);
            let last = r.rec.last_line.as_deref().filter(|l| !l.is_empty());
            let tail = match (last, r.state()) {
                (Some(l), State::Running | State::Done | State::Failed | State::Stopped) => {
                    format!("\"{l}\"")
                }
                _ => String::new(),
            };
            let name = short(&r.rec.name, NAME_WIDTH);
            let line = if tail.is_empty() {
                format!(
                    "  {seq:<3} {:<7}  {el:>5}  {name:<name_w$}   {}",
                    shown(r),
                    detail(r)
                )
            } else {
                format!(
                    "  {seq:<3} {:<7}  {el:>5}  {name:<name_w$}   {:<DETAIL_WIDTH$}   {tail}",
                    shown(r),
                    detail(r)
                )
            };
            line.trim_end().to_string()
        })
        .collect();
    Reply::ok(lines)
}

/// One row as JSON, the shape MCP's `run_status` shares: `seq` only while the
/// run is open (a seq is reused), `wait` the line that waits for it.
pub fn row_json(r: &Row, now: Instant, exe: &str) -> Value {
    let rec = &r.rec;
    json!({
        "id": rec.id,
        "seq": r.open().then_some(rec.seq),
        "name": rec.name,
        "state": r.state().word(),
        "unwatched": r.view.unwatched,
        "command": rec.command,
        "cwd": rec.cwd,
        "by": rec.by.word(),
        "startedAt": rec.started_at,
        "endedAt": rec.ended_at,
        "elapsed": r.elapsed_secs(now).map(elapsed),
        "exit": rec.exit,
        "ok": rec.ok,
        "fail": rec.fail,
        "lastLine": rec.last_line,
        "wait": wait_line(exe, &rec.id),
    })
}

/// `chatruns -Json`: the rows of [list_reply] as one line of JSON.
pub fn list_json_reply(rows: &[Row], all: bool, now: Instant, exe: &str) -> Reply {
    let a: Vec<Value> = listed(rows, all, now)
        .iter()
        .map(|r| row_json(r, now, exe))
        .collect();
    Reply::ok(vec![Value::Array(a).to_string()])
}

/// Is `wait` done with this run: it ended, was lost, or lost its supervisor.
pub fn wait_done(r: &Row) -> bool {
    r.finished()
}

/// `wait`'s answer once the run is done: its summary, then the last lines of
/// its log, and the exit code `chatqd run wait` has: the run's own, 130 for a
/// stopped run, 255 where no code was recorded.
pub fn wait_reply(r: &Row, tail: &[String], now: Instant) -> Reply {
    let rec = &r.rec;
    let mut words = vec![tag(rec), shown_end(r)];
    let code = match (r.state(), rec.exit) {
        _ if r.view.unwatched => {
            words.push("exit code unknown".into());
            EXIT_UNKNOWN
        }
        (State::Lost, _) => {
            words.push("exit code unknown".into());
            EXIT_UNKNOWN
        }
        (State::Stopped, _) => EXIT_STOPPED,
        (State::Done | State::Failed, Some(e)) => {
            words.push(format!("exit {e}"));
            e as i32
        }
        (State::Failed, None) => {
            words.push("did not start".into());
            1
        }
        _ => 1,
    };
    if let Some(s) = r.elapsed_secs(now) {
        words.push(elapsed(s));
    }
    if let Some(c) = counts(rec) {
        words.push(c);
    }
    let mut lines = vec![format!("  {}", words.join("  "))];
    lines.extend(tail.iter().cloned());
    Reply { lines, code }
}

fn shown_end(r: &Row) -> String {
    if r.view.unwatched {
        "unwatched".into()
    } else {
        r.state().word().into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::cli::{EXIT_REFUSED, EXIT_STILL_STARTING};
    use super::super::{By, Ending, Summary, view};
    use super::*;
    use crate::time::{Flavour, parse_stamp, stamp_utc};

    fn t0() -> Instant {
        parse_stamp("2026-12-06T01:15:00.0000000Z", Flavour::Core).unwrap()
    }

    fn row(seq: i64, name: &str, state: State, f: impl FnOnce(&mut Record)) -> Row {
        let mut rec = Record {
            schema: 1,
            id: format!("20261206-1015{seq:02}-a3f1"),
            seq,
            name: name.into(),
            command: "cmd".into(),
            cwd: r"C:\_Workspace\p".into(),
            state,
            started_at: stamp_utc(t0()),
            ..Record::default()
        };
        f(&mut rec);
        let locked = matches!(rec.state, State::Running | State::Starting);
        let v = view(&rec, t0() + Span::hours(1), locked, |_, _| false);
        Row {
            rec,
            view: v,
            locked,
        }
    }

    fn now() -> Instant {
        t0() + Span::seconds(12 * 60 + 4)
    }

    fn ended(secs: i64) -> impl FnOnce(&mut Record) {
        move |r| r.ended_at = Some(stamp_utc(t0() + Span::seconds(secs)))
    }

    #[test]
    fn a_start_is_answered_by_what_the_record_says() {
        let mut rec = row(2, "tests", State::Starting, |_| {}).rec;
        let s = started(&rec, "C:/x/chatqd.exe");
        assert_eq!(
            (s.code, s.lines),
            (EXIT_STILL_STARTING, still_starting(&rec).lines)
        );
        rec.state = State::Running;
        assert_eq!(
            started(&rec, "C:/x/chatqd.exe"),
            start_reply(&rec, "C:/x/chatqd.exe")
        );
        // ended before it was looked at: still a start that happened
        rec.state = State::Failed;
        rec.exit = Some(3);
        assert_eq!(started(&rec, "e"), start_reply(&rec, "e"));
        rec.exit = None;
        rec.last_line = Some("the system cannot find the path".into());
        assert_eq!(
            started(&rec, "e"),
            Reply::say(
                "run #2 did not start: the system cannot find the path",
                EXIT_REFUSED
            )
        );
        rec.last_line = None;
        assert!(started(&rec, "e").lines[0].ends_with("no reason was recorded"));
    }

    #[test]
    fn elapsed_reads_as_minutes_and_seconds() {
        for (s, t) in [
            (0, "0s"),
            (45, "45s"),
            (60, "1m00"),
            (484, "8m04"),
            (1711, "28m31"),
            (3599, "59m59"),
            (3600, "1h00m"),
            (7384, "2h03m"),
            (-5, "0s"),
        ] {
            assert_eq!(elapsed(s), t);
        }
    }

    #[test]
    fn the_listing_is_the_plans() {
        let rows = vec![
            row(2, "tests", State::Running, |r| {
                r.ok = Some(41);
                r.fail = Some(0);
                r.last_line = Some("  ok    chatq board writes".into());
            }),
            row(1, "build", State::Failed, |r| {
                ended(190)(r);
                r.exit = Some(101);
                r.last_line = Some("error[E0599]: no method named ...".into());
            }),
            row(3, "stage", State::Running, |r| r.pid = Some(1)),
        ];
        // the third has no supervisor (the test gave it a free lock) and no command
        let mut rows = rows;
        rows[2] = {
            let rec = rows[2].rec.clone();
            let v = view(&rec, t0() + Span::minutes(8), false, |_, _| false);
            Row {
                rec,
                view: v,
                locked: false,
            }
        };
        let r = list_reply(&rows, false, now());
        assert_eq!(
            r.lines,
            [
                r#"  #2  running  12m04  tests   41 ok  0 FAIL   "  ok    chatq board writes""#,
                r#"  #-  failed    3m10  build   exit 101        "error[E0599]: no method named ...""#,
                "  #-  lost         -  stage   no exit code was recorded (restart, or chatqd run killed)",
            ]
        );
        assert_eq!(r.code, 0);
        assert!(r.render().ends_with("killed)\n"));
    }

    #[test]
    fn the_listing_leaves_out_what_ended_a_day_ago() {
        let old = row(1, "old", State::Done, |r| {
            r.started_at = stamp_utc(t0() - Span::hours(30));
            r.ended_at = Some(stamp_utc(t0() - Span::hours(29)));
            r.exit = Some(0);
        });
        let fresh = row(2, "fresh", State::Done, |r| {
            ended(60)(r);
            r.exit = Some(0);
        });
        let open = row(3, "open", State::Running, |r| {
            r.started_at = stamp_utc(t0() - Span::hours(30));
        });
        let rows = vec![old, fresh, open];
        let names = |all| {
            list_reply(&rows, all, now())
                .lines
                .iter()
                .map(|l| l.split_whitespace().nth(3).unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(false), ["fresh", "open"]);
        assert_eq!(names(true), ["old", "fresh", "open"]);
        assert_eq!(list_reply(&[], false, now()).lines, ["  no runs"]);
    }

    #[test]
    fn every_state_has_its_detail() {
        let d = |r: Row| detail(&r);
        let fresh = |r: &mut Record| r.started_at = stamp_utc(t0() + Span::minutes(55));
        assert_eq!(
            d(row(1, "a", State::Asked, fresh)),
            "waiting for you: chatrun -Go 1"
        );
        assert_eq!(d(row(1, "a", State::Starting, |_| {})), "");
        assert_eq!(d(row(1, "a", State::Done, |r| r.exit = Some(0))), "exit 0");
        assert_eq!(
            d(row(1, "a", State::Done, |r| {
                r.exit = Some(0);
                r.ok = Some(812);
                r.fail = Some(0);
            })),
            "812 ok  0 FAIL"
        );
        assert_eq!(
            d(row(1, "a", State::Failed, |r| {
                r.exit = Some(1);
                r.ok = Some(8);
                r.fail = Some(2);
            })),
            "exit 1  8 ok  2 FAIL"
        );
        assert_eq!(d(row(1, "a", State::Failed, |_| {})), "did not start");
        assert_eq!(d(row(1, "a", State::Stopped, |_| {})), "stopped");
        assert_eq!(d(row(1, "a", State::Refused, |_| {})), "refused");
        // asked two hours before the row was viewed
        let expired = row(1, "a", State::Asked, |_| {});
        assert_eq!(
            (expired.state(), detail(&expired).as_str()),
            (State::Refused, "not answered in time")
        );
        let unwatched = {
            let mut r = row(1, "a", State::Running, |r| r.pid = Some(3));
            r.view = view(&r.rec, t0(), false, |_, _| true);
            r
        };
        assert!(unwatched.view.unwatched);
        assert_eq!(
            detail(&unwatched),
            "its supervisor is gone: no exit code will be recorded"
        );
        assert_eq!(shown(&unwatched), "running");
    }

    #[test]
    fn json_rows_carry_the_run_and_the_line_that_waits() {
        let rows = vec![
            row(2, "tests", State::Running, |r| r.by = By::Mcp),
            row(1, "b", State::Done, |r| {
                ended(60)(r);
                r.exit = Some(0);
            }),
        ];
        let r = list_json_reply(&rows, true, now(), "C:/R/bin/current/x/chatqd.exe");
        assert_eq!((r.lines.len(), r.code), (1, 0));
        let v: Value = serde_json::from_str(&r.lines[0]).unwrap();
        let a = &v[0];
        assert_eq!(a["id"], "20261206-101502-a3f1");
        assert_eq!(
            (a["seq"].clone(), a["state"].clone(), a["by"].clone()),
            (json!(2), json!("running"), json!("mcp"))
        );
        assert_eq!(a["elapsed"], "12m04");
        assert_eq!(
            a["wait"],
            "\"C:/R/bin/current/x/chatqd.exe\" run wait 20261206-101502-a3f1"
        );
        assert_eq!(
            (a["exit"].clone(), a["endedAt"].clone()),
            (Value::Null, Value::Null)
        );
        // an ended run's seq is gone: it is reused
        assert_eq!(v[1]["seq"], Value::Null);
        assert_eq!(v[1]["exit"], 0);
        assert_eq!(v[1]["elapsed"], "1m00");
    }

    #[test]
    fn start_says_where_the_log_is_and_how_to_wait() {
        let rec = row(2, "tests", State::Starting, |r| r.breakaway = Some(true)).rec;
        let r = start_reply(&rec, "C:/R/bin/current/x/chatqd.exe");
        assert_eq!(
            r.lines,
            [
                r"  run #2 20261206-101502-a3f1  tests  (C:\_Workspace\p)".to_string(),
                format!("  log   data{SEP}runs{SEP}20261206-101502-a3f1.log"),
                "  wait  chatrun -Wait 20261206-101502-a3f1     stop  chatrun -Stop 20261206-101502-a3f1".into(),
                r#"  task  "C:/R/bin/current/x/chatqd.exe" run wait 20261206-101502-a3f1"#.into(),
            ]
        );
        let mut dies = rec.clone();
        dies.breakaway = Some(false);
        let r = start_reply(&dies, "x");
        assert_eq!(r.lines.last().unwrap(), "  this run dies with its session");
        assert_eq!(r.lines.len(), 5);
        let s = still_starting(&rec);
        assert_eq!(
            (s.lines, s.code),
            (
                vec!["run #2 is still starting: chatruns".to_string()],
                EXIT_STILL_STARTING
            )
        );
    }

    #[test]
    fn stop_and_refuse_answer_in_one_line() {
        let rec = row(2, "tests", State::Running, |_| {}).rec;
        assert_eq!(
            stop_reply(&rec, Stopped::Stopping).lines,
            ["  #2 tests  stopping (its supervisor ends the tree within 1 s)"]
        );
        assert_eq!(
            stop_reply(&rec, Stopped::Stopped).lines,
            ["  #2 tests  stopped"]
        );
        assert_eq!(
            stop_reply(&rec, Stopped::AlreadyEnded).lines,
            ["  #2 tests  already ended"]
        );
        assert_eq!(refuse_reply(&rec).lines, ["  #2 tests  refused"]);
    }

    #[test]
    fn wait_ends_with_the_runs_own_code() {
        let tail = vec!["last".to_string(), "lines".to_string()];
        let mut done = row(2, "tests", State::Done, |r| {
            r.exit = Some(0);
            r.ok = Some(812);
            r.fail = Some(0);
        });
        done.rec.ended_at = Some(stamp_utc(t0() + Span::seconds(28 * 60 + 31)));
        let r = wait_reply(&done, &tail, now());
        assert_eq!(
            r.lines,
            [
                "  #2 tests  done  exit 0  28m31  812 ok  0 FAIL",
                "last",
                "lines"
            ]
        );
        assert_eq!(r.code, 0);

        let failed = row(1, "b", State::Failed, |r| {
            r.exit = Some(3);
            ended(61)(r);
        });
        let r = wait_reply(&failed, &[], now());
        assert_eq!(
            (r.lines[0].as_str(), r.code),
            ("  #1 b  failed  exit 3  1m01", 3)
        );

        let stopped = row(1, "b", State::Stopped, ended(5));
        let r = wait_reply(&stopped, &[], now());
        assert_eq!((r.lines[0].as_str(), r.code), ("  #1 b  stopped  5s", 130));

        let mut lost = row(1, "b", State::Running, |r| r.pid = Some(1));
        lost.view = view(&lost.rec, t0() + Span::minutes(5), false, |_, _| false);
        let r = wait_reply(&lost, &[], now());
        assert_eq!(
            (r.lines[0].as_str(), r.code),
            ("  #1 b  lost  exit code unknown", 255)
        );
        assert!(wait_done(&lost));

        let mut unwatched = row(1, "b", State::Running, |r| r.pid = Some(1));
        unwatched.view = view(&unwatched.rec, t0(), false, |_, _| true);
        let r = wait_reply(&unwatched, &[], now());
        assert_eq!(
            (r.lines[0].as_str(), r.code),
            ("  #1 b  unwatched  exit code unknown  12m04", 255)
        );
        assert!(wait_done(&unwatched));

        let mut never = row(1, "b", State::Failed, |_| {});
        never.rec.last_line = Some("CreateProcess failed".into());
        let r = wait_reply(&never, &[], now());
        assert_eq!(
            (r.lines[0].as_str(), r.code),
            ("  #1 b  failed  did not start  12m04", 1)
        );

        // still going: not done
        assert!(!wait_done(&row(1, "b", State::Running, |_| {})));
        assert!(!wait_done(&row(1, "b", State::Starting, |_| {})));
        let _ = (EXIT_REFUSED, Ending::Stopped, Summary::default());
    }

    #[test]
    fn complete_prints_one_candidate_a_line() {
        let rows = vec![row(2, "tests", State::Running, |_| {})];
        assert_eq!(complete_reply(&rows, "t").lines, ["tests"]);
        assert_eq!(complete_reply(&rows, "t").render(), "tests\n");
        assert!(complete_reply(&rows, "zz").lines.is_empty());
    }

    #[test]
    fn nothing_is_written_to_stderr() {
        // Reply has lines and a code, and render() the one text for stdout;
        // there is no second channel to write to
        let r = Reply::refused(&super::super::cli::Refusal::NoRun("9".into()));
        assert_eq!((r.render().as_str(), r.code), ("no run 9\n", EXIT_REFUSED));
    }
}
