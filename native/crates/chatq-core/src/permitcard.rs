//! What the phone and the desk device are shown of a permission request.
//!
//! [permit_excerpt] is for the phone's card and the desk device's
//! (docs/desk-device-spec.md 8.3): the command, an edit's path and line
//! counts, a write's size and start, a URL, else the input as compact JSON,
//! with secrets hidden. Pinned by the `permit-excerpt` vector
//! (native/vectors/permit-excerpt.json).
//!
//! [card_json] is the card's plaintext, and [push_text] the words of the
//! push. Pinned by the `permit-card` vector (native/vectors/permit-card.json).

use crate::culture::Culture;
use crate::jobs::ps_int;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::permitcli;
use crate::permitrun::json_compact;
use crate::redact::hide_secrets;
use crate::risk::Risk;
use crate::time::{Flavour, Instant, Zone};
use serde_json::{Map, Value};
use std::path::Path;

const ELLIPSIS: char = '\u{2026}';

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// The most bytes of UTF-8 a card's plaintext may be, its labels aside: the
/// sealed card then stays under some 950 characters and Join's URL under
/// 1900. The labels, 11 bytes at most, come after the budget, so they cut
/// nothing of a card that fits without them; sealed that is one AES block
/// more.
const CARD_MAX: usize = 600;

/// `@{ What; Detail; Hidden }`. `hidden`: `what` is not the whole call - it was
/// redacted or cut, or the call writes text it leaves out. A detail cut or
/// redacted does not set it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Excerpt {
    pub what: String,
    pub detail: String,
    pub hidden: bool,
}

/// The most of an edit's new text, or of a written file, that is shown.
const START: usize = 200;

fn past_start(text: &str) -> bool {
    text.encode_utf16().count() > START
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// At most `max` UTF-16 units, no character split, and then an ellipsis.
fn cut(text: &str, max: usize) -> String {
    let u: Vec<u16> = text.encode_utf16().collect();
    if u.len() <= max {
        return text.to_string();
    }
    let split = max > 0 && (0xD800..0xDC00).contains(&u[max - 1]);
    let kept = &u[..max - usize::from(split)];
    format!("{}{ELLIPSIS}", String::from_utf16_lossy(kept))
}

/// `$s -split "`r?`n"`.
fn split(s: &str) -> Vec<&str> {
    let mut out: Vec<&str> = s.split('\n').collect();
    let last = out.len() - 1;
    for l in &mut out[..last] {
        *l = l.strip_suffix('\r').unwrap_or(l);
    }
    out
}

fn lines(v: Option<&Value>) -> usize {
    if truthy(v) {
        split(&to_ps_string(v)).len()
    } else {
        0
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// One UTF-16 character as OrdinalIgnoreCase folds it: the simple upper case.
fn upper(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

/// The path within the chat's folder, else as it came.
fn rel(path: &str, cwd: &str) -> String {
    if cwd.is_empty() || path.is_empty() {
        return path.to_string();
    }
    let folder = format!("{}\\", cwd.replace('/', "\\").trim_end_matches('\\'));
    let full = path.replace('/', "\\");
    let mut rest = full.chars();
    for c in folder.chars() {
        if rest.next().is_none_or(|x| upper(x) != upper(c)) {
            return path.to_string();
        }
    }
    rest.collect()
}

/// `ConvertTo-Json -Depth 6`: an object or list past the depth is its
/// `[string]`.
fn clamp(v: &Value, depth: usize) -> Value {
    match v {
        Value::Array(_) | Value::Object(_) if depth > 6 => Value::String(to_ps_string(Some(v))),
        Value::Array(a) => Value::Array(a.iter().map(|x| clamp(x, depth + 1)).collect()),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), clamp(x, depth + 1)))
                .collect(),
        ),
        v => v.clone(),
    }
}

/// `'{0:0.0} KB'` from 1 KB up, rounded half away from zero as .NET does it.
// The point is the invariant one; PowerShell's `-f` takes the culture's.
fn size(bytes: usize) -> String {
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let tenths = (bytes as u64 * 10 + 512) / 1024;
    format!("{}.{} KB", tenths / 10, tenths % 10)
}

