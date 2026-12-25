// The child processes Maintenance starts (docs/maintenance-spec.md 4.1):
// winget, code, npm, claude, pio and sc, behind a [Runner] so a test hands an
// operation a [Fake] and no real program is ever run. [System] is the real
// one: no window, stdin closed (or fed one text), stdout and stderr read in full up to a cap,
// and a timeout after which the child is killed.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chatq_core::clifind;

/// What each of a child's streams keeps; the rest is read and dropped so the
/// child never blocks on a full pipe.
const KEEP: usize = 1024 * 1024;

/// How long to wait for a stream to end after its child did: an installer
/// that left a helper holding the pipe must not hold us.
const DRAIN: Duration = Duration::from_secs(2);

/// One command: the program (a name looked up on PATH, or a path), its
/// arguments as separate words, and how long it may take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub timeout: Duration,
    /// text written to the child's stdin, which is then closed; None: closed
    pub stdin: Option<String>,
    /// variables set for this child over the process's own
    pub env: Vec<(String, String)>,
}

impl Cmd {
    pub fn new(program: &str, args: &[&str]) -> Cmd {
        Cmd {
            program: program.to_string(),
            args: args.iter().map(|a| a.to_string()).collect(),
            cwd: None,
            timeout: Duration::from_secs(120),
            stdin: None,
            env: Vec::new(),
        }
    }

    /// A variable for this child alone (`CODEX_HOME` for `codex unarchive`).
    pub fn env(mut self, name: &str, value: &str) -> Cmd {
        self.env.push((name.to_string(), value.to_string()));
        self
    }

    /// Text for the child's stdin (`claude mcp add-json <name> -`).
    pub fn stdin(mut self, text: &str) -> Cmd {
        self.stdin = Some(text.to_string());
        self
    }

    pub fn timeout(mut self, t: Duration) -> Cmd {
        self.timeout = t;
        self
    }

