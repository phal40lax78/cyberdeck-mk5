//! What the running chats did, read off their records: the snapshot's
//! `pickups` (a commit, a push, a file made or deleted, a package installed,
//! a write outside the chat's folder) and a chat row's `sameFile`, another
//! running chat editing the same file. Rust only, as [crate::daemons] and the
//! card's Rust-only fields are: the PowerShell collector has neither.
//!
//! Each provider writes its record its own way; a dialect ([claude], [codex],
//! [agy], [copilot]) turns a line into the calls that ended on it, and what a
//! call is news of is said once, here, for them all.
//!
//! Each record and agent file is read forward from where it was left
//! ([crate::background::read_new]), its place kept in memory alone, so a
//! restart reads again: the log from the host's start, the warning from each
//! chat's process start. A call counts once its result has come back without
//! an error; nothing is guessed from a call alone.
//!
//! A command starts in the folder its own line names. What the chat's
//! repository ignores is no news, and another worktree of it is not outside;
//! both are read from the disk, no git run.
//!
//! Deferred: DEFERRED.md "What the pickup log and the same-file mark do not see"

use crate::background::{read_new, session_dir};
use crate::live_chats::{Dialect, Live};
use crate::types::{CiMap, Env, Pass};
use chatq_core::cmdread::{
    Dir, Places, Removed, Word, dry_run, force_push, full, git_sub, installed, moved, program,
    rehearsal, removed, repository, statements, under,
};
use chatq_core::redact::{hide_secrets, hide_secrets_in_talk};
use chatq_core::time::{Flavour, Instant, Zone, date_of_in};
use chrono::NaiveDateTime;
use regex::Regex;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

mod agy;
mod claude;
mod codex;
mod copilot;

/// the most read in one pass, over every file together
const BUDGET: u64 = 8 * 1024 * 1024;
/// a longer transcript is begun this far from its end
const BACK: u64 = 64 * 1024 * 1024;
/// a subagents tree is listed anew when a folder of it changed, and this
/// often whatever they say
const LIST_MS: i64 = 10_000;
/// an agent file that grew within this is looked at every pass
const HOT_MS: i64 = 60_000;
/// an edit older than this warns no more
const EDIT_MS: i64 = 2 * 60 * 60 * 1000;
/// the log's length
const KEPT: usize = 12;
/// the most characters of a `what`
const WHAT: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    Committed,
    Pushed,
    ForcePushed,
    Created,
    Deleted,
    Installed,
    Outside,
}

impl Verb {
    fn word(self) -> &'static str {
        match self {
            Verb::Committed => "committed",
            Verb::Pushed => "pushed",
            Verb::ForcePushed => "forcePushed",
            Verb::Created => "created",
            Verb::Deleted => "deleted",
            Verb::Installed => "installed",
            Verb::Outside => "outside",
        }
    }

    fn red(self) -> bool {
        matches!(
            self,
            Verb::ForcePushed | Verb::Deleted | Verb::Installed | Verb::Outside
        )
    }
}

#[derive(Clone, Debug)]
struct Pickup {
    id: String,
    /// its chat's; the row's key is worked out at the stamp
    sid: String,
    verb: Verb,
    what: String,
    at: i64,
}

/// The reader's state, in [crate::types::Ctx]. In memory alone.
#[derive(Default)]
pub struct Feed {
    /// the host's start, epoch ms; None: nothing is read (the shadow's pass)
    pub start: Option<i64>,
    chats: CiMap<Chat>,
    /// oldest first, [KEPT] at most; a chat's end takes none of it away
    log: Vec<Pickup>,
    known: Known,
    /// the system's temporary folder, stood in for by the tests, whose own
    /// files may lie under it; None: the system's
    temp: Option<PathBuf>,
}

/// A file being read forward.
#[derive(Default)]
struct Tail {
    offset: u64,
    /// its length and last write at the last look
    len: u64,
    mtime: Option<SystemTime>,
    begun: bool,
    /// when it last grew ([Pass::mono_ms])
    grew: i64,
    /// Antigravity's calls waiting in this file
    asked: agy::Asked,
}

impl Tail {
    fn look(&mut self, path: &Path, mono: i64) {
        let Ok(md) = fs::metadata(path) else { return };
        if md.len() != self.len {
            self.grew = mono;
        }
        self.len = md.len();
        self.mtime = md.modified().ok();
    }
}

/// A call whose end is still to come.
enum Call {
    Shell {
        command: String,
        ps: bool,
        /// the folder the shell was in then, else the chat's
        from: String,
    },
    Files {
        files: Vec<(String, Change)>,
        from: String,
    },
}

/// What a dialect keeps between a chat's lines.
#[derive(Default)]
struct Open {
    /// by the call's id
    calls: HashMap<String, Call>,
    /// Commands gone on in the background, each with its call's id: by their
    /// task's id (Antigravity) or their shell's (Copilot)
    tasks: HashMap<String, (String, Call)>,
    /// Codex's scripts, each with the commands it runs, None for one that
    /// cannot be read
    scripts: HashMap<String, Vec<Option<Call>>>,
    /// Codex's record tells each command as an item, so no script is read
    items: bool,
}

/// What a file tool did to a file. A move is one removed and one made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Made,
    Edited,
    Removed,
}

