//! The chip's open without PowerShell (the default; `CHATQ_OPEN=ps` turns it
//! off): a worker
//! thread runs `chip::show` from the collect crate and tells the overlay's
//! tick what it reached, as [Step]s. The overlay's side of it is
//! app/opening.rs.
//!
//! A chat Claude Code never lists, which no VS Code window takes within
//! about 10 s of the request, is started in a console of the overlay's own
//! (`claude --resume`, Windows only): the open waits for that answer, and
//! says 22 or 23. `CHATQ_CHIP_CONSOLE` replaces the console ([console_seam]).
//! A chat a terminal holds has that terminal shown ([terminal::show]): 28.
//! Another provider's chat in a terminal has that alone, and always native.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use chatq_overlay_collect::chip::{ChipIn, ChipSeams, Console, Step, show, show_new};
use chatq_overlay_collect::resume::{self, Launch, Started};

use crate::{model, open, terminal};

/// Whether the click opens natively: yes unless `CHATQ_OPEN=ps` asks for the
/// PowerShell child (the default, after the Tier 1 run in
/// docs/testing-by-hand.md "The chip's open on real chats"). Read at each click, as
/// `CHATQ_CONSOLE` is at each spawn: a per-session switch with no config.
/// Never under `cargo test`: an App test's click would run the real seams
/// (Toolhelp, `code.cmd`); app/opening.rs's tests hand the App a native
/// open's channel themselves. An open that is a watch tab's (`watch_job`,
/// from model::row_watch_job, "" for any other) is always native, as a new
/// chat's is, because Show-ChatFresh has no Codex chat to find and would
/// answer 30. So is a terminal's (`pids`, model::row_terminal_pids): it has
/// no chat of another provider's either.
pub fn wanted_for(watch_job: &str, pids: &[i32]) -> bool {
    !cfg!(test)
        && (!watch_job.is_empty()
            || !pids.is_empty()
            || is_native(std::env::var("CHATQ_OPEN").ok().as_deref()))
}

fn is_native(v: Option<&str>) -> bool {
    !v.is_some_and(|v| v.trim().eq_ignore_ascii_case("ps"))
}

/// The open on its own thread. The receiver ends with one `Done` or one
/// `Fallback`, which closes the thread's end of it.
pub fn start(i: ChipIn) -> Receiver<Step> {
    let mut s = ChipSeams::real(Arc::new(window_exact), i.data.join("logs"));
    s.console = console_seam();
    // the window in front at the click, which is now
    let front = open::foreground();
    s.terminal = Some(Arc::new(move |pids: &[i32]| terminal::show(pids, front)));
    start_with(i, s, show)
}

/// The console an unlisted chat no window took is started in: `CHATQ_CHIP_CONSOLE`
/// unset is the real one (Windows only; elsewhere the open says what it said
/// before), `off` (any case) none, any other value a file a fake appends its
/// launches to - `--resume <id> in <folder>` - and starts nothing, so a live
/// rig sees the launch and opens no window. Read at each click.
fn console_seam() -> Option<Console> {
    match std::env::var("CHATQ_CHIP_CONSOLE") {
        Err(_) => cfg!(windows).then(|| Arc::new(resume::console) as Console),
        Ok(v) if v.trim().eq_ignore_ascii_case("off") => None,
        Ok(file) => Some(Arc::new(move |l: &Launch<'_>| {
            let line = format!("--resume {} in {}\n", l.sid, l.cwd);
            let _ = chatq_core::fsx::append(Path::new(&file), &line);
            Started::Pid(0, "seam")
        })),
    }
}

/// The open's thread name: a panic on it is caught by [run], so a process's
/// panic hook must not end the process for it (the console's ends on any other).
const THREAD: &str = "chip-open";

/// Whether this thread is an open's, whose panic [run] turns into its end.
pub fn caught() -> bool {
    std::thread::current().name() == Some(THREAD)
}

/// A new, empty chat tab in the window on `i.cwd`, on the same thread and
/// with the same panic rule as [start]: a panic before the write is a
/// `Fallback`, after it `Done(1)`. There is no console seam: the extension's
/// window is the only taker, and no PowerShell twin exists, so a `Fallback`
/// ends the open as `nostart` (app/opening.rs `native_fallback`).
pub fn start_new(i: ChipIn) -> Receiver<Step> {
    let s = ChipSeams::real(Arc::new(window_exact), i.data.join("logs"));
    start_with(i, s, show_new)
}

