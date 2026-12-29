//! The phone's board out of the running overlay's snapshot, or with none out
//! of the scan its exe makes (`--board-scan`, [Source::Scan]): what it reads,
//! the rows made of it and the header sent down.
//!
//! An Err is a decline: a cast that fails, or a text PowerShell 7
//! reads as something else (a date-shaped string under pwsh 7).
//! A scan's own texts never went through ConvertFrom-Json, so that is not
//! asked of them; the queue's and the settings' are.
//! Vector: native/vectors/phone-board.json.
//!
//! [mark] is the board's `seen` and `unseen`, which change a dot of the same
//! overlay's. Vector: native/vectors/compose-receive.json.

use crate::askhook::config::max_mode;
use crate::askhook::leftovers::read_requests;
use crate::askview;
use crate::blockscan::{from_ms, ps_double, ps_int32, ps_int64};
use crate::board::{self, Block, defer_why};
use crate::config::read_config;
use crate::culture::Culture;
use crate::fsx::read_json;
use crate::json::{get, ieq, ps_return, to_ps_string, truthy};
use crate::live::transcript::{find_transcript_in, slug_in};
use crate::movedon::job_mark;
use crate::paths::{Paths, folder_key, join};
use crate::permit::network_path;
use crate::phonejob::{limit_phone_mode, phone_sandbox_ok};
use crate::replystate::{Pick, ReplyState};
use crate::reserve::Hold;
use crate::runlaunch::codex_run_sandbox;
use crate::spare::Spare;
use crate::tailscan::last_mode;
use crate::time::{Flavour, Instant, Made, Zone, date_of_in, json_date, stamp_utc};
use crate::title::format_title;
use chrono::Duration;
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The read size of a transcript's end, as the chat's meta
/// read asks it.
const CHUNK: u64 = 262_144;

/// `[string]$x` of a value read for its text: Err for what pwsh 7 reads as a
/// time, which would then be worded otherwise.
fn text(v: Option<&Value>, fl: Flavour) -> Result<String, String> {
    if fl == Flavour::Core
        && let Some(Value::String(s)) = v
        && !matches!(json_date(s, None, fl), Made::Text)
    {
        return Err("a time where text goes".into());
    }
    Ok(to_ps_string(v))
}

/// `[string]$o.<name>`
pub(crate) fn field(o: &Value, name: &str, fl: Flavour) -> Result<String, String> {
    text(get(Some(o), name), fl)
}

/// `@($x)`: an array's items, nothing for an absent or null value.
fn items(v: Option<&Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => a,
        None | Some(Value::Null) => &[],
        Some(v) => std::slice::from_ref(v),
    }
}

/// Can a row be marked
pub fn row_markable(row: &Value) -> bool {
    let text = |n: &str| to_ps_string(get(Some(row), n));
    ieq(&text("kind"), "session")
        && (!ieq(&text("status"), "busy")
            || truthy(get(Some(row), "unread"))
            || truthy(get(Some(row), "background")))
}

/// Does a job hold the chat
pub(crate) fn job_holds(job: &Value) -> bool {
    let state = to_ps_string(get(Some(job), "state"));
    ieq(&state, "running") || (ieq(&state, "queued") && !truthy(get(Some(job), "auto")))
}

/// The snapshot's freshness test: `schema` 1 and
/// an `at` within 2 minutes either way. Err where a cast throws. The alert
/// footer's counts ask the same.
pub fn overlay_fresh(s: &Value, now: Instant) -> Result<bool, String> {
    let int = |n: &str| ps_int32(get(Some(s), n).unwrap_or(&Value::Null));
    if int("schema")? != 1 {
        return Ok(false);
    }
    let at = get(Some(s), "at");
    if !truthy(at) {
        return Ok(false);
    }
    Ok((now - from_ms(ps_int64(at)?)?).abs() < Duration::minutes(2))
}

/// The running overlay's snapshot, None when it is not running.
pub fn fresh_overlay(p: &Paths, now: Instant, fl: Flavour) -> Result<Option<Value>, String> {
    let Some(s) = ps_return(read_json(&p.overlay(), fl), fl).filter(|s| truthy(Some(s))) else {
        return Ok(None);
    };
    Ok(overlay_fresh(&s, now)?.then_some(s))
}

/// The ids of the chats archived or deleted in the last 2 minutes. Err for an
/// id Windows PowerShell's Get-Content, which reads ANSI, would spell
/// otherwise.
fn just_gone(p: &Paths, now: Instant, fl: Flavour, zone: Zone) -> Result<Vec<String>, String> {
    let Ok(bytes) = fs::read(p.tombstones()) else {
        return Ok(Vec::new());
    };
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let mut ids = Vec::new();
    for line in String::from_utf8_lossy(bytes).lines() {
        let Some((at, path)) = line.split_once('\t').filter(|(_, p)| !p.is_empty()) else {
            continue;
        };
        let when = date_of_in(Some(&Value::from(at)), fl, zone);
        if !when.is_some_and(|w| (now - w).abs() < Duration::seconds(120)) {
            continue;
        }
        let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
        let id = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        if fl == Flavour::Desktop && !id.is_ascii() {
            return Err("a tombstone's id is not ASCII".into());
        }
        ids.push(id.to_string());
    }
    Ok(ids)
}

/// The mode of a transcript's last 256 KB, or of all of one no longer than
/// twice that: the tail, else the head.
fn chunk_mode(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    if len > 2 * CHUNK {
        f.seek(SeekFrom::Start(len - CHUNK)).ok()?;
    }
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    last_mode(&String::from_utf8_lossy(&buf))
}

/// The mode of each cut-off (10) and Recent chat (15) the snapshot has none
/// for.
fn add_modes(snap: &mut Value, claude_home: &Path, fl: Flavour) {
    let root = join(&claude_home.to_string_lossy(), "projects");
    let (mut cut, mut recent) = (0, 0);
    let Some(m) = snap.as_object_mut() else {
        return;
    };
    for (name, list) in m.iter_mut() {
        if !ieq(name, "rows") && !ieq(name, "recent") {
            continue;
        }
        for r in list.as_array_mut().into_iter().flatten() {
            let s = |n: &str| to_ps_string(get(Some(r), n));
            let (sid, kind) = (s("sessionId"), s("kind"));
            let (count, max) = if ieq(&kind, "recent") {
                (&mut recent, 15)
            } else if ieq(&s("status"), "cutoff") {
                (&mut cut, 10)
            } else {
                continue;
            };
            if sid.is_empty() {
                continue;
            }
            *count += 1;
            if *count > max || truthy(get(Some(r), "mode")) || ieq(&kind, "session") {
                continue;
            }
            let (mut path, cwd) = (s("path"), s("cwd"));
            if path.is_empty() && !cwd.is_empty() {
                path = join(&join(&root, &slug_in(&cwd, fl)), &format!("{sid}.jsonl"));
            }
            if path.is_empty() {
                continue;
            }
            if let Some(mode) = chunk_mode(Path::new(&path))
                && let Some(o) = r.as_object_mut()
            {
                o.insert("mode".into(), mode.into());
            }
        }
    }
}

