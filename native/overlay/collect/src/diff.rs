//! Comparing PowerShell's overlay.json with the shadow's: no PS function,
//! the shadow's own check. A meaning diff, not a text one:
//!
//! - numbers by value (`1` is `1.0`), object keys in any order;
//! - rows, `recent` and `recentMore` matched by their `key`, their order
//!   compared on its own (`rows#order`);
//! - the fields outside the core masked (gaps.md section 3, [MASKS]), the
//!   notes only the core makes kept, an error note's text cut to its
//!   category; the cut-off rows - a limit's ([crate::cutoff]) and a
//!   restart's ([crate::restarts]) - are the pass's own looks, compared like
//!   any row, but held [LOOK_HOLD] passes, the two looks being a minute
//!   apart each;
//! - nothing below ConvertTo-Json's `-Depth 6`, which PowerShell writes as
//!   a type name ([MAX_DEPTH]);
//! - the fields that race the clock with a tolerance: `since` and `at`
//!   within [SLACK_MS], `stateText` with its digits taken out;
//! - fields compared their own way ([SAME]): `header.error` by its
//!   category;
//! - memory and the leaks, which each side reads off Windows at its own
//!   moment, with the slack [memory_and_leaks] gives, the leaks by name;
//!   and the leaks not at all while the shadow's samples are young
//!   ([WarmUp]);
//! - and a difference reported only once it has held two passes, or the
//!   longer its path is given in [HOLDS] ([Tracker]).

use crate::types::Row;
use chatq_core::json::{eq_str, ieq};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant as Mono};

/// One field that differs.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldDiff {
    /// `rows[s:abc].stateText`
    pub path: String,
    pub ps: Option<Value>,
    pub rust: Option<Value>,
    /// how many passes in a row it must differ to be reported ([HOLDS])
    pub hold: u32,
}

/// The paths outside the core, a `*` for any key or item; a mask covers
/// what is under it too.
pub const MASKS: &[&str] = &[
    // the snapshot's own
    "pid",
    "at",
    "commands",
    "events",
    "ui.spin",
    "ui.console",
    "ui.consoleWin",
    "ui.closing",
    // live usage
    "header.usageWhy",
    "header.liveHold",
    // the Rust host's own: what holds a Mac's Keychain asks
    "header.keychainHeld",
    // the panel's clicks on unread
    "counts.unread",
    "rows[*].unread",
    // the Rust host's own: PowerShell marks no chat you stopped
    "rows[*].stoppedByHand",
    // ... and lists nothing a chat has out
    "rows[*].daemons",
    // ... nor a chat's context, branch and mode in words
    "rows[*].ctx",
    "rows[*].branch",
    // ... nor says a chat at work went quiet: it reads no open calls
    "rows[*].quiet",
    "rows[*].modeSaid",
    // ... has no sys
    "header.sys",
    // ... and no snoozed chats
    "header.snoozed",
];

/// What the Rust host's check also masks: its auto-continue states are
/// PowerShell's own, as its look runs there ([crate::cycle::PsInputs::native_look]
/// is off), so the two sides' phases differ; and the reset ask's deadline,
/// as each host keeps its own timer; and the Rust host's service badge
/// ([crate::service]) and its token sums ([crate::tokens]): the PowerShell
/// host has neither.
pub const CHECK_MASKS: &[&str] = &[
    "counts.auto",
    "rows[*].auto",
    "header.ask.deadline",
    "header.service",
    "header.tokens",
];

/// Whether `path` is under the auto states of `raw` chats (or the count):
/// a declined that a marker not yet finished gives, which PowerShell's scan
/// settles a moment later ([crate::autostate::AutoCtx::declined_raw]).
pub fn under_auto_raw(path: &str, raw: &crate::types::CiSet) -> bool {
    if raw.is_empty() {
        return false;
    }
    if path == "counts.auto" || path.starts_with("counts.auto.") {
        return true;
    }
    // a cut-off chat's row is keyed c:{id}; s: when a live session row is
    // made for it. The prefix ends at `]` + `.auto`, then `.` or the end.
    raw.keys().any(|id| {
        ["c", "s"].iter().any(|k| {
            let p = format!("rows[{k}:{id}].auto");
            path.get(..p.len())
                .is_some_and(|h| h.eq_ignore_ascii_case(&p))
                && matches!(path.as_bytes().get(p.len()), None | Some(b'.'))
        })
    })
}

/// A difference is reported once it has held this many passes in a row...
pub const HOLD: u32 = 2;
/// ...or this many, for what the cut-off look decides: each side looks a
/// minute apart (30 passes) at its own phase, and PowerShell's snapshot is
/// saved a pass or two after its read.
pub const LOOK_HOLD: u32 = 32;
/// ...or this many, under these paths (the first that matches): usage is
/// read again only on its own cadence, memory and leaks on PowerShell's
/// (10 s, and a leak is a trend over minutes), so the two sides see a
/// change passes apart. Memory's top programs are picked once a minute from
/// a listing up to a minute old, each side at its own phase: two minutes.
/// Usage's files are looked at every 30 s by each side at its own phase,
/// up to 15 passes apart, and PowerShell's snapshot is saved a pass or two
/// after its read: 20 passes, 40 s. (A new rollout is listed every 5
/// minutes, which no hold covers: FUTURE_WORK.md.) The watcher's word is
/// asked every 10 s by each side at its own phase ([crate::watch]): 10
/// passes, 20 s.
pub const HOLDS: &[(&str, u32)] = &[
    ("header.usage", 20),
    ("header.usageText", 20),
    ("header.memory.top", 64),
    ("header.memory", 8),
    ("header.memoryPct", 8),
    ("header.leaks", 40),
    ("header.watcher", 10),
];

/// Two values the same, as a field of [SAME] compares them.
type Same = fn(&Value, &Value) -> bool;

/// The fields compared their own way, under these paths.
const SAME: &[(&str, Same)] = &[("header.error", same_category)];

