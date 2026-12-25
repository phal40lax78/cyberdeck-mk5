//! Where chatq lives: the tool root R, whose `data`
//! folder every tool reads.

use chatq_core::paths::{Paths, join};
use std::path::Path;

/// What the command line holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cli {
    /// `--root <dir>`, as given (it may be empty: Desktop passes the
    /// extension's setting, which may be)
    pub root: Option<String>,
    /// `--version`
    pub version: bool,
}

/// The arguments after the program's name. What is not known is passed
/// over: a newer manifest may hand an older exe more than it reads.
pub fn parse_cli(args: impl IntoIterator<Item = String>) -> Cli {
    let mut cli = Cli::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        if a == "--version" {
            cli.version = true;
        } else if a == "--root" {
            cli.root = it.next();
        } else if let Some(v) = a.strip_prefix("--root=") {
            cli.root = Some(v.to_string());
        }
    }
    cli
}

/// The root, first found: `--root` when it is not empty, `CHAT_MANAGER_DIR`,
/// then `Tools\Chat-Session-Agent-Mk5` in the user's profile (`USERPROFILE`
/// on Windows, `HOME` elsewhere). `env` is the process's, so a test can give
/// its own.
pub fn resolve(arg: Option<&str>, env: &dyn Fn(&str) -> Option<String>) -> String {
    let given = |v: Option<String>| v.filter(|s| !s.trim().is_empty());
    if let Some(r) = given(arg.map(str::to_string)) {
        return r;
    }
    if let Some(r) = given(env("CHAT_MANAGER_DIR")) {
        return r;
    }
    let home = env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    join(&join(&home, "Tools"), "Chat-Session-Agent-Mk5")
}

/// The data folder's paths for a root.
pub fn paths(root: &str) -> Paths {
    Paths::new(root)
}

/// Whether chatq's data folder is there.
pub fn found(p: &Paths) -> bool {
    Path::new(&p.data).is_dir()
}

/// What every tool answers while it is not: the reason is in the chat, where
/// the user is.
pub fn missing_text(root: &str) -> String {
    format!(
        "chatq was not found at {root}. Install it (VS Code: the Cyberdeck Mk.5 extension; or install.ps1), or set the chatq folder in this extension's settings."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn the_command_line_gives_a_root_either_way_and_the_version() {
        let a = |v: &[&str]| parse_cli(v.iter().map(|s| s.to_string()));
        assert_eq!(a(&["--root", "D:\\x"]).root.as_deref(), Some("D:\\x"));
        assert_eq!(a(&["--root=D:\\y"]).root.as_deref(), Some("D:\\y"));
        assert_eq!(a(&["--root"]).root, None);
        assert!(a(&["--version"]).version);
        assert_eq!(a(&["--other", "x"]), Cli::default());
    }

    #[test]
    fn the_root_is_the_flag_then_the_variable_then_the_profile() {
        let both = env(&[
            ("CHAT_MANAGER_DIR", "V"),
            ("USERPROFILE", "P"),
            ("HOME", "P"),
        ]);
        assert_eq!(resolve(Some("F"), &both), "F");
        assert_eq!(resolve(None, &both), "V");
        assert_eq!(resolve(Some(""), &both), "V", "an empty flag is none");
        assert_eq!(resolve(Some("  "), &both), "V");
        let home = env(&[
            ("CHAT_MANAGER_DIR", ""),
            ("USERPROFILE", "P"),
            ("HOME", "P"),
        ]);
        let want = join(&join("P", "Tools"), "Chat-Session-Agent-Mk5");
        assert_eq!(resolve(None, &home), want);
    }
}
