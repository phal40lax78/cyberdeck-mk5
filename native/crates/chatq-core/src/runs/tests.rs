#[cfg(windows)]
use super::cli::Refusal;
use super::*;
use crate::time::Flavour;
use chrono::Duration as Span;
#[cfg(windows)]
use chrono::Utc;
use std::fs;

fn t0() -> Instant {
    parse_stamp("2026-12-06T01:15:00.0000000Z", Flavour::Core).unwrap()
}

fn id(n: u32) -> String {
    format!("20261206-1015{n:02}-{n:04x}")
}

fn rec(n: u32, state: State) -> Record {
    Record {
        schema: SCHEMA,
        id: id(n),
        seq: i64::from(n),
        name: format!("run{n}"),
        command: "echo hi".into(),
        cwd: r"C:\w".into(),
        state,
        started_at: stamp_utc(t0()),
        ..Record::default()
    }
}

/// A sandbox root under native/target/test-data, empty.
fn root(name: &str) -> Paths {
    let d = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/core-runs")
        .join(name);
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let d = d.canonicalize().unwrap();
    Paths::new(d.to_string_lossy().trim_start_matches(r"\\?\"))
}

fn kst() -> Zone {
    Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap())
}

#[cfg(windows)]
fn new_run<'a>(command: &'a str, cwd: &'a str) -> NewRun<'a> {
    NewRun {
        command,
        name: None,
        cwd,
        by: By::Cli,
        ask: false,
    }
}

// --- view ----------------------------------------------------------------------------

fn shown(r: &Record, now: Instant, locked: bool, alive: bool) -> (State, bool) {
    let v = view(r, now, locked, |_, _| alive);
    (v.state, v.unwatched)
}

#[test]
fn the_shown_state_of_every_stored_state() {
    let now = t0() + Span::minutes(30);
    let mut running = rec(1, State::Running);
    running.pid = Some(4242);
    running.pid_start = Some(1);
    // a supervisor holds the lock: as stored, whatever the command does
    assert_eq!(shown(&running, now, true, false), (State::Running, false));
    // no supervisor, the command is there: running, and nobody will see it end
    assert_eq!(shown(&running, now, false, true), (State::Running, true));
    // no supervisor and no command: no exit code, ever
    assert_eq!(shown(&running, now, false, false), (State::Lost, false));
    // running with no pid recorded is not a run
    let mut nopid = rec(2, State::Running);
    assert_eq!(shown(&nopid, now, false, true), (State::Lost, false));
    nopid.state = State::Starting;
    assert_eq!(shown(&nopid, now, true, false), (State::Starting, false));
    assert_eq!(shown(&nopid, now, false, false), (State::Lost, false));
    // a run just created has no supervisor yet
    let fresh = t0() + Span::seconds(START_GRACE_SECS);
    assert_eq!(shown(&nopid, fresh, false, false), (State::Starting, false));
    let late = t0() + Span::seconds(START_GRACE_SECS + 1);
    assert_eq!(shown(&nopid, late, false, false), (State::Lost, false));
    // the supervisor died after it wrote the pid, before the run was told
    // to go: the command is there, so it can still be stopped
    let mut half = rec(3, State::Starting);
    half.pid = Some(7);
    assert_eq!(shown(&half, now, false, true), (State::Running, true));
    assert_eq!(shown(&half, now, false, false), (State::Lost, false));
    // an ended run is as stored
    for s in [State::Done, State::Failed, State::Stopped, State::Refused] {
        assert_eq!(shown(&rec(4, s), now, false, false), (s, false));
    }
}

#[test]
fn an_ask_unanswered_for_ten_minutes_is_refused() {
    let a = rec(1, State::Asked);
    let at = |secs| shown(&a, t0() + Span::seconds(secs), false, false).0;
    assert_eq!(at(0), State::Asked);
    assert_eq!(at(ASK_EXPIRES_SECS), State::Asked);
    assert_eq!(at(ASK_EXPIRES_SECS + 1), State::Refused);
}

#[test]
fn the_alive_test_is_asked_only_when_the_lock_is_free() {
    let mut r = rec(1, State::Running);
    r.pid = Some(1);
    let _ = view(&r, t0(), true, |_, _| panic!("asked with the lock held"));
    let _ = view(&rec(1, State::Done), t0(), false, |_, _| {
        panic!("asked of a done run")
    });
    let mut seen = None;
    let _ = view(&r, t0(), false, |p, s| {
        seen = Some((p, s));
        true
    });
    assert_eq!(seen, Some((1, None)));
}

#[test]
fn a_pid_reused_is_told_by_its_start() {
    let s = 133_000_000_000_000_000u64;
    assert!(start_matches(Some(s), Some(s)));
    assert!(start_matches(Some(s), Some(s + START_TOLERANCE_TICKS)));
    assert!(start_matches(Some(s + START_TOLERANCE_TICKS), Some(s)));
    assert!(!start_matches(Some(s), Some(s + START_TOLERANCE_TICKS + 1)));
    assert!(!start_matches(Some(s + 6_000_000_000), Some(s)));
    // a start that cannot be read lets the pid pass, as everywhere here
    assert!(start_matches(Some(s), None));
    assert!(start_matches(None, Some(s)));
}

#[cfg(windows)]
#[test]
fn this_process_is_alive_with_its_start_and_a_reused_pid_is_not() {
    let me = std::process::id();
    let start = procs::start_of(me);
    let p = Procs::new();
    assert!(p.alive(me, start));
    assert!(!p.alive(me, start.map(|s| s + 10 * START_TOLERANCE_TICKS)));
    assert!(p.alive(me, None));
}

#[test]
fn elapsed_runs_to_the_end_or_to_now() {
    let row = |r: Record, now| {
        let locked = r.state == State::Running;
        let view = view(&r, now, locked, |_, _| false);
        Row {
            rec: r,
            view,
            locked,
        }
    };
    let now = t0() + Span::seconds(125);
    assert_eq!(
        row(rec(1, State::Running), now).elapsed_secs(now),
        Some(125)
    );
    let mut done = rec(2, State::Done);
    done.ended_at = Some(stamp_utc(t0() + Span::seconds(40)));
    assert_eq!(row(done, now).elapsed_secs(now), Some(40));
    // lost: its end is not known
    let mut lost = rec(3, State::Running);
    lost.pid = Some(1);
    let l = Row {
        view: view(&lost, now, false, |_, _| false),
        rec: lost,
        locked: false,
    };
    assert_eq!(l.state(), State::Lost);
    assert_eq!(l.elapsed_secs(now), None);
    assert!(l.finished() && !l.open());
}

// --- ids, names, refs ----------------------------------------------------------------

#[test]
fn an_id_is_the_local_time_and_four_hex_digits() {
    // 01:15 UTC is 10:15 in +09:00
    assert_eq!(new_id(t0(), kst(), 0xa3f1), "20261206-101500-a3f1");
    assert_eq!(new_id(t0(), kst(), 0x0a), "20261206-101500-000a");
    assert!(is_id("20261206-101500-a3f1"));
    for bad in [
        "",
        "20261206-101500-A3F1",
        "20261206-101500-a3f",
        "20261206_101500-a3f1",
        "../20261206-101500-a3f1",
        "2",
    ] {
        assert!(!is_id(bad), "{bad}");
    }
}

#[test]
fn a_name_is_clean_and_defaults_to_the_program() {
    assert_eq!(clean_name("  tests\u{202e}\u{1b}[0m\r\n "), "tests[0m");
    assert_eq!(clean_name(&"x".repeat(90)).chars().count(), NAME_CHARS);
    assert_eq!(
        default_name(r#"powershell -NoProfile -File tests\run-tests.ps1"#),
        "powershell"
    );
    assert_eq!(
        default_name(r#""C:\Program Files\x\build.cmd" /q"#),
        "build"
    );
    assert_eq!(default_name("  cargo test"), "cargo");
    assert_eq!(default_name("./gradlew.bat build"), "gradlew");
    assert_eq!(default_name(""), "run");
    assert_eq!(default_name("\"\""), "run");
}

fn rows(list: Vec<(Record, bool)>) -> Vec<Row> {
    let now = t0() + Span::minutes(1);
    list.into_iter()
        .map(|(rec, alive)| {
            let locked = rec.state == State::Running && alive;
            let view = view(&rec, now, locked, |_, _| false);
            Row { rec, view, locked }
        })
        .collect()
}

#[test]
fn a_ref_is_an_id_an_open_seq_or_the_newest_name() {
    let mut old = rec(1, State::Done);
    old.seq = 2;
    old.name = "build".into();
    let mut newer = rec(2, State::Running);
    newer.seq = 2;
    newer.name = "Build".into();
    let mut third = rec(3, State::Failed);
    third.seq = 3;
    third.name = "7".into();
    // newest first, as load gives them
    let r = rows(vec![(third, false), (newer, true), (old, false)]);
    let f = |s: &str| find(&r, s).map(|x| x.rec.id.clone());
    // the seq 2 is the open run's, not the ended one's
    assert_eq!(f("2"), Some(id(2)));
    assert_eq!(f("#2"), Some(id(2)));
    // an id, whatever its state
    assert_eq!(f(&id(1)), Some(id(1)));
    assert_eq!(f(&id(3)), Some(id(3)));
    // a name: the newest, any case
    assert_eq!(f("build"), Some(id(2)));
    assert_eq!(f(" BUILD "), Some(id(2)));
    // a seq that is not open is no seq: it can still be a name
    assert_eq!(f("3"), None);
    assert_eq!(f("7"), Some(id(3)));
    assert_eq!(f("9"), None);
    assert_eq!(f(""), None);
    assert_eq!(f("20261206-101500-ffff"), None);
}

#[test]
fn tab_completion_offers_seqs_ids_and_names() {
    let mut a = rec(1, State::Running);
    a.name = "tests".into();
    let mut b = rec(2, State::Done);
    b.name = "tests".into();
    let mut c = rec(12, State::Running);
    c.name = "build".into();
    let r = rows(vec![(c, true), (b, false), (a, true)]);
    assert_eq!(complete(&r, "1"), ["12", "1"]);
    assert_eq!(complete(&r, "TE"), ["tests"]);
    assert_eq!(complete(&r, "2026"), [id(12), id(2), id(1)]);
    assert!(complete(&r, "zz").is_empty());
    assert_eq!(complete(&r, "").len(), 2 + 3 + 2);
}

// --- the log's summary ---------------------------------------------------------------

fn scanned(bytes: &[u8]) -> Summary {
    let mut s = Scan::default();
    s.feed(bytes);
    s.summary(true)
}

fn sum(ok: u64, fail: u64, last: &str) -> Summary {
    Summary {
        ok,
        fail,
        last_line: last.into(),
    }
}

#[test]
fn a_log_is_counted_by_its_ok_and_fail_lines_at_column_two() {
    let log = "\n  ok    a\n  ok    b\n  FAIL  c  detail\nsome output\n  ok    d\n";
    assert_eq!(scanned(log.as_bytes()), sum(3, 1, "  ok    d"));
    // not the tag: another column, another word, a bare tag, the other case
    for l in [
        "ok    a",
        " ok  a",
        "   ok  a",
        "  okay",
        "  Ok a",
        "  fail a",
        "x  ok a",
        "  FAILED x",
    ] {
        assert_eq!(
            scanned(l.as_bytes()).ok + scanned(l.as_bytes()).fail,
            0,
            "{l:?}"
        );
    }
    assert_eq!(scanned(b"  ok").ok, 1);
    assert_eq!(scanned(b"  FAIL\t x").fail, 1);
    assert_eq!(scanned(b""), sum(0, 0, ""));
    assert_eq!(scanned(b"\n\n  \n"), sum(0, 0, ""));
}

#[test]
fn line_ends_blanks_escapes_and_a_bom_are_read_through() {
    // CRLF, a lone CR (a progress bar), LF; blank lines and trailing blanks
    assert_eq!(
        scanned(b"  ok a\r\n  FAIL b\r\n\r\n  ok c\r\n   \r\n"),
        sum(2, 1, "  ok c")
    );
    assert_eq!(scanned(b"10%\r50%\r  ok done\r"), sum(1, 0, "  ok done"));
    assert_eq!(scanned(b"last line   \t \n\n"), sum(0, 0, "last line"));
    // colour and cursor codes
    assert_eq!(
        scanned(
            b"\x1b[32m  ok    green\x1b[0m\n\x1b[1;31m  FAIL  red\x1b[K\n\x1b]0;title\x07done\n"
        ),
        sum(1, 1, "done")
    );
    // a BOM on the first line only
    assert_eq!(
        scanned(b"\xEF\xBB\xBF  ok a\n  ok b\n"),
        sum(2, 0, "  ok b")
    );
    assert_eq!(scanned(b"x\n\xEF\xBB\xBF  ok b\n").ok, 0);
    // bytes that are not UTF-8 are replaced, not fatal
    assert_eq!(
        scanned(b"  ok caf\xE9 \xFF\n"),
        sum(1, 0, "  ok caf\u{fffd} \u{fffd}")
    );
    // Hangul reaches the last line whole
    let ko = "  ok    \u{d55c}\u{ae00} \u{c2dc}\u{d5d8}\n";
    assert_eq!(scanned(ko.as_bytes()), sum(1, 0, ko.trim_end()));
    // a long line is cut
    let long = format!("{}\n", "x".repeat(900));
    assert_eq!(
        scanned(long.as_bytes()).last_line.chars().count(),
        LAST_LINE_CHARS
    );
}

#[test]
fn a_last_line_not_ended_counts_for_a_run_that_ended_only() {
    let mut s = Scan::default();
    s.feed(b"  ok a\n  FAIL b");
    assert_eq!(s.summary(false), sum(1, 0, "  ok a"));
    assert_eq!(s.summary(true), sum(1, 1, "  FAIL b"));
    // asking did not end the line
    s.feed(b"ed\n");
    assert_eq!(s.summary(false), sum(1, 1, "  FAIL bed"));
}

#[test]
fn a_log_read_in_pieces_gives_what_the_whole_does() {
    let mut log: Vec<u8> = b"\xEF\xBB\xBF".to_vec();
    for i in 0..40 {
        log.extend_from_slice(format!("  ok    case {i} \u{d55c}\r\n").as_bytes());
        if i % 7 == 0 {
            log.extend_from_slice(b"  FAIL  bad\n\x1b[31mred\x1b[0m\n10%\r20%\r");
        }
    }
    log.extend_from_slice(b"  ok    last, no newline");
    let whole = scanned(&log);
    assert_eq!((whole.ok, whole.fail), (41, 6));
    for piece in [1, 2, 3, 5, 64, 1000] {
        let mut s = Scan::default();
        for c in log.chunks(piece) {
            s.feed(c);
        }
        assert_eq!(s.summary(true), whole, "pieces of {piece}");
    }
}

#[test]
fn a_file_is_read_in_chunks_and_from_an_offset() {
    let d = root("scan").runs_dir();
    fs::create_dir_all(&d).unwrap();
    let f = d.join("a.log");
    // far more than one chunk, lines that straddle chunk ends
    let mut text = String::new();
    for i in 0..9000 {
        text.push_str(&format!(
            "  ok    case number {i} with some padding to make it longer\n"
        ));
        if i % 1000 == 0 {
            text.push_str("  FAIL  one\n");
        }
    }
    assert!(text.len() > 3 * CHUNK);
    fs::write(&f, &text).unwrap();
    assert_eq!(
        summarize(&f).unwrap(),
        sum(
            9000,
            9,
            "  ok    case number 8999 with some padding to make it longer"
        )
    );
    // the run goes on writing: resume at the offset it left, with a line half written
    let (head, tail) = text.split_at(text.len() / 2 + 7);
    fs::write(&f, head).unwrap();
    let mut s = Scan::default();
    let at = scan_from(&f, 0, &mut s).unwrap();
    assert_eq!(at, head.len() as u64);
    fs::write(&f, &text).unwrap();
    assert_eq!(scan_from(&f, at, &mut s).unwrap(), text.len() as u64);
    assert_eq!(s.summary(true), summarize(&f).unwrap());
    assert!(!tail.is_empty());
    assert!(summarize(&d.join("missing.log")).is_err());
}

#[test]
fn a_tail_is_read_from_the_end() {
    let d = root("tail").runs_dir();
    fs::create_dir_all(&d).unwrap();
    let f = d.join("a.log");
    fs::write(&f, "a\r\nb\r\n\r\nc  \r\n\r\n\r\n").unwrap();
    assert_eq!(tail_lines(&f, 60, None).unwrap(), ["a", "b", "", "c"]);
    assert_eq!(tail_lines(&f, 2, None).unwrap(), ["", "c"]);
    assert_eq!(tail_lines(&f, 0, None).unwrap(), Vec::<String>::new());
    assert_eq!(tail_lines(&f, 60, Some("B")).unwrap(), ["b"]);
    assert_eq!(
        tail_lines(&f, 60, Some("nope")).unwrap(),
        Vec::<String>::new()
    );
    fs::write(&f, "").unwrap();
    assert!(tail_lines(&f, 5, None).unwrap().is_empty());
    fs::write(&f, b"\xEF\xBB\xBFfirst\nsecond").unwrap();
    assert_eq!(tail_lines(&f, 9, None).unwrap(), ["first", "second"]);
    // a log bigger than a chunk: the line the read starts in is not whole, so it is left out
    let mut big = String::new();
    for i in 0..5000 {
        big.push_str(&format!("line {i:05} {}\n", "y".repeat(30)));
    }
    fs::write(&f, &big).unwrap();
    let t = tail_lines(&f, 5, None).unwrap();
    assert_eq!(t.len(), 5);
    assert_eq!(t[4], format!("line 04999 {}", "y".repeat(30)));
    assert_eq!(t[0], format!("line 04995 {}", "y".repeat(30)));
    let all = tail_lines(&f, 500_000, None).unwrap();
    assert!(all.len() < 5000 && all.len() > 1000);
    assert!(
        all.iter()
            .all(|l| l.starts_with("line ") && l.ends_with('y'))
    );
    // a long line is cut, and the lot kept under the cap, the oldest dropped
    fs::write(&f, format!("{}\n", "z".repeat(2000))).unwrap();
    assert_eq!(
        tail_lines(&f, 5, None).unwrap()[0].chars().count(),
        TAIL_LINE_CHARS
    );
    let wide: String = (0..400)
        .map(|i| format!("{i:03}{}\n", "w".repeat(300)))
        .collect();
    fs::write(&f, wide).unwrap();
    let t = tail_lines(&f, 400, None).unwrap();
    let total: usize = t.iter().map(|l| l.chars().count() + 1).sum();
    assert!(total < TAIL_CHARS_MAX, "{total}");
    assert!(t.last().unwrap().starts_with("399"));
}

// --- the store -----------------------------------------------------------------------

#[test]
fn a_record_round_trips_and_a_bad_one_is_left_out() {
    let p = root("store");
    let mut r = rec(1, State::Failed);
    r.exit = Some(3);
    r.pid = Some(42);
    r.pid_start = Some(133_000_000_000_000_000);
    r.last_line = Some("한글 \"quoted\" \\".into());
    r.breakaway = Some(true);
    write(&p, &r).unwrap();
    assert_eq!(read(&p, &r.id), Some(r.clone()));
    let text = fs::read_to_string(record_path(&p, &r.id)).unwrap();
    assert!(
        text.contains("\"pidStart\"")
            && text.contains("\"startedAt\"")
            && text.contains("\"state\": \"failed\""),
        "{text}"
    );
    fs::write(record_path(&p, &id(2)), "{not json").unwrap();
    fs::write(record_path(&p, &id(3)), format!(r#"{{"id":"{}"}}"#, id(9))).unwrap();
    fs::write(p.runs_dir().join("notes.json"), "{}").unwrap();
    // an old record missing fields still reads; a record of another name does not
    fs::write(
        record_path(&p, &id(4)),
        format!(r#"{{"id":"{}","seq":4,"state":"done"}}"#, id(4)),
    )
    .unwrap();
    let all: Vec<String> = read_all(&p).into_iter().map(|r| r.id).collect();
    assert_eq!(all.len(), 2);
    assert!(all.contains(&id(1)) && all.contains(&id(4)));
    assert_eq!(read(&p, "../x"), None);
    assert_eq!(read(&p, &id(7)), None);
}

#[cfg(windows)]
#[test]
fn a_run_takes_the_lowest_seq_no_open_run_has() {
    let p = root("create");
    let procs = Procs::new();
    let now = t0();
    let mk = |cmd: &str| create(&p, &new_run(cmd, r"C:\work"), now, kst(), &procs).unwrap();
    let a = mk("echo a");
    let b = mk("echo b");
    let c = mk("echo c");
    assert_eq!((a.seq, b.seq, c.seq), (1, 2, 3));
    assert!(is_id(&a.id) && a.id != b.id);
    assert_eq!(
        (a.state, a.by, a.schema),
        (State::Starting, By::Cli, SCHEMA)
    );
    assert_eq!(
        (a.name.as_str(), a.cwd.as_str(), a.command.as_str()),
        ("echo", r"C:\work", "echo a")
    );
    assert!(a.id.starts_with("20261206-1015"));
    // run 2 ends; its number comes back, a failed or lost one does not hold it
    let mut done = b.clone();
    done.state = State::Done;
    write(&p, &done).unwrap();
    assert_eq!(mk("echo d").seq, 2);
    let mut failed = a.clone();
    failed.state = State::Failed;
    write(&p, &failed).unwrap();
    assert_eq!(mk("echo e").seq, 1);
    assert_eq!(mk("echo f").seq, 4);
    // what was stored is what came back
    assert_eq!(read(&p, &c.id), Some(c));
    // a name given is cleaned
    let n = create(
        &p,
        &NewRun {
            name: Some(" \u{202e}tests "),
            ..new_run("x", r"C:\work")
        },
        now,
        kst(),
        &procs,
    )
    .unwrap();
    assert_eq!(n.name, "tests");
}

#[cfg(windows)]
#[test]
fn a_start_is_refused_before_anything_is_written() {
    let p = root("refuse");
    let procs = Procs::new();
    let one =
        |cmd: &str, cwd: &str| create(&p, &new_run(cmd, cwd), t0(), kst(), &procs).unwrap_err();
    assert_eq!(one("echo a\necho b", r"C:\w"), Refusal::OneLine);
    assert_eq!(one("echo a\r", r"C:\w"), Refusal::OneLine);
    assert_eq!(one("   ", r"C:\w"), Refusal::Usage);
    assert_eq!(one("", r"C:\w"), Refusal::Usage);
    let data = p.data.clone();
    assert_eq!(one("dir", &data), Refusal::CwdInData);
    assert_eq!(one("dir", &format!("{data}\\runs")), Refusal::CwdInData);
    assert_eq!(
        one("dir", &data.to_uppercase().replace('\\', "/")),
        Refusal::CwdInData
    );
    assert!(read_all(&p).is_empty());
    // beside the data folder is fine
    assert!(
        create(
            &p,
            &new_run("dir", &format!("{data}x")),
            t0(),
            kst(),
            &procs
        )
        .is_ok()
    );
}

#[cfg(windows)]
#[test]
fn asks_are_capped_and_answered() {
    let p = root("ask");
    let procs = Procs::new();
    let now = t0();
    let ask = |cmd: &str| {
        create(
            &p,
            &NewRun {
                by: By::Mcp,
                ask: true,
                ..new_run(cmd, r"C:\work")
            },
            now,
            kst(),
            &procs,
        )
    };
    let first = ask("make").unwrap();
    assert_eq!(first.state, State::Asked);
    assert_eq!(
        first.ask_hash.as_deref(),
        Some(ask_hash(r"C:\work", "make").as_str())
    );
    assert_ne!(ask_hash(r"C:\work", "make"), ask_hash(r"C:\work", "make "));
    assert_ne!(ask_hash(r"C:\work", "make"), ask_hash(r"C:\wor", "kmake"));
    for i in 1..ASKS_MAX {
        ask(&format!("make {i}")).unwrap();
    }
    assert_eq!(ask("one too many").unwrap_err(), Refusal::TooManyAsks);
    // an unanswered ask older than ten minutes is refused, and frees its place
    let later = now + Span::seconds(ASK_EXPIRES_SECS + 1);
    assert!(
        create(
            &p,
            &NewRun {
                by: By::Mcp,
                ask: true,
                ..new_run("late", r"C:\work")
            },
            later,
            kst(),
            &procs
        )
        .is_ok()
    );

    // go: starting, from now
    let go_at = now + Span::seconds(30);
    let started = go(&p, &first.id, go_at, &procs).unwrap();
    assert_eq!(
        (started.state, started.started_at.as_str()),
        (State::Starting, stamp_utc(go_at).as_str())
    );
    assert_eq!(read(&p, &first.id), Some(started));
    // it is not asked any more
    assert_eq!(
        go(&p, &first.id, go_at, &procs).unwrap_err(),
        Refusal::NotAsked {
            seq: first.seq,
            state: State::Starting
        }
    );
    assert_eq!(
        refuse(&p, &first.id, go_at, &procs).unwrap_err(),
        Refusal::NotAsked {
            seq: first.seq,
            state: State::Starting
        }
    );
    assert_eq!(
        go(&p, &id(55), go_at, &procs).unwrap_err(),
        Refusal::NoRun(id(55))
    );

    // refuse
    let second = read_all(&p)
        .into_iter()
        .find(|r| r.command == "make 1")
        .unwrap();
    let refused = refuse(&p, &second.id, go_at, &procs).unwrap();
    assert_eq!(refused.state, State::Refused);
    assert!(refused.ended_at.is_some());

    // an ask changed after it was made is refused, and stays refused
    let mut swapped = read_all(&p)
        .into_iter()
        .find(|r| r.command == "make 2")
        .unwrap();
    swapped.command = "del /s /q C:\\".into();
    write(&p, &swapped).unwrap();
    assert_eq!(
        go(&p, &swapped.id, go_at, &procs).unwrap_err(),
        Refusal::AskChanged
    );
    assert_eq!(read(&p, &swapped.id).unwrap().state, State::Refused);

    // an expired one cannot be started
    let expired = read_all(&p)
        .into_iter()
        .find(|r| r.command == "make 3")
        .unwrap();
    assert_eq!(
        go(
            &p,
            &expired.id,
            now + Span::seconds(ASK_EXPIRES_SECS + 5),
            &procs
        )
        .unwrap_err(),
        Refusal::NotAsked {
            seq: expired.seq,
            state: State::Refused
        }
    );
}

#[test]
fn a_record_is_finished_with_its_totals() {
    let s = sum(41, 2, "  FAIL  x");
    let at = t0() + Span::seconds(90);
    let mut r = rec(1, State::Running);
    r.finish(Ending::Exit(0), at, &s);
    assert_eq!(
        (r.state, r.exit, r.ok, r.fail),
        (State::Done, Some(0), Some(41), Some(2))
    );
    assert_eq!(
        (r.ended_at.clone(), r.last_line.as_deref()),
        (Some(stamp_utc(at)), Some("  FAIL  x"))
    );
    let mut r = rec(1, State::Running);
    r.finish(Ending::Exit(101), at, &s);
    assert_eq!((r.state, r.exit), (State::Failed, Some(101)));
    let mut r = rec(1, State::Running);
    r.finish(Ending::Stopped, at, &s);
    assert_eq!((r.state, r.exit, r.ok), (State::Stopped, None, Some(41)));
    let mut r = rec(1, State::Starting);
    r.finish(Ending::NotStarted("CreateProcess failed: 2".into()), at, &s);
    assert_eq!(
        (r.state, r.exit, r.ok, r.last_line.as_deref()),
        (State::Failed, None, None, Some("CreateProcess failed: 2"))
    );
}

// --- stop ----------------------------------------------------------------------------

/// A hidden sleeper standing for a run's command, killed by its pid on drop.
#[cfg(windows)]
struct Sleeper(std::process::Child);

#[cfg(windows)]
impl Sleeper {
    fn new() -> Sleeper {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        Sleeper(
            Command::new("ping")
                .args(["-n", "120", "127.0.0.1"])
                .stdout(Stdio::null())
                .creation_flags(0x0800_0000)
                .spawn()
                .unwrap(),
        )
    }
    fn pid(&self) -> u32 {
        self.0.id()
    }
}

#[cfg(windows)]
impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(windows)]
fn running_record(p: &Paths, n: u32, by: By, s: &Sleeper, now: Instant) -> Record {
    let mut r = rec(n, State::Running);
    r.by = by;
    r.started_at = stamp_utc(now - Span::seconds(60));
    r.pid = Some(s.pid());
    r.pid_start = procs::start_of(s.pid());
    write(p, &r).unwrap();
    fs::write(log_path(p, &r.id), "  ok    a\n  FAIL  b\n  ok    c\n").unwrap();
    r
}

#[cfg(windows)]
#[test]
fn a_stop_with_no_supervisor_ends_the_tree_and_records_stopped() {
    let p = root("stop-unwatched");
    let now = Utc::now();
    let s = Sleeper::new();
    let r = running_record(&p, 1, By::Cli, &s, now);
    let procs = Procs::new();
    let rows = load(&p, now, &procs);
    assert_eq!(
        (rows[0].state(), rows[0].view.unwatched),
        (State::Running, true)
    );
    assert_eq!(
        stop(&p, &r.id, By::Overlay, now, &Procs::new()),
        Ok(Stopped::Stopped)
    );
    assert!(!procs::alive(s.pid()));
    let after = read(&p, &r.id).unwrap();
    assert_eq!((after.state, after.exit), (State::Stopped, None));
    assert_eq!(
        (after.ok, after.fail, after.last_line.as_deref()),
        (Some(2), Some(1), Some("  ok    c"))
    );
    assert!(after.ended_at.is_some());
    // a second stop sees an ended run
    assert_eq!(
        stop(&p, &r.id, By::Cli, now, &Procs::new()),
        Ok(Stopped::AlreadyEnded)
    );
    assert!(!lock_path(&p, &r.id).exists() || !fsx::lock_held(&lock_path(&p, &r.id)));
}

#[cfg(windows)]
#[test]
fn a_stop_asks_a_supervisor_that_is_there() {
    let p = root("stop-held");
    let now = Utc::now();
    let s = Sleeper::new();
    let r = running_record(&p, 1, By::Mcp, &s, now);
    let supervisor = fsx::try_lock(&lock_path(&p, &r.id)).unwrap();
    assert_eq!(stop_requested(&p, &r.id), None);
    assert_eq!(
        stop(&p, &r.id, By::Mcp, now, &Procs::new()),
        Ok(Stopped::Stopping)
    );
    assert_eq!(stop_requested(&p, &r.id).as_deref(), Some("mcp"));
    // nothing was killed or written: the supervisor does that
    assert!(procs::alive(s.pid()));
    assert_eq!(read(&p, &r.id).unwrap().state, State::Running);
    drop(supervisor);
}

#[cfg(windows)]
#[test]
fn a_stop_has_its_limits() {
    let p = root("stop-limits");
    let now = Utc::now();
    let s = Sleeper::new();
    // MCP stops only what MCP started
    let cli = running_record(&p, 1, By::Cli, &s, now);
    let _sup = fsx::try_lock(&lock_path(&p, &cli.id)).unwrap();
    assert_eq!(
        stop(&p, &cli.id, By::Mcp, now, &Procs::new()),
        Err(Refusal::NotYours)
    );
    assert_eq!(stop_requested(&p, &cli.id), None);
    assert_eq!(
        stop(&p, &cli.id, By::Cli, now, &Procs::new()),
        Ok(Stopped::Stopping)
    );
    // an ask is refused, not stopped
    let mut asked = rec(2, State::Asked);
    asked.started_at = stamp_utc(now);
    write(&p, &asked).unwrap();
    assert_eq!(
        stop(&p, &asked.id, By::Cli, now, &Procs::new()),
        Err(Refusal::OnlyAsked(2))
    );
    for (n, st) in [
        (3, State::Done),
        (4, State::Failed),
        (5, State::Stopped),
        (6, State::Refused),
    ] {
        write(&p, &rec(n, st)).unwrap();
        assert_eq!(
            stop(&p, &id(n), By::Mcp, now, &Procs::new()),
            Err(Refusal::NotYours)
        );
        assert_eq!(
            stop(&p, &id(n), By::Cli, now, &Procs::new()),
            Ok(Stopped::AlreadyEnded)
        );
    }
    // a lost run is ended
    let mut lost = rec(7, State::Running);
    lost.pid = Some(4_000_000_000);
    lost.started_at = stamp_utc(now);
    write(&p, &lost).unwrap();
    assert_eq!(
        stop(&p, &lost.id, By::Cli, now, &Procs::new()),
        Ok(Stopped::AlreadyEnded)
    );
    assert_eq!(
        stop(&p, &id(50), By::Cli, now, &Procs::new()),
        Err(Refusal::NoRun(id(50)))
    );
}

#[cfg(windows)]
#[test]
fn two_stops_at_once_leave_one_consistent_record() {
    let p = root("stop-twice");
    let now = Utc::now();
    let s = Sleeper::new();
    let r = running_record(&p, 1, By::Cli, &s, now);
    let outcomes: Vec<_> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..2)
            .map(|_| sc.spawn(|| stop(&p, &r.id, By::Cli, now, &Procs::new())))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(outcomes.iter().all(Result::is_ok), "{outcomes:?}");
    assert_eq!(
        outcomes
            .iter()
            .filter(|o| **o == Ok(Stopped::Stopped))
            .count(),
        1,
        "{outcomes:?}"
    );
    let after = read(&p, &r.id).unwrap();
    assert_eq!(after.state, State::Stopped);
    assert!(after.ended_at.is_some() && after.ok == Some(2));
    assert!(!procs::alive(s.pid()));
}

#[cfg(windows)]
#[test]
fn a_stop_against_a_supervisor_finishing_never_overwrites_its_record() {
    let p = root("stop-finishing");
    let now = Utc::now();
    for round in 0..6 {
        let s = Sleeper::new();
        let r = running_record(&p, round + 1, By::Cli, &s, now);
        let supervisor = fsx::try_lock(&lock_path(&p, &r.id)).unwrap();
        let outcome = std::thread::scope(|sc| {
            let stopper = sc.spawn(|| stop(&p, &r.id, By::Cli, now, &Procs::new()));
            std::thread::sleep(std::time::Duration::from_millis(5 * u64::from(round)));
            // the supervisor's end: the final record, then the lock
            let mut fin = read(&p, &r.id).unwrap();
            fin.finish(Ending::Exit(0), now, &sum(7, 0, "  ok    z"));
            write(&p, &fin).unwrap();
            drop(supervisor);
            stopper.join().unwrap()
        });
        assert!(
            matches!(outcome, Ok(Stopped::Stopping | Stopped::AlreadyEnded)),
            "{outcome:?}"
        );
        let after = read(&p, &r.id).unwrap();
        assert_eq!(
            (after.state, after.exit, after.ok),
            (State::Done, Some(0), Some(7)),
            "round {round}"
        );
    }
}

// --- prune ---------------------------------------------------------------------------

#[test]
fn old_ended_runs_go_and_open_and_locked_ones_stay() {
    let p = root("prune");
    let now = t0() + Span::hours(1);
    let mut all = Vec::new();
    // 1 is the oldest; 2 is running; 3 ended but a supervisor still holds its lock
    for n in 1..=7u32 {
        let mut r = rec(n, if n == 2 { State::Running } else { State::Done });
        r.started_at = stamp_utc(t0() + Span::seconds(i64::from(n)));
        r.pid = (n == 2).then_some(1);
        write(&p, &r).unwrap();
        fs::write(log_path(&p, &r.id), vec![b'x'; 100]).unwrap();
        fs::write(stop_path(&p, &r.id), "cli").unwrap();
        all.push(r);
    }
    let sup2 = fsx::try_lock(&lock_path(&p, &id(2))).unwrap();
    let sup3 = fsx::try_lock(&lock_path(&p, &id(3))).unwrap();
    let rows = load(&p, now, &Procs::new());
    assert_eq!(
        rows.iter().map(|r| r.rec.seq).collect::<Vec<_>>(),
        [7, 6, 5, 4, 3, 2, 1]
    );
    prune_with(&p, &rows, 2, u64::MAX);
    let left: Vec<String> = read_all(&p).into_iter().map(|r| r.id).collect();
    // the newest two ended (7, 6), the running one, the locked one
    assert_eq!(left, [id(7), id(6), id(3), id(2)]);
    assert!(!log_path(&p, &id(5)).exists() && !stop_path(&p, &id(4)).exists());
    assert!(log_path(&p, &id(3)).exists() && log_path(&p, &id(2)).exists());
    drop((sup2, sup3));
}

#[test]
fn ended_logs_over_the_byte_bound_go_oldest_first_and_their_records_stay() {
    let p = root("prune-bytes");
    let now = t0() + Span::hours(1);
    for n in 1..=5u32 {
        let mut r = rec(n, State::Done);
        r.started_at = stamp_utc(t0() + Span::seconds(i64::from(n)));
        write(&p, &r).unwrap();
        fs::write(log_path(&p, &r.id), vec![b'x'; 100]).unwrap();
    }
    let rows = load(&p, now, &Procs::new());
    prune_with(&p, &rows, 20, 250);
    let logs: Vec<u32> = (1..=5).filter(|n| log_path(&p, &id(*n)).exists()).collect();
    assert_eq!(logs, [4, 5]);
    assert_eq!(read_all(&p).len(), 5);
}

// --- environment and shell -----------------------------------------------------------

fn env(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn names(e: &[(String, String)]) -> Vec<&str> {
    e.iter().map(|(k, _)| k.as_str()).collect()
}

#[test]
fn the_run_variables_never_reach_the_command() {
    let e = env(&[
        ("PATH", "p"),
        ("CHATQ_RUN_START", "x"),
        ("chatq_run_name", "n"),
        ("CHATQ_ROOT", "r"),
        ("CHATQ_RUNNER", "y"),
    ]);
    assert_eq!(
        names(&without_run_vars(&e)),
        ["PATH", "CHATQ_ROOT", "CHATQ_RUNNER"]
    );
}

#[test]
fn an_mcp_run_loses_what_looks_like_a_secret() {
    let e = env(&[
        ("PATH", "p"),
        ("OPENAI_API_KEY", "a"),
        ("my_token", "b"),
        ("DB_PASSWORD", "c"),
        ("aws_secret", "d"),
        ("ANTHROPIC_BASE_URL", "e"),
        ("OPENAI_ORG", "f"),
        ("GH_HOST", "g"),
        ("github_actor", "h"),
        ("TOKEN", "keep: no underscore"),
        ("TOKENIZER_HOME", "keep"),
        ("PUBLIC_KEY", "keep"),
        ("CLAUDECODE", "keep: a CLI run's, not ENV_DROP's"),
        ("GHOST", "keep"),
    ]);
    assert_eq!(
        names(&mcp_env_filter(&e)),
        [
            "PATH",
            "TOKEN",
            "TOKENIZER_HOME",
            "PUBLIC_KEY",
            "CLAUDECODE",
            "GHOST"
        ]
    );
}

#[test]
fn a_command_block_is_sorted_and_filtered_by_who_started_it() {
    let e = env(&[
        ("b", "2"),
        ("CHATQ_RUN_GO", "x"),
        ("A", "1"),
        ("GH_TOKEN", "t"),
        ("ANTHROPIC_API_KEY", "k"),
    ]);
    assert_eq!(
        child_block(&e, By::Cli),
        ["A=1", "ANTHROPIC_API_KEY=k", "b=2", "GH_TOKEN=t"]
    );
    assert_eq!(child_block(&e, By::Overlay), child_block(&e, By::Cli));
    assert_eq!(child_block(&e, By::Mcp), ["A=1", "b=2"]);
}

#[test]
fn the_shell_line_is_not_requoted() {
    assert_eq!(
        shell_line(
            r"C:\Windows\System32\cmd.exe",
            r#"echo "a b" \ & dir "x y\""#
        ),
        r#""C:\Windows\System32\cmd.exe" /d /s /c "echo "a b" \ & dir "x y\"""#
    );
}
