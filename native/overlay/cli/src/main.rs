//! chatq-cli: the console program behind the chat* commands of
//! [Invoke-ChatCli](src/thin.ps1). One request, one command, an exit code.
//! Exit codes: 0 done; 1 refused, cancelled or failed, with the reason
//! said; 3 a request of another format; 64 a wrong request. 2 is not the
//! exe's own: only chatrun hands on chatqd's codes.

mod ask;
mod clip;
mod cmd;
mod complete;
mod out;
mod req;
mod target;
mod words;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const EXIT_FAILED: i32 = 1;
const EXIT_FORMAT: i32 = 3;
const EXIT_WRONG: i32 = 64;

fn run(argv: &[String]) -> i32 {
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    let (complete, rest) = match words.as_slice() {
        ["--version"] => {
            out::line(&format!("chatq-cli {VERSION}"));
            return 0;
        }
        ["describe"] => {
            out::line(&req::describe());
            return 0;
        }
        [word, rest @ ..] if words::is_word(word) => return words::run(word, rest),
        ["complete", what, rest @ ..] => (Some(*what), rest),
        rest => (None, rest),
    };
    let text = match rest {
        ["--req", text] => req::from_argument(text),
        ["--req-file", path] => req::from_file(path),
        _ => {
            out::error("usage: chatq-cli describe | --version | [complete <what>] --req <text>");
            return EXIT_WRONG;
        }
    };
    let mut loader = String::new();
    let parsed = text.and_then(|t| {
        loader = req::loader_of(&t);
        req::parse(&t, complete.is_some())
    });
    let request = match parsed {
        Ok(r) => r,
        Err(req::Bad::Format) => {
            out::error(
                "  this chatq-cli and the script do not match - run native\\stage.ps1 or update the extension",
            );
            return EXIT_FORMAT;
        }
        Err(req::Bad::Wrong(why)) => {
            out::error(&format!("  chatq-cli: {why}"));
            // most often a newer script's command or switch
            if !loader.is_empty() && loader != VERSION {
                out::error(&format!(
                    "  chatq-cli is {VERSION} and the script {loader}. Nothing was done. Run native\\stage.ps1, update the extension, or run chatdoctor."
                ));
            }
            return EXIT_WRONG;
        }
    };
    if let Some(why) = req::outside_test_root(&request) {
        out::error(&format!("chatq-cli test guard: {why}"));
        return EXIT_FAILED;
    }
    if let Some(what) = complete {
        return complete::run(&request, what);
    }
    if !request.loader.is_empty() && request.loader != VERSION {
        out::error(&format!(
            "  chatq-cli is {VERSION} and the script {} - run native\\stage.ps1 or update the extension",
            request.loader
        ));
    }
    cmd::run(&request)
}

fn main() -> std::process::ExitCode {
    std::panic::set_hook(Box::new(|p| {
        // the place alone: a panic's message can quote what was read
        let at = p
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        out::error(&format!("  chatq-cli failed ({at})"));
        std::process::exit(EXIT_FAILED);
    }));
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    // a Codex sidebar run, an Antigravity hub run, and a prompt sent into an
    // open chat (a Claude one's with its relay's hook), and what ends a run
    // with a killed watcher on a Mac, are started as the watcher's own
    // program, which in `chatqrun -Foreground` is this one
    if matches!(
        argv.first().map(String::as_str),
        Some("hub-run" | "sidebar-run" | "live-run" | "live-hook" | "offer-run" | "tie")
    ) {
        return chatqd::main();
    }
    let code = run(&argv);
    out::flush();
    // a run's own code, passed on, may be any i32
    std::process::exit(code);
}
