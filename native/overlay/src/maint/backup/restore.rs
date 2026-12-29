// Restore (docs/maintenance-spec.md 6.5, step 3.2): chats from the history
// mirror put back where Claude Code and Codex keep them. `backup restore
// <id>... | --all [--map OLD=NEW]...` plans first (nothing is written) and
// writes only with the plan's id, as the other operations that write outside
// `data/setup/` do. It is in-process, the window's: no verb of the command
// line (spec 4.4).
//
// Everything read out of the mirror's `backup.json` is a name a person may
// have edited, and the folder may be synced: it is checked before any
// target is built (6.5). A Claude row's key and id must be plain names, its
// source in the mirror is built from them and `file` is never read; a Codex
// row's `file` must be `codex/<sessions|archived_sessions>/<up to three
// plain folders>/<id>.jsonl`. The target must lie under `~/.claude/projects/`
// (or Codex's two folders) and no file or folder below that on its way may be
// a junction or a link.
//
// A live transcript that is longer or as long is never written over; a shorter
// one is first moved into `data/backups/restore-<stamp>/`. A leftover file
// already there stays. The chat's tombstone is cleared before its file goes
// back ([index::forget_tomb]), then the chat index is brought up to date.

use std::fs::{self, File};
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use chatq_core::fsx;
use chatq_core::setupchoices;
use chatq_core::time::Flavour;
use chatq_overlay_collect::index::{self, Homes};
use serde_json::{Value, json};

use super::mirror::{self, Chat, Manifest};
use super::pass::{REPARSE, walk};
use crate::maint::env::Env;
use crate::maint::out::{self, Sink};
use crate::maint::run::{Cmd, Runner};
use crate::maint::setup::backups::{State, copy_rel, move_file, stamp_name};
use crate::maint::setup::export::{Mode, Stamp};
use crate::maint::setup::{keys, merge, plan};

/// Why a row whose name does not pass is left out (spec 6.5).
const BAD_NAME: &str = "not restored: a bad name in backup.json";

/// What a transcript of Claude's that is as long or longer says.
const NEWER: &str = "Claude's copy is newer";

/// What the plan says of a Codex row.
const UNVERIFIED: &str = "unverified: Codex may not list it";

/// How many folders a Codex session file lies in below `sessions`.
const CODEX_DEPTH: usize = 3;

/// `backup restore`'s options (spec 4.3): the chat ids, or every chat; the
/// maps of 5.2.4.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub ids: Vec<String>,
    pub all: bool,
    pub maps: Vec<(String, String)>,
}

// ---- names from backup.json ------------------------------------------------

/// `^[A-Za-z0-9._-]+$`, neither `.` nor `..`; also no name that ends in a
/// dot, which Windows trims off a path (`...` would be no name at all).
pub fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `^[A-Za-z0-9-]+$`: what Claude's project key is made of.
pub fn plain_key(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A Codex row's `file` taken apart: its folder (`sessions` or
/// `archived_sessions`) and the folders below it. None for any other shape.
fn codex_parts<'a>(file: &'a str, id: &str) -> Option<(&'static str, Vec<&'a str>)> {
    let seg: Vec<&str> = file.split('/').collect();
    let [first, sub, mid @ .., name] = seg.as_slice() else {
        return None;
    };
    let sub = match *sub {
        "sessions" => "sessions",
        "archived_sessions" => "archived_sessions",
        _ => return None,
    };
    (*first == "codex"
        && mid.len() <= CODEX_DEPTH
        && mid.iter().all(|m| plain_name(m))
        && plain_name(id)
        && *name == format!("{id}.jsonl"))
    .then_some((sub, mid.to_vec()))
}

/// The thread id a Codex session file's name ends in, which `codex
/// unarchive` takes: `rollout-<time>-<uuid>`.
fn thread_id(id: &str) -> Option<String> {
    let t = id.get(id.len().checked_sub(36)?..)?;
    (t.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')).then(|| t.to_string())
}

/// Whether `target` lies under `base` and no file or folder on its way
/// below `base` is a junction or a link. `base` itself is the user's own
/// (they may have moved `projects` to another drive on purpose).
fn way_is_clear(base: &Path, target: &Path) -> Result<(), String> {
    let outside = || format!("{} is not under {}", target.display(), base.display());
    let rel = target.strip_prefix(base).map_err(|_| outside())?;
    let mut at = base.to_path_buf();
    for c in rel.components() {
        let Component::Normal(n) = c else {
            return Err(outside());
        };
        at.push(n);
        if fs::symlink_metadata(&at).is_ok_and(|m| m.file_attributes() & REPARSE != 0) {
            return Err(format!("{} is a link or a junction", at.display()));
        }
    }
    Ok(())
}

// ---- the plan ---------------------------------------------------------------

/// One chat of the plan: what it is, where it goes and whether it can.
struct Item {
    provider: String,
    id: String,
    title: Option<String>,
    /// the key restored into (Claude)
    key: Option<String>,
    /// `--map` or `home`
    by: Option<&'static str>,
    /// the mirror's copy
    src: Option<PathBuf>,
    target: Option<PathBuf>,
    /// the mirror's leftover folder, and where it goes
    left: Option<(PathBuf, PathBuf)>,
    /// `restore`, `replace` (a shorter live one is moved aside) or `refused`
    action: &'static str,
    why: Option<String>,
    note: Option<&'static str>,
    bytes: u64,
    files: usize,
    /// a Codex file for `archived_sessions`, which `codex unarchive` brings out
    archived: bool,
    /// the folder the target's way is checked from
    base: Option<PathBuf>,
}

impl Item {
    fn new(provider: &str, id: &str, title: Option<String>) -> Item {
        Item {
            provider: provider.to_string(),
            id: id.to_string(),
            title,
            key: None,
            by: None,
            src: None,
            target: None,
            left: None,
            action: "refused",
            why: None,
            note: None,
            bytes: 0,
            files: 0,
            archived: false,
            base: None,
        }
    }

    fn refuse(mut self, why: &str) -> Item {
        self.action = "refused";
        self.why = Some(why.to_string());
        self
    }

    fn ok(&self) -> bool {
        self.action != "refused"
    }

    fn row(&self) -> Value {
        json!({
            "provider": self.provider,
            "id": self.id,
            "key": self.key,
            "title": self.title,
            "by": self.by,
            "target": self.target.as_ref().map(|t| t.to_string_lossy().into_owned()),
            "action": self.action,
            "why": self.why,
            "note": self.note,
            "bytes": self.bytes,
            "files": self.files,
            "live": self.target.as_deref().and_then(State::of).map(|s| s.json()),
        })
    }
}

/// A regular file that is no link.
fn plain_file(p: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(p)
        .ok()
        .filter(|m| m.is_file() && m.file_attributes() & REPARSE == 0)
}

/// Whether `p` is a link or a junction (one that is not there is not).
fn is_link(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & REPARSE != 0)
}

