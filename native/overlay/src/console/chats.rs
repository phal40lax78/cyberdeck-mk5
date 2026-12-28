// The chats as a flat run of lines (K17, K18, K19, K23, K24, K27): the list a
// search shows, and with none the chats cut off, which the queue has as rows;
// the WPF console's `Update-ChatConsoleChats` sections - Cut off, Open in VS
// Code, Recent, each with its header, or one faint line where there is
// nothing - made from [model::chat_list]'s items and given to the window as
// the rows of one windowed list. Each line is one fixed height (view.rs), so
// the list draws only the lines in view; its keys are the lines' own, so a
// pass that changes nothing writes nothing and one that changes a line
// writes that line.
//
// Pure: what the snapshot, the pool, the search and the pick say goes in,
// the lines come out; the clock and the zone are given.
//
// A line also says which buttons it has (K20, K22, K25, K26): Continue or
// Don't continue, Open or Watch; the Cut off header
// has Continue all and Leave them. What a button does is acts.rs's; what it
// would do is its tooltip (K54), carried here.

use serde_json::{Value, json};
use slint::{Model, VecModel};

use super::model::ask_head::ask_words;
use super::model::chat_list::{Input, Item, ItemRow, PoolChat, chat_list};
use super::model::continue_tip::continue_tip;
use super::model::job_status::{Short, state_mark};
use super::model::leave_tip::leave_tip;
use super::model::select::{Chat, select_chats};
use super::tips;
use super::view::ChatRow;
use crate::clock::{self, Wall};
use crate::model::{
    self as nv, DOT, eq, format_row_clock, get, is_in, row_clock, row_openable, row_words, s,
};

/// What a line is: a section's header, a chat of the snapshot (a tile and its
/// clock), a chat of the index (a faint dot), or the line that stands for no
/// chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Head,
    Chat,
    Recent,
    Empty,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Head => "head",
            Kind::Chat => "chat",
            Kind::Recent => "recent",
            Kind::Empty => "empty",
        }
    }
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub kind: Kind,
    /// the chat's title; a header's words; the empty line's
    pub title: String,
    pub project: String,
    /// what the state says past the tile (Get-ChatOverlayRowWords)
    pub words: String,
    /// the words' colour: warn, cutoff, dim or faint
    pub tone: &'static str,
    /// `words` as a mark and a short figure, `words` their tooltip
    pub short: Short,
    /// the tile's five characters (Format-ChatOverlayRowClock)
    pub clock: String,
    /// the row's status: names the tile's colour
    pub status: String,
    pub unread: bool,
    /// which of `Built::items` it is, for a chat's line
    pub item: Option<usize>,
    /// the line's buttons by their words, "" for none: Continue or Don't
    /// continue (a cut-off chat's), Open or Watch; none deletes a chat
    pub go: &'static str,
    pub open: &'static str,
    /// what Continue queues, for the tooltip (K54); a header's is Continue
    /// all's, "" where the header has none
    pub tip: String,
    /// a Cut off header's Leave them tooltip, "" where there is no ask
    pub leave: String,
    /// Don't continue's tooltip, Open's or Watch's (K54)
    pub dont_tip: String,
    pub open_tip: &'static str,
}

impl Entry {
    fn line(key: &str, kind: Kind, title: String) -> Entry {
        Entry {
            key: key.into(),
            kind,
            title,
            project: String::new(),
            words: String::new(),
            tone: "dim",
            short: Short::default(),
            clock: String::new(),
            status: String::new(),
            unread: false,
            item: None,
            go: "",
            open: "",
            tip: String::new(),
            leave: String::new(),
            dont_tip: String::new(),
            open_tip: "",
        }
    }
}

/// The list made: the lines, and the items they stand for in the order the
/// three sections hold them (Continue all's order, later).
#[derive(Clone, Debug, Default)]
pub struct Built {
    pub entries: Vec<Entry>,
    pub items: Vec<Item>,
    /// the snapshot row's own `key` of each item ("" for a made one): what
    /// `pick` by a snapshot key finds
    pub row_keys: Vec<String>,
    /// the row of each item, the snapshot's or the one made for it: what an
    /// open acts on
    pub rows: Vec<Value>,
}

/// What the list is made from.
pub struct Ctx<'a> {
    pub rows: &'a [Value],
    /// `header.ask`, none for no ask
    pub ask: Option<&'a Value>,
    /// `overlay.cutOff` is off: the rows are not in the snapshot
    pub rows_off: bool,
    pub pool: &'a [PoolChat],
    pub search: &'a str,
    pub now_ms: i64,
    /// the index is not read yet: an empty list says so
    pub loading: bool,
    /// nothing is searched for: only the Cut off chats, and no line for none
    pub cut_only: bool,
    /// the N the watcher runs with (state.json's `slots`), 1 when unknown
    pub slots: u32,
}

