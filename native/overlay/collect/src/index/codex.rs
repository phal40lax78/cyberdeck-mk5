//! The codex provider of [src/providers.ps1](src/providers.ps1): its
//! `Discover`, `Describe` and `IsEmpty`, [Read-CodexPrompt] and
//! [Get-CodexThreadNames].

use super::Rec;
use super::scan::{self, Found};
use crate::recent::{CWD, unescape_json};
use crate::tail::Rec as Line;
use crate::types::Env;
use crate::words::format_title;
use chatq_core::json::{get, parse_tolerant_in, to_ps_string, truthy};
use chatq_core::time::{Flavour, Zone};
use chatq_core::transcript::codex_prompt;
use chatq_core::utf8::read_text;
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// A stub is no bigger than this.
const STUB: i64 = 65_536;

static USER_ROLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)"role":\s*"user""#).expect("role regex"));

/// Thread names by id, the id in upper case: a PowerShell hashtable's keys
/// are case-blind.
pub(crate) type Names = HashMap<String, String>;

/// `sessions/**/*.jsonl`: a folder's files, then each folder in turn, as
/// `Get-ChildItem -Recurse` lists them, and no link followed.
// Deferred: DEFERRED.md "Codex threads found from its database"
pub(super) fn discover(home: &Path) -> Vec<Found> {
    fn walk(dir: &Path, out: &mut Vec<Found>) {
        let listing = scan::list(dir);
        for (name, md) in &listing.files {
            out.extend(scan::found(dir, name, md));
        }
        for (name, link) in &listing.dirs {
            if !link {
                walk(&dir.join(name), out);
            }
        }
    }
    let root = home.join("sessions");
    let mut out = Vec::new();
    if root.exists() {
        walk(&root, &mut out);
    }
    out
}

/// Every rollout of `home` with its thread's id, for the overlay's open
/// chats ([crate::codex_live]).
pub(crate) fn rollouts(home: &Path) -> Vec<(String, PathBuf)> {
    discover(home)
        .into_iter()
        .map(|f| (id_of(&f.base).to_string(), f.path))
        .collect()
}

/// Get-CodexThreadNames: Codex names a thread itself and keeps the name in
/// `session_index.jsonl`, never in the rollout. Read as UTF-8, a line at a
/// time; the last line for an id wins.
pub(crate) fn thread_names(home: &Path, fl: Flavour) -> Names {
    let mut map = Names::new();
    let Ok(bytes) = std::fs::read(home.join("session_index.jsonl")) else {
        return map;
    };
    let (text, _) = read_text(&bytes, fl);
    for line in text.split(['\r', '\n']) {
        let Some(o) = parse_tolerant_in(line.as_bytes(), fl).value else {
            continue;
        };
        let (id, name) = (get(Some(&o), "id"), get(Some(&o), "thread_name"));
        if truthy(id) && truthy(name) {
            map.insert(to_ps_string(id).to_uppercase(), to_ps_string(name));
        }
    }
    map
}

/// Read-CodexPrompt: what the user typed on a `role: user` line, or None
/// ([codex_prompt], which the phone's turns read with too).
pub(crate) fn read_prompt(line: &str, fl: Flavour, zone: Zone) -> Option<String> {
    codex_prompt(&mut Line::parse(line.as_bytes(), fl, zone)?, fl)
}

/// `([0-9a-fA-F-]{36})$` of the name, else the name.
fn id_of(base: &str) -> &str {
    let n = base.len();
    match base.get(n.saturating_sub(36)..) {
        Some(t) if n >= 36 && t.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') => t,
        _ => base,
    }
}

/// `Describe`: None where the file will not read.
pub(super) fn describe(f: &Found, env: &Env, names: &Names) -> Option<Rec> {
    let (fl, zone) = (env.fl, env.zone);
    let p = scan::head_tail_prompts(
        &f.path,
        &["\"role\":\"user\"", "\"role\": \"user\""],
        &|l| read_prompt(l, fl, zone),
        fl,
    )?;
    // rollout-<iso>-<uuid>.jsonl: the id is everything after the timestamp
    let id = id_of(&f.base);
    // the whole folder goes on the row, not only its leaf: two sibling repos
    // named alike are told apart by it
    let cwd = CWD
        .captures_iter(&p.head)
        .map(|c| unescape_json(&c[1], fl))
        .filter(|c| !c.is_empty())
        .last();
    let group = cwd
        .as_deref()
        .map_or_else(|| "codex".to_string(), scan::split_leaf);
    let named = names.get(&id.to_uppercase()).filter(|n| !n.is_empty());
    let title = named
        .cloned()
        .or_else(|| p.first.first().cloned())
        .unwrap_or_default();
    Some(Rec {
        id: id.to_string(),
        title: format_title(&title, 60),
        titled: if named.is_some() {
            "thread name"
        } else {
            "first message"
        },
        group,
        cwd,
        hidden: false,
        when: scan::when_of(&p, f.mtime, fl, zone),
        first: p.first,
        last: p.last,
    })
}

