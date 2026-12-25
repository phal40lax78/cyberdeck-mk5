// Switches (docs/maintenance-spec.md 12.7, 4.3, step 7.1): a plugin, an MCP
// server or a hook of the user scope turned off and on again, `setup switch
// <kind> <name> on|off`. Plan first, as every write is: the plan names each
// step and answers a `planId` over what it read; a run plans again and
// refuses with `changed` when the id differs, and only then writes.
//
//   plugin  `claude plugin enable|disable <id> --scope user`. Its off state is
//           the plugin's own `enabled` flag, which `claude-plugins.json` already
//           carries, so no file of ours. Chat Manager's own plugins (chatq-*) are
//           not switched here: Check and the Token saver own them.
//   mcp     off: the server's JSON is kept in `data/setup/mcp-off.json`, then
//           `claude mcp remove <name> --scope user` takes it out of
//           `~/.claude.json`; on: `claude mcp add-json <name> - --scope user`
//           puts it back from that file. Never an edit of `~/.claude.json`: the
//           program writes its own state.
//   hook    a settings edit. `~/.claude/settings.json` is copied into
//           `data/backups/settings-<stamp>/` first, then the one entry is cut out
//           of (or put into) the raw text, so every other byte of the file
//           stays: keys, their order, the layout. The hook is kept in
//           `data/setup/hooks-off.json`. A file that is not valid JSON is
//           refused, never repaired; so is an edit that does not come out as
//           planned (the result is read again and compared with the same
//           change made to the parsed file).
//
// Skills are not switched: see [parse].
//
// Export carries the two off-files (`chat-manager/hooks-off.json`,
// `chat-manager/mcp-off.json`) and Import merges them into this PC's by entry,
// this PC's kept ([export_off], [merge_off]). User scope only: a project's
// servers and hooks stay with the project.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use super::backups::{self, Backup, State, Was};
use super::export::{Mode, Stamp};
use super::import::{clear_read_only, link_in_way, set_read_only};
use super::jsonc::{self, Kind, Node};
use super::{merge, secrets};
use crate::maint::env::Env;
use crate::maint::out::{self, Sink};
use crate::maint::run::{Cmd, Ran, Runner};

/// The off-files' `format`.
pub const FORMAT: u64 = 1;

/// What a switch tells of when it reaches chats (spec 12.7, 7.2).
pub const SAY: &str = "New chats have it; chats open now after Reload Window.";

/// What a hook's key starts with ([HookId::key]).
const KEY: &str = "key:";

/// `<root>\data\setup\hooks-off.json`
pub fn hooks_off_path(env: &Env) -> PathBuf {
    env.setup_dir().join("hooks-off.json")
}

/// `<root>\data\setup\mcp-off.json`
pub fn mcp_off_path(env: &Env) -> PathBuf {
    env.setup_dir().join("mcp-off.json")
}

/// What a switch is asked: the kind (`plugin`, `mcp`, `hook`), the name (a
/// plugin's id, a server's name, a hook's [HookId::name]) and the state wanted.
#[derive(Clone, Copy, Debug)]
pub struct Want<'a> {
    pub kind: &'a str,
    pub name: &'a str,
    pub on: bool,
}

// ---- a hook's name -----------------------------------------------------------

/// One hook of a settings file: its event, the matcher of its group (`""` for
/// none) and the hook object itself. Its name, for a switch, is that as JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct HookId {
    pub event: String,
    pub matcher: String,
    pub hook: Value,
}

impl HookId {
    pub fn name(&self) -> String {
        json!({"event": self.event, "matcher": self.matcher, "hook": self.hook}).to_string()
    }

    pub fn parse(name: &str) -> Result<HookId, String> {
        serde_json::from_str::<Value>(name)
            .ok()
            .and_then(|v| HookId::of(&v))
            .ok_or_else(|| {
                "a hook is named by its JSON: {\"event\":...,\"matcher\":...,\"hook\":{...}}"
                    .to_string()
            })
    }

    /// From a name's JSON or an off-file's entry; a scope, when it has one,
    /// must be `user`.
    fn of(v: &Value) -> Option<HookId> {
        if v.get("scope")
            .and_then(Value::as_str)
            .is_some_and(|s| s != "user")
        {
            return None;
        }
        let event = v.get("event")?.as_str().filter(|e| !e.is_empty())?;
        let hook = v.get("hook").filter(|h| h.is_object())?;
        Some(HookId {
            event: event.to_string(),
            matcher: v
                .get("matcher")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            hook: hook.clone(),
        })
    }

    fn entry(&self) -> Value {
        json!({"scope": "user", "event": self.event, "matcher": self.matcher, "hook": self.hook})
    }

    /// A name the Setup page can hand over with no command in it: `key:` and
    /// the first 16 hex of SHA-256 over [HookId::name]. A switch finds the hook
    /// again by it ([hook_by_key]) in settings.json or the off-file.
    pub fn key(&self) -> String {
        let mut h = chatq_core::fsx::sha256_hex(self.name().as_bytes());
        h.truncate(16);
        format!("{KEY}{h}")
    }

    /// What a person reads of it, no command in it.
    pub fn label(&self) -> String {
        if self.matcher.is_empty() {
            self.event.clone()
        } else {
            format!("{} {}", self.event, self.matcher)
        }
    }
}

// ---- the off-files -----------------------------------------------------------

/// An off-file as it is: its text (None when it is not there) and its
/// document, with the list `key` (`hooks` or `servers`) filled in when absent.
pub struct Off {
    pub text: Option<String>,
    pub doc: Value,
}

fn empty_doc(key: &str) -> Value {
    if key == "hooks" {
        json!({"format": FORMAT, "hooks": []})
    } else {
        json!({"format": FORMAT, "servers": {}})
    }
}

/// An off-file's text as a document, or why it is not one (the words go after
/// its path).
pub fn parse_off(text: &str, key: &str) -> Result<Value, String> {
    let mut v: Value = serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(text))
        .map_err(|_| "is not valid JSON; repair or delete it, then try again".to_string())?;
    if !v.is_object() {
        return Err("is not a JSON object; repair or delete it, then try again".into());
    }
    if v.get("format").and_then(Value::as_u64).unwrap_or(FORMAT) > FORMAT {
        return Err("was made by a newer Chat Manager".into());
    }
    let fits = match v.get(key) {
        None => true,
        Some(l) if key == "hooks" => l.is_array(),
        Some(l) => l.is_object(),
    };
    if !fits {
        return Err(format!(
            "has a {key} that is not a list of the shape it should have; repair or delete it, then try again"
        ));
    }
    if v.get(key).is_none() {
        v[key] = empty_doc(key)[key].clone();
    }
    Ok(v)
}

pub fn read_off(path: &Path, key: &str) -> Result<Off, String> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Off {
                text: None,
                doc: empty_doc(key),
            });
        }
        Err(e) => return Err(format!("{} could not be read: {e}", path.display())),
    };
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("{} is not text; repair or delete it", path.display()))?;
    let doc = parse_off(&text, key).map_err(|why| format!("{} {why}", path.display()))?;
    Ok(Off {
        text: Some(text),
        doc,
    })
}

/// The text an off-file is written as.
pub fn off_text(doc: &Value) -> String {
    chatq_core::json::to_pretty(doc) + "\n"
}

fn hooks_of(doc: &Value) -> Vec<&Value> {
    doc.get("hooks")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

/// `theirs` merged into `mine` by entry (a hook by its event, matcher and
/// hook; a server by its name), this PC's kept; the merged document and what
/// was added, one word each. An entry that is not one is left out.
pub fn merge_off(mine: &Value, theirs: &Value, key: &str) -> (Value, Vec<String>) {
    let mut out = mine.clone();
    let mut added = Vec::new();
    if key == "hooks" {
        let have: Vec<HookId> = hooks_of(mine).into_iter().filter_map(HookId::of).collect();
        let mut list = hooks_of(mine).into_iter().cloned().collect::<Vec<_>>();
        for e in hooks_of(theirs) {
            if let Some(id) = HookId::of(e)
                && !have.contains(&id)
                && !list.iter().filter_map(HookId::of).any(|h| h == id)
            {
                added.push(id.label());
                list.push(id.entry());
            }
        }
        out["hooks"] = Value::Array(list);
    } else {
        let their = theirs.get("servers").and_then(Value::as_object);
        if let Some(servers) = out.get_mut("servers").and_then(Value::as_object_mut) {
            for (name, e) in their.into_iter().flatten() {
                if servers.contains_key(name) || !e.get("json").is_some_and(Value::is_object) {
                    continue;
                }
                servers.insert(
                    name.clone(),
                    json!({"scope": "user", "json": e["json"].clone()}),
                );
                added.push(name.clone());
            }
        }
    }
    (out, added)
}

/// An off-file of a zip: its bytes with the old home rewritten as this one
/// (spec 5.2.6, when the two differ), then read.
pub fn from_zip(bytes: &[u8], key: &str, homes: Option<(&str, &str)>) -> Result<Value, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "is not text".to_string())?;
    match homes {
        Some((old, new)) => parse_off(&merge::rewrite_home(text, old, new).0, key),
        None => parse_off(text, key),
    }
}

/// What Export carries of the two off-files.
#[derive(Default)]
pub struct OffOut {
    pub hooks: Option<Value>,
    pub mcp: Option<Value>,
    /// `(path in the zip, what was taken out)`
    pub stripped: Vec<(String, String)>,
    pub notes: Vec<String>,
}

/// `chat-manager/hooks-off.json` and `chat-manager/mcp-off.json` (spec 12.7):
/// a file with entries goes in; one with none, or one that cannot be read, is
/// left out with a note. A server's secrets are taken out as for
/// `claude-mcp.json` (spec 5.1.6), and a string with a secret's shape in either
/// file is redacted.
pub fn export_off(env: &Env) -> OffOut {
    let mut o = OffOut::default();
    match read_off(&hooks_off_path(env), "hooks") {
        Ok(off) => {
            let mut doc = off.doc;
            if !hooks_of(&doc).is_empty() {
                let mut whats = Vec::new();
                secrets::redact_strings(&mut doc, "", &mut whats);
                for w in whats {
                    o.stripped.push(("chat-manager/hooks-off.json".into(), w));
                }
                o.hooks = Some(doc);
            }
        }
        Err(e) => o.notes.push(format!(
            "{e}; chat-manager/hooks-off.json is not in the export"
        )),
    }
    match read_off(&mcp_off_path(env), "servers") {
        Ok(off) => {
            let mut doc = off.doc;
            let mut whats = Vec::new();
            if let Some(servers) = doc.get_mut("servers").and_then(Value::as_object_mut) {
                for (name, e) in servers.iter_mut() {
                    if let Some(s) = e.get_mut("json") {
                        secrets::strip_mcp_server(name, s, &mut whats);
                    }
                }
            }
            secrets::redact_strings(&mut doc, "", &mut whats);
            for w in whats {
                o.stripped.push(("chat-manager/mcp-off.json".into(), w));
            }
            if doc["servers"].as_object().is_some_and(|s| !s.is_empty()) {
                o.mcp = Some(doc);
            }
        }
        Err(e) => o.notes.push(format!(
            "{e}; chat-manager/mcp-off.json is not in the export"
        )),
    }
    o
}

// ---- edits on raw text ---------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Seg {
    Key(String),
    Idx(usize),
}

fn key(k: &str) -> Seg {
    Seg::Key(k.to_string())
}

/// One change to a JSON document, made twice: on the raw text, so every other
/// byte stays, and on the parsed value, which the text's result must equal.
#[derive(Debug)]
enum Op {
    Remove(Vec<Seg>),
    Insert {
        into: Vec<Seg>,
        /// the member's name for an object; None appends to an array
        key: Option<String>,
        value: Value,
    },
}

