// Backups in one place, and Undo import (docs/maintenance-spec.md 5.4, step
// 2.4). Every file Import replaces or merges is copied, before it is
// written, into `data/backups/import-<stamp>/files/` under its path relative
// to the home; nothing is written beside the user's files (D1: where the
// script leaves `<file>.pre-restore`). `backup.json` names each file Import
// wrote, what it was (`new`, `replace`, `merge`), where its copy is and what
// the file was when Import ended (`after`), so Undo can tell a file the user
// changed since.
//
// Undo (`undo`) puts each `replace` and `merge` copy back and moves each
// `new` file into `data/backups/undo-<stamp>/`, never deleting one; a file
// changed since the import has its current copy kept there too. Installs
// and registry values are listed as not undone (DEFERRED.md "Undo import:
// registry values"). Undo refuses while VS Code or `claude` runs, as Import
// does (spec 5.2.2): both write their settings back.

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};

use super::export::{Mode, Stamp, unix_of};
use crate::maint::env::{Env, Procs, blocked_words, blockers};
use crate::maint::out::{self, Sink};

pub const FORMAT: u64 = 1;

/// `20261211-101500` for a `made` of `2026-12-11T10:15:00Z`: the digits of
/// the moment, as the folder names carry them.
pub fn stamp_name(made: &str) -> String {
    let digits: String = made.chars().filter(char::is_ascii_digit).collect();
    let digits = format!("{digits:0<14}");
    format!("{}-{}", &digits[..8], &digits[8..14])
}

/// `unix` seconds as `2026-12-11T10:15:00Z`.
pub fn iso(unix: i64) -> String {
    chrono::DateTime::from_timestamp(unix, 0)
        .map(|t| t.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

/// A file as it is: its size and its modified time to the second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub bytes: u64,
    pub modified: Option<i64>,
}

impl State {
    pub fn of(path: &Path) -> Option<State> {
        let m = fs::metadata(path).ok()?;
        Some(State {
            bytes: m.len(),
            modified: unix_of(&m),
        })
    }

    pub fn json(&self) -> Value {
        json!({"bytes": self.bytes, "modified": self.modified.map(iso)})
    }
}

/// The file's modified time set, as the zip had it (best effort: a read-only
/// or held file keeps the time it was written at).
pub fn set_mtime(path: &Path, unix: i64) -> io::Result<()> {
    let t = if unix >= 0 {
        UNIX_EPOCH + Duration::from_secs(unix.unsigned_abs())
    } else {
        UNIX_EPOCH - Duration::from_secs(unix.unsigned_abs())
    };
    OpenOptions::new().write(true).open(path)?.set_modified(t)
}

/// The components of `target` below `home`, compared case-blind, or None
/// when it is not below it.
fn below(home: &Path, target: &Path) -> Option<Vec<String>> {
    let mut h = home.components();
    let mut t = target.components();
    loop {
        match (h.next(), t.next()) {
            (None, Some(c)) => {
                let mut rest = vec![lossy(c.as_os_str())];
                rest.extend(t.map(|c| lossy(c.as_os_str())));
                return Some(rest);
            }
            (Some(a), Some(b))
                if lossy(a.as_os_str()).to_lowercase() == lossy(b.as_os_str()).to_lowercase() => {}
            _ => return None,
        }
    }
}

fn lossy(s: &OsStr) -> String {
    s.to_string_lossy().into_owned()
}

/// Where the copy of `target` lives in a backup folder: `files/home/<path
/// below the home>`, or for a target outside the home `files/abs/<drive>/<rest>`.
pub fn copy_rel(home: &Path, target: &Path) -> String {
    if let Some(rest) = below(home, target) {
        return format!("files/home/{}", rest.join("/"));
    }
    let mut comps = target.components();
    let drive = match comps.next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(l) | Prefix::VerbatimDisk(l) => {
                (l as char).to_ascii_uppercase().to_string()
            }
            _ => lossy(p.as_os_str())
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect(),
        },
        _ => "root".to_string(),
    };
    let rest: Vec<String> = comps
        .filter_map(|c| match c {
            Component::Normal(n) => Some(lossy(n)),
            _ => None,
        })
        .collect();
    format!("files/abs/{drive}/{}", rest.join("/"))
}

