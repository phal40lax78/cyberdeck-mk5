//! The auto scan's settings: [Get-ChatqAutoConfig](src/auto-continue.ps1)
//! (`autoContinue` of config.json and data/auto-continue.json),
//! [Test-ChatqAutoWanted](src/auto-continue.ps1),
//! [Test-ChatqAutoHeldElsewhere](src/auto-continue.ps1) and
//! [Update-ChatqAutoState](src/auto-continue.ps1). The overlay collector's
//! `autostate` and `actions::update_auto` call them. A thrown cast is an Err,
//! and the scan's
//! `auto-continue: ` error.

use crate::config::read_config;
use crate::fsx::{self, read_json};
use crate::jobs::ps_int;
use crate::json::{self, get, ieq, to_pretty, to_ps_string, truthy};
use crate::live::types::{CiMap, Entry, raw_text};
use crate::paths::Paths;
use crate::time::{Flavour, Zone, date_of_in, stamp_utc};
use chrono::NaiveDateTime;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

// ---------------------------------------------------------------- config

/// One of `Chats`: a chat set to always or never. `auto` as the file wrote it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatPref {
    pub auto: String,
    pub at: String,
    pub title: String,
}

/// One of `Streak`: auto-continues in a row that failed, and the cut-off
/// the last one left (None for the bare number, the older shape).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Streak {
    pub n: i64,
    pub uuid: Option<String>,
}

/// [Get-ChatqAutoConfig](src/auto-continue.ps1)'s object.
#[derive(Clone, Debug, Default)]
pub struct AutoConfig {
    /// `Mode`: `on`, `ask` or `off`
    pub mode: &'static str,
    /// `On`
    pub on: bool,
    /// `Since`, as local wall-clock time
    pub since: Option<NaiveDateTime>,
    pub chats: CiMap<ChatPref>,
    pub streak: CiMap<Streak>,
    pub noticed: bool,
    pub told: bool,
    /// `Exists`: data/auto-continue.json held something
    pub exists: bool,
}

impl AutoConfig {
    /// What [Get-ChatqAutoRowStates](src/auto-continue.ps1) runs on with
    /// nothing for the automatic mode to do: the mode and `Since` kept,
    /// the switch off, no chat and no streak.
    pub fn idle(&self) -> AutoConfig {
        AutoConfig {
            mode: self.mode,
            on: false,
            since: self.since,
            ..AutoConfig::default()
        }
    }
}

fn cast_error(v: &Value) -> String {
    format!(
        "Cannot convert value \"{}\" to type \"System.Int32\".",
        to_ps_string(Some(v))
    )
}

pub(super) fn int_of(v: Option<&Value>, fl: Flavour) -> Option<i64> {
    ps_int(v, fl).map(i64::from)
}

pub fn read_auto(
    cfg_path: &Path,
    auto_path: &Path,
    fl: Flavour,
    zone: Zone,
) -> Result<AutoConfig, String> {
    let cfg = read_config(cfg_path, fl);
    let mode = auto_continue(&cfg, fl)
        .ok_or_else(|| "Cannot convert the autoContinue value to a string.".to_string())?;
    let st = read_json(auto_path, fl);
    let field = |n: &str| get(st.as_ref(), n);
    let mut chats = CiMap::new();
    if let Some(Value::Object(m)) = field("chats") {
        for (name, v) in m {
            let a = raw_text(get(Some(v), "auto"));
            if ieq(&a, "always") || ieq(&a, "never") {
                chats.insert(
                    name.clone(),
                    ChatPref {
                        auto: a,
                        at: raw_text(get(Some(v), "at")),
                        title: raw_text(get(Some(v), "title")),
                    },
                );
            }
        }
    }
    let mut streak = CiMap::new();
    if let Some(Value::Object(m)) = field("streak") {
        for (name, v) in m {
            // a bare number (or a bool, a ValueType too) is the older
            // shape; { n, uuid } says which cut-off the last failure left
            if matches!(v, Value::Number(_) | Value::Bool(_)) {
                let n = int_of(Some(v), fl).ok_or_else(|| cast_error(v))?;
                streak.insert(name.clone(), Streak { n, uuid: None });
            } else if truthy(Some(v)) {
                let nv = get(Some(v), "n");
                let n = int_of(nv, fl).ok_or_else(|| cast_error(nv.unwrap_or(&Value::Null)))?;
                let u = raw_text(get(Some(v), "uuid"));
                streak.insert(
                    name.clone(),
                    Streak {
                        n,
                        uuid: (!u.is_empty()).then_some(u),
                    },
                );
            }
        }
    }
    Ok(AutoConfig {
        mode,
        on: mode == "on",
        since: date_of_in(field("since"), fl, zone).map(|t| zone.wall(t)),
        chats,
        streak,
        noticed: truthy(field("noticed")),
        told: truthy(field("told")),
        exists: truthy(st.as_ref()),
    })
}
/// [Test-ChatqAutoWanted](src/auto-continue.ps1): the switch on, or one chat
/// set to always.
pub fn wanted(c: &AutoConfig) -> bool {
    c.on || c.chats.values().any(|p| ieq(&p.auto, "always"))
}

