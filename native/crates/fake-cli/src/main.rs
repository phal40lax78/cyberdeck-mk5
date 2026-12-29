//! fake-cli: what chatqd's process tests start in place of `claude`, `codex`
//! or `agy` (native/SPEC.md 6.3). Test-only: a
//! workspace member (`cargo test --workspace` builds it) but not a default
//! one, `publish = false`, never staged or shipped.
//!
//! Its arguments mean nothing: what a test wants of it goes by environment,
//! as tests/fake-agent.ps1's does, because the arguments are what the test
//! measures.
//!
//! - `FAKE_RECORD`: a folder (made if need be) that gets, as the child saw
//!   them and before anything else happens,
//!   - `cmdline.bin`: Windows' `GetCommandLineW`, as UTF-16LE with no
//!     terminator; on Unix the arguments, each ended by a NUL;
//!   - `env.bin`: the environment block as it came, entry by entry, each
//!     ended by a NUL, the block by an empty entry (UTF-16LE on Windows,
//!     bytes on Unix);
//!   - `cwd.txt`: the working directory;
//!   - `stdin.bin`: stdin, every byte as it is read, to its end of file.
//!
//!   stdin is read on a thread of its own, so a writer of more than a pipe
//!   holds is never stopped by the script's output.
//! - `FAKE_SCRIPT`: a file of ops, one per line (blank lines and `#` lines
//!   are skipped), run in order after the whole file has parsed. Paths are
//!   relative to the script's folder. No script is `wait-stdin`.
//!   - `wait-stdin`: until stdin ends
//!   - `sleep <ms>`
//!   - `out <file>`, `err <file>`: the file's bytes, flushed
//!   - `out-text <text>`, `err-text <text>`: the text after the one space
//!     that follows the op, with `\n` `\r` `\t` `\\` and `\xNN` unescaped,
//!     flushed
//!   - `out-line <n>`: `n` bytes of `x` and a line feed
//!   - `out-flood <total> <line>`, `err-flood <total>`: `total` bytes in
//!     lines of `line` bytes (1023 for stderr), 64 KiB at a write
//!   - `wait-line <file> <n> [ms]`: until the file holds `n` line feeds
//!     (60 s by default, then exit 75): a script that writes a line only
//!     once the test has seen the one before
//!   - `grandchild <pidfile>`: starts a copy of this program that sleeps
//!     two minutes, and writes its pid to the file. It inherits what a
//!     child of the real CLI would (std's rules: on Windows the pipe ends
//!     too), so the reader sees no end of file while it lives
//!   - `write-arg <flag> <file>`: the file's bytes to the path given after
//!     `<flag>` in this program's arguments, as a verb writes its `--out`
//!   - `hang`: until killed
//!   - `exit <code>`: ends the script with the code
//!
//! - With no `FAKE_SCRIPT`, a file `fake-script` beside the program is the
//!   script, and each start appends its arguments, tab separated, as one line
//!   of `fake-calls.txt` there: for a test that runs a copy of this program in
//!   another's place, where one variable would reach every test at once.
//!
//!   The end of the script is exit 0. A bad script is exit 70 before any
//!   output, a failed write exit 74.

#![deny(unsafe_op_in_unsafe_fn)]

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const CHUNK: usize = 64 * 1024;
const BAD_SCRIPT: u8 = 70;
const IO_ERR: u8 = 74;
const TIMED_OUT: u8 = 75;
/// how long a `wait-line` waits when its line says nothing
const WAIT_LINE_MS: u64 = 60_000;
/// how long a grandchild sleeps if no one kills it
const GRANDCHILD_SECS: u64 = 120;

struct Fail {
    code: u8,
    why: String,
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Fail {
        Fail {
            code: IO_ERR,
            why: e.to_string(),
        }
    }
}

fn bad(n: usize, why: &str) -> Fail {
    Fail {
        code: BAD_SCRIPT,
        why: format!("script line {n}: {why}"),
    }
}

#[derive(Clone, Copy)]
enum Sink {
    Out,
    Err,
}

enum Op {
    WaitStdin,
    Sleep(u64),
    File(Sink, PathBuf),
    Text(Sink, Vec<u8>),
    OutLine(u64),
    Flood {
        sink: Sink,
        total: u64,
        line: u64,
    },
    WaitLine {
        file: PathBuf,
        lines: usize,
        ms: u64,
    },
    Grandchild(PathBuf),
    WriteArg {
        flag: String,
        file: PathBuf,
    },
    Hang,
    Exit(u8),
}

fn main() -> ExitCode {
    if std::env::var_os("FAKE_ROLE").is_some_and(|r| r == "sleep") {
        thread::sleep(Duration::from_secs(GRANDCHILD_SECS));
        return ExitCode::SUCCESS;
    }
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(f) => {
            let _ = writeln!(io::stderr(), "fake-cli: {}", f.why);
            ExitCode::from(f.code)
        }
    }
}

