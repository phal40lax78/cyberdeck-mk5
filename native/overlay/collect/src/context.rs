//! How full each chat's context is, the branch its folder is on and the mode
//! it is in, for the row keys `ctx` (`{used, ceiling, compacts}`), `branch`
//! (the words) and `modeSaid` (`{word, loose}`).
//! The Rust host's own: PowerShell reads neither, and its `mode` key is the
//! transcript's word as written.
//!
//! Claude Code's transcript names no window size, so it is known only by the
//! model's id or by the chat itself having passed 200k; else the tokens are
//! said alone, with no percent.

use crate::card::CardEnv;
use crate::card::source::{SourceIn, cli_path};
use crate::daemons::{CALL_BACK, answer_of, find_back};
use crate::types::{CiSet, Env, JobView, Row, TextState};
use chatq_core::codexinfo::turn_rights;
use chatq_core::live::procs::start_of;
use chatq_core::provider::{Cli, ModeSaid};
use chatq_core::runlaunch::{codex_run_sandbox, is_image};
use chatq_core::runpre::{agy_hub, agy_store, app_data_dir};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Transcripts read in one pass, the longest unread first: a start with 60
/// chats fills in over a few passes and no pass stalls on it.
const READS: usize = 8;

const SMALL: i64 = 200_000;
const LARGE: i64 = 1_000_000;

/// A file's parsed part, by its write time.
type Kept<T> = HashMap<PathBuf, (SystemTime, Option<T>)>;

/// What the last read of a chat's transcript found.
#[derive(Clone, Debug, Default, PartialEq)]
struct Reading {
    /// none after a compaction, until the next answer
    used: Option<i64>,
    model: String,
    /// this model was seen past 200k in this chat
    proven: bool,
    /// Codex's own word for its window
    window: Option<i64>,
    /// Codex's last turn's sandbox and approval, as said
    mode: Option<ModeSaid>,
}

struct Chat {
    path: PathBuf,
    len: u64,
    /// the pass that read it
    turn: u64,
    read: Reading,
}

#[derive(Default)]
pub struct ContextCache {
    /// by session id
    chats: HashMap<String, Chat>,
    /// a Codex chat's rollout, looked up once
    rollouts: HashMap<String, Option<PathBuf>>,
    heads: Kept<String>,
    settings: Kept<i64>,
    /// whether a job has an image attached, by its folder's write time
    images: HashMap<String, (Option<SystemTime>, bool)>,
    turn: u64,
    /// the Codex chats open in VS Code, whose sidebar may take a job
    pub sidebar: CiSet,
}

fn word<'a>(row: &'a Row, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or_default()
}

impl ContextCache {
    /// Puts `branch`, `ctx` and `modeSaid` on the chats' rows, each only
    /// where known.
    pub fn fill(
        &mut self,
        rows: &mut [Row],
        texts: &TextState,
        jobs: &[JobView],
        env: &Env,
        queue_dir: &Path,
    ) {
        self.turn += 1;
        let chat = |r: &Row| ["session", "cutoff", "job"].contains(&word(r, "kind"));
        let mut branches: HashMap<String, Option<String>> = HashMap::new();
        let mut seen = HashSet::new();
        // Codex's listed chats, their rollout found or not
        let mut listed = HashSet::new();
        // (turn last read, sid, path, length, whether Codex's)
        let mut stale = Vec::new();
        for row in rows.iter_mut().filter(|r| chat(r)) {
            let cwd = word(row, "cwd").to_string();
            let branch = branches
                .entry(cwd.clone())
                .or_insert_with(|| self.branch_of(&cwd));
            if let Some(b) = branch {
                row.insert("branch".into(), b.clone().into());
            }
            let sid = word(row, "sessionId").to_string();
            let cli = Cli::of(word(row, "provider"));
            let read = matches!(cli, Cli::Claude | Cli::Codex);
            if sid.is_empty() || !read || seen.contains(&sid) {
                continue;
            }
            let job = job_of(row, jobs);
            let path = if cli == Cli::Codex {
                listed.insert(sid.clone());
                self.rollout(&sid, row, job, env, queue_dir)
            } else {
                let own = texts.text.get(&sid).and_then(|t| t.path.clone());
                let named = || {
                    let p = job.map_or(word(row, "path"), |j| j["path"].as_str().unwrap_or(""));
                    (!p.is_empty()).then(|| PathBuf::from(p))
                };
                own.or_else(named)
            };
            let Some(path) = path else { continue };
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            seen.insert(sid.clone());
            let last = self.chats.get(&sid);
            if last.is_none_or(|c| c.path != path || c.len != meta.len()) {
                let turn = last.map_or(0, |c| c.turn);
                stale.push((turn, sid, path, meta.len(), cli == Cli::Codex));
            }
        }
        self.chats.retain(|sid, _| seen.contains(sid));
        self.rollouts.retain(|sid, _| listed.contains(sid));
        self.images
            .retain(|id, _| jobs.iter().any(|j| j.job["id"] == id.as_str()));
        // stable: of those never read, the rows' own order, the urgent first
        stale.sort_by_key(|s| s.0);
        for (_, sid, path, len, codex) in stale.into_iter().take(READS) {
            let last = self
                .chats
                .get(&sid)
                .filter(|c| c.path == path && c.len <= len)
                .map(|c| (&c.read, c.len));
            let read = if codex {
                read_codex(&path, last)
            } else {
                read_claude(&path, last)
            };
            let turn = self.turn;
            self.chats.insert(
                sid,
                Chat {
                    path,
                    len,
                    turn,
                    read,
                },
            );
        }
        for row in rows.iter_mut().filter(|r| chat(r)) {
            if let Some(m) = self.mode_of(row, jobs, queue_dir) {
                row.insert("modeSaid".into(), json!({"word": m.word, "loose": m.loose}));
            }
        }
        let mut autos: HashMap<String, Option<i64>> = HashMap::new();
        for row in rows.iter_mut().filter(|r| chat(r)) {
            let Some(read) = self.chats.get(word(row, "sessionId")).map(|c| &c.read) else {
                continue;
            };
            let Some(used) = read.used else { continue };
            let (window, claude) = if Cli::of(word(row, "provider")) == Cli::Codex {
                (read.window, false)
            } else if read.proven {
                (Some(LARGE), true)
            } else {
                (window_of(&read.model), true)
            };
            let (mut ceiling, mut compacts) = (window, false);
            if let Some(w) = window.filter(|_| claude) {
                let cwd = word(row, "cwd").to_string();
                let auto = *autos
                    .entry(cwd.clone())
                    .or_insert_with(|| self.auto_window(&env.claude_home, &cwd));
                if let Some(a) = auto.filter(|&a| a <= w) {
                    (ceiling, compacts) = (Some(a), true);
                }
            }
            row.insert(
                "ctx".into(),
                json!({"used": used, "ceiling": ceiling, "compacts": compacts}),
            );
        }
    }