/// Epoch ms or a time as UTC ISO.
fn iso(v: Option<&Value>, fl: Flavour, zone: Zone) -> Value {
    let s = to_ps_string(v);
    let at = if s.len() >= 10 && s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok().and_then(|ms| from_ms(ms).ok())
    } else {
        date_of_in(v, fl, zone)
    };
    at.map_or(Value::Null, |t| stamp_utc(t).into())
}

/// The first line with text,
/// whitespace folded, cut to `max` UTF-16 units without splitting a pair.
fn board_line(s: &str, max: usize) -> String {
    let line = s.split('\n').find(|l| !l.trim().is_empty()).unwrap_or("");
    let one = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let u: Vec<u16> = one.encode_utf16().collect();
    if u.len() <= max {
        return one;
    }
    let mut n = max - 1;
    if n > 0 && (0xD800..0xDC00).contains(&u[n - 1]) {
        n -= 1;
    }
    format!("{}\u{2026}", String::from_utf16_lossy(&u[..n]).trim_end())
}

/// A folder's key: `\` as `/`, no trailing slash,
/// ASCII letters lower-cased.
pub fn group_key(path: &str) -> String {
    let k = path.replace('\\', "/");
    k.trim_end_matches('/').to_ascii_lowercase()
}

/// `C:`, with nothing after it.
fn bare_drive(c: &str) -> bool {
    c.len() == 2 && c.as_bytes()[1] == b':'
}

/// A folder cut of its trailing separators, as it is asked about and acted on:
/// a bare drive gets its root's back, for `C:` as a path is whatever folder a
/// process is in on that drive.
pub(crate) fn as_folder(dir: &str) -> Cow<'_, str> {
    if bare_drive(dir) {
        format!("{dir}\\").into()
    } else {
        dir.into()
    }
}

/// `Split-Path -Leaf` and `-Parent` of a folder with no trailing separator;
/// the parent is None where PowerShell gives none. A bare drive, a drive's
/// root less its separator, is its own name (PowerShell names whatever folder
/// its process is in on that drive).
pub(crate) fn split_path(c: &str, fl: Flavour) -> (String, Option<String>) {
    if bare_drive(c) {
        return (c.to_string(), Some(String::new()));
    }
    let sep = std::path::MAIN_SEPARATOR_STR;
    let p = c.replace(['\\', '/'], sep);
    let Some(i) = p.rfind(sep) else {
        return (p, Some(String::new()));
    };
    let (head, leaf) = (&p[..i], &p[i + 1..]);
    // a UNC share's root: Windows PowerShell gives neither part, pwsh both
    let unc_root = head.len() > 2 && head.starts_with("\\\\") && !head[2..].contains('\\');
    if unc_root && fl == Flavour::Desktop {
        return (String::new(), Some(String::new()));
    }
    let parent = if head.len() == 2 && head.ends_with(':') {
        format!("{head}{sep}")
    } else {
        head.to_string()
    };
    (leaf.to_string(), Some(parent))
}

/// A folder on another
/// machine is not asked and counts as there.
pub(crate) fn folder_there(path: &str) -> bool {
    !path.is_empty() && (network_path(path) || Path::new(path).is_dir())
}

/// What a question asks, in words
fn ask_what(view: &Value) -> String {
    let names: Vec<String> = items(get(Some(view), "q"))
        .iter()
        .map(|q| {
            if truthy(get(Some(q), "h")) {
                to_ps_string(get(Some(q), "h"))
            } else {
                board_line(&to_ps_string(get(Some(q), "t")), 40)
            }
        })
        .collect();
    match names.len() {
        0 => String::new(),
        1 => format!("a question: {}", names[0]),
        n => format!("{n} questions: {}", names.join(", ")),
    }
}

/// Where the snapshot came from.
#[derive(Clone, Copy)]
pub enum Source<'a> {
    /// the running overlay's overlay.json
    Overlay,
    /// the scan made with no overlay running: it keeps no unread dot, so no
    /// row is offered `seen` or `unseen`
    Scan {
        /// CutInfo: session id to the reset of a cut-off chat, epoch ms
        cut_info: &'a Map<String, Value>,
    },
}

impl Source<'_> {
    /// The edition the snapshot's own texts are read as: a scan's are as
    /// they are.
    fn snap_fl(self, fl: Flavour) -> Flavour {
        match self {
            Source::Overlay => fl,
            Source::Scan { .. } => Flavour::Desktop,
        }
    }

    /// A scan's chat in a bare drive: left out of the folders and windows.
    fn skips_folder(self, dir: &str) -> bool {
        matches!(self, Source::Scan { .. }) && bare_drive(dir)
    }
}

/// What [convert] reads.
pub struct Convert<'a> {
    pub snap: &'a Value,
    pub source: Source<'a>,
    pub jobs: &'a [Value],
    /// [board::eta]'s, by job id
    pub eta: &'a [(String, String)],
    pub now: Instant,
    /// the chats' config dir, None for the default one
    pub home: Option<&'a str>,
    /// the console's folders
    pub folders: &'a [String],
    /// session id to the question its chat waits on
    pub asks: &'a [(String, Value)],
    pub cap: &'a str,
    pub fl: Flavour,
    pub zone: Zone,
}

/// The board with a key in every `h`, and what each key stands for.
pub struct Board {
    pub body: Value,
    pub items: Vec<(String, Pick)>,
}

/// What the rows share as they are built.
struct Rows<'a, 'b> {
    c: &'b Convert<'a>,
    jobs: Vec<&'a Value>,
    items: Vec<(String, Pick)>,
    dirs: Map<String, Value>,
}

impl Rows<'_, '_> {
    fn key(&mut self, k: String, pick: Pick) -> String {
        if !self.items.iter().any(|(have, _)| ieq(have, &k)) {
            self.items.push((k.clone(), pick));
        }
        k
    }

