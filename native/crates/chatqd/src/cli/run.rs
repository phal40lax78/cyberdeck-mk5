//! One CLI process, to its end (SPEC 2.6). The prompt goes in on stdin and
//! stdin is closed; stdout comes back as lines, split as `StreamReader` splits
//! them; stderr is spooled to a file and read back after the exit; the
//! deadline is looked at every 5 s.
//!
//! A run adds: the stdin from a file, each line written to the run's `.jsonl` as it is read and handed on
//! as a [Line], a bound on the lines waiting (the reader waits, so the CLI
//! blocks on its pipe), the `tick` callback in place of the bare deadline look,
//! and the cut: a stop sets it before the kill, so no line is written or sent
//! after. The helper threads have 64 KiB stacks.
//!
//! Parallel jobs: the watcher's runs send
//! their lines on one [Events] channel that the loop owns, tagged with a
//! [RunKey] and each ended by an `End`, and share one byte bound. The probe's
//! and `chatqd version`'s [run_ended] keep a private channel and bound.

use crate::sys::{self, Piped};
use chatq_core::jsonl::{LineReader, log_line};
use chatq_core::probe::{Proc, Ran, Stopped};
use chatq_core::time::Flavour;
use chatq_core::utf8::read_text;
use std::fs::{self, File, OpenOptions};
use std::io::{self, PipeReader, PipeWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How often the deadline is looked at: `$task.Wait(5000)`, and the 5 s since
/// the last look that a line after it waits for.
pub const CHECK: Duration = Duration::from_secs(5);

/// `WaitForExit(15000)`: how long the process gets to be gone once its
/// stdout has ended or it was killed.
pub const EXIT_WAIT: Duration = Duration::from_secs(15);

/// `$errTask.Wait(5000)`: how long stderr gets to end after that, and the
/// reader after it.
pub const ERR_WAIT: Duration = Duration::from_secs(5);

/// The bytes of lines that may wait for the main thread while a tick's step
/// holds it; at the bound the reader reads no more, so stdout fills and the
/// CLI blocks on its pipe, as it does under PowerShell during a tick.
/// Counted as the lines' allocations, not their lengths. One bound for every
/// reader of an [Events], so any number of runs hold at most this much.
pub const QUEUE_BYTES: usize = 32 * 1024 * 1024;

/// The stack of each helper thread: none holds a large buffer on it, and an
/// overflow aborts chatqd with no unwind.
const HELPER_STACK: usize = 64 * 1024;

/// What one read of stdout asks for.
const READ: usize = 8192;

/// One call of [run], its parameters.
pub struct Spec<'a> {
    pub exe: &'a str,
    pub args: &'a [String],
    pub work_dir: &'a str,
    /// The `name=value` entries of the block the child gets
    /// ([chatq_core::runenv::block]); None is chatqd's own environment.
    pub env: Option<&'a [String]>,
    /// Written once, UTF-8 with no BOM, and stdin closed. Not read when
    /// `stdin_file` is given.
    pub stdin: &'a str,
    pub timeout: Duration,
    pub fl: Flavour,
    /// Where stderr is spooled while the process runs (`data/native/probe.err`).
    pub spool: &'a Path,
    /// The run's `.jsonl` (`data/logs/<id>.jsonl`): each line, as
    /// [chatq_core::jsonl::log_line] gives it, is appended as it is read.
    /// None writes nothing.
    pub log: Option<&'a Path>,
    /// Stdin as this file's bytes, copied in 8 KiB at a time, stdin closed,
    /// and the file deleted when the copy is done (at the exit wait at the
    /// latest). A file that will not open is an empty stdin.
    pub stdin_file: Option<&'a Path>,
    /// Takes each line, in order. With it the lines are not also kept in
    /// [Ran::lines], which stays empty: a run's St takes them, and a flood
    /// must not be held.
    pub on_line: Option<&'a mut dyn FnMut(&Line)>,
    /// `$check`'s `$onTick`: called every 5 s (when a line comes and 5 s have
    /// passed since the last, or when none has come in 5 s), before the
    /// deadline is looked at. Some stops the run for that reason.
    pub tick: Option<&'a mut dyn FnMut() -> Option<Stopped>>,
}

/// A line of stdout and where the `.jsonl` stands just past it.
pub struct Line {
    pub text: String,
    /// Written whole before the line was sent; from the file's length when
    /// the reader opened it (0 for no file), counted past each line even when
    /// the file refused it.
    // read by watch/run.rs (the journal's jsonl_to)
    pub end: u64,
}

/// A finished [run_ended]: the [Ran], and what a run's caller looks at.
// read by watch/run.rs (its chatqd.log lines and Ran) and by the tests
#[allow(dead_code)]
pub struct Ended {
    pub ran: Ran,
    /// stderr ended within [ERR_WAIT] of the exit (the spool was read back).
    pub stderr_done: bool,
    /// The reader had not ended within [ERR_WAIT] after the exit (a
    /// grandchild that escaped the tree kill holds stdout): it is left, cut.
    pub reader_left: bool,
    /// The first failure to open or write the `.jsonl`; the run went on.
    pub log_error: Option<String>,
}

/// Runs `spec` to the end. Err where the process did not start. A timeout is
/// not an Err: it is `proc.stopped`, after the tree was killed.
pub fn run(spec: &mut Spec) -> Result<Ran, String> {
    run_checking(spec, CHECK)
}

/// [run] with its look at the deadline every `check` rather than 5 s, for the
/// tests.
pub(super) fn run_checking(spec: &mut Spec, check: Duration) -> Result<Ran, String> {
    run_ended(spec, check).map(|e| e.ran)
}