fn run() -> Result<u8, Fail> {
    let script = match std::env::var_os("FAKE_SCRIPT") {
        Some(p) => Some(PathBuf::from(p)),
        None => beside()?,
    };
    let ops = match script {
        Some(p) => {
            let text = fs::read_to_string(&p).map_err(|e| Fail {
                code: BAD_SCRIPT,
                why: format!("{}: {e}", p.display()),
            })?;
            parse(&text, p.parent().unwrap_or(Path::new("")))?
        }
        None => vec![Op::WaitStdin],
    };
    let record = match std::env::var_os("FAKE_RECORD") {
        Some(d) => Some(record(Path::new(&d))?),
        None => None,
    };
    let done = Arc::new((Mutex::new(false), Condvar::new()));
    let ended = Arc::clone(&done);
    thread::spawn(move || {
        read_stdin(record);
        *ended.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        ended.1.notify_all();
    });
    play(&ops, &done)
}

/// `fake-script` beside this program, this start's arguments noted by it.
fn beside() -> io::Result<Option<PathBuf>> {
    let script = std::env::current_exe()?.with_file_name("fake-script");
    if !script.is_file() {
        return Ok(None);
    }
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let mut calls = File::options()
        .create(true)
        .append(true)
        .open(script.with_file_name("fake-calls.txt"))?;
    writeln!(calls, "{}", args.join("\t"))?;
    Ok(Some(script))
}

fn parse(text: &str, dir: &Path) -> Result<Vec<Op>, Fail> {
    let mut ops = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (op, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words: Vec<&str> = rest.split_whitespace().collect();
        let num = |at: usize| -> Result<u64, Fail> {
            words
                .get(at)
                .and_then(|w| w.parse().ok())
                .ok_or_else(|| bad(n, &format!("{op} wants a number at word {}", at + 1)))
        };
        let path = |at: usize| -> Result<PathBuf, Fail> {
            words
                .get(at)
                .map(|w| dir.join(w))
                .ok_or_else(|| bad(n, &format!("{op} wants a path at word {}", at + 1)))
        };
        ops.push(match op {
            "wait-stdin" => Op::WaitStdin,
            "sleep" => Op::Sleep(num(0)?),
            "out" => Op::File(Sink::Out, path(0)?),
            "err" => Op::File(Sink::Err, path(0)?),
            "out-text" => Op::Text(Sink::Out, unescape(rest).map_err(|w| bad(n, &w))?),
            "err-text" => Op::Text(Sink::Err, unescape(rest).map_err(|w| bad(n, &w))?),
            "out-line" => Op::OutLine(num(0)?),
            "out-flood" => Op::Flood {
                sink: Sink::Out,
                total: num(0)?,
                line: num(1)?.max(1),
            },
            "err-flood" => Op::Flood {
                sink: Sink::Err,
                total: num(0)?,
                line: 1023,
            },
            "wait-line" => Op::WaitLine {
                file: path(0)?,
                lines: num(1)? as usize,
                ms: if words.len() > 2 {
                    num(2)?
                } else {
                    WAIT_LINE_MS
                },
            },
            "grandchild" => Op::Grandchild(path(0)?),
            "write-arg" => Op::WriteArg {
                flag: words.first().copied().unwrap_or_default().to_string(),
                file: path(1)?,
            },
            "hang" => Op::Hang,
            "exit" => Op::Exit(u8::try_from(num(0)?).map_err(|_| bad(n, "exit wants 0 to 255"))?),
            other => return Err(bad(n, &format!("no op {other}"))),
        });
    }
    Ok(ops)
}

/// `\n` `\r` `\t` `\\` `\xNN`; anything else after a backslash is refused.
fn unescape(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            let mut b = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut b).as_bytes());
            continue;
        }
        match chars.next() {
            Some('n') => out.push(b'\n'),
            Some('r') => out.push(b'\r'),
            Some('t') => out.push(b'\t'),
            Some('\\') => out.push(b'\\'),
            Some('x') => {
                let hex: String = chars.by_ref().take(2).collect();
                out.push(u8::from_str_radix(&hex, 16).map_err(|_| format!("\\x{hex}"))?);
            }
            other => return Err(format!("\\{}", other.map(String::from).unwrap_or_default())),
        }
    }
    Ok(out)
}

fn put(sink: Sink, bytes: &[u8]) -> io::Result<()> {
    match sink {
        Sink::Out => {
            let mut o = io::stdout().lock();
            o.write_all(bytes)?;
            o.flush()
        }
        Sink::Err => {
            let mut e = io::stderr().lock();
            e.write_all(bytes)?;
            e.flush()
        }
    }
}

/// `total` bytes of `line`-byte lines, 64 KiB at a write.
fn flood(sink: Sink, total: u64, line: u64) -> io::Result<()> {
    let mut buf = vec![b'x'; CHUNK];
    let mut at = 0u64;
    while at < total {
        let n = (total - at).min(CHUNK as u64) as usize;
        for (i, b) in buf[..n].iter_mut().enumerate() {
            *b = if (at + i as u64) % line == line - 1 {
                b'\n'
            } else {
                b'x'
            };
        }
        put(sink, &buf[..n])?;
        at += n as u64;
    }
    Ok(())
}