    fn job_key(&mut self, j: &Value) -> Result<String, String> {
        let (c, fl) = (self.c, self.c.fl);
        let id = field(j, "id", fl)?;
        let pick = Pick {
            kind: "job".into(),
            job_id: Some(id.clone()),
            seq: Some(seq(j)?),
            session_id: Some(field(j, "sessionId", fl)?),
            title: Some(field(j, "title", fl)?),
            mark: job_mark(Some(j), fl, c.zone)?,
            path: Some(field(j, "path", fl)?),
            ..Pick::default()
        };
        Ok(self.key(format!("job|{id}"), pick))
    }

    fn chat_key(&mut self, sid: &str, cwd: &str, title: &str, path: Option<String>) -> String {
        let pick = Pick {
            kind: "chat".into(),
            session_id: Some(sid.into()),
            provider: Some("claude".into()),
            cwd: Some(cwd.into()),
            title: Some(title.into()),
            home: Some(self.c.home.map(str::to_string)),
            path: path.filter(|p| !p.is_empty()),
            ..Pick::default()
        };
        self.key(format!("chat|{sid}"), pick)
    }

    /// What the queue says of when a job goes.
    fn sends(&self, j: &Value) -> Result<String, String> {
        let c = self.c;
        let state = field(j, "state", c.fl)?;
        Ok(match state.to_ascii_lowercase().as_str() {
            "queued" => {
                let held = date_of_in(get(Some(j), "deferUntil"), c.fl, c.zone)
                    .filter(|d| *d > c.now)
                    .and_then(|_| defer_why(j, c.now, c.fl, c.zone));
                let id = to_ps_string(get(Some(j), "id"));
                held.filter(|w| !w.is_empty())
                    .or_else(|| {
                        let found = c.eta.iter().find(|(k, _)| ieq(k, &id));
                        found.map(|(_, e)| e.clone()).filter(|e| !e.is_empty())
                    })
                    .unwrap_or_else(|| "next".into())
            }
            "running" => "running now".into(),
            "needs-input" => "needs you".into(),
            _ => state,
        })
    }

    /// The jobs riding on the chat `sid`.
    fn jobs_of(&mut self, sid: &str) -> Result<Vec<Value>, String> {
        let fl = self.c.fl;
        let mut out = Vec::new();
        for j in self.jobs.clone() {
            if !ieq(&to_ps_string(get(Some(j), "sessionId")), sid) {
                continue;
            }
            out.push(
                json!({"h": self.job_key(j)?, "n": seq(j)?, "s": field(j, "state", fl)?,
                "e": self.sends(j)?, "k": field(j, "kind", fl)?}),
            );
        }
        Ok(out)
    }

    /// `m`, `mc`, `known` for a row whose chat's mode was read, then `acts`.
    fn mode_and_acts(&self, r: &Value, row: &mut Value) -> Result<(), String> {
        let fl = self.c.source.snap_fl(self.c.fl);
        let m = field(r, "mode", fl)?;
        if !m.is_empty() {
            let lim = limit_phone_mode(&m, self.c.cap, "");
            row["m"] = lim.mode.into();
            row["mc"] = lim.capped.into();
            row["known"] = true.into();
        }
        let sid = field(r, "sessionId", fl)?;
        let (cwd, status) = (field(r, "cwd", fl)?, field(r, "status", fl)?);
        let place = field(r, "where", fl)?;
        let held = self
            .jobs
            .iter()
            .any(|j| ieq(&to_ps_string(get(Some(j), "sessionId")), &sid) && job_holds(j));
        let new = (matches!(self.c.source, Source::Overlay) && row_markable(r))
            .then(|| truthy(get(Some(r), "unread")));
        row["acts"] = json!(chat_acts(new, &cwd, &place, &sid, held, &status));
        Ok(())
    }

    /// The folder itself by its key, the first one seen for it.
    fn dir(&mut self, g: &str, p: &str) {
        let d = p.trim().trim_end_matches(['\\', '/']).replace('\\', "/");
        if !g.is_empty() && !d.is_empty() && !self.dirs.keys().any(|k| ieq(k, g)) {
            self.dirs.insert(g.into(), d.into());
        }
    }
}

/// What the page may offer for one Claude chat beside its messages, `new` its
/// dot, None where there is none to mark.
pub(crate) fn chat_acts(
    new: Option<bool>,
    cwd: &str,
    place: &str,
    sid: &str,
    held: bool,
    status: &str,
) -> Vec<&'static str> {
    let mut acts = Vec::new();
    if let Some(new) = new {
        acts.push(if new { "seen" } else { "unseen" });
    }
    if !cwd.is_empty() && !ieq(place, "terminal") && is_guid(sid) {
        acts.push("open");
    }
    let busy = ["busy", "waiting"].iter().any(|s| ieq(status, s));
    let away = ["terminal", "run"].iter().any(|s| ieq(place, s));
    if !held && !busy && !away {
        acts.extend(["archive", "delete"]);
    }
    acts
}

/// The chats' config dir for a pick: None for `$HOME`'s own `.claude`.
pub(crate) fn other_home(claude_home: &Path, user_home: &Path) -> Option<String> {
    let claude = claude_home.to_string_lossy();
    let trim = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    let default = join(&user_home.to_string_lossy(), ".claude");
    (trim(&claude) != trim(&default)).then(|| claude.to_string())
}

/// The folders data/console-state.json has, each as its text.
pub(crate) fn console_folders(p: &Paths, fl: Flavour) -> Result<Vec<String>, String> {
    let state = ps_return(read_json(&p.console_state(), fl), fl);
    items(get(state.as_ref(), "folders"))
        .iter()
        .filter(|f| truthy(Some(f)))
        .map(|f| text(Some(f), fl))
        .collect()
}

pub(crate) fn seq(j: &Value) -> Result<i32, String> {
    let n = ps_int32(get(Some(j), "seq").unwrap_or(&Value::Null))?;
    Ok(n as i32)
}

/// `^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$`
pub fn is_guid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(crate) fn first8(s: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().take(8).collect();
    String::from_utf16_lossy(&u)
}

