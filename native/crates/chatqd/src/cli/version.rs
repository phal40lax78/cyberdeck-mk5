//! A CLI's version, as [Get-ChatqCliVersion](src/queue.ps1) reads it, and the
//! cache of what was read. The cache lives in chatqd's memory for chatqd's
//! life; PowerShell's is carried between steps in a CLIXML file only
//! PowerShell reads, so the two do not share.

use super::run::{self, Spec};
use chatq_core::time::Flavour;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

/// How long a `--version` read gets before it is cut: PowerShell has no
/// cap, and a CLI that hangs on it would hold the probe for good.
pub const CAP: Duration = Duration::from_secs(10);

/// `exe path -> version`, a None kept as the answer too.
pub struct Versions {
    cache: HashMap<String, Option<String>>,
    /// where `--version` is run: `home(ctx)`, where chatqd starts a step
    work_dir: String,
    fl: Flavour,
    spool: PathBuf,
    pub(super) cap: Duration,
    check: Duration,
}

impl Versions {
    pub fn new(work_dir: String, fl: Flavour, spool: PathBuf) -> Versions {
        Versions {
            cache: HashMap::new(),
            work_dir,
            fl,
            spool,
            cap: CAP,
            check: run::CHECK,
        }
    }

    /// The version `exe` says, `(\d+\.\d+\.\d+)` in the first line it prints.
    /// Cached by path as given, compared case-blind as PowerShell's hashtable
    /// does; `fresh` asks again, since an upgrade in place keeps the path.
    /// None for no path, a CLI that does not start, one that prints no
    /// version, and one cut by [CAP].
    pub fn get(&mut self, exe: &str, fresh: bool) -> Option<String> {
        if exe.is_empty() {
            return None;
        }
        let key = exe.to_lowercase();
        if !fresh && let Some(v) = self.cache.get(&key) {
            return v.clone();
        }
        let v = self.read(exe);
        self.cache.insert(key, v.clone());
        v
    }

    /// `& $Exe --version 2>$null | Select-Object -First 1`: chatqd's own
    /// environment unchanged, as `&` passes PowerShell's, an empty
    /// stdin closed at once, stderr read and dropped.
    fn read(&self, exe: &str) -> Option<String> {
        let args = ["--version".to_string()];
        let ran = run::run_checking(
            &mut Spec {
                exe,
                args: &args,
                work_dir: &self.work_dir,
                env: None,
                stdin: "",
                timeout: self.cap,
                fl: self.fl,
                spool: &self.spool,
                log: None,
                stdin_file: None,
                on_line: None,
                tick: None,
            },
            self.check,
        )
        .ok()?;
        if ran.proc.stopped.is_some() {
            return None;
        }
        first_version(ran.lines.first()?)
    }
}

