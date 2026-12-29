//! The keys off Windows ([Keys](../src/ask.rs)), through the built exe on a
//! pseudo-terminal of its own. An `sh` leads the terminal's session and runs
//! the exe as the user's shell does, so Ctrl+C and a closed terminal reach
//! both, and the terminal outlives the exe for its settings to be read. No
//! terminal of the machine's, no chat and no `~/.claude` is used.
#![cfg(unix)]

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Far longer than anything here takes: reached, the exe hangs or spins.
const LIMIT: Duration = Duration::from_secs(30);

/// One pseudo-terminal is made and handed over at a time, so no child of one
/// test holds another's open.
static SPAWN: Mutex<()> = Mutex::new(());

/// The shell: `$ON_HUP` is what it does at SIGHUP ('' ignores it, for its
/// children too), `$DONE` gets the exe's exit code.
const SCRIPT: &str = r#"trap 'echo parent-int' INT
trap "$ON_HUP" HUP
sh -c 'echo "pid=$$"; exec "$0" "$@"' "$@" REDIRECT
code=$?
echo "$code" >"$DONE"
echo "exit=$code"
read _"#;

struct How<'a> {
    cmd: &'a str,
    args: serde_json::Value,
    redirect: &'a str,
    on_hup: &'a str,
    chatqd: Option<&'a Path>,
}

impl Default for How<'_> {
    fn default() -> Self {
        How {
            cmd: "probe-keys",
            args: serde_json::json!({}),
            redirect: "",
            on_hup: ":",
            chatqd: None,
        }
    }
}

struct Pty {
    master: Option<OwnedFd>,
    slave: Option<OwnedFd>,
    shell: Child,
    said: Vec<u8>,
    /// How far [Pty::expect] has read.
    seen: usize,
    before: Settings,
    root: PathBuf,
}

#[derive(Debug, PartialEq)]
struct Settings {
    flags: [u64; 4],
    cc: Vec<u8>,
    speeds: [u64; 2],
}

fn termios(fd: &OwnedFd) -> libc::termios {
    // SAFETY: an open terminal, and settings written into a local
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        assert_eq!(libc::tcgetattr(fd.as_raw_fd(), &mut t), 0, "tcgetattr");
        t
    }
}

#[allow(clippy::unnecessary_cast)] // the flags' width is the system's
fn settings(fd: &OwnedFd) -> Settings {
    let t = termios(fd);
    // SAFETY: the settings just read
    let speeds = unsafe { [libc::cfgetispeed(&t) as u64, libc::cfgetospeed(&t) as u64] };
    Settings {
        flags: [
            t.c_iflag as u64,
            t.c_oflag as u64,
            t.c_cflag as u64,
            // a BSD's own mark of input to be read again, no setting
            (t.c_lflag & !libc::PENDIN) as u64,
        ],
        cc: t.c_cc.to_vec(),
        speeds,
    }
}

fn open_pty() -> (OwnedFd, OwnedFd) {
    let (mut master, mut slave) = (-1, -1);
    // SAFETY: two fds written into locals, owned from here on
    unsafe {
        let made = libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        assert_eq!(made, 0, "openpty");
        for fd in [master, slave] {
            assert_eq!(libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC), 0);
        }
        (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
    }
}

