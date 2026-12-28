//! The claude provider of [src/providers.ps1](src/providers.ps1): its
//! `Discover`, `Describe` and `IsEmpty`.

use super::Rec;
use super::scan::{self, Found};
use crate::tail::like_has;
use crate::types::Env;
use chatq_core::describe as shared;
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

/// `Describe`: chatq-core's ([chatq_core::describe::claude]), which the row
/// a job is made from reads too. None where the file will not read.
pub(super) fn describe(f: &Found, env: &Env) -> Option<Rec> {
    let d = shared::claude(&f.path, &f.base, f.mtime, &env.auto())?;
    Some(Rec {
        id: d.id,
        title: d.title,
        titled: d.titled,
        group: d.group,
        cwd: None,
        hidden: d.hidden,
        when: d.when,
        first: d.first,
        last: d.last,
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
