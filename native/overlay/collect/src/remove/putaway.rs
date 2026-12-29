//! What chatarchive does to a Codex thread, and what chatrestore brings back
//! of either AI's. A Claude chat's way in is [super::shell::archive_claude];
//! history entries stay while a chat is archived, so a restore has none to
//! put back.

use super::chatact::Jobs;
use super::shell::{Done, kept, thread_of};
use super::store::there;
use super::take::{self, Chat, Taken};
use super::{Cx, Gate, RemoveEnv, RemoveSeams, archive, job_paths, leftovers};
use chatq_core::json::{get, ieq};
use chatq_core::sidebarrun::{Kind, Record};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A turn with no record for this long is one whose codex was killed.
const TURN_STALE: Duration = Duration::from_secs(12 * 3600);

/// Why a rollout reads as at work.
fn codex_busy(path: &Path, now: SystemTime) -> Option<&'static str> {
    let wrote = std::fs::metadata(path).ok()?.modified().ok()?;
    let tail = chatq_core::sidebarrun::read_from(path, None, 1 << 20)
        .ok()?
        .1;
    let records: Vec<Record> = tail
        .iter()
        .filter_map(|l| chatq_core::sidebarrun::record(l))
        .collect();
    let age = |t: SystemTime| now.duration_since(t).unwrap_or_default();
    // the records' own times where they have one, any record's: a file only
    // touched is not at work
    let last = tail.iter().rev().find_map(|l| stamp_of(l)).unwrap_or(wrote);
    if age(last.min(wrote)) < Duration::from_secs(60) {
        return Some("Codex is writing to it - archive it once the turn ends");
    }
    if age(wrote) > TURN_STALE {
        return None;
    }
    // Codex runs one turn at a time in a thread: only the last start can be
    // open
    let open = records
        .iter()
        .rev()
        .find(|r| matches!(r.kind, Kind::Start | Kind::Done | Kind::Abort))
        .is_some_and(|r| matches!(r.kind, Kind::Start));
    // a killed codex writes no end: none holds its rollout open to write
    (open && held_open(path)).then_some(
        "a Codex turn started in it has not ended - wait for it, or stop it in the panel, then archive",
    )
}

/// A rollout record's own `timestamp`.
fn stamp_of(line: &str) -> Option<SystemTime> {
    let v: Value = serde_json::from_str(line.trim_start_matches('\u{feff}')).ok()?;
    let at = v.get("timestamp")?.as_str()?;
    Some(chrono::DateTime::parse_from_rfc3339(at).ok()?.into())
}

fn held_open(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ: fails while a writer has it
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(path)
            .is_err()
    }
    // no share mode binds elsewhere
    #[cfg(not(windows))]
    {
        let _ = path;
        true
    }
}

/// `codex archive|unarchive <id>` in the home the rollout is under. What it
/// prints is not passed on: it can hold a path or a name.
fn codex_run(exe: &Path, home: &Path, verb: &str, id: &str) -> Result<(), String> {
    let mut cmd = std::process::Command::new(exe);
    cmd.args([verb, id]).env("CODEX_HOME", home);
    match take::run_quiet(cmd, take::CODEX_WAIT) {
        Some((0, _)) => Ok(()),
        Some((code, _)) => Err(format!("codex {verb} failed (exit {code})")),
        None => Err(format!(
            "codex {verb} failed: it did not start or did not end"
        )),
    }
}

/// The home a rollout lives under: the folder holding its sessions/ or
/// archived_sessions/.
fn codex_home_of(path: &Path) -> Option<&Path> {
    path.ancestors()
        .find(|a| {
            a.file_name()
                .is_some_and(|n| n == "sessions" || n == "archived_sessions")
        })?
        .parent()
}

