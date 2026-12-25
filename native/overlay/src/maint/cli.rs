// The exe's verbs for programs (docs/maintenance-spec.md 4.4): `setup`,
// `backup` and `hook`, words no other mode of the exe takes (theirs all start
// with `--`). The callers are VS Code's palette, Claude Code's hook, the
// host's daily pass and the UAC child, each with stdio piped; nothing here is
// for a person at a terminal, and a verb never asks anything: no prompt, no
// `--yes`.
//
// The answer is JSON lines on stdout, the last the outcome, and an exit code:
// 0 done, 1 refused, 6 partly done, 64 usage. 3 is never used: rust-port-spec's
// stand-in reads 3 as "not mine".
//
// The dispatch is here; each verb of the spec's table is parsed here when the
// step that builds its operation lands. Step 3.1 brings `backup run`, step 4.2
// `setup elevated`, step 6.2 `hook wait` and `hook saver`; the rest of
// `setup`, `backup` and `hook` is usage until then. `backup set`, `backup
// list`, `setup apply` and `setup choose` are for the window, in-process, and
// are not on the command line.
//
// `hook wait` is Claude Code's PreToolUse hook (spec 8.2): its stdin is the
// hook's input, its stdout the hook's answer or nothing, and it exits 0
// whatever happens - a hook that cannot answer lets the call through.
//
// `setup elevated` is the UAC child (spec 5.5): it writes the registry and the
// services, so what it writes through is a seam ([Tools]) that a test replaces
// with a table and a log.

