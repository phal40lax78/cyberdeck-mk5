//! data/queue.md as the board is written while the
//! watcher runs: [text] is the whole board, pinned by native/vectors/board.json.
//!
//! The watcher holds the lock, so the status line says `watcher running`,
//! and [blocks] reads the lanes from the state the
//! watcher saved; a watcher only listening for phone replies has
//! its lanes scanned instead ([crate::blockscan::lanes]). Wall-clock times
//! are read in a [Zone]. The launcher's [Culture] gives `updated`, an outage's `since` and the phone's
//! `until` their time separator, and the counts their grouping; every other
//! clock time on the board is invariant.

use crate::autoscan::scan::auto_title_max;
use crate::culture::Culture;
use crate::jobs::{is_continue, lane, state_in};
use crate::json::{self, ieq};
use crate::paths::{self, NEWLINE};
use crate::reserve::{self, Hold};
use crate::spare::{self, Kind, Spare};
use crate::state::WatchState;
use crate::time::{Flavour, Instant, Zone, date_of, date_of_in, parse_stamp_in};
use crate::whyheld::WhyHeld;
use chrono::{DateTime, Duration, Local, Offset, Utc};
use regex::Regex;
use serde_json::Value;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::LazyLock;

/// `" $script:ChatqDot "`: the dot between two parts of a line, spaced.
const DOT: &str = " \u{00B7} ";
/// `$script:ChatqEllipsis`
const ELLIPSIS: char = '\u{2026}';
/// `$script:ChatqContinueText`: what a continue job sends.
const CONTINUE_TEXT: &str = "Continue from where you left off.";

/// Is the board nothing but `_nothing queued_`? No job open (queued,
/// running, needs input, failed), none done or skipped in the last 2 days,
/// and no lane in the status line: [blocks] reads
/// the state this watcher just saved, so a lane limited until later or any
/// outage would be named there.
pub fn is_trivial(jobs: &[Value], w: &WatchState, now: Instant, fl: Flavour) -> bool {
    let two_days = now - Duration::days(2);
    let busy = jobs.iter().any(|j| {
        state_in(j, &["queued", "running", "needs-input", "failed"])
            || (state_in(j, &["done", "skipped"])
                && date_of(json::get(Some(j), "endedAt"), fl).is_some_and(|e| e > two_days))
    });
    !busy && w.outage.is_empty() && !w.blocked.iter().any(|(_, b)| b.until > now)
}

/// The text of that board, each line ending in `Environment.NewLine`. This
/// watcher holds the lock, so the status line says `watcher running`.
pub fn trivial_text(culture: &Culture, now: &DateTime<Local>) -> String {
    let lines = [
        "# chatq".to_string(),
        String::new(),
        format!(
            "chatq{DOT}0 queued{DOT}watcher running{DOT}updated {}",
            culture.hh_mm_ss(now)
        ),
        String::new(),
        "_nothing queued_".to_string(),
    ];
    lines.iter().map(|l| format!("{l}{NEWLINE}")).collect()
}

/// A lane in [blocks]' answer: a limit or an
/// overload outage.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// `Until`: when a limit lifts, or an outage's next look (if any)
    pub until: Option<Instant>,
    /// `Type`: a limit's as state.json has it, `overloaded` for an outage
    pub kind: Value,
    /// `Source`: a limit's as state.json has it; what an outage waits on,
    /// `status.claude.com` or (any other lane) `backoff`
    pub source: Value,
    /// `Status`: an outage's status page indicator; null for a limit
    pub status: Value,
    /// `Since`: when an outage began; None for a limit
    pub since: Option<Instant>,
}