    /// The mode a row says: an open chat's own, a queued or running job's
    /// where the run takes it. A chat's row a run rides on (`running`) says
    /// the run's. None where nothing records it: an open Antigravity or
    /// Copilot chat, and a cut-off chat that is not open.
    fn mode_of(&mut self, row: &Row, jobs: &[JobView], queue_dir: &Path) -> Option<ModeSaid> {
        let provider = word(row, "provider");
        let sid = word(row, "sessionId");
        match word(row, "kind") {
            "session" => {
                let cli = Cli::of(provider);
                let run = jobs.iter().map(|j| &j.job).find(|j| {
                    word(row, "status") == "running"
                        && j["state"] == "running"
                        && Cli::of(j["provider"].as_str().unwrap_or_default()) == cli
                        && j["sessionId"]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case(sid))
                });
                match (run, provider) {
                    (Some(job), _) => self.job_mode(job, cli, sid, queue_dir),
                    (None, "claude") => Cli::Claude.mode_said(word(row, "mode"), false),
                    (None, "codex") => self.chats.get(sid)?.read.mode.clone(),
                    (None, _) => None,
                }
            }
            "job" => {
                let job = job_of(row, jobs)?;
                if !matches!(job["state"].as_str(), Some("queued" | "running")) {
                    return None;
                }
                self.job_mode(job, Cli::of(provider), sid, queue_dir)
            }
            _ => None,
        }
    }

    /// The mode `job`'s run is in.
    fn job_mode(&mut self, job: &Value, cli: Cli, sid: &str, queue_dir: &Path) -> Option<ModeSaid> {
        let text = |k: &str| job[k].as_str().unwrap_or_default();
        if cli != Cli::Codex {
            // a hub's run goes in the chat's own mode, not the job's
            if cli == Cli::Antigravity && hub_holds(text("path")) {
                return None;
            }
            let own = text("mode");
            let held = if own.is_empty() {
                text("modeAtQueue")
            } else {
                own
            };
            return cli.mode_said(held, false);
        }
        // `codex exec` asks for nothing: its approval is `never`
        let sb = codex_run_sandbox(job);
        if !sb.picked {
            // the VS Code sidebar runs the thread on its own settings
            // ([chatq_core::runlaunch]), and a sandbox codex does not take
            // is no fallback to say
            let sidebar = text("runModel").is_empty()
                && self.sidebar.contains_key(sid)
                && !self.has_image(text("id"), queue_dir);
            if sidebar || sb.unknown.is_some() {
                return None;
            }
        }
        cli.mode_said(sb.sandbox, true)
    }

    /// Whether the job `id` has an image attached.
    fn has_image(&mut self, id: &str, queue_dir: &Path) -> bool {
        let dir = queue_dir.join(id);
        let at = fs::metadata(&dir).and_then(|m| m.modified()).ok();
        if let Some(&(seen, has)) = self.images.get(id)
            && seen == at
        {
            return has;
        }
        let has = fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| is_image(&e.file_name().to_string_lossy()));
        self.images.insert(id.to_string(), (at, has));
        has
    }

    /// A Codex row's rollout: an open chat's row names its own; else its
    /// job's, or its watch tab's job's, the queue read for that one once.
    fn rollout(
        &mut self,
        sid: &str,
        row: &Row,
        job: Option<&Value>,
        env: &Env,
        queue_dir: &Path,
    ) -> Option<PathBuf> {
        let own = word(row, "path");
        if job.is_none() && !own.is_empty() {
            return Some(PathBuf::from(own));
        }
        if job.is_none() && word(row, "watchJob").is_empty() {
            return None;
        }
        if let Some(p) = self.rollouts.get(sid) {
            return p.clone();
        }
        let card = CardEnv {
            fl: env.fl,
            zone: env.zone,
            claude_home: env.claude_home.clone(),
            queue_dir: queue_dir.to_path_buf(),
        };
        let inp = SourceIn {
            text: None,
            job: job.cloned(),
        };
        let path = cli_path(&Value::Object(row.clone()), &inp, &card);
        self.rollouts.insert(sid.to_string(), path.clone());
        path
    }

    /// The `autoCompactWindow` in force in `cwd`: the user's settings, then
    /// the folder's two, the later winning.
    fn auto_window(&mut self, claude_home: &Path, cwd: &str) -> Option<i64> {
        let mut files = vec![claude_home.join("settings.json")];
        if !cwd.is_empty() && !unc(Path::new(cwd)) {
            let own = Path::new(cwd).join(".claude");
            files.push(own.join("settings.json"));
            files.push(own.join("settings.local.json"));
        }
        let mut out = None;
        for f in files {
            let v = kept(&mut self.settings, &f, |b| {
                let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
                let v: Value = serde_json::from_slice(b).ok()?;
                v["autoCompactWindow"].as_i64().filter(|&n| n > 0)
            });
            out = v.or(out);
        }
        out
    }

    /// The branch `cwd` is on now, read from its repository's files: "branch
    /// main", or "detached at 1a2b3c4".
    fn branch_of(&mut self, cwd: &str) -> Option<String> {
        let head = head_of(Path::new(cwd))?;
        kept(&mut self.heads, &head, |b| {
            branch_words(&String::from_utf8_lossy(b))
        })
    }
}

