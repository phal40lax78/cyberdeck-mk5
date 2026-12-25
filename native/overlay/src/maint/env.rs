// What an operation reads of the machine (docs/maintenance-spec.md 4.2): the
// user's home and the folders under it that Claude Code, VS Code and Codex
// keep their setup in, and the tool's own root and data folder. The rules
// are functions of an [Env], so a test builds one over a fixture tree
// ([Env::under]) and never meets the real home.
//
// Finding the root (`--root`, the exe's own, the installed tool folder, a
// bare PC: spec 4.2) is root.rs; here the root is given. The process table
// seam ([Procs], spec 4.1) is here, for Import's and Undo's refusals.

use std::path::{Path, PathBuf};

use chatq_core::paths::Paths;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Env {
    /// `USERPROFILE`
    pub home: PathBuf,
    /// `CLAUDE_CONFIG_DIR`, else `<home>\.claude`
    pub claude: PathBuf,
    /// `<APPDATA>\Code\User`: VS Code's settings.json, keybindings.json and
    /// snippets
    pub vscode_user: PathBuf,
    /// `<home>\.vscode\extensions`
    pub extensions: PathBuf,
    /// `CODEX_HOME`, else `<home>\.codex`
    pub codex: PathBuf,
    /// The tool's root: the folder holding its loader
    /// ([Paths::loader](chatq_core::paths::Paths::loader)), or on a bare PC
    /// the exe's own folder
    pub root: PathBuf,
    /// `<ProgramFiles>\ClaudeCode`: where Claude Code reads its managed
    /// settings (the setup view's [managed_dir](super::setup::view::managed_dir))
    pub managed: PathBuf,
}

impl Env {
    /// From the process's environment. Err when there is no home to work in.
    pub fn from_process(root: &Path) -> Result<Env, String> {
        Env::from_vars(&|k| std::env::var(k).ok(), root)
    }

