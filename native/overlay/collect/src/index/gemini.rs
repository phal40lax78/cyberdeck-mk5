//! The gemini provider of [src/providers.ps1](src/providers.ps1): its
//! `Discover` and `Describe`, [Read-GeminiPrompt], [Get-GeminiSummary],
//! [Get-GeminiProjectRoots] and its rule of [Test-ChatIndexRowCurrent]
//! ([src/core.ps1](src/core.ps1)), over a `.gemini` folder given to them
//! (native/vectors/index-describe.json; a whole sync's in index-sync.json).

use super::Rec;
use super::scan::{self, Found};
use crate::cutoff::ticks_of_instant;
use crate::types::Env;
use crate::words::format_title;
use chatq_core::autoscan::read::{is_noise_in, ne_word};
use chatq_core::describe::Prompts;
use chatq_core::fsx;
use chatq_core::json::{to_ps_string, truthy};
use chatq_core::live::index::IndexRow;
use chatq_core::live::types::fold;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::transcript::{
    Rec as Line, json_lines_back, lf_fwd, member, net_trim, squash, step,
};
use chatq_core::utf8::read_text;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// `projects.json` turned around: a slug's folder, the slug folded as a
/// PowerShell hashtable's key is.
pub(super) type Roots = HashMap<String, String>;

/// `tmp/<project>/chats/session-*.jsonl`, and nothing below chats: a
/// subagent's file has a folder of its own there.
pub(super) fn discover(home: &Path) -> Vec<Found> {
    let root = home.join("tmp");
    let mut out = Vec::new();
    for (project, _) in scan::list(&root).dirs {
        let chats = root.join(project).join("chats");
        for (name, md) in &scan::list(&chats).files {
            if name
                .get(..8)
                .is_some_and(|p| p.eq_ignore_ascii_case("session-"))
            {
                out.extend(scan::found(&chats, name, md));
            }
        }
    }
    out
}

/// Get-GeminiProjectRoots: `{"projects": {"<folder>": "<slug>"}}`. A file
/// ConvertFrom-Json refuses, two folders differing only in case among them,
/// names none. Read on each call: a sync reads it once and hands it to
/// [describe].
pub(super) fn project_roots(home: &Path, fl: Flavour) -> Roots {
    let mut map = Roots::new();
    let Some(o) = fsx::read_json(&home.join("projects.json"), fl) else {
        return map;
    };
    let Some(projects) = member(&o, "projects").and_then(|(_, p)| p.as_object()) else {
        return map;
    };
    for (folder, slug) in projects {
        if truthy(Some(slug)) {
            map.insert(fold(&to_ps_string(Some(slug))), folder.clone());
        }
    }
    map
}

/// Read-GeminiPrompt: what the user typed, from `displayContent` (what the
/// chat showed) else `content` (what the model got), a string or parts.
fn read_prompt(line: &str, fl: Flavour, zone: Zone) -> Option<String> {
    let mut rec = Line::parse(line.as_bytes(), fl, zone)?;
    let v = rec.v.clone();
    if ne_word(member(&v, "type").map(|(_, t)| t), "user") {
        return None;
    }
    let (key, c) = member(&v, "displayContent")
        .filter(|(_, c)| truthy(Some(c)))
        .or_else(|| member(&v, "content"))?;
    let ptr = step(key);
    let text = match c {
        Value::String(s) if rec.is_string_at(&ptr, c) => s.clone(),
        _ => {
            let items: Vec<(String, &Value)> = match c {
                Value::Array(a) => a
                    .iter()
                    .enumerate()
                    .map(|(i, x)| (format!("{ptr}/{i}"), x))
                    .collect(),
                x => vec![(ptr, x)],
            };
            let mut parts: Vec<String> = Vec::new();
            for (p, x) in items {
                if rec.is_string_at(&p, x) {
                    parts.extend(x.as_str().filter(|s| !s.is_empty()).map(str::to_string));
                } else if let Some((k, t)) = member(x, "text")
                    && truthy(Some(t))
                {
                    parts.push(rec.text_at(&format!("{p}{}", step(k)), t));
                }
            }
            parts.join(" ")
        }
    };
    let text = net_trim(&text);
    (!text.is_empty() && !is_noise_in(text, fl)).then(|| squash(text))
}