    /// The command as one line, for a plan or a log: words with a space in
    /// them quoted.
    pub fn line(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .map(|w| {
                if w.is_empty() || w.contains(' ') {
                    format!("\"{w}\"")
                } else {
                    w.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// What a command did. `code` is None when the child was killed at its
/// timeout or ended without one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ran {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl Ran {
    /// Exit code 0 and not killed.
    pub fn ok(&self) -> bool {
        self.code == Some(0) && !self.timed_out
    }
}

/// Where children are started. `Err` is a program that could not be
/// started (not found, not allowed); a program that ran and failed is an
/// `Ok` with its code.
pub trait Runner {
    /// The program's full path if it is there to run (on PATH, or as a
    /// path), so a plan can say what is missing before it is asked.
    fn find(&self, program: &str) -> Option<PathBuf>;
    fn run(&self, cmd: &Cmd) -> io::Result<Ran>;
    /// The PATH later children are looked up in, after an installer put
    /// something on it (spec 5.2.3 step 2: `refresh_path()`). A runner with
    /// no PATH of its own ignores it.
    fn set_path(&self, _path: OsString) {}
}

/// The real runner.
pub struct System {
    path: Mutex<OsString>,
    pathext: String,
}

impl System {
    /// PATH and PATHEXT as this process has them.
    pub fn from_process() -> System {
        System {
            path: Mutex::new(std::env::var_os("PATH").unwrap_or_default()),
            pathext: std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into()),
        }
    }

    /// A System that looks only in `path` (the tests').
    #[cfg(test)]
    pub fn with_path(path: OsString) -> System {
        System {
            path: Mutex::new(path),
            pathext: ".COM;.EXE;.BAT;.CMD".into(),
        }
    }
}

impl Runner for System {
    fn find(&self, program: &str) -> Option<PathBuf> {
        let p = Path::new(program);
        if p.components().count() > 1 || p.is_absolute() {
            return p.is_file().then(|| p.to_path_buf());
        }
        let path = self.path.lock().unwrap_or_else(|e| e.into_inner());
        clifind::on_path(program, &path, Some(&self.pathext))
    }

    fn set_path(&self, path: OsString) {
        *self.path.lock().unwrap_or_else(|e| e.into_inner()) = path;
    }

    fn run(&self, cmd: &Cmd) -> io::Result<Ran> {
        use std::os::windows::process::CommandExt;
        /// CREATE_NO_WINDOW: a console program started by a GUI exe gets no
        /// console of its own to flash
        const NO_WINDOW: u32 = 0x0800_0000;

        let exe = self.find(&cmd.program).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} was not found on PATH", cmd.program),
            )
        })?;
        let mut c = Command::new(exe);
        c.args(&cmd.args)
            .stdin(if cmd.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(NO_WINDOW);
        if let Some(dir) = &cmd.cwd {
            c.current_dir(dir);
        }
        c.envs(cmd.env.iter().map(|(k, v)| (k, v)));
        let mut child = c.spawn()?;
        if let (Some(text), Some(mut pipe)) = (&cmd.stdin, child.stdin.take()) {
            // on a thread: a child that reads nothing must not hold us past its timeout
            let text = text.clone();
            std::thread::spawn(move || {
                let _ = pipe.write_all(text.as_bytes());
            });
        }
        let out = Drain::start(child.stdout.take());
        let err = Drain::start(child.stderr.take());

        let start = Instant::now();
        let (status, timed_out) = loop {
            if let Some(s) = child.try_wait()? {
                break (Some(s), false);
            }
            if start.elapsed() >= cmd.timeout {
                let _ = child.kill();
                let _ = child.wait();
                break (None, true);
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        Ok(Ran {
            code: status.and_then(|s| s.code()),
            stdout: out.finish(),
            stderr: err.finish(),
            timed_out,
        })
    }
}

/// One stream read on a thread of its own into a buffer capped at [KEEP].
struct Drain {
    buf: Arc<Mutex<Vec<u8>>>,
    done: mpsc::Receiver<()>,
}

impl Drain {
    fn start(stream: Option<impl Read + Send + 'static>) -> Drain {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let (tx, done) = mpsc::channel();
        let keep = Arc::clone(&buf);
        match stream {
            Some(mut s) => {
                std::thread::spawn(move || {
                    let mut chunk = [0u8; 8192];
                    while let Ok(n) = s.read(&mut chunk) {
                        if n == 0 {
                            break;
                        }
                        let mut b = keep.lock().unwrap_or_else(|e| e.into_inner());
                        let room = KEEP.saturating_sub(b.len());
                        b.extend_from_slice(&chunk[..n.min(room)]);
                    }
                    let _ = tx.send(());
                });
            }
            None => drop(tx),
        }
        Drain { buf, done }
    }

    /// What was read, once the stream ended or [DRAIN] passed.
    fn finish(self) -> String {
        let _ = self.done.recv_timeout(DRAIN);
        let b = self.buf.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&b).into_owned()
    }
}

/// A runner for tests: which programs are "on PATH", what each run answers,
/// and every command line it was asked to run.
#[cfg(test)]
pub struct Fake {
    on_path: Vec<String>,
    replies: std::cell::RefCell<Vec<(String, io::Result<Ran>)>>,
    pub calls: std::cell::RefCell<Vec<Cmd>>,
    /// every PATH it was handed through [Runner::set_path]
    pub paths: std::cell::RefCell<Vec<OsString>>,
}

#[cfg(test)]
impl Fake {
    pub fn new(on_path: &[&str]) -> Fake {
        Fake {
            on_path: on_path.iter().map(|p| p.to_string()).collect(),
            replies: Default::default(),
            calls: Default::default(),
            paths: Default::default(),
        }
    }

    /// The next run of `program` answers `ran`; replies for one program are
    /// used in the order given, and with none left it answers exit 0 with no
    /// output.
    pub fn reply(self, program: &str, ran: Ran) -> Fake {
        self.replies
            .borrow_mut()
            .push((program.to_string(), Ok(ran)));
        self
    }

    /// The next run of `program` cannot be started.
    pub fn fail(self, program: &str, kind: io::ErrorKind) -> Fake {
        self.replies
            .borrow_mut()
            .push((program.to_string(), Err(kind.into())));
        self
    }

    /// Each call as one line, in order.
    pub fn lines(&self) -> Vec<String> {
        self.calls.borrow().iter().map(Cmd::line).collect()
    }
}

#[cfg(test)]
impl Runner for Fake {
    fn set_path(&self, path: OsString) {
        self.paths.borrow_mut().push(path);
    }

