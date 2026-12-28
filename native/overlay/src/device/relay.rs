// The link through another computer's SSH (docs/desk-device-spec.md 6.1): for a
// device on a network this PC is not on, beside a computer of the user's that
// is on Tailscale and takes SSH. `ssh -W` has that computer's SSH server open
// one connection to the device and gives it to us as the program's stdin and
// stdout, so nothing is set up or left there. The link's own handshake and
// seals run inside it as over any carrier.
//
// A pipe has no read timeout, which the [super::frame::Reader] counts on, so
// two threads carry the bytes between the program and one end of a loopback
// connection, and the link holds the other end as an ordinary [Conn].

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use super::addr::PORT;
use super::conn::Conn;
use super::tcp::{STUCK_LIMIT, TICK};

/// How long the program is given to end by itself once the link has let go, so
/// a last `bye` still goes out.
const LET_GO: Duration = Duration::from_secs(1);
/// How long its last words are waited for after a failure.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// One way through: the computer, and the device on its network.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// as the user saved it, and so what an `~/.ssh/config` names it by
    pub computer: String,
    /// its Tailscale address. SSH dials this and not the name, so a computer
    /// of the same name on this PC's own network is never signed in to.
    pub ip: Ipv4Addr,
    /// the user's name there; None is what SSH takes by itself
    pub login: Option<String>,
    /// the device's `.local` name, looked up on the computer's network
    pub device: String,
    /// where a computer's key is kept the first time it is seen
    pub hosts: PathBuf,
}

/// Why a computer did not bring the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Tailscale here has no address for its name
    Name,
    /// it does not answer
    Away,
    /// it answers and takes no SSH
    Closed,
    /// it takes no sign-in from this PC under the name used
    Login,
    /// its key is not the one kept for it
    Key,
    /// its SSH server may not pass connections on
    Barred,
    /// it does not reach the device
    Device,
    /// this PC has no SSH program
    Program,
    Other,
}

impl Why {
    /// As device.json has it (`link.tried`).
    pub fn word(self) -> &'static str {
        match self {
            Why::Name => "name",
            Why::Away => "away",
            Why::Closed => "closed",
            Why::Login => "login",
            Why::Key => "key",
            Why::Barred => "barred",
            Why::Device => "device",
            Why::Program => "program",
            Why::Other => "other",
        }
    }

    /// Whether only a person can mend it. The others pass by themselves.
    pub fn lasts(self) -> bool {
        matches!(
            self,
            Why::Closed | Why::Login | Why::Key | Why::Barred | Why::Program
        )
    }

    /// Read from what `ssh` wrote to stderr, which it writes in English on
    /// every Windows. The connect's own failures come first: Windows' word for
    /// one of them is "Permission denied" too.
    pub fn of(said: &str) -> Why {
        let said = said.to_ascii_lowercase();
        let has = |w: &str| said.contains(w);
        if has("connect to host") {
            return if has("refused") {
                Why::Closed
            } else {
                Why::Away
            };
        }
        if has("host key verification failed") || has("identification has changed") {
            Why::Key
        } else if has("permission denied") || has("too many authentication failures") {
            Why::Login
        } else if has("administratively prohibited") {
            Why::Barred
        } else if has("open failed") || has("stdio forwarding failed") {
            Why::Device
        } else if has("timed out") {
            Why::Away
        } else {
            Why::Other
        }
    }
}

/// A name SSH takes as a login. The set refused is OpenSSH's own, and `%`,
/// which it would expand.
pub fn valid_login(name: &str) -> bool {
    (1..=104).contains(&name.chars().count())
        && name.trim() == name
        && !name.starts_with('-')
        && !name.contains(" -")
        && !name.ends_with('\\')
        && !name
            .chars()
            .any(|c| c.is_control() || "'`\";&<>|(){}%".contains(c))
}

/// Opens a [Call]: [real], or a test's.
pub type Caller = Arc<dyn Fn(&Call) -> Result<Relay, Why> + Send + Sync>;

/// A connection through a computer.
pub struct Relay {
    pub conn: Conn,
    /// what the program wrote to stderr, once it has ended
    said: Option<Receiver<String>>,
}

impl Relay {
    /// A connection with no program behind it.
    #[cfg(test)]
    pub fn bare(conn: Conn) -> Relay {
        Relay { conn, said: None }
    }

