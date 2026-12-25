//! What the Claude transcripts say was spent, a day or a project at a time:
//! [Get-ChatUsageHistory](src/chatrm.ps1) ([usage_history_in]) and
//! [Format-ChatUsageCount](src/chatrm.ps1) ([format_count]), with
//! [turns_in], the same pass handed back turn by turn and carrying what
//! the PowerShell has no use for: the model and the 1-hour part of a cache
//! write. Vector: native/vectors/usage-history.json (the sum and the count
//! text; the model and the 1-hour figure are unit-tested below only).
//!
//! The order the files are read in decides which copy of a message counts
//! (the first one met), so it is the PowerShell's, learned by listing a
//! folder of odd names with `Get-ChildItem -Filter *.jsonl -File -Recurse`
//! under Windows PowerShell 5.1 and pwsh 7.7 on one PC:
//! - depth first: a folder's own files, in name order, then each
//!   subfolder, in name order, with its files and folders the same way;
//!   so `b.jsonl` comes before `a/x.jsonl`;
//! - the project folders of the root in name order;
//! - name order is the editions' own: 5.1 gives NTFS's (each character
//!   upper-cased, then by number: [crate::runenv::cmp_names] for Desktop), pwsh 7
//!   a culture collation (`_u` before `z`, `a_2.jsonl` before `a-1.jsonl`
//!   before `a.jsonl`, `10` before `9`), approximated by `collate`. Past
//!   ASCII the approximation falls back to upper-case numbers.
//!
//! Not ported, as nothing writes them: a record that is a list of two or more
//! (PowerShell's member enumeration would read through it), a file led by a
//! UTF-16 or UTF-32 mark (StreamReader detects them), a folder held by a
//! symlink, a cwd that is a bare drive, which `Split-Path -Leaf` answers from
//! the process's own folder (here an Err; the vector cannot pin it), and a
//! count past an Int64 (PowerShell goes to a double; this saturates).
//! Deferred: DEFERRED.md "PowerShell's culture compares, approximated"

use crate::json::{get, ieq, to_ps_string, truthy};
use crate::live::index::to_int;
use crate::live::tail::{get_string, open_read};
use crate::live::transcript::{is_listed_dir, is_listed_file, slug_in};
use crate::runenv::cmp_names;
use crate::time::{Flavour, Instant, Zone, parse_stamp_in, parse_text};
use crate::transcript::{Rec, member, step};
use chrono::{Datelike, Duration, FixedOffset, NaiveDate, NaiveDateTime, Timelike};
use regex::Regex;
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// One row of [usage_history_in]: a day (`yyyy-MM-dd`) or a project.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// `Key`: the local day, or with `by_project` the folder's name (the
    /// slug) or, where a record gave one, the cwd's last part
    pub key: String,
    /// `Input`: input_tokens summed
    pub input: i64,
    /// `Output`: output_tokens summed
    pub output: i64,
    /// `CacheWrite`: cache_creation_input_tokens summed
    pub cache_write: i64,
    /// `CacheRead`: cache_read_input_tokens summed
    pub cache_read: i64,
    /// `Turns`: the messages counted
    pub turns: i64,
}

/// What [usage_history_in] and [turns_in] are asked: the parameters of
/// Get-ChatUsageHistory, with `now` where the PowerShell reads the clock.
#[derive(Clone, Debug, PartialEq)]
pub struct Query<'a> {
    /// `-Days`: today and the days before it; under 1 is 1
    pub days: i32,
    /// `-ByProject`: a row for each project, not each day
    pub by_project: bool,
    /// `-AllProjects`: every folder of the root, not the cwd's alone
    pub all_projects: bool,
    /// `-Cwd`: the directory whose project is read
    pub cwd: &'a str,
    /// `-Root`: Claude's projects folder
    pub root: &'a Path,
    /// `-Now`
    pub now: Instant,
}

/// A message counted once: what one assistant record spent.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    /// The local day of its timestamp
    pub day: NaiveDate,
    /// The project folder's name (the slug)
    pub project: String,
    /// `message.model`; empty where the record gives none
    pub model: String,
    /// `input_tokens`
    pub input: i64,
    /// `output_tokens`
    pub output: i64,
    /// `cache_creation_input_tokens`
    pub cache_write: i64,
    /// `cache_creation.ephemeral_1h_input_tokens`: the part of the cache
    /// write that is kept an hour; 0 where the record has none, and for a
    /// line read off its text, which does not look for it
    pub cache_write_1h: i64,
    /// `cache_read_input_tokens`
    pub cache_read: i64,
    /// The turn's instant, epoch milliseconds UTC
    pub at_ms: i64,
    /// The local hour of its timestamp in the zone given, 0 to 23
    pub hour: u32,
}

/// What a cache of [file_turns] compares to know a transcript is unchanged:
/// new, the PowerShell has no such thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileKey {
    pub path: PathBuf,
    /// the file's last write, epoch milliseconds UTC
    pub modified_ms: i64,
    pub len: u64,
}

/// The candidate turns of one transcript, as [file_turns] reads them: new, the
/// PowerShell has no such list.
#[derive(Clone, Debug, PartialEq)]
pub struct FileTurns {
    /// In file order, each with its dedupe key (`message id|request id`, or
    /// empty where the record has neither, which is never deduped), before
    /// the dedupe across files that [count] makes. None is a turn left out
    /// because a figure of its is not a number: it keeps its key, so the
    /// first copy of a message wins whether or not it is a good one.
    pub turns: Vec<(String, Option<Turn>)>,
}

/// `$_.Name` of a folder, and the leaf of the first cwd a record of it gave.
type Leaves = Vec<(String, Option<String>)>;