/// `input` is `inputRaw` parsed, None where it did not parse. `network` is
/// a network path: such a path is never looked at.
pub fn permit_excerpt(
    tool: &str,
    input: Option<&Value>,
    cwd: &str,
    fl: Flavour,
    network: &dyn Fn(&str) -> bool,
) -> Excerpt {
    let is = |name: &str| ieq(tool, name);
    let field = |name: &str| get(input, name);
    let text = |name: &str| to_ps_string(field(name));
    let mut detail = String::new();
    let mut hidden = false;
    // Codex's patch is its `command` too
    let what = if is("Bash") || is("PowerShell") || is("apply_patch") {
        let cmd = text("command");
        let head = if is("apply_patch") {
            patch_head(&cmd, cwd)
        } else if truthy(field("dangerouslyDisableSandbox")) {
            "(outside the sandbox)\n".to_string()
        } else {
            String::new()
        };
        let all = split(&cmd);
        let mut what = format!("{head}{}", all[..all.len().min(8)].join("\n"));
        if all.len() > 8 {
            what = format!("{what}\n{ELLIPSIS}");
            hidden = true;
        }
        hidden |= what.encode_utf16().count() > 400;
        detail = cut(&text("description"), 80);
        cut(&what, 400)
    } else if is("Edit") || is("MultiEdit") {
        // `@(...)` of one value or a list; a missing `edits` is one `$null`
        let edits: Vec<Option<&Value>> = if is("MultiEdit") {
            match field("edits") {
                Some(Value::Array(a)) => a.iter().map(Some).collect(),
                e => vec![e],
            }
        } else {
            vec![input]
        };
        let (mut old, mut new) = (0, 0);
        for e in &edits {
            old += lines(get(*e, "old_string"));
            new += lines(get(*e, "new_string"));
        }
        let first = edits
            .first()
            .map_or(String::new(), |e| to_ps_string(get(*e, "new_string")));
        // only the first edit's start is in `what`
        hidden = edits.len() > 1 || past_start(&first);
        let all = edits.iter().any(|e| truthy(get(*e, "replace_all")));
        format!(
            "{}\nreplaces {old} line{} with {new}{}\n{}",
            rel(&text("file_path"), cwd),
            plural(old),
            if all { ", everywhere it appears" } else { "" },
            cut(&first, START)
        )
    } else if is("Write") {
        let path = text("file_path");
        let content = text("content");
        let n = lines(Some(&Value::String(content.clone())));
        let kind = if path.is_empty() {
            "new file"
        } else if network(&path) {
            "writes a network path"
        } else if Path::new(&path).exists() {
            "overwrites"
        } else {
            "new file"
        };
        hidden = past_start(&content);
        format!(
            "{}\n{kind}, {n} line{}, {}\n{}",
            rel(&path, cwd),
            plural(n),
            size(content.len()),
            cut(&content, START)
        )
    } else if is("NotebookEdit") {
        let cell = if truthy(field("cell_id")) {
            format!("cell {}", text("cell_id"))
        } else if field("cell_number").is_some_and(|v| !v.is_null()) {
            format!("cell {}", text("cell_number"))
        } else {
            "a cell".to_string()
        };
        // the cell's new source is never in `what`
        hidden = !text("new_source").is_empty();
        let mode = text("edit_mode");
        let mode = if mode.is_empty() {
            mode
        } else {
            format!(", {mode}")
        };
        format!("{}\n{cell}{mode}", rel(&text("notebook_path"), cwd))
    } else if is("WebFetch") {
        let url = text("url");
        hidden = url.encode_utf16().count() > 400;
        detail = cut(&text("prompt"), 100);
        cut(&url, 400)
    } else {
        // no input (or `null`): pwsh 7 writes it as `null`, 5.1 writes nothing
        let json = match input.filter(|v| !v.is_null()) {
            Some(v) => json_compact(&clamp(v, 0), fl),
            None if fl == Flavour::Core => "null".to_string(),
            None => String::new(),
        };
        hidden = json.encode_utf16().count() > 300;
        cut(&json, 300)
    };
    let shown = hide_secrets(&what, fl);
    Excerpt {
        hidden: hidden || shown != what,
        what: shown,
        detail: hide_secrets(&detail, fl),
    }
}

/// The start of a patch's excerpt: what it does to each file, a line each; ""
/// for one that does not read.
fn patch_head(patch: &str, cwd: &str) -> String {
    permitcli::patch_files(patch)
        .unwrap_or_default()
        .iter()
        .map(|(does, p)| format!("{does} {}\n", rel(p, cwd)))
        .collect()
}