    fn find(&self, program: &str) -> Option<PathBuf> {
        self.on_path
            .iter()
            .any(|p| p == program)
            .then(|| PathBuf::from(format!(r"C:\fake\{program}.exe")))
    }

    fn run(&self, cmd: &Cmd) -> io::Result<Ran> {
        self.calls.borrow_mut().push(cmd.clone());
        if self.find(&cmd.program).is_none() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let mut r = self.replies.borrow_mut();
        match r.iter().position(|(p, _)| *p == cmd.program) {
            Some(i) => r.remove(i).1,
            None => Ok(Ran {
                code: Some(0),
                ..Ran::default()
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd_exe() -> System {
        // cmd.exe is in System32, which is on any PATH worth the name
        System::from_process()
    }

    #[test]
    fn a_command_line_quotes_only_words_with_a_space() {
        let c = Cmd::new(
            "winget",
            &["install", "--location", r"C:\Program Files\x", ""],
        );
        assert_eq!(
            c.line(),
            r#"winget install --location "C:\Program Files\x" """#
        );
    }

    #[test]
    fn system_runs_a_program_and_reads_its_output_and_code() {
        let ran = cmd_exe()
            .run(&Cmd::new(
                "cmd",
                &["/C", "echo hello&& echo oops 1>&2&& exit 3"],
            ))
            .unwrap();
        assert_eq!(ran.code, Some(3));
        assert!(!ran.ok() && !ran.timed_out);
        assert_eq!(ran.stdout.trim(), "hello");
        assert_eq!(ran.stderr.trim(), "oops");

        let ran = cmd_exe().run(&Cmd::new("cmd", &["/C", "exit 0"])).unwrap();
        assert!(ran.ok());
    }

    #[test]
    fn system_kills_a_child_at_its_timeout() {
        let t = Instant::now();
        let ran = cmd_exe()
            .run(&Cmd::new("ping", &["-n", "30", "127.0.0.1"]).timeout(Duration::from_millis(300)))
            .unwrap();
        assert!(ran.timed_out && ran.code.is_none() && !ran.ok());
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    }

    #[test]
    fn system_reports_a_program_it_cannot_find_as_not_found() {
        let s = System::with_path(OsString::new());
        assert!(s.find("winget").is_none());
        let e = s.run(&Cmd::new("winget", &["--version"])).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert!(e.to_string().contains("winget"));
    }

    #[test]
    fn system_finds_a_program_by_path_or_by_name() {
        let s = cmd_exe();
        let found = s.find("cmd").unwrap();
        assert!(found.is_file());
        assert_eq!(s.find(&found.to_string_lossy()), Some(found));
        assert!(s.find(r"C:\no\such\dir\x.exe").is_none());
    }

    #[test]
    fn system_keeps_only_a_megabyte_of_a_noisy_child_and_does_not_block() {
        // 1.3 MB of output through the pipe: the child ends, the buffer is capped
        let line = "0123456789".repeat(10);
        let ran = cmd_exe()
            .run(&Cmd::new(
                "cmd",
                &["/C", &format!("for /L %i in (1,1,13000) do @echo {line}")],
            ))
            .unwrap();
        assert!(ran.ok());
        assert_eq!(ran.stdout.len(), KEEP);
    }

    #[test]
    fn the_fake_answers_in_order_and_records_every_call() {
        let f = Fake::new(&["winget", "npm"])
            .reply(
                "winget",
                Ran {
                    code: Some(1603),
                    ..Ran::default()
                },
            )
            .fail("npm", io::ErrorKind::PermissionDenied);
        assert!(f.find("winget").is_some() && f.find("code").is_none());
        assert_eq!(
            f.run(&Cmd::new("winget", &["install", "A"])).unwrap().code,
            Some(1603)
        );
        assert_eq!(
            f.run(&Cmd::new("winget", &["install", "B"])).unwrap().code,
            Some(0)
        );
        assert_eq!(
            f.run(&Cmd::new("npm", &["ls"])).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            f.run(&Cmd::new("code", &[])).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert_eq!(
            f.lines(),
            ["winget install A", "winget install B", "npm ls", "code"]
        );
    }
}