    /// From any lookup of environment variables (the tests' own). A variable
    /// that is empty is as good as unset.
    pub fn from_vars(get: &dyn Fn(&str) -> Option<String>, root: &Path) -> Result<Env, String> {
        let var = |k: &str| get(k).filter(|v| !v.is_empty());
        let home = PathBuf::from(var("USERPROFILE").ok_or("USERPROFILE is not set")?);
        let appdata = var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"));
        Ok(Env {
            claude: var("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".claude")),
            vscode_user: appdata.join("Code").join("User"),
            extensions: home.join(".vscode").join("extensions"),
            codex: var("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".codex")),
            managed: var("ProgramFiles")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
                .join("ClaudeCode"),
            home,
            root: root.to_path_buf(),
        })
    }

    /// Every folder under `home`, as a PC with no overriding variable has
    /// them: what the tests build over a fixture home.
    #[cfg(test)]
    pub fn under(home: &Path, root: &Path) -> Env {
        Env {
            home: home.to_path_buf(),
            claude: home.join(".claude"),
            vscode_user: home
                .join("AppData")
                .join("Roaming")
                .join("Code")
                .join("User"),
            extensions: home.join(".vscode").join("extensions"),
            codex: home.join(".codex"),
            managed: home.join("ProgramFiles").join("ClaudeCode"),
            root: root.to_path_buf(),
        }
    }

    /// The root's [Paths], for the files chatq-core names.
    pub fn paths(&self) -> Paths {
        Paths::new(&self.root.to_string_lossy())
    }

    /// `<root>\data`: where everything this work writes lives.
    pub fn data(&self) -> PathBuf {
        PathBuf::from(&self.paths().data)
    }

    /// `<root>\data\setup`
    pub fn setup_dir(&self) -> PathBuf {
        self.paths().setup_dir()
    }

    /// `<root>\data\backups`
    pub fn backups_dir(&self) -> PathBuf {
        self.paths().backups_dir()
    }

    /// `<home>\.claude.json`: Claude Code's own state, of which only the
    /// user scope's `mcpServers` is ever carried
    pub fn claude_json(&self) -> PathBuf {
        self.home.join(".claude.json")
    }
}

/// The process table (docs/maintenance-spec.md 4.1): which processes of an
/// image name run. The real one reads [live::procs::snapshot]; a test hands
/// an import or an undo a table of its own, so it runs on a PC where VS Code
/// and this very chat are running.
///
/// [live::procs::snapshot]: chatq_core::live::procs::snapshot
pub trait Procs {
    /// The pids of the processes whose image is `image` (`.exe` cut, case-blind).
    fn pids(&self, image: &str) -> Vec<u32>;
}

/// The real table. A snapshot that fails is an empty table: nothing can be
/// said to run, and the refusal is for the processes seen.
pub struct SystemProcs;

impl Procs for SystemProcs {
    fn pids(&self, image: &str) -> Vec<u32> {
        chatq_core::live::procs::snapshot()
            .unwrap_or_default()
            .iter()
            .filter(|p| p.name.eq_ignore_ascii_case(image))
            .map(|p| p.pid)
            .collect()
    }
}

/// What Import and Undo refuse to run beside (spec 5.2.2): an image name and
/// the words the plan says it by. An npm-installed `claude` runs as `node`
/// and is not seen (Q6).
const BLOCKERS: [(&str, &str); 2] = [("Code", "VS Code"), ("claude", "Claude Code")];

/// The blockers that run: `(what, pids)`, in [BLOCKERS]' order.
pub fn blockers(procs: &dyn Procs) -> Vec<(&'static str, Vec<u32>)> {
    BLOCKERS
        .iter()
        .filter_map(|(image, _)| {
            let pids = procs.pids(image);
            (!pids.is_empty()).then_some((*image, pids))
        })
        .collect()
}

/// The refusal for [blockers], in words.
pub fn blocked_words(found: &[(&'static str, Vec<u32>)], doing: &str) -> String {
    let who: Vec<String> = found
        .iter()
        .map(|(image, pids)| {
            let name = BLOCKERS
                .iter()
                .find(|(i, _)| i == image)
                .map_or(*image, |(_, n)| n);
            let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
            format!("{name} (pid {})", pids.join(", "))
        })
        .collect();
    format!(
        "{doing} is refused while {} runs: it holds its settings and writes them back. Close it, then try again.",
        who.join(" and ")
    )
}

/// A table for tests: `(image, pid)` pairs.
#[cfg(test)]
pub struct Table(pub Vec<(&'static str, u32)>);

#[cfg(test)]
impl Procs for Table {
    fn pids(&self, image: &str) -> Vec<u32> {
        self.0
            .iter()
            .filter(|(i, _)| i.eq_ignore_ascii_case(image))
            .map(|(_, p)| *p)
            .collect()
    }
}

/// A string value of the registry, `%VAR%` references expanded; None when the
/// key or the value is not there.
fn registry_string(hive: windows::Win32::System::Registry::HKEY, key: &str) -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::{HSTRING, w};

    let key = HSTRING::from(key);
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
    let mut bytes = 0u32;
    let r = unsafe { RegGetValueW(hive, &key, w!("Path"), flags, None, None, Some(&mut bytes)) };
    if r != ERROR_SUCCESS || bytes < 2 {
        return None;
    }
    let mut buf = vec![0u16; bytes as usize / 2 + 1];
    let r = unsafe {
        RegGetValueW(
            hive,
            &key,
            w!("Path"),
            flags,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// `refresh_path()` of `VSCode_init.py` (spec 5.2.3 step 2): the PATH an
/// installer just changed, read from the machine's and the user's
/// `Environment` values, then the PATH this process has. Without a new shell,
/// the children started after the installs find what they installed.
pub fn refreshed_path(current: &std::ffi::OsStr) -> std::ffi::OsString {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for (hive, key) in [
        (
            HKEY_LOCAL_MACHINE,
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        ),
        (HKEY_CURRENT_USER, "Environment"),
    ] {
        if let Some(p) = registry_string(hive, key) {
            parts.push(p.into());
        }
    }
    parts.push(current.to_os_string());
    parts.join(std::ffi::OsStr::new(";"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn env_takes_the_defaults_under_the_home() {
        let e = Env::from_vars(
            &vars(&[
                ("USERPROFILE", r"C:\Users\me"),
                ("APPDATA", r"C:\Users\me\AppData\Roaming"),
                ("ProgramFiles", r"C:\Users\me\ProgramFiles"),
            ]),
            Path::new(r"D:\Tools\chat"),
        )
        .unwrap();
        assert_eq!(
            e,
            Env::under(Path::new(r"C:\Users\me"), Path::new(r"D:\Tools\chat"))
        );
        assert_eq!(e.claude, PathBuf::from(r"C:\Users\me\.claude"));
        assert_eq!(
            e.vscode_user,
            PathBuf::from(r"C:\Users\me\AppData\Roaming\Code\User")
        );
        assert_eq!(
            e.extensions,
            PathBuf::from(r"C:\Users\me\.vscode\extensions")
        );
        assert_eq!(e.codex, PathBuf::from(r"C:\Users\me\.codex"));
        assert_eq!(e.claude_json(), PathBuf::from(r"C:\Users\me\.claude.json"));
    }

    #[test]
    fn env_follows_the_two_override_variables_and_ignores_empty_ones() {
        let e = Env::from_vars(
            &vars(&[
                ("USERPROFILE", r"C:\Users\me"),
                ("APPDATA", r"E:\Roam"),
                ("CLAUDE_CONFIG_DIR", r"E:\cc"),
                ("CODEX_HOME", r"E:\cx"),
            ]),
            Path::new("R"),
        )
        .unwrap();
        assert_eq!(e.claude, PathBuf::from(r"E:\cc"));
        assert_eq!(e.codex, PathBuf::from(r"E:\cx"));
        assert_eq!(e.vscode_user, PathBuf::from(r"E:\Roam\Code\User"));
        // the extensions folder is under the home whatever else is set
        assert_eq!(
            e.extensions,
            PathBuf::from(r"C:\Users\me\.vscode\extensions")
        );

        let e = Env::from_vars(
            &vars(&[
                ("USERPROFILE", r"C:\Users\me"),
                ("APPDATA", ""),
                ("CLAUDE_CONFIG_DIR", ""),
                ("CODEX_HOME", ""),
                ("ProgramFiles", r"C:\Users\me\ProgramFiles"),
            ]),
            Path::new("R"),
        )
        .unwrap();
        assert_eq!(e, Env::under(Path::new(r"C:\Users\me"), Path::new("R")));
    }

    #[test]
    fn the_managed_settings_follow_program_files_else_c() {
        let e = Env::from_vars(
            &vars(&[("USERPROFILE", r"C:\Users\me"), ("ProgramFiles", r"D:\PF")]),
            Path::new("R"),
        )
        .unwrap();
        assert_eq!(e.managed, PathBuf::from(r"D:\PF\ClaudeCode"));
        let e = Env::from_vars(&vars(&[("USERPROFILE", r"C:\Users\me")]), Path::new("R")).unwrap();
        assert_eq!(e.managed, PathBuf::from(r"C:\Program Files\ClaudeCode"));
    }

    #[test]
    fn env_without_a_home_is_an_error_not_a_guess() {
        assert!(Env::from_vars(&vars(&[]), Path::new("R")).is_err());
        assert!(Env::from_vars(&vars(&[("USERPROFILE", "")]), Path::new("R")).is_err());
    }

    #[test]
    fn the_refreshed_path_holds_the_machines_and_ends_with_the_one_given() {
        let p = refreshed_path(std::ffi::OsStr::new(r"X:\mine"))
            .to_string_lossy()
            .to_lowercase();
        assert!(p.ends_with(r";x:\mine"), "{p}");
        // the machine's own entries come first, with their %SystemRoot% expanded
        assert!(p.contains(r"\system32"), "{p}");
        assert!(!p.contains('%'), "{p}");
    }

    #[test]
    fn data_setup_and_backups_are_under_the_root() {
        let e = Env::under(Path::new(r"C:\h"), Path::new(r"D:\Tools\chat"));
        assert_eq!(e.data(), PathBuf::from(r"D:\Tools\chat\data"));
        assert_eq!(e.setup_dir(), PathBuf::from(r"D:\Tools\chat\data\setup"));
        assert_eq!(
            e.backups_dir(),
            PathBuf::from(r"D:\Tools\chat\data\backups")
        );
    }
}
