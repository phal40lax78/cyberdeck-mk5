//! One chat of any AI, deleted: what it is kept for, its files into the
//! Recycle Bin or the Trash and nowhere else, then its entries out of the
//! files all chats share ([history]). The panel's and the phone's delete
//! reach the Claude half through [super::remove_session]; chatrm and
//! chatclean come in here ([delete]).
//!
//! What differs between the AIs is what each one forces: see [delete]'s arms.

use super::history::{self, Lock, Shape};
use super::store::{self, there};
use super::{Cx, Gate, Gone, RemoveEnv, RemoveSeams, bin_takes, guard, leftovers, no_bin};
use chatq_core::json::{get, ieq};
use serde_json::Value;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ai {
    Claude,
    /// VS Code's own chat
    Copilot,
    Codex,
    Gemini,
    Antigravity,
    CopilotCli,
}

impl Ai {
    /// Every one, in the providers' own order.
    pub const ALL: [Ai; 6] = [
        Ai::Claude,
        Ai::Copilot,
        Ai::Codex,
        Ai::Gemini,
        Ai::Antigravity,
        Ai::CopilotCli,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Ai::Claude => "claude",
            Ai::Copilot => "copilot",
            Ai::Codex => "codex",
            Ai::Gemini => "gemini",
            Ai::Antigravity => "antigravity",
            Ai::CopilotCli => "copilotcli",
        }
    }

    pub fn parse(name: &str) -> Option<Ai> {
        Ai::ALL.into_iter().find(|a| ieq(a.name(), name))
    }
}

/// The folders [RemoveEnv] has no word of. A chat is only ever taken from
/// under its own AI's.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// the `.gemini` folder: Gemini CLI's chats and Antigravity's stores
    pub gemini: PathBuf,
    /// VS Code's user folder
    pub code_user: PathBuf,
    /// agy, where one is installed
    pub agy: Option<PathBuf>,
}

pub struct Chat<'a> {
    pub ai: Ai,
    pub id: &'a str,
    /// its transcript
    pub path: &'a Path,
    pub title: &'a str,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub gone: bool,
    /// gone, but some of the chat itself stayed: see the notes
    pub partly: bool,
    /// why it is kept
    pub why: Option<String>,
    /// what stayed behind a chat that is gone
    pub notes: Vec<String>,
}

fn kept(why: impl Into<String>) -> Taken {
    Taken {
        why: Some(why.into()),
        ..Taken::default()
    }
}

/// A Codex rollout or a Gemini chat written less than this ago is one at
/// work.
const QUIET: Duration = Duration::from_secs(60);
const AGY_WAIT: Duration = Duration::from_secs(30);
pub(super) const CODEX_WAIT: Duration = Duration::from_secs(60);

/// The chat is deleted, or kept with its reason. `gate` is the queued jobs'
/// say; the registry's refusals are the caller's ([super::Cx::live]).
pub(super) fn delete(
    env: &RemoveEnv,
    seams: &RemoveSeams,
    places: &Places,
    chat: &Chat,
    gate: Option<&dyn Gate>,
) -> Taken {
    let mut cx = Cx {
        env,
        seams,
        procs: None,
    };
    let t = format!("\"{}\"", chat.title);
    if let Some(g) = gate
        && let Some(say) = g.refuse(chat.path, chat.id, &t).or_else(|| g.before(&t))
    {
        return kept(say);
    }
    let done = match chat.ai {
        Ai::Claude => claude(&mut cx, chat, &t),
        Ai::Codex => codex(&cx, chat, &t),
        Ai::Gemini => gemini(&cx, places, chat, &t),
        Ai::Antigravity => antigravity(&cx, places, chat, &t),
        Ai::Copilot => copilot(&cx, places, chat, &t),
        // nothing under Copilot CLI's home is ever written by us
        Ai::CopilotCli => kept("delete it in Copilot CLI with /session delete"),
    };
    if let Some(g) = gate {
        if done.gone {
            g.commit();
        } else {
            g.release();
        }
    }
    done
}

