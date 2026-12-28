//! What `chatqd permit-hook` decides from plain inputs (native/SPEC.md 5.5.9):
//! whether a chat's prompt is one to hold, which call of its transcript it is,
//! when the registry says it was answered at the PC, when the phone is rung
//! and the line a verified answer prints. The hook makes the process, file
//! and clock calls around these.

use crate::askhook::config::{max_mode, mode_rank};
use crate::checkpoint::real_prompt;
use crate::clifind::{cmp_version, parse_version};
use crate::gates::{quiet_hours, quiet_now};
use crate::json::{fix_lone_surrogates, get, ieq, to_ps_string, truthy};
use crate::live::types::Entry;
use crate::permit::{self, Where};
use crate::permitbridge::{denied_say, rule};
use crate::permitcli;
use crate::permitlive;
use crate::permitrun;
use crate::replyconfig;
use crate::runlive::quiet_minutes;
use crate::time::{Flavour, Instant, Zone, date_of_in};
use chrono::TimeDelta;
use serde_json::{Value, json};

/// The CLI whose prompt a hook's answer was first seen to close.
pub const MIN_CLI: &str = "2.1.341";

/// The requests held open at once.
pub const MAX_OPEN: usize = 5;

/// How long the prompt is left to the PC before the phone is rung.
pub const PUSH_AFTER_SECS: i64 = 20;

/// The alerts this hook's kind sends in any one hour.
pub const PUSH_PER_HOUR: usize = 20;

/// What [gates] reads.
pub struct Inputs<'a> {
    /// the hook's stdin, parsed
    pub stdin: &'a Value,
    /// config.json's value
    pub cfg: &'a Value,
    /// the registry's entries, as read
    pub entries: &'a [Entry],
    /// every request in `data/permit-live/`, as read
    pub requests: &'a [Value],
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
    /// chatq's data folder
    pub data: &'a str,
    /// Claude's own folder, which CLAUDE_CONFIG_DIR may have put anywhere
    pub claude: &'a str,
    /// home, machine and the chat's folder, for the paths a call names
    pub here: &'a Where,
}

/// The session whose prompt is held, or why the PC's prompt is all there is.
/// Nothing is written either way. `alive` says a registry entry's session is
/// running, `waits` that a request is still open.
pub fn gates(
    i: &Inputs,
    alive: &dyn Fn(&Entry) -> bool,
    waits: &dyn Fn(&Value) -> bool,
) -> Result<Entry, &'static str> {
    let field = |name: &str| to_ps_string(get(Some(i.stdin), name));
    if !ieq(&field("hook_event_name"), "PermissionRequest") {
        return Err("not a permission request");
    }
    let tool = field("tool_name");
    if tool.is_empty() || ieq(&tool, "AskUserQuestion") || ieq(&tool, "ExitPlanMode") {
        return Err("a question or a plan");
    }
    let rc = replyconfig::read_in(i.cfg, i.now, i.fl, i.zone);
    if !permitlive::on(i.cfg) || !rc.links || !permitrun::link_channel(i.cfg) {
        return Err("off");
    }
    let sid = field("session_id");
    let entry = i
        .entries
        .iter()
        .find(|e| !sid.is_empty() && ieq(&e.session_id, &sid) && alive(e))
        .ok_or("no registered session")?;
    let at = |ways: &[&str], v: &str| ways.iter().any(|w| ieq(w, v));
    if !at(&["claude-vscode", "cli"], &entry.entrypoint) || !ieq(&entry.kind, "interactive") {
        return Err("not a chat of the user's");
    }
    let new_enough = matches!(
        (parse_version(&entry.version), parse_version(MIN_CLI)),
        (Some(v), Some(f)) if cmp_version(&v, &f).is_ge()
    );
    if !new_enough {
        return Err("cli");
    }
    if mode_rank(&field("permission_mode")) > mode_rank(&max_mode(i.cfg)) {
        return Err("mode");
    }
    let tools = permitrun::config(i.cfg, i.fl).tools;
    let input = get(Some(i.stdin), "tool_input");
    // a `permit.tools` pattern that will not read offers nothing
    if !matches!(
        rule::never_offered(&tool, input, &tools, i.data, i.here),
        Ok(None)
    ) || claude_file(&tool, input, i)
        || permitcli::mcp_guarded(&tool, input, i.data, i.here, &|p| {
            claude_file("Edit", Some(&json!({"file_path": p})), i)
        })
    {
        return Err("never offered");
    }
    if i.requests.iter().filter(|r| waits(r)).count() >= MAX_OPEN {
        return Err("busy");
    }
    Ok(entry.clone())
}