/// The board made of what was read. Pure.
pub fn convert(c: &Convert) -> Result<Board, String> {
    let (fl, zone) = (c.fl, c.zone);
    // the snapshot's texts are read as `sfl`, the queue's and console's as `fl`
    let sfl = c.source.snap_fl(fl);
    let cutoff12 = c.now - Duration::hours(12);
    let board_jobs: Vec<&Value> = c
        .jobs
        .iter()
        .filter(|j| {
            let state = to_ps_string(get(Some(j), "state"));
            ["queued", "running", "needs-input"]
                .iter()
                .any(|s| ieq(&state, s))
                || (ieq(&state, "failed")
                    && date_of_in(get(Some(j), "endedAt"), fl, zone).is_some_and(|t| t > cutoff12))
        })
        .collect();
    let mut b = Rows {
        c,
        jobs: board_jobs,
        items: Vec::new(),
        dirs: Map::new(),
    };
    let mut more = 0;
    let (mut open, mut cut) = (Vec::new(), Vec::new());
    for r in items(get(Some(c.snap), "rows")) {
        if !truthy(Some(r)) {
            continue;
        }
        let kind = field(r, "kind", sfl)?;
        let mut chat = field(r, "chat", sfl)?;
        let sid = field(r, "sessionId", sfl)?;
        if sid.is_empty() || ieq(&kind, "job") {
            continue;
        }
        let raw_title = field(r, "title", sfl)?;
        let title = format_title(&raw_title, 60);
        let cwd = field(r, "cwd", sfl)?;
        let since = get(Some(r), "since");
        let status = field(r, "status", sfl)?;
        let g = group_key(&cwd);
        if ieq(&chat, "cutoff") || ieq(&status, "cutoff") {
            if cut.len() >= 10 {
                more += 1;
                continue;
            }
            let detail = field(r, "detail", sfl)?;
            let auto = get(Some(r), "auto").filter(|a| truthy(Some(a)));
            let cut_why = match auto {
                Some(a) => field(a, "cutWhy", sfl)?,
                None => String::new(),
            };
            let busy =
                ieq(&cut_why, "overloaded") || (cut_why.is_empty() && detail.starts_with("529"));
            let h = b.chat_key(&sid, &cwd, &raw_title, Some(field(r, "path", sfl)?));
            let jobs = b.jobs_of(&sid)?;
            let mut row = json!({"h": h, "id8": first8(&sid), "t": title,
                "f": field(r, "project", sfl)?, "g": g, "where": field(r, "where", sfl)?,
                "why": if busy { "overloaded" } else { "limit" }, "d": detail,
                "reset": null, "age": iso(since, fl, zone), "jobs": jobs});
            if let Source::Scan { cut_info } = c.source
                && let Some(at) = cut_info.iter().find(|(k, _)| ieq(k, &sid))
                && truthy(Some(at.1))
            {
                row["reset"] = iso(Some(at.1), fl, zone);
            }
            if let Some(a) = auto {
                let long = field(a, "long", sfl)?;
                if !long.is_empty() {
                    row["al"] = long.into();
                }
            }
            b.mode_and_acts(r, &mut row)?;
            b.dir(&g, &cwd);
            cut.push(row);
            continue;
        }
        if !ieq(&kind, "session") || !["waiting", "busy", "idle"].iter().any(|s| ieq(&chat, s)) {
            continue;
        }
        let provider = field(r, "provider", sfl)?;
        if ["codex", "antigravity", "copilotcli"]
            .iter()
            .any(|p| ieq(&provider, p))
        {
            continue;
        }
        if open.len() >= 25 {
            more += 1;
            continue;
        }
        let ask = c.asks.iter().find(|(k, _)| ieq(k, &sid)).map(|(_, v)| v);
        if ask.is_some() {
            chat = "waiting".into();
        }
        let h = b.chat_key(&sid, &cwd, &raw_title, None);
        let what = match ask {
            Some(v) => ask_what(v),
            None if ieq(&chat, "waiting") => field(r, "detail", sfl)?,
            None => String::new(),
        };
        let jobs = b.jobs_of(&sid)?;
        let mut row = json!({"h": h, "id8": first8(&sid), "t": title,
            "f": field(r, "project", sfl)?, "g": g, "where": field(r, "where", sfl)?,
            "state": chat, "what": what,
            "prompt": board_line(&field(r, "prompt", sfl)?, 120),
            "new": truthy(get(Some(r), "unread")), "age": iso(since, fl, zone), "jobs": jobs});
        if let Some(q) = get(Some(r), "quiet").filter(|q| truthy(Some(q)))
            && ask.is_none()
            && (ieq(&chat, "busy") || ieq(&status, "running"))
        {
            row["quiet"] = iso(get(Some(q), "since"), fl, zone);
        }
        if let Some(v) = ask {
            row["ask"] = v.clone();
        }
        b.mode_and_acts(r, &mut row)?;
        b.dir(&g, &cwd);
        open.push(row);
    }
    let mut queue = Vec::new();
    for j in b.jobs.clone() {
        if queue.len() >= 30 {
            more += 1;
            continue;
        }
        let provider = field(j, "provider", fl)?;
        let codex = ieq(&provider, "codex");
        let (mode, capped) = if codex {
            let sandbox = codex_run_sandbox(j).sandbox;
            if phone_sandbox_ok(sandbox, c.cap) {
                (sandbox.to_string(), false)
            } else {
                ("workspace-write".to_string(), true)
            }
        } else {
            let mut m = field(j, "mode", fl)?;
            if m.is_empty() {
                m = field(j, "modeAtQueue", fl)?;
            }
            if m.is_empty() {
                m = "default".into();
            }
            let lim = limit_phone_mode(&m, c.cap, &provider);
            (lim.mode, lim.capped)
        };
        let cwd = field(j, "cwd", fl)?;
        let folder = if cwd.is_empty() {
            String::new()
        } else {
            split_path(cwd.trim_end_matches(['\\', '/']), fl).0
        };
        let id = field(j, "id", fl)?;
        let mut row = json!({"h": b.job_key(j)?, "n": seq(j)?,
            "t": format_title(&field(j, "title", fl)?, 60), "s": field(j, "state", fl)?,
            "e": b.sends(j)?, "k": field(j, "kind", fl)?, "p": provider, "f": folder,
            "id8": first8(&field(j, "sessionId", fl)?), "m": mode, "mc": capped});
        let key = format!("j:{id}");
        let run = items(get(Some(c.snap), "rows"))
            .iter()
            .find(|r| ieq(&to_ps_string(get(Some(r), "key")), &key));
        if let Some(q) = run
            .and_then(|r| get(Some(r), "quiet"))
            .filter(|q| truthy(Some(q)))
        {
            row["quiet"] = iso(get(Some(q), "since"), fl, zone);
        }
        queue.push(row);
    }
    let mut recent = Vec::new();
    for r in items(get(Some(c.snap), "recent")) {
        if !truthy(Some(r)) {
            continue;
        }
        let sid = field(r, "sessionId", sfl)?;
        if sid.is_empty() {
            continue;
        }
        if recent.len() >= 15 {
            more += 1;
            continue;
        }
        let title = field(r, "title", sfl)?;
        let h = b.chat_key(&sid, &field(r, "cwd", sfl)?, &title, None);
        let mut row = json!({"h": h, "id8": first8(&sid), "t": format_title(&title, 60),
            "f": field(r, "project", sfl)?, "age": iso(get(Some(r), "since"), fl, zone)});
        b.mode_and_acts(r, &mut row)?;
        recent.push(row);
    }
    // where a new chat can start: folders chatq knows, a task's row aside
    let mut cands = Vec::new();
    for r in items(get(Some(c.snap), "rows")) {
        if !ieq(&field(r, "kind", sfl)?, "task") {
            cands.push(field(r, "cwd", sfl)?);
        }
    }
    for r in items(get(Some(c.snap), "recent")) {
        cands.push(field(r, "cwd", sfl)?);
    }
    cands.retain(|d| !c.source.skips_folder(d.trim_end_matches(['\\', '/'])));
    cands.extend(c.folders.iter().cloned());
    for j in &b.jobs {
        cands.push(field(j, "cwd", fl)?);
    }
    let mut folders = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for cand in &cands {
        let dir = cand.trim_end_matches(['\\', '/']);
        if dir.is_empty() || folders.len() >= 15 {
            continue;
        }
        let k = folder_key(dir);
        if seen.iter().any(|s| ieq(s, &k)) {
            continue;
        }
        seen.push(k.clone());
        let (mut leaf, parent) = split_path(dir, fl);
        if leaf.is_empty() {
            leaf = dir.to_string();
        }
        let pick = Pick {
            kind: "folder".into(),
            cwd: Some(as_folder(dir).into_owned()),
            title: Some(leaf.clone()),
            ..Pick::default()
        };
        let h = b.key(format!("folder|{k}"), pick);
        folders.push(json!({"h": h, "n": leaf, "w": parent}));
    }
    let mut usage = Vec::new();
    for u in items(get(get(Some(c.snap), "header"), "usage")) {
        if !truthy(Some(u)) {
            continue;
        }
        let at = get(Some(u), "at");
        let stale = if truthy(at) {
            c.now - from_ms(ps_int64(at)?)? >= Duration::minutes(10)
        } else {
            truthy(get(Some(u), "stale"))
        };
        let mut parts = Vec::new();
        for w in items(get(Some(u), "windows")) {
            if !truthy(Some(w)) {
                continue;
            }
            let pct = get(Some(w), "percent");
            // `[int]` of text goes through [double]
            if matches!(pct, Some(Value::String(_))) {
                ps_double(pct)?;
            }
            parts.push(json!({"w": field(w, "label", sfl)?,
                "pct": ps_int32(pct.unwrap_or(&Value::Null))?,
                "reset": iso(get(Some(w), "resetsAt"), fl, zone),
                "limited": truthy(get(Some(w), "limited")),
                "sev": field(w, "severity", sfl)?}));
        }
        usage.push(json!({"p": field(u, "provider", sfl)?, "parts": parts,
            "asof": iso(at, fl, zone), "stale": stale, "st": field(u, "status", sfl)?}));
    }
    // a window on a folder no open or cut-off chat is in: its name only
    let mut row_g: Vec<String> = open
        .iter()
        .chain(&cut)
        .filter_map(|x| x["g"].as_str().filter(|g| !g.is_empty()))
        .map(str::to_string)
        .collect();
    let mut windows = Vec::new();
    for w in items(get(get(Some(c.snap), "ui"), "windows")) {
        if !truthy(Some(w)) {
            continue;
        }
        let cwd = field(w, "cwd", sfl)?;
        let wc = cwd.trim().trim_end_matches(['\\', '/']);
        let g = group_key(wc);
        if g.is_empty() || row_g.iter().any(|x| ieq(x, &g)) || c.source.skips_folder(wc) {
            continue;
        }
        row_g.push(g.clone());
        let name = split_path(wc, fl).0;
        let name = if name.is_empty() { wc } else { &name };
        windows.push(json!({"n": name, "g": g}));
        b.dir(&g, wc);
    }
    let from = match c.source {
        Source::Overlay => "overlay",
        Source::Scan { .. } => "scan",
    };
    let body = json!({"v": 3, "kind": "board", "ref": "", "ts": 0, "host": "", "cap": "",
        "newMode": "", "listen": "", "until": null, "compose": true, "from": from,
        "left": 0, "usage": usage, "open": open, "cut": cut, "windows": windows,
        "dirs": b.dirs, "queue": queue, "recent": recent, "folders": folders, "more": more});
    Ok(Board {
        body,
        items: b.items,
    })
}