/// ConvertTo-Json `-Depth 6`: a path this long or longer is not compared.
pub const MAX_DEPTH: usize = 7;
/// How far apart two `since` or `at` may be.
pub const SLACK_MS: f64 = 5000.0;
/// How far apart two reads of one usage file's figure may be: one 30 s look
/// and the slack ([usage_reads]).
pub const RE_READ_MS: f64 = 30_000.0 + SLACK_MS;
/// How far apart memory's `percent` may be, and a leak's `minutes`...
pub const SLACK_WHOLE: f64 = 1.0;
/// ...and memory's `freeGB`, a leak's `grewGB` and `nowGB`.
pub const SLACK_GB: f64 = 0.3;
/// How long the leaks are not compared from the shadow's first snapshot,
/// and from each one of another `pid`: a leak is held against a sample 10
/// minutes back, which a side has only once it has looked that long.
pub const LEAK_WARM_UP: Duration = Duration::from_secs(11 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Seg {
    Key(String),
    Item(String),
}

fn render(path: &[Seg]) -> String {
    let mut s = String::new();
    for p in path {
        match p {
            Seg::Key(k) => {
                if !s.is_empty() {
                    s.push('.');
                }
                s.push_str(k);
            }
            Seg::Item(i) => {
                s.push('[');
                s.push_str(i);
                s.push(']');
            }
        }
    }
    s
}

fn parse_mask(m: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    for part in m.split('.') {
        let (name, items) = match part.find('[') {
            Some(i) => (&part[..i], &part[i..]),
            None => (part, ""),
        };
        if !name.is_empty() {
            out.push(Seg::Key(name.to_string()));
        }
        for it in items.split('[').filter(|s| !s.is_empty()) {
            out.push(Seg::Item(it.trim_end_matches(']').to_string()));
        }
    }
    out
}

/// Whether `path` is `m` or under it.
fn under(path: &[Seg], m: &[Seg]) -> bool {
    m.len() <= path.len()
        && m.iter().zip(path).all(|(a, b)| match (a, b) {
            (Seg::Key(x), Seg::Key(y)) => x == "*" || x == y,
            (Seg::Item(x), Seg::Item(y)) => x == "*" || x == y,
            _ => false,
        })
}

/// The masks, holds and own compares, parsed once a diff.
struct Rules {
    masks: Vec<Vec<Seg>>,
    holds: Vec<(Vec<Seg>, u32)>,
    same: Vec<(Vec<Seg>, Same)>,
}

impl Rules {
    fn new(mask: &[&str]) -> Rules {
        Rules {
            masks: mask.iter().map(|m| parse_mask(m)).collect(),
            holds: HOLDS.iter().map(|(m, n)| (parse_mask(m), *n)).collect(),
            same: SAME.iter().map(|(m, f)| (parse_mask(m), *f)).collect(),
        }
    }

    fn masked(&self, path: &[Seg]) -> bool {
        self.masks.iter().any(|m| under(path, m))
    }

    fn hold(&self, path: &[Seg]) -> u32 {
        self.holds
            .iter()
            .find(|(m, _)| under(path, m))
            .map_or(HOLD, |(_, n)| *n)
    }
}

/// The fields of `ps` and `rust` that differ, the `mask` paths left out
/// (on top of the normalising the module doc lists).
pub fn diff(ps: &Value, rust: &Value, mask: &[&str]) -> Vec<FieldDiff> {
    let (a, b) = normalise(ps, rust);
    let rules = Rules::new(mask);
    let mut out = Vec::new();
    walk(&mut Vec::new(), Some(&a), Some(&b), &rules, &mut out);
    // what a cut-off row on either side moves: its own fields, the order,
    // and the counts - held as long as the two looks can be apart
    let looks = look_keys(ps, rust);
    if !looks.is_empty() {
        for d in &mut out {
            let mine = d.path.starts_with("counts.")
                || d.path.starts_with("rows#order")
                || looks.iter().any(|k| {
                    d.path
                        .strip_prefix(&format!("rows[{k}]"))
                        .is_some_and(|r| r.is_empty() || r.starts_with(['.', '[']))
                });
            if mine {
                d.hold = d.hold.max(LOOK_HOLD);
            }
        }
    }
    // an answer to the ask is seen by PowerShell at once and by the shadow
    // at its next look, up to 30 passes on: the ask and its note are held
    // as long
    let asking = |v: &Value| {
        v.get("header")
            .and_then(|h| h.get("ask"))
            .is_some_and(|a| !a.is_null())
    };
    if asking(ps) || asking(rust) {
        for d in &mut out {
            let under_ask = ["header.ask", "header.notes"].iter().any(|p| {
                d.path
                    .strip_prefix(p)
                    .is_some_and(|r| r.is_empty() || r.starts_with(['.', '[']))
            });
            if under_ask {
                d.hold = d.hold.max(LOOK_HOLD);
            }
        }
    }
    out
}

fn walk(
    path: &mut Vec<Seg>,
    a: Option<&Value>,
    b: Option<&Value>,
    rules: &Rules,
    out: &mut Vec<FieldDiff>,
) {
    if path.len() >= MAX_DEPTH || rules.masked(path) {
        return;
    }
    match (a, b) {
        (Some(Value::Object(x)), Some(Value::Object(y))) => {
            let mut keys: Vec<&String> = x.keys().collect();
            keys.extend(y.keys().filter(|k| !x.contains_key(*k)));
            // a list [normalise] made an object by key: its items stay items
            let by_key = match path.as_slice() {
                [Seg::Key(l)] => KEYED.contains(&l.as_str()),
                [Seg::Key(h), Seg::Key(l)] => h == "header" && l == "leaks",
                _ => false,
            };
            for k in keys {
                path.push(if by_key {
                    Seg::Item(k.clone())
                } else {
                    Seg::Key(k.clone())
                });
                walk(path, x.get(k), y.get(k), rules, out);
                path.pop();
            }
        }
        (Some(Value::Array(x)), Some(Value::Array(y))) => {
            for i in 0..x.len().max(y.len()) {
                path.push(Seg::Item(i.to_string()));
                walk(path, x.get(i), y.get(i), rules, out);
                path.pop();
            }
        }
        _ => {
            if !same(path, a, b, rules) {
                out.push(FieldDiff {
                    path: render(path),
                    ps: a.cloned(),
                    rust: b.cloned(),
                    hold: rules.hold(path),
                });
            }
        }
    }
}

fn last_key(path: &[Seg]) -> &str {
    match path.last() {
        Some(Seg::Key(k)) => k,
        _ => "",
    }
}

/// Text with every run of digits one `#`: `busy 3m` is `busy 4m`.
fn no_digits(s: &str) -> String {
    let mut out = String::new();
    let mut digit = false;
    for c in s.chars() {
        if c.is_ascii_digit() {
            if !digit {
                out.push('#');
            }
            digit = true;
        } else {
            out.push(c);
            digit = false;
        }
    }
    out
}

/// An error's category: its text up to the first `": "` (`queue` of
/// `queue: <message>`), the message being .NET's or Rust's own words.
fn category(s: &str) -> &str {
    s.split_once(": ").map_or(s, |(c, _)| c)
}

fn same_category(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::String(x), Value::String(y)) => category(x) == category(y),
        _ => a == b,
    }
}

fn same(path: &[Seg], a: Option<&Value>, b: Option<&Value>, rules: &Rules) -> bool {
    if let (Some(x), Some(y)) = (a, b)
        && let Some((_, f)) = rules.same.iter().find(|(m, _)| under(path, m))
    {
        return f(x, y);
    }
    match (a, b) {
        (Some(Value::Number(x)), Some(Value::Number(y))) => {
            let (x, y) = (x.as_f64(), y.as_f64());
            match last_key(path) {
                "since" | "at" | "seenAt" => {
                    matches!((x, y), (Some(x), Some(y)) if (x - y).abs() <= SLACK_MS)
                }
                "memoryPct" => {
                    matches!((x, y), (Some(x), Some(y)) if (x - y).abs() <= SLACK_WHOLE)
                }
                _ => x == y,
            }
        }
        (Some(Value::String(x)), Some(Value::String(y))) if last_key(path) == "stateText" => {
            no_digits(x) == no_digits(y)
        }
        (a, b) => a == b,
    }
}

