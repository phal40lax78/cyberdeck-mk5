//! The mark, the alert's look, the worktree say and the buttons (spec 4.2).
//!
//! Every function is pure. What a person reads is pinned by the unit tests
//! below, written from the PowerShell (spec D11); the buttons are also held
//! to tests/fixtures/alert-buttons.json, which holds docs/reply.html to the
//! same table.

use chatq_core::checkpoint::limit_text;
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use serde_json::Value;

/// The middle dot between an alert's parts.
pub const DOT: char = '\u{00B7}';

/// `\s+` as one space, then `.Trim()`: how a title or a text is made one
/// line. Rust's whitespace is .NET's `\s` and `Trim`'s.
pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A cut with no ellipsis: at most `max`
/// UTF-16 units, never between the halves of an emoji, and no trim. (The
/// ellipsis form, which trims, is chatq-core's `checkpoint::limit_text`.)
pub fn limit_plain(t: &str, max: usize) -> String {
    let u: Vec<u16> = t.encode_utf16().collect();
    if u.len() <= max {
        return t.to_string();
    }
    let mut n = max;
    if n > 0 && (0xD800..0xDC00).contains(&u[n - 1]) {
        n -= 1;
    }
    String::from_utf16_lossy(&u[..n])
}

/// The mark's code point for an event, looked up as a
/// hashtable does: case-blind.
fn mark_code(event: &str) -> Option<u32> {
    const MARKS: [(&str, u32); 14] = [
        ("done", 0x2705),
        ("needs input", 0x2753),
        ("failed", 0x274C),
        ("started", 0x25B6),
        ("limited", 0x23F8),
        ("overloaded", 0x26A0),
        ("waiting", 0x23F3),
        ("permission", 0x1F510),
        ("usage", 0x1F4CA),
        ("reply", 0x1F4AC),
        ("test", 0x1F514),
        ("pair", 0x1F517),
        ("summary", 0x1F319),
        // a VS Code task that finished ([look]); a failed one keeps failed's
        ("task", 0x1F3C1),
    ];
    MARKS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(event))
        .map(|&(_, cp)| cp)
}

/// An event's mark with the space after it, or "" for an event with none.
/// The three that are text-style by default take U+FE0F, which asks for the
/// emoji.
pub fn mark(event: &str) -> String {
    let Some(cp) = mark_code(event) else {
        return String::new();
    };
    let mut s = String::new();
    s.extend(char::from_u32(cp));
    if matches!(cp, 0x25B6 | 0x23F8 | 0x26A0) {
        s.push('\u{FE0F}');
    }
    s.push(' ');
    s
}

/// An alert's look: `Title`, `Body` and
/// `ToastBody`.
#[derive(Debug, PartialEq, Eq)]
pub struct Look {
    pub title: String,
    pub body: String,
    pub toast_body: String,
}

/// A text that leads with its chat's
/// name gives the name to the title and leads with the event instead; any
/// other is `<mark>Mk.5 · <event>` over the text as it is. An empty toast
/// text stays empty as the toast body. A VS Code task's (the job's `task`)
/// is done under a mark of its own, and no event word leads its words, which
/// say what happened.
pub fn look(event: &str, text: &str, job: Option<&Value>, toast_text: &str) -> Look {
    let task = truthy(get(job, "task"));
    let mark = mark(if task && ieq(event, "done") {
        "task"
    } else {
        event
    });
    let raw = to_ps_string(get(job, "title"));
    let name = limit_text(&one_line(&raw), 60);
    let lead = format!("{raw} {DOT} ");
    if name.is_empty() || !text.starts_with(&lead) {
        return Look {
            title: format!("{mark}Mk.5 {DOT} {event}"),
            body: text.to_string(),
            toast_body: toast_text.to_string(),
        };
    }
    let body = |s: &str| {
        let s = s.strip_prefix(lead.as_str()).unwrap_or(s);
        if task {
            s.to_string()
        } else if s.is_empty() {
            event.to_string()
        } else {
            format!("{event} {DOT} {s}")
        }
    };
    Look {
        title: format!("{mark}{name}"),
        body: body(text),
        toast_body: if toast_text.is_empty() {
            String::new()
        } else {
            body(toast_text)
        },
    }
}

/// ` · branch <branch>` on a done,
/// failed or needs-input alert of a job that has a worktree branch.
pub fn worktree_say(event: &str, job: Option<&Value>) -> String {
    if !["done", "failed", "needs input"]
        .iter()
        .any(|e| e.eq_ignore_ascii_case(event))
    {
        return String::new();
    }
    let b = to_ps_string(get(get(job, "worktree"), "branch"));
    if b.is_empty() {
        String::new()
    } else {
        format!(" {DOT} branch {b}")
    }
}

/// One button of ntfy's notification, `@{ Act; Label }`.
#[derive(Debug, PartialEq, Eq)]
pub struct Button {
    pub act: &'static str,
    pub label: &'static str,
}

const fn button(act: &'static str, label: &'static str) -> Button {
    Button { act, label }
}

