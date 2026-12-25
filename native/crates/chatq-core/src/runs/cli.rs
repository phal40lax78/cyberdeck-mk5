//! What `chatqd run` was asked (decision 3): the subcommand and its
//! arguments from the command line and `CHATQ_RUN_*`, the refusals with the
//! line each prints, and the version check. chatqd only calls these and
//! prints what [Reply] holds.
//!
//! Free text reaches chatqd through environment variables, not the command
//! line, because Windows PowerShell 5.1 mangles quotes and a trailing
//! backslash in native arguments. The forwarder assigns every variable on
//! every call (`$null` removes one), and Rust picks the subcommand: an
//! explicit first word wins, else exactly one of `CHATQ_RUN_START`, `_STOP`,
//! `_WAIT`, `_GO` and `_REFUSE` must be set.

use super::State;
use crate::launch::read_loader_version;
use crate::paths::Paths;
use std::path::{Path, PathBuf};

/// `chatqd run`'s process exit codes.
pub const EXIT_OK: i32 = 0;
/// A refusal, its line printed
pub const EXIT_REFUSED: i32 = 1;
/// `start`: the run is going, but did not say `running` in time
pub const EXIT_STILL_STARTING: i32 = 2;
/// Bad usage
pub const EXIT_USAGE: i32 = 64;
/// `wait` on a stopped run
pub const EXIT_STOPPED: i32 = 130;
/// `wait` on a run that was lost or went unwatched
pub const EXIT_UNKNOWN: i32 = 255;

pub const USAGE: &str = "usage: chatqd run start <command> [--name N] [--cwd D] | list [--all] [--json] | stop|wait|go|refuse <ref>";

/// What `chatqd run` prints, every line to stdout (eprintln goes nowhere in
/// a GUI-subsystem exe), and the code it exits with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub lines: Vec<String>,
    pub code: i32,
}

impl Reply {
    pub fn ok(lines: Vec<String>) -> Reply {
        Reply {
            lines,
            code: EXIT_OK,
        }
    }

    /// One line, an exit code.
    pub fn say(line: impl Into<String>, code: i32) -> Reply {
        Reply {
            lines: vec![line.into()],
            code,
        }
    }

    /// The text of a refusal, exit 1 (64 for a usage line).
    pub fn refused(r: &Refusal) -> Reply {
        let code = if *r == Refusal::Usage {
            EXIT_USAGE
        } else {
            EXIT_REFUSED
        };
        Reply::say(r.text(), code)
    }

    /// What goes to stdout: each line and a newline.
    pub fn render(&self) -> String {
        self.lines.iter().map(|l| format!("{l}\n")).collect()
    }
}

/// Why a run was not started, stopped or answered; one line each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Usage,
    WindowsOnly,
    OneLine,
    CwdInData,
    NoRun(String),
    /// chatqd and the loader are not one version; `loader` None when the
    /// loader would not read
    Version {
        loader: Option<String>,
        this: String,
    },
    /// runs.lock or the store would not open in time
    Busy,
    TooManyAsks,
    /// `go`, `refuse` or `stop` of a run that is not (or no longer) asked
    NotAsked {
        seq: i64,
        state: State,
    },
    OnlyAsked(i64),
    AskChanged,
    /// MCP stops only what MCP started
    NotYours,
    StopFailed,
}

impl Refusal {
    pub fn text(&self) -> String {
        match self {
            Refusal::Usage => USAGE.into(),
            Refusal::WindowsOnly => "runs are Windows only for now".into(),
            Refusal::OneLine => "a command is one line".into(),
            Refusal::CwdInData => "cwd is inside chatq's data folder".into(),
            Refusal::NoRun(r) => format!("no run {r}"),
            Refusal::Version { loader, this } => format!(
                "runs need chatqd {}: this one is {this}; run native\\stage.ps1",
                loader.as_deref().unwrap_or("of the loader's version")
            ),
            Refusal::Busy => "runs are busy; try again".into(),
            Refusal::TooManyAsks => {
                "5 runs wait for an answer already; answer one with chatrun -Go or -Refuse".into()
            }
            Refusal::NotAsked { seq, state } => {
                format!("run #{seq} is not waiting for an answer ({})", state.word())
            }
            Refusal::OnlyAsked(seq) => {
                format!("run #{seq} was only asked for; chatrun -Refuse {seq} refuses it")
            }
            Refusal::AskChanged => "the ask was changed since it was made; refused".into(),
            Refusal::NotYours => "started by the user; stop it with chatrun -Stop".into(),
            Refusal::StopFailed => "the run's process would not end; try again".into(),
        }
    }
}