/// Does the call's `card` show what an answer from it has to be judged by:
/// every file of a patch, and all of an MCP call, whose parts chatq cannot
/// weigh. Of any other tool the card says itself that it is cut (`x`).
pub fn shown(tool: &str, input: &Value, cwd: &str, card: &str) -> bool {
    let card: Value = serde_json::from_str(card).unwrap_or_default();
    if permitcli::is_mcp(tool) {
        return card.is_object() && get(Some(&card), "x").is_none();
    }
    if ieq(tool, "apply_patch") {
        let head = patch_head(&to_ps_string(get(Some(input), "command")), cwd);
        return !head.is_empty() && to_ps_string(get(Some(&card), "w")).starts_with(&head);
    }
    true
}

/// `$shrink`: `s` cut to `by` of its length, and at least a unit shorter
/// than it was with its ellipsis.
fn shrink(s: &str, by: f64) -> String {
    let len = units(s);
    // `[int]` rounds half to even
    let max = ((len as f64 * by).round_ties_even() as usize).min(len - 2);
    cut(s.trim_end_matches(ELLIPSIS), max)
}

/// `Split-Path $p.TrimEnd('\\', '/') -Leaf`; a drive is no part of it. Of a
/// drive's root this is `C:`, where Split-Path names the folder PowerShell
/// stands in, and of a share's its name, where 5.1 has nothing.
fn leaf(cwd: &str) -> &str {
    let p = cwd.trim_end_matches(['\\', '/']);
    let name = p.rsplit(['\\', '/']).next().unwrap_or(p);
    let b = name.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return &name[2..];
    }
    name
}

/// The card's plaintext: the tool, what (`w`), Claude's own description
/// (`d`), the folder, the chat's title, the job's number, the digest the
/// answer must name (`h`), the deadline in epoch ms (`u`), and `x` = 1 when
/// `w` is not the whole call - redacted or cut. The call is what there is to
/// judge, so it gives way last: `w` down to 120 first, then Claude's words
/// and the chat's title to a few, then `w` again - a Hangul command keeps its
/// start that way. `r` is the labels' letters ([crate::risk]), where there is
/// one, added once the rest is cut.
pub fn card_json(
    tool: &str,
    excerpt: &Excerpt,
    risk: Risk,
    job: &Value,
    digest: &str,
    until: Instant,
    fl: Flavour,
) -> String {
    let mut w = excerpt.what.clone();
    let mut d = excerpt.detail.clone();
    let mut c = to_ps_string(get(Some(job), "title"));
    if units(&c) > 60 {
        c = cut(&c, 59);
    }
    let cwd = to_ps_string(get(Some(job), "cwd"));
    let mut f = leaf(&cwd).to_string();
    if units(&f) > 40 {
        f = cut(&f, 39);
    }
    let n = ps_int(get(Some(job), "seq"), fl).unwrap_or(0);
    loop {
        let mut o = Map::new();
        o.insert("v".into(), 1.into());
        for (k, s) in [("t", tool), ("w", &w), ("d", &d), ("f", &f), ("c", &c)] {
            o.insert(k.into(), s.into());
        }
        o.insert("n".into(), n.into());
        o.insert("h".into(), digest.into());
        o.insert("u".into(), until.timestamp_millis().into());
        // the call is not all there: redacted, or cut here or above
        if excerpt.hidden || w != excerpt.what {
            o.insert("x".into(), 1.into());
        }
        let json = json_compact(&Value::Object(o.clone()), fl);
        let done = |mut o: Map<String, Value>, json: String| {
            if risk.is_empty() {
                return json;
            }
            o.insert("r".into(), risk.letters().into());
            json_compact(&Value::Object(o), fl)
        };
        if json.len() <= CARD_MAX {
            return done(o, json);
        }
        // each cut is at least a unit shorter, so this ends
        if units(&w) > 120 {
            w = shrink(&w, 0.85);
        } else if units(&d) > 16 {
            d = shrink(&d, 0.7);
        } else if units(&c) > 16 {
            c = shrink(&c, 0.7);
        } else if units(&w) > 2 {
            w = shrink(&w, 0.85);
        } else if units(&d) > 2 {
            d = shrink(&d, 0.7);
        } else if units(&c) > 2 {
            c = shrink(&c, 0.7);
        } else {
            return done(o, json);
        }
    }
}