fn value_at_mut<'a>(v: &'a mut Value, trail: &[Seg]) -> Option<&'a mut Value> {
    let mut cur = v;
    for s in trail {
        cur = match s {
            Seg::Key(k) => cur.get_mut(k.as_str())?,
            Seg::Idx(i) => cur.get_mut(*i)?,
        };
    }
    Some(cur)
}

fn apply_value(v: &mut Value, op: &Op) -> Option<()> {
    match op {
        Op::Remove(trail) => {
            let (last, parent) = trail.split_last()?;
            match (last, value_at_mut(v, parent)?) {
                (Seg::Key(k), Value::Object(o)) => {
                    o.shift_remove(k.as_str())?;
                }
                (Seg::Idx(i), Value::Array(a)) if *i < a.len() => {
                    a.remove(*i);
                }
                _ => return None,
            }
        }
        Op::Insert { into, key, value } => match (key, value_at_mut(v, into)?) {
            (Some(k), Value::Object(o)) => {
                o.insert(k.clone(), value.clone());
            }
            (None, Value::Array(a)) => a.push(value.clone()),
            _ => return None,
        },
    }
    Some(())
}

fn node_at<'a>(root: &'a Node, trail: &[Seg]) -> Option<&'a Node> {
    let mut n = root;
    for s in trail {
        n = match (s, &n.kind) {
            (Seg::Key(k), Kind::Obj(_)) => n.get(k)?,
            (Seg::Idx(i), Kind::Arr(items)) => items.get(*i)?,
            _ => return None,
        };
    }
    Some(n)
}

/// The span of each member or item of a container.
fn child_spans(n: &Node) -> Vec<(usize, usize)> {
    match &n.kind {
        Kind::Obj(m) => m.iter().map(|m| (m.start, m.value.end)).collect(),
        Kind::Arr(a) => a.iter().map(|i| (i.start, i.end)).collect(),
        _ => Vec::new(),
    }
}

fn child_index(n: &Node, seg: &Seg) -> Option<usize> {
    match (seg, &n.kind) {
        (Seg::Key(k), Kind::Obj(m)) => m.iter().position(|m| m.key == *k),
        (Seg::Idx(i), Kind::Arr(a)) if *i < a.len() => Some(*i),
        _ => None,
    }
}

/// The whitespace that starts the line `at` is on.
fn line_indent(text: &str, at: usize) -> &str {
    let from = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let rest = &text[from..];
    &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()]
}

/// A member or an item as it is written in a container whose children stand
/// `indent` in: pretty when the container is, one line when it is.
fn child_text(key: Option<&str>, value: &Value, indent: &str, multi: bool, nl: &str) -> String {
    let body = if multi {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    }
    .unwrap_or_default()
    .replace('\n', &format!("{nl}{indent}"));
    match key {
        Some(k) => format!("{}: {body}", serde_json::to_string(k).unwrap_or_default()),
        None => body,
    }
}

/// `text` with `op` made on it: a child cut out with its comma and the space
/// before it (the interior emptied when it was the only one), or a child put
/// after the last with the same lead as the first has. None when the text is
/// not as the op needs it.
fn edit_text(text: &str, op: &Op) -> Option<String> {
    let root = jsonc::parse(text)?;
    let edit = match op {
        Op::Remove(trail) => {
            let (last, parent) = trail.split_last()?;
            let p = node_at(&root, parent)?;
            let i = child_index(p, last)?;
            let spans = child_spans(p);
            if spans.len() == 1 {
                (p.start + 1, p.end - 1, String::new())
            } else if i + 1 < spans.len() {
                (spans[i].0, spans[i + 1].0, String::new())
            } else {
                (spans[i - 1].1, spans[i].1, String::new())
            }
        }
        Op::Insert { into, key, value } => {
            let c = node_at(&root, into)?;
            match (&c.kind, key) {
                (Kind::Obj(_), Some(_)) | (Kind::Arr(_), None) => {}
                _ => return None,
            }
            let spans = child_spans(c);
            let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
            if let (Some(&(first, _)), Some(&(_, end))) = (spans.first(), spans.last()) {
                let lead = &text[c.start + 1..first];
                let lines = lead.contains('\n');
                let indent = if lines {
                    lead.rsplit('\n').next().unwrap_or("")
                } else {
                    ""
                };
                // an object put among objects written on one line is written so too
                let last = match &c.kind {
                    Kind::Arr(items) => items.last(),
                    _ => None,
                };
                let one_line = last.is_some_and(|n| {
                    matches!(n.kind, Kind::Obj(_) | Kind::Arr(_))
                        && !text[n.start..n.end].contains('\n')
                });
                let multi = lines && !one_line;
                let child = child_text(key.as_deref(), value, indent, multi, nl);
                (end, end, format!(",{lead}{child}"))
            } else {
                let base = line_indent(text, c.start);
                let multi = text.trim_end().contains('\n');
                let unit = if text.contains("\n\t") { "\t" } else { "  " };
                let inner = format!("{base}{unit}");
                let child = child_text(key.as_deref(), value, &inner, multi, nl);
                if multi {
                    (
                        c.start + 1,
                        c.end - 1,
                        format!("{nl}{inner}{child}{nl}{base}"),
                    )
                } else {
                    (c.start + 1, c.end - 1, child)
                }
            }
        }
    };
    Some(jsonc::apply(text, vec![edit]))
}

/// `edit_text`, and proof it came out as planned: the result is JSON and
/// equals the parsed `before` with the same op made on it. Err is the
/// refusal's words; nothing was written.
fn edited(text: &str, before: &Value, op: &Op) -> Result<String, String> {
    let refuse =
        || "The edit could not be made safely, so settings.json was not changed.".to_string();
    let new = edit_text(text, op).ok_or_else(refuse)?;
    let mut expect = before.clone();
    apply_value(&mut expect, op).ok_or_else(refuse)?;
    let got: Value =
        serde_json::from_str(new.strip_prefix('\u{feff}').unwrap_or(&new)).map_err(|_| refuse())?;
    if got == expect {
        Ok(new)
    } else {
        Err(refuse())
    }
}

// ---- where a hook is in settings.json ------------------------------------------

fn matcher_of(group: &Value) -> &str {
    group.get("matcher").and_then(Value::as_str).unwrap_or("")
}

/// What to cut out to take the hook out, and no more: the hook, or its group
/// when it was the group's only one, or the event when that group was its only
/// one (an event with no group is no event). The `hooks` object stays.
fn find_hook(settings: &Value, id: &HookId) -> Option<Vec<Seg>> {
    let groups = settings.get("hooks")?.get(id.event.as_str())?.as_array()?;
    for (gi, g) in groups.iter().enumerate() {
        if matcher_of(g) != id.matcher {
            continue;
        }
        let Some(hs) = g.get("hooks").and_then(Value::as_array) else {
            continue;
        };
        let Some(hi) = hs.iter().position(|h| *h == id.hook) else {
            continue;
        };
        let mut t = vec![key("hooks"), key(&id.event)];
        if hs.len() > 1 {
            t.extend([Seg::Idx(gi), key("hooks"), Seg::Idx(hi)]);
        } else if groups.len() > 1 {
            t.push(Seg::Idx(gi));
        }
        return Some(t);
    }
    None
}

/// How many times the hook is in the file: a switch off cuts one, so a second
/// would stay on while the page says off, and a switch on puts one back.
fn count_hook(settings: &Value, id: &HookId) -> usize {
    let groups = settings
        .get("hooks")
        .and_then(|h| h.get(id.event.as_str()))
        .and_then(Value::as_array);
    groups
        .into_iter()
        .flatten()
        .filter(|g| matcher_of(g) == id.matcher)
        .filter_map(|g| g.get("hooks").and_then(Value::as_array))
        .flatten()
        .filter(|h| **h == id.hook)
        .count()
}

/// Whether a string of the entry is what Export put where a secret was
/// ([secrets::MARK]): switched on, it would be run or sent as it is.
fn holds_mark(v: &Value) -> bool {
    match v {
        Value::String(s) => s.contains(secrets::MARK),
        Value::Array(a) => a.iter().any(holds_mark),
        Value::Object(m) => m.values().any(holds_mark),
        _ => false,
    }
}

fn removed_words(what: &str, path: &Path) -> String {
    format!(
        "{what} holds {}, where Export took out a secret; put the real value into {}, then switch it on.",
        secrets::MARK,
        path.display()
    )
}

/// The op that puts the hook back: into its group when the event has one with
/// its matcher, else as a group of its own, else under an event of its own,
/// else under a `hooks` of its own. Err when the file's `hooks` is not the
/// shape Claude Code reads.
fn put_hook(settings: &Value, id: &HookId) -> Result<Op, String> {
    let mut group = json!({"hooks": [id.hook]});
    if !id.matcher.is_empty() {
        group = json!({"matcher": id.matcher, "hooks": [id.hook]});
    }
    if !settings.is_object() {
        return Err("settings.json is not a JSON object, so it is not edited.".into());
    }
    let bad = || {
        format!(
            "settings.json's hooks.{} is not a list, so it is not edited.",
            id.event
        )
    };
    Ok(match settings.get("hooks") {
        None => Op::Insert {
            into: vec![],
            key: Some("hooks".into()),
            value: json!({ id.event.as_str(): [group] }),
        },
        Some(Value::Object(h)) => match h.get(&id.event) {
            None => Op::Insert {
                into: vec![key("hooks")],
                key: Some(id.event.clone()),
                value: json!([group]),
            },
            Some(Value::Array(groups)) => {
                match groups.iter().position(|g| {
                    matcher_of(g) == id.matcher && g.get("hooks").is_some_and(Value::is_array)
                }) {
                    Some(gi) => Op::Insert {
                        into: vec![key("hooks"), key(&id.event), Seg::Idx(gi), key("hooks")],
                        key: None,
                        value: id.hook.clone(),
                    },
                    None => Op::Insert {
                        into: vec![key("hooks"), key(&id.event)],
                        key: None,
                        value: group,
                    },
                }
            }
            Some(_) => return Err(bad()),
        },
        Some(_) => {
            return Err("settings.json's hooks is not an object, so it is not edited.".into());
        }
    })
}

// ---- what the Setup page lists to switch ------------------------------------------

/// The hooks of a settings document, in its order: one per hook object of each
/// group of each event.
pub fn hooks_in(settings: &Value) -> Vec<HookId> {
    let mut out = Vec::new();
    for (event, groups) in settings
        .get("hooks")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        for g in groups.as_array().into_iter().flatten() {
            for h in g
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|h| h.is_object())
            {
                out.push(HookId {
                    event: event.clone(),
                    matcher: matcher_of(g).to_string(),
                    hook: h.clone(),
                });
            }
        }
    }
    out
}

/// The hooks the user switched off, from `data/setup/hooks-off.json`.
pub fn hooks_off(env: &Env) -> Result<Vec<HookId>, String> {
    let off = read_off(&hooks_off_path(env), "hooks")?;
    Ok(hooks_of(&off.doc)
        .into_iter()
        .filter_map(HookId::of)
        .collect())
}

/// The servers the user switched off, with the JSON kept for each, from
/// `data/setup/mcp-off.json`.
pub fn servers_off(env: &Env) -> Result<Vec<(String, Value)>, String> {
    let off = read_off(&mcp_off_path(env), "servers")?;
    Ok(off.doc["servers"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, e)| {
            Some((
                name.clone(),
                e.get("json").filter(|j| j.is_object())?.clone(),
            ))
        })
        .collect())
}