/// What `chatqd run` was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cmd {
    Start {
        command: String,
        name: Option<String>,
        cwd: Option<String>,
    },
    List {
        all: bool,
        json: bool,
    },
    Stop(String),
    Wait(String),
    Go(String),
    Refuse(String),
    /// The supervisor of one run; `ps` is the hidden test seam for the end
    /// alert's PowerShell
    Held {
        id: String,
        ps: Option<String>,
    },
    Complete(String),
}

impl Cmd {
    /// Whether the version check applies. A live `held` must outlive a script
    /// update, and a tab completion prints no refusal.
    pub fn needs_version(&self) -> bool {
        !matches!(self, Cmd::Held { .. } | Cmd::Complete(_))
    }
}

const WORDS: [&str; 8] = [
    "start", "list", "stop", "wait", "go", "refuse", "held", "complete",
];
const REF_VARS: [&str; 5] = [
    "CHATQ_RUN_START",
    "CHATQ_RUN_STOP",
    "CHATQ_RUN_WAIT",
    "CHATQ_RUN_GO",
    "CHATQ_RUN_REFUSE",
];

/// The subcommand from `args` (what follows `run`) and the environment
/// (`var` reads one variable; an empty one is unset). `--root <dir>` is
/// chatqd's own and skipped.
pub fn parse(args: &[String], var: &dyn Fn(&str) -> Option<String>) -> Result<Cmd, Refusal> {
    let var = |n: &str| var(n).filter(|v| !v.is_empty());
    let flag = |n: &str| var(n).is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
    let mut rest: Vec<&str> = Vec::new();
    let mut it = args.iter().map(String::as_str);
    while let Some(a) = it.next() {
        if a == "--root" {
            it.next();
        } else if !a.starts_with("--root=") {
            rest.push(a);
        }
    }
    let Some((&word, rest)) = rest.split_first() else {
        return from_env(&var);
    };
    if !WORDS.contains(&word) {
        return Err(Refusal::Usage);
    }
    match word {
        "start" => {
            let (pos, opts) = options(rest, &["--name", "--cwd"])?;
            let command = pos.join(" ");
            if command.trim().is_empty() {
                return Err(Refusal::Usage);
            }
            Ok(Cmd::Start {
                command,
                name: opts[0].clone(),
                cwd: opts[1].clone(),
            })
        }
        "list" => {
            let (mut all, mut json) = (flag("CHATQ_RUN_ALL"), flag("CHATQ_RUN_JSON"));
            for a in rest {
                match *a {
                    "--all" => all = true,
                    "--json" => json = true,
                    _ => return Err(Refusal::Usage),
                }
            }
            Ok(Cmd::List { all, json })
        }
        "complete" => match rest {
            [] => Ok(Cmd::Complete(String::new())),
            [w] => Ok(Cmd::Complete((*w).into())),
            _ => Err(Refusal::Usage),
        },
        "held" => {
            let (pos, opts) = options(rest, &["--id", "--ps"])?;
            match (pos.is_empty(), opts[0].clone()) {
                (true, Some(id)) => Ok(Cmd::Held {
                    id,
                    ps: opts[1].clone(),
                }),
                _ => Err(Refusal::Usage),
            }
        }
        _ => match rest {
            [r] if !r.is_empty() => Ok(match word {
                "stop" => Cmd::Stop((*r).into()),
                "wait" => Cmd::Wait((*r).into()),
                "go" => Cmd::Go((*r).into()),
                _ => Cmd::Refuse((*r).into()),
            }),
            _ => Err(Refusal::Usage),
        },
    }
}