/// What a call that ended well did, in no provider's own words.
enum Done {
    /// a shell command that exited 0
    Shell {
        command: String,
        ps: bool,
        /// Claude's `gitOperation`; null for the rest
        op: Value,
        output: String,
        from: String,
    },
    /// a shell command whose exit is not known: a commit and a push alone
    /// count, by git's own line in the output
    Git {
        command: String,
        ps: bool,
        output: String,
        from: String,
    },
    File {
        path: String,
        from: String,
        change: Change,
    },
}

/// A call's end: its id, when, and what it did.
struct Event {
    id: String,
    at: Instant,
    done: Vec<Done>,
}

/// A line as a dialect takes it.
struct Line<'a> {
    o: &'a Value,
    /// the chat's id, the file the line is in and the chat's folder
    sid: &'a str,
    path: &'a Path,
    cwd: &'a str,
    env: &'a Env,
}

impl Line<'_> {
    /// The instant the line's `field` names.
    fn at(&self, field: &str) -> Option<Instant> {
        date_of_in(self.o.get(field), self.env.fl, self.env.zone)
    }
}

struct Chat {
    dialect: Dialect,
    path: PathBuf,
    cwd: String,
    /// [Live::title]
    title: String,
    /// the git top of `cwd`, by its `.git`
    top: Option<String>,
    /// the process's start, local wall-clock time
    since: NaiveDateTime,
    main: Tail,
    agents: BTreeMap<PathBuf, Tail>,
    /// the subagents folders and when each last changed
    folders: Vec<(PathBuf, Option<SystemTime>)>,
    listed: Option<i64>,
    open: Open,
    seen: HashSet<String>,
    /// by the lower-case full path: its last edit, and the file's name
    edits: HashMap<String, (Instant, String)>,
    commit: Option<Instant>,
    outside: HashSet<String>,
}

impl Chat {
    fn new(dialect: Dialect, path: PathBuf, cwd: String, since: NaiveDateTime) -> Chat {
        Chat {
            dialect,
            path,
            top: git_top(&cwd),
            cwd,
            title: String::new(),
            since,
            main: Tail::default(),
            agents: BTreeMap::new(),
            folders: Vec::new(),
            listed: None,
            open: Open::default(),
            seen: HashSet::new(),
            edits: HashMap::new(),
            commit: None,
            outside: HashSet::new(),
        }
    }

    /// The sub-agents' files the chat's list names.
    fn look_others(&mut self, others: &[PathBuf], mono: i64) {
        self.agents.retain(|p, _| others.contains(p));
        for p in others {
            self.agents.entry(p.clone()).or_default().look(p, mono);
        }
    }

    /// The agent files listed anew when a folder changed or [LIST_MS] has
    /// gone by; else only the ones lately growing are looked at.
    fn look_agents(&mut self, mono: i64) {
        let moved = self.folders.iter().any(|(d, t)| changed_at(d) != *t);
        if moved || self.listed.is_none_or(|at| mono - at >= LIST_MS) {
            self.listed = Some(mono);
            self.folders.clear();
            let root = session_dir(&self.path).join("subagents");
            let mut files = Vec::new();
            list(&root, 0, &mut self.folders, &mut files);
            self.agents.retain(|p, _| files.contains(p));
            for p in files {
                self.agents.entry(p.clone()).or_default().look(&p, mono);
            }
        } else {
            for (p, t) in &mut self.agents {
                if mono - t.grew < HOT_MS {
                    t.look(p, mono);
                }
            }
        }
    }
}

fn changed_at(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).ok()?.modified().ok()
}

/// `agent-*.jsonl` under `dir`, a workflow's folders too.
fn list(
    dir: &Path,
    depth: u8,
    folders: &mut Vec<(PathBuf, Option<SystemTime>)>,
    files: &mut Vec<PathBuf>,
) {
    // taken before the listing: a file made meanwhile moves it again
    folders.push((dir.to_path_buf(), changed_at(dir)));
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if depth < 3 {
                list(&e.path(), depth + 1, folders, files);
            }
        } else if name.starts_with("agent-") && name.ends_with(".jsonl") {
            files.push(e.path());
        }
    }
}

fn git_top(cwd: &str) -> Option<String> {
    if cwd.is_empty() {
        return None;
    }
    Path::new(cwd)
        .ancestors()
        .find(|p| p.join(".git").exists())
        .map(|p| p.to_string_lossy().into_owned())
}

/// What the folders on disk say, kept in memory.
#[derive(Default)]
struct Known {
    /// by folder: its worktree's top, and the repository that is one of
    trees: HashMap<String, Option<(String, String)>>,
    /// by a worktree's top
    ignores: HashMap<String, Ignore>,
}

/// A `.gitignore` as last read.
#[derive(Default)]
struct Ignore {
    changed: Option<SystemTime>,
    /// each folder name, and whether it is the top's alone
    names: Vec<(bool, String)>,
}

impl Known {
    fn tree(&mut self, folder: &str) -> Option<(String, String)> {
        // an empty path would be looked for from the process's own folder
        if folder.is_empty() {
            return None;
        }
        self.trees
            .entry(folder.to_lowercase())
            .or_insert_with(|| {
                let top = Path::new(folder)
                    .ancestors()
                    .find(|p| p.join(".git").exists())?;
                let text = full("", "", &top.to_string_lossy());
                let repo = repository(top, &text);
                Some((text, repo))
            })
            .clone()
    }

