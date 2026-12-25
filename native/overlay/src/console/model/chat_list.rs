// What the console's chat list shows: `Get-ChatConsoleChatList` of the WPF console
// ported (the pure half of Get-ChatConsoleChatItems). Cut off first, then open
// in VS Code, then recent - each chat once, as the snapshot and the index have
// it. The snapshot's own rows come first; with `overlay.cutOff` off the reset
// ask's chats stand in for the rows it would have made (else Leave them and
// Continue all would have nothing to act on); the index's recent chats fill
// up to 30 (50 when a search is typed) with those not listed above that the
// search matches.
//
// PowerShell's ways are kept where they show: `-eq` and `-in` ignore case, so
// do the keys of the `$seen` hashtable and of the per-chat text; a title is
// cut in UTF-16 units; `[string]` of a null is ''. The recent row's age
// ("claude · 3h") is Get-ChatAge's; it reads the clock itself in PowerShell,
// here it is given one, and the vector stays 5 s from each of its thresholds.

use super::select::lower;
use crate::clock::{self, Wall};
use crate::model::{DOT, eq, format_title, get, is_in, restart_cause, s, t};
use serde_json::{Value, json};
use std::collections::HashSet;

/// Where an item's row comes from: the snapshot's own row (the caller has
/// it), or one made for it, as the list's row builder reads it.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemRow {
    Snapshot,
    Made(Value),
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub key: String,
    /// `cutoff`, `open` or `recent`.
    pub kind: &'static str,
    pub provider: String,
    pub id: String,
    pub title: String,
    pub project: String,
    pub cwd: Option<String>,
    pub path: Option<String>,
    pub state: String,
    pub status: String,
    pub live: Option<String>,
    pub row: ItemRow,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub cut_off: Vec<Item>,
    pub open: Vec<Item>,
    pub recent: Vec<Item>,
}

/// A chat of the index, as the pool holds it (newest first).
#[derive(Clone, Debug, Default)]
pub struct PoolChat {
    pub id: String,
    pub provider: String,
    pub title: String,
    pub path: String,
    /// When the chat was last touched, epoch ms; none for no date.
    pub when_ms: Option<i64>,
}

/// What the list is made from: the function's parameters.
pub struct Input<'a> {
    pub rows: &'a [Value],
    pub ask_items: &'a [Value],
    pub rows_off: bool,
    pub pool: &'a [PoolChat],
    pub search: &'a str,
    /// The collector's per-chat text, by session id: the file of a row that
    /// carries no path.
    pub text: &'a [(String, String)],
    pub now_ms: i64,
}

/// Get-ChatAge (src/core.ps1) for `secs` since.
pub fn age_word(secs: f64) -> String {
    if secs < 60.0 {
        return "now".into();
    }
    let (unit, per) = if secs < 3600.0 {
        ("m", 60.0)
    } else if secs < 86400.0 {
        ("h", 3600.0)
    } else if secs < 2_592_000.0 {
        ("d", 86400.0)
    } else if secs < 31_536_000.0 {
        ("mo", 2_592_000.0)
    } else {
        ("y", 31_536_000.0)
    };
    format!("{}{unit}", (secs / per).floor() as i64)
}

/// A reset ask's chat whose cwd is only slashes. The PowerShell's
/// `Split-Path ... -Leaf` of the empty text left after `TrimEnd` fails to bind
/// its path: that stops the whole list where a try or `$ErrorActionPreference`
/// Stop is above it, and only leaves the folder name null where none is. The
/// caller decides; the list is not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CwdWithoutFolder;

/// Split-Path -Leaf of a folder: what follows its last slash of either kind;
/// none where nothing is left after the trailing slashes.
fn leaf(cwd: &str) -> Option<String> {
    let t = cwd.trim_end_matches(['\\', '/']);
    (!t.is_empty()).then(|| t.rsplit(['\\', '/']).next().unwrap_or("").to_string())
}

/// Format-ChatOverlayCutOff (src/overlay-data.ps1) for a chat the ask holds.
fn cut_off_words(a: &Value, now_ms: i64, wall: Wall) -> String {
    let why = s(a, "why");
    if eq(&why, "overloaded") {
        return "529 - waits for Claude".into();
    }
    if eq(&why, "restart") {
        return format!("cut off - {}", restart_cause(&s(a, "cause")));
    }
    let at = clock::reset_at(clock::ms_of(get(a, "resetsAt")), now_ms, wall);
    if at.is_empty() {
        "cut off - limit over".into()
    } else {
        format!("cut off - resets {at}")
    }
}