/// The subcommand when no word was given: the one of the five variables set.
fn from_env(var: &dyn Fn(&str) -> Option<String>) -> Result<Cmd, Refusal> {
    let set: Vec<(&str, String)> = REF_VARS
        .iter()
        .filter_map(|n| var(n).map(|v| (*n, v)))
        .collect();
    let [(name, value)] = set.as_slice() else {
        return Err(Refusal::Usage);
    };
    let value = value.clone();
    Ok(match *name {
        "CHATQ_RUN_START" => Cmd::Start {
            command: value,
            name: var("CHATQ_RUN_NAME"),
            cwd: var("CHATQ_RUN_CWD"),
        },
        "CHATQ_RUN_STOP" => Cmd::Stop(value),
        "CHATQ_RUN_WAIT" => Cmd::Wait(value),
        "CHATQ_RUN_GO" => Cmd::Go(value),
        _ => Cmd::Refuse(value),
    })
}

/// Words and `--name value` pairs: the words, and each wanted option's value
/// in the order given. An option of another name is a usage error.
fn options(args: &[&str], names: &[&str]) -> Result<(Vec<String>, Vec<Option<String>>), Refusal> {
    let mut words = Vec::new();
    let mut vals = vec![None; names.len()];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a.starts_with("--") {
            let at = names.iter().position(|n| n == a).ok_or(Refusal::Usage)?;
            vals[at] = Some((*it.next().ok_or(Refusal::Usage)?).to_string());
        } else {
            words.push((*a).to_string());
        }
    }
    Ok((words, vals))
}

/// The version check (decision 3): chatqd and the loader must be one
/// version. `loader` is what the loader says, None when it would not read.
pub fn version_refusal(this: &str, loader: Option<&str>) -> Option<Refusal> {
    (loader != Some(this)).then(|| Refusal::Version {
        loader: loader.map(str::to_string),
        this: this.into(),
    })
}

/// [version_refusal] against the loader in `p`'s root.
pub fn check_version(p: &Paths, this: &str) -> Option<Refusal> {
    version_refusal(this, read_loader_version(&p.loader()).as_deref())
}

/// `--root <dir>` (or `--root=<dir>`) among `args`, the last one given.
pub fn root_arg(args: &[String]) -> Option<String> {
    let mut root = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--root" {
            root = it.next().cloned();
        } else if let Some(v) = a.strip_prefix("--root=") {
            root = Some(v.to_string());
        }
    }
    root.filter(|r| !r.is_empty())
}