/// The hook a [HookId::key] names: in settings.json first, else in the
/// off-file.
fn hook_by_key(settings: &Value, off: &Value, key: &str) -> Option<HookId> {
    hooks_in(settings)
        .into_iter()
        .chain(hooks_of(off).into_iter().filter_map(HookId::of))
        .find(|h| h.key() == key)
}

// ---- the plan ----------------------------------------------------------------

/// A file to be written by a switch: what it held (None: not there) and what
/// it will hold.
struct Put {
    path: PathBuf,
    old: Option<String>,
    new: String,
}

enum Act {
    /// the thing is as wanted already
    Nothing(String),
    Plugin(Cmd),
    /// the server's off-file, and the `claude mcp` command (None: the server
    /// is in `~/.claude.json` already, and only its stale entry goes)
    Mcp {
        cmd: Option<Cmd>,
        off: Put,
    },
    /// the settings.json edit (None: the hook is in it already) and the
    /// off-file
    Hook {
        settings: Option<Put>,
        off: Put,
    },
}

struct Planned {
    kind: &'static str,
    name: String,
    /// what a person reads of it: the name, or for a hook its event and matcher
    label: String,
    on: bool,
    act: Act,
    rows: Vec<Value>,
    /// what the plan read, for its id
    now: Value,
}

/// The words for a kind that is not switched, and for a skill why not.
// Deferred: DEFERRED.md "Setup view: switching skills off"
const SKILLS: &str = "Skills are shown, not switched: whether `claude plugin disable <name>@skills-dir` turns a skill off has not been verified.";

fn parse(kind: &str) -> Result<&'static str, String> {
    match kind {
        "plugin" => Ok("plugin"),
        "mcp" => Ok("mcp"),
        "hook" => Ok("hook"),
        "skill" | "skills" => Err(SKILLS.into()),
        other => Err(format!(
            "\"{other}\" is not something to switch; it is a plugin, an mcp server or a hook."
        )),
    }
}

fn state_word(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn row_run(cmd: &Cmd) -> Value {
    json!({"action": "run", "what": cmd.line()})
}

fn row_write(path: &Path, what: &str) -> Value {
    json!({"action": "write", "target": path.to_string_lossy(), "what": what})
}

fn put_of(path: PathBuf, old: Option<String>, doc: &Value) -> Put {
    Put {
        path,
        old,
        new: off_text(doc),
    }
}

/// Chat Manager's own plugins (chatq-*): Check and the Token saver switch
/// those, not this.
pub fn own_plugin(id: &str) -> bool {
    id.starts_with("chatq-") || id.ends_with("@chatq-local")
}

fn plan_plugin(runner: &dyn Runner, name: &str, on: bool) -> Result<Planned, String> {
    if name.is_empty() || name.starts_with('-') {
        return Err("that is not a plugin id".into());
    }
    if own_plugin(name) {
        return Err(format!(
            "{name} is Chat Manager's own: Check and the Token saver switch it, not this."
        ));
    }
    if runner.find("claude").is_none() {
        return Err("claude was not found on PATH".into());
    }
    let ran = runner
        .run(&Cmd::new("claude", &["plugin", "list", "--json"]).timeout(Duration::from_secs(60)))
        .map_err(|e| format!("claude could not be run: {e}"))?;
    let list = Some(&ran)
        .filter(|r| r.ok())
        .and_then(|r| super::plugins::list_of(&r.stdout, "plugins"))
        .ok_or("claude's plugin list could not be read")?;
    let p = list
        .iter()
        .find(|p| super::plugins::plugin_id(p) == Some(name))
        .ok_or_else(|| format!("{name} is not an installed plugin"))?;
    if p.get("scope")
        .and_then(Value::as_str)
        .is_some_and(|s| s != "user")
    {
        return Err(format!(
            "{name} is installed at a scope that is not the user's; project and local plugins stay with their project."
        ));
    }
    let enabled = p.get("enabled").and_then(Value::as_bool) != Some(false);
    let verb = if on { "enable" } else { "disable" };
    let cmd = Cmd::new("claude", &["plugin", verb, name, "--scope", "user"])
        .timeout(Duration::from_secs(60));
    let (act, rows) = if enabled == on {
        (
            Act::Nothing(format!(
                "{name} is {} already.",
                if on { "enabled" } else { "disabled" }
            )),
            vec![json!({"action": "nothing to do", "what": "it is so already"})],
        )
    } else {
        let rows = vec![row_run(&cmd)];
        (Act::Plugin(cmd), rows)
    };
    Ok(Planned {
        kind: "plugin",
        name: name.to_string(),
        label: name.to_string(),
        on,
        act,
        rows,
        now: json!({"enabled": enabled, "version": p.get("version")}),
    })
}

fn live_servers(env: &Env) -> Result<serde_json::Map<String, Value>, String> {
    let path = env.claude_json();
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(format!("{} could not be read: {e}", path.display())),
    };
    let v: Value = serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
        .map_err(|_| {
            format!(
                "{} is not valid JSON, so it is not read. Repair it, then try again.",
                path.display()
            )
        })?;
    Ok(v.get("mcpServers")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default())
}

fn plan_mcp(env: &Env, runner: &dyn Runner, name: &str, on: bool) -> Result<Planned, String> {
    if name.is_empty() || name.starts_with('-') {
        return Err("that is not a server name".into());
    }
    let live = live_servers(env)?;
    let path = mcp_off_path(env);
    let off = read_off(&path, "servers")?;
    let kept = off.doc["servers"]
        .get(name)
        .and_then(|e| e.get("json"))
        .cloned();
    let now = json!({
        "live": live.get(name).map(|s| chatq_core::fsx::sha256_hex(s.to_string().as_bytes())),
        "off": State::of(&path).map(|s| s.json()),
        "kept": kept.is_some(),
    });
    let mk = |act: Act, rows: Vec<Value>| Planned {
        kind: "mcp",
        name: name.to_string(),
        label: name.to_string(),
        on,
        act,
        rows,
        now: now.clone(),
    };
    let claude = |need: bool| {
        if need && runner.find("claude").is_none() {
            Err("claude was not found on PATH".to_string())
        } else {
            Ok(())
        }
    };
    if !on {
        let Some(server) = live.get(name) else {
            return if kept.is_some() {
                Ok(mk(
                    Act::Nothing(format!("{name} is off already.")),
                    vec![json!({"action": "nothing to do", "what": "it is off already"})],
                ))
            } else {
                Err(format!(
                    "{name} is not a user-scope server of ~/.claude.json; project and local servers stay with their project."
                ))
            };
        };
        claude(true)?;
        let mut doc = off.doc.clone();
        doc["servers"][name] = json!({"scope": "user", "json": server});
        let cmd = Cmd::new("claude", &["mcp", "remove", name, "--scope", "user"])
            .timeout(Duration::from_secs(60));
        let rows = vec![
            row_write(&path, "keeps the server's JSON, to add it back"),
            row_run(&cmd),
        ];
        let act = Act::Mcp {
            cmd: Some(cmd),
            off: put_of(path, off.text, &doc),
        };
        return Ok(mk(act, rows));
    }
    let Some(server) = kept else {
        return if live.contains_key(name) {
            Ok(mk(
                Act::Nothing(format!("{name} is on already.")),
                vec![json!({"action": "nothing to do", "what": "it is on already"})],
            ))
        } else {
            Err(format!(
                "{name} is not in the list of servers switched off."
            ))
        };
    };
    let mut doc = off.doc.clone();
    if let Some(s) = doc.get_mut("servers").and_then(Value::as_object_mut) {
        s.shift_remove(name);
    }
    let mut rows = Vec::new();
    let cmd = if live.contains_key(name) {
        None
    } else {
        if holds_mark(&server) {
            return Err(removed_words(&format!("The {name} server"), &path));
        }
        claude(true)?;
        let c = Cmd::new("claude", &["mcp", "add-json", name, "-", "--scope", "user"])
            .stdin(&server.to_string())
            .timeout(Duration::from_secs(120));
        rows.push(row_run(&c));
        Some(c)
    };
    rows.push(row_write(
        &path,
        "takes the server out of the list switched off",
    ));
    let act = Act::Mcp {
        cmd,
        off: put_of(path, off.text, &doc),
    };
    Ok(mk(act, rows))
}

/// settings.json as it is: its text (None when it is not there) and its value.
struct Settings {
    path: PathBuf,
    text: Option<String>,
    value: Value,
}

fn read_settings(env: &Env) -> Result<Settings, String> {
    let path = env.claude.join("settings.json");
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Settings {
                path,
                text: None,
                value: json!({}),
            });
        }
        Err(e) => return Err(format!("{} could not be read: {e}", path.display())),
    };
    let not_json = || {
        format!(
            "{} is not valid JSON, so it is not edited. Repair it, then try again.",
            path.display()
        )
    };
    let text = String::from_utf8(bytes).map_err(|_| not_json())?;
    let value: Value = serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text))
        .map_err(|_| not_json())?;
    if !value.is_object() {
        return Err(not_json());
    }
    Ok(Settings {
        path,
        text: Some(text),
        value,
    })
}

fn plan_hook(env: &Env, stamp: &Stamp, name: &str, on: bool) -> Result<Planned, String> {
    // a name is the hook's JSON, or the key the Setup page hands over
    let parsed = match name.starts_with(KEY) {
        true => None,
        false => Some(HookId::parse(name)?),
    };
    let st = read_settings(env)?;
    let opath = hooks_off_path(env);
    let off = read_off(&opath, "hooks")?;
    let id = match parsed {
        Some(id) => id,
        None => hook_by_key(&st.value, &off.doc, name)
            .ok_or("that hook is in neither settings.json nor the list switched off any more")?,
    };
    let in_off = hooks_of(&off.doc)
        .into_iter()
        .any(|e| HookId::of(e).as_ref() == Some(&id));
    let backup = env
        .backups_dir()
        .join(format!("settings-{}", backups::stamp_name(&stamp.made)));
    let now = json!({
        "settings": State::of(&st.path).map(|s| s.json()),
        "off": State::of(&opath).map(|s| s.json()),
        "kept": in_off,
    });
    let mk = |act: Act, rows: Vec<Value>| Planned {
        kind: "hook",
        name: name.to_string(),
        label: id.label(),
        on,
        act,
        rows,
        now: now.clone(),
    };
    let nothing = |what: &str| {
        mk(
            Act::Nothing(format!("{} is {what} already.", id.label())),
            vec![json!({"action": "nothing to do", "what": format!("it is {what} already")})],
        )
    };
    let found = find_hook(&st.value, &id);
    let existing = st.text.is_some();
    let copy_row = json!({"action": "copy", "target": st.path.to_string_lossy(), "to": backup.to_string_lossy()});

    // the off-file as it will be
    let mut doc = off.doc.clone();
    if let Some(list) = doc.get_mut("hooks").and_then(Value::as_array_mut) {
        let same = |e: &Value| HookId::of(e).as_ref() == Some(&id);
        if on {
            list.retain(|e| !same(e));
        } else if !list.iter().any(same) {
            list.push(id.entry());
        }
    }
    let off_put = put_of(opath.clone(), off.text.clone(), &doc);

    if !on {
        let Some(trail) = found else {
            return if in_off {
                Ok(nothing("off"))
            } else {
                Err(format!(
                    "{} is not in {}, user scope.",
                    id.label(),
                    st.path.display()
                ))
            };
        };
        if count_hook(&st.value, &id) > 1 {
            return Err(format!(
                "{} is in {} more than once; take the copies out by hand but one, then switch it off.",
                id.label(),
                st.path.display()
            ));
        }
        let text = st.text.as_deref().unwrap_or_default();
        let new = edited(text, &st.value, &Op::Remove(trail))?;
        let rows = vec![
            copy_row,
            row_write(&opath, "keeps the hook, to put it back"),
            json!({"action": "edit", "target": st.path.to_string_lossy(),
                   "what": format!("takes the {} hook out", id.label())}),
        ];
        let act = Act::Hook {
            settings: Some(Put {
                path: st.path.clone(),
                old: st.text.clone(),
                new,
            }),
            off: off_put,
        };
        return Ok(mk(act, rows));
    }

    if !in_off {
        return if found.is_some() {
            Ok(nothing("on"))
        } else {
            Err(format!(
                "{} is not in the list of hooks switched off.",
                id.label()
            ))
        };
    }
    if found.is_some() {
        // the hook is back in settings.json by hand: only its stale entry goes
        let rows = vec![row_write(
            &opath,
            "takes the hook out of the list switched off",
        )];
        let act = Act::Hook {
            settings: None,
            off: off_put,
        };
        return Ok(mk(act, rows));
    }
    if holds_mark(&id.hook) {
        return Err(removed_words(&format!("The {} hook", id.label()), &opath));
    }
    let op = put_hook(&st.value, &id)?;
    let base = st.text.clone().unwrap_or_else(|| "{}".to_string());
    let new = edited(&base, &st.value, &op)?;
    let mut rows = Vec::new();
    if existing {
        rows.push(copy_row);
    }
    rows.push(
        json!({"action": "edit", "target": st.path.to_string_lossy(),
                     "what": format!("puts the {} hook back", id.label())}),
    );
    rows.push(row_write(
        &opath,
        "takes the hook out of the list switched off",
    ));
    let act = Act::Hook {
        settings: Some(Put {
            path: st.path.clone(),
            old: st.text.clone(),
            new,
        }),
        off: off_put,
    };
    Ok(mk(act, rows))
}