/// `IsEmpty`: no user turn in a file this small. A file that will not read
/// is no stub.
pub(super) fn is_empty(path: &Path, len: i64, fl: Flavour) -> bool {
    len <= STUB && scan::read_all_text(path, fl).is_some_and(|t| !USER_ROLE.is_match(&t))
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{Sandbox, env};
    use super::*;

    const ID: &str = "019aaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

    fn turn(role: &str, text: &str) -> String {
        format!(
            "{{\"timestamp\":\"2026-11-01T01:00:00.000Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"{role}\",\"content\":[{{\"type\":\"input_text\",\"text\":\"{text}\"}}]}}}}"
        )
    }

    fn meta(cwd: &str) -> String {
        format!(
            "{{\"timestamp\":\"2026-11-01T00:59:00.000Z\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"x\",\"cwd\":\"{cwd}\"}}}}"
        )
    }

    fn prompt(text: &str) -> Option<String> {
        read_prompt(&turn("user", text), Flavour::Desktop, Zone::Local)
    }

    #[test]
    fn a_prompt_is_what_the_user_typed() {
        assert_eq!(prompt("  fix  the\\n bug ").as_deref(), Some("fix the bug"));
        // the IDE's wrapper: only the request is the prompt
        let wrapped = "# Context from my IDE setup:\\n## Active file: a.rs\\n## My request for Codex:\\n  do it now";
        assert_eq!(prompt(wrapped).as_deref(), Some("do it now"));
        assert_eq!(prompt("# AGENTS.md instructions for x"), None);
        assert_eq!(prompt("# Context from my IDE setup:"), None);
        assert_eq!(prompt("<environment_context>"), None);
        assert_eq!(prompt("Caveat: the messages below"), None);
        // white space alone is a text that trims to nothing, not none: the
        // caller drops empties
        assert_eq!(prompt("   ").as_deref(), Some(""));
        assert_eq!(prompt(""), None);
        assert_eq!(
            read_prompt(&turn("assistant", "hi"), Flavour::Desktop, Zone::Local),
            None
        );
        assert_eq!(read_prompt("not json", Flavour::Desktop, Zone::Local), None);
        // the user's role in any case, the part's type too
        let line = turn("User", "hi").replace("input_text", "INPUT_TEXT");
        assert_eq!(
            read_prompt(&line, Flavour::Desktop, Zone::Local).as_deref(),
            Some("hi")
        );
    }

    #[test]
    fn thread_names_are_read_as_utf8_and_the_last_line_for_an_id_wins() {
        let sb = Sandbox::new("codex-names");
        let idx = sb.codex.join("session_index.jsonl");
        // a mark, a Hangul name, a later one for the same id in another case
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend_from_slice(
            format!(
                "{{\"id\":\"{ID}\",\"thread_name\":\"first\"}}\r\n{{\"id\":\"zz\",\"thread_name\":\"\u{AC00}\u{B098}\"}}\nnot json\n{{\"id\":\"{}\",\"thread_name\":\"second\"}}\n{{\"id\":\"q\"}}\n",
                ID.to_uppercase()
            )
            .as_bytes(),
        );
        sb.put_bytes(&idx, &bytes);
        let n = thread_names(&sb.codex, Flavour::Desktop);
        assert_eq!(n.len(), 2);
        assert_eq!(n[&ID.to_uppercase()], "second");
        assert_eq!(n["ZZ"], "\u{AC00}\u{B098}");
        assert!(thread_names(&sb.root.join("none"), Flavour::Desktop).is_empty());
    }

    #[test]
    fn a_rollout_is_described_with_its_last_folder_and_its_thread_name() {
        let sb = Sandbox::new("codex-describe");
        let day = sb.codex.join("sessions").join("2026").join("11").join("01");
        let name = format!("rollout-2026-11-01T00-59-00-{ID}.jsonl");
        let text = [
            meta(r"D:\\work\\app"),
            turn("user", "first ask"),
            turn("user", "first ask"),
            turn("user", "second ask"),
            "{\"timestamp\":\"2026-11-01T01:30:00.000Z\",\"payload\":{\"cwd\":\"D:\\\\other\\\\repo\"}}"
                .to_string(),
        ]
        .join("\n");
        sb.put(&day.join(&name), &text);
        let found = discover(&sb.codex);
        assert_eq!(found.len(), 1);
        let env = env(&sb);
        let mut names = Names::new();
        let r = describe(&found[0], &env, &names).expect("described");
        assert_eq!(r.id, ID);
        assert_eq!((r.title.as_str(), r.titled), ("first ask", "first message"));
        assert_eq!(r.first, ["first ask", "second ask"]);
        assert_eq!(r.last, ["first ask", "second ask"]);
        assert_eq!(r.cwd.as_deref(), Some(r"D:\other\repo"));
        assert_eq!(r.group, "repo");
        assert!(!r.hidden);
        names.insert(ID.to_uppercase(), "Named".into());
        let r = describe(&found[0], &env, &names).expect("described");
        assert_eq!((r.title.as_str(), r.titled), ("Named", "thread name"));
    }

    #[test]
    fn no_cwd_is_the_group_codex_and_the_other_marker_spacing_is_read() {
        let sb = Sandbox::new("codex-nocwd");
        let path = sb.codex.join("sessions").join("r.jsonl");
        sb.put(
            &path,
            &turn("user", "hi").replace("\"role\":\"user\"", "\"role\": \"user\""),
        );
        let f = &discover(&sb.codex)[0];
        let r = describe(f, &env(&sb), &Names::new()).expect("described");
        assert_eq!((r.cwd, r.group.as_str()), (None, "codex"));
        // no uuid: the whole name is the id
        assert_eq!(r.id, "r");
        assert_eq!(r.first, ["hi"]);
    }

    #[test]
    fn rollouts_come_in_the_order_get_childitem_lists_them() {
        let sb = Sandbox::new("codex-order");
        let s = sb.codex.join("sessions");
        for f in [
            "z.jsonl",
            "a/1.jsonl",
            "a/9.JSONL",
            "b/2.jsonl",
            "c/4.jsonl",
            "c/d/3.jsonl",
            "b/x.txt",
        ] {
            sb.put(&s.join(f), "x");
        }
        let got: Vec<String> = discover(&sb.codex)
            .iter()
            .map(|f| {
                f.path
                    .strip_prefix(&s)
                    .expect("under")
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(
            got,
            [
                "z.jsonl",
                "a/1.jsonl",
                "a/9.JSONL",
                "b/2.jsonl",
                "c/4.jsonl",
                "c/d/3.jsonl"
            ]
        );
    }

    /// `Get-ChildItem -Recurse` lists nothing under a junction, in Windows
    /// PowerShell 5.1 and in pwsh 7 (tried by hand on a `sessions` folder
    /// holding one, 2026-12-07), so neither does this.
    #[cfg(windows)]
    #[test]
    fn a_folder_that_is_a_junction_is_not_gone_into() {
        let sb = Sandbox::new("codex-junction");
        let s = sb.codex.join("sessions");
        sb.put(&s.join("a").join("n.jsonl"), "x");
        sb.put(&sb.root.join("real").join("r.jsonl"), "x");
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(s.join("lnk"))
            .arg(sb.root.join("real"))
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(made, "a junction");
        let got: Vec<_> = discover(&sb.codex)
            .iter()
            .map(|f| {
                f.path
                    .file_name()
                    .expect("name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        // the junction is taken off first, so the sandbox's removal does not
        // go through it into the folder it points at
        let _ = std::process::Command::new("cmd")
            .arg("/C")
            .arg("rmdir")
            .arg(s.join("lnk"))
            .output();
        assert_eq!(got, ["n.jsonl"]);
    }

    #[test]
    fn a_stub_has_no_user_turn_and_a_big_file_is_none() {
        let sb = Sandbox::new("codex-stub");
        let (stub, chat, big) = (sb.root.join("s"), sb.root.join("c"), sb.root.join("b"));
        sb.put(&stub, &meta("D:\\\\x"));
        sb.put(&chat, &turn("user", "hi"));
        sb.put(&big, &" ".repeat(70_000));
        let fl = Flavour::Desktop;
        assert!(is_empty(&stub, 100, fl));
        assert!(!is_empty(&chat, 300, fl));
        assert!(!is_empty(&big, 70_000, fl));
        assert!(!is_empty(&sb.root.join("missing"), 0, fl));
    }
}