/// The job a job's row is for.
fn job_of<'a>(row: &Row, jobs: &'a [JobView]) -> Option<&'a Value> {
    let id = word(row, "key").strip_prefix("j:")?;
    jobs.iter().find(|j| j.job["id"] == id).map(|j| &j.job)
}

/// Whether a running Antigravity hub holds the chat `path` is of
/// ([chatq_core::runpre]'s rule for a hub run).
fn hub_holds(path: &str) -> bool {
    agy_store(path)
        .filter(|s| app_data_dir(s).is_some())
        .is_some_and(|s| agy_hub(&s.home, &start_of).is_some())
}

/// The sandbox and approval a rollout line says, when it is a `turn_context`
/// with a sandbox: none for a sandbox word not known.
fn turn_of(line: &str) -> Option<Option<ModeSaid>> {
    let o: Value = serde_json::from_str(line).ok()?;
    if o["type"] != "turn_context" {
        return None;
    }
    let (sandbox, approval) = turn_rights(o.get("payload"));
    let never = approval.and_then(Value::as_str) == Some("never");
    Some(Cli::Codex.mode_said(sandbox?, never))
}

/// The sandbox and approval of a rollout's last `turn_context`, as said.
fn codex_mode(path: &Path) -> Option<ModeSaid> {
    let needles = ["\"turn_context\"".to_string()];
    let mut end = u64::MAX;
    for _ in 0..64 {
        let (start, line) = find_back(path, end, &needles, CALL_BACK)?;
        end = start;
        if let Some(mode) = turn_of(&line) {
            return mode;
        }
    }
    None
}

/// The last `turn_context` written since the rollout was `from` long; None
/// for none. A little before `from` is read too, for a line that read cut.
fn codex_mode_since(path: &Path, from: u64) -> Option<Option<ModeSaid>> {
    let mut f = fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(from.saturating_sub(65_536))).ok()?;
    let mut f = BufReader::new(f);
    let mut line = Vec::new();
    let mut last = None;
    while f.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        let t = String::from_utf8_lossy(&line);
        if t.contains("\"turn_context\"") {
            last = turn_of(&t).or(last);
        }
        line.clear();
    }
    last
}

/// `read` of `path`, done again only once the file is written.
fn kept<T: Clone>(
    map: &mut Kept<T>,
    path: &Path,
    read: impl FnOnce(&[u8]) -> Option<T>,
) -> Option<T> {
    let Ok(at) = fs::metadata(path).and_then(|m| m.modified()) else {
        map.remove(path);
        return None;
    };
    if let Some((seen, v)) = map.get(path)
        && *seen == at
    {
        return v.clone();
    }
    let v = fs::read(path).ok().and_then(|b| read(&b));
    map.insert(path.to_path_buf(), (at, v.clone()));
    v
}

/// A share that is gone would stall the pass, so none is looked at.
fn unc(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.starts_with("\\\\") || s.starts_with("//")
}

/// The `HEAD` of the repository `cwd` is in: the first `.git` up from it, a
/// folder, or a worktree's or submodule's file naming one.
fn head_of(cwd: &Path) -> Option<PathBuf> {
    if unc(cwd) || !cwd.is_absolute() {
        return None;
    }
    for dir in cwd.ancestors() {
        let git = dir.join(".git");
        let Ok(meta) = fs::metadata(&git) else {
            continue;
        };
        if meta.is_dir() {
            return Some(git.join("HEAD"));
        }
        let text = fs::read_to_string(&git).ok()?;
        let to = dir.join(text.trim().strip_prefix("gitdir:")?.trim());
        return (!unc(&to)).then(|| to.join("HEAD"));
    }
    None
}

fn branch_words(head: &str) -> Option<String> {
    let head = head.trim();
    if let Some(r) = head.strip_prefix("ref: ") {
        return r.strip_prefix("refs/heads/").map(|b| format!("branch {b}"));
    }
    (head.len() >= 7 && head.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("detached at {}", &head[..7]))
}

