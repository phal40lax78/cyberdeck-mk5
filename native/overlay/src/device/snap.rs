// data/overlay.json to the device's `snap` (docs/desk-device-spec.md 8.1).
//
// The device never gets the file: it holds paths, pids and the config. `build`
// picks the few fields the round screen draws, renames them short, caps and
// cuts them, and works out which taps a row offers (`acts`). `Fresh` is the
// link's reading side: it holds the last good file, decides when it is stale
// (the panel's own 20 s, ui::STALE), and says when a new `snap` is due.
//
// Pinned by native/vectors/device-snapshot.json, whose Expect block is an
// independent PowerShell reading of the spec (tests/vectors/device-snapshot.ps1).

use std::time::Instant;

use serde_json::{Map, Value, json};

use super::frame::BODY_PC_MAX;
use crate::clock::{self, Wall};
use crate::{card, hud, model};

/// A row's title; the ask's are shorter ([TITLE]).
pub const ROW_TITLE: usize = 64;
pub const TITLE: usize = 40;
pub const PROJECT: usize = 24;
pub const DETAIL: usize = 80;
pub const ASK_TITLES: usize = 5;
pub const ASK_SAY: usize = 120;
pub const RELOADS: usize = 1;
pub const RELOAD_TEXT: usize = 120;
/// The spec gives `reload.window` no cap; the title's is as good.
pub const WINDOW: usize = 40;
pub const NOTES: usize = 3;
pub const NOTE: usize = 60;
pub const PROVIDERS: usize = 6;
pub const WINDOWS: usize = 3;
/// A usage window's label ("5h", "week") and the words of an enumeration the
/// file carries (kind, status, tone, state): the spec caps neither, and a text
/// the device draws must not be unbounded.
pub const LABEL: usize = 12;
pub const WORD: usize = 16;

// Measured size (the 4 KB target of spec 8.1, which is a target; the hard
// limit is BODY_PC_MAX, and the only cap on the rows): 12 rows with every text at its cap (titles of 64,
// projects of 24, details of 80 on four of them, a 36-byte key), 2 providers
// of 2 windows, a reload, 3 notes and an ask of 5 titles come to 5,791
// bytes, so the target is missed by about 1.7 KB when every text is as long
// as it may be; ordinary titles are shorter. The same with keys of 400 bytes,
// the grammar's most, comes to 10,159: far under 64 KB. (`twelve_rows_fit_the_target_or_say_how_far_they_miss` prints
// both.) At 400 to 500 bytes a row, 64 KB hold over 100 chats.

/// Text cut to `max` Unicode scalars (not UTF-16 units: a device's font draws
/// scalars), control characters dropped first; a longer text keeps its first
/// `max - 1` and an ellipsis.
pub fn cut(text: &str, max: usize) -> String {
    cut_but(text, max, "")
}

/// [cut], with the control characters of `keep` left in.
pub fn cut_but(text: &str, max: usize, keep: &str) -> String {
    let kept: Vec<char> = text
        .chars()
        .filter(|&c| !c.is_control() || keep.contains(c))
        .collect();
    if kept.len() <= max {
        return kept.into_iter().collect();
    }
    let mut out: String = kept.into_iter().take(max.saturating_sub(1)).collect();
    out.push('\u{2026}');
    out
}

fn word(v: &Value, k: &str, max: usize) -> String {
    cut(&model::s(v, k), max)
}

/// An epoch-ms field: the number as an integer, null for anything else.
pub(super) fn ms(v: &Value, k: &str) -> Value {
    match model::get(v, k) {
        Some(Value::Number(_)) => json!(model::n(v, k)),
        _ => Value::Null,
    }
}

fn items<'a>(v: &'a Value, k: &str) -> Vec<&'a Value> {
    model::get(v, k)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter(|x| x.is_object()).collect())
        .unwrap_or_default()
}

