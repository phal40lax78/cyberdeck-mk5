// `--board-scan`: the overlay's rows with no overlay running, for chatqd's
// phone board, as a command of this
// exe with no window and no panel: one pass of the collector, written to
// `--out`.
//
//   --board-scan --format 1 --data DIR --claude-home DIR --codex-home DIR
//                --gemini-home DIR --copilot-home DIR --out FILE
//
// `--format 1` comes first and the rest in any order. It takes no lock, sends
// nothing and leaves only `--out`. Exit codes: 0 done; 1 the file could not
// be written; 3 another format, said before anything is read; 64 bad usage.
// The Gemini home is given as --index-sync's line gives it and not read: a
// pass reads Antigravity's stores under the user's home. Nothing is printed
// on success, and an error names no chat and no setting.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

/// The snapshot's shape as chatqd reads it, `cutInfo` beside it. It goes up
/// with any change chatqd could not read, else it would build from a shape it
/// does not know.
const FORMAT: &str = "1";

const USAGE: &str = "usage: chatq-overlay --board-scan --format 1 --data <dir> --claude-home <dir> --codex-home <dir> --gemini-home <dir> --copilot-home <dir> --out <file>";

#[derive(Debug)]
struct Args {
    data: String,
    claude: PathBuf,
    codex: PathBuf,
    copilot: PathBuf,
    out: PathBuf,
}

/// Why a command line is not run.
#[derive(Debug, PartialEq)]
enum Stop {
    Usage,
    Format,
}

/// Whether this run of the exe is one of ours (the arguments after the exe).
pub fn wants(argv: &[OsString]) -> bool {
    argv.first().is_some_and(|a| a == "--board-scan")
}

/// The arguments after the exe.
fn parse(argv: &[OsString]) -> Result<Args, Stop> {
    let [_, flag, format, rest @ ..] = argv else {
        return Err(Stop::Usage);
    };
    if flag != "--format" {
        return Err(Stop::Usage);
    }
    // before the rest: a newer chatqd may pass what this exe has no name for
    if format != FORMAT {
        return Err(Stop::Format);
    }
    let (mut data, mut claude, mut codex) = (None, None, None);
    let (mut gemini, mut copilot, mut out) = (None, None, None);
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        // a value is never another flag
        let mut value = || {
            it.next()
                .filter(|v| !v.is_empty() && !v.to_string_lossy().starts_with("--"))
                .ok_or(Stop::Usage)
        };
        match flag.to_str() {
            Some("--data") => data = Some(value()?.to_str().ok_or(Stop::Usage)?.to_string()),
            Some("--claude-home") => claude = Some(PathBuf::from(value()?)),
            Some("--codex-home") => codex = Some(PathBuf::from(value()?)),
            Some("--gemini-home") => gemini = Some(PathBuf::from(value()?)),
            Some("--copilot-home") => copilot = Some(PathBuf::from(value()?)),
            Some("--out") => out = Some(PathBuf::from(value()?)),
            _ => return Err(Stop::Usage),
        }
    }
    gemini.ok_or(Stop::Usage)?;
    Ok(Args {
        data: data.ok_or(Stop::Usage)?,
        claude: claude.ok_or(Stop::Usage)?,
        codex: codex.ok_or(Stop::Usage)?,
        copilot: copilot.ok_or(Stop::Usage)?,
        out: out.ok_or(Stop::Usage)?,
    })
}

/// The run, with the user's home: the exit code.
fn run(argv: &[OsString], user: PathBuf) -> i32 {
    let a = match parse(argv) {
        Ok(a) => a,
        Err(Stop::Usage) => return 64,
        Err(Stop::Format) => return 3,
    };
    let snap = chatq_overlay_collect::boardscan::real(&a.data, a.claude, a.codex, a.copilot, user);
    i32::from(chatq_core::fsx::save_text(&a.out, &snap.to_string()).is_err())
}

/// [run] for the real exe, what stopped it on stderr.
pub fn main(argv: &[OsString]) -> i32 {
    let code = run(argv, chatq_overlay_collect::paths::user_home());
    let why = match code {
        0 => return 0,
        1 => "the board scan could not be written",
        3 => "this exe writes board format 1",
        _ => USAGE,
    };
    let _ = writeln!(std::io::stderr(), "{why}");
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::scratch;
    use std::path::Path;

    fn words(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    /// A command line over `root`'s own data folder, homes and out file.
    fn line(root: &Path) -> Vec<OsString> {
        let mut argv = words(&["--board-scan", "--format", FORMAT]);
        for (flag, at) in [
            ("--data", "data"),
            ("--claude-home", "claude"),
            ("--codex-home", "codex"),
            ("--gemini-home", "gemini"),
            ("--copilot-home", "copilot"),
            ("--out", "out/board-scan.json"),
        ] {
            argv.push(flag.into());
            argv.push(root.join(at).into());
        }
        argv
    }

    /// Every file and folder under `root`, sorted.
    fn listed(root: &Path) -> Vec<PathBuf> {
        let mut all = Vec::new();
        let mut left = vec![root.to_path_buf()];
        while let Some(d) = left.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    left.push(e.path());
                }
                all.push(e.path());
            }
        }
        all.sort();
        all
    }

    #[test]
    fn only_board_scan_is_wanted() {
        assert!(wants(&words(&["--board-scan"])));
        assert!(!wants(&words(&["--host", "--board-scan"])));
        assert!(!wants(&[]));
    }

    #[test]
    fn a_bad_line_is_64_and_another_format_3() {
        let root = Path::new("r");
        let full = line(root);
        assert!(parse(&full).is_ok());
        for flag in [
            "--data",
            "--claude-home",
            "--codex-home",
            "--gemini-home",
            "--copilot-home",
            "--out",
        ] {
            let mut argv = full.clone();
            let at = argv.iter().position(|a| a == flag).unwrap();
            argv.drain(at..at + 2);
            assert_eq!(run(&argv, root.into()), 64, "no {flag}");
        }
        assert_eq!(
            run(&words(&["--board-scan", "--data", "d"]), root.into()),
            64
        );
        let mut argv = full.clone();
        argv.push("--new".into());
        assert_eq!(run(&argv, root.into()), 64);
        // another format is refused before anything the exe cannot read is
        argv[2] = "2".into();
        assert_eq!(run(&argv, root.into()), 3);
    }

    #[test]
    fn a_run_writes_its_out_file_and_nothing_else_whatever_holds_the_lock() {
        let root = scratch("boardscancli", "done");
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("config.json"), r#"{"overlay":{"recent":3}}"#).unwrap();
        let lock = data.join("overlay.lock");
        std::fs::write(&lock, "").unwrap();
        // an overlay's lock held, as a running one holds it
        let mut o = std::fs::OpenOptions::new();
        o.read(true).write(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 0);
        let _held = o.open(&lock).unwrap();
        let before = listed(&data);
        assert_eq!(run(&line(&root), root.join("user")), 0);
        assert_eq!(listed(&data), before);
        let text = std::fs::read_to_string(root.join("out/board-scan.json")).unwrap();
        let snap: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(snap["rows"].is_array(), "{snap}");
        assert!(snap["cutInfo"].is_object(), "{snap}");
    }

    #[test]
    fn a_save_that_fails_is_1() {
        let root = scratch("boardscancli", "unsaved");
        // a folder where the file goes
        std::fs::create_dir_all(root.join("out/board-scan.json")).unwrap();
        assert_eq!(run(&line(&root), root.join("user")), 1);
    }
}
