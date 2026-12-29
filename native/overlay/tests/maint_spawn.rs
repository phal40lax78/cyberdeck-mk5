// What needs the built exe and a real `cmd` (docs/maintenance-spec.md 10.1,
// step 2.5): the `Import.cmd` of an export, run from a folder with a space in
// its name, its preflight reading the exe's `--version` and, when the exe
// cannot run, printing the Smart App Control way. Nothing here starts the
// overlay or a window: the one test that runs the built exe runs it with
// `--version` alone, and the script's launch line is swapped for an echo.
// And (step 3.3) the built exe's `backup run --quiet --root`, which the host's
// daily pass starts, over a fixture root and home.

#![cfg(windows)]

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The script as an export writes it: the repo's text, CRLF.
fn import_cmd() -> String {
    include_str!("../src/maint/setup/Import.cmd")
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
}

/// A folder with a space in its name, as an extracted `Chat-Manager setup`
/// is, empty. Under a folder of the run's process id, so two `cargo test`
/// runs at once do not empty each other's.
fn sandbox(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("maint-spawn")
        .join(format!("p{}", std::process::id()))
        .join(format!("{name} with a space"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// `Import.cmd` of `dir` run under `cmd`, its stdin from nul, killed after a
/// minute: its exit code and what it printed.
fn run_script(dir: &Path) -> (i32, String) {
    let child = Command::new("cmd")
        .args(["/d", "/c", ".\\Import.cmd"])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    finish(child)
}

/// A started `child` (its stdout piped) waited for, killed after a minute:
/// its exit code and what it printed.
fn finish(mut child: std::process::Child) -> (i32, String) {
    let mut out = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let mut bytes = Vec::new();
        let _ = out.read_to_end(&mut bytes);
        text.push_str(&String::from_utf8_lossy(&bytes));
        text
    });
    let started = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code().unwrap_or(-1);
        }
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            break -2;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    (code, reader.join().unwrap())
}

#[test]
fn import_cmd_preflight_reads_the_built_exes_version() {
    let dir = sandbox("preflight");
    fs::copy(
        env!("CARGO_BIN_EXE_chatq-overlay"),
        dir.join("chatq-overlay.exe"),
    )
    .unwrap();
    // the launch line (`start "" ... --settings import`) would open the real
    // Settings window (a Tier 1 act): swap it for an echo, and
    // say the swap was made
    let text = import_cmd();
    let launch = "start \"\" \"%~dp0chatq-overlay.exe\" --settings import \"%~dp0.\" %*";
    assert!(text.contains(launch), "the script's launch line changed");
    fs::write(
        dir.join("Import.cmd"),
        text.replace(launch, "echo preflight saw: %said%"),
    )
    .unwrap();
    let (code, out) = run_script(&dir);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains(&format!(
            "preflight saw: chatq-overlay {}",
            env!("CARGO_PKG_VERSION")
        )),
        "{out}"
    );
    // each run has its folder now: the exe's copy is not left for the next
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn import_cmd_with_an_exe_that_cannot_run_prints_the_smart_app_control_way() {
    let dir = sandbox("blocked");
    // a file that is no program, as one Smart App Control stops looks to cmd
    fs::write(dir.join("chatq-overlay.exe"), "this is not a program").unwrap();
    fs::write(dir.join("Import.cmd"), import_cmd()).unwrap();
    let (code, out) = run_script(&dir);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("so nothing was imported"), "{out}");
    assert!(out.contains("Smart App Control"), "{out}");
    assert!(out.contains("Application Control policy"), "{out}");
}

/// A Chat Manager root (only its loader) and a home, both fixtures under
/// `base`, the home holding one Claude chat: the built exe's `backup run` is
/// started on them, every home variable of the child pointing at the fixture,
/// so nothing of this PC's is read.
struct Fixture {
    root: PathBuf,
    home: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let base = sandbox(name);
    let (root, home) = (base.join("root"), base.join("home"));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join(chatq_core::paths::LOADER), "# loader\n").unwrap();
    let proj = home.join(".claude").join("projects").join("c---app");
    fs::create_dir_all(&proj).unwrap();
    fs::write(proj.join("a.jsonl"), "{}\n").unwrap();
    Fixture { root, home }
}