fn play(ops: &[Op], stdin_done: &(Mutex<bool>, Condvar)) -> Result<u8, Fail> {
    for op in ops {
        match op {
            Op::WaitStdin => {
                let mut ended = stdin_done.0.lock().unwrap_or_else(|e| e.into_inner());
                while !*ended {
                    ended = stdin_done.1.wait(ended).unwrap_or_else(|e| e.into_inner());
                }
            }
            Op::Sleep(ms) => thread::sleep(Duration::from_millis(*ms)),
            Op::File(sink, p) => put(*sink, &fs::read(p)?)?,
            Op::Text(sink, bytes) => put(*sink, bytes)?,
            Op::OutLine(n) => flood(Sink::Out, n + 1, n + 1)?,
            Op::Flood { sink, total, line } => flood(*sink, *total, *line)?,
            Op::WaitLine { file, lines, ms } => {
                let until = Instant::now() + Duration::from_millis(*ms);
                loop {
                    let have =
                        fs::read(file).map_or(0, |b| b.iter().filter(|&&c| c == b'\n').count());
                    if have >= *lines {
                        break;
                    }
                    if Instant::now() >= until {
                        return Err(Fail {
                            code: TIMED_OUT,
                            why: format!("{} never held {lines} lines", file.display()),
                        });
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
            Op::Grandchild(pidfile) => {
                let child = Command::new(std::env::current_exe()?)
                    .env("FAKE_ROLE", "sleep")
                    .env_remove("FAKE_RECORD")
                    .env_remove("FAKE_SCRIPT")
                    .spawn()?;
                fs::write(pidfile, child.id().to_string())?;
            }
            Op::WriteArg { flag, file } => {
                let mut args = std::env::args_os().skip_while(|a| *a != flag.as_str());
                if let Some(to) = args.nth(1) {
                    fs::write(to, fs::read(file)?)?;
                }
            }
            Op::Hang => loop {
                thread::sleep(Duration::from_secs(3600));
            },
            Op::Exit(code) => return Ok(*code),
        }
    }
    Ok(0)
}

/// Writes the three records that need no reading, and opens `stdin.bin`.
fn record(dir: &Path) -> io::Result<File> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("cmdline.bin"), command_line())?;
    fs::write(dir.join("env.bin"), env_block())?;
    let cwd = std::env::current_dir()?;
    fs::write(dir.join("cwd.txt"), cwd.to_string_lossy().as_bytes())?;
    File::create(dir.join("stdin.bin"))
}

/// stdin to its end, into `record` as it comes.
fn read_stdin(mut record: Option<File>) {
    let mut buf = vec![0u8; CHUNK];
    let mut stdin = io::stdin().lock();
    loop {
        match stdin.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if let Some(f) = record.as_mut() {
                    let _ = f.write_all(&buf[..n]);
                }
            }
        }
    }
}

#[cfg(windows)]
fn command_line() -> Vec<u8> {
    use windows::Win32::System::Environment::GetCommandLineW;
    // SAFETY: the process's own command line, NUL-terminated and live for
    // the process's life.
    let line = unsafe { GetCommandLineW() };
    // SAFETY: as above; the slice ends before the NUL.
    let line = unsafe { line.as_wide() };
    line.iter().flat_map(|w| w.to_le_bytes()).collect()
}

#[cfg(windows)]
fn env_block() -> Vec<u8> {
    use windows::Win32::System::Environment::{FreeEnvironmentStringsW, GetEnvironmentStringsW};
    use windows::core::PCWSTR;
    // SAFETY: GetEnvironmentStringsW gives a block of NUL-terminated
    // entries ended by an empty one; this reads up to that and no further,
    // copies it, and frees the block once.
    let words = unsafe {
        let base = GetEnvironmentStringsW().0;
        let mut n = 0usize;
        loop {
            let start = n;
            while *base.add(n) != 0 {
                n += 1;
            }
            n += 1;
            if n - 1 == start {
                break;
            }
        }
        let words = std::slice::from_raw_parts(base, n).to_vec();
        let _ = FreeEnvironmentStringsW(PCWSTR(base));
        words
    };
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

#[cfg(unix)]
fn command_line() -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    std::env::args_os()
        .flat_map(|a| a.as_bytes().iter().copied().chain([0]).collect::<Vec<u8>>())
        .collect()
}

#[cfg(unix)]
fn env_block() -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    let mut out: Vec<u8> = std::env::vars_os()
        .flat_map(|(k, v)| {
            let mut e = k.as_bytes().to_vec();
            e.push(b'=');
            e.extend_from_slice(v.as_bytes());
            e.push(0);
            e
        })
        .collect();
    out.push(0);
    out
}
