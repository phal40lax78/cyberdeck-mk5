//! The header's notes: ports [Get-ChatOverlayNotes](src/overlay-data.ps1)
//! and the words it takes from [Format-ChatOverlayMemoryText](src/overlay-data.ps1),
//! [Format-ChatOverlayLeakText](src/overlay-data.ps1),
//! [Format-ChatqAskHead](src/queue.ps1), [Format-ChatqAskCount](src/queue.ps1)
//! and [Format-ChatOverlayReloadText](src/overlay-data.ps1). Pinned by
//! native/vectors/overlay-rows.json.

use crate::types::{Env, Row, wall_of_ms};
use crate::words::{clock_time, field, overlay_ms, ps_int, restart_cause, text};
use chatq_core::json::{eq_str, get, ieq, truthy};
use chatq_core::time::{Instant, Zone};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

/// `@($x)`: an array's items, or a lone value as one.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().collect(),
        Some(x) => vec![x],
    }
}

/// [Format-ChatOverlayMemoryText](src/overlay-data.ps1)
pub fn memory_text(m: &Value) -> String {
    let mut t = format!(
        "memory low: {}% used, {} GB left",
        ps_int(get(Some(m), "percent")),
        text(get(Some(m), "freeGB"))
    );
    let top: Vec<String> = items(get(Some(m), "top"))
        .into_iter()
        .filter(|x| truthy(Some(x)))
        .map(|x| text(Some(x)))
        .collect();
    if !top.is_empty() {
        t += &format!(" - most: {}", top.join(", "));
    }
    t
}

/// [Format-ChatOverlayLeakText](src/overlay-data.ps1)
pub fn leak_text(l: &Value) -> String {
    let p = ps_int(get(Some(l), "pid"));
    format!(
        "{} grew {} GB in {} min, now {} GB{} - it may be leaking",
        text(get(Some(l), "name")),
        text(get(Some(l), "grewGB")),
        ps_int(get(Some(l), "minutes")),
        text(get(Some(l), "nowGB")),
        if p != 0 {
            format!(" (pid {p})")
        } else {
            String::new()
        }
    )
}