/// [run_checking] with the rest of what it learned.
pub(super) fn run_ended(spec: &mut Spec, check: Duration) -> Result<Ended, String> {
    let Piped {
        mut child,
        stdin,
        stdout,
        stderr,
    } = sys::spawn_piped(spec.exe, spec.args, spec.work_dir, spec.env, spec.fl)
        .map_err(|e| format!("{} did not start: {e}", spec.exe))?;
    write_stdin(stdin, spec.stdin.as_bytes().to_vec(), spec.stdin_file);
    let err_end = spool_stderr(stderr, spec.spool);
    let (reader, events) = Reader::start(stdout, spec.fl, spec.log);
    let deadline = Instant::now() + spec.timeout;
    let mut on_line = spec.on_line.take();
    let mut tick = spec.tick.take();

    let mut lines = Vec::new();
    let mut stopped = None;
    let mut last_tick = Instant::now();
    loop {
        let due = match events.recv_timeout(check) {
            Ok(Ev::Line(_, line)) => {
                reader.took(&line);
                match on_line.as_deref_mut() {
                    Some(f) => f(&line),
                    None => lines.push(line.text),
                }
                last_tick.elapsed() >= check
            }
            Err(RecvTimeoutError::Timeout) => true,
            Ok(Ev::End(_)) | Err(RecvTimeoutError::Disconnected) => break,
        };
        if due {
            last_tick = Instant::now();
            stopped = tick.as_deref_mut().and_then(|t| t());
            if stopped.is_none() && Instant::now() > deadline {
                stopped = Some(Stopped::Timeout);
            }
            if stopped.is_some() {
                break;
            }
        }
    }
    if stopped.is_some() {
        // the cut first: no line is written or sent after the kill's break
        reader.cut();
        sys::kill_tree(child.pid());
    }
    let exit_code = child.wait(EXIT_WAIT).unwrap_or(-1);
    let stderr_done = err_end.recv_timeout(ERR_WAIT).is_ok();
    let std_err = if stderr_done {
        fs::read(spec.spool)
            .map(|b| read_text(&b, spec.fl).0)
            .unwrap_or_default()
    } else {
        String::new()
    };
    let _ = fs::remove_file(spec.spool);
    let reader_left = !reader.join(ERR_WAIT);
    if let Some(f) = spec.stdin_file {
        let _ = fs::remove_file(f);
    }
    Ok(Ended {
        ran: Ran {
            lines,
            proc: Proc {
                exit_code,
                std_err,
                stopped,
                pid: child.pid(),
            },
        },
        stderr_done,
        reader_left,
        log_error: reader.log_error(),
    })
}

/// A helper thread with a [HELPER_STACK] stack.
fn helper(f: impl FnOnce() + Send + 'static) {
    thread::Builder::new()
        .stack_size(HELPER_STACK)
        .spawn(f)
        .expect("a helper thread starts");
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A reader's name on an [Events] channel: unique for the life of the
/// process, so an event that outlives its run names no other.
pub type RunKey = u64;

static NEXT_KEY: AtomicU64 = AtomicU64::new(1);

/// What a reader sends: each line, then, as its last act on every way out of
/// its pump (the cut's early returns included), the end of its stream. The
/// end is what a closed private channel was.
pub enum Ev {
    Line(RunKey, Line),
    End(RunKey),
}

/// The bytes of the lines sent and not yet taken, and the wait for room.
struct Budget {
    held: Mutex<usize>,
    room: Condvar,
}

impl Budget {
    fn new() -> Arc<Budget> {
        Arc::new(Budget {
            held: Mutex::new(0),
            room: Condvar::new(),
        })
    }

    /// Waits until the lines held are under [QUEUE_BYTES]. False once `cut`.
    fn wait_room(&self, cut: &AtomicBool) -> bool {
        let mut held = lock(&self.held);
        loop {
            if cut.load(Ordering::SeqCst) {
                return false;
            }
            if *held < QUEUE_BYTES {
                return true;
            }
            held = self
                .room
                .wait_timeout(held, Duration::from_millis(100))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn add(&self, bytes: usize) {
        *lock(&self.held) += bytes;
    }

    fn free(&self, bytes: usize) {
        let mut held = lock(&self.held);
        *held = held.saturating_sub(bytes);
        self.room.notify_all();
    }
}

/// One channel and one byte bound for the readers of a loop's runs (spec
/// 3.3). It holds a sender itself, so the channel never disconnects while
/// the loop has it: a run's stream ends with its `End`.
pub struct Events {
    tx: Sender<Ev>,
    rx: Receiver<Ev>,
    budget: Arc<Budget>,
}

impl Events {
    pub fn new() -> Events {
        let (tx, rx) = mpsc::channel();
        Events {
            tx,
            rx,
            budget: Budget::new(),
        }
    }

    /// The next event, or None when none came within `wait`.
    pub fn wait(&self, wait: Duration) -> Option<Ev> {
        self.rx.recv_timeout(wait).ok()
    }

    /// `line` is taken, or dropped as no run's: its room is free again.
    pub fn took(&self, line: &Line) {
        self.budget.free(line.text.capacity());
    }

    /// Takes and drops what is queued. A stopped run's lines left in the
    /// channel would hold the bound for the runs after it.
    pub fn discard(&self) {
        while let Ok(ev) = self.rx.try_recv() {
            if let Ev::Line(_, line) = ev {
                self.took(&line);
            }
        }
    }

    /// For a scripted reader in a test.
    #[cfg(test)]
    pub fn sender(&self) -> Sender<Ev> {
        self.tx.clone()
    }

    /// Counts `bytes` as sent, for a line a test sends itself.
    #[cfg(test)]
    pub fn hold(&self, bytes: usize) {
        self.budget.add(bytes);
    }

    /// The bytes held, for a test.
    #[cfg(test)]
    pub fn held(&self) -> usize {
        *lock(&self.budget.held)
    }
}

/// What the stdout reader and the main thread share.
struct Shared {
    /// Set before the kill of a stopped run: the reader writes and sends no
    /// more.
    cut: AtomicBool,
    /// The bound: the [Events]' when the reader sends on a loop's channel,
    /// its own when the channel is private.
    budget: Arc<Budget>,
    log_error: Mutex<Option<String>>,
    /// The `.jsonl`'s length when the reader opened it (0 for no file).
    from: AtomicU64,
}

impl Shared {
    fn wait_room(&self) -> bool {
        self.budget.wait_room(&self.cut)
    }

    fn fail(&self, e: &io::Error) {
        lock(&self.log_error).get_or_insert_with(|| e.to_string());
    }
}

/// The reader of a child's stdout, on a thread of its own: it splits the
/// lines as [LineReader] does, writes each to the `.jsonl` and flushes it,
/// then sends it. The file is opened by the thread, once the child is
/// running. A line the file refuses is still sent, and the file is let go.
/// It never logs: what it learns is read from it once it is joined.
pub struct Reader {
    key: RunKey,
    shared: Arc<Shared>,
    done: Receiver<()>,
}

impl Reader {
    /// A reader on a channel and a bound of its own: the probe's and
    /// `chatqd version`'s. The channel closes after its `End`.
    pub fn start(stdout: PipeReader, fl: Flavour, log: Option<&Path>) -> (Reader, Receiver<Ev>) {
        let (tx, rx) = mpsc::channel();
        (Reader::spawn(stdout, fl, log, tx, Budget::new()), rx)
    }

    /// A reader on the loop's channel and bound.
    pub fn start_on(
        events: &Events,
        stdout: PipeReader,
        fl: Flavour,
        log: Option<&Path>,
    ) -> Reader {
        let (tx, budget) = (events.tx.clone(), Arc::clone(&events.budget));
        Reader::spawn(stdout, fl, log, tx, budget)
    }

    fn spawn(
        stdout: PipeReader,
        fl: Flavour,
        log: Option<&Path>,
        tx: Sender<Ev>,
        budget: Arc<Budget>,
    ) -> Reader {
        let key = NEXT_KEY.fetch_add(1, Ordering::SeqCst);
        let (done_tx, done) = mpsc::channel();
        let shared = Arc::new(Shared {
            cut: AtomicBool::new(false),
            budget,
            log_error: Mutex::new(None),
            from: AtomicU64::new(0),
        });
        let (s, log) = (Arc::clone(&shared), log.map(Path::to_path_buf));
        helper(move || {
            pump(stdout, fl, log, &s, &tx, key);
            // the file is closed by now
            let _ = done_tx.send(());
            let _ = tx.send(Ev::End(key));
        });
        Reader { key, shared, done }
    }

    /// What this reader's events are tagged with.
    pub fn key(&self) -> RunKey {
        self.key
    }

    /// The main thread has taken `line`: its room is free again.
    pub fn took(&self, line: &Line) {
        self.shared.budget.free(line.text.capacity());
    }

    /// Stops the writes and the sends; lines already written stay.
    pub fn cut(&self) {
        self.shared.cut.store(true, Ordering::SeqCst);
        self.shared.budget.room.notify_all();
    }

    /// Whether the reader ended within `wait`: the `.jsonl` is closed then.
    pub fn join(&self, wait: Duration) -> bool {
        self.done.recv_timeout(wait).is_ok()
    }

    pub fn log_error(&self) -> Option<String> {
        lock(&self.shared.log_error).clone()
    }

    /// Where the `.jsonl` stood when the reader opened it (0 for no file):
    /// the run's own lines begin here. Read once the reader is joined.
    pub fn from(&self) -> u64 {
        self.shared.from.load(Ordering::SeqCst)
    }
}

/// `StreamWriter(path, true, enc)`: for append, other readers allowed
/// (`FileShare.Read`), so the extension's live tail can read the file while
/// it grows.
fn open_log(path: &Path) -> io::Result<File> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut o = OpenOptions::new();
    o.append(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(1); // FILE_SHARE_READ
    }
    o.open(path)
}

/// Where each line goes: the file, then the channel.
struct Sink<'a> {
    file: Option<File>,
    pos: u64,
    shared: &'a Shared,
    tx: &'a Sender<Ev>,
    key: RunKey,
}

impl Sink<'_> {
    /// False when the run was cut, or no one is taking lines.
    fn put(&mut self, text: String) -> bool {
        if self.shared.cut.load(Ordering::SeqCst) {
            return false;
        }
        let bytes = log_line(&text);
        if let Some(f) = &mut self.file
            && let Err(e) = f.write_all(bytes.as_bytes()).and_then(|()| f.flush())
        {
            self.shared.fail(&e);
            self.file = None;
        }
        self.pos += bytes.len() as u64;
        self.shared.budget.add(text.capacity());
        let end = self.pos;
        self.tx.send(Ev::Line(self.key, Line { text, end })).is_ok()
    }
}