/// Why something the bin was asked for is still there.
fn stayed(said: io::Result<()>) -> &'static str {
    match said {
        Err(e) if e.kind() == io::ErrorKind::Unsupported => {
            if cfg!(target_os = "macos") {
                "the Trash would not take it"
            } else {
                "the Recycle Bin would not take it"
            }
        }
        _ => "it is held open or could not be moved",
    }
}

/// `path` into the bin, held to `root`, where the bin would keep it; a note
/// where it stays.
fn put(cx: &Cx, path: &Path, root: &Path, notes: &mut Vec<String>) {
    if !there(path) {
        return;
    }
    let said = if !guard::unlinked(path, &[root]) {
        Err(io::Error::other("linked"))
    } else if !(cx.seams.takes)(path) {
        Err(io::ErrorKind::Unsupported.into())
    } else {
        (cx.seams.bin)(path, &[root])
    };
    if said.is_err() && there(path) {
        notes.push(format!(
            "{} stayed on disk: {}",
            path.display(),
            stayed(said)
        ));
    }
    cx.step("removed");
}

/// The chat's own file first: while it is there the chat is kept whole.
/// Then the tombstone's and the index's part is done with.
fn first(cx: &Cx, file: &Path, root: &Path, t: &str) -> Option<Taken> {
    let e = &cx.env;
    let line = store::add_tombstone(&e.tomb_path, file, cx.now(), e.env.zone);
    cx.step("tombstone");
    let said = (cx.seams.bin)(file, &[root]);
    // a bin that answered took it: a file there now was written since
    if said.is_err() && there(file) {
        store::drop_tombstone(&e.tomb_path, &line);
        return Some(kept(match said {
            Err(err) if err.kind() == io::ErrorKind::Unsupported => no_bin(t),
            _ => format!("{t} is held open by another process - nothing deleted."),
        }));
    }
    cx.step("binned");
    store::drop_index_row(&e.index_path, file);
    None
}

/// The checks every arm starts with: the file is there, under `root` with no
/// link between, and the bin takes it and `more`.
fn fit(cx: &Cx, file: &Path, root: &Path, more: &[PathBuf], t: &str) -> Option<Taken> {
    if !there(file) {
        return Some(kept(format!("{t} is not on disk any more.")));
    }
    if !guard::unlinked(file, &[root]) {
        return Some(kept(format!(
            "{t} is not inside the folder its AI keeps chats in, or is reached through a link - kept."
        )));
    }
    let takes = &cx.seams.takes;
    if !takes(file) || !more.iter().all(|p| !there(p) || takes(p)) {
        return Some(kept(no_bin(t)));
    }
    None
}

/// One history file's entries out; what keeps them is said, and the delete
/// stands.
fn forget(
    cx: &Cx,
    path: &Path,
    lock: &Lock,
    shape: Shape,
    key: &str,
    id: &str,
    notes: &mut Vec<String>,
) -> Option<(Vec<Value>, Vec<u8>)> {
    match history::drop_entries(path, lock, shape, key, id, |s| cx.step(s)) {
        Ok(done) => Some(done),
        Err(why) => {
            notes.push(format!("its entries are still in {why}"));
            None
        }
    }
}

// ---------------------------------------------------------------- Claude

fn claude(cx: &mut Cx, chat: &Chat, t: &str) -> Taken {
    let home = cx.home().to_path_buf();
    if let Some(no) = fit(cx, chat.path, &home, &[], t) {
        return no;
    }
    // the leftovers too, before anything is changed
    if !bin_takes(cx, chat.path, false) {
        return kept(no_bin(t));
    }
    match super::remove_session(cx, chat.path) {
        Gone::Yes(why, mut notes) => {
            if let Some(why) = why {
                notes.insert(0, format!("some of its files stayed on disk: {why}"));
            }
            Taken {
                gone: true,
                notes,
                ..Taken::default()
            }
        }
        Gone::Held => kept(format!(
            "{t} is held open by another process - nothing deleted."
        )),
        Gone::NoBin => kept(no_bin(t)),
    }
}