    /// Whether `path` is in a folder the `.gitignore` at `top` names.
    fn ignored(&mut self, top: &str, path: &str) -> bool {
        let Some(rest) = under(path, top) else {
            return false;
        };
        let file = Path::new(top).join(".gitignore");
        let at = changed_at(&file);
        let read = self.ignores.entry(top.to_lowercase()).or_default();
        if read.changed != at {
            read.changed = at;
            read.names = ignore_names(&fs::read_to_string(&file).unwrap_or_default());
        }
        let mut folders: Vec<String> = rest.split('/').map(str::to_lowercase).collect();
        // the file's own name is no folder
        folders.pop();
        read.names.iter().any(|(at_top, name)| {
            let deep = if *at_top { 1 } else { folders.len() };
            folders.iter().take(deep).any(|f| f == name)
        })
    }
}

/// A `.gitignore`'s plain folder names, each with whether it is the top's
/// alone (`/x`). Wildcards, negations and longer paths are passed over.
fn ignore_names(text: &str) -> Vec<(bool, String)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.starts_with(['#', '!']))
        .filter_map(|l| {
            let name = l.trim_matches('/');
            (!name.is_empty() && !name.contains(['/', '*', '?', '[', '\\']))
                .then(|| (l.starts_with('/'), name.to_lowercase()))
        })
        .collect()
}

/// The places of the collector's `env`, `temp` the system's temporary folder.
fn places_of(env: &Env, temp: PathBuf) -> Places {
    let text = |p: PathBuf| full("", "", &p.to_string_lossy());
    let home = text(env.user_home.clone());
    Places {
        temp: vec![
            text(temp),
            text(env.user_home.join("AppData/Local/Temp")),
            "/tmp".into(),
        ],
        own: vec![
            text(env.claude_home.join("projects")),
            text(env.claude_home.join("plans")),
            text(env.user_home.join(".gemini/antigravity-cli/brain")),
            text(env.user_home.join(".gemini/antigravity/brain")),
            text(env.copilot_home.join("session-state")),
        ],
        home,
    }
}

/// One line, whitespace squeezed, secrets hidden, [WHAT] characters at most.
/// A `path` keeps its end, from a folder's start: the file's name is there.
/// A commit's subject is talk: in "fix session expiry" nothing is a secret.
fn shown(text: &str, verb: Verb, fl: Flavour) -> String {
    let path = matches!(verb, Verb::Created | Verb::Deleted | Verb::Outside);
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // [more]'s count is no value of a name that ends in a key word
    let count = one
        .rfind(" +")
        .filter(|&i| verb != Verb::Committed && one[i + 2..].parse::<u32>().is_ok());
    let (named, count) = one.split_at(count.unwrap_or(one.len()));
    let one = match verb {
        Verb::Committed => hide_secrets_in_talk(named, fl),
        _ => hide_secrets(named, fl) + count,
    };
    let over = one.chars().count().saturating_sub(WHAT);
    if !path || over == 0 {
        return one.chars().take(WHAT).collect();
    }
    let end: String = one.chars().skip(over).collect();
    match end.split_once('/') {
        Some((_, rest)) if !rest.is_empty() => rest.to_string(),
        _ => end,
    }
}

/// `-m`'s first line: `-m x`, `-am x`, `-mx`, `--message=x`, a heredoc.
fn message(args: &[Word]) -> Option<String> {
    let mut it = args.iter();
    while let Some(w) = it.next() {
        let t = w.text.as_str();
        if t == "--" {
            break;
        }
        let (value, rest) = if t == "--message" {
            (it.next(), None)
        } else if let Some(v) = t.strip_prefix("--message=") {
            (Some(w), Some(v))
        } else if let Some(cluster) = t.strip_prefix('-').filter(|c| !c.starts_with('-'))
            && let Some(at) = cluster.find('m')
            && cluster[..at].chars().all(|c| c.is_ascii_alphabetic())
        {
            match &cluster[at + 1..] {
                "" => (it.next(), None),
                v => (Some(w), Some(v)),
            }
        } else {
            continue;
        };
        let value = value?;
        let text = match &value.doc {
            Some(d) => d.as_str(),
            None if value.dynamic => return None,
            None => rest.unwrap_or(&value.text),
        };
        return text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(str::to_string);
    }
    None
}

/// `-q`, alone or before a cluster's value: git prints no line of its own.
fn quiet(args: &[Word]) -> bool {
    args.iter().any(|w| {
        let t = w.text.as_str();
        t == "--quiet"
            || t.strip_prefix('-').is_some_and(|c| {
                !c.starts_with('-') && c.chars().take_while(|&c| c != 'm').any(|c| c == 'q')
            })
    })
}

