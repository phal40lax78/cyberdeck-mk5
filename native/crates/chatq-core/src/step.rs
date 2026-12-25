//! The helper-step runner chatqd and the overlay's collector share (SPEC
//! 3.6, 3.9): one op of PowerShell work, run by a fresh PowerShell through
//! a step script, its In written here and its Out read back. Safe code
//! alone: the launch, the wait and the start ticks are each binary's own
//! `sys` behind [Spawn], as is the window a step gets (chatqd's a hidden
//! console, the overlay's none). A step is never waited for here: the
//! caller polls [Running::try_wait], or waits a slice at a time. Ending a
//! step that runs too long is the caller's too ([Running::child_mut]).

use crate::fsx::{read_json, save_text};
use crate::json::to_pretty;
use crate::time::Flavour;
use serde_json::{Map, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A step's process, as the binary's `sys` started it.
pub trait Child {
    /// Waits up to `timeout` for the step to end: its exit code as .NET's
    /// `ExitCode` reads it, or None while it still runs. A zero timeout
    /// never blocks.
    fn wait(&mut self, timeout: Duration) -> Option<i32>;

    /// [Child::wait] that never blocks.
    fn try_wait(&mut self) -> Option<i32> {
        self.wait(Duration::ZERO)
    }
}

/// The OS half of a step launch, each binary's `sys`.
pub trait Spawn {
    type Child: Child;
    /// Starts `exe args` in `cwd`.
    fn spawn(&self, exe: &str, args: &[String], cwd: &str) -> io::Result<Self::Child>;
    /// This process's start as .NET UTC ticks (`Process.StartTime`), which
    /// the step checks its parent by.
    fn own_start_ticks(&self) -> io::Result<i64>;
}

/// One step's two exchange files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
    pub step_in: PathBuf,
    pub step_out: PathBuf,
}

impl Files {
    /// Both gone, whatever the outcome.
    pub fn remove(&self) {
        let _ = fs::remove_file(&self.step_in);
        let _ = fs::remove_file(&self.step_out);
    }
}

/// How a step is started: the PowerShell, its folder, the step script, the
/// parent the step checks for (`-Watcher`) and the harness's seams file.
pub struct Launch<'a> {
    pub ps: &'a str,
    pub cwd: &'a str,
    pub script: &'a Path,
    pub parent: u32,
    pub seams: Option<String>,
}

/// The command line after the PowerShell: `-File` (never
/// `-EncodedCommand`), then In, Out, the parent's pid and start ticks, and
/// the seams file when there is one.
pub fn args(
    script: &Path,
    files: &Files,
    parent: u32,
    start: i64,
    seams: Option<&str>,
) -> Vec<String> {
    let path = |b: &Path| b.to_string_lossy().into_owned();
    let mut a: Vec<String> = [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ]
    .map(String::from)
    .into();
    a.push(path(script));
    a.extend([
        "-In".into(),
        path(&files.step_in),
        "-Out".into(),
        path(&files.step_out),
        "-Watcher".into(),
        parent.to_string(),
        "-WatcherStart".into(),
        start.to_string(),
    ]);
    if let Some(s) = seams {
        a.extend(["-Seams".into(), s.into()]);
    }
    a
}

/// A step started and not yet seen to end.
pub struct Running<C> {
    child: C,
    files: Files,
    t0: Instant,
}

/// Writes `input` as In, then starts the step. On an error nothing is left
/// behind: In is removed and the error is the launch's.
pub fn start<S: Spawn>(
    sp: &S,
    l: &Launch,
    files: Files,
    input: &Value,
) -> io::Result<Running<S::Child>> {
    let t0 = Instant::now();
    let child = save_text(&files.step_in, &to_pretty(input))
        .and_then(|()| sp.own_start_ticks())
        .and_then(|start| {
            let a = args(l.script, &files, l.parent, start, l.seams.as_deref());
            sp.spawn(l.ps, &a, l.cwd)
        });
    match child {
        Ok(child) => Ok(Running { child, files, t0 }),
        Err(e) => {
            files.remove();
            Err(e)
        }
    }
}