/// The reader thread's body. Ends at the end of stdout, or at the cut.
fn pump(
    mut stdout: PipeReader,
    fl: Flavour,
    log: Option<PathBuf>,
    s: &Shared,
    tx: &Sender<Ev>,
    key: RunKey,
) {
    let mut sink = Sink {
        file: None,
        pos: 0,
        shared: s,
        tx,
        key,
    };
    if let Some(p) = log {
        match open_log(&p) {
            Ok(f) => {
                sink.pos = f.metadata().map_or(0, |m| m.len());
                s.from.store(sink.pos, Ordering::SeqCst);
                sink.file = Some(f);
            }
            Err(e) => s.fail(&e),
        }
    }
    let mut reader = LineReader::new(fl);
    let mut buf = vec![0u8; READ];
    let mut lines = Vec::new();
    loop {
        if !s.wait_room() {
            return;
        }
        let n = match stdout.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        reader.feed(&buf[..n], &mut lines);
        for l in lines.drain(..) {
            if !sink.put(l) {
                return;
            }
        }
    }
    reader.finish(&mut lines);
    for l in lines {
        if !sink.put(l) {
            return;
        }
    }
}

/// The stdin writer, on a thread of its own so a child that reads nothing
/// does not stop the reads: `bytes`, or `file`'s bytes, then stdin closed,
/// then the file deleted.
pub fn write_stdin(mut stdin: PipeWriter, bytes: Vec<u8>, file: Option<&Path>) {
    let file = file.map(Path::to_path_buf);
    helper(move || {
        match &file {
            Some(p) => {
                if let Ok(mut f) = File::open(p) {
                    let _ = io::copy(&mut f, &mut stdin);
                }
            }
            None => {
                let _ = stdin.write_all(&bytes);
            }
        }
        let _ = stdin.flush();
        drop(stdin);
        if let Some(p) = &file {
            let _ = fs::remove_file(p);
        }
    });
}

/// A reader thread over `stdout`: each line, split as [LineReader] splits
/// them, goes over the channel. The channel ends with the stream.
pub(crate) fn read_lines(mut stdout: PipeReader, fl: Flavour) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut reader = LineReader::new(fl);
        let mut buf = [0u8; 8192];
        let mut lines = Vec::new();
        loop {
            let n = match stdout.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            reader.feed(&buf[..n], &mut lines);
            for l in lines.drain(..) {
                if tx.send(l).is_err() {
                    return;
                }
            }
        }
        reader.finish(&mut lines);
        for l in lines {
            let _ = tx.send(l);
        }
    });
    rx
}

