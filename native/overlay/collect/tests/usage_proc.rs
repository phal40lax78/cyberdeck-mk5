//! The usage fetch's child processes (src/usage_fetch/proc.rs) against real
//! ones: a tree ended by the system's own taskkill, and a pipe that a
//! process the child started still holds. What a test here starts ends by
//! itself in 20 s, should the code under test leave it.

use chatq_overlay_collect::usage_fetch::Ctx;
use chatq_overlay_collect::usage_fetch::proc::{self, Cut, Ran};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// The child says `hi` and ends; what it started holds its stdout on.
#[cfg(windows)]
const LEFT_OUT: &str = "echo hi& start /b ping -n 20 127.0.0.1";
#[cfg(not(windows))]
const LEFT_OUT: &str = "echo hi; sleep 20 &";

/// The same with its stderr.
#[cfg(windows)]
const LEFT_ERR: &str = "echo hi 1>&2& start /b ping -n 20 127.0.0.1 >nul";
#[cfg(not(windows))]
const LEFT_ERR: &str = "echo hi >&2; sleep 20 >/dev/null &";

/// More on stdout than a pipe holds, a line on stderr, exit 3.
#[cfg(windows)]
const WHOLE: &str = "(for /l %i in (1,1,20000) do @echo %i)& echo warn 1>&2& exit 3";
#[cfg(not(windows))]
const WHOLE: &str =
    "i=1; while [ $i -le 20000 ]; do echo $i; i=$((i+1)); done; echo warn >&2; exit 3";

/// cmd or sh running `line`.
fn shell(line: &str) -> Command {
    #[cfg(windows)]
    let (exe, how): (&str, &[&str]) = ("cmd.exe", &["/d", "/c"]);
    #[cfg(not(windows))]
    let (exe, how): (&str, &[&str]) = ("/bin/sh", &["-c"]);
    let mut args = how.to_vec();
    args.push(line);
    proc::command(Path::new(exe), &args)
}

fn ctx(secs: u64) -> Ctx {
    Ctx {
        deadline: Instant::now() + Duration::from_secs(secs),
        stop: Arc::default(),
    }
}

fn ran(r: Result<Ran, Cut>) -> Ran {
    match r {
        Ok(r) => r,
        Err(Cut::Start(e)) => panic!("did not start: {e}"),
        Err(Cut::Timeout) => panic!("timed out"),
        Err(Cut::Stopped) => panic!("stopped"),
    }
}

#[test]
fn a_pipe_left_to_what_the_child_started_does_not_hold_its_answer() {
    for (line, on_err) in [(LEFT_OUT, false), (LEFT_ERR, true)] {
        let began = Instant::now();
        let r = ran(proc::run(shell(line), &ctx(15)));
        let took = began.elapsed();
        assert!(took < Duration::from_secs(10), "{line}: {took:?}");
        assert_eq!(r.code, Some(0), "{line}");
        let got = if on_err { &r.err } else { &r.out };
        assert!(got.starts_with("hi"), "{line}: {got:?}");
    }
}

#[test]
fn a_stop_while_a_pipe_is_held_is_stopped() {
    let c = ctx(15);
    let stop = c.stop.clone();
    // late enough that the child has ended and only its pipe is waited for
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        stop.store(true, Ordering::Relaxed);
    });
    let began = Instant::now();
    assert!(matches!(proc::run(shell(LEFT_OUT), &c), Err(Cut::Stopped)));
    assert!(began.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_child_that_ends_is_read_whole() {
    let r = ran(proc::run(shell(WHOLE), &ctx(60)));
    assert_eq!(r.code, Some(3));
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines.len(), 20000);
    assert_eq!((lines[0], lines[19999]), ("1", "20000"));
    assert_eq!(r.err.trim(), "warn");
}

/// A `taskkill.exe` beside the running exe is what Windows finds first for
/// the bare name, so this test runs a copy of itself in a folder that has
/// one which ends nothing.
#[cfg(windows)]
#[test]
fn a_taskkill_beside_the_exe_is_not_what_ends_the_tree() {
    const INNER: &str = "CHATQ_TEST_TREE";
    if std::env::var_os(INNER).is_some() {
        return end_a_tree();
    }
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("usage-proc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let copy = dir.join("tree.exe");
    std::fs::copy(std::env::current_exe().expect("this exe"), &copy).expect("a copy");
    // where.exe refuses taskkill's arguments
    let root = std::env::var_os("SystemRoot").expect("SystemRoot");
    std::fs::copy(
        Path::new(&root).join("System32").join("where.exe"),
        dir.join("taskkill.exe"),
    )
    .expect("a taskkill that ends nothing");
    let o = Command::new(&copy)
        .args([
            "a_taskkill_beside_the_exe_is_not_what_ends_the_tree",
            "--exact",
        ])
        .env(INNER, "1")
        .output()
        .expect("the copy runs");
    let said = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success() && said.contains("1 passed"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
fn end_a_tree() {
    use std::io::{BufRead, BufReader, Read};
    let mut child = shell("ping -n 20 127.0.0.1").spawn().expect("cmd");
    let mut out = BufReader::new(child.stdout.take().expect("its stdout"));
    // ping's first words, in bytes since they are in the console's code page:
    // the grandchild is up and holds the pipe
    let mut line = Vec::new();
    while !line.windows(9).any(|w| w == b"127.0.0.1") {
        line.clear();
        assert!(out.read_until(b'\n', &mut line).expect("a line") > 0);
    }
    proc::kill_tree(&mut child);
    // the pipe ends only when every holder of it has
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = out.read_to_end(&mut Vec::new());
        let _ = tx.send(());
    });
    assert!(
        rx.recv_timeout(Duration::from_secs(10)).is_ok(),
        "what the child started outlived kill_tree"
    );
}
