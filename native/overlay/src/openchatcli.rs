// `--open-chat`: the phone's open of a chat, run for chatqd, which has no
// chip of its own. It is Show-ChatFresh `-Via chip` as
// [chip::show](native/overlay/collect/src/chip.rs) does it, no window and
// not one byte on stdout:
//
//   --open-chat --root R --sid S --cwd C --home H --transcript T [--title X]
//
// in any order. A flag's value is the next argument whatever it looks like:
// a chat's title may start with "--".
//
// It never grants or takes the foreground, as PowerShell's open from the
// watcher does not: the seams have no console and no terminal, and `code -n`
// is started as it is, so Windows may only flash VS Code on the taskbar.
//
// Exit codes: the open's own (Show-ChatFresh's); 2 where nothing was written
// (the chip's [Step::Fallback], a panic before the write among them); 1 for a
// failure after the write; 64 for bad usage. An exe from before this verb
// panics in `parse_args` (main.rs) and exits 101.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;

use chatq_core::paths::Paths;
use chatq_overlay_collect::chip::{ChipIn, ChipSeams, Step, show};

use crate::open_native;

/// Nothing was written or started.
const NOTHING: i32 = 2;
/// It failed once the request was written.
const FAILED: i32 = 1;
const USAGE: i32 = 64;

/// Whether this run of the exe is one of ours (the arguments after the exe).
pub fn wants(argv: &[OsString]) -> bool {
    argv.first().and_then(|a| a.to_str()) == Some("--open-chat")
}

/// The run: the open, and its exit code.
pub fn run(argv: &[OsString]) -> i32 {
    let Some(i) = parse(argv) else {
        return USAGE;
    };
    // it prints nothing, a panic's own message included
    std::panic::set_hook(Box::new(|_| {}));
    let s = seams(&i.data);
    answer(&i, &s, show)
}

/// The arguments after the exe as the open's input, None for any that is bad.
fn parse(argv: &[OsString]) -> Option<ChipIn> {
    let mut it = argv.iter().map(|a| a.to_str());
    if it.next()? != Some("--open-chat") {
        return None;
    }
    let (mut root, mut sid, mut cwd, mut home) = (None, None, None, None);
    let (mut transcript, mut title) = (None, None);
    while let Some(flag) = it.next() {
        let slot = match flag? {
            "--root" => &mut root,
            "--sid" => &mut sid,
            "--cwd" => &mut cwd,
            "--home" => &mut home,
            "--transcript" => &mut transcript,
            "--title" => &mut title,
            _ => return None,
        };
        *slot = Some(it.next()??.to_string());
    }
    let root = root.filter(|r| !r.is_empty())?;
    Some(ChipIn {
        sid: sid?,
        cwd: cwd?,
        title: title.unwrap_or_default(),
        config_dir: home?,
        data: PathBuf::from(Paths::new(&root).data),
        watch_job: String::new(),
        pids: Vec::new(),
        // an empty one is PowerShell's -Transcript not given
        transcript: Some(transcript?)
            .filter(|t| !t.is_empty())
            .map(PathBuf::from),
    })
}

/// The machine's own seams, with neither a console nor a terminal: each
/// would take the foreground.
fn seams(data: &Path) -> ChipSeams {
    ChipSeams::real(Arc::new(open_native::window_exact), data.join("logs"))
}