/// A thread that copies `stderr` to `spool` to its end, and a channel that
/// says when it has. A spool that cannot be made is read and dropped, so a
/// chatty child still never fills the pipe.
pub fn spool_stderr(mut stderr: PipeReader, spool: &Path) -> Receiver<()> {
    let (tx, rx) = mpsc::channel();
    if let Some(dir) = spool.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let file = File::create(spool).ok();
    helper(move || {
        let _ = match file {
            Some(mut f) => io::copy(&mut stderr, &mut f),
            None => io::copy(&mut stderr, &mut io::sink()),
        };
        let _ = tx.send(());
    });
    rx
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::path::PathBuf;

    pub fn root(name: &str) -> PathBuf {
        let r = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/chatqd-cli-run")
            .join(name);
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(&r).unwrap();
        std::path::absolute(r).unwrap()
    }

    /// A script that runs as `exe` does: a `.cmd` on Windows, a shell script
    /// elsewhere. Its path.
    pub fn script(dir: &Path, windows: &str, unix: &str) -> String {
        #[cfg(windows)]
        {
            let p = dir.join("t.cmd");
            let body: Vec<&str> = windows.lines().collect();
            fs::write(&p, format!("@echo off\r\n{}\r\n", body.join("\r\n"))).unwrap();
            let _ = unix;
            p.to_string_lossy().into_owned()
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let p = dir.join("t.sh");
            fs::write(&p, format!("#!/bin/sh\n{unix}\n")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
            let _ = windows;
            p.to_string_lossy().into_owned()
        }
    }

    fn spec<'a>(exe: &'a str, dir: &'a Path, spool: &'a Path, stdin: &'a str) -> Spec<'a> {
        Spec {
            exe,
            args: &[],
            work_dir: dir.to_str().unwrap(),
            env: None,
            stdin,
            timeout: Duration::from_secs(60),
            fl: Flavour::Core,
            spool,
            log: None,
            stdin_file: None,
            on_line: None,
            tick: None,
        }
    }

    #[test]
    fn stdin_goes_in_and_stdout_stderr_and_the_exit_code_come_back() {
        let r = root("basic");
        let spool = r.join("spool").join("probe.err");
        let exe = script(
            &r,
            "findstr \"^\"\necho oops 1>&2\nexit /b 3",
            "cat; echo oops >&2; exit 3",
        );
        let ran = run(&mut spec(&exe, &r, &spool, "hello\nworld\n")).unwrap();
        assert_eq!(ran.lines, ["hello", "world"]);
        assert_eq!(ran.proc.std_err.trim(), "oops");
        assert_eq!(ran.proc.exit_code, 3);
        assert_eq!(ran.proc.stopped, None);
        assert!(ran.proc.pid > 0);
        assert!(!spool.exists(), "the spool file stays");
    }

    #[test]
    fn a_lone_cr_and_a_bom_split_as_the_line_reader_splits() {
        let r = root("split");
        let spool = r.join("probe.err");
        let data = r.join("data.bin");
        fs::write(&data, b"\xEF\xBB\xBFone\rtwo\r\nthree\nfour").unwrap();
        let exe = script(
            &r,
            &format!("type \"{}\"", data.display()),
            &format!("cat '{}'", data.display()),
        );
        let ran = run(&mut spec(&exe, &r, &spool, "")).unwrap();
        assert_eq!(ran.lines, ["one", "two", "three", "four"]);
    }

    #[test]
    fn a_missing_exe_is_an_err() {
        let r = root("missing");
        let spool = r.join("probe.err");
        let exe = r.join("no-such.exe");
        let e = run(&mut spec(exe.to_str().unwrap(), &r, &spool, "")).unwrap_err();
        assert!(e.contains("no-such.exe did not start: "), "{e}");
    }

    #[test]
    fn a_silent_child_is_cut_within_one_check_of_its_deadline() {
        let r = root("silent");
        let spool = r.join("probe.err");
        let exe = script(&r, "ping -n 31 127.0.0.1 >nul", "sleep 30");
        let mut s = spec(&exe, &r, &spool, "");
        s.timeout = Duration::from_secs(1);
        let t = Instant::now();
        let ran = run(&mut s).unwrap();
        let took = t.elapsed();
        assert_eq!(ran.proc.stopped, Some(Stopped::Timeout));
        assert!(
            took >= Duration::from_secs(5),
            "{took:?}: cut before a check"
        );
        // not left to run its 30 s (14 to 15.6 s measured on a loaded PC)
        assert!(took < Duration::from_secs(25), "{took:?}: cut late");
        assert!(!spool.exists());
    }

    #[test]
    fn a_line_just_before_a_check_delays_the_cut_by_another_check() {
        let r = root("late-line");
        let spool = r.join("probe.err");
        // Line one comes before the first check, which is 6 s; line two comes
        // after it, 4 s on, and before the second check, which is 6 s after
        // line one. So both are kept when the line reset the window, and
        // only line one when the cut was at the first check. A ping is never
        // shorter than its length, so line two is never early; a loaded PC
        // starts a child late (3.4 s to 5.2 s measured for a 2 s script) and
        // makes the lines late. A run that load spoiled (line one missed the
        // first check, or line two missed the second) is run again at twice
        // the size, to 3 times; a run that is wrong every time fails. Only
        // the lines tell the cut: `took` holds the taskkill start (2 to 3.5 s
        // loaded), which would hide a cut at the first check.
        let mut last = None;
        for k in 1..=3u64 {
            let exe = script(
                &r,
                &format!(
                    "ping -n {} 127.0.0.1 >nul\necho line one\nping -n {} 127.0.0.1 >nul\necho line two\nping -n 31 127.0.0.1 >nul",
                    3 * k + 1,
                    4 * k + 1
                ),
                &format!(
                    "sleep {}; echo line one; sleep {}; echo line two; sleep 30",
                    3 * k,
                    4 * k
                ),
            );
            let mut s = spec(&exe, &r, &spool, "");
            s.timeout = Duration::from_secs(1);
            let check = Duration::from_secs(6 * k);
            let t = Instant::now();
            let ran = run_checking(&mut s, check).unwrap();
            let took = t.elapsed();
            assert_eq!(ran.proc.stopped, Some(Stopped::Timeout));
            assert!(
                took < check * 2 + Duration::from_secs(8),
                "{took:?}: cut late"
            );
            if ran.lines == ["line one", "line two"] {
                return;
            }
            last = Some((check, ran.lines));
        }
        let (check, lines) = last.unwrap();
        panic!("{lines:?} at a check of {check:?}, three times: line two was cut off");
    }

    // ---- the process tests that need no run_job, over fake-cli ----

    use chatq_core::paths::NEWLINE;
    use std::cell::{Cell, RefCell};
    use std::process::Command;

    /// chatqd's own environment as a block, then `extra`: what a test hands a
    /// child that needs the system's variables as well as its own. Nothing the
    /// probe's test sets for its fakes meanwhile: one would record over theirs.
    fn own_env(extra: &[(&str, &Path)]) -> Vec<String> {
        std::env::vars()
            .filter(|(k, _)| !k.starts_with("FAKE_"))
            .map(|(k, v)| format!("{k}={v}"))
            .chain(extra.iter().map(|(k, v)| format!("{k}={}", v.display())))
            .collect()
    }

    /// The block for a fake-cli that plays `script` (written to the folder)
    /// and records into `<dir>/rec`.
    fn fake_env(dir: &Path, script: &str) -> Vec<String> {
        let path = dir.join("script.txt");
        fs::write(&path, script).unwrap();
        own_env(&[("FAKE_SCRIPT", &path), ("FAKE_RECORD", &dir.join("rec"))])
    }

    fn fake_exe() -> &'static str {
        crate::fakecli::exe().to_str().unwrap()
    }

    /// A spec over fake-cli with a run's `.jsonl` at `<dir>/run.jsonl` and
    /// every other field a run would give it.
    fn fspec<'a>(dir: &'a Path, env: &'a [String], log: &'a Path, spool: &'a Path) -> Spec<'a> {
        Spec {
            exe: fake_exe(),
            args: &[],
            work_dir: dir.to_str().unwrap(),
            env: Some(env),
            stdin: "",
            timeout: Duration::from_secs(300),
            fl: Flavour::Core,
            spool,
            log: Some(log),
            stdin_file: None,
            on_line: None,
            tick: None,
        }
    }

    /// `log_line` of each, as the `.jsonl` holds them.
    fn logged(lines: &[&str]) -> Vec<u8> {
        lines
            .iter()
            .flat_map(|l| log_line(l).into_bytes())
            .collect()
    }

    #[test]
    fn a_line_over_a_megabyte_is_logged_whole_and_handed_on() {
        let r = root("big-line");
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        let env = fake_env(&r, "out-line 1500000\nout-text tail\\n");
        let got = RefCell::new(Vec::new());
        let mut f = |l: &Line| got.borrow_mut().push((l.text.len(), l.end));
        let mut s = fspec(&r, &env, &log, &spool);
        s.on_line = Some(&mut f);
        let ended = run_ended(&mut s, CHECK).unwrap();
        let nl = NEWLINE.len() as u64;
        assert_eq!(
            *got.borrow(),
            [(1_500_000, 1_500_000 + nl), (4, 1_500_000 + nl + 4 + nl)]
        );
        assert!(ended.ran.lines.is_empty(), "lines go to on_line only");
        assert_eq!(fs::metadata(&log).unwrap().len(), 1_500_004 + 2 * nl);
        assert!(chatq_core::jsonl::too_long(&"x".repeat(1_500_000)));
        assert_eq!(ended.ran.proc.exit_code, 0);
        assert!(ended.stderr_done && !ended.reader_left);
        assert_eq!(ended.log_error, None);
    }

    #[test]
    fn a_lone_cr_and_bad_utf8_are_split_and_logged_as_the_file_has_them() {
        let r = root("log-bytes");
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        // the file already holds an earlier run's lines: new ones are appended
        fs::write(&log, "earlier\n").unwrap();
        let env = fake_env(&r, "out-text one\\rtwo\\r\\nthree\\xFF\\n\\nfour");
        let got = RefCell::new(Vec::new());
        // written and flushed before it is handed on
        let mut f = |l: &Line| {
            let len = fs::metadata(&log).unwrap().len();
            assert!(
                len >= l.end,
                "{len} bytes in the file, line ends at {}",
                l.end
            );
            got.borrow_mut().push((l.text.clone(), l.end));
        };
        let mut s = fspec(&r, &env, &log, &spool);
        s.on_line = Some(&mut f);
        run_ended(&mut s, CHECK).unwrap();
        let want = ["one", "two", "three\u{FFFD}", "", "four"];
        let texts: Vec<String> = got.borrow().iter().map(|(t, _)| t.clone()).collect();
        assert_eq!(texts, want);
        let mut file = b"earlier\n".to_vec();
        file.extend(logged(&want));
        assert_eq!(fs::read(&log).unwrap(), file);
        // each end is just past its line, from the file's length when opened
        let mut at = 8u64;
        for (t, end) in got.borrow().iter() {
            at += log_line(t).len() as u64;
            assert_eq!(*end, at);
        }
    }

    #[test]
    fn a_log_that_cannot_be_opened_is_one_error_and_the_lines_still_come() {
        let r = root("log-refused");
        let spool = r.join("run.err");
        // a folder where the file should be
        let log = r.join("run.jsonl");
        fs::create_dir_all(&log).unwrap();
        let env = fake_env(&r, "out-text a\\nb\\n");
        let got = RefCell::new(Vec::new());
        let mut f = |l: &Line| got.borrow_mut().push((l.text.clone(), l.end));
        let mut s = fspec(&r, &env, &log, &spool);
        s.on_line = Some(&mut f);
        let ended = run_ended(&mut s, CHECK).unwrap();
        let nl = NEWLINE.len() as u64;
        assert_eq!(
            *got.borrow(),
            [("a".to_string(), 1 + nl), ("b".to_string(), 2 + 2 * nl)]
        );
        assert!(ended.log_error.is_some());
    }

    #[test]
    fn a_stdin_of_megabytes_is_copied_whole_from_its_file_while_stdout_is_read() {
        let r = root("stdin-file");
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        let bytes: Vec<u8> = (0..3_000_000u32).map(|i| (i * 31 % 251) as u8).collect();
        let input = r.join("run-1.stdin");
        fs::write(&input, &bytes).unwrap();
        // more than the pipe holds goes out before stdin is read to its end
        let env = fake_env(&r, "out-flood 4000000 1000\nwait-stdin\nout-text done\\n");
        let n = Cell::new(0usize);
        let mut f = |_: &Line| n.set(n.get() + 1);
        let mut s = fspec(&r, &env, &log, &spool);
        s.stdin = "not this";
        s.stdin_file = Some(&input);
        s.on_line = Some(&mut f);
        let ended = run_ended(&mut s, CHECK).unwrap();
        assert_eq!(ended.ran.proc.exit_code, 0);
        assert_eq!(n.get(), 4001);
        assert!(fs::read(r.join("rec").join("stdin.bin")).unwrap() == bytes);
        assert!(!input.exists(), "the file goes when the copy is done");
    }

    #[test]
    fn a_stdin_file_that_is_not_there_is_an_empty_stdin() {
        let r = root("stdin-missing");
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        let env = fake_env(&r, "wait-stdin\nout-text done\\n");
        let gone = r.join("run-2.stdin");
        let mut s = fspec(&r, &env, &log, &spool);
        s.stdin_file = Some(&gone);
        let ran = run_checking(&mut s, CHECK).unwrap();
        assert_eq!(ran.lines, ["done"]);
        assert_eq!(fs::read(r.join("rec").join("stdin.bin")).unwrap(), b"");
    }

    #[test]
    fn lines_are_kept_in_ran_when_no_one_takes_them() {
        let r = root("kept");
        let spool = r.join("run.err");
        let env = fake_env(&r, "out-text a\\nb\\n");
        let log = r.join("run.jsonl");
        let mut s = fspec(&r, &env, &log, &spool);
        s.log = None;
        let ran = run(&mut s).unwrap();
        assert_eq!(ran.lines, ["a", "b"]);
        assert!(!r.join("run.jsonl").exists(), "no log, no file");
    }

    /// Runs `body` in a test process of its own, so what it measures of the
    /// process (the working set) is not what the other tests do. In that
    /// process `body` runs; in the first it is that process's verdict.
    fn alone(test: &str, body: impl FnOnce()) {
        if std::env::var_os("CHATQD_ALONE").is_some_and(|v| v == test) {
            body();
            return;
        }
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                &format!("cli::run::tests::{test}"),
                "--exact",
                "--nocapture",
            ])
            .env("CHATQD_ALONE", test)
            .output()
            .unwrap();
        let (stdout, stderr) = (
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert!(out.status.success(), "{stdout}{stderr}");
        // a name that matched nothing would run no test and pass
        assert!(stdout.contains("1 passed"), "{stdout}{stderr}");
        eprint!("{stderr}");
    }

    const MIB: u64 = 1024 * 1024;

    #[test]
    fn a_stderr_flood_goes_to_the_spool_and_not_into_memory() {
        alone(
            "a_stderr_flood_goes_to_the_spool_and_not_into_memory",
            || {
                let r = root("err-flood");
                let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
                let total = 64 * MIB;
                // the flood ends, then the child lingers so a tick comes after it
                let env = fake_env(&r, &format!("err-flood {total}\nsleep 2000"));
                let idle = sys::peak_working_set();
                let (peak, len) = (Cell::new(0), Cell::new(0));
                let mut t = || {
                    peak.set(sys::peak_working_set());
                    len.set(fs::metadata(&spool).map_or(0, |m| m.len()));
                    None
                };
                let mut s = fspec(&r, &env, &log, &spool);
                s.tick = Some(&mut t);
                let ended = run_ended(&mut s, Duration::from_millis(200)).unwrap();
                // the last look was before the spool was read back
                assert_eq!(len.get(), total, "the spool holds the flood");
                let grew = peak.get().saturating_sub(idle);
                eprintln!("stderr flood: the peak working set grew by {grew} bytes");
                assert!(grew <= 4 * MIB, "the working set grew by {grew} bytes");
                assert_eq!(ended.ran.proc.std_err.len() as u64, total);
                assert!(!spool.exists());
            },
        );
    }

    /// The instants of the first five ticks of a run that `script` plays: it
    /// is stopped at the fifth.
    fn five_ticks(name: &str, script: &str) -> Vec<Instant> {
        let r = root(name);
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        let env = fake_env(&r, script);
        let at = RefCell::new(Vec::new());
        let mut t = || {
            at.borrow_mut().push(Instant::now());
            (at.borrow().len() == 5).then_some(Stopped::Cancelled)
        };
        let mut s = fspec(&r, &env, &log, &spool);
        s.tick = Some(&mut t);
        let ran = run(&mut s).unwrap();
        assert_eq!(ran.proc.stopped, Some(Stopped::Cancelled));
        at.into_inner()
    }

    #[test]
    fn a_silent_child_is_ticked_every_five_seconds() {
        let at = five_ticks("ticks-silent", "hang");
        // four gaps: 20 s, and a little for each wake
        let span = at[4] - at[0];
        assert!(span >= Duration::from_secs(20), "{span:?}: ticked early");
        assert!(span < Duration::from_secs(25), "{span:?}: ticked late");
    }

    #[test]
    fn a_chattering_child_is_ticked_no_oftener_than_every_five_seconds() {
        // a line a second: a tick waits for the first line past 5 s
        let script = "out-line 10\nsleep 1000\n".repeat(60);
        let at = five_ticks("ticks-chatter", &script);
        let span = at[4] - at[0];
        // a tick per line would be 4 s; a gap is 5 s and up to a second more
        assert!(span >= Duration::from_secs(20), "{span:?}: ticked early");
        assert!(span < Duration::from_secs(28), "{span:?}: ticked late");
    }

    /// What a run that was stopped must leave: the `.jsonl` is the lines St
    /// took, in order, then only whole lines that were written before the
    /// cut, and nothing is written after the run returned.
    fn assert_cut(log: &Path, taken: &[(String, u64)], ended: &Ended) {
        assert!(!ended.reader_left, "the reader was joined");
        assert!(!taken.is_empty(), "no line was taken before the stop");
        let texts: Vec<&str> = taken.iter().map(|(t, _)| t.as_str()).collect();
        let want = logged(&texts);
        assert_eq!(taken.last().unwrap().1, want.len() as u64, "jsonl_to");
        let file = fs::read(log).unwrap();
        assert!(
            file.starts_with(&want),
            "the taken lines are the file's first"
        );
        assert!(file.ends_with(NEWLINE.as_bytes()), "a line was cut in two");
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(
            fs::metadata(log).unwrap().len(),
            file.len() as u64,
            "a line was written after the run"
        );
    }

    #[test]
    fn a_tick_that_stops_the_run_cuts_the_reader_and_joins_it() {
        let r = root("cut-tick");
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        // lines for ever, as fast as the pipe takes them
        let env = fake_env(&r, "out-flood 100000000000 1000");
        let taken = RefCell::new(Vec::new());
        let mut f = |l: &Line| taken.borrow_mut().push((l.text.clone(), l.end));
        let n = Cell::new(0);
        let mut t = || {
            n.set(n.get() + 1);
            (n.get() == 3).then_some(Stopped::Cancelled)
        };
        let mut s = fspec(&r, &env, &log, &spool);
        s.on_line = Some(&mut f);
        s.tick = Some(&mut t);
        let ended = run_ended(&mut s, Duration::from_millis(300)).unwrap();
        assert_eq!(ended.ran.proc.stopped, Some(Stopped::Cancelled));
        assert_cut(&log, &taken.borrow(), &ended);
    }

    #[test]
    fn the_deadline_cuts_the_reader_and_joins_it() {
        let r = root("cut-deadline");
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        let env = fake_env(&r, "out-flood 100000000000 1000");
        let taken = RefCell::new(Vec::new());
        let mut f = |l: &Line| taken.borrow_mut().push((l.text.clone(), l.end));
        let mut s = fspec(&r, &env, &log, &spool);
        s.timeout = Duration::from_secs(1);
        s.on_line = Some(&mut f);
        let ended = run_ended(&mut s, Duration::from_millis(300)).unwrap();
        assert_eq!(ended.ran.proc.stopped, Some(Stopped::Timeout));
        assert_cut(&log, &taken.borrow(), &ended);
    }

    #[test]
    fn no_line_is_written_between_the_cut_and_the_kill() {
        let r = root("cut-quiet");
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        // a line every 20 ms until killed; the kill takes a process start
        let env = fake_env(&r, &"out-line 10\nsleep 20\n".repeat(3000));
        let at_stop = Cell::new(0);
        let n = Cell::new(0);
        let mut t = || {
            n.set(n.get() + 1);
            if n.get() < 3 {
                return None;
            }
            at_stop.set(fs::metadata(&log).unwrap().len());
            Some(Stopped::Cancelled)
        };
        let mut s = fspec(&r, &env, &log, &spool);
        s.tick = Some(&mut t);
        let ended = run_ended(&mut s, Duration::from_millis(300)).unwrap();
        assert!(!ended.reader_left);
        let more = fs::metadata(&log).unwrap().len() - at_stop.get();
        // the line the reader had in hand, and one more at the most
        let line = 10 + NEWLINE.len() as u64;
        assert!(more <= 2 * line, "{more} bytes written after the stop");
    }

    #[test]
    fn the_tick_is_asked_before_the_deadline() {
        let r = root("tick-first");
        let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
        let env = fake_env(&r, "hang");
        let mut t = || Some(Stopped::Cancelled);
        let mut s = fspec(&r, &env, &log, &spool);
        s.timeout = Duration::from_millis(1);
        s.tick = Some(&mut t);
        let ran = run_checking(&mut s, Duration::from_millis(300)).unwrap();
        assert_eq!(ran.proc.stopped, Some(Stopped::Cancelled));
    }

    #[test]
    fn a_stdout_flood_waits_at_the_bound_while_a_tick_holds_the_main_thread() {
        alone(
            "a_stdout_flood_waits_at_the_bound_while_a_tick_holds_the_main_thread",
            || {
                let r = root("out-flood");
                let (log, spool) = (r.join("run.jsonl"), r.join("run.err"));
                let (total, line) = (256 * MIB, 4096u64);
                let env = fake_env(&r, &format!("out-flood {total} {line}"));
                let idle = sys::peak_working_set();
                // what St has taken: lines, their text, and where the log
                // stood just past the last
                let (n, bytes, taken_end) = (Cell::new(0u64), Cell::new(0u64), Cell::new(0u64));
                let queued = Cell::new(None);
                let mut f = |l: &Line| {
                    n.set(n.get() + 1);
                    bytes.set(bytes.get() + l.text.len() as u64);
                    taken_end.set(l.end);
                };
                // the step that sleeps: until the log has stopped growing for
                // a second, which is the reader waiting at the bound with the
                // CLI blocked on its pipe (a stand-in for a 30 s step)
                let mut t = || {
                    if queued.get().is_none() {
                        let (mut last, mut since) = (0, Instant::now());
                        let until = Instant::now() + Duration::from_secs(120);
                        loop {
                            let len = fs::metadata(&log).map_or(0, |m| m.len());
                            if len != last {
                                (last, since) = (len, Instant::now());
                            }
                            if since.elapsed() >= Duration::from_secs(1) || Instant::now() > until {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        queued.set(Some(last - taken_end.get()));
                    }
                    None
                };
                let mut s = fspec(&r, &env, &log, &spool);
                s.on_line = Some(&mut f);
                s.tick = Some(&mut t);
                let ended = run_ended(&mut s, Duration::from_millis(200)).unwrap();
                assert_eq!(ended.ran.proc.exit_code, 0);
                // every line reached St and the log once the step ended
                let lines = total / line;
                assert_eq!(n.get(), lines);
                assert_eq!(bytes.get(), lines * (line - 1));
                let file = lines * (line - 1 + NEWLINE.len() as u64);
                assert_eq!(fs::metadata(&log).unwrap().len(), file);
                assert_eq!(taken_end.get(), file);
                // at the bound: the lines' allocations are QUEUE_BYTES, and
                // the log's bytes for them a little more
                let q = queued.get().expect("the tick ran");
                let bound = QUEUE_BYTES as u64;
                assert!(
                    (bound - 128 * 1024..=bound + 128 * 1024).contains(&q),
                    "{q} bytes queued at the bound of {bound}"
                );
                let grew = sys::peak_working_set().saturating_sub(idle);
                eprintln!("stdout flood: {q} bytes queued, the peak grew by {grew} bytes");
                assert!(
                    grew <= bound + 8 * MIB,
                    "the working set grew by {grew} bytes"
                );
            },
        );
    }

    // ---- parallel jobs: readers
    // on one channel, over fake-cli ----

    use std::collections::BTreeMap;

    /// A child of fake-cli playing `script`, its reader on `events`, and the
    /// run's `.jsonl` at `<dir>/run.jsonl`.
    struct Run {
        reader: Reader,
        child: sys::PipedChild,
        log: PathBuf,
    }

    impl Run {
        fn start(events: &Events, dir: &Path, script: &str) -> Run {
            fs::create_dir_all(dir).unwrap();
            let env = fake_env(dir, script);
            let log = dir.join("run.jsonl");
            let Piped {
                child,
                stdin,
                stdout,
                stderr,
            } = sys::spawn_piped(
                fake_exe(),
                &[],
                dir.to_str().unwrap(),
                Some(&env),
                Flavour::Core,
            )
            .unwrap();
            write_stdin(stdin, Vec::new(), None);
            let _ = spool_stderr(stderr, &dir.join("run.err"));
            let reader = Reader::start_on(events, stdout, Flavour::Core, Some(&log));
            Run { reader, child, log }
        }

        /// The exit code, once the process is gone.
        fn exit(mut self) -> i32 {
            sys::kill_tree(self.child.pid());
            self.child.wait(EXIT_WAIT).unwrap_or(-1)
        }

        fn logged_bytes(&self) -> u64 {
            fs::metadata(&self.log).map_or(0, |m| m.len())
        }
    }

    /// Takes events until `n` runs have ended: each run's lines in order,
    /// and the keys in the order they ended. A line after its run's `End`
    /// fails.
    fn collect(events: &Events, n: usize) -> (BTreeMap<RunKey, Vec<String>>, Vec<RunKey>) {
        let (mut lines, mut ended) = (BTreeMap::<RunKey, Vec<String>>::new(), Vec::new());
        let until = Instant::now() + Duration::from_secs(90);
        while ended.len() < n {
            assert!(
                Instant::now() < until,
                "{lines:?} {ended:?}: runs did not end"
            );
            match events.wait(Duration::from_secs(5)) {
                Some(Ev::Line(k, line)) => {
                    assert!(!ended.contains(&k), "a line after the End of run {k}");
                    events.took(&line);
                    lines.entry(k).or_default().push(line.text);
                }
                Some(Ev::End(k)) => {
                    assert!(!ended.contains(&k), "run {k} ended twice");
                    ended.push(k);
                }
                None => {}
            }
        }
        (lines, ended)
    }

    /// Waits until the lines queued reach the bound: a flood nobody takes.
    fn until_full(events: &Events) {
        let until = Instant::now() + Duration::from_secs(60);
        while events.held() < QUEUE_BYTES {
            assert!(Instant::now() < until, "{} bytes held", events.held());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn two_readers_on_one_channel_each_end_with_their_own_end() {
        let r = root("two-readers");
        let events = Events::new();
        let a = Run::start(&events, &r.join("a"), "out-text a1\\na2\\n");
        let b = Run::start(&events, &r.join("b"), "out-text b1\\nb2\\nb3\\n");
        assert_ne!(a.reader.key(), b.reader.key());
        let (lines, ended) = collect(&events, 2);
        assert_eq!(lines[&a.reader.key()], ["a1", "a2"]);
        assert_eq!(lines[&b.reader.key()], ["b1", "b2", "b3"]);
        assert_eq!(ended.len(), 2);
        assert_eq!(events.held(), 0, "every line was taken");
        assert_eq!((a.exit(), b.exit()), (0, 0));
    }

    #[test]
    fn two_runs_are_going_at_once_when_each_waits_for_a_line_of_the_other() {
        let r = root("overlap");
        let events = Events::new();
        let (da, db) = (r.join("a"), r.join("b"));
        // each writes its next line only once the other's `.jsonl` has one
        // (lines of 4 bytes and over: a reader holds a stream's first 3):
        // run one after the other, they would wait out the 60 s and exit 75
        let a = Run::start(
            &events,
            &da,
            &format!(
                "out-text first-a\\n\nwait-line {} 1\nout-text second-a\\n",
                db.join("run.jsonl").display()
            ),
        );
        let b = Run::start(
            &events,
            &db,
            &format!(
                "wait-line {} 1\nout-text first-b\\n",
                da.join("run.jsonl").display()
            ),
        );
        let (lines, _) = collect(&events, 2);
        assert_eq!(lines[&a.reader.key()], ["first-a", "second-a"]);
        assert_eq!(lines[&b.reader.key()], ["first-b"]);
        assert_eq!((a.exit(), b.exit()), (0, 0));
    }

    #[test]
    fn one_flooding_run_holds_the_one_bound_and_the_others_lines_pass_once_it_is_taken() {
        let r = root("shared-bound");
        let events = Events::new();
        let (total, line) = (64 * MIB, 4096u64);
        let a = Run::start(&events, &r.join("a"), &format!("out-flood {total} {line}"));
        until_full(&events);
        // a second run now: its reader waits for room before its first read
        let b = Run::start(&events, &r.join("b"), "out-text b1\\nb2\\n");
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(
            b.logged_bytes(),
            0,
            "a line of run two passed the full bound"
        );
        let held = events.held();
        assert!(
            held < QUEUE_BYTES + 64 * 1024,
            "{held} bytes held at a bound of {QUEUE_BYTES}"
        );
        // taking the flood frees room for both
        let (lines, _) = collect(&events, 2);
        assert_eq!(lines[&b.reader.key()], ["b1", "b2"]);
        assert_eq!(lines[&a.reader.key()].len() as u64, total / line);
        assert_eq!(events.held(), 0);
        assert_eq!((a.exit(), b.exit()), (0, 0));
    }

    #[test]
    fn a_cut_reader_sends_its_end_on_every_way_out() {
        for blocked in [true, false] {
            let r = root(&format!("cut-end-{blocked}"));
            let events = Events::new();
            let a = Run::start(&events, &r, "out-flood 100000000000 1000");
            if blocked {
                // the reader waits at the bound: its way out is the room wait
                until_full(&events);
            } else {
                // the reader is sending: its way out is a line after the cut
                let Some(Ev::Line(_, first)) = events.wait(Duration::from_secs(30)) else {
                    panic!("no line came");
                };
                events.took(&first);
            }
            a.reader.cut();
            let key = a.reader.key();
            let until = Instant::now() + Duration::from_secs(30);
            loop {
                assert!(
                    Instant::now() < until,
                    "blocked {blocked}: no End after the cut"
                );
                match events.wait(Duration::from_secs(1)) {
                    Some(Ev::Line(_, line)) => events.took(&line),
                    Some(Ev::End(k)) => {
                        assert_eq!(k, key);
                        break;
                    }
                    None => {}
                }
            }
            assert!(a.reader.join(ERR_WAIT), "blocked {blocked}: joined");
            a.exit();
        }
    }

    #[test]
    fn what_is_left_in_the_channel_is_discarded_and_its_room_freed() {
        let events = Events::new();
        let tx = events.sender();
        for i in 0..5 {
            let text = "z".repeat(1000 + i);
            events.hold(text.capacity());
            tx.send(Ev::Line(77, Line { text, end: 1 })).unwrap();
        }
        tx.send(Ev::End(77)).unwrap();
        assert!(events.held() >= 5000);
        events.discard();
        assert_eq!(events.held(), 0);
        assert!(events.wait(Duration::from_millis(10)).is_none());
    }

    #[test]
    fn the_private_channel_ends_with_an_end_and_then_closes() {
        let r = root("private");
        let env = fake_env(&r, "out-text a\\nb\\n");
        let Piped {
            mut child,
            stdin,
            stdout,
            stderr,
        } = sys::spawn_piped(
            fake_exe(),
            &[],
            r.to_str().unwrap(),
            Some(&env),
            Flavour::Core,
        )
        .unwrap();
        write_stdin(stdin, Vec::new(), None);
        let _ = spool_stderr(stderr, &r.join("run.err"));
        let (reader, rx) = Reader::start(stdout, Flavour::Core, None);
        let mut got = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_secs(30)) {
                Ok(Ev::Line(k, l)) => got.push((k, l.text)),
                Ok(Ev::End(k)) => {
                    assert_eq!(k, reader.key());
                    break;
                }
                Err(e) => panic!("{e}: no End"),
            }
        }
        assert_eq!(
            got,
            [(reader.key(), "a".into()), (reader.key(), "b".into())]
        );
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(RecvTimeoutError::Disconnected)
        ));
        assert_eq!(child.wait(EXIT_WAIT).unwrap_or(-1), 0);
    }
}