/// What the open's thread runs: [show] for a chat, [show_new] for a new one.
type Work = fn(&ChipIn, &ChipSeams, &AtomicBool, &dyn Fn(Step));

fn start_with(i: ChipIn, s: ChipSeams, work: Work) -> Receiver<Step> {
    let (tx, rx) = channel();
    let at = tx.clone();
    let thread = std::thread::Builder::new()
        .name(THREAD.into())
        .spawn(move || run(&i, &s, &at, work));
    if thread.is_err() {
        // nothing is written: PowerShell can still open it
        let _ = tx.send(Step::Fallback("thread".into()));
    }
    rx
}

/// A panic is a `Fallback` while nothing is written, else the open ends with
/// 1: a second writer would open the chat twice.
fn run(i: &ChipIn, s: &ChipSeams, tx: &Sender<Step>, work: Work) {
    let wrote = AtomicBool::new(false);
    let ended = Cell::new(false);
    let tell = |st: Step| {
        if matches!(st, Step::Done(_) | Step::Fallback(_)) {
            ended.set(true);
        }
        let _ = tx.send(st);
    };
    let fell = catch_unwind(AssertUnwindSafe(|| work(i, s, &wrote, &tell))).is_err();
    if fell && !ended.get() {
        tell(if wrote.load(Ordering::SeqCst) {
            Step::Done(1)
        } else {
            Step::Fallback("panic".into())
        });
    }
}

