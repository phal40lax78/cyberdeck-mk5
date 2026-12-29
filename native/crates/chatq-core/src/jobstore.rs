//! A new job written to the store when the chat is already picked and its
//! info known: the number and id taken under data/job-numbers.lock, the
//! prompt file, the job's .json and the line in jobs.log. Parity is the value
//! read back (SPEC 2.2), not the bytes. Vector:
//! native/vectors/jobs-create.json. And a job taken out of it again
//! ([remove_job]); vector: native/vectors/jobs-remove.json. A new chat's
//! job ([create_new_chat_job]) is the section after [remove_job], with the
//! cases it refuses.
//!
//! Files given with the prompt ([create_job_with]), and the sync of a prompt's
//! markdown links into the job's folder, are [crate::attachsync]'s; a caller
//! whose prompt holds links it must not bring in passes `no_links`, as the
//! restart prompt and the phone's do.

use crate::attach::{self, Attachment};
use crate::attachsync::{self, Attach, Stop};
use crate::autoscan::marks::new_marker;
use crate::autostreak::{cut_id, cut_key};
use crate::fsx;
use crate::jobedit::{mode_refusal, model_refusal};
use crate::jobs::{files_with_id, ps_int, read_jobs, state_in};
use crate::json::{self, get, to_ps_string, truthy};
use crate::live::transcript::slug_in;
use crate::log::add_log_line_in;
use crate::paths::Paths;
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_in, stamp_utc};
use crate::title::format_title;
use crate::transcript::last_turn;
use chrono::Duration as Span;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What a continue job sends.
pub const CONTINUE_TEXT: &str = "Continue from where you left off.";

/// `$script:ChatqDot`
const DOT: char = '\u{b7}';

/// The chat row a new job is made for (the fields it reads).
#[derive(Clone, Debug, Default)]
pub struct NewRow {
    pub provider: String,
    pub id: String,
    pub title: String,
    /// `Titled`: where the title came from (`auto`, `renamed`, ...)
    pub titled: String,
    pub group: String,
    pub path: String,
    /// `When`: when the chat last did anything. Written as `chatWhen` in
    /// `zone`'s 'o' form, as the index writes it.
    pub when: Option<Instant>,
}

/// What the record keeps of the chat's info. A Claude chat has no sandbox,
/// effort or unknown sandbox, and no network; a Codex chat's `mode` is its
/// sandbox.
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub cwd: String,
    pub mode: Option<String>,
    pub model: Option<String>,
    /// `Sandbox`: a Codex chat's, a word codex takes
    pub sandbox: Option<String>,
    /// `Network`
    pub network: bool,
    /// `Effort`: written as `effortAtQueue`; empty is null
    pub effort: Option<String>,
    /// `SandboxUnknown`: the word its sandbox read that codex does not
    /// take; empty is null
    pub sandbox_unknown: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Prompt,
    Continue,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Prompt => "prompt",
            Kind::Continue => "continue",
        }
    }
}

/// What a new job is made from.
#[derive(Clone, Debug)]
pub struct NewJob<'a> {
    pub row: &'a NewRow,
    pub info: &'a Info,
    pub kind: Kind,
    /// ignored for [Kind::Continue], which sends [CONTINUE_TEXT]
    pub prompt: &'a str,
    /// `-Rule`: how the job came to be; empty is null
    pub rule: &'a str,
    /// `-NoLinks`: every `](` in a prompt is written `]\(`
    pub no_links: bool,
    /// `-Set`: put on the job before it is saved, in this order
    /// ([set_prop])
    pub set: Vec<(String, Value)>,
    /// `-LogNote`: more for the jobs.log line; empty adds nothing
    pub log_note: Option<&'a str>,
    /// the job's home: the chat's config dir, where the caller has resolved
    /// the environment's (CODEX_HOME for a Codex chat, CLAUDE_CONFIG_DIR for
    /// the rest); empty or None is null
    pub home: Option<&'a str>,
    /// `-Mode`: the job's own permission mode (a sandbox word for Codex);
    /// saved as `mode`
    pub mode: Option<&'a str>,
    /// `-Model`: the model this run is to use; saved as `runModel`
    pub model: Option<&'a str>,
}

/// What [create_job] made.
#[derive(Clone, Debug)]
pub struct Created {
    pub job: Value,
    pub seq: i64,
    pub id: String,
    /// the job's folder as the attachment listing gives it, in order
    pub files: Vec<Attachment>,
    /// the files its prompt linked to that could not be taken in
    pub missed: Vec<String>,
}

/// The number, id and prompt file [take_slot] took.
/// Public for the editor's two calls (`chatqd job slot` and `register`),
/// which take it and use it in two processes.
pub struct Slot {
    pub seq: i64,
    pub id: String,
    pub file: String,
    pub path: PathBuf,
    /// what the prompt file holds until the prompt is written
    pub header: String,
}

/// The prompt file's name for a chat's title: `\ / : * ? " < > | % ^ & !` and
/// the C0 controls become `_`, then each run of white space (`\s`, which is
/// [char::is_whitespace] here: .NET's `\s` takes the same 25 characters)
/// one space, trimmed, cut at 50 UTF-16 units, trailing `.` and space cut
/// off. Where the cut would leave half of a surrogate pair, the half is
/// dropped (SPEC "Differs on purpose").
pub fn safe_name(text: &str) -> String {
    let mut t = String::new();
    let mut in_space = false;
    for c in text.chars() {
        let c = if matches!(
            c,
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '%' | '^' | '&' | '!'
        ) || c <= '\u{1f}'
        {
            '_'
        } else {
            c
        };
        if c.is_whitespace() {
            if !in_space {
                t.push(' ');
            }
            in_space = true;
        } else {
            t.push(c);
            in_space = false;
        }
    }
    let t = t.trim();
    let units: Vec<u16> = t.encode_utf16().collect();
    let cut = if units.len() > 50 {
        let end = if (0xD800..=0xDBFF).contains(&units[49]) {
            49
        } else {
            50
        };
        String::from_utf16_lossy(&units[..end])
    } else {
        t.to_string()
    };
    cut.trim_end_matches(['.', ' ']).to_string()
}

/// `$name -replace '-{2,}', '-'`: no run of dashes survives into the
/// header's comment, so no title can close it early.
fn collapse_dashes(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in name.chars() {
        if c == '-' {
            if !prev_dash {
                out.push(c);
            }
            prev_dash = true;
        } else {
            out.push(c);
            prev_dash = false;
        }
    }
    out
}

/// One past the highest number taken. A number is taken by an open job
/// (queued, running or needs-input, or failed with `endedAt` within 12 h of
/// `now`) and by a `#<n> ` file in the queue folder no job's `promptFile`
/// claims, a Hidden one not counting. A seq a 32-bit int cannot read is not
/// counted.
pub fn new_seq(p: &Paths, fl: Flavour, zone: Zone, now: Instant) -> i64 {
    let queue = p.queue_dir();
    let since = now - Span::hours(12);
    let mut max = 0i64;
    let mut claimed: HashSet<String> = HashSet::new();
    for j in read_jobs(&queue, fl) {
        let pf = to_ps_string(get(Some(&j), "promptFile"));
        if !pf.is_empty() {
            claimed.insert(pf.to_lowercase());
        }
        let open = state_in(&j, &["queued", "running", "needs-input"])
            || (state_in(&j, &["failed"])
                && date_of_in(get(Some(&j), "endedAt"), fl, zone).is_some_and(|d| d > since));
        if open && let Some(n) = ps_int(get(Some(&j), "seq"), fl) {
            max = max.max(i64::from(n));
        }
    }
    if let Ok(rd) = fs::read_dir(&queue) {
        for e in rd.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_file()) || hidden(&e) {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if claimed.contains(&name.to_lowercase()) {
                continue;
            }
            if let Some(n) = numbered(&name) {
                max = max.max(n);
            }
        }
    }
    max + 1
}

/// A file left out of the listing: one with the Hidden attribute (a System
/// one is listed). Windows only.
#[cfg(windows)]
fn hidden(e: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    e.metadata()
        .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
}

#[cfg(not(windows))]
fn hidden(_: &fs::DirEntry) -> bool {
    false
}

/// `^#(\d{1,9}) `: the number a prompt file's name holds.
fn numbered(name: &str) -> Option<i64> {
    let rest = name.strip_prefix('#')?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits) && rest[digits..].starts_with(' ') {
        rest[..digits].parse().ok()
    } else {
        None
    }
}

/// A random word: std's hasher keys are the OS's, so the same input gives
/// another word each time.
fn noise() -> u64 {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    RandomState::new().hash_one(t)
}

/// `#<n> <title>.md`. A done job keeps its file and not its number, so where
/// that name is taken it is `#<n> <title> (2).md`, (3) and so on, and the
/// number stays.
pub fn prompt_file_name(queue: &Path, seq: i64, name: &str) -> String {
    let base = format!("#{seq} {}", safe_name(name));
    let mut file = format!("{base}.md");
    let mut n = 2;
    while queue.join(&file).exists() {
        file = format!("{base} ({n}).md");
        n += 1;
    }
    file
}

/// A new job's number, id and prompt file, the file written now with the
/// header alone and the id's folder made, so both hold their names until the
/// job's .json does. Taken holding data/job-numbers.lock; a lock not had
/// within 3 s takes them without it, rather than make no job.
pub fn take_slot(
    p: &Paths,
    row: &NewRow,
    name: &str,
    fl: Flavour,
    zone: Zone,
    now: Instant,
) -> io::Result<Slot> {
    let queue = p.queue_dir();
    fs::create_dir_all(&queue)?;
    let _lock = fsx::lock_for(&p.seq_lock(), Duration::from_secs(3));
    let seq = new_seq(p, fl, zone, now);
    let hex: String = if row.id.is_empty() {
        format!("{:04x}", noise() & 0xffff)
    } else {
        row.id.chars().take(4).collect()
    };
    let base = format!("{}-{hex}", zone.wall(now).format("%Y%m%d-%H%M%S"));
    let mut id = base.clone();
    let mut n = 2;
    while queue.join(format!("{id}.json")).exists() || queue.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    let file = prompt_file_name(&queue, seq, name);
    let slot = Slot {
        seq,
        path: queue.join(&file),
        header: format!(
            "<!-- chatq: prompt for '{}' ({}). Everything after this comment is sent as it is when the limit resets. Save and close the tab to queue it; leave it empty to cancel. -->\n\n",
            collapse_dashes(name),
            row.provider
        ),
        file,
        id,
    };
    fs::create_dir_all(queue.join(&slot.id))?;
    fsx::save_text(&slot.path, &slot.header)?;
    Ok(slot)
}

/// A property set on a job as a map: one it has, found by name in any case,
/// is replaced where it stands; any other is added at the end.
fn set_prop(job: &mut Map<String, Value>, name: &str, value: Value) {
    let key = if job.contains_key(name) {
        Some(name.to_string())
    } else {
        job.keys().find(|k| json::member_eq(k, name)).cloned()
    };
    job.insert(key.unwrap_or_else(|| name.to_string()), value);
}