/// [Format-ChatqAskHead](src/queue.ps1) of the header's ask, at `now`
/// (its own Get-Date). Its [Format-ChatOverlayAskAt](src/overlay-data.ps1)
/// says a reset past or ahead.
pub fn ask_head(ask: &Value, now: Instant, zone: Zone) -> String {
    let n = ps_int(get(Some(ask), "Count"));
    let r = ps_int(get(Some(ask), "Restart"));
    let at_v = get(Some(ask), "ResetsAt");
    let at = if truthy(at_v) {
        overlay_ms(at_v)
            .and_then(|ms| wall_of_ms(ms, zone))
            .map(|a| clock_time(a, zone.wall(now)))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let limit = if at.is_empty() {
        "limit over".to_string()
    } else {
        format!("limit over at {at}")
    };
    if r <= 0 {
        return limit;
    }
    let went = restart_cause(&text(get(Some(ask), "Cause")));
    if r >= n {
        return went.into();
    }
    format!("{limit}, and {went}")
}

/// [Format-ChatqAskCount](src/queue.ps1)
pub fn ask_count(ask: &Value) -> String {
    let n = ps_int(get(Some(ask), "Count"));
    let r = ps_int(get(Some(ask), "Restart"));
    let who = if r > 0 && r < n { "they" } else { "it" };
    format!("{n} chat{} {who} cut off", if n != 1 { "s" } else { "" })
}

/// [Format-ChatOverlayReloadText](src/overlay-data.ps1)
pub fn reload_text(r: &Value) -> String {
    let mut w = text(get(Some(r), "window"));
    if w.is_empty() {
        w = "a VS Code window".into();
    }
    let mut t = format!("{w} needs a reload");
    let say = text(get(Some(r), "say"));
    if !say.is_empty() {
        t += &format!(" - {say}");
    }
    t
}

/// [Get-ChatqUnknownStatusText](src/live-chats.ps1) over header.unknownState
/// (`{word, version}` per live chat with a word not known), its two lines.
fn state_text(found: &[&Value]) -> String {
    static UNSEEN: LazyLock<Regex> = LazyLock::new(|| {
        // past the BMP too: .NET sees each half of such a character as \p{C}
        Regex::new(r"[\p{C}\p{Zl}\p{Zp}\x{10000}-\x{10FFFF}]").expect("regex")
    });
    let clean = |v: Option<&Value>| -> String {
        UNSEEN.replace_all(&text(v), "").chars().take(24).collect()
    };
    let mut words: Vec<String> = Vec::new();
    let mut vers: Vec<String> = Vec::new();
    for f in found {
        let w = clean(get(Some(f), "word"));
        if !words.iter().any(|x| ieq(x, &w)) {
            words.push(w);
        }
        let v = clean(get(Some(f), "version"));
        if !v.is_empty() && !vers.iter().any(|x| ieq(x, &v)) {
            vers.push(v);
        }
    }
    let said: Vec<String> = words.iter().map(|w| format!("\"{w}\"")).collect();
    let by = if vers.is_empty() {
        String::new()
    } else {
        format!("Claude Code {}. ", vers.join(", "))
    };
    format!(
        "Claude Code says a chat is {}: not known here\nTaken as working, so nothing is sent into it by itself. {by}Update Cyberdeck.",
        said.join(", ")
    )
}

/// Get-ChatOverlayNotes over the header, in its order: memory, leaks, a
/// status word not known, the usage note (no kind), the watcher stopped or
/// the next prompt, the error, the reset ask, the reloads. `now` is the ask's own Get-Date.
pub fn notes(header: &Row, now: Instant, env: &Env) -> Vec<Value> {
    let mut out = Vec::new();
    let mem = field(header, "memory");
    if truthy(mem) {
        out.push(
            json!({ "text": memory_text(mem.expect("memory")), "tone": "warn", "kind": "memory" }),
        );
    }
    for l in items(field(header, "leaks")) {
        if truthy(Some(l)) {
            out.push(json!({ "text": leak_text(l), "tone": "warn", "kind": "leak" }));
        }
    }
    let odd: Vec<&Value> = items(field(header, "unknownState"))
        .into_iter()
        .filter(|x| truthy(Some(x)))
        .collect();
    if !odd.is_empty() {
        out.push(json!({ "text": state_text(&odd), "tone": "warn", "kind": "state" }));
    }
    let claude = items(field(header, "usage"))
        .into_iter()
        .any(|u| truthy(Some(u)) && eq_str(get(Some(u), "provider"), "Claude"));
    let why = field(header, "usageWhy");
    if !claude && truthy(why) {
        out.push(json!({ "text": format!("usage: {}", text(why)), "tone": "dim" }));
    }
    let next = field(header, "next");
    if eq_str(field(header, "watcher"), "stopped") {
        out.push(json!({ "text": "prompts queued, watcher stopped - chatqrun starts it", "tone": "warn" }));
    } else if truthy(next) {
        out.push(json!({ "text": format!("next queued prompt: {}", text(next)), "tone": "dim" }));
    }
    let err = field(header, "error");
    if truthy(err) {
        out.push(
            json!({ "text": format!("{} - data/logs/overlay.log", text(err)), "tone": "error" }),
        );
    }
    let ask = field(header, "ask");
    if truthy(ask) {
        let a = ask.expect("ask");
        out.push(json!({
            "text": format!("{} - {} can continue", ask_head(a, now, env.zone), ask_count(a)),
            "tone": "warn", "kind": "ask",
        }));
    }
    for r in items(field(header, "reload")) {
        if truthy(Some(r)) {
            out.push(json!({ "text": reload_text(r), "tone": "warn", "kind": "reload" }));
        }
    }
    out
}
