//! Codex's and Copilot CLI's hook files: chatq's entry added, renewed or
//! taken out. The file is edited as text, so the user's own entries and
//! spacing stay byte for byte. Vector: native/vectors/permit-cli-hooks.json.
//!
//! [plan] reads both files and writes nothing: it runs before config.json is
//! written. [sync] reads them again and writes, after it.
//!
//! A file is written aside and swapped in, never in place. A file whose
//! meaning is in doubt ([Doubt]) is not edited here.

use crate::json::{get, ieq, truthy};
use crate::jsonraw::{skip_value, string_end, ws};
use crate::time::Flavour;
use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The deepest nesting read here.
const DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Codex,
    Copilot,
}

impl Tool {
    pub const ALL: [Tool; 2] = [Tool::Codex, Tool::Copilot];

    /// What chatsIn and `--provider` call it.
    pub fn word(self) -> &'static str {
        match self {
            Tool::Codex => "codex",
            Tool::Copilot => "copilotcli",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tool::Codex => "Codex",
            Tool::Copilot => "Copilot CLI",
        }
    }

    fn event(self) -> &'static str {
        match self {
            Tool::Codex => "PermissionRequest",
            Tool::Copilot => "permissionRequest",
        }
    }

    /// Its hooks file, begun.
    pub(crate) fn fresh(self) -> &'static str {
        match self {
            Tool::Codex => "{\n}\n",
            Tool::Copilot => "{\n  \"version\": 1\n}\n",
        }
    }
}

/// What the hook files are edited from.
pub struct Ctx<'a> {
    pub codex_home: &'a Path,
    pub copilot_home: &'a Path,
    /// chatq's folder.
    pub root: &'a str,
    /// The native exe the hooks run, or None when chatqd is not in use.
    pub exe: Option<&'a str>,
    pub fl: Flavour,
}

impl Ctx<'_> {
    pub fn file(&self, tool: Tool) -> PathBuf {
        match tool {
            Tool::Codex => self.codex_home.join("hooks.json"),
            Tool::Copilot => self.copilot_home.join("hooks").join("chatq-permit.json"),
        }
    }
}

/// Why a file is not edited here at all. The words name no file content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Doubt(pub &'static str);

/// One entry of chatq's in a hooks file: this module's, and
/// [crate::hooklive]'s.
pub(crate) struct Slot<'a> {
    pub path: &'a Path,
    pub event: &'a str,
    /// the word of its command that no entry of the user's holds
    pub mark: &'a str,
    /// whether a handler is chatq's
    pub ours: &'a dyn Fn(&Value) -> bool,
    /// the file as begun where there is none
    pub fresh: &'a str,
}

/// Why a file is left alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fail {
    Doubt(Doubt),
    /// It is left alone, in these words.
    Kept(String),
}

impl Fail {
    pub(crate) fn say(&self) -> &str {
        match self {
            Fail::Doubt(d) => d.0,
            Fail::Kept(s) => s,
        }
    }
}

pub(crate) enum Act {
    Nothing,
    Write { text: String, bom: bool },
    Delete,
}

/// `permit.chatsIn` as read from config.json.
pub fn chats_in(cfg: &Value) -> Vec<Tool> {
    let list = get(get(Some(cfg), "permit"), "chatsIn").and_then(Value::as_array);
    Tool::ALL
        .into_iter()
        .filter(|t| {
            list.is_some_and(|l| l.iter().filter_map(Value::as_str).any(|v| ieq(v, t.word())))
        })
        .collect()
}

/// `permit.chats`: on unless set, and once set for JSON true alone.
pub fn chats_on(cfg: &Value) -> bool {
    match get(get(Some(cfg), "permit"), "chats") {
        None | Some(Value::Null) => true,
        Some(v) => v.is_boolean() && truthy(Some(v)),
    }
}

// --- the entry -------------------------------------------------------------

