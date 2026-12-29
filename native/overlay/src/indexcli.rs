// `--index-sync`: the chat index's sync as a command of this exe, for chatqd,
// with no window: one JSON line on stdout and an exit code.
//
//   --index-sync --format N --data DIR --claude-home DIR --codex-home DIR
//                --gemini-home DIR --copilot-home DIR
//                [--force] --provider NAME[,NAME]
//
// `--format N` comes first and the rest in any order. The folders are given,
// never read from the environment: the caller's own are the ones meant. The
// line is {fresh, wrote, took, rows, saveError}, or {error} for a run that
// did nothing.
//
// Exit codes: 0 done; 1 the index could not be saved; 3 another row format,
// or a provider this exe does not read, said before anything is written; 64
// bad usage.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use chatq_core::time::Flavour;
use chatq_overlay_collect::index::{Ask, Homes, Provider, sync_named};
use serde_json::{Value, json};

/// The rows this exe writes, as a number: chatqd's `INDEX_FORMAT` is the one
/// it asks for. Both go up with any change to
/// a describer or to a row, else an exe older than its caller would write
/// rows it would not, with nothing to tell. A provider the exe did not read
/// before is no such change: an older exe refuses it by name.
const FORMAT: &str = "1";

const USAGE: &str = "usage: chatq-overlay --index-sync --format N --data <dir> --claude-home <dir> --codex-home <dir> --gemini-home <dir> --copilot-home <dir> [--force] --provider <name>[,<name>]";

/// What the command line gave.
#[derive(Debug)]
struct Args {
    data: PathBuf,
    homes: Homes,
    ask: Ask,
}

/// Why a command line is not run.
#[derive(Debug)]
enum Stop {
    Usage,
    Refused(String),
}

/// Whether this run of the exe is one of ours (the arguments after the exe).
pub fn wants(argv: &[OsString]) -> bool {
    argv.first().is_some_and(|a| a == "--index-sync")
}

/// The arguments after the exe.
fn parse(argv: &[OsString]) -> Result<Args, Stop> {
    let [_, flag, format, rest @ ..] = argv else {
        return Err(Stop::Usage);
    };
    if flag != "--format" {
        return Err(Stop::Usage);
    }
    // before the rest: newer scripts may pass what this exe has no name for
    if format != FORMAT {
        return Err(Stop::Refused(format!(
            "this exe writes row format {FORMAT}, not {}",
            format.to_string_lossy()
        )));
    }
    let (mut data, mut claude, mut codex, mut gemini, mut copilot) = (None, None, None, None, None);
    let (mut names, mut force) = (None, false);
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        // a value is never another flag
        let mut value = || {
            it.next()
                .filter(|v| !v.is_empty() && !v.to_string_lossy().starts_with("--"))
                .ok_or(Stop::Usage)
        };
        match flag.to_str() {
            Some("--data") => data = Some(PathBuf::from(value()?)),
            Some("--claude-home") => claude = Some(PathBuf::from(value()?)),
            Some("--codex-home") => codex = Some(PathBuf::from(value()?)),
            Some("--gemini-home") => gemini = Some(PathBuf::from(value()?)),
            Some("--copilot-home") => copilot = Some(PathBuf::from(value()?)),
            Some("--provider") => names = Some(value()?.to_str().ok_or(Stop::Usage)?),
            Some("--force") => force = true,
            _ => return Err(Stop::Usage),
        }
    }
    let mut ask = Ask {
        names: Vec::new(),
        force,
    };
    for name in names.ok_or(Stop::Usage)?.split(',') {
        let provider = Provider::parse(name)
            .ok_or_else(|| Stop::Refused(format!("this exe reads no provider '{name}'")))?;
        // each once: a repeat would list its chats twice
        if ask.names.contains(&provider) {
            return Err(Stop::Usage);
        }
        ask.names.push(provider);
    }
    Ok(Args {
        data: data.ok_or(Stop::Usage)?,
        homes: Homes {
            claude: claude.ok_or(Stop::Usage)?,
            codex: codex.ok_or(Stop::Usage)?,
            gemini: gemini.ok_or(Stop::Usage)?,
            copilot: copilot.ok_or(Stop::Usage)?,
            // [Provider::parse] takes no copilot
            code_user: PathBuf::new(),
        },
        ask,
    })
}