/// Words git or the shell say when it did not happen, for a call that
/// succeeded all the same (`;`, a pipe). Only where a line of theirs starts:
/// a commit's subject may hold any of them.
fn refused(output: &str) -> bool {
    output.lines().any(|line| {
        let mut l = line.trim_start();
        // a server's, PowerShell 5.1's, and a refused ref's mark
        for lead in ["remote: ", "git : ", "! "] {
            l = l.strip_prefix(lead).unwrap_or(l).trim_start();
        }
        [
            "fatal:",
            "error:",
            "[rejected]",
            "[remote rejected]",
            "nothing to commit",
            "nothing added to commit",
            "no changes added to commit",
            "Aborting",
        ]
        .iter()
        .any(|w| l.starts_with(w))
    })
}

/// Whether the call printed nothing at all, the tool's own word for that
/// aside.
fn blank(output: &str) -> bool {
    output.lines().all(|l| {
        let l = l.trim();
        l.is_empty() || (l.starts_with('(') && l.ends_with(" completed with no output)"))
    })
}

/// The branch a push's own words name: the last refspec's far side, "" when
/// none says (a bare push, `HEAD`).
fn pushed_to(args: &[Word]) -> String {
    let plain: Vec<&Word> = args.iter().filter(|w| !w.text.starts_with('-')).collect();
    let Some(w) = plain.get(1..).and_then(<[_]>::last) else {
        return String::new();
    };
    let to = w.text.rsplit(':').next().unwrap_or_default();
    let to = to.trim_start_matches('+').trim_start_matches("refs/heads/");
    if w.dynamic || to == "HEAD" {
        return String::new();
    }
    to.to_string()
}

/// The remote branches a push takes away: what `--delete` names, or each
/// refspec with nothing before its `:`.
fn pushed_away(args: &[Word]) -> Vec<String> {
    let all = args.iter().any(|w| {
        let t = w.text.as_str();
        t == "--delete"
            || t.strip_prefix('-')
                .is_some_and(|c| !c.starts_with('-') && c.contains('d'))
    });
    args.iter()
        .filter(|w| !w.text.starts_with('-'))
        .skip(1)
        .filter_map(|w| {
            let to = match w.text.strip_prefix(':') {
                Some(to) if !to.is_empty() => to,
                _ if all => &w.text,
                _ => return None,
            };
            let to = to.trim_start_matches("refs/heads/");
            Some(if w.dynamic {
                String::new()
            } else {
                to.to_string()
            })
        })
        .collect()
}

fn more(first: &str, n: usize) -> String {
    match n {
        0 | 1 => first.to_string(),
        n => format!("{first} +{}", n - 1),
    }
}

// ---- results ------------------------------------------------------------

static COMMIT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\[[^\]\r\n]+ [0-9a-f]{7,40}\] ([^\r\n]+)").expect("commit line regex")
});
static PUSH_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^ *[-+* =]? *(?:\[deleted\] +(\S+)|(?:[0-9a-f]+\.\.\.?[0-9a-f]+|\[new (?:branch|tag)\]) +\S+ +-> +(\S+)( \(forced update\))?)",
    )
    .expect("push line regex")
});

/// The push's own line in `output`: from its `To ` line on, as a pull before
/// it prints a fetch's lines of the same shape, and up to a fetch after it.
/// With no `To ` line (`| tail -1`, PowerShell 5.1's `git : To`) the whole of
/// it, a fetch's lines passed over: by their `From` block, and by their
/// remote-tracking names.
fn push_line(output: &str) -> Option<regex::Captures<'_>> {
    let told = if output.starts_with("To ") {
        Some(0)
    } else {
        output.find("\nTo ")
    };
    if let Some(from) = told {
        let block = &output[from..];
        let end = block.find("\nFrom ").unwrap_or(block.len());
        return PUSH_LINE.captures(&block[..end]);
    }
    fn to<'a>(c: &regex::Captures<'a>) -> &'a str {
        c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str())
    }
    let mut remotes = vec!["origin"];
    let mut rest = Vec::new();
    let mut fetched = false;
    for line in output.lines() {
        if line.starts_with("From ") || line.starts_with("git : From ") {
            fetched = true;
        } else if fetched && line.starts_with(' ') {
            let named = PUSH_LINE.captures(line).map(|c| to(&c));
            remotes.extend(named.and_then(|t| t.split_once('/')).map(|(r, _)| r));
        } else {
            fetched = false;
            rest.push(line);
        }
    }
    rest.into_iter()
        .filter_map(|l| PUSH_LINE.captures(l))
        .find(|c| {
            let t = to(c);
            // `(none)`: what a pruning fetch took away
            t != "(none)"
                && !t.starts_with("refs/remotes/")
                && !t.split_once('/').is_some_and(|(r, _)| remotes.contains(&r))
        })
}