/// The entry as the CLI's file holds it, or None for a path no command line
/// can carry. Codex runs a command in the session's shell, so it goes through
/// `cmd.exe /d /c call`; Copilot CLI takes the exe and its arguments.
fn entry(tool: Tool, exe: &str, root: &str) -> Option<Value> {
    let root = root.trim_end_matches(['\\', '/']);
    if tool == Tool::Codex {
        if format!("{exe}{root}").contains(['%', '$', '`', '!', '^', '&', '"', ',', ';', '=']) {
            return None;
        }
        let cmd = format!(
            "cmd.exe /d /c call \"{}\" permit-hook --root \"{}\" --provider codex",
            exe.replace('/', "\\"),
            root.replace('/', "\\")
        );
        return Some(json!({"matcher": "*",
            "hooks": [{"type": "command", "command": cmd, "timeout": 43260}]}));
    }
    Some(
        json!({"type": "command", "matcher": "bash|powershell", "exec": exe,
        "args": ["permit-hook", "--root", root, "--provider", "copilotcli"],
        "timeoutSec": 43260}),
    )
}

/// PowerShell's `[string]` of a value, for the few an entry holds.
fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}

/// What a handler runs, on one line: its command, or its exe and arguments.
pub(crate) fn line_of(handler: &Value) -> String {
    let mut line = vec![
        text(get(Some(handler), "command")),
        text(get(Some(handler), "exec")),
    ];
    match get(Some(handler), "args") {
        Some(Value::Array(a)) => line.extend(a.iter().map(|v| text(Some(v)))),
        v => line.push(text(v)),
    }
    line.join(" ")
}

/// Is one handler chatq's for that CLI: the exe's name, the word
/// `permit-hook` and the provider, in that order. An entry naming PowerShell
/// is not.
fn is_ours(handler: &Value, tool: Tool) -> bool {
    let re = format!(r"(?i)chatqd.*\bpermit-hook\b.*--provider {}\b", tool.word());
    regex::Regex::new(&re).is_ok_and(|re| re.is_match(&line_of(handler)))
}

// --- the text edit ---------------------------------------------------------

/// One member of an object, or item of an array: the offsets of its start,
/// its value and the value's end.
struct Part<'a> {
    key: Option<&'a str>,
    start: usize,
    value: usize,
    end: usize,
}

/// The parts of the object or array that opens at `at`, and the offset of the
/// closing bracket. None for a text that is not JSON.
fn parts(json: &str, at: usize) -> Option<(Vec<Part<'_>>, usize)> {
    let b = json.as_bytes();
    let object = b.get(at) == Some(&b'{');
    let mut out = Vec::new();
    let mut i = ws(json, at + 1);
    while i < b.len() && b[i] != b'}' && b[i] != b']' {
        let start = i;
        let mut key = None;
        if object {
            let ke = string_end(json, i)?;
            key = Some(json.get(i + 1..ke - 1)?);
            i = ws(json, ws(json, ke) + 1);
        }
        let end = skip_value(json, i)?;
        if end <= i {
            return None;
        }
        out.push(Part {
            key,
            start,
            value: i,
            end,
        });
        i = ws(json, end);
        if i < b.len() && b[i] == b',' {
            i = ws(json, i + 1);
        }
    }
    Some((out, i))
}

