//! [spawn_piped] and [kill_tree].

use super::*;
use chatq_core::time::Flavour;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(20);

fn root(name: &str) -> PathBuf {
    let r = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/chatqd-piped")
        .join(name);
    let _ = fs::remove_dir_all(&r);
    fs::create_dir_all(&r).unwrap();
    r
}

fn text(mut r: impl Read) -> String {
    let mut s = String::new();
    r.read_to_string(&mut s).unwrap();
    s
}

fn start(exe: &str, args: &[&str], dir: &Path, env: Option<&[String]>) -> Piped {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    spawn_piped(exe, &args, dir.to_str().unwrap(), env, Flavour::Core).unwrap()
}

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

#[cfg(unix)]
mod unix {
    use super::*;
    use std::time::Instant;

    #[test]
    fn fake_cli_is_given_the_arguments_as_they_are() {
        let r = root("fake-args");
        let rec = r.join("rec");
        let env = own_env(&[("FAKE_RECORD", rec.as_path())]);
        let args: Vec<String> = ["a b", "", "c\"d"].map(String::from).to_vec();
        let exe = crate::fakecli::exe().to_str().unwrap();
        let mut p =
            spawn_piped(exe, &args, r.to_str().unwrap(), Some(&env), Flavour::Core).unwrap();
        drop(p.stdin);
        assert_eq!(text(p.stdout), "");
        assert_eq!(p.child.wait(WAIT), Some(0));
        let seen = fs::read(rec.join("cmdline.bin")).unwrap();
        let seen: Vec<&[u8]> = seen.split(|&b| b == 0).collect();
        // argv[0] and the three, each ended by a NUL: the split's last is empty
        assert_eq!(
            seen[1..],
            [&b"a b"[..], b"", b"c\"d", b""],
            "argv was {seen:?}"
        );
    }

    #[test]
    fn it_writes_stdin_reads_stdout_and_stderr_and_gives_the_exit_code() {
        let mut p = start(
            "/bin/sh",
            &["-c", "cat; echo oops >&2; exit 3"],
            Path::new("/"),
            None,
        );
        p.stdin.write_all(b"hello\nworld\n").unwrap();
        drop(p.stdin);
        assert_eq!(text(p.stdout), "hello\nworld\n");
        assert_eq!(text(p.stderr), "oops\n");
        assert_eq!(p.child.wait(WAIT), Some(3));
    }

    #[test]
    fn the_child_gets_the_block_it_is_given_and_nothing_else() {
        let env = ["A=1".to_string(), "Z=2".into()];
        let mut p = start(
            "/bin/sh",
            &["-c", "echo \"$A$Z[$HOME]\""],
            Path::new("/"),
            Some(&env),
        );
        drop(p.stdin);
        assert_eq!(text(p.stdout), "12[]\n");
        assert_eq!(p.child.wait(WAIT), Some(0));
    }