/// The root a chatqd lives in, for a call with no `--root` (the line a
/// background task runs, [text::wait_line](super::text::wait_line)):
/// `R/bin/<version or current>/<target>/chatqd.exe` is four steps below R, and
/// R is only taken when its loader is there.
pub fn root_of_exe(exe: &Path) -> Option<PathBuf> {
    let bin = exe.parent()?.parent()?.parent()?;
    let root = bin.parent()?;
    (bin.file_name()? == "bin" && Paths::new(&root.to_string_lossy()).loader().is_file())
        .then(|| root.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn go(args: &[&str], env: &[(&str, &str)]) -> Result<Cmd, Refusal> {
        let m: HashMap<String, String> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        parse(&args, &|n| m.get(n).cloned())
    }

    fn start(command: &str, name: Option<&str>, cwd: Option<&str>) -> Cmd {
        Cmd::Start {
            command: command.into(),
            name: name.map(Into::into),
            cwd: cwd.map(Into::into),
        }
    }

    #[test]
    fn an_explicit_word_wins_and_takes_its_argument_from_the_command_line() {
        assert_eq!(
            go(
                &[
                    "start",
                    "cargo test",
                    "--name",
                    "t",
                    "--cwd",
                    r"C:\x",
                    "--root",
                    r"C:\r"
                ],
                &[]
            ),
            Ok(start("cargo test", Some("t"), Some(r"C:\x")))
        );
        // words after the first are one command, a flag the run's own is not
        assert_eq!(
            go(&["--root", "R", "start", "sleep", "5"], &[]),
            Ok(start("sleep 5", None, None))
        );
        assert_eq!(
            go(&["wait", "3"], &[("CHATQ_RUN_STOP", "9")]),
            Ok(Cmd::Wait("3".into()))
        );
        assert_eq!(go(&["stop", "a b"], &[]), Ok(Cmd::Stop("a b".into())));
        assert_eq!(go(&["go", "#2"], &[]), Ok(Cmd::Go("#2".into())));
        assert_eq!(
            go(&["refuse", "x", "--root=R"], &[]),
            Ok(Cmd::Refuse("x".into()))
        );
        // the variables of a name and a cwd are for the forwarder's call alone
        assert_eq!(
            go(&["start", "x"], &[("CHATQ_RUN_NAME", "n")]),
            Ok(start("x", None, None))
        );
    }

    #[test]
    fn with_no_word_exactly_one_variable_picks_the_subcommand() {
        assert_eq!(
            go(
                &["--root", "R"],
                &[
                    ("CHATQ_RUN_START", "echo \"hi\" \\"),
                    ("CHATQ_RUN_NAME", "n"),
                    ("CHATQ_RUN_CWD", "")
                ]
            ),
            Ok(start("echo \"hi\" \\", Some("n"), None))
        );
        assert_eq!(
            go(&[], &[("CHATQ_RUN_STOP", "2")]),
            Ok(Cmd::Stop("2".into()))
        );
        assert_eq!(
            go(&[], &[("CHATQ_RUN_WAIT", "2")]),
            Ok(Cmd::Wait("2".into()))
        );
        assert_eq!(go(&[], &[("CHATQ_RUN_GO", "2")]), Ok(Cmd::Go("2".into())));
        assert_eq!(
            go(&[], &[("CHATQ_RUN_REFUSE", "2")]),
            Ok(Cmd::Refuse("2".into()))
        );
        // none, an empty one (a removed variable), or two
        assert_eq!(go(&[], &[]), Err(Refusal::Usage));
        assert_eq!(go(&[], &[("CHATQ_RUN_START", "")]), Err(Refusal::Usage));
        assert_eq!(
            go(&[], &[("CHATQ_RUN_START", "a"), ("CHATQ_RUN_STOP", "b")]),
            Err(Refusal::Usage)
        );
    }

    #[test]
    fn list_takes_its_flags_from_the_line_or_the_variables() {
        let l = |all, json| Ok(Cmd::List { all, json });
        assert_eq!(go(&["list"], &[]), l(false, false));
        assert_eq!(go(&["list", "--all", "--json"], &[]), l(true, true));
        assert_eq!(
            go(
                &["list"],
                &[("CHATQ_RUN_ALL", "True"), ("CHATQ_RUN_JSON", "False")]
            ),
            l(true, false)
        );
        assert_eq!(go(&["list", "--wat"], &[]), Err(Refusal::Usage));
    }

    #[test]
    fn held_and_complete() {
        assert_eq!(
            go(
                &["held", "--root", "R", "--id", "20261206-101500-a3f1"],
                &[]
            ),
            Ok(Cmd::Held {
                id: "20261206-101500-a3f1".into(),
                ps: None
            })
        );
        assert_eq!(
            go(&["held", "--id", "x", "--ps", "pwsh.exe"], &[]),
            Ok(Cmd::Held {
                id: "x".into(),
                ps: Some("pwsh.exe".into())
            })
        );
        assert_eq!(go(&["held"], &[]), Err(Refusal::Usage));
        assert_eq!(go(&["complete", "te"], &[]), Ok(Cmd::Complete("te".into())));
        assert_eq!(go(&["complete"], &[]), Ok(Cmd::Complete(String::new())));
        assert!(!Cmd::Complete(String::new()).needs_version());
        assert!(
            !Cmd::Held {
                id: "x".into(),
                ps: None
            }
            .needs_version()
        );
        assert!(Cmd::Stop("1".into()).needs_version());
    }

    #[test]
    fn bad_usage_is_usage() {
        for a in [
            &["nope"][..],
            &["start"],
            &["start", "--name", "x"],
            &["start", "x", "--name"],
            &["start", "x", "--wat", "1"],
            &["stop"],
            &["stop", "1", "2"],
            &["stop", ""],
            &["complete", "a", "b"],
        ] {
            assert_eq!(go(a, &[]), Err(Refusal::Usage), "{a:?}");
        }
    }

    #[test]
    fn the_version_must_be_the_loaders() {
        assert_eq!(version_refusal("1.3.36", Some("1.3.36")), None);
        let r = version_refusal("1.3.35", Some("1.3.36")).unwrap();
        assert_eq!(
            Reply::refused(&r),
            Reply::say(
                "runs need chatqd 1.3.36: this one is 1.3.35; run native\\stage.ps1",
                EXIT_REFUSED
            )
        );
        let r = version_refusal("1.3.35", None).unwrap();
        assert!(r.text().starts_with("runs need chatqd "), "{}", r.text());
        assert!(
            r.text()
                .ends_with("this one is 1.3.35; run native\\stage.ps1")
        );
    }

    #[test]
    fn a_refusal_is_one_line_and_usage_exits_64() {
        for r in [
            Refusal::WindowsOnly,
            Refusal::OneLine,
            Refusal::CwdInData,
            Refusal::NoRun("9".into()),
            Refusal::Busy,
            Refusal::TooManyAsks,
            Refusal::NotAsked {
                seq: 2,
                state: State::Running,
            },
            Refusal::OnlyAsked(3),
            Refusal::AskChanged,
            Refusal::NotYours,
            Refusal::StopFailed,
        ] {
            let t = r.text();
            assert!(!t.contains('\n') && !t.is_empty(), "{r:?}");
            assert_eq!(Reply::refused(&r), Reply::say(t, EXIT_REFUSED));
        }
        assert_eq!(
            Reply::refused(&Refusal::NoRun("9".into())).lines,
            ["no run 9"]
        );
        assert_eq!(Reply::refused(&Refusal::Usage).code, EXIT_USAGE);
        assert_eq!(
            Reply::refused(&Refusal::WindowsOnly).lines,
            ["runs are Windows only for now"]
        );
        assert_eq!(Reply::say("a", 0).render(), "a\n");
    }

    #[test]
    fn the_root_is_given_or_found_from_the_exe() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            root_arg(&a(&["wait", "x", "--root", "R"])).as_deref(),
            Some("R")
        );
        assert_eq!(root_arg(&a(&["--root=R2", "list"])).as_deref(), Some("R2"));
        assert_eq!(
            root_arg(&a(&["--root", "A", "--root", "B"])).as_deref(),
            Some("B")
        );
        assert_eq!(root_arg(&a(&["wait", "x"])), None);
        assert_eq!(root_arg(&a(&["--root", ""])), None);
        assert_eq!(root_arg(&a(&["--root"])), None);

        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-runs-cli/root-of-exe");
        let _ = std::fs::remove_dir_all(&d);
        let exe = d.join("bin").join("current").join("t").join("chatqd.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        // no loader yet: not a chatq root
        assert_eq!(root_of_exe(&exe), None);
        std::fs::write(Paths::new(&d.to_string_lossy()).loader(), "x").unwrap();
        assert_eq!(root_of_exe(&exe), Some(d.clone()));
        // a build folder is not under a `bin`
        assert_eq!(
            root_of_exe(&d.join("target").join("debug").join("chatqd.exe")),
            None
        );
        assert_eq!(root_of_exe(Path::new("chatqd.exe")), None);
    }
}