/// A string as `ConvertTo-Json` writes it: 5.1 writes `< > & '` as `\u00xx`.
fn quoted(s: &str, fl: Flavour) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if c < ' '
                || matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}')
                || (fl == Flavour::Desktop && matches!(c, '<' | '>' | '&' | '\'')) =>
            {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `value` laid out under `pad` by `unit`; on one line when `unit` is empty.
fn indented(value: &Value, pad: &str, unit: &str, eol: &str, fl: Flavour) -> String {
    let deep = format!("{pad}{unit}");
    let colon = if unit.is_empty() { ":" } else { ": " };
    let (open, shut, items): (_, _, Vec<String>) = match value {
        Value::Object(m) => (
            '{',
            '}',
            m.iter()
                .map(|(k, v)| format!("\"{k}\"{colon}{}", indented(v, &deep, unit, eol, fl)))
                .collect(),
        ),
        Value::Array(a) => (
            '[',
            ']',
            a.iter()
                .map(|v| indented(v, &deep, unit, eol, fl))
                .collect(),
        ),
        Value::String(s) => return quoted(s, fl),
        v => return v.to_string(),
    };
    if unit.is_empty() {
        return format!("{open}{}{shut}", items.join(","));
    }
    let sep = format!(",{eol}{deep}");
    format!("{open}{eol}{deep}{}{eol}{pad}{shut}", items.join(&sep))
}

/// `json` with one more member (`key`) or item at the end of the container at
/// `at`, spaced as the one before it.
pub(crate) fn add_part(
    json: &str,
    at: usize,
    value: &Value,
    key: Option<&str>,
    mut unit: &str,
    eol: &str,
    fl: Flavour,
) -> Option<String> {
    let (parts, close) = parts(json, at)?;
    let line = json[..at].rfind('\n').map_or(0, |i| i + 1);
    let head = &json[line..at];
    let outer = &head[..head.len() - head.trim_start_matches([' ', '\t']).len()];
    let (pad, gap) = match parts.last() {
        Some(last) => {
            let before = &json[at + 1..last.start];
            let gap = &before[before.trim_end().len()..];
            match gap.rfind('\n') {
                Some(n) => (gap[n + 1..].to_string(), gap.to_string()),
                None => {
                    unit = "";
                    (String::new(), gap.to_string())
                }
            }
        }
        None => {
            let pad = format!("{outer}{unit}");
            let gap = if unit.is_empty() {
                String::new()
            } else {
                format!("{eol}{pad}")
            };
            (pad, gap)
        }
    };
    let mut text = indented(value, &pad, unit, eol, fl);
    if let Some(k) = key {
        let colon = if unit.is_empty() { ":" } else { ": " };
        text = format!("\"{k}\"{colon}{text}");
    }
    Some(match parts.last() {
        Some(last) => format!("{},{gap}{text}{}", &json[..last.end], &json[last.end..]),
        None => {
            let after = if unit.is_empty() {
                String::new()
            } else {
                format!("{eol}{outer}")
            };
            format!("{}{gap}{text}{after}{}", &json[..=at], &json[close..])
        }
    })
}

/// `json` without part `index` of the container at `at`; what [add_part] put
/// is taken back to the byte.
pub(crate) fn remove_part(json: &str, at: usize, index: usize) -> Option<String> {
    let (parts, close) = parts(json, at)?;
    let p = parts.get(index)?;
    let (from, to) = if parts.len() == 1 {
        (at + 1, close)
    } else if index == parts.len() - 1 {
        (parts[index - 1].end, p.end)
    } else {
        (p.start, parts[index + 1].start)
    };
    Some(format!("{}{}", &json[..from], &json[to..]))
}

/// The value of member `key` of the object at `at`, and its index.
pub(crate) fn find(json: &str, at: usize, key: &str) -> Option<(usize, usize)> {
    let (parts, _) = parts(json, at)?;
    parts
        .iter()
        .enumerate()
        .find(|(_, p)| p.key == Some(key))
        .map(|(i, p)| (p.value, i))
}

/// A hooks file's text with chatq's handlers of the slot taken out and, given
/// `add`, that one put at the end of the event's list. A group that held
/// chatq's handler alone goes with it, and a list or a hooks object left
/// empty by that goes too. The text has to be strict JSON ([strict]).
fn edit(json: &str, slot: &Slot, add: Option<&Value>, fl: Flavour) -> Result<String, Fail> {
    let broken = || Fail::Doubt(Doubt("it is not JSON"));
    let kept = |s: String| Err(Fail::Kept(s));
    let ev = slot.event;
    let eol = if json.contains("\r\n") { "\r\n" } else { "\n" };
    let re = regex::Regex::new(r"\n([ \t]+)\S").map_err(|_| broken())?;
    let mut unit = match re.captures(json) {
        Some(c) => c[1].to_string(),
        None if json.trim_end().contains('\n') => "  ".to_string(),
        None => String::new(),
    };
    if unit.len() > 4 {
        unit = "  ".to_string();
    }
    let not_object = || kept("it is not a JSON object".to_string());
    let Some(root) = json.find('{') else {
        return not_object();
    };
    if !json[..root]
        .trim_matches(['\u{feff}', ' ', '\t', '\r', '\n'])
        .is_empty()
    {
        return not_object();
    }
    let b = |i: usize| json.as_bytes().get(i).copied();
    let hooks = find(json, root, "hooks");
    if hooks.is_some_and(|(at, _)| b(at) != Some(b'{')) {
        return kept("its hooks are no object".to_string());
    }
    let list = hooks.and_then(|(at, _)| find(json, at, ev));
    if list.is_some_and(|(at, _)| b(at) != Some(b'[')) {
        return kept(format!("its {ev} is no list"));
    }

    let mut out = json.to_string();
    let mut removed = false;
    if let Some((list_at, _)) = list {
        let (items, _) = parts(json, list_at).ok_or_else(broken)?;
        for (i, item) in items.iter().enumerate().rev() {
            let o: Value =
                serde_json::from_str(&json[item.value..item.end]).map_err(|_| broken())?;
            if !o.is_object() {
                return Err(Fail::Doubt(Doubt("an entry in it is no object")));
            }
            let inner: Vec<&Value> = match get(Some(&o), "hooks") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(a)) => a.iter().collect(),
                Some(v) => vec![v],
            };
            if inner.iter().any(|h| !h.is_object()) {
                return Err(Fail::Doubt(Doubt("a handler in it is no object")));
            }
            let mine: Vec<usize> = (0..inner.len())
                .filter(|j| (slot.ours)(inner[*j]))
                .collect();
            let whole = (slot.ours)(&o) || (!mine.is_empty() && mine.len() == inner.len());
            if whole {
                out = remove_part(&out, list_at, i).ok_or_else(broken)?;
                removed = true;
                continue;
            }
            if mine.is_empty() {
                continue;
            }
            removed = true;
            // the items before this one are untouched, so its offsets hold
            let (at, _) = find(&out, item.value, "hooks").ok_or_else(broken)?;
            for j in mine.iter().rev() {
                out = remove_part(&out, at, *j).ok_or_else(broken)?;
            }
        }
    }
    if let Some(e) = add {
        let (at, value, key) = match (hooks, list) {
            (None, _) => {
                let mut m = serde_json::Map::new();
                m.insert(ev.to_string(), json!([e]));
                (root, Value::Object(m), Some("hooks"))
            }
            (Some((at, _)), None) => (at, json!([e]), Some(ev)),
            (Some(_), Some((at, _))) => (at, e.clone(), None),
        };
        return add_part(&out, at, &value, key, &unit, eol, fl).ok_or_else(broken);
    }
    if let (true, Some((hooks_at, hooks_i)), Some((list_at, list_i))) = (removed, hooks, list)
        && parts(&out, list_at).ok_or_else(broken)?.0.is_empty()
    {
        out = remove_part(&out, hooks_at, list_i).ok_or_else(broken)?;
        if parts(&out, hooks_at).ok_or_else(broken)?.0.is_empty() {
            out = remove_part(&out, root, hooks_i).ok_or_else(broken)?;
        }
    }
    Ok(out)
}

