//! The claude provider of [src/providers.ps1](src/providers.ps1): its
//! `Discover`, `Describe` and `IsEmpty`.

use super::Rec;
use super::scan::{self, Found};
use crate::cutoff::get_json_string;
use crate::recent::{sidecar_raw, unescape_json};
use crate::tail::{lf_fwd, like_has, read_claude_prompt_in};
use crate::types::Env;
use crate::words::format_title;
use chatq_core::time::Flavour;
use std::path::Path;

/// A ghost, which holds state lines only, is no bigger than this.
const GHOST: i64 = 65_536;

/// `^[0-9a-fA-F-]{36}$`
fn uuid_like(base: &str) -> bool {
    base.len() == 36 && base.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// `projects/<slug>/<uuid>.jsonl`, one folder deep: a recursive sweep also
/// drags in workflow journals and agent transcripts, which are not chats.
pub(super) fn discover(home: &Path) -> Vec<Found> {
    let root = home.join("projects");
    let mut out = Vec::new();
    if !root.exists() {
        return out;
    }
    for (name, _) in scan::list(&root).dirs {
        let dir = root.join(name);
        for (name, md) in scan::list(&dir).files {
            if let Some(f) = scan::found(&dir, &name, &md)
                && uuid_like(&f.base)
            {
                out.push(f);
            }
        }
    }
    out
}

/// `Describe`: None where the file will not read.
pub(super) fn describe(f: &Found, env: &Env) -> Option<Rec> {
    let (fl, zone) = (env.fl, env.zone);
    let p = scan::head_tail_prompts(
        &f.path,
        &["\"type\":\"user\""],
        &|l| read_claude_prompt_in(l, fl, zone),
        fl,
    )?;
    // subagent transcripts are flagged on line 1; the GUI hides them too
    let line1 = match lf_fwd(&p.head, 0) {
        Some(i) => &p.head[..i],
        None => &p.head,
    };
    let hidden = like_has(line1, "\"isSidechain\":true", fl);
    let mut title = String::new();
    let mut source = "first message";
    for (key, how) in [("customTitle", "renamed"), ("aiTitle", "auto")] {
        for t in [&p.tail, &p.head] {
            if title.is_empty() {
                title = get_json_string(t, key).unwrap_or_default();
                if !title.is_empty() {
                    source = how;
                }
            }
        }
    }
    // the raw JSON text: a title holding a quote came through as \"
    if !title.is_empty() {
        title = unescape_json(&title, fl);
    }
    if title.is_empty()
        && let Some((s, true)) = sidecar_raw(&f.path, &f.base, env)
    {
        title = s;
        source = "renamed";
    }
    if title.is_empty() {
        title = p.first.first().cloned().unwrap_or_default();
    }
    Some(Rec {
        id: f.base.clone(),
        title: format_title(&title, 60),
        titled: source,
        group: f.path.parent()?.file_name()?.to_string_lossy().into_owned(),
        cwd: None,
        hidden,
        when: scan::when_of(&p, f.mtime, fl, zone),
        first: p.first,
        last: p.last,
    })
}

/// `IsEmpty`: a ghost, written when the GUI opens a chat whose transcript is
/// gone, holds only ai-title, mode and atis-latch state lines. A file that
/// will not read is no ghost.
pub(super) fn is_empty(path: &Path, len: i64, fl: Flavour) -> bool {
    if len > GHOST {
        return false;
    }
    scan::read_all_text(path, fl).is_some_and(|t| {
        !like_has(&t, "\"type\":\"user\"", fl) && !like_has(&t, "\"type\":\"assistant\"", fl)
    })
}

#[cfg(test)]
mod tests {
    use super::super::testkit::{Sandbox, env};
    use super::*;

    const ID: &str = "11111111-2222-3333-4444-555555555555";

    fn user(text: &str) -> String {
        format!(
            "{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"{text}\"}},\"timestamp\":\"2026-11-01T01:00:00Z\"}}"
        )
    }

    #[test]
    fn only_a_uuid_named_jsonl_one_folder_deep_is_found() {
        let sb = Sandbox::new("claude-discover");
        let p = sb.claude.join("projects");
        for (dir, name) in [
            ("a-slug", format!("{ID}.jsonl")),
            ("a-slug", format!("{}.JSONL", ID.replace('1', "a"))),
            ("a-slug", "notes.jsonl".to_string()),
            ("a-slug", format!("{ID}.json")),
            ("b-slug", format!("{ID}.jsonl")),
        ] {
            sb.put(&p.join(dir).join(name), "x");
        }
        // two folders down: a subagent's
        sb.put(&p.join("a-slug").join(ID).join(format!("{ID}.jsonl")), "x");
        let names: Vec<String> = discover(&sb.claude)
            .iter()
            .map(|f| {
                f.path
                    .strip_prefix(&p)
                    .expect("under")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names.iter().any(|n| n.ends_with(".JSONL")));
        assert!(discover(&sb.claude.join("no-such-home")).is_empty());
    }

    #[test]
    fn a_title_is_the_rename_then_the_ai_title_then_the_sidecar_then_the_prompt() {
        let sb = Sandbox::new("claude-title");
        let p = sb.claude.join("projects").join("slug");
        let env = env(&sb);
        let describe_text = |name: &str, text: &str| {
            let path = p.join(format!("{name}.jsonl"));
            sb.put(&path, text);
            let f = scan::found(&p, &format!("{name}.jsonl"), &path.metadata().expect("md"))
                .expect("found");
            describe(&f, &env).expect("described")
        };
        let ai = "{\"type\":\"ai-title\",\"aiTitle\":\"By the AI\"}";
        let renamed = "{\"type\":\"custom-title\",\"customTitle\":\"Say \\\"hi\\\"\"}";
        let one = user("first words");
        let r = describe_text(ID, &format!("{one}\n{ai}\n{renamed}\n"));
        assert_eq!((r.title.as_str(), r.titled), ("Say \"hi\"", "renamed"));
        assert_eq!(r.group, "slug");
        assert_eq!(r.first, ["first words"]);
        let ai_only = describe_text(&ID.replace('1', "2"), &format!("{one}\n{ai}\n"));
        assert_eq!(
            (ai_only.title.as_str(), ai_only.titled),
            ("By the AI", "auto")
        );
        let id3 = ID.replace('1', "3");
        sb.put(
            &p.join(&id3).join("custom-title.json"),
            "{\"customTitle\":\"From the side\"}",
        );
        let side = describe_text(&id3, &format!("{one}\n"));
        assert_eq!(
            (side.title.as_str(), side.titled),
            ("From the side", "renamed")
        );
        let bare = describe_text(&ID.replace('1', "4"), &format!("{one}\n"));
        assert_eq!(
            (bare.title.as_str(), bare.titled),
            ("first words", "first message")
        );
        let none = describe_text(&ID.replace('1', "5"), "{\"type\":\"mode\"}\n");
        assert_eq!(none.title, "(empty)");
        // a sidechain is kept, hidden
        let side = describe_text(
            &ID.replace('1', "6"),
            &format!("{{\"isSidechain\":true,{}\n{one}\n", "\"type\":\"user\"}"),
        );
        assert!(side.hidden);
        assert!(!r.hidden);
    }

    #[test]
    fn a_ghost_has_no_user_or_assistant_line_and_a_big_file_is_none() {
        let sb = Sandbox::new("claude-ghost");
        let (ghost, chat, big) = (sb.root.join("g"), sb.root.join("c"), sb.root.join("b"));
        sb.put(&ghost, "{\"type\":\"mode\"}\n{\"aiTitle\":\"x\"}\n");
        sb.put(&chat, &user("hello"));
        sb.put(&big, &" ".repeat(70_000));
        let fl = Flavour::Desktop;
        assert!(is_empty(&ghost, 30, fl));
        assert!(!is_empty(&chat, 200, fl));
        assert!(!is_empty(&big, 70_000, fl));
        assert!(!is_empty(&sb.root.join("missing"), 0, fl));
    }
}