/// Claude Code's prompt history, the pastes only it named, and the session
/// index older versions wrote. Kept while another project folder, or the
/// archive, holds a transcript of the same id.
pub(super) fn claude_history(cx: &Cx, file: &Path) -> Vec<String> {
    let mut notes = Vec::new();
    let home = cx.home().to_path_buf();
    let Some(id) = file.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
        return notes;
    };
    if !leftovers::id_shaped(&id) {
        return notes;
    }
    let twin = chatq_core::fsx::list_dir(&home.join("projects")).is_ok_and(|l| {
        l.iter()
            .any(|d| d.path().join(format!("{id}.jsonl")).is_file())
    });
    let archived = cx.env.archive_dir.join("claude").join(&id);
    if twin || archived.join("manifest.json").is_file() {
        return notes;
    }
    let history = home.join("history.jsonl");
    if let Some((gone, left)) = forget(
        cx,
        &history,
        &Lock::Folder,
        Shape::Lines,
        "sessionId",
        &id,
        &mut notes,
    ) {
        for hash in pastes(&gone) {
            // a plain search, so that a line nothing here reads keeps its paste
            let named = left.windows(hash.len()).any(|w| w == hash.as_bytes());
            if !named {
                let p = home.join("paste-cache").join(format!("{hash}.txt"));
                put(cx, &p, &home, &mut notes);
            }
        }
    }
    if let Some(dir) = file.parent() {
        forget(
            cx,
            &dir.join("sessions-index.json"),
            &Lock::None,
            Shape::Array(Some("entries")),
            "sessionId",
            &id,
            &mut notes,
        );
    }
    notes
}

/// The paste-cache names of records taken out: hex alone, as they become
/// file names.
fn pastes(gone: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = gone
        .iter()
        .filter_map(|v| v.get("pastedContents")?.as_object())
        .flat_map(|m| m.values())
        .filter_map(|p| p.get("contentHash")?.as_str())
        .filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_string)
        .collect();
    out.sort();
    out.dedup();
    out
}

// ---------------------------------------------------------------- Codex

struct Rollout {
    thread: String,
    rollout: String,
    path: PathBuf,
}

/// `rollout-<19 of time>-<thread>[_<rollout>].jsonl[.zst]`
/// (openai/codex, rollout_file_name.rs).
pub(super) fn rollout_name(path: &Path) -> Option<(String, String)> {
    let name = path.file_name()?.to_str()?;
    let core = name.strip_suffix(".zst").unwrap_or(name);
    let core = core.strip_prefix("rollout-")?.strip_suffix(".jsonl")?;
    if core.get(19..20)? != "-" {
        return None;
    }
    let ids = core.get(20..)?;
    let (t, r) = ids.split_once('_').unwrap_or((ids, ids));
    let uuid = |s: &str| s.len() == 36 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    (uuid(t) && uuid(r)).then(|| (t.to_lowercase(), r.to_lowercase()))
}

/// Every rollout under `dir`. Err what keeps them from all being listed: a
/// folder that does not read, or a link, which is not followed.
fn walk(dir: &Path, out: &mut Vec<Rollout>) -> Result<(), PathBuf> {
    let unread = |_| dir.to_path_buf();
    let list = match std::fs::read_dir(dir) {
        Ok(l) => l,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(unread(e)),
    };
    for entry in list {
        let entry = entry.map_err(unread)?;
        let kind = entry.file_type().map_err(unread)?;
        if kind.is_symlink() {
            return Err(entry.path());
        }
        if kind.is_dir() {
            walk(&entry.path(), out)?;
        } else if let Some((thread, rollout)) = rollout_name(&entry.path())
            && kind.is_file()
        {
            out.push(Rollout {
                thread,
                rollout,
                path: entry.path(),
            });
        }
    }
    Ok(())
}

