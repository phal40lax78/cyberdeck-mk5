//! Which `claude`, `codex`, `agy` or `copilot` chatq runs, and where it was
//! found: the override, PATH (`Get-Command <name> -CommandType Application`),
//! the CLI's own folder, an extension's copy, and the version floor.
//! Moved here from the overlay's usage fetch, whose `find_codex` is
//! [exe_pick] of `codex`. Pinned by the `find` set of
//! native/vectors/probe.json.
//!
//! Not cached: an editor update deletes the old
//! extension folder, so a path found at queue time can be gone by the time
//! the limit resets.

use crate::blockscan::entries;
use crate::fsx::list_dir;
use crate::paths::join;
use crate::provider::Cli;
use regex::Regex;
use std::cmp::Ordering;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// What discovery reads of the world: the overrides, the homes, PATH and the
/// platform. The vectors build it from a case; a process builds it from its
/// own environment ([Env::process]).
#[derive(Clone, Debug)]
pub struct Env {
    /// `$env:CHATQ_CLAUDE`; `''` for none
    pub chatq_claude: String,
    /// `$env:CHATQ_CODEX`; `''` for none
    pub chatq_codex: String,
    /// `$env:CHATQ_ANTIGRAVITY`; `''` for none
    pub chatq_antigravity: String,
    /// `$env:CHATQ_COPILOTCLI`; `''` for none
    pub chatq_copilotcli: String,
    /// PowerShell's `$HOME`
    pub home: PathBuf,
    /// `$script:ChatClaudeHome`: the watcher's own, not the job's
    pub claude_home: PathBuf,
    pub path: OsString,
    /// `$env:PATHEXT`, as it is on Windows
    pub pathext: String,
    /// whether a binary is `<name>.exe` and PATH is searched by PATHEXT
    pub windows: bool,
}

/// What PATHEXT says where it is not set.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

impl Env {
    /// This process's overrides, PATH and PATHEXT, with the homes the caller
    /// holds.
    pub fn process(home: &Path, claude_home: &Path) -> Env {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        Env {
            chatq_claude: var(Cli::Claude.exe_env()),
            chatq_codex: var(Cli::Codex.exe_env()),
            chatq_antigravity: var(Cli::Antigravity.exe_env()),
            chatq_copilotcli: var(Cli::CopilotCli.exe_env()),
            home: home.to_path_buf(),
            claude_home: claude_home.to_path_buf(),
            path: std::env::var_os("PATH").unwrap_or_default(),
            pathext: std::env::var("PATHEXT").unwrap_or_else(|_| DEFAULT_PATHEXT.into()),
            windows: cfg!(windows),
        }
    }

    /// [on_path] by this environment's PATH and PATHEXT.
    pub fn on_path(&self, name: &str) -> Option<PathBuf> {
        on_path(
            name,
            &self.path,
            self.windows.then_some(self.pathext.as_str()),
        )
    }
}

/// The pick's `{Path, From}`: `From` is `CHATQ_CLAUDE`,
/// `CHATQ_CODEX`, `CHATQ_ANTIGRAVITY` or `CHATQ_COPILOTCLI` (the override), `PATH`, `local`
/// (Claude Code's own installer, or agy's own folder) or `bundled` (an
/// editor extension's copy).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub path: String,
    pub from: &'static str,
}