/// What a search that finds nothing says: the index may be still to come.
pub fn empty_words(loading: bool) -> &'static str {
    if loading {
        "reading the chats..."
    } else {
        "no chat matches"
    }
}

/// The Cut off header's words after its count (K19): the ask's head and how
/// many can continue, then how many of the chats auto-continue will continue.
pub fn ask_says(ask: Option<&Value>, auto: usize, now_ms: i64, wall: Wall) -> String {
    let mut says = String::new();
    if let Some(a) = ask.filter(|a| clock::truthy(Some(a))) {
        let (head, _) = ask_words(a, now_ms, wall);
        says = format!(" {DOT} {head} - {} can continue", nv::n(a, "count"));
    }
    if auto > 0 {
        says.push_str(&format!(
            " {DOT} {auto} auto-continue{}",
            if auto == 1 { "s" } else { "" }
        ));
    }
    says
}

/// The mark of what `words` ([row_words]) say of `row`, and the words without
/// what the mark says for them; no mark for a Recent chat and for words that
/// say no state.
fn row_short(row: &Value, words: &str) -> Short {
    if words.is_empty() || eq(&s(row, "kind"), "recent") {
        return Short::default();
    }
    let status = s(row, "status").to_ascii_lowercase();
    let mut text = words.to_string();
    let mark = if status == "cutoff" {
        text = words
            .strip_prefix("cut off - ")
            .unwrap_or(words)
            .to_string();
        let queued = get(row, "auto").is_some_and(|a| is_in(&s(a, "state"), &["armed", "due"]));
        if queued { "again" } else { "cut" }
    } else {
        let job = get(row, "job").filter(|j| j.is_object());
        let (seq, state, eta) = job.map_or_else(Default::default, |j| {
            (s(j, "seq"), s(j, "state"), s(j, "eta"))
        });
        // the job's number and state alone: the mark says the state
        if job.is_some() {
            let plain = ["queued", "running", "needs you", state.as_str()];
            if plain.iter().any(|p| words == format!("#{seq} {p}")) {
                text = format!("#{seq}");
            } else if words == format!("#{seq} sends {eta}") {
                text = format!("#{seq} {eta}");
            }
        }
        match status.as_str() {
            // it waits for you, whatever its job does
            "waiting" | "needs-input" => "waiting",
            _ if job.is_some() => state_mark(&state),
            "busy" | "running" => "run",
            // a job's own tab alone, which says how the job ended
            _ => state_mark(&s(row, "ended")),
        }
    };
    Short { mark, text }
}

/// The chat's line (K23, K24): a snapshot or made row read as the panel's
/// Add-ChatOverlayRow reads it.
fn chat_entry(i: usize, item: &Item, row: &Value, c: &Ctx) -> Entry {
    let recent = eq(item.kind, "recent");
    let rank0 = get(row, "rank").and_then(Value::as_f64) == Some(0.0);
    let mut e = Entry::line(
        &item.key,
        if recent { Kind::Recent } else { Kind::Chat },
        item.title.clone(),
    );
    e.project = item.project.clone();
    e.words = row_words(row);
    e.short = row_short(row, &e.words);
    e.tone = if rank0 {
        "warn"
    } else if recent {
        "faint"
    } else if eq(&s(row, "status"), "cutoff") {
        "cutoff"
    } else {
        "dim"
    };
    if !recent {
        e.clock = format_row_clock(&row_clock(row), c.now_ms);
    }
    e.status = s(row, "status");
    e.unread = clock::truthy(get(row, "unread"));
    e.item = Some(i);
    // New-ChatConsoleChatItem: a continue auto-continue queued waits and is
    // taken back by Don't continue; any other cut-off chat has Continue
    if eq(item.kind, "cutoff") {
        let queued = get(row, "auto").is_some_and(|a| is_in(&s(a, "state"), &["armed", "due"]));
        if queued {
            e.go = "Don't continue";
            // after a 529 there is no reset to say, and the words differ
            let a = get(row, "auto");
            e.dont_tip = tips::dont_continue(
                &a.map(|a| s(a, "long")).unwrap_or_default(),
                a.is_some_and(|a| eq(&s(a, "cutWhy"), "overloaded")),
            );
        } else {
            e.go = "Continue";
            e.tip = format!(
                "{}, ahead of the prompts waiting",
                continue_tip(1, i64::from(restart_row(row)))
            );
        }
    }
    // Get-ChatOverlayChipActions: open, or watch where a queued prompt runs
    if row_openable(row) {
        let running = get(row, "job").is_some_and(|j| eq(&s(j, "state"), "running"));
        let ended = !nv::row_watch_job(row).is_empty();
        e.open = if running || ended { "Watch" } else { "Open" };
        e.open_tip = if !nv::row_terminal_pids(row).is_empty() {
            e.open = "Open";
            nv::TERMINAL_OPEN_TIP
        } else if running {
            tips::WATCH
        } else if ended {
            tips::WATCH_ENDED
        } else {
            tips::OPEN
        };
    }
    e
}