/// What a rollout's first line says of other threads.
#[derive(Default)]
struct Meta {
    /// the rollout its history starts from
    base: String,
    /// the thread it is a side chat of
    attached: String,
    /// the thread that spawned it
    parent: String,
}

fn meta(path: &Path) -> Option<Meta> {
    let mut line = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|f| io::BufReader::new(f.take(4 << 20)).read_until(b'\n', &mut line));
    read.ok()?;
    let v: Value = serde_json::from_slice(&line).ok()?;
    let p = &v["payload"];
    let text = |v: &Value| v.as_str().unwrap_or_default().to_lowercase();
    let mut parent = text(&p["parent_thread_id"]);
    if parent.is_empty() {
        parent = text(&p["source"]["subagent"]["thread_spawn"]["parent_thread_id"]);
    }
    let attached = if p["attached_thread"].as_bool() == Some(true) {
        text(&p["forked_from_id"])
    } else {
        String::new()
    };
    Some(Meta {
        base: text(&p["history_base"]["thread_id"]),
        attached,
        parent,
    })
}

struct Tree {
    all: Vec<Rollout>,
    /// each one's, in `all`'s order; a compressed one says nothing
    metas: Vec<Meta>,
    /// the chat's thread and the threads spawned under it
    set: Vec<String>,
}

/// Every rollout of the home, and what goes with `thread`. Err the file or
/// folder that does not read, as a fork cannot be ruled out then.
fn codex_tree(home: &Path, thread: &str) -> Result<Tree, PathBuf> {
    let mut all = Vec::new();
    for sub in ["sessions", "archived_sessions"] {
        walk(&home.join(sub), &mut all)?;
    }
    let read: Vec<Option<Meta>> = all
        .iter()
        .map(|r| {
            let zst = r.path.extension().is_some_and(|x| x == "zst");
            if zst {
                Some(Meta::default())
            } else {
                meta(&r.path)
            }
        })
        .collect();
    let mut set = vec![thread.to_string()];
    let mut at = 0;
    while at < set.len() {
        for (r, m) in all.iter().zip(&read) {
            let spawned = m
                .as_ref()
                .is_some_and(|m| m.parent == set[at] && m.attached.is_empty());
            if spawned && !set.contains(&r.thread) {
                set.push(r.thread.clone());
            }
        }
        at += 1;
    }
    // one of the set's own goes whatever it says
    let unread = all
        .iter()
        .zip(&read)
        .find(|(r, m)| m.is_none() && !set.contains(&r.thread));
    if let Some((r, _)) = unread {
        return Err(r.path.clone());
    }
    let metas = read.into_iter().map(Option::unwrap_or_default).collect();
    Ok(Tree { all, metas, set })
}

/// For chatclean: no rollout a delete of this chat would take holds a
/// message. False where that cannot be told.
pub fn codex_empty(home: &Path, path: &Path, fl: chatq_core::time::Flavour) -> bool {
    let Some((thread, _)) = rollout_name(path) else {
        return false;
    };
    let Ok(tree) = codex_tree(home, &thread) else {
        return false;
    };
    tree.all
        .iter()
        .filter(|r| tree.set.contains(&r.thread))
        .all(|r| crate::index::is_ghost("codex", &r.path, fl))
}

/// Written less than [QUIET] ago.
fn just_written(cx: &Cx, path: &Path) -> bool {
    let now = SystemTime::from(cx.now());
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|w| now.duration_since(w).map_or(true, |age| age < QUIET))
}

/// The writer locks of `ids`, held while the chat goes: Codex holds one
/// while it has a thread open (openai/codex, rollout/writer_lock.rs).
fn codex_locks(home: &Path, ids: &[String]) -> Result<Vec<std::fs::File>, &'static str> {
    let dir = home.join("thread-writer-locks");
    let mut held = Vec::new();
    if !dir.is_dir() {
        return Ok(held);
    }
    let open = |name: String| {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join(name))
    };
    const UNSURE: &str = "could not tell whether Codex has it open";
    let all = open(".coordination.lock".into()).map_err(|_| UNSURE)?;
    all.try_lock_shared().map_err(|_| UNSURE)?;
    held.push(all);
    for id in ids {
        let f = open(format!("{id}.lock")).map_err(|_| UNSURE)?;
        match f.try_lock() {
            Ok(()) => held.push(f),
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err("open in Codex - close it there first");
            }
            Err(_) => return Err(UNSURE),
        }
    }
    Ok(held)
}

