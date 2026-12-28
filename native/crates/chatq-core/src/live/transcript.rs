//! Finding a chat's transcript, moved out of the overlay collector so chatqd
//! can use it: [slug] ([Get-ChatSlug](src/core.ps1)), [find_transcript]
//! ([Find-ChatOverlayTranscript](src/overlay-data.ps1)),
//! [find_chat_transcript_path] ([Find-ChatTranscriptPath](src/live-chats.ps1)),
//! the project folders the index names ([project_dirs], with
//! [Select-ChatInProject](src/chatrm.ps1)'s [in_project]) and the files in
//! them ([project_files], [Get-ChatProjectFiles](src/chatrm.ps1)).

use crate::fsx::list_dir;
use crate::json::ieq;
use crate::live::index::{IndexRow, index_rows};
use crate::paths::{Paths, folder_key, join};
use crate::runenv::cmp_names;
use crate::time::{Flavour, Instant};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// Get-ChatSlug: Claude's folder name for a cwd, per UTF-16 unit.
pub fn slug(cwd: &str) -> String {
    slug_in(cwd, Flavour::Desktop)
}

/// Whether `-replace '[^A-Za-z0-9]'` (IgnoreCase) keeps `c`: an ASCII
/// letter or digit, or one that folds to an ASCII letter as that .NET's
/// regex folds: the Kelvin sign and `İ`, in both (overlay-text vectors).
fn slug_keeps(c: char, _fl: Flavour) -> bool {
    c.is_ascii_alphanumeric() || c == '\u{212A}' || c == '\u{130}'
}

/// [slug] under the PowerShell `fl`.
pub fn slug_in(cwd: &str, fl: Flavour) -> String {
    let mut p = cwd.trim_end_matches(['\\', '/']);
    // `$p -eq ''` is a culture compare: ignorable characters alone are ''
    let empty = p.chars().all(|c| {
        matches!(
            c,
            '\0' | '\u{AD}' | '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}'
        )
    });
    if empty || is_drive(p, fl) {
        p = cwd;
    }
    let mut out = String::with_capacity(p.len());
    for c in p.chars() {
        if slug_keeps(c, fl) {
            out.push(c);
        } else {
            for _ in 0..c.len_utf16() {
                out.push('-');
            }
        }
    }
    out
}

/// `$p -match '^[A-Za-z]:$'` (IgnoreCase; `$` also before a final LF).
fn is_drive(p: &str, fl: Flavour) -> bool {
    let p = p.strip_suffix('\n').unwrap_or(p);
    let mut cs = p.chars();
    matches!((cs.next(), cs.next(), cs.next()), (Some(c), Some(':'), None) if (c.is_ascii_alphabetic() || slug_keeps(c, fl)) && !c.is_ascii_digit())
}

/// Find-ChatOverlayTranscript: `projects/<slug>/<sid>.jsonl`, else the
/// first project folder holding `<sid>.jsonl`.
pub fn find_transcript(claude_home: &Path, cwd: &str, sid: &str) -> Option<PathBuf> {
    find_transcript_in(claude_home, cwd, sid, Flavour::Desktop)
}

/// [find_transcript] with the slug as the PowerShell `fl` makes it.
pub fn find_transcript_in(
    claude_home: &Path,
    cwd: &str,
    sid: &str,
    fl: Flavour,
) -> Option<PathBuf> {
    let root = join(&claude_home.to_string_lossy(), "projects");
    let file = format!("{sid}.jsonl");
    if !cwd.is_empty() {
        let p = join(&join(&root, &slug_in(cwd, fl)), &file);
        if Path::new(&p).exists() {
            return Some(PathBuf::from(p));
        }
    }
    // the first folder that has it wins, so in Get-ChildItem's order
    let rd = list_dir(Path::new(&root)).ok()?;
    for d in rd {
        // Get-ChildItem -Directory: directories (links to one too), never
        // a hidden or system one without -Force
        let Ok(md) = d.metadata() else { continue };
        if !is_listed_dir(&md) {
            continue;
        }
        let full = join(&join(&root, &d.file_name().to_string_lossy()), &file);
        if Path::new(&full).exists() {
            return Some(PathBuf::from(full));
        }
    }
    None
}