/// The run: the answer and the exit code. The rows are Windows PowerShell
/// 5.1's ([Flavour::Desktop]), whichever shell asked, as the console's are.
fn run(argv: &[OsString]) -> (Value, i32) {
    let args = match parse(argv) {
        Ok(a) => a,
        Err(Stop::Usage) => return (json!({"error": USAGE}), 64),
        Err(Stop::Refused(why)) => return (json!({"error": why}), 3),
    };
    let done = sync_named(&args.data, &args.homes, Flavour::Desktop, &args.ask);
    let code = i32::from(done.save_error.is_some());
    let answer = json!({
        "fresh": done.fresh,
        "wrote": done.wrote,
        "took": done.took,
        "rows": done.rows,
        "saveError": done.save_error,
    });
    (answer, code)
}

/// [run] for the real exe, its answer printed as one line.
pub fn main(argv: &[OsString]) -> i32 {
    let (answer, code) = run(argv);
    // a shell that has gone leaves no one to tell, and no panic
    let _ = writeln!(std::io::stdout(), "{answer}");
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

    /// A command line over `root`'s own data folder and homes, then `more`.
    fn line(root: &Path, more: &[&str]) -> Vec<OsString> {
        let mut argv = words(&["--index-sync", "--format", FORMAT, "--data"]);
        argv.push(root.join("data").into());
        argv.push("--claude-home".into());
        argv.push(root.join("claude home \u{d55c}\u{ae00}").into());
        argv.push("--codex-home".into());
        argv.push(root.join("codex").into());
        argv.push("--gemini-home".into());
        argv.push(root.join("gemini").into());
        argv.push("--copilot-home".into());
        argv.push(root.join("copilot").into());
        argv.extend(words(more));
        argv
    }

    fn chat(root: &Path) {
        let dir = root.join("claude home \u{d55c}\u{ae00}/projects/slug");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("11111111-2222-3333-4444-555555555555.jsonl"),
            "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hello\"},\"timestamp\":\"2026-11-01T01:00:00Z\"}\n",
        )
        .unwrap();
    }

    /// One Gemini chat and one Copilot CLI one, each under its own home.
    fn other_chats(root: &Path) {
        let dir = root.join("gemini/tmp/slug/chats");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("session-2026-11-01T01-00-abcdef12.jsonl"),
            "{\"sessionId\":\"abcdef12-0000\"}\n{\"type\":\"user\",\"content\":\"gemini \u{d55c}\u{ae00}\",\"timestamp\":\"2026-11-01T01:00:00Z\"}\n",
        )
        .unwrap();
        let dir = root.join("copilot/session-state/22222222-3333-4444-5555-666666666666");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("events.jsonl"),
            "{\"type\":\"user.message\",\"data\":{\"content\":\"copilot \u{d55c}\u{ae00}\"},\"timestamp\":\"2026-11-01T01:00:00Z\"}\n",
        )
        .unwrap();
    }

    #[test]
    fn only_index_sync_is_wanted() {
        assert!(wants(&words(&["--index-sync"])));
        assert!(!wants(&words(&["--host", "--index-sync"])));
        assert!(!wants(&[]));
    }

    #[test]
    fn the_names_keep_their_order_and_force_is_read() {
        let root = Path::new("r");
        let a = parse(&line(root, &["--provider", "codex,claude", "--force"])).unwrap();
        assert_eq!(a.ask.names, [Provider::Codex, Provider::Claude]);
        assert!(a.ask.force);
        assert_eq!(a.data, root.join("data"));
        let claude = root.join("claude home \u{d55c}\u{ae00}");
        assert_eq!(a.homes.claude, claude);
        assert_eq!(a.homes.codex, root.join("codex"));
        assert_eq!(a.homes.gemini, root.join("gemini"));
        assert_eq!(a.homes.copilot, root.join("copilot"));
        let b = parse(&line(root, &["--provider", "claude"])).unwrap();
        assert_eq!(b.ask.names, [Provider::Claude]);
        assert!(!b.ask.force);
    }

    #[test]
    fn a_bad_line_is_64_and_an_unknown_one_3() {
        let root = Path::new("r");
        let code = |argv: Vec<OsString>| run(&argv).1;
        // no --data
        let full = line(root, &["--provider", "claude"]);
        let mut argv = full.clone();
        argv.drain(3..5);
        assert_eq!(code(argv), 64);
        // nor any of the four homes, whichever providers are asked
        for flag in [
            "--claude-home",
            "--codex-home",
            "--gemini-home",
            "--copilot-home",
        ] {
            let mut argv = full.clone();
            let at = argv.iter().position(|a| a == flag).unwrap();
            argv.drain(at..at + 2);
            assert_eq!(code(argv), 64, "no {flag}");
        }
        // no --format, no provider, one twice, a flag nothing knows, no value
        assert_eq!(code(words(&["--index-sync", "--data", "d"])), 64);
        assert_eq!(code(line(root, &[])), 64);
        assert_eq!(code(line(root, &["--provider", "claude,claude"])), 64);
        assert_eq!(code(line(root, &["--provider", "claude", "--new"])), 64);
        assert_eq!(code(line(root, &["--provider"])), 64);
        // a name is taken as ChatProviders spells it, and no other way
        assert_eq!(code(line(root, &["--provider", "Claude"])), 3);
        // another format is refused before anything the exe cannot read is
        let mut argv = line(root, &["--provider", "claude", "--new"]);
        argv[2] = "2".into();
        assert_eq!(code(argv), 3);
    }

    #[test]
    fn a_run_answers_with_one_line_and_writes_the_index() {
        let root = scratch("indexcli", "done");
        chat(&root);
        let (answer, code) = run(&line(&root, &["--provider", "claude,codex"]));
        assert_eq!(code, 0);
        assert_eq!(
            answer.to_string(),
            r#"{"fresh":1,"wrote":true,"took":0,"rows":1,"saveError":null}"#
        );
        assert!(root.join("data/chat-index.csv").is_file());
        // unchanged: nothing written, and the row still counted
        let (answer, code) = run(&line(&root, &["--provider", "claude,codex"]));
        assert_eq!(code, 0);
        assert_eq!(answer["rows"], 1);
        assert_eq!(answer["wrote"], false);
    }

    #[test]
    fn a_run_does_what_was_asked() {
        let root = scratch("indexcli", "asked");
        chat(&root);
        let (answer, _) = run(&line(&root, &["--provider", "claude"]));
        assert_eq!(answer["fresh"], 1);
        // --force: read again, though nothing moved
        let (answer, _) = run(&line(&root, &["--provider", "claude", "--force"]));
        assert_eq!(answer["fresh"], 1);
        // codex alone: claude's chat is none of the rows asked for
        let (answer, _) = run(&line(&root, &["--provider", "codex"]));
        assert_eq!(answer["rows"], 0);
    }

    #[test]
    fn gemini_and_copilot_cli_are_read_from_their_own_homes() {
        let root = scratch("indexcli", "others");
        other_chats(&root);
        let (answer, code) = run(&line(&root, &["--provider", "gemini,copilotcli"]));
        assert_eq!(code, 0);
        assert_eq!(answer["fresh"], 2);
        assert_eq!(answer["rows"], 2);
        let csv = std::fs::read_to_string(root.join("data/chat-index.csv")).unwrap();
        assert!(csv.contains("gemini \u{d55c}\u{ae00}"), "{csv}");
        assert!(csv.contains("copilot \u{d55c}\u{ae00}"), "{csv}");
    }

    #[test]
    fn a_refused_run_writes_nothing() {
        let root = scratch("indexcli", "refused");
        chat(&root);
        let (answer, code) = run(&line(&root, &["--provider", "claude,copilot"]));
        assert_eq!(code, 3);
        assert!(answer["error"].as_str().unwrap().contains("'copilot'"));
        assert!(!root.join("data").exists());
    }

    #[test]
    fn a_save_that_fails_is_1() {
        let root = scratch("indexcli", "unsaved");
        chat(&root);
        // a folder where the index goes
        std::fs::create_dir_all(root.join("data/chat-index.csv")).unwrap();
        let (answer, code) = run(&line(&root, &["--provider", "claude"]));
        assert_eq!(code, 1);
        assert_eq!(answer["wrote"], false);
        assert!(answer["saveError"].is_string());
    }
}