/// What a shell call that succeeded did, in the statements' order. A commit
/// and a push are taken on the result's word - its `gitOperation`, else, as an
/// agent's transcript has none, git's own lines in the output. A `-q` one
/// prints neither, so the call's success is its word, unless it may not have
/// run at all. It starts in `from`; paths are named from the chat's `cwd`.
fn shell(
    command: &str,
    ps: bool,
    op: &Value,
    output: &str,
    cwd: &str,
    from: &str,
    places: &Places,
) -> Vec<(Verb, String)> {
    let parsed = statements(command, ps);
    let (mut commit, mut push) = (None, None);
    // the quiet ones, which only the call's success tells of
    let (mut quiet_commit, mut quiet_push) = (false, None);
    let mut quiet_away = Vec::new();
    let mut rehearsed = false;
    // whether each may not have run: behind a `||` or in an `if`
    let (mut commit_maybe, mut push_maybe) = (false, false);
    // the brackets open; where a `||` stood, and whether a statement came
    // since; a shell's `if`s; PowerShell's braces, and whether the next is an
    // `if`'s
    let mut depth = 0i32;
    let (mut or, mut or_ran) = (None, false);
    let (mut ifs, mut braces, mut branch) = (0u32, Vec::new(), false);
    let mut gone = Removed::default();
    let mut packages: Vec<String> = Vec::new();
    // where in the command each kind first stands
    let mut at = [usize::MAX; 4];
    // the folder as the command's `cd`s leave it, those `pushd` left, and
    // those the open subshells will go back to
    let mut dir: Dir = Some(from.to_string());
    let (mut pushed_dirs, mut outer) = (Vec::new(), Vec::new());
    for (n, words) in parsed.iter().enumerate() {
        if let Some(w) = words.first().filter(|w| w.mark) {
            match w.text.as_str() {
                "(" => {
                    depth += 1;
                    outer.push(dir.clone());
                }
                ")" => {
                    depth -= 1;
                    if let Some(back) = outer.pop() {
                        dir = back;
                    }
                }
                "{" => {
                    depth += 1;
                    braces.push(std::mem::take(&mut branch));
                }
                "}" => {
                    depth -= 1;
                    braces.pop();
                }
                "||" => (or, or_ran) = (Some(depth), false),
                // the list the `||` stood in is over
                _ if or_ran && or.is_some_and(|d| depth <= d) => or = None,
                _ => {}
            }
            continue;
        }
        or_ran = true;
        let first = words.first().map_or("", |w| w.text.as_str());
        if ps {
            branch |= ["if", "elseif", "else"]
                .iter()
                .any(|k| first.eq_ignore_ascii_case(k));
        } else if first == "fi" {
            ifs = ifs.saturating_sub(1);
        } else if words
            .iter()
            .map(|w| w.text.as_str())
            .take_while(|t| matches!(*t, "if" | "then" | "else" | "elif" | "do" | "while" | "!"))
            .any(|t| t == "if")
        {
            ifs += 1;
        }
        let maybe = or.is_some() || ifs > 0 || braces.contains(&true);
        let Some((name, args)) = program(words) else {
            continue;
        };
        if matches!(name.as_str(), "cd" | "chdir" | "set-location" | "sl") {
            dir = moved(args, ps, &dir, places);
        } else if matches!(name.as_str(), "pushd" | "push-location") {
            pushed_dirs.push(dir.clone());
            dir = moved(args, ps, &dir, places);
        } else if matches!(name.as_str(), "popd" | "pop-location") {
            dir = pushed_dirs.pop().flatten();
        } else if name == "git" {
            match git_sub(args) {
                Some(("commit", rest)) if commit.is_none() => {
                    commit = Some(message(rest));
                    quiet_commit = quiet(rest) && !dry_run(rest);
                    commit_maybe = maybe;
                    at[0] = n;
                }
                Some(("push", rest)) if rehearsal(rest) => rehearsed = true,
                Some(("push", rest)) if push.is_none() => {
                    push = Some(force_push(rest));
                    push_maybe = maybe;
                    if quiet(rest) {
                        quiet_push = Some(pushed_to(rest));
                        quiet_away = pushed_away(rest);
                    }
                    at[1] = n;
                }
                // --cached leaves the file where it is
                Some(("rm", rest))
                    if !rehearsal(rest) && rest.iter().all(|w| w.text != "--cached") =>
                {
                    at[2] = at[2].min(n);
                    // `-C` moves git alone
                    let mut here = dir.clone();
                    for w in args.windows(2).filter(|w| w[0].text == "-C") {
                        here = moved(&w[1..], ps, &here, places);
                    }
                    removed("git", rest, ps, &here, cwd, places, &mut gone);
                }
                _ => {}
            }
        } else if matches!(
            name.as_str(),
            "rm" | "del" | "erase" | "rmdir" | "rd" | "remove-item" | "ri" | "unlink"
        ) {
            let what_if = |w: &Word| {
                ["-whatif", "-whatif:$true", "-wi"]
                    .iter()
                    .any(|f| w.text.eq_ignore_ascii_case(f))
            };
            if dry_run(args) || ps && args.iter().any(what_if) {
                continue;
            }
            at[2] = at[2].min(n);
            // nothing named: what was piped to it
            gone.unknown |= !removed(&name, args, ps, &dir, cwd, places, &mut gone);
        } else {
            let got = installed(&name, args);
            if !got.is_empty() {
                at[3] = at[3].min(n);
                packages.extend(got);
            }
        }
    }

    let mut out: Vec<(usize, Verb, String)> = Vec::new();
    let line = COMMIT_LINE.captures(output).map(|c| c[1].to_string());
    let silent = !refused(output);
    // silence says nothing of what may not have run
    let proof = |maybe: bool| silent && !(maybe && blank(output));
    if op["commit"].is_object()
        || (commit.is_some() && (line.is_some() || quiet_commit && proof(commit_maybe)))
    {
        let what = commit.flatten().or(line).unwrap_or_default();
        out.push((at[0], Verb::Committed, what));
    }
    let told = push_line(output);
    // git's own line before `gitOperation`, which takes a later fetch's
    // line for the push's
    let line = push.and(told.as_ref());
    let gone_far = line.and_then(|c| c.get(1));
    let quiet_push = quiet_push.filter(|_| proof(push_maybe));
    // a quiet delete prints no `[deleted]` line
    let away = quiet_away
        .first()
        .filter(|_| line.is_none() && quiet_push.is_some())
        .map(|first| more(first, quiet_away.len()));
    let branch = line
        .and_then(|c| c.get(1).or_else(|| c.get(2)))
        .map(|m| m.as_str().trim_start_matches("refs/heads/").to_string())
        .or_else(|| {
            // a dry run's `gitOperation` pushed nothing
            let ran = push.is_some() || !rehearsed;
            op["push"]["branch"]
                .as_str()
                .filter(|_| ran)
                .map(str::to_string)
        })
        .or(quiet_push);
    if let Some(away) = away {
        out.push((at[1], Verb::Deleted, away));
    } else if let Some(branch) = branch {
        let forced = push == Some(true) || line.is_some_and(|c| c.get(3).is_some());
        let verb = if gone_far.is_some() {
            Verb::Deleted
        } else if forced {
            Verb::ForcePushed
        } else {
            Verb::Pushed
        };
        out.push((at[1], verb, branch));
    }
    if !gone.plain.is_empty() || gone.unknown {
        let what = gone
            .plain
            .first()
            .map_or(String::new(), |f| more(f, gone.plain.len()));
        out.push((at[2], Verb::Deleted, what));
    }
    if let Some(first) = packages.first() {
        out.push((at[3], Verb::Installed, more(first, packages.len())));
    }
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|(_, v, w)| (v, w)).collect()
}