/// What [build] reads beside the files.
pub struct Build<'a> {
    pub paths: &'a Paths,
    /// [fresh_overlay]'s, or a scan's
    pub snap: Value,
    pub source: Source<'a>,
    pub jobs: &'a [Value],
    /// the lanes the watcher holds
    pub blocks: &'a [(String, Block)],
    pub reserve: &'a [(String, Hold)],
    pub spare: &'a [(String, Spare)],
    pub slots: u32,
    /// `$script:ChatClaudeHome`
    pub claude_home: &'a Path,
    /// `$HOME`
    pub user_home: &'a Path,
    /// the reply config's `Links`
    pub links: bool,
    /// Is the question's hook still waiting
    pub alive: &'a dyn Fn(&Value) -> bool,
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
    pub culture: &'a Culture,
}

/// The requests of `data/ask/` as they are once the leftovers are removed:
/// without those an hour past their end. Nothing is written.
fn requests(b: &Build) -> Vec<Value> {
    read_requests(&b.paths.ask_dir(), b.fl)
        .into_iter()
        .map(|(_, q)| q)
        .filter(|q| {
            let date = |n: &str| date_of_in(get(Some(q), n), b.fl, b.zone);
            let last = [date("until"), date("changedAt"), date("at")]
                .into_iter()
                .flatten()
                .max();
            ieq(&to_ps_string(get(Some(q), "state")), "open")
                || last.is_some_and(|l| l + Duration::hours(1) >= b.now)
        })
        .collect()
}