/// The pick: the override when it is set (as it is, found or not),
/// else the first on PATH, else Claude Code's own copy, else the newest
/// extension's. The provider is `claude` or `codex` (case-blind). agy
/// (`antigravity`) is the override, then `~/.gemini/bin/agy.exe`, and off
/// Windows `~/.local/bin/agy`, where its installer puts it: no PATH lookup
/// and never an extension's copy, which drives the sidebar's hub store
/// rather than the CLI's. Copilot CLI (`copilotcli`) is the override, then
/// the first `copilot` on PATH outside a `copilot-shim` folder, where VS Code
/// puts its own launcher. Any other provider, none included, has no CLI:
/// None, never the claude it once fell to, so that a job of a provider chatq
/// cannot run fails as "no <provider> CLI found" rather than running claude.
pub fn exe_pick(provider: &str, env: &Env) -> Option<Pick> {
    if provider.eq_ignore_ascii_case(Cli::Antigravity.name()) {
        let from = Cli::Antigravity.exe_env();
        if !env.chatq_antigravity.is_empty() {
            return Some(Pick {
                path: env.chatq_antigravity.clone(),
                from,
            });
        }
        let agy = Cli::Antigravity.provider().exe.unwrap_or_default();
        let exe = &if env.windows {
            format!("{agy}.exe")
        } else {
            agy.to_string()
        };
        let bin = |dir: &str| join(&join(&join(&env.home.to_string_lossy(), dir), "bin"), exe);
        let mut own = vec![bin(".gemini")];
        if !env.windows {
            own.push(bin(".local"));
        }
        return own
            .into_iter()
            .find(|p| Path::new(p).exists())
            .map(|path| Pick {
                path,
                from: "local",
            });
    }
    if provider.eq_ignore_ascii_case(Cli::CopilotCli.name()) {
        return copilot_pick(env);
    }
    let codex = provider.eq_ignore_ascii_case(Cli::Codex.name());
    if !codex && !provider.eq_ignore_ascii_case(Cli::Claude.name()) {
        return None;
    }
    let cli = if codex { Cli::Codex } else { Cli::Claude };
    let name = cli.name();
    let from = cli.exe_env();
    let over = if codex {
        &env.chatq_codex
    } else {
        &env.chatq_claude
    };
    if !over.is_empty() {
        return Some(Pick {
            path: over.clone(),
            from,
        });
    }
    let exe = if env.windows {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let home = env.home.to_string_lossy();
    let claude_home = env.claude_home.to_string_lossy();
    let local = [
        join(&join(&join(&home, ".local"), "bin"), &exe),
        join(&join(&claude_home, "local"), &exe),
    ];
    if let Some(found) = env.on_path(name) {
        // Claude Code's own installer puts its folder on PATH: that copy is
        // 'local' however it was found
        let path = found.to_string_lossy().into_owned();
        let is_local = !codex && local.iter().any(|l| l.eq_ignore_ascii_case(&path));
        return Some(Pick {
            path,
            from: if is_local { "local" } else { "PATH" },
        });
    }
    if !codex && let Some(p) = local.iter().find(|p| Path::new(p).exists()) {
        return Some(Pick {
            path: p.clone(),
            from: "local",
        });
    }
    bundled(name, env).map(|b| Pick {
        path: b.to_string_lossy().into_owned(),
        from: "bundled",
    })
}

/// [exe_pick] of `copilotcli`: no copy of its own or of an extension's.
fn copilot_pick(env: &Env) -> Option<Pick> {
    if !env.chatq_copilotcli.is_empty() {
        return Some(Pick {
            path: env.chatq_copilotcli.clone(),
            from: Cli::CopilotCli.exe_env(),
        });
    }
    let name = Cli::CopilotCli.provider().exe.unwrap_or_default();
    std::env::split_paths(&env.path)
        .filter(|d| {
            !d.components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case("copilot-shim"))
        })
        .find_map(|d| {
            on_path(
                name,
                d.as_os_str(),
                env.windows.then_some(env.pathext.as_str()),
            )
        })
        .map(|p| Pick {
            path: p.to_string_lossy().into_owned(),
            from: "PATH",
        })
}

/// `Get-Command <name> -CommandType Application`: the first of PATH's
/// folders holding it, by each of `pathext`'s extensions in order on
/// Windows (`Some`), as it is named elsewhere (`None`). The path as the
/// folder spells the file, whatever case PATHEXT wrote.
pub fn on_path(name: &str, path: &OsStr, pathext: Option<&str>) -> Option<PathBuf> {
    let exts: Vec<&str> = match pathext {
        Some(e) => e.split(';').filter(|e| !e.is_empty()).collect(),
        None => vec![""],
    };
    for dir in std::env::split_paths(path).filter(|d| !d.as_os_str().is_empty()) {
        for e in &exts {
            let p = dir.join(format!("{name}{e}"));
            if p.is_file() {
                return Some(as_spelled(p));
            }
        }
    }
    None
}

/// `p` with its file name as its folder spells it.
fn as_spelled(p: PathBuf) -> PathBuf {
    let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else {
        return p;
    };
    let Ok(rd) = list_dir(dir) else {
        return p;
    };
    let names: Vec<OsString> = rd.into_iter().map(|e| e.file_name()).collect();
    match names
        .iter()
        .find(|n| *n == name)
        .or_else(|| names.iter().find(|n| n.eq_ignore_ascii_case(name)))
    {
        Some(n) => dir.join(n),
        None => p,
    }
}

static EXT_VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-(\d+(?:\.\d+){1,3})(?:-|$)").expect("a valid pattern"));