/// The lanes of a watcher that runs and is not
/// listening, from state.json
/// (None for a file missing or unread): each lane limited until after `now`,
/// then every outage, whatever its next look. Lanes are the keys of a
/// hashtable there, so case-blind: a later lane that differs only in case
/// takes an earlier one's place and keeps its spelling.
pub fn blocks(
    state: Option<&Value>,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> Vec<(String, Block)> {
    let field = |v: &Value, name: &str| prop(v, name).cloned().unwrap_or(Value::Null);
    let date = |v: &Value, name: &str| date_of_in(prop(v, name), fl, zone);
    let mut out = Vec::new();
    if let Some(m) = json::get(state, "blocked").and_then(Value::as_object) {
        for (name, v) in m {
            if let Some(u) = date(v, "until").filter(|u| *u > now) {
                let b = Block {
                    until: Some(u),
                    kind: field(v, "type"),
                    source: field(v, "source"),
                    status: Value::Null,
                    since: None,
                };
                put(&mut out, name, b);
            }
        }
    }
    if let Some(m) = json::get(state, "outage").and_then(Value::as_object) {
        for (name, v) in m {
            // a Codex or Antigravity lane's outage waits on no page, only on
            // its backoff
            let claude = name
                .get(..6)
                .is_some_and(|p| p.eq_ignore_ascii_case("claude"));
            let source = if claude {
                "status.claude.com"
            } else {
                "backoff"
            };
            let b = Block {
                until: date(v, "next"),
                kind: "overloaded".into(),
                source: source.into(),
                status: field(v, "status"),
                since: date(v, "since"),
            };
            put(&mut out, name, b);
        }
    }
    out
}

/// What the board's "sends" says of each
/// queued job, keyed by its id, and `running` for a running one. A job with
/// waits of its own sends when the last of them ends - its lane's limit a
/// minute after it lifts, `notBefore`, a deferral, a retry - with an outage,
/// the deferral's reason or the retry saying why; of the jobs whose times
/// read alike, each after the one before it. A job free now waits behind
/// the run in progress and the free jobs queued before it. With `slots` N
/// the watcher runs N at once, one per chat ([behind]): the runs and the
/// free jobs fill N places, `next` for each that finds one free, `after #n`
/// for the job N places ahead of a later one - an estimate, as any run may
/// end first - or for the chat's own earlier job; of the jobs whose times
/// read alike, N say it. With N = 1 that is the chain above. The keys are a
/// hashtable's, case-blind, an id taken as the string it makes. `-SendAt`
/// is not ported: the board passes none. `reserve` is each lane's usage
/// reserve hold ([reserve::holds]): the time a job not sent now waits for,
/// and `keeps 20% of 5h` for its words when that is the last it waits for.
/// `spare` is each job's wait for spare quota ([spare::holds], by job id),
/// its own words ([spare_words]) when that is the last it waits for.
#[allow(clippy::too_many_arguments)]
pub fn eta(
    jobs: &[Value],
    blocks: &[(String, Block)],
    reserve: &[(String, Hold)],
    spare: &[(String, Spare)],
    slots: u32,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    culture: &Culture,
) -> Vec<(String, String)> {
    let mut eta = Vec::new();
    // the runs, then each free job after them: what holds the places; at 1
    // the first run alone, as it was
    let mut chain: Vec<&Value> = jobs
        .iter()
        .filter(|j| is(j, "running"))
        .take(if slots > 1 { usize::MAX } else { 1 })
        .collect();
    let mut tied: Vec<(String, Vec<&Value>)> = Vec::new();
    for j in jobs.iter().filter(|j| state_in(j, &["queued", "running"])) {
        let id = str_of(j, "id");
        if is(j, "running") {
            put(&mut eta, &id, "running".to_string());
            continue;
        }
        let lane = lane(j);
        let date = |name: &str| date_of_in(prop(j, name), fl, zone);
        let mut times = Vec::new();
        let mut why: Option<String> = None;
        match find(blocks, &lane) {
            Some(b) if json::eq_str(Some(&b.kind), "overloaded") => why = Some("overloaded".into()),
            Some(Block { until: Some(u), .. }) => times.push(*u + Duration::minutes(1)),
            _ => {}
        }
        if let Some(nb) = date("notBefore") {
            times.push(nb);
        }
        let du = date("deferUntil");
        let mut words = None;
        if let Some(d) = du.filter(|d| *d > now) {
            times.push(d);
            // auto-continue's hold for a chat open in a VS Code panel is no
            // busy chat, nor is a background command or a tab someone is
            // in, whose words (defer_why) stand in for the next look's time
            words = defer_why(j, now, fl, zone);
            if why.is_none() {
                why = Some(if json::eq_str(prop(j, "deferWhy"), "vscode") {
                    "open in VS Code".to_string()
                } else {
                    words.clone().unwrap_or_else(|| "chat busy".to_string())
                });
            }
        }
        if let Some(ra) = date("retryAt").filter(|r| *r > now) {
            times.push(ra);
            if why.is_none() {
                why = Some("retry".to_string());
            }
        }
        // the usage reserve holds every job but one sent now
        let rv = reserve::of_lane(reserve, &lane)
            .filter(|h| h.until > now && !json::truthy(prop(j, "sendNow")));
        if let Some(h) = rv {
            times.push(h.until);
        }
        // a job for spare quota waits for its own last minutes
        let sp = spare::of_job(spare, &id)
            .filter(|s| s.until > now && !json::truthy(prop(j, "sendNow")));
        if let Some(s) = sp {
            times.push(s.until);
        }
        let at = times.iter().copied().filter(|t| *t > now).max();
        // its words only when it is what the job waits for last
        if let Some(h) = rv.filter(|h| Some(h.until) == at && why.as_deref() != Some("overloaded"))
        {
            why = Some(h.why.clone());
        }
        let spare_said = sp
            .filter(|s| Some(s.until) == at && why.as_deref() != Some("overloaded"))
            .map(|s| spare_words(s, now, zone));
        let said = words
            .as_ref()
            .filter(|w| why.as_deref().is_some_and(|y| ieq(y, w)) && at == du);
        let text = if why.as_deref() == Some("overloaded") {
            format!("when {} is back", culture.provider_name(&lane, fl))
        } else if let Some(w) = spare_said {
            w
        } else if let Some(w) = said {
            w.clone()
        } else if let Some(at) = at {
            let mut s = clock_time(at, now, zone);
            let group = match tied.iter().position(|(k, _)| ieq(k, &s)) {
                Some(i) => &mut tied[i].1,
                None => {
                    tied.push((s.clone(), Vec::new()));
                    &mut tied.last_mut().expect("just pushed").1
                }
            };
            if let Some(b) = behind(group, slots, chat_key(j).as_deref()) {
                s = format!("after #{}", str_of(b, "seq"));
            }
            group.push(j);
            match &why {
                Some(w) => format!("{s} ({w})"),
                None => s,
            }
        } else if let Some(b) = behind(&chain, slots, chat_key(j).as_deref()) {
            format!("after #{}", str_of(b, "seq"))
        } else {
            "next".to_string()
        };
        if at.is_none() && why.is_none() {
            chain.push(j);
        }
        put(&mut eta, &id, text);
    }
    eta
}

/// What a job for spare quota
/// waits for, in the words the board's "sends" column and chatqlist show.
///
/// Deferred: DEFERRED.md "Spare quota for an Antigravity job"
fn spare_words(s: &Spare, now: Instant, zone: Zone) -> String {
    let at = clock_time(s.until, now, zone);
    match s.kind {
        Kind::Starts => format!("waits for spare quota, from {at}"),
        Kind::Full => format!("waits for spare quota - the 5h window is used up until {at}"),
        Kind::NoFigure => "waits for spare quota - no fresh usage figure".to_string(),
        Kind::NoWindow => "waits for spare quota - no 5h window is open".to_string(),
    }
}

/// The status line of a watcher that runs: how many
/// jobs are queued, the runs going, each lane of [blocks]' answer, and
/// `watcher running`. The lanes are sorted as PowerShell sorts strings,
/// ported as case-blind ordinal, which agrees with it on lane names.
/// Deferred: DEFERRED.md "PowerShell's culture compares, approximated"
pub fn status_line(
    jobs: &[Value],
    blocks: &[(String, Block)],
    now: Instant,
    fl: Flavour,
    zone: Zone,
    culture: &Culture,
    slots: u32,
) -> String {
    let queued = jobs.iter().filter(|j| is(j, "queued")).count();
    let mut parts = vec![format!("{queued} queued")];
    // the runs going, each by its seq: `running #9 #11` at N > 1; at 1 the
    // first alone, as it always said
    let running: Vec<String> = jobs
        .iter()
        .filter(|j| is(j, "running"))
        .take(if slots > 1 { usize::MAX } else { 1 })
        .map(|r| format!("#{}", str_of(r, "seq")))
        .collect();
    if !running.is_empty() {
        parts.push(format!("running {}", running.join(" ")));
    }
    let mut lanes: Vec<&(String, Block)> = blocks.iter().collect();
    lanes.sort_by_cached_key(|(k, _)| k.to_lowercase());
    for (lane, b) in lanes {
        let name = culture.lane_name(lane, fl);
        if json::eq_str(Some(&b.kind), "overloaded") {
            let since = b
                .since
                .map(|s| format!(" since {}", culture.hh_mm(&zone.wall(s))))
                .unwrap_or_default();
            let st = if json::truthy(Some(&b.status)) {
                let status = json::to_ps_string(Some(&b.status)).replace('_', " ");
                format!(", status.claude.com: {status}")
            } else {
                String::new()
            };
            parts.push(format!("{name} overloaded{since}{st} - retrying"));
            continue;
        }
        let Some(until) = b.until else { continue };
        if json::eq_str(Some(&b.kind), "login needed") {
            // what the CLI said; a watcher from before it was kept says 'probe'
            let src = Some(&b.source);
            let said = if json::truthy(src) && !json::eq_str(src, "probe") {
                json::to_ps_string(src)
            } else {
                "login refused".to_string()
            };
            parts.push(format!(
                "{name} {said} - log in or check the subscription, chatq looks again every 15 min"
            ));
            continue;
        }
        let kind = json::to_ps_string(Some(&b.kind));
        parts.push(format!(
            "{name} limited until {} ({kind})",
            clock_time(until, now, zone)
        ));
    }
    parts.push("watcher running".to_string());
    format!("chatq{DOT}{}", parts.join(DOT))
}

/// The phone's status report once its jobs and lanes are
/// read: the [status_line], a line for each job open, `usage` (the footer's
/// windows of every provider) where there is one, cut to the 700 UTF-16 units
/// a notification takes, never between the halves of an emoji.
#[allow(clippy::too_many_arguments)]
pub fn phone_status(
    jobs: &[Value],
    blocks: &[(String, Block)],
    reserve: &[(String, Hold)],
    spare: &[(String, Spare)],
    slots: u32,
    usage: Option<&str>,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    culture: &Culture,
) -> String {
    let eta = eta(jobs, blocks, reserve, spare, slots, now, fl, zone, culture);
    let mut lines = vec![status_line(jobs, blocks, now, fl, zone, culture, slots)];
    let open = ["queued", "running", "needs-input", "failed"];
    for j in jobs.iter().filter(|j| state_in(j, &open)) {
        let title = auto_title_max(&str_of(j, "title"), 30);
        let mut s = if is(j, "queued") {
            let id = str_of(j, "id");
            find(&eta, &id).cloned().unwrap_or_default()
        } else if is(j, "needs-input") {
            "needs you".to_string()
        } else {
            str_of(j, "state")
        };
        if is(j, "running") {
            s += &permit_wait_text(j, now, fl, zone, culture);
        }
        lines.push(format!("#{} {title}{DOT}{s}", str_of(j, "seq")));
    }
    lines.extend(usage.filter(|u| !u.is_empty()).map(String::from));
    let text = lines.join("\n");
    let u: Vec<u16> = text.encode_utf16().collect();
    if u.len() <= 700 {
        return text;
    }
    let mut n = 699;
    if (0xD800..0xDC00).contains(&u[n - 1]) {
        n -= 1;
    }
    format!("{}{ELLIPSIS}", String::from_utf16_lossy(&u[..n]))
}

/// ` · asks the phone: Bash,
/// until 10:17` for a job whose run waits on the phone until a time not yet
/// past, else empty. The time shown is `ToLocalTime()`'s, which takes pwsh
/// 7's stamp with no zone, read as wall-clock time, for UTC.
pub fn permit_wait_text(
    job: &Value,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    culture: &Culture,
) -> String {
    let w = prop(job, "permitWaiting").filter(|w| json::truthy(Some(*w)));
    let until = json::get(w, "until").and_then(Value::as_str).unwrap_or("");
    match (
        parse_stamp_in(until, fl, zone),
        parse_stamp_in(until, fl, Zone::Fixed(Utc.fix())),
    ) {
        (Some(u), Some(shown)) if u >= now => format!(
            "{DOT}asks the phone: {}, until {}",
            json::to_ps_string(json::get(w, "tool")),
            culture.hh_mm(&zone.wall(shown))
        ),
        _ => String::new(),
    }
}

/// The job's prompt file as it is now,
/// through [remove_prompt_header]; None for a file not there, or a path
/// that is no file (`Test-Path -PathType Leaf`). The path is
/// `Join-Path <queue> <promptFile>`, so a job that names no file names the
/// queue folder: None, an empty prompt, not the board's end. A UTF-8 BOM goes as
/// ReadAllText drops it; the UTF-16 and UTF-32 BOMs it also reads are not
/// ported (chatq writes UTF-8), and bytes that are not UTF-8 become U+FFFD
/// as Rust replaces them, which no vector holds against .NET's.
pub fn read_prompt(queue_dir: &str, job: &Value) -> io::Result<Option<String>> {
    let path = paths::join(queue_dir, &str_of(job, "promptFile"));
    let path = Path::new(&path);
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(path)?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    Ok(Some(remove_prompt_header(&String::from_utf8_lossy(bytes))))
}

/// BOMs off the front, the
/// `<!-- chatq: ... -->` comment that opens a prompt file taken out, the
/// rest trimmed.
pub fn remove_prompt_header(text: &str) -> String {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)\A\s*<!--\s*chatq:.*?-->").expect("the header pattern is valid")
    });
    let t = text.trim_start_matches('\u{FEFF}');
    HEADER.replace(t, "").trim().to_string()
}

