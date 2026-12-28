//! Finding and starting VS Code for the chip's native open. PowerShell
//! twins in [src/live-chats.ps1]: Get-ChatCodeEnvDrops, Get-ChatCodeLaunch,
//! Find-ChatCodeCommand and Open-ChatCodeWindow, pinned by
//! native/vectors/overlay-code.json.
//!
//! Windows PowerShell 5.1's answers throughout: where `Get-Command code`
//! searches PATH, [find_code]'s PATH leg does the same by hand, since the
//! overlay has no PowerShell to ask.

use chatq_core::argline::arg_line;
use chatq_core::fsx::list_dir;
use std::path::{Path, PathBuf};

/// The names a child that starts code must not inherit: VS Code's own
/// `VSCODE_*` and `ELECTRON_*`, in any case, in the order they came.
/// [Get-ChatCodeEnvDrops](src/live-chats.ps1).
pub fn env_drops<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    names
        .filter(|n| starts_ci(n, "VSCODE_") || starts_ci(n, "ELECTRON_"))
        .map(str::to_string)
        .collect()
}

fn starts_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

pub struct Launch {
    pub exe: String,
    pub args: String,
}

/// How to run `code -n <folder>`, or None where it cannot go on a command
/// line safely. [Get-ChatCodeLaunch](src/live-chats.ps1): an `.exe`
/// (CHATQ_CODE), or anything off Windows, is started itself; code.cmd goes
/// through cmd.exe, whose quotes have no escape for `%` or `"`, so a path
/// holding either (or a line break) is refused.
pub fn code_launch(code: &str, folder: &str, windows: bool, comspec: &str) -> Option<Launch> {
    if code.is_empty() || folder.is_empty() {
        return None;
    }
    // `\.exe$`: .NET's `$` also matches before one final line feed
    let tail = code.strip_suffix('\n').unwrap_or(code);
    if tail.len() >= 4
        && tail.is_char_boundary(tail.len() - 4)
        && tail[tail.len() - 4..].eq_ignore_ascii_case(".exe")
        || !windows
    {
        return Some(Launch {
            exe: code.to_string(),
            args: arg_line(&["-n".to_string(), folder.to_string()]),
        });
    }
    if code
        .chars()
        .chain(folder.chars())
        .any(|c| matches!(c, '%' | '"' | '\r' | '\n'))
    {
        return None;
    }
    // a trailing backslash would escape the quote after it, as Code.exe reads it
    let folder = if folder.ends_with('\\') {
        format!("{folder}.")
    } else {
        folder.to_string()
    };
    let shell = if comspec.is_empty() {
        "cmd.exe"
    } else {
        comspec
    };
    Some(Launch {
        exe: shell.to_string(),
        args: format!("/d /s /v:off /c \"\"{code}\" -n \"{folder}\"\""),
    })
}

/// Where [find_code] looks: the environment it reads, and the Code.exe files
/// VS Code runs from, made a value so a test can set each.
pub struct Where {
    pub chatq_code: String,
    pub running: Vec<String>,
    pub path: String,
    pub pathext: String,
    pub local_app_data: String,
    pub program_files: String,
}

/// What Windows gives PowerShell when PATHEXT is not set at all.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC";

/// [Find-ChatCodeCommand](src/live-chats.ps1): CHATQ_CODE as it is; else the
/// code.cmd (or code-insiders.cmd) beside a running Code.exe, the VS Code
/// whose windows these are (on a Mac the `code` in the running app); else
/// `code` on PATH; else the per-user, then the
/// system installer's place; else None.
pub fn find_code(w: &Where) -> Option<String> {
    if !w.chatq_code.is_empty() {
        return Some(w.chatq_code.clone());
    }
    for exe in &w.running {
        let Some(dir) = Path::new(exe).parent() else {
            continue;
        };
        for n in ["code.cmd", "code-insiders.cmd"] {
            let b = dir.join("bin").join(n);
            if b.exists() {
                return Some(text(&b));
            }
        }
        if let Some(b) = app_code(exe).filter(|b| b.exists()) {
            return Some(text(&b));
        }
    }
    if let Some(c) = on_path(&w.path, &w.pathext) {
        return Some(c);
    }
    [
        (
            &w.local_app_data,
            r"Programs\Microsoft VS Code\bin\code.cmd",
        ),
        (&w.program_files, r"Microsoft VS Code\bin\code.cmd"),
    ]
    .into_iter()
    .filter(|(base, _)| !base.is_empty())
    .map(|(base, rest)| Path::new(base).join(rest))
    .find(|p| p.exists())
    .map(|p| text(&p))
}