/// As Codex's own delete takes them: the thread's every rollout, live and
/// archived, and the threads it spawned. Kept where a fork's history, or a
/// side chat, still needs it.
fn codex(cx: &Cx, chat: &Chat, t: &str) -> Taken {
    let home = cx.env.env.codex_home.clone();
    if let Some(no) = fit(cx, chat.path, &home, &[], t) {
        return no;
    }
    let Some((thread, _)) = rollout_name(chat.path) else {
        return kept(format!("{t} is not named as a Codex rollout - kept."));
    };
    let Tree { all, metas, set } = match codex_tree(&home, &thread) {
        Ok(tree) => tree,
        Err(p) => {
            return kept(format!(
                "not every Codex rollout can be read ({}), so a fork of {t} cannot be ruled out - kept.",
                p.display()
            ));
        }
    };
    let mine = |r: &Rollout| set.contains(&r.thread);
    let ids: Vec<&String> = all.iter().filter(|r| mine(r)).map(|r| &r.rollout).collect();
    for (r, m) in all.iter().zip(&metas).filter(|(r, _)| !mine(r)) {
        if ids.contains(&&m.base) {
            return kept(format!(
                "a forked chat's history still uses {t} - delete the fork first."
            ));
        }
        if set.contains(&m.attached) {
            return kept(format!(
                "a side chat is attached to {t} - delete that one first."
            ));
        }
        let twin = r.path.with_extension("");
        if r.path.extension().is_some_and(|x| x == "zst") && !twin.is_file() {
            return kept(format!(
                "Codex has compressed rollouts, which cannot be read for forks of {t} - kept."
            ));
        }
    }
    let _locks = match codex_locks(&home, &set) {
        Ok(l) => l,
        Err(why) => return kept(format!("{t}: {why}.")),
    };
    let files: Vec<&Rollout> = all.iter().filter(|r| mine(r)).collect();
    let busy = files.iter().any(|r| just_written(cx, &r.path));
    if busy {
        return kept(format!(
            "{t} was written to in the last minute - delete it once Codex is done with it."
        ));
    }
    let paths: Vec<PathBuf> = files.iter().map(|r| r.path.clone()).collect();
    if let Some(no) = fit(cx, chat.path, &home, &paths, t) {
        return no;
    }
    if let Some(no) = first(cx, chat.path, &home, t) {
        return no;
    }
    let mut notes = Vec::new();
    for p in &paths {
        put(cx, p, &home, &mut notes);
        if !there(p) {
            store::drop_index_row(&cx.env.index_path, p);
        }
    }
    // a thread some of whose rollouts stayed is still there to Codex
    let stayed: Vec<&String> = files
        .iter()
        .filter(|r| there(&r.path))
        .map(|r| &r.thread)
        .collect();
    for id in set.iter().filter(|id| !stayed.contains(id)) {
        forget(
            cx,
            &home.join("history.jsonl"),
            &Lock::Itself,
            Shape::Lines,
            "session_id",
            id,
            &mut notes,
        );
        forget(
            cx,
            &home.join("session_index.jsonl"),
            &Lock::File(home.join("session_index.jsonl.lock")),
            Shape::Lines,
            "id",
            id,
            &mut notes,
        );
    }
    Taken {
        gone: true,
        partly: !stayed.is_empty(),
        notes,
        ..Taken::default()
    }
}

// ---------------------------------------------------------------- Gemini CLI