// ---------------------------------------------------------------- normalise

/// The lists matched by their items' `key`.
const KEYED: [&str; 3] = ["rows", "recent", "recentMore"];

fn is_cut(r: &Value) -> bool {
    eq_str(r.get("status"), "cutoff") || eq_str(r.get("kind"), "cutoff")
}

fn key_of(r: &Value) -> Option<String> {
    r.get("key").and_then(Value::as_str).map(str::to_string)
}

fn rows_of(v: &Value) -> &[Value] {
    v.get("rows")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// The keys of the rows a cut-off (a limit's, a restart's) touches on either
/// side: its own, and every other row of that chat.
fn look_keys(ps: &Value, rust: &Value) -> Vec<String> {
    let all = || rows_of(ps).iter().chain(rows_of(rust));
    let sids: Vec<&str> = all()
        .filter(|r| is_cut(r))
        .filter_map(|r| r.get("sessionId").and_then(Value::as_str))
        .collect();
    all()
        .filter(|r| {
            is_cut(r)
                || r.get("sessionId")
                    .and_then(Value::as_str)
                    .is_some_and(|s| sids.iter().any(|c| ieq(c, s)))
        })
        .filter_map(key_of)
        .collect()
}

/// A list of rows as an object by key, less `drop` and the VS Code tasks',
/// which PowerShell has no rows for; and its order.
fn keyed(list: Option<&Value>, drop: &[String]) -> (Value, Value) {
    let mut by = Map::new();
    let mut order = Vec::new();
    for (i, r) in list
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        let k = key_of(r).unwrap_or_else(|| format!("#{i}"));
        if drop.iter().any(|d| d == &k) || eq_str(r.get("kind"), crate::tasks::KIND) {
            continue;
        }
        order.push(Value::from(k.clone()));
        by.insert(k, r.clone());
    }
    (Value::Object(by), Value::Array(order))
}

/// A note only the core makes: not memory or a leak or the service badge's
/// (the reset ask's note is the pass's own), not the kind-less usage note (a
/// `usage:` error's note, error-toned, is the error's).
fn core_note(n: &Value) -> bool {
    let kind = n.get("kind");
    if ["memory", "leak", "service"]
        .iter()
        .any(|k| eq_str(kind, k))
    {
        return false;
    }
    if kind.is_none()
        && !eq_str(n.get("tone"), "error")
        && n.get("text")
            .and_then(Value::as_str)
            .is_some_and(|t| t.starts_with("usage: "))
    {
        return false;
    }
    true
}

/// The error's note, `<error> - data/logs/overlay.log`, as its category.
fn error_note(n: &mut Value) {
    if eq_str(n.get("tone"), "error")
        && let Some(Value::String(t)) = n.get_mut("text")
    {
        *t = category(t).to_string();
    }
}

/// Both snapshots as the diff compares them.
fn normalise(ps: &Value, rust: &Value) -> (Value, Value) {
    let fix = |v: &Value| -> Value {
        let Some(o) = v.as_object() else {
            return v.clone();
        };
        let mut o = o.clone();
        for list in KEYED {
            let (by, order) = keyed(o.get(list), &[]);
            o.insert(list.into(), by);
            o.insert(format!("{list}#order"), order);
        }
        if let Some(Value::Object(h)) = o.get_mut("header")
            && let Some(Value::Array(n)) = h.get_mut("notes")
        {
            n.retain(core_note);
            n.iter_mut().for_each(error_note);
        }
        Value::Object(o)
    };
    let (mut a, mut b) = (fix(ps), fix(rust));
    let warn = a
        .get("config")
        .and_then(|c| c.get("memoryWarn"))
        .and_then(Value::as_f64);
    if let (Some(Value::Object(pa)), Some(Value::Object(rb))) =
        (a.get_mut("header"), b.get_mut("header"))
    {
        memory_and_leaks(pa, rb, warn);
        usage_reads(pa, rb);
    }
    (a, b)
}

/// `r`'s `key` made `p`'s where both are numbers within `by` of each other.
fn within_slack(p: &Value, r: &mut Value, key: &str, by: f64) {
    if let (Some(x), Some(y)) = (
        p.get(key).and_then(Value::as_f64),
        r.get(key).and_then(Value::as_f64),
    ) && (x - y).abs() <= by + 1e-9
    {
        r[key] = p[key].clone();
    }
}

/// Memory's top programs as their names, sorted: `"Code 9.8 GB"` is `Code`.
fn top_names(m: &mut Value) {
    if let Some(Value::Array(t)) = m.get_mut("top") {
        let mut n: Vec<String> = t
            .iter()
            .map(|s| {
                let s = s.as_str().unwrap_or_default();
                let s = s.strip_suffix(" GB").unwrap_or(s);
                s.rsplit_once(' ').map_or(s, |(n, _)| n).to_string()
            })
            .collect();
        n.sort();
        *t = n.into_iter().map(Value::from).collect();
    }
}

/// A header's leaks as an object by name (`#<i>` for one with none).
fn leaks_by_name(list: &Value) -> Value {
    let mut by = Map::new();
    for (i, l) in list
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        let k = l
            .get("name")
            .and_then(Value::as_str)
            .map_or_else(|| format!("#{i}"), str::to_string);
        by.insert(k, l.clone());
    }
    Value::Object(by)
}

/// The headers' `memory` and `leaks` as the diff compares them. Each side
/// reads Windows at its own moment, so a figure within its slack
/// ([SLACK_WHOLE], [SLACK_GB]) is PowerShell's on both; memory's top
/// programs are their names as a set, and the leaks are keyed by name, as
/// equal bytes and equal growth come out in a hashtable's order. A leak's
/// `pid` must be the same; its figures may differ by a minute of its growth
/// more, as each side looks once a minute at its own phase. Memory low on
/// one side alone, under `warn` (the snapshot's `memoryWarn`), is no
/// difference: that side went low on a read the other missed, and stays low
/// till 3 under, as PowerShell's does.
/// A file's usage figure as each side read it at its own 30 s look: while
/// the file is written to (a Codex turn's rollout takes a record every few
/// seconds), the two show records up to one look apart. An entry from a
/// file whose `at` differs from PowerShell's by no more than [RE_READ_MS]
/// is PowerShell's on both, and `usageText` with it; one of the same `at`
/// is compared whole.
fn usage_reads(ps: &Map<String, Value>, rust: &mut Map<String, Value>) {
    let at = |e: &Value| e.get("at").and_then(Value::as_f64);
    let file = |e: &Value| {
        !e.get("source")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case("live"))
    };
    let mut took = false;
    if let (Some(Value::Array(p)), Some(Value::Array(r))) = (ps.get("usage"), rust.get_mut("usage"))
    {
        for (pe, re) in p.iter().zip(r.iter_mut()) {
            if pe.get("provider") == re.get("provider")
                && file(pe)
                && file(re)
                && let (Some(x), Some(y)) = (at(pe), at(re))
                && x != y
                && (x - y).abs() <= RE_READ_MS
            {
                *re = pe.clone();
                took = true;
            } else if pe.get("provider") == re.get("provider")
                && at(pe) == at(re)
                && let Some(sp @ Value::Number(_)) = pe.get("spentAt")
                && re.get("spentAt").is_some_and(Value::is_number)
            {
                // each side stamps `spentAt` against the figures it saw,
                // which differ with each one's phase: a figure of the same
                // `at` held with a stamp on both is PowerShell's stamp
                re["spentAt"] = sp.clone();
            }
        }
    }
    if took && let Some(t) = ps.get("usageText") {
        rust.insert("usageText".into(), t.clone());
    }
}