use std::ffi::OsString;
use std::io::{self, IsTerminal, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use serde_json::Value;

use super::env::Env;
use super::hook::{saver, wait};
use super::out::{self, JsonLines, Sink};
use super::run::Runner;
use super::setup::elevate;
use super::setup::privacy::{self, Machine, Writer};
use super::{backup, root, work};

/// Exit code of a command line the exe does not take.
pub const USAGE_CODE: i32 = 64;

pub const USAGE: &str = "usage: chatq-overlay is not run from a terminal; its setup, backup and hook words are for programs that pipe its stdio (see docs/maintenance-spec.md 4.4)";

/// Whether this run of the exe is one of ours (the arguments after the exe):
/// the first is exactly `setup`, `backup` or `hook`.
pub fn wants(argv: &[OsString]) -> bool {
    matches!(
        argv.first().and_then(|a| a.to_str()),
        Some("setup" | "backup" | "hook")
    )
}

/// What a verb works in: the root's [Env] for the `--root` given (or none),
/// or the refusal and its exit code. The real one is [real_env]; a test hands
/// its own, so no verb meets this PC's home.
pub type Resolve<'a> = &'a dyn Fn(Option<&Path>) -> Result<Env, (String, i32)>;

/// The root by spec 4.2 and its [Env] from the process. A `--root` that
/// holds no Chat Manager is usage (64); no home is a refusal (1).
fn real_env(flag: Option<&Path>) -> Result<Env, (String, i32)> {
    let exe = std::env::current_exe().map_err(|e| (format!("no exe path: {e}"), 1))?;
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let probe = Env::from_process(&exe_dir).map_err(|e| (e, 1))?;
    let root =
        root::find(flag, &exe, &probe.home, &probe.vscode_user).map_err(|e| (e, USAGE_CODE))?;
    Env::from_process(&root.dir).map_err(|e| (e, 1))
}

/// The root of the UAC child: the folder its parent named with `--root`,
/// whether or not a Chat Manager is installed there. On a PC with none (a bare
/// PC, the export's own folder) the parent's root holds no loader, yet the
/// child must still write its answer there; what makes the root safe is not a
/// loader but the folder checks of [elevate::run] (the stamp's folder must be
/// there, made by the parent, and no link on the way to it). No home is a
/// refusal (1), a root that is no folder is usage (64).
fn real_child_env(flag: Option<&Path>) -> Result<Env, (String, i32)> {
    let Some(root) = flag else {
        return Err(("no --root was given".into(), 1));
    };
    if !root.is_dir() {
        return Err((
            format!("--root {} is not a folder.", root.display()),
            USAGE_CODE,
        ));
    }
    Env::from_process(root).map_err(|e| (e, 1))
}

/// What a verb that writes the machine writes through: what it reads of it,
/// what it writes, the children it runs, and the plugin step of the token
/// saver's switch. The real ones are [real_tools]; a test hands a table and a
/// log, so no verb of a test meets this PC's registry or services, or starts
/// PowerShell.
pub struct Tools {
    pub machine: Box<dyn Machine>,
    pub writer: Box<dyn Writer>,
    pub runner: Box<dyn Runner>,
    pub plugin: Box<dyn saver::Plugin>,
}

/// How a verb gets its [Tools] for the root it works in.
pub type MakeTools<'a> = &'a dyn Fn(&Env) -> Tools;

/// This PC's registry, services and processes.
fn real_tools(env: &Env) -> Tools {
    Tools {
        machine: Box::new(privacy::System {
            home: env.home.clone(),
        }),
        writer: Box::new(privacy::SystemWriter),
        runner: Box::new(super::run::System::from_process()),
        plugin: Box::new(saver::PowerShell),
    }
}

/// The run: lines to `out`, the exit code returned. `stdin` is read only by
/// a verb whose caller pipes it (the hook's input); no verb of this step
/// does.
pub fn run(argv: &[OsString], stdin: &mut dyn Read, out: &mut dyn Write) -> i32 {
    run_with_roots(argv, stdin, out, &real_env, &real_child_env, &real_tools)
}

/// `setup elevated --root R --backup <stamp> <item>...` (spec 5.5): the child
/// the window's process starts through UAC. It answers in
/// `elevated-result.json`, not on stdout (it has none to give: ShellExecute
/// pipes nothing), so a refusal is a line of `data/logs/setup.log` and the
/// exit code (1 refused, 6 partly). A request is refused before any write
/// when its root is missing, its stamp is not `(import|apply)-<date>-<time>`,
/// a word names no machine item of the catalog, or the backup folder is
/// reached through a link.
fn elevated(rest: &[&str], resolve: Resolve, tools: MakeTools) -> i32 {
    let req = elevate::parse(rest);
    // an administrator's write never guesses its root
    let Some(root) = req.root.as_deref() else {
        return 1;
    };
    let env = match resolve(Some(root)) {
        Ok(e) => e,
        Err((_, code)) => return code,
    };
    let started = Instant::now();
    let t = tools(&env);
    let outcome = guarded_with(&env, "setup elevated", child_log, || {
        elevate::run(&env, &req, &*t.machine, &*t.writer, &*t.runner)
    });
    let code = out::exit_code(&outcome);
    // the operation's line; each item that did not go in has its own below. A
    // word of the command line is quoted in a refusal, so a line is one line.
    let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let took = started.elapsed().as_secs_f64();
    let mut text = format!(
        "{at}\tsetup elevated\t{}\texit {code}\t{took:.1}s\n",
        outcome["outcome"].as_str().unwrap_or("")
    );
    for f in outcome["failed"].as_array().into_iter().flatten().take(20) {
        text += &format!(
            "{at}\tsetup elevated\tnot applied: {}: {}\texit {code}\t0.0s\n",
            one_line(f["id"].as_str().unwrap_or("")),
            one_line(f["why"].as_str().unwrap_or(""))
        );
    }
    if let Some(why) = outcome["error"].as_str() {
        text += &format!(
            "{at}\tsetup elevated\trefused: {}\texit {code}\t0.0s\n",
            one_line(why)
        );
    }
    child_log(&env, &text);
    code
}

/// A word of a command line, or a system's message, as one field of a log
/// line: no tab or line break to start another.
fn one_line(s: &str) -> String {
    s.replace(['\n', '\r', '\t'], " ")
}

/// What `backup run` was given: `--quiet`, `--root R` or `--root=R`, nothing
/// else.
struct BackupRun {
    quiet: bool,
    root: Option<PathBuf>,
}

fn parse_backup_run(rest: &[&str]) -> Option<BackupRun> {
    let mut a = BackupRun {
        quiet: false,
        root: None,
    };
    let mut it = rest.iter();
    while let Some(w) = it.next() {
        if *w == "--quiet" {
            a.quiet = true;
        } else if *w == "--root" {
            a.root = Some(PathBuf::from(it.next()?));
        } else {
            a.root = Some(PathBuf::from(w.strip_prefix("--root=")?));
        }
    }
    Some(a)
}

/// `--root R` or `--root=R` and nothing else: Some of the root given (None
/// when there is none), or None for a word that is neither.
fn parse_root(rest: &[&str]) -> Option<Option<PathBuf>> {
    let mut root = None;
    let mut it = rest.iter();
    while let Some(w) = it.next() {
        let v: &str = if *w == "--root" {
            it.next()?
        } else {
            w.strip_prefix("--root=")?
        };
        root = Some(PathBuf::from(v));
    }
    Some(root)
}

/// `hook wait [--root R]` (spec 8.2): the hook's answer, or nothing. A root
/// that is not found, a word it does not know and a panic all end as nothing
/// printed and exit 0: the hook never blocks a call on its own trouble.
fn hook_wait(rest: &[&str], stdin: &mut dyn Read, resolve: Resolve, sink: &mut dyn Sink) -> i32 {
    let Some(root) = parse_root(rest) else {
        return 0;
    };
    let Ok(env) = resolve(root.as_deref()) else {
        return 0;
    };
    let answer = catch_unwind(AssertUnwindSafe(|| wait::run(&env, stdin))).unwrap_or(None);
    if let Some(v) = answer {
        sink.emit(v);
    }
    0
}

/// Drops the progress lines: `--quiet`'s answer is the outcome alone.
struct Quiet<'a>(&'a mut dyn Sink);

impl Sink for Quiet<'_> {
    fn emit(&mut self, line: Value) {
        if out::is_outcome(&line) {
            self.0.emit(line);
        }
    }
}

/// `text` appended to `data/logs/setup.log`.
fn plain_log(env: &Env, text: &str) {
    work::append(&env.data().join("logs").join("setup.log"), text);
}

/// [plain_log] for the administrator's child: nothing is written when `data`,
/// `data\logs` or the log itself is a link or junction, so the write cannot be
/// aimed elsewhere (spec 5.5).
fn child_log(env: &Env, text: &str) {
    let logs = env.data().join("logs");
    if [env.data(), logs.clone(), logs.join("setup.log")]
        .iter()
        .all(|p| elevate::no_link(p))
    {
        plain_log(env, text);
    }
}

