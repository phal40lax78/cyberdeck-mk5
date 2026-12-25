//! fake-cli's own ops and records (its header says what each is). The
//! chatqd side, what a spawn hands it, is chatqd's sys/piped_tests.rs.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

fn root(name: &str) -> PathBuf {
    let r = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("fake-cli")
        .join(name);
    let _ = fs::remove_dir_all(&r);
    fs::create_dir_all(&r).unwrap();
    r
}

/// fake-cli over `script` in `dir`, recording into `dir/rec`, stdio piped.
fn start(dir: &Path, script: &str, args: &[&str]) -> Child {
    fs::write(dir.join("script.txt"), script).unwrap();
    Command::new(env!("CARGO_BIN_EXE_fake-cli"))
        .args(args)
        .current_dir(dir)
        .env("FAKE_SCRIPT", dir.join("script.txt"))
        .env("FAKE_RECORD", dir.join("rec"))
        .env("FAKE_TEST_ENTRY", "x=1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Runs to its end with stdin closed: its stdout, stderr and exit code.
fn run(dir: &Path, script: &str) -> (Vec<u8>, Vec<u8>, i32) {
    let mut c = start(dir, script, &[]);
    drop(c.stdin.take());
    let (mut out, mut err) = (c.stdout.take().unwrap(), c.stderr.take().unwrap());
    let e = thread::spawn(move || {
        let mut b = Vec::new();
        err.read_to_end(&mut b).unwrap();
        b
    });
    let mut o = Vec::new();
    out.read_to_end(&mut o).unwrap();
    let code = c.wait().unwrap().code().unwrap();
    (o, e.join().unwrap(), code)
}

#[cfg(windows)]
fn entries(bytes: &[u8]) -> Vec<String> {
    let w: Vec<u16> = bytes
        .chunks(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    w.split(|&c| c == 0)
        .filter(|e| !e.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

#[cfg(unix)]
fn entries(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|&c| c == 0)
        .filter(|e| !e.is_empty())
        .map(|e| String::from_utf8_lossy(e).into_owned())
        .collect()
}

#[test]
fn it_records_the_line_the_block_the_folder_and_stdin() {
    let d = root("record");
    let mut c = start(&d, "wait-stdin\n", &["a b", "c\"d", ""]);
    c.stdin.take().unwrap().write_all(b"hello\r\n\xff").unwrap();
    assert_eq!(c.wait().unwrap().code(), Some(0));
    let rec = d.join("rec");
    let line = entries_or_line(&fs::read(rec.join("cmdline.bin")).unwrap());
    #[cfg(windows)]
    assert!(line.ends_with(r#" "a b" c\"d """#), "the line was {line}");
    #[cfg(unix)]
    assert!(line.ends_with("\u{0}a b\u{0}c\"d\u{0}\u{0}"), "{line:?}");
    let env = entries(&fs::read(rec.join("env.bin")).unwrap());
    assert!(env.contains(&"FAKE_TEST_ENTRY=x=1".to_string()), "{env:?}");
    let cwd = fs::read_to_string(rec.join("cwd.txt")).unwrap();
    assert_eq!(
        fs::canonicalize(cwd.trim_start_matches(r"\\?\")).unwrap(),
        fs::canonicalize(&d).unwrap()
    );
    assert_eq!(fs::read(rec.join("stdin.bin")).unwrap(), b"hello\r\n\xff");
}

/// The recorded command line as text: UTF-16 on Windows; on Unix the
/// arguments with their NULs kept.
fn entries_or_line(bytes: &[u8]) -> String {
    #[cfg(windows)]
    {
        let w: Vec<u16> = bytes
            .chunks(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        String::from_utf16(&w).unwrap()
    }
    #[cfg(unix)]
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_script_plays_in_order_and_unescapes() {
    let d = root("order");
    fs::write(d.join("chunk.bin"), b"\x00\xc3(\r\r").unwrap();
    let (out, err, code) = run(
        &d,
        "# comment\nout-text one\\n\nsleep 150\n\nout chunk.bin\nout-text \\r\\n\\x80\\\\\\t.\nerr-text oops\nexit 3\nout-text never\n",
    );
    assert_eq!(out, b"one\n\x00\xc3(\r\r\r\n\x80\\\t.");
    assert_eq!(err, b"oops");
    assert_eq!(code, 3);
}

#[test]
fn an_empty_script_waits_for_stdin_and_ends_with_exit_0() {
    let d = root("noscript");
    let mut c = Command::new(env!("CARGO_BIN_EXE_fake-cli"))
        .current_dir(&d)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(c.try_wait().unwrap().is_none(), "it ended before stdin did");
    drop(c.stdin.take());
    assert_eq!(c.wait().unwrap().code(), Some(0));
}

#[test]
fn a_line_of_over_1_mb_and_a_flood_of_lines() {
    let d = root("big");
    let (out, _, code) = run(&d, "out-line 1048576\nout-flood 3000000 80\n");
    assert_eq!(code, 0);
    assert_eq!(out.len(), 1_048_577 + 3_000_000);
    assert!(out[..1_048_576].iter().all(|&b| b == b'x') && out[1_048_576] == b'\n');
    let flood = &out[1_048_577..];
    assert!(
        flood
            .chunks(80)
            .take(37_499)
            .all(|l| l[79] == b'\n' && l[..79].iter().all(|&b| b == b'x'))
    );
}

#[test]
fn a_stderr_flood_is_the_size_it_was_asked() {
    let d = root("err");
    let (out, err, code) = run(&d, "err-flood 5000000\n");
    assert_eq!((out.len(), err.len(), code), (0, 5_000_000, 0));
    assert_eq!(
        err.iter().filter(|&&b| b == b'\n').count(),
        5_000_000 / 1023
    );
}

#[test]
fn stdin_of_over_1_mb_is_read_while_stdout_is_written() {
    let d = root("stdin");
    // the flood fills stdout's pipe first, so the writer below is stopped
    // behind a reader that has not begun, unless stdin is read on its own
    let mut c = start(&d, "out-flood 3000000 80\nwait-stdin\nout-text end\n", &[]);
    let sent: Vec<u8> = (0..1_500_000u32).map(|i| (i % 251) as u8).collect();
    let mut stdin = c.stdin.take().unwrap();
    let copy = sent.clone();
    let w = thread::spawn(move || stdin.write_all(&copy).unwrap());
    let mut err = c.stderr.take().unwrap();
    thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
    });
    let mut out = Vec::new();
    c.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    w.join().unwrap();
    assert_eq!(out.len(), 3_000_003);
    assert!(out.ends_with(b"end"));
    assert_eq!(c.wait().unwrap().code(), Some(0));
    assert_eq!(fs::read(d.join("rec").join("stdin.bin")).unwrap(), sent);
}

#[test]
fn wait_line_holds_the_next_write_until_the_file_has_its_line() {
    let d = root("waitline");
    let mut c = start(
        &d,
        "out-text a\\n\nwait-line go.txt 1\nout-text b\\n\nwait-line go.txt 2 100\nout-text c\\n\n",
        &[],
    );
    drop(c.stdin.take());
    let mut out = c.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut b = [0u8; 2];
        while out.read_exact(&mut b).is_ok() {
            if tx.send(b).is_err() {
                return;
            }
        }
    });
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), *b"a\n");
    assert!(
        rx.recv_timeout(Duration::from_millis(500)).is_err(),
        "b came before the file had its line"
    );
    fs::write(d.join("go.txt"), "x\n").unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), *b"b\n");
    // the second wait runs out: no c, and exit 75
    assert!(rx.recv_timeout(Duration::from_secs(30)).is_err());
    assert_eq!(c.wait().unwrap().code(), Some(75));
}

#[test]
fn a_bad_script_is_exit_70_with_no_output_and_no_op_run() {
    let d = root("bad");
    for script in [
        "out-text first\nnosuchop\n",
        "sleep soon\n",
        "out-text \\q\n",
        "exit 256\n",
        "out\n",
    ] {
        let (out, err, code) = run(&d, script);
        assert_eq!((out.len(), code), (0, 70), "{script:?}");
        assert!(
            String::from_utf8_lossy(&err).contains("script line"),
            "{err:?}"
        );
    }
}

#[test]
fn a_grandchild_is_started_and_its_pid_written() {
    let d = root("grand");
    let mut c = start(&d, "grandchild pid.txt\nhang\n", &[]);
    let until = Instant::now() + Duration::from_secs(60);
    let pid = loop {
        if let Ok(p) = fs::read_to_string(d.join("pid.txt"))
            && let Ok(p) = p.trim().parse::<u32>()
        {
            break p;
        }
        assert!(Instant::now() < until, "no pid came");
        thread::sleep(Duration::from_millis(50));
    };
    assert_ne!(pid, c.id());
    c.kill().unwrap();
    c.wait().unwrap();
    // the grandchild holds the pipes (the fake's header says so) and would
    // sleep two minutes: end it here
    #[cfg(windows)]
    let ended = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .output();
    #[cfg(unix)]
    let ended = Command::new("kill").args(["-9", &pid.to_string()]).output();
    assert!(ended.unwrap().status.success());
}