static CWD_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""cwd":"((?:[^"\\]|\\.)*)""#).expect("a pattern"));
static STAMP_RX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""timestamp":"(\d{4}-\d\d-\d\d)"#).expect("a pattern"));

/// The patterns the fallback reads a line's last figure and names with, in
/// the order input, output, cache write, cache read, request id, timestamp,
/// message id, model.
static TEXT_RX: LazyLock<[Regex; 8]> = LazyLock::new(|| {
    [
        r#""input_tokens":(\d+)"#,
        r#""output_tokens":(\d+)"#,
        r#""cache_creation_input_tokens":(\d+)"#,
        r#""cache_read_input_tokens":(\d+)"#,
        r#""requestId":"([^"]*)""#,
        r#""timestamp":"([^"]*)""#,
        r#""id":"(msg_[^"]*)""#,
        r#""model":"([^"]*)""#,
    ]
    .map(|p| Regex::new(p).expect("a pattern"))
});

/// [Get-ChatUsageHistory](src/chatrm.ps1): the rows, a day or (by project) a
/// project each, in the order it returns them: by day, oldest first; by
/// project, the largest total first. A day or project with no turn has no
/// row. Err where the PowerShell throws: a figure that is no whole number,
/// a `-Days` that reaches past the calendar, a record whose cwd has no leaf,
/// a read that fails part-way. That is the answer under
/// `$ErrorActionPreference = 'Stop'`, which the vectors run it under; in
/// production (`Continue`) a failed cast or Split-Path only ends its own
/// statement, so the PowerShell would still count the turn's other figures
/// or leave the leaf out. What a caller does with an Err (show the table
/// without that turn, say so) is its own call. `zone` is the machine's, for
/// the local days.
pub fn usage_history_in(q: &Query<'_>, fl: Flavour, zone: Zone) -> Result<Vec<Row>, String> {
    let (turns, leaves) = scan(q, fl, zone)?;
    let mut rows: Vec<Row> = Vec::new();
    // a hashtable by key in the PowerShell; here by name, as `-eq` takes them
    let slot = |rows: &mut Vec<Row>, key: &str| -> usize {
        match rows.iter().position(|r| ieq(&r.key, key)) {
            Some(i) => i,
            None => {
                rows.push(Row {
                    key: key.to_string(),
                    input: 0,
                    output: 0,
                    cache_write: 0,
                    cache_read: 0,
                    turns: 0,
                });
                rows.len() - 1
            }
        }
    };
    for t in &turns {
        let key = if q.by_project {
            t.project.clone()
        } else {
            t.day.format("%Y-%m-%d").to_string()
        };
        let i = slot(&mut rows, &key);
        let r = &mut rows[i];
        r.input = r.input.saturating_add(t.input);
        r.output = r.output.saturating_add(t.output);
        r.cache_write = r.cache_write.saturating_add(t.cache_write);
        r.cache_read = r.cache_read.saturating_add(t.cache_read);
        r.turns += 1;
    }
    if !q.by_project {
        rows.sort_by(|a, b| a.key.cmp(&b.key));
        return Ok(rows);
    }
    // kept by slug until now; two slugs of one folder name show as one line
    let mut by: Vec<Row> = Vec::new();
    for r in rows {
        let leaf = leaves
            .iter()
            .find(|(n, _)| ieq(n, &r.key))
            .and_then(|(_, l)| l.clone())
            .filter(|l| !l.is_empty());
        let key = leaf.unwrap_or_else(|| r.key.clone());
        let i = slot(&mut by, &key);
        let m = &mut by[i];
        m.input = m.input.saturating_add(r.input);
        m.output = m.output.saturating_add(r.output);
        m.cache_write = m.cache_write.saturating_add(r.cache_write);
        m.cache_read = m.cache_read.saturating_add(r.cache_read);
        m.turns += r.turns;
    }
    let total = |r: &Row| {
        i128::from(r.input)
            + i128::from(r.output)
            + i128::from(r.cache_write)
            + i128::from(r.cache_read)
    };
    by.sort_by_key(|r| std::cmp::Reverse(total(r)));
    Ok(by)
}

/// The turns [usage_history_in] adds up, one each, in the order they are
/// counted (files in the walk order above, a file's lines in order): new, the
/// PowerShell has no such list. `by_project` is ignored: it only decides
/// whether a cwd's leaf is read, and no leaf is returned.
pub fn turns_in(q: &Query<'_>, fl: Flavour, zone: Zone) -> Result<Vec<Turn>, String> {
    let q = Query {
        by_project: false,
        ..q.clone()
    };
    scan(&q, fl, zone).map(|(turns, _)| turns)
}

/// [Format-ChatUsageCount](src/chatrm.ps1): 950, 12.3k, 123k, 4.1M. .NET
/// rounds a double's custom format (`0.0`, `0`) halves away from zero on its
/// 15 digits, so 12350 is 12.4k, which `{:.1}` would not say; whole numbers
/// make the same rounding exact here.
pub fn format_count(n: i64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    // PowerShell divides the number as a double
    let x = i128::from(n as f64 as i64);
    if n < 99_950 {
        let t = (x + 50) / 100;
        format!("{}.{}k", t / 10, t % 10)
    } else if n < 999_500 {
        format!("{}k", (x + 500) / 1000)
    } else if n < 99_950_000 {
        let t = (x + 50_000) / 100_000;
        format!("{}.{}M", t / 10, t % 10)
    } else {
        format!("{}M", (x + 500_000) / 1_000_000)
    }
}

// ------------------------------------------------------------------- the scan

/// The window and what the lines read so far have counted.
struct Scan {
    fl: Flavour,
    zone: Zone,
    by_project: bool,
    /// kept in `cands` with their keys and not deduped, a bad figure kept as
    /// a None: [file_turns]
    lenient: bool,
    /// local midnight of the first day
    start: NaiveDateTime,
    /// local midnight after today
    end: NaiveDateTime,
    /// the day before `start`, as text: a stamp dated earlier is dropped
    floor: String,
    seen: HashSet<String>,
    turns: Vec<Turn>,
    cands: Vec<(String, Option<Turn>)>,
}

fn utc() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(0).expect("zero is an offset"))
}

impl Scan {
    /// The window of `q`; `lenient` keeps each turn with its dedupe key and
    /// counts a bad figure as skipped, where the strict scan dedupes as it
    /// goes and fails.
    fn new(q: &Query<'_>, fl: Flavour, zone: Zone, lenient: bool) -> Result<Scan, String> {
        let today = zone.wall(q.now).date();
        // DateTime.AddDays throws before 0001 and past 9999
        let out_of_range =
            || "The added or subtracted value results in an un-representable DateTime.";
        let first = today
            .checked_sub_signed(Duration::days(i64::from(q.days.max(1)) - 1))
            .ok_or_else(out_of_range)?;
        let floor = first
            .pred_opt()
            .filter(|d| d.year() >= 1)
            .ok_or_else(out_of_range)?;
        let after = today
            .succ_opt()
            .filter(|d| d.year() <= 9999)
            .ok_or_else(out_of_range)?;
        let midnight = |d: NaiveDate| d.and_hms_opt(0, 0, 0).expect("midnight");
        Ok(Scan {
            fl,
            zone,
            by_project: q.by_project,
            lenient,
            start: midnight(first),
            end: midnight(after),
            floor: floor.format("%Y-%m-%d").to_string(),
            seen: HashSet::new(),
            turns: Vec::new(),
            cands: Vec::new(),
        })
    }
}

/// The project folders of the root the query reads, in the order read:
/// Get-ChatProjectScope.
fn project_dirs(q: &Query<'_>, fl: Flavour) -> Vec<String> {
    let mut dirs = list_dirs(q.root, fl);
    if !q.all_projects && !dirs.is_empty() {
        // Get-ChatProjectScope: the cwd less its trailing slashes, as a slug
        let slug = slug_in(q.cwd.trim_end_matches(['\\', '/']), fl);
        let mine: Vec<String> = dirs.iter().filter(|n| ieq(n, &slug)).cloned().collect();
        if !mine.is_empty() {
            dirs = mine;
        }
    }
    dirs
}

/// A file's last write, where it says.
fn modified(md: &std::fs::Metadata) -> Option<Instant> {
    md.modified().ok().map(Instant::from)
}

/// Every line of `f`, as the PowerShell reads them: the first without a UTF-8
/// mark, a line ended at LF, CR or CRLF, an empty one counting for nothing.
fn each_line(
    f: File,
    fl: Flavour,
    mut on: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut first_line = true;
    let mut rd = BufReader::new(f);
    let mut buf: Vec<u8> = Vec::new();
    loop {
        buf.clear();
        let n = rd.read_until(b'\n', &mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        let mut chunk = buf.as_slice();
        if first_line {
            // StreamReader takes a UTF-8 mark off the start of the file
            chunk = chunk.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(chunk);
            first_line = false;
        }
        // ReadLine ends a line at LF, CR or CRLF; an empty one counts for nothing
        for piece in chunk.split(|b| *b == b'\n' || *b == b'\r') {
            if !piece.is_empty() {
                on(&get_string(piece, fl))?;
            }
        }
    }
}

fn scan(q: &Query<'_>, fl: Flavour, zone: Zone) -> Result<(Vec<Turn>, Leaves), String> {
    let mut s = Scan::new(q, fl, zone, false)?;
    let mut leaves: Leaves = Vec::new();
    for name in project_dirs(q, fl) {
        let mut leaf: Option<String> = None;
        for file in transcripts(&q.root.join(&name), fl) {
            // a file can vanish between the listing and the open
            let Ok(f) = open_read(&file) else {
                continue;
            };
            let wrote = f
                .metadata()
                .ok()
                .as_ref()
                .and_then(modified)
                .map(|t| zone.wall(t));
            if !wrote.is_some_and(|w| w >= s.start) {
                continue;
            }
            each_line(f, fl, |line| s.line(line, &name, &mut leaf))?;
        }
        leaves.push((name, leaf));
    }
    Ok((s.turns, leaves))
}

/// The transcripts [usage_history_in] would open, in the order it reads them:
/// those of the projects the query reads (all of them with `all_projects`)
/// that were written inside the window; a file that cannot be opened is left
/// out. New, the PowerShell has no such list. Err as [usage_history_in] is
/// for a `days` that reaches past the calendar.
pub fn window_files(q: &Query<'_>, fl: Flavour, zone: Zone) -> Result<Vec<FileKey>, String> {
    let s = Scan::new(q, fl, zone, true)?;
    let mut out = Vec::new();
    for name in project_dirs(q, fl) {
        for file in transcripts(&q.root.join(&name), fl) {
            let Ok(f) = open_read(&file) else {
                continue;
            };
            let Some(md) = f.metadata().ok() else {
                continue;
            };
            let Some(t) = modified(&md) else {
                continue;
            };
            if zone.wall(t) < s.start {
                continue;
            }
            out.push(FileKey {
                path: file,
                modified_ms: t.timestamp_millis(),
                len: md.len(),
            });
        }
    }
    Ok(out)
}

/// The turns of one transcript `path` of [window_files], as the scan of
/// [usage_history_in] meets them, but each kept with its dedupe key and none
/// dropped for being met before (that is [count]'s), and a turn with a figure
/// that is no number kept as a None rather than failing. Err for a file that
/// cannot be opened or read to its end, so that a cache does not keep it as
/// one with no turns. `by_project` is ignored, as in [turns_in]: no leaf is
/// returned, and a cwd that has none must not drop the file. New, the
/// PowerShell has no such list.
pub fn file_turns(
    path: &Path,
    q: &Query<'_>,
    fl: Flavour,
    zone: Zone,
) -> Result<FileTurns, String> {
    let q = Query {
        by_project: false,
        ..q.clone()
    };
    let mut s = Scan::new(&q, fl, zone, true)?;
    // the folder under the root is the project, as the scan names it
    let name = path
        .strip_prefix(q.root)
        .ok()
        .and_then(|p| p.components().next())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .ok_or_else(|| "the file is not under the root".to_string())?;
    let f = open_read(path).map_err(|e| e.to_string())?;
    each_line(f, fl, |line| s.line(line, &name, &mut None))?;
    Ok(FileTurns { turns: s.cands })
}

/// The turns of the files of [file_turns] counted once each, `files` in the
/// order given (the order of [window_files]): of a message met in more than
/// one place the first stays, good or not, as in [turns_in]; a turn with an
/// empty key is never dropped. With how many of the ones that stay are left
/// out for a figure that is no number. New, the PowerShell has no such step.
pub fn count(files: &[&FileTurns]) -> (Vec<Turn>, i64) {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut turns = Vec::new();
    let mut skipped = 0i64;
    for f in files {
        for (key, t) in &f.turns {
            if !key.is_empty() && !seen.insert(key.as_str()) {
                continue;
            }
            match t {
                Some(t) => turns.push(t.clone()),
                None => skipped = skipped.saturating_add(1),
            }
        }
    }
    (turns, skipped)
}

impl Scan {
    /// One line of a transcript of the folder `dir`.
    fn line(&mut self, line: &str, dir: &str, leaf: &mut Option<String>) -> Result<(), String> {
        if leaf.is_none()
            && self.by_project
            && let Some(c) = CWD_RX.captures(line)
        {
            // the slug cannot give the folder's name back; a record's cwd does
            *leaf = Some(leaf_of(&c[1])?);
        }
        if !line.contains("\"usage\"") || !line.contains("\"assistant\"") {
            return Ok(());
        }
        if let Some(c) = STAMP_RX.captures(line)
            && c[1] < *self.floor
        {
            return Ok(());
        }
        // 5.1's parser throws on a tool input with keys that differ only by
        // case; the record still spent tokens, so the figures are read off
        // the text
        let mut rec = Rec::parse(line.as_bytes(), self.fl, self.zone).map(|mut r| {
            if self.fl == Flavour::Desktop
                && let Value::Array(a) = &mut r.v
                && a.len() == 1
            {
                let item = a.pop().unwrap_or(Value::Null);
                r.v = item;
            }
            r
        });
        let (o, mut rec) = if rec.as_ref().is_some_and(|r| truthy(Some(&r.v))) {
            let mut r = rec.take().expect("a parsed record");
            (std::mem::take(&mut r.v), Some(r))
        } else if line.contains("\"type\":\"assistant\"") {
            (from_text(line), None)
        } else {
            return Ok(());
        };
        self.count(&o, rec.as_mut(), dir)
    }

    /// A record `o` (`$o`): counted as a turn if it is a real one, a message
    /// not met before, inside the window. `rec` is the parse it came from, or
    /// None for a record made of the line's text.
    fn count(&mut self, o: &Value, mut rec: Option<&mut Rec<'_>>, dir: &str) -> Result<(), String> {
        if !ieq(&to_ps_string(get(Some(o), "type")), "assistant") {
            return Ok(());
        }
        let Some(msg) = get(Some(o), "message").filter(|m| truthy(Some(m))) else {
            return Ok(());
        };
        let Some(usage) = get(Some(msg), "usage").filter(|u| truthy(Some(u))) else {
            return Ok(());
        };
        let model = text_of(&mut rec, o, &["message", "model"]);
        if ieq(&model, "<synthetic>") {
            return Ok(());
        }
        // [datetime]::TryParse of its text, read as UTC where it names no zone;
        // a parsed record's stamp went through the JSON reader first, which a
        // line's text did not (it takes offsets .NET's TryParse refuses)
        let stamp = to_ps_string(get(Some(o), "timestamp"));
        let when = if rec.is_some() {
            parse_stamp_in(&stamp, self.fl, utc())
        } else {
            parse_text(&stamp, self.fl)
        };
        let Some(instant) = when else {
            return Ok(());
        };
        let at = self.zone.wall(instant);
        if at < self.start || at >= self.end {
            return Ok(());
        }
        let mid = text_of(&mut rec, o, &["message", "id"]);
        let rid = text_of(&mut rec, o, &["requestId"]);
        let key = if mid.is_empty() && rid.is_empty() {
            String::new()
        } else {
            format!("{mid}|{rid}")
        };
        if !self.lenient && !key.is_empty() && !self.seen.insert(key.clone()) {
            return Ok(());
        }
        let fl = self.fl;
        let figure = |name: &str| -> Result<i64, String> {
            match get(Some(usage), name) {
                None | Some(Value::Null) => Ok(0),
                Some(v) => to_int(v, "System.Int64", i64::MIN, i64::MAX, fl),
            }
        };
        let one_hour = get(
            get(Some(usage), "cache_creation"),
            "ephemeral_1h_input_tokens",
        )
        .and_then(|v| to_int(v, "System.Int64", i64::MIN, i64::MAX, fl).ok())
        .unwrap_or(0);
        let figures = || -> Result<Turn, String> {
            Ok(Turn {
                day: at.date(),
                project: dir.to_string(),
                model,
                input: figure("input_tokens")?,
                output: figure("output_tokens")?,
                cache_write: figure("cache_creation_input_tokens")?,
                cache_write_1h: one_hour,
                cache_read: figure("cache_read_input_tokens")?,
                at_ms: instant.timestamp_millis(),
                hour: at.hour(),
            })
        };
        if self.lenient {
            match figures() {
                Ok(t) => self.cands.push((key, Some(t))),
                Err(_) => self.cands.push((key, None)),
            }
        } else {
            self.turns.push(figures()?);
        }
        Ok(())
    }
}

/// The record the fallback makes of a line it could not parse: the last match
/// of each figure and name, text where the PowerShell has text.
fn from_text(line: &str) -> Value {
    let last = |i: usize| {
        TEXT_RX[i]
            .captures_iter(line)
            .last()
            .map_or(Value::Null, |c| Value::String(c[1].to_string()))
    };
    json!({
        "type": "assistant",
        "requestId": last(4),
        "timestamp": last(5),
        "message": {
            "id": last(6),
            "model": last(7),
            "usage": {
                "input_tokens": last(0),
                "output_tokens": last(1),
                "cache_creation_input_tokens": last(2),
                "cache_read_input_tokens": last(3)
            }
        }
    })
}

/// `[string]` of the member at `path` of the record `o`: where the record was
/// parsed, pwsh 7 may have made a date of a string shaped like one, and its
/// text is the date's, so two spellings of an instant are one id.
fn text_of(rec: &mut Option<&mut Rec<'_>>, o: &Value, path: &[&str]) -> String {
    let (mut v, mut ptr) = (o, String::new());
    for name in path {
        match member(v, name) {
            Some((k, x)) => {
                ptr.push_str(&step(k));
                v = x;
            }
            None => return String::new(),
        }
    }
    match rec {
        Some(r) => r.text_at(&ptr, v),
        None => to_ps_string(Some(v)),
    }
}

/// `Split-Path ($cwd.Replace('\\', '\').TrimEnd('\', '/')) -Leaf`, `cwd`
/// as it is written in the JSON (its escapes not read, so a `\"` stays).
/// A drive in front is no part of the leaf (`C:foo` is `foo`); a drive alone
/// (a cwd of `C:\`) is answered from the process's own folder, which this
/// does not read, so that is an Err.
fn leaf_of(cwd: &str) -> Result<String, String> {
    let p = cwd.replace("\\\\", "\\");
    let p = p.trim_end_matches(['\\', '/']);
    if p.is_empty() {
        return Err(
            "Cannot bind argument to parameter 'Path' because it is an empty string.".into(),
        );
    }
    let rest = match p.as_bytes() {
        [d, b':', ..] if d.is_ascii_alphabetic() => &p[2..],
        _ => p,
    };
    if rest.is_empty() {
        return Err(format!(
            "'{p}' is a drive alone: its leaf is the process's own folder, which this does not read."
        ));
    }
    Ok(rest.rsplit(['\\', '/']).next().unwrap_or(rest).to_string())
}

// ------------------------------------------------------------------- the walk

/// `Get-ChildItem -LiteralPath $root -Directory`: the names, in order.
fn list_dirs(root: &Path, fl: Flavour) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = rd
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| is_listed_dir(&m)))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_by(|a, b| name_order(a, b, fl));
    names
}