/// The files of a chat's leftover folder in the mirror; a `.part` left by a
/// pass that crashed is no leftover.
fn leftover_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    walk(dir, "", &mut files);
    files.retain(|(rel, _)| !rel.to_ascii_lowercase().ends_with(".part"));
    files
}

/// The project key `chat` moves to when the backup's home is not this one
/// and the chat's folder has a place under this home that exists (as Import
/// does, spec 5.2.4's added rule).
fn home_key(env: &Env, m: &Manifest, c: &Chat, key: &str) -> Option<String> {
    let home = env.home.to_string_lossy();
    if m.home.is_empty() || merge::same_home(&m.home, &home) {
        return None;
    }
    let rest = plan::under_old_home(c.cwd.as_deref()?, &m.home)?;
    let here = format!("{}{rest}", home.trim_end_matches(['\\', '/']));
    if !Path::new(&here).is_dir() {
        return None;
    }
    let nk = keys::project_key(&here);
    (nk != key).then_some(nk)
}

fn claude_item(env: &Env, dir: &Path, m: &Manifest, c: &Chat, maps: &[(String, String)]) -> Item {
    let it = Item::new("claude", &c.id, c.title.clone());
    let Some(key) = c.key.as_deref().filter(|k| plain_key(k)) else {
        return it.refuse(BAD_NAME);
    };
    if !plain_name(&c.id) {
        return it.refuse(BAD_NAME);
    }
    let mut it = it;
    // the source is built from the checked names, never from `file`
    let from = dir.join("claude").join("projects").join(key);
    // a hand-edited or synced mirror may hold a junction on the way
    if [
        dir.join("claude"),
        dir.join("claude").join("projects"),
        from.clone(),
    ]
    .iter()
    .any(|p| is_link(p))
    {
        return it.refuse("a folder of the backup is a link or a junction");
    }
    let src = from.join(format!("{}.jsonl", c.id));
    let Some(sm) = plain_file(&src) else {
        return it.refuse("the backup holds no copy of it");
    };
    let mapped = keys::map_key(key, maps);
    let (new_key, by) = if mapped != key {
        (mapped, Some("--map"))
    } else if let Some(nk) = home_key(env, m, c, key) {
        (nk, Some("home"))
    } else {
        (key.to_string(), None)
    };
    if !plain_key(&new_key) {
        return it.refuse("the --map leaves no folder name");
    }
    let base = env.claude.join("projects");
    let target = base.join(&new_key).join(format!("{}.jsonl", c.id));
    it.key = Some(new_key.clone());
    it.by = by;
    it.bytes = sm.len();
    it.src = Some(src);
    it.target = Some(target.clone());
    it.base = Some(base.clone());
    if let Err(e) = way_is_clear(&base, &target) {
        return it.refuse(&e);
    }
    match fs::symlink_metadata(&target) {
        Err(_) => it.action = "restore",
        Ok(m) if m.is_file() => {
            if m.len() >= sm.len() {
                return it.refuse(NEWER);
            }
            it.action = "replace";
        }
        Ok(_) => return it.refuse("a folder is in the way"),
    }
    let left = from.join(&c.id);
    if fs::symlink_metadata(&left).is_ok_and(|m| m.is_dir() && m.file_attributes() & REPARSE == 0) {
        let files = leftover_files(&left);
        it.files = files.len();
        it.left = Some((left, base.join(&new_key).join(&c.id)));
    }
    it
}

fn codex_item(env: &Env, dir: &Path, c: &Chat) -> Item {
    let it = Item::new("codex", &c.id, c.title.clone());
    let Some((sub, mid)) = codex_parts(&c.file, &c.id) else {
        return it.refuse(BAD_NAME);
    };
    let mut it = it;
    let src = dir.join(&c.file);
    let Some(sm) = plain_file(&src) else {
        return it.refuse("the backup holds no copy of it");
    };
    let base = env.codex.join(sub);
    let mut target = base.clone();
    target.extend(&mid);
    target.push(format!("{}.jsonl", c.id));
    it.bytes = sm.len();
    it.src = Some(src);
    it.target = Some(target.clone());
    it.base = Some(base.clone());
    it.archived = sub == "archived_sessions";
    it.note = Some(UNVERIFIED);
    if let Err(e) = way_is_clear(&base, &target) {
        return it.refuse(&e);
    }
    // never over a file there
    if fs::symlink_metadata(&target).is_ok() {
        return it.refuse("Codex already has a file there");
    }
    it.action = "restore";
    it
}

/// What the History page says of a chat in the backup (spec 3.4.2): whether
/// Claude Code (or Codex) has it now and how the two compare. The target is
/// the one a restore with no `--map` would make (the home rule included); only
/// that file's metadata is read, no folder is walked, so a long list costs a
/// stat each.
pub fn standing(env: &Env, m: &Manifest, c: &Chat) -> &'static str {
    let live = |target: &Path, copy: u64, own: &'static str| match fs::symlink_metadata(target) {
        Err(_) => ONLY_BACKUP,
        Ok(t) if t.is_file() && t.len() >= copy => own,
        Ok(t) if t.is_file() => SHORTER,
        Ok(_) => NOT_RESTORABLE,
    };
    match c.provider.as_str() {
        "claude" => {
            let Some(key) = c.key.as_deref().filter(|k| plain_key(k)) else {
                return NOT_RESTORABLE;
            };
            if !plain_name(&c.id) {
                return NOT_RESTORABLE;
            }
            let key = home_key(env, m, c, key).unwrap_or_else(|| key.to_string());
            let target = env
                .claude
                .join("projects")
                .join(key)
                .join(format!("{}.jsonl", c.id));
            live(&target, c.bytes, IN_CLAUDE)
        }
        "codex" => {
            let Some((sub, mid)) = codex_parts(&c.file, &c.id) else {
                return NOT_RESTORABLE;
            };
            let mut target = env.codex.join(sub);
            target.extend(&mid);
            target.push(format!("{}.jsonl", c.id));
            // Codex's file is never written over, so one there is as good as long
            match fs::symlink_metadata(&target) {
                Err(_) => ONLY_BACKUP,
                Ok(_) => IN_CODEX,
            }
        }
        _ => NOT_RESTORABLE,
    }
}

/// The page's words for [standing] (spec 3.4.2).
pub const IN_CLAUDE: &str = "in Claude";
pub const IN_CODEX: &str = "in Codex";
pub const ONLY_BACKUP: &str = "only in the backup";
pub const SHORTER: &str = "shorter in Claude";
pub const NOT_RESTORABLE: &str = "not restorable: a bad name in backup.json";

