// The root an operation works in (docs/maintenance-spec.md 4.2): the first of
// these that holds a loader ([Paths::loader](chatq_core::paths::Paths::loader)).
//
//   1. `--root <R>`: given and without a loader, refused (usage, 64)
//   2. the exe's own root, `R/bin/<v or current>/<target>/chatq-overlay.exe`
//   3. the installed tool folder, as the extension's `toolFolder` and
//      `defaultFolder` decide it: `chatManager.folder` in this PC's VS Code
//      user settings (JSONC, `~` expanded, a full path only), else
//      `<home>\Tools\Chat-Session-Agent-Mk5`, else
//      `<home>\Tools\Charlie-and-the-chat-factory`
//   4. none: a bare PC, whose root is the exe's own folder, so the backups
//      sit in `<folder>\data\backups\`
//
// Step 3 is what `Import.cmd`, run from an extracted export on a PC that has
// Chat Manager, meets: the zip's exe is not under a root, and this finds the
// real one. It reads this PC's VS Code settings, so it must run before Import
// writes the zip's over them.

use std::path::{Path, PathBuf};

use chatq_core::paths::Paths;

use super::setup::jsonc;

/// The root found and how: `by` is one of `--root`, `exe`, `vscode setting`,
/// `default folder`, `bare`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub dir: PathBuf,
    pub by: &'static str,
    /// the folders of step 3 that were looked in, for a bare PC's words
    pub looked: Vec<PathBuf>,
}

impl Root {
    /// Whether a Chat Manager is installed at the root (a loader is there).
    #[cfg(test)]
    pub fn installed(&self) -> bool {
        has_loader(&self.dir)
    }

    /// The plan's words for a PC with no Chat Manager.
    #[cfg(test)]
    pub fn not_installed(&self) -> String {
        let looked: Vec<String> = self
            .looked
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        format!(
            "Chat Manager is not installed here (looked in {})",
            looked.join(", ")
        )
    }
}

fn has_loader(dir: &Path) -> bool {
    Paths::new(&dir.to_string_lossy()).loader().is_file()
}

/// `~` at the start of a path, as the extension's `expandHome`.
fn expand_home(p: &str, home: &Path) -> PathBuf {
    match p.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            let mut h = home.to_path_buf();
            let rest = rest.trim_start_matches(['/', '\\']);
            if !rest.is_empty() {
                h.push(rest);
            }
            h
        }
        _ => PathBuf::from(p),
    }
}

/// `chatManager.folder` of this PC's VS Code user settings, when it is set to
/// a full path.
fn vscode_setting(vscode_user: &Path, home: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(vscode_user.join("settings.json")).ok()?;
    let root = jsonc::parse(&text)?;
    let set = root.get("chatManager.folder")?.str()?.trim().to_string();
    if set.is_empty() {
        return None;
    }
    let p = expand_home(&set, home);
    p.is_absolute().then_some(p)
}