/// The job as <id>.json holds it, in its 44 keys' order. Nothing is written.
/// `title` is the job's own, the held one or the row's; one `now` serves
/// `createdAt` and the history's first line.
fn job_record(
    j: &NewJob,
    seq: i64,
    id: &str,
    prompt_file: &str,
    title: &str,
    now: Instant,
    zone: Zone,
) -> Map<String, Value> {
    let row = j.row;
    let at = stamp_utc(now);
    let text = |s: &str| (!s.is_empty()).then(|| s.to_string());
    let info_text = |s: &Option<String>| s.as_deref().and_then(text);
    // json! recurses once per key: the record is built in three parts
    let mut m = Map::new();
    m.extend(parts(json!({
        "v": 1,
        "id": id,
        "seq": seq,
        "provider": row.provider,
        "sessionId": text(&row.id),
        "title": title,
        "group": row.group,
        "path": text(&row.path),
        "cwd": j.info.cwd,
        "home": j.home.and_then(text),
        "chatWhen": row.when.map(|w| stamp_in(w, zone)),
        "typed": null,
        "rule": text(j.rule),
        "score": null,
        "runnerUp": null,
        "kind": j.kind.word(),
        "promptFile": prompt_file,
        "mode": j.mode.and_then(text),
        "modeAtQueue": j.info.mode,
        "model": j.info.model,
        "runModel": j.model.filter(|m| !m.is_empty()).map(str::trim),
    })));
    m.extend(parts(json!({
        "first": null,
        "sandbox": j.info.sandbox,
        "network": j.info.network,
        "notBefore": null,
        "state": "queued",
        "attempts": 0,
        "retryAs": "full",
        "autoContinue": false,
        "auto": false,
        "cutUuid": null,
        "deferUntil": null,
        "deferWhy": null,
        "deferredSince": null,
        "busyAlerted": false,
    })));
    m.extend(parts(json!({
        "createdAt": at,
        "startedAt": null,
        "endedAt": null,
        "runnerPid": null,
        "result": null,
        "history": [{ "at": at, "state": "queued", "why": "added" }],
        "sendNow": false,
        "effortAtQueue": info_text(&j.info.effort),
        "sandboxUnknown": info_text(&j.info.sandbox_unknown),
    })));
    m
}

/// The pairs of a JSON object value.
fn parts(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// The neutral title a phone-made chat still runs under, for a job into it.
/// None unless the row is a Claude chat with an id whose title is not
/// Claude's own (`auto`) or its user's (`renamed`); else the first job of it,
/// in the queue order, that holds one (`Some("")` when that job's title is
/// empty), else the chat's mark in data/held-titles.json.
pub fn held_title(p: &Paths, row: &NewRow, fl: Flavour, zone: Zone) -> Option<String> {
    if !json::ieq(&row.provider, "claude") || row.id.is_empty() {
        return None;
    }
    if json::ieq(&row.titled, "auto") || json::ieq(&row.titled, "renamed") {
        return None;
    }
    for j in crate::jobs::get_jobs(&p.queue_dir(), fl, zone) {
        if json::ieq(&to_ps_string(get(Some(&j), "sessionId")), &row.id)
            && truthy(get(Some(&j), "titleHeld"))
        {
            return Some(to_ps_string(get(Some(&j), "title")));
        }
    }
    let o = fsx::read_json(&p.held_titles(), fl)?;
    let mark = get(Some(&o), &row.id)?;
    let title = get(Some(mark), "title");
    truthy(title).then(|| to_ps_string(title))
}

/// The refusals of a new job, in order: the model's name, the chat's
/// provider, the mode, then an empty prompt. (The refusal of files given with
/// a continue comes before the empty prompt's, which a continue never meets:
/// [create_job_with] makes it.) The console's Send asks it too, to say one of
/// these before [Info]'s own error, or for a chat no job can go into.
pub fn refusal(j: &NewJob) -> Option<String> {
    if let Some(why) = model_refusal(j.model.unwrap_or_default()) {
        return Some(format!("{why} - nothing queued"));
    }
    let provider = &j.row.provider;
    if !["codex", "claude", "antigravity", "copilotcli"]
        .iter()
        .any(|p| json::ieq(provider, p))
    {
        return Some(format!(
            "only a Claude, Codex, Antigravity or Copilot CLI chat can take a prompt - nothing can resume a {provider} chat"
        ));
    }
    if let Some(why) = mode_refusal(provider, j.mode.unwrap_or_default()) {
        return Some(format!("{why} - nothing queued"));
    }
    if j.kind != Kind::Continue && j.prompt.trim().is_empty() {
        return Some("empty prompt - nothing queued".to_string());
    }
    None
}

/// [create_job_with] for a job with no file of its own and no step to fall
/// back to ([Attach::step] off). A prompt that links to a file in the queue
/// folder is synced all the same; one the sync cannot be sure of
/// ([attachsync::leave_to_step]) is queued with its links left as they are.
pub fn create_job(
    p: &Paths,
    j: &NewJob,
    fl: Flavour,
    zone: Zone,
    now: Instant,
) -> Result<Created, String> {
    create_job_with(p, j, &Attach::default(), fl, zone, now).map_err(|s| match s {
        Stop::Said(text) => text,
        // no step is asked for, and no file is given: none arises
        Stop::Step(why) => format!("{why} - nothing queued"),
    })
}

/// A new job for a chat already picked, its `info` given: the refusals, the
/// held title, the slot, the files `att` brings (before the prompt file: one
/// that cannot be copied stops the job, takes back what went in, and gives
/// the number back), the prompt file, the record with `set` put on it,
/// <id>.json, the links of the prompt synced into the id's folder, that folder
/// taken away again if it holds nothing, and the line in jobs.log. An IO
/// error comes back as Err with the files left as they stand at that point:
/// nothing is cleaned up but the files given, taken back out. Err(Stop::Step)
/// writes nothing: a Send [attachsync::leave_to_step] names is refused. The
/// watcher is not started.
pub fn create_job_with(
    p: &Paths,
    j: &NewJob,
    att: &Attach,
    fl: Flavour,
    zone: Zone,
    now: Instant,
) -> Result<Created, Stop> {
    if let Some(e) = refusal(j) {
        return Err(Stop::Said(e));
    }
    if j.kind == Kind::Continue && att.any() {
        return Err(Stop::Said(
            "-Continue sends \"continue\" and nothing else - give the files with -Prompt instead"
                .to_string(),
        ));
    }
    let held = held_title(p, j.row, fl, zone).filter(|t| !t.is_empty());
    let title = held.as_deref().unwrap_or(&j.row.title);
    let io = |e: io::Error| Stop::Said(e.to_string());
    let slot = take_slot(p, j.row, title, fl, zone, now).map_err(io)?;
    let body = match j.kind {
        Kind::Continue => CONTINUE_TEXT.to_string(),
        Kind::Prompt if j.no_links => j.prompt.replace("](", "]\\("),
        Kind::Prompt => j.prompt.to_string(),
    };
    let dir = p.queue_dir().join(&slot.id);
    let text = format!("{}{body}", slot.header);
    let unsure = attachsync::leave_to_step(p, &dir, &text, att, j.no_links);
    if let (Some(why), true) = (unsure, att.step) {
        let _ = fs::remove_file(&slot.path);
        let _ = fs::remove_dir(&dir);
        return Err(Stop::Step(why));
    }
    let taken = if att.any() {
        attachsync::save_sources(&dir, att).map_err(|stop| {
            let _ = fs::remove_file(&slot.path);
            match stop {
                Stop::Said(m) => {
                    Stop::Said(format!("a file could not be copied - nothing queued: {m}"))
                }
                step => step,
            }
        })?
    } else {
        Vec::new()
    };
    // a write that fails after the files went in: they go back, so the
    // console's chips still name them
    let prompt_path = slot.path.clone();
    let undo = |e: io::Error| {
        if taken.is_empty() {
            return io(e);
        }
        let back = attachsync::put_back(&dir, &taken);
        let _ = fs::remove_file(&prompt_path);
        Stop::Said(attachsync::say_left(&dir, e.to_string(), back))
    };
    fsx::save_text(&slot.path, &text).map_err(undo)?;
    let sync = !j.no_links && unsure.is_none();
    register_job(p, j, slot, title, held.is_some(), sync, zone, now).map_err(undo)
}

/// The second half of [create_job_with], on a slot whose prompt file is
/// written: the record with `set` put on it and `titleHeld` where `held`,
/// <id>.json, the prompt's links synced where `sync`, the empty folder's
/// removal and the log line. No title is looked up: `title` is the job's.
/// Err only where <id>.json was not written.
#[allow(clippy::too_many_arguments)]
pub fn register_job(
    p: &Paths,
    j: &NewJob,
    slot: Slot,
    title: &str,
    held: bool,
    sync: bool,
    zone: Zone,
    now: Instant,
) -> io::Result<Created> {
    let mut rec = job_record(j, slot.seq, &slot.id, &slot.file, title, now, zone);
    for (k, v) in &j.set {
        set_prop(&mut rec, k, v.clone());
    }
    if held {
        set_prop(&mut rec, "titleHeld", Value::Bool(true));
    }
    let job = Value::Object(rec);
    let field = |name: &str| to_ps_string(get(Some(&job), name));
    let queue = p.queue_dir();
    fsx::save_text(
        &queue.join(format!("{}.json", field("id"))),
        &json::to_pretty(&job),
    )?;
    let missed = if sync {
        attachsync::sync(p, &slot.id, &slot.path)
    } else {
        Vec::new()
    };
    let files = attach::list_for(p, &slot.id);
    let _ = fs::remove_dir(queue.join(field("id")));
    let note = j
        .log_note
        .filter(|n| !n.is_empty())
        .map(|n| format!(", {n}"))
        .unwrap_or_default();
    let count = match files.len() {
        0 => String::new(),
        1 => ", 1 file".to_string(),
        n => format!(", {n} files"),
    };
    let _ = add_log_line_in(
        &p.log_dir(),
        "jobs.log",
        &format!(
            "#{} queued ({}{note}{count}) {DOT} {}",
            field("seq"),
            field("kind"),
            field("title")
        ),
        now,
        zone,
    );
    Ok(Created {
        seq: slot.seq,
        id: slot.id,
        job,
        files,
        missed,
    })
}

/// What [remove_job] came to: removed, or one of its three refusals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removed {
    /// the job file is gone, and what went with it
    Ok,
    /// the id is in this many job files: none is touched, and the line says so
    Twin(usize),
    /// the file says `running`, whatever the caller's copy does
    Running,
    /// the job file stayed through its 3 tries (a reader holds it open):
    /// nothing else is touched, and nothing is logged
    InUse,
}

/// `$j.<name>` as a string, for a log line.
fn text_of(job: &Value, name: &str) -> String {
    to_ps_string(get(Some(job), name))
}

/// The path of the one job [read_jobs] found by `id`: the file holding it,
/// else (a file that holds a list of jobs registers none of them)
/// `<id>.json`.
fn job_path(p: &Paths, id: &str, fl: Flavour) -> PathBuf {
    let own = || PathBuf::from(crate::paths::join(&p.queue, &format!("{id}.json")));
    let names = files_with_id(&p.queue_dir(), id, fl);
    let [name] = names.as_slice() else {
        return own();
    };
    let file = p.queue_dir().join(name);
    match fsx::read_json(&file, fl) {
        Some(Value::Array(a)) if a.len() > 1 => own(),
        _ => file,
    }
}

/// A folder removed with all that can go: one that cannot (it is held open)
/// left with the folders above it, where `fs::remove_dir_all` stops at the
/// first, and errors let be. A link (symlink or junction) is removed itself
/// and not followed: on Windows a link to a folder goes by `remove_dir`, not
/// `remove_file`.
fn remove_tree(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        let kind = e.file_type();
        if kind.as_ref().is_ok_and(|t| t.is_symlink()) {
            let _ = fs::remove_file(&path).or_else(|_| fs::remove_dir(&path));
        } else if kind.is_ok_and(|t| t.is_dir()) {
            remove_tree(&path);
        } else {
            let _ = fs::remove_file(path);
        }
    }
    let _ = fs::remove_dir(dir);
}