/// `Get-ChildItem -Filter *.jsonl -File -Recurse`: see the module's walk order.
fn transcripts(dir: &Path, fl: Flavour) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(dir, fl, &mut out);
    out
}

fn walk(dir: &Path, fl: Flavour, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    for e in rd.flatten() {
        let Ok(md) = e.metadata() else {
            continue;
        };
        let name = e.file_name().to_string_lossy().into_owned();
        if is_listed_dir(&md) {
            dirs.push(name);
        } else if is_listed_file(&md)
            && name.len() >= 6
            && name.as_bytes()[name.len() - 6..].eq_ignore_ascii_case(b".jsonl")
        {
            files.push(name);
        }
    }
    files.sort_by(|a, b| name_order(a, b, fl));
    dirs.sort_by(|a, b| name_order(a, b, fl));
    out.extend(files.iter().map(|n| dir.join(n)));
    for d in dirs {
        walk(&dir.join(d), fl, out);
    }
}

/// The order a listing of a folder comes in under `fl`.
fn name_order(a: &str, b: &str, fl: Flavour) -> Ordering {
    match fl {
        Flavour::Desktop => cmp_names(a, b, fl),
        Flavour::Core => collate(a, b),
    }
}

/// Punctuation and symbols in the order a culture collation puts them, all
/// before the digits.
const SYMBOLS: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// A character's place in the collation: white space, symbols, digits,
/// letters (case aside), then anything else by its upper case.
fn weight(c: char) -> (u8, u32) {
    if c.is_whitespace() || c.is_control() {
        (0, c as u32)
    } else if let Some(i) = SYMBOLS.find(c) {
        (1, i as u32)
    } else if c.is_ascii_digit() {
        (2, c as u32)
    } else if c.is_ascii_alphabetic() {
        (3, c.to_ascii_lowercase() as u32)
    } else {
        (4, c.to_uppercase().next().unwrap_or(c) as u32)
    }
}