/// The session id on a chat file's first line, or in the whole file.
fn gemini_id(path: &Path) -> Option<String> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| io::BufReader::new(f.take(64 << 20)).read_until(b'\n', &mut head))
        .ok()?;
    let v: Value = serde_json::from_slice(&head)
        .or_else(|_| serde_json::from_slice(&std::fs::read(path).unwrap_or_default()))
        .ok()?;
    get(Some(&v), "sessionId")?.as_str().map(str::to_string)
}

/// What Gemini CLI's own delete takes (sessionOperations.ts), and the
/// session's entries of the project's `logs.json`, which it leaves.
fn gemini(cx: &Cx, places: &Places, chat: &Chat, t: &str) -> Taken {
    let root = places.gemini.join("tmp");
    if let Some(no) = fit(cx, chat.path, &root, &[], t) {
        return no;
    }
    let chats = chat.path.parent();
    let Some((chats, project)) = chats.zip(chats.and_then(Path::parent)) else {
        return kept(format!("{t} is not in a Gemini CLI project folder - kept."));
    };
    // Gemini CLI holds no file and no lock: a turn being written is all that
    // can be told of an open session
    if just_written(cx, chat.path) {
        return kept(format!(
            "{t} was written to in the last minute - delete it once Gemini is done with it."
        ));
    }
    let id = gemini_id(chat.path).unwrap_or_default();
    if let Some(no) = first(cx, chat.path, &root, t) {
        return no;
    }
    let mut notes = Vec::new();
    let done = |notes| Taken {
        gone: true,
        notes,
        ..Taken::default()
    };
    // a session id that could name one of the project's own folders names none
    let reserved = ["chats", "logs", "tool-outputs"]
        .iter()
        .any(|r| ieq(r, &id));
    if !leftovers::id_shaped(&id) || reserved {
        return done(notes);
    }
    // a resumed session has more than one file: what they share stays with
    // the last of them
    let twin = std::fs::read_dir(chats).is_ok_and(|l| {
        l.flatten()
            .any(|f| f.path().is_file() && gemini_id(&f.path()).is_some_and(|o| ieq(&o, &id)))
    });
    if twin {
        return done(notes);
    }
    let artifacts = |id: &str, notes: &mut Vec<String>| {
        let session = format!("session-{id}");
        for p in [
            project.join("logs").join(format!("{session}.jsonl")),
            project.join("tool-outputs").join(&session),
            project.join(id),
        ] {
            put(cx, &p, &root, notes);
        }
    };
    // its subagents, theirs first
    let subs = chats.join(&id);
    if let Ok(list) = std::fs::read_dir(&subs) {
        for f in list.flatten() {
            if let Some(agent) = f.path().file_stem().and_then(|s| s.to_str())
                && leftovers::id_shaped(agent)
                && !["chats", "logs", "tool-outputs"]
                    .iter()
                    .any(|r| ieq(r, agent))
            {
                artifacts(agent, &mut notes);
            }
        }
    }
    put(cx, &subs, &root, &mut notes);
    artifacts(&id, &mut notes);
    forget(
        cx,
        &project.join("logs.json"),
        &Lock::None,
        Shape::Array(None),
        "sessionId",
        &id,
        &mut notes,
    );
    done(notes)
}

// ---------------------------------------------------------------- VS Code

fn copilot(cx: &Cx, places: &Places, chat: &Chat, t: &str) -> Taken {
    let root = places.code_user.join("workspaceStorage");
    let editing = chat
        .path
        .parent()
        .and_then(Path::parent)
        // a stem of `..` would name the workspace folder itself
        .zip(
            chat.path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| leftovers::id_shaped(s)),
        )
        .map(|(ws, stem)| ws.join("chatEditingSessions").join(stem));
    let more: Vec<PathBuf> = editing.iter().cloned().collect();
    if let Some(no) = fit(cx, chat.path, &root, &more, t) {
        return no;
    }
    if let Some(no) = first(cx, chat.path, &root, t) {
        return no;
    }
    let mut notes = Vec::new();
    for p in &more {
        put(cx, p, &root, &mut notes);
    }
    Taken {
        gone: true,
        notes,
        ..Taken::default()
    }
}