/// A waiting continue about to be removed marks the cut-off it was for as
/// answered, so auto-continue does not queue it again. An auto job's marker
/// is there from before its job; one you queued, or a prompt a run left at
/// the limit (`retryAs`), has none, and the next scan put it back within
/// seconds. The marker made, for the caller to take away where the job stays;
/// None where the chat's last turn is no cut-off, or there is a marker
/// already.
fn mark_removed(
    p: &Paths,
    job: &Value,
    by: &str,
    fl: Flavour,
    zone: Zone,
    now: Instant,
) -> Option<PathBuf> {
    let is = |name: &str, word: &str| json::ieq(&text_of(job, name), word);
    if !state_in(job, &["queued"])
        || !(is("kind", "continue") || is("retryAs", "continue"))
        || !(is("provider", "claude") || is("provider", ""))
    {
        return None;
    }
    let (sid, path) = (text_of(job, "sessionId"), text_of(job, "path"));
    if path.is_empty() {
        return None;
    }
    let last = last_turn(Path::new(&path), fl, zone).ok()??;
    if !(last.limit || last.overloaded) {
        return None;
    }
    let key = cut_key(&sid, &last.uuid, last.at)?;
    let body = json!({
        "at": stamp_utc(now),
        "answer": "continue",
        "source": by,
        "seq": [get(Some(job), "seq")],
        "sessionId": sid,
        "cutUuid": cut_id(&key),
        "cutAt": last.at.map(stamp_utc),
        "resetsAt": last.resets_at.filter(|_| last.limit).map(stamp_utc),
        "jobId": text_of(job, "id"),
        "why": if last.limit { "limit" } else { "overloaded" },
    });
    let dir = p.auto_dir();
    new_marker(&dir, &key, &body)
        .is_ok_and(|made| made)
        .then(|| dir.join(format!("{key}.json")))
}

/// A job and everything it has, removed. The job is found again by its id, so
/// its state is the file's now and the file removed is its own, whatever it
/// is named; a job the queue no longer holds is taken as the caller has it,
/// its file `<id>.json`. An id two files hold is no one job: the line says so
/// and neither is touched. A running job is refused. The job file goes first,
/// in 3 tries 100 ms apart (a reader holding it open is waited out), and
/// where it stays nothing else is touched and nothing logged. Before it, a
/// waiting continue's cut-off is marked ([mark_removed]): a scan between the
/// two would queue it again. Then the prompt, data/logs/<id>.jsonl and
/// data/run-settings/<id>.json, as files only (a job naming no promptFile
/// names the queue folder), the job's folder with what is in it, and the
/// line `removed by <by>`. What cannot be removed is let be.
pub fn remove_job(
    p: &Paths,
    job: &Value,
    by: &str,
    fl: Flavour,
    zone: Zone,
    now: Instant,
) -> Removed {
    let log = |text: String| {
        let _ = add_log_line_in(&p.log_dir(), "jobs.log", &text, now, zone);
    };
    let id = text_of(job, "id");
    let same: Vec<Value> = read_jobs(&p.queue_dir(), fl)
        .into_iter()
        .filter(|j| json::ieq(&text_of(j, "id"), &id))
        .collect();
    if same.len() > 1 {
        log(format!(
            "#{} not removed - its id is in {} job files {DOT} {}",
            text_of(job, "seq"),
            same.len(),
            text_of(job, "title")
        ));
        return Removed::Twin(same.len());
    }
    let job = same.first().unwrap_or(job);
    let id = text_of(job, "id");
    let file = if same.is_empty() {
        PathBuf::from(crate::paths::join(&p.queue, &format!("{id}.json")))
    } else {
        job_path(p, &id, fl)
    };
    if state_in(job, &["running"]) {
        return Removed::Running;
    }
    let mark = mark_removed(p, job, by, fl, zone, now);
    for _ in 0..3 {
        if !file.exists() {
            break;
        }
        let _ = fs::remove_file(&file);
        if file.exists() {
            sleep(Duration::from_millis(100));
        }
    }
    if file.exists() {
        if let Some(m) = mark {
            let _ = fs::remove_file(m);
        }
        return Removed::InUse;
    }
    let join = crate::paths::join;
    for path in [
        join(&p.queue, &text_of(job, "promptFile")),
        join(&p.logs, &format!("{id}.jsonl")),
        join(&join(&p.data, "run-settings"), &format!("{id}.json")),
    ] {
        let path = PathBuf::from(path);
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
    let attach = PathBuf::from(join(&p.queue, &id));
    if attach.is_dir() {
        remove_tree(&attach);
    } else if attach.exists() {
        let _ = fs::remove_file(&attach);
    }
    log(format!(
        "#{} removed by {by} (was {}) {DOT} {}",
        text_of(job, "seq"),
        text_of(job, "state"),
        text_of(job, "title")
    ));
    Removed::Ok
}

// ---- + New chat's Send -----------------------------------------------------
//
// A job of kind `new` with a folder: a brand-new Claude chat in it, its
// session id chosen now. Here: the folder's row and info [new_chat_target],
// its title [new_chat_title] (over `title::format_title`), the prompt's first
// line (`board::prompt_stats`), the folder's slug
// (`live::transcript::slug_in`), and [write_held_mark] for a new job `set`
// put `titleHeld` on. The job itself, with the files and links the Send
// brings, is [create_job_with]'s, as it is: only its refusals' order (the
// model, the folder, the prompt, then the mode) and the record's `kind` (put
// on it by `set`, in the place it holds) are this section's. The phone's new
// chat is made here too ([crate::phonejob::plan_new_chat], which asks
// [check_new_chat_job] first).
//
// The folder is any one that is there once made absolute, as
// `[IO.Path]::GetFullPath` does on Windows: a network or mapped drive too,
// asked under [fsx::folder_there]'s limit.
//
// Refused ([NewChatErr::Step]), where this code cannot be sure it reads a file
// or a text as PowerShell reads it:
// - `titleHeld` set while data/held-titles.json is not a plain object of
//   {title, at} marks as this code writes them (a job stamp's form): a file
//   that does not read as it stands is one this crate never rewrites (SPEC
//   2.2), and PowerShell 7 writes other stamps back changed;
// - under pwsh 7, a held-titles.json of 200 marks or more: it reads the
//   stamps as [datetime], and the newest 200 were sorted by their
//   culture-formatted text;
// - under 5.1, a first line with a format character (`\p{Cf}`) other than
//   those the vector holds against both editions: .NET Framework's Unicode
//   table is older than this crate's (it has the soft hyphen U+00AD, which
//   it keeps, as a dash).
// Under pwsh 7 the marks already there come back with their stamps as a
// [datetime] writes them (fraction digits that are zero cut: `...00:00:00Z`).
// The mark's 200-newest cap is held by a unit test (under 5.1), not
// by the vector: its answer would be 200 marks. The sort is by `at` as a
// string. The vector does not hold the ORDER of the marks in the file under
// pwsh 7 (it was made by a sort on the culture text of each [datetime], such
// as `12/31/2025 ...`, which does not order as ISO does across a month or a
// year): this code writes them newest first by ISO, the vector reads them
// back by name, and nothing reads the file by position (a mark is looked up
// by its chat's id). Only which 200 are kept would differ, and a file of 200
// marks is refused above.

/// What a new chat's Send is given besides the job: where, and under whose
/// home. The job's own fields come in the `template` of [create_new_chat_job].
#[derive(Clone, Copy, Debug)]
pub struct NewChat<'a> {
    /// `-Cwd` as typed
    pub cwd: &'a str,
    /// `-Title`; empty names the chat after the prompt's first line
    pub title: &'a str,
    /// the folder a relative `cwd` is made absolute against: the process's
    /// own, which for the console's Send is the user's home
    pub base: &'a Path,
    /// `$script:ChatClaudeHome`: where the chat's transcript will be
    pub claude_home: &'a str,
}

/// Why a new chat was not written here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewChatErr {
    /// a new job's own refusal, in its words (or an IO error's text)
    Refused(String),
    /// refused as unsure, and why (the module's list above)
    Step(&'static str),
}

/// `[guid]::NewGuid().ToString()`: 122 random bits as a version 4 GUID. The
/// words are `noise`'s, which is enough for an id and no secret.
pub fn new_guid() -> String {
    let (a, b) = (noise().to_be_bytes(), noise().to_be_bytes());
    let mut x = [0u8; 16];
    x[..8].copy_from_slice(&a);
    x[8..].copy_from_slice(&b);
    x[6] = (x[6] & 0x0f) | 0x40;
    x[8] = (x[8] & 0x3f) | 0x80;
    let h: String = x.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// The prompt's first line that is not blank, a control or format character
/// (`\p{Cc}`, `\p{Cf}`) a space (an astral one is left: .NET sees two
/// surrogates), cut to 60. Err for a format character 5.1's older Unicode
/// table may class otherwise (the module's list); the soft hyphen is its one
/// known difference, and stays there.
///
/// Deferred: DEFERRED.md "What the console still leaves to steps"
pub fn new_chat_title(prompt: &str, fl: Flavour) -> Result<String, &'static str> {
    let first = crate::board::prompt_stats(prompt).first;
    let spaced = blank_controls(&first, fl)
        .ok_or("a first line with a format character 5.1 may class otherwise")?;
    Ok(format_title(&spaced, 60))
}

/// `-replace '[\p{Cc}\p{Cf}]', ' '` as .NET makes it of `text`: an astral one
/// is left. None where 5.1's older Unicode table may class a format character
/// otherwise; the soft hyphen is its one known difference, and stays there.
pub(crate) fn blank_controls(text: &str, fl: Flavour) -> Option<String> {
    static CTRL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"[\p{Cc}\p{Cf}]").expect("the control pattern is valid")
    });
    let mut unsure = false;
    let spaced = CTRL.replace_all(text, |m: &regex::Captures| {
        let c = m[0].chars().next().unwrap_or(' ');
        // .NET's regex reads UTF-16 units: an astral character (the tags of a
        // flag emoji, U+E0020..E007F, are \p{Cf}) is two surrogates, \p{Cs},
        // which the pattern does not match, in either edition
        if u32::from(c) > 0xFFFF {
            return m[0].to_string();
        }
        if fl == Flavour::Desktop && !c.is_control() {
            match c {
                '\u{ad}' => return m[0].to_string(),
                '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{feff}' => {}
                _ if c.is_ascii() => {}
                _ => unsure = true,
            }
        }
        " ".to_string()
    });
    (!unsure).then(|| spaced.into_owned())
}

/// `[IO.Path]::GetFullPath($Cwd)` against `base`: None for none given, or a
/// path Windows will not make (a NUL).
fn full_path(cwd: &str, base: &Path) -> Option<String> {
    if cwd.is_empty() {
        return None;
    }
    let p = std::path::absolute(base.join(cwd)).ok()?;
    #[cfg(not(windows))]
    let p = dots_resolved(&p);
    p.to_str().map(str::to_string)
}

/// `p`, absolute, with each `..` taking the folder before it, as .NET's
/// GetFullPath does everywhere and [std::path::absolute] on Windows only.
#[cfg(not(windows))]
fn dots_resolved(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::from("/");
    for c in p.components() {
        match c {
            Component::Normal(n) => out.push(n),
            Component::ParentDir => {
                out.pop();
            }
            _ => {}
        }
    }
    out
}

fn no_such_folder(cwd: &str) -> NewChatErr {
    NewChatErr::Refused(format!("no such folder: {cwd}"))
}

/// Why a folder that was asked about takes no chat; None where it is there.
fn folder_refused(there: fsx::Folder, cwd: &str) -> Option<NewChatErr> {
    match there {
        fsx::Folder::There => None,
        fsx::Folder::Gone => Some(no_such_folder(cwd)),
        fsx::Folder::NoAnswer => Some(NewChatErr::Refused(format!(
            "the folder did not answer in time: {cwd}"
        ))),
    }
}

