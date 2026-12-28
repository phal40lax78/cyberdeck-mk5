//! `chatqd run`: runs that outlive the chat that started them. Every rule and
//! every printed line is [chatq_core::runs]'s; this decides nothing and words
//! nothing: it launches the supervisor, supervises the command (`held`),
//! sleeps between two looks of `wait`, and prints what a [Reply] holds, to
//! stdout only (`eprintln!` goes nowhere in a GUI-subsystem exe).
//!
//! One supervisor per run, `chatqd run held`, started by `run start` (or
//! `run go`), which exits within 5 s: the supervisor's parent is dead, so the
//! tree kill of a session that ends cannot reach it by walking children, and
//! it leaves the session's job object when that allows (`breakaway`). It holds
//! `<id>.lock` for its life, writes the record (the only writer after
//! `create`), runs the command through `cmd.exe /d /s /c` with stdout and
//! stderr on the run's log file, which the command writes itself, so the log
//! outlives the supervisor.

use crate::sys::{self, Kind};
use chatq_core::fsx;
use chatq_core::live::procs;
use chatq_core::paths::Paths;
use chatq_core::runs::cli::{self, Cmd, Refusal, Reply};
use chatq_core::runs::{self as core, By, Ending, State, Summary, ops, text};
use chatq_core::time::Zone;
use chrono::Utc;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// How long `run start` waits for `running` before it says the run is still
/// starting.
const START_WAIT: Duration = Duration::from_secs(5);
/// Test seam: `run start`'s wait in milliseconds, 0 for one look.
const START_WAIT_VAR: &str = "CHATQ_RUN_START_WAIT_MS";
/// Between two looks of `wait`.
const WAIT_LOOK: Duration = Duration::from_secs(2);
/// Between two looks of a supervisor at its command.
const HELD_LOOK: Duration = Duration::from_millis(500);
/// How long [held] tries for its lock before it takes it as another's.
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// How long a killed command has to end.
const KILLED_WITHIN: Duration = Duration::from_secs(10);
/// The access-denied code a job object that forbids breakaway answers with.
const ACCESS_DENIED: i32 = 5;

/// `chatqd run ...`: what it printed to stdout, and the code to exit with.
/// Deferred: DEFERRED.md "chatqd prints only into a pipe"
pub fn run(args: &[String]) -> i32 {
    let exe = std::env::current_exe().unwrap_or_default();
    dispatch(
        args,
        &|n| std::env::var(n).ok(),
        &exe,
        &mut io::stdout().lock(),
    )
}

/// [run] with its inputs given: the arguments after `run`, the environment,
/// chatqd's own path, and where the one thing it prints goes.
fn dispatch(
    args: &[String],
    var: &dyn Fn(&str) -> Option<String>,
    exe: &Path,
    out: &mut dyn Write,
) -> i32 {
    let cmd = match cli::parse(args, var) {
        Ok(c) => c,
        Err(r) => return emit(out, &Reply::refused(&r)),
    };
    let root = cli::root_arg(args)
        .or_else(|| cli::root_of_exe(exe).map(|r| r.to_string_lossy().into_owned()));
    let Some(root) = root else {
        return emit(out, &Reply::refused(&Refusal::Usage));
    };
    let p = Paths::new(&root);
    if cmd.needs_version()
        && let Some(r) = cli::check_version(&p, crate::VERSION)
    {
        return emit(out, &Reply::refused(&r));
    }
    if !cfg!(windows) && matches!(cmd, Cmd::Start { .. } | Cmd::Go(_) | Cmd::Held { .. }) {
        return emit(out, &Reply::refused(&Refusal::WindowsOnly));
    }
    let now = Utc::now();
    let exe_text = exe.to_string_lossy().replace('\\', "/");
    let reply = match cmd {
        Cmd::Start { command, name, cwd } => {
            let made = ops::start(
                &p,
                &command,
                name.as_deref(),
                cwd.as_deref(),
                By::Cli,
                now,
                Zone::Local,
            );
            made.map_or_else(|r| r, |rec| launched(&p, rec, exe, &exe_text, var))
        }
        Cmd::List { all, json } => ops::list(&p, all, json, &exe_text, now),
        Cmd::Stop(r) => ops::stop(&p, &r, By::Cli, now),
        Cmd::Wait(r) => wait(&p, &r),
        Cmd::Go(r) => {
            ops::go(&p, &r, now).map_or_else(|r| r, |rec| launched(&p, rec, exe, &exe_text, var))
        }
        Cmd::Refuse(r) => ops::refuse(&p, &r, now),
        Cmd::Complete(w) => ops::complete(&p, &w, now),
        Cmd::Held { id, .. } => return held(&p, &id),
    };
    emit(out, &reply)
}