/// A copy of `src` at `dst` with its modified time.
pub(super) fn copy_keeping_time(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(dir) = dst.parent() {
        fs::create_dir_all(dir)?;
    }
    // off Windows config.json holds the keys as they are: its copy, and what
    // an undo puts back, are the owner's alone
    if cfg!(unix) && [src, dst].iter().any(|p| p.ends_with("config.json")) {
        chatq_core::fsx::save_private_bytes(dst, &fs::read(src)?)?;
    } else {
        fs::copy(src, dst)?;
    }
    if let Some(t) = fs::metadata(src).ok().as_ref().and_then(unix_of) {
        let _ = set_mtime(dst, t);
    }
    Ok(())
}

/// What a file Import wrote was before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Was {
    New,
    Replace,
    Merge,
}

impl Was {
    pub fn word(self) -> &'static str {
        match self {
            Was::New => "new",
            Was::Replace => "replace",
            Was::Merge => "merge",
        }
    }
}

struct Rec {
    target: PathBuf,
    was: Was,
    copy: Option<String>,
}

/// One import's backup folder, `data/backups/import-<stamp>/`, or one
/// Apply's, `data/backups/apply-<stamp>/` (it holds registry rows alone).
pub struct Backup {
    pub dir: PathBuf,
    kind: &'static str,
    made: String,
    source: String,
    home: PathBuf,
    files: Vec<Rec>,
    pub installs: Vec<String>,
    /// registry values as they were before Apply wrote them (spec 5.4)
    registry: Vec<Value>,
    /// the services and PlatformIO setting, as they were
    others: Vec<Value>,
}

impl Backup {
    /// Makes the folder (it must not be there yet) and its `backup.json`.
    pub fn begin(env: &Env, stamp: &Stamp, source: &str) -> io::Result<Backup> {
        Backup::begin_kind(env, stamp, "import", source)
    }

    /// [Backup::begin] for a folder of `kind` (`import` or `apply`): the
    /// folder is `<kind>-<stamp>`.
    pub fn begin_kind(
        env: &Env,
        stamp: &Stamp,
        kind: &'static str,
        source: &str,
    ) -> io::Result<Backup> {
        let dir = env
            .backups_dir()
            .join(format!("{kind}-{}", stamp_name(&stamp.made)));
        fs::create_dir_all(env.backups_dir())?;
        fs::create_dir(&dir)?;
        let b = Backup {
            dir,
            kind,
            made: stamp.made.clone(),
            source: source.to_string(),
            home: env.home.clone(),
            files: Vec::new(),
            installs: Vec::new(),
            registry: Vec::new(),
            others: Vec::new(),
        };
        b.write()?;
        Ok(b)
    }

    /// `target`, as it is, copied into `files/` before Import writes it.
    pub fn keep(&self, target: &Path) -> io::Result<String> {
        let rel = copy_rel(&self.home, target);
        copy_keeping_time(target, &self.dir.join(&rel))?;
        Ok(rel)
    }

    /// `target` was written; `copy` is what [Backup::keep] returned for it.
    pub fn record(&mut self, target: &Path, was: Was, copy: Option<String>) {
        self.files.push(Rec {
            target: target.to_path_buf(),
            was,
            copy,
        });
    }

    /// Old values of what a privacy write changed, as
    /// [Old::json](super::privacy::Old::json) or an `elevated-result.json`
    /// gives them: a row with a `key` is a registry value, any other row
    /// (a service, PlatformIO) is kept in `others`. Recorded for the user,
    /// not undone (Q8).
    pub fn record_before(&mut self, rows: &[Value]) {
        for r in rows {
            if r.get("key").is_some() {
                self.registry.push(r.clone());
            } else {
                self.others.push(r.clone());
            }
        }
    }