/// Whether a VS Code window's restart cut the chat off, not a limit: what
/// [PsInputs::from_snapshot](native/overlay/collect/src/cycle.rs) reads as
/// the cut-off's `Why`, `auto.cutWhy` where the row has auto, else its
/// `stop` (oom, crash and restart give `restart`).
pub fn restart_row(row: &Value) -> bool {
    match get(row, "auto").filter(|a| a.is_object()) {
        Some(a) => eq(&s(a, "cutWhy"), "restart"),
        None => is_in(&s(row, "stop"), &["oom", "crash", "restart"]),
    }
}

/// The chats of the reset ask while the Cut off rows are off (spec 4.1,
/// `Get-ChatConsoleChatItems`'s `$rowsOff` branch), as far as
/// `header.ask` tells them: it has each chat's key (`<id>_<stamp or limit
/// uuid>`, newest first) and the first five titles, no folder and no path - so
/// a chat made here has none, and no Open. What a chat's words say is the
/// ask's own: a restart's cause where every chat is one, else the ask's reset
/// (a 529's `overloaded` is not told apart). Continue and Leave them need
/// only the keys; the host's pass has the rest (D28).
fn ask_chats(ask: Option<&Value>) -> Vec<Value> {
    let Some(a) = ask.filter(|a| clock::truthy(Some(a))) else {
        return Vec::new();
    };
    let list = |k: &str| {
        get(a, k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (keys, titles) = (list("keys"), list("titles"));
    let all_restart = !keys.is_empty() && nv::n(a, "restart") >= keys.len() as i64;
    keys.iter()
        .enumerate()
        .filter_map(|(i, k)| {
            let id = k.as_str()?.split('_').next().filter(|id| !id.is_empty())?;
            let title = titles.get(i).and_then(Value::as_str).filter(|t| !t.is_empty());
            Some(json!({
                "id": id,
                "title": title.map_or_else(|| format!("chat {}", id.chars().take(8).collect::<String>()), str::to_string),
                "why": if all_restart { "restart" } else { "limit" },
                "cause": s(a, "cause"),
                "resetsAt": get(a, "resetsAt").cloned().unwrap_or(Value::Null),
                "cwd": "",
                "path": "",
            }))
        })
        .collect()
}

/// The list: Cut off, Open in VS Code, Recent, as Update-ChatConsoleChats
/// puts them, or Cut off alone while nothing is searched for. The search keeps the snapshot's chats by title and project
/// (K17, [select_chats]) and the index's by title ([chat_list]).
pub fn build(c: &Ctx, wall: Wall) -> Built {
    let ask_items = if c.rows_off {
        ask_chats(c.ask)
    } else {
        Vec::new()
    };
    let input = Input {
        rows: c.rows,
        ask_items: &ask_items,
        rows_off: c.rows_off,
        pool: c.pool,
        search: c.search,
        text: &[],
        now_ms: c.now_ms,
    };
    let list = chat_list(&input, wall).unwrap_or_default();
    let keep = |items: Vec<Item>| -> Vec<Item> {
        let chats: Vec<Option<Chat>> = items
            .iter()
            .map(|i| {
                Some(Chat {
                    title: i.title.clone(),
                    project: i.project.clone(),
                })
            })
            .collect();
        let at = select_chats(&chats, c.search, 0);
        items
            .into_iter()
            .enumerate()
            .filter_map(|(n, i)| at.contains(&n).then_some(i))
            .collect()
    };
    let cut = keep(list.cut_off);
    let open = keep(list.open);
    let recent = list.recent;

    // a snapshot item's row, by the key chat_list gave it: "<kind>:<session id>"
    let mut by_key: std::collections::HashMap<String, &Value> = std::collections::HashMap::new();
    for r in c.rows {
        by_key
            .entry(format!("{}:{}", s(r, "kind"), s(r, "sessionId")))
            .or_insert(r);
    }
    let auto = cut
        .iter()
        .filter(|i| match (&i.row, by_key.get(&i.key)) {
            (ItemRow::Snapshot, Some(r)) => {
                get(r, "auto").is_some_and(|a| is_in(&s(a, "state"), &["armed", "due"]))
            }
            _ => false,
        })
        .count();
    // Continue all's tooltip counts the chats a VS Code restart cut off
    let cut_n = cut.len() as i64;
    let restart_n = if c.rows_off {
        // the chats are the ask's, made here with no row to read a cause from
        c.ask.map_or(0, |a| nv::n(a, "restart")).min(cut_n)
    } else {
        cut.iter()
            .filter(|i| by_key.get(&i.key).is_some_and(|r| restart_row(r)))
            .count() as i64
    };

    let mut b = Built::default();
    let section = |b: &mut Built, key: &str, title: &str, more: &str, items: Vec<Item>| {
        if items.is_empty() {
            return;
        }
        b.entries.push(Entry::line(
            key,
            Kind::Head,
            format!("{title} ({}){more}", items.len()),
        ));
        for item in items {
            let i = b.items.len();
            let (row, row_key) = match &item.row {
                ItemRow::Snapshot => match by_key.get(&item.key) {
                    Some(r) => ((*r).clone(), s(r, "key")),
                    None => (Value::Null, String::new()),
                },
                ItemRow::Made(v) => (v.clone(), String::new()),
            };
            b.entries.push(chat_entry(i, &item, &row, c));
            b.items.push(item);
            b.row_keys.push(row_key);
            b.rows.push(row);
        }
    };
    let says = ask_says(c.ask, auto, c.now_ms, wall);
    section(&mut b, "head:cutoff", "Cut off", &says, cut);
    if !c.cut_only {
        section(&mut b, "head:open", "Open in VS Code", "", open);
        section(&mut b, "head:recent", "Recent", "", recent);
    }
    // Continue all, and beside it Leave them while the ask is pending
    if let Some(h) = b.entries.iter_mut().find(|e| e.key == "head:cutoff") {
        let runs = if c.slots >= chatq_core::board::NO_CAP {
            "the watcher runs one job per chat, all chats at once, so they go side by side"
                .to_string()
        } else if c.slots > 1 {
            format!(
                "the watcher runs up to {} jobs at once, one per chat, so they go side by side",
                c.slots
            )
        } else {
            "the watcher runs one job at a time, so they go one after another".to_string()
        };
        h.tip = format!(
            "{}, ahead of the prompts waiting - {runs}, in this list's order",
            continue_tip(cut_n, restart_n)
        );
        if let Some(a) = c.ask.filter(|a| clock::truthy(Some(a))) {
            h.leave = leave_tip(a).to_string();
        }
    }
    if b.items.is_empty() && !c.cut_only {
        b.entries.push(Entry::line(
            "empty",
            Kind::Empty,
            empty_words(c.loading).into(),
        ));
    }
    b
}

impl From<&Entry> for ChatRow {
    fn from(e: &Entry) -> ChatRow {
        ChatRow {
            key: e.key.as_str().into(),
            kind: e.kind.word().into(),
            title: e.title.as_str().into(),
            project: e.project.as_str().into(),
            words: e.words.as_str().into(),
            tone: e.tone.into(),
            mark: e.short.mark.into(),
            short: e.short.text.as_str().into(),
            clock: e.clock.as_str().into(),
            status: e.status.as_str().into(),
            unread: e.unread,
            go_label: e.go.into(),
            open_label: e.open.into(),
            // the header's: Continue all has a tip, Leave them one with the ask
            head_all: e.kind == Kind::Head && !e.tip.is_empty(),
            head_leave: !e.leave.is_empty(),
            go_tip: if e.go == "Continue" {
                e.tip.as_str()
            } else {
                e.dont_tip.as_str()
            }
            .into(),
            open_tip: e.open_tip.into(),
            all_tip: if e.kind == Kind::Head {
                e.tip.as_str().into()
            } else {
                Default::default()
            },
            leave_tip: e.leave.as_str().into(),
            cursor: false,
        }
    }
}

/// `rows` into the window's model: where the lines' keys are the ones there,
/// only the lines that changed are written (the list keeps its place); any
/// other, the whole of it.
pub fn fill(model: &VecModel<ChatRow>, rows: Vec<ChatRow>) {
    let same = model.row_count() == rows.len()
        && rows
            .iter()
            .enumerate()
            .all(|(i, r)| model.row_data(i).is_some_and(|m| m.key == r.key));
    if !same {
        model.set_vec(rows);
        return;
    }
    for (i, r) in rows.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&r) {
            model.set_row_data(i, r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, NaiveDateTime, Utc};
    use serde_json::json;

    const NOW: i64 = 1_800_000_000_000;

    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::<Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    fn row(kind: &str, id: &str, status: &str, title: &str, project: &str) -> Value {
        json!({ "key": format!("s:{id}"), "kind": kind, "sessionId": id, "status": status,
            "title": title, "project": project, "stateText": "waits", "since": NOW - 90_000,
            "cwd": "C:\\w", "chat": "vscode", "unread": id == "u" })
    }

    fn pool(n: usize) -> Vec<PoolChat> {
        (0..n)
            .map(|i| PoolChat {
                id: format!("r{i}"),
                provider: "claude".into(),
                title: format!("old chat {i}"),
                path: String::new(),
                when_ms: Some(NOW - 3 * 3_600_000 - i as i64),
            })
            .collect()
    }

    fn built(rows: &[Value], pool: &[PoolChat], search: &str, loading: bool) -> Built {
        build(
            &Ctx {
                rows,
                ask: None,
                rows_off: false,
                pool,
                search,
                now_ms: NOW,
                loading,
                cut_only: false,
                slots: 1,
            },
            &utc,
        )
    }

    #[test]
    fn the_sections_come_cut_off_then_open_then_recent_each_with_its_count() {
        let rows = [
            row("session", "a", "idle", "alpha", "proj"),
            row("cutoff", "b", "cutoff", "beta", "proj"),
        ];
        let b = built(&rows, &pool(2), "", false);
        let keys: Vec<&str> = b.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "head:cutoff",
                "cutoff:b",
                "head:open",
                "session:a",
                "head:recent",
                "recent:r0",
                "recent:r1"
            ]
        );
        let heads: Vec<&str> = b
            .entries
            .iter()
            .filter(|e| e.kind == Kind::Head)
            .map(|e| e.title.as_str())
            .collect();
        assert_eq!(heads, ["Cut off (1)", "Open in VS Code (1)", "Recent (2)"]);
        assert_eq!(b.row_keys, ["s:b", "s:a", "", ""]);
    }

    #[test]
    fn a_snapshot_chat_has_its_clock_and_words_and_a_recent_one_its_age_only() {
        let rows = [row("session", "u", "idle", "unread one", "proj")];
        let b = built(&rows, &pool(1), "", false);
        let chat = &b.entries[1];
        assert_eq!((chat.kind, chat.clock.as_str()), (Kind::Chat, " 0h01"));
        assert_eq!((chat.words.as_str(), chat.tone), ("waits", "dim"));
        assert!(chat.unread);
        let recent = &b.entries[3];
        assert_eq!((recent.kind, recent.clock.as_str()), (Kind::Recent, ""));
        assert_eq!(
            (recent.words.as_str(), recent.tone),
            ("claude \u{b7} 3h", "faint")
        );
    }

    #[test]
    fn the_search_keeps_a_chat_by_title_and_project_in_every_section() {
        let rows = [
            row("session", "a", "idle", "alpha", "needle"),
            row("session", "c", "idle", "gamma", "other"),
        ];
        let b = built(&rows, &pool(3), "needle", false);
        let keys: Vec<&str> = b.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["head:open", "session:a"]);
        let b = built(&rows, &pool(3), "OLD chat 2", false);
        let keys: Vec<&str> = b.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["head:recent", "recent:r2"]);
    }

    #[test]
    fn a_search_that_finds_nothing_says_so_or_that_the_chats_are_still_read() {
        let none = built(&[], &[], "zz", true);
        assert_eq!((none.entries.len(), none.entries[0].kind), (1, Kind::Empty));
        assert_eq!(none.entries[0].title, "reading the chats...");
        assert_eq!(
            built(&[], &[], "zz", false).entries[0].title,
            "no chat matches"
        );
    }

    /// With nothing searched for the queue has the room: the Cut off chats
    /// stand over it, and no line at all where there is none.
    #[test]
    fn with_no_search_only_the_cut_off_chats_are_listed() {
        let cut_only = |rows: &[Value]| {
            build(
                &Ctx {
                    rows,
                    ask: None,
                    rows_off: false,
                    pool: &pool(2),
                    search: "",
                    now_ms: NOW,
                    loading: true,
                    cut_only: true,
                    slots: 1,
                },
                &utc,
            )
            .entries
            .iter()
            .map(|e| e.key.clone())
            .collect::<Vec<_>>()
        };
        let open = row("session", "a", "idle", "alpha", "p");
        let cut = row("cutoff", "b", "cutoff", "beta", "p");
        assert_eq!(cut_only(&[open.clone(), cut]), ["head:cutoff", "cutoff:b"]);
        assert!(cut_only(&[open]).is_empty());
    }

    /// Continue all's tip says how they go: one after another at one slot,
    /// side by side at N (Update-ChatConsoleChats).
    #[test]
    fn continue_alls_tip_says_how_many_jobs_go_at_once() {
        let rows = [row("cutoff", "a", "cutoff", "alpha", "p")];
        let tip = |slots: u32| {
            build(
                &Ctx {
                    rows: &rows,
                    ask: None,
                    rows_off: false,
                    pool: &[],
                    search: "",
                    now_ms: NOW,
                    loading: false,
                    cut_only: false,
                    slots,
                },
                &utc,
            )
            .entries
            .iter()
            .find(|e| e.key == "head:cutoff")
            .map(|e| e.tip.clone())
            .unwrap()
        };
        assert!(tip(1).contains(
            ", ahead of the prompts waiting - the watcher runs one job at a time, so they go one after another, in this list's order"
        ));
        assert!(tip(3).contains(
            ", ahead of the prompts waiting - the watcher runs up to 3 jobs at once, one per chat, so they go side by side, in this list's order"
        ));
        assert!(tip(chatq_core::board::NO_CAP).contains(
            ", ahead of the prompts waiting - the watcher runs one job per chat, all chats at once, so they go side by side, in this list's order"
        ));
    }

    #[test]
    fn the_cut_off_header_says_the_ask_and_how_many_auto_continue() {
        let mut a = row("cutoff", "a", "cutoff", "alpha", "p");
        a["auto"] = json!({ "state": "armed" });
        let mut b = row("cutoff", "b", "cutoff", "beta", "p");
        b["auto"] = json!({ "state": "off" });
        let rows = [a, b];
        let ask = json!({ "count": 2, "resetsAt": null, "restart": 0, "keys": ["a", "b"] });
        let got = build(
            &Ctx {
                rows: &rows,
                ask: Some(&ask),
                rows_off: false,
                pool: &[],
                search: "",
                now_ms: NOW,
                loading: false,
                cut_only: false,
                slots: 1,
            },
            &utc,
        );
        assert_eq!(
            got.entries[0].title,
            "Cut off (2) \u{b7} limit over - 2 can continue \u{b7} 1 auto-continues"
        );
        assert_eq!(ask_says(None, 0, NOW, &utc), "");
        assert_eq!(ask_says(None, 3, NOW, &utc), " \u{b7} 3 auto-continue");
    }

    #[test]
    fn a_pass_that_changes_nothing_writes_nothing_and_a_new_line_the_whole_list() {
        let rows = [row("session", "a", "idle", "alpha", "p")];
        let one = built(&rows, &pool(1), "", false);
        let to_rows = |b: &Built| b.entries.iter().map(ChatRow::from).collect::<Vec<_>>();
        let model = VecModel::from(to_rows(&one));
        let mut busy = rows.clone();
        busy[0]["unread"] = json!(true);
        let again = built(&busy, &pool(1), "", false);
        fill(&model, to_rows(&again));
        assert!(model.row_data(1).unwrap().unread);
        assert!(!model.row_data(2).unwrap().unread);
        let more = built(&rows, &pool(2), "", false);
        fill(&model, to_rows(&more));
        assert_eq!(model.row_count(), more.entries.len());
    }

    const GUID: &str = "11111111-2222-3333-4444-555555555555";

    fn claude(kind: &str, id: &str, status: &str) -> Value {
        let mut r = row(kind, id, status, "title", "proj");
        r["provider"] = json!("claude");
        r
    }

    fn line<'a>(b: &'a Built, key: &str) -> &'a Entry {
        b.entries.iter().find(|e| e.key == key).unwrap()
    }

    #[test]
    fn a_rows_words_drop_what_its_mark_says() {
        let of = |row: Value, words: &str| {
            let short = row_short(&row, words);
            (short.mark, short.text)
        };
        let said = |mark: &'static str, text: &str| (mark, text.to_string());
        let mut cut = claude("cutoff", "a", "cutoff");
        assert_eq!(
            of(cut.clone(), "cut off - resets 14:30"),
            said("cut", "resets 14:30")
        );
        cut["auto"] = json!({ "state": "armed" });
        assert_eq!(
            of(cut, "cut off - continues 14:30"),
            said("again", "continues 14:30")
        );
        let mut r = claude("open", "a", "idle");
        r["job"] = json!({ "seq": 3, "state": "queued", "eta": "14:05" });
        assert_eq!(of(r.clone(), "#3 queued"), said("queued", "#3"));
        assert_eq!(of(r.clone(), "#3 sends 14:05"), said("queued", "#3 14:05"));
        // it asks, whatever its job does
        r["status"] = json!("waiting");
        assert_eq!(of(r, "needs you"), said("waiting", "needs you"));
        let busy = claude("open", "a", "busy");
        assert_eq!(of(busy, "busy 3m"), said("run", "busy 3m"));
        assert_eq!(of(claude("open", "a", "idle"), ""), said("", ""));
        assert_eq!(of(claude("recent", "a", "idle"), "2h"), said("", ""));
    }

    #[test]
    fn a_cut_off_chat_has_continue_and_one_auto_continue_queued_has_dont_continue() {
        let plain = claude("cutoff", "a", "cutoff");
        let mut queued = claude("cutoff", "b", "cutoff");
        queued["auto"] = json!({ "state": "due" });
        let mut restart = claude("cutoff", "c", "cutoff");
        restart["stop"] = json!("oom");
        let b = built(&[plain, queued, restart], &[], "", false);
        assert_eq!(line(&b, "cutoff:a").go, "Continue");
        assert_eq!(
            line(&b, "cutoff:a").tip,
            "Queue \"Continue from where you left off.\" for this chat, ahead of the prompts waiting"
        );
        assert_eq!(line(&b, "cutoff:b").go, "Don't continue");
        assert_eq!(line(&b, "cutoff:b").tip, "");
        // a restart's chat is told apart in the words, as the vector holds
        assert!(
            line(&b, "cutoff:c")
                .tip
                .contains("what the VS Code restart ended")
        );
        // not a cut-off chat: no Continue
        let open = built(&[claude("session", "d", "idle")], &[], "", false);
        assert_eq!(line(&open, "session:d").go, "");
    }

    #[test]
    fn the_header_has_continue_all_counting_the_restarts_and_leave_them_with_an_ask() {
        let mut restart = claude("cutoff", "a", "cutoff");
        restart["auto"] = json!({ "state": "off", "cutWhy": "restart" });
        let rows = [restart, claude("cutoff", "b", "cutoff")];
        let ask = json!({ "count": 2, "resetsAt": null, "restart": 1, "keys": ["a", "b"] });
        let with = build(
            &Ctx {
                rows: &rows,
                ask: Some(&ask),
                rows_off: false,
                pool: &[],
                search: "",
                now_ms: NOW,
                loading: false,
                cut_only: false,
                slots: 1,
            },
            &utc,
        );
        let head = line(&with, "head:cutoff");
        assert!(head.tip.starts_with("Queue \"Continue from where you left off.\" for each of them - for those a VS Code restart cut off"));
        assert!(head.tip.ends_with("in this list's order"));
        assert_eq!(head.leave, crate::model::ask_leave_tip(&ask));
        let none = built(&rows, &[], "", false);
        assert_eq!(line(&none, "head:cutoff").leave, "");
        assert!(ChatRow::from(line(&with, "head:cutoff")).head_leave);
        assert!(!ChatRow::from(line(&none, "head:cutoff")).head_leave);
        assert!(!ChatRow::from(line(&with, "cutoff:a")).head_all);
    }

    #[test]
    fn open_is_for_a_chat_with_a_folder_and_says_watch_where_a_prompt_runs() {
        let mut a = claude("session", GUID, "idle");
        a["sessionId"] = json!(GUID);
        a["key"] = json!(format!("s:{GUID}"));
        let mut w = a.clone();
        w["sessionId"] = json!("22222222-2222-3333-4444-555555555555");
        w["key"] = json!("s:w");
        w["job"] = json!({ "state": "running" });
        let b = built(&[a, w], &[], "", false);
        assert_eq!(b.entries[1].open, "Open");
        assert_eq!(b.entries[2].open, "Watch");
        // the test's plain rows are no GUID: nothing to open
        let plain = built(&[row("session", "x", "idle", "t", "p")], &[], "", false);
        assert_eq!(plain.entries[1].open, "");
    }

    #[test]
    fn another_providers_chat_has_open_only_where_a_terminal_runs_it() {
        let mut here = claude("session", GUID, "idle");
        here["provider"] = json!("codex");
        here["where"] = json!("terminal");
        here["pids"] = json!([4321]);
        let other = "22222222-2222-3333-4444-555555555555";
        let mut there = here.clone();
        there["where"] = json!("vscode");
        there["sessionId"] = json!(other);
        there["key"] = json!(format!("s:{other}"));
        let b = built(&[here, there], &[], "", false);
        let here = line(&b, &format!("session:{GUID}"));
        assert_eq!((here.open, here.open_tip), ("Open", nv::TERMINAL_OPEN_TIP));
        assert_eq!(line(&b, &format!("session:{other}")).open, "");
    }

    /// K54: a line's buttons carry their tips into the window's row - the
    /// words of the panel (tips.rs holds them), Continue's own for Continue,
    /// the 529 or limit one for Don't continue, the header's for its two.
    #[test]
    fn a_lines_buttons_carry_their_tips_into_its_row() {
        let plain = claude("cutoff", "a", "cutoff");
        let mut queued = claude("cutoff", "b", "cutoff");
        queued["auto"] = json!({ "state": "due" });
        let mut idle = claude("session", GUID, "idle");
        idle["sessionId"] = json!(GUID);
        let b = built(&[plain, queued, idle], &[], "", false);

        let go = ChatRow::from(line(&b, "cutoff:a"));
        assert_eq!(go.go_tip.as_str(), line(&b, "cutoff:a").tip);
        let dont = ChatRow::from(line(&b, "cutoff:b"));
        assert_eq!(dont.go_label.as_str(), "Don't continue");
        assert_eq!(dont.go_tip.as_str(), line(&b, "cutoff:b").dont_tip);
        assert!(!dont.go_tip.is_empty());

        let chat = ChatRow::from(line(&b, &format!("session:{GUID}")));
        assert_eq!(chat.open_tip.as_str(), tips::OPEN);
        // a button the line does not have has no tip either
        let none = ChatRow::from(line(&b, "cutoff:a"));
        assert_eq!(none.open_tip.as_str(), "");
        assert_eq!(none.all_tip.as_str(), "");

        let head = ChatRow::from(line(&b, "head:cutoff"));
        assert_eq!(head.all_tip.as_str(), line(&b, "head:cutoff").tip);
        assert!(head.all_tip.starts_with("Queue \"Continue from where"));
    }

    /// With the rows off the snapshot has no Cut off chats, and the ask's keys
    /// and titles make them (spec 4.1): the section, Continue all and Leave
    /// them are there, each chat Continue-able and with no Open.
    #[test]
    fn with_the_rows_off_the_asks_chats_make_the_cut_off_section() {
        let ask = json!({ "count": 3, "resetsAt": null, "restart": 3, "cause": "oom",
            "keys": ["aaa-1_100", "bbb-2_uuid", "ccc-3_300"], "titles": ["alpha", "beta"] });
        let got = build(
            &Ctx {
                rows: &[row("session", "open1", "busy", "an open one", "Mk5")],
                ask: Some(&ask),
                rows_off: true,
                pool: &[],
                search: "",
                now_ms: NOW,
                loading: false,
                cut_only: false,
                slots: 1,
            },
            &utc,
        );
        let keys: Vec<&str> = got.entries.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "head:cutoff",
                "cutoff:aaa-1",
                "cutoff:bbb-2",
                "cutoff:ccc-3",
                "head:open",
                "session:open1"
            ]
        );
        assert_eq!(line(&got, "cutoff:aaa-1").title, "alpha");
        assert_eq!(
            line(&got, "cutoff:ccc-3").title,
            "chat ccc-3",
            "past the five titles"
        );
        assert_eq!(line(&got, "cutoff:aaa-1").go, "Continue");
        assert_eq!(line(&got, "cutoff:aaa-1").open, "", "no folder, no Open");
        assert!(line(&got, "cutoff:aaa-1").words.contains("cut off"));
        let head = line(&got, "head:cutoff");
        assert!(!head.leave.is_empty(), "Leave them");
        // all three are the restart's: the tip says what the restart ended
        assert!(
            head.tip.contains("what the VS Code restart ended"),
            "{}",
            head.tip
        );
        assert!(head.title.starts_with("Cut off (3)"));
        // the rows on: the ask adds nothing to the snapshot's own
        let on = build(
            &Ctx {
                rows_off: false,
                rows: &[],
                ask: Some(&ask),
                pool: &[],
                search: "",
                now_ms: NOW,
                loading: false,
                cut_only: false,
                slots: 1,
            },
            &utc,
        );
        assert!(on.items.is_empty());
    }
}
