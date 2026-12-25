//! `chat_board` and `usage`: the overlay's last
//! snapshot, `data/overlay.json`, as the panel shows it. The server fetches
//! nothing, so the snapshot says how old it is and whether the overlay that
//! wrote it is still running.

use crate::text::{cut_of, from_ms, pick, string_of};
use chatq_core::fsx::read_json;
use chatq_core::json::{get, to_ps_string};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant};
use chatq_overlay_collect::sys::procs;
use serde_json::{Map, Value, json};

/// A snapshot older than this is not live, whatever its pid says
/// (the overlay writes one every 2 s).
const LIVE_SECONDS: i64 = 60;

/// How much of a chat's last prompt a row carries.
const PROMPT_CHARS: usize = 300;

/// The overlay snapshot as the two tools read it.
struct Loaded {
    /// the file's object; none where the overlay has never run
    doc: Option<Value>,
    /// `snapshot` of the answer
    snapshot: Value,
    note: Option<String>,
}

/// Whether a process by this pid is running: it has a start. A handle
/// someone holds keeps an exited one openable, so this can say yes for one
/// that has gone; `procs::exited`, still uncommitted work in the collector
/// when this was written, is the check to add once it lands.
pub fn pid_alive(pid: u32) -> bool {
    procs::start_of(pid).is_some()
}

/// The snapshot's own account of itself: `at`, `ageSeconds`, `overlayRunning`
/// and the overlay's `version`, and the note a reader needs when it is not a
/// live snapshot of this schema. Err where the file is there but is no
/// snapshot.
fn load(paths: &Paths, now: Instant, alive: &dyn Fn(u32) -> bool) -> Result<Loaded, String> {
    let file = paths.overlay();
    if !file.exists() {
        return Ok(Loaded {
            doc: None,
            snapshot: json!({ "at": null, "ageSeconds": null, "overlayRunning": false, "version": null }),
            note: Some(
                "No board yet: the overlay has never run. Start it with chatoverlay.".into(),
            ),
        });
    }
    let doc = match read_json(&file, Flavour::Desktop) {
        Some(v) if v.is_object() => v,
        _ => {
            return Err("data/overlay.json exists but cannot be read: it is not a snapshot".into());
        }
    };
    let at_ms = doc.get("at").and_then(Value::as_i64);
    let age = at_ms.map(|a| ((now.timestamp_millis() - a) / 1000).max(0));
    let pid = doc
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok());
    let running = pid.is_some_and(alive) && age.is_some_and(|a| a < LIVE_SECONDS);
    let at = from_ms(doc.get("at"));
    let mut notes = Vec::new();
    let schema = to_ps_string(doc.get("schema"));
    if schema != "1" {
        let shown = if schema.is_empty() { "none" } else { &schema };
        notes.push(format!(
            "The overlay is a newer version (snapshot schema {shown}); the fields are read as far as they match."
        ));
    }
    if !running {
        let when = at.as_str().unwrap_or("an unknown time");
        notes.push(format!(
            "The overlay is not running; this board is from {when}. Start it with chatoverlay."
        ));
    }
    Ok(Loaded {
        snapshot: json!({
            "at": at,
            "ageSeconds": age,
            "overlayRunning": running,
            "version": string_of(doc.get("version")),
        }),
        doc: Some(doc),
        note: (!notes.is_empty()).then(|| notes.join(" ")),
    })
}

/// `header.usage` as 4.2 lists it.
fn usage_list(doc: Option<&Value>) -> Value {
    let list = get(get(doc, "header"), "usage").and_then(Value::as_array);
    Value::Array(
        list.into_iter()
            .flatten()
            .map(|u| {
                let windows = get(Some(u), "windows").and_then(Value::as_array);
                json!({
                    "provider": pick(Some(u), "provider"),
                    "source": pick(Some(u), "source"),
                    "readAt": from_ms(get(Some(u), "at")),
                    "stale": pick(Some(u), "stale"),
                    "why": pick(Some(u), "why"),
                    "windows": windows.into_iter().flatten().map(|w| json!({
                        "label": pick(Some(w), "label"),
                        "percent": pick(Some(w), "percent"),
                        "resetsAt": from_ms(get(Some(w), "resetsAt")),
                        "limited": pick(Some(w), "limited"),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

/// One row of the snapshot as 4.1 lists a chat: the fields it names, each
/// null where the row has none.
fn chat_of(row: &Value) -> Value {
    let r = Some(row);
    json!({
        "kind": pick(r, "kind"),
        "provider": pick(r, "provider"),
        "project": pick(r, "project"),
        "title": pick(r, "title"),
        "state": pick(r, "status"),
        "stateText": pick(r, "stateText"),
        "since": from_ms(get(r, "since")),
        "where": pick(r, "where"),
        "sessionId": pick(r, "sessionId"),
        "cwd": pick(r, "cwd"),
        "lastPrompt": cut_of(get(r, "prompt"), PROMPT_CHARS),
        "job": pick(r, "job"),
        "unread": pick(r, "unread"),
    })
}

/// The eight counts the answer names, each null where the snapshot has none.
fn counts_of(doc: Option<&Value>) -> Value {
    let counts = get(doc, "counts");
    let mut m = Map::new();
    for k in [
        "waiting",
        "busy",
        "idle",
        "running",
        "queued",
        "needsInput",
        "cutOff",
        "unread",
    ] {
        m.insert(k.into(), pick(counts, k));
    }
    Value::Object(m)
}

/// Puts `note` where the answers have it, last.
fn with_note(mut out: Value, note: Option<String>) -> Value {
    if let (Some(n), Some(m)) = (note, out.as_object_mut()) {
        m.insert("note".into(), Value::String(n));
    }
    out
}

/// `chat_board`.
pub fn chat_board(paths: &Paths, now: Instant) -> Result<Value, String> {
    chat_board_with(paths, now, &pid_alive)
}

/// [chat_board] with the test of a pid given.
pub fn chat_board_with(
    paths: &Paths,
    now: Instant,
    alive: &dyn Fn(u32) -> bool,
) -> Result<Value, String> {
    let l = load(paths, now, alive)?;
    let doc = l.doc.as_ref();
    let chats: Vec<Value> = get(doc, "rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        // a VS Code task is a row of the panel, not a chat
        .filter(|r| get(Some(r), "kind").and_then(Value::as_str) != Some("task"))
        .map(chat_of)
        .collect();
    let out = json!({
        "snapshot": l.snapshot,
        "counts": counts_of(doc),
        "watcher": pick(get(doc, "header"), "watcher"),
        "usage": usage_list(doc),
        "chats": chats,
    });
    Ok(with_note(out, l.note))
}

/// `usage`.
pub fn usage(paths: &Paths, now: Instant) -> Result<Value, String> {
    usage_with(paths, now, &pid_alive)
}

/// [usage] with the test of a pid given.
pub fn usage_with(
    paths: &Paths,
    now: Instant,
    alive: &dyn Fn(u32) -> bool,
) -> Result<Value, String> {
    let l = load(paths, now, alive)?;
    let doc = l.doc.as_ref();
    let out = json!({
        "snapshot": l.snapshot,
        "usage": usage_list(doc),
        "why": pick(get(doc, "header"), "usageWhy"),
    });
    Ok(with_note(out, l.note))
}