/// What the board is told of a prompt.
/// (Its `Lines` is not ported: the board does not show it.)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptStats {
    /// the first line that is not blank, trimmed
    pub first: String,
    /// the length in UTF-16 code units, as .NET counts it
    pub chars: usize,
}

/// The prompt's stats: lines split at `\r?\n`, so a
/// lone CR stays within a line.
pub fn prompt_stats(text: &str) -> PromptStats {
    PromptStats {
        first: text
            .split('\n')
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("")
            .to_string(),
        chars: text.encode_utf16().count(),
    }
}

/// A code fence one backtick longer than
/// the longest run of them in the text, and three at least.
pub fn fence(text: &str) -> String {
    let (mut max, mut run) = (2, 0);
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        max = max.max(run);
    }
    "`".repeat(max + 1)
}

/// `[System.Net.WebUtility]::HtmlEncode`, as the board
/// encodes a prompt's summary: `<>"'&` as entities and U+00A0-U+00FF as
/// numbers; a character past U+FFFF as a number too under pwsh 7's .NET,
/// while .NET Framework (5.1) leaves it as it is.
pub fn html_encode(s: &str, fl: Flavour) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '&' => out.push_str("&amp;"),
            c if ('\u{A0}'..='\u{FF}').contains(&c) || (fl == Flavour::Core && c > '\u{FFFF}') => {
                let _ = write!(out, "&#{};", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out
}

/// The board's text: the status line and when it
/// was made, then a row for each job open (queued, running, needs input,
/// failed) and each done or skipped whose `endedAt` is later than two days
/// before `now`, the open ones first, each in the order of `jobs` (the
/// queue order [get_jobs](crate::jobs::get_jobs) gives), and each one's
/// prompt folded away; with none, `_nothing queued_`. Every line ends in
/// [NEWLINE], and a prompt's own lines end as its file has them. None where
/// PowerShell throws and its catch writes no board: a prompt file that does
/// not read ([read_prompt]).
/// Deferred: DEFERRED.md "Dates past the shapes the vectors pin"
#[allow(clippy::too_many_arguments)]
pub fn text(
    queue_dir: &str,
    jobs: &[Value],
    blocks: &[(String, Block)],
    reserve: &[(String, Hold)],
    spare: &[(String, Spare)],
    slots: u32,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    culture: &Culture,
) -> Option<String> {
    let eta = eta(jobs, blocks, reserve, spare, slots, now, fl, zone, culture);
    let two_days = now - Duration::days(2);
    let open = jobs
        .iter()
        .filter(|j| state_in(j, &["queued", "running", "needs-input", "failed"]));
    let recent = jobs.iter().filter(|j| {
        state_in(j, &["done", "skipped"])
            && date_of_in(prop(j, "endedAt"), fl, zone).is_some_and(|e| e > two_days)
    });
    let shown: Vec<&Value> = open.chain(recent).collect();
    // each job's text in the table and in its section: a continue is named
    // in one and sends the continue text in the other
    let mut texts = Vec::with_capacity(shown.len());
    for j in &shown {
        texts.push(if is_continue(prop(j, "kind")) {
            let auto = json::truthy(prop(j, "auto"));
            let named = if auto { "continue (auto)" } else { "continue" };
            (named.to_string(), CONTINUE_TEXT.to_string())
        } else {
            let p = read_prompt(queue_dir, j).ok()?.unwrap_or_default();
            (p.clone(), p)
        });
    }
    let mut out = String::new();
    let mut line = |s: &str| {
        out.push_str(s);
        out.push_str(NEWLINE);
    };
    line("# chatq");
    line("");
    let status = status_line(jobs, blocks, now, fl, zone, culture, slots);
    line(&format!(
        "{status}{DOT}updated {}",
        culture.hh_mm_ss(&zone.wall(now))
    ));
    line("");
    if shown.is_empty() {
        line("_nothing queued_");
        return Some(out);
    }
    line("| # | chat | state | sends | prompt |");
    line("|---|------|-------|-------|--------|");
    for (j, (t, _)) in shown.iter().zip(&texts) {
        let ps = prompt_stats(t);
        let sends = if is(j, "running") {
            let w = permit_wait_text(j, now, fl, zone, culture);
            w.strip_prefix(DOT).unwrap_or(&w).to_string()
        } else if is(j, "queued") {
            find(&eta, &str_of(j, "id")).cloned().unwrap_or_default()
        } else {
            String::new()
        };
        line(&format!(
            "| {} | {} | {} | {} | {} ({} chars) |",
            str_of(j, "seq"),
            cell(&str_of(j, "title")),
            str_of(j, "state"),
            cell(&sends),
            cell(&cut(&ps.first, 60)),
            culture.n0(ps.chars as u64)
        ));
    }
    line("");
    for (j, (_, t)) in shown.iter().zip(&texts) {
        let ps = prompt_stats(t);
        let mode = prop(j, "mode")
            .filter(|m| json::truthy(Some(*m)))
            .or_else(|| prop(j, "modeAtQueue"));
        line(&format!(
            "## #{}{DOT}{}",
            str_of(j, "seq"),
            cell(&str_of(j, "title"))
        ));
        line("");
        line(&format!(
            "{}{DOT}{}{DOT}`{}`{DOT}{}{DOT}picked by {}",
            str_of(j, "provider"),
            json::to_ps_string(mode),
            str_of(j, "cwd"),
            str_of(j, "state"),
            str_of(j, "rule")
        ));
        line("");
        let result = prop(j, "result");
        let (reason, excerpt) = (json::get(result, "reason"), json::get(result, "excerpt"));
        if json::truthy(result) && (json::truthy(reason) || json::truthy(excerpt)) {
            if json::truthy(reason) {
                let kind = json::to_ps_string(json::get(result, "kind"));
                line(&format!(
                    "> **{kind}** {}",
                    cell(&json::to_ps_string(reason))
                ));
            }
            if json::truthy(excerpt) {
                line(&format!("> {}", cell(&json::to_ps_string(excerpt))));
            }
            line("");
            line(&format!("[run log](logs/{}.jsonl)", str_of(j, "id")));
            line("");
        }
        let f = fence(t);
        line(&format!(
            "<details><summary>{}{DOT}{} chars</summary>",
            html_encode(&cut(&ps.first, 80), fl),
            culture.n0(ps.chars as u64)
        ));
        line("");
        line(&format!("{f}text"));
        line(t);
        line(&f);
        line("");
        line("</details>");
        line("");
    }
    Some(out)
}

/// `$j.<name>`: a field of a job or of a record in it, case-blind.
fn prop<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    json::get(Some(v), name)
}