fn plan_of(env: &Env, runner: &dyn Runner, stamp: &Stamp, want: &Want) -> Result<Planned, String> {
    match parse(want.kind)? {
        "plugin" => plan_plugin(runner, want.name, want.on),
        "mcp" => plan_mcp(env, runner, want.name, want.on),
        _ => plan_hook(env, stamp, want.name, want.on),
    }
}

/// The first 16 hex of SHA-256 over the kind, name, state wanted and what the
/// plan read (spec 4.3): a run refuses with `changed` when any of it moved.
fn plan_id(p: &Planned) -> String {
    let canonical = json!({"kind": p.kind, "name": p.name, "on": p.on, "now": p.now});
    let mut id = chatq_core::fsx::sha256_hex(canonical.to_string().as_bytes());
    id.truncate(16);
    id
}

fn plan_json(p: &Planned, id: &str) -> Value {
    let writes = p
        .rows
        .iter()
        .filter(|r| r["action"] != "nothing to do")
        .count();
    json!({
        "outcome": "plan",
        "op": "switch",
        "planId": id,
        "kind": p.kind,
        "name": p.name,
        "state": state_word(p.on),
        "scope": "user",
        "rows": p.rows,
        "writes": writes,
        "say": SAY,
    })
}

// ---- the run -------------------------------------------------------------------

/// What a program that failed said, in a line.
fn said_of(r: &Ran) -> String {
    if r.timed_out {
        return "it took too long".into();
    }
    let t = r.stderr.trim();
    let t = if t.is_empty() { r.stdout.trim() } else { t };
    match t.lines().next().map(str::trim).filter(|l| !l.is_empty()) {
        Some(l) => l.to_string(),
        None => format!(
            "it exited with code {}",
            r.code.map_or("none".to_string(), |c| c.to_string())
        ),
    }
}

fn claude(runner: &dyn Runner, cmd: &Cmd) -> Result<(), String> {
    match runner.run(cmd) {
        Ok(r) if r.ok() => Ok(()),
        Ok(r) => Err(said_of(&r)),
        Err(e) => Err(format!("claude could not be run: {e}")),
    }
}

fn put_file(p: &Put) -> io::Result<()> {
    chatq_core::fsx::save_text(&p.path, &p.new)
}

/// The file as it was before a switch wrote it (best effort, for a switch that
/// failed halfway).
fn put_back(p: &Put) {
    let _ = match &p.old {
        Some(t) => chatq_core::fsx::save_text(&p.path, t),
        None => fs::remove_file(&p.path),
    };
}

/// settings.json written, a read-only flag cleared for it and set again.
fn write_settings(p: &Put) -> io::Result<()> {
    if let Some(dir) = p.path.parent() {
        fs::create_dir_all(dir)?;
    }
    let ro = p.old.is_some() && clear_read_only(&p.path)?;
    let r = put_file(p);
    if ro {
        let _ = set_read_only(&p.path);
    }
    r
}

fn switched(p: &Planned, changed: bool, say: &str) -> Value {
    json!({
        "outcome": "switched",
        "kind": p.kind,
        "name": p.name,
        "state": state_word(p.on),
        "scope": "user",
        "changed": changed,
        "say": say,
    })
}

fn not_switched(p: &Planned, why: &str) -> Value {
    out::refused(&format!(
        "{} was not switched {}: {why}",
        p.label,
        state_word(p.on)
    ))
}

fn run(env: &Env, runner: &dyn Runner, stamp: &Stamp, p: &Planned) -> Value {
    match &p.act {
        Act::Nothing(why) => switched(p, false, why),
        Act::Plugin(cmd) => match claude(runner, cmd) {
            Ok(()) => switched(p, true, SAY),
            Err(e) => not_switched(p, &e),
        },
        Act::Mcp { cmd, off } => {
            if !p.on {
                // the JSON is kept before the server is taken out of Claude's file
                if let Err(e) = put_file(off) {
                    return not_switched(
                        p,
                        &format!("{} could not be written ({e})", off.path.display()),
                    );
                }
                if let Some(cmd) = cmd
                    && let Err(e) = claude(runner, cmd)
                {
                    // a command that ran out of time may have taken the server out
                    // already: then the kept JSON is its only copy and stays
                    if live_servers(env).is_ok_and(|m| !m.contains_key(&p.name)) {
                        return out::refused(&format!(
                            "{} is off, but claude said: {e}. Its JSON stays in {}, so it can be switched on.",
                            p.label,
                            off.path.display()
                        ));
                    }
                    put_back(off);
                    return not_switched(p, &e);
                }
            } else {
                if let Some(cmd) = cmd
                    && let Err(e) = claude(runner, cmd)
                {
                    return not_switched(p, &e);
                }
                if let Err(e) = put_file(off) {
                    return out::refused(&format!(
                        "{} is on, but {} could not be updated ({e}), so it is still listed as off.",
                        p.label,
                        off.path.display()
                    ));
                }
            }
            switched(p, true, SAY)
        }
        Act::Hook { settings, off } => {
            // settings.json is copied into the backup folder before anything is written
            let mut backup = None;
            if let Some(sw) = settings
                && sw.old.is_some()
            {
                if link_in_way(&env.home, &sw.path) {
                    return not_switched(
                        p,
                        "settings.json is a link, or in one; it is not written through",
                    );
                }
                let made =
                    Backup::begin_kind(env, stamp, "settings", &format!("switch hook {}", p.label))
                        .and_then(|b| b.keep(&sw.path).map(|c| (b, c)));
                match made {
                    Ok(b) => backup = Some(b),
                    Err(e) => {
                        return out::refused(&format!(
                            "The backup folder could not be made, so nothing was switched: {e}"
                        ));
                    }
                }
            }
            if !p.on {
                // the hook is kept before it is cut out
                if let Err(e) = put_file(off) {
                    return not_switched(
                        p,
                        &format!("{} could not be written ({e})", off.path.display()),
                    );
                }
                if let Some(sw) = settings
                    && let Err(e) = write_settings(sw)
                {
                    put_back(off);
                    return not_switched(
                        p,
                        &format!("{} could not be written ({e})", sw.path.display()),
                    );
                }
            } else {
                if let Some(sw) = settings
                    && let Err(e) = write_settings(sw)
                {
                    return not_switched(
                        p,
                        &format!("{} could not be written ({e})", sw.path.display()),
                    );
                }
                if let Err(e) = put_file(off) {
                    return out::refused(&format!(
                        "{} is on, but {} could not be updated ({e}), so it is still listed as off.",
                        p.label,
                        off.path.display()
                    ));
                }
            }
            let mut said = json!(null);
            if let (Some((mut b, copy)), Some(sw)) = (backup, settings) {
                b.record(&sw.path, Was::Replace, Some(copy));
                if let Err(e) = b.write() {
                    said = json!(format!("backup.json could not be written: {e}"));
                }
                let mut v = switched(p, true, SAY);
                v["backup"] = json!(b.dir.to_string_lossy());
                if !said.is_null() {
                    v["note"] = said;
                }
                return v;
            }
            switched(p, true, SAY)
        }
    }
}