// ---------------------------------------------------------------- Antigravity

/// `agy` has it open: the presence lock is held without sharing
/// (the agy presence check). None where it cannot be told.
fn agy_open(lock: &Path) -> Option<bool> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(lock)
        {
            Ok(_) => Some(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(false),
            // ERROR_SHARING_VIOLATION
            Err(e) if e.raw_os_error() == Some(32) => Some(true),
            Err(_) => None,
        }
    }
    // no lock agy would respect is known off Windows
    #[cfg(not(windows))]
    {
        let _ = lock;
        None
    }
}

/// The strict shape, the presence lock, then the chat's database and folder
/// into the bin, and only then agy (or the sidebar's hub) is asked to drop
/// its own entry: its delete removes the database for good.
fn antigravity(cx: &Cx, places: &Places, chat: &Chat, t: &str) -> Taken {
    let guid = chat.id.len() == 36
        && chat.id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
    let found = ["antigravity-cli", "antigravity"].into_iter().find(|s| {
        let want = places
            .gemini
            .join(s)
            .join("brain")
            .join(chat.id)
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        // part by part: either kind of separator, any case
        let parts = |p: &Path| -> Vec<String> {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .collect()
        };
        parts(&want) == parts(chat.path)
    });
    let shape = format!("{t} is not in a folder agy keeps its chats in - nothing deleted.");
    let Some(store) = found.filter(|_| guid) else {
        return kept(shape);
    };
    let home = places.gemini.join(store);
    let brain = home.join("brain").join(chat.id);
    let conversations = home.join("conversations");
    if !conversations.is_dir() {
        return kept(shape);
    }
    let lock = home.join("presence").join(format!("{}.lock", chat.id));
    let open = || match agy_open(&lock) {
        Some(false) => None,
        Some(true) => Some(kept(format!("{t} is open in agy - close it there first."))),
        None => Some(kept(format!(
            "could not tell whether agy has {t} open - nothing deleted."
        ))),
    };
    if let Some(no) = open() {
        return no;
    }
    // everything agy names by the chat's id, the database first: one held
    // open keeps the chat whole
    let Ok(list) = std::fs::read_dir(&conversations) else {
        return kept(format!("cannot read agy's conversations - {t} is kept."));
    };
    let mine = format!("{}.", chat.id.to_lowercase());
    let mut files: Vec<PathBuf> = list
        .flatten()
        .filter(|f| {
            f.file_name()
                .to_string_lossy()
                .to_lowercase()
                .starts_with(&mine)
        })
        .map(|f| f.path())
        .collect();
    files.sort_by_key(|p| (p.extension().is_none_or(|x| x != "db"), p.clone()));
    let note = home.join("annotations").join(format!("{}.pbtxt", chat.id));
    if there(&note) {
        files.push(note);
    }
    let mut all = files.clone();
    all.push(brain.clone());
    if let Some(no) = fit(cx, chat.path, &home, &all, t) {
        return no;
    }
    cx.step("fitted");
    // agy may have opened it since
    if let Some(no) = open() {
        return no;
    }
    let mut taken = 0;
    for file in &files {
        let said = (cx.seams.bin)(file, &[&home]);
        if said.is_err() && there(file) {
            let why = stayed(said);
            let name = if file.extension().is_some_and(|x| x == "db") {
                "its database".into()
            } else {
                file.file_name().unwrap_or_default().to_string_lossy()
            };
            return kept(if taken == 0 {
                format!("{t}: {name} stays, as {why} - nothing deleted.")
            } else {
                format!(
                    "{t} is kept, part of it in the bin already: {name} stays, as {why}. Restore those files from the bin, or delete it again once that one is free."
                )
            });
        }
        taken += 1;
        cx.step("removed");
    }
    let e = &cx.env;
    let line = store::add_tombstone(&e.tomb_path, chat.path, cx.now(), e.env.zone);
    let said = (cx.seams.bin)(&brain, &[&home]);
    if said.is_err() && there(&brain) {
        store::drop_tombstone(&e.tomb_path, &line);
        let why = stayed(said);
        return kept(if taken == 0 {
            format!("{t}: its folder stays, as {why} - nothing deleted.")
        } else {
            format!("{t}: its folder stays, as {why}. Its database is in the bin.")
        });
    }
    cx.step("binned");
    store::drop_index_row(&e.index_path, chat.path);
    let notes = agy_forget(places, &home, store == "antigravity", chat.id)
        .into_iter()
        .collect();
    Taken {
        gone: true,
        notes,
        ..Taken::default()
    }
}