/// Get-ChatOverlayCutOffReset: when the limit resets, none for a 529 or a
/// restart, which have none.
fn cut_off_reset(a: &Value) -> Option<i64> {
    if is_in(&s(a, "why"), &["overloaded", "restart"]) {
        None
    } else {
        clock::ms_of(get(a, "resetsAt"))
    }
}

fn seen_key(id: &str) -> String {
    id.to_lowercase()
}

pub fn chat_list(input: &Input, wall: Wall) -> Result<List, CwdWithoutFolder> {
    let mut out = List::default();
    let mut seen: HashSet<String> = HashSet::new();
    for r in input.rows {
        if !clock::truthy(Some(r))
            || !is_in(&s(r, "kind"), &["session", "cutoff"])
            || !t(r, "sessionId")
        {
            continue;
        }
        let id = s(r, "sessionId");
        let path = if t(r, "path") {
            Some(s(r, "path"))
        } else {
            input
                .text
                .iter()
                .find(|(k, _)| eq(k, &id))
                .map(|(_, p)| p.clone())
        };
        let cut = eq(&s(r, "status"), "cutoff");
        let item = Item {
            key: format!("{}:{id}", s(r, "kind")),
            kind: if cut { "cutoff" } else { "open" },
            provider: "claude".into(),
            id: id.clone(),
            title: s(r, "title"),
            project: s(r, "project"),
            cwd: Some(s(r, "cwd")),
            path,
            state: s(r, "stateText"),
            status: s(r, "status"),
            live: eq(&s(r, "kind"), "session").then(|| s(r, "chat")),
            row: ItemRow::Snapshot,
        };
        seen.insert(seen_key(&id));
        if cut {
            out.cut_off.push(item);
        } else {
            out.open.push(item);
        }
    }
    // the reset ask's chats, read only with the rows off
    if input.rows_off {
        for a in input.ask_items {
            let id = s(a, "id");
            if id.is_empty() || seen.contains(&seen_key(&id)) {
                continue;
            }
            let words = cut_off_words(a, input.now_ms, wall);
            let cwd = s(a, "cwd");
            let folder = if cwd.is_empty() {
                String::new()
            } else {
                leaf(&cwd).ok_or(CwdWithoutFolder)?
            };
            let title = format_title(&s(a, "title"), 80);
            let path = s(a, "path");
            let row = json!({
                "key": format!("c:{id}"), "kind": "cutoff", "provider": "claude", "status": "cutoff",
                "chat": "cutoff", "rank": 0.5, "project": folder, "title": title, "prompt": null,
                "promptKind": null, "detail": words, "since": clock::ms_of(get(a, "at")),
                "sessionId": id, "pids": [], "cwd": cwd, "job": null, "order": 0,
                "stateText": words, "path": path, "where": "", "unread": false,
                "resetsAt": cut_off_reset(a),
            });
            out.cut_off.push(Item {
                key: format!("cutoff:{id}"),
                kind: "cutoff",
                provider: "claude".into(),
                id: id.clone(),
                title,
                project: folder,
                cwd: Some(cwd),
                path: Some(path),
                state: words,
                status: "cutoff".into(),
                live: None,
                row: ItemRow::Made(row),
            });
            seen.insert(seen_key(&id));
        }
    }
    // the index's chats, newest first as the pool has them
    let lowered = lower(input.search);
    let words: Vec<&str> = lowered.split_whitespace().collect();
    let max = if words.is_empty() { 30 } else { 50 };
    for x in input.pool {
        if out.recent.len() >= max {
            break;
        }
        if seen.contains(&seen_key(&x.id)) {
            continue;
        }
        let hay = lower(&x.title);
        if !words.iter().all(|w| hay.contains(w)) {
            continue;
        }
        let age = x
            .when_ms
            .map(|w| age_word((input.now_ms - w) as f64 / 1000.0));
        let state = match age {
            Some(a) => format!("{} {DOT} {a}", x.provider),
            None => x.provider.clone(),
        };
        // the shape the panel's Recent rows have (Update-ChatOverlayRecent)
        let row = json!({
            "key": format!("recent:{}", x.id), "kind": "recent", "provider": x.provider,
            "status": "recent", "rank": null, "project": "", "title": x.title,
            "sessionId": x.id, "stateText": state, "prompt": null,
        });
        out.recent.push(Item {
            key: format!("recent:{}", x.id),
            kind: "recent",
            provider: x.provider.clone(),
            id: x.id.clone(),
            title: x.title.clone(),
            project: String::new(),
            cwd: None,
            path: Some(x.path.clone()),
            state,
            status: "recent".into(),
            live: None,
            row: ItemRow::Made(row),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use chrono::{DateTime, NaiveDateTime, Utc};
    use serde_json::{Value, json};

    // The vector is written in UTC (Use-NvTimeZone 'UTC').
    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::<Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    fn item(i: &Item) -> Value {
        json!({
            "key": i.key, "kind": i.kind, "provider": i.provider, "id": i.id, "title": i.title,
            "project": i.project, "cwd": i.cwd, "path": i.path, "state": i.state,
            "status": i.status, "live": i.live,
            "row": match &i.row { ItemRow::Snapshot => json!("snapshot"), ItemRow::Made(v) => v.clone() },
        })
    }

    fn list_of(v: &[Item]) -> Value {
        Value::Array(v.iter().map(item).collect())
    }

    #[test]
    fn every_chat_items_case_says_what_powershell_said() {
        let n = testkit::check("chatItems", |input: &Value| -> Value {
            let now_ms = input["now"].as_i64().unwrap();
            let arr = |k: &str| input[k].as_array().cloned().unwrap_or_default();
            let text: Vec<(String, String)> = input["text"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                .collect();
            let pool: Vec<PoolChat> = arr("pool")
                .iter()
                .map(|p| PoolChat {
                    id: s(p, "id"),
                    provider: s(p, "provider"),
                    title: s(p, "title"),
                    path: s(p, "path"),
                    // an age the PowerShell turned into a time before Get-ChatAge read the clock
                    when_ms: p["ageSecs"]
                        .as_f64()
                        .map(|a| now_ms - (a * 1000.0).round() as i64),
                })
                .collect();
            let rows = arr("rows");
            let ask = arr("askItems");
            let Ok(got) = chat_list(
                &Input {
                    rows: &rows,
                    ask_items: &ask,
                    rows_off: input["rowsOff"].as_bool().unwrap(),
                    pool: &pool,
                    search: input["search"].as_str().unwrap_or(""),
                    text: &text,
                    now_ms,
                },
                &utc,
            ) else {
                return json!({ "throws": true });
            };
            json!({ "cutOff": list_of(&got.cut_off), "open": list_of(&got.open), "recent": list_of(&got.recent) })
        });
        assert!(n >= 95, "cases: {n}");
    }

    // Get-ChatAge's own thresholds, exact: the vector keeps 5 s from them
    // because PowerShell reads the clock itself.
    #[test]
    fn the_age_words_change_at_their_thresholds() {
        let at = |s: f64| age_word(s);
        assert_eq!(at(-1.0), "now");
        assert_eq!(at(59.999), "now");
        assert_eq!(at(60.0), "1m");
        assert_eq!(at(3599.9), "59m");
        assert_eq!(at(3600.0), "1h");
        assert_eq!(at(86399.0), "23h");
        assert_eq!(at(86400.0), "1d");
        assert_eq!(at(2_591_999.0), "29d");
        assert_eq!(at(2_592_000.0), "1mo");
        assert_eq!(at(31_535_999.0), "12mo");
        assert_eq!(at(31_536_000.0), "1y");
        assert_eq!(at(10.0 * 31_536_000.0 + 5.0), "10y");
    }

    #[test]
    fn a_leaf_is_what_follows_the_last_slash_of_either_kind() {
        assert_eq!(leaf("C:\\work\\proj\\").as_deref(), Some("proj"));
        assert_eq!(leaf("/home/me/proj//").as_deref(), Some("proj"));
        assert_eq!(leaf("C:/mixed\\sep/leaf").as_deref(), Some("leaf"));
        assert_eq!(leaf("proj").as_deref(), Some("proj"));
        assert_eq!(leaf("/"), None);
        assert_eq!(leaf("\\\\"), None);
    }
}