/// A result's own words.
fn said(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// What a pass knows that a line does not.
struct Read<'a> {
    host: i64,
    sid: &'a str,
    places: &'a Places,
    env: &'a Env,
}

/// The words a line must hold one of to be worth parsing.
fn words(dialect: Dialect) -> &'static [&'static [u8]] {
    match dialect {
        Dialect::Claude => &claude::WORDS,
        Dialect::Codex => &codex::WORDS,
        Dialect::Agy => &agy::WORDS,
        Dialect::CopilotCli => &copilot::WORDS,
        Dialect::CopilotChat => &copilot::CHAT_WORDS,
    }
}

/// One line of a record or an agent's: what its dialect makes of it, applied.
fn step(
    chat: &mut Chat,
    path: &Path,
    asked: &mut agy::Asked,
    line: &str,
    r: &Read,
    log: &mut Vec<Pickup>,
    known: &mut Known,
) {
    let Ok(o) = serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}')) else {
        return;
    };
    let line = Line {
        o: &o,
        sid: r.sid,
        path,
        cwd: &chat.cwd,
        env: r.env,
    };
    let open = &mut chat.open;
    let ended = match chat.dialect {
        Dialect::Claude => claude::step(&line, open),
        Dialect::Codex => codex::step(&line, open),
        Dialect::Agy => agy::step(&line, open, asked),
        Dialect::CopilotCli => copilot::cli(&line, open),
        Dialect::CopilotChat => copilot::chat(&line, open),
    };
    for e in ended {
        apply(chat, e, r, log, known);
    }
}