// --- strict JSON -----------------------------------------------------------

/// Walks a JSON value for the things 5.1 and pwsh 7 each read in their own
/// way.
struct Walk<'a> {
    depth: usize,
    doubt: &'a mut Option<&'static str>,
}

impl Walk<'_> {
    fn deeper<E: serde::de::Error>(&mut self) -> Result<(), E> {
        if self.depth >= DEPTH {
            *self.doubt = Some("it is nested too deeply");
            return Err(E::custom("deep"));
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Walk<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Walk<'_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("JSON")
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<(), A::Error> {
        self.deeper::<A::Error>()?;
        while seq
            .next_element_seed(Walk {
                depth: self.depth + 1,
                doubt: self.doubt,
            })?
            .is_some()
        {}
        Ok(())
    }
    fn visit_map<A: MapAccess<'de>>(mut self, mut map: A) -> Result<(), A::Error> {
        self.deeper::<A::Error>()?;
        let mut seen = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if key.is_empty() || !seen.insert(key.to_lowercase()) {
                *self.doubt = Some("it has an empty key, or two that differ by case alone");
                return Err(A::Error::custom("key"));
            }
            map.next_value_seed(Walk {
                depth: self.depth + 1,
                doubt: self.doubt,
            })?;
        }
        Ok(())
    }
}

pub(crate) fn strict(text: &str) -> Result<(), Doubt> {
    let mut doubt = None;
    let mut d = serde_json::Deserializer::from_str(text);
    let ok = Walk {
        depth: 0,
        doubt: &mut doubt,
    }
    .deserialize(&mut d)
    .and_then(|()| d.end())
    .is_ok();
    if ok {
        Ok(())
    } else {
        Err(Doubt(doubt.unwrap_or("it is not strict JSON")))
    }
}