/// `"$($j.<name>)"`: a field as a string puts it.
fn str_of(v: &Value, name: &str) -> String {
    json::to_ps_string(prop(v, name))
}

/// `$j.state -eq <state>`
fn is(j: &Value, state: &str) -> bool {
    json::eq_str(prop(j, "state"), state)
}

/// `$table[$key] = $value` on a PowerShell hashtable, whose string keys are
/// case-blind: a key already there keeps its spelling and takes the value.
fn put<T>(table: &mut Vec<(String, T)>, key: &str, value: T) {
    match table.iter_mut().find(|(k, _)| ieq(k, key)) {
        Some(slot) => slot.1 = value,
        None => table.push((key.to_string(), value)),
    }
}

/// `$table[$key]`, case-blind.
fn find<'a, T>(table: &'a [(String, T)], key: &str) -> Option<&'a T> {
    table.iter().find(|(k, _)| ieq(k, key)).map(|(_, v)| v)
}

/// N where nothing limits it: chatqd's default, and the most `parallel` can
/// say. It is a number, not a word, so that state.json's `slots` and all that
/// counts with it stay as they were; no queue gets near it. Words that name N
/// say there is no limit in its place.
pub const NO_CAP: u32 = 999;

/// state.json's `slots`, the N the watcher
/// runs with, whole and 1 to [NO_CAP]; 1 where the file has none, a watcher from
/// before the set wrote it or the PowerShell one did (it runs one job).
pub fn slots(state: Option<&Value>) -> u32 {
    json::get(state, "slots")
        .and_then(Value::as_u64)
        .map_or(1, |n| n.clamp(1, u64::from(NO_CAP)) as u32)
}