/// `work` run on this thread under the open's own panic rule
/// ([open_native::run]), and the exit code its last step says.
fn answer(i: &ChipIn, s: &ChipSeams, work: open_native::Work) -> i32 {
    let (tx, rx) = channel();
    open_native::run(i, s, &tx, work);
    drop(tx);
    match rx.into_iter().last() {
        Some(Step::Done(code)) => i32::try_from(code).unwrap_or(FAILED),
        Some(Step::Fallback(_)) => NOTHING,
        // not knowing what was written
        Some(Step::Judged(_)) | None => FAILED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_overlay_collect::code::{CodeOutcome, CodeRun};
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    const SID: &str = "aaaaaaaa-0000-4000-8000-000000000001";

    fn argv(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    const FULL: [&str; 13] = [
        "--open-chat",
        "--root",
        "R",
        "--sid",
        SID,
        "--cwd",
        "C",
        "--home",
        "H",
        "--transcript",
        "T",
        "--title",
        "a chat",
    ];

    #[test]
    fn only_open_chat_is_ours() {
        assert!(wants(&argv(&FULL)));
        assert!(!wants(&argv(&["--show-it"])));
        assert!(!wants(&argv(&[])));
    }

    #[test]
    fn the_command_line_is_the_opens_input() {
        let i = parse(&argv(&FULL)).unwrap();
        assert_eq!(
            (i.sid.as_str(), i.cwd.as_str(), i.title.as_str()),
            (SID, "C", "a chat")
        );
        assert_eq!(i.config_dir, "H");
        assert_eq!(i.data, Path::new("R").join("data"));
        assert_eq!(i.transcript.as_deref(), Some(Path::new("T")));
        assert!(i.watch_job.is_empty() && i.pids.is_empty());

        // any order, no title, an empty transcript, a title like a flag
        let i = parse(&argv(&[
            "--open-chat",
            "--transcript",
            "",
            "--home",
            "H",
            "--cwd",
            "C",
            "--sid",
            SID,
            "--root",
            "R",
        ]))
        .unwrap();
        assert!(i.title.is_empty() && i.transcript.is_none());
        let mut a = FULL;
        a[12] = "--root";
        assert_eq!(parse(&argv(&a)).unwrap().title, "--root");
    }

    #[test]
    fn bad_usage_is_64() {
        let mut bad: Vec<Vec<&str>> = vec![
            vec!["--open-chat"],
            // no value at the end
            FULL[..12].to_vec(),
            [&FULL[..], &["--bogus", "x"]].concat(),
            [&FULL[..], &["extra"]].concat(),
        ];
        // each flag that must be there, left out
        for at in [1, 3, 5, 7, 9] {
            let mut a = FULL.to_vec();
            a.drain(at..at + 2);
            bad.push(a);
        }
        let mut no_root = FULL.to_vec();
        no_root[2] = "";
        bad.push(no_root);
        for a in bad {
            // `run` answers these before it does anything
            assert_eq!(run(&argv(&a)), 64, "{a:?}");
        }
    }

    #[test]
    fn the_verbs_seams_have_no_console_and_no_terminal() {
        let s = seams(Path::new("data"));
        assert!(s.console.is_none());
        assert!(s.terminal.is_none());
    }

    /// A scratch data folder under the test binary's own, its transcript
    /// outside every project folder: only a given path finds it.
    fn rig(name: &str) -> ChipIn {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("home")).unwrap();
        std::fs::create_dir_all(d.join("cwd")).unwrap();
        let transcript = d.join(format!("{SID}.jsonl"));
        std::fs::write(&transcript, "{\"type\":\"user\"}\n").unwrap();
        ChipIn {
            sid: SID.into(),
            cwd: d.join("cwd").to_string_lossy().into_owned(),
            title: "a chat".into(),
            config_dir: d.join("home").to_string_lossy().into_owned(),
            data: d,
            watch_job: String::new(),
            pids: Vec::new(),
            transcript: Some(transcript),
        }
    }

    /// An empty process table, a window on the folder, and `code` as given.
    fn fake(code: impl Fn(&str) -> CodeRun + Send + Sync + 'static) -> ChipSeams {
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

    fn says(outcome: CodeOutcome) -> ChipSeams {
        fake(move |_| CodeRun {
            outcome,
            slow: false,
        })
    }

    #[test]
    fn the_exit_is_the_opens_code_and_the_given_transcript_is_used() {
        let i = rig("openchat-ok");
        assert_eq!(answer(&i, &says(CodeOutcome::Ok), show), 0);
        let request = std::fs::read_to_string(i.data.join("open-request")).unwrap();
        let request: serde_json::Value = serde_json::from_str(&request).unwrap();
        let file = i.transcript.as_ref().unwrap().to_string_lossy();
        assert_eq!(request["file"], *file);

        let i = rig("openchat-nocode");
        assert_eq!(answer(&i, &says(CodeOutcome::NoCode), show), 40);
    }

    #[test]
    fn a_fallback_is_2_with_nothing_written() {
        let i = rig("openchat-fallback");
        let mut s = says(CodeOutcome::Ok);
        (s.procs, s.alive) = (Arc::new(|| None), None);
        assert_eq!(answer(&i, &s, show), 2);
        assert!(!i.data.join("open-request").exists());
    }

    #[test]
    fn a_panic_is_2_before_the_write_and_1_after_it() {
        let i = rig("openchat-panic-before");
        let mut s = says(CodeOutcome::Ok);
        s.procs = Arc::new(|| panic!("before"));
        assert_eq!(answer(&i, &s, show), 2);
        assert!(!i.data.join("open-request").exists());

        let i = rig("openchat-panic-after");
        assert_eq!(answer(&i, &fake(|_| panic!("after")), show), 1);
        assert!(i.data.join("open-request").exists());
    }

    #[test]
    fn an_open_that_says_nothing_is_1() {
        fn silent(_: &ChipIn, _: &ChipSeams, _: &AtomicBool, _: &dyn Fn(Step)) {}
        let i = rig("openchat-silent");
        assert_eq!(answer(&i, &says(CodeOutcome::Ok), silent), 1);
    }
}