/// Whether a VS Code window is open on exactly this folder: the overlay's own
/// look at the windows, where PowerShell's child had to `Add-Type`.
///
/// On a Mac the titles are behind a permission the overlay does not ask for
/// (mac/open.rs, windows), so the answer is yes there: `code` then finds the
/// folder's window itself, or opens one if it is held in a workspace.
fn window_exact(cwd: &str) -> bool {
    !cfg!(windows)
        || model::window_exact(cwd, &open::windows(&open::code_pids()), &open::profiles())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_overlay_collect::code::{CodeOutcome, CodeRun};
    use std::time::Duration;

    const SID: &str = "aaaaaaaa-0000-4000-8000-000000000001";

    #[test]
    fn native_unless_ps_in_any_case_and_trimmed() {
        assert!(is_native(None));
        assert!(is_native(Some("native")));
        assert!(is_native(Some("")));
        assert!(is_native(Some("psx")));
        assert!(!is_native(Some("ps")));
        assert!(!is_native(Some(" PS ")));
        assert!(!is_native(Some("Ps\r\n")));
    }

    /// A scratch data folder under the test binary's own, with a transcript
    /// for [SID] in its Claude home and a folder to open.
    fn rig(name: &str) -> ChipIn {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("home").join("projects").join("p");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::create_dir_all(d.join("cwd")).unwrap();
        std::fs::write(p.join(format!("{SID}.jsonl")), "{\"type\":\"user\"}\n").unwrap();
        ChipIn {
            sid: SID.into(),
            cwd: d.join("cwd").to_string_lossy().into_owned(),
            title: "a chat".into(),
            config_dir: d.join("home").to_string_lossy().into_owned(),
            data: d,
            watch_job: String::new(),
            pids: Vec::new(),
        }
    }

    /// The seams of a test: an empty process table, every entry alive, a
    /// window on the folder, and `code` as given.
    fn seams(code: impl Fn(&str) -> CodeRun + Send + Sync + 'static) -> ChipSeams {
        ChipSeams {
            procs: Arc::new(|| Some(Vec::new())),
            alive: Some(Arc::new(|_| true)),
            lookup: None,
            window_exact: Arc::new(|_| true),
            code: Arc::new(code),
            now: Arc::new(chrono::Utc::now),
            console: None,
            terminal: None,
            answer_wait: Duration::ZERO,
            new_wait: Duration::ZERO,
            new_open_wait: Duration::ZERO,
        }
    }

    fn ran(outcome: CodeOutcome) -> CodeRun {
        CodeRun {
            outcome,
            slow: false,
        }
    }

    fn steps(i: ChipIn, s: ChipSeams) -> Vec<Step> {
        start_with(i, s, show).iter().collect()
    }

    fn new_steps(i: ChipIn, s: ChipSeams) -> Vec<Step> {
        start_with(i, s, show_new).iter().collect()
    }

    #[test]
    fn a_bad_folder_is_answered_50_with_nothing_written() {
        let mut i = rig("open-native-bad");
        i.cwd = i.data.join("not-there").to_string_lossy().into_owned();
        let d = i.data.clone();
        assert_eq!(steps(i, seams(|_| ran(CodeOutcome::Ok))), [Step::Done(50)]);
        assert!(!d.join("open-request").exists());
    }

    #[test]
    fn a_missing_transcript_is_answered_30_with_nothing_written() {
        let mut i = rig("open-native-missing");
        i.sid = "bbbbbbbb-0000-4000-8000-000000000002".into();
        let d = i.data.clone();
        assert_eq!(steps(i, seams(|_| ran(CodeOutcome::Ok))), [Step::Done(30)]);
        assert!(!d.join("open-request").exists());
    }

    #[test]
    fn a_window_that_opens_is_judged_then_done_0() {
        let i = rig("open-native-ok");
        let d = i.data.clone();
        let got = steps(i, seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(got, [Step::Judged(0), Step::Done(0)]);
        assert!(d.join("open-request").exists());
    }

    #[test]
    fn a_code_that_fails_is_judged_0_and_ends_41() {
        let i = rig("open-native-failed");
        let got = steps(i, seams(|_| ran(CodeOutcome::CodeFailed)));
        assert_eq!(got, [Step::Judged(0), Step::Done(41)]);
    }

    /// An unlisted chat no window took, with a console that records its
    /// launch: 22, the line in watcher.log, the claim the overlay made.
    #[test]
    fn an_unlisted_chat_no_window_took_ends_22() {
        let i = rig("open-native-22");
        let d = i.data.clone();
        std::fs::write(
            d.join("home")
                .join("projects")
                .join("p")
                .join(format!("{SID}.jsonl")),
            "{\"type\":\"user\",\"entrypoint\":\"sdk-cli\"}\n",
        )
        .unwrap();
        let launches = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = launches.clone();
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.window_exact = Arc::new(|_| false);
        s.answer_wait = Duration::from_millis(100);
        s.console = Some(Arc::new(move |l: &Launch<'_>| {
            seen.lock()
                .unwrap()
                .push((l.sid.to_string(), l.cwd.to_string()));
            Started::Pid(4242, "PATH")
        }));
        let cwd = i.cwd.clone();
        assert_eq!(steps(i, s), [Step::Judged(21), Step::Done(22)]);
        assert_eq!(*launches.lock().unwrap(), [(SID.to_string(), cwd)]);
        let log = std::fs::read_to_string(d.join("logs").join("watcher.log")).unwrap();
        assert!(log.contains("-> unlisted-console in "), "{log}");
        assert!(
            log.contains("claude --resume in a console, pid 4242"),
            "{log}"
        );
        let claim = std::fs::read_dir(d.join("open-answer")).unwrap().count();
        assert_eq!(claim, 1);
    }

    /// The seam of CHATQ_CHIP_CONSOLE. One test holds the variable, so no
    /// other one reads it meanwhile (as CHATQ_CODE's).
    #[test]
    fn console_seam_is_off_or_a_file_that_records_the_launch() {
        let file = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join("open-native-console-seam.txt");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&file);
        // SAFETY: the one test that sets it; read at once, below
        unsafe { std::env::set_var("CHATQ_CHIP_CONSOLE", " OFF ") };
        let off = console_seam();
        unsafe { std::env::set_var("CHATQ_CHIP_CONSOLE", &file) };
        let fake = console_seam();
        unsafe { std::env::remove_var("CHATQ_CHIP_CONSOLE") };
        assert!(off.is_none());
        let run = fake.expect("a fake console");
        let l = Launch {
            sid: SID,
            cwd: r"C:\work",
            title: "t",
            config_dir: "",
        };
        assert_eq!(run(&l), Started::Pid(0, "seam"));
        assert_eq!(run(&l), Started::Pid(0, "seam"));
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(
            text.replace("\r\n", "\n"),
            format!("--resume {SID} in C:\\work\n").repeat(2)
        );
        // unset: the real one where Windows is, none elsewhere
        assert_eq!(console_seam().is_some(), cfg!(windows));
    }

    #[test]
    fn a_panic_before_the_write_is_a_fallback() {
        let i = rig("open-native-panic-before");
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.procs = Arc::new(|| panic!("the table"));
        let d = i.data.clone();
        assert_eq!(steps(i, s), [Step::Fallback("panic".into())]);
        assert!(!d.join("open-request").exists());
    }

    /// The console's real panic hook, in a child run of this test alone (the
    /// hook ends its process): an open's panic falls back and the child lives
    /// on to exit 7; a panic on any other thread ends it with the hook's 1,
    /// not the test harness's 101.
    #[test]
    fn the_consoles_hook_lets_an_opens_panic_fall_back_and_ends_on_any_other() {
        const CHILD: &str = "CHATQ_TEST_HOOK_CHILD";
        if let Ok(how) = std::env::var(CHILD) {
            crate::console::set_panic_hook();
            if how == "open" {
                let i = rig("open-native-hook");
                let mut s = seams(|_| ran(CodeOutcome::Ok));
                s.procs = Arc::new(|| panic!("the table"));
                assert_eq!(steps(i, s), [Step::Fallback("panic".into())]);
                std::process::exit(7);
            }
            panic!("not an open's");
        }
        let run = |how: &str| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "open_native::tests::the_consoles_hook_lets_an_opens_panic_fall_back_and_ends_on_any_other",
                    "--test-threads=1",
                ])
                .env(CHILD, how)
                .output()
                .unwrap()
                .status
                .code()
        };
        assert_eq!(
            run("open"),
            Some(7),
            "an open's panic fell back, the console lived"
        );
        assert_eq!(run("other"), Some(1), "any other panic ends the console");
    }

    #[test]
    fn a_panic_after_the_write_ends_the_open_with_1() {
        let i = rig("open-native-panic-after");
        let got = steps(i, seams(|_| panic!("code")));
        assert_eq!(got, [Step::Judged(0), Step::Done(1)]);
    }

    /// A new chat's open: the folder it opens, as `rig` makes it, and no chat.
    fn rig_new(name: &str) -> ChipIn {
        let mut i = rig(name);
        i.sid = String::new();
        i.title = String::new();
        i
    }

    /// The extension window's word on the request once it is written: the
    /// answer file with `what`, as `checkNewChat` leaves it.
    fn window_says(data: std::path::PathBuf, what: &'static str) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let req = data.join("open-request");
            for _ in 0..1000 {
                if let Ok(t) = std::fs::read_to_string(&req)
                    && let Ok(v) = serde_json::from_str::<serde_json::Value>(&t)
                {
                    let id = v["id"].as_str().unwrap().to_string();
                    let dir = data.join("open-answer");
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(
                        dir.join(format!("{id}.json")),
                        format!(
                            "{{\"v\":1,\"id\":\"{id}\",\"by\":\"window\",\"pid\":4100,\"what\":\"{what}\",\"at\":\"x\"}}"
                        ),
                    )
                    .unwrap();
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        })
    }

    #[test]
    fn a_new_chat_in_a_folder_that_is_gone_is_answered_50_with_nothing_written() {
        let mut i = rig_new("open-native-new-bad");
        i.cwd = i.data.join("not-there").to_string_lossy().into_owned();
        let d = i.data.clone();
        let got = new_steps(i, seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(got, [Step::Done(50)]);
        assert!(!d.join("open-request").exists());
    }

    /// No chat id is asked for: the open of an empty id is judged and ended as
    /// a new chat's, and what it writes is a `newchat` request.
    #[test]
    fn a_new_chat_a_window_opened_is_judged_then_done_0() {
        let i = rig_new("open-native-new-ok");
        let d = i.data.clone();
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.new_wait = Duration::from_secs(8);
        s.new_open_wait = Duration::from_secs(4);
        let h = window_says(d.clone(), "opened");
        let got = new_steps(i, s);
        h.join().unwrap();
        assert_eq!(got, [Step::Judged(0), Step::Done(0)]);
        let t = std::fs::read_to_string(d.join("open-request")).unwrap();
        assert!(t.contains("\"kind\":\"newchat\""), "{t}");
    }

    #[test]
    fn a_new_chat_no_window_took_ends_24_and_a_failed_tab_27() {
        let i = rig_new("open-native-new-24");
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.new_wait = Duration::from_millis(100);
        assert_eq!(new_steps(i, s), [Step::Judged(0), Step::Done(24)]);
        let i = rig_new("open-native-new-27");
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.new_wait = Duration::from_secs(8);
        s.new_open_wait = Duration::from_secs(2);
        let h = window_says(i.data.clone(), "failed");
        assert_eq!(new_steps(i, s), [Step::Judged(0), Step::Done(27)]);
        h.join().unwrap();
    }

    #[test]
    fn a_new_chats_panic_after_the_write_ends_it_with_1() {
        let i = rig_new("open-native-new-panic");
        let got = new_steps(i, seams(|_| panic!("code")));
        assert_eq!(got, [Step::Judged(0), Step::Done(1)]);
    }

    /// A stand-in for `code` that exits with `exit`: a batch file, or off
    /// Windows, where the program is started itself, a script marked to run.
    fn code_stub(dir: &std::path::Path, exit: i32) -> std::path::PathBuf {
        #[cfg(windows)]
        let (name, body) = ("code.cmd", format!("@echo off\r\nexit /b {exit}\r\n"));
        #[cfg(not(windows))]
        let (name, body) = ("code", format!("#!/bin/sh\nexit {exit}\n"));
        let stub = dir.join(name);
        std::fs::write(&stub, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        stub
    }

    /// The real seams, with CHATQ_CODE at a stub that exits as told.
    /// One test holds the variable, so no other one reads it meanwhile.
    #[test]
    fn a_stub_code_cmd_gives_the_real_seams_their_exit() {
        for (exit, done) in [(0, 0), (3, 41)] {
            let i = rig(&format!("open-native-stub-{exit}"));
            let stub = code_stub(&i.data, exit);
            let mut s = ChipSeams::real(Arc::new(|_| true), i.data.join("logs"));
            s.procs = Arc::new(|| Some(Vec::new()));
            let d = i.data.clone();
            // SAFETY: the one test that sets it; the child reads it at once
            unsafe { std::env::set_var("CHATQ_CODE", &stub) };
            let got = steps(i, s);
            unsafe { std::env::remove_var("CHATQ_CODE") };
            assert_eq!(got, [Step::Judged(0), Step::Done(done)], "exit {exit}");
            assert!(d.join("open-request").exists());
            let log = std::fs::read_to_string(d.join("logs").join("watcher.log")).unwrap();
            assert!(log.contains("show (chip) aaaaaaaa"), "{log}");
            assert!(log.is_ascii(), "{log}");
        }
        // a new chat: the stub exits 0 and a window answers (0), or exits 3
        // and no window does, so `code`'s own end stays (41)
        for (exit, answers, done) in [(0, true, 0), (3, false, 41)] {
            let i = rig_new(&format!("open-native-new-stub-{exit}"));
            let stub = code_stub(&i.data, exit);
            let mut s = ChipSeams::real(Arc::new(|_| true), i.data.join("logs"));
            s.new_wait = Duration::from_secs(8);
            s.new_open_wait = Duration::from_secs(4);
            let d = i.data.clone();
            let h = answers.then(|| window_says(d.clone(), "opened"));
            // SAFETY: as above
            unsafe { std::env::set_var("CHATQ_CODE", &stub) };
            let got = new_steps(i, s);
            unsafe { std::env::remove_var("CHATQ_CODE") };
            if let Some(h) = h {
                h.join().unwrap();
            }
            assert_eq!(got, [Step::Judged(0), Step::Done(done)], "new, exit {exit}");
            let log = std::fs::read_to_string(d.join("logs").join("watcher.log")).unwrap();
            assert!(log.contains("new (chip) "), "{log}");
            assert!(log.is_ascii(), "{log}");
        }
    }
}