impl<C: Child> Running<C> {
    /// [Child::wait] on the step.
    pub fn wait(&mut self, timeout: Duration) -> Option<i32> {
        self.child.wait(timeout)
    }

    /// [Child::try_wait] on the step.
    pub fn try_wait(&mut self) -> Option<i32> {
        self.child.try_wait()
    }

    /// Since In was written.
    pub fn elapsed(&self) -> Duration {
        self.t0.elapsed()
    }

    /// The process, for what its `sys` can say of it once it ended.
    pub fn child(&self) -> &C {
        &self.child
    }

    /// The process, for what its `sys` can do to it: the overlay's kill of
    /// a step past its time.
    pub fn child_mut(&mut self) -> &mut C {
        &mut self.child
    }

    pub fn files(&self) -> &Files {
        &self.files
    }

    /// Out as the step left it, read the way `fl` reads it, and both
    /// exchange files removed. Called once the step ended.
    pub fn finish(&self, fl: Flavour) -> Option<Value> {
        let out = read_json(&self.files.step_out, fl);
        self.files.remove();
        out
    }
}

/// What a step answered (SPEC 3.6 "Failure").
#[derive(Debug, PartialEq)]
pub enum Answer<T> {
    /// a good `ok:true` answer, as the op's own check took it
    Ok(T),
    /// a good `ok:false` answer, with its error
    Failed(String),
    /// no good answer, exit code 3: the loader failed
    DidNotLoad,
    /// no good answer, any other exit code
    NoAnswer(i32),
}

impl<T> Answer<T> {
    /// The `<reason>` of `helper step <reason>`; None for Ok.
    pub fn reason(&self) -> Option<String> {
        match self {
            Answer::Ok(_) => None,
            Answer::Failed(e) => Some(format!("failed: {e}")),
            Answer::DidNotLoad => Some("did not load (exit 3)".into()),
            Answer::NoAnswer(code) => Some(format!("exited {code} with no answer")),
        }
    }
}