/// One line of `data/logs/setup.log` for an operation (spec 4.5): what it
/// was, how it ended, the exit code and the time taken; one more for each
/// failed file, by its path and the system's words, never a file's content.
fn log_op(env: &Env, op: &str, outcome: &Value, code: i32, took: f64) {
    let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    let word = outcome["outcome"].as_str().unwrap_or("");
    let mut text = format!("{at}\t{op}\t{word}\texit {code}\t{took:.1}s\n");
    for f in outcome["failed"].as_array().into_iter().flatten().take(20) {
        text += &format!(
            "{at}\t{op}\tfailed: {}: {}\texit {code}\t{took:.1}s\n",
            f["path"].as_str().unwrap_or(""),
            f["why"].as_str().unwrap_or("")
        );
    }
    plain_log(env, &text);
}

/// What the last panic said and where, written by the hook [main] installs
/// (that hook says nothing to stderr, spec 4.4); empty when none is set.
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

/// `f` run so that a panic in it ends as an outcome and a line of
/// `data/logs/setup.log` (spec 4.4), not as exit 101 with nothing said.
fn guarded(env: &Env, op: &str, f: impl FnOnce() -> Value) -> Value {
    guarded_with(env, op, plain_log, f)
}

/// [guarded] with the log it writes to: the child's is [child_log].
fn guarded_with(env: &Env, op: &str, log: fn(&Env, &str), f: impl FnOnce() -> Value) -> Value {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(payload) => {
            let mut said =
                std::mem::take(&mut *LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner()));
            if said.is_empty() {
                said = payload
                    .downcast_ref::<&str>()
                    .map(|s| (*s).to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "a panic".to_string());
            }
            let said = said.replace(['\n', '\r', '\t'], " ");
            let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
            log(env, &format!("{at}\t{op}\tpanic: {said}\texit 1\t0.0s\n"));
            out::refused("The task stopped unexpectedly; see data\\logs\\setup.log")
        }
    }
}

/// [run] over any root lookup.
#[cfg(test)]
pub fn run_with(
    argv: &[OsString],
    stdin: &mut dyn Read,
    out: &mut dyn Write,
    resolve: Resolve,
    tools: MakeTools,
) -> i32 {
    run_with_roots(argv, stdin, out, resolve, resolve, tools)
}

/// [run_with] with the lookup of the UAC child's root apart from the other
/// verbs' ([real_child_env]): the child needs no Chat Manager at its root.
pub fn run_with_roots(
    argv: &[OsString],
    stdin: &mut dyn Read,
    out: &mut dyn Write,
    resolve: Resolve,
    child_root: Resolve,
    tools: MakeTools,
) -> i32 {
    let mut sink = JsonLines::new(out);
    let words: Vec<&str> = argv.iter().filter_map(|a| a.to_str()).collect();
    if let ["hook", "wait", rest @ ..] = words.as_slice() {
        return hook_wait(rest, stdin, resolve, &mut sink);
    }
    if let ["hook", "saver", mode @ ("off" | "warn" | "deny"), rest @ ..] = words.as_slice()
        && let Some(root) = parse_root(rest)
    {
        let env = match resolve(root.as_deref()) {
            Ok(e) => e,
            Err((why, code)) => {
                sink.emit(out::refused(&why));
                return code;
            }
        };
        let started = Instant::now();
        let t = tools(&env);
        let op = format!("hook saver {mode}");
        let outcome = guarded(&env, &op, || saver::set(&env, mode, &*t.plugin, &mut sink));
        let code = out::exit_code(&outcome);
        log_op(&env, &op, &outcome, code, started.elapsed().as_secs_f64());
        sink.emit(outcome);
        return code;
    }
    if let ["setup", "elevated", rest @ ..] = words.as_slice() {
        return elevated(rest, child_root, tools);
    }
    if let ["backup", "run", rest @ ..] = words.as_slice()
        && let Some(a) = parse_backup_run(rest)
    {
        let env = match resolve(a.root.as_deref()) {
            Ok(e) => e,
            Err((why, code)) => {
                sink.emit(out::refused(&why));
                return code;
            }
        };
        let started = Instant::now();
        let outcome = guarded(&env, "backup run", || {
            if a.quiet {
                backup::pass::run(&env, &mut Quiet(&mut sink))
            } else {
                backup::pass::run(&env, &mut sink)
            }
        });
        let code = out::exit_code(&outcome);
        log_op(
            &env,
            "backup run",
            &outcome,
            code,
            started.elapsed().as_secs_f64(),
        );
        sink.emit(outcome);
        return code;
    }
    sink.emit(usage());
    USAGE_CODE
}

/// The outcome of a command line that is no verb: a refusal whose error is
/// the usage line, with exit 64 where [out::exit_code] would say 1.
fn usage() -> Value {
    out::refused(USAGE)
}

/// What a verb may read: the pipe its starter gave it, or nothing at all if
/// that is a console, so a verb never waits on a person.
fn input(is_terminal: bool) -> Box<dyn Read> {
    if is_terminal {
        Box::new(io::empty())
    } else {
        Box::new(io::stdin())
    }
}