/// The `code` script of the Mac app that `exe` is in. None for a path in no
/// app, as every Windows one is.
fn app_code(exe: &str) -> Option<PathBuf> {
    let at = exe.find(".app/")?;
    Some(Path::new(&exe[..at + 4]).join("Contents/Resources/app/bin/code"))
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// `(Get-Command code -CommandType Application).Source` of the first hit: per
/// PATH entry in order, `code` plus each PATHEXT extension in its order,
/// then the extension-less `code` last (a sh script in VS Code's bin, which
/// `code.cmd` beats). The entries are split on `;` (`:` off Windows) as they
/// stand, an empty
/// one passed over and a quoted one found nowhere; the file's name is the
/// one on disk.
fn on_path(path: &str, pathext: &str) -> Option<String> {
    let exts: Vec<&str> = pathext.split(';').filter(|e| !e.is_empty()).collect();
    let between = if cfg!(windows) { ';' } else { ':' };
    for entry in path.split(between).filter(|d| !d.is_empty()) {
        let dir = std::path::absolute(entry).unwrap_or_else(|_| PathBuf::from(entry));
        let hit = exts
            .iter()
            .map(|e| format!("code{e}"))
            .chain(std::iter::once("code".to_string()))
            .find(|n| dir.join(n).is_file());
        if let Some(n) = hit {
            return Some(text(&dir.join(on_disk(&dir, &n))));
        }
    }
    None
}

/// `name` as `dir` spells it, a file system that ignores case keeping the
/// case it was made with.
fn on_disk(dir: &Path, name: &str) -> String {
    list_dir(dir)
        .ok()
        .and_then(|rd| {
            rd.into_iter()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .find(|f| f.eq_ignore_ascii_case(name))
        })
        .unwrap_or_else(|| name.to_string())
}

/// The environment and the running Code.exe files, now.
pub fn where_now() -> Where {
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    let mut running = running_exes();
    if cfg!(target_os = "macos") {
        // none runs: the app where it is installed, since an app started from
        // the Finder has a PATH without Homebrew's and VS Code's own link
        for base in ["", &var("HOME")] {
            running.push(format!("{base}/Applications/Visual Studio Code.app/"));
        }
    }
    Where {
        chatq_code: var("CHATQ_CODE"),
        running,
        path: var("PATH"),
        pathext: std::env::var("PATHEXT").unwrap_or_else(|_| DEFAULT_PATHEXT.to_string()),
        local_app_data: var("LOCALAPPDATA"),
        program_files: var("ProgramFiles"),
    }
}

/// [Get-ChatRunningCodeExes](src/live-chats.ps1): the image files of the
/// processes named `Code` or `Code - Insiders`.
fn running_exes() -> Vec<String> {
    exes_of(
        &crate::sys::procs::table().unwrap_or_default(),
        crate::sys::procs::image_path,
    )
}

/// The images of `table`'s Code and Code - Insiders rows, by name then pid
/// (Get-Process's order), one a path, as many processes as there are of it.
/// A row whose image cannot be read is passed over.
fn exes_of(table: &[crate::types::Proc], image: impl Fn(u32) -> Option<String>) -> Vec<String> {
    let mut rows: Vec<(String, u32)> = table
        .iter()
        .filter(|p| {
            p.name.eq_ignore_ascii_case("Code") || p.name.eq_ignore_ascii_case("Code - Insiders")
        })
        .map(|p| (p.name.to_lowercase(), p.pid))
        .collect();
    rows.sort();
    let mut out: Vec<String> = Vec::new();
    for (_, pid) in rows {
        if let Some(p) = image(pid)
            && !out.iter().any(|o| o.eq_ignore_ascii_case(&p))
        {
            out.push(p);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeOutcome {
    Ok,
    NoCode,
    CodeFailed,
}

pub struct CodeRun {
    pub outcome: CodeOutcome,
    pub slow: bool,
}

/// How long `code -n` is waited for, as `WaitForExit(20000)`.
const WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// [Open-ChatCodeWindow](src/live-chats.ps1): `code -n <folder>`, VS Code
/// raising the window that has the folder or opening one. Every refusal and
/// failure is a watcher.log line in `log_dir`.
pub fn open_window(folder: &str, log_dir: &Path) -> CodeRun {
    open_with(folder, log_dir, &where_now(), WAIT)
}

fn open_with(folder: &str, log_dir: &Path, w: &Where, wait: std::time::Duration) -> CodeRun {
    let fail = |outcome, why: String| {
        let _ = chatq_core::log::add_log_line(
            log_dir,
            "watcher.log",
            &format!("open: {why}"),
            chrono::Utc::now(),
        );
        CodeRun {
            outcome,
            slow: false,
        }
    };
    let Some(code) = find_code(w) else {
        return fail(
            CodeOutcome::NoCode,
            "no code command - VS Code's bin folder on PATH, or CHATQ_CODE, finds it".into(),
        );
    };
    let comspec = std::env::var("ComSpec").unwrap_or_default();
    let Some(l) = code_launch(&code, folder, cfg!(windows), &comspec) else {
        return fail(
            CodeOutcome::CodeFailed,
            format!("cannot hand {folder} to {code}"),
        );
    };
    let mut child = match start(&l, folder) {
        Ok(c) => c,
        Err(e) => return fail(CodeOutcome::CodeFailed, format!("code: {e} - {code}")),
    };
    let began = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => {
                return CodeRun {
                    outcome: CodeOutcome::Ok,
                    slow: false,
                };
            }
            Ok(Some(st)) => {
                let n = st.code().map_or("?".to_string(), |n| n.to_string());
                return fail(CodeOutcome::CodeFailed, format!("code exited {n} - {code}"));
            }
            Ok(None) if began.elapsed() < wait => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = chatq_core::log::add_log_line(
                    log_dir,
                    "watcher.log",
                    "open: code still running after 20 s - left to it",
                    chrono::Utc::now(),
                );
                return CodeRun {
                    outcome: CodeOutcome::Ok,
                    slow: true,
                };
            }
            Err(e) => return fail(CodeOutcome::CodeFailed, format!("code: {e} - {code}")),
        }
    }
}

/// The child: no window, no standard handles, and none of VS Code's own
/// variables (which would speak for a process that is not theirs). Off
/// Windows `code` is started itself, which keeps the build whole.
fn start(l: &Launch, folder: &str) -> std::io::Result<std::process::Child> {
    use std::process::{Command, Stdio};
    let mut c = Command::new(&l.exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW
        c.raw_arg(&l.args).creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    c.args(["-n", folder]);
    #[cfg(windows)]
    let _ = folder;
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let vars: Vec<String> = std::env::vars_os()
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    for n in env_drops(vars.iter().map(String::as_str)) {
        c.env_remove(n);
    }
    c.spawn()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Proc;
    #[cfg(windows)]
    use std::time::Duration;

    #[test]
    fn code_exes_are_those_of_code_rows_by_name_then_pid_once() {
        let p = |pid, name: &str| Proc {
            pid,
            parent: 0,
            name: name.into(),
            created: None,
        };
        let table = [
            p(9, "Code - Insiders"),
            p(5, "Code"),
            p(3, "code"),
            p(7, "Code"),
            p(8, "notcode"),
            p(2, "Code"),
        ];
        let image = |pid: u32| match pid {
            2 => None,
            3 => Some(r"C:\VS\Code.exe".to_string()),
            5 => Some(r"c:\vs\code.exe".to_string()),
            7 => Some(r"D:\Other\Code.exe".to_string()),
            9 => Some(r"E:\Ins\Code - Insiders.exe".to_string()),
            _ => panic!("pid {pid} is no Code"),
        };
        assert_eq!(
            exes_of(&table, image),
            [
                r"C:\VS\Code.exe",
                r"D:\Other\Code.exe",
                r"E:\Ins\Code - Insiders.exe"
            ]
        );
        assert!(exes_of(&[], image).is_empty());
    }

    /// A scratch folder beside the test binary, under the target dir
    /// (CARGO_TARGET_TMPDIR is set for integration tests only).
    #[test]
    fn a_macs_code_is_the_one_in_the_running_app() {
        let app = "/Applications/Visual Studio Code.app";
        let want = Path::new(app).join("Contents/Resources/app/bin/code");
        for exe in [
            format!("{app}/"),
            format!("{app}/Contents/MacOS/Electron"),
            format!("{app}/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper"),
        ] {
            assert_eq!(app_code(&exe).as_deref(), Some(want.as_path()), "{exe}");
        }
        assert_eq!(app_code(r"C:\VS Code\Code.exe"), None);
    }

    #[cfg(windows)]
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[cfg(windows)]
    fn stub(dir: &Path, body: &str) -> Where {
        let f = dir.join("code.cmd");
        std::fs::write(&f, format!("@echo off\r\n{body}\r\n")).unwrap();
        Where {
            chatq_code: text(&f),
            running: vec![],
            path: String::new(),
            pathext: String::new(),
            local_app_data: String::new(),
            program_files: String::new(),
        }
    }

    #[cfg(windows)]
    fn log_of(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("watcher.log")).unwrap_or_default()
    }

    #[cfg(windows)]
    #[test]
    fn a_code_that_exits_0_is_ok_and_writes_no_line() {
        let d = scratch("code-ok");
        let w = stub(&d, "exit /b 0");
        let r = open_with(r"C:\a b", &d, &w, Duration::from_secs(5));
        assert_eq!((r.outcome, r.slow), (CodeOutcome::Ok, false));
        assert_eq!(log_of(&d), "");
    }

    #[cfg(windows)]
    #[test]
    fn a_code_that_exits_3_is_failed_with_its_line() {
        let d = scratch("code-3");
        let w = stub(&d, "exit /b 3");
        let r = open_with(r"C:\a b", &d, &w, Duration::from_secs(5));
        assert_eq!((r.outcome, r.slow), (CodeOutcome::CodeFailed, false));
        let log = log_of(&d);
        assert!(
            log.trim_end()
                .ends_with(&format!("open: code exited 3 - {}", w.chatq_code)),
            "{log}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_code_still_running_at_the_limit_is_ok_and_slow_with_its_line() {
        let d = scratch("code-slow");
        // ping, not timeout: timeout.exe refuses a stdin that is not a console
        let w = stub(&d, "ping -n 6 127.0.0.1 >nul");
        let r = open_with(r"C:\a b", &d, &w, Duration::from_secs(1));
        assert_eq!((r.outcome, r.slow), (CodeOutcome::Ok, true));
        let log = log_of(&d);
        assert!(
            log.trim_end()
                .ends_with("open: code still running after 20 s - left to it"),
            "{log}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn no_code_and_a_folder_it_cannot_carry_are_their_own_lines() {
        let d = scratch("code-none");
        let none = Where {
            chatq_code: String::new(),
            running: vec![],
            path: String::new(),
            pathext: String::new(),
            local_app_data: String::new(),
            program_files: String::new(),
        };
        let r = open_with(r"C:\a", &d, &none, Duration::from_secs(5));
        assert_eq!(r.outcome, CodeOutcome::NoCode);
        assert!(log_of(&d).trim_end().ends_with(
            "open: no code command - VS Code's bin folder on PATH, or CHATQ_CODE, finds it"
        ));
        let w = stub(&d, "exit /b 0");
        let r = open_with(r"C:\100%", &d, &w, Duration::from_secs(5));
        assert_eq!(r.outcome, CodeOutcome::CodeFailed);
        assert!(
            log_of(&d)
                .trim_end()
                .ends_with(&format!("open: cannot hand C:\\100% to {}", w.chatq_code))
        );
    }

    #[cfg(windows)]
    #[test]
    fn code_is_started_without_vs_codes_variables() {
        let d = scratch("code-env");
        // what the child sees; under a VS Code terminal it is told some
        let w = stub(&d, &format!("set > \"{}\"", d.join("env.txt").display()));
        let r = open_with(r"C:", &d, &w, Duration::from_secs(5));
        assert_eq!(r.outcome, CodeOutcome::Ok, "{}", log_of(&d));
        // `set` writes the OEM code page: a value in Korean (a OneDrive
        // 문서 path) is not UTF-8. Only the names' ASCII prefixes matter.
        let seen = String::from_utf8_lossy(&std::fs::read(d.join("env.txt")).unwrap()).into_owned();
        assert!(!seen.is_empty());
        assert!(
            !seen
                .lines()
                .any(|l| starts_ci(l, "VSCODE_") || starts_ci(l, "ELECTRON_")),
            "{seen}"
        );
    }
}