/// Is the call an edit of a settings or MCP file in Claude's own folder:
/// [rule::never_offered] knows them by a `.claude` in their path alone.
fn claude_file(tool: &str, input: Option<&Value>, i: &Inputs) -> bool {
    if !["Edit", "Write", "MultiEdit", "NotebookEdit"]
        .iter()
        .any(|n| ieq(tool, n))
    {
        return false;
    }
    let p = to_ps_string(get(input, "file_path"));
    permit::path_under_in(&p, i.claude, i.here)
        && permit::path_forms(&p, i.here)
            .iter()
            .filter_map(|f| permit::canon(f, i.here))
            .any(|c| {
                [
                    "settings.json",
                    "settings.local.json",
                    ".claude.json",
                    ".mcp.json",
                ]
                .contains(&c.rsplit('\\').next().unwrap_or_default())
            })
}

/// The content blocks of a transcript line's record of `kind`.
fn blocks(line: &str, kind: &str) -> Vec<Value> {
    let o: Option<Value> = serde_json::from_str(&fix_lone_surrogates(line)).ok();
    if !ieq(&to_ps_string(get(o.as_ref(), "type")), kind) {
        return Vec::new();
    }
    match get(get(o.as_ref(), "message"), "content") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    }
}

/// Does `line` hold the result of the call `id`.
pub fn has_result(line: &str, id: &str) -> bool {
    !id.is_empty()
        && line.contains("\"type\":\"tool_result\"")
        && line.contains(&format!("\"{id}\""))
}

/// The id of the one call in `lines` this prompt can be: a `tool_use` of the
/// same name and an equal input, with no result and no real prompt after it.
/// None where two fit or none does: the hook then watches the registry alone.
/// `new` are the lines since the prompt came up: a result there leaves its
/// call in, since it may be this prompt's, answered within the second.
pub fn match_call(
    old: &[&str],
    new: &[&str],
    tool: &str,
    input: &Value,
    fl: Flavour,
) -> Option<String> {
    let mut found: Vec<String> = Vec::new();
    for (n, l) in old.iter().chain(new).enumerate() {
        if real_prompt(l, fl) {
            found.clear();
        }
        if n < old.len() {
            found.retain(|id| !has_result(l, id));
        }
        if !l.contains("\"tool_use\"") {
            continue;
        }
        for b in blocks(l, "assistant") {
            let is = |k: &str, v: &str| to_ps_string(get(Some(&b), k)) == v;
            let id = to_ps_string(get(Some(&b), "id"));
            if is("type", "tool_use")
                && is("name", tool)
                && get(Some(&b), "input") == Some(input)
                && !id.is_empty()
                && !found.contains(&id)
            {
                found.push(id);
            }
        }
    }
    match found.len() {
        1 => found.pop(),
        _ => None,
    }
}

/// Answered at the PC, as the registry tells it: the chat said `waiting`
/// since the request began, and has not said it for two looks in a row.
#[derive(Default)]
pub struct Waiting {
    seen: bool,
    misses: u8,
}

impl Waiting {
    /// `status` as the registry has it now; None for one that did not read,
    /// which counts neither way.
    pub fn look(&mut self, status: Option<&str>) -> bool {
        let Some(s) = status else {
            return false;
        };
        if ieq(s, "waiting") {
            self.seen = true;
            self.misses = 0;
        } else if self.seen {
            self.misses = self.misses.saturating_add(1);
        }
        self.misses >= 2
    }
}

/// Do quiet hours hold a `permission` alert at `now`. The hook asks before it
/// sends: the sender would hold the alert for a summary, and a prompt that is
/// over by then is no news.
pub fn quiet_holds(cfg: &Value, now: Instant, zone: Zone) -> bool {
    quiet_hours(cfg).is_some_and(|q| {
        quiet_now(&q, now, zone).inside && !q.urgent.iter().any(|u| ieq(u, "permission"))
    })
}

/// What [push_due] reads.
pub struct PushLook {
    /// seconds since the request began
    pub elapsed: i64,
    /// a background agent's prompt, which the PC does not draw meanwhile
    pub hiding: bool,
    pub user_present: bool,
    pub quiet_holds: bool,
    pub pushed_last_hour: usize,
}