// --- the files -------------------------------------------------------------

/// A link or another reparse point, which a swap would replace by a file.
pub(crate) fn is_link(path: &Path) -> bool {
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}

/// Is the word `mark` in it, in any case.
fn names_hook(bytes: &[u8], mark: &str) -> bool {
    String::from_utf8_lossy(bytes).to_lowercase().contains(mark)
}

/// What one file needs: its entry added or renewed with `want`, taken out
/// without. Reads, and writes nothing.
fn step(ctx: &Ctx, tool: Tool, want: bool) -> Result<Act, Fail> {
    let add = match ctx.exe.filter(|_| want) {
        Some(x) => Some(entry(tool, x, ctx.root).ok_or_else(uncarried)?),
        None => None,
    };
    let slot = Slot {
        path: &ctx.file(tool),
        event: tool.event(),
        mark: "permit-hook",
        ours: &|h| is_ours(h, tool),
        fresh: tool.fresh(),
    };
    step_of(&slot, add.as_ref(), ctx.fl)
}

pub(crate) fn uncarried() -> Fail {
    Fail::Kept("chatq's folder has a character no command line carries".to_string())
}

/// [step] of any slot: `add` put in or renewed, or chatq's entry taken out.
pub(crate) fn step_of(slot: &Slot, add: Option<&Value>, fl: Flavour) -> Result<Act, Fail> {
    let path = slot.path;
    let there = match std::fs::symlink_metadata(path) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(Fail::Kept(e.to_string())),
    };
    if !there && add.is_none() {
        return Ok(Act::Nothing);
    }
    // a swap would put a file where the link was
    if there && is_link(path) {
        let holds = std::fs::read(path).is_ok_and(|b| names_hook(&b, slot.mark));
        if add.is_none() && !holds {
            return Ok(Act::Nothing);
        }
        return Err(Fail::Doubt(Doubt("it is a link")));
    }
    let mut bom = false;
    let mut old = slot.fresh.to_string();
    if there {
        let bytes = std::fs::read(path).map_err(|e| Fail::Kept(e.to_string()))?;
        bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
        let body = if bom { &bytes[3..] } else { &bytes[..] };
        let holds = names_hook(body, slot.mark);
        old = match std::str::from_utf8(body) {
            Ok(t) => t.to_string(),
            Err(_) if add.is_some() || holds => {
                return Err(Fail::Doubt(Doubt("it is not UTF-8")));
            }
            Err(_) => return Err(Fail::Kept("it is not UTF-8".to_string())),
        };
        // off, and nothing of chatq's in it: not read any further
        if add.is_none() && !holds {
            return Ok(Act::Nothing);
        }
        if old.trim().is_empty() {
            old = "{}".to_string();
        }
        strict(&old).map_err(Fail::Doubt)?;
    }
    let new = edit(&old, slot, add, fl)?;
    strict(&new).map_err(Fail::Doubt)?;
    if there && new == old {
        return Ok(Act::Nothing);
    }
    // a file left holding nothing is one chatq made
    let bare = |s: &str| -> String { s.chars().filter(|c| !c.is_whitespace()).collect() };
    let left = bare(&new);
    if add.is_none() && (left == "{}" || left == bare(slot.fresh)) {
        return Ok(Act::Delete);
    }
    Ok(Act::Write { text: new, bom })
}

/// The file as it was beside it as `.bak`, then the new one swapped in. A
/// read-only `.bak` is written over, as `Copy-Item -Force` does; a file in
/// `backed` has its `.bak` of this operation already, which stays.
pub(crate) fn apply(path: &Path, act: &Act, backed: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if path.exists() && !backed.iter().any(|p| p == path) {
        let mut bak = path.as_os_str().to_owned();
        bak.push(".bak");
        if let Ok(m) = std::fs::metadata(&bak)
            && m.is_file()
            && m.permissions().readonly()
        {
            let mut p = m.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            std::fs::set_permissions(&bak, p)?;
        }
        std::fs::copy(path, bak)?;
        backed.push(path.to_path_buf());
    }
    match act {
        Act::Nothing => Ok(()),
        Act::Delete => std::fs::remove_file(path),
        Act::Write { text, bom } => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let bom = if *bom { "\u{feff}" } else { "" };
            crate::fsx::save_text(path, &format!("{bom}{text}"))
        }
    }
}