/// What a row offers, in the spec's order: `continue` or `dont` where the chip
/// has one (it reads the row's `auto` block), then `read` or `unread`, then
/// `snooze`, `open`, `archive` and `delete`. read/unread and archive are the
/// row menu's rules (trayicon::row_menu): a chat whose dot can be marked
/// (model::row_markable), and a Claude chat that may be deleted; snooze is a row that is no job and has a
/// chat to snooze.
pub fn acts(row: &Value) -> Vec<&'static str> {
    let mut out = Vec::new();
    for a in model::chip_actions(row) {
        if matches!(a.id, "continue" | "dont") {
            out.push(a.id);
        }
    }
    if model::row_markable(row) {
        out.push(if model::t(row, "unread") {
            "read"
        } else {
            "unread"
        });
    }
    let chat = !model::eq(&model::s(row, "kind"), "job") && !model::s(row, "sessionId").is_empty();
    let deletable = model::row_deletable(row);
    if chat {
        out.push("snooze");
    }
    if model::row_openable(row) {
        out.push("open");
    }
    if chat && deletable && model::eq(&model::s(row, "provider"), "claude") {
        out.push("archive");
    }
    if deletable {
        out.push("delete");
    }
    out
}

/// The sign of a row, by its place among the quests (hud::tier).
fn sign(row: &Value) -> &'static str {
    ["need", "cut", "work", "unread", "queue", "done"][usize::from(hud::tier(row))]
}

/// Where a chat runs, as the device's three marks.
fn mark(row: &Value) -> &'static str {
    match model::tile_mark(row) {
        "vscode" => "panel",
        "terminal" => "term",
        "run" => "run",
        _ => "",
    }
}

fn row(r: &Value) -> Value {
    let clock = model::row_clock(r);
    let mut out = json!({
        "k": model::s(r, "key"),
        "kind": word(r, "kind", WORD),
        "st": word(r, "status", WORD),
        "t": word(r, "title", ROW_TITLE),
        "f": word(r, "project", PROJECT),
        "d": word(r, "detail", DETAIL),
        "since": ms(r, "since"),
        "new": model::t(r, "unread"),
        "sg": sign(r),
        "mk": mark(r),
        "ck": { "from": clock.from, "to": clock.to },
        "acts": acts(r),
    });
    // gone quiet: the work sign takes a '?'
    if model::quiet(r).is_some() {
        out["q"] = json!(1);
    }
    out
}

/// The gauges the panel shows, by its own rule: a provider with a row open,
/// or spent in the last 5 hours. `now` is the file's own `at`, so one file
/// makes one body.
fn usage(file: &Value, now: i64) -> Vec<Value> {
    model::active_usage(file)
        .into_iter()
        .take(PROVIDERS)
        .map(|u| {
            let sent: Vec<&Value> = items(u, "windows").into_iter().take(WINDOWS).collect();
            // the reset the panel's usage line shows, by its place in `w`
            let all: Vec<Value> = sent.iter().map(|&w| w.clone()).collect();
            let back = clock::reset_window(&all, now)
                .and_then(|l| sent.iter().position(|w| model::eq(&model::s(w, "label"), &l)));
            let w: Vec<Value> = sent
                .into_iter()
                .map(|w| {
                    let sev = model::s(w, "severity").to_ascii_lowercase();
                    json!({
                        "l": word(w, "label", LABEL),
                        "pct": model::n(w, "percent"),
                        "reset": ms(w, "resetsAt"),
                        "sev": if matches!(sev.as_str(), "warning" | "critical") { sev } else { "normal".into() },
                        "lim": model::t(w, "limited"),
                    })
                })
                .collect();
            json!({
                "p": cut(&model::s(u, "provider").to_ascii_lowercase(), WORD),
                "old": model::t(u, "stale"),
                "asof": ms(u, "at"),
                "exp": card::exp_span(u, now)
                    .map(|(reset, len)| json!({ "reset": reset, "len": len })),
                "back": back,
                "w": w,
            })
        })
        .collect()
}