    #[test]
    fn kill_tree_ends_the_child_and_what_it_started() {
        let r = root("tree");
        let mark = r.join("grandchild.pid");
        let script = format!("sleep 30 & echo $! > '{}'; wait", mark.display());
        let mut p = start("/bin/sh", &["-c", script.as_str()], &r, None);
        let until = Instant::now() + WAIT;
        while fs::read_to_string(&mark).map_or(true, |s| s.trim().is_empty()) {
            assert!(Instant::now() < until, "the grandchild never started");
            std::thread::sleep(Duration::from_millis(50));
        }
        let grandchild: u32 = fs::read_to_string(&mark).unwrap().trim().parse().unwrap();
        kill_tree(p.child.pid());
        assert_eq!(p.child.wait(WAIT), Some(128 + 9));
        let until = Instant::now() + WAIT;
        while alive(grandchild) {
            assert!(Instant::now() < until, "the grandchild outlived the kill");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn kill_tree_ends_a_grandchild_whose_parent_has_exited() {
        let r = root("orphan");
        let mark = r.join("grandchild.pid");
        // the inner shell leaves the sleep behind and ends
        let inner = r.join("inner.pid");
        let script = format!(
            "/bin/sh -c \"echo \\$\\$ > '{}'; sleep 30 & echo \\$! > '{}'\"; sleep 30",
            inner.display(),
            mark.display()
        );
        let mut p = start("/bin/sh", &["-c", script.as_str()], &r, None);
        let until = Instant::now() + WAIT;
        while fs::read_to_string(&mark).map_or(true, |s| s.trim().is_empty()) {
            assert!(Instant::now() < until, "the grandchild never started");
            std::thread::sleep(Duration::from_millis(50));
        }
        let grandchild: u32 = fs::read_to_string(&mark).unwrap().trim().parse().unwrap();
        // SAFETY: getpgid only reads.
        let group = unsafe { libc::getpgid(grandchild as libc::pid_t) };
        assert_eq!(group, p.child.pid() as libc::pid_t);
        // gone before the kill: while it lives, the walk of descendants
        // reaches the sleep through it and the group's signal proves nothing
        let inner: u32 = fs::read_to_string(&inner).unwrap().trim().parse().unwrap();
        let until = Instant::now() + WAIT;
        while alive(inner) {
            assert!(Instant::now() < until, "the inner shell never ended");
            std::thread::sleep(Duration::from_millis(50));
        }
        kill_tree(p.child.pid());
        assert_eq!(p.child.wait(WAIT), Some(128 + 9));
        let until = Instant::now() + WAIT;
        while alive(grandchild) {
            assert!(Instant::now() < until, "the grandchild outlived the kill");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_launched_watcher_has_a_session_of_its_own() {
        let r = root("session");
        let dir = r.to_str().unwrap();
        let args = ["5".to_string()];
        let pid = launch("/bin/sleep", &args, dir, dir, false, &mut |_| {}).unwrap() as libc::pid_t;
        // SAFETY: getsid only reads, and the signal goes to the sleep this
        // test started.
        let session = unsafe { libc::getsid(pid) };
        unsafe { libc::kill(pid, libc::SIGKILL) };
        assert_eq!(session, pid);
    }

    #[test]
    fn a_missing_exe_is_an_error() {
        let r = root("missing");
        let exe = r.join("no-such-exe");
        assert!(spawn_piped(exe.to_str().unwrap(), &[], "/", None, Flavour::Core).is_err());
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::process::Command;
    use std::sync::Mutex;
    use std::time::Instant;
    use windows::Win32::Foundation::{
        HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation,
    };

    /// The tests that start a process with std's `Command` (which inherits
    /// every inheritable handle) or hold an inheritable handle: one at a
    /// time, so none takes another's.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    fn comspec() -> String {
        std::env::var("ComSpec").unwrap()
    }

    #[test]
    fn it_writes_stdin_reads_stdout_and_stderr_and_gives_the_exit_code() {
        let r = root("pipes");
        let bat = r.join("t.cmd");
        fs::write(&bat, "@findstr \"^\"\r\n@echo oops 1>&2\r\n@exit /b 3\r\n").unwrap();
        let mut p = start(bat.to_str().unwrap(), &[], &r, None);
        p.stdin.write_all(b"hello\r\nworld\r\n").unwrap();
        drop(p.stdin);
        assert_eq!(text(p.stdout), "hello\r\nworld\r\n");
        assert_eq!(text(p.stderr).trim(), "oops");
        assert_eq!(p.child.wait(WAIT), Some(3));
    }

    #[test]
    fn a_flood_on_stderr_does_not_stop_the_reads() {
        // more than a pipe holds, read beside stdout
        let r = root("flood");
        let bat = r.join("t.cmd");
        fs::write(
            &bat,
            "@for /l %%i in (1,1,3000) do @echo 0123456789012345678901234567890123456789 1>&2\r\n@echo done\r\n",
        )
        .unwrap();
        let p = start(bat.to_str().unwrap(), &[], &r, None);
        drop(p.stdin);
        let err = std::thread::spawn(move || text(p.stderr));
        let mut child = p.child;
        assert_eq!(text(p.stdout).trim(), "done");
        assert!(err.join().unwrap().len() > 100_000);
        assert_eq!(child.wait(WAIT), Some(0));
    }

    #[test]
    fn a_cmd_child_sees_an_empty_argument_as_two_quotes() {
        let r = root("empty-arg");
        let bat = r.join("t.cmd");
        fs::write(&bat, "@echo [%1][%2]\r\n").unwrap();
        let mut p = start(bat.to_str().unwrap(), &["", "x"], &r, None);
        drop(p.stdin);
        assert_eq!(text(p.stdout).trim(), "[\"\"][x]");
        assert_eq!(p.child.wait(WAIT), Some(0));
    }

    #[test]
    fn a_cmd_argument_it_cannot_carry_is_refused_before_a_process_starts() {
        let r = root("refused");
        let bat = r.join("t.cmd");
        fs::write(&bat, "@echo hi\r\n").unwrap();
        let args = ["100%path%".to_string()];
        let exe = bat.to_str().unwrap();
        let e = spawn_piped(exe, &args, r.to_str().unwrap(), None, Flavour::Core)
            .err()
            .unwrap();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_missing_exe_is_an_error() {
        let r = root("missing");
        let exe = r.join("no-such.exe");
        let exe = exe.to_str().unwrap();
        assert!(spawn_piped(exe, &[], r.to_str().unwrap(), None, Flavour::Core).is_err());
    }

    #[test]
    fn the_child_gets_the_block_it_is_given_and_nothing_else() {
        let r = root("env");
        let env = ["A=1".to_string(), "Z=2".into()];
        let mut p = start(
            &comspec(),
            &["/d", "/c", "echo %A%%Z%[%PATH%]"],
            &r,
            Some(&env),
        );
        drop(p.stdin);
        assert_eq!(text(p.stdout).trim(), "12[%PATH%]");
        assert_eq!(p.child.wait(WAIT), Some(0));
        // an empty block is two NULs, and starts a process all the same
        let mut p = start(&comspec(), &["/d", "/c", "echo [%A%]"], &r, Some(&[]));
        drop(p.stdin);
        assert_eq!(text(p.stdout).trim(), "[%A%]");
        assert_eq!(p.child.wait(WAIT), Some(0));
    }

    #[test]
    fn the_command_line_is_the_one_powershell_starts_a_process_with() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let r = root("cmdline");
        let args = ["/d", "/c", "echo", "%CMDCMDLINE%", "", "a b", "c\"d", "e\\"];
        let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let line = chatq_core::argline::arg_line_for(&owned, &comspec(), Flavour::Core).unwrap();
        let script = "$i = New-Object Diagnostics.ProcessStartInfo; \
            $i.FileName = $env:ComSpec; $i.Arguments = $env:CHATQ_TEST_LINE; \
            $i.UseShellExecute = $false; $i.CreateNoWindow = $true; \
            $i.RedirectStandardOutput = $true; \
            $p = [Diagnostics.Process]::Start($i); \
            $p.StandardOutput.ReadToEnd(); $p.WaitForExit()";
        let Ok(ps) = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("CHATQ_TEST_LINE", &line)
            .output()
        else {
            eprintln!("no powershell: the line is not compared");
            return;
        };
        assert!(
            ps.status.success(),
            "{}",
            String::from_utf8_lossy(&ps.stderr)
        );
        let theirs = String::from_utf8_lossy(&ps.stdout).trim().to_string();
        let mut p = start(&comspec(), &args, &r, None);
        drop(p.stdin);
        let ours = text(p.stdout).trim().to_string();
        assert_eq!(p.child.wait(WAIT), Some(0));
        assert!(ours.contains(r#" "" "a b" "c\"d" e\"#), "{ours}");
        assert_eq!(ours, theirs);
    }

    #[test]
    fn kill_tree_ends_a_grandchild() {
        // the child starts a cmd of its own, which adds a line to tick.txt
        // about once a second for 30 s
        let dir = std::path::absolute(root("tree")).unwrap();
        let tick = dir.join("tick.txt");
        let (inner, tree) = (dir.join("inner.cmd"), dir.join("tree.cmd"));
        fs::write(
            &inner,
            format!(
                "@for /l %%i in (1,1,30) do @(echo x>>\"{}\"& ping -n 2 127.0.0.1 >nul)\r\n",
                tick.display()
            ),
        )
        .unwrap();
        fs::write(
            &tree,
            format!(
                "@start /b \"\" cmd /d /c \"{}\"\r\n@ping -n 30 127.0.0.1 >nul\r\n",
                inner.display()
            ),
        )
        .unwrap();
        let mut p = start(tree.to_str().unwrap(), &[], &dir, None);
        let lines = || fs::read_to_string(&tick).map_or(0, |t| t.lines().count());
        let ticks = (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            lines() >= 2
        });
        assert!(ticks, "the grandchild never ticked");
        kill_tree(p.child.pid());
        assert!(p.child.wait(WAIT).is_some(), "the child outlived the kill");
        // the grandchild gone with it: no tick after the kill
        std::thread::sleep(Duration::from_millis(500));
        let at = lines();
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(lines(), at, "the grandchild outlived the kill");
    }

    /// A file held with a handle that is inheritable, and a share mode that
    /// lets no one delete it: it can be deleted only once every holder is
    /// gone, a child that inherited the handle included.
    fn held(path: &Path) -> fs::File {
        let f = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(1) // FILE_SHARE_READ
            .open(path)
            .unwrap();
        // SAFETY: the handle is the file's own, live until f drops.
        unsafe {
            SetHandleInformation(
                HANDLE(f.as_raw_handle()),
                HANDLE_FLAG_INHERIT.0,
                HANDLE_FLAGS(HANDLE_FLAG_INHERIT.0),
            )
        }
        .unwrap();
        f
    }

    #[test]
    fn no_other_inheritable_handle_reaches_the_child() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let r = root("inherit");
        let file = r.join("held.txt");
        let sleeper = ["/d", "/c", "ping -n 4 127.0.0.1 >nul"];
        // the control: std's Command inherits it, so the file stays held
        // after this process lets go, and the test can tell
        let f = held(&file);
        let mut control = Command::new(comspec()).args(sleeper).spawn().unwrap();
        drop(f);
        let control_removed = fs::remove_file(&file);
        control.kill().unwrap();
        control.wait().unwrap();
        assert!(
            control_removed.is_err(),
            "the control did not hold the file"
        );
        fs::remove_file(&file).unwrap();
        // spawn_piped's child holds nothing of it
        let f = held(&file);
        let mut p = start(&comspec(), &sleeper, &r, None);
        drop(f);
        let removed = fs::remove_file(&file);
        kill_tree(p.child.pid());
        p.child.wait(WAIT);
        removed.expect("the child inherited the handle");
    }

    /// `GetCommandLineW` as fake-cli recorded it, as text.
    fn recorded_line(rec: &Path) -> String {
        let seen = fs::read(rec.join("cmdline.bin")).unwrap();
        words(&seen)
    }

    fn words(bytes: &[u8]) -> String {
        let w: Vec<u16> = bytes
            .chunks(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        String::from_utf16(&w).unwrap()
    }

    /// fake-cli started with `FAKE_RECORD` and no script (it ends when its
    /// stdin does), run to its end: the folder it recorded into.
    fn run_fake(r: &Path, start: impl FnOnce(&[String]) -> Piped) -> PathBuf {
        let rec = r.join("rec");
        let env = own_env(&[("FAKE_RECORD", rec.as_path())]);
        let mut p = start(&env);
        drop(p.stdin);
        assert_eq!(text(p.stdout), "");
        assert_eq!(p.child.wait(WAIT), Some(0));
        rec
    }

    fn fake() -> &'static str {
        crate::fakecli::exe().to_str().unwrap()
    }

    #[test]
    fn spawn_piped_line_hands_the_child_the_line_as_it_is() {
        let r = root("line");
        // two spaces, a tab, a quoted run, an empty argument, a backslash
        // before the end, a quote inside quotes, and what is not ASCII
        let line = format!(
            "\"{}\" a  b\t\"c d\" \"\" e\\\\ \u{e9}\u{20ac}\u{1F600} \"x\\\"y\"",
            fake()
        );
        let rec = run_fake(&r, |env| {
            spawn_piped_line(&line, r.to_str().unwrap(), Some(env), None).unwrap()
        });
        assert_eq!(recorded_line(&rec), line);
    }

    #[test]
    fn spawn_piped_is_spawn_piped_line_over_its_own_line() {
        let r = root("own-line");
        let args: Vec<String> = ["a b", "", "c\"d", "e\\", "f g\\"]
            .map(String::from)
            .to_vec();
        let line = format!(
            "\"{}\" {}",
            fake(),
            chatq_core::argline::arg_line_for(&args, fake(), Flavour::Core).unwrap()
        );
        let rec = run_fake(&r, |env| {
            spawn_piped(fake(), &args, r.to_str().unwrap(), Some(env), Flavour::Core).unwrap()
        });
        assert_eq!(recorded_line(&rec), line);
        // and no arguments: the exe alone, with no space after it
        let rec = run_fake(&root("own-line-none"), |env| {
            spawn_piped(fake(), &[], r.to_str().unwrap(), Some(env), Flavour::Core).unwrap()
        });
        assert_eq!(recorded_line(&rec), format!("\"{}\"", fake()));
    }

    #[test]
    fn a_line_with_a_nul_is_refused_before_a_process_starts() {
        let r = root("nul-line");
        let line = format!("\"{}\" a\0b", fake());
        let e = spawn_piped_line(&line, r.to_str().unwrap(), None, None)
            .err()
            .unwrap();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput);
    }

    #[test]
    fn fake_cli_records_the_block_it_is_given_entry_by_entry() {
        let r = root("block");
        let rec = r.join("rec");
        let block = [
            "Z=1".to_string(),
            "A=\u{e9}x".into(),
            "FAKE_RECORD=".to_string() + rec.to_str().unwrap(),
            "SystemRoot=".to_string() + &std::env::var("SystemRoot").unwrap(),
        ];
        let line = format!("\"{}\"", fake());
        let mut p = spawn_piped_line(&line, r.to_str().unwrap(), Some(&block), None).unwrap();
        drop(p.stdin);
        assert_eq!(text(p.stdout), "");
        assert_eq!(p.child.wait(WAIT), Some(0));
        let seen = words(&fs::read(rec.join("env.bin")).unwrap());
        // the system may add entries of its own, `=C:` and the like
        let seen: Vec<&str> = seen
            .split('\0')
            .filter(|e| !e.is_empty() && !e.starts_with('='))
            .collect();
        assert_eq!(seen, block);
    }

    #[test]
    fn a_cmd_wrapper_hands_fake_cli_the_line_cmd_builds() {
        let r = root("wrapper");
        let wrapper = r.join("fake-cli.cmd");
        fs::write(&wrapper, format!("@\"{}\" %*\r\n", fake())).unwrap();
        let args: Vec<String> = ["a b", "", "x&y", "e\\", "-p"].map(String::from).to_vec();
        let wrapper = wrapper.to_str().unwrap();
        let rec = run_fake(&r, |env| {
            spawn_piped(
                wrapper,
                &args,
                r.to_str().unwrap(),
                Some(env),
                Flavour::Core,
            )
            .unwrap()
        });
        // cmd.exe's %* is the arguments' text as the line gave it, and keeps
        // the space that followed the wrapper's name: with the batch's own
        // space after the quoted exe, two
        let line = chatq_core::argline::arg_line_for(&args, wrapper, Flavour::Core).unwrap();
        assert_eq!(recorded_line(&rec), format!("\"{}\"  {line}", fake()));
    }

    #[test]
    fn kill_tree_ends_a_grandchild_fake_cli_started() {
        let r = root("fake-tree");
        fs::write(r.join("script.txt"), "grandchild pid.txt\nhang\n").unwrap();
        let script = r.join("script.txt");
        let env = own_env(&[("FAKE_SCRIPT", script.as_path())]);
        let line = format!("\"{}\"", fake());
        let mut p = spawn_piped_line(&line, r.to_str().unwrap(), Some(&env), None).unwrap();
        let grandchild = pid_in(&r.join("pid.txt"));
        assert!(alive(grandchild));
        kill_tree(p.child.pid());
        assert!(p.child.wait(WAIT).is_some(), "the child outlived the kill");
        until_gone(grandchild);
    }

    /// The pid a started process writes, once it is there.
    fn pid_in(file: &Path) -> u32 {
        let until = Instant::now() + WAIT;
        loop {
            if let Ok(t) = fs::read_to_string(file)
                && let Ok(pid) = t.trim().parse()
            {
                return pid;
            }
            assert!(Instant::now() < until, "the pid was never written");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn until_gone(grandchild: u32) {
        let until = Instant::now() + WAIT;
        while alive(grandchild) {
            assert!(Instant::now() < until, "the grandchild outlived it");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// fake-cli in `tie`'s job, hanging, and the pid of what it started.
    fn tied(name: &str, tie: &Tie) -> (Piped, u32) {
        let r = root(name);
        let script = r.join("script.txt");
        fs::write(&script, "grandchild pid.txt\nhang\n").unwrap();
        let env = own_env(&[("FAKE_SCRIPT", script.as_path())]);
        let line = format!("\"{}\"", fake());
        let p = spawn_piped_line(&line, r.to_str().unwrap(), Some(&env), Some(tie)).unwrap();
        let grandchild = pid_in(&r.join("pid.txt"));
        assert!(alive(grandchild));
        (p, grandchild)
    }

    /// The handle closed is all the system does for a killed chatqd.
    #[test]
    fn a_tied_child_and_what_it_started_end_with_the_tie() {
        let tie = Tie::new().unwrap();
        let (mut p, grandchild) = tied("tie", &tie);
        assert_eq!(p.child.wait(Duration::from_millis(300)), None);
        drop(tie);
        assert!(p.child.wait(WAIT).is_some(), "the child outlived the tie");
        until_gone(grandchild);
    }

    #[test]
    fn a_tie_let_go_ends_nothing() {
        let tie = Tie::new().unwrap();
        let (mut p, grandchild) = tied("tie-let-go", &tie);
        tie.let_go().unwrap();
        let ended = p.child.wait(Duration::from_secs(1));
        let there = alive(grandchild);
        kill_tree(p.child.pid());
        assert_eq!(ended, None);
        assert!(there, "the grandchild ended with a tie let go");
    }

    const LEAVER: &str = "CHATQ_TEST_LEAVER";

    /// No check of its own: this test binary as the child of
    /// [what_leaves_the_job_outlives_the_tie]. It launches a ping out of its
    /// job, writes the ping's pid and stays.
    #[test]
    fn leaver() {
        let Some(file) = std::env::var_os(LEAVER) else {
            return;
        };
        let args = ["/d", "/c", "ping -n 60 127.0.0.1 >nul"].map(String::from);
        let dir = Path::new(&file).parent().unwrap().to_str().unwrap();
        let pid = launch(&comspec(), &args, dir, dir, true, &mut |_| {}).unwrap();
        fs::write(&file, pid.to_string()).unwrap();
        std::thread::sleep(Duration::from_secs(60));
    }

    /// As the supervisor of a `chatqd run start` made in a run does.
    #[test]
    fn what_leaves_the_job_outlives_the_tie() {
        let r = std::path::absolute(root("tie-leaver")).unwrap();
        let file = r.join("pid.txt");
        let env = own_env(&[(LEAVER, file.as_path())]);
        let me = std::env::current_exe().unwrap();
        let line = format!("\"{}\" --exact sys::piped_tests::win::leaver", me.display());
        let tie = Tie::new().unwrap();
        let mut p = spawn_piped_line(&line, r.to_str().unwrap(), Some(&env), Some(&tie)).unwrap();
        let left = pid_in(&file);
        drop(tie);
        let ended = p.child.wait(WAIT).is_some();
        let there = alive(left);
        kill_tree(left);
        assert!(ended, "the child outlived the tie");
        assert!(there, "what left the job ended with it");
    }
}