/// The question each waiting row's chat waits on, from its own transcript.
fn asks(b: &Build, snap: &Value, cfg: &Value) -> Result<Vec<(String, Value)>, String> {
    let reqs = requests(b);
    let held: Vec<String> = reqs
        .iter()
        .filter(|q| {
            ieq(&to_ps_string(get(Some(q), "state")), "open")
                && date_of_in(get(Some(q), "until"), b.fl, b.zone).is_some_and(|u| u > b.now)
        })
        .map(|q| to_ps_string(get(Some(q), "session")))
        .collect();
    let mut out: Vec<(String, Value)> = Vec::new();
    let sfl = b.source.snap_fl(b.fl);
    for r in items(get(Some(snap), "rows")) {
        if !ieq(&field(r, "kind", sfl)?, "session") {
            continue;
        }
        let sid = field(r, "sessionId", sfl)?;
        let chat = field(r, "chat", sfl)?;
        let waits =
            ieq(&chat, "waiting") || (ieq(&chat, "busy") && held.iter().any(|h| ieq(h, &sid)));
        if sid.is_empty() || !waits || out.iter().any(|(k, _)| ieq(k, &sid)) {
            continue;
        }
        let cwd = field(r, "cwd", sfl)?;
        if cwd.is_empty() {
            continue;
        }
        let home = b.claude_home.to_string_lossy();
        let dir = join(&join(&home, "projects"), &slug_in(&cwd, b.fl));
        let direct = PathBuf::from(join(&dir, &format!("{sid}.jsonl")));
        let path = if direct.exists() {
            direct
        } else {
            match find_transcript_in(b.claude_home, &cwd, &sid, b.fl) {
                Some(p) => p,
                None => continue,
            }
        };
        let inputs = askview::Inputs {
            session_id: &sid,
            path: &path,
            links: b.links,
            cfg,
            requests: &reqs,
            now: b.now,
            fl: b.fl,
            zone: b.zone,
        };
        if let Some(v) = askview::view(&inputs, b.alive) {
            out.push((sid, v));
        }
    }
    Ok(out)
}

/// The board over a snapshot. Writes
/// nothing: the tidy of `data/ask/` is the caller's, once it may write.
pub fn build(mut b: Build) -> Result<Board, String> {
    let (fl, zone, now) = (b.fl, b.zone, b.now);
    let mut snap = std::mem::take(&mut b.snap);
    let gone = just_gone(b.paths, now, fl, zone)?;
    if !gone.is_empty()
        && let Some(m) = snap.as_object_mut()
    {
        for (name, list) in m.iter_mut() {
            if !ieq(name, "rows") && !ieq(name, "recent") {
                continue;
            }
            if let Some(a) = list.as_array_mut() {
                a.retain(|r| {
                    let sid = to_ps_string(get(Some(r), "sessionId"));
                    truthy(Some(r)) && !gone.iter().any(|g| ieq(g, &sid))
                });
            }
        }
    }
    add_modes(&mut snap, b.claude_home, fl);
    let eta = board::eta(
        b.jobs, b.blocks, b.reserve, b.spare, b.slots, now, fl, zone, b.culture,
    );
    let home = other_home(b.claude_home, b.user_home);
    let mut folders = console_folders(b.paths, fl)?;
    folders.retain(|f| folder_there(f));
    let cfg = read_config(&b.paths.config(), fl);
    let asks = asks(&b, &snap, &cfg)?;
    let cap = max_mode(&cfg);
    let mut out = convert(&Convert {
        snap: &snap,
        source: b.source,
        jobs: b.jobs,
        eta: &eta,
        now,
        home: home.as_deref(),
        folders: &folders,
        asks: &asks,
        cap: &cap,
        fl,
        zone,
    })?;
    // a folder gone since is not offered
    let lost: Vec<String> = out
        .items
        .iter()
        .filter(|(_, p)| p.kind == "folder" && !folder_there(p.cwd.as_deref().unwrap_or_default()))
        .map(|(k, _)| k.clone())
        .collect();
    if !lost.is_empty() {
        out.items.retain(|(k, _)| !lost.contains(k));
        if let Some(a) = out.body["folders"].as_array_mut() {
            a.retain(|f| !lost.iter().any(|k| f["h"] == k.as_str()));
        }
    }
    Ok(out)
}

/// The handles in place of the
/// keys the board was built with.
pub fn set_handles(body: &mut Value, map: &[(String, String)]) {
    let handle = |h: &mut Value| {
        let key = h.as_str().unwrap_or_default();
        let found = map.iter().find(|(k, _)| ieq(k, key));
        *h = found.map_or("", |(_, h)| h.as_str()).into();
    };
    for section in ["open", "cut", "queue", "recent", "chats", "folders"] {
        // a list has no open or cut: indexing one would put it in as null
        let rows = body.get_mut(section).and_then(Value::as_array_mut);
        for row in rows.into_iter().flatten() {
            if let Some(h) = row.get_mut("h") {
                handle(h);
            }
            let jobs = row.get_mut("jobs").and_then(Value::as_array_mut);
            for j in jobs.into_iter().flatten() {
                if let Some(h) = j.get_mut("h") {
                    handle(h);
                }
            }
        }
    }
}

/// The theme word of the overlay's config, None
/// where one of its numbers is no number.
fn theme(cfg: &Value) -> Option<String> {
    let o = get(Some(cfg), "overlay").filter(|o| truthy(Some(o)));
    let val = |n: &str| get(o, n).filter(|v| !v.is_null());
    let ints = [
        "width",
        "maxRows",
        "hudSize",
        "characterSize",
        "chipDelayMs",
        "usageSeconds",
        "recent",
        "askAutoSeconds",
        "memoryWarn",
        "restartMB",
    ];
    let blank = |v: &Value| v.as_str().is_some_and(str::is_empty);
    for n in ints {
        if let Some(v) = val(n).filter(|v| !blank(v)) {
            ps_int32(v).ok()?;
        }
    }
    for n in ["opacity", "leakGB"] {
        if let Some(v) = val(n) {
            ps_double(Some(v)).ok()?;
        }
    }
    let t = val("theme").map_or("vscode".into(), |v| to_ps_string(Some(v)).to_lowercase());
    let known = ["dark", "light", "system", "vscode"].contains(&t.as_str());
    Some(if known { t } else { "dark".into() })
}