/// The window of the models whose size was seen on a real chat; a date
/// suffix aside. None: not known until the chat itself passes 200k.
fn window_of(model: &str) -> Option<i64> {
    let id = match model.rsplit_once('-') {
        Some((head, date)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => model,
    };
    match id {
        "claude-opus-5-5" | "claude-opus-5-6" | "claude-fable-5-1" | "claude-fable-5-2"
        | "claude-haiku-5-5" => Some(LARGE),
        "claude-haiku-4-5" => Some(SMALL),
        _ => None,
    }
}

/// What a compaction record says the context was before it.
fn pre_tokens(o: &Value) -> Option<i64> {
    (o["type"] == "system" && o["subtype"] == "compact_boundary" && o["isSidechain"] != true)
        .then(|| o["compactMetadata"]["preTokens"].as_i64().unwrap_or(0))
}

const USAGE: &str = "\"usage\":{";
const BOUNDARY: &str = "\"subtype\":\"compact_boundary\"";

/// The newest main-chat answer, or that a compaction came after it. `last`:
/// the reading before this one and the length it read, of the same file no
/// longer than it is now.
fn read_claude(path: &Path, last: Option<(&Reading, u64)>) -> Reading {
    let needles = [USAGE.to_string(), BOUNDARY.to_string()];
    let mut end = u64::MAX;
    let mut compacted = None;
    for _ in 0..32 {
        let Some((start, line)) = find_back(path, end, &needles, CALL_BACK) else {
            break;
        };
        end = start;
        let o: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if let Some(pre) = pre_tokens(&o) {
            compacted = compacted.max(Some(pre));
            continue;
        }
        let Some((model, tokens)) = answer_of(&o, false) else {
            continue;
        };
        let before = last.filter(|(l, _)| l.model == model);
        let mut proven = tokens > SMALL
            || compacted.is_some_and(|pre| pre > SMALL)
            || before.is_some_and(|(l, _)| l.proven);
        // a model of no listed size: a compaction further back may have shown
        // it already, looked for when the model is new here, or when one was
        // written since the last read with an answer after it
        if !proven
            && window_of(&model).is_none()
            && before.is_none_or(|(_, len)| compacted_since(path, len, end))
        {
            proven = compacted_past(path, end, &model);
        }
        return Reading {
            used: compacted.is_none().then_some(tokens),
            model,
            proven,
            window: None,
            mode: None,
        };
    }
    Reading::default()
}

/// Whether a compaction was written between the last read, `from` long, and
/// `to`. Only the new bytes are read, and a little before them, for a line
/// that read cut.
fn compacted_since(path: &Path, from: u64, to: u64) -> bool {
    let from = from
        .saturating_sub(4096)
        .max(to.saturating_sub(CALL_BACK))
        .min(to);
    let mut buf = Vec::new();
    let read = fs::File::open(path).and_then(|mut f| {
        f.seek(SeekFrom::Start(from))?;
        f.take(to - from).read_to_end(&mut buf)
    });
    read.is_ok() && String::from_utf8_lossy(&buf).contains(BOUNDARY)
}

/// Whether the last compaction before `end` was of `model`, past 200k.
fn compacted_past(path: &Path, end: u64, model: &str) -> bool {
    let Some((mut at, line)) = find_back(path, end, &[BOUNDARY.to_string()], CALL_BACK) else {
        return false;
    };
    let o: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    if pre_tokens(&o).is_none_or(|pre| pre <= SMALL) {
        return false;
    }
    for _ in 0..32 {
        let Some((start, line)) = find_back(path, at, &[USAGE.to_string()], CALL_BACK) else {
            break;
        };
        at = start;
        let o: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if let Some((was, _)) = answer_of(&o, false) {
            return was == model;
        }
    }
    false
}

/// The newest `token_count` with `info`: its last turn's total, never the
/// running total, and the window it names. `last` as [read_claude]'s: the
/// mode is looked for in what was written since, else it is the last one.
fn read_codex(path: &Path, last: Option<(&Reading, u64)>) -> Reading {
    let mode = match last {
        Some((read, len)) => codex_mode_since(path, len).unwrap_or_else(|| read.mode.clone()),
        None => codex_mode(path),
    };
    let needles = ["\"token_count\"".to_string()];
    let mut end = u64::MAX;
    for _ in 0..64 {
        let Some((start, line)) = find_back(path, end, &needles, CALL_BACK) else {
            break;
        };
        end = start;
        let o: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let info = &o["payload"]["info"];
        if o["payload"]["type"] != "token_count" {
            continue;
        }
        let Some(used) = info["last_token_usage"]["total_tokens"].as_i64() else {
            continue;
        };
        return Reading {
            used: Some(used),
            window: info["model_context_window"].as_i64().filter(|&w| w > 0),
            mode,
            ..Reading::default()
        };
    }
    Reading {
        mode,
        ..Reading::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TextEntry;
    use chatq_core::culture::Culture;
    use chatq_core::time::{Flavour, Zone};

    /// An empty folder of its own beside the test binary.
    fn dir(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let d = exe.parent().unwrap().join("tmp").join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn env(home: &Path) -> Env {
        Env {
            fl: Flavour::Desktop,
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap()),
            culture: Culture::invariant(),
            claude_home: home.to_path_buf(),
            codex_home: home.to_path_buf(),
            copilot_home: PathBuf::new(),
            user_home: home.to_path_buf(),
        }
    }

    fn put(path: &Path, lines: &[Value]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        fs::write(path, text).unwrap();
    }

    fn answer(model: &str, input: i64) -> Value {
        json!({"type": "assistant", "isSidechain": false, "message": {"model": model,
            "usage": {"input_tokens": input, "cache_creation_input_tokens": 10,
                "cache_read_input_tokens": 100, "output_tokens": 1}}})
    }

    fn boundary(pre: i64) -> Value {
        json!({"type": "system", "subtype": "compact_boundary",
            "compactMetadata": {"trigger": "auto", "preTokens": pre}})
    }

    fn read(name: &str, lines: &[Value]) -> Reading {
        let p = dir(name).join("t.jsonl");
        put(&p, lines);
        read_claude(&p, None)
    }

    #[test]
    fn the_last_main_answer_is_taken_with_its_output() {
        let mut side = answer("claude-opus-5-6", 9);
        side["isSidechain"] = true.into();
        let r = read(
            "context-last",
            &[
                answer("claude-opus-5-6", 1000),
                side,
                answer("<synthetic>", 0),
            ],
        );
        assert_eq!(r.used, Some(1111));
        assert_eq!(r.model, "claude-opus-5-6");
    }

    #[test]
    fn a_compaction_leaves_no_figure_until_the_next_answer() {
        let mut lines = vec![answer("claude-x-1", 150_000), boundary(260_000)];
        let r = read("context-compacted", &lines);
        assert_eq!((r.used, r.proven), (None, true));
        lines.push(answer("claude-x-1", 40_000));
        let r = read("context-after", &lines);
        // the proof is the compaction's, further back than the answer
        assert_eq!((r.used, r.proven), (Some(40_111), true));
    }

    #[test]
    fn past_200k_proves_one_model_and_a_switch_drops_it() {
        let r = read("context-proof", &[answer("claude-x-1", 210_000)]);
        assert!(r.proven);
        let p = dir("context-switch").join("t.jsonl");
        put(&p, &[answer("claude-x-1", 1000)]);
        assert!(read_claude(&p, Some((&r, 0))).proven);
        put(&p, &[answer("claude-x-2", 1000)]);
        assert!(!read_claude(&p, Some((&r, 0))).proven);
        let r = read(
            "context-switched-past",
            &[
                answer("claude-x-1", 150_000),
                boundary(260_000),
                answer("claude-x-2", 1000),
            ],
        );
        assert!(!r.proven);
    }

    /// Both written between two reads: the answer is the newest, and the
    /// compaction behind it is still the proof.
    #[test]
    fn a_compaction_passed_between_two_reads_still_proves() {
        let p = dir("context-between").join("t.jsonl");
        let mut lines = vec![answer("claude-x-1", 150_000)];
        put(&p, &lines);
        let r = read_claude(&p, None);
        assert!(!r.proven);
        let len = fs::metadata(&p).unwrap().len();
        lines.extend([boundary(260_000), answer("claude-x-1", 40_000)]);
        put(&p, &lines);
        assert!(read_claude(&p, Some((&r, len))).proven);
    }

    #[test]
    fn windows_are_known_for_the_models_seen() {
        for m in ["claude-opus-5-5", "claude-fable-5-2", "claude-haiku-5-5"] {
            assert_eq!(window_of(m), Some(LARGE), "{m}");
        }
        assert_eq!(window_of("claude-haiku-4-5-20251001"), Some(SMALL));
        assert_eq!(window_of("claude-sonnet-5-6"), None);
        assert_eq!(window_of("claude-opus-4-8"), None);
    }

    /// The rows after a pass over one chat whose transcript is `lines`.
    fn filled(home: &Path, cwd: &Path, lines: &[Value]) -> Row {
        let p = home.join("t.jsonl");
        put(&p, lines);
        let mut texts = TextState::default();
        texts.text.insert(
            "s1",
            TextEntry {
                path: Some(p),
                ..TextEntry::default()
            },
        );
        let mut rows = vec![
            json!({"key": "s:s1", "kind": "session", "provider": "claude", "sessionId": "s1",
                "cwd": cwd.to_string_lossy()})
            .as_object()
            .unwrap()
            .clone(),
        ];
        ContextCache::default().fill(&mut rows, &texts, &[], &env(home), home);
        rows.remove(0)
    }

    #[test]
    fn the_ceiling_is_the_lower_of_the_window_and_the_setting() {
        let home = dir("context-ceiling");
        let cwd = home.join("work");
        fs::create_dir_all(&cwd).unwrap();
        let lines = [answer("claude-opus-5-6", 300_000)];
        let ctx = |ceiling: i64, compacts: bool| json!({"used": 300_111, "ceiling": ceiling, "compacts": compacts});
        assert_eq!(filled(&home, &cwd, &lines)["ctx"], ctx(LARGE, false));
        put(
            &home.join("settings.json"),
            &[json!({"autoCompactWindow": 250_000})],
        );
        assert_eq!(filled(&home, &cwd, &lines)["ctx"], ctx(250_000, true));
        put(
            &cwd.join(".claude/settings.local.json"),
            &[json!({"autoCompactWindow": 2_000_000})],
        );
        assert_eq!(filled(&home, &cwd, &lines)["ctx"], ctx(LARGE, false));
        // an unknown window stays unknown, whatever the setting says
        let row = filled(&home, &cwd, &[answer("claude-x-1", 1000)]);
        assert_eq!(row["ctx"]["ceiling"], Value::Null);
    }

    #[test]
    fn codex_says_its_last_turn_and_its_window() {
        let p = dir("context-codex").join("r.jsonl");
        let count = |info: Value| json!({"type": "event_msg", "payload": {"type": "token_count", "info": info}});
        put(
            &p,
            &[
                count(json!({"last_token_usage": {"total_tokens": 12_632},
                    "total_token_usage": {"total_tokens": 36_480},
                    "model_context_window": 258_400})),
                count(Value::Null),
            ],
        );
        let r = read_codex(&p, None);
        assert_eq!((r.used, r.window), (Some(12_632), Some(258_400)));
    }

    /// A watch tab whose job is gone: the queue is not read for it again.
    #[test]
    fn a_rollout_not_found_is_looked_for_once() {
        let home = dir("context-no-rollout");
        let row = json!({"kind": "session", "provider": "codex", "sessionId": "c1",
            "watchJob": "gone"});
        let mut rows = vec![row.as_object().unwrap().clone()];
        let mut cache = ContextCache::default();
        cache.fill(&mut rows, &TextState::default(), &[], &env(&home), &home);
        assert_eq!(cache.rollouts.get("c1"), Some(&None));
        cache.fill(&mut [], &TextState::default(), &[], &env(&home), &home);
        assert!(cache.rollouts.is_empty(), "gone with its row");
    }

    /// An open Codex chat has no job: its row's own rollout is read, though
    /// its watch tab's job was looked for before and not found.
    #[test]
    fn an_open_codex_chats_row_names_its_rollout() {
        let home = dir("context-open-codex");
        let p = home.join("r.jsonl");
        put(
            &p,
            &[
                json!({"type": "event_msg", "payload": {"type": "token_count", "info":
                {"last_token_usage": {"total_tokens": 900}, "model_context_window": 1000}}}),
            ],
        );
        let gone = json!({"kind": "session", "provider": "codex", "sessionId": "c1",
            "watchJob": "gone"});
        let mut open = gone.clone();
        open["path"] = json!(p.to_string_lossy());
        let mut cache = ContextCache::default();
        let mut run = |row: &Value| {
            let mut rows = vec![row.as_object().unwrap().clone()];
            cache.fill(&mut rows, &TextState::default(), &[], &env(&home), &home);
            rows.remove(0).remove("ctx")
        };
        assert_eq!(run(&gone), None);
        let want = json!({"used": 900, "ceiling": 1000, "compacts": false});
        assert_eq!(run(&open), Some(want));
    }

    /// Copilot CLI's file says how full a chat is in no way read here: its
    /// row has no figure, not one read by Claude's rules.
    #[test]
    fn only_claude_and_codex_have_a_figure() {
        let home = dir("context-others");
        let row = |provider: &str| {
            let p = home.join(format!("{provider}.jsonl"));
            put(&p, &[answer("claude-opus-5-6", 1000)]);
            let mut texts = TextState::default();
            texts.text.insert(
                "s1",
                TextEntry {
                    path: Some(p),
                    ..TextEntry::default()
                },
            );
            let row = json!({"kind": "session", "provider": provider, "sessionId": "s1"});
            let mut rows = vec![row.as_object().unwrap().clone()];
            ContextCache::default().fill(&mut rows, &texts, &[], &env(&home), &home);
            rows[0].contains_key("ctx")
        };
        assert!(row("claude"));
        assert!(!row("copilotcli"));
        assert!(!row("antigravity"));
    }

    #[test]
    fn a_pass_reads_only_so_many_transcripts() {
        let home = dir("context-bounded");
        let mut texts = TextState::default();
        let mut rows = Vec::new();
        for i in 0..READS + 3 {
            let sid = format!("s{i}");
            let p = home.join(format!("{sid}.jsonl"));
            put(&p, &[answer("claude-opus-5-6", 1000)]);
            texts.text.insert(
                sid.clone(),
                TextEntry {
                    path: Some(p),
                    ..TextEntry::default()
                },
            );
            let row = json!({"kind": "session", "provider": "claude", "sessionId": sid});
            rows.push(row.as_object().unwrap().clone());
        }
        let mut cache = ContextCache::default();
        let e = env(&home);
        let known = |rows: &[Row]| rows.iter().filter(|r| r.contains_key("ctx")).count();
        cache.fill(&mut rows, &texts, &[], &e, &home);
        assert_eq!(known(&rows), READS);
        cache.fill(&mut rows, &texts, &[], &e, &home);
        assert_eq!(known(&rows), READS + 3);
    }

    fn said(word: &str, loose: bool) -> Value {
        json!({"word": word, "loose": loose})
    }

    /// The rows' `modeSaid` after one pass, `Null` where there is none.
    fn modes(home: &Path, cache: &mut ContextCache, rows: &[Value], jobs: &[Value]) -> Vec<Value> {
        let mut rows: Vec<Row> = rows
            .iter()
            .map(|r| r.as_object().unwrap().clone())
            .collect();
        let jobs: Vec<JobView> = jobs
            .iter()
            .map(|j| JobView {
                job: j.clone(),
                first: String::new(),
            })
            .collect();
        cache.fill(&mut rows, &TextState::default(), &jobs, &env(home), home);
        rows.iter_mut()
            .map(|r| r.remove("modeSaid").unwrap_or(Value::Null))
            .collect()
    }

    #[test]
    fn an_open_claude_chat_says_its_rows_mode() {
        let home = dir("context-mode-claude");
        let row = |provider: &str, mode: Value| {
            json!({"kind": "session", "provider": provider, "sessionId": "s1", "mode": mode,
                "where": "terminal"})
        };
        let rows = [
            row("claude", json!("acceptEdits")),
            row("claude", json!("bypassPermissions")),
            row("claude", Value::Null),
            // nothing records an Antigravity or a Copilot chat's mode
            row("antigravity", json!("plan")),
            row("copilotcli", json!("plan")),
            row("copilot", json!("plan")),
            json!({"kind": "cutoff", "provider": "claude", "sessionId": "s1", "mode": "plan"}),
        ];
        let none = Value::Null;
        assert_eq!(
            modes(&home, &mut ContextCache::default(), &rows, &[]),
            [
                said("Accept edits", false),
                said("Bypass", true),
                none.clone(),
                none.clone(),
                none.clone(),
                none.clone(),
                none,
            ]
        );
    }

    #[test]
    fn an_open_codex_chat_says_its_last_turns_sandbox() {
        let home = dir("context-mode-codex");
        let turn = |sandbox: &str, approval: Value| {
            json!({"type": "turn_context", "payload":
                {"approval_policy": approval, "sandbox_policy": {"type": sandbox}}})
        };
        let chat = |name: &str, lines: &[Value]| {
            let p = home.join(format!("{name}.jsonl"));
            put(&p, lines);
            json!({"kind": "session", "provider": "codex", "sessionId": name, "mode": null,
                "path": p.to_string_lossy()})
        };
        let never = || json!("never");
        let rows = [
            chat(
                "last",
                &[
                    turn("danger-full-access", never()),
                    turn("read-only", never()),
                ],
            ),
            chat("loose", &[turn("danger-full-access", never())]),
            chat("asks", &[turn("danger-full-access", json!("on-request"))]),
            chat(
                "granular",
                &[turn("workspace-write", json!({"granular": {}}))],
            ),
            chat("unknown", &[turn("external-sandbox", never())]),
            chat("none", &[json!({"type": "event_msg", "payload": {}})]),
        ];
        assert_eq!(
            modes(&home, &mut ContextCache::default(), &rows, &[]),
            [
                said("Read only", false),
                said("Full access", true),
                said("Full access", false),
                said("Workspace write", false),
                Value::Null,
                Value::Null,
            ]
        );
    }

    #[test]
    fn a_queued_or_running_job_says_the_mode_it_runs_in() {
        let home = dir("context-mode-jobs");
        let mut cache = ContextCache::default();
        cache.sidebar.insert("open".to_string(), ());
        let mut jobs = Vec::new();
        let mut rows = Vec::new();
        let mut want = Vec::new();
        let mut add = |provider: &str, sid: &str, mut job: Value, say: Value| {
            let id = format!("{}", jobs.len());
            job["id"] = json!(id);
            if job.get("state").is_none() {
                job["state"] = json!("queued");
            }
            jobs.push(job);
            rows.push(
                json!({"key": format!("j:{id}"), "kind": "job", "provider": provider,
                "sessionId": sid}),
            );
            want.push(say);
        };
        let none = || Value::Null;
        // the job's own pick, else the chat's as it was queued
        add(
            "claude",
            "a",
            json!({"mode": "plan", "modeAtQueue": "auto"}),
            said("Plan", false),
        );
        add(
            "claude",
            "a",
            json!({"mode": null, "modeAtQueue": "auto", "state": "running"}),
            said("Auto", false),
        );
        add("claude", "a", json!({}), none());
        add(
            "claude",
            "a",
            json!({"mode": "plan", "state": "needs-input"}),
            none(),
        );
        // codex exec asks for nothing
        add(
            "codex",
            "shut",
            json!({"sandbox": "danger-full-access"}),
            said("Full access", true),
        );
        add(
            "codex",
            "shut",
            json!({"mode": "read-only", "sandbox": "danger-full-access"}),
            said("Read only", false),
        );
        add(
            "codex",
            "shut",
            json!({"sandbox": "workspace-write", "sandboxUnknown": "managed"}),
            none(),
        );
        // the sidebar runs it on the thread's own settings ...
        add("codex", "open", json!({"sandbox": "read-only"}), none());
        // ... unless a sandbox or a model was picked
        add(
            "codex",
            "open",
            json!({"mode": "read-only"}),
            said("Read only", false),
        );
        add(
            "codex",
            "open",
            json!({"sandbox": "read-only", "runModel": "m"}),
            said("Read only", false),
        );
        add(
            "antigravity",
            "g",
            json!({"modeAtQueue": "default"}),
            none(),
        );
        add(
            "antigravity",
            "g",
            json!({"mode": "acceptEdits"}),
            said("Accept edits", false),
        );
        add(
            "copilotcli",
            "p",
            json!({"mode": "bypassPermissions"}),
            said("Bypass", true),
        );
        add(
            "copilotcli",
            "p",
            json!({"modeAtQueue": "default"}),
            said("Default", false),
        );
        assert_eq!(modes(&home, &mut cache, &rows, &jobs), want);
    }

    /// A turn's sandbox stays the chat's however much is written after it,
    /// and what was read is not read again.
    #[test]
    fn a_codex_mode_is_kept_and_only_the_growth_is_read() {
        let p = dir("context-mode-growth").join("r.jsonl");
        let turn = |sandbox: &str| {
            json!({"type": "turn_context", "payload":
                {"approval_policy": "never", "sandbox_policy": {"type": sandbox}}})
        };
        let filler = |n: usize| json!({"type": "x", "pad": "p".repeat(n)});
        put(&p, &[turn("read-only")]);
        let first = read_codex(&p, None);
        let len = fs::metadata(&p).unwrap().len();
        let word = |r: &Reading| r.mode.as_ref().map(|m| m.word.clone());
        // past what a first read looks back
        put(&p, &[turn("read-only"), filler(9_000_000)]);
        let grown = read_codex(&p, Some((&first, len)));
        assert_eq!(word(&grown).as_deref(), Some("Read only"));
        // the old part changed under the same length: not looked at
        put(&p, &[turn("elsewhere"), filler(100_000)]);
        let again = read_codex(&p, Some((&first, len + 90_000)));
        assert_eq!(word(&again).as_deref(), Some("Read only"));
        // a newer turn in the growth is the chat's
        put(&p, &[turn("read-only"), turn("workspace-write")]);
        let newer = read_codex(&p, Some((&first, len)));
        assert_eq!(word(&newer).as_deref(), Some("Workspace write"));
    }

    #[test]
    fn a_job_with_an_image_goes_headless_and_says_its_sandbox() {
        let home = dir("context-mode-image");
        let mut cache = ContextCache::default();
        cache.sidebar.insert("open".to_string(), ());
        let row = |id: &str| {
            json!({"key": format!("j:{id}"), "kind": "job", "provider": "codex",
                "sessionId": "open"})
        };
        let job = |id: &str| {
            json!({"id": id, "state": "queued", "provider": "codex", "sessionId": "open",
                "sandbox": "read-only"})
        };
        put(&home.join("with/shot.PNG"), &[]);
        put(&home.join("without/notes.txt"), &[]);
        assert_eq!(
            modes(
                &home,
                &mut cache,
                &[row("with"), row("without")],
                &[job("with"), job("without")]
            ),
            [said("Read only", false), Value::Null]
        );
    }

    #[test]
    fn a_job_a_running_hub_holds_says_no_mode() {
        let home = dir("context-mode-hub");
        let store = home.join("antigravity");
        let path = store.join("brain/c1/.system_generated/logs/transcript.jsonl");
        put(&path, &[]);
        let row = json!({"key": "j:1", "kind": "job", "provider": "antigravity",
            "sessionId": "c1"});
        let job = json!({"id": "1", "state": "queued", "provider": "antigravity",
            "mode": "acceptEdits", "path": path.to_string_lossy()});
        let run = || {
            modes(
                &home,
                &mut ContextCache::default(),
                std::slice::from_ref(&row),
                std::slice::from_ref(&job),
            )
        };
        assert_eq!(run(), [said("Accept edits", false)]);
        put(
            &store.join("daemon/hub_1.json"),
            &[json!({"subclientType": "hub", "pid": std::process::id(), "httpPort": 1})],
        );
        assert_eq!(run(), [Value::Null]);
    }

    #[test]
    fn a_chats_row_a_run_rides_on_says_the_runs_mode() {
        let home = dir("context-mode-riding");
        let row = |provider: &str, status: &str| {
            json!({"kind": "session", "provider": provider, "sessionId": "s1",
                "status": status, "mode": "plan"})
        };
        let job = |provider: &str, state: &str| {
            json!({"id": provider, "state": state, "provider": provider, "sessionId": "s1",
                "mode": "bypassPermissions"})
        };
        let mut cache = ContextCache::default();
        let jobs = [
            job("claude", "running"),
            job("copilotcli", "running"),
            json!({"id": "cx", "state": "running", "provider": "codex", "sessionId": "s1"}),
        ];
        let rows = [
            row("claude", "running"),
            row("copilotcli", "running"),
            // no sandbox recorded: what the run uses
            row("codex", "running"),
            // one that waits changes nothing
            row("claude", "busy"),
        ];
        assert_eq!(
            modes(&home, &mut cache, &rows, &jobs),
            [
                said("Bypass", true),
                said("Bypass", true),
                said("Workspace write", false),
                said("Plan", false),
            ]
        );
    }

    #[test]
    fn the_branch_is_read_from_the_repositorys_files() {
        let root = dir("context-branch");
        let mut cache = ContextCache::default();
        let mut of = |p: &Path| cache.branch_of(&p.to_string_lossy());
        let repo = root.join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("src/deep")).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feature/x\n").unwrap();
        let want = Some("branch feature/x".to_string());
        assert_eq!(of(&repo), want);
        assert_eq!(of(&repo.join("src/deep")), want);
        // a worktree's .git file, its folder named both ways
        let held = root.join("held");
        fs::create_dir_all(&held).unwrap();
        fs::write(held.join("HEAD"), "1a2b3c4d5e6f\n").unwrap();
        let at = Some("detached at 1a2b3c4".to_string());
        for (name, to) in [
            ("wt-abs", held.to_string_lossy().into_owned()),
            ("wt-rel", "../held".to_string()),
        ] {
            let wt = root.join(name);
            fs::create_dir_all(&wt).unwrap();
            fs::write(wt.join(".git"), format!("gitdir: {to}\n")).unwrap();
            assert_eq!(of(&wt), at, "{name}");
        }
        assert_eq!(of(Path::new("\\\\server\\share\\repo")), None);
        assert_eq!(of(Path::new("")), None);
    }
}