/// The bundled copy: both VS Code extensions ship their own copy and put
/// none on PATH - on a machine that only ever used the panel this is the
/// only one there is. The newest extension folder's, across VS Code and its
/// forks (a tie keeps the first found); None if there is none, and for any
/// provider but `claude` and `codex`: agy's extension copy is never taken.
pub fn bundled(provider: &str, env: &Env) -> Option<PathBuf> {
    let codex = provider.eq_ignore_ascii_case("codex");
    if !codex && !provider.eq_ignore_ascii_case("claude") {
        return None;
    }
    let exe = match (codex, env.windows) {
        (true, true) => "codex.exe",
        (true, false) => "codex",
        (false, true) => "claude.exe",
        (false, false) => "claude",
    };
    let prefix = if codex {
        "openai.chatgpt-"
    } else {
        "anthropic.claude-code-"
    };
    let mut best: Option<(Vec<i64>, PathBuf)> = None;
    for root in [".vscode", ".vscode-insiders", ".cursor", ".windsurf"] {
        let ext = env.home.join(root).join("extensions");
        for d in entries(&ext).into_iter().filter(|d| d.is_dir()) {
            let name = d
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !name.to_lowercase().starts_with(prefix) {
                continue;
            }
            let Some(ver) = EXT_VERSION
                .captures(&name)
                .and_then(|m| parse_version(&m[1]))
            else {
                continue;
            };
            let bin = if codex {
                find_file(&d.join("bin"), exe)
            } else {
                Some(d.join("resources").join("native-binary").join(exe)).filter(|p| p.exists())
            };
            let Some(bin) = bin else { continue };
            if best
                .as_ref()
                .is_none_or(|(b, _)| cmp_version(&ver, b).is_gt())
            {
                best = Some((ver, bin));
            }
        }
    }
    best.map(|b| b.1)
}

/// `Get-ChildItem <dir> -Recurse -Filter <name> -File | Select-Object -First 1`:
/// the folder's own file first, then each folder's, by name.
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let all = entries(dir);
    for p in &all {
        if p.is_file()
            && p.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
        {
            return Some(p.clone());
        }
    }
    all.iter()
        .filter(|p| p.is_dir())
        .find_map(|p| find_file(p, name))
}

/// `[version]::TryParse`: two to four parts of digits, each within Int32.
pub fn parse_version(s: &str) -> Option<Vec<i64>> {
    let parts: Vec<&str> = s.split('.').collect();
    if !(2..=4).contains(&parts.len()) {
        return None;
    }
    parts
        .iter()
        .map(|p| {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            p.parse::<i32>().ok().map(i64::from)
        })
        .collect()
}

/// `[version]::CompareTo`: a part missing is less than any present.
pub fn cmp_version(a: &[i64], b: &[i64]) -> Ordering {
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(-1),
            b.get(i).copied().unwrap_or(-1),
        );
        if x != y {
            return x.cmp(&y);
        }
    }
    Ordering::Equal
}