/// `run` for the real exe, on its stdin and stdout.
pub fn main(argv: &[OsString]) -> i32 {
    // a panic is said in setup.log by [guarded], not on stderr
    std::panic::set_hook(Box::new(|info| {
        *LAST_PANIC.lock().unwrap_or_else(|e| e.into_inner()) = info.to_string();
    }));
    let mut stdin = input(io::stdin().is_terminal());
    let stdout = io::stdout();
    let mut lock = stdout.lock();
    run(argv, &mut stdin, &mut lock)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    /// The lines and the code of one run, over a stdin that fails the test
    /// if anything reads it, and a root lookup that finds no root: a test
    /// never meets this PC's home.
    fn go(words: &[&str]) -> (Vec<Value>, i32) {
        go_in(words, &|_| {
            Err(("no root in this test".to_string(), USAGE_CODE))
        })
    }

    fn go_in(words: &[&str], resolve: Resolve) -> (Vec<Value>, i32) {
        go_with(words, resolve, &|_| {
            panic!("a test built the real registry writer")
        })
    }

    fn go_with(words: &[&str], resolve: Resolve, tools: MakeTools) -> (Vec<Value>, i32) {
        struct NoRead;
        impl Read for NoRead {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("a verb read its stdin");
            }
        }
        let mut buf = Vec::new();
        let code = run_with(&argv(words), &mut NoRead, &mut buf, resolve, tools);
        let lines = String::from_utf8(buf)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        (lines, code)
    }

    #[test]
    fn wants_only_setup_backup_and_hook_first() {
        for first in ["setup", "backup", "hook"] {
            assert!(wants(&argv(&[first])), "{first}");
            assert!(wants(&argv(&[first, "export", "--plan"])), "{first}");
        }
        for first in [
            "--version",
            "--sums",
            "--skin-import",
            "--show-it",
            "--host",
            "--settings",
            "--setup",
            "Setup",
            "HOOK",
            "setups",
            "",
            r"C:\Users\x\data",
        ] {
            assert!(!wants(&argv(&[first, "setup"])), "{first}");
        }
        // setup anywhere but first is not ours, and no arguments at all
        assert!(!wants(&argv(&["--root", "R", "setup"])));
        assert!(!wants(&[]));
        // a first word that is not UTF-8
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            assert!(!wants(&[OsString::from_wide(&[0xD800, 0x0073])]));
        }
    }

    #[test]
    fn other_command_lines_are_usage() {
        for words in [
            vec!["setup"],
            vec!["setup", "export"],
            vec!["setup", "nonsense", "--root", "R"],
            // backup set and list are the window's, not a program's
            vec!["backup"],
            vec!["backup", "set", "--daily", "on"],
            vec!["backup", "list"],
            vec!["backup", "run", "--nonsense"],
            vec!["backup", "run", "--root"],
            vec!["backup", "restore", "--all"],
            vec!["hook"],
            vec!["hook", "nonsense"],
            vec!["hook", "saver"],
            vec!["hook", "saver", "maybe"],
            vec!["hook", "saver", "Deny"],
            vec!["hook", "saver", "deny", "--nonsense"],
            vec!["hook", "saver", "deny", "--root"],
        ] {
            let (lines, code) = go(&words);
            assert_eq!(code, USAGE_CODE, "{words:?}");
            assert_eq!(lines.len(), 1, "{words:?}");
            assert_eq!(lines[0]["outcome"], "refused");
            assert!(lines[0]["error"].as_str().unwrap().starts_with("usage:"));
        }
    }

    #[test]
    fn exit_codes_are_0_1_6_64_never_3() {
        // the command line's own: usage is 64, and the outcome codes are the
        // ones out.rs gives
        assert_eq!(USAGE_CODE, 64);
        let mut seen = std::collections::BTreeSet::new();
        for o in [
            "plan",
            "exported",
            "partly",
            "refused",
            "changed",
            "cancelled",
        ] {
            seen.insert(out::exit_code(&serde_json::json!({ "outcome": o })));
        }
        seen.insert(USAGE_CODE);
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [0, 1, 6, 64]);
    }

    #[test]
    fn json_last_line_has_the_outcome() {
        let (lines, _) = go(&["setup", "export"]);
        assert!(out::is_outcome(lines.last().unwrap()));
        // every line is one object; none is a bare string or an array
        assert!(lines.iter().all(Value::is_object));
    }

    #[test]
    fn a_verb_never_reads_a_console() {
        // `go` panics if the run reads its stdin: no verb here does
        go(&["hook", "wait"]);
        go(&["hook", "saver", "deny"]);
        go(&["backup", "run"]);
        go(&["backup", "run", "--quiet", "--root", "R"]);
        // and the exe's own stdin choice: a console is never read, a pipe is
        let mut text = String::new();
        input(true).read_to_string(&mut text).unwrap();
        assert!(text.is_empty());
    }
    /// A root of a test's own: `Env::under` a fixture home.
    fn fixture(name: &str) -> Env {
        let base = crate::maint::scratch("cli", name);
        Env::under(&base.join("home"), &base.join("root"))
    }

    fn with_a_chat(env: &Env) {
        let t = env.claude.join("projects").join("c---app").join("a.jsonl");
        std::fs::create_dir_all(t.parent().unwrap()).unwrap();
        std::fs::write(t, "{}\n").unwrap();
    }

    #[test]
    fn backup_run_answers_one_outcome_line() {
        let env = fixture("run");
        with_a_chat(&env);
        let root = env.root.clone();
        let (lines, code) = go_in(
            &["backup", "run", "--root", &root.to_string_lossy()],
            &|r| {
                assert_eq!(r, Some(root.as_path()));
                Ok(env.clone())
            },
        );
        assert_eq!(code, 0, "{lines:?}");
        // progress, then the outcome last
        assert_eq!(lines[0]["kind"], "step");
        let o = lines.last().unwrap();
        assert!(out::is_outcome(o));
        assert_eq!(o["outcome"], "backedUp");
        assert_eq!(
            (o["copied"].as_u64(), o["gone"].as_u64()),
            (Some(1), Some(0))
        );
        assert_eq!(lines.iter().filter(|l| out::is_outcome(l)).count(), 1);
        // the `--root=R` form reads the same
        let (lines, code) = go_in(
            &["backup", "run", &format!("--root={}", root.display())],
            &|r| {
                assert_eq!(r, Some(root.as_path()));
                Ok(env.clone())
            },
        );
        assert_eq!(
            (code, lines.last().unwrap()["outcome"].as_str()),
            (0, Some("backedUp"))
        );
        // and one line is in the log, with the exit code
        let log = std::fs::read_to_string(env.data().join("logs").join("setup.log")).unwrap();
        let first = log.lines().next().unwrap();
        assert!(
            first.contains("\tbackup run\tbackedUp\texit 0\t"),
            "{first}"
        );
    }

    /// [go_with] over a stdin of the test's own.
    fn go_stdin(
        words: &[&str],
        input: &[u8],
        resolve: Resolve,
        tools: MakeTools,
    ) -> (Vec<Value>, i32) {
        let mut buf = Vec::new();
        let mut stdin: &[u8] = input;
        let code = run_with(&argv(words), &mut stdin, &mut buf, resolve, tools);
        let lines = String::from_utf8(buf)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        (lines, code)
    }

    fn choose(env: &Env, mode: &str) {
        let file = env.setup_dir().join("choices.json");
        chatq_core::setupchoices::update(&file, |c| c.token_saver = mode.into()).unwrap();
    }

    /// A Monitor call: stopped whenever the saver is on.
    const MONITOR: &[u8] = br#"{"tool_name":"Monitor","tool_input":{"command":"watch it"}}"#;

    fn no_tools(_: &Env) -> Tools {
        panic!("a hook wait asked for the machine's tools")
    }

    /// Tools whose plugin step is `fake`, over a table that is never written.
    fn tools_with(fake: &Rc<saver::Fake>) -> Tools {
        Tools {
            machine: Box::new(Shared(Rc::new(Rig::new(Table::default())))),
            writer: Box::new(Shared(Rc::new(Rig::new(Table::default())))),
            runner: Box::new(crate::maint::run::Fake::new(&[])),
            plugin: Box::new(Rc::clone(fake)),
        }
    }

    #[test]
    fn hook_wait_answers_the_deny_in_one_line_and_exits_0() {
        let env = fixture("wait-deny");
        choose(&env, "deny");
        let root = env.root.clone();
        let (lines, code) = go_stdin(
            &["hook", "wait", "--root", &root.to_string_lossy()],
            MONITOR,
            &|r| {
                assert_eq!(r, Some(root.as_path()));
                Ok(env.clone())
            },
            &no_tools,
        );
        assert_eq!(code, 0);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let o = lines[0]["hookSpecificOutput"].as_object().unwrap();
        assert_eq!(o["hookEventName"], "PreToolUse");
        assert_eq!(o["permissionDecision"], "deny");
        // no setup.log line: a hook call is not an operation of the window's
        assert!(!env.data().join("logs").join("setup.log").exists());
    }

    #[test]
    fn hook_wait_says_nothing_and_exits_0_whatever_goes_wrong() {
        let env = fixture("wait-quiet");
        // the saver off
        choose(&env, "off");
        let (lines, code) = go_stdin(&["hook", "wait"], MONITOR, &|_| Ok(env.clone()), &no_tools);
        assert_eq!((lines.len(), code), (0, 0));
        // a root that is not found, and a word the verb does not know: the
        // input is not even read (go's stdin fails the test if it is)
        let (lines, code) = go(&["hook", "wait", "--root", "R"]);
        assert_eq!((lines.len(), code), (0, 0));
        let (lines, code) = go_in(&["hook", "wait", "--nonsense"], &|_| Ok(env.clone()));
        assert_eq!((lines.len(), code), (0, 0));
        // input that is no JSON, empty input, another tool
        choose(&env, "deny");
        for input in [
            &b"not json"[..],
            b"",
            br#"{"tool_name":"Read","tool_input":{}}"#,
        ] {
            let (lines, code) = go_stdin(&["hook", "wait"], input, &|_| Ok(env.clone()), &no_tools);
            assert_eq!((lines.len(), code), (0, 0), "{input:?}");
        }
    }

    #[test]
    fn hook_saver_answers_progress_then_the_outcome_and_logs_it() {
        let env = fixture("saver-ok");
        let root = env.root.clone();
        let fake = Rc::new(saver::Fake::ok("installed"));
        let (lines, code) = go_with(
            &["hook", "saver", "deny", "--root", &root.to_string_lossy()],
            &|r| {
                assert_eq!(r, Some(root.as_path()));
                Ok(env.clone())
            },
            &|_| tools_with(&fake),
        );
        assert_eq!(code, 0, "{lines:?}");
        assert_eq!(fake.calls(), 1);
        assert_eq!(lines.iter().filter(|l| out::is_outcome(l)).count(), 1);
        let o = lines.last().unwrap();
        assert_eq!(o["outcome"], "saver");
        assert_eq!(
            (o["mode"].as_str(), o["plugin"].as_str()),
            (Some("deny"), Some("installed"))
        );
        assert!(lines[..lines.len() - 1].iter().all(|l| l["kind"] == "step"));
        let first = log_of(&env).lines().next().unwrap().to_string();
        assert!(
            first.contains("\thook saver deny\tsaver\texit 0\t"),
            "{first}"
        );
    }

    #[test]
    fn hook_saver_exits_1_when_the_step_failed_and_the_choice_stays() {
        let env = fixture("saver-refused");
        let fake = Rc::new(saver::Fake::new(Err(
            "the PowerShell step exited 1 with no answer".into(),
        )));
        let (lines, code) = go_with(
            &["hook", "saver", "warn"],
            &|r| {
                assert_eq!(r, None);
                Ok(env.clone())
            },
            &|_| tools_with(&fake),
        );
        assert_eq!(code, 1, "{lines:?}");
        let o = lines.last().unwrap();
        assert_eq!(
            (o["outcome"].as_str(), o["plugin"].as_str()),
            (Some("refused"), Some("failed"))
        );
        assert_eq!(
            chatq_core::setupchoices::read(&env.setup_dir().join("choices.json")).token_saver,
            "warn"
        );
        assert!(log_of(&env).contains("\thook saver warn\trefused\texit 1\t"));
    }

    #[test]
    fn hook_saver_refuses_a_root_it_cannot_find_with_the_roots_code() {
        let (lines, code) = go_in(&["hook", "saver", "off"], &|_| Err(("no home".into(), 1)));
        assert_eq!((lines.len(), code), (1, 1));
        assert_eq!(lines[0]["error"], "no home");
        let (_, code) = go_in(&["hook", "saver", "off"], &|_| {
            Err(("no Chat Manager there".into(), USAGE_CODE))
        });
        assert_eq!(code, USAGE_CODE);
    }

    #[test]
    fn a_panic_in_a_verb_is_a_line_of_setup_log_and_a_refused_outcome() {
        let env = fixture("panic");
        let o = guarded(&env, "backup run", || panic!("slice on a boundary"));
        assert_eq!(o["outcome"], "refused");
        assert!(o["error"].as_str().unwrap().contains("setup.log"), "{o}");
        assert_eq!(out::exit_code(&o), 1);
        let log = std::fs::read_to_string(env.data().join("logs").join("setup.log")).unwrap();
        assert!(
            log.contains("\tbackup run\tpanic: slice on a boundary\texit 1\t"),
            "{log}"
        );
        // no panic: the answer is the closure's
        let o = guarded(
            &env,
            "backup run",
            || serde_json::json!({"outcome": "backedUp"}),
        );
        assert_eq!(o["outcome"], "backedUp");
    }

    #[test]
    fn backup_run_quiet_says_only_the_outcome() {
        let env = fixture("quiet");
        with_a_chat(&env);
        let (lines, code) = go_in(&["backup", "run", "--quiet"], &|r| {
            assert_eq!(r, None);
            Ok(env.clone())
        });
        assert_eq!(code, 0);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0]["outcome"], "backedUp");
    }

    #[test]
    fn backup_run_refuses_with_the_roots_words_and_code() {
        // a --root without a Chat Manager is usage (64), as spec 4.2 has it
        let base = crate::maint::scratch("cli", "no-loader");
        let (lines, code) = go_in(
            &["backup", "run", "--root", &base.to_string_lossy()],
            &real_env,
        );
        assert_eq!(code, USAGE_CODE);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["outcome"], "refused");
        assert!(
            lines[0]["error"]
                .as_str()
                .unwrap()
                .contains("holds no Chat Manager")
        );
        // a lookup with no home is 1
        let (lines, code) = go_in(&["backup", "run"], &|_| Err(("no home".into(), 1)));
        assert_eq!((code, lines[0]["error"].as_str()), (1, Some("no home")));
    }

    // ---- setup elevated ---------------------------------------------------

    use crate::maint::setup::privacy::fake::{Rig, Table};
    use crate::maint::setup::privacy::{Hive, Svc, Val, Want};
    use std::rc::Rc;

    /// One table and log, seen as the verb's machine and its writer.
    struct Shared(Rc<Rig>);

    impl Machine for Shared {
        fn reg(&self, h: Hive, k: &str, n: &str) -> Option<Val> {
            self.0.reg(h, k, n)
        }
        fn service(&self, n: &str) -> Svc {
            self.0.service(n)
        }
        fn pio_telemetry_off(&self) -> Option<bool> {
            self.0.pio_telemetry_off()
        }
    }

    impl Writer for Shared {
        fn set_reg(&self, h: Hive, k: &str, n: &str, w: Want) -> Result<(), String> {
            self.0.set_reg(h, k, n, w)
        }
        fn disable_service(&self, n: &str) -> Result<(), String> {
            self.0.disable_service(n)
        }
        fn broadcast_env(&self) {
            self.0.broadcast_env()
        }
    }

    const STAMP: &str = "apply-20261216-101500";

    /// A root and home, and the backup folder the parent makes before it
    /// asks for UAC.
    fn with_backup_folder(name: &str) -> Env {
        let env = fixture(name);
        std::fs::create_dir_all(env.backups_dir().join(STAMP)).unwrap();
        env
    }

    /// An elevated run over a table: its lines, code and the table.
    fn elevated_run(env: &Env, words: &[&str]) -> (Vec<Value>, i32, Rc<Rig>) {
        let rig = Rc::new(Rig::new(Table::default()));
        let given = Rc::clone(&rig);
        let (lines, code) = go_with(words, &|_| Ok(env.clone()), &move |_| Tools {
            machine: Box::new(Shared(Rc::clone(&given))),
            writer: Box::new(Shared(Rc::clone(&given))),
            runner: Box::new(crate::maint::run::Fake::new(&[])),
            plugin: Box::new(saver::Fake::ok("never asked")),
        });
        (lines, code, rig)
    }

    fn log_of(env: &Env) -> String {
        std::fs::read_to_string(env.data().join("logs").join("setup.log")).unwrap_or_default()
    }

    #[test]
    fn the_elevated_verb_writes_machine_items_and_answers_in_its_file_alone() {
        let env = with_backup_folder("elev-ok");
        let root = env.root.to_string_lossy().into_owned();
        let (lines, code, rig) = elevated_run(
            &env,
            &[
                "setup", "elevated", "--root", &root, "--backup", STAMP, "location",
            ],
        );
        // nothing on stdout: its answer is the file
        assert_eq!((lines.len(), code), (0, 0), "{lines:?}");
        assert!(
            rig.log.borrow().iter().any(|l| l.starts_with(r"set HKLM\")),
            "{:?}",
            rig.log.borrow()
        );
        let file = env.backups_dir().join(STAMP).join(elevate::RESULT);
        let doc: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(doc["items"][0]["id"], "location");
        assert!(log_of(&env).contains("\tsetup elevated\tapplied\texit 0\t"));
        // the `--root=R` and `--backup=S` forms read the same
        let env = with_backup_folder("elev-eq");
        let root = format!("--root={}", env.root.display());
        let (_, code, rig) = elevated_run(
            &env,
            &[
                "setup",
                "elevated",
                &root,
                &format!("--backup={STAMP}"),
                "location",
            ],
        );
        assert_eq!(code, 0);
        assert!(!rig.log.borrow().is_empty());
    }

    #[test]
    fn the_elevated_verb_refuses_what_is_not_the_catalog_before_any_write() {
        let env = with_backup_folder("elev-refuse");
        let root = env.root.to_string_lossy().into_owned();
        for words in [
            // one good id with another that is not an item
            vec![
                "setup", "elevated", "--root", &root, "--backup", STAMP, "location", "bogus",
            ],
            vec![
                "setup", "elevated", "--root", &root, "--backup", STAMP, "location", "--wat",
            ],
            // a user item
            vec![
                "setup",
                "elevated",
                "--root",
                &root,
                "--backup",
                STAMP,
                "advertising-id",
            ],
            // a stamp that is not one
            vec![
                "setup", "elevated", "--root", &root, "--backup", r"..\..\x", "location",
            ],
            vec![
                "setup",
                "elevated",
                "--root",
                &root,
                "--backup",
                "undo-20261216-101500",
                "location",
            ],
            // no stamp, no item
            vec!["setup", "elevated", "--root", &root, "location"],
            vec!["setup", "elevated", "--root", &root, "--backup", STAMP],
        ] {
            let (lines, code, rig) = elevated_run(&env, &words);
            assert_eq!((lines.len(), code), (0, 1), "{words:?}");
            assert!(
                rig.log.borrow().is_empty(),
                "{words:?}: {:?}",
                rig.log.borrow()
            );
        }
        assert!(!env.backups_dir().join(STAMP).join(elevate::RESULT).exists());
        // each refusal says why in setup.log
        let log = log_of(&env);
        assert!(log.contains("refused: \"bogus\" is not an item"), "{log}");
        // and a root is required: none is guessed (nothing is even resolved)
        let (lines, code) = go_with(
            &["setup", "elevated", "--backup", STAMP, "location"],
            &|_| panic!("resolved a root that was not given"),
            &|_| panic!("built the real writer"),
        );
        assert_eq!((lines.len(), code), (0, 1));
    }

    #[test]
    fn the_elevated_verb_exits_6_when_an_item_did_not_go_in() {
        let env = with_backup_folder("elev-partly");
        let root = env.root.to_string_lossy().into_owned();
        let rig = Rc::new(Rig::new(Table::default()));
        rig.deny.borrow_mut().push("Value".into());
        let given = Rc::clone(&rig);
        let (_, code) = go_with(
            &[
                "setup", "elevated", "--root", &root, "--backup", STAMP, "location",
            ],
            &|_| Ok(env.clone()),
            &move |_| Tools {
                machine: Box::new(Shared(Rc::clone(&given))),
                writer: Box::new(Shared(Rc::clone(&given))),
                runner: Box::new(crate::maint::run::Fake::new(&[])),
                plugin: Box::new(saver::Fake::ok("never asked")),
            },
        );
        assert_eq!(code, 6);
        let log = log_of(&env);
        assert!(log.contains("\tsetup elevated\tpartly\texit 6\t"), "{log}");
        assert!(
            log.contains("not applied: location: Value: Access is denied."),
            "{log}"
        );
    }

    /// `elevated_run` with the child's real root lookup ([real_child_env]),
    /// over a table: a root with no Chat Manager in it is the bare PC's.
    fn elevated_run_bare(words: &[&str]) -> (Vec<Value>, i32, Rc<Rig>) {
        let rig = Rc::new(Rig::new(Table::default()));
        let given = Rc::clone(&rig);
        let mut buf = Vec::new();
        struct NoRead;
        impl Read for NoRead {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("a verb read its stdin");
            }
        }
        let code = run_with_roots(
            &argv(words),
            &mut NoRead,
            &mut buf,
            &|_| panic!("a verb other than the child looked for a root"),
            &real_child_env,
            &move |_| Tools {
                machine: Box::new(Shared(Rc::clone(&given))),
                writer: Box::new(Shared(Rc::clone(&given))),
                runner: Box::new(crate::maint::run::Fake::new(&[])),
                plugin: Box::new(saver::Fake::ok("never asked")),
            },
        );
        (Vec::new(), code, rig)
    }

    #[test]
    fn the_elevated_verb_works_in_a_root_with_no_chat_manager_in_it() {
        // a bare PC: the export's own folder is the root, and holds no loader
        let env = with_backup_folder("elev-bare");
        assert!(!env.paths().loader().is_file());
        let root = env.root.to_string_lossy().into_owned();
        let (_, code, rig) = elevated_run_bare(&[
            "setup", "elevated", "--root", &root, "--backup", STAMP, "location",
        ]);
        assert_eq!(code, 0, "{}", log_of(&env));
        assert!(
            rig.log.borrow().iter().any(|l| l.starts_with(r"set HKLM\")),
            "{:?}",
            rig.log.borrow()
        );
        assert!(
            env.backups_dir()
                .join(STAMP)
                .join(elevate::RESULT)
                .is_file()
        );
        // what is not a folder is usage, and nothing is written
        let nowhere = env.root.join("not-there");
        let (_, code, rig) = elevated_run_bare(&[
            "setup",
            "elevated",
            "--root",
            &nowhere.to_string_lossy(),
            "--backup",
            STAMP,
            "location",
        ]);
        assert_eq!(code, USAGE_CODE);
        assert!(rig.log.borrow().is_empty());
        // and a root with no backup folder made by a parent is still refused
        let bare = crate::maint::scratch("cli", "elev-bare-empty");
        let (_, code, rig) = elevated_run_bare(&[
            "setup",
            "elevated",
            "--root",
            &bare.to_string_lossy(),
            "--backup",
            STAMP,
            "location",
        ]);
        assert_eq!(code, 1);
        assert!(rig.log.borrow().is_empty());
    }

    /// A junction `link` to `target` (`mklink /J`, no privilege needed).
    fn junction(link: &Path, target: &Path) -> bool {
        std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn the_elevated_verb_never_logs_through_a_link_and_a_line_is_one_line() {
        // data\logs is a junction to somewhere else: the child writes there
        // nothing, but still does its work
        let env = with_backup_folder("elev-log-link");
        let root = env.root.to_string_lossy().into_owned();
        let elsewhere = env.root.parent().unwrap().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        assert!(junction(&env.data().join("logs"), &elsewhere));
        let (_, code, rig) = elevated_run(
            &env,
            &[
                "setup", "elevated", "--root", &root, "--backup", STAMP, "location",
            ],
        );
        assert_eq!(code, 0);
        assert!(!rig.log.borrow().is_empty());
        assert!(
            std::fs::read_dir(&elsewhere).unwrap().next().is_none(),
            "nothing was appended through the junction"
        );
        // a word of the command line with a line break in it cannot start
        // another line of the log
        let env = with_backup_folder("elev-log-forge");
        let root = env.root.to_string_lossy().into_owned();
        let (_, code, _) = elevated_run(
            &env,
            &[
                "setup",
                "elevated",
                "--root",
                &root,
                "--backup",
                STAMP,
                "location",
                "x\nforged\tline",
            ],
        );
        assert_eq!(code, 1);
        let log = log_of(&env);
        assert!(log.contains("refused: "), "{log}");
        assert!(
            log.lines().all(|l| l.starts_with("20")),
            "every line is a line the child wrote: {log}"
        );
    }

    #[test]
    fn backup_run_exits_1_when_refused_and_6_when_partly() {
        let env = fixture("codes");
        with_a_chat(&env);
        // a pass already holds the folder: refused, 1
        let dir = env.backups_dir().join("history");
        std::fs::create_dir_all(&dir).unwrap();
        let held = chatq_core::fsx::try_lock(&dir.join(".backup.lock")).unwrap();
        let (lines, code) = go_in(&["backup", "run"], &|_| Ok(env.clone()));
        assert_eq!(
            (code, lines.last().unwrap()["outcome"].as_str()),
            (1, Some("refused"))
        );
        drop(held);
        // one file held with no sharing: partly, 6, the failure listed
        use std::os::windows::fs::OpenOptionsExt;
        let t = env.claude.join("projects").join("c---app").join("b.jsonl");
        std::fs::write(&t, "x").unwrap();
        let _hold = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&t)
            .unwrap();
        let (lines, code) = go_in(&["backup", "run", "--quiet"], &|_| Ok(env.clone()));
        let o = lines.last().unwrap();
        assert_eq!((code, o["outcome"].as_str()), (6, Some("partly")));
        assert_eq!(o["failed"][0]["path"], "claude/projects/c---app/b.jsonl");
        let log = std::fs::read_to_string(env.data().join("logs").join("setup.log")).unwrap();
        assert!(
            log.contains("\tbackup run\tfailed: claude/projects/c---app/b.jsonl: "),
            "{log}"
        );
    }
}