/// agy's own entry of a chat whose files are gone. Its words are never said:
/// they can hold a path, a name or an email.
fn agy_forget(places: &Places, home: &Path, sidebar: bool, id: &str) -> Option<String> {
    let failed = |who: &str| {
        Some(format!(
            "{who} may still list it: it did not drop its own entry"
        ))
    };
    if sidebar
        && let Some((hub, file)) = chatq_core::runpre::agy_hub_file(
            &home.to_string_lossy(),
            &chatq_core::live::procs::start_of,
        )
    {
        return match hub_delete(hub.port, &file, id) {
            Ok(()) => None,
            Err(()) => failed("the Antigravity sidebar"),
        };
    }
    let Some(exe) = places.agy.as_deref() else {
        return Some("no agy CLI found: agy may still list it".into());
    };
    let mut cmd = std::process::Command::new(exe);
    if sidebar {
        cmd.arg("--app_data_dir=antigravity");
    }
    cmd.args(["conversations", "clean", "--yes", id]);
    match run_quiet(cmd, AGY_WAIT) {
        // "not found" is a chat agy no longer had
        Some((0, _)) => None,
        Some((1, said)) if said.to_lowercase().contains("not found") => None,
        _ => failed("agy"),
    }
}

/// The exit code and both streams, no window, stdin closed; None where it
/// did not start or was killed for taking too long.
pub(super) fn run_quiet(mut cmd: std::process::Command, wait: Duration) -> Option<(i32, String)> {
    use std::process::Stdio;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let read = |s: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            if let Some(s) = s {
                let _ = s.take(1 << 16).read_to_end(&mut out);
            }
            out
        })
    };
    let out = read(child.stdout.take().map(|s| Box::new(s) as _));
    let err = read(child.stderr.take().map(|s| Box::new(s) as _));
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().ok()? {
            break s;
        }
        if start.elapsed() > wait {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut said = out.join().unwrap_or_default();
    said.extend(err.join().unwrap_or_default());
    Some((status.code()?, String::from_utf8_lossy(&said).into_owned()))
}

/// `DeleteCascadeTrajectory` of the sidebar's hub.
/// The token is read for this call and said nowhere.
fn hub_delete(port: u32, file: &Path, id: &str) -> Result<(), ()> {
    let text = std::fs::read_to_string(file).map_err(drop)?;
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{FEFF}')).map_err(drop)?;
    let token = v["csrfToken"].as_str().ok_or(())?;
    if token.contains(['\r', '\n']) {
        return Err(());
    }
    let port = u16::try_from(port).map_err(drop)?;
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = std::net::TcpStream::connect_timeout(&addr, AGY_WAIT).map_err(drop)?;
    s.set_read_timeout(Some(AGY_WAIT)).map_err(drop)?;
    s.set_write_timeout(Some(AGY_WAIT)).map_err(drop)?;
    let body = serde_json::json!({ "cascadeId": id }).to_string();
    write!(
        s,
        "POST /exa.language_server_pb.LanguageServerService/DeleteCascadeTrajectory HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Connect-Protocol-Version: 1\r\nx-codeium-csrf-token: {token}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .map_err(drop)?;
    let mut status = String::new();
    io::BufReader::new(s.take(1024))
        .read_line(&mut status)
        .map_err(drop)?;
    if status.split_whitespace().nth(1) == Some("200") {
        Ok(())
    } else {
        Err(())
    }
}

#[cfg(test)]
mod tests;