/// chatarchive's Codex thread: `codex archive`, and the manifest chatrestore
/// lists it from (Codex has no command that does).
pub fn archive_codex(
    env: &RemoveEnv,
    seams: &RemoveSeams,
    exe: Option<&Path>,
    chat: &Chat,
    group: &str,
    drop_queued: bool,
) -> Done {
    let t = format!("\"{}\"", chat.title);
    if let Some(why) = codex_busy(chat.path, SystemTime::from((seams.now)())) {
        return kept(format!("{t}: {why}."));
    }
    let Some(exe) = exe else {
        return kept(format!(
            "{t} is kept: no codex CLI found - only codex archive can archive a Codex thread."
        ));
    };
    let Some(paths) = job_paths(env) else {
        return kept(format!("{t} is kept - the queue cannot be read."));
    };
    let jobs = Jobs::new(env, seams, paths, chat.id, true)
        .of_thread(thread_of(chat))
        .dropping(drop_queued);
    if let Some(say) = jobs.refuse(chat.path, chat.id, &t) {
        return kept(say);
    }
    // the jobs set aside are given back as `jobs` is dropped
    let failed = kept;
    let home = codex_home_of(chat.path).unwrap_or(&env.env.codex_home);
    let dir = env.archive_dir.join("codex").join(chat.id);
    // the manifest before the move: a kill between the two leaves a record
    // of a thread that is still where it was
    let manifest = serde_json::json!({
        "v": 1, "provider": "codex", "id": chat.id, "title": chat.title, "group": group,
        "home": home.to_string_lossy(), "archivedAt": chatq_core::time::stamp_utc((seams.now)()),
        "items": [{ "from": chat.path.to_string_lossy() }],
    });
    if !leftovers::id_shaped(chat.id)
        || std::fs::create_dir_all(&dir).is_err()
        || chatq_core::fsx::save_text(&dir.join("manifest.json"), &manifest.to_string()).is_err()
    {
        return failed(format!("{t} is kept - the archive could not be written."));
    }
    if let Err(why) = codex_run(exe, home, "archive", chat.id) {
        drop_manifest(&dir);
        return failed(format!("{t} is kept: {why}."));
    }
    jobs.commit();
    super::store::drop_index_row(&env.index_path, chat.path);
    Done {
        taken: Taken {
            gone: true,
            ..Taken::default()
        },
        ..Done::default()
    }
}

/// An archive's own record, and the folders it leaves empty.
fn drop_manifest(dir: &Path) {
    let _ = std::fs::remove_file(dir.join("manifest.json"));
    remove_empty(dir);
}

fn remove_empty(dir: &Path) {
    if let Ok(list) = std::fs::read_dir(dir) {
        for e in list.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                remove_empty(&e.path());
            }
        }
    }
    // only ever an empty one
    let _ = std::fs::remove_dir(dir);
}

// ---------------------------------------------------------------- restore

/// One chat chatarchive put away.
#[derive(Debug)]
pub struct Archived {
    pub provider: String,
    pub id: String,
    pub title: String,
    pub when: String,
    /// its manifest's folder; None for a rollout Codex archived itself
    pub dir: Option<PathBuf>,
    /// a Codex thread's home
    pub home: PathBuf,
    pub items: Vec<Value>,
}

fn manifests(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(list) = std::fs::read_dir(dir) else {
        return;
    };
    for e in list.flatten() {
        let kind = e.file_type();
        if kind.as_ref().is_ok_and(|t| t.is_dir()) && depth < 3 {
            manifests(&e.path(), depth + 1, out);
        } else if e.file_name() == "manifest.json" && kind.is_ok_and(|t| t.is_file()) {
            out.push(e.path());
        }
    }
}

/// The archived chats: the manifests, and the rollouts in
/// Codex's archived_sessions that have none, newest first. `names` gives a
/// thread's name.
pub fn archived(env: &RemoveEnv, names: &dyn Fn(&str) -> Option<String>) -> Vec<Archived> {
    let text = |v: &Value, k: &str| {
        get(Some(v), k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let mut files = Vec::new();
    manifests(&env.archive_dir, 0, &mut files);
    let mut out: Vec<Archived> = Vec::new();
    for f in files {
        let Some(m) = chatq_core::fsx::read_json(&f, env.env.fl) else {
            continue;
        };
        let id = text(&m, "id");
        if !leftovers::id_shaped(&id) {
            continue;
        }
        let home = text(&m, "home");
        out.push(Archived {
            provider: text(&m, "provider"),
            id,
            title: text(&m, "title"),
            when: text(&m, "archivedAt"),
            dir: f.parent().map(Path::to_path_buf),
            home: if home.is_empty() {
                env.env.codex_home.clone()
            } else {
                PathBuf::from(home)
            },
            items: crate::tabs::items(get(Some(&m), "items"))
                .into_iter()
                .cloned()
                .collect(),
        });
    }
    let mut stack = vec![env.env.codex_home.join("archived_sessions")];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in list.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let Some((id, _)) = take::rollout_name(&p) else {
                continue;
            };
            if out.iter().any(|a| ieq(&a.id, &id)) {
                continue;
            }
            let when = e
                .metadata()
                .and_then(|m| m.modified())
                .map(|t| chatq_core::time::stamp_utc(t.into()))
                .unwrap_or_default();
            out.push(Archived {
                provider: "codex".into(),
                title: names(&id).unwrap_or_else(|| id.clone()),
                id,
                when,
                dir: None,
                home: env.env.codex_home.clone(),
                items: Vec::new(),
            });
        }
    }
    out.sort_by(|a, b| b.when.cmp(&a.when));
    out
}