/// What [plan] found: per tool, why its file will be left alone.
pub struct Plan {
    kept: [Option<String>; 2],
}

/// Both files read and edited in memory, for the config as it is about to be:
/// `chats` on or off, `list` as chatsIn names them. Nothing is written. A
/// [Doubt] means neither the config nor a file is to be touched here.
pub fn plan(ctx: &Ctx, chats: bool, list: &[Tool]) -> Result<Plan, Doubt> {
    let mut kept = [None, None];
    for (i, tool) in Tool::ALL.into_iter().enumerate() {
        match step(ctx, tool, chats && list.contains(&tool)) {
            Ok(_) => {}
            Err(Fail::Doubt(d)) => return Err(d),
            Err(f) => kept[i] = Some(f.say().to_string()),
        }
    }
    Ok(Plan { kept })
}

/// One line for the window.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub tone: &'static str,
    pub code: Option<&'static str>,
}

#[derive(Debug, Default)]
pub struct Synced {
    pub lines: Vec<Line>,
    /// A file could not be changed for a reason [plan] did not see: the tool
    /// and the line about it.
    pub failed: Option<(Tool, String)>,
}

/// Each CLI's hook as the config has it: added where permit.chats is on,
/// chatsIn names it and chatqd is in use, removed otherwise. `backed` is the
/// files backed up so far in this operation ([apply]).
pub fn sync(ctx: &Ctx, cfg: &Value, plan: Option<&Plan>, backed: &mut Vec<PathBuf>) -> Synced {
    let chats = chats_on(cfg);
    let list = chats_in(cfg);
    let native = ctx.exe.is_some();
    let mut out = Synced::default();
    let mut say = |text: String, tone, code| {
        out.lines.push(Line { text, tone, code });
    };
    if !list.is_empty() && !chats {
        let names: Vec<&str> = list.iter().map(|t| t.name()).collect();
        say(
            format!(
                "approvals in {} chats start with chatnotify -PermitChats on",
                names.join(" and ")
            ),
            "warn",
            Some("permit-in-off"),
        );
    } else if !list.is_empty() && !native {
        say(
            "approvals in Codex and Copilot CLI chats need chatqd, which is not in use here - no hook added"
                .to_string(),
            "warn",
            Some("permit-in-no-chatqd"),
        );
    }
    let mut failed = None;
    for (i, tool) in Tool::ALL.into_iter().enumerate() {
        let want = chats && native && list.contains(&tool);
        let path = ctx.file(tool);
        let done = step(ctx, tool, want).and_then(|act| {
            if matches!(act, Act::Nothing) {
                return Ok(false);
            }
            apply(&path, &act, backed)
                .map(|()| true)
                .map_err(|e| Fail::Kept(e.to_string()))
        });
        let (name, shown) = (tool.name(), path.display());
        match done {
            Err(f) => {
                let text = format!(
                    "approvals in {name} chats: {shown} was left alone: {}",
                    f.say()
                );
                if plan.is_some_and(|p| p.kept[i].as_deref() != Some(f.say())) {
                    failed = Some((tool, text.clone()));
                }
                say(text, "warn", Some("permit-in-kept"));
            }
            Ok(false) => {}
            Ok(true) if !want => say(
                format!("approvals in {name} chats off - chatq's hook taken out of {shown}"),
                "dim",
                None,
            ),
            Ok(true) if tool == Tool::Codex => say(
                "approvals in Codex chats on, only while you are away from the PC - Codex runs no new hook until you trust it: start codex and pick it under /hooks"
                    .to_string(),
                "ok",
                None,
            ),
            Ok(true) => say(
                "approvals in Copilot CLI chats on, only while you are away - restart copilot. Its hook runs before its own rules: a command it would have run or refused unasked is held and sent to the phone too, and an Allow there goes past a deny rule of yours"
                    .to_string(),
                "warn",
                Some("permit-in-copilot"),
            ),
        }
    }
    out.failed = failed;
    out
}

#[cfg(test)]
mod tests;