    /// How many old-value rows are kept so far (registry rows, the others).
    pub fn rows(&self) -> (usize, usize) {
        (self.registry.len(), self.others.len())
    }

    /// Takes back the old-value rows kept after `to` ([Backup::rows]): they
    /// were kept for a write that never happened. Not written until
    /// [Backup::write].
    pub fn rewind(&mut self, to: (usize, usize)) {
        self.registry.truncate(to.0);
        self.others.truncate(to.1);
    }

    /// `backup.json` as it stands, each file's `after` read from the disk
    /// now: called when Import is done, so the later writes are counted in.
    pub fn write(&self) -> io::Result<()> {
        let files: Vec<Value> = self
            .files
            .iter()
            .map(|r| {
                json!({
                    "target": r.target.to_string_lossy(),
                    "was": r.was.word(),
                    "copy": r.copy,
                    "after": State::of(&r.target).map(|s| s.json()),
                })
            })
            .collect();
        let mut doc = json!({
            "format": FORMAT,
            "kind": self.kind,
            "made": self.made,
            "source": self.source,
            "home": self.home.to_string_lossy(),
            "files": files,
            "registry": self.registry,
            "installs": self.installs,
            "undone": null,
        });
        if !self.others.is_empty() {
            doc["others"] = json!(self.others);
        }
        let text = serde_json::to_string_pretty(&doc).map_err(io::Error::other)? + "\n";
        chatq_core::fsx::save_text(&self.dir.join("backup.json"), &text)
    }
}

// ---- undo ----------------------------------------------------------------

/// A file of a backup, read back.
struct Row {
    target: PathBuf,
    was: String,
    copy: Option<PathBuf>,
    after: Option<(u64, Option<String>)>,
}

/// An import's backup folder, read.
struct Found {
    dir: PathBuf,
    doc: Value,
    rows: Vec<Row>,
}

/// `import-yyyymmdd-HHMMSS`, which is all a folder of ours is named.
fn is_import_name(name: &str) -> bool {
    let b = name.as_bytes();
    name.len() == "import-".len() + 15
        && name.starts_with("import-")
        && b["import-".len() + 8] == b'-'
        && name["import-".len()..]
            .chars()
            .enumerate()
            .all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() })
}

/// A `copy` of a `backup.json` that stays inside the backup folder: a
/// relative path of plain names, so a hand-edited file cannot aim a restore
/// at another folder.
fn safe_copy(copy: &str) -> Option<PathBuf> {
    let p = Path::new(copy);
    (!copy.is_empty()
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && !copy.contains(':'))
    .then(|| p.to_path_buf())
}