fn ask(header: &Value, now: i64, wall: Wall) -> Value {
    let Some(a) = model::get(header, "ask").filter(|a| a.is_object()) else {
        return Value::Null;
    };
    let keys: Vec<&str> = model::get(a, "keys")
        .and_then(Value::as_array)
        .map(|k| {
            k.iter()
                .filter_map(Value::as_str)
                .filter(|k| !k.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if keys.is_empty() {
        return Value::Null;
    }
    let titles: Vec<String> = model::get(a, "titles")
        .and_then(Value::as_array)
        .map(|t| {
            t.iter()
                .filter_map(Value::as_str)
                .take(ASK_TITLES)
                .map(|t| cut(t, TITLE))
                .collect()
        })
        .unwrap_or_default();
    let mut m = Map::new();
    m.insert("keys".into(), json!(keys));
    m.insert("count".into(), json!(model::n(a, "count")));
    m.insert(
        "say".into(),
        json!(cut(&model::ask_line(a, now, wall), ASK_SAY)),
    );
    m.insert("titles".into(), json!(titles));
    m.insert("resetsAt".into(), ms(a, "resetsAt"));
    if let Some(d) = crate::snapshot::ask_deadline(a) {
        m.insert("deadline".into(), json!(d));
    }
    Value::Object(m)
}

/// The first reload ask the device can answer: one with no window pid or no id
/// has no `<pid>:<id>` key to answer by (the panel skips it too, chip.rs).
/// Sent for as long as Character view shows its box ([hud::status_boxes]):
/// [hud::RELOAD_BOX_MS] from its `seenAt`, and never without one.
fn reloads(header: &Value, now_ms: i64) -> Vec<Value> {
    items(header, "reload")
        .into_iter()
        .filter(|r| model::n(r, "pid") != 0 && !model::s(r, "id").is_empty())
        .take(RELOADS)
        .filter(|r| {
            model::get(r, "seenAt").is_some_and(|v| v.is_number())
                && now_ms - model::n(r, "seenAt") < hud::RELOAD_BOX_MS
        })
        .map(|r| {
            json!({
                "k": format!("{}:{}", model::n(r, "pid"), model::s(r, "id")),
                "text": word(r, "text", RELOAD_TEXT),
                "state": word(r, "state", WORD),
                "window": word(r, "window", WINDOW),
                "seen": model::n(r, "seenAt"),
            })
        })
        .collect()
}

/// Character view's status boxes, so the device alerts to what it does and
/// to nothing else. Not the reload's: that one is the device's own card.
fn notes(file: &Value) -> Vec<Value> {
    hud::status_boxes(file, 0)
        .into_iter()
        .filter(|b| b.kind != hud::BoxKind::Reload)
        .filter_map(|b| {
            let mut row = b.row?;
            // one line on the glass
            row["text"] = json!(model::s(&row, "text").replace('\n', ", "));
            Some(json!({
                "w": word(&row, "word", WORD),
                "t": word(&row, "text", NOTE),
                "tone": if b.red || b.icon_red { "error" } else { "dim" },
                "fig": b.text,
                "lit": (b.frac * 100.0).round() as i64,
                "red": b.red,
            }))
        })
        .take(NOTES)
        .collect()
}

/// The `snap` body for a good `overlay.json`. `stale` is the link's own flag
/// (spec 3): no rows, no ask and no reload then, so a stale list offers no
/// tap; the counts, usage and notes stay. `wall` is the zone the ask's time
/// is said in.
pub fn build(file: &Value, stale: bool, mood: &str, wall: Wall) -> Value {
    let header = model::get(file, "header").unwrap_or(&Value::Null);
    let counts = model::get(file, "counts").unwrap_or(&Value::Null);
    let mut all = if stale {
        Vec::new()
    } else {
        items(file, "rows")
    };
    // Character view's order: by sign, the file's order within one. Sorted
    // first, so what a full frame leaves out is what matters least.
    // A VS Code task is left out: the firmware does not know the kind.
    all.retain(|r| !model::eq(&model::s(r, "kind"), "recent") && !model::row_task(r));
    all.sort_by_key(|r| hud::tier(r));
    let watcher = model::s(header, "watcher");
    let mut snap = json!({
        "t": "snap",
        "at": model::n(file, "at"),
        "stale": stale,
        "counts": {
            "waiting": model::n(counts, "waiting"),
            "busy": model::n(counts, "busy"),
            "idle": model::n(counts, "idle"),
            "running": model::n(counts, "running"),
            "queued": model::n(counts, "queued"),
            "needsInput": model::n(counts, "needsInput"),
            "cutOff": model::n(counts, "cutOff"),
            "unread": model::n(counts, "unread"),
        },
        "mood": mood,
        "usage": usage(file, model::n(file, "at")),
        "rows": [],
        "more": 0,
        "ask": if stale { Value::Null } else { ask(header, model::n(file, "at"), wall) },
        "reload": if stale { Vec::new() } else { reloads(header, model::n(file, "at")) },
        "notes": notes(file),
        "watcher": if matches!(watcher.as_str(), "running" | "stopped" | "none") { watcher } else { String::new() },
    });
    // every row the frame has room for; `more` may take 20 digits, not one
    let long = |v: &Value| serde_json::to_vec(v).map_or(BODY_PC_MAX, |b| b.len());
    let mut room = BODY_PC_MAX.saturating_sub(long(&snap) + 20);
    let rows: Vec<Value> = all
        .iter()
        .map(|r| row(r))
        .take_while(|r| {
            let need = long(r) + 1; // and its comma
            let fits = need <= room;
            room = room.saturating_sub(need);
            fits
        })
        .collect();
    snap["more"] = json!(all.len() - rows.len());
    snap["rows"] = json!(rows);
    snap
}

/// The reading side: the last good file, when its `at` last moved (the
/// panel's Hold, ui.rs, without its events), and the last `snap` sent.
pub struct Fresh {
    last: Option<Value>,
    at: Option<i64>,
    fresh: Instant,
    /// the last `snap` sent, without its `at`: a file that only moved `at`
    /// sends nothing (the host rewrites it every pass)
    sent: Option<Value>,
}

impl Fresh {
    /// The stale clock counts from the link's start while `at` has never
    /// moved.
    pub fn new(now: Instant) -> Fresh {
        Fresh {
            last: None,
            at: None,
            fresh: now,
            sent: None,
        }
    }

    /// One read of the file. Bytes that do not parse, or whose schema is not
    /// 1 (snapshot::parse), or no bytes at all, are no new snapshot: the last
    /// good one stays.
    pub fn take(&mut self, bytes: Option<&[u8]>, now: Instant) {
        let Some(Ok(s)) = bytes.map(crate::snapshot::parse) else {
            return;
        };
        if self.at != Some(s.at) {
            self.at = Some(s.at);
            self.fresh = now;
        }
        self.last = Some((*s.v).clone());
    }

    /// The last good file.
    pub fn last(&self) -> Option<&Value> {
        self.last.as_ref()
    }

    /// Whether the file has stopped moving (spec 3).
    pub fn stale(&self, now: Instant) -> bool {
        now.duration_since(self.fresh) > crate::ui::STALE
    }

    /// The `snap` to send now: None before the first good file, and while it
    /// is what was last sent.
    pub fn due(&mut self, now: Instant, mood: &str) -> Option<Value> {
        let stale = self.stale(now);
        let snap = build(self.last.as_ref()?, stale, mood, &clock::local_wall);
        let mut bare = snap.clone();
        bare.as_object_mut()?.shift_remove("at");
        if self.sent.as_ref() == Some(&bare) {
            return None;
        }
        self.sent = Some(bare);
        Some(snap)
    }

    /// A new session sends its first `snap` at once.
    pub fn forget_sent(&mut self) {
        self.sent = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;
    use std::time::Duration;

    /// The mood of the vectors' cases that name none.
    const MOOD: &str = "idle";

    /// The vectors' zone, the same on every machine.
    fn utc(ms: i64) -> chrono::NaiveDateTime {
        chrono::DateTime::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    fn build(file: &Value, stale: bool, mood: &str) -> Value {
        super::build(file, stale, mood, &utc)
    }

    fn text(v: &Value, k: &str) -> String {
        v[k].as_str().unwrap_or_else(|| panic!("{k}")).to_string()
    }

    fn bytes(v: &Value) -> Vec<u8> {
        serde_json::to_vec(v).unwrap()
    }

    #[test]
    fn the_device_snapshot_vectors_hold() {
        let cases = testkit::load("device-snapshot");
        let mut seen = std::collections::BTreeSet::new();
        for c in &cases {
            let op = text(&c.input, "op");
            match op.as_str() {
                "build" => {
                    let stale = c.input["stale"].as_bool().unwrap_or(false);
                    let mood = c.input["mood"].as_str().unwrap_or(MOOD);
                    let got = build(&c.input["file"], stale, mood);
                    assert_eq!(got, c.expect, "{}", c.name);
                    // the order the spec writes the keys in
                    let keys: Vec<&str> = got
                        .as_object()
                        .unwrap()
                        .keys()
                        .map(String::as_str)
                        .collect();
                    assert_eq!(
                        keys,
                        [
                            "t", "at", "stale", "counts", "mood", "usage", "rows", "more", "ask",
                            "reload", "notes", "watcher"
                        ],
                        "{}",
                        c.name
                    );
                }
                "reads" => reads(&c.input, &c.expect, &c.name),
                other => panic!("{}: no such op {other}", c.name),
            }
            seen.insert(op);
        }
        assert_eq!(seen.len(), 2, "{seen:?}");
    }

    /// `reads`: the Fresh state machine over a list of reads, each at `ms`
    /// after a base instant; its answer per read is the snap or null.
    fn reads(input: &Value, expect: &Value, name: &str) {
        let base = Instant::now();
        let mut f = Fresh::new(base);
        let mut got = Vec::new();
        for r in input["reads"].as_array().unwrap() {
            let now = base + Duration::from_millis(r["ms"].as_u64().unwrap());
            let data: Option<Vec<u8>> = if r["missing"].as_bool() == Some(true) {
                None
            } else if let Some(t) = r["text"].as_str() {
                Some(t.as_bytes().to_vec())
            } else if r["bom"].as_bool() == Some(true) {
                let mut b = b"\xEF\xBB\xBF".to_vec();
                b.extend(bytes(&r["file"]));
                Some(b)
            } else {
                Some(bytes(&r["file"]))
            };
            f.take(data.as_deref(), now);
            got.push(f.due(now, MOOD).unwrap_or(Value::Null));
        }
        assert_eq!(&Value::Array(got), &expect["snaps"], "{name}");
    }

    /// The box's text is cut to what the glass holds: a stopped watcher is in
    /// what is left of it, whatever note came first.
    #[test]
    fn a_stopped_watcher_leads_the_bang_on_the_device() {
        let file = json!({"header": {"notes": [
            {"kind": "state", "tone": "warn", "text": "n".repeat(90)},
            {"kind": "", "tone": "warn", "text": "watcher stopped"}]}});
        let v = build(&file, false, MOOD);
        assert_eq!(text(&v["notes"][0], "w"), "WATCHER");
        assert!(text(&v["notes"][0], "t").starts_with("watcher stopped, nnn"));
    }

    #[test]
    fn a_cut_counts_scalars_and_drops_controls() {
        assert_eq!(cut("abcdef", 6), "abcdef");
        assert_eq!(cut("abcdefg", 6), "abcde\u{2026}");
        // an astral scalar is one, not two UTF-16 units
        let wide = "\u{1F600}".repeat(4);
        assert_eq!(cut(&wide, 4), wide);
        assert_eq!(cut(&wide, 3), "\u{1F600}\u{1F600}\u{2026}");
        assert_eq!(cut("a\nb\u{0}c\u{85}d", 9), "abcd");
        // controls go before the count, so they never use up the room
        assert_eq!(cut("a\nbc", 3), "abc");
        assert_eq!(cut("", 3), "");
        assert_eq!(cut_but("a\r\nb\tc", 9, "\n"), "a\nbc");
    }

    #[test]
    fn acts_follow_the_rows_state() {
        let row = |v: Value| acts(&v);
        let ses = json!({"kind":"session","status":"idle","unread":true,"sessionId":"s1"});
        // no provider: the oracle's row, deletable but no archive's
        assert_eq!(row(ses), ["read", "snooze", "delete"]);
        let ses = json!({"kind":"session","status":"idle","unread":false,"provider":"claude",
            "cwd":"C:/x","sessionId":"4f0c2a11-0000-4000-8000-000000000000"});
        assert_eq!(row(ses), ["unread", "snooze", "open", "archive", "delete"]);
        let busy = json!({"kind":"session","status":"busy","unread":true,"sessionId":"s1"});
        assert_eq!(row(busy), ["read", "snooze"]);
        let busy = json!({"kind":"session","status":"busy","unread":false,"sessionId":"s1"});
        assert_eq!(row(busy), ["snooze"]);
        let job = json!({"kind":"job","status":"running","sessionId":"s1"});
        assert_eq!(row(job), ["delete"]);
        let auto =
            json!({"kind":"session","status":"cutoff","sessionId":"s1","auto":{"state":"armed"}});
        assert_eq!(row(auto), ["dont", "unread", "snooze", "delete"]);
        // another provider's chat opens only where a terminal runs it
        let mut other = json!({"kind":"session","status":"idle","unread":false,
            "provider":"codex","cwd":"C:/x","where":"terminal","pids":[4321],
            "sessionId":"4f0c2a11-0000-4000-8000-000000000000"});
        assert_eq!(row(other.clone()), ["unread", "snooze", "open"]);
        other["where"] = json!("vscode");
        assert_eq!(row(other), ["unread", "snooze"]);
    }

    fn realistic(n: usize, key: usize) -> Value {
        let rows: Vec<Value> = (0..n)
            .map(|i| {
                json!({
                    "key": format!("s:{:0>w$}", i, w = key.saturating_sub(2)),
                    "kind": "session", "status": if i % 3 == 0 { "waiting" } else { "idle" },
                    "title": "T".repeat(80), "project": "p".repeat(40),
                    "detail": if i % 3 == 0 { json!("d".repeat(120)) } else { Value::Null },
                    "since": 1_765_843_100_000_i64 + i as i64, "unread": i % 2 == 0,
                    "provider": "claude", "where": "vscode", "cwd": "C:/x",
                    "sessionId": "4f0c2a11-0000-4000-8000-000000000000",
                })
            })
            .collect();
        let mut f = testkit::overlay(1_765_843_200_000, rows);
        f["header"] = json!({
            "usage": [
                {"provider": "Claude", "stale": false, "windows": [
                    {"label": "5h", "percent": 42, "resetsAt": 1_765_850_000_000_i64, "severity": "normal", "limited": false},
                    {"label": "week", "percent": 18, "resetsAt": null, "severity": "normal", "limited": false}]},
                {"provider": "Codex", "stale": false, "windows": [
                    {"label": "5h", "percent": 7, "resetsAt": null, "severity": "normal", "limited": false},
                    {"label": "week", "percent": 90, "resetsAt": null, "severity": "critical", "limited": true}]},
            ],
            "ask": {"keys": ["a_ua", "b_ub", "c_uc", "d_ud", "e_ue"], "count": 5,
                    "titles": vec!["T".repeat(60); 5], "resetsAt": 1_765_850_000_000_i64, "deadline": 1_765_846_800_000_i64},
            "reload": [
                {"pid": 4321, "id": "r1", "state": "ask", "window": "w".repeat(60), "text": "x".repeat(200),
                 "seenAt": 1_765_843_200_000_i64}],
            "notes": [
                {"text": "n".repeat(90), "tone": "warn", "kind": "leak"},
                {"text": "n".repeat(90), "tone": "warn", "kind": "service"},
                {"text": "n".repeat(90), "tone": "error", "kind": ""}],
            "watcher": "running",
        });
        f
    }

    /// Every chat is sent, until the frame is full. The figures are those the
    /// comment at the top records.
    #[test]
    fn twelve_rows_fit_the_target_or_say_how_far_they_miss() {
        let real = bytes(&build(&realistic(12, 36), false, MOOD)).len();
        let worst = bytes(&build(&realistic(12, 400), false, MOOD)).len();
        eprintln!("snap: 12 realistic rows {real} bytes, the worst case {worst}");
        assert!(worst <= BODY_PC_MAX, "{worst}");
        assert!(real <= BODY_PC_MAX);
        let snap = build(&realistic(100, 36), false, MOOD);
        assert_eq!(snap["rows"].as_array().unwrap().len(), 100);
        assert_eq!(snap["more"], 0);
        let snap = build(&realistic(400, 400), false, MOOD);
        assert!(bytes(&snap).len() <= BODY_PC_MAX);
        let sent = snap["rows"].as_array().unwrap().len();
        assert!(sent > 60, "{sent}");
        assert_eq!(snap["more"], 400 - sent);
    }

    /// A provider asked but not in use takes no gauge, nor one's place.
    #[test]
    fn the_usage_sent_is_the_panels() {
        let mut f = realistic(1, 36);
        let at = f["at"].as_i64().unwrap();
        f["header"]["usage"] = json!([
            {"provider": "Claude", "at": at, "spentAt": null},
            {"provider": "Codex", "at": at, "spentAt": null},
            {"provider": "Copilot", "at": at, "spentAt": null},
            {"provider": "Antigravity", "at": at, "spentAt": at - 1000}]);
        let names = |f: &Value| -> Vec<String> {
            build(f, false, MOOD)["usage"]
                .as_array()
                .unwrap()
                .iter()
                .map(|u| model::s(u, "p"))
                .collect()
        };
        assert_eq!(names(&f), ["claude", "antigravity"]);
        f["rows"] = json!([]);
        assert_eq!(names(&f), ["antigravity"]);
    }

    #[test]
    fn a_vscode_task_is_not_sent() {
        let mut f = realistic(2, 36);
        f["rows"][0]["kind"] = json!("task");
        let snap = build(&f, false, MOOD);
        assert_eq!(snap["rows"].as_array().unwrap().len(), 1);
        assert_eq!(snap["more"], 0);
    }

    #[test]
    fn the_size_guard_moves_rows_into_more() {
        // an ask with far too many keys is the one thing the caps do not
        // bound; rows are what the guard gives up
        let mut f = realistic(12, 36);
        f["header"]["ask"]["keys"] =
            json!((0..9000).map(|i| format!("k_{i:0>12}")).collect::<Vec<_>>());
        let snap = build(&f, false, MOOD);
        assert!(snap["rows"].as_array().unwrap().is_empty());
        assert_eq!(snap["more"], 12);
    }

    #[test]
    fn a_file_that_only_moved_its_at_sends_nothing() {
        let t = Instant::now();
        let mut f = Fresh::new(t);
        assert!(f.due(t, MOOD).is_none(), "nothing good yet");
        let a = bytes(&testkit::overlay(
            1,
            vec![json!({"key":"s:1","kind":"session","title":"A"})],
        ));
        f.take(Some(&a), t);
        let first = f.due(t, MOOD).expect("the first snap");
        assert_eq!(first["at"], 1);
        let b = bytes(&testkit::overlay(
            2,
            vec![json!({"key":"s:1","kind":"session","title":"A"})],
        ));
        f.take(Some(&b), t + Duration::from_secs(1));
        assert!(f.due(t + Duration::from_secs(1), MOOD).is_none());
        f.forget_sent();
        assert_eq!(f.due(t + Duration::from_secs(1), MOOD).unwrap()["at"], 2);
    }
}