/// Find-ChatTranscriptPath: a chat's transcript by its id, as the open
/// looks for it. First the folders the index names for this project
/// ([project_dirs]), the first `<sid>.jsonl` in them; else
/// [find_transcript_in] under `home` (the chat's own Claude home).
/// `env_home` is `$script:ChatClaudeHome`, which the folder Claude Code
/// writes this cwd's chats to now is under. Folders sort by an ordinal
/// compare here, where PowerShell's `Sort-Object` goes by culture: they
/// part only where one id is in two folders and the names differ in more
/// than their letters' case.
pub fn find_chat_transcript_path(
    p: &Paths,
    env_home: &Path,
    home: &Path,
    cwd: &str,
    sid: &str,
    fl: Flavour,
) -> Option<PathBuf> {
    project_dirs(p, env_home, cwd, fl)
        .iter()
        .find_map(|d| file_named(d, sid))
        .or_else(|| find_transcript_in(home, cwd, sid, fl))
}

/// What "this project" means to [in_project]: Get-ChatProjectScope.
pub struct Scope {
    slug: String,
    leaf: String,
    folder: String,
}

pub fn scope_of(cwd: &str, fl: Flavour) -> Scope {
    let full = cwd.trim_end_matches(['\\', '/']);
    // `$Path -replace '^[^:]+::', ''`: a PowerShell provider's prefix
    let plain = match cwd.find(':') {
        Some(i) if i > 0 && cwd[i..].starts_with("::") => &cwd[i + 2..],
        _ => cwd,
    };
    Scope {
        slug: slug_in(full, fl),
        leaf: full
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_string(),
        folder: folder_key(plain),
    }
}

/// Test-ChatInProject: exact, never a prefix. A Claude row's group is the
/// project's slug; a Codex row held to its whole folder when the index has
/// it; any other, and a Codex row without one, by the folder's leaf name.
pub fn in_project(r: &IndexRow, s: &Scope) -> bool {
    if r.group.is_empty() {
        return false;
    }
    if ieq(&r.provider, "claude") {
        return ieq(&r.group, &s.slug);
    }
    // the leaf is the loosest test, so a Codex, Gemini CLI, Antigravity or
    // Copilot CLI row with a Cwd is held to its whole folder
    // (Test-ChatInProject)
    if ["codex", "gemini", "antigravity", "copilotcli"]
        .iter()
        .any(|p| ieq(&r.provider, p))
        && let Some(c) = r.cwd.as_deref().filter(|c| !c.is_empty())
    {
        return ieq(&folder_key(c), &s.folder);
    }
    ieq(&r.group, &s.leaf)
}

/// Get-ChatProjectFiles' folders: those of the index's rows for the
/// project (all of them when none is in it, none when the index is empty),
/// and where Claude Code writes this cwd's chats now - a renamed project's
/// transcripts are moved there while the index names the old folder - sorted
/// and each once, a name's case aside.
pub fn project_dirs(p: &Paths, env_home: &Path, cwd: &str, fl: Flavour) -> Vec<PathBuf> {
    let rows = index_rows(p, fl);
    if rows.is_empty() {
        return Vec::new();
    }
    let scope = scope_of(cwd, fl);
    let mine: Vec<&IndexRow> = rows.iter().filter(|r| in_project(r, &scope)).collect();
    let rows: Vec<&IndexRow> = if mine.is_empty() {
        rows.iter().collect()
    } else {
        mine
    };
    // Split-Path -Parent, which a path with no folder in it has none of
    let mut dirs: Vec<String> = rows
        .iter()
        .filter_map(|r| {
            let i = r.path.rfind(['\\', '/'])?;
            let keep = if r.path[..i].ends_with(':') { i + 1 } else { i };
            Some(r.path[..keep].to_string())
        })
        .filter(|d| !d.is_empty())
        .collect();
    let projects = join(&env_home.to_string_lossy(), "projects");
    dirs.push(join(&projects, &slug_in(cwd, fl)));
    dirs.sort_by(|a, b| cmp_names(a, b, fl));
    dirs.dedup_by(|a, b| cmp_names(a, b, fl) == Ordering::Equal);
    dirs.into_iter().map(PathBuf::from).collect()
}