/// The buttons for an alert, left to
/// right. `card` is "a permission request with its card".
pub fn buttons(event: &str, job: Option<&Value>, usage_kind: &str, card: bool) -> Vec<Button> {
    // `[-_\s]+` as one space, trimmed (so a run at either end goes), lower case
    let e = event
        .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if e == "permission" {
        return if card {
            vec![button("permit", "Allow once"), button("refuse", "Deny")]
        } else {
            Vec::new()
        };
    }
    // about no chat (the same rule as the link's x=1)
    if !job.is_some_and(|j| truthy(get(Some(j), "sessionId"))) {
        return if e == "usage" && usage_kind == "soon" {
            vec![button("wake", "Send now")]
        } else {
            Vec::new()
        };
    }
    let state = to_ps_string(get(job, "state"));
    if ieq(&state, "live") {
        return Vec::new();
    }
    match e.as_str() {
        "needs input" => {
            let mut r = vec![button("retry", "Continue")];
            if to_ps_string(get(job, "provider")).trim().to_lowercase() == "claude" {
                r.push(button("allow", "Allow edits"));
            }
            r.push(button("skip", "Skip"));
            r
        }
        "failed" => vec![button("retry", "Retry"), button("skip", "Skip")],
        "limited" if ieq(&state, "queued") => vec![button("skip", "Don't continue")],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn marks_follow_the_table_and_the_three_ask_for_the_emoji() {
        assert_eq!(mark("done"), "\u{2705} ");
        assert_eq!(mark("needs input"), "\u{2753} ");
        assert_eq!(mark("started"), "\u{25B6}\u{FE0F} ");
        assert_eq!(mark("limited"), "\u{23F8}\u{FE0F} ");
        assert_eq!(mark("overloaded"), "\u{26A0}\u{FE0F} ");
        assert_eq!(mark("permission"), "\u{1F510} ");
        assert_eq!(mark("summary"), "\u{1F319} ");
        // a hashtable is case-blind, and an event with no mark has none
        assert_eq!(mark("DONE"), "\u{2705} ");
        assert_eq!(mark("needs-input"), "");
        assert_eq!(mark(""), "");
    }

    #[test]
    fn a_text_that_leads_with_the_chat_name_gives_it_to_the_title() {
        let job = json!({ "title": "Release notes" });
        let l = look(
            "done",
            "Release notes \u{b7} 4m \u{b7} 2 turns",
            Some(&job),
            "",
        );
        assert_eq!(l.title, "\u{2705} Release notes");
        assert_eq!(l.body, "done \u{b7} 4m \u{b7} 2 turns");
        assert_eq!(l.toast_body, "");
        // the toast text is made the same way
        let l = look(
            "done",
            "Release notes \u{b7} 4m",
            Some(&job),
            "Release notes \u{b7} the toast",
        );
        assert_eq!(l.toast_body, "done \u{b7} the toast");
        // a text that is only the lead is the event alone
        let l = look("done", "Release notes \u{b7} ", Some(&job), "");
        assert_eq!(l.body, "done");
        // a toast text that does not lead with the name keeps no lead to drop
        let l = look("done", "Release notes \u{b7} x", Some(&job), "other");
        assert_eq!(l.toast_body, "done \u{b7} other");
    }

    #[test]
    fn any_other_text_is_mk5_over_the_text_as_it_is() {
        let job = json!({ "title": "Release notes" });
        let l = look("usage", "Claude 5h 90%", Some(&job), "toast");
        assert_eq!(l.title, "\u{1F4CA} Mk.5 \u{b7} usage");
        assert_eq!(l.body, "Claude 5h 90%");
        assert_eq!(l.toast_body, "toast");
        // no job, no title, and an event with no mark
        let l = look("odd", "text", None, "");
        assert_eq!(l.title, "Mk.5 \u{b7} odd");
        let l = look("done", "x \u{b7} y", Some(&json!({ "title": "" })), "");
        assert_eq!(l.title, "\u{2705} Mk.5 \u{b7} done");
        // the lead is compared ordinally: another case is no lead
        let l = look("done", "release notes \u{b7} 4m", Some(&job), "");
        assert_eq!(l.title, "\u{2705} Mk.5 \u{b7} done");
    }

    /// a task alert's look
    #[test]
    fn a_task_done_has_its_own_mark_and_no_event_word() {
        let job = json!({ "title": "Try", "task": true });
        let done = "Try \u{b7} finished, 2m 14s \u{b7} folder";
        let l = look("done", done, Some(&job), done);
        assert_eq!(l.title, "\u{1F3C1} Try");
        assert_eq!(l.body, "finished, 2m 14s \u{b7} folder");
        assert_eq!(l.toast_body, l.body);
        let l = look("failed", "Try \u{b7} failed, exit 1", Some(&job), "");
        assert_eq!(l.title, "\u{274C} Try");
        assert_eq!(l.body, "failed, exit 1");
        assert_eq!(l.toast_body, "");
        // a text that does not lead with the name: the mark alone is its own
        let l = look("done", "finished", Some(&job), "");
        assert_eq!(l.title, "\u{1F3C1} Mk.5 \u{b7} done");
        assert_eq!(l.body, "finished");
        // a chat's, and a flag that is off
        for job in [
            json!({ "title": "Try" }),
            json!({ "title": "Try", "task": false }),
        ] {
            let l = look("done", done, Some(&job), "");
            assert_eq!(l.title, "\u{2705} Try");
            assert_eq!(l.body, "done \u{b7} finished, 2m 14s \u{b7} folder");
        }
    }

    #[test]
    fn a_long_or_spread_title_is_one_line_cut_at_60_but_the_lead_is_the_raw_one() {
        let raw = format!("a  b\n{}", "x".repeat(70));
        let job = json!({ "title": raw });
        let text = format!("{raw} \u{b7} done");
        let l = look("done", &text, Some(&job), "");
        // 60 units: 59 and the ellipsis
        assert_eq!(l.title.chars().count(), 2 + 60);
        assert!(l.title.starts_with("\u{2705} a b xxx"));
        assert!(l.title.ends_with('\u{2026}'));
        assert_eq!(l.body, "done \u{b7} done");
    }

    #[test]
    fn a_job_in_a_worktree_says_its_branch_on_three_events_only() {
        let job = json!({ "worktree": { "branch": "chatq/12-x" } });
        for ev in ["done", "failed", "needs input", "Done"] {
            assert_eq!(worktree_say(ev, Some(&job)), " \u{b7} branch chatq/12-x");
        }
        assert_eq!(worktree_say("started", Some(&job)), "");
        assert_eq!(worktree_say("done", Some(&json!({ "worktree": {} }))), "");
        assert_eq!(worktree_say("done", Some(&json!({ "title": "t" }))), "");
        assert_eq!(worktree_say("done", None), "");
    }

    #[test]
    fn limit_plain_never_splits_an_emoji_and_never_trims() {
        assert_eq!(limit_plain("abc", 3), "abc");
        assert_eq!(limit_plain("abcd", 3), "abc");
        // a cut that would leave a trailing space keeps it
        assert_eq!(limit_plain("ab  cd", 3), "ab ");
        // 2 units of an emoji at the end of the cut: the half goes too
        assert_eq!(limit_plain("a\u{1F600}b", 2), "a");
        assert_eq!(limit_plain("a\u{1F600}b", 3), "a\u{1F600}");
        assert_eq!(limit_plain("abc", 0), "");
    }

    #[test]
    fn one_line_squeezes_every_run_of_space() {
        assert_eq!(one_line("  a \t b\r\n\u{a0}c  "), "a b c");
        assert_eq!(one_line(""), "");
    }

    /// tests/fixtures/alert-buttons.json holds docs/reply.html to the same
    /// table: each case, run through the port.
    #[test]
    fn the_buttons_are_the_fixtures() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tests/fixtures/alert-buttons.json"
        );
        let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap())
            .expect("the fixture is JSON");
        let cases = fixture["cases"].as_array().unwrap();
        assert!(cases.len() >= 17);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let job = (!c["jobless"].as_bool().unwrap()).then(|| {
                json!({
                    "sessionId": "s1",
                    "provider": c["provider"],
                    "state": c["job"],
                })
            });
            let kind = if c["wake"].as_bool().unwrap() {
                "soon"
            } else {
                ""
            };
            let got: Vec<&str> = buttons(
                c["event"].as_str().unwrap(),
                job.as_ref(),
                kind,
                c["card"].as_bool().unwrap(),
            )
            .iter()
            .map(|b| b.act)
            .collect();
            let want: Vec<&str> = c["acts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap())
                .collect();
            assert_eq!(got, want, "{name}");
        }
    }

    #[test]
    fn the_labels_and_the_event_spelling() {
        let job = json!({ "sessionId": "s", "provider": " Claude ", "state": "needs-input" });
        let labels: Vec<_> = buttons("Needs_Input", Some(&job), "", false)
            .iter()
            .map(|b| (b.act, b.label))
            .collect();
        assert_eq!(
            labels,
            [
                ("retry", "Continue"),
                ("allow", "Allow edits"),
                ("skip", "Skip")
            ]
        );
        let l: Vec<_> = buttons("failed", Some(&job), "", false)
            .iter()
            .map(|b| b.label)
            .collect();
        assert_eq!(l, ["Retry", "Skip"]);
        let job = json!({ "sessionId": "s", "state": "queued" });
        assert_eq!(
            buttons("limited", Some(&job), "", false)[0].label,
            "Don't continue"
        );
        assert_eq!(buttons("usage", None, "soon", false)[0].label, "Send now");
        assert!(buttons("usage", None, "reset", false).is_empty());
        let live = json!({ "sessionId": "s", "state": "Live" });
        assert!(buttons("failed", Some(&live), "", false).is_empty());
        // an empty sessionId is a job about no chat
        assert!(buttons("failed", Some(&json!({ "sessionId": "" })), "", false).is_empty());
        assert_eq!(buttons("permission", None, "", true)[1].label, "Deny");
    }
}
