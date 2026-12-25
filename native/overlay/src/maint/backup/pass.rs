// One history pass (docs/maintenance-spec.md 6.1, 6.2, 6.3): what Claude Code
// and Codex keep of the chats, copied into the mirror folder by the rules of
// mirror.rs. `backup run` is [run]. A pass copies into the mirror and never
// over a live file, so it plans nothing and asks nothing.
//
// What a pass copies, and where:
//
//   ~/.claude/projects/                claude/projects/       transcripts, their
//                                                             folders, memory/
//   data/archive/                      chatq/archive/
//   <codex>/sessions/                  codex/sessions/
//   <codex>/archived_sessions/         codex/archived_sessions/
//   ~/.claude/file-history/            claude/file-history/   only when chosen
//
// Never a login: `.credentials.json`, `.claude.json`, `auth.json` or
// `credentials.json`, wherever one lies in what is walked. A link or junction
// below a source is not followed.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use chatq_core::fsx;
use chatq_core::setupchoices;
use chatq_core::time::Flavour;
use chatq_core::transcript;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use super::mirror::{self, Chat, Done, Manifest, Mirror};
use crate::maint::env::Env;
use crate::maint::out::{self, Sink};

/// FILE_ATTRIBUTE_REPARSE_POINT
pub const REPARSE: u32 = 0x400;

/// How many files go by between two progress lines.
const PROGRESS_EVERY: u64 = 50;

/// How much of a transcript's head is read for its folder.
const HEAD: u64 = 256 * 1024;

/// Names of a login, never copied (spec 6.1).
const LOGINS: [&str; 4] = [
    ".credentials.json",
    ".claude.json",
    "auth.json",
    "credentials.json",
];

const FL: Flavour = Flavour::Desktop;

/// A folder the pass copies from, and where its files go in the mirror.
#[derive(Clone, Debug)]
pub struct Source {
    pub root: PathBuf,
    pub prefix: &'static str,
}

/// The folders of 6.1, `file_history` for the rewind snapshots.
// Deferred: DEFERRED.md "History backup: Gemini CLI chats" (no Gemini
// folder is a source).
pub fn sources(env: &Env, file_history: bool) -> Vec<Source> {
    let s = |root: PathBuf, prefix| Source { root, prefix };
    let mut v = vec![
        s(env.claude.join("projects"), "claude/projects"),
        s(env.data().join("archive"), "chatq/archive"),
        s(env.codex.join("sessions"), "codex/sessions"),
        s(
            env.codex.join("archived_sessions"),
            "codex/archived_sessions",
        ),
    ];
    if file_history {
        v.push(s(env.claude.join("file-history"), "claude/file-history"));
    }
    v
}

fn is_login(name: &str) -> bool {
    LOGINS.iter().any(|l| l.eq_ignore_ascii_case(name))
}

/// Every file under `dir`, `rel` its path in the mirror: sorted, logins and
/// links left out.
pub fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(m) = fs::symlink_metadata(e.path()) else {
            continue;
        };
        if m.file_attributes() & REPARSE != 0 {
            continue;
        }
        let r = format!("{rel}/{name}");
        if m.is_dir() {
            walk(&e.path(), &r, out);
        } else if m.is_file() && !is_login(&name) {
            out.push((r, e.path()));
        }
    }
}