/// A folder of the test's own, under the build's.
fn folder(name: &str) -> PathBuf {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("keys-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

impl Pty {
    fn start(name: &str, how: How) -> Pty {
        let root = folder(name);
        let text = root.to_str().unwrap();
        let request = serde_json::json!({
            "v": 1, "cmd": how.cmd, "args": how.args, "cwd": text,
            "loader": env!("CARGO_PKG_VERSION"), "root": text, "claude": "", "ps": "core",
        });
        let _one = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
        let (master, slave) = open_pty();
        let before = settings(&slave);
        let end = || Stdio::from(slave.try_clone().unwrap());
        let mut c = Command::new("/bin/sh");
        c.arg("-c")
            .arg(SCRIPT.replace("REDIRECT", how.redirect))
            .arg("sh")
            .arg(env!("CARGO_BIN_EXE_chatq-cli"))
            .arg("--req")
            .arg(URL_SAFE_NO_PAD.encode(request.to_string()))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &root)
            .env("CHATQ_CLI_TEST_ROOT", &root)
            .env("ON_HUP", how.on_hup)
            .env("DONE", root.join("done"))
            .current_dir(&root)
            .stdin(end())
            .stdout(end())
            .stderr(end());
        if let Some(exe) = how.chatqd {
            c.env("CHATQ_CHATQD", exe);
        }
        // SAFETY: setsid and ioctl may be called between fork and exec
        unsafe {
            c.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let shell = c.spawn().expect("sh did not start");
        Pty {
            master: Some(master),
            slave: Some(slave),
            shell,
            said: Vec::new(),
            seen: 0,
            before,
            root,
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.said).into_owned()
    }

    /// Takes what the terminal shows, waiting a little for it.
    fn pump(&mut self) {
        let Some(master) = &self.master else {
            return;
        };
        let fd = master.as_raw_fd();
        // SAFETY: a set, a time and a buffer of this call, and an open fd
        let n = unsafe {
            let mut set: libc::fd_set = std::mem::zeroed();
            libc::FD_ZERO(&mut set);
            libc::FD_SET(fd, &mut set);
            let mut wait = libc::timeval {
                tv_sec: 0,
                tv_usec: 50_000,
            };
            let (w, e) = (std::ptr::null_mut(), std::ptr::null_mut());
            if libc::select(fd + 1, &mut set, w, e, &mut wait) <= 0 {
                return;
            }
            let mut buf = [0u8; 1024];
            let n = libc::read(fd, buf.as_mut_ptr().cast(), buf.len());
            if n > 0 {
                self.said.extend_from_slice(&buf[..n as usize]);
            }
            n
        };
        if n <= 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits for `what` after what was last waited for; returns what came
    /// before it.
    fn expect(&mut self, what: &str) -> String {
        let end = Instant::now() + LIMIT;
        loop {
            let rest = &self.said[self.seen..];
            if let Some(at) = rest.windows(what.len()).position(|w| w == what.as_bytes()) {
                let before = String::from_utf8_lossy(&rest[..at]).into_owned();
                self.seen += at + what.len();
                return before;
            }
            assert!(Instant::now() < end, "no {what:?} in {:?}", self.text());
            self.pump();
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        let fd = self.master.as_ref().unwrap().as_raw_fd();
        // SAFETY: an open fd and a slice of this call
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        assert_eq!(n, bytes.len() as isize, "write");
    }

    /// The question is on the screen, and the terminal is held for its key.
    fn asked(&mut self) {
        self.expect("probe [y/N] ");
        let t = termios(self.slave.as_ref().unwrap());
        assert_eq!(
            t.c_lflag & (libc::ICANON | libc::ECHO | libc::ISIG),
            0,
            "a key is awaited with the terminal as it was"
        );
    }

    /// The exe's process, as the shell said it.
    fn pid(&mut self) -> libc::pid_t {
        self.expect("pid=");
        self.expect("\n");
        let text = self.text();
        let after = &text[text.find("pid=").unwrap() + 4..];
        after[..after.find('\r').unwrap()].parse().unwrap()
    }

    /// The exe ended with `code` and left the terminal as it found it.
    fn done(mut self, code: i32) {
        self.expect(&format!("exit={code}\r\n"));
        assert_eq!(
            settings(self.slave.as_ref().unwrap()),
            self.before,
            "the terminal is not as it was: {:?}",
            self.text()
        );
        self.send(b"\n");
        self.end_of_shell();
    }

    fn end_of_shell(&mut self) {
        let end = Instant::now() + LIMIT;
        while self.shell.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "sh did not end: {:?}", self.text());
            self.pump();
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }

    /// The terminal goes away under the exe; its exit code, as the shell
    /// wrote it.
    fn close(mut self) -> String {
        self.slave = None;
        self.master = None;
        let file = self.root.join("done");
        let end = Instant::now() + LIMIT;
        let code = loop {
            let code = std::fs::read_to_string(&file).unwrap_or_default();
            if code.ends_with('\n') {
                break code.trim().to_string();
            }
            assert!(Instant::now() < end, "the exe did not end");
            std::thread::sleep(Duration::from_millis(20));
        };
        self.end_of_shell();
        code
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        if matches!(self.shell.try_wait(), Ok(None)) {
            // SAFETY: the group of the session this test started, its shell
            // not yet waited for
            unsafe { libc::kill(-(self.shell.id() as libc::pid_t), libc::SIGKILL) };
            let _ = self.shell.wait();
        }
    }
}

#[test]
fn y_is_yes_and_n_enter_esc_and_ctrl_c_are_no() {
    for (name, key, yes) in [
        ("y", "y", true),
        ("upper-y", "Y", true),
        ("n", "n", false),
        ("enter", "\r", false),
        ("esc", "\x1b", false),
        ("ctrl-c", "\x03", false),
    ] {
        let mut t = Pty::start(name, How::default());
        t.asked();
        t.send(key.as_bytes());
        t.expect(&format!("yes={yes}"));
        t.expect("ready");
        t.send(b"\r");
        t.expect("key Enter");
        // Ctrl+C at the question was a key: no signal reached the shell
        assert!(!t.text().contains("parent-int"), "{name}: {:?}", t.text());
        t.done(0);
    }
}

#[test]
fn arrows_hangul_esc_and_ctrl_c_arrive_as_keys() {
    let mut t = Pty::start("keys", How::default());
    t.asked();
    t.send(b"n");
    t.expect("ready");
    for (bytes, said) in [
        ("\x1b[A", "key Up"),
        ("\x1b[B", "key Down"),
        ("\x1bOC", "key Right"),
        ("\x1b[D", "key Left"),
        ("\x1b", "key Esc"),
        ("\u{d55c}", "key U+D55C"),
        ("\x03", "key CtrlC"),
    ] {
        t.send(bytes.as_bytes());
        t.expect(said);
    }
    // a character in two reads
    let han = "\u{ae00}".as_bytes();
    t.send(&han[..1]);
    std::thread::sleep(Duration::from_millis(300));
    t.send(&han[1..]);
    t.expect("key U+AE00");
    // Home, End and Delete are no key, as on Windows
    t.send(b"\x1b[H\x1b[F\x1b[3~z");
    let between = t.expect("key U+007A");
    assert!(!between.contains("key "), "{between:?}");
    // nothing typed was echoed
    assert!(!t.text().contains('\u{d55c}'), "{:?}", t.text());
    t.send(b"\r");
    t.expect("key Enter");
    t.done(0);
}

#[test]
fn redirected_input_is_never_asked() {
    // the shell still has a terminal, which /dev/tty would open
    let how = How {
        redirect: "</dev/null",
        ..How::default()
    };
    let mut t = Pty::start("piped", how);
    t.expect("not asked");
    t.expect("yes=false");
    t.expect("no console");
    t.done(1);
}

#[test]
fn a_signal_ends_it_and_the_terminal_is_put_back() {
    for (name, signal) in [
        ("sigterm", libc::SIGTERM),
        ("sigint", libc::SIGINT),
        ("sighup", libc::SIGHUP),
    ] {
        let mut t = Pty::start(name, How::default());
        let pid = t.pid();
        t.asked();
        // SAFETY: the exe this test started, waiting for a key
        assert_eq!(unsafe { libc::kill(pid, signal) }, 0, "{name}");
        t.done(128 + signal);
    }
}

#[test]
fn a_panic_puts_the_terminal_back() {
    let mut t = Pty::start("panic", How::default());
    t.asked();
    t.send(b"n");
    t.expect("ready");
    t.send(b"!");
    t.expect("chatq-cli failed");
    t.done(1);
}

#[test]
fn a_closed_terminal_ends_it() {
    let mut t = Pty::start("closed", How::default());
    t.asked();
    let code = t.close();
    // by SIGHUP where the system sends it to the exe, else by the read of 0
    assert!(code == "129" || code == "1", "{code}");

    // SIGHUP ignored, as under nohup: the read of 0 alone ends it
    let how = How {
        on_hup: "",
        ..How::default()
    };
    let mut t = Pty::start("closed-nohup", how);
    t.asked();
    assert_eq!(t.close(), "1");
}

#[test]
fn ctrl_c_in_a_wait_reaches_the_shell_and_the_program_waited_on() {
    let fake = folder("fake-chatqd");
    let (exe, pid_file) = (fake.join("chatqd"), fake.join("pid"));
    std::fs::write(
        &exe,
        format!(
            "#!/bin/sh\necho $$ >'{}'\nexec sleep 60\n",
            pid_file.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let how = How {
        cmd: "chatrun",
        args: serde_json::json!({ "Wait": "x" }),
        chatqd: Some(&exe),
        ..How::default()
    };
    let mut t = Pty::start("wait", how);
    let end = Instant::now() + LIMIT;
    let waiter: libc::pid_t = loop {
        let text = std::fs::read_to_string(&pid_file).unwrap_or_default();
        if text.ends_with('\n') {
            break text.trim().parse().unwrap();
        }
        assert!(Instant::now() < end, "chatqd not started: {:?}", t.text());
        t.pump();
    };
    t.send(b"\x03");
    t.expect("parent-int");
    t.expect(&format!("exit={}", 128 + libc::SIGINT));
    let gone = Instant::now() + LIMIT;
    // SAFETY: signal 0 only asks whether the process is there
    while unsafe { libc::kill(waiter, 0) } == 0 {
        assert!(Instant::now() < gone, "the waited-on program still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(settings(t.slave.as_ref().unwrap()), t.before);
    t.send(b"\n");
    t.end_of_shell();
    let _ = std::fs::remove_dir_all(fake);
}