/// The user is away and has had the time: the phone is what is left.
fn wanted(l: &PushLook) -> bool {
    (l.hiding || l.elapsed >= PUSH_AFTER_SECS) && !l.user_present
}

pub fn push_due(l: &PushLook) -> bool {
    wanted(l) && !push_held(l)
}

/// Would ring the phone, but for quiet hours or the hour's count.
pub fn push_held(l: &PushLook) -> bool {
    wanted(l) && (l.quiet_holds || l.pushed_last_hour >= PUSH_PER_HOUR)
}

/// The requests of `requests` whose alert went in the hour before `now`, by
/// their `pushedAt`: the `.sent.json` of a request that is over is gone.
pub fn pushed_since(requests: &[Value], now: Instant, fl: Flavour, zone: Zone) -> usize {
    requests
        .iter()
        .filter(|r| {
            date_of_in(get(Some(r), "pushedAt"), fl, zone)
                .is_some_and(|at| at > now - TimeDelta::hours(1))
        })
        .count()
}

/// Nobody at the PC for `quietMinutes`, or a minute where that is 0: the only
/// time a prompt that hides its agent is held. `phoneWhilePresent` does not
/// count, and idle time that cannot be read is somebody there.
pub fn away(cfg: &Value, idle: Option<f64>) -> bool {
    idle.zip(quiet_minutes(cfg).ok())
        .is_some_and(|(s, m)| s >= if m > 0.0 { m * 60.0 } else { 60.0 })
}

/// The one line the hook prints: the phone's verified Allow, or its Deny with
/// the words Claude reads.
pub fn decision(allow: bool, note: Option<&str>) -> String {
    let d = if allow {
        json!({"behavior": "allow"})
    } else {
        json!({"behavior": "deny", "message": denied_say(note)})
    };
    json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": d}}).to_string()
}