fn memory_and_leaks(ps: &mut Map<String, Value>, rust: &mut Map<String, Value>, warn: Option<f64>) {
    let none = |m: Option<&Value>| m.is_none_or(Value::is_null);
    let held = |m: Option<&Value>| {
        m.and_then(|m| m.get("percent"))
            .and_then(Value::as_f64)
            .zip(warn)
            .is_some_and(|(p, w)| p < w)
    };
    if (none(ps.get("memory")) && held(rust.get("memory")))
        || (none(rust.get("memory")) && held(ps.get("memory")))
    {
        for h in [&mut *ps, &mut *rust] {
            if let Some(m) = h.get_mut("memory") {
                *m = Value::Null;
            }
        }
    }
    if let (Some(p @ Value::Object(_)), Some(r @ Value::Object(_))) =
        (ps.get_mut("memory"), rust.get_mut("memory"))
    {
        top_names(p);
        top_names(r);
        within_slack(p, r, "percent", SLACK_WHOLE);
        within_slack(p, r, "freeGB", SLACK_GB);
    }
    for h in [&mut *ps, &mut *rust] {
        if let Some(l) = h.get_mut("leaks") {
            *l = leaks_by_name(l);
        }
    }
    if let (Some(Value::Object(p)), Some(Value::Object(r))) =
        (ps.get("leaks"), rust.get_mut("leaks"))
    {
        for (name, pl) in p {
            if let Some(rl) = r.get_mut(name) {
                let num = |k| pl.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                let by = SLACK_GB + num("grewGB") / num("minutes").max(1.0);
                within_slack(pl, rl, "grewGB", by);
                within_slack(pl, rl, "nowGB", by);
                within_slack(pl, rl, "minutes", SLACK_WHOLE);
            }
        }
    }
}

/// Whether the leaks are still too young to compare ([LEAK_WARM_UP]): from
/// the first snapshot, and from each one of another `pid`, as PowerShell's
/// samples went with its restart. Timed on the monotonic clock, so a clock
/// set back or on neither stretches nor cuts it.
#[derive(Clone, Debug, Default)]
pub struct WarmUp {
    pid: Option<i64>,
    since: Option<Mono>,
}

impl WarmUp {
    /// One snapshot, of `pid`, at `now`: true while the leaks are left out.
    pub fn step(&mut self, pid: Option<i64>, now: Mono) -> bool {
        if self.since.is_none() || pid != self.pid {
            self.since = Some(now);
            self.pid = pid;
        }
        self.since
            .is_some_and(|s| now.saturating_duration_since(s) < LEAK_WARM_UP)
    }
}

// ---------------------------------------------------------------- cut-offs

/// How many passes a cut-off row's difference must hold ([cut_rows]): the
/// shadow's peek look is a minute old at most, and PowerShell's own look
/// as much again, so the two can be a change two minutes apart.
pub const CUT_HOLD: u32 = 64;

/// The cut-off rows PowerShell shows against those the shadow made from its
/// own peek look ([crate::ostep]), matched by key: a row on one side only
/// is `cut[<key>]`; of a row on both, `since` and `resetsAt` within
/// [SLACK_MS], `stop` in any case and `title` as is, each `cut[<key>].<field>`.
pub fn cut_rows(ps: &Value, peek: &[Row]) -> Vec<FieldDiff> {
    let mut by: BTreeMap<String, (Option<Value>, Option<Value>)> = BTreeMap::new();
    for r in ps
        .get("rows")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .filter(|r| is_cut(r))
    {
        if let Some(k) = key_of(r) {
            by.entry(k).or_default().0 = Some(r.clone());
        }
    }
    for r in peek {
        let r = Value::Object(r.clone());
        if let Some(k) = key_of(&r) {
            by.entry(k).or_default().1 = Some(r);
        }
    }
    let mut out = Vec::new();
    let mut push = |path: String, ps: Option<Value>, rust: Option<Value>| {
        out.push(FieldDiff {
            path,
            ps,
            rust,
            hold: CUT_HOLD,
        })
    };
    for (k, sides) in by {
        let (p, r) = match sides {
            (Some(p), Some(r)) => (p, r),
            (p, r) => {
                push(format!("cut[{k}]"), p, r);
                continue;
            }
        };
        for f in ["since", "resetsAt", "stop", "title"] {
            let (a, b) = (
                p.get(f).filter(|v| !v.is_null()),
                r.get(f).filter(|v| !v.is_null()),
            );
            let same = match f {
                "since" | "resetsAt" => {
                    match (a.and_then(Value::as_f64), b.and_then(Value::as_f64)) {
                        (Some(x), Some(y)) => (x - y).abs() <= SLACK_MS,
                        _ => a == b,
                    }
                }
                "stop" => match (a.and_then(Value::as_str), b.and_then(Value::as_str)) {
                    (Some(x), Some(y)) => ieq(x, y),
                    _ => a == b,
                },
                _ => a == b,
            };
            if !same {
                push(format!("cut[{k}].{f}"), a.cloned(), b.cloned());
            }
        }
    }
    out
}

/// [cut_rows] for a check day: `rust`'s own snapshot's cut-off rows in the
/// place of the peek look's, against the checker's (`ps`).
pub(crate) fn cut_rows_of(ps: &Value, rust: &Value) -> Vec<FieldDiff> {
    let own: Vec<Row> = rust
        .get("rows")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .filter(|r| is_cut(r))
        .filter_map(|r| r.as_object().cloned())
        .collect();
    cut_rows(ps, &own)
}

// ---------------------------------------------------------------- persistence

/// The differences seen pass after pass: one is reported once it has held
/// its [FieldDiff::hold] passes in a row, and said gone once it is.
#[derive(Clone, Debug, Default)]
pub struct Tracker {
    /// by path: how many passes in a row it has differed, and its hold
    runs: HashMap<String, (u32, u32)>,
}

/// What a pass of the [Tracker] says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    /// differences that have just held their passes
    pub new: Vec<FieldDiff>,
    /// paths reported before that agree again
    pub gone: Vec<String>,
    /// every difference held its passes or more, this pass's values
    pub held: Vec<FieldDiff>,
}