/// An approximation of the collation pwsh 7 lists a folder by: the names'
/// characters by [weight], and where those are all alike lower case before
/// upper, the first difference deciding.
fn collate(a: &str, b: &str) -> Ordering {
    a.chars()
        .map(weight)
        .cmp(b.chars().map(weight))
        .then_with(|| {
            let case = |c: char| c.is_uppercase();
            a.chars().map(case).cmp(b.chars().map(case))
        })
        .then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::fs;

    const NOON: &str = "2026-10-20T03:00:00.000Z";

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
    }

    fn now() -> Instant {
        chrono::Utc.with_ymd_and_hms(2026, 10, 20, 3, 0, 0).unwrap()
    }

    /// A project folder `name` under a fresh root of the test `case`, holding
    /// the files `(file name, lines)`; the root.
    fn root(case: &str, name: &str, files: &[(&str, Vec<String>)]) -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/usagehist")
            .join(case);
        let _ = fs::remove_dir_all(&root);
        for (file, lines) in files {
            let p = root.join(name).join(file);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, lines.join("\n") + "\n").unwrap();
        }
        root
    }

    fn rec(at: &str, id: &str, model: &str, usage: &str) -> String {
        format!(
            "{{\"type\":\"assistant\",\"requestId\":\"req_{id}\",\"timestamp\":\"{at}\",\"cwd\":\"C:\\\\work\\\\projA\",\"message\":{{\"id\":\"msg_{id}\",\"model\":\"{model}\",\"usage\":{usage}}}}}"
        )
    }

    fn query(root: &Path) -> Query<'_> {
        Query {
            days: 7,
            by_project: false,
            all_projects: true,
            cwd: "C:\\work\\projA",
            root,
            now: now(),
        }
    }

    #[test]
    fn a_turn_carries_its_model_and_its_one_hour_cache_write() {
        let lines = vec![
            rec(
                NOON,
                "1",
                "claude-opus-5",
                "{\"input_tokens\":10,\"output_tokens\":1,\"cache_creation_input_tokens\":4,\"cache_read_input_tokens\":7,\"cache_creation\":{\"ephemeral_5m_input_tokens\":1,\"ephemeral_1h_input_tokens\":3}}",
            ),
            rec(NOON, "2", "claude-haiku-5", "{\"input_tokens\":2}"),
            rec(NOON, "3", "<synthetic>", "{\"input_tokens\":99}"),
        ];
        let root = root("model", "C--work-projA", &[("a.jsonl", lines)]);
        for fl in [Flavour::Desktop, Flavour::Core] {
            let t = turns_in(&query(&root), fl, zone()).unwrap();
            assert_eq!(t.len(), 2, "{fl:?}");
            assert_eq!(t[0].model, "claude-opus-5");
            assert_eq!(t[0].day, NaiveDate::from_ymd_opt(2026, 10, 20).unwrap());
            assert_eq!(t[0].project, "C--work-projA");
            assert_eq!(
                (
                    t[0].input,
                    t[0].output,
                    t[0].cache_write,
                    t[0].cache_write_1h,
                    t[0].cache_read
                ),
                (10, 1, 4, 3, 7)
            );
            assert_eq!(t[1].model, "claude-haiku-5");
            assert_eq!((t[1].input, t[1].cache_write_1h), (2, 0));
        }
    }

    #[test]
    fn a_line_read_off_its_text_has_no_one_hour_figure() {
        // keys that differ only by case: 5.1's parser throws, so the text is read
        let mut line = rec(
            NOON,
            "1",
            "claude-opus-5",
            "{\"input_tokens\":10,\"cache_creation_input_tokens\":4,\"cache_creation\":{\"ephemeral_1h_input_tokens\":3}}",
        );
        line = line.replacen(
            "\"type\":\"assistant\",",
            "\"type\":\"assistant\",\"zz\":{\"a\":1,\"A\":2},",
            1,
        );
        // a one-hour figure that is no number is left out, not an error
        let bad = rec(
            NOON,
            "2",
            "m",
            "{\"input_tokens\":1,\"cache_creation\":{\"ephemeral_1h_input_tokens\":\"lots\"}}",
        );
        let root = root("text", "C--work-projA", &[("a.jsonl", vec![line, bad])]);
        let t = turns_in(&query(&root), Flavour::Desktop, zone()).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(
            (t[0].input, t[0].cache_write, t[0].cache_write_1h),
            (10, 4, 0)
        );
        assert_eq!((t[1].input, t[1].cache_write_1h), (1, 0));
    }

    #[test]
    fn the_rows_are_the_turns_added_up_by_day() {
        let lines = vec![
            rec(NOON, "1", "m", "{\"input_tokens\":10,\"output_tokens\":1}"),
            rec(
                "2026-10-19T03:00:00.000Z",
                "2",
                "m",
                "{\"input_tokens\":20,\"cache_read_input_tokens\":5}",
            ),
            rec(NOON, "3", "m", "{\"output_tokens\":4}"),
        ];
        let root = root("rows", "C--work-projA", &[("a.jsonl", lines)]);
        let rows = usage_history_in(&query(&root), Flavour::Core, zone()).unwrap();
        let row = |key: &str, i, o, w, r, n| Row {
            key: key.into(),
            input: i,
            output: o,
            cache_write: w,
            cache_read: r,
            turns: n,
        };
        assert_eq!(
            rows,
            [
                row("2026-10-19", 20, 0, 0, 5, 1),
                row("2026-10-20", 10, 5, 0, 0, 2)
            ]
        );
    }

    #[test]
    fn turns_come_in_the_walk_order() {
        // a message in b.jsonl and in a/x.jsonl: b's files before a's folder
        let b = vec![rec(NOON, "1", "from-b", "{\"input_tokens\":1}")];
        let x = vec![rec(NOON, "1", "from-x", "{\"input_tokens\":2}")];
        let root = root(
            "order",
            "C--work-projA",
            &[("a/x.jsonl", x), ("b.jsonl", b)],
        );
        let t = turns_in(&query(&root), Flavour::Desktop, zone()).unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].model, "from-b");
    }

    /// A record with neither a message id nor a request id.
    fn bare(at: &str, input: i64) -> String {
        format!(
            "{{\"type\":\"assistant\",\"timestamp\":\"{at}\",\"message\":{{\"model\":\"m\",\"usage\":{{\"input_tokens\":{input}}}}}}}"
        )
    }

    /// What the per-file layer counts: [window_files], each through
    /// [file_turns], then [count].
    fn layered(q: &Query<'_>, fl: Flavour) -> (Vec<Turn>, i64) {
        let files = window_files(q, fl, zone()).unwrap();
        let read: Vec<FileTurns> = files
            .iter()
            .map(|k| file_turns(&k.path, q, fl, zone()).unwrap())
            .collect();
        count(&read.iter().collect::<Vec<_>>())
    }

    fn mixed(case: &str, with_bad: bool) -> PathBuf {
        let u = "{\"input_tokens\":10,\"output_tokens\":1}";
        let mut a = vec![
            rec(NOON, "1", "m", u),
            rec(NOON, "2", "m", "{\"input_tokens\":20}"),
            rec(NOON, "3", "<synthetic>", "{\"input_tokens\":99}"),
            rec("2026-10-13T03:00:00.000Z", "4", "m", u),
            rec("2026-09-01T03:00:00.000Z", "5", "m", u),
            bare(NOON, 7),
            bare(NOON, 7),
        ];
        if with_bad {
            a.push(rec(NOON, "6", "m", "{\"input_tokens\":\"lots\"}"));
        }
        // message 1 again in the next file, which is not counted twice
        let b = vec![
            rec(NOON, "1", "other", "{\"input_tokens\":500}"),
            rec(NOON, "8", "m", "{\"cache_read_input_tokens\":3}"),
        ];
        root(case, "C--work-projA", &[("a.jsonl", a), ("b.jsonl", b)])
    }

    #[test]
    fn the_per_file_layer_counts_what_turns_in_counts() {
        for fl in [Flavour::Desktop, Flavour::Core] {
            let clean = mixed("layer-clean", false);
            let want = turns_in(&query(&clean), fl, zone()).unwrap();
            // m1, m2, the bare one twice, m8
            assert_eq!(want.len(), 5, "{fl:?}");
            assert_eq!(layered(&query(&clean), fl), (want, 0), "{fl:?}");

            let bad = mixed("layer-bad", true);
            assert!(turns_in(&query(&bad), fl, zone()).is_err(), "{fl:?}");
            let (turns, skipped) = layered(&query(&bad), fl);
            assert_eq!(skipped, 1, "{fl:?}");
            assert_eq!(turns, turns_in(&query(&clean), fl, zone()).unwrap());
        }
    }

    #[test]
    fn a_record_with_no_ids_has_an_empty_key_and_is_never_deduped() {
        let a = vec![bare(NOON, 7), rec(NOON, "1", "m", "{\"input_tokens\":1}")];
        let b = vec![bare(NOON, 7)];
        let root = root("keys", "C--work-projA", &[("a.jsonl", a), ("b.jsonl", b)]);
        let q = query(&root);
        let files = window_files(&q, Flavour::Core, zone()).unwrap();
        let fa = file_turns(&files[0].path, &q, Flavour::Core, zone()).unwrap();
        let fb = file_turns(&files[1].path, &q, Flavour::Core, zone()).unwrap();
        assert_eq!(fa.turns[0].0, "");
        assert_eq!(fa.turns[1].0, "msg_1|req_1");
        assert_eq!(fb.turns[0].0, "");
        let (turns, skipped) = count(&[&fa, &fb]);
        assert_eq!((turns.len(), skipped), (3, 0));
        assert_eq!(turns.iter().filter(|t| t.input == 7).count(), 2);
    }

    #[test]
    fn a_cwd_with_no_leaf_does_not_drop_the_file_of_the_per_file_layer() {
        let ok = "{\"input_tokens\":1}";
        let bad_cwd = rec(NOON, "2", "m", ok).replacen("C:\\\\work\\\\projA", "/", 1);
        let lines = vec![rec(NOON, "1", "m", ok), bad_cwd];
        let root = root("leafless", "C--work-projA", &[("a.jsonl", lines)]);
        let q = Query {
            by_project: true,
            ..query(&root)
        };
        // the strict scan stops at the first cwd, which has a leaf
        assert_eq!(turns_in(&q, Flavour::Core, zone()).unwrap().len(), 2);
        let (turns, skipped) = layered(&q, Flavour::Core);
        assert_eq!((turns.len(), skipped), (2, 0));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_err_and_no_empty_file() {
        let root = root(
            "unreadable",
            "C--work-projA",
            &[("a.jsonl", vec![rec(NOON, "1", "m", "{}")])],
        );
        let q = query(&root);
        let gone = root.join("C--work-projA").join("gone.jsonl");
        assert!(file_turns(&gone, &q, Flavour::Core, zone()).is_err());
        let outside = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(file_turns(&outside, &q, Flavour::Core, zone()).is_err());
    }

    #[test]
    fn of_a_message_met_twice_the_first_stays_good_or_bad() {
        let good = |id: &str| rec(NOON, id, "m", "{\"input_tokens\":5}");
        let bad = |id: &str| rec(NOON, id, "m", "{\"input_tokens\":\"lots\"}");
        // bad then good: skipped, and the good copy is not counted
        let a = root(
            "dedupe-bad-first",
            "C--work-projA",
            &[("a.jsonl", vec![bad("1")]), ("b.jsonl", vec![good("1")])],
        );
        assert_eq!(layered(&query(&a), Flavour::Core), (vec![], 1));
        // good then bad: counted, and the bad copy is not skipped
        let b = root(
            "dedupe-good-first",
            "C--work-projA",
            &[("a.jsonl", vec![good("1")]), ("b.jsonl", vec![bad("1")])],
        );
        let (turns, skipped) = layered(&query(&b), Flavour::Core);
        assert_eq!((turns.len(), skipped), (1, 0));
        // one bad message twice in a file: skipped once
        let c = root(
            "dedupe-bad-twice",
            "C--work-projA",
            &[("a.jsonl", vec![bad("1"), bad("1")])],
        );
        assert_eq!(layered(&query(&c), Flavour::Core), (vec![], 1));
    }

    #[test]
    fn a_turn_has_its_instant_and_its_hour_in_the_zone() {
        // keys that differ only by case: 5.1's parser throws, so the text is read
        let text = rec(NOON, "2", "m", "{\"input_tokens\":1}").replacen(
            "\"type\":\"assistant\",",
            "\"type\":\"assistant\",\"zz\":{\"a\":1,\"A\":2},",
            1,
        );
        let lines = vec![rec(NOON, "1", "m", "{\"input_tokens\":1}"), text];
        let root = root("hour", "C--work-projA", &[("a.jsonl", lines)]);
        let ms = chrono::Utc
            .with_ymd_and_hms(2026, 10, 20, 3, 0, 0)
            .unwrap()
            .timestamp_millis();
        let utc = Zone::Fixed(FixedOffset::east_opt(0).unwrap());
        for (z, hour) in [(zone(), 12), (utc, 3)] {
            let t = turns_in(&query(&root), Flavour::Desktop, z).unwrap();
            assert_eq!(t.len(), 2);
            for t in t {
                assert_eq!((t.at_ms, t.hour), (ms, hour));
            }
        }
        // the Korea hour wraps the day: 20:00 UTC is 05:00 the next day
        let late = vec![rec("2026-10-19T20:00:00.000Z", "3", "m", "{}")];
        let root = self::root("hour-late", "C--work-projA", &[("a.jsonl", late)]);
        let t = turns_in(&query(&root), Flavour::Core, zone()).unwrap();
        assert_eq!(t[0].hour, 5);
        assert_eq!(t[0].day, NaiveDate::from_ymd_opt(2026, 10, 20).unwrap());
    }

    #[test]
    fn the_files_of_the_window_come_in_the_walk_order() {
        let one = || vec![rec(NOON, "1", "m", "{}")];
        let root = root(
            "files",
            "C--work-projA",
            &[
                ("z.jsonl", one()),
                ("_u.jsonl", one()),
                ("old.jsonl", one()),
                ("a/x.jsonl", one()),
            ],
        );
        // a file written before the window is no part of it
        let old = root.join("C--work-projA").join("old.jsonl");
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        for (fl, names) in [
            (Flavour::Desktop, ["z.jsonl", "_u.jsonl", "a/x.jsonl"]),
            (Flavour::Core, ["_u.jsonl", "z.jsonl", "a/x.jsonl"]),
        ] {
            let q = query(&root);
            let files = window_files(&q, fl, zone()).unwrap();
            let want: Vec<PathBuf> = names
                .iter()
                .map(|n| root.join("C--work-projA").join(n))
                .collect();
            let got: Vec<PathBuf> = files.iter().map(|k| k.path.clone()).collect();
            assert_eq!(got, want, "{fl:?}");
            let walked: Vec<PathBuf> = transcripts(&root.join("C--work-projA"), fl)
                .into_iter()
                .filter(|p| *p != old)
                .collect();
            assert_eq!(got, walked, "{fl:?}");
            let len = fs::metadata(&files[0].path).unwrap().len();
            assert_eq!(files[0].len, len);
            assert!(files[0].modified_ms > 0);
        }
    }

    #[test]
    fn the_two_collations_part_on_punctuation() {
        assert_eq!(cmp_names("_u", "z", Flavour::Desktop), Ordering::Greater);
        assert_eq!(collate("_u", "z"), Ordering::Less);
        assert_eq!(collate("a_2.jsonl", "a-1.jsonl"), Ordering::Less);
        assert_eq!(collate("a-1.jsonl", "a.jsonl"), Ordering::Less);
        assert_eq!(collate("10.jsonl", "9.jsonl"), Ordering::Less);
        assert_eq!(collate("b.jsonl", "B2.jsonl"), Ordering::Less);
        assert_eq!(collate("a", "A"), Ordering::Less);
    }

    #[test]
    fn counts_round_halves_up() {
        for (n, text) in [
            (999, "999"),
            (1000, "1.0k"),
            (12350, "12.4k"),
            (99949, "99.9k"),
            (99950, "100k"),
            (999499, "999k"),
            (999500, "1.0M"),
            (1250000, "1.3M"),
            (99949999, "99.9M"),
            (99950000, "100M"),
            (-1500, "-1500"),
            (i64::MAX, "9223372036855M"),
        ] {
            assert_eq!(format_count(n), text, "{n}");
        }
    }
}