// ---------------------------------------------------------------- held

/// [Test-ChatqAutoHeldElsewhere](src/auto-continue.ps1): the chat held by a
/// process that is not a VS Code panel's. An empty entrypoint counts as held.
pub fn held_elsewhere(sid: &str, live: &[Entry]) -> bool {
    live.iter().any(|e| {
        ieq(&e.session_id, sid)
            && !((e.kind.is_empty() || ieq(&e.kind, "interactive"))
                && ieq(&e.entrypoint, "claude-vscode"))
    })
}
/// What a PowerShell pipeline makes of a value it outputs: a list of one
/// is its item, more stay a list, and a list of none is no output at all
/// (None) - which `[int]`, `[double]` and `[bool]` read as `$null`, but
/// `[string]` turns into `$null`, not "", so a method called on it
/// throws. `& $get` outputs `$o.$n`, and Get-ChatField `return`s it, so
/// both hand on this.
fn unrolled(v: &Value) -> Option<Value> {
    match v {
        Value::Array(a) if a.is_empty() => None,
        Value::Array(a) if a.len() == 1 => Some(a[0].clone()),
        v => Some(v.clone()),
    }
}
/// `$w = $text.ToLowerInvariant()` and `$w -in $words`: `$w` when it is one
/// of them. `-in` compares case-blind, which only matters on 5.1, whose
/// lowering leaves the Kelvin sign as it is: `DAR<Kelvin>` lowers to
/// `dar<Kelvin>`, which is `dark` to `-in`, and is what the theme then
/// holds. `İ` lowers to no plain `i` and `ſ` matches no `s` in either.
fn one_of(text: &str, words: &[&str], fl: Flavour) -> Option<String> {
    let w = lower_invariant(text, fl);
    words.contains(&w.to_lowercase().as_str()).then_some(w)
}
/// `Get-ChatField $Cfg $name`: a missing member is `$null`, a list of none
/// no output (None, on which `([string]$v).Trim()` throws).
fn top_field(cfg: &Value, name: &str) -> Option<Value> {
    json::get(Some(cfg), name).map_or(Some(Value::Null), unrolled)
}

/// [Get-ChatqAutoContinue](src/queue.ps1): a bool is ask (true) or off;
/// else the text trimmed and lowercased: off and false are off, on is on,
/// anything else (missing too) is ask. None where it throws.
pub fn auto_continue(cfg: &Value, fl: Flavour) -> Option<&'static str> {
    let v = top_field(cfg, "autoContinue")?;
    if let Value::Bool(b) = v {
        return Some(if b { "ask" } else { "off" });
    }
    let w = json::to_ps_string(Some(&v));
    Some(if one_of(w.trim(), &["off", "false"], fl).is_some() {
        "off"
    } else if one_of(w.trim(), &["on"], fl).is_some() {
        "on"
    } else {
        "ask"
    })
}

/// `.ToLowerInvariant()`: pwsh 7's ICU lowers the Kelvin sign to `k`, 5.1's
/// NLS leaves it. Other characters differ too, but none that could lower to
/// a word [one_of] looks for.
fn lower_invariant(s: &str, fl: Flavour) -> String {
    match fl {
        Flavour::Core => s.to_lowercase(),
        Flavour::Desktop => s
            .split('\u{212A}')
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join("\u{212A}"),
    }
}

// ---------------------------------------------------------------- write

/// Update-ChatqAutoState: data/auto-continue.json read again under its lock,
/// `change`d and written whole, as Save-ChatqAutoState writes it.
pub fn update_auto(
    paths: &Paths,
    fl: Flavour,
    zone: Zone,
    change: impl FnOnce(&mut AutoConfig),
) -> Result<(), String> {
    let _held = fsx::lock_for(&paths.auto_lock(), Duration::from_secs(3))
        .ok_or_else(|| "data/auto-continue.lock is held by another process".to_string())?;
    let mut st = read_auto(&paths.config(), &paths.auto_state(), fl, zone)?;
    change(&mut st);
    let by_name = |a: &&str, b: &&str| a.to_lowercase().cmp(&b.to_lowercase());
    let mut names: Vec<&str> = st.chats.keys().collect();
    names.sort_by(by_name);
    let mut chats = serde_json::Map::new();
    for k in names {
        if let Some(x) = st.chats.get(k) {
            chats.insert(
                k.to_string(),
                json!({ "auto": x.auto, "at": x.at, "title": x.title }),
            );
        }
    }
    let mut names: Vec<&str> = st.streak.keys().collect();
    names.sort_by(by_name);
    let mut streak = serde_json::Map::new();
    for k in names {
        if let Some(x) = st.streak.get(k) {
            streak.insert(k.to_string(), json!({ "n": x.n, "uuid": x.uuid }));
        }
    }
    let since = st.since.map_or(Value::Null, |w| {
        Value::String(stamp_utc(zone.instant_of(&w)))
    });
    let o = json!({
        "v": 1, "since": since, "noticed": st.noticed, "told": st.told,
        "chats": chats, "streak": streak,
    });
    fsx::save_text(&paths.auto_state(), &to_pretty(&o)).map_err(|e| e.to_string())
}