/// How `queued` jobs of `chats`
/// different chats go when the watcher runs `slots` at once, one per chat:
/// `one at a time` where one can go at a time (N = 1's words), `k at once`
/// where all of them can, `k at a time` where more are queued than k, k being
/// the smaller of `slots` and `chats`.
pub fn go_words(slots: u32, queued: usize, chats: usize) -> String {
    let k = (slots.max(1) as usize).min(chats.max(1));
    if k == 1 {
        "one at a time".to_string()
    } else if queued > k {
        format!("{k} at a time")
    } else {
        format!("{k} at once")
    }
}

/// A job's chat: its lane and `sessionId`, case-blind, since a session id is
/// addressed inside a home; none for a job with no session (a Codex new
/// chat), which shares no chat. Jobs of one chat never run side
/// by side.
pub fn chat_key(j: &Value) -> Option<String> {
    let sid = str_of(j, "sessionId");
    (!sid.is_empty()).then(|| format!("{}\n{sid}", lane(j)).to_lowercase())
}

/// How many chats `jobs` are of: one per `sessionId` (in a lane), and one
/// for each job with none.
pub fn chats_of(jobs: &[&Value]) -> usize {
    let mut keys: Vec<String> = Vec::new();
    let mut none = 0;
    for j in jobs {
        match chat_key(j) {
            Some(k) if !keys.contains(&k) => keys.push(k),
            Some(_) => {}
            None => none += 1,
        }
    }
    keys.len() + none
}