/// A call's end, once, applied to the chat and the log.
fn apply(chat: &mut Chat, e: Event, r: &Read, log: &mut Vec<Pickup>, known: &mut Known) {
    if !chat.seen.insert(e.id.clone()) {
        return;
    }
    let at = e.at;
    let now = r.env.zone.wall(at) >= chat.since;
    let logged = at.timestamp_millis() >= r.host;
    if !now && !logged {
        return;
    }
    let mut found: Vec<(Verb, String)> = Vec::new();
    for done in e.done {
        match done {
            Done::Shell {
                command,
                ps,
                op,
                output,
                from,
            } => {
                let did = shell(&command, ps, &op, &output, &chat.cwd, &from, r.places);
                if now && did.iter().any(|f| f.0 == Verb::Committed) {
                    chat.commit = chat.commit.max(Some(at));
                }
                found.extend(did);
            }
            Done::Git {
                command,
                ps,
                output,
                from,
            } => {
                let cwd = &chat.cwd;
                let mut did = shell(&command, ps, &Value::Null, &output, cwd, &from, r.places);
                did.retain(|f| matches!(f.0, Verb::Committed | Verb::Pushed | Verb::ForcePushed));
                if now && did.iter().any(|f| f.0 == Verb::Committed) {
                    chat.commit = chat.commit.max(Some(at));
                }
                found.extend(did);
            }
            Done::File { path, from, change } => {
                let path = full(&from, &r.places.home, &path);
                let low = path.to_lowercase();
                let cwd = full("", "", &chat.cwd);
                let top = chat.top.as_ref().map(|t| full("", "", t));
                // the file's worktree, where it is one of the chat's own
                // repository's
                let folder = path.rsplit_once('/').map_or(path.as_str(), |p| p.0);
                let tree = known.tree(&cwd).and_then(|(_, mine)| {
                    let (tree, repo) = known.tree(folder)?;
                    repo.eq_ignore_ascii_case(&mine).then_some(tree)
                });
                let ignored = tree
                    .as_ref()
                    .or(top.as_ref())
                    .is_some_and(|t| known.ignored(t, &path));
                if now && !ignored {
                    let file = path.rsplit('/').next().unwrap_or(&path).to_string();
                    let e = chat.edits.entry(low.clone()).or_insert((at, file.clone()));
                    if at >= e.0 {
                        *e = (at, file);
                    }
                }
                if r.places.private(&path) {
                    continue;
                }
                let other = tree.filter(|t| {
                    !top.as_ref()
                        .is_some_and(|mine| mine.eq_ignore_ascii_case(t))
                });
                let inside = under(&path, &cwd);
                let ours = cwd.is_empty()
                    || inside.is_some()
                    || other.is_some()
                    || top.as_ref().is_some_and(|t| under(&path, t).is_some());
                let outside = || {
                    under(&path, &r.places.home)
                        .map_or_else(|| path.clone(), |rest| format!("~/{rest}"))
                };
                let named = || {
                    other
                        .as_ref()
                        .and_then(|t| under(&path, t))
                        .or_else(|| inside.clone())
                        // a window with no folder has nothing to be beside
                        .unwrap_or_else(|| {
                            if cwd.is_empty() {
                                outside()
                            } else {
                                beside(&path, &cwd)
                            }
                        })
                };
                if change == Change::Removed {
                    if !ignored {
                        let what = if ours { named() } else { outside() };
                        found.push((Verb::Deleted, what));
                    }
                } else if !ours {
                    if logged && chat.outside.insert(low) {
                        found.push((Verb::Outside, outside()));
                    }
                } else if !ignored && change == Change::Made {
                    found.push((Verb::Created, named()));
                }
            }
        }
    }
    if !logged {
        return;
    }
    for (n, (verb, what)) in found.into_iter().enumerate() {
        let id = match n {
            0 => e.id.clone(),
            n => format!("{}#{}", e.id, n + 1),
        };
        // a chat forgotten and found again, or a forked copy of one
        if log.iter().all(|p| p.id != id) {
            log.push(Pickup {
                id,
                sid: r.sid.to_string(),
                verb,
                what: shown(&what, verb, r.env.fl),
                at: at.timestamp_millis(),
            });
        }
    }
}

/// `path` from `cwd` when it is beside it rather than under it: `../x`.
fn beside(path: &str, cwd: &str) -> String {
    let p: Vec<&str> = path.split('/').collect();
    let c: Vec<&str> = cwd.split('/').collect();
    let same = p
        .iter()
        .zip(&c)
        .take_while(|(a, b)| a.to_lowercase() == b.to_lowercase())
        .count();
    let mut out = vec![".."; c.len() - same];
    out.extend(&p[same..]);
    out.join("/")
}

/// One file read on from where it was left, within `left` bytes.
fn read_file(
    path: &Path,
    tail: &mut Tail,
    left: &mut u64,
    floor: NaiveDateTime,
    zone: Zone,
    words: &[&[u8]],
    on_line: &mut dyn FnMut(&str),
) {
    if !tail.begun {
        tail.begun = true;
        // untouched since anything wanted: from its end on
        let old = tail
            .mtime
            .is_some_and(|m| zone.wall(chrono::DateTime::<chrono::Utc>::from(m)) < floor);
        tail.offset = if old {
            tail.len
        } else {
            tail.len.saturating_sub(BACK)
        };
    }
    if tail.len < tail.offset {
        tail.offset = 0;
    }
    if tail.len == tail.offset || *left == 0 {
        return;
    }
    let Ok(mut f) = File::open(path) else { return };
    let from = tail.offset;
    // a read error leaves the place after the last line taken: asked again
    let _ = read_new(&mut f, &mut tail.offset, *left, words, on_line);
    *left = left.saturating_sub(tail.offset - from);
}

