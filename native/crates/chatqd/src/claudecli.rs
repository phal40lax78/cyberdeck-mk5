//! Claude Code's own CLI as the plugin's commands run it, and the place the
//! plugin's commands point at: for the watcher's sync
//! ([repair](crate::watch)) and the setup window's `ask` and permit tick
//! ([phonecli](crate::phonecli)).

use crate::VERSION;
use crate::cli::run::{self, Spec};
use crate::watch::probe::parent_env;
use chatq_core::askplugin::{self, Setup, Site};
use chatq_core::clifind;
use chatq_core::json;
use chatq_core::launch::hooks_exe;
use chatq_core::paths::Paths;
use chatq_core::runenv::{System, block, child_env};
use chatq_core::time::{Flavour, Instant};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The longest one `claude plugin` command may take.
const CLI_TIMEOUT: Duration = Duration::from_secs(120);

/// `$HOME` (`USERPROFILE` on Windows), else chatq's own root: never the
/// caller's folder, which Windows will not delete or rename while a
/// long-lived process is in it.
pub fn home(root: &str) -> String {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(var)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root.to_string())
}

/// Claude's home: `CLAUDE_CONFIG_DIR`, else `{home}/.claude`.
pub fn claude_home(home: &str) -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(home).join(".claude"))
}

/// What one `claude plugin` command needs.
pub struct Claude {
    pub fl: Flavour,
    /// [home]
    pub home: String,
    /// [claude_home]
    pub claude_home: PathBuf,
    /// where its stderr is kept while it runs, one file per caller: two at
    /// once would read each other's
    pub spool: PathBuf,
}

impl Claude {
    /// One `claude` command, with the
    /// config dir of the chats chatq watches, set only when it is not the
    /// default one: `CLAUDE_CONFIG_DIR` at `~/.claude` would move
    /// `~/.claude.json`.
    pub fn run(&self, args: &[&str]) -> (i32, String) {
        let fl = self.fl;
        let find = clifind::Env::process(Path::new(&self.home), &self.claude_home);
        let Some(exe) = clifind::exe_pick("claude", &find).map(|p| p.path) else {
            return (-1, "claude is not on PATH".into());
        };
        let claude_home = self.claude_home.to_string_lossy();
        let default = Path::new(&self.home).join(".claude");
        let own = json::ieq(
            claude_home.trim_end_matches(['\\', '/']),
            &default.to_string_lossy(),
        );
        let set = if own {
            Vec::new()
        } else {
            vec![("CLAUDE_CONFIG_DIR".into(), Some(claude_home.into_owned()))]
        };
        let sys = System::HERE;
        let env = block(&child_env(&parent_env(), &set, fl, sys), fl, sys);
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let ran = run::run(&mut Spec {
            exe: &exe,
            args: &args,
            // an empty one does not start
            work_dir: &self.home,
            env: Some(&env),
            stdin: "",
            timeout: CLI_TIMEOUT,
            fl,
            spool: &self.spool,
            log: None,
            stdin_file: None,
            on_line: None,
            tick: None,
        });
        match ran {
            Ok(r) => {
                let mut out = r.lines;
                out.push(r.proc.std_err);
                (r.proc.exit_code, out.join("\n").trim().to_string())
            }
            Err(e) => (-1, e),
        }
    }

    /// `f` with a [Setup] of the plugin `want`ed on this PC. The hooks'
    /// decision may write its preflight record, so a caller declines before
    /// this.
    pub fn with_setup<R>(
        &self,
        p: &Paths,
        now: Instant,
        want: askplugin::Want,
        f: impl FnOnce(&Setup, askplugin::Cli) -> R,
    ) -> R {
        // the question's, the approval's and the checkpoint's hooks are all
        // the binary's
        let exe = hooks_exe(p, VERSION, now);
        let setup = Setup {
            paths: p,
            version: VERSION,
            want,
            site: Site {
                root: &p.root,
                data: &p.data,
                exe: exe.as_deref(),
            },
            claude_home: &self.claude_home,
            now,
            fl: self.fl,
        };
        f(&setup, &mut |args| self.run(args))
    }
}