/// The job one in `chain` waits behind when it comes next (the ETA with N
/// slots): the one `slots` places ahead of it - a
/// slot it takes once that one ends, if runs end in the order they began -
/// or its chat's latest, whichever is later in `chain`. None while a slot is
/// free and its chat has none ahead. With `slots` 1 that is the last in
/// `chain`: today's chain of `after #n`.
pub fn behind<'a>(chain: &[&'a Value], slots: u32, chat: Option<&str>) -> Option<&'a Value> {
    let slot = chain.len().checked_sub(slots.max(1) as usize);
    let same = chat.and_then(|c| {
        chain
            .iter()
            .rposition(|j| chat_key(j).as_deref() == Some(c))
    });
    slot.max(same).map(|i| chain[i])
}

/// What a deferred job waits for,
/// where the time of its next look says too little - a background command
/// its chat started (since when), or you leaving the chat's tab; None for
/// busy and auto-continue's hold ([WhyHeld::shown]).
pub(crate) fn defer_why(j: &Value, now: Instant, fl: Flavour, zone: Zone) -> Option<String> {
    WhyHeld::of_defer(j, now, fl, zone).shown()
}

/// `13:00` on the day of
/// `now`, `Tue 13:00` on any other, invariant.
pub fn clock_time(at: Instant, now: Instant, zone: Zone) -> String {
    let (a, n) = (zone.wall(at), zone.wall(now));
    let fmt = if a.date() == n.date() {
        "%H:%M"
    } else {
        "%a %H:%M"
    };
    a.format(fmt).to_string()
}