impl Tracker {
    pub fn step(&mut self, diffs: Vec<FieldDiff>) -> Step {
        let mut s = Step::default();
        let mut runs = HashMap::new();
        for d in diffs {
            let n = self.runs.get(&d.path).map_or(0, |r| r.0) + 1;
            runs.insert(d.path.clone(), (n, d.hold));
            if n == d.hold {
                s.new.push(d.clone());
            }
            if n >= d.hold {
                s.held.push(d);
            }
        }
        for (p, (n, hold)) in &self.runs {
            if n >= hold && !runs.contains_key(p) {
                s.gone.push(p.clone());
            }
        }
        s.gone.sort();
        self.runs = runs;
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn paths(d: &[FieldDiff]) -> Vec<&str> {
        d.iter().map(|d| d.path.as_str()).collect()
    }

    /// Only the Rust host makes a row of a VS Code task, wherever it stands.
    #[test]
    fn a_vscode_task_is_no_difference() {
        let a = json!({ "rows": [{ "key": "s:1" }, { "key": "s:2" }] });
        let b = json!({ "rows": [{ "key": "s:1" }, { "key": "t:7:1", "kind": "task" }, { "key": "s:2" }] });
        assert!(diff(&a, &b, &[]).is_empty());
    }

    #[test]
    fn the_auto_states_are_compared_by_the_shadow_and_masked_by_the_check() {
        assert!(!MASKS.iter().any(|m| m.contains("auto")));
        let a = json!({ "counts": { "auto": 0 }, "rows": [{ "key": "c:1", "auto": { "state": "ready" } }] });
        let b = json!({ "counts": { "auto": 1 }, "rows": [{ "key": "c:1", "auto": { "state": "far" } }] });
        assert_eq!(
            paths(&diff(&a, &b, MASKS)),
            ["counts.auto", "rows[c:1].auto.state"]
        );
        let mut both = MASKS.to_vec();
        both.extend_from_slice(CHECK_MASKS);
        assert!(diff(&a, &b, &both).is_empty());
    }

    #[test]
    fn the_hosts_sys_field_is_not_compared() {
        let sys = |pct: u32| json!({ "header": { "sys": { "memPct": pct, "diskDrive": "D:" } } });
        assert_eq!(paths(&diff(&sys(63), &sys(90), &[])), ["header.sys.memPct"]);
        assert!(diff(&sys(63), &sys(90), MASKS).is_empty());
        let none = json!({ "header": {} });
        assert!(diff(&none, &sys(63), MASKS).is_empty());
    }

    #[test]
    fn under_auto_raw_takes_both_row_keys_the_count_and_a_boundary() {
        let mut raw = crate::types::CiSet::new();
        assert!(!under_auto_raw("counts.auto", &raw));
        raw.insert("ab".to_string(), ());
        assert!(under_auto_raw("counts.auto", &raw));
        assert!(under_auto_raw("counts.auto.armed", &raw));
        assert!(!under_auto_raw("counts.autos", &raw));
        // a cut-off chat's row is c:, a live session's s:
        assert!(under_auto_raw("rows[c:ab].auto.state", &raw));
        assert!(under_auto_raw("ROWS[S:AB].auto", &raw));
        assert!(under_auto_raw("rows[s:ab].auto.words", &raw));
        // another chat, a longer id, another field, a path cut inside a char
        assert!(!under_auto_raw("rows[c:abc].auto.state", &raw));
        assert!(!under_auto_raw("rows[c:ab].autoX", &raw));
        assert!(!under_auto_raw("rows[c:ab].title", &raw));
        assert!(!under_auto_raw("rows[c:\u{e9}\u{e9}].x", &raw));
    }

    #[test]
    fn numbers_by_value_and_keys_in_any_order() {
        let a = json!({ "x": 1, "y": { "p": 2.0, "q": "a" } });
        let b = json!({ "y": { "q": "a", "p": 2 }, "x": 1.0 });
        assert!(diff(&a, &b, &[]).is_empty());
        let c = json!({ "x": 2, "y": { "q": "b", "r": null } });
        assert_eq!(paths(&diff(&a, &c, &[])), ["x", "y.p", "y.q", "y.r"]);
    }

    #[test]
    fn masks_cover_what_is_under_them_and_take_wildcards() {
        let a = json!({ "header": { "usageWhy": [1], "next": "a" }, "rows": [{ "key": "s:1", "unread": true, "title": "t" }] });
        let b = json!({ "header": { "usageWhy": [], "next": "a" }, "rows": [{ "key": "s:1", "unread": false, "title": "u" }] });
        assert_eq!(paths(&diff(&a, &b, MASKS)), ["rows[s:1].title"]);
    }

    #[test]
    fn rows_match_by_key_and_their_order_is_its_own_field() {
        let a = json!({ "rows": [{ "key": "s:a", "n": 1 }, { "key": "s:b", "n": 2 }] });
        let b = json!({ "rows": [{ "key": "s:b", "n": 2 }, { "key": "s:a", "n": 1 }] });
        assert_eq!(
            paths(&diff(&a, &b, &[])),
            ["rows#order[0]", "rows#order[1]"]
        );
        let c = json!({ "rows": [{ "key": "s:a", "n": 1 }] });
        assert_eq!(paths(&diff(&a, &c, &[])), ["rows[s:b]", "rows#order[1]"]);
    }

    #[test]
    fn restart_rows_are_compared_and_held_like_a_limits() {
        let cut = |stop: &str, chat: &str| json!({ "key": "s:a", "sessionId": "a", "status": "cutoff", "stop": stop, "chat": chat });
        let ps = json!({
            "counts": { "idle": 0, "cutOff": 1, "queued": 2 },
            "rows": [cut("crash", "cutoff"), { "key": "s:b", "sessionId": "b", "status": "idle" }],
        });
        assert!(diff(&ps, &ps, MASKS).is_empty());
        // the shadow found no restart: the row, the counts and the order differ
        let rust = json!({
            "counts": { "idle": 2, "cutOff": 0, "queued": 2 },
            "rows": [
                { "key": "s:b", "sessionId": "b", "status": "idle" },
                { "key": "s:a", "sessionId": "a", "status": "idle", "chat": "idle" },
            ],
        });
        let d = diff(&ps, &rust, MASKS);
        assert!(paths(&d).contains(&"rows[s:a].status"));
        assert!(paths(&d).contains(&"counts.idle"));
        assert!(d.iter().all(|d| d.hold == LOOK_HOLD));
        // a cause the shadow read otherwise
        let other = json!({
            "counts": { "idle": 0, "cutOff": 1, "queued": 2 },
            "rows": [cut("oom", "cutoff"), { "key": "s:b", "sessionId": "b", "status": "idle" }],
        });
        let d = diff(&ps, &other, MASKS);
        assert_eq!(paths(&d), ["rows[s:a].stop"]);
        assert_eq!(d[0].hold, LOOK_HOLD);
    }

    #[test]
    fn a_limits_cut_off_rows_are_compared_and_held_for_the_two_looks() {
        let cut = |since: i64, resets: i64| {
            json!({ "key": "c:a", "sessionId": "a", "status": "cutoff", "stop": "limit",
                "since": since, "resetsAt": resets, "title": "T" })
        };
        let ps = json!({
            "counts": { "idle": 0, "cutOff": 1, "queued": 2 },
            "rows": [cut(1000, 9000), { "key": "s:b", "sessionId": "b", "status": "idle" }],
        });
        let rust = json!({
            "counts": { "idle": 0, "cutOff": 0, "queued": 2 },
            "rows": [{ "key": "s:b", "sessionId": "b", "status": "idle" }],
        });
        let d = diff(&ps, &rust, MASKS);
        assert_eq!(
            paths(&d),
            [
                "counts.cutOff",
                "rows[c:a]",
                "rows#order[0]",
                "rows#order[1]"
            ]
        );
        assert!(d.iter().all(|d| d.hold == LOOK_HOLD));
        // a row on both sides: its reset is compared, no longer masked
        let same = json!({ "counts": { "cutOff": 1 }, "rows": [cut(1000, 9000)] });
        let moved = json!({ "counts": { "cutOff": 1 }, "rows": [cut(1002, 9500)] });
        assert!(diff(&same, &same, MASKS).is_empty());
        let d = diff(&same, &moved, MASKS);
        assert_eq!(paths(&d), ["rows[c:a].resetsAt"]);
        assert_eq!(d[0].hold, LOOK_HOLD);
        // what has nothing to do with a cut-off keeps the short hold
        let queued = json!({ "counts": { "queued": 3 }, "rows": [{ "key": "s:b", "title": "x" }] });
        let queued2 =
            json!({ "counts": { "queued": 3 }, "rows": [{ "key": "s:b", "title": "y" }] });
        assert_eq!(diff(&queued, &queued2, MASKS)[0].hold, HOLD);
    }

    #[test]
    fn the_ask_is_compared_and_held_for_a_look() {
        let ask = |n: i64, key: &str| {
            json!({ "header": { "ask": { "count": n, "keys": [key] }, "notes": [
                { "text": "limit over at 10:00 - 1 can continue", "tone": "warn", "kind": "ask" },
            ] }, "rows": [] })
        };
        let none = json!({ "header": { "ask": null, "notes": [] }, "rows": [] });
        assert!(diff(&ask(1, "a_u"), &ask(1, "a_u"), MASKS).is_empty());
        // the ask on one side only: it and its note, held for the two looks
        let d = diff(&ask(1, "a_u"), &none, MASKS);
        assert_eq!(paths(&d), ["header.ask", "header.notes[0]"]);
        assert!(d.iter().all(|d| d.hold == LOOK_HOLD));
        let d = diff(&ask(1, "a_u"), &ask(2, "b_u"), MASKS);
        assert_eq!(paths(&d), ["header.ask.count", "header.ask.keys[0]"]);
        assert!(d.iter().all(|d| d.hold == LOOK_HOLD));
        // with no ask on either side a note keeps the short hold
        let a = json!({ "header": { "ask": null, "notes": [{ "text": "a", "tone": "dim" }] } });
        let b = json!({ "header": { "ask": null, "notes": [{ "text": "b", "tone": "dim" }] } });
        assert_eq!(diff(&a, &b, MASKS)[0].hold, HOLD);
    }

    #[test]
    fn the_ask_note_is_a_core_note() {
        assert!(core_note(
            &json!({ "text": "t", "tone": "warn", "kind": "ask" })
        ));
        assert!(!core_note(
            &json!({ "text": "t", "tone": "warn", "kind": "memory" })
        ));
        assert!(!core_note(
            &json!({ "text": "t", "tone": "warn", "kind": "leak" })
        ));
        assert!(!core_note(
            &json!({ "text": "t", "tone": "error", "kind": "service" })
        ));
    }

    #[test]
    fn the_service_badge_and_its_note_are_not_reported() {
        let rust = json!({ "header": {
            "service": { "on": true, "checkedAt": 5, "why": null, "providers": [{ "provider": "Claude" }] },
            "notes": [
                { "text": "next queued prompt: x", "tone": "dim" },
                { "kind": "service", "tone": "error", "text": "Claude Code: major outage" },
            ] } });
        let ps =
            json!({ "header": { "notes": [{ "text": "next queued prompt: x", "tone": "dim" }] } });
        // the shadow's masks leave the note out as a note only the core makes
        assert_eq!(paths(&diff(&ps, &rust, MASKS)), ["header.service"]);
        // the check also masks the field
        let mut both = MASKS.to_vec();
        both.extend_from_slice(CHECK_MASKS);
        assert!(diff(&ps, &rust, &both).is_empty());
    }

    #[test]
    fn the_asks_deadline_is_masked_for_the_check_only() {
        let a = json!({ "header": { "ask": { "keys": ["a_u"], "deadline": 5 } } });
        let b = json!({ "header": { "ask": { "keys": ["a_u"], "deadline": 9 } } });
        assert_eq!(paths(&diff(&a, &b, MASKS)), ["header.ask.deadline"]);
        let mut both = MASKS.to_vec();
        both.extend_from_slice(CHECK_MASKS);
        assert!(diff(&a, &b, &both).is_empty());
        // only the deadline: the rest of the ask is still compared
        let c = json!({ "header": { "ask": { "keys": ["b_u"], "deadline": 9 } } });
        assert_eq!(paths(&diff(&a, &c, &both)), ["header.ask.keys[0]"]);
    }

    #[test]
    fn notes_outside_the_core_are_left_out() {
        let ps = json!({ "header": { "notes": [
            { "text": "usage: signed out", "tone": "dim" },
            { "text": "memory low", "tone": "warn", "kind": "memory" },
            { "text": "next queued prompt: x", "tone": "dim" },
        ] } });
        let rust = json!({ "header": { "notes": [
            { "text": "next queued prompt: x", "tone": "dim" },
        ] } });
        assert!(diff(&ps, &rust, MASKS).is_empty());
    }

    #[test]
    fn the_error_and_its_note_are_compared_by_category() {
        let h = |e: &str| {
            json!({ "header": { "error": e, "notes": [
                { "text": format!("{e} - data/logs/overlay.log"), "tone": "error" },
            ] } })
        };
        let ps = h("queue: The process cannot access the file");
        assert!(diff(&ps, &h("queue: Access is denied. (os error 5)"), MASKS).is_empty());
        assert_eq!(
            paths(&diff(&ps, &h("recent: x"), MASKS)),
            ["header.error", "header.notes[0].text"]
        );
        let none = json!({ "header": { "error": null, "notes": [] } });
        assert_eq!(
            paths(&diff(&ps, &none, MASKS)),
            ["header.error", "header.notes[0]"]
        );
        // a usage error's note is the error's, not the dim usage note
        assert_eq!(
            paths(&diff(&h("usage: x"), &h("recent: y"), MASKS)),
            ["header.error", "header.notes[0].text"]
        );
        assert!(diff(&h("usage: x"), &h("usage: y"), MASKS).is_empty());
    }

    #[test]
    fn the_clock_racing_fields_have_slack() {
        let a =
            json!({ "rows": [{ "key": "k", "since": 10_000, "stateText": "busy 3m", "n": 5 }] });
        let b =
            json!({ "rows": [{ "key": "k", "since": 14_000, "stateText": "busy 4m", "n": 5.0 }] });
        assert!(diff(&a, &b, &[]).is_empty());
        let c =
            json!({ "rows": [{ "key": "k", "since": 16_000, "stateText": "idle 4m", "n": 5 }] });
        assert_eq!(
            paths(&diff(&a, &c, &[])),
            ["rows[k].since", "rows[k].stateText"]
        );
    }

    #[test]
    fn nothing_past_depth_six_is_compared() {
        let deep =
            |v: Value| json!({ "a": { "b": { "c": { "d": { "e": { "f": { "g": v } } } } } } });
        assert!(diff(&deep(json!(1)), &deep(json!("@{x=1}")), &[]).is_empty());
        let six = |v: Value| json!({ "a": { "b": { "c": { "d": { "e": { "f": v } } } } } });
        assert_eq!(
            paths(&diff(&six(json!(1)), &six(json!(2)), &[])),
            ["a.b.c.d.e.f"]
        );
    }

    #[test]
    fn a_difference_is_reported_once_it_holds_two_passes() {
        let d = |p: &str| FieldDiff {
            path: p.into(),
            ps: None,
            rust: None,
            hold: HOLD,
        };
        let mut t = Tracker::default();
        let s1 = t.step(vec![d("a"), d("b")]);
        assert!(s1.new.is_empty() && s1.held.is_empty());
        let s2 = t.step(vec![d("a")]);
        assert_eq!(paths(&s2.new), ["a"]);
        let s3 = t.step(vec![d("a"), d("b")]);
        assert!(s3.new.is_empty());
        assert_eq!(paths(&s3.held), ["a"]);
        let s4 = t.step(vec![d("b")]);
        assert_eq!(s4.gone, ["a"]);
        assert_eq!(paths(&s4.new), ["b"]);
    }

    #[test]
    fn a_path_in_the_hold_table_must_hold_its_passes() {
        let a = json!({ "header": { "memory": { "freeGB": 1 }, "leaks": [], "next": "a" } });
        let b = json!({ "header": { "memory": { "freeGB": 2 }, "leaks": [{ "name": "w" }], "next": "b" } });
        let holds: Vec<_> = diff(&a, &b, MASKS)
            .iter()
            .map(|d| (d.path.clone(), d.hold))
            .collect();
        assert_eq!(
            holds,
            [
                ("header.memory.freeGB".to_string(), 8),
                ("header.leaks[w]".into(), 40),
                ("header.next".into(), HOLD),
            ]
        );
        let d = |hold| FieldDiff {
            path: "header.memory.freeGB".into(),
            ps: None,
            rust: None,
            hold,
        };
        let mut t = Tracker::default();
        for _ in 0..7 {
            let s = t.step(vec![d(8)]);
            assert!(s.new.is_empty() && s.held.is_empty());
        }
        assert_eq!(paths(&t.step(vec![d(8)]).new), ["header.memory.freeGB"]);
        assert_eq!(t.step(vec![]).gone, ["header.memory.freeGB"]);
        t.step(vec![d(8)]);
        assert!(t.step(vec![]).gone.is_empty());
    }

    #[test]
    fn usage_is_compared_and_held_its_cadences_passes() {
        let u = |at: i64, p: i64, why: &str| {
            json!({ "header": {
                "usage": [{ "provider": "Claude", "at": at, "windows": [{ "percent": p }] }],
                "usageText": format!("Claude 5h {p}%"), "usageWhy": why,
            } })
        };
        let holds: Vec<_> = diff(&u(1_000, 5, "a"), &u(1_000, 6, "b"), MASKS)
            .iter()
            .map(|d| (d.path.clone(), d.hold))
            .collect();
        assert_eq!(
            holds,
            [
                ("header.usage[0].windows[0].percent".to_string(), 20),
                ("header.usageText".into(), 20),
            ]
        );
    }

    #[test]
    fn a_files_figure_read_a_look_apart_is_powershells() {
        let u = |src: &str, at: i64, p: i64| {
            json!({ "header": {
                "usage": [{ "provider": "Codex", "source": src, "at": at, "windows": [{ "percent": p }] }],
                "usageText": format!("Codex 5h {p}%"),
            } })
        };
        // a turn's rollout, read 30 s apart: the records differ
        assert!(diff(&u("rollout", 0, 5), &u("rollout", 30_000, 6), MASKS).is_empty());
        // a look and more apart, or one record read alike, is compared
        assert_eq!(
            paths(&diff(&u("rollout", 0, 5), &u("rollout", 40_000, 6), MASKS)),
            [
                "header.usage[0].at",
                "header.usage[0].windows[0].percent",
                "header.usageText"
            ]
        );
        assert_eq!(
            paths(&diff(&u("cache", 0, 5), &u("cache", 0, 6), MASKS)),
            ["header.usage[0].windows[0].percent", "header.usageText"]
        );
        // a live figure is PowerShell's whole already
        assert_eq!(
            paths(&diff(&u("live", 0, 5), &u("live", 3_000, 6), MASKS)),
            ["header.usage[0].windows[0].percent", "header.usageText"]
        );
    }

    #[test]
    fn a_figures_spent_at_is_powershells_when_both_stamped() {
        let u = |sp: Value| {
            json!({ "header": { "usage": [{ "provider": "Claude", "source": "cache",
                "at": 5, "spentAt": sp, "windows": [] }] } })
        };
        // the stamps differ by what each side saw, not by the figure
        assert!(diff(&u(json!(1)), &u(json!(2)), MASKS).is_empty());
        // a stamp on one side alone is a difference
        assert_eq!(
            paths(&diff(&u(json!(1)), &u(Value::Null), MASKS)),
            ["header.usage[0].spentAt"]
        );
    }

    fn memory(m: Value) -> Value {
        json!({ "header": { "memory": m } })
    }

    #[test]
    fn memory_is_compared_within_its_slack_and_its_top_by_name() {
        let ps = memory(
            json!({ "percent": 95, "freeGB": 1.2, "top": ["Code 9.8 GB", "Memory Compression 2 GB"] }),
        );
        let near = memory(
            json!({ "percent": 96, "freeGB": 0.9, "top": ["Memory Compression 2.1 GB", "Code 9.9 GB"] }),
        );
        assert!(diff(&ps, &near, MASKS).is_empty());
        let edge = memory(json!({ "percent": 94.0, "freeGB": 1.5, "top": ["Code 9.8 GB"] }));
        assert_eq!(paths(&diff(&ps, &edge, MASKS)), ["header.memory.top[1]"]);
        let far =
            memory(json!({ "percent": 97, "freeGB": 1.6, "top": ["Code 9.8 GB", "claude 2 GB"] }));
        assert_eq!(
            paths(&diff(&ps, &far, MASKS)),
            [
                "header.memory.percent",
                "header.memory.freeGB",
                "header.memory.top[1]"
            ]
        );
        // there on one side alone, at memory's hold; a top program apart,
        // at the top's
        let none = memory(Value::Null);
        let d = diff(&ps, &none, MASKS);
        assert_eq!(paths(&d), ["header.memory"]);
        assert_eq!(d[0].hold, 8);
        assert!(diff(&none, &none, MASKS).is_empty());
        assert_eq!(diff(&ps, &edge, MASKS)[0].hold, 64);
    }

    #[test]
    fn memory_low_on_one_side_under_its_line_is_that_sides_hysteresis() {
        let low = |pct: i32, warn: i32| {
            json!({ "config": { "memoryWarn": warn },
                "header": { "memory": { "percent": pct, "freeGB": 2, "top": [] } } })
        };
        let none =
            |warn: i32| json!({ "config": { "memoryWarn": warn }, "header": { "memory": null } });
        // went low at 95 on a read the other missed, and stays low to 92
        assert!(diff(&low(93, 95), &none(95), MASKS).is_empty());
        assert!(diff(&none(95), &low(92, 95), MASKS).is_empty());
        // at or over its line, the other side should be low too
        assert_eq!(
            paths(&diff(&low(95, 95), &none(95), MASKS)),
            ["header.memory"]
        );
        assert_eq!(
            paths(&diff(&none(95), &low(96, 95), MASKS)),
            ["header.memory"]
        );
    }

    #[test]
    fn a_leaks_figures_may_be_a_minute_of_its_growth_apart() {
        // 4.5 GB in 10 minutes: 0.45 a minute, on top of the 0.3
        let ps = leaks(json!([leak("WINWORD", 4.5, 15.0, 7, 10)]));
        let behind = leaks(json!([leak("WINWORD", 3.8, 14.3, 7, 10)]));
        assert!(diff(&ps, &behind, MASKS).is_empty());
        let further = leaks(json!([leak("WINWORD", 3.7, 14.2, 7, 10)]));
        assert_eq!(
            paths(&diff(&ps, &further, MASKS)),
            [
                "header.leaks[WINWORD].grewGB",
                "header.leaks[WINWORD].nowGB"
            ]
        );
    }

    fn leaks(l: Value) -> Value {
        json!({ "header": { "leaks": l } })
    }

    fn leak(name: &str, grew: f64, now: f64, pid: i32, minutes: i32) -> Value {
        json!({ "name": name, "grewGB": grew, "nowGB": now, "pid": pid, "minutes": minutes })
    }

    #[test]
    fn leaks_are_compared_by_name_within_their_slack_in_any_order() {
        let ps = leaks(json!([
            leak("WINWORD", 6.1, 15.8, 7, 10),
            leak("Code", 2.0, 9.0, 8, 10)
        ]));
        let near = leaks(json!([
            leak("Code", 2.3, 8.7, 8, 11),
            leak("WINWORD", 5.8, 16.1, 7, 9)
        ]));
        assert!(diff(&ps, &near, MASKS).is_empty());
        let far = leaks(json!([
            leak("WINWORD", 7.1, 15.8, 9, 12),
            leak("Code", 2.0, 9.6, 8, 10)
        ]));
        assert_eq!(
            paths(&diff(&ps, &far, MASKS)),
            [
                "header.leaks[WINWORD].grewGB",
                "header.leaks[WINWORD].pid",
                "header.leaks[WINWORD].minutes",
                "header.leaks[Code].nowGB",
            ]
        );
        // one side's alone, at the leaks' hold
        let one = leaks(json!([leak("WINWORD", 6.1, 15.8, 7, 10)]));
        let d = diff(&ps, &one, MASKS);
        assert_eq!(paths(&d), ["header.leaks[Code]"]);
        assert_eq!(d[0].hold, 40);
    }

    #[test]
    fn the_leaks_warm_up_from_the_start_and_again_for_another_pid() {
        let t0 = Mono::now();
        let at = |m: u64, s: u64| t0 + Duration::from_secs(m * 60 + s);
        let mut w = WarmUp::default();
        assert!(w.step(Some(10), at(0, 0)));
        assert!(w.step(Some(10), at(10, 59)));
        assert!(!w.step(Some(10), at(11, 0)));
        // PowerShell restarted: its samples are gone
        assert!(w.step(Some(11), at(20, 0)));
        assert!(w.step(Some(11), at(30, 59)));
        assert!(!w.step(Some(11), at(31, 0)));
        assert!(!w.step(Some(11), at(90, 0)));
    }
    #[test]
    fn cut_off_rows_are_matched_with_the_peek_looks() {
        let row = |v: Value| v.as_object().unwrap().clone();
        let ps = json!({ "rows": [
            { "key": "c:a", "status": "cutoff", "since": 1000, "resetsAt": 9000, "stop": "limit", "title": "A" },
            { "key": "s:b", "status": "cutoff", "since": 2000, "resetsAt": null, "stop": "Crash", "title": "B" },
            { "key": "c:c", "kind": "cutoff", "status": "cutoff", "since": 3000, "title": "C" },
            { "key": "s:d", "status": "idle", "title": "D" },
        ] });
        let peek = [
            row(
                json!({ "key": "c:a", "status": "cutoff", "since": 4999, "resetsAt": 9000, "stop": "limit", "title": "A" }),
            ),
            row(
                json!({ "key": "s:b", "status": "cutoff", "since": 2000, "resetsAt": null, "stop": "crash", "title": "B2" }),
            ),
            row(json!({ "key": "c:e", "status": "cutoff", "since": 5000, "title": "E" })),
        ];
        let d = cut_rows(&ps, &peek);
        // within the slack, any case; a row on one side alone; never an idle row
        assert_eq!(paths(&d), ["cut[c:c]", "cut[c:e]", "cut[s:b].title"]);
        assert!(d.iter().all(|d| d.hold == CUT_HOLD));
        assert_eq!(d[0].rust, None);
        assert_eq!(d[1].ps, None);
        let late = [row(
            json!({ "key": "c:a", "status": "cutoff", "since": 6001, "resetsAt": 9000, "stop": "LIMIT", "title": "A" }),
        )];
        let one = json!({ "rows": [ps["rows"][0].clone()] });
        assert_eq!(paths(&cut_rows(&one, &late)), ["cut[c:a].since"]);
        assert!(cut_rows(&json!({}), &[]).is_empty());
    }

    #[test]
    fn a_check_days_cut_rows_are_the_hosts_own_rows() {
        let ps = json!({ "rows": [
            { "key": "c:a", "status": "cutoff", "since": 1000, "stop": "limit", "title": "A" },
            { "key": "s:b", "status": "cutoff", "since": 2000, "title": "B" },
        ] });
        let rust = json!({ "rows": [
            { "key": "c:a", "status": "cutoff", "since": 1000, "stop": "limit", "title": "A2" },
            { "key": "s:d", "status": "idle", "title": "D" },
        ] });
        let own: Vec<Row> = vec![rust["rows"][0].as_object().unwrap().clone()];
        assert_eq!(cut_rows_of(&ps, &rust), cut_rows(&ps, &own));
        assert_eq!(
            paths(&cut_rows_of(&ps, &rust)),
            ["cut[c:a].title", "cut[s:b]"]
        );
    }
}