/// The row and info of a new chat in `cwd`, its session id chosen now (a
/// transcript's path is known from the start:
/// <claude home>/projects/<slug>/<sid>.jsonl). `cwd` made absolute against
/// `base`, a drive's root as it is (`C:\`) and any other folder with its
/// trailing separators cut; it must be a folder that is there. `title`, else
/// the prompt's first line. Writes nothing. Claude's row only: an
/// Antigravity one (no id until the first run) is not made.
/// Deferred: DEFERRED.md "A new Antigravity chat from the console or the phone"
pub fn new_chat_target(
    cwd: &str,
    title: &str,
    prompt: &str,
    base: &Path,
    claude_home: &str,
    fl: Flavour,
) -> Result<(NewRow, Info), NewChatErr> {
    let Some(mut dir) = full_path(cwd, base) else {
        return Err(no_such_folder(cwd));
    };
    // C:\ stays C:\ - as a working folder C: is wherever that drive last was
    if dir.len() > 3 || !cfg!(windows) && dir.len() > 1 {
        dir = dir.trim_end_matches(['\\', '/']).to_string();
    }
    if let Some(e) = folder_refused(fsx::folder_there(Path::new(&dir), fsx::FOLDER_WAIT), cwd) {
        return Err(e);
    }
    let sid = new_guid();
    let slug = slug_in(&dir, fl);
    let title = if title.is_empty() {
        new_chat_title(prompt, fl).map_err(NewChatErr::Step)?
    } else {
        title.to_string()
    };
    let path = crate::paths::join(
        &crate::paths::join(&crate::paths::join(claude_home, "projects"), &slug),
        &format!("{sid}.jsonl"),
    );
    let row = NewRow {
        provider: "claude".into(),
        id: sid,
        title,
        titled: String::new(),
        group: slug,
        path,
        when: None,
    };
    let info = Info {
        cwd: dir,
        mode: Some("default".into()),
        ..Info::default()
    };
    Ok((row, info))
}

/// The marks of data/held-titles.json, in the file's order, when it is
/// absent (none) or an object of `{title, at}` marks with a job stamp's
/// form: what [write_held_mark] can write back so that either PowerShell
/// edition reads it the same. None for any other file.
///
/// Deferred: DEFERRED.md "What the console still leaves to steps"
fn held_marks(p: &Paths, fl: Flavour) -> Option<Vec<(String, Value)>> {
    static STAMP: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{7}Z\z")
            .expect("the stamp pattern is valid")
    });
    let path = p.held_titles();
    if !path.exists() {
        return Some(Vec::new());
    }
    let (_, read) = fsx::read_json_raw(&path, fl)?;
    if read.repaired || read.lossy {
        return None;
    }
    let Value::Object(o) = read.value? else {
        return None;
    };
    let mut marks = Vec::new();
    for (k, v) in o {
        let m = v.as_object()?;
        let title = matches!(m.get("title"), Some(Value::String(s)) if !s.is_empty());
        let at = matches!(m.get("at"), Some(Value::String(s)) if STAMP.is_match(s));
        if m.len() != 2 || !title || !at {
            return None;
        }
        marks.push((k, v));
    }
    // pwsh 7 cuts the newest 200 by text it makes of a [datetime]
    if fl == Flavour::Core && marks.len() >= 200 {
        return None;
    }
    Some(marks)
}

/// A stamp as pwsh 7 writes it back, once it has read it as a [datetime]:
/// the fraction's trailing zeros cut, and the dot with them if none is left.
fn core_stamp(at: &str) -> String {
    match (at.get(..19), at.get(20..27)) {
        (Some(head), Some(frac)) if at.len() == 28 => match frac.trim_end_matches('0') {
            "" => format!("{head}Z"),
            f => format!("{head}.{f}Z"),
        },
        _ => at.to_string(),
    }
}