    /// The handshake failed: what the program says of it, with its last line
    /// for the log.
    pub fn failed(self) -> (Why, String) {
        self.conn.shut();
        let said = self
            .said
            .and_then(|rx| rx.recv_timeout(LET_GO + LAST_WORDS).ok())
            .unwrap_or_default();
        let last = said.lines().rev().find(|l| !l.trim().is_empty());
        (Why::of(&said), super::snap::cut(last.unwrap_or(""), 160))
    }
}

/// `ssh`'s arguments for `call`.
///
/// The computer's key: one never seen is kept in the link's own file and taken
/// (`accept-new`), one that differs from the one kept here or in the user's own
/// file is refused. That first look needs no question, since the address is one
/// of Tailscale's, which has proved whose computer it is, and since the link
/// inside proves the device by a key of its own.
fn args(call: &Call) -> Vec<String> {
    let hosts = call.hosts.to_string_lossy().replace('\\', "/");
    let mut out: Vec<String> = vec!["-T".into()];
    for o in [
        "BatchMode=yes".to_string(),
        "ConnectTimeout=4".into(),
        "ConnectionAttempts=1".into(),
        "LogLevel=INFO".into(),
        "StrictHostKeyChecking=accept-new".into(),
        format!(
            "UserKnownHostsFile=\"{}\" ~/.ssh/known_hosts",
            hosts.replace('%', "%%")
        ),
        format!("HostName={}", call.ip),
    ] {
        out.extend(["-o".into(), o]);
    }
    if let Some(login) = &call.login {
        out.extend(["-l".into(), login.clone()]);
    }
    out.extend(["-W".into(), format!("{}:{PORT}", call.device)]);
    out.extend(["--".into(), call.computer.clone()]);
    out
}

/// Windows' own OpenSSH, else whatever `ssh` the PATH has.
fn program() -> PathBuf {
    let own = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join(r"System32\OpenSSH\ssh.exe"))
        .filter(|p| p.is_file());
    own.unwrap_or_else(|| "ssh".into())
}

/// The real [Caller].
pub fn real() -> Caller {
    Arc::new(|call| {
        let mut cmd = Command::new(program());
        cmd.args(args(call));
        start(cmd)
    })
}

fn start(mut cmd: Command) -> Result<Relay, Why> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let (ours, theirs) = pair().map_err(|_| Why::Other)?;
    let child = cmd.spawn().map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Why::Program,
        _ => Why::Other,
    })?;
    // the host may kill the link's process: the program must not outlive it
    #[cfg(windows)]
    if let Some(job) = crate::phone::ops::KillJob::window() {
        let _ = job.assign(&child);
    }
    let said = carry(child, theirs).map_err(|_| Why::Other)?;
    Ok(Relay {
        conn: Conn::Tcp(ours),
        said: Some(said),
    })
}

/// The two ends of a loopback connection, the first set as [super::tcp::dial]
/// sets one. The listener is on 127.0.0.1 and gone when this returns, which
/// Windows' firewall asks nothing about; another program's connection to it in
/// that moment is dropped.
fn pair() -> io::Result<(TcpStream, TcpStream)> {
    let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let ours = TcpStream::connect(door.local_addr()?)?;
    let me = ours.local_addr()?;
    let theirs = loop {
        let (s, from) = door.accept()?;
        if from == me {
            break s;
        }
    };
    ours.set_nodelay(true)?;
    ours.set_write_timeout(Some(STUCK_LIMIT))?;
    ours.set_read_timeout(Some(TICK))?;
    theirs.set_nodelay(true)?;
    Ok((ours, theirs))
}