/// What goes to stdout, and nothing else does.
fn emit(out: &mut dyn Write, reply: &Reply) -> i32 {
    let _ = out.write_all(reply.render().as_bytes());
    let _ = out.flush();
    reply.code
}

/// A run's record is made: starts its supervisor, waits for `running`, and
/// answers. A supervisor that could not start leaves no one else to write the
/// record, so it is written here.
fn launched(
    p: &Paths,
    rec: core::Record,
    exe: &Path,
    exe_text: &str,
    var: &dyn Fn(&str) -> Option<String>,
) -> Reply {
    if let Err(e) = launch_held(p, &rec.id, exe) {
        let mut rec = rec;
        let why = format!("cannot start the supervisor: {e}");
        rec.finish(Ending::NotStarted(why), Utc::now(), &Summary::default());
        let _ = core::write(p, &rec);
        return text::started(&rec, exe_text);
    }
    let within = var(START_WAIT_VAR)
        .and_then(|v| v.parse::<u64>().ok())
        .map_or(START_WAIT, Duration::from_millis);
    let t0 = Instant::now();
    let rec = loop {
        let now = core::read(p, &rec.id);
        match now {
            Some(r) if r.state != State::Starting => break r,
            _ if t0.elapsed() >= within => break now.unwrap_or(rec),
            _ => sleep(Duration::from_millis(50)),
        }
    };
    text::started(&rec, exe_text)
}

/// `chatqd run held --id ID --root R`, started hidden and detached, leaving
/// its caller's job object where that is allowed; where it is not, once more
/// without leaving it (the run then dies with its session, and the record
/// says so).
fn launch_held(p: &Paths, id: &str, exe: &Path) -> io::Result<u32> {
    let args: Vec<String> = ["run", "held", "--id", id, "--root", &p.root]
        .map(String::from)
        .into();
    // never the caller's folder: Windows will not delete or rename one a
    // long-lived process is in
    let home = std::env::var("USERPROFILE")
        .ok()
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| p.root.clone());
    let exe = exe.to_string_lossy();
    let start =
        |breakaway| sys::launch(Kind::Native, &exe, &args, &home, "", breakaway, &mut |_| {});
    match start(true) {
        Err(e) if e.raw_os_error() == Some(ACCESS_DENIED) => start(false),
        r => r,
    }
}

/// `run wait`: nothing until the run is over. The ref is made an id first,
/// since a seq stops naming the run when it ends.
fn wait(p: &Paths, r: &str) -> Reply {
    let id = match ops::resolve(p, r, Utc::now()) {
        Ok(id) => id,
        Err(reply) => return reply,
    };
    loop {
        if let Some(reply) = ops::wait_step(p, &id, Utc::now()) {
            return reply;
        }
        sleep(WAIT_LOOK);
    }
}