fn find(env: &Env, id: Option<&str>) -> Result<Found, String> {
    let root = env.backups_dir();
    let dir = match id {
        Some(id) => {
            let name = if id.starts_with("import-") {
                id.to_string()
            } else {
                format!("import-{id}")
            };
            if !is_import_name(&name) {
                return Err(format!("\"{id}\" is not the name of an import."));
            }
            root.join(name)
        }
        None => {
            let mut names: Vec<String> = fs::read_dir(&root)
                .map(|rd| {
                    rd.filter_map(Result::ok)
                        .map(|e| lossy(&e.file_name()))
                        .filter(|n| is_import_name(n))
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            // the last one not undone
            let open = names.into_iter().rev().find(|n| {
                read_doc(&root.join(n))
                    .ok()
                    .is_some_and(|d| d["undone"].is_null())
            });
            match open {
                Some(n) => root.join(n),
                None => return Err("There is no import to undo.".into()),
            }
        }
    };
    let doc = read_doc(&dir)?;
    if doc["format"].as_u64().unwrap_or(0) > FORMAT {
        return Err("That backup was made by a newer Chat Manager.".into());
    }
    if !doc["undone"].is_null() {
        return Err("That import was already undone.".into());
    }
    let mut rows = Vec::new();
    for f in doc["files"].as_array().into_iter().flatten() {
        let target = f["target"]
            .as_str()
            .ok_or("backup.json has a file with no target")?;
        let was = f["was"].as_str().unwrap_or("new").to_string();
        let copy = match f["copy"].as_str() {
            Some(c) => Some(safe_copy(c).ok_or("backup.json names a copy outside its folder")?),
            None => None,
        };
        let after = f["after"].as_object().map(|a| {
            (
                a.get("bytes").and_then(Value::as_u64).unwrap_or(0),
                a.get("modified")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            )
        });
        rows.push(Row {
            target: PathBuf::from(target),
            was,
            copy,
            after,
        });
    }
    Ok(Found { dir, doc, rows })
}

fn read_doc(dir: &Path) -> Result<Value, String> {
    let path = dir.join("backup.json");
    let bytes =
        fs::read(&path).map_err(|e| format!("{} could not be read: {e}", path.display()))?;
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
        .map_err(|_| format!("{} is not valid JSON.", path.display()))
}

/// Whether the file is not as Import left it: its size or its time (to the
/// second) is not `after`'s, or it is gone.
fn changed_since(r: &Row) -> bool {
    match (State::of(&r.target), &r.after) {
        (Some(now), Some((bytes, modified))) => {
            now.bytes != *bytes || now.modified.map(iso) != *modified
        }
        (None, _) => true,
        (Some(_), None) => false,
    }
}

fn plan_rows(f: &Found) -> Vec<Value> {
    f.rows
        .iter()
        .map(|r| {
            let here = r.target.exists();
            let action = match (r.was.as_str(), here) {
                ("new", true) => "move aside",
                ("new", false) => "gone already",
                _ => "put back",
            };
            json!({
                "target": r.target.to_string_lossy(),
                "was": r.was,
                "action": action,
                "changedSince": here && changed_since(r),
            })
        })
        .collect()
}

fn plan_id(f: &Found, rows: &[Value]) -> String {
    let canonical = json!({"dir": f.dir.to_string_lossy(), "rows": rows});
    let mut id = chatq_core::fsx::sha256_hex(canonical.to_string().as_bytes());
    id.truncate(16);
    id
}

/// A file moved into `to`, across volumes if it must.
pub fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_keeping_time(from, to)?;
    fs::remove_file(from)
}

/// `setup undo [<id>]` (spec 5.4): the plan, or the undo.
// Deferred: DEFERRED.md "Undo import: registry values" (registry values,
// services, PlatformIO and installs are recorded, never put back).
pub fn undo(
    env: &Env,
    procs: &dyn Procs,
    stamp: &Stamp,
    id: Option<&str>,
    mode: Mode,
    sink: &mut dyn Sink,
) {
    let found = match find(env, id) {
        Ok(f) => f,
        Err(e) => {
            sink.emit(out::refused(&e));
            return;
        }
    };
    let rows = plan_rows(&found);
    let plan = plan_id(&found, &rows);
    let name = lossy(found.dir.file_name().unwrap_or_default());
    let blocked = blockers(procs);
    match mode {
        Mode::Plan => sink.emit(json!({
            "outcome": "plan",
            "op": "undo",
            "planId": plan,
            "import": name,
            "blockers": blocked
                .iter()
                .map(|(what, pids)| json!({"what": what, "pids": pids}))
                .collect::<Vec<_>>(),
            "files": rows,
            "notUndone": not_undone(&found.doc),
        })),
        Mode::Run(_) if !blocked.is_empty() => {
            sink.emit(out::refused(&blocked_words(&blocked, "Undoing an import")))
        }
        Mode::Run(given) if given != plan => sink.emit(out::changed()),
        Mode::Run(_) => run_undo(env, stamp, &found, &name, sink),
    }
}

/// The installs, the registry values and the services and PlatformIO an
/// undo leaves as they are.
fn not_undone(doc: &Value) -> Value {
    json!({
        "installs": doc["installs"],
        "registry": doc["registry"],
        "others": doc["others"],
    })
}

fn run_undo(env: &Env, stamp: &Stamp, found: &Found, name: &str, sink: &mut dyn Sink) {
    let folder = format!("undo-{}", stamp_name(&stamp.made));
    let aside = env.backups_dir().join(&folder);
    let mut restored = Vec::new();
    let mut moved = Vec::new();
    let mut changed = Vec::new();
    let mut failed = Vec::new();
    for (i, r) in found.rows.iter().enumerate() {
        let t = r.target.to_string_lossy().into_owned();
        let kept_as = aside.join(copy_rel(&env.home, &r.target));
        let here = r.target.exists();
        let was_changed = here && changed_since(r);
        let step: io::Result<()> = (|| {
            if was_changed {
                changed.push(t.clone());
            }
            match (r.was.as_str(), &r.copy) {
                ("new", _) => {
                    if here {
                        move_file(&r.target, &kept_as)?;
                        moved.push(t.clone());
                    }
                }
                (_, Some(copy)) => {
                    if was_changed {
                        copy_keeping_time(&r.target, &kept_as)?;
                    }
                    copy_keeping_time(&found.dir.join(copy), &r.target)?;
                    restored.push(t.clone());
                }
                (_, None) => {
                    return Err(io::Error::other("its copy is not in the backup"));
                }
            }
            Ok(())
        })();
        if let Err(e) = step {
            failed.push(json!({"target": t, "why": e.to_string()}));
        }
        sink.emit(out::step("files", i as u64 + 1, found.rows.len() as u64));
    }
    // marked undone only when every file went back: a second try would find
    // the rest
    if failed.is_empty() {
        let mut doc = found.doc.clone();
        doc["undone"] = json!({"made": stamp.made, "folder": folder});
        let text = serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n";
        if let Err(e) = chatq_core::fsx::save_text(&found.dir.join("backup.json"), &text) {
            failed.push(json!({"target": "backup.json", "why": e.to_string()}));
        }
    }
    sink.emit(json!({
        "outcome": if failed.is_empty() { "undone" } else { "partly" },
        "import": name,
        "restored": restored,
        "movedAside": moved,
        "changedSince": changed,
        "asideFolder": aside.to_string_lossy(),
        "failed": failed,
        "notUndone": not_undone(&found.doc),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::env::Table;
    use crate::maint::out::Collect;
    use crate::maint::scratch;

    fn stamp(made: &str, unix: i64) -> Stamp {
        Stamp {
            made: made.into(),
            unix,
            machine: "PC".into(),
        }
    }

    #[test]
    fn the_stamp_name_is_the_digits_of_the_moment() {
        assert_eq!(stamp_name("2026-12-11T10:15:00Z"), "20261211-101500");
        assert_eq!(iso(1_796_984_100), "2026-12-11T10:15:00Z");
    }

    #[test]
    fn a_copy_lives_under_the_home_or_under_its_drive() {
        let home = Path::new(r"C:\Users\new");
        assert_eq!(
            copy_rel(home, Path::new(r"C:\Users\new\.claude\settings.json")),
            "files/home/.claude/settings.json"
        );
        // case-blind, as the folders are
        assert_eq!(
            copy_rel(home, Path::new(r"c:\users\NEW\AppData\x.json")),
            "files/home/AppData/x.json"
        );
        assert_eq!(
            copy_rel(home, Path::new(r"D:\cfg\x.json")),
            "files/abs/D/cfg/x.json"
        );
        // a folder that merely starts with the home's name is not under it
        assert_eq!(
            copy_rel(home, Path::new(r"C:\Users\new2\x.json")),
            "files/abs/C/Users/new2/x.json"
        );
    }

    #[test]
    fn a_copy_name_that_leaves_the_folder_is_refused() {
        assert!(safe_copy("files/home/x.json").is_some());
        for bad in [
            "",
            "../x",
            "files/../../x",
            "/x",
            r"C:\x",
            "files/C:/x",
            r"\x",
        ] {
            assert!(safe_copy(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn only_import_folders_are_ours() {
        assert!(is_import_name("import-20261211-101500"));
        for bad in [
            "import-20261211-10150",
            "import-2026121110150a",
            "import-20261211x101500",
            "undo-20261211-101500",
            "import-..",
            "import-20261211-101500-2",
        ] {
            assert!(!is_import_name(bad), "{bad}");
        }
    }

    /// A backup of one import over a sandbox: `new.txt` was new,
    /// `old.txt` replaced a file that held "was", `m.txt` merged.
    fn made_import(name: &str) -> (Env, Stamp, PathBuf) {
        let d = scratch("backups", name);
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        let env = Env::under(&home, &d.join("root"));
        let st = stamp("2026-12-11T10:15:00Z", 1_796_984_100);
        fs::write(home.join("old.txt"), "was").unwrap();
        fs::write(home.join("m.txt"), "mine").unwrap();
        let mut b = Backup::begin(&env, &st, "E:\\x.zip").unwrap();
        for (file, was, text) in [
            ("new.txt", Was::New, "theirs"),
            ("old.txt", Was::Replace, "theirs"),
            ("m.txt", Was::Merge, "mine\nand theirs"),
        ] {
            let t = home.join(file);
            let copy = (was != Was::New).then(|| b.keep(&t).unwrap());
            fs::write(&t, text).unwrap();
            b.record(&t, was, copy);
        }
        b.write().unwrap();
        (env, st, home)
    }

    #[test]
    fn undo_puts_back_replaced_and_merged_and_moves_new_aside() {
        let (env, _, home) = made_import("undo-basic");
        let st = stamp("2026-12-12T08:00:00Z", 1_797_062_400);
        let mut c = Collect::default();
        undo(&env, &Table(vec![]), &st, None, Mode::Plan, &mut c);
        let plan = c.outcome().unwrap().clone();
        assert_eq!(plan["outcome"], "plan");
        let actions: Vec<_> = plan["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["action"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(actions, ["move aside", "put back", "put back"]);
        // the plan wrote nothing
        assert_eq!(fs::read_to_string(home.join("old.txt")).unwrap(), "theirs");

        let id = plan["planId"].as_str().unwrap().to_string();
        let mut c = Collect::default();
        undo(&env, &Table(vec![]), &st, None, Mode::Run(&id), &mut c);
        let o = c.outcome().unwrap();
        assert_eq!(o["outcome"], "undone", "{o}");
        assert_eq!(fs::read_to_string(home.join("old.txt")).unwrap(), "was");
        assert_eq!(fs::read_to_string(home.join("m.txt")).unwrap(), "mine");
        assert!(!home.join("new.txt").exists());
        // never deleted: the new file is in the undo's folder
        let aside = env.backups_dir().join("undo-20261212-080000");
        assert_eq!(
            fs::read_to_string(aside.join("files/home/new.txt")).unwrap(),
            "theirs"
        );
        assert_eq!(o["changedSince"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn undo_keeps_a_file_changed_since_in_its_own_folder() {
        let (env, _, home) = made_import("undo-changed");
        // the user edited the replaced file after the import
        fs::write(home.join("old.txt"), "edited after the import").unwrap();
        let st = stamp("2026-12-12T08:00:00Z", 1_797_062_400);
        let mut c = Collect::default();
        undo(&env, &Table(vec![]), &st, None, Mode::Plan, &mut c);
        let plan = c.outcome().unwrap().clone();
        let row = &plan["files"][1];
        assert_eq!(row["changedSince"], true, "{plan}");
        let id = plan["planId"].as_str().unwrap().to_string();
        let mut c = Collect::default();
        undo(&env, &Table(vec![]), &st, None, Mode::Run(&id), &mut c);
        let o = c.outcome().unwrap();
        assert_eq!(o["outcome"], "undone", "{o}");
        assert_eq!(o["changedSince"].as_array().unwrap().len(), 1);
        assert_eq!(fs::read_to_string(home.join("old.txt")).unwrap(), "was");
        let aside = env.backups_dir().join("undo-20261212-080000");
        assert_eq!(
            fs::read_to_string(aside.join("files/home/old.txt")).unwrap(),
            "edited after the import"
        );
    }

    #[test]
    fn undo_twice_is_refused() {
        let (env, _, _) = made_import("undo-twice");
        let st = stamp("2026-12-12T08:00:00Z", 1_797_062_400);
        let mut c = Collect::default();
        undo(&env, &Table(vec![]), &st, None, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut c = Collect::default();
        undo(&env, &Table(vec![]), &st, None, Mode::Run(&id), &mut c);
        assert_eq!(c.outcome().unwrap()["outcome"], "undone");
        // by default it finds no import left; by name it says why
        let mut c = Collect::default();
        undo(&env, &Table(vec![]), &st, None, Mode::Plan, &mut c);
        assert_eq!(c.outcome().unwrap()["outcome"], "refused");
        let mut c = Collect::default();
        undo(
            &env,
            &Table(vec![]),
            &st,
            Some("import-20261211-101500"),
            Mode::Plan,
            &mut c,
        );
        let o = c.outcome().unwrap();
        assert_eq!(o["outcome"], "refused");
        assert!(o["error"].as_str().unwrap().contains("already undone"));
    }

    #[test]
    fn undo_refuses_a_name_that_is_not_an_import_and_a_backup_that_leaves_its_folder() {
        let (env, _, _) = made_import("undo-bad");
        let st = stamp("2026-12-12T08:00:00Z", 1_797_062_400);
        let mut c = Collect::default();
        undo(
            &env,
            &Table(vec![]),
            &st,
            Some("..\\..\\x"),
            Mode::Plan,
            &mut c,
        );
        assert_eq!(c.outcome().unwrap()["outcome"], "refused");

        // a hand-edited backup.json naming a copy outside its folder
        let dir = env.backups_dir().join("import-20261211-101500");
        let text = fs::read_to_string(dir.join("backup.json")).unwrap();
        let text = text.replace("files/home/old.txt", "../../../escape.txt");
        fs::write(dir.join("backup.json"), text).unwrap();
        let mut c = Collect::default();
        undo(&env, &Table(vec![]), &st, None, Mode::Plan, &mut c);
        let o = c.outcome().unwrap();
        assert_eq!(o["outcome"], "refused", "{o}");
    }

    #[test]
    fn old_registry_values_are_recorded_in_backup_json_and_the_rest_beside_them() {
        let d = scratch("backups", "registry-rows");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let st = stamp("2026-12-11T10:15:00Z", 1_796_984_100);
        let mut b = Backup::begin(&env, &st, "E:\\x.zip").unwrap();
        // nothing recorded: the shape stays as it was, no `others`
        let doc: Value =
            serde_json::from_slice(&fs::read(b.dir.join("backup.json")).unwrap()).unwrap();
        assert_eq!(doc["registry"], json!([]));
        assert!(doc.get("others").is_none());

        let reg = json!({"key": "HKCU\\Software\\X", "name": "Enabled",
                         "before": {"type": "dword", "data": 1}});
        let absent = json!({"key": "HKLM\\SOFTWARE\\Y", "name": "V", "before": null});
        let svc = json!({"service": "DiagTrack", "before": "enabled, running"});
        b.record_before(&[reg.clone(), svc.clone(), absent.clone()]);
        b.write().unwrap();
        let doc: Value =
            serde_json::from_slice(&fs::read(b.dir.join("backup.json")).unwrap()).unwrap();
        assert_eq!(doc["registry"], json!([reg, absent]));
        assert_eq!(doc["others"], json!([svc]));
        // a later write of the file keeps them
        b.write().unwrap();
        let again: Value =
            serde_json::from_slice(&fs::read(b.dir.join("backup.json")).unwrap()).unwrap();
        assert_eq!(again, doc);
    }

    #[test]
    fn a_second_import_in_the_same_second_does_not_overwrite_the_first() {
        let (env, st, _) = made_import("same-second");
        assert!(Backup::begin(&env, &st, "again").is_err());
    }
}