/// The items for what was asked: each manifest row picked, in the
/// manifest's order, and an id the backup does not know as a refused one.
fn items(env: &Env, dir: &Path, m: &Manifest, opts: &Options) -> Vec<Item> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut take = |c: &Chat, out: &mut Vec<Item>| {
        let row = (
            c.provider.clone(),
            c.id.clone(),
            c.key.clone(),
            c.file.clone(),
        );
        if !seen.insert(row) {
            return;
        }
        out.push(match c.provider.as_str() {
            "claude" => claude_item(env, dir, m, c, &opts.maps),
            "codex" => codex_item(env, dir, c),
            _ => Item::new(&c.provider, &c.id, c.title.clone()).refuse(BAD_NAME),
        });
    };
    if opts.all {
        for c in &m.chats {
            take(c, &mut out);
        }
    } else {
        for id in &opts.ids {
            let mut found = false;
            for c in m.chats.iter().filter(|c| c.id == *id) {
                found = true;
                take(c, &mut out);
            }
            if !found {
                out.push(Item::new("", id, None).refuse("not in the backup"));
            }
        }
    }
    out
}

fn plan_id(dir: &Path, opts: &Options, rows: &[Value]) -> String {
    let canonical = json!({"dir": dir.to_string_lossy(), "maps": opts.maps, "rows": rows});
    let mut id = fsx::sha256_hex(canonical.to_string().as_bytes());
    id.truncate(16);
    id
}

// ---- the write --------------------------------------------------------------

/// `src` copied to `dest` by way of `<dest>.part`, given `mtime`; never over
/// a file there. The bytes written.
fn put_new(src: &Path, dest: &Path, mtime: SystemTime) -> io::Result<u64> {
    if let Some(d) = dest.parent() {
        fs::create_dir_all(d)?;
    }
    let part = mirror::part_of(dest);
    let r = (|| {
        let mut from = mirror::open_shared(src)?;
        let mut to = File::create(&part)?;
        let n = io::copy(&mut from, &mut to)?;
        to.set_modified(mtime)?;
        drop(to);
        if fs::symlink_metadata(dest).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "a file appeared there meanwhile",
            ));
        }
        fs::rename(&part, dest)?;
        Ok(n)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&part);
    }
    r
}

fn modified_of(p: &Path) -> io::Result<SystemTime> {
    fs::metadata(p)?.modified()
}

/// What a run gathers beside the chats it restored.
#[derive(Default)]
struct Acc {
    /// the live transcripts moved aside
    moved: Vec<String>,
    /// lines for the user: what is left to do by hand
    todo: Vec<String>,
    failed: Vec<Value>,
}

/// The chat's leftover files put back where absent; a failure is listed, and
/// the chat still counts as restored.
fn put_leftovers(it: &Item, from: &Path, to: &Path, acc: &mut Acc) {
    let Some(base) = it.base.as_ref() else {
        return;
    };
    for (rel, src) in leftover_files(from) {
        let rel = rel.trim_start_matches('/');
        let dest = to.join(rel);
        // a leftover recreated since wins
        if fs::symlink_metadata(&dest).is_ok() {
            continue;
        }
        let why = match way_is_clear(base, &dest) {
            Err(e) => Some(e),
            Ok(()) => modified_of(&src)
                .and_then(|t| put_new(&src, &dest, t))
                .err()
                .map(|e| e.to_string()),
        };
        if let Some(why) = why {
            acc.failed
                .push(json!({"id": it.id, "path": rel, "why": why}));
        }
    }
}

/// `codex unarchive <thread>` for a file put back into `archived_sessions`,
/// as Restore-ChatArchive runs it, in this Codex home. A failure is a line
/// for the user: the file is back where it was.
fn unarchive(env: &Env, runner: &dyn Runner, it: &Item, acc: &mut Acc) {
    let Some(thread) = thread_id(&it.id) else {
        acc.todo.push(format!(
            "{} is back in archived_sessions; its name holds no thread id, so bring it out with codex unarchive by hand",
            it.id
        ));
        return;
    };
    if runner.find("codex").is_none() {
        acc.todo.push(format!(
            "codex was not found: run `codex unarchive {thread}` to bring {} out of archived_sessions",
            it.id
        ));
        return;
    }
    let cmd = Cmd::new("codex", &["unarchive", &thread])
        .env("CODEX_HOME", &env.codex.to_string_lossy())
        .timeout(Duration::from_secs(60));
    match runner.run(&cmd) {
        Ok(r) if r.ok() => {}
        Ok(r) => acc.todo.push(format!(
            "codex unarchive {thread} did not finish (exit {}): run it by hand",
            r.code.map_or("none".to_string(), |c| c.to_string())
        )),
        Err(e) => acc
            .todo
            .push(format!("codex unarchive {thread} could not start: {e}")),
    }
}

fn restore_one(
    env: &Env,
    runner: &dyn Runner,
    aside: &Path,
    it: &Item,
    acc: &mut Acc,
) -> io::Result<()> {
    let (Some(src), Some(target)) = (&it.src, &it.target) else {
        return Err(io::Error::other("no place to restore it to"));
    };
    let mtime = modified_of(src)?;
    let mut moved_to = None;
    if it.action == "replace" {
        let slot = aside.join(copy_rel(&env.home, target));
        move_file(target, &slot)?;
        acc.moved.push(target.to_string_lossy().into_owned());
        moved_to = Some(slot);
    }
    if it.provider == "claude" {
        // before the file moves, or a ghost watch in an open shell takes it
        index::forget_tomb(&env.data(), target);
    }
    if let Err(e) = put_new(src, target, mtime) {
        // the live one back where it was
        if let Some(slot) = &moved_to
            && move_file(slot, target).is_ok()
        {
            acc.moved.pop();
        }
        return Err(e);
    }
    if let Some((from, to)) = &it.left {
        put_leftovers(it, from, to, acc);
    }
    if it.archived {
        unarchive(env, runner, it, acc);
    }
    Ok(())
}