impl Feed {
    /// What the running chats' files have gained, the newest record first,
    /// [BUDGET] bytes at most over them all. A chat no longer running is
    /// forgotten.
    pub fn read(&mut self, live: &[Live], pass: &Pass, env: &Env) {
        let Some(host) = self.start else { return };
        let Some(host_at) = chrono::DateTime::from_timestamp_millis(host) else {
            return;
        };
        let running: CiMap<()> = live.iter().map(|l| (l.sid.clone(), ())).collect();
        self.chats.retain(|sid, _| running.contains_key(sid));
        for l in live {
            let (path, others) = match l.dialect {
                Dialect::Agy => (
                    agy::record(&l.path),
                    l.others.iter().map(|p| agy::record(p)).collect(),
                ),
                _ => (l.path.clone(), l.others.clone()),
            };
            if self
                .chats
                .get(&l.sid)
                .is_none_or(|c| c.path != path || c.cwd != l.cwd || c.dialect != l.dialect)
            {
                let chat = Chat::new(l.dialect, path, l.cwd.clone(), l.since);
                self.chats.insert(l.sid.clone(), chat);
            }
            let chat = self.chats.get_mut(&l.sid).expect("just put in");
            chat.since = l.since;
            chat.title.clone_from(&l.title);
            chat.main.look(&chat.path, pass.mono_ms);
            match l.dialect {
                Dialect::Claude => chat.look_agents(pass.mono_ms),
                _ => chat.look_others(&others, pass.mono_ms),
            }
        }
        let temp = self.temp.clone().unwrap_or_else(std::env::temp_dir);
        let places = places_of(env, temp);
        let mut order: Vec<(Option<SystemTime>, String)> = self
            .chats
            .iter()
            .map(|(sid, c)| (c.main.mtime, sid.to_string()))
            .collect();
        order.sort_by(|a, b| b.cmp(a));
        let mut left = BUDGET;
        for (_, sid) in order {
            let Some(chat) = self.chats.get_mut(&sid) else {
                continue;
            };
            let r = Read {
                host,
                sid: &sid,
                places: &places,
                env,
            };
            let floor = chat.since.min(env.zone.wall(host_at));
            let (log, known) = (&mut self.log, &mut self.known);
            let words = words(chat.dialect);
            let mut main = std::mem::take(&mut chat.main);
            let mut agents = std::mem::take(&mut chat.agents);
            let path = chat.path.clone();
            let files = std::iter::once((&path, &mut main)).chain(agents.iter_mut());
            for (path, tail) in files {
                let mut asked = std::mem::take(&mut tail.asked);
                read_file(path, tail, &mut left, floor, env.zone, words, &mut |l| {
                    step(chat, path, &mut asked, l, &r, log, known)
                });
                tail.asked = asked;
            }
            chat.main = main;
            chat.agents = agents;
        }
        self.log
            .sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
        let over = self.log.len().saturating_sub(KEPT);
        self.log.drain(..over);
    }

    /// `pickups` and each chat row's `sameFile` put into the snapshot, each
    /// only when there is one. A chat's row is its session row, else its
    /// running queued run's. A Copilot Chat has none: it marks no row, and
    /// still marks the others'.
    pub fn stamp(&self, snap: &mut Value, now: Instant, zone: Zone) {
        // the chats being read: their row's place, sid, key and title
        let mut chats: Vec<(Option<usize>, String, String, String)> = Vec::new();
        for kind in ["session", "job"] {
            for (i, r) in snap["rows"].as_array().into_iter().flatten().enumerate() {
                let (Some(sid), Some(key)) = (r["sessionId"].as_str(), r["key"].as_str()) else {
                    continue;
                };
                if r["kind"] == kind
                    && (kind == "session" || r["status"] == "running")
                    && self.chats.contains_key(sid)
                    && chats.iter().all(|c| !c.1.eq_ignore_ascii_case(sid))
                {
                    let title = r["title"].as_str().unwrap_or_default();
                    chats.push((Some(i), sid.to_string(), key.to_string(), title.to_string()));
                }
            }
        }
        for (sid, c) in self.chats.iter() {
            if c.dialect == Dialect::CopilotChat
                && chats.iter().all(|x| !x.1.eq_ignore_ascii_case(sid))
            {
                chats.push((None, sid.to_string(), format!("s:{sid}"), c.title.clone()));
            }
        }
        if !self.log.is_empty() {
            let key = |sid: &str| {
                chats
                    .iter()
                    .find(|c| c.1.eq_ignore_ascii_case(sid))
                    .map_or_else(|| format!("s:{sid}"), |c| c.2.clone())
            };
            snap["pickups"] = self
                .log
                .iter()
                .map(|p| {
                    json!({ "id": p.id, "key": key(&p.sid), "verb": p.verb.word(),
                        "what": p.what, "red": p.verb.red(), "at": p.at })
                })
                .collect::<Vec<_>>()
                .into();
        }
        let Some(rows) = snap["rows"].as_array_mut() else {
            return;
        };
        // each one's edits that still count
        let edits: Vec<HashMap<&str, (Instant, &str)>> = chats
            .iter()
            .map(|(_, sid, ..)| {
                let Some(c) = self.chats.get(sid) else {
                    return HashMap::new();
                };
                c.edits
                    .iter()
                    .filter(|(_, (at, _))| {
                        zone.wall(*at) >= c.since
                            && c.commit.is_none_or(|k| *at > k)
                            && (now - *at).num_milliseconds() <= EDIT_MS
                    })
                    .map(|(p, (at, name))| (p.as_str(), (*at, name.as_str())))
                    .collect()
            })
            .collect();
        for (a, (row, ..)) in chats.iter().enumerate() {
            let Some(row) = *row else { continue };
            let mut best: Option<(Instant, &str, &str, &str, &str)> = None;
            for (path, (_, name)) in &edits[a] {
                for (b, (_, _, key, title)) in chats.iter().enumerate() {
                    let Some(&(at, _)) = edits[b].get(path).filter(|_| a != b) else {
                        continue;
                    };
                    // the newest by the other, then the path, then the key:
                    // the answer holds from pass to pass
                    if best.as_ref().is_none_or(|(t, p, k, _, _)| {
                        at > *t || (at == *t && (*path, key.as_str()) < (*p, *k))
                    }) {
                        best = Some((at, path, key, name, title));
                    }
                }
            }
            if let Some((_, _, key, file, title)) = best
                && let Some(o) = rows[row].as_object_mut()
            {
                o.insert(
                    "sameFile".into(),
                    json!({ "file": file, "key": key, "title": title }),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