/// Out as read and the exit code as one answer: a good answer first,
/// whatever the code, then the code. A good answer is `v` 1 with `ok` true
/// and what `good` takes from it, or `ok` false with a string `error`.
pub fn classify<T>(
    out: Option<&Value>,
    code: i32,
    good: impl FnOnce(&Map<String, Value>) -> Option<T>,
) -> Answer<T> {
    if let Some(m) = out.and_then(Value::as_object)
        && m.get("v").and_then(Value::as_i64) == Some(1)
    {
        match m.get("ok").and_then(Value::as_bool) {
            Some(true) => {
                if let Some(t) = good(m) {
                    return Answer::Ok(t);
                }
            }
            Some(false) => {
                if let Some(e) = m.get("error").and_then(Value::as_str) {
                    return Answer::Failed(e.into());
                }
            }
            None => {}
        }
    }
    if code == 3 {
        Answer::DidNotLoad
    } else {
        Answer::NoAnswer(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::process::Command;

    fn dir(name: &str) -> PathBuf {
        let r = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-step")
            .join(name);
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(&r).unwrap();
        r
    }

    fn files(d: &Path) -> Files {
        Files {
            step_in: d.join("s-1.in.json"),
            step_out: d.join("s-1.out.json"),
        }
    }

    /// std's own child: enough for a stub step.
    struct Std(std::process::Child);

    impl Child for Std {
        fn wait(&mut self, timeout: Duration) -> Option<i32> {
            let end = Instant::now() + timeout;
            loop {
                match self.0.try_wait() {
                    Ok(Some(s)) => return s.code(),
                    Ok(None) if Instant::now() < end => {
                        std::thread::sleep(Duration::from_millis(20))
                    }
                    _ => return None,
                }
            }
        }
    }

    /// A stub step: copies `answer` (when there is one) to the Out its
    /// command line names, after `sleep_ms`, and exits `code`. What it was
    /// given is kept, to be looked at.
    struct Stub {
        answer: Option<PathBuf>,
        code: i32,
        sleep_ms: u64,
        fail: bool,
        seen: std::cell::RefCell<Vec<String>>,
    }

    impl Stub {
        fn new(answer: Option<PathBuf>, code: i32) -> Stub {
            Stub {
                answer,
                code,
                sleep_ms: 0,
                fail: false,
                seen: Default::default(),
            }
        }
    }

    impl Spawn for Stub {
        type Child = Std;
        fn spawn(&self, exe: &str, args: &[String], cwd: &str) -> io::Result<Std> {
            if self.fail {
                return Err(io::Error::from(io::ErrorKind::NotFound));
            }
            *self.seen.borrow_mut() = [exe.to_string()]
                .into_iter()
                .chain(args.iter().cloned())
                .collect();
            let out = &args[args.iter().position(|a| a == "-Out").unwrap() + 1];
            let copy = self
                .answer
                .as_ref()
                .map(|a| a.to_string_lossy().into_owned());
            shell(copy.as_deref(), out, self.sleep_ms, self.code)
                .current_dir(cwd)
                .spawn()
                .map(Std)
        }
        fn own_start_ticks(&self) -> io::Result<i64> {
            Ok(638_000_000_000_000_000)
        }
    }

    #[cfg(windows)]
    fn shell(copy: Option<&str>, out: &str, sleep_ms: u64, code: i32) -> Command {
        use std::os::windows::process::CommandExt;
        let mut line = String::new();
        if sleep_ms > 0 {
            // ping's wait: cmd has no sleep of its own
            line.push_str(&format!(
                "ping -n {} 127.0.0.1 >nul & ",
                sleep_ms / 1000 + 2
            ));
        }
        if let Some(c) = copy {
            line.push_str(&format!("copy /y \"{c}\" \"{out}\" >nul & "));
        }
        line.push_str(&format!("exit /b {code}"));
        let mut c = Command::new(std::env::var("ComSpec").unwrap());
        c.raw_arg("/d /c").raw_arg(&line);
        c
    }

    #[cfg(unix)]
    fn shell(copy: Option<&str>, out: &str, sleep_ms: u64, code: i32) -> Command {
        let mut line = String::new();
        if sleep_ms > 0 {
            line.push_str(&format!("sleep {}; ", sleep_ms / 1000 + 1));
        }
        if let Some(c) = copy {
            line.push_str(&format!("cp '{c}' '{out}'; "));
        }
        line.push_str(&format!("exit {code}"));
        let mut c = Command::new("/bin/sh");
        c.arg("-c").arg(line);
        c
    }

    fn launch<'a>(d: &'a Path, script: &'a Path) -> Launch<'a> {
        Launch {
            ps: "ps.exe",
            cwd: d.to_str().unwrap(),
            script,
            parent: 4242,
            seams: None,
        }
    }

    fn good(m: &Map<String, Value>) -> Option<Value> {
        m.get("result").filter(|r| r.is_object()).cloned()
    }

    fn run_to_end<C: Child>(r: &mut Running<C>) -> i32 {
        for _ in 0..600 {
            if let Some(code) = r.try_wait() {
                return code;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the stub never ended");
    }

    #[test]
    fn the_command_line_is_file_in_out_and_the_parent() {
        let f = Files {
            step_in: PathBuf::from(r"C:\d\native\x-1.in.json"),
            step_out: PathBuf::from(r"C:\d\native\x-1.out.json"),
        };
        let a = args(
            Path::new(r"C:\r\src\s.ps1"),
            &f,
            77,
            638_000_000_000_000_000,
            None,
        );
        assert_eq!(
            a,
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                r"C:\r\src\s.ps1",
                "-In",
                r"C:\d\native\x-1.in.json",
                "-Out",
                r"C:\d\native\x-1.out.json",
                "-Watcher",
                "77",
                "-WatcherStart",
                "638000000000000000"
            ]
        );
        let a = args(Path::new("s.ps1"), &f, 77, 1, Some("seams.json"));
        assert_eq!(a[a.len() - 2..], ["-Seams", "seams.json"]);
    }

    #[test]
    fn a_stub_steps_good_answer_is_read_and_both_files_go() {
        let d = dir("good");
        let ans = d.join("answer.json");
        fs::write(
            &ans,
            r#"{"v":1,"ok":true,"error":null,"result":{"rows":2}}"#,
        )
        .unwrap();
        let stub = Stub::new(Some(ans), 1);
        let script = d.join("s.ps1");
        let f = files(&d);
        let mut r = start(
            &stub,
            &launch(&d, &script),
            f.clone(),
            &json!({"v": 1, "op": "ping"}),
        )
        .unwrap();
        // In is on disk while the step runs, as the step reads it
        let input: Value = serde_json::from_str(&fs::read_to_string(&f.step_in).unwrap()).unwrap();
        assert_eq!(input["op"], "ping");
        let code = run_to_end(&mut r);
        let out = r.finish(Flavour::Desktop);
        assert_eq!(
            classify(out.as_ref(), code, good),
            Answer::Ok(json!({"rows": 2}))
        );
        assert!(!f.step_in.exists() && !f.step_out.exists());
        let seen = stub.seen.borrow();
        assert_eq!(seen[0], "ps.exe");
        assert_eq!(seen[6], script.to_string_lossy());
        assert_eq!(
            seen[seen.len() - 2..],
            ["-WatcherStart", "638000000000000000"]
        );
    }

    #[test]
    fn try_wait_never_blocks_on_a_step_still_running() {
        let d = dir("slow");
        let stub = Stub {
            sleep_ms: 1500,
            ..Stub::new(None, 0)
        };
        let script = d.join("s.ps1");
        let mut r = start(&stub, &launch(&d, &script), files(&d), &json!({})).unwrap();
        let t = Instant::now();
        assert_eq!(r.try_wait(), None);
        assert!(
            t.elapsed() < Duration::from_millis(500),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(run_to_end(&mut r), 0);
        assert!(r.elapsed() >= Duration::from_secs(1));
        assert_eq!(r.finish(Flavour::Desktop), None);
    }

    #[test]
    fn no_answer_is_the_exit_code_and_3_did_not_load() {
        let d = dir("codes");
        let script = d.join("s.ps1");
        for (code, want) in [(3, Answer::DidNotLoad), (7, Answer::NoAnswer(7))] {
            let stub = Stub::new(None, code);
            let mut r = start(&stub, &launch(&d, &script), files(&d), &json!({})).unwrap();
            let c = run_to_end(&mut r);
            assert_eq!(classify(r.finish(Flavour::Desktop).as_ref(), c, good), want);
        }
        assert_eq!(
            Answer::<()>::DidNotLoad.reason().unwrap(),
            "did not load (exit 3)"
        );
        assert_eq!(
            Answer::<()>::NoAnswer(7).reason().unwrap(),
            "exited 7 with no answer"
        );
    }

    #[test]
    fn ok_false_is_failed_and_a_bad_answer_is_none() {
        let o = json!({"v": 1, "ok": false, "error": "version 0.1 is not 0.2", "result": null});
        let a = classify(Some(&o), 0, good);
        assert_eq!(a, Answer::Failed("version 0.1 is not 0.2".into()));
        assert_eq!(a.reason().unwrap(), "failed: version 0.1 is not 0.2");
        for bad in [
            json!([]),
            json!({"v": 2, "ok": true, "result": {}}),
            json!({"v": 1, "ok": true, "result": null}),
            json!({"v": 1, "ok": false, "error": null}),
            json!({"v": 1, "ok": "yes"}),
        ] {
            assert_eq!(classify(Some(&bad), 0, good), Answer::NoAnswer(0), "{bad}");
        }
    }

    #[test]
    fn a_launch_that_fails_leaves_no_file() {
        let d = dir("fail");
        let stub = Stub {
            fail: true,
            ..Stub::new(None, 0)
        };
        let script = d.join("s.ps1");
        let f = files(&d);
        assert!(start(&stub, &launch(&d, &script), f.clone(), &json!({})).is_err());
        assert!(!f.step_in.exists() && !f.step_out.exists());
    }
}