/// The components of a path, case-blind, for comparing folders that may not
/// exist.
fn parts(p: &Path) -> Vec<String> {
    p.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

/// Whether `inner` is `outer` or lies under it.
fn inside(inner: &Path, outer: &Path) -> bool {
    let (i, o) = (parts(inner), parts(outer));
    i.len() >= o.len() && i[..o.len()] == o[..]
}

/// A chat's identity, from its path in the mirror: provider, id and Claude's
/// project key.
fn chat_of(rel: &str) -> Option<(&'static str, String, Option<String>)> {
    let name = rel.rsplit('/').next()?;
    let p = Path::new(name);
    if !p.extension()?.eq_ignore_ascii_case("jsonl") {
        return None;
    }
    let id = p.file_stem()?.to_string_lossy().into_owned();
    let seg: Vec<&str> = rel.split('/').collect();
    match seg.as_slice() {
        ["claude", "projects", key, _] => Some(("claude", id, Some((*key).to_string()))),
        ["codex", "sessions" | "archived_sessions", .., _] => Some(("codex", id, None)),
        _ => None,
    }
}

/// The folder a Claude transcript names first, read from its head.
fn head_cwd(path: &Path) -> Option<String> {
    let mut buf = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(HEAD)
        .read_to_end(&mut buf)
        .ok()?;
    transcript::cwds(&String::from_utf8_lossy(&buf), FL)
        .into_iter()
        .next()
}

/// The chat's row from the mirror's copy; what an earlier pass knew is kept
/// while the copy has not changed, so a pass does not read every transcript
/// again for its title.
fn chat_row(dir: &Path, rel: &str, prev: Option<&Chat>) -> Option<Chat> {
    let (provider, id, key) = chat_of(rel)?;
    let path = dir.join(rel);
    let m = fs::metadata(&path).ok()?;
    let modified = mirror::iso(m.modified().map(mirror::millis).unwrap_or(0));
    let same = prev.filter(|p| p.bytes == m.len() && p.modified == modified);
    let (title, cwd) = match same {
        Some(p) => (p.title.clone(), p.cwd.clone()),
        None if provider == "claude" => (transcript::claude_title(&path, FL), head_cwd(&path)),
        None => (Some(id.clone()), None),
    };
    Some(Chat {
        provider: provider.to_string(),
        id,
        key,
        cwd,
        title,
        bytes: m.len(),
        modified,
        gone: None,
        file: rel.to_string(),
    })
}

fn refused(why: &str) -> Value {
    out::refused(why)
}

/// `backup run`: one pass, now.
pub fn run(env: &Env, sink: &mut dyn Sink) -> Value {
    run_at(env, sink, Utc::now())
}

/// A pass at `now` (the date names `.kept`'s folder and dates a chat found
/// gone). The outcome is `backedUp`, or `partly` with the files that could
/// not be copied, or `refused`.
pub fn run_at(env: &Env, sink: &mut dyn Sink, now: DateTime<Utc>) -> Value {
    let started = Instant::now();
    let choices = setupchoices::read(&env.setup_dir().join("choices.json"));
    let dir = super::mirror_dir(env, &choices);
    if !dir.is_absolute() {
        return refused(&format!(
            "the backup folder {} is not a full path",
            dir.display()
        ));
    }
    let srcs = sources(env, choices.history.file_history);
    for s in &srcs {
        if inside(&dir, &s.root) || inside(&s.root, &dir) {
            return refused(&format!(
                "the backup folder {} and {} lie one in the other",
                dir.display(),
                s.root.display()
            ));
        }
    }
    if let Err(e) = fs::create_dir_all(&dir) {
        return refused(&format!(
            "the backup folder {} cannot be made: {e}",
            dir.display()
        ));
    }
    let _lock = match fsx::try_lock(&dir.join(".backup.lock")) {
        Ok(f) => f,
        // a sharing or lock violation: another pass holds it
        Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) => {
            return refused("a backup pass is running");
        }
        Err(e) => {
            return refused(&format!(
                "the backup folder {} cannot be written: {e}",
                dir.display()
            ));
        }
    };
    let manifest = match Manifest::read(&dir) {
        Ok(m) => m,
        Err(e) => return refused(&e),
    };

    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for s in &srcs {
        walk(&s.root, s.prefix, &mut files);
    }
    let of = files.len() as u64;
    let today = now.format("%Y-%m-%d").to_string();
    let mut mir = Mirror::new(&dir, &today, manifest.kept.clone());
    let prev: HashMap<&str, &Chat> = manifest
        .chats
        .iter()
        .map(|c| (c.file.as_str(), c))
        .collect();

    let (mut copied, mut bytes) = (0u64, 0u64);
    let mut failed: Vec<Value> = Vec::new();
    let mut chats: Vec<Chat> = Vec::new();
    for (i, (rel, path)) in files.iter().enumerate() {
        match mir.file(rel, path) {
            Ok(done) => {
                match done {
                    Done::Copied(n) | Done::KeptOld(n) => {
                        copied += 1;
                        bytes += n;
                    }
                    _ => {}
                }
                if let Some(c) = chat_row(&dir, rel, prev.get(rel.as_str()).copied()) {
                    chats.push(c);
                }
            }
            Err(e) => {
                failed.push(json!({"path": rel, "why": e.to_string()}));
                // what an earlier pass knew of it stands
                if let Some(p) = prev.get(rel.as_str()) {
                    chats.push((*p).clone());
                }
            }
        }
        let done = i as u64 + 1;
        if done.is_multiple_of(PROGRESS_EVERY) || done == of {
            sink.emit(out::step("files", done, of));
        }
    }

    // a chat the sources no longer hold: the mirror's copy stays, and the
    // chat is marked with the date it was first missed. A source folder that
    // is not there at all (an unplugged drive) says nothing of its chats.
    let seen: HashSet<String> = chats.iter().map(|c| c.file.clone()).collect();
    for old in &manifest.chats {
        if seen.contains(&old.file) {
            continue;
        }
        let mut c = old.clone();
        let root_here = srcs
            .iter()
            .find(|s| old.file.starts_with(&format!("{}/", s.prefix)))
            .is_some_and(|s| s.root.is_dir());
        if root_here && c.gone.is_none() {
            c.gone = Some(today.clone());
        }
        chats.push(c);
    }
    chats.sort_by(|a, b| a.file.cmp(&b.file));
    let gone = chats.iter().filter(|c| c.gone.is_some()).count();

    let at = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let m = Manifest {
        last_pass: at.clone(),
        machine: std::env::var("COMPUTERNAME").unwrap_or_default(),
        home: env.home.to_string_lossy().into_owned(),
        chats,
        kept: mir.kept.clone(),
    };
    if let Err(e) = m.save(&dir) {
        failed.push(json!({"path": "backup.json", "why": e.to_string()}));
    }

    let took = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    let mut outcome = json!({
        "outcome": if failed.is_empty() { "backedUp" } else { "partly" },
        "dir": dir.to_string_lossy(),
        "copied": copied,
        "bytes": bytes,
        "kept": mir.kept_new,
        "gone": gone,
        "took": took,
    });
    if !failed.is_empty() {
        outcome["failed"] = Value::Array(failed);
    }
    // what the menu, the page and the host read: no read of the folder itself
    let last = json!({
        "at": at,
        "dir": dir.to_string_lossy(),
        "outcome": outcome["outcome"],
        "copied": copied,
        "bytes": bytes,
    });
    if let Ok(text) = serde_json::to_string_pretty(&last) {
        let _ = fsx::save_text(&env.setup_dir().join("backup-last.json"), &(text + "\n"));
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::out::Collect;
    use crate::maint::scratch;
    use chatq_core::setupchoices::{self, Choices};
    use chrono::TimeZone;
    use mirror::{from_millis, set_modified};

    const DAY1: (i32, u32, u32) = (2026, 12, 11);
    const DAY2: (i32, u32, u32) = (2026, 12, 12);
    const T0: i64 = 1_700_000_000_000;

    struct Fx {
        env: Env,
        dir: PathBuf,
    }

    fn fx(name: &str) -> Fx {
        let base = scratch("backup", name);
        let env = Env::under(&base.join("home"), &base.join("root"));
        let dir = env.backups_dir().join("history");
        Fx { env, dir }
    }

    fn day(d: (i32, u32, u32)) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(d.0, d.1, d.2, 11, 0, 0).unwrap()
    }

    impl Fx {
        fn transcript(&self, key: &str, id: &str) -> PathBuf {
            self.env
                .claude
                .join("projects")
                .join(key)
                .join(format!("{id}.jsonl"))
        }

        fn mirror(&self, rel: &str) -> PathBuf {
            self.dir.join(rel)
        }

        fn pass(&self, d: (i32, u32, u32)) -> Value {
            run_at(&self.env, &mut Collect::default(), day(d))
        }

        fn choose(&self, f: impl FnOnce(&mut Choices)) {
            setupchoices::update(&self.env.setup_dir().join("choices.json"), f).unwrap();
        }
    }

    fn put(p: &Path, bytes: &[u8], ms: i64) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
        set_modified(p, from_millis(ms)).unwrap();
    }

    fn mtime(p: &Path) -> i64 {
        mirror::millis(fs::metadata(p).unwrap().modified().unwrap())
    }

    fn kept_files(dir: &Path) -> Vec<String> {
        let mut v = Vec::new();
        walk(&dir.join(".kept"), ".kept", &mut v);
        v.into_iter().map(|(r, _)| r).collect()
    }

    const KEY: &str = "c---Workspace-app";
    const ID: &str = "1d4d530f-0000-4000-8000-000000000001";

    #[test]
    fn pass_copies_new_and_grown_files() {
        let f = fx("new-and-grown");
        let t = f.transcript(KEY, ID);
        put(&t, b"line one\n", T0);
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "backedUp", "{o}");
        assert_eq!(
            (o["copied"].as_u64(), o["bytes"].as_u64()),
            (Some(1), Some(9))
        );
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(fs::read(f.mirror(&rel)).unwrap(), b"line one\n");
        // it grows: an append has the same prefix, so it is copied over
        put(&t, b"line one\nline two\n", T0 + 60_000);
        let o = f.pass(DAY1);
        assert_eq!(
            (o["copied"].as_u64(), o["kept"].as_u64()),
            (Some(1), Some(0))
        );
        assert_eq!(fs::read(f.mirror(&rel)).unwrap(), b"line one\nline two\n");
        assert!(
            kept_files(&f.dir).is_empty(),
            "an append keeps nothing aside"
        );
    }

    #[test]
    fn pass_skips_same_size_and_time() {
        let f = fx("skips");
        put(&f.transcript(KEY, ID), b"abc", T0);
        assert_eq!(f.pass(DAY1)["copied"], 1);
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        let before = fs::metadata(f.mirror(&rel)).unwrap().modified().unwrap();
        let o = f.pass(DAY1);
        assert_eq!(
            (o["copied"].as_u64(), o["bytes"].as_u64()),
            (Some(0), Some(0))
        );
        assert_eq!(
            fs::metadata(f.mirror(&rel)).unwrap().modified().unwrap(),
            before
        );
    }

    #[test]
    fn a_shorter_transcript_is_kept_aside_never_over() {
        let f = fx("shorter");
        let t = f.transcript(KEY, ID);
        put(&t, b"one\ntwo\nthree\n", T0);
        f.pass(DAY1);
        // Claude compacts the chat: the source is now shorter
        put(&t, b"summary\n", T0 + 60_000);
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "backedUp", "{o}");
        assert_eq!(
            (o["copied"].as_u64(), o["kept"].as_u64()),
            (Some(0), Some(1))
        );
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(
            fs::read(f.mirror(&rel)).unwrap(),
            b"one\ntwo\nthree\n",
            "the longer copy stays"
        );
        assert_eq!(
            fs::read(f.mirror(&format!(".kept/2026-12-11/{rel}"))).unwrap(),
            b"summary\n"
        );
        let m = Manifest::read(&f.dir).unwrap();
        assert_eq!(m.kept.len(), 1);
        assert_eq!(m.kept[0].of, rel);
        assert_eq!(m.kept[0].why, "shorter in Claude");
        assert_eq!(m.kept[0].bytes, 8);
        assert_eq!(m.kept[0].sha256, fsx::sha256_hex(b"summary\n"));
    }

    #[test]
    fn a_still_shorter_transcript_is_kept_once_not_daily() {
        let f = fx("kept-once");
        let t = f.transcript(KEY, ID);
        put(&t, b"one\ntwo\nthree\n", T0);
        f.pass(DAY1);
        put(&t, b"summary\n", T0 + 60_000);
        assert_eq!(f.pass(DAY1)["kept"], 1);
        // the next day, the source as short and as it was: no new copy
        let o = f.pass(DAY2);
        assert_eq!(o["kept"], 0, "{o}");
        assert_eq!(kept_files(&f.dir).len(), 1);
        assert!(!f.dir.join(".kept/2026-12-12").exists());
        // changed, and shorter still: that is another version
        put(&t, b"sum\n", T0 + 120_000);
        assert_eq!(f.pass(DAY2)["kept"], 1);
        assert_eq!(kept_files(&f.dir).len(), 2);
        // and the same size with other bytes is another one too, not a match
        put(&t, b"mus\n", T0 + 180_000);
        assert_eq!(f.pass(DAY2)["kept"], 1);
        assert_eq!(Manifest::read(&f.dir).unwrap().kept.len(), 3);
        // the longer copy is still the mirror's
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(fs::read(f.mirror(&rel)).unwrap(), b"one\ntwo\nthree\n");
    }

    #[test]
    fn a_rewritten_larger_transcript_keeps_the_old_one_aside() {
        let f = fx("rewritten");
        let t = f.transcript(KEY, ID);
        put(&t, b"first draft\n", T0);
        f.pass(DAY1);
        // rewritten and longer: not an append
        put(&t, b"second draft, rewritten\n", T0 + 60_000);
        let o = f.pass(DAY1);
        assert_eq!(
            (o["copied"].as_u64(), o["kept"].as_u64()),
            (Some(1), Some(1))
        );
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(
            fs::read(f.mirror(&rel)).unwrap(),
            b"second draft, rewritten\n"
        );
        assert_eq!(
            fs::read(f.mirror(&format!(".kept/2026-12-11/{rel}"))).unwrap(),
            b"first draft\n"
        );
        let m = Manifest::read(&f.dir).unwrap();
        assert_eq!(m.kept[0].why, "rewritten in Claude");
        assert_eq!(m.kept[0].sha256, fsx::sha256_hex(b"first draft\n"));
        // a second rewrite the same day does not replace the first one kept
        put(&t, b"third draft, rewritten again\n", T0 + 120_000);
        f.pass(DAY1);
        let mut kept = kept_files(&f.dir);
        kept.sort();
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert_eq!(
            fs::read(f.mirror(&format!(".kept/2026-12-11/{rel}"))).unwrap(),
            b"first draft\n"
        );
    }

    #[test]
    fn a_same_size_newer_rewrite_keeps_the_old_one_aside() {
        let f = fx("same-size-rewrite");
        let t = f.transcript(KEY, ID);
        put(&t, b"AAAA\nBBBB\n", T0);
        f.pass(DAY1);
        put(&t, b"CCCC\nDDDD\n", T0 + 60_000);
        let o = f.pass(DAY1);
        assert_eq!(
            (o["copied"].as_u64(), o["kept"].as_u64()),
            (Some(1), Some(1))
        );
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(fs::read(f.mirror(&rel)).unwrap(), b"CCCC\nDDDD\n");
        assert_eq!(
            fs::read(f.mirror(&format!(".kept/2026-12-11/{rel}"))).unwrap(),
            b"AAAA\nBBBB\n"
        );
    }

    #[test]
    fn a_same_size_newer_equal_file_only_gets_its_time() {
        let f = fx("equal-newer");
        let t = f.transcript(KEY, ID);
        put(&t, b"same bytes\n", T0);
        f.pass(DAY1);
        // only the time moved (a touch, a sync tool)
        put(&t, b"same bytes\n", T0 + 3_600_000);
        let o = f.pass(DAY1);
        assert_eq!(
            (o["copied"].as_u64(), o["kept"].as_u64()),
            (Some(0), Some(0))
        );
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(mtime(&f.mirror(&rel)), T0 + 3_600_000);
        assert!(kept_files(&f.dir).is_empty());
    }

    #[test]
    fn fat_granularity_does_not_recopy() {
        let f = fx("fat");
        let t = f.transcript(KEY, ID);
        put(&t, b"abc", T0);
        f.pass(DAY1);
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        // a drive that keeps 2 s steps gives the copy a time 1 s off
        set_modified(&f.mirror(&rel), from_millis(T0 + 1_000)).unwrap();
        let o = f.pass(DAY1);
        assert_eq!(
            (o["copied"].as_u64(), o["kept"].as_u64()),
            (Some(0), Some(0))
        );
        // and 3 s off is a different time, read for what it is: equal bytes
        set_modified(&f.mirror(&rel), from_millis(T0 + 3_000)).unwrap();
        f.pass(DAY1);
        assert_eq!(mtime(&f.mirror(&rel)), T0, "only the time was put right");
        assert!(kept_files(&f.dir).is_empty());
    }

    #[test]
    fn mirror_copy_keeps_source_mtime() {
        let f = fx("mtime");
        put(&f.transcript(KEY, ID), b"abc", T0 + 123);
        put(
            &f.env
                .claude
                .join("projects")
                .join(KEY)
                .join("memory")
                .join("MEMORY.md"),
            b"m",
            T0 + 456_000,
        );
        f.pass(DAY1);
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(mtime(&f.mirror(&rel)), T0 + 123);
        assert_eq!(
            mtime(&f.mirror(&format!("claude/projects/{KEY}/memory/MEMORY.md"))),
            T0 + 456_000
        );
    }

    #[test]
    fn a_deleted_transcript_stays_and_is_marked_gone() {
        let f = fx("gone");
        let t = f.transcript(KEY, ID);
        put(&t, b"precious\n", T0);
        put(&f.transcript(KEY, "other"), b"x\n", T0);
        f.pass(DAY1);
        fs::remove_file(&t).unwrap();
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "backedUp", "{o}");
        assert_eq!(o["gone"], 1);
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(fs::read(f.mirror(&rel)).unwrap(), b"precious\n");
        let m = Manifest::read(&f.dir).unwrap();
        let c = m.chats.iter().find(|c| c.id == ID).unwrap();
        assert_eq!(c.gone.as_deref(), Some("2026-12-11"));
        assert!(
            m.chats
                .iter()
                .find(|c| c.id == "other")
                .unwrap()
                .gone
                .is_none()
        );
        // the date is the first day it was missed, not the latest
        let o = f.pass(DAY2);
        assert_eq!(o["gone"], 1);
        let m = Manifest::read(&f.dir).unwrap();
        assert_eq!(
            m.chats.iter().find(|c| c.id == ID).unwrap().gone.as_deref(),
            Some("2026-12-11")
        );
        // it comes back: no longer gone
        put(&t, b"precious\nand more\n", T0 + 60_000);
        let o = f.pass(DAY2);
        assert_eq!(o["gone"], 0);
        let m = Manifest::read(&f.dir).unwrap();
        assert!(m.chats.iter().find(|c| c.id == ID).unwrap().gone.is_none());
    }

    #[test]
    fn a_source_folder_that_is_not_there_marks_nothing_gone() {
        let f = fx("unplugged");
        put(&f.transcript(KEY, ID), b"x\n", T0);
        f.pass(DAY1);
        fs::remove_dir_all(f.env.claude.join("projects")).unwrap();
        let o = f.pass(DAY2);
        assert_eq!(o["gone"], 0, "{o}");
    }

    #[test]
    fn pass_takes_leftover_folders_memory_archive_and_codex() {
        let f = fx("leftovers");
        let proj = f.env.claude.join("projects").join(KEY);
        put(&proj.join(format!("{ID}.jsonl")), b"t\n", T0);
        put(
            &proj.join(ID).join("subagents").join("agent-1.jsonl"),
            b"s\n",
            T0,
        );
        put(
            &proj.join(ID).join("tool-results").join("r.txt"),
            b"r\n",
            T0,
        );
        put(&proj.join(ID).join("workflows").join("w.json"), b"{}", T0);
        put(&proj.join("memory").join("MEMORY.md"), b"- a\n", T0);
        put(
            &f.env
                .data()
                .join("archive")
                .join("chat-1")
                .join("manifest.json"),
            b"{}",
            T0,
        );
        put(
            &f.env
                .codex
                .join("sessions/2026/12/11/rollout-2026-12-11T10-00-00-abc.jsonl"),
            b"{\"type\":\"x\"}\n",
            T0,
        );
        put(
            &f.env.codex.join("archived_sessions/rollout-old.jsonl"),
            b"{}\n",
            T0,
        );
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "backedUp", "{o}");
        for rel in [
            format!("claude/projects/{KEY}/{ID}.jsonl"),
            format!("claude/projects/{KEY}/{ID}/subagents/agent-1.jsonl"),
            format!("claude/projects/{KEY}/{ID}/tool-results/r.txt"),
            format!("claude/projects/{KEY}/{ID}/workflows/w.json"),
            format!("claude/projects/{KEY}/memory/MEMORY.md"),
            "chatq/archive/chat-1/manifest.json".to_string(),
            "codex/sessions/2026/12/11/rollout-2026-12-11T10-00-00-abc.jsonl".to_string(),
            "codex/archived_sessions/rollout-old.jsonl".to_string(),
        ] {
            assert!(f.mirror(&rel).is_file(), "{rel}");
        }
        assert_eq!(o["copied"], 8);
        // only the transcripts and the Codex sessions are chats: a subagent's
        // file is not
        let m = Manifest::read(&f.dir).unwrap();
        let ids: Vec<(&str, &str)> = m
            .chats
            .iter()
            .map(|c| (c.provider.as_str(), c.id.as_str()))
            .collect();
        // in the order of their paths in the mirror
        assert_eq!(
            ids,
            [
                ("claude", ID),
                ("codex", "rollout-old"),
                ("codex", "rollout-2026-12-11T10-00-00-abc")
            ]
        );
    }

    #[test]
    fn file_history_only_when_chosen() {
        let f = fx("file-history");
        put(
            &f.env
                .claude
                .join("file-history")
                .join("sess")
                .join("abc@v1"),
            b"snap",
            T0,
        );
        put(&f.transcript(KEY, ID), b"t\n", T0);
        f.pass(DAY1);
        assert!(!f.mirror("claude/file-history").exists());
        f.choose(|c| c.history.file_history = true);
        let o = f.pass(DAY1);
        assert_eq!(o["copied"], 1, "{o}");
        assert_eq!(
            fs::read(f.mirror("claude/file-history/sess/abc@v1")).unwrap(),
            b"snap"
        );
    }

    #[test]
    fn pass_never_copies_logins() {
        let f = fx("logins");
        f.choose(|c| c.history.file_history = true);
        // the files named by 6.1, and the same names where a walk could meet them
        put(
            &f.env.claude.join(".credentials.json"),
            b"{\"token\":1}",
            T0,
        );
        put(&f.env.home.join(".claude.json"), b"{\"oauth\":1}", T0);
        put(&f.env.codex.join("auth.json"), b"{\"key\":1}", T0);
        let proj = f.env.claude.join("projects").join(KEY);
        put(&proj.join(".credentials.json"), b"x", T0);
        put(
            &proj.join(ID).join("tool-results").join("auth.json"),
            b"x",
            T0,
        );
        put(&proj.join("memory").join(".claude.json"), b"x", T0);
        put(
            &f.env
                .claude
                .join("file-history")
                .join("s")
                .join("credentials.json"),
            b"x",
            T0,
        );
        put(&f.env.codex.join("sessions").join("auth.json"), b"x", T0);
        put(
            &f.env
                .data()
                .join("archive")
                .join("a")
                .join(".CREDENTIALS.JSON"),
            b"x",
            T0,
        );
        put(&proj.join(format!("{ID}.jsonl")), b"t\n", T0);
        let o = f.pass(DAY1);
        assert_eq!(o["copied"], 1, "only the transcript: {o}");
        let mut all = Vec::new();
        walk(&f.dir, "", &mut all);
        for (rel, _) in &all {
            let name = rel.rsplit('/').next().unwrap().to_lowercase();
            assert!(
                ![
                    ".credentials.json",
                    ".claude.json",
                    "auth.json",
                    "credentials.json"
                ]
                .contains(&name.as_str()),
                "{rel}"
            );
        }
    }

    #[test]
    fn a_file_held_open_for_writing_is_copied_as_it_stands() {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        let f = fx("held");
        let t = f.transcript(KEY, ID);
        put(&t, b"first\n", T0);
        // Claude has it open to append, sharing read and write, not delete
        let mut w = fs::OpenOptions::new()
            .append(true)
            .share_mode(3)
            .open(&t)
            .unwrap();
        w.write_all(b"second\n").unwrap();
        w.flush().unwrap();
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "backedUp", "{o}");
        let rel = format!("claude/projects/{KEY}/{ID}.jsonl");
        assert_eq!(fs::read(f.mirror(&rel)).unwrap(), b"first\nsecond\n");
        // the next pass takes the rest
        w.write_all(b"third\n").unwrap();
        w.flush().unwrap();
        f.pass(DAY1);
        assert_eq!(fs::read(f.mirror(&rel)).unwrap(), b"first\nsecond\nthird\n");
    }

    #[test]
    fn a_second_pass_is_refused_while_one_runs() {
        let f = fx("lock");
        put(&f.transcript(KEY, ID), b"t\n", T0);
        fs::create_dir_all(&f.dir).unwrap();
        let held = fsx::try_lock(&f.dir.join(".backup.lock")).unwrap();
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(
            o["error"]
                .as_str()
                .unwrap()
                .contains("a backup pass is running")
        );
        assert!(
            !f.mirror(&format!("claude/projects/{KEY}/{ID}.jsonl"))
                .exists()
        );
        drop(held);
        assert_eq!(f.pass(DAY1)["outcome"], "backedUp");
    }

    #[test]
    fn mirror_manifest_lists_id_title_project_and_size() {
        let f = fx("manifest");
        let t = f.transcript(KEY, ID);
        let body = "{\"type\":\"user\",\"cwd\":\"c:\\\\_Workspace\\\\app\",\"message\":\"hi\"}\n\
             {\"type\":\"ai-title\",\"aiTitle\":\"Fix the build\"}\n";
        put(&t, body.as_bytes(), T0);
        put(
            &f.env.codex.join("sessions/2026/12/11/rollout-abc.jsonl"),
            b"{}\n",
            T0,
        );
        f.pass(DAY1);
        let text = fs::read_to_string(f.dir.join("backup.json")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["format"], 1);
        assert_eq!(v["lastPass"], "2026-12-11T11:00:00Z");
        assert_eq!(v["home"], f.env.home.to_string_lossy().as_ref());
        let claude = &v["chats"][0];
        assert_eq!(claude["provider"], "claude");
        assert_eq!(claude["id"], ID);
        assert_eq!(claude["key"], KEY);
        assert_eq!(claude["cwd"], r"c:\_Workspace\app");
        assert_eq!(claude["title"], "Fix the build");
        assert_eq!(claude["bytes"], body.len());
        assert_eq!(claude["modified"], mirror::iso(T0));
        assert!(claude["gone"].is_null());
        assert_eq!(claude["file"], format!("claude/projects/{KEY}/{ID}.jsonl"));
        // Codex by its session file's name
        let codex = &v["chats"][1];
        assert_eq!(codex["provider"], "codex");
        assert_eq!(codex["id"], "rollout-abc");
        assert_eq!(codex["title"], "rollout-abc");
        assert!(codex["key"].is_null());
        // and what the menu reads, without a look at the folder
        let last: Value = serde_json::from_str(
            &fs::read_to_string(f.env.setup_dir().join("backup-last.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(last["at"], "2026-12-11T11:00:00Z");
        assert_eq!(last["dir"], f.dir.to_string_lossy().as_ref());
        assert_eq!(last["outcome"], "backedUp");
        assert_eq!(last["copied"], 2);
    }

    #[test]
    fn a_title_is_not_read_again_while_the_copy_is_unchanged() {
        let f = fx("title-kept");
        put(&f.transcript(KEY, ID), b"{\"aiTitle\":\"One\"}\n", T0);
        f.pass(DAY1);
        // the manifest's title is what a later pass keeps while nothing changed
        let mut m = Manifest::read(&f.dir).unwrap();
        m.chats[0].title = Some("Renamed by hand".into());
        m.save(&f.dir).unwrap();
        f.pass(DAY2);
        assert_eq!(
            Manifest::read(&f.dir).unwrap().chats[0].title.as_deref(),
            Some("Renamed by hand")
        );
    }

    #[test]
    fn a_folder_inside_what_it_copies_is_refused() {
        let f = fx("overlap");
        put(&f.transcript(KEY, ID), b"t\n", T0);
        let inside_projects = f.env.claude.join("projects").join("mirror");
        f.choose(|c| c.history.dir = inside_projects.to_string_lossy().into_owned());
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(!inside_projects.exists());
        // the other way round: the mirror above a source
        f.choose(|c| c.history.dir = f.env.claude.to_string_lossy().into_owned());
        assert_eq!(f.pass(DAY1)["outcome"], "refused");
        // a relative folder is not a place
        f.choose(|c| c.history.dir = "backups".into());
        assert_eq!(f.pass(DAY1)["outcome"], "refused");
    }

    #[test]
    fn a_picked_folder_takes_the_pass_and_the_default_is_left_alone() {
        let f = fx("picked");
        put(&f.transcript(KEY, ID), b"t\n", T0);
        let picked = f.env.root.join("elsewhere").join("history");
        f.choose(|c| c.history.dir = picked.to_string_lossy().into_owned());
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "backedUp", "{o}");
        assert_eq!(o["dir"], picked.to_string_lossy().as_ref());
        assert!(
            picked
                .join(format!("claude/projects/{KEY}/{ID}.jsonl"))
                .is_file()
        );
        assert!(!f.dir.exists());
    }

    #[test]
    fn a_file_that_cannot_be_read_is_listed_and_the_rest_goes_on() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = fx("partly");
        put(&f.transcript(KEY, "a-held"), b"x\n", T0);
        put(&f.transcript(KEY, "b-fine"), b"y\n", T0);
        // held with no sharing at all: it cannot be opened
        let _hold = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(f.transcript(KEY, "a-held"))
            .unwrap();
        let o = f.pass(DAY1);
        assert_eq!(o["outcome"], "partly", "{o}");
        assert_eq!(o["copied"], 1);
        assert_eq!(
            o["failed"][0]["path"],
            format!("claude/projects/{KEY}/a-held.jsonl")
        );
        assert_eq!(out::exit_code(&o), 6);
        assert!(
            f.mirror(&format!("claude/projects/{KEY}/b-fine.jsonl"))
                .is_file()
        );
    }

    #[test]
    fn progress_lines_end_with_the_outcome() {
        let f = fx("progress");
        put(&f.transcript(KEY, ID), b"t\n", T0);
        let mut c = Collect::default();
        let o = run_at(&f.env, &mut c, day(DAY1));
        assert_eq!(c.0.len(), 1);
        assert_eq!(c.0[0], out::step("files", 1, 1));
        assert_eq!(o["outcome"], "backedUp");
    }
}