/// `backup restore` (spec 6.5): the plan, or the restore of the plan with
/// `mode`'s id.
pub fn restore(
    env: &Env,
    runner: &dyn Runner,
    stamp: &Stamp,
    opts: &Options,
    mode: Mode,
    sink: &mut dyn Sink,
) {
    if !opts.all && opts.ids.is_empty() {
        sink.emit(out::refused("backup restore wants chat ids or all"));
        return;
    }
    let choices = setupchoices::read(&env.setup_dir().join("choices.json"));
    let dir = super::mirror_dir(env, &choices);
    if !Manifest::path(&dir).is_file() {
        sink.emit(out::refused(&format!(
            "there is no backup in {} yet",
            dir.display()
        )));
        return;
    }
    let manifest = match Manifest::read(&dir) {
        Ok(m) => m,
        Err(e) => {
            sink.emit(out::refused(&e));
            return;
        }
    };
    let list = items(env, &dir, &manifest, opts);
    let rows: Vec<Value> = list.iter().map(Item::row).collect();
    let id = plan_id(&dir, opts, &rows);
    let todo = list.iter().filter(|i| i.ok()).count();
    match mode {
        Mode::Plan => sink.emit(json!({
            "outcome": "plan",
            "op": "restore",
            "planId": id,
            "dir": dir.to_string_lossy(),
            "maps": opts.maps,
            "restorable": todo,
            "chats": rows,
        })),
        Mode::Run(given) if given != id => sink.emit(out::changed()),
        Mode::Run(_) if todo == 0 => {
            let why: Vec<String> = list
                .iter()
                .map(|i| format!("{}: {}", i.id, i.why.as_deref().unwrap_or("not restored")))
                .collect();
            let mut o = out::refused(&format!("nothing was restored ({})", why.join("; ")));
            o["notRestored"] = not_restored(&list);
            sink.emit(o);
        }
        Mode::Run(_) => run_restore(env, runner, stamp, &list, sink),
    }
}

fn not_restored(list: &[Item]) -> Value {
    Value::Array(
        list.iter()
            .filter(|i| !i.ok())
            .map(|i| json!({"provider": i.provider, "id": i.id, "why": i.why}))
            .collect(),
    )
}