/// What a restore came to: Err why the chat stays in the archive, Ok what
/// to add about files that stayed there.
pub fn restore(
    env: &RemoveEnv,
    seams: &RemoveSeams,
    exe: Option<&Path>,
    row: &Archived,
) -> Result<Option<String>, String> {
    if ieq(&row.provider, "codex") {
        let Some(exe) = exe else {
            return Err("no codex CLI found - codex unarchive is the only way back".into());
        };
        codex_run(exe, &row.home, "unarchive", &row.id)?;
        if let Some(d) = &row.dir {
            drop_manifest(d);
        }
        return Ok(None);
    }
    let none = || "this archive has no transcript in it".to_string();
    let dir = row.dir.as_deref().ok_or_else(none)?;
    let from = |it: &Value| {
        get(Some(it), "from")
            .and_then(Value::as_str)
            .map(PathBuf::from)
    };
    // `files\<leaf>`, and nothing that leads out of the archive's folder
    let stored = |it: &Value| {
        let s = get(Some(it), "stored").and_then(Value::as_str)?;
        let leaf = s
            .strip_prefix("files\\")
            .or_else(|| s.strip_prefix("files/"))?;
        (!leaf.contains(['\\', '/']) && leaf != ".." && !leaf.is_empty())
            .then(|| dir.join("files").join(leaf))
    };
    let main = row
        .items
        .iter()
        .find(|it| get(Some(it), "transcript").and_then(Value::as_bool) == Some(true))
        .ok_or_else(none)?;
    let (to, src) = from(main).zip(stored(main)).ok_or_else(none)?;
    // only ever back under the Claude home
    let home = env.env.claude_home.clone();
    let outside = row
        .items
        .iter()
        .filter_map(from)
        .any(|p| !super::guard::inside(&p, &home));
    if outside {
        return Err(format!(
            "\"{}\" was archived from another Claude folder than this one - kept in the archive.",
            row.title
        ));
    }
    let cx = Cx {
        env,
        seams,
        procs: None,
    };
    if there(&src) && there(&to) && !archive::held(&src, &to) {
        // the window's stub, written back after the archive, may go; a chat
        // written since may not
        let len =
            std::fs::metadata(&to).map_or(i64::MAX, |m| i64::try_from(m.len()).unwrap_or(i64::MAX));
        if crate::index::claude_is_stub(&to, len, env.env.fl) && (cx.seams.takes)(&to) {
            let _ = (cx.seams.bin)(&to, &[&home]);
        }
        if there(&to) {
            return Err(format!(
                "a chat with messages is at {} now - move it away first. Kept in the archive.",
                to.display()
            ));
        }
    }
    // the tombstone before anything moves, or a ghost watch takes the file back
    crate::index::forget_tomb(env.tomb_path.parent().unwrap_or(Path::new(".")), &to);
    let mut left = 0;
    for it in &row.items {
        let Some((to, src)) = from(it).zip(stored(it)) else {
            continue;
        };
        if !there(&src) {
            continue;
        }
        // one recreated since wins, and the archive keeps its own
        if !archive::restore_item(&src, &to) {
            if from(main).as_ref() == Some(&to) {
                return Err(format!(
                    "could not move {} back to {}",
                    src.display(),
                    to.display()
                ));
            }
            left += 1;
        }
    }
    if left == 0 {
        drop_manifest(dir);
        return Ok(None);
    }
    Ok(Some(format!(
        "{left} file(s) not put back, a newer one being there or the move failing - kept in {}",
        dir.display()
    )))
}

#[cfg(test)]
mod tests;