/// Carries bytes between `child` and `end` until either is done, then ends the
/// child. What it wrote to stderr is sent once that closes.
fn carry(mut child: Child, end: TcpStream) -> io::Result<Receiver<String>> {
    let mut stdin = child.stdin.take().expect("piped");
    let mut stdout = child.stdout.take().expect("piped");
    let stderr = child.stderr.take().expect("piped");
    let (tx, rx) = channel();
    let mut back = end.try_clone()?;
    let named = |n: &str| std::thread::Builder::new().name(n.into());
    named("device-ssh-said").spawn(move || {
        let mut said = Vec::new();
        // a bound, as it comes from another computer; the rest is let go
        let mut stderr = stderr;
        let _ = (&mut stderr).take(16 * 1024).read_to_end(&mut said);
        let _ = io::copy(&mut stderr, &mut io::sink());
        let _ = tx.send(String::from_utf8_lossy(&said).into_owned());
    })?;
    named("device-ssh-out").spawn(move || {
        // io::copy hands on each read at once: neither end is buffered
        let _ = io::copy(&mut stdout, &mut back);
        let _ = back.shutdown(Shutdown::Both);
    })?;
    named("device-ssh-in").spawn(move || {
        let mut end = end;
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n) = end.read(&mut buf) {
            if n == 0 || stdin.write_all(&buf[..n]).is_err() || stdin.flush().is_err() {
                break;
            }
        }
        drop(stdin);
        let until = Instant::now() + LET_GO;
        while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
        let _ = child.wait();
    })?;
    Ok(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(login: Option<&str>) -> Call {
        Call {
            computer: "other-pc".into(),
            ip: Ipv4Addr::new(100, 64, 0, 7),
            login: login.map(Into::into),
            device: "chatq-abcde.local".into(),
            hosts: PathBuf::from(r"C:\My 100% tools\data\device-ssh-hosts"),
        }
    }

    #[test]
    fn ssh_is_given_the_tailscale_address_and_never_asks() {
        let a = args(&call(None));
        assert_eq!(
            a[a.len() - 4..],
            ["-W", "chatq-abcde.local:47216", "--", "other-pc"]
        );
        for o in [
            "BatchMode=yes",
            "HostName=100.64.0.7",
            "StrictHostKeyChecking=accept-new",
            r#"UserKnownHostsFile="C:/My 100%% tools/data/device-ssh-hosts" ~/.ssh/known_hosts"#,
        ] {
            assert!(a.iter().any(|x| x == o), "{o}: {a:?}");
        }
        assert!(!a.contains(&"-l".to_string()));
        let a = args(&call(Some("other user")));
        let at = a.iter().position(|x| x == "-l").unwrap();
        assert_eq!(a[at + 1], "other user");
    }

    #[test]
    fn what_ssh_says_tells_what_is_wrong() {
        for (said, why) in [
            (
                "ssh: connect to host 100.64.0.7 port 22: Connection timed out",
                Why::Away,
            ),
            (
                "ssh: connect to host 100.64.0.7 port 22: Connection refused",
                Why::Closed,
            ),
            (
                "ssh: connect to host 100.64.0.7 port 22: Permission denied",
                Why::Away,
            ),
            (
                "me@100.64.0.7: Permission denied (publickey,password).",
                Why::Login,
            ),
            ("Host key verification failed.", Why::Key),
            (
                "channel 0: open failed: connect failed: No such host is known.\r\nstdio forwarding failed",
                Why::Device,
            ),
            (
                "channel 0: open failed: administratively prohibited: open failed\nstdio forwarding failed",
                Why::Barred,
            ),
            ("Connection timed out during banner exchange", Why::Away),
            ("", Why::Other),
        ] {
            assert_eq!(Why::of(said), why, "{said}");
        }
    }

    #[test]
    fn a_login_is_one_ssh_takes() {
        for ok in ["me", "other user", r"OFFICE\me", "me@example.com", "사용자"] {
            assert!(valid_login(ok), "{ok}");
        }
        let long = "a".repeat(105);
        for bad in [
            "",
            " me",
            "-oProxyCommand=x",
            "a -b",
            "a;b",
            "$(x)",
            "a\"b",
            "100%h",
            "a\nb",
            "a\\",
            &long,
        ] {
            assert!(!valid_login(bad), "{bad:?}");
        }
    }

    #[cfg(windows)]
    fn cmd(line: &str) -> Command {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.raw_arg("/d /c ").raw_arg(line);
        c
    }

    #[cfg(windows)]
    #[test]
    fn bytes_go_through_the_program_both_ways() {
        let Conn::Tcp(mut s) = start(cmd("findstr x")).ok().unwrap().conn else {
            panic!("not a socket");
        };
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(b"one x\r\nnothing\r\nx two\r\n").unwrap();
        s.shutdown(Shutdown::Write).unwrap();
        let mut got = String::new();
        s.read_to_string(&mut got).unwrap();
        assert_eq!(got, "one x\r\nx two\r\n");
    }

    #[cfg(windows)]
    #[test]
    fn a_program_that_ends_ends_the_connection_and_says_why() {
        let mut r = start(cmd("echo me@x: Permission denied (publickey).>&2"))
            .ok()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        let mut one = [0u8; 1];
        while !matches!(r.conn.read(&mut one), Ok(0)) {
            assert!(Instant::now() < until, "never closed");
        }
        let (why, last) = r.failed();
        assert_eq!(why, Why::Login);
        assert_eq!(last.trim(), "me@x: Permission denied (publickey).");
    }

    #[test]
    fn no_program_is_said_so() {
        let r = start(Command::new("chatq-no-such-program-0"));
        assert_eq!(r.err(), Some(Why::Program));
    }
}