fn run_restore(env: &Env, runner: &dyn Runner, stamp: &Stamp, list: &[Item], sink: &mut dyn Sink) {
    let aside = env
        .backups_dir()
        .join(format!("restore-{}", stamp_name(&stamp.made)));
    let todo: Vec<&Item> = list.iter().filter(|i| i.ok()).collect();
    let mut acc = Acc::default();
    let mut restored: Vec<Value> = Vec::new();
    for (n, it) in todo.iter().enumerate() {
        match restore_one(env, runner, &aside, it, &mut acc) {
            Ok(()) => restored.push(it.row()),
            Err(e) => acc
                .failed
                .push(json!({"id": it.id, "path": it.target.as_ref().map(|t| t.to_string_lossy().into_owned()), "why": e.to_string()})),
        }
        sink.emit(out::step("chats", n as u64 + 1, todo.len() as u64));
    }
    if !restored.is_empty() {
        // as Restore-ChatArchive runs Sync-ChatIndex: the chats are listed
        // again on the next look
        let r = index::sync(
            &env.data(),
            &Homes {
                claude: env.claude.clone(),
                codex: env.codex.clone(),
                // no chat of theirs is listed here: the tombstone step alone
                // matches paths against them. A home GEMINI_CLI_HOME or
                // COPILOT_HOME moved has its lines left for the shell's sync
                gemini: env.home.join(".gemini"),
                copilot: env.home.join(".copilot"),
                code_user: PathBuf::new(),
            },
            Flavour::Desktop,
        );
        if let Some(e) = r.save_error {
            acc.todo.push(e);
        }
    }
    let n = restored.len();
    let say = format!(
        "Restored {n} chat{}. They show in the panel after a window reload, as chatrestore's do.",
        if n == 1 { "" } else { "s" }
    );
    sink.emit(json!({
        "outcome": if acc.failed.is_empty() { "restored" } else { "partly" },
        "chats": restored,
        "notRestored": not_restored(list),
        "movedAside": acc.moved,
        "asideFolder": (!acc.moved.is_empty()).then(|| aside.to_string_lossy().into_owned()),
        "todo": acc.todo,
        "failed": acc.failed,
        "say": say,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::backup::pass;
    use crate::maint::out::Collect;
    use crate::maint::run::{Fake, Ran};
    use crate::maint::scratch;
    use mirror::{from_millis, millis, set_modified};

    const T0: i64 = 1_700_000_000_000;
    const KEY: &str = "c---Workspace-app";
    const ID: &str = "1d4d530f-0000-4000-8000-000000000001";
    const ID2: &str = "1d4d530f-0000-4000-8000-000000000002";
    const ID3: &str = "1d4d530f-0000-4000-8000-000000000003";

    fn fixture(name: &str) -> Env {
        let base = scratch("restore", name);
        Env::under(&base.join("home"), &base.join("root"))
    }

    fn stamp() -> Stamp {
        Stamp {
            made: "2026-12-15T10:00:00Z".into(),
            unix: 1_797_328_800,
            machine: "PC".into(),
        }
    }

    fn put(p: &Path, text: &str, ms: i64) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
        set_modified(p, from_millis(ms)).unwrap();
    }

    fn transcript(env: &Env, key: &str, id: &str) -> PathBuf {
        env.claude
            .join("projects")
            .join(key)
            .join(format!("{id}.jsonl"))
    }

    fn mtime(p: &Path) -> i64 {
        millis(fs::metadata(p).unwrap().modified().unwrap())
    }

    fn mirror_dir(env: &Env) -> PathBuf {
        env.backups_dir().join("history")
    }

    fn backed_up(env: &Env) {
        let o = pass::run(env, &mut Collect::default());
        assert_eq!(o["outcome"], "backedUp", "{o}");
    }

    fn ids(words: &[&str]) -> Options {
        Options {
            ids: words.iter().map(|w| w.to_string()).collect(),
            ..Options::default()
        }
    }

    fn all() -> Options {
        Options {
            all: true,
            ..Options::default()
        }
    }

    /// The plan, then the run of that plan: both answers.
    fn go(env: &Env, runner: &dyn Runner, opts: &Options) -> (Value, Value) {
        let mut c = Collect::default();
        restore(env, runner, &stamp(), opts, Mode::Plan, &mut c);
        let plan = c.outcome().expect("a plan").clone();
        let Some(id) = plan["planId"].as_str() else {
            return (plan.clone(), plan);
        };
        let mut r = Collect::default();
        restore(env, runner, &stamp(), opts, Mode::Run(id), &mut r);
        let o = r.outcome().expect("an outcome").clone();
        (plan, o)
    }

    fn nothing() -> Fake {
        Fake::new(&[])
    }

    /// `backup.json` of the mirror edited by `f`.
    fn edit_manifest(env: &Env, f: impl FnOnce(&mut Value)) {
        let p = Manifest::path(&mirror_dir(env));
        let mut v: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        f(&mut v);
        fs::write(&p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    }

    fn chat_row(provider: &str, id: &str, key: Option<&str>, file: &str) -> Value {
        json!({"provider": provider, "id": id, "key": key, "cwd": null, "title": null,
               "bytes": 3, "modified": "2026-12-11T10:00:00Z", "gone": null, "file": file})
    }

    #[test]
    fn names_from_backup_json_are_plain_or_refused() {
        for ok in [
            "a",
            "1d4d530f-0000",
            "rollout-2026-12-11T10-00-00-abc",
            "a.b_c-d",
        ] {
            assert!(plain_name(ok), "{ok}");
        }
        for bad in [
            "",
            ".",
            "..",
            "...",
            "a.",
            "a/b",
            r"a\b",
            "C:",
            "C:x",
            "a b",
            "a:b",
            "한글",
            "a\0b",
            "a*",
            "..\\..\\x",
            "../x",
        ] {
            assert!(!plain_name(bad), "{bad:?}");
        }
        assert!(plain_key("c---Workspace-app") && plain_key("C--a1"));
        for bad in ["", "a.b", "a_b", "a/b", r"a\b", "..", "C:", "a b"] {
            assert!(!plain_key(bad), "{bad:?}");
        }
        let id = "rollout-x";
        let good = format!("codex/sessions/2026/12/11/{id}.jsonl");
        assert_eq!(
            codex_parts(&good, id),
            Some(("sessions", vec!["2026", "12", "11"]))
        );
        assert_eq!(
            codex_parts("codex/archived_sessions/rollout-x.jsonl", id),
            Some(("archived_sessions", vec![]))
        );
        for bad in [
            "codex/sessions/../../x/rollout-x.jsonl",
            "codex/sessions/2026/12/11/13/rollout-x.jsonl",
            "codex/other/rollout-x.jsonl",
            "claude/sessions/rollout-x.jsonl",
            "codex/sessions/rollout-y.jsonl",
            "codex/sessions/rollout-x.json",
            "/codex/sessions/rollout-x.jsonl",
            "codex/sessions/C:/rollout-x.jsonl",
            r"codex/sessions/a\b/rollout-x.jsonl",
            "codex/sessions//rollout-x.jsonl",
            "codex/rollout-x.jsonl",
            "rollout-x.jsonl",
            "",
        ] {
            assert_eq!(codex_parts(bad, id), None, "{bad}");
        }
        // an id that is no plain name never builds a Codex target
        assert_eq!(codex_parts("codex/sessions/../x.jsonl", ".."), None);
        assert_eq!(
            thread_id("rollout-2026-12-11T10-00-00-0123abcd-0000-4000-8000-000000000001")
                .as_deref(),
            Some("0123abcd-0000-4000-8000-000000000001")
        );
        assert_eq!(thread_id("short"), None);
        assert_eq!(
            thread_id("rollout-x-0123abcd-0000-4000-8000-00000000000z"),
            None
        );
    }

    #[test]
    fn restore_one_chat_into_a_mapped_key() {
        let env = fixture("mapped");
        let old = "C--old-app";
        let t = transcript(&env, old, ID);
        put(&t, "one\ntwo\n", T0);
        let left = t.with_file_name(ID);
        put(&left.join("subagents").join("agent-1.jsonl"), "sub\n", T0);
        put(
            &left.join("tool-results").join("r.txt"),
            "from backup\n",
            T0,
        );
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        // a leftover recreated since stays, whatever the backup holds
        let new = "D--new-app";
        let mine = transcript(&env, new, ID)
            .with_file_name(ID)
            .join("tool-results")
            .join("r.txt");
        put(&mine, "mine\n", T0 + 5000);

        let opts = Options {
            maps: vec![(r"C:\old".to_string(), r"D:\new".to_string())],
            ..ids(&[ID])
        };
        let mut c = Collect::default();
        restore(&env, &nothing(), &stamp(), &opts, Mode::Plan, &mut c);
        let plan = c.outcome().unwrap();
        assert_eq!(plan["outcome"], "plan", "{plan}");
        assert_eq!(plan["restorable"], 1);
        let row = &plan["chats"][0];
        assert_eq!(
            (
                row["key"].as_str(),
                row["by"].as_str(),
                row["action"].as_str()
            ),
            (Some(new), Some("--map"), Some("restore"))
        );
        assert_eq!(row["files"], 2);
        // the plan wrote nothing
        assert!(!transcript(&env, new, ID).exists());
        assert!(!env.backups_dir().join("restore-20261215-100000").exists());

        let (_, o) = go(&env, &nothing(), &opts);
        assert_eq!(o["outcome"], "restored", "{o}");
        assert_eq!(o["chats"].as_array().unwrap().len(), 1);
        assert!(o["say"].as_str().unwrap().starts_with("Restored 1 chat. "));
        let target = transcript(&env, new, ID);
        assert_eq!(fs::read_to_string(&target).unwrap(), "one\ntwo\n");
        let left = target.with_file_name(ID);
        assert_eq!(
            fs::read_to_string(left.join("subagents").join("agent-1.jsonl")).unwrap(),
            "sub\n"
        );
        assert_eq!(fs::read_to_string(&mine).unwrap(), "mine\n");
        // nothing was made under the old key
        assert!(!env.claude.join("projects").join(old).exists());
    }

    #[test]
    fn restore_maps_by_the_home_when_the_backup_came_from_another() {
        let env = fixture("home-rule");
        let old_home = r"C:\Users\old";
        let old_cwd = format!(r"{old_home}\proj");
        let old_key = keys::project_key(&old_cwd);
        let t = transcript(&env, &old_key, ID);
        put(&t, "x\n", T0);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        let here = env.home.join("proj");
        fs::create_dir_all(&here).unwrap();
        let new_key = keys::project_key(&here.to_string_lossy());
        edit_manifest(&env, |v| {
            v["home"] = json!(old_home);
            v["chats"][0]["cwd"] = json!(old_cwd);
        });
        let (plan, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(plan["chats"][0]["by"], "home", "{plan}");
        assert_eq!(o["outcome"], "restored", "{o}");
        assert_eq!(
            fs::read_to_string(transcript(&env, &new_key, ID)).unwrap(),
            "x\n"
        );
        // a place that is no folder here leaves the key as it was
        let env = fixture("home-rule-none");
        let t = transcript(&env, &old_key, ID);
        put(&t, "x\n", T0);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        edit_manifest(&env, |v| {
            v["home"] = json!(old_home);
            v["chats"][0]["cwd"] = json!(old_cwd);
        });
        let (plan, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(plan["chats"][0]["by"], Value::Null, "{plan}");
        assert_eq!(o["outcome"], "restored", "{o}");
        assert!(transcript(&env, &old_key, ID).exists());
    }

    #[test]
    fn restore_refuses_over_a_longer_or_equal_live_transcript() {
        let env = fixture("newer");
        for id in [ID, ID2, ID3] {
            put(&transcript(&env, KEY, id), "one\ntwo\n", T0);
        }
        backed_up(&env);
        // the first has grown since the pass, the second is as it was, the
        // third is gone
        let longer = transcript(&env, KEY, ID);
        put(&longer, "one\ntwo\nthree\n", T0 + 60_000);
        let equal = transcript(&env, KEY, ID2);
        fs::remove_file(transcript(&env, KEY, ID3)).unwrap();

        let (plan, o) = go(&env, &nothing(), &all());
        assert_eq!(plan["restorable"], 1, "{plan}");
        assert_eq!(o["outcome"], "restored", "{o}");
        assert_eq!(o["chats"][0]["id"], ID3);
        let nr = o["notRestored"].as_array().unwrap();
        assert_eq!(nr.len(), 2, "{o}");
        assert!(nr.iter().all(|r| r["why"] == NEWER), "{nr:?}");
        // neither live file was touched, and nothing was moved aside
        assert_eq!(fs::read_to_string(&longer).unwrap(), "one\ntwo\nthree\n");
        assert_eq!(fs::read_to_string(&equal).unwrap(), "one\ntwo\n");
        assert_eq!(mtime(&longer), T0 + 60_000);
        assert!(o["movedAside"].as_array().unwrap().is_empty());
        assert!(!env.backups_dir().join("restore-20261215-100000").exists());
        assert_eq!(
            fs::read_to_string(transcript(&env, KEY, ID3)).unwrap(),
            "one\ntwo\n"
        );

        // asked for by id, with nothing left to restore: a refusal in words
        let (_, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(o["error"].as_str().unwrap().contains(NEWER), "{o}");
        assert_eq!(out::exit_code(&o), 1);
        assert_eq!(fs::read_to_string(&longer).unwrap(), "one\ntwo\nthree\n");
        // an id the backup does not hold
        let (_, o) = go(&env, &nothing(), &ids(&["nope"]));
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(o["error"].as_str().unwrap().contains("not in the backup"));
    }

    #[test]
    fn restore_moves_a_shorter_live_one_into_backups() {
        let env = fixture("shorter");
        let t = transcript(&env, KEY, ID);
        put(&t, "one\ntwo\nthree\n", T0);
        backed_up(&env);
        // Claude rewrote it shorter since
        put(&t, "one\n", T0 + 60_000);
        let (plan, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(plan["chats"][0]["action"], "replace", "{plan}");
        assert_eq!(plan["chats"][0]["live"]["bytes"], 4);
        assert_eq!(o["outcome"], "restored", "{o}");
        assert_eq!(fs::read_to_string(&t).unwrap(), "one\ntwo\nthree\n");
        let aside = env
            .backups_dir()
            .join("restore-20261215-100000")
            .join("files")
            .join("home")
            .join(".claude")
            .join("projects")
            .join(KEY)
            .join(format!("{ID}.jsonl"));
        assert_eq!(fs::read_to_string(&aside).unwrap(), "one\n");
        assert_eq!(
            o["asideFolder"].as_str().map(PathBuf::from),
            Some(env.backups_dir().join("restore-20261215-100000"))
        );
        assert_eq!(o["movedAside"][0], t.to_string_lossy().as_ref());
    }

    #[test]
    fn restore_keeps_modified_times() {
        let env = fixture("times");
        let t = transcript(&env, KEY, ID);
        put(&t, "one\n", T0);
        let leftover = t.with_file_name(ID).join("tool-results").join("r.txt");
        put(&leftover, "r\n", T0 + 10_000);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        let (_, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(o["outcome"], "restored", "{o}");
        assert_eq!(mtime(&t), T0);
        assert_eq!(mtime(&leftover), T0 + 10_000);
        // no `.part` is left beside them
        assert!(!mirror::part_of(&t).exists() && !mirror::part_of(&leftover).exists());
    }

    #[test]
    fn restore_clears_the_tombstone_and_syncs_the_index() {
        let env = fixture("tomb-index");
        let line = r#"{"type":"user","message":{"role":"user","content":"hello again"},"timestamp":"2026-12-01T01:00:00Z"}"#;
        let t = transcript(&env, KEY, ID);
        put(&t, &format!("{line}\n"), T0);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        // the window deleted the chat, so its path is in rewritten.txt
        let stamp_now =
            chatq_core::time::stamp_in(chrono::Utc::now(), chatq_core::time::Zone::Local);
        let other = env.claude.join("projects").join("other").join("z.jsonl");
        let tomb = env.data().join("rewritten.txt");
        fs::create_dir_all(env.data()).unwrap();
        let text = format!(
            "{stamp_now}\t{}\r\n{stamp_now}\t{}\r\n",
            t.display(),
            other.display()
        );
        fs::write(&tomb, &text).unwrap();
        assert!(!env.data().join("chat-index.csv").exists());

        let (_, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(o["outcome"], "restored", "{o}");
        // only that path's line went; the file the shell's watch would have
        // taken is there with its content
        let left = fs::read_to_string(&tomb).unwrap();
        assert_eq!(left, format!("{stamp_now}\t{}\r\n", other.display()));
        assert_eq!(fs::read_to_string(&t).unwrap(), format!("{line}\n"));
        // and the index lists it
        let csv = fs::read_to_string(env.data().join("chat-index.csv")).unwrap();
        assert!(csv.contains(ID) && csv.contains("hello again"), "{csv}");
    }

    #[test]
    fn restore_refuses_a_bad_key_or_id_in_backup_json() {
        let env = fixture("bad-names");
        put(&transcript(&env, KEY, ID), "good\n", T0);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        let base = env.home.parent().unwrap().to_path_buf();
        // things a wrong name would reach: a file the mirror holds above the
        // project folders, one in a sibling folder, and the folders around
        let mirror = mirror_dir(&env);
        put(&mirror.join("claude/evil.jsonl"), "evil\n", T0);
        put(&mirror.join("claude/projects/evil.jsonl"), "evil\n", T0);
        put(&mirror.join("escaped.jsonl"), "evil\n", T0);
        put(&mirror.join("codex/evil.jsonl"), "evil\n", T0);
        put(&mirror.join("codex/sessions/evil.jsonl"), "evil\n", T0);
        let c = |p, id, key: Option<&str>, file: &str| chat_row(p, id, key, file);
        let mut bad: Vec<Value> = Vec::new();
        for (key, id) in [
            ("..", "evil"),
            ("../..", "evil"),
            (r"..\..", "evil"),
            ("a/b", "evil"),
            (r"a\b", "evil"),
            ("C:", "evil"),
            ("C:x", "evil"),
            ("", "evil"),
            (".", "evil"),
            (KEY, ".."),
            (KEY, "."),
            (KEY, "..."),
            (KEY, ""),
            (KEY, "../evil"),
            (KEY, r"..\evil"),
            (KEY, "a/b"),
            (KEY, r"a\b"),
            (KEY, "C:"),
            (KEY, "C:evil"),
            (KEY, "a:b"),
            (KEY, "evil."),
            (KEY, "a b"),
        ] {
            bad.push(c(
                "claude",
                id,
                Some(key),
                &format!("claude/projects/{KEY}/x.jsonl"),
            ));
        }
        // a Claude row with no key at all
        bad.push(c("claude", "evil", None, "claude/evil.jsonl"));
        for file in [
            "codex/sessions/../../escaped.jsonl",
            "codex/sessions/../evil.jsonl",
            "codex/sessions/2026/../../../escaped.jsonl",
            "codex/sessions/2026/12/11/13/evil.jsonl",
            "codex/sessions/C:/evil.jsonl",
            r"codex/sessions/..\evil.jsonl",
            "codex/../escaped.jsonl",
            "/escaped.jsonl",
            "C:/escaped.jsonl",
            "escaped.jsonl",
            "codex/other/evil.jsonl",
            "codex/sessions/evil.txt",
            "",
        ] {
            bad.push(c("codex", "evil", None, file));
        }
        // a Codex id that is no plain name, a provider that is none
        bad.push(c("codex", "..", None, "codex/sessions/../.jsonl"));
        bad.push(c(
            "codex",
            "../escaped",
            None,
            "codex/sessions/../escaped.jsonl",
        ));
        bad.push(c("other", "evil", Some(KEY), "claude/evil.jsonl"));
        let n_bad = bad.len();
        edit_manifest(&env, |v| {
            let chats = v["chats"].as_array_mut().unwrap();
            chats.extend(bad);
        });

        let (plan, o) = go(&env, &nothing(), &all());
        // the good row goes on, every bad one is listed and none is written
        assert_eq!(plan["restorable"], 1, "{plan}");
        assert_eq!(o["outcome"], "restored", "{o}");
        assert_eq!(o["chats"].as_array().unwrap().len(), 1);
        let nr = o["notRestored"].as_array().unwrap();
        assert_eq!(nr.len(), n_bad, "{nr:?}");
        for r in nr {
            assert_eq!(r["why"], BAD_NAME, "{r}");
        }
        assert_eq!(
            fs::read_to_string(transcript(&env, KEY, ID)).unwrap(),
            "good\n"
        );
        // the only new file under the claude and codex homes is the good one
        let mut found = Vec::new();
        for home in [&env.claude, &env.codex] {
            walk(home, "", &mut found);
        }
        let found: Vec<String> = found.into_iter().map(|(r, _)| r).collect();
        assert_eq!(found, [format!("/projects/{KEY}/{ID}.jsonl")], "{found:?}");
        // nothing was made beside the homes, in the mirror's parents or the
        // folder the home lies in
        let mut around = Vec::new();
        walk(&base, "", &mut around);
        let around: Vec<String> = around
            .into_iter()
            .map(|(r, _)| r)
            .filter(|r| r.contains("evil") && !r.contains("/history/"))
            .collect();
        assert!(around.is_empty(), "{around:?}");
        assert!(!env.claude.join("evil.jsonl").exists());
        assert!(!env.claude.join("projects").join("evil.jsonl").exists());
        assert!(!env.home.join("escaped.jsonl").exists());
        assert!(!env.codex.join("escaped.jsonl").exists());
        assert!(!env.codex.join("evil.jsonl").exists());
        assert!(!env.codex.join("sessions").join("evil.jsonl").exists());
    }

    #[test]
    fn a_map_cannot_turn_a_plain_key_into_a_path() {
        // project_key keeps only letters, digits and dashes of the new path
        let env = fixture("bad-map");
        let key = format!("{}-app", keys::project_key(r"c:\Workspace"));
        put(&transcript(&env, &key, ID), "x\n", T0);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        let opts = Options {
            maps: vec![(
                r"c:\Workspace".to_string(),
                r"..\..\..\escape/x".to_string(),
            )],
            ..ids(&[ID])
        };
        let (plan, o) = go(&env, &nothing(), &opts);
        assert_eq!(o["outcome"], "restored", "{o}");
        let new_key = plan["chats"][0]["key"].as_str().unwrap().to_string();
        assert!(
            plain_key(&new_key) && new_key.ends_with("-escape-x-app"),
            "{new_key}"
        );
        assert!(transcript(&env, &new_key, ID).exists());
        assert!(!env.claude.join("escape").exists() && !env.home.join("escape").exists());
        // a map to nothing, for a key that is only the old path, is no folder name
        let env = fixture("empty-map");
        let only = keys::project_key(r"c:\Workspace");
        put(&transcript(&env, &only, ID), "x\n", T0);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        let opts = Options {
            maps: vec![(r"c:\Workspace".to_string(), String::new())],
            ..ids(&[ID])
        };
        let (_, o) = go(&env, &nothing(), &opts);
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(!env.claude.join("projects").exists());
    }

    #[test]
    fn restore_refuses_a_junction_on_the_way() {
        let env = fixture("junction");
        put(&transcript(&env, KEY, ID), "x\n", T0);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        // the project's folder is a junction to somewhere else
        let elsewhere = env.home.parent().unwrap().join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::create_dir_all(env.claude.join("projects")).unwrap();
        let linked = env.claude.join("projects").join(KEY);
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&linked)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let (plan, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(plan["restorable"], 0, "{plan}");
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(
            o["error"]
                .as_str()
                .unwrap()
                .contains("a link or a junction"),
            "{o}"
        );
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
        // a junction standing for the chat's own leftover folder: the chat
        // comes back and the leftovers are listed as not put back
        fs::remove_dir(&linked).unwrap();
        fs::create_dir_all(&linked).unwrap();
        put(
            &mirror_dir(&env)
                .join("claude/projects")
                .join(KEY)
                .join(ID)
                .join("tool-results")
                .join("r.txt"),
            "r\n",
            T0,
        );
        let left = linked.join(ID);
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&left)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let (_, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(o["outcome"], "partly", "{o}");
        assert_eq!(o["chats"].as_array().unwrap().len(), 1);
        assert!(
            o["failed"][0]["why"]
                .as_str()
                .unwrap()
                .contains("a link or a junction"),
            "{o}"
        );
        assert_eq!(out::exit_code(&o), 6);
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
        assert_eq!(
            fs::read_to_string(transcript(&env, KEY, ID)).unwrap(),
            "x\n"
        );
        // remove the junction itself, never what it points at
        fs::remove_dir(&left).unwrap();
    }

    #[test]
    fn restore_reads_no_junction_in_the_mirror_and_no_part_file() {
        let env = fixture("mirror-junction");
        put(&transcript(&env, KEY, ID), "x\n", T0);
        backed_up(&env);
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        let mirror = mirror_dir(&env);
        let elsewhere = env.home.parent().unwrap().join("elsewhere-m");
        put(&elsewhere.join("secret.txt"), "s\n", T0);
        // the leftover folder in the mirror is a junction to another folder
        // joined by parts: cmd's mklink takes no `/` in a path
        let projects = mirror.join("claude").join("projects");
        let left = projects.join(KEY).join(ID);
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&left)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let (plan, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(plan["chats"][0]["files"], 0, "{plan}");
        assert_eq!(o["outcome"], "restored", "{o}");
        assert!(
            !transcript(&env, KEY, ID)
                .with_file_name(ID)
                .join("secret.txt")
                .exists()
        );
        // remove the junction itself, never what it points at
        fs::remove_dir(&left).unwrap();
        assert!(elsewhere.join("secret.txt").is_file());

        // a half-written copy a crashed pass left is not put back
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        put(&left.join("tool-results").join("a.json"), "a\n", T0);
        put(&left.join("tool-results").join("x.json.part"), "half", T0);
        let (plan, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(plan["chats"][0]["files"], 1, "{plan}");
        assert_eq!(o["outcome"], "restored", "{o}");
        let back = transcript(&env, KEY, ID)
            .with_file_name(ID)
            .join("tool-results");
        assert!(back.join("a.json").is_file());
        assert!(!back.join("x.json.part").exists());

        // the project's folder in the mirror is a junction: refused
        fs::remove_dir_all(env.claude.join("projects")).unwrap();
        let key_dir = projects.join(KEY);
        let moved = projects.join("moved-away");
        fs::rename(&key_dir, &moved).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&key_dir)
            .arg(&moved)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let (plan, o) = go(&env, &nothing(), &ids(&[ID]));
        assert_eq!(plan["restorable"], 0, "{plan}");
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(!env.claude.join("projects").exists());
        fs::remove_dir(&key_dir).unwrap();
    }

    #[test]
    fn restore_plans_first_and_a_changed_plan_is_not_run() {
        let env = fixture("plan-first");
        let t = transcript(&env, KEY, ID);
        put(&t, "one\ntwo\n", T0);
        // no backup yet
        let mut c = Collect::default();
        restore(&env, &nothing(), &stamp(), &all(), Mode::Plan, &mut c);
        assert_eq!(c.outcome().unwrap()["outcome"], "refused");
        assert!(
            c.outcome().unwrap()["error"]
                .as_str()
                .unwrap()
                .contains("no backup")
        );
        backed_up(&env);
        // neither ids nor all
        let mut c = Collect::default();
        restore(
            &env,
            &nothing(),
            &stamp(),
            &Options::default(),
            Mode::Plan,
            &mut c,
        );
        assert_eq!(c.outcome().unwrap()["outcome"], "refused");
        fs::remove_file(&t).unwrap();
        let mut c = Collect::default();
        restore(&env, &nothing(), &stamp(), &ids(&[ID]), Mode::Plan, &mut c);
        let plan = c.outcome().unwrap().clone();
        let id = plan["planId"].as_str().unwrap().to_string();
        assert_eq!(id.len(), 16);
        assert!(!t.exists());
        // the same plan again has the same id
        let mut c = Collect::default();
        restore(&env, &nothing(), &stamp(), &ids(&[ID]), Mode::Plan, &mut c);
        assert_eq!(c.outcome().unwrap()["planId"], id.as_str());
        // a chat appears at the target meanwhile: the plan is no longer the shown one
        put(&t, "one\n", T0 + 1000);
        let mut c = Collect::default();
        restore(
            &env,
            &nothing(),
            &stamp(),
            &ids(&[ID]),
            Mode::Run(&id),
            &mut c,
        );
        assert_eq!(c.outcome().unwrap()["outcome"], "changed");
        assert_eq!(fs::read_to_string(&t).unwrap(), "one\n");
        let mut c = Collect::default();
        restore(
            &env,
            &nothing(),
            &stamp(),
            &ids(&[ID]),
            Mode::Run("0000000000000000"),
            &mut c,
        );
        assert_eq!(c.outcome().unwrap()["outcome"], "changed");
    }

    #[test]
    fn restore_puts_codex_back_where_it_was_never_over() {
        let env = fixture("codex");
        let thread = "0123abcd-0000-4000-8000-000000000001";
        let name = format!("rollout-2026-12-11T10-00-00-{thread}");
        let live = env
            .codex
            .join("sessions")
            .join("2026")
            .join("12")
            .join("11")
            .join(format!("{name}.jsonl"));
        let arch_name = format!("rollout-2026-12-10T09-00-00-{}", thread.replace("01", "02"));
        let arch = env
            .codex
            .join("archived_sessions")
            .join(format!("{arch_name}.jsonl"));
        put(&live, "{\"payload\":{\"cwd\":\"x\"}}\n", T0);
        put(&arch, "{\"payload\":{\"cwd\":\"y\"}}\n", T0 + 5000);
        backed_up(&env);
        fs::remove_dir_all(env.codex.join("sessions")).unwrap();
        fs::remove_dir_all(env.codex.join("archived_sessions")).unwrap();

        let runner = Fake::new(&["codex"]);
        let (plan, o) = go(&env, &runner, &all());
        assert_eq!(plan["restorable"], 2, "{plan}");
        assert!(
            plan["chats"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["note"] == UNVERIFIED),
            "{plan}"
        );
        assert_eq!(o["outcome"], "restored", "{o}");
        assert!(live.is_file() && arch.is_file());
        assert_eq!(mtime(&live), T0);
        assert_eq!(mtime(&arch), T0 + 5000);
        // only the archived one comes out through codex unarchive, in this home
        let calls = runner.calls.borrow();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(
            calls[0].line(),
            format!("codex unarchive {}", thread.replace("01", "02"))
        );
        assert_eq!(
            calls[0].env,
            [(
                "CODEX_HOME".to_string(),
                env.codex.to_string_lossy().into_owned()
            )]
        );
        drop(calls);

        // never over a file there: the live one is refused, the file stays
        put(&live, "mine\n", T0 + 90_000);
        let runner = Fake::new(&["codex"]);
        let (_, o) = go(&env, &runner, &ids(&[name.as_str()]));
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(
            o["error"].as_str().unwrap().contains("already has a file"),
            "{o}"
        );
        assert_eq!(fs::read_to_string(&live).unwrap(), "mine\n");
        assert!(runner.calls.borrow().is_empty());

        // no codex on this PC: the file is back and the user is told what is left
        fs::remove_file(&arch).unwrap();
        let (_, o) = go(&env, &nothing(), &ids(&[arch_name.as_str()]));
        assert_eq!(o["outcome"], "restored", "{o}");
        assert!(arch.is_file());
        let todo = o["todo"][0].as_str().unwrap();
        assert!(
            todo.contains("codex unarchive") && todo.contains("was not found"),
            "{todo}"
        );
        // a codex that fails the unarchive is a line too, not a failed restore
        fs::remove_file(&arch).unwrap();
        let runner = Fake::new(&["codex"]).reply(
            "codex",
            Ran {
                code: Some(2),
                ..Ran::default()
            },
        );
        let (_, o) = go(&env, &runner, &ids(&[arch_name.as_str()]));
        assert_eq!(o["outcome"], "restored", "{o}");
        assert!(o["todo"][0].as_str().unwrap().contains("exit 2"));
    }
}