/// `setup switch <kind> <name> on|off` (spec 4.3): the plan, or the switch.
/// `claude` is reached through the runner; every file is the user's own
/// (user scope), `data/` or `~/.claude/settings.json`.
pub fn switch(
    env: &Env,
    runner: &dyn Runner,
    stamp: &Stamp,
    want: &Want,
    mode: Mode,
    sink: &mut dyn Sink,
) {
    let planned = match plan_of(env, runner, stamp, want) {
        Ok(p) => p,
        Err(e) => {
            sink.emit(out::refused(&e));
            return;
        }
    };
    let id = plan_id(&planned);
    match mode {
        Mode::Plan => sink.emit(plan_json(&planned, &id)),
        Mode::Run(given) if given != id => sink.emit(out::changed()),
        Mode::Run(_) => sink.emit(run(env, runner, stamp, &planned)),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::maint::out::Collect;
    use crate::maint::run::Fake;
    use crate::maint::scratch;
    use crate::maint::setup::apply::kit::kit;
    use crate::maint::setup::export::{self, Options as ExportOptions};
    use crate::maint::setup::import;

    fn stamp(n: u32) -> Stamp {
        Stamp {
            made: format!("2026-12-16T10:15:{n:02}Z"),
            unix: 1_797_000_000 + i64::from(n),
            machine: "PC".into(),
        }
    }

    /// A `claude` that answers by what the command line starts with, every
    /// time, and keeps each command it ran.
    struct Cli {
        on_path: bool,
        says: Vec<(&'static str, Ran)>,
        calls: RefCell<Vec<Cmd>>,
    }

    impl Cli {
        fn new(says: Vec<(&'static str, Ran)>) -> Cli {
            Cli {
                on_path: true,
                says,
                calls: Default::default(),
            }
        }
        fn lines(&self) -> Vec<String> {
            self.calls.borrow().iter().map(Cmd::line).collect()
        }
        /// the commands that change something: not the lists
        fn acts(&self) -> Vec<String> {
            self.lines()
                .into_iter()
                .filter(|l| !l.contains(" list"))
                .collect()
        }
    }

    fn out_of(stdout: &str) -> Ran {
        Ran {
            code: Some(0),
            stdout: stdout.into(),
            ..Ran::default()
        }
    }

    fn failed(stderr: &str) -> Ran {
        Ran {
            code: Some(1),
            stderr: stderr.into(),
            ..Ran::default()
        }
    }

    impl Runner for Cli {
        fn find(&self, p: &str) -> Option<PathBuf> {
            (self.on_path && p == "claude").then(|| PathBuf::from(r"C:\fake\claude.exe"))
        }
        fn run(&self, c: &Cmd) -> io::Result<Ran> {
            self.calls.borrow_mut().push(c.clone());
            let line = c.line();
            Ok(self
                .says
                .iter()
                .find(|(k, _)| line.starts_with(k))
                .map(|(_, r)| r.clone())
                .unwrap_or_else(|| out_of("")))
        }
    }

    struct Pc {
        env: Env,
    }

    fn pc(name: &str) -> Pc {
        let d = scratch("switches", name);
        let home = d.join("home");
        fs::create_dir_all(home.join(".claude")).unwrap();
        Pc {
            env: Env::under(&home, &d.join("root")),
        }
    }

    impl Pc {
        fn settings(&self) -> PathBuf {
            self.env.claude.join("settings.json")
        }
        fn put_settings(&self, text: &str) {
            fs::write(self.settings(), text).unwrap();
        }
        fn read_settings(&self) -> String {
            fs::read_to_string(self.settings()).unwrap()
        }
        fn put_claude_json(&self, v: &Value) {
            fs::write(self.env.claude_json(), v.to_string()).unwrap();
        }
    }

    /// The plan, then the run with the plan's id: both outcomes.
    fn go(
        pc: &Pc,
        runner: &dyn Runner,
        n: u32,
        kind: &str,
        name: &str,
        on: bool,
    ) -> (Value, Value) {
        let want = Want { kind, name, on };
        let mut c = Collect::default();
        switch(&pc.env, runner, &stamp(n), &want, Mode::Plan, &mut c);
        let plan = c.outcome().unwrap().clone();
        let Some(id) = plan["planId"].as_str() else {
            return (plan.clone(), plan);
        };
        let mut c = Collect::default();
        switch(&pc.env, runner, &stamp(n), &want, Mode::Run(id), &mut c);
        (plan, c.outcome().unwrap().clone())
    }

    fn plugin_list() -> String {
        json!([
            {"id": "tool@market", "version": "1.0.0", "scope": "user", "enabled": true},
            {"id": "off@market", "version": "2.0.0", "scope": "user", "enabled": false},
            {"id": "proj@market", "version": "1.0.0", "scope": "project", "enabled": true},
            {"id": "chatq-ask@chatq-local", "version": "1.0.0", "scope": "user", "enabled": true}
        ])
        .to_string()
    }

    // ---- plugins ---------------------------------------------------------------

    #[test]
    fn plugin_switch_runs_enable_or_disable() {
        let pc = pc("plugin");
        let cli = Cli::new(vec![("claude plugin list", out_of(&plugin_list()))]);
        let (plan, done) = go(&pc, &cli, 1, "plugin", "tool@market", false);
        assert_eq!(plan["outcome"], "plan");
        assert_eq!(
            plan["rows"][0]["what"],
            "claude plugin disable tool@market --scope user"
        );
        assert_eq!(plan["state"], "off");
        assert_eq!(done["outcome"], "switched", "{done}");
        assert_eq!(done["changed"], true);
        assert_eq!(
            cli.acts(),
            ["claude plugin disable tool@market --scope user"]
        );

        let cli = Cli::new(vec![("claude plugin list", out_of(&plugin_list()))]);
        let (_, done) = go(&pc, &cli, 2, "plugin", "off@market", true);
        assert_eq!(done["outcome"], "switched", "{done}");
        assert_eq!(cli.acts(), ["claude plugin enable off@market --scope user"]);

        // so already: nothing runs
        let cli = Cli::new(vec![("claude plugin list", out_of(&plugin_list()))]);
        let (plan, done) = go(&pc, &cli, 3, "plugin", "tool@market", true);
        assert_eq!(plan["writes"], 0);
        assert_eq!(done["changed"], false, "{done}");
        assert!(cli.acts().is_empty());
    }

    #[test]
    fn a_plugin_that_is_not_the_users_or_not_there_or_ours_is_refused() {
        let pc = pc("plugin-refused");
        let cli = Cli::new(vec![("claude plugin list", out_of(&plugin_list()))]);
        for (name, word) in [
            ("proj@market", "scope"),
            ("none@market", "not an installed plugin"),
            ("chatq-ask@chatq-local", "Chat Manager's own"),
            ("--all", "not a plugin id"),
        ] {
            let (_, o) = go(&pc, &cli, 1, "plugin", name, false);
            assert_eq!(o["outcome"], "refused", "{name}: {o}");
            assert!(o["error"].as_str().unwrap().contains(word), "{o}");
        }
        assert!(cli.acts().is_empty());

        let mut none = Cli::new(vec![]);
        none.on_path = false;
        let (_, o) = go(&pc, &none, 1, "plugin", "tool@market", false);
        assert!(
            o["error"]
                .as_str()
                .unwrap()
                .contains("claude was not found")
        );

        // claude failed: the switch says so
        let cli = Cli::new(vec![
            ("claude plugin list", out_of(&plugin_list())),
            (
                "claude plugin disable",
                failed("Plugin is managed by policy\nmore"),
            ),
        ]);
        let (_, o) = go(&pc, &cli, 1, "plugin", "tool@market", false);
        assert_eq!(o["outcome"], "refused");
        assert!(
            o["error"].as_str().unwrap().contains("managed by policy"),
            "{o}"
        );
        assert!(!o["error"].as_str().unwrap().contains("more"));
    }

    #[test]
    fn a_skills_switch_is_refused_in_words() {
        let pc = pc("skills");
        let cli = Cli::new(vec![]);
        for kind in ["skill", "skills"] {
            let (_, o) = go(&pc, &cli, 1, kind, "x", false);
            assert_eq!(o["outcome"], "refused");
            assert!(o["error"].as_str().unwrap().contains("skills-dir"), "{o}");
        }
        let (_, o) = go(&pc, &cli, 1, "permission", "x", false);
        assert_eq!(o["outcome"], "refused");
        assert!(cli.lines().is_empty());
    }

    // ---- MCP servers -------------------------------------------------------------

    fn servers() -> Value {
        json!({"mcpServers": {
            "fetch": {"command": "uvx", "args": ["mcp-server-fetch"], "env": {"API_TOKEN": "sekret"}},
            "other": {"url": "https://h/mcp"}
        }, "numStartups": 3})
    }

    #[test]
    fn mcp_off_keeps_its_json_and_on_adds_it_back() {
        let pc = pc("mcp");
        pc.put_claude_json(&servers());
        let cli = Cli::new(vec![]);
        let (plan, done) = go(&pc, &cli, 1, "mcp", "fetch", false);
        assert_eq!(plan["rows"][0]["action"], "write");
        assert_eq!(
            plan["rows"][1]["what"],
            "claude mcp remove fetch --scope user"
        );
        assert_eq!(done["outcome"], "switched", "{done}");
        assert_eq!(cli.acts(), ["claude mcp remove fetch --scope user"]);
        // the JSON is kept whole, here (the export strips it, not this file)
        let off: Value =
            serde_json::from_str(&fs::read_to_string(mcp_off_path(&pc.env)).unwrap()).unwrap();
        assert_eq!(off["format"], 1);
        assert_eq!(off["servers"]["fetch"]["scope"], "user");
        assert_eq!(
            off["servers"]["fetch"]["json"],
            servers()["mcpServers"]["fetch"]
        );
        // ~/.claude.json itself is the program's: this code never wrote it
        assert_eq!(
            serde_json::from_str::<Value>(&fs::read_to_string(pc.env.claude_json()).unwrap())
                .unwrap(),
            servers()
        );

        // claude took it out; now on again: the JSON goes to claude on stdin
        pc.put_claude_json(&json!({"mcpServers": {"other": {"url": "https://h/mcp"}}}));
        let cli = Cli::new(vec![]);
        let (plan, done) = go(&pc, &cli, 2, "mcp", "fetch", true);
        assert_eq!(done["outcome"], "switched", "{done}");
        assert_eq!(cli.acts(), ["claude mcp add-json fetch - --scope user"]);
        assert_eq!(
            serde_json::from_str::<Value>(cli.calls.borrow()[0].stdin.as_ref().unwrap()).unwrap(),
            servers()["mcpServers"]["fetch"]
        );
        // the plan shows no secret: the command line has no stdin in it
        assert!(!plan.to_string().contains("sekret"));
        let off: Value =
            serde_json::from_str(&fs::read_to_string(mcp_off_path(&pc.env)).unwrap()).unwrap();
        assert!(off["servers"].as_object().unwrap().is_empty());
    }

    #[test]
    fn mcp_that_cannot_be_removed_leaves_no_entry_and_other_cases_are_refused() {
        let pc = pc("mcp-fail");
        pc.put_claude_json(&servers());
        let cli = Cli::new(vec![("claude mcp remove", failed("No such server"))]);
        let (_, o) = go(&pc, &cli, 1, "mcp", "fetch", false);
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(o["error"].as_str().unwrap().contains("No such server"));
        // the entry written before the command is taken back
        assert!(!mcp_off_path(&pc.env).exists());

        // not a user-scope server, not switched off, a flag for a name
        let cli = Cli::new(vec![]);
        for (name, on, word) in [
            ("project-only", false, "not a user-scope server"),
            ("ghost", true, "not in the list of servers switched off"),
            ("-x", false, "not a server name"),
        ] {
            let (_, o) = go(&pc, &cli, 2, "mcp", name, on);
            assert_eq!(o["outcome"], "refused", "{name}: {o}");
            assert!(o["error"].as_str().unwrap().contains(word), "{o}");
        }
        assert!(cli.acts().is_empty());

        // a ~/.claude.json that is not JSON is refused, never repaired
        fs::write(pc.env.claude_json(), "{ nope").unwrap();
        let (_, o) = go(&pc, &cli, 3, "mcp", "fetch", false);
        assert!(
            o["error"].as_str().unwrap().contains("not valid JSON"),
            "{o}"
        );
        assert_eq!(fs::read_to_string(pc.env.claude_json()).unwrap(), "{ nope");
    }

    #[test]
    fn mcp_turned_on_by_hand_only_loses_its_stale_entry() {
        let pc = pc("mcp-stale");
        pc.put_claude_json(&servers());
        let cli = Cli::new(vec![]);
        go(&pc, &cli, 1, "mcp", "fetch", false);
        // put back by hand, not by the switch
        pc.put_claude_json(&servers());
        let cli = Cli::new(vec![]);
        let (_, done) = go(&pc, &cli, 2, "mcp", "fetch", true);
        assert_eq!(done["outcome"], "switched", "{done}");
        assert!(cli.acts().is_empty());
        let off: Value =
            serde_json::from_str(&fs::read_to_string(mcp_off_path(&pc.env)).unwrap()).unwrap();
        assert!(off["servers"].as_object().unwrap().is_empty());
    }

    // ---- hooks -------------------------------------------------------------------

    fn hook(event: &str, matcher: &str, command: &str) -> String {
        HookId {
            event: event.into(),
            matcher: matcher.into(),
            hook: json!({"type": "command", "command": command}),
        }
        .name()
    }

    const SETTINGS: &str = r#"{
  "model": "opus",
  "env": {
    "A": "1",
    "B": "2"
  },
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "one.sh"
          },
          {
            "type": "command",
            "command": "two.sh"
          },
          {
            "type": "command",
            "command": "three.sh"
          }
        ]
      },
      {
        "matcher": "Edit",
        "hooks": [
          {
            "type": "command",
            "command": "edit.sh"
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "stop.sh"
          }
        ]
      }
    ]
  },
  "permissions": {
    "allow": ["Bash(ls)"]
  }
}
"#;

    fn hook_off(pc: &Pc, n: u32, name: &str) -> Value {
        let (_, o) = go(pc, &Cli::new(vec![]), n, "hook", name, false);
        assert_eq!(o["outcome"], "switched", "{o}");
        o
    }

    fn hook_on(pc: &Pc, n: u32, name: &str) -> Value {
        let (_, o) = go(pc, &Cli::new(vec![]), n, "hook", name, true);
        assert_eq!(o["outcome"], "switched", "{o}");
        o
    }

    #[test]
    fn hook_off_moves_the_entry_into_data_and_on_puts_it_back() {
        let pc = pc("hook-roundtrip");
        pc.put_settings(SETTINGS);
        let name = hook("PreToolUse", "Bash", "three.sh");
        hook_off(&pc, 1, &name);
        assert!(!pc.read_settings().contains("three.sh"));
        let off: Value =
            serde_json::from_str(&fs::read_to_string(hooks_off_path(&pc.env)).unwrap()).unwrap();
        assert_eq!(
            off,
            json!({"format": 1, "hooks": [{
                "scope": "user", "event": "PreToolUse", "matcher": "Bash",
                "hook": {"type": "command", "command": "three.sh"}
            }]})
        );
        // the last of its group: on puts back the very bytes
        hook_on(&pc, 2, &name);
        assert_eq!(pc.read_settings(), SETTINGS);
        let off: Value =
            serde_json::from_str(&fs::read_to_string(hooks_off_path(&pc.env)).unwrap()).unwrap();
        assert!(off["hooks"].as_array().unwrap().is_empty());
    }

    /// `SETTINGS` without `cut`, to the byte.
    fn without(cut: &str) -> String {
        assert_eq!(SETTINGS.matches(cut).count(), 1, "{cut}");
        SETTINGS.replace(cut, "")
    }

    #[test]
    fn a_settings_edit_keeps_every_other_key_and_its_order() {
        let one = "          {\n            \"type\": \"command\",\n            \"command\": \"one.sh\"\n          },\n";
        let two = "          {\n            \"type\": \"command\",\n            \"command\": \"two.sh\"\n          },\n";
        let edit_group = ",\n      {\n        \"matcher\": \"Edit\",\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"edit.sh\"\n          }\n        ]\n      }";
        let stop_event = ",\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"stop.sh\"\n          }\n        ]\n      }\n    ]";
        let cases = [
            // first and middle of a group: its lines and the comma go
            (hook("PreToolUse", "Bash", "one.sh"), without(one)),
            (hook("PreToolUse", "Bash", "two.sh"), without(two)),
            // the only hook of a group among others: the group goes
            (hook("PreToolUse", "Edit", "edit.sh"), without(edit_group)),
            // the only hook of the only group of an event: the event goes
            (hook("Stop", "", "stop.sh"), without(stop_event)),
        ];
        for (i, (name, expect)) in cases.iter().enumerate() {
            let pc = pc(&format!("hook-bytes-{i}"));
            pc.put_settings(SETTINGS);
            hook_off(&pc, 1, name);
            assert_eq!(&pc.read_settings(), expect, "case {i}: {name}");
            // and on: the same hooks, every other key where it was
            hook_on(&pc, 2, name);
            let back: Value = serde_json::from_str(&pc.read_settings()).unwrap();
            let orig: Value = serde_json::from_str(SETTINGS).unwrap();
            assert_eq!(
                back.as_object().unwrap().keys().collect::<Vec<_>>(),
                orig.as_object().unwrap().keys().collect::<Vec<_>>(),
                "the keys stay in order"
            );
            assert_eq!(back["permissions"], orig["permissions"]);
            assert_eq!(back["env"], orig["env"]);
            // the hook is in again, once
            assert_eq!(
                pc.read_settings().matches(&name_command(name)).count(),
                1,
                "case {i}"
            );
        }
    }

    fn name_command(name: &str) -> String {
        HookId::parse(name).unwrap().hook["command"]
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn the_last_hook_of_the_file_leaves_an_empty_hooks_and_comes_back_into_it() {
        let pc = pc("hook-last");
        let text = "{\n  \"a\": 1,\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"s.sh\"\n          }\n        ]\n      }\n    ]\n  },\n  \"z\": 2\n}\n";
        pc.put_settings(text);
        let name = hook("Stop", "", "s.sh");
        hook_off(&pc, 1, &name);
        assert_eq!(
            pc.read_settings(),
            "{\n  \"a\": 1,\n  \"hooks\": {},\n  \"z\": 2\n}\n"
        );
        // an empty `hooks` takes the event back in the file's own layout
        hook_on(&pc, 2, &name);
        assert_eq!(pc.read_settings(), text);
    }

    #[test]
    fn a_hook_goes_back_under_a_hooks_the_file_lost_or_with_no_such_event() {
        let pc = pc("hook-no-hooks");
        let text = "{\n  \"a\": 1\n}\n";
        pc.put_settings(text);
        // a hook switched off earlier, in the off-file
        let id = HookId {
            event: "Stop".into(),
            matcher: "".into(),
            hook: json!({"type": "command", "command": "s.sh"}),
        };
        let off = json!({"format": 1, "hooks": [id.entry()]});
        fs::create_dir_all(pc.env.setup_dir()).unwrap();
        fs::write(hooks_off_path(&pc.env), off_text(&off)).unwrap();
        hook_on(&pc, 1, &id.name());
        let v: Value = serde_json::from_str(&pc.read_settings()).unwrap();
        assert_eq!(v["a"], 1);
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0], id.hook);
        // the layout is the file's two-space one
        assert!(
            pc.read_settings()
                .starts_with("{\n  \"a\": 1,\n  \"hooks\": {\n    \"Stop\": [")
        );
        assert!(pc.read_settings().ends_with("}\n"));
    }

    #[test]
    fn crlf_a_bom_tabs_and_a_one_line_file_keep_their_own_form() {
        let make = |text: &str| {
            let pc = pc(&format!("hook-forms-{}", text.len()));
            pc.put_settings(text);
            pc
        };
        let name = hook("Stop", "", "s.sh");
        // CRLF and a BOM: only the entry's bytes change
        let crlf = "\u{feff}{\r\n  \"a\": 1,\r\n  \"hooks\": {\r\n    \"Stop\": [\r\n      {\r\n        \"hooks\": [\r\n          {\"type\":\"command\",\"command\":\"x.sh\"},\r\n          {\"type\":\"command\",\"command\":\"s.sh\"}\r\n        ]\r\n      }\r\n    ]\r\n  }\r\n}\r\n";
        let p = make(crlf);
        hook_off(&p, 1, &name);
        assert_eq!(
            p.read_settings(),
            crlf.replace(
                ",\r\n          {\"type\":\"command\",\"command\":\"s.sh\"}",
                ""
            )
        );
        hook_on(&p, 2, &name);
        assert_eq!(p.read_settings(), crlf);

        // tabs
        let tabs = "{\n\t\"a\": 1,\n\t\"hooks\": {\n\t\t\"Stop\": [\n\t\t\t{\n\t\t\t\t\"hooks\": [\n\t\t\t\t\t{\"type\":\"command\",\"command\":\"x.sh\"},\n\t\t\t\t\t{\"type\":\"command\",\"command\":\"s.sh\"}\n\t\t\t\t]\n\t\t\t}\n\t\t]\n\t}\n}\n";
        let p = make(tabs);
        hook_off(&p, 1, &name);
        hook_on(&p, 2, &name);
        assert_eq!(p.read_settings(), tabs);

        // one line
        let line = "{\"a\":1,\"hooks\":{\"Stop\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"x.sh\"},{\"type\":\"command\",\"command\":\"s.sh\"}]}]},\"z\":2}";
        let p = make(line);
        hook_off(&p, 1, &name);
        assert_eq!(
            p.read_settings(),
            line.replace(",{\"type\":\"command\",\"command\":\"s.sh\"}", "")
        );
        hook_on(&p, 2, &name);
        assert_eq!(p.read_settings(), line);
    }

    #[test]
    fn a_settings_file_that_is_not_json_is_refused() {
        for (i, text) in [
            "{ \"hooks\": ",
            "// a comment\n{\"hooks\": {}}",
            "{\"hooks\": {},}",
            "[1]",
            "",
        ]
        .iter()
        .enumerate()
        {
            let pc = pc(&format!("hook-bad-{i}"));
            pc.put_settings(text);
            let (_, o) = go(
                &pc,
                &Cli::new(vec![]),
                1,
                "hook",
                &hook("Stop", "", "s.sh"),
                false,
            );
            assert_eq!(o["outcome"], "refused", "{text:?}: {o}");
            assert!(
                o["error"].as_str().unwrap().contains("not valid JSON"),
                "{o}"
            );
            assert_eq!(pc.read_settings(), *text, "{text:?} is as it was");
            assert!(!hooks_off_path(&pc.env).exists());
            assert!(!pc.env.backups_dir().exists());
        }
    }

    #[test]
    fn a_hook_that_is_in_the_file_twice_is_not_switched_off_and_left_half_on() {
        let one = || json!({"hooks": [{"type": "command", "command": "s.sh"}]});
        let twice = [
            // twice in one group
            json!({"hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": "s.sh"},
                {"type": "command", "command": "s.sh"}
            ]}]}}),
            // in two groups with the same matcher
            json!({"hooks": {"Stop": [one(), one()]}}),
        ];
        for (i, settings) in twice.iter().enumerate() {
            let pc = pc(&format!("hook-twice-{i}"));
            let text = serde_json::to_string_pretty(settings).unwrap();
            pc.put_settings(&text);
            let (_, o) = go(
                &pc,
                &Cli::new(vec![]),
                1,
                "hook",
                &hook("Stop", "", "s.sh"),
                false,
            );
            assert_eq!(o["outcome"], "refused", "{i}: {o}");
            assert!(
                o["error"].as_str().unwrap().contains("more than once"),
                "{o}"
            );
            // nothing written: the file as it was, no off-file
            assert_eq!(pc.read_settings(), text, "{i}");
            assert!(!hooks_off_path(&pc.env).exists(), "{i}");
        }
    }

    #[test]
    fn a_hook_or_server_holding_what_export_removed_is_not_switched_on() {
        // a hook
        let pc = pc("mark-hook");
        pc.put_settings("{\n  \"model\": \"opus\"\n}\n");
        let gone = HookId {
            event: "Stop".into(),
            matcher: String::new(),
            hook: json!({"type": "command", "command": secrets::MARK}),
        };
        fs::create_dir_all(pc.env.setup_dir()).unwrap();
        let off = off_text(&json!({"format": 1, "hooks": [gone.entry()]}));
        fs::write(hooks_off_path(&pc.env), &off).unwrap();
        let (_, o) = go(&pc, &Cli::new(vec![]), 1, "hook", &gone.name(), true);
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(o["error"].as_str().unwrap().contains(secrets::MARK), "{o}");
        assert_eq!(pc.read_settings(), "{\n  \"model\": \"opus\"\n}\n");
        assert_eq!(fs::read_to_string(hooks_off_path(&pc.env)).unwrap(), off);

        // a server
        pc.put_claude_json(&json!({"mcpServers": {}}));
        let off = off_text(
            &json!({"format": 1, "servers": {"gh": {"scope": "user", "json": {
                "command": "node", "env": {"K": secrets::MARK}
            }}}}),
        );
        fs::write(mcp_off_path(&pc.env), &off).unwrap();
        let cli = Cli::new(vec![]);
        let (_, o) = go(&pc, &cli, 2, "mcp", "gh", true);
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(o["error"].as_str().unwrap().contains(secrets::MARK), "{o}");
        assert!(cli.acts().is_empty(), "{:?}", cli.acts());
        assert_eq!(fs::read_to_string(mcp_off_path(&pc.env)).unwrap(), off);
    }

    #[test]
    fn a_remove_that_failed_after_it_took_the_server_out_keeps_the_json() {
        /// claude takes the server out of ~/.claude.json, then runs out of time
        struct Late(PathBuf);
        impl Runner for Late {
            fn find(&self, p: &str) -> Option<PathBuf> {
                (p == "claude").then(|| PathBuf::from(r"C:\fake\claude.exe"))
            }
            fn run(&self, _: &Cmd) -> io::Result<Ran> {
                fs::write(
                    &self.0,
                    json!({"mcpServers": {"other": {"url": "u"}}}).to_string(),
                )?;
                Ok(Ran {
                    timed_out: true,
                    ..Ran::default()
                })
            }
        }
        let pc = pc("mcp-late");
        pc.put_claude_json(&servers());
        let (_, o) = go(&pc, &Late(pc.env.claude_json()), 1, "mcp", "fetch", false);
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(
            o["error"].as_str().unwrap().contains("took too long"),
            "{o}"
        );
        // the only copy of the server stays
        let off: Value =
            serde_json::from_str(&fs::read_to_string(mcp_off_path(&pc.env)).unwrap()).unwrap();
        assert_eq!(
            off["servers"]["fetch"]["json"],
            servers()["mcpServers"]["fetch"]
        );
    }

    #[test]
    fn a_hook_that_is_not_there_or_not_named_is_refused() {
        let pc = pc("hook-missing");
        pc.put_settings(SETTINGS);
        let cli = Cli::new(vec![]);
        for (name, on, word) in [
            (hook("Stop", "", "nope.sh"), false, "not in"),
            (hook("PreToolUse", "Edit", "one.sh"), false, "not in"),
            (
                hook("Stop", "", "nope.sh"),
                true,
                "not in the list of hooks switched off",
            ),
            ("one.sh".to_string(), false, "named by its JSON"),
        ] {
            let (_, o) = go(&pc, &cli, 1, "hook", &name, on);
            assert_eq!(o["outcome"], "refused", "{name}: {o}");
            assert!(o["error"].as_str().unwrap().contains(word), "{o}");
        }
        // on for a hook that is on already is not an error and writes nothing
        let (plan, o) = go(&pc, &cli, 1, "hook", &hook("Stop", "", "stop.sh"), true);
        assert_eq!(plan["writes"], 0);
        assert_eq!(o["changed"], false, "{o}");
        assert_eq!(pc.read_settings(), SETTINGS);
    }

    #[test]
    fn the_file_is_copied_into_data_before_an_edit() {
        let pc = pc("hook-backup");
        pc.put_settings(SETTINGS);
        let done = hook_off(&pc, 7, &hook("Stop", "", "stop.sh"));
        let dir = pc.env.backups_dir().join("settings-20261216-101507");
        assert_eq!(done["backup"], dir.to_string_lossy().as_ref());
        // the copy is the file before the edit, byte for byte
        let copy = dir.join("files/home/.claude/settings.json");
        assert_eq!(fs::read_to_string(copy).unwrap(), SETTINGS);
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(dir.join("backup.json")).unwrap()).unwrap();
        assert_eq!(doc["kind"], "settings");
        assert_eq!(doc["files"][0]["was"], "replace");
        assert_eq!(
            doc["files"][0]["target"],
            pc.settings().to_string_lossy().as_ref()
        );
        // and the file is what the edit made of it
        assert_ne!(pc.read_settings(), SETTINGS);
    }

    #[test]
    fn a_switch_plans_first() {
        let pc = pc("plans-first");
        pc.put_settings(SETTINGS);
        pc.put_claude_json(&servers());
        let cli = Cli::new(vec![("claude plugin list", out_of(&plugin_list()))]);
        let name = hook("Stop", "", "stop.sh");
        let data = pc.env.data();
        for (kind, n, on) in [
            ("hook", name.as_str(), false),
            ("mcp", "fetch", false),
            ("plugin", "tool@market", false),
        ] {
            let mut c = Collect::default();
            let want = Want { kind, name: n, on };
            switch(&pc.env, &cli, &stamp(1), &want, Mode::Plan, &mut c);
            let plan = c.outcome().unwrap();
            assert_eq!(plan["outcome"], "plan", "{plan}");
            assert_eq!(plan["op"], "switch");
            assert!(plan["planId"].as_str().unwrap().len() == 16);
            assert!(plan["writes"].as_u64().unwrap() >= 1);
            // a plan wrote nothing, and ran no command that changes anything
            assert_eq!(pc.read_settings(), SETTINGS);
            assert!(!data.exists(), "{kind}: a plan made {data:?}");
            assert!(cli.acts().is_empty(), "{:?}", cli.lines());

            // a run with an id of another plan is `changed`, and writes nothing
            let mut c = Collect::default();
            switch(
                &pc.env,
                &cli,
                &stamp(1),
                &want,
                Mode::Run("0000000000000000"),
                &mut c,
            );
            assert_eq!(c.outcome().unwrap()["outcome"], "changed");
            assert_eq!(pc.read_settings(), SETTINGS);
            assert!(!data.exists());
            assert!(cli.acts().is_empty());
        }
    }

    #[test]
    fn a_plan_is_stale_once_the_file_it_read_has_changed() {
        let pc = pc("stale");
        pc.put_settings(SETTINGS);
        let want_name = hook("Stop", "", "stop.sh");
        let want = Want {
            kind: "hook",
            name: &want_name,
            on: false,
        };
        let mut c = Collect::default();
        let cli = Cli::new(vec![]);
        switch(&pc.env, &cli, &stamp(1), &want, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        // the user (or Claude Code) edited settings.json meanwhile
        pc.put_settings(&SETTINGS.replace("\"opus\"", "\"sonnet\""));
        let mut c = Collect::default();
        switch(&pc.env, &cli, &stamp(1), &want, Mode::Run(&id), &mut c);
        assert_eq!(c.outcome().unwrap()["outcome"], "changed");
        assert!(pc.read_settings().contains("sonnet"));
        assert!(!hooks_off_path(&pc.env).exists());
    }

    #[test]
    fn a_backup_that_cannot_be_made_stops_the_switch_before_anything_is_written() {
        let pc = pc("hook-no-backup");
        pc.put_settings(SETTINGS);
        // the folder the copy goes into is there already: no copy, so no edit
        fs::create_dir_all(pc.env.backups_dir().join("settings-20261216-101501")).unwrap();
        let name = hook("Stop", "", "stop.sh");
        let (_, o) = go(&pc, &Cli::new(vec![]), 1, "hook", &name, false);
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(
            o["error"]
                .as_str()
                .unwrap()
                .contains("nothing was switched"),
            "{o}"
        );
        assert_eq!(pc.read_settings(), SETTINGS);
        assert!(!hooks_off_path(&pc.env).exists());
    }

    // ---- the edit, on its own ----------------------------------------------------

    #[test]
    fn an_edit_that_does_not_come_out_as_planned_is_not_made() {
        // a duplicate key: the text's first `a` and the value's last differ
        let text = "{\"a\": {\"x\": [1, 2]}, \"a\": {\"x\": [3]}}";
        let before: Value = serde_json::from_str(text).unwrap();
        let op = Op::Remove(vec![key("a"), key("x"), Seg::Idx(0)]);
        assert!(edited(text, &before, &op).is_err());
        // a trail that is not in the file
        let op = Op::Remove(vec![key("nope")]);
        assert!(edited("{\"a\": 1}", &json!({"a": 1}), &op).is_err());
        // a member put into an array, an item into an object
        let into_arr = Op::Insert {
            into: vec![key("l")],
            key: Some("k".into()),
            value: json!(1),
        };
        assert!(edited("{\"l\": []}", &json!({"l": []}), &into_arr).is_err());
        let into_obj = Op::Insert {
            into: vec![key("o")],
            key: None,
            value: json!(1),
        };
        assert!(edited("{\"o\": {}}", &json!({"o": {}}), &into_obj).is_err());
    }

    #[test]
    fn items_and_members_are_cut_and_put_in_any_place() {
        let doc = |t: &str| serde_json::from_str::<Value>(t).unwrap();
        let t = "{\n  \"l\": [\n    1,\n    2,\n    3\n  ],\n  \"o\": {\n    \"p\": 1,\n    \"q\": 2\n  }\n}";
        for (op, want) in [
            (
                Op::Remove(vec![key("l"), Seg::Idx(0)]),
                "{\n  \"l\": [\n    2,\n    3\n  ],\n  \"o\": {\n    \"p\": 1,\n    \"q\": 2\n  }\n}",
            ),
            (
                Op::Remove(vec![key("l"), Seg::Idx(2)]),
                "{\n  \"l\": [\n    1,\n    2\n  ],\n  \"o\": {\n    \"p\": 1,\n    \"q\": 2\n  }\n}",
            ),
            (
                Op::Remove(vec![key("o"), key("p")]),
                "{\n  \"l\": [\n    1,\n    2,\n    3\n  ],\n  \"o\": {\n    \"q\": 2\n  }\n}",
            ),
            (
                Op::Remove(vec![key("o"), key("q")]),
                "{\n  \"l\": [\n    1,\n    2,\n    3\n  ],\n  \"o\": {\n    \"p\": 1\n  }\n}",
            ),
            (
                Op::Remove(vec![key("l")]),
                "{\n  \"o\": {\n    \"p\": 1,\n    \"q\": 2\n  }\n}",
            ),
            (
                Op::Remove(vec![key("o")]),
                "{\n  \"l\": [\n    1,\n    2,\n    3\n  ]\n}",
            ),
            (
                Op::Insert {
                    into: vec![key("l")],
                    key: None,
                    value: json!({"a": 1}),
                },
                "{\n  \"l\": [\n    1,\n    2,\n    3,\n    {\n      \"a\": 1\n    }\n  ],\n  \"o\": {\n    \"p\": 1,\n    \"q\": 2\n  }\n}",
            ),
            (
                Op::Insert {
                    into: vec![key("o")],
                    key: Some("r".into()),
                    value: json!([1]),
                },
                "{\n  \"l\": [\n    1,\n    2,\n    3\n  ],\n  \"o\": {\n    \"p\": 1,\n    \"q\": 2,\n    \"r\": [\n      1\n    ]\n  }\n}",
            ),
            (
                Op::Insert {
                    into: vec![],
                    key: Some("z".into()),
                    value: json!("s"),
                },
                "{\n  \"l\": [\n    1,\n    2,\n    3\n  ],\n  \"o\": {\n    \"p\": 1,\n    \"q\": 2\n  },\n  \"z\": \"s\"\n}",
            ),
        ] {
            let got = edited(t, &doc(t), &op).unwrap_or_else(|e| panic!("{op:?}: {e}"));
            assert_eq!(got, want, "{op:?}");
        }
        // an empty container is filled in the file's layout, and emptied back
        let t = "{\n  \"a\": {\n    \"b\": []\n  }\n}";
        let op = Op::Insert {
            into: vec![key("a"), key("b")],
            key: None,
            value: json!(7),
        };
        let with = edited(t, &doc(t), &op).unwrap();
        assert_eq!(with, "{\n  \"a\": {\n    \"b\": [\n      7\n    ]\n  }\n}");
        let back = edited(
            &with,
            &doc(&with),
            &Op::Remove(vec![key("a"), key("b"), Seg::Idx(0)]),
        )
        .unwrap();
        assert_eq!(back, t);
    }

    // ---- Export and Import ---------------------------------------------------------

    fn off_files(pc: &Pc, home: &str) {
        fs::create_dir_all(pc.env.setup_dir()).unwrap();
        let id = HookId {
            event: "PreToolUse".into(),
            matcher: "Bash".into(),
            hook: json!({"type": "command", "command": format!("python {}/.claude/hooks/g.py", home.replace('\\', "/"))}),
        };
        fs::write(
            hooks_off_path(&pc.env),
            off_text(&json!({"format": 1, "hooks": [id.entry()]})),
        )
        .unwrap();
        fs::write(
            mcp_off_path(&pc.env),
            off_text(&json!({"format": 1, "servers": {
                "gh": {"scope": "user", "json": {
                    "command": "node",
                    "args": [format!("{}\\mcp\\gh.js", home), "--token=abc"],
                    "env": {"GITHUB_TOKEN": "ghp_0123456789abcdefghijklmnopqrstuvwxyz", "KEEP": "1"}
                }}
            }})),
        )
        .unwrap();
    }

    fn stripped(o: &Value) -> String {
        o["stripped"].to_string()
    }

    #[test]
    fn export_carries_hooks_off_and_mcp_off_and_import_puts_them_back() {
        // the old PC
        let old = pc("carry-old");
        let old_home = old.env.home.to_string_lossy().into_owned();
        off_files(&old, &old_home);
        // a second server, so that the new PC has one to add besides its own gh
        let text = fs::read_to_string(mcp_off_path(&old.env)).unwrap();
        let mut doc: Value = serde_json::from_str(&text).unwrap();
        doc["servers"]["gl"] = json!({"scope": "user", "json": {"url": "https://gl/mcp"}});
        fs::write(mcp_off_path(&old.env), off_text(&doc)).unwrap();
        let zip = old.env.home.parent().unwrap().join("Setup.zip");
        let opts = ExportOptions {
            out: zip.clone(),
            ..ExportOptions::default()
        };
        let runner = Fake::new(&[]);
        let mut c = Collect::default();
        export::export(&old.env, &runner, &stamp(1), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut c = Collect::default();
        export::export(&old.env, &runner, &stamp(1), &opts, Mode::Run(&id), &mut c);
        let made = c.outcome().unwrap().clone();
        assert_eq!(made["outcome"], "exported", "{made}");
        // the secrets of the server went out of it, in the words of the export
        let s = stripped(&made);
        assert!(s.contains("chat-manager/mcp-off.json"), "{s}");
        assert!(s.contains("mcpServers.gh.env.GITHUB_TOKEN"), "{s}");
        assert!(s.contains("mcpServers.gh.args --token"), "{s}");

        // the new PC: a different home, Chat Manager installed, a hook of its own
        let new = pc("carry-new");
        let new_home = new.env.home.to_string_lossy().into_owned();
        let l = new.env.paths().loader();
        fs::create_dir_all(l.parent().unwrap()).unwrap();
        fs::write(l, "").unwrap();
        fs::create_dir_all(new.env.setup_dir()).unwrap();
        let mine = HookId {
            event: "Stop".into(),
            matcher: "".into(),
            hook: json!({"type": "command", "command": "mine.sh"}),
        };
        fs::write(
            hooks_off_path(&new.env),
            off_text(&json!({"format": 1, "hooks": [mine.entry()]})),
        )
        .unwrap();
        fs::write(
            mcp_off_path(&new.env),
            off_text(&json!({"format": 1, "servers": {"gh": {"scope": "user", "json": {"command": "mine"}}, "x": {"scope": "user", "json": {"url": "https://x"}}}})),
        )
        .unwrap();

        let k = kit();
        let iopts = import::Options {
            src: zip.clone(),
            ..import::Options::default()
        };
        let go_import = |mode: Mode| {
            let mut c = Collect::default();
            import::import(
                &new.env,
                &runner,
                &crate::maint::env::Table(vec![]),
                &stamp(2),
                &iopts,
                &|| None,
                &k.gear(),
                mode,
                &mut c,
            );
            c.outcome().unwrap().clone()
        };
        let plan = go_import(Mode::Plan);
        assert_eq!(
            plan["chatManager"]["hooksOff"],
            json!(["PreToolUse Bash"]),
            "{plan}"
        );
        // gh is this PC's already: only what is new here is listed
        assert_eq!(plan["chatManager"]["mcpOff"], json!(["gl"]), "{plan}");
        let done = go_import(Mode::Run(plan["planId"].as_str().unwrap()));
        assert_eq!(done["outcome"], "imported", "{done}");

        let hooks: Value =
            serde_json::from_str(&fs::read_to_string(hooks_off_path(&new.env)).unwrap()).unwrap();
        let list = hooks["hooks"].as_array().unwrap();
        assert_eq!(list.len(), 2, "{hooks}");
        // this PC's entry first and untouched, the zip's after it, its home path this PC's
        assert_eq!(list[0], mine.entry());
        assert_eq!(list[1]["event"], "PreToolUse");
        assert_eq!(
            list[1]["hook"]["command"],
            format!("python {}/.claude/hooks/g.py", new_home.replace('\\', "/")).as_str()
        );
        // the servers: this PC's gh kept as it was, its x too, the zip's gl added
        let mcp: Value =
            serde_json::from_str(&fs::read_to_string(mcp_off_path(&new.env)).unwrap()).unwrap();
        assert_eq!(mcp["servers"]["gh"]["json"], json!({"command": "mine"}));
        assert!(mcp["servers"].get("x").is_some());
        assert_eq!(
            mcp["servers"]["gl"]["json"],
            json!({"url": "https://gl/mcp"})
        );
        // Undo has them: the files this import replaced are in its backup
        assert!(done["backup"].as_str().unwrap().contains("import-"));
        let held =
            fs::read_to_string(Path::new(done["backup"].as_str().unwrap()).join("backup.json"))
                .unwrap();
        assert!(
            held.contains("hooks-off.json") && held.contains("mcp-off.json"),
            "{held}"
        );
    }

    #[test]
    fn a_server_carried_off_arrives_stripped_home_rewritten_and_a_new_name_is_added() {
        let old = pc("carry2-old");
        let old_home = old.env.home.to_string_lossy().into_owned();
        off_files(&old, &old_home);
        let zip = old.env.home.parent().unwrap().join("Setup.zip");
        let opts = ExportOptions {
            out: zip.clone(),
            ..ExportOptions::default()
        };
        let runner = Fake::new(&[]);
        let mut c = Collect::default();
        export::export(&old.env, &runner, &stamp(1), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut c = Collect::default();
        export::export(&old.env, &runner, &stamp(1), &opts, Mode::Run(&id), &mut c);

        let new = pc("carry2-new");
        let new_home = new.env.home.to_string_lossy().into_owned();
        let l = new.env.paths().loader();
        fs::create_dir_all(l.parent().unwrap()).unwrap();
        fs::write(l, "").unwrap();
        let k = kit();
        let iopts = import::Options {
            src: zip,
            ..import::Options::default()
        };
        let go_import = |mode: Mode| {
            let mut c = Collect::default();
            import::import(
                &new.env,
                &runner,
                &crate::maint::env::Table(vec![]),
                &stamp(2),
                &iopts,
                &|| None,
                &k.gear(),
                mode,
                &mut c,
            );
            c.outcome().unwrap().clone()
        };
        let plan = go_import(Mode::Plan);
        assert_eq!(plan["chatManager"]["mcpOff"], json!(["gh"]), "{plan}");
        let done = go_import(Mode::Run(plan["planId"].as_str().unwrap()));
        assert_eq!(done["outcome"], "imported", "{done}");
        let text = fs::read_to_string(mcp_off_path(&new.env)).unwrap();
        let mcp: Value = serde_json::from_str(&text).unwrap();
        let gh = &mcp["servers"]["gh"]["json"];
        // no secret reached the file, the home is this PC's
        assert!(
            !text.contains("ghp_") && !text.contains("--token"),
            "{text}"
        );
        assert_eq!(gh["env"], json!({"KEEP": "1"}));
        assert_eq!(gh["args"], json!([format!("{}\\mcp\\gh.js", new_home)]));
        // a zip with the old home in it said so, and the strip is on the to-do
        assert!(
            done["todo"].to_string().contains("GITHUB_TOKEN"),
            "{}",
            done["todo"]
        );
        // not installed here: nothing was written, as for the other Chat Manager files
        let bare = pc("carry2-bare");
        let mut c = Collect::default();
        import::import(
            &bare.env,
            &runner,
            &crate::maint::env::Table(vec![]),
            &stamp(3),
            &iopts,
            &|| None,
            &k.gear(),
            Mode::Plan,
            &mut c,
        );
        let plan = c.outcome().unwrap().clone();
        let mut c = Collect::default();
        import::import(
            &bare.env,
            &runner,
            &crate::maint::env::Table(vec![]),
            &stamp(3),
            &iopts,
            &|| None,
            &k.gear(),
            Mode::Run(plan["planId"].as_str().unwrap()),
            &mut c,
        );
        assert!(!hooks_off_path(&bare.env).exists() && !mcp_off_path(&bare.env).exists());
    }

    #[test]
    fn an_empty_or_unreadable_off_file_is_left_out_of_the_export() {
        let pc = pc("carry-none");
        // none at all: nothing, no note
        let o = export_off(&pc.env);
        assert!(o.hooks.is_none() && o.mcp.is_none() && o.notes.is_empty());
        // both empty: nothing
        fs::create_dir_all(pc.env.setup_dir()).unwrap();
        fs::write(hooks_off_path(&pc.env), off_text(&empty_doc("hooks"))).unwrap();
        fs::write(mcp_off_path(&pc.env), off_text(&empty_doc("servers"))).unwrap();
        let o = export_off(&pc.env);
        assert!(o.hooks.is_none() && o.mcp.is_none() && o.notes.is_empty());
        // a file that is not JSON, or from a newer Chat Manager: left out, said
        fs::write(hooks_off_path(&pc.env), "{ nope").unwrap();
        fs::write(mcp_off_path(&pc.env), "{\"format\": 9, \"servers\": {}}").unwrap();
        let o = export_off(&pc.env);
        assert!(o.hooks.is_none() && o.mcp.is_none());
        assert_eq!(o.notes.len(), 2, "{:?}", o.notes);
        assert!(o.notes[0].contains("not valid JSON") && o.notes[1].contains("newer Chat Manager"));
        // and a hook whose command holds a secret is redacted, not dropped
        let id = HookId {
            event: "Stop".into(),
            matcher: "".into(),
            hook: json!({"type": "command", "command": "ghp_0123456789abcdefghijklmnopqrstuvwxyz"}),
        };
        fs::write(
            hooks_off_path(&pc.env),
            off_text(&json!({"format": 1, "hooks": [id.entry()]})),
        )
        .unwrap();
        let o = export_off(&pc.env);
        let hooks = o.hooks.unwrap();
        assert!(!hooks.to_string().contains("ghp_"), "{hooks}");
        assert_eq!(hooks["hooks"][0]["event"], "Stop");
        assert_eq!(o.stripped.len(), 1);
    }

    #[test]
    fn merging_is_by_entry_and_this_pcs_are_kept() {
        let h = |c: &str| HookId {
            event: "Stop".into(),
            matcher: "".into(),
            hook: json!({"command": c}),
        };
        let mine = json!({"format": 1, "hooks": [h("a").entry(), h("b").entry()]});
        let theirs = json!({"format": 1, "hooks": [h("b").entry(), h("c").entry(), {"event": "", "hook": {}}, "x"]});
        let (m, added) = merge_off(&mine, &theirs, "hooks");
        assert_eq!(added, ["Stop"]);
        assert_eq!(
            m["hooks"],
            json!([h("a").entry(), h("b").entry(), h("c").entry()])
        );
        let mine = json!({"format": 1, "servers": {"a": {"scope": "user", "json": {"v": 1}}}});
        let theirs = json!({"format": 1, "servers": {"a": {"scope": "user", "json": {"v": 2}}, "b": {"scope": "user", "json": {"v": 3}}, "c": {"scope": "user"}}});
        let (m, added) = merge_off(&mine, &theirs, "servers");
        assert_eq!(added, ["b"]);
        assert_eq!(m["servers"]["a"]["json"], json!({"v": 1}));
        assert_eq!(m["servers"]["b"]["json"], json!({"v": 3}));
        assert!(m["servers"].get("c").is_none());
    }
}