/// The chat's mark among the `marks` [held_marks] read becomes `title` as of
/// `now`, or, for an empty `title`, goes. Only the newest 200 are kept. Best
/// effort: an IO error is let be.
fn write_held_mark(
    p: &Paths,
    sid: &str,
    title: &str,
    mut marks: Vec<(String, Value)>,
    now: Instant,
) {
    // `$map` is case-blind: the chat's mark is replaced where it stands
    let at = marks.iter().position(|(k, _)| k.eq_ignore_ascii_case(sid));
    if title.is_empty() {
        let Some(at) = at else { return };
        marks.remove(at);
    } else {
        let mark = json!({ "title": title, "at": stamp_utc(now) });
        match at {
            Some(i) => marks[i].1 = mark,
            None => marks.push((sid.to_string(), mark)),
        }
    }
    let stamp = |m: &(String, Value)| to_ps_string(get(Some(&m.1), "at"));
    marks.sort_by_key(|m| std::cmp::Reverse(stamp(m)));
    marks.truncate(200);
    let path = p.held_titles();
    if marks.is_empty() {
        let _ = fs::remove_file(&path);
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let keep: Map<String, Value> = marks.into_iter().collect();
    let _ = fsx::save_text(&path, &json::to_pretty(&Value::Object(keep)));
}

/// Once Claude has titled the chat, its mark goes from data/held-titles.json.
/// Best effort; a file [held_marks] declines is left as it is.
pub fn drop_held_mark(p: &Paths, sid: &str, fl: Flavour, now: Instant) {
    if sid.is_empty() {
        return;
    }
    if let Some(marks) = held_marks(p, fl) {
        write_held_mark(p, sid, "", marks, now);
    }
}

/// A brand-new chat in `nc.cwd`, queued as `template` says - its prompt,
/// `rule` (empty is `new`), `set`, `log_note`, `home`, `mode` and `model`;
/// its `row` and `info` are what this makes of the folder, so the caller
/// gives empty ones. `att` is the files the Send brings ([create_job_with]).
/// The refusals come in this order: the model's name, the folder, the prompt,
/// the mode, then a file that cannot be copied ([create_job_with] has the last
/// two). A `titleHeld` in `set` also puts the chat's mark in
/// data/held-titles.json, once the job is written. No job is left for a
/// refusal or a [NewChatErr::Step], and every file is where it was, but for
/// one that would not go back: the refusal says where that is
/// ([attachsync::say_left]).
pub fn create_new_chat_job(
    p: &Paths,
    nc: &NewChat,
    template: &NewJob,
    att: &Attach,
    fl: Flavour,
    zone: Zone,
    now: Instant,
) -> Result<Created, NewChatErr> {
    let (row, info, mut marks) = read_new_chat(p, nc, template, fl)?;
    if fl == Flavour::Core {
        for (_, m) in &mut marks {
            if let Some(at) = m.get("at").and_then(Value::as_str).map(core_stamp) {
                m["at"] = json!(at);
            }
        }
    }
    let mut j = NewJob {
        row: &row,
        info: &info,
        rule: if template.rule.is_empty() {
            "new"
        } else {
            template.rule
        },
        ..template.clone()
    };
    // `kind` is one of the record's 44: put in its place, as `set` does
    j.set.insert(0, ("kind".to_string(), json!("new")));
    let made = create_job_with(p, &j, att, fl, zone, now).map_err(|e| match e {
        Stop::Said(words) => NewChatErr::Refused(words),
        Stop::Step(why) => NewChatErr::Step(why),
    })?;
    if truthy(get(Some(&made.job), "titleHeld")) {
        write_held_mark(p, &row.id, &row.title, marks, now);
    }
    Ok(made)
}

/// Whether [create_new_chat_job] would get to its write: every refusal and
/// every [NewChatErr::Step] it gives before one, and nothing written. What
/// plans a new chat before a message is saved asks this
/// ([plan_new_chat](crate::phonejob::plan_new_chat)). The files a Send brings
/// are not looked at, nor is `template`'s mode, which has to be one of the
/// ladder's words.
pub fn check_new_chat_job(
    p: &Paths,
    nc: &NewChat,
    template: &NewJob,
    fl: Flavour,
) -> Result<(), NewChatErr> {
    read_new_chat(p, nc, template, fl).map(drop)
}

type Marks = Vec<(String, Value)>;

/// [create_new_chat_job] up to its write: the chat's row and info, and the
/// held titles' marks where the job's is to be held (none otherwise).
fn read_new_chat(
    p: &Paths,
    nc: &NewChat,
    template: &NewJob,
    fl: Flavour,
) -> Result<(NewRow, Info, Marks), NewChatErr> {
    let refused = |row: &NewRow, info: &Info, prompt: &str| {
        refusal(&NewJob {
            row,
            info,
            kind: Kind::Prompt,
            prompt,
            mode: None,
            ..template.clone()
        })
        .map(NewChatErr::Refused)
    };
    // the model's name alone: a chat that is Claude's, a prompt, no mode
    let ghost = NewRow {
        provider: "claude".into(),
        ..NewRow::default()
    };
    if let Some(e) = refused(&ghost, &Info::default(), "x") {
        return Err(e);
    }
    let (row, info) = new_chat_target(
        nc.cwd,
        nc.title,
        template.prompt,
        nc.base,
        nc.claude_home,
        fl,
    )?;
    if let Some(e) = refused(&row, &info, template.prompt) {
        return Err(e);
    }
    let held = template
        .set
        .iter()
        .any(|(k, v)| json::ieq(k, "titleHeld") && truthy(Some(v)));
    let marks = if held {
        held_marks(p, fl).ok_or(NewChatErr::Step("a held-titles.json it cannot rewrite"))?
    } else {
        Vec::new()
    };
    Ok((row, info, marks))
}

#[cfg(test)]
mod new_chat_tests {
    use super::*;
    use chrono::{DateTime, Utc};

    const NOW: &str = "2026-03-04T05:06:07Z";

    fn at(s: &str) -> Instant {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    /// A data root and the folders of one test, absolute and normal, emptied.
    fn scratch(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-jobstore-newchat")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        std::path::absolute(&d).unwrap()
    }

    /// The job a new chat's caller gives: its row and info are the empty
    /// ones [create_new_chat_job] ignores.
    #[cfg(windows)]
    fn template<'a>(row: &'a NewRow, info: &'a Info, prompt: &'a str) -> NewJob<'a> {
        NewJob {
            row,
            info,
            kind: Kind::Prompt,
            prompt,
            rule: "",
            no_links: false,
            set: Vec::new(),
            log_note: None,
            home: None,
            mode: None,
            model: None,
        }
    }

    #[test]
    fn a_guid_is_a_random_version_4_one() {
        let (a, b) = (new_guid(), new_guid());
        assert_ne!(a, b);
        let re = regex::Regex::new(
            r"\A[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\z",
        )
        .unwrap();
        assert!(re.is_match(&a), "{a}");
    }

    fn title(prompt: &str) -> String {
        new_chat_title(prompt, Flavour::Core).unwrap()
    }

    #[test]
    fn under_5_1_a_soft_hyphen_stays_and_an_unlisted_format_character_is_the_steps() {
        let desktop = |p: &str| new_chat_title(p, Flavour::Desktop);
        // the vector's case: 5.1 keeps U+00AD, pwsh 7 spaces it
        let line = "c\u{200b}\u{feff}\u{ad}d";
        assert_eq!(desktop(line).unwrap(), "c \u{ad}d");
        assert_eq!(title(line), "c d");
        // the ones the vector holds against both editions are spaces
        assert_eq!(
            desktop("a\u{200d}b\u{200e}c\u{202e}d\u{2060}e").unwrap(),
            "a b c d e"
        );
        // any other is left to the step there, and a control is one anywhere
        assert!(desktop("a\u{600}b").is_err());
        assert_eq!(desktop("a\u{1b}\u{85}b").unwrap(), "a b");
        assert_eq!(title("a\u{600}b"), "a b");
        // an astral format character is two surrogates to .NET: kept, in both
        for p in ["a\u{1d173}b", "a\u{e0001}b", "\u{1f3f4}\u{e0067}\u{e007f}"] {
            assert_eq!(desktop(p).unwrap(), p);
            assert_eq!(title(p), p);
        }
    }

    #[test]
    fn a_title_is_the_first_line_one_spaced_and_cut_at_60() {
        assert_eq!(title("  \r\n  Fix   the\tbuild \nsecond"), "Fix the build");
        // an ESC, a BEL and a zero-width space become spaces, then one
        assert_eq!(title("a\u{1b}[31mb\u{7}c\u{200b}d"), "a [31mb c d");
        assert_eq!(title("\u{7}"), "");
        assert_eq!(title(""), "(empty)");
        assert_eq!(title(" \n\t"), "(empty)");
        let long = "x".repeat(70);
        assert_eq!(title(&long), format!("{}...", "x".repeat(60)));
        assert_eq!(title(&"y".repeat(60)), "y".repeat(60));
        // half a pair at the cut is U+FFFD, then the dots
        let emoji = format!("{}\u{1F600}tail", "z".repeat(59));
        assert_eq!(title(&emoji), format!("{}\u{FFFD}...", "z".repeat(59)));
        // a hangul line of 61 units
        let hangul = "한".repeat(61);
        assert_eq!(title(&hangul), format!("{}...", "한".repeat(60)));
    }

    #[test]
    fn a_folder_with_no_answer_is_not_called_gone() {
        let said = |there| folder_refused(there, "x");
        assert_eq!(said(fsx::Folder::There), None);
        assert_eq!(
            said(fsx::Folder::Gone),
            Some(NewChatErr::Refused("no such folder: x".into()))
        );
        assert_eq!(
            said(fsx::Folder::NoAnswer),
            Some(NewChatErr::Refused(
                "the folder did not answer in time: x".into()
            ))
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_target_is_the_folder_made_absolute_with_its_trailing_separators_cut() {
        let root = scratch("target");
        let r = root.to_str().unwrap();
        let home = format!(r"{r}\claude");
        fs::create_dir_all(root.join(r"work\proj")).unwrap();
        let mk = |cwd: &str, title: &str, prompt: &str| {
            new_chat_target(cwd, title, prompt, &root.join("work"), &home, Flavour::Core)
        };
        let (row, info) = mk(&format!(r"{r}\work\proj\\"), "", "Fix the build\nmore").unwrap();
        assert_eq!(info.cwd, format!(r"{r}\work\proj"));
        assert_eq!(
            (info.mode.as_deref(), info.model.as_deref()),
            (Some("default"), None)
        );
        assert_eq!(row.title, "Fix the build");
        assert_eq!((row.provider.as_str(), row.titled.as_str()), ("claude", ""));
        assert!(row.when.is_none());
        let slug = crate::live::transcript::slug(&info.cwd);
        assert_eq!(row.group, slug);
        assert_eq!(
            row.path,
            format!(r"{home}\projects\{slug}\{}.jsonl", row.id)
        );
        // forward slashes, a relative folder against the base, one with dots
        for cwd in [
            format!("{r}/work/proj/"),
            "proj".into(),
            r".\proj".into(),
            r"..\work\proj".into(),
            r"proj\..\proj".into(),
        ] {
            assert_eq!(mk(&cwd, "", "x").unwrap().1.cwd, info.cwd, "{cwd}");
        }
        // a title given is kept as it is, uncut
        let long = "t".repeat(80);
        assert_eq!(mk("proj", &long, "x").unwrap().0.title, long);
        // a drive's root stays as it is
        assert_eq!(mk(r"C:\", "", "x").unwrap().1.cwd, r"C:\");
        assert_eq!(mk("C:/", "", "x").unwrap().0.group, "C--");
        // a folder that is not there, and a file
        fs::write(root.join(r"work\file.txt"), "x").unwrap();
        for gone in ["", "nope", r"proj\x", "file.txt"] {
            assert_eq!(
                mk(gone, "", "x").unwrap_err(),
                NewChatErr::Refused(format!("no such folder: {gone}")),
                "{gone:?}"
            );
        }
        // a relative folder is the base's, so another base is another answer
        let other = new_chat_target("proj", "", "x", &root, &home, Flavour::Core);
        assert_eq!(
            other.unwrap_err(),
            NewChatErr::Refused("no such folder: proj".into())
        );
        // a network path is read like any other: there or not
        let share = format!(r"\\localhost\{}$\{}", &r[..1], &r[3..]);
        if Path::new(&share).is_dir() {
            let (row, info) = mk(&format!(r"{share}\work\proj"), "", "x").unwrap();
            assert_eq!(info.cwd, format!(r"{share}\work\proj"));
            assert_eq!(row.group, crate::live::transcript::slug(&info.cwd));
        }
        assert_eq!(
            mk(r"\\no-such-host.invalid\x", "", "x").unwrap_err(),
            NewChatErr::Refused(r"no such folder: \\no-such-host.invalid\x".into())
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn a_folder_off_windows_is_made_absolute_as_net_makes_it() {
        let at = |cwd| full_path(cwd, Path::new("/w/base")).unwrap();
        for (cwd, want) in [
            ("/w/proj/../other", "/w/other"),
            ("../other/./x", "/w/other/x"),
            ("/../..", "/"),
            ("//w//proj", "/w/proj"),
            ("proj", "/w/base/proj"),
        ] {
            assert_eq!(at(cwd), want, "{cwd}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chat_job_is_the_kind_new_record_with_the_rule_new() {
        let root = scratch("job");
        let r = root.to_str().unwrap();
        let home = format!(r"{r}\claude");
        let p = Paths::new(&format!(r"{r}\data-root"));
        fs::create_dir_all(root.join("proj")).unwrap();
        let (ghost, none) = (NewRow::default(), Info::default());
        let mut t = template(&ghost, &none, "Fix the build\nplease");
        t.set = vec![("sendNow".into(), json!(true))];
        let nc = NewChat {
            cwd: &format!(r"{r}\proj\"),
            title: "",
            base: &root,
            claude_home: &home,
        };
        let made = create_new_chat_job(
            &p,
            &nc,
            &t,
            &Attach::default(),
            Flavour::Core,
            Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap()),
            at(NOW),
        )
        .unwrap();
        let job = &made.job;
        assert_eq!(job["kind"], "new");
        assert_eq!(job["rule"], "new");
        assert_eq!(job["title"], "Fix the build");
        assert_eq!(job["cwd"], format!(r"{r}\proj"));
        assert_eq!(job["modeAtQueue"], "default");
        assert_eq!(job["sendNow"], true);
        assert_eq!(job["provider"], "claude");
        let sid = job["sessionId"].as_str().unwrap();
        assert_eq!(
            job["path"],
            format!(
                r"{home}\projects\{}\{sid}.jsonl",
                crate::live::transcript::slug(&format!(r"{r}\proj"))
            )
        );
        assert_eq!(job["id"], format!("20260304-050607-{}", &sid[..4]));
        // `kind` kept the place of the record's 44
        let keys: Vec<&String> = job.as_object().unwrap().keys().collect();
        assert_eq!(keys.iter().position(|k| *k == "kind"), Some(15));
        assert_eq!(keys.len(), 44);
        let prompt =
            fs::read_to_string(p.queue_dir().join(job["promptFile"].as_str().unwrap())).unwrap();
        assert!(prompt.ends_with("Fix the build\nplease"));
        // no mark: none asked for
        assert!(!p.held_titles().exists());
        // a rule given stays
        let mut named = template(&ghost, &none, "x");
        named.rule = "phone";
        let again = create_new_chat_job(
            &p,
            &nc,
            &named,
            &Attach::default(),
            Flavour::Core,
            Zone::Local,
            at(NOW),
        )
        .unwrap();
        assert_eq!(again.job["rule"], "phone");
        assert_eq!(again.job["kind"], "new");
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chat_the_step_is_to_queue_leaves_no_job_and_the_staged_file_where_it_was() {
        let root = scratch("left");
        let r = root.to_str().unwrap();
        let p = Paths::new(&format!(r"{r}\data-root"));
        fs::create_dir_all(root.join("proj")).unwrap();
        let staged = root.join("a.png");
        fs::write(&staged, "one").unwrap();
        let files = vec![staged.to_str().unwrap().to_string()];
        let att = Attach {
            files: &files,
            moved: true,
            image: &[],
            step: true,
        };
        let (ghost, none) = (NewRow::default(), Info::default());
        let t = template(&ghost, &none, "![x](nul)");
        let nc = NewChat {
            cwd: &format!(r"{r}\proj"),
            title: "",
            base: &root,
            claude_home: r,
        };
        let got = create_new_chat_job(&p, &nc, &t, &att, Flavour::Core, Zone::Local, at(NOW));
        assert!(matches!(got, Err(NewChatErr::Step(_))), "{:?}", got.err());
        assert_eq!(fs::read_to_string(&staged).unwrap(), "one");
        assert_eq!(fs::read_dir(p.queue_dir()).unwrap().count(), 0);
        assert!(!p.log_dir().join("jobs.log").exists());
    }

    #[cfg(windows)]
    #[test]
    fn the_refusals_come_in_powershells_order_and_write_nothing() {
        let root = scratch("refused");
        let r = root.to_str().unwrap();
        let p = Paths::new(&format!(r"{r}\data-root"));
        fs::create_dir_all(root.join("proj")).unwrap();
        let (ghost, none) = (NewRow::default(), Info::default());
        let go = |cwd: &str, prompt: &str, mode: Option<&str>, model: Option<&str>| {
            let mut t = template(&ghost, &none, prompt);
            t.mode = mode;
            t.model = model;
            let nc = NewChat {
                cwd,
                title: "",
                base: &root,
                claude_home: r,
            };
            let att = Attach::default();
            create_new_chat_job(&p, &nc, &t, &att, Flavour::Core, Zone::Local, at(NOW)).unwrap_err()
        };
        let good = format!(r"{r}\proj");
        let gone = format!(r"{r}\gone");
        let text = |e: NewChatErr| match e {
            NewChatErr::Refused(t) => t,
            other => panic!("{other:?}"),
        };
        // the model, then the folder, then the prompt, then the mode
        assert!(
            text(go(&gone, "", Some("workspace-write"), Some("a b"))).starts_with("-Model 'a b': ")
        );
        assert_eq!(
            text(go(&gone, "", Some("workspace-write"), None)),
            format!("no such folder: {gone}")
        );
        assert_eq!(
            text(go(&good, "  ", Some("workspace-write"), None)),
            "empty prompt - nothing queued"
        );
        assert!(
            text(go(&good, "x", Some("workspace-write"), None))
                .starts_with("workspace-write is a Codex sandbox")
        );
        assert!(text(go(&good, "x", None, Some("a%b"))).starts_with("-Model 'a%b': "));
        assert!(!p.queue_dir().exists() || fs::read_dir(p.queue_dir()).unwrap().next().is_none());
        assert!(!p.log_dir().join("jobs.log").exists());
        // an odd folder is refused like one that is not there
        assert_eq!(text(go("proj:x", "", None, None)), "no such folder: proj:x");
    }

    fn mark(title: &str, at: &str) -> Value {
        json!({ "title": title, "at": at })
    }

    #[cfg(windows)]
    #[test]
    fn a_held_title_is_marked_beside_the_marks_there_and_only_the_newest_200_stay() {
        let root = scratch("held");
        let r = root.to_str().unwrap();
        let p = Paths::new(&format!(r"{r}\data-root"));
        fs::create_dir_all(root.join("proj")).unwrap();
        fs::create_dir_all(&p.data).unwrap();
        let (ghost, none) = (NewRow::default(), Info::default());
        let mut t = template(&ghost, &none, "A phone chat");
        t.set = vec![("titleHeld".into(), json!(true))];
        let nc = NewChat {
            cwd: &format!(r"{r}\proj"),
            title: "",
            base: &root,
            claude_home: r,
        };
        let att = Attach::default();
        let go = |p: &Paths, fl: Flavour| {
            create_new_chat_job(p, &nc, &t, &att, fl, Zone::Local, at(NOW)).unwrap()
        };
        // none there: the one mark
        let made = go(&p, Flavour::Core);
        assert_eq!(made.job["titleHeld"], true);
        let sid = made.job["sessionId"].as_str().unwrap().to_string();
        let file: Value =
            serde_json::from_str(&fs::read_to_string(p.held_titles()).unwrap()).unwrap();
        assert_eq!(
            file,
            json!({ sid.clone(): mark("A phone chat", &stamp_utc(at(NOW))) })
        );
        // marks there stay, the newest first in the file
        let old: Map<String, Value> = (0..200)
            .map(|n| {
                (
                    format!("m{n:03}"),
                    mark(
                        &format!("t{n}"),
                        &format!("2026-02-01T00:{:02}:{:02}.0000000Z", n / 60, n % 60),
                    ),
                )
            })
            .collect();
        fs::write(
            p.held_titles(),
            serde_json::to_string(&Value::Object(old)).unwrap(),
        )
        .unwrap();
        // pwsh 7 sorts 200 marks by the text of a [datetime]: the step's
        let before = fs::read_to_string(p.held_titles()).unwrap();
        assert!(matches!(
            create_new_chat_job(&p, &nc, &t, &att, Flavour::Core, Zone::Local, at(NOW)),
            Err(NewChatErr::Step(_))
        ));
        assert_eq!(fs::read_to_string(p.held_titles()).unwrap(), before);
        let again = go(&p, Flavour::Desktop);
        let file: Value =
            serde_json::from_str(&fs::read_to_string(p.held_titles()).unwrap()).unwrap();
        let map = file.as_object().unwrap();
        assert_eq!(map.len(), 200);
        assert!(!map.contains_key("m000"), "the oldest went");
        assert!(map.contains_key("m001"));
        assert_eq!(
            map[again.job["sessionId"].as_str().unwrap()]["title"],
            "A phone chat"
        );
        // a file this code would not write is the step's, and is left as it is
        for odd in [
            "[1]",
            "{",
            r#"{"a":{"title":"x","at":"2026-01-01T00:00:00Z"}}"#,
            r#"{"a":{"title":"x","at":"2026-01-01T00:00:00.0000000Z","more":1}}"#,
            r#"{"a":{"title":"","at":"2026-01-01T00:00:00.0000000Z"}}"#,
            r#"{"a":5}"#,
        ] {
            fs::write(p.held_titles(), odd).unwrap();
            let before = fs::read_dir(p.queue_dir()).unwrap().count();
            assert!(
                matches!(
                    create_new_chat_job(&p, &nc, &t, &att, Flavour::Core, Zone::Local, at(NOW)),
                    Err(NewChatErr::Step(_))
                ),
                "{odd}"
            );
            assert_eq!(fs::read_to_string(p.held_titles()).unwrap(), odd);
            assert_eq!(
                fs::read_dir(p.queue_dir()).unwrap().count(),
                before,
                "{odd}"
            );
        }
    }

    #[test]
    fn pwsh_7_writes_a_stamp_back_as_a_datetime_with_its_zero_fraction_cut() {
        assert_eq!(
            core_stamp("2026-10-19T00:00:00.0000000Z"),
            "2026-10-19T00:00:00Z"
        );
        assert_eq!(
            core_stamp("2026-10-19T00:00:00.2500000Z"),
            "2026-10-19T00:00:00.25Z"
        );
        assert_eq!(
            core_stamp("2026-10-19T00:00:00.0100000Z"),
            "2026-10-19T00:00:00.01Z"
        );
        assert_eq!(
            core_stamp("2026-10-19T00:00:00.1234567Z"),
            "2026-10-19T00:00:00.1234567Z"
        );
    }

    #[test]
    fn an_empty_title_drops_the_mark_and_none_left_removes_the_file() {
        let p = Paths::new(scratch("held-drop").join("r").to_str().unwrap());
        fs::create_dir_all(p.held_titles().parent().unwrap()).unwrap();
        let a = ("a".to_string(), mark("x", "2026-01-01T00:00:00.0000000Z"));
        write_held_mark(&p, "b", "y", vec![a.clone()], at(NOW));
        let read = || {
            serde_json::from_str::<Value>(&fs::read_to_string(p.held_titles()).unwrap()).unwrap()
        };
        assert_eq!(read().as_object().unwrap().len(), 2);
        // a title of nothing drops that chat's mark; a chat with none changes nothing
        write_held_mark(
            &p,
            "B",
            "",
            vec![
                a.clone(),
                ("b".into(), mark("y", "2026-02-01T00:00:00.0000000Z")),
            ],
            at(NOW),
        );
        assert_eq!(
            read(),
            json!({ "a": mark("x", "2026-01-01T00:00:00.0000000Z") })
        );
        write_held_mark(&p, "zz", "", vec![a.clone()], at(NOW));
        assert_eq!(read().as_object().unwrap().len(), 1);
        write_held_mark(&p, "a", "", vec![a], at(NOW));
        assert!(!p.held_titles().exists());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, FixedOffset, Utc};

    fn at(s: &str) -> Instant {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn kst() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
    }

    fn root(name: &str) -> Paths {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-jobstore")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        Paths::new(d.to_str().unwrap())
    }

    fn row() -> NewRow {
        NewRow {
            provider: "claude".into(),
            id: "abcd1234-0000".into(),
            title: "Fix the build".into(),
            group: "g".into(),
            path: "C:\\x\\abcd.jsonl".into(),
            ..NewRow::default()
        }
    }

    fn info() -> Info {
        Info {
            cwd: "C:\\proj".into(),
            mode: Some("default".into()),
            ..Info::default()
        }
    }

    fn job<'a>(row: &'a NewRow, info: &'a Info, prompt: &'a str) -> NewJob<'a> {
        NewJob {
            row,
            info,
            kind: Kind::Prompt,
            prompt,
            rule: "",
            no_links: false,
            set: Vec::new(),
            log_note: None,
            home: None,
            mode: None,
            model: None,
        }
    }

    const NOW: &str = "2026-03-04T05:06:07Z";

    #[test]
    fn safe_name_follows_powershell_order() {
        assert_eq!(
            safe_name("a\\b/c:d*e?f\"g<h>i|j%k^l&m!n"),
            "a_b_c_d_e_f_g_h_i_j_k_l_m_n"
        );
        // controls become `_` before white space collapses
        assert_eq!(safe_name("a\tb\nc"), "a_b_c");
        assert_eq!(safe_name("  a \u{a0}\u{3000}  b  "), "a b");
        assert_eq!(safe_name("name... "), "name");
        assert_eq!(safe_name("a -- b"), "a -- b");
        assert_eq!(safe_name("고쳐 주세요"), "고쳐 주세요");
        assert_eq!(safe_name(""), "");
    }

    #[test]
    fn safe_name_cuts_at_50_units_then_trims() {
        assert_eq!(safe_name(&"x".repeat(60)), "x".repeat(50));
        // the cut leaves a trailing space, which goes
        assert_eq!(
            safe_name(&format!("{} tail", "y".repeat(49))),
            "y".repeat(49)
        );
        // half a pair at the cut is dropped; whole pairs stay
        assert_eq!(
            safe_name(&format!("{}😀tail", "z".repeat(49))),
            "z".repeat(49)
        );
        assert_eq!(
            safe_name(&format!("{}😀tail", "z".repeat(48))),
            format!("{}😀", "z".repeat(48))
        );
        // Hangul is one unit each
        assert_eq!(safe_name(&"가".repeat(60)).chars().count(), 50);
    }

    #[test]
    fn dashes_collapse_for_the_header() {
        assert_eq!(collapse_dashes("a -- b --- c - d"), "a - b - c - d");
    }

    #[test]
    fn numbered_reads_one_to_nine_digits_and_a_space() {
        assert_eq!(numbered("#7 a.md"), Some(7));
        assert_eq!(numbered("#123456789 a.md"), Some(123_456_789));
        assert_eq!(numbered("#1234567890 a.md"), None);
        assert_eq!(numbered("#x a.md"), None);
        assert_eq!(numbered("#7.md"), None);
        assert_eq!(numbered("7 a.md"), None);
    }

    #[test]
    fn set_prop_replaces_in_place_and_appends() {
        let mut m = Map::new();
        m.insert("a".into(), json!(1));
        m.insert("Auto".into(), json!(false));
        m.insert("z".into(), json!(3));
        set_prop(&mut m, "auto", json!(true));
        set_prop(&mut m, "extra", json!("e"));
        set_prop(&mut m, "a", json!(2));
        let keys: Vec<&String> = m.keys().collect();
        assert_eq!(keys, ["a", "Auto", "z", "extra"]);
        assert_eq!(m["Auto"], json!(true));
        assert_eq!(m["a"], json!(2));
    }

    #[test]
    fn record_has_44_keys_in_order() {
        let (r, i) = (row(), info());
        let j = job(&r, &i, "hi");
        let m = job_record(
            &j,
            3,
            "20260304-050607-abcd",
            "#3 Fix the build.md",
            "Fix the build",
            at(NOW),
            kst(),
        );
        let keys: Vec<&str> = m.keys().map(String::as_str).collect();
        assert_eq!(
            keys.join(","),
            "v,id,seq,provider,sessionId,title,group,path,cwd,home,chatWhen,typed,rule,score,\
             runnerUp,kind,promptFile,mode,modeAtQueue,model,runModel,first,sandbox,network,\
             notBefore,state,attempts,retryAs,autoContinue,auto,cutUuid,deferUntil,deferWhy,\
             deferredSince,busyAlerted,createdAt,startedAt,endedAt,runnerPid,result,history,\
             sendNow,effortAtQueue,sandboxUnknown"
        );
        assert_eq!(keys.len(), 44);
        assert_eq!(m["createdAt"], json!("2026-03-04T05:06:07.0000000Z"));
        assert_eq!(m["history"][0]["at"], m["createdAt"]);
        assert_eq!(m["sessionId"], json!("abcd1234-0000"));
        assert_eq!(m["home"], Value::Null);
        assert_eq!(m["chatWhen"], Value::Null);
        assert_eq!(m["rule"], Value::Null);
        assert_eq!(m["modeAtQueue"], json!("default"));
    }

    #[test]
    fn record_keeps_a_codex_chats_sandbox_network_and_effort() {
        let mut r = row();
        r.provider = "codex".into();
        let i = Info {
            mode: Some("workspace-write".into()),
            sandbox: Some("workspace-write".into()),
            network: true,
            effort: Some("high".into()),
            sandbox_unknown: Some("managed".into()),
            ..info()
        };
        let j = job(&r, &i, "hi");
        let m = job_record(&j, 1, "i", "f", "t", at(NOW), kst());
        assert_eq!(m["sandbox"], json!("workspace-write"));
        assert_eq!(m["network"], json!(true));
        assert_eq!(m["effortAtQueue"], json!("high"));
        assert_eq!(m["sandboxUnknown"], json!("managed"));
        // a Claude chat's none are null, and an empty word is null too
        let i = Info {
            effort: Some(String::new()),
            sandbox_unknown: Some(String::new()),
            ..info()
        };
        let m = job_record(&job(&row(), &i, "hi"), 1, "i", "f", "t", at(NOW), kst());
        assert_eq!(m["sandbox"], Value::Null);
        assert_eq!(m["network"], json!(false));
        assert_eq!(m["effortAtQueue"], Value::Null);
        assert_eq!(m["sandboxUnknown"], Value::Null);
    }

    #[test]
    fn record_takes_home_rule_when_and_run_model() {
        let (mut r, i) = (row(), info());
        r.when = Some(at("2026-03-01T00:00:00Z"));
        r.id = String::new();
        let mut j = job(&r, &i, "hi");
        j.home = Some("D:\\cfg");
        j.rule = "restart";
        j.mode = Some("plan");
        j.model = Some("  opus ");
        let m = job_record(&j, 1, "i", "f", "t", at(NOW), kst());
        assert_eq!(m["home"], json!("D:\\cfg"));
        assert_eq!(m["rule"], json!("restart"));
        assert_eq!(m["mode"], json!("plan"));
        assert_eq!(m["runModel"], json!("opus"));
        assert_eq!(m["sessionId"], Value::Null);
        assert_eq!(m["chatWhen"], json!("2026-03-01T09:00:00.0000000+09:00"));
        j.home = Some("");
        assert_eq!(
            job_record(&j, 1, "i", "f", "t", at(NOW), kst())["home"],
            Value::Null
        );
    }

    #[test]
    fn refusals_come_in_powershell_order() {
        let (mut r, i) = (row(), info());
        let mut j = job(&r, &i, "  ");
        j.model = Some("my model");
        assert_eq!(
            refusal(&j).unwrap(),
            "-Model 'my model': a model's name holds no space, quote or % - nothing queued"
        );
        j.model = None;
        assert_eq!(refusal(&j).unwrap(), "empty prompt - nothing queued");
        j.kind = Kind::Continue;
        assert_eq!(refusal(&j), None);
        j.kind = Kind::Prompt;
        j.mode = Some("read-only");
        assert_eq!(
            refusal(&j).unwrap(),
            "read-only is a Codex sandbox - a Claude chat takes -Mode - nothing queued"
        );
        j.mode = Some("Read-Only");
        assert_eq!(refusal(&j).unwrap(), "empty prompt - nothing queued");
        r.provider = "codex".into();
        let mut j = job(&r, &i, "x");
        j.mode = Some("plan");
        assert!(
            refusal(&j)
                .unwrap()
                .starts_with("a Codex chat runs in a sandbox")
        );
        j.mode = Some("workspace-write");
        assert_eq!(refusal(&j), None);
        r.provider = "copilotcli".into();
        let mut j = job(&r, &i, "x");
        j.mode = Some("bypassPermissions");
        assert_eq!(refusal(&j), None);
        j.mode = Some("acceptEdits");
        assert_eq!(
            refusal(&j).unwrap(),
            "a Copilot CLI chat takes -Mode default, plan or bypassPermissions - not acceptEdits - nothing queued"
        );
        r.provider = "gemini".into();
        let j = job(&r, &i, "x");
        assert_eq!(
            refusal(&j).unwrap(),
            "only a Claude, Codex, Antigravity or Copilot CLI chat can take a prompt - nothing can resume a gemini chat"
        );
    }

    #[test]
    fn seq_counts_open_jobs_and_unclaimed_files() {
        let p = root("seq");
        let q = p.queue_dir();
        fs::create_dir_all(&q).unwrap();
        assert_eq!(new_seq(&p, Flavour::Desktop, kst(), at(NOW)), 1);
        let put = |name: &str, v: Value| fs::write(q.join(name), v.to_string()).unwrap();
        put(
            "a.json",
            json!({"id": "a", "seq": 5, "state": "queued", "promptFile": "#5 a.md"}),
        );
        put("b.json", json!({"id": "b", "seq": 9, "state": "done"}));
        put("c.json", json!({"id": "c", "seq": "7", "state": "Running"}));
        put(
            "d.json",
            json!({"id": "d", "seq": 4.5, "state": "needs-input"}),
        );
        assert_eq!(new_seq(&p, Flavour::Desktop, kst(), at(NOW)), 8);
        // a failed job counts for 12 h after it ended
        put(
            "e.json",
            json!({"id": "e", "seq": 20, "state": "failed", "endedAt": "2026-03-03T17:06:08.0000000Z"}),
        );
        assert_eq!(new_seq(&p, Flavour::Desktop, kst(), at(NOW)), 21);
        put(
            "e.json",
            json!({"id": "e", "seq": 20, "state": "failed", "endedAt": "2026-03-03T17:06:07.0000000Z"}),
        );
        assert_eq!(new_seq(&p, Flavour::Desktop, kst(), at(NOW)), 8);
        // a prompt file counts while no job claims it
        fs::write(q.join("#5 a.md"), "").unwrap();
        fs::write(q.join("#12 lone.md"), "").unwrap();
        fs::write(q.join("#x odd.md"), "").unwrap();
        fs::write(q.join("#1234567890 big.md"), "").unwrap();
        assert_eq!(new_seq(&p, Flavour::Desktop, kst(), at(NOW)), 13);
    }

    #[cfg(windows)]
    #[test]
    fn seq_leaves_out_a_hidden_prompt_file() {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        let p = root("seq-hidden");
        let q = p.queue_dir();
        fs::create_dir_all(&q).unwrap();
        fs::write(q.join("#3 shown.md"), "").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .attributes(0x2)
            .open(q.join("#9 hidden.md"))
            .unwrap()
            .flush()
            .unwrap();
        assert_eq!(new_seq(&p, Flavour::Desktop, kst(), at(NOW)), 4);
    }

    #[test]
    fn slot_takes_free_names() {
        let p = root("slot");
        let q = p.queue_dir();
        let r = row();
        let now = at(NOW);
        let s = take_slot(&p, &r, "Fix -- it", Flavour::Desktop, kst(), now).unwrap();
        assert_eq!((s.seq, s.id.as_str()), (1, "20260304-140607-abcd"));
        assert_eq!(s.file, "#1 Fix -- it.md");
        assert!(q.join(&s.id).is_dir());
        let text = fs::read_to_string(&s.path).unwrap();
        assert_eq!(text, s.header);
        assert!(text.starts_with("<!-- chatq: prompt for 'Fix - it' (claude). Everything after"));
        assert!(text.ends_with("leave it empty to cancel. -->\n\n"));
        // the id is taken by a folder, then by a .json: -2, then -3
        let s2 = take_slot(&p, &r, "Fix -- it", Flavour::Desktop, kst(), now).unwrap();
        assert_eq!(s2.id, "20260304-140607-abcd-2");
        fs::write(q.join("20260304-140607-abcd-3.json"), "{}").unwrap();
        let s3 = take_slot(&p, &r, "other", Flavour::Desktop, kst(), now).unwrap();
        assert_eq!(s3.id, "20260304-140607-abcd-4");
        let s4 = take_slot(
            &p,
            &r,
            "Fix -- it",
            Flavour::Desktop,
            kst(),
            at("2026-03-04T05:06:08Z"),
        )
        .unwrap();
        assert_eq!((s4.seq, s4.id.as_str()), (4, "20260304-140608-abcd"));
    }

    #[test]
    fn slots_taken_at_once_share_no_number_id_or_file() {
        let p = root("slot-race");
        let take = || {
            (0..12)
                .map(|_| take_slot(&p, &row(), "t", Flavour::Desktop, kst(), at(NOW)).unwrap())
                .collect::<Vec<Slot>>()
        };
        let all: Vec<Slot> = std::thread::scope(|s| {
            let other = s.spawn(take);
            let mut all = take();
            all.extend(other.join().unwrap());
            all
        });
        let count = |of: fn(&Slot) -> String| {
            all.iter()
                .map(of)
                .collect::<std::collections::HashSet<_>>()
                .len()
        };
        assert_eq!(count(|s| s.seq.to_string()), 24);
        assert_eq!(count(|s| s.id.clone()), 24);
        assert_eq!(count(|s| s.file.clone()), 24);
    }

    #[test]
    fn slot_keeps_its_number_past_a_prompt_file_a_done_job_keeps() {
        let p = root("slot-bump");
        let q = p.queue_dir();
        fs::create_dir_all(&q).unwrap();
        // a done job does not hold its number, but keeps its prompt file
        fs::write(
            q.join("old.json"),
            json!({"id": "old", "seq": 1, "state": "done", "promptFile": "#1 t.md"}).to_string(),
        )
        .unwrap();
        fs::write(q.join("#1 t.md"), "").unwrap();
        let s = take_slot(&p, &row(), "t", Flavour::Desktop, kst(), at(NOW)).unwrap();
        assert_eq!((s.seq, s.file.as_str()), (1, "#1 t (2).md"));
    }

    #[test]
    fn slot_id_takes_short_or_missing_chat_ids() {
        let p = root("slot-hex");
        let mut r = row();
        r.id = "ab".into();
        let s = take_slot(&p, &r, "t", Flavour::Desktop, kst(), at(NOW)).unwrap();
        assert_eq!(s.id, "20260304-140607-ab");
        r.id = String::new();
        let s = take_slot(
            &p,
            &r,
            "t",
            Flavour::Desktop,
            kst(),
            at("2026-03-04T05:06:08Z"),
        )
        .unwrap();
        let hex = s.id.strip_prefix("20260304-140608-").unwrap();
        assert_eq!(hex.len(), 4);
        assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn slot_without_the_lock_still_takes_a_number() {
        let p = root("unlocked");
        let held = fsx::try_lock(&p.seq_lock()).unwrap();
        // the lock cannot be had in 3 s, so the slot goes ahead without it
        let s = take_slot(&p, &row(), "t", Flavour::Desktop, kst(), at(NOW)).unwrap();
        assert_eq!(s.seq, 1);
        drop(held);
    }

    #[test]
    fn held_title_from_a_job_then_the_mark() {
        let p = root("held");
        let q = p.queue_dir();
        fs::create_dir_all(&q).unwrap();
        let mut r = row();
        assert_eq!(held_title(&p, &r, Flavour::Desktop, kst()), None);
        fs::write(
            p.held_titles(),
            json!({"abcd1234-0000": {"title": "phone chat 14:02", "at": "x"}}).to_string(),
        )
        .unwrap();
        assert_eq!(
            held_title(&p, &r, Flavour::Desktop, kst()).as_deref(),
            Some("phone chat 14:02")
        );
        fs::write(
            q.join("a.json"),
            json!({"id": "a", "sessionId": "ABCD1234-0000", "titleHeld": true, "title": "from job", "createdAt": "2026-01-01T00:00:00Z", "seq": 1})
                .to_string(),
        )
        .unwrap();
        assert_eq!(
            held_title(&p, &r, Flavour::Desktop, kst()).as_deref(),
            Some("from job")
        );
        // Claude's own title, another provider, no id: none
        r.titled = "auto".into();
        assert_eq!(held_title(&p, &r, Flavour::Desktop, kst()), None);
        r.titled = "renamed".into();
        assert_eq!(held_title(&p, &r, Flavour::Desktop, kst()), None);
        r.titled = String::new();
        r.provider = "codex".into();
        assert_eq!(held_title(&p, &r, Flavour::Desktop, kst()), None);
        r.provider = "claude".into();
        r.id = String::new();
        assert_eq!(held_title(&p, &r, Flavour::Desktop, kst()), None);
    }

    #[test]
    fn create_writes_prompt_job_and_log() {
        let p = root("create");
        let q = p.queue_dir();
        let (r, i) = (row(), info());
        let mut j = job(&r, &i, "do [it](x.png)");
        j.no_links = true;
        j.rule = "restart";
        j.log_note = Some("after a restart");
        j.set = vec![
            ("Rule".into(), json!("kept")),
            ("restartUuid".into(), json!("u1")),
        ];
        let c = create_job(&p, &j, Flavour::Desktop, kst(), at(NOW)).unwrap();
        assert_eq!((c.seq, c.id.as_str()), (1, "20260304-140607-abcd"));
        let prompt = fs::read_to_string(q.join("#1 Fix the build.md")).unwrap();
        assert!(prompt.starts_with("<!-- chatq: prompt for 'Fix the build' (claude)."));
        assert!(prompt.ends_with("-->\n\ndo [it]\\(x.png)"));
        // the empty id folder is gone; the prompt file and the job stay
        let mut names: Vec<String> = fs::read_dir(&q)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["#1 Fix the build.md", "20260304-140607-abcd.json"]);
        let back = fsx::read_json(&q.join("20260304-140607-abcd.json"), Flavour::Desktop).unwrap();
        assert_eq!(back, c.job);
        assert_eq!(back["rule"], json!("kept"));
        let keys: Vec<&String> = back.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 45);
        assert_eq!(keys[44], "restartUuid");
        assert_eq!(back["promptFile"], json!("#1 Fix the build.md"));
        let log = fs::read_to_string(p.log_dir().join("jobs.log")).unwrap();
        assert_eq!(
            log,
            "2026-03-04T14:06:07.0000000+09:00  #1 queued (prompt, after a restart) \u{b7} Fix the build\n"
        );
    }

    #[test]
    fn create_continue_sends_the_fixed_text() {
        let p = root("continue");
        let (r, i) = (row(), info());
        let mut j = job(&r, &i, "ignored");
        j.kind = Kind::Continue;
        let c = create_job(&p, &j, Flavour::Desktop, kst(), at(NOW)).unwrap();
        let prompt = fs::read_to_string(p.queue_dir().join("#1 Fix the build.md")).unwrap();
        assert!(prompt.ends_with(&format!("-->\n\n{CONTINUE_TEXT}")));
        assert_eq!(c.job["kind"], json!("continue"));
    }

    #[test]
    fn create_with_a_held_title_names_the_job_by_it() {
        let p = root("create-held");
        fs::write(
            p.held_titles(),
            json!({"abcd1234-0000": {"title": "phone chat 14:02"}}).to_string(),
        )
        .unwrap();
        let (r, i) = (row(), info());
        let mut j = job(&r, &i, "hi");
        j.set = vec![("auto".into(), json!(true))];
        let c = create_job(&p, &j, Flavour::Desktop, kst(), at(NOW)).unwrap();
        assert_eq!(c.job["title"], json!("phone chat 14:02"));
        assert_eq!(c.job["titleHeld"], json!(true));
        assert!(p.queue_dir().join("#1 phone chat 14_02.md").is_file());
        let keys: Vec<&String> = c.job.as_object().unwrap().keys().collect();
        // `auto` is a key the record has: replaced in place, not appended
        assert_eq!(c.job["auto"], json!(true));
        assert_eq!(keys.len(), 45);
        assert_eq!(keys[44], "titleHeld");
    }

    #[test]
    fn a_link_only_powershell_reads_is_the_steps_only_where_there_is_one() {
        // `nul` is a name Windows reserves: left to the step
        let (r, i) = (row(), info());
        let j = job(&r, &i, "see [x](nul)");
        let ask = |name: &str, step: bool| {
            let p = root(name);
            let att = Attach {
                step,
                ..Attach::default()
            };
            let made = create_job_with(&p, &j, &att, Flavour::Desktop, kst(), at(NOW));
            (p, made)
        };
        let (p, made) = ask("step-asked", true);
        assert!(matches!(made, Err(Stop::Step(_))));
        assert!(
            fs::read_dir(p.queue_dir())
                .map(|mut d| d.next().is_none())
                .unwrap_or(true)
        );
        // auto-continue and the restart have no step: the job is queued, its
        // links as they were
        let (p, made) = ask("no-step", false);
        let c = made.unwrap();
        assert!(c.missed.is_empty());
        let prompt = fs::read_to_string(p.queue_dir().join("#1 Fix the build.md")).unwrap();
        assert!(prompt.ends_with("-->\n\nsee [x](nul)"));
    }

    #[test]
    fn files_taken_in_go_back_when_a_later_write_fails() {
        let p = root("take-back");
        let (stage, dir) = (p.queue_dir().join("stage"), p.queue_dir().join("job1"));
        fs::create_dir_all(&stage).unwrap();
        let (a, b) = (stage.join("a.png"), stage.join("b.png"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let files = vec![
            a.to_string_lossy().into_owned(),
            b.to_string_lossy().into_owned(),
        ];
        let att = Attach {
            files: &files,
            moved: true,
            image: &[],
            step: true,
        };
        let taken = attachsync::save_sources(&dir, &att).unwrap();
        assert!(!a.exists() && dir.join("a.png").is_file() && dir.join("b.png").is_file());
        assert!(attachsync::put_back(&dir, &taken));
        assert!(a.is_file() && b.is_file() && !dir.exists());
    }

    #[test]
    fn a_file_taken_in_is_a_copy_not_a_link() {
        let p = root("copy");
        let (src, dir) = (p.queue_dir().join("notes.txt"), p.queue_dir().join("job1"));
        fs::create_dir_all(p.queue_dir()).unwrap();
        fs::write(&src, "the notes").unwrap();
        let files = vec![src.to_string_lossy().into_owned()];
        let att = Attach {
            files: &files,
            ..Attach::default()
        };
        attachsync::save_sources(&dir, &att).unwrap();
        fs::write(&src, "changed later").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("notes.txt")).unwrap(),
            "the notes"
        );
    }

    #[test]
    fn a_refusal_writes_nothing() {
        let p = root("refuse");
        let (r, i) = (row(), info());
        let j = job(&r, &i, "");
        assert_eq!(
            create_job(&p, &j, Flavour::Desktop, kst(), at(NOW)).unwrap_err(),
            "empty prompt - nothing queued"
        );
        assert!(!p.queue_dir().exists());
    }

    /// A job file, its prompt, log, run settings and folder, in `p`.
    fn stocked(p: &Paths, id: &str, state: &str) -> Value {
        let q = p.queue_dir();
        fs::create_dir_all(q.join(id)).unwrap();
        fs::create_dir_all(p.log_dir()).unwrap();
        fs::create_dir_all(Path::new(&p.data).join("run-settings")).unwrap();
        let job =
            json!({"id": id, "seq": 4, "state": state, "title": "T", "promptFile": "#4 t.md"});
        fs::write(q.join(format!("{id}.json")), job.to_string()).unwrap();
        fs::write(q.join("#4 t.md"), "x").unwrap();
        fs::write(q.join(id).join("a.png"), "x").unwrap();
        fs::write(p.log_dir().join(format!("{id}.jsonl")), "x").unwrap();
        fs::write(
            Path::new(&p.data).join(format!("run-settings/{id}.json")),
            "x",
        )
        .unwrap();
        job
    }

    fn jobs_log(p: &Paths) -> String {
        fs::read_to_string(p.log_dir().join("jobs.log")).unwrap_or_default()
    }

    #[test]
    fn remove_takes_the_job_and_all_it_has() {
        let p = root("remove");
        let job = stocked(&p, "j1", "done");
        let r = remove_job(&p, &job, "chip", Flavour::Desktop, kst(), at(NOW));
        assert_eq!(r, Removed::Ok);
        let names: Vec<_> = fs::read_dir(p.queue_dir()).unwrap().collect();
        assert!(names.is_empty());
        assert!(!p.log_dir().join("j1.jsonl").exists());
        assert!(!Path::new(&p.data).join("run-settings/j1.json").exists());
        assert_eq!(
            jobs_log(&p),
            "2026-03-04T14:06:07.0000000+09:00  #4 removed by chip (was done) \u{b7} T\n"
        );
    }

    #[test]
    fn a_removed_repeating_job_queues_no_next_copy() {
        let p = root("remove-repeating");
        let mut job = stocked(&p, "j1", "queued");
        job["every"] = json!("daily 09:00");
        fs::write(p.queue_dir().join("j1.json"), job.to_string()).unwrap();
        let r = remove_job(&p, &job, "x", Flavour::Desktop, kst(), at(NOW));
        assert_eq!(r, Removed::Ok);
        assert!(fs::read_dir(p.queue_dir()).unwrap().next().is_none());
    }

    #[test]
    fn remove_goes_by_the_file_not_the_callers_copy() {
        let p = root("remove-file");
        let mut job = stocked(&p, "j1", "running");
        // the caller's copy says queued; the file says running
        job["state"] = json!("queued");
        let r = remove_job(&p, &job, "x", Flavour::Desktop, kst(), at(NOW));
        assert_eq!(r, Removed::Running);
        assert!(p.queue_dir().join("j1.json").exists());
        assert_eq!(jobs_log(&p), "");
    }

    #[test]
    fn remove_refuses_twins_and_touches_neither() {
        let p = root("remove-twins");
        let job = stocked(&p, "j1", "queued");
        fs::copy(
            p.queue_dir().join("j1.json"),
            p.queue_dir().join("copy.json"),
        )
        .unwrap();
        let r = remove_job(&p, &job, "x", Flavour::Desktop, kst(), at(NOW));
        assert_eq!(r, Removed::Twin(2));
        assert!(p.queue_dir().join("j1.json").exists() && p.queue_dir().join("copy.json").exists());
        assert!(p.queue_dir().join("#4 t.md").exists());
        assert_eq!(
            jobs_log(&p),
            "2026-03-04T14:06:07.0000000+09:00  #4 not removed - its id is in 2 job files \u{b7} T\n"
        );
    }

    // Windows only: there an open handle (no FILE_SHARE_DELETE) blocks the
    // delete, which is what `Removed::InUse` and the retry loop in
    // `remove_job` answer. On Unix `fs::remove_file` unlinks a file that is
    // open or flock'd (the lock is advisory), so it is always `Removed::Ok`.
    #[cfg(windows)]
    #[test]
    fn remove_waits_out_a_reader_and_gives_up_after_three_tries() {
        let p = root("remove-held");
        let job = stocked(&p, "j1", "queued");
        let file = p.queue_dir().join("j1.json");
        let held = fsx::try_lock(&file).unwrap();
        let t = std::time::Instant::now();
        let r = remove_job(&p, &job, "x", Flavour::Desktop, kst(), at(NOW));
        assert_eq!(r, Removed::InUse);
        assert!(t.elapsed() >= Duration::from_millis(290));
        // nothing else was touched, nothing logged
        assert!(p.queue_dir().join("#4 t.md").exists());
        assert!(p.queue_dir().join("j1").is_dir());
        assert_eq!(jobs_log(&p), "");
        // let go during the waits: the second try takes it
        let release = std::thread::spawn(move || {
            sleep(Duration::from_millis(150));
            drop(held);
        });
        let r = remove_job(&p, &job, "x", Flavour::Desktop, kst(), at(NOW));
        release.join().unwrap();
        assert_eq!(r, Removed::Ok);
        assert!(!file.exists());
    }

    #[test]
    fn remove_takes_a_read_only_prompt_and_a_misnamed_file() {
        let p = root("remove-ro");
        let q = p.queue_dir();
        let job = stocked(&p, "j1", "done");
        fs::rename(q.join("j1.json"), q.join("other.json")).unwrap();
        let mut perm = fs::metadata(q.join("#4 t.md")).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(q.join("#4 t.md"), perm).unwrap();
        let r = remove_job(&p, &job, "x", Flavour::Desktop, kst(), at(NOW));
        assert_eq!(r, Removed::Ok);
        assert!(!q.join("other.json").exists() && !q.join("#4 t.md").exists());
    }

    /// A link `link` to the folder `target`: a symlink, else (Windows
    /// without the privilege) a junction. False where neither can be made.
    fn link_dir(target: &Path, link: &Path) -> bool {
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_dir(target, link).is_ok()
                || std::process::Command::new("cmd")
                    .args(["/C", "mklink", "/J"])
                    .arg(link)
                    .arg(target)
                    .output()
                    .is_ok_and(|o| o.status.success())
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
    }

    #[test]
    fn remove_takes_a_link_in_the_folder_and_not_what_it_points_at() {
        let p = root("remove-link");
        let job = stocked(&p, "j1", "done");
        let outside = Path::new(&p.data).join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.txt"), "x").unwrap();
        if !link_dir(&outside, &p.queue_dir().join("j1").join("lnk")) {
            return;
        }
        let r = remove_job(&p, &job, "x", Flavour::Desktop, kst(), at(NOW));
        assert_eq!(r, Removed::Ok);
        assert!(!p.queue_dir().join("j1").exists());
        assert!(outside.join("keep.txt").is_file());
    }

    #[test]
    fn remove_of_a_job_with_no_prompt_file_leaves_the_queue_folder() {
        let p = root("remove-nopf");
        let job = stocked(&p, "j1", "done");
        let mut gone = job.clone();
        gone.as_object_mut().unwrap().remove("promptFile");
        fs::write(p.queue_dir().join("j1.json"), gone.to_string()).unwrap();
        let r = remove_job(&p, &gone, "x", Flavour::Desktop, kst(), at(NOW));
        assert_eq!(r, Removed::Ok);
        assert!(p.queue_dir().join("#4 t.md").exists());
    }
}