/// The chat and the kind of call, never the command:
/// Join logs its GETs, and an ntfy alert topic may be read by others.
/// A chat the user runs (`job.live`, [crate::permitlive]) has no queue
/// number: its title alone names it.
pub fn push_text(tool: &str, job: &Value, until: Instant, zone: Zone, culture: &Culture) -> String {
    let is = |names: &[&str]| names.iter().any(|n| ieq(tool, n));
    let what = if is(&["Bash", "PowerShell"]) {
        "asks to run a command".to_string()
    } else if is(&["Edit", "MultiEdit", "apply_patch"]) {
        "asks to edit a file".to_string()
    } else if is(&["Write"]) {
        "asks to write a file".to_string()
    } else if is(&["WebFetch"]) {
        "asks to fetch a web page".to_string()
    } else {
        format!("asks to use {tool}")
    };
    let number = if truthy(get(Some(job), "live")) {
        String::new()
    } else {
        format!("#{} ", to_ps_string(get(Some(job), "seq")))
    };
    format!(
        "{} {DOT} {number}{what} - tap to see it and answer by {}",
        to_ps_string(get(Some(job), "title")),
        culture.hh_mm(&zone.wall(until))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A chat of the user's own has no number in the queue: its title names it.
    #[test]
    fn a_live_chats_push_has_no_number() {
        let say = |job| {
            push_text(
                "Bash",
                &job,
                chrono::Utc::now(),
                Zone::Local,
                &Culture::invariant(),
            )
        };
        let live = say(serde_json::json!({"title": "t", "live": true, "seq": null}));
        assert!(!live.contains('#') && live.starts_with("t "), "{live}");
        let run = say(serde_json::json!({"title": "t", "seq": 3}));
        assert!(run.contains("#3 asks to run a command"), "{run}");
    }

    /// The labels come after the budget: they take nothing from a card.
    #[test]
    fn the_labels_are_added_after_the_cut() {
        let input = json!({"command": format!("git push -f {}", "x ".repeat(600))});
        let e = permit_excerpt("Bash", Some(&input), "C:\\w", Flavour::Desktop, &|_| false);
        let job = json!({"title": "the chat ".repeat(9), "cwd": "C:\\w", "seq": 12});
        let until = "2026-12-25T12:00:00Z".parse().unwrap();
        let card = |risk| {
            let dig = "a".repeat(22);
            card_json("Bash", &e, risk, &job, &dig, until, Flavour::Desktop)
        };
        let plain = card(Risk::default());
        let all = card(Risk {
            deletes: true,
            force_push: true,
            installs: true,
            outside: true,
        });
        assert!(
            plain.len() <= CARD_MAX && !plain.contains("\"r\""),
            "{plain}"
        );
        assert_eq!(
            all,
            format!("{},\"r\":\"dfio\"}}", &plain[..plain.len() - 1])
        );
    }

    #[test]
    fn a_patch_shows_every_file_and_an_mcp_call_all_of_itself() {
        let card = |tool: &str, input: &Value| {
            let e = permit_excerpt(tool, Some(input), "C:\\w", Flavour::Desktop, &|_| false);
            let job = json!({"title": "the chat", "cwd": "C:\\w"});
            let until = "2026-12-25T12:00:00Z".parse().unwrap();
            let risk = Risk::default();
            card_json(
                tool,
                &e,
                risk,
                &job,
                &"a".repeat(64),
                until,
                Flavour::Desktop,
            )
        };
        let is_shown = |tool: &str, input: Value| shown(tool, &input, "C:\\w", &card(tool, &input));
        let patch =
            |body: &str| json!({"command": format!("*** Begin Patch\n{body}*** End Patch")});
        let long = format!(
            "*** Add File: a.rs\n{}*** Delete File: b.rs\n",
            "+x\n".repeat(500)
        );
        assert!(is_shown("apply_patch", patch(&long)));
        let input = patch(&long);
        assert!(card("apply_patch", &input).contains("\"w\":\"adds a.rs\\ndeletes b.rs\\n"));
        let many: String = (0..30)
            .map(|i| format!("*** Delete File: src/folder/file-{i}.rs\n"))
            .collect();
        assert!(!is_shown("apply_patch", patch(&many)));
        assert!(!is_shown("apply_patch", json!({"command": "no patch"})));
        assert!(is_shown(
            "mcp__fs__write",
            json!({"path": "a", "text": "b"})
        ));
        assert!(!is_shown(
            "mcp__fs__write",
            json!({"path": "a", "text": "b ".repeat(300)})
        ));
        assert!(!is_shown(
            "mcp__fs__write",
            json!({"text": "token abc123def"})
        ));
        assert!(
            is_shown("Bash", json!({"command": "ls ".repeat(300)})),
            "x says so"
        );
    }

    #[test]
    fn an_apply_patch_push_says_an_edit() {
        let job = json!({"title": "t", "seq": 1});
        let say = push_text(
            "apply_patch",
            &job,
            chrono::Utc::now(),
            Zone::Local,
            &Culture::invariant(),
        );
        assert!(say.contains("#1 asks to edit a file"), "{say}");
    }
}