/// The root (spec 4.2). `flag` is `--root`, `exe` the running exe. Err is a
/// `--root` that names no Chat Manager folder.
pub fn find(
    flag: Option<&Path>,
    exe: &Path,
    home: &Path,
    vscode_user: &Path,
) -> Result<Root, String> {
    let found = |dir: PathBuf, by| {
        Ok(Root {
            dir,
            by,
            looked: Vec::new(),
        })
    };
    if let Some(r) = flag {
        return if has_loader(r) {
            found(r.to_path_buf(), "--root")
        } else {
            Err(format!(
                "--root {} holds no Chat Manager (its {} is not there).",
                r.display(),
                chatq_core::paths::LOADER
            ))
        };
    }
    if let Some(r) = chatq_core::runs::cli::root_of_exe(exe) {
        return found(r, "exe");
    }
    let mut looked = Vec::new();
    if let Some(p) = vscode_setting(vscode_user, home) {
        if has_loader(&p) {
            return found(p, "vscode setting");
        }
        looked.push(p);
    }
    for name in ["Chat-Session-Agent-Mk5", "Charlie-and-the-chat-factory"] {
        let p = home.join("Tools").join(name);
        if has_loader(&p) {
            return found(p, "default folder");
        }
        looked.push(p);
    }
    Ok(Root {
        dir: exe.parent().map(Path::to_path_buf).unwrap_or_default(),
        by: "bare",
        looked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::scratch;
    use std::fs;

    fn install(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(chatq_core::paths::LOADER), "# loader\n").unwrap();
    }

    fn exe_in(root: &Path) -> PathBuf {
        let d = root
            .join("bin")
            .join("1.4.5")
            .join("x86_64-pc-windows-msvc");
        fs::create_dir_all(&d).unwrap();
        let e = d.join("chatq-overlay.exe");
        fs::write(&e, "x").unwrap();
        e
    }

    #[test]
    fn root_from_flag_exe_vscode_setting_default_or_bare() {
        let d = scratch("root", "order");
        let home = d.join("home");
        let user = home.join("AppData/Roaming/Code/User");
        fs::create_dir_all(&user).unwrap();
        let loose = d.join("extracted").join("chatq-overlay.exe");
        fs::create_dir_all(loose.parent().unwrap()).unwrap();
        fs::write(&loose, "x").unwrap();

        // 4. nothing installed: a bare PC, the exe's own folder, and what was looked in
        let bare = find(None, &loose, &home, &user).unwrap();
        assert_eq!((bare.by, bare.dir.clone()), ("bare", d.join("extracted")));
        assert!(!bare.installed());
        assert_eq!(bare.looked.len(), 2, "{:?}", bare.looked);
        assert!(
            bare.not_installed()
                .starts_with("Chat Manager is not installed here (looked in ")
        );

        // 3b. the default folder, the old name when it is the one with a loader
        let old = home.join("Tools/Charlie-and-the-chat-factory");
        install(&old);
        let r = find(None, &loose, &home, &user).unwrap();
        assert_eq!((r.by, r.dir), ("default folder", old.clone()));
        let new = home.join("Tools/Chat-Session-Agent-Mk5");
        install(&new);
        assert_eq!(find(None, &loose, &home, &user).unwrap().dir, new);

        // 3a. chatManager.folder, JSONC, `~` expanded, beats the default
        let mine = home.join("Mine");
        install(&mine);
        fs::write(
            user.join("settings.json"),
            "{\n // where\n \"chatManager.folder\": \"~/Mine\",\n}\n",
        )
        .unwrap();
        let r = find(None, &loose, &home, &user).unwrap();
        assert_eq!((r.by, r.dir), ("vscode setting", mine.clone()));
        // a relative path is not taken, nor is one with no loader
        fs::write(
            user.join("settings.json"),
            "{\"chatManager.folder\": \"rel/x\"}",
        )
        .unwrap();
        assert_eq!(
            find(None, &loose, &home, &user).unwrap().by,
            "default folder"
        );
        fs::write(
            user.join("settings.json"),
            format!(
                "{{\"chatManager.folder\": {}}}",
                serde_json::to_string(&d.join("empty").to_string_lossy()).unwrap()
            ),
        )
        .unwrap();
        assert_eq!(
            find(None, &loose, &home, &user).unwrap().by,
            "default folder"
        );

        // 2. the exe under a root beats the setting
        let rooted = d.join("rooted");
        install(&rooted);
        let exe = exe_in(&rooted);
        let r = find(None, &exe, &home, &user).unwrap();
        assert_eq!((r.by, r.dir), ("exe", rooted.clone()));

        // 1. --root beats all; without a loader it is refused
        let r = find(Some(&mine), &exe, &home, &user).unwrap();
        assert_eq!((r.by, r.dir), ("--root", mine));
        let e = find(Some(&d.join("nope")), &exe, &home, &user).unwrap_err();
        assert!(e.contains("holds no Chat Manager"), "{e}");
    }
}