/// Get-GeminiSummary: the last `{"$set":{"summary":...}}` line of the tail,
/// else of the head. No skip word applies: a summary may hold one.
fn summary(p: &Prompts, fl: Flavour, zone: Zone) -> Option<String> {
    for text in [&p.tail, &p.head] {
        for line in json_lines_back(text, &["\"summary\""], 200, &[], fl)
            .iter()
            .rev()
        {
            if !line.starts_with("{\"$set\":") {
                continue;
            }
            let Some(mut rec) = Line::parse(line.as_bytes(), fl, zone) else {
                continue;
            };
            let v = rec.v.clone();
            let Some((k, set)) = member(&v, "$set") else {
                continue;
            };
            let Some((n, s)) = member(set, "summary") else {
                continue;
            };
            if rec.is_string_at(&format!("{}{}", step(k), step(n)), s)
                && let Some(s) = s.as_str()
                && !net_trim(s).is_empty()
            {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// `[string](Get-ChatField $meta $name)`; "" for none.
fn field(meta: Option<&mut Line>, name: &str) -> String {
    let Some(rec) = meta else {
        return String::new();
    };
    let v = rec.v.clone();
    member(&v, name).map_or_else(String::new, |(k, x)| rec.text_at(&step(k), x))
}

/// `([0-9a-fA-F]{8})$` of the name, else the name: the file's name carries
/// the start of the id, all there is for a file that lost its first line.
fn id_of(base: &str) -> &str {
    match base.get(base.len().saturating_sub(8)..) {
        Some(t) if t.len() == 8 && t.bytes().all(|b| b.is_ascii_hexdigit()) => t,
        _ => base,
    }
}

/// `Describe`: None where the file will not read. `roots` is
/// [project_roots]'s.
pub(super) fn describe(f: &Found, env: &Env, roots: &Roots) -> Option<Rec> {
    let (fl, zone) = (env.fl, env.zone);
    let p = scan::head_tail_prompts(
        &f.path,
        &["\"type\":\"user\""],
        &|l| read_prompt(l, fl, zone),
        fl,
    )?;
    let line1 = &p.head[..lf_fwd(&p.head, 0).unwrap_or(p.head.len())];
    let mut meta = Line::parse(line1.as_bytes(), fl, zone);
    let mut id = field(meta.as_mut(), "sessionId");
    if id.is_empty() {
        id = id_of(&f.base).to_string();
    }
    let named = summary(&p, fl, zone)
        .or_else(|| Some(field(meta.as_mut(), "summary")).filter(|s| !s.is_empty()));
    let titled = if named.is_some() {
        "auto"
    } else {
        "first message"
    };
    let title = named
        .or_else(|| p.first.first().cloned())
        .unwrap_or_default();
    // the folder is not in the file: projects.json names it for the slug, else
    // the .project_root the CLI leaves in the project's folder
    let project = f.path.parent()?.parent()?;
    let slug = fold(&project.file_name()?.to_string_lossy());
    let cwd = roots.get(&slug).cloned().or_else(|| {
        let marker = project.join(".project_root");
        marker.exists().then(|| {
            let (text, _) = read_text(&std::fs::read(&marker).unwrap_or_default(), fl);
            net_trim(&text).to_string()
        })
    });
    let group = cwd.as_deref().filter(|c| !c.is_empty()).map_or_else(
        || "gemini".to_string(),
        |c| scan::split_leaf(c.trim_end_matches(['\\', '/'])),
    );
    let when: Instant = scan::when_of(&p, f.mtime, fl, zone);
    Some(Rec {
        id,
        title: format_title(&title, 60),
        titled,
        group,
        cwd,
        hidden: false,
        when,
        first: p.first,
        last: p.last,
    })
}

/// Test-ChatIndexRowCurrent's gemini rule: a row with no folder is read again
/// once projects.json is newer than the chat, which may now name it.
pub(super) fn row_current(row: &IndexRow, home: &Path) -> bool {
    if row.cwd.as_deref().is_some_and(|c| !c.is_empty()) {
        return true;
    }
    std::fs::metadata(home.join("projects.json"))
        .and_then(|md| md.modified())
        .map_or(true, |t| ticks_of_instant(Instant::from(t)) <= row.mtime)
}