/// `14:05` on the day of
/// `now`, `Fri 14:05` less than six days before it (or any time after it),
/// `Oct 5` before that, invariant.
pub(crate) fn overlay_when(at: Instant, now: Instant, zone: Zone) -> String {
    let (a, n) = (zone.wall(at), zone.wall(now));
    let fmt = if a.date() == n.date() {
        "%H:%M"
    } else if n - a < Duration::days(6) {
        "%a %H:%M"
    } else {
        "%b %-d"
    };
    a.format(fmt).to_string()
}

/// The board's `$e`, `[string]$s` for a table cell or a heading: each `|`
/// an entity, not `\|` (text that already holds `\|` would end up `\\|` and
/// split the cell), and each run of CRs and LFs one space.
fn cell(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut broken = false;
    for c in s.chars() {
        match c {
            '\r' | '\n' if broken => {}
            '\r' | '\n' => {
                out.push(' ');
                broken = true;
            }
            '|' => {
                out.push_str("&#124;");
                broken = false;
            }
            c => {
                out.push(c);
                broken = false;
            }
        }
    }
    out
}

/// `$s.Substring(0, n) + '…'` for a first line longer than `n` UTF-16 code
/// units. A cut through a surrogate pair leaves half of it, which the UTF-8
/// the board is saved in writes as U+FFFD.
fn cut(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    if units.len() <= n {
        return s.to_string();
    }
    let mut t = String::from_utf16_lossy(&units[..n]);
    t.push(ELLIPSIS);
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Blocked;
    use chrono::TimeZone;
    use serde_json::json;

    #[test]
    fn what_counts_as_more() {
        let now = Utc::now();
        let fl = Flavour::Desktop;
        let w = WatchState::default();
        assert!(is_trivial(&[], &w, now, fl));
        let old = crate::time::stamp_utc(now - Duration::days(3));
        let new = crate::time::stamp_utc(now - Duration::hours(1));
        assert!(is_trivial(
            &[json!({"id": "a", "state": "done", "endedAt": old})],
            &w,
            now,
            fl
        ));
        assert!(!is_trivial(
            &[json!({"id": "a", "state": "done", "endedAt": new})],
            &w,
            now,
            fl
        ));
        assert!(!is_trivial(
            &[json!({"id": "a", "state": "needs-input"})],
            &w,
            now,
            fl
        ));
        assert!(is_trivial(
            &[json!({"id": "a", "state": "cancelled"})],
            &w,
            now,
            fl
        ));
        let mut w = WatchState::default();
        let b = Blocked {
            until: now + Duration::hours(1),
            kind: json!("session"),
            source: json!("probe"),
            at: None,
        };
        w.blocked.push(("claude".into(), b));
        assert!(!is_trivial(&[], &w, now, fl));
    }

    #[test]
    fn each_spare_wait_has_its_words() {
        let zone = Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap());
        let now = chrono::Utc
            .with_ymd_and_hms(2026, 12, 10, 12, 0, 0)
            .unwrap();
        let until = chrono::Utc
            .with_ymd_and_hms(2026, 12, 10, 14, 0, 0)
            .unwrap();
        let words = |kind| spare_words(&Spare { until, kind }, now, zone);
        assert_eq!(words(Kind::Starts), "waits for spare quota, from 14:00");
        assert_eq!(
            words(Kind::Full),
            "waits for spare quota - the 5h window is used up until 14:00"
        );
        assert_eq!(
            words(Kind::NoWindow),
            "waits for spare quota - no 5h window is open"
        );
        assert_eq!(
            words(Kind::NoFigure),
            "waits for spare quota - no fresh usage figure"
        );
    }

    #[test]
    fn a_refused_login_says_what_the_cli_said() {
        let now = Utc::now();
        let block = Block {
            until: Some(now + Duration::minutes(15)),
            kind: json!("login needed"),
            source: json!("login refused: OAuth token has expired. (401)"),
            status: Value::Null,
            since: None,
        };
        let line = status_line(
            &[],
            &[("claude".to_string(), block)],
            now,
            Flavour::Desktop,
            Zone::Local,
            &Culture::invariant(),
            1,
        );
        assert!(
            line.contains(
                "Claude login refused: OAuth token has expired. (401) - log in or check the subscription"
            ),
            "{line}"
        );
    }

    /// The words of the ETA and the status line with N slots
    /// (N jobs run side by side); at 1 they are the old chain.
    #[test]
    fn eta_with_slots_holds_a_place_and_a_chat() {
        let now = Utc::now();
        let job = |id: &str, state: &str, sid: &str, extra: Value| {
            let mut j = json!({"id": id, "seq": id, "state": state, "provider": "claude", "sessionId": sid});
            if let (Some(m), Some(e)) = (j.as_object_mut(), extra.as_object()) {
                m.extend(e.clone());
            }
            j
        };
        let eta = |jobs: &[Value], slots: u32| {
            eta(
                jobs,
                &[],
                &[],
                &[],
                slots,
                now,
                Flavour::Desktop,
                Zone::Local,
                &Culture::invariant(),
            )
        };
        let words = |e: &[(String, String)]| {
            e.iter()
                .map(|(_, w)| w.as_str())
                .collect::<Vec<_>>()
                .join("|")
        };
        let none = json!({});
        let jobs = [
            job("1", "running", "a", none.clone()),
            job("2", "running", "b", none.clone()),
            job("3", "queued", "c", none.clone()),
            job("4", "queued", "d", none.clone()),
            job("5", "queued", "e", none.clone()),
            job("6", "queued", "a", none.clone()),
        ];
        // a free place says next, the rest the job a place ahead of them,
        // and a chat's own later job waits for its chat's last
        assert_eq!(
            words(&eta(&jobs, 3)),
            "running|running|next|after #1|after #2|after #3"
        );
        // one slot: the old chain, run after run
        assert_eq!(
            words(&eta(&jobs[1..], 1)),
            "running|after #2|after #3|after #4|after #5"
        );
        // a chat already running holds its next job behind it, a place free or not
        let same = [
            job("1", "running", "a", none.clone()),
            job("2", "queued", "A", none.clone()),
        ];
        assert_eq!(words(&eta(&same, 3)), "running|after #1");
        // no session, no chat: two such jobs go side by side
        let bare = [
            job("1", "running", "", none.clone()),
            job("2", "queued", "", none.clone()),
        ];
        assert_eq!(words(&eta(&bare, 2)), "running|next");
        // jobs due at one time: the first N say it, the rest follow the one a place before
        let at = json!({"notBefore": crate::time::stamp_utc(now + Duration::hours(2))});
        let due = [
            job("1", "queued", "a", at.clone()),
            job("2", "queued", "b", at.clone()),
            job("3", "queued", "c", at.clone()),
            job("4", "queued", "d", at.clone()),
            job("5", "queued", "a", at.clone()),
        ];
        let got = eta(&due, 3);
        let w: Vec<&str> = got.iter().map(|(_, w)| w.as_str()).collect();
        assert!(w[..3].iter().all(|s| !s.starts_with("after")), "{w:?}");
        assert_eq!(&w[3..], ["after #1", "after #2"], "{w:?}");
        // one slot: the first says the time, each after it follows
        let w1 = words(&eta(&due, 1));
        assert!(w1.contains("|after #1|after #2|after #3|after #4"), "{w1}");
    }

    #[test]
    fn go_words_say_how_many_go() {
        assert_eq!(go_words(1, 5, 5), "one at a time");
        assert_eq!(go_words(3, 2, 2), "2 at once");
        assert_eq!(go_words(3, 5, 5), "3 at a time");
        assert_eq!(go_words(3, 4, 1), "one at a time");
        assert_eq!(go_words(8, 3, 3), "3 at once");
        assert_eq!(slots(None), 1);
        assert_eq!(slots(Some(&json!({"slots": 12}))), 12);
        assert_eq!(slots(Some(&json!({"slots": 5000}))), NO_CAP);
        assert_eq!(slots(Some(&json!({"slots": 0}))), 1);
        assert_eq!(slots(Some(&json!({"slots": "3"}))), 1);
        assert_eq!(slots(Some(&json!({"slots": 3}))), 3);
    }

    #[test]
    fn empty_board_text() {
        let t = Local.with_ymd_and_hms(2026, 10, 15, 21, 4, 9).unwrap();
        let text = trivial_text(&Culture::invariant(), &t);
        let want = [
            "# chatq",
            "",
            "chatq \u{b7} 0 queued \u{b7} watcher running \u{b7} updated 21:04:09",
            "",
            "_nothing queued_",
        ]
        .map(|l| format!("{l}{NEWLINE}"))
        .concat();
        assert_eq!(text, want);
    }
}