/// The built exe on `args`, over the fixture's home: its exit code and
/// stdout.
fn run_exe(f: &Fixture, args: &[&str]) -> (i32, String) {
    let child = Command::new(env!("CARGO_BIN_EXE_chatq-overlay"))
        .args(args)
        .current_dir(&f.home)
        .env("USERPROFILE", &f.home)
        .env("HOME", &f.home)
        .env("APPDATA", f.home.join("AppData").join("Roaming"))
        .env("LOCALAPPDATA", f.home.join("AppData").join("Local"))
        .env("CLAUDE_CONFIG_DIR", f.home.join(".claude"))
        .env("CODEX_HOME", f.home.join(".codex"))
        // never the machine's own claude: a path that is not there
        .env("CHATQ_CLAUDE", f.home.join("no-claude.exe"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    finish(child)
}

fn lines(out: &str) -> Vec<serde_json::Value> {
    out.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

#[test]
fn backup_run_answers_one_outcome_line() {
    // --quiet: the chat is copied and only the outcome is said
    let f = fixture("backup run");
    let root = f.root.to_string_lossy().into_owned();
    // the host's daily pass starts exactly this (host/daily.rs args)
    let (code, out) = run_exe(&f, &["backup", "run", "--quiet", "--root", &root]);
    assert_eq!(code, 0, "{out}");
    let v = lines(&out);
    assert_eq!(v.len(), 1, "--quiet says the outcome alone: {out}");
    assert_eq!(v[0]["outcome"], "backedUp", "{out}");
    assert_eq!(v[0]["copied"], 1, "{out}");
    // the mirror under the root's data folder, from the fixture's home
    let data = f.root.join("data");
    assert!(
        data.join("backups/history/claude/projects/c---app/a.jsonl")
            .is_file()
    );
    assert!(data.join("backups/history/backup.json").is_file());
    // what the host reads to tell the day's pass was made
    let last: serde_json::Value =
        serde_json::from_slice(&fs::read(data.join("setup/backup-last.json")).unwrap()).unwrap();
    assert_eq!(last["outcome"], "backedUp");
    assert!(
        last["at"].as_str().is_some_and(|a| a.ends_with('Z')),
        "{last}"
    );
    let log = fs::read_to_string(data.join("logs/setup.log")).unwrap();
    assert!(log.contains("\tbackup run\tbackedUp\texit 0\t"), "{log}");
    // a second pass copies nothing and is still a pass
    let (code, out) = run_exe(&f, &["backup", "run", "--quiet", "--root", &root]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(lines(&out)[0]["copied"], 0, "{out}");
    // without --quiet the progress lines come before the outcome
    let (code, out) = run_exe(&f, &["backup", "run", "--root", &root]);
    assert_eq!(code, 0, "{out}");
    let v = lines(&out);
    assert!(v.len() > 1, "{out}");
    assert_eq!(v.last().unwrap()["outcome"], "backedUp", "{out}");
}

#[test]
fn backup_run_with_a_root_that_holds_no_chat_manager_is_usage_and_writes_nothing() {
    let f = fixture("backup run no root");
    let bare = f.root.join("not-a-root");
    fs::create_dir_all(&bare).unwrap();
    let (code, out) = run_exe(
        &f,
        &[
            "backup",
            "run",
            "--quiet",
            "--root",
            &bare.to_string_lossy(),
        ],
    );
    assert_eq!(code, 64, "{out}");
    let v = lines(&out);
    assert_eq!(v[0]["outcome"], "refused", "{out}");
    assert!(!bare.join("data").exists());
    assert!(!f.root.join("data").exists());
}

/// The built exe as Claude Code starts a hook (docs/maintenance-spec.md 8.2):
/// stdin, stdout and stderr all piped, no console window, `input` written to
/// its stdin and the pipe closed. Its exit code, stdout and stderr.
fn run_hook(f: &Fixture, args: &[&str], input: &str) -> (i32, String, String) {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(env!("CARGO_BIN_EXE_chatq-overlay"))
        .args(args)
        .current_dir(&f.home)
        .env("USERPROFILE", &f.home)
        .env("HOME", &f.home)
        .env("APPDATA", f.home.join("AppData").join("Roaming"))
        .env("LOCALAPPDATA", f.home.join("AppData").join("Local"))
        .env("CLAUDE_CONFIG_DIR", f.home.join(".claude"))
        .env("CODEX_HOME", f.home.join(".codex"))
        // never the machine's own claude: a path that is not there
        .env("CHATQ_CLAUDE", f.home.join("no-claude.exe"))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let mut err = child.stderr.take().unwrap();
    let err_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = err.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let (code, out) = finish(child);
    (code, out, err_reader.join().unwrap())
}

/// `tokenSaver` written into the fixture root's choices.json.
fn choose(f: &Fixture, mode: &str) {
    let file = f.root.join("data").join("setup").join("choices.json");
    chatq_core::setupchoices::update(&file, |c| c.token_saver = mode.into()).unwrap();
}

/// A Monitor call: stopped whenever the saver is on.
const MONITOR: &str = r#"{"tool_name":"Monitor","tool_input":{"command":"watch it"}}"#;

#[test]
fn hook_answers_through_piped_stdio() {
    let f = fixture("hook deny");
    choose(&f, "deny");
    let root = f.root.to_string_lossy().into_owned();
    let (code, out, err) = run_hook(&f, &["hook", "wait", "--root", &root], MONITOR);
    assert_eq!(code, 0, "{out} / {err}");
    assert_eq!(err, "", "a hook says nothing on stderr");
    let v = lines(&out);
    assert_eq!(v.len(), 1, "one line: {out}");
    let o = &v[0]["hookSpecificOutput"];
    assert_eq!(o["hookEventName"], "PreToolUse", "{out}");
    assert_eq!(o["permissionDecision"], "deny", "{out}");
    // no operation of the window's: no setup.log line for a hook call
    assert!(!f.root.join("data").join("logs").join("setup.log").exists());
}

#[test]
fn hook_with_the_saver_off_prints_nothing() {
    let f = fixture("hook off");
    let root = f.root.to_string_lossy().into_owned();
    // no choices.json at all is off
    let (code, out, err) = run_hook(&f, &["hook", "wait", "--root", &root], MONITOR);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    // and off written
    choose(&f, "off");
    let (code, out, err) = run_hook(&f, &["hook", "wait", "--root", &root], MONITOR);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    // a root that holds no Chat Manager, and input that is no JSON: nothing printed, exit 0
    let bare = f.root.join("not-a-root");
    fs::create_dir_all(&bare).unwrap();
    let (code, out, err) = run_hook(
        &f,
        &["hook", "wait", "--root", &bare.to_string_lossy()],
        MONITOR,
    );
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    choose(&f, "deny");
    let (code, out, err) = run_hook(&f, &["hook", "wait", "--root", &root], "not json");
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
}

/// The switch where `claude` will not run: the choice is written first, the
/// plugin fails, and the verb says
/// so - refused, exit 1, the choice kept.
#[test]
fn hook_saver_with_no_claude_keeps_the_choice_and_is_refused() {
    let f = fixture("hook saver");
    let root = f.root.to_string_lossy().into_owned();
    let (code, out, err) = run_hook(&f, &["hook", "saver", "warn", "--root", &root], "");
    assert_eq!(code, 1, "{out} / {err}");
    assert_eq!(err, "", "{err}");
    let v = lines(&out);
    let last = v.last().unwrap();
    assert_eq!(last["outcome"], "refused", "{out}");
    assert_eq!(last["plugin"], "failed", "{out}");
    assert_eq!(last["mode"], "warn", "{out}");
    let saved =
        chatq_core::setupchoices::read(&f.root.join("data").join("setup").join("choices.json"));
    assert_eq!(saved.token_saver, "warn");
    let log = fs::read_to_string(f.root.join("data").join("logs").join("setup.log")).unwrap();
    assert!(
        log.contains("\thook saver warn\trefused\texit 1\t"),
        "{log}"
    );
}