/// The first file of `dir` that `Get-ChildItem -File` lists and whose
/// BaseName is `sid` and Extension `.jsonl`, either in any case.
pub fn file_named(dir: &Path, sid: &str) -> Option<PathBuf> {
    let mut hits: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|md| is_listed_file(&md)))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            n.rfind('.')
                .is_some_and(|i| ieq(&n[..i], sid) && ieq(&n[i..], ".jsonl"))
        })
        .collect();
    hits.sort_by(|a, b| cmp_names(a, b, Flavour::Desktop));
    hits.first().map(|n| dir.join(n))
}

#[cfg(windows)]
pub fn is_listed_file(md: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    let a = md.file_attributes();
    // not a DIRECTORY, and neither HIDDEN nor SYSTEM
    a & 0x10 == 0 && a & 0x6 == 0
}

#[cfg(not(windows))]
pub fn is_listed_file(md: &std::fs::Metadata) -> bool {
    md.is_file()
}

#[cfg(windows)]
pub fn is_listed_dir(md: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    let a = md.file_attributes();
    // DIRECTORY, and neither HIDDEN nor SYSTEM
    a & 0x10 != 0 && a & 0x6 == 0
}

#[cfg(not(windows))]
pub fn is_listed_dir(md: &std::fs::Metadata) -> bool {
    md.is_dir()
}

/// One file of a project's folders as [Get-ChatProjectFiles](src/chatrm.ps1)
/// lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectFile {
    /// `FullName`
    pub path: PathBuf,
    /// `BaseName`: the name less its extension
    pub base: String,
    /// `Extension`: from the last dot, the dot included; empty for a name
    /// with none, or one that ends in the dot
    pub ext: String,
    /// `LastWriteTime`
    pub wrote: Instant,
}