/// `^#([0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})\z`
fn is_hex_colour(s: &str) -> bool {
    s.strip_prefix('#').is_some_and(|h| {
        matches!(h.len(), 3 | 4 | 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// The Panel view's theme, None
/// where no look can be made.
fn look(p: &Paths, cfg: &Value, fl: Flavour) -> Option<Value> {
    let t = theme(cfg)?;
    let mut look = json!({"t": t});
    if t != "vscode" {
        return Some(look);
    }
    let file = p.vscode_theme();
    if !fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 65_536) {
        return Some(look);
    }
    let starts = fs::read(&file).is_ok_and(|b| {
        let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
        String::from_utf8_lossy(b).trim_start().starts_with('{')
    });
    let Some(j) = starts.then(|| read_json(&file, fl)).flatten() else {
        return Some(look);
    };
    let kind = to_ps_string(get(Some(&j), "kind"));
    look["k"] = if kind.ends_with("light") {
        "light"
    } else {
        "dark"
    }
    .into();
    if kind.starts_with("hc") {
        look["h"] = true.into();
    }
    let colors = get(Some(&j), "colors");
    let mut c = Map::new();
    for n in [
        "background",
        "foreground",
        "surface",
        "border",
        "accent",
        "contrastBorder",
        "input",
    ] {
        if let Some(Value::String(v)) = get(colors, n)
            && is_hex_colour(v)
        {
            c.insert(n.into(), v.clone().into());
        }
    }
    if c.contains_key("background") && c.contains_key("foreground") {
        look["c"] = c.into();
    }
    Some(look)
}

/// A tunnel's name, the pattern
fn tunnel_name(s: &str) -> bool {
    let b = s.as_bytes();
    b.first().is_some_and(u8::is_ascii_alphanumeric)
        && b.len() <= 60
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

/// What [complete_header] says of the PC.
pub struct Header<'a> {
    pub paths: &'a Paths,
    /// config.json's value
    pub cfg: &'a Value,
    /// the request's cid
    pub cid: &'a str,
    pub host: &'a str,
    /// the reply config's `NewMode`, `Compose` and `DownPerDay`
    pub new_mode: &'a str,
    pub compose: bool,
    pub down_per_day: i32,
    /// data/replies.json, None where it does not read
    pub state: Option<&'a ReplyState>,
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
}

/// The header sent down, completed over a board built now or
/// one kept for a resend.
pub fn complete_header(body: &mut Value, h: &Header) {
    let cap = max_mode(h.cfg);
    let rp = get(Some(h.cfg), "reply");
    let host: Vec<u16> = h.host.encode_utf16().take(30).collect();
    body["ref"] = h.cid.into();
    body["ts"] = h.now.timestamp_millis().into();
    body["host"] = String::from_utf16_lossy(&host).into();
    body["newMode"] = limit_phone_mode(h.new_mode, &cap, "").mode.into();
    body["cap"] = cap.into();
    let always =
        ieq(&to_ps_string(get(rp, "listen")), "always") && h.state.is_some_and(|s| s.standing);
    body["listen"] = if always { "always" } else { "alerts" }.into();
    let until = h.state.and_then(|s| s.open_until).filter(|u| *u > h.now);
    body["until"] = until.map_or(Value::Null, |u| stamp_utc(u).into());
    body["compose"] = h.compose.into();
    let day = h.zone.wall(h.now).format("%Y-%m-%d").to_string();
    let (full, other) = h.state.map_or((0, 0), |s| s.down_count(&day));
    let per_day = if h.down_per_day > 0 {
        h.down_per_day
    } else {
        150
    };
    let left = (i64::from(per_day) + 50 - i64::from(full) - i64::from(other)).max(0);
    body["left"] = left.into();
    let tunnel = to_ps_string(get(rp, "tunnel"));
    let look = look(h.paths, h.cfg, h.fl);
    if let Some(m) = body.as_object_mut() {
        if tunnel_name(&tunnel) {
            let url = format!("https://vscode.dev/tunnel/{tunnel}");
            m.insert("tunnel".into(), url.into());
        } else {
            m.remove("tunnel");
        }
        match look {
            Some(l) => m.insert("look".into(), l),
            None => m.remove("look"),
        };
    }
}

/// What a `seen` or `unseen` comes to.
#[derive(Debug)]
pub struct Mark {
    pub ok: bool,
    pub say: String,
    /// the verb and key for overlay-cmd, where the dot is to be changed
    pub verb: Option<String>,
}

/// The `seen` and `unseen` of a chat act from the phone on the handle's chat,
/// up to the line it writes.
pub fn mark(p: &Paths, act: &str, pick: &Pick, now: Instant, fl: Flavour) -> Result<Mark, String> {
    let no = |say: String| {
        Ok(Mark {
            ok: false,
            say,
            verb: None,
        })
    };
    let provider = pick.provider.as_deref().unwrap_or_default();
    if !provider.is_empty() && !ieq(provider, "claude") {
        return no(format!("{act} is for Claude chats only"));
    }
    let Some(snap) = fresh_overlay(p, now, fl)? else {
        return no(
            "the overlay is not running at the PC - it keeps the unread dots, so nothing was marked"
                .into(),
        );
    };
    let sid = pick.session_id.as_deref().unwrap_or_default();
    let row = items(get(Some(&snap), "rows")).iter().find(|r| {
        let text = |n: &str| to_ps_string(get(Some(r), n));
        ieq(&text("kind"), "session") && ieq(&text("sessionId"), sid)
    });
    let Some(row) = row else {
        return no(
            "that chat is not open at the PC any more - the list is out of date, refresh it".into(),
        );
    };
    let seen = ieq(act, "seen");
    if !seen && !row_markable(row) {
        return no("that chat is working - its dot comes when the turn ends".into());
    }
    let (verb, say) = if seen {
        ("read", "marked read at the PC")
    } else {
        ("unread", "marked unread at the PC")
    };
    Ok(Mark {
        ok: true,
        say: say.into(),
        verb: Some(format!("{verb} {}", field(row, "key", fl)?)),
    })
}

/// A command to the overlay: `<utc time> <verb>` and
/// LF appended to overlay-cmd.
pub fn overlay_command(p: &Paths, verb: &str, now: Instant) -> std::io::Result<()> {
    fs::create_dir_all(&p.data)?;
    let mut f = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(p.overlay_cmd())?;
    f.write_all(format!("{} {verb}\n", stamp_utc(now)).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CWD: &str = "C:/work/projBoard";
    const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    const B: &str = "bbbbbbbb-0000-4000-8000-000000000002";

    fn convert_snap(snap: &Value, asks: &[(String, Value)]) -> Value {
        let now = chrono::DateTime::parse_from_rfc3339("2026-10-15T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        convert(&Convert {
            snap,
            source: Source::Overlay,
            jobs: &[],
            eta: &[],
            now,
            home: None,
            folders: &[],
            asks,
            cap: "acceptEdits",
            fl: Flavour::Desktop,
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap()),
        })
        .unwrap()
        .body
    }

    fn row(id: &str, provider: &str, status: &str) -> Value {
        json!({"key": format!("s:{id}"), "kind": "session", "provider": provider,
            "status": status, "chat": status, "title": "Feed test", "project": "projBoard",
            "sessionId": id, "cwd": CWD, "where": "vscode", "detail": "input needed"})
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-phoneboard")
            .join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A waiting row says its question by the header, and two by both.
    #[test]
    fn a_waiting_rows_words_name_its_questions_by_header() {
        let q = |h: &str| json!({"t": "Which way?", "h": h, "o": []});
        let asks = |qs: Vec<Value>| vec![(A.to_string(), json!({"k": "x", "q": qs}))];
        let snap = json!({"rows": [row(A, "claude", "waiting")]});
        let one = convert_snap(&snap, &asks(vec![q("Stability log")]));
        assert_eq!(one["open"][0]["what"], "a question: Stability log");
        let two = convert_snap(&snap, &asks(vec![q("Stability log"), q("Reach")]));
        assert_eq!(two["open"][0]["what"], "2 questions: Stability log, Reach");
    }

    /// A job's tab of another provider is no open chat, and a VS Code task is
    /// not on the board nor its folder offered for a new chat.
    #[test]
    fn another_providers_tab_and_a_task_row_are_left_off() {
        for provider in ["codex", "antigravity"] {
            let snap = json!({"rows": [row(B, provider, "idle"), row(A, "claude", "idle")]});
            let body = convert_snap(&snap, &[]);
            let open = body["open"].as_array().unwrap();
            assert_eq!(open.len(), 1, "{provider}");
            assert_eq!(open[0]["id8"], "aaaaaaaa");
        }
        let task = json!({"key": "t:7:1", "kind": "task", "status": "running",
            "project": "projOther", "title": "Package", "cwd": "C:/work"});
        let body = convert_snap(&json!({"rows": [row(A, "claude", "idle"), task]}), &[]);
        assert_eq!(body["open"].as_array().unwrap().len(), 1);
        assert_eq!(body["cut"].as_array().unwrap().len(), 0);
        let folders = body["folders"].as_array().unwrap();
        assert_eq!(folders.len(), 1, "{folders:?}");
    }

    /// 10 cut-off chats are read for their mode and an 11th is not; a row
    /// that has one keeps it.
    #[test]
    fn modes_are_read_for_ten_cut_off_chats_and_a_rows_own_is_kept() {
        let dir = scratch("modes");
        let chat = dir.join("chat.jsonl");
        fs::write(&chat, "{\"type\":\"user\",\"permissionMode\":\"plan\"}\n").unwrap();
        let path = chat.to_string_lossy().into_owned();
        let cut = |sid: &str, path: &str| json!({"kind": "cutoff", "status": "cutoff", "sessionId": sid, "path": path});
        let mut own = cut("own", &path);
        own["mode"] = "default".into();
        let mut rows = vec![own];
        rows.extend((2..=9).map(|n| cut(&format!("e{n}"), "")));
        rows.push(cut("tenth", &path));
        rows.push(cut("eleventh", &path));
        let mut snap = json!({"rows": rows, "recent": []});
        add_modes(&mut snap, &dir, Flavour::Desktop);
        assert_eq!(snap["rows"][0]["mode"], "default");
        assert_eq!(snap["rows"][9]["mode"], "plan");
        assert!(snap["rows"][10].get("mode").is_none());
    }

    /// The header's look with a theme file giving every colour it may.
    #[test]
    fn the_fullest_look_is_under_260_bytes() {
        let dir = scratch("look");
        let paths = Paths::new(&dir.to_string_lossy());
        fs::create_dir_all(&paths.data).unwrap();
        let colors: Map<String, Value> = [
            "background",
            "foreground",
            "surface",
            "border",
            "accent",
            "contrastBorder",
            "input",
        ]
        .iter()
        .map(|n| (n.to_string(), "#1a2b3c4d".into()))
        .collect();
        let theme = json!({"kind": "hc-light", "colors": colors});
        fs::write(paths.vscode_theme(), theme.to_string()).unwrap();
        let text = look(&paths, &json!({}), Flavour::Desktop)
            .unwrap()
            .to_string();
        assert!(text.contains("\"input\""), "{text}");
        assert!(text.len() < 260, "{} {text}", text.len());
    }

    /// A board kept from before `-Tunnel off` loses its link to VS Code.
    #[test]
    fn a_kept_boards_header_loses_the_tunnel_once_it_is_off() {
        let dir = scratch("tunnel");
        let paths = Paths::new(&dir.to_string_lossy());
        let header = |body: &mut Value, cfg: &Value| {
            complete_header(
                body,
                &Header {
                    paths: &paths,
                    cfg,
                    cid: "tnref0",
                    host: "pc",
                    new_mode: "plan",
                    compose: false,
                    down_per_day: 0,
                    state: None,
                    now: Instant::UNIX_EPOCH,
                    fl: Flavour::Desktop,
                    zone: Zone::Local,
                },
            )
        };
        let mut body = json!({});
        header(&mut body, &json!({"reply": {"tunnel": "my-pc_2"}}));
        assert_eq!(body["tunnel"], "https://vscode.dev/tunnel/my-pc_2");
        header(&mut body, &json!({"reply": {}}));
        assert!(body.get("tunnel").is_none(), "{body}");
    }

    #[test]
    fn a_deleted_chat_is_held_off_for_two_minutes_and_not_once_its_tombstone_is_gone() {
        let dir = scratch("tombstone");
        let p = Paths::new(dir.to_str().unwrap());
        let file = p.tombstones();
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let now = chrono::Utc::now();
        let gone = |ago: i64| {
            let at = now - Duration::minutes(ago);
            let line = format!("{}\tC:\\work\\chat-1.jsonl\n", at.to_rfc3339());
            fs::write(&file, line).unwrap();
            just_gone(&p, now, Flavour::Core, Zone::Local).unwrap()
        };
        assert!(gone(3).is_empty(), "held for 2 minutes only");
        assert_eq!(gone(0), ["chat-1"]);
        fs::remove_file(&file).unwrap();
        let back = just_gone(&p, now, Flavour::Core, Zone::Local).unwrap();
        assert!(back.is_empty(), "brought back");
    }
}