/// Whether `version` is not below `floor`, as a floor on a CLI is checked:
/// the version compare gives none for a version that will not parse, and
/// none refuses nothing.
pub fn version_ok(version: &str, floor: &str) -> bool {
    match (parse_version(version), parse_version(floor)) {
        (Some(v), Some(f)) => cmp_version(&v, &f).is_ge(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn env_of(home: &Path) -> Env {
        Env {
            chatq_claude: String::new(),
            chatq_codex: String::new(),
            chatq_antigravity: String::new(),
            chatq_copilotcli: String::new(),
            home: home.to_path_buf(),
            claude_home: home.join(".claude"),
            path: OsString::new(),
            pathext: DEFAULT_PATHEXT.into(),
            windows: true,
        }
    }

    #[test]
    fn a_version_parses_as_dotnet_parses_it() {
        assert_eq!(parse_version("2.1"), Some(vec![2, 1]));
        assert_eq!(parse_version("02.01.0"), Some(vec![2, 1, 0]));
        assert_eq!(parse_version("2.1.0.5"), Some(vec![2, 1, 0, 5]));
        assert_eq!(parse_version("2"), None);
        assert_eq!(parse_version("2.1.0.5.6"), None);
        assert_eq!(parse_version("2..1"), None);
        assert_eq!(parse_version("2.x"), None);
        assert_eq!(parse_version("2.2147483647"), Some(vec![2, 2_147_483_647]));
        assert_eq!(parse_version("2.2147483648"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn a_missing_part_is_less_than_any_present() {
        assert_eq!(cmp_version(&[2, 1], &[2, 1, 0]), Ordering::Less);
        assert_eq!(cmp_version(&[2, 10], &[2, 9, 0]), Ordering::Greater);
        assert_eq!(cmp_version(&[2, 1, 0], &[2, 1, 0]), Ordering::Equal);
    }

    #[test]
    fn a_floor_refuses_only_a_version_that_parses_and_is_below_it() {
        assert!(version_ok("0.159.0", "0.159.0"));
        assert!(version_ok("0.159.2", "0.159.0"));
        assert!(version_ok("1.0.0", "0.159.0"));
        assert!(!version_ok("0.158.9", "0.159.0"));
        assert!(version_ok("unknown", "0.159.0"));
        assert!(version_ok("", "0.159.0"));
    }

    #[test]
    fn a_pick_names_the_override_of_its_provider_only() {
        let d = tmp("core-clifind-override");
        let mut e = env_of(&d);
        e.chatq_codex = "X:/codex.exe".into();
        assert_eq!(
            exe_pick("codex", &e),
            Some(Pick {
                path: "X:/codex.exe".into(),
                from: "CHATQ_CODEX"
            })
        );
        assert_eq!(exe_pick("CODEX", &e).map(|p| p.from), Some("CHATQ_CODEX"));
        assert_eq!(exe_pick("claude", &e), None);
        // another provider, none included, has no CLI: never claude's
        assert_eq!(exe_pick("", &e), None);
        assert_eq!(exe_pick("gemini", &e), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn agy_is_its_override_then_its_own_folder_and_nothing_else() {
        let d = tmp("core-clifind-agy");
        let mut e = env_of(&d);
        // PATH is never looked in, and an extension's copy is never taken
        fs::create_dir_all(d.join("bin")).unwrap();
        fs::write(d.join("bin").join("agy.exe"), "").unwrap();
        e.path = d.join("bin").into_os_string();
        assert_eq!(exe_pick("antigravity", &e), None);
        assert_eq!(bundled("antigravity", &e), None);
        let own = d.join(".gemini").join("bin");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("agy.exe"), "").unwrap();
        let got = exe_pick("Antigravity", &e).unwrap();
        assert_eq!(got.from, "local");
        assert!(got.path.ends_with("agy.exe"));
        // the installer's folder off Windows, after agy's own
        e.windows = false;
        assert_eq!(exe_pick("antigravity", &e), None);
        for dir in [".local", ".gemini"] {
            fs::create_dir_all(d.join(dir).join("bin")).unwrap();
            fs::write(d.join(dir).join("bin").join("agy"), "").unwrap();
            let got = exe_pick("antigravity", &e).unwrap();
            assert!(got.path.contains(dir), "{}", got.path);
        }
        e.windows = true;
        // the override is taken as it is, found or not
        e.chatq_antigravity = "X:/agy.exe".into();
        assert_eq!(
            exe_pick("antigravity", &e),
            Some(Pick {
                path: "X:/agy.exe".into(),
                from: "CHATQ_ANTIGRAVITY"
            })
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn copilot_is_found_past_vs_codes_shim() {
        let d = tmp("core-clifind-copilot");
        let shim = d.join("copilot-shim");
        let npm = d.join("npm");
        for f in [&shim, &npm] {
            fs::create_dir_all(f).unwrap();
            fs::write(f.join("copilot.cmd"), "").unwrap();
        }
        let mut e = env_of(&d);
        e.path = std::env::join_paths([&shim, &npm]).unwrap();
        let got = exe_pick("copilotcli", &e).unwrap();
        assert_eq!(got.from, "PATH");
        assert!(Path::new(&got.path).starts_with(&npm), "{}", got.path);
        e.path = std::env::join_paths([&shim]).unwrap();
        assert_eq!(exe_pick("copilotcli", &e), None);
        e.chatq_copilotcli = "X:/copilot.exe".into();
        assert_eq!(
            exe_pick("copilotcli", &e),
            Some(Pick {
                path: "X:/copilot.exe".into(),
                from: "CHATQ_COPILOTCLI"
            })
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_is_named_as_its_folder_spells_it() {
        let d = tmp("core-clifind-spelled");
        fs::create_dir_all(d.join("bin")).unwrap();
        fs::write(d.join("bin").join("tool.exe"), "").unwrap();
        let got = on_path("tool", d.join("bin").as_os_str(), Some(".EXE")).unwrap();
        assert_eq!(got.file_name().unwrap(), "tool.exe");
        assert_eq!(
            on_path("tool", d.join("bin").as_os_str(), Some(".CMD")),
            None
        );
        assert_eq!(
            on_path("tool", d.join("none").as_os_str(), Some(".EXE")),
            None
        );
        assert_eq!(on_path("tool", OsStr::new(""), Some(".EXE")), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_home_that_is_a_file_holds_no_extension() {
        let d = tmp("core-clifind-homefile");
        let f = d.join("home");
        fs::write(&f, "").unwrap();
        assert_eq!(bundled("claude", &env_of(&f)), None);
        assert_eq!(bundled("codex", &env_of(&f)), None);
        assert_eq!(exe_pick("claude", &env_of(&f)), None);
        let _ = fs::remove_dir_all(&d);
    }
}