/// [Get-ChatProjectFiles](src/chatrm.ps1): every top-level file, of any
/// extension, of each of [project_dirs]' folders that is there
/// (`Get-ChildItem -File`; a folder that is not there is skipped). So an
/// empty index gives no files; when no index row is in the cwd's project,
/// all rows' folders are used; `C:\A` and `c:\a` are one folder. A folder's
/// files are in name order, the order a listing of it comes in.
// Deferred: DEFERRED.md "PowerShell's culture compares, approximated"
pub fn project_files(p: &Paths, env_home: &Path, cwd: &str, fl: Flavour) -> Vec<ProjectFile> {
    let mut out = Vec::new();
    for dir in project_dirs(p, env_home, cwd, fl) {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<(String, Instant)> = rd
            .flatten()
            .filter_map(|e| {
                let md = e.metadata().ok().filter(is_listed_file)?;
                let wrote = Instant::from(md.modified().ok()?);
                Some((e.file_name().to_string_lossy().into_owned(), wrote))
            })
            .collect();
        files.sort_by(|a, b| cmp_names(&a.0, &b.0, fl));
        for (name, wrote) in files {
            // .NET's Extension: none for a trailing dot
            let (base, ext) = match name.rfind('.') {
                Some(i) if i + 1 < name.len() => (name[..i].to_string(), name[i..].to_string()),
                _ => (name.clone(), String::new()),
            };
            out.push(ProjectFile {
                path: dir.join(&name),
                base,
                ext,
                wrote,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A fresh folder beside the test binary, under the target dir.
    fn scratch(name: &str) -> PathBuf {
        let exe = std::env::current_exe().expect("exe");
        let d = exe.parent().expect("dir").join("tmp").join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("scratch");
        d
    }

    fn index(root: &Path, rows: &[(&str, &str, &Path)]) {
        let mut csv = String::from("Provider,Path,Size,Mtime,Id,Group\r\n");
        for (group, id, dir) in rows {
            csv.push_str(&format!(
                "claude,{},1,1,{id},{group}\r\n",
                dir.join(format!("{id}.jsonl")).display()
            ));
        }
        fs::create_dir_all(root.join("data")).expect("data");
        fs::write(root.join("data").join("chat-index.csv"), csv).expect("index");
    }

    fn names(files: &[ProjectFile]) -> Vec<String> {
        files
            .iter()
            .map(|f| format!("{}{}", f.base, f.ext))
            .collect()
    }

    #[test]
    fn slugs_count_utf16_units() {
        assert_eq!(slug("C:\\"), "C--");
        assert_eq!(slug("C:"), "C-");
        assert_eq!(slug("D:\\w\\p\u{1F600}"), "D--w-p--");
    }

    #[test]
    fn an_empty_index_has_no_files() {
        let root = scratch("pf-empty");
        let paths = Paths::new(&root.to_string_lossy());
        // no index file at all, then a header only
        assert!(project_files(&paths, &root, "C:\\w\\p", Flavour::Desktop).is_empty());
        index(&root, &[]);
        assert!(project_files(&paths, &root, "C:\\w\\p", Flavour::Desktop).is_empty());
    }

    #[test]
    fn no_row_in_the_project_uses_every_rows_folder() {
        let root = scratch("pf-all");
        let (a, b) = (root.join("a"), root.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("one.jsonl"), "x").unwrap();
        fs::write(b.join("two.jsonl"), "x").unwrap();
        index(&root, &[("proj-a", "one", &a), ("proj-b", "two", &b)]);
        let paths = Paths::new(&root.to_string_lossy());
        // a cwd that is neither project: both folders
        let all = project_files(&paths, &root, "C:\\elsewhere", Flavour::Desktop);
        assert_eq!(names(&all), ["one.jsonl", "two.jsonl"]);
        // a cwd whose slug is proj-a: its folder only
        let mine = project_files(&paths, &root, "proj-a", Flavour::Desktop);
        assert_eq!(names(&mine), ["one.jsonl"]);
    }

    #[cfg(windows)]
    #[test]
    fn folders_that_differ_in_case_are_one_and_a_missing_one_is_skipped() {
        let root = scratch("pf-case");
        let a = root.join("Dir");
        fs::create_dir_all(&a).unwrap();
        fs::write(a.join("s.jsonl"), "x").unwrap();
        let upper = a.to_string_lossy().to_uppercase();
        let lower = a.to_string_lossy().to_lowercase();
        let gone = root.join("gone");
        index(
            &root,
            &[
                ("g", "s", Path::new(&upper)),
                ("g", "t", Path::new(&lower)),
                ("g", "u", &gone),
            ],
        );
        let paths = Paths::new(&root.to_string_lossy());
        let files = project_files(&paths, &root, "g", Flavour::Desktop);
        // listed once, not twice; `gone` and the cwd's own projects folder
        // are not there
        assert_eq!(names(&files), ["s.jsonl"]);
    }

    #[test]
    fn json_and_txt_files_are_listed_with_their_parts() {
        let root = scratch("pf-ext");
        let d = root.join("d");
        fs::create_dir_all(&d).unwrap();
        for n in ["a.jsonl", "b.json", "c.txt", "noext"] {
            fs::write(d.join(n), "x").unwrap();
        }
        fs::create_dir_all(d.join("sub")).unwrap();
        index(&root, &[("g", "a", &d)]);
        let paths = Paths::new(&root.to_string_lossy());
        let files = project_files(&paths, &root, "g", Flavour::Desktop);
        let got: Vec<(&str, &str)> = files
            .iter()
            .map(|f| (f.base.as_str(), f.ext.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("a", ".jsonl"),
                ("b", ".json"),
                ("c", ".txt"),
                ("noext", "")
            ]
        );
        assert!(files.iter().all(|f| f.path.starts_with(&d)));
    }
}