/// The chat named in an alert and on a card: the request's `title`, else
/// `the chat`.
pub fn title_of(req: &Value) -> String {
    let t = to_ps_string(get(Some(req), "title"));
    if truthy(Some(&Value::String(t.clone()))) {
        t
    } else {
        "the chat".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permitbridge::digest;

    const NOW: &str = "2026-12-25T12:00:00Z";

    fn now() -> Instant {
        NOW.parse().unwrap()
    }

    fn cfg() -> Value {
        json!({"reply": {"on": true, "topic": {"value": "tt"}, "key": {"value": "A".repeat(43)}},
            "ntfy": {"topic": "x"}, "permit": {"chats": true}})
    }

    fn stdin() -> Value {
        json!({"hook_event_name": "PermissionRequest", "tool_name": "Bash", "session_id": "s-1",
            "permission_mode": "default", "tool_input": {"command": "ls"}})
    }

    fn entry() -> Entry {
        serde_json::from_value(json!({"pid": 7, "sessionId": "s-1", "kind": "interactive",
            "entrypoint": "cli", "version": "2.1.341"}))
        .unwrap()
    }

    fn run(stdin: &Value, cfg: &Value, e: Entry, open: usize) -> Result<Entry, &'static str> {
        let here = Where {
            home: "C:\\Users\\u".into(),
            cwd: "C:\\w".into(),
            machine: "PC".into(),
        };
        let requests = vec![json!({}); open];
        let entries = [e];
        gates(
            &Inputs {
                stdin,
                cfg,
                entries: &entries,
                requests: &requests,
                now: now(),
                fl: Flavour::Desktop,
                zone: Zone::Local,
                data: "C:\\chatq\\data",
                claude: "D:\\cc",
                here: &here,
            },
            &|_| true,
            &|_| true,
        )
    }

    #[test]
    fn a_prompt_of_a_live_chat_passes_every_gate() {
        assert_eq!(run(&stdin(), &cfg(), entry(), 4).map(|e| e.pid), Ok(7));
        let mut e = entry();
        e.entrypoint = "claude-vscode".into();
        e.version = "2.2.0".into();
        assert!(run(&stdin(), &cfg(), e, 0).is_ok());
    }

    #[test]
    fn each_gate_leaves_the_prompt_to_the_pc() {
        let with = |k: &str, v: Value| {
            let mut s = stdin();
            s[k] = v;
            s
        };
        for (s, why) in [
            (
                with("hook_event_name", json!("PreToolUse")),
                "not a permission request",
            ),
            (
                with("tool_name", json!("AskUserQuestion")),
                "a question or a plan",
            ),
            (
                with("tool_name", json!("ExitPlanMode")),
                "a question or a plan",
            ),
            (with("session_id", json!("s-2")), "no registered session"),
            (with("tool_name", json!("Agent")), "never offered"),
            (
                with(
                    "tool_input",
                    json!({"command": "type C:\\chatq\\data\\config.json"}),
                ),
                "never offered",
            ),
        ] {
            assert_eq!(run(&s, &cfg(), entry(), 0), Err(why), "{s}");
        }
        for (k, v, why) in [
            ("permit", json!({"chats": false}), "off"),
            ("reply", json!({"on": false}), "off"),
            ("ntfy", json!({}), "off"),
        ] {
            let mut c = cfg();
            c[k] = v;
            assert_eq!(run(&stdin(), &c, entry(), 0), Err(why), "{k}");
        }
        let mut c = cfg();
        c["reply"]["maxMode"] = json!("default");
        assert_eq!(
            run(
                &with("permission_mode", json!("acceptEdits")),
                &c,
                entry(),
                0
            ),
            Err("mode")
        );
        let other = |f: &dyn Fn(&mut Entry)| {
            let mut e = entry();
            f(&mut e);
            run(&stdin(), &cfg(), e, 0).map(|_| ())
        };
        assert_eq!(
            other(&|e| e.entrypoint = "sdk-cli".into()),
            Err("not a chat of the user's")
        );
        assert_eq!(
            other(&|e| e.kind = "print".into()),
            Err("not a chat of the user's")
        );
        assert_eq!(other(&|e| e.version = "2.1.340".into()), Err("cli"));
        assert_eq!(other(&|e| e.version = String::new()), Err("cli"));
        assert_eq!(run(&stdin(), &cfg(), entry(), 5), Err("busy"));
    }

    fn use_of(id: &str, name: &str, command: &str) -> String {
        format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"{id}","name":"{name}","input":{{"command":"{command}"}}}}]}}}}"#
        )
    }

    fn result_of(id: &str) -> String {
        format!(
            r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}"}}]}}}}"#
        )
    }

    fn matched(lines: &[String]) -> Option<String> {
        let l: Vec<&str> = lines.iter().map(String::as_str).collect();
        match_call(&l, &[], "Bash", &json!({"command": "ls"}), Flavour::Desktop)
    }

    #[test]
    fn a_result_since_the_prompt_came_up_is_the_prompts_own() {
        let (a, r) = (use_of("t1", "Bash", "ls"), result_of("t1"));
        let look = |old: &[&str], new: &[&str]| {
            match_call(
                old,
                new,
                "Bash",
                &json!({"command": "ls"}),
                Flavour::Desktop,
            )
        };
        assert_eq!(look(&[&a], &[&r]), Some("t1".into()));
        assert_eq!(look(&[], &[&a, &r]), Some("t1".into()));
        assert_eq!(look(&[&a, &r], &[]), None);
    }

    #[test]
    fn claudes_settings_are_known_in_a_folder_of_any_name() {
        let edit = |p: &str| {
            let mut s = stdin();
            s["tool_name"] = json!("Edit");
            s["tool_input"] = json!({"file_path": p, "old_string": "a", "new_string": "b"});
            run(&s, &cfg(), entry(), 0).map(|e| e.pid)
        };
        for p in [
            "D:\\cc\\settings.json",
            "d:/CC/Settings.Local.json",
            "D:\\cc\\x\\..\\.claude.json",
        ] {
            assert_eq!(edit(p), Err("never offered"), "{p}");
        }
        assert_eq!(edit("D:\\cc\\notes.md"), Ok(7));
        assert_eq!(edit("D:\\other\\settings.json"), Ok(7));
    }

    #[test]
    fn the_call_is_the_one_open_tool_use_of_that_name_and_input() {
        let a = use_of("t1", "Bash", "ls");
        assert_eq!(matched(std::slice::from_ref(&a)), Some("t1".into()));
        assert_eq!(matched(&[use_of("t1", "Bash", "rm")]), None);
        assert_eq!(matched(&[use_of("t1", "PowerShell", "ls")]), None);
        // answered already, so the later one is the prompt's
        assert_eq!(
            matched(&[a.clone(), result_of("t1"), use_of("t2", "Bash", "ls")]),
            Some("t2".into())
        );
        // two open ones: neither is named
        assert_eq!(matched(&[a.clone(), use_of("t2", "Bash", "ls")]), None);
        assert_eq!(matched(&[a, result_of("t1")]), None);
        assert!(has_result(&result_of("t9"), "t9"));
        assert!(!has_result(&result_of("t9"), "t1"));
        assert!(!has_result(&result_of("t9"), ""));
    }

    #[test]
    fn the_registry_must_have_waited_and_then_not_twice() {
        let mut w = Waiting::default();
        // never said waiting: two busy looks mean nothing
        assert!(!w.look(Some("busy")));
        assert!(!w.look(Some("busy")));
        assert!(!w.look(Some("waiting")));
        assert!(!w.look(Some("busy")));
        assert!(!w.look(Some("waiting")), "once is a flicker");
        assert!(!w.look(Some("busy")));
        assert!(!w.look(None), "an unread registry counts neither way");
        assert!(w.look(Some("idle")));
    }

    #[test]
    fn the_phone_is_rung_after_twenty_seconds_of_nobody_at_the_pc() {
        let l = || PushLook {
            elapsed: 20,
            hiding: false,
            user_present: false,
            quiet_holds: false,
            pushed_last_hour: 19,
        };
        assert!(push_due(&l()) && !push_held(&l()));
        assert!(!push_due(&PushLook { elapsed: 19, ..l() }));
        assert!(push_due(&PushLook {
            elapsed: 0,
            hiding: true,
            ..l()
        }));
        assert!(!push_due(&PushLook {
            user_present: true,
            ..l()
        }));
        for held in [
            PushLook {
                quiet_holds: true,
                ..l()
            },
            PushLook {
                pushed_last_hour: 20,
                ..l()
            },
        ] {
            assert!(!push_due(&held) && push_held(&held));
        }
        assert!(!push_held(&PushLook {
            quiet_holds: true,
            user_present: true,
            ..l()
        }));
    }

    #[test]
    fn quiet_hours_hold_unless_permission_is_urgent() {
        let q = |urgent: Value| json!({"quietHours": {"from": "00:00", "to": "23:59", "urgent": urgent}});
        let noon = now();
        let utc = Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap());
        assert!(quiet_holds(&q(json!(["failed"])), noon, utc));
        assert!(!quiet_holds(&q(json!(["permission"])), noon, utc));
        assert!(!quiet_holds(&json!({}), noon, utc));
    }

    #[test]
    fn the_alerts_of_the_last_hour_are_counted() {
        let r = [
            json!({"pushedAt": "2026-12-25T11:30:00Z"}),
            json!({"pushedAt": "2026-12-25T10:30:00Z"}),
            json!({}),
        ];
        assert_eq!(pushed_since(&r, now(), Flavour::Core, Zone::Local), 1);
    }

    #[test]
    fn a_decision_is_one_line_of_the_hooks_shape() {
        assert_eq!(
            decision(true, None),
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
        );
        let v: Value = serde_json::from_str(&decision(false, Some("use \"rg\""))).unwrap();
        let d = &v["hookSpecificOutput"]["decision"];
        assert_eq!(d["behavior"], "deny");
        assert_eq!(
            d["message"],
            "The user denied this. Do not retry it. Their note: \"use \"rg\"\""
        );
        assert!(!decision(false, None).contains('\n'));
    }

    #[test]
    fn away_is_quiet_minutes_without_input() {
        let c = json!({"quietMinutes": 2, "phoneWhilePresent": true});
        assert!(away(&c, Some(120.0)));
        assert!(!away(&c, Some(119.0)), "phoneWhilePresent does not count");
        assert!(!away(&c, None));
        let c = json!({"quietMinutes": 0});
        assert!(
            away(&c, Some(60.0)) && !away(&c, Some(1.0)),
            "0 is no hold at the desk"
        );
    }

    #[test]
    fn a_request_without_a_title_is_the_chat() {
        assert_eq!(title_of(&json!({"title": "fix"})), "fix");
        assert_eq!(title_of(&json!({"title": ""})), "the chat");
        assert_eq!(title_of(&json!({"rid": digest("a", "b", "c")})), "the chat");
    }
}