/// `-match '(\d+\.\d+\.\d+)'`: the leftmost three runs of digits joined by
/// dots, each run as long as it goes.
fn first_version(line: &str) -> Option<String> {
    let b = line.as_bytes();
    let run = |from: usize| from + b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut at = 0;
    while at < b.len() {
        if !b[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let mut end = run(at);
        let mut dots = 0;
        while dots < 2
            && b.get(end) == Some(&b'.')
            && b.get(end + 1).is_some_and(u8::is_ascii_digit)
        {
            end = run(end + 1);
            dots += 1;
        }
        if dots == 2 {
            return Some(line[at..end].to_string());
        }
        // a start inside this run fails the same way
        at = run(at);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::run::tests::{root, script};
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::time::Instant;

    fn versions(r: &Path) -> Versions {
        Versions::new(
            r.to_str().unwrap().into(),
            Flavour::Core,
            r.join("probe.err"),
        )
    }

    /// A tool that prints `says`, and records its working folder and
    /// environment beside itself, and how often it ran.
    fn tool(r: &Path, says: &str) -> String {
        let (cwd, env, runs) = (r.join("cwd.txt"), r.join("env.txt"), r.join("runs.txt"));
        script(
            r,
            &format!(
                "cd >\"{}\"\nset >\"{}\"\necho x>>\"{}\"\necho {says}",
                cwd.display(),
                env.display(),
                runs.display()
            ),
            &format!(
                "pwd >'{}'; env >'{}'; echo x >>'{}'; echo '{says}'",
                cwd.display(),
                env.display(),
                runs.display()
            ),
        )
    }

    fn runs(r: &Path) -> usize {
        fs::read_to_string(r.join("runs.txt")).map_or(0, |t| t.lines().count())
    }

    #[test]
    fn the_first_three_part_number_is_the_version() {
        for (line, want) in [
            ("codex-cli 0.159.2", Some("0.159.2")),
            ("2.1.278 (Claude Code)", Some("2.1.278")),
            ("v1.2 then 3.4.5.6", Some("3.4.5")),
            ("1.2.x 10.20.30", Some("10.20.30")),
            ("1..2.3", None),
            ("no number", None),
            ("", None),
        ] {
            assert_eq!(first_version(line).as_deref(), want, "{line}");
        }
    }

    #[test]
    fn a_version_is_cached_and_fresh_asks_again() {
        let r = root("version-cache");
        let exe = tool(&r, "codex-cli 0.159.2");
        let mut v = versions(&r);
        assert_eq!(v.get(&exe, false).as_deref(), Some("0.159.2"));
        assert_eq!(v.get(&exe, false).as_deref(), Some("0.159.2"));
        assert_eq!(runs(&r), 1);
        // the key is compared case-blind
        assert_eq!(
            v.get(&exe.to_uppercase(), false).as_deref(),
            Some("0.159.2")
        );
        assert_eq!(runs(&r), 1);
        assert_eq!(v.get(&exe, true).as_deref(), Some("0.159.2"));
        assert_eq!(runs(&r), 2);
    }

    #[test]
    fn a_none_is_kept_too() {
        let r = root("version-none");
        let exe = tool(&r, "no number here");
        let mut v = versions(&r);
        assert_eq!(v.get(&exe, false), None);
        assert_eq!(v.get(&exe, false), None);
        assert_eq!(runs(&r), 1);
        assert_eq!(v.get("", false), None);
        // a path that does not start is a None, kept as well
        let gone = r.join("gone.exe");
        assert_eq!(v.get(gone.to_str().unwrap(), false), None);
    }

    #[test]
    fn it_runs_in_the_work_dir_and_drops_nothing_of_the_environment() {
        let r = root("version-env");
        let work = r.join("work");
        fs::create_dir_all(&work).unwrap();
        let exe = tool(&r, "tool 1.2.3");
        let mut v = versions(&r);
        v.work_dir = work.to_str().unwrap().into();
        // SAFETY: only this test touches this variable, a name nothing else
        // here reads; the OS call itself is thread-safe on Windows, and the
        // other tests start no process that reads it.
        unsafe { std::env::set_var("CODEX_API_KEY", "sk-test") };
        assert_eq!(v.get(&exe, false).as_deref(), Some("1.2.3"));
        unsafe { std::env::remove_var("CODEX_API_KEY") };
        let cwd = fs::read_to_string(r.join("cwd.txt")).unwrap();
        assert_eq!(
            fs::canonicalize(cwd.trim()).unwrap(),
            fs::canonicalize(&work).unwrap()
        );
        // bytes, lossy: `set` writes the console's ANSI code page, so a
        // Korean environment is not UTF-8 and read_to_string would fail
        let env = String::from_utf8_lossy(&fs::read(r.join("env.txt")).unwrap()).into_owned();
        assert!(env.contains("CODEX_API_KEY=sk-test"), "ENV_DROP removed it");
    }

    #[test]
    fn a_hang_is_cut_by_its_bound() {
        let r = root("version-hang");
        let exe = script(&r, "ping -n 31 127.0.0.1 >nul", "sleep 30");
        let mut v = versions(&r);
        v.cap = Duration::from_millis(500);
        v.check = Duration::from_secs(1);
        let t = Instant::now();
        assert_eq!(v.get(&exe, false), None);
        assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
        // and kept: the cut read is the answer
        let t = Instant::now();
        assert_eq!(v.get(&exe, false), None);
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_line_before_the_hang_is_no_version() {
        let r = root("version-line-then-hang");
        let exe = script(
            &r,
            "echo tool 1.2.3\nping -n 31 127.0.0.1 >nul",
            "echo 'tool 1.2.3'; sleep 30",
        );
        let mut v = versions(&r);
        v.cap = Duration::from_millis(500);
        v.check = Duration::from_secs(1);
        assert_eq!(v.get(&exe, false), None);
    }
}