/// The supervisor of one run: takes `<id>.lock` and keeps it until the
/// record is final, starts the command suspended, writes `pid` and `pidStart`
/// before it runs a single instruction (so no crash leaves a child nobody
/// tracks), keeps the machine awake while it goes, ends its tree when asked
/// to (`<id>.stop`), and writes the end. Prints nothing; the code is for a
/// test.
fn held(p: &Paths, id: &str) -> i32 {
    if core::read(p, id).is_none() {
        return 1;
    }
    // a probe (fsx::lock_held opens it with no sharing for a moment) must
    // not look like a supervisor, so the lock is tried for a while
    let Some(_lock) = fsx::lock_for(&core::lock_path(p, id), LOCK_WAIT) else {
        return 1; // a supervisor lives already
    };
    let Some(mut rec) = core::read(p, id).filter(|r| r.state == State::Starting) else {
        return 1;
    };
    let log = core::log_path(p, id);
    let env: Vec<(String, String)> = std::env::vars_os()
        .map(|(n, v)| {
            (
                n.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
    let line = core::shell_line(&comspec, &rec.command);
    let block = core::child_block(&env, rec.by);
    let mut child = match sys::spawn_logged(&line, &rec.cwd, &block, &log) {
        Ok(c) => c,
        Err(e) => {
            end(p, rec, Ending::NotStarted(e.to_string()), &log);
            return 1;
        }
    };
    let pid = child.pid();
    rec.pid = Some(pid);
    rec.pid_start = procs::start_of(pid);
    rec.breakaway = Some(!sys::in_job());
    rec.state = State::Running;
    if core::write(p, &rec).is_err() {
        sys::kill_tree(pid);
        return 1;
    }
    if let Err(e) = child.resume() {
        sys::kill_tree(pid);
        end(
            p,
            rec,
            Ending::NotStarted(format!("cannot resume: {e}")),
            &log,
        );
        return 1;
    }
    // a unit struct on Windows, a struct with a field elsewhere
    #[allow(clippy::default_constructed_unit_structs)]
    let mut awake = sys::Awake::default();
    awake.set(true);
    let how = loop {
        if let Some(code) = child.wait(HELD_LOOK) {
            break Ending::Exit(i64::from(code));
        }
        if core::stop_requested(p, id).is_some() {
            sys::kill_tree(pid);
            if child.wait(KILLED_WITHIN).is_some() {
                break Ending::Stopped;
            }
            // it would not end: the stop can be asked for again
            let _ = fs::remove_file(core::stop_path(p, id));
        }
    };
    awake.set(false);
    end(p, rec, how, &log);
    0
}

/// The final record, written while `<id>.lock` is still held.
fn end(p: &Paths, mut rec: core::Record, how: Ending, log: &Path) {
    let summary = core::summarize(log).unwrap_or_default();
    rec.finish(how, Utc::now(), &summary);
    let _ = core::write(p, &rec);
    let _ = fs::remove_file(core::stop_path(p, &rec.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::runs::cli::{EXIT_REFUSED, EXIT_USAGE};
    use std::path::PathBuf;

    fn root(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-runs-unit-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        d.canonicalize().unwrap()
    }

    fn loader(d: &Path, version: &str) {
        let text = format!("# a fake loader\r\n$script:ChatVersion = '{version}'\r\n");
        fs::write(Paths::new(&d.to_string_lossy()).loader(), text).unwrap();
    }

    /// `dispatch` with no environment variable set: its code, and all it
    /// wrote to the one `Write` it was given.
    fn call(args: &[&str], exe: &Path) -> (i32, String) {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let mut out = Vec::new();
        let code = dispatch(&args, &|_| None, exe, &mut out);
        (code, String::from_utf8(out).unwrap())
    }

    #[test]
    fn what_is_printed_goes_only_to_the_write_it_is_given() {
        let mut out = Vec::new();
        let r = Reply::say("a line", 7);
        assert_eq!(emit(&mut out, &r), 7);
        assert_eq!(String::from_utf8(out).unwrap(), "a line\n");
        let mut none = Vec::new();
        assert_eq!(emit(&mut none, &Reply::default()), 0);
        assert!(none.is_empty());
    }

    #[test]
    fn a_loader_of_another_version_refuses_a_user_command_and_not_held() {
        let d = root("version");
        loader(&d, "0.0.1");
        let r = d.to_str().unwrap();
        let exe = Path::new("chatqd.exe");
        let want = format!(
            "runs need chatqd 0.0.1: this one is {}; run native\\stage.ps1\n",
            crate::VERSION
        );
        for args in [
            &["list", "--root", r][..],
            &["stop", "1", "--root", r],
            &["wait", "1", "--root", r],
            &["go", "1", "--root", r],
            &["refuse", "1", "--root", r],
            &["start", "echo", "--root", r],
        ] {
            assert_eq!(call(args, exe), (EXIT_REFUSED, want.clone()), "{args:?}");
        }
        // a live supervisor outlives a script update, and a completion says
        // nothing
        let id = "20261206-101500-a3f1";
        // off Windows a supervisor is refused for the system instead
        let held = if cfg!(windows) {
            ""
        } else {
            "runs are Windows only for now\n"
        };
        assert_eq!(
            call(&["held", "--id", id, "--root", r], exe),
            (1, held.to_string())
        );
        assert_eq!(
            call(&["complete", "x", "--root", r], exe),
            (0, String::new())
        );
        // the right version lists
        loader(&d, crate::VERSION);
        assert_eq!(
            call(&["list", "--root", r], exe),
            (
                0,
                "  no runs
"
                .into()
            )
        );
    }

    #[test]
    fn usage_and_a_missing_root_print_one_line_and_exit_64() {
        let d = root("usage");
        loader(&d, crate::VERSION);
        let r = d.to_str().unwrap();
        let exe = Path::new("chatqd.exe");
        let (code, text) = call(&["nope", "--root", r], exe);
        assert_eq!((code, text), (EXIT_USAGE, format!("{}\n", cli::USAGE)));
        // no --root and no root to find from the exe
        let (code, text) = call(&["list"], exe);
        assert_eq!((code, text), (EXIT_USAGE, format!("{}\n", cli::USAGE)));
    }

    #[test]
    fn a_root_is_found_from_the_exe_when_none_is_given() {
        let d = root("exe-root");
        loader(&d, crate::VERSION);
        let exe = d
            .join("bin")
            .join("current")
            .join(chatq_core::launch::TARGET)
            .join("chatqd.exe");
        assert_eq!(
            call(&["list"], &exe),
            (
                0,
                "  no runs
"
                .into()
            )
        );
    }
}
