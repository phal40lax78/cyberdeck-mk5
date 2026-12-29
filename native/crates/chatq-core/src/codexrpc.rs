//! What `codex app-server` and a Codex rollout say of the account's limits,
//! read as chatq reads it: the JSON-RPC lines of the one request chatq asks
//! (`account/rateLimits/read`), a received line's reading, the refusal of a
//! request the server makes, and the reply's windows. Moved here from the
//! overlay's collector, which keeps its own process code, as chatqd
//! will: every message either reads or writes goes through here, so a line
//! reads the same in both.
//!
//! One JSON object a line each way: initialize, initialized, the request,
//! its reply. Pinned by the overlay's usage-fetch tests; the reply's reading
//! by native/vectors/overlay-usage-parse.json.

use crate::blockscan::{from_secs, ps_double, ps_int32, ps_int64};
use crate::json::{self, to_ps_string, truthy};
use crate::time::Instant;
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

/// The id of the `initialize` request.
pub const INITIALIZE_ID: &str = "0";

/// The id of the `account/rateLimits/read` request.
pub const RATE_LIMITS_ID: &str = "1";

/// `$j.<name>`
fn prop<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    json::get(Some(v), name)
}

/// One message as the server reads it: compact JSON, a line.
fn line(m: &Value) -> String {
    let mut s = m.to_string();
    s.push('\n');
    s
}

/// The first line chatq sends: `initialize`, naming itself and its version.
pub fn initialize(version: &str) -> String {
    line(&json!({ "id": 0, "method": "initialize",
        "params": { "clientInfo": { "name": "chatq", "version": version } } }))
}

/// The id of the one request a session sends after `initialize`.
pub const REQUEST_ID: &str = RATE_LIMITS_ID;

/// [initialize] asking for the experimental methods too (`thread/queue/*`).
pub fn initialize_experimental(version: &str) -> String {
    line(&json!({ "id": 0, "method": "initialize",
        "params": { "clientInfo": { "name": "chatq", "version": version },
            "capabilities": { "experimentalApi": true } } }))
}

/// Any one request with its params, under [REQUEST_ID].
pub fn request(method: &str, params: &Value) -> String {
    line(&json!({ "id": 1, "method": method, "params": params }))
}

/// The line after the `initialize` reply: `initialized`, a notification.
pub fn initialized() -> String {
    line(&json!({ "method": "initialized" }))
}

/// The one request chatq asks, with no params.
pub fn rate_limits_read() -> String {
    line(&json!({ "id": 1, "method": "account/rateLimits/read" }))
}

/// The answer to a request the server makes (`id`, as it sent it): chatq
/// answers none.
pub fn refusal(id: &Value) -> String {
    line(&json!({ "id": id, "error": { "code": -32601,
        "message": "chatq answers no requests" } }))
}

/// What one received line is to the session that waits on an id.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// Nothing to act on: a blank line, a notification, a line that will not
    /// read, a reply to another id.
    Nothing,
    /// A request of the server's, with its id: [refusal] answers it.
    Request(Value),
    /// The reply to the wanted id: its `result` (None where it has none), or
    /// Err the error's `message`, `error` where it has none, or the words of
    /// a reply that could not be read.
    Reply(Result<Option<Value>, String>),
}

/// The id of a line that would not parse, from where codex writes it:
/// `{"id":3,"result":...}` and `{"error":{...},"id":3}` both.
fn id_of_unreadable(line: &str) -> Option<String> {
    static FIRST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"^\{"id":(\d+),"#).expect("a valid pattern"));
    static LAST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#",\s*"id":(\d+)\}\s*$"#).expect("a valid pattern"));
    FIRST
        .captures(line)
        .or_else(|| LAST.captures(line))
        .map(|m| m[1].to_string())
}

/// A received line, read while waiting on `want`: a request from the server
/// is for
/// [refusal]; a notification is skipped; a line that is no JSON is skipped,
/// or, where its id can be read and is the wanted one, an answer with an
/// error.
pub fn hear(line: &str, want: &str) -> Heard {
    if line.trim().is_empty() {
        return Heard::Nothing;
    }
    let m: Value = match serde_json::from_str(line) {
        Ok(m @ Value::Object(_)) => m,
        _ => {
            return if id_of_unreadable(line).is_some_and(|k| k == want) {
                Heard::Reply(Err("a reply that could not be read".into()))
            } else {
                Heard::Nothing
            };
        }
    };
    let id = m.get("id").filter(|v| !v.is_null());
    if truthy(m.get("method")) {
        return match id {
            Some(id) => Heard::Request(id.clone()),
            None => Heard::Nothing,
        };
    }
    let Some(id) = id else {
        return Heard::Nothing;
    };
    let key = id.as_str().map_or_else(|| id.to_string(), str::to_string);
    if key != want {
        return Heard::Nothing;
    }
    Heard::Reply(match m.get("error").filter(|e| !e.is_null()) {
        Some(e) => {
            let t = to_ps_string(e.get("message"));
            Err(if t.is_empty() { "error".into() } else { t })
        }
        None => Ok(m.get("result").cloned()),
    })
}

/// One window of the limits.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// `5h`, `week` or `month`
    pub label: &'static str,
    /// `five_hour`, `weekly` or `monthly`
    pub kind: &'static str,
    pub percent: f64,
    pub resets_at: Option<Instant>,
}

/// The limits: primary and secondary, each named by its
/// length (or, with none, by its place); one with no used percent left out.
/// Err where `[double]` of the percent or `[int]` of the minutes throws; a
/// reset that does not convert is none, as PowerShell's own `try` makes it.
pub fn windows(r: &Value) -> Result<Vec<Window>, String> {
    let field = |o: &Value, names: &[&str]| -> Option<Value> {
        names
            .iter()
            .find_map(|n| prop(o, n).filter(|v| !v.is_null()).cloned())
    };
    let mut out = Vec::new();
    for k in ["primary", "secondary"] {
        let Some(w) = prop(r, k).filter(|w| truthy(Some(*w))) else {
            continue;
        };
        let Some(used) = field(w, &["used_percent", "usedPercent"]) else {
            continue;
        };
        let m = match field(w, &["window_minutes", "windowDurationMins"]) {
            Some(v) => ps_int32(&v)?,
            None => 0,
        };
        let short = if m != 0 { m <= 300 } else { k == "primary" };
        let mid = m == 0 || m <= 10080;
        let (label, kind) = if short {
            ("5h", "five_hour")
        } else if mid {
            ("week", "weekly")
        } else {
            ("month", "monthly")
        };
        let rs = field(w, &["resets_at", "resetsAt"]);
        let resets_at = if truthy(rs.as_ref()) {
            ps_int64(rs.as_ref()).ok().and_then(|s| from_secs(s).ok())
        } else {
            None
        };
        out.push(Window {
            label,
            kind,
            percent: ps_double(Some(&used))?,
            resets_at,
        });
    }
    Ok(out)
}

/// What `account/rateLimits/read` answered.
#[derive(Clone, Debug, PartialEq)]
pub struct RateLimits {
    pub windows: Vec<Window>,
    pub plan_type: Option<String>,
    /// `rateLimitReachedType`: the limit the server says is reached.
    pub reached: Option<String>,
    /// `ordinaryUsageAllowed`, the server's own yes or no on the plan's
    /// included use; None when it does not say (or says no bool).
    pub allowed: Option<bool>,
    /// Whether credits could carry a turn past a full window.
    pub credits: bool,
}

/// The rate limits reply: what `account/rateLimits/read`
/// answered. `rateLimits` is the single-bucket view the rollouts carry; the
/// per-limit view's `codex` bucket stands in for it if empty. The plan, the
/// reached type and the credits are the snapshot's; `ordinaryUsageAllowed` is
/// the answer's own. None when there is no window.
pub fn rate_limits(result: &Value) -> Result<Option<RateLimits>, String> {
    if !truthy(Some(result)) {
        return Ok(None);
    }
    let mut snap = prop(result, "rateLimits").cloned().unwrap_or(Value::Null);
    let mut w = windows(&snap)?;
    if w.is_empty() {
        snap = prop(result, "rateLimitsByLimitId")
            .filter(|b| truthy(Some(*b)))
            .and_then(|b| prop(b, "codex"))
            .cloned()
            .unwrap_or(Value::Null);
        w = windows(&snap)?;
    }
    if w.is_empty() {
        return Ok(None);
    }
    let text = |name: &str| {
        prop(&snap, name)
            .filter(|p| truthy(Some(*p)))
            .map(|p| to_ps_string(Some(p)))
    };
    let allowed = match prop(result, "ordinaryUsageAllowed") {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    };
    // [bool]($cr -and (hasCredits -eq $true -or unlimited -eq $true))
    let credits = prop(&snap, "credits")
        .filter(|c| truthy(Some(*c)))
        .is_some_and(|c| {
            json::eq_true(prop(c, "hasCredits")) || json::eq_true(prop(c, "unlimited"))
        });
    Ok(Some(RateLimits {
        windows: w,
        plan_type: text("planType"),
        reached: text("rateLimitReachedType"),
        allowed,
        credits,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_are_compact_json_and_end_at_a_newline() {
        assert_eq!(
            initialize("1.3.25"),
            "{\"id\":0,\"method\":\"initialize\",\"params\":{\"clientInfo\":{\"name\":\"chatq\",\"version\":\"1.3.25\"}}}\n"
        );
        assert_eq!(initialized(), "{\"method\":\"initialized\"}\n");
        assert!(initialize_experimental("1").contains("\"experimentalApi\":true"));
        let q = request("thread/queue/list", &json!({ "threadId": "t" }));
        let v: Value = serde_json::from_str(&q).unwrap();
        assert_eq!(v["id"].to_string(), REQUEST_ID);
        assert_eq!(v["method"], "thread/queue/list");
        assert_eq!(v["params"]["threadId"], "t");
        assert_eq!(
            rate_limits_read(),
            "{\"id\":1,\"method\":\"account/rateLimits/read\"}\n"
        );
        assert_eq!(
            refusal(&json!(7)),
            "{\"id\":7,\"error\":{\"code\":-32601,\"message\":\"chatq answers no requests\"}}\n"
        );
        assert!(refusal(&json!("a")).contains("\"id\":\"a\""));
    }

    #[test]
    fn a_line_is_read_for_the_id_waited_on() {
        let want = RATE_LIMITS_ID;
        let nothing = |l: &str| assert_eq!(hear(l, want), Heard::Nothing, "{l}");
        nothing("");
        nothing("  \t");
        nothing(r#"{"method":"note","params":{}}"#);
        nothing(r#"{"id":0,"result":{}}"#);
        nothing("not json");
        nothing("[1,2]");
        nothing(r#"{"result":{}}"#);
        // an unreadable line of another id is skipped too
        nothing(r#"{"id":0,"result":{broken"#);
        assert_eq!(
            hear(r#"{"id":5,"method":"x/y"}"#, want),
            Heard::Request(json!(5))
        );
        assert_eq!(
            hear(r#"{"id":"a","method":"x/y"}"#, want),
            Heard::Request(json!("a"))
        );
        assert_eq!(
            hear(r#"{"id":1,"result":{"a":1}}"#, want),
            Heard::Reply(Ok(Some(json!({ "a": 1 }))))
        );
        assert_eq!(
            hear(r#"{"id":"1","result":null}"#, want),
            Heard::Reply(Ok(Some(Value::Null)))
        );
        assert_eq!(hear(r#"{"id":1}"#, want), Heard::Reply(Ok(None)));
    }

    #[test]
    fn an_error_reply_says_its_message_or_just_error() {
        let want = RATE_LIMITS_ID;
        assert_eq!(
            hear(r#"{"id":1,"error":{"code":-1,"message":"nope"}}"#, want),
            Heard::Reply(Err("nope".into()))
        );
        assert_eq!(
            hear(r#"{"id":1,"error":{"code":-1}}"#, want),
            Heard::Reply(Err("error".into()))
        );
        assert_eq!(
            hear(r#"{"id":1,"error":{"message":""},"result":{}}"#, want),
            Heard::Reply(Err("error".into()))
        );
        assert_eq!(
            hear(r#"{"id":1,"error":null,"result":{"x":2}}"#, want),
            Heard::Reply(Ok(Some(json!({ "x": 2 }))))
        );
    }

    #[test]
    fn an_unreadable_line_with_the_wanted_id_is_an_answer_with_an_error() {
        let bad = Heard::Reply(Err("a reply that could not be read".into()));
        assert_eq!(hear(r#"{"id":1,"result":{broken"#, "1"), bad);
        assert_eq!(hear(r#"{"error":{"x":,},"id":1}"#, "1"), bad);
        assert_eq!(hear("{\"error\":{\"x\":,}, \"id\":1}  ", "1"), bad);
        assert_eq!(hear(r#"{"id":12,"result":{broken"#, "1"), Heard::Nothing);
    }

    #[test]
    fn a_window_is_named_by_its_length_or_its_place() {
        let r = json!({ "primary": { "used_percent": 12.5, "window_minutes": 300, "resets_at": 1792058400 },
            "secondary": { "usedPercent": "100", "windowDurationMins": 10080, "resetsAt": 1792144800 } });
        let w = windows(&r).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(
            (w[0].label, w[0].kind, w[0].percent),
            ("5h", "five_hour", 12.5)
        );
        assert_eq!(w[0].resets_at.map(|t| t.timestamp()), Some(1_792_058_400));
        assert_eq!(
            (w[1].label, w[1].kind, w[1].percent),
            ("week", "weekly", 100.0)
        );
        let kind = |m: Option<i64>, place: &str| {
            let mut win = json!({ "used_percent": 1 });
            if let Some(m) = m {
                win["window_minutes"] = json!(m);
            }
            windows(&json!({ place: win })).unwrap()[0].kind
        };
        assert_eq!(kind(None, "primary"), "five_hour");
        assert_eq!(kind(None, "secondary"), "weekly");
        assert_eq!(kind(Some(300), "secondary"), "five_hour");
        assert_eq!(kind(Some(301), "primary"), "weekly");
        assert_eq!(kind(Some(10080), "primary"), "weekly");
        assert_eq!(kind(Some(10081), "primary"), "monthly");
    }

    #[test]
    fn a_window_with_no_percent_is_left_out_and_a_bad_cast_is_an_err() {
        assert!(
            windows(&json!({ "primary": { "window_minutes": 300 } }))
                .unwrap()
                .is_empty()
        );
        assert!(
            windows(&json!({ "primary": null, "secondary": 0 }))
                .unwrap()
                .is_empty()
        );
        assert!(windows(&Value::Null).unwrap().is_empty());
        assert!(windows(&json!({ "primary": { "used_percent": "x" } })).is_err());
        assert!(
            windows(&json!({ "primary": { "used_percent": 1, "window_minutes": "x" } })).is_err()
        );
        // a reset that does not convert is none, not a throw
        let w = windows(&json!({ "primary": { "used_percent": 1, "resets_at": "soon" } })).unwrap();
        assert_eq!(w[0].resets_at, None);
        let w =
            windows(&json!({ "primary": { "used_percent": 1, "resets_at": 99999999999999_i64 } }))
                .unwrap();
        assert_eq!(w[0].resets_at, None);
    }

    #[test]
    fn a_reply_falls_back_to_the_codex_bucket_and_names_its_plan() {
        let win = json!({ "used_percent": 100, "window_minutes": 300, "resets_at": 1792058400 });
        let a = rate_limits(&json!({ "rateLimits": { "primary": win, "planType": "plus" } }))
            .unwrap()
            .unwrap();
        assert_eq!(a.plan_type.as_deref(), Some("plus"));
        assert_eq!(a.windows.len(), 1);
        let b = rate_limits(&json!({ "rateLimits": { "primary": null },
            "rateLimitsByLimitId": { "codex": { "primary": win, "planType": "pro" } } }))
        .unwrap()
        .unwrap();
        assert_eq!(b.plan_type.as_deref(), Some("pro"));
        assert!(
            rate_limits(&json!({ "rateLimits": { "primary": null } }))
                .unwrap()
                .is_none()
        );
        assert!(rate_limits(&json!({})).unwrap().is_none());
        assert!(rate_limits(&Value::Null).unwrap().is_none());
        assert!(
            rate_limits(&json!({ "rateLimits": { "primary": { "used_percent": "x" } } })).is_err()
        );
    }

    #[test]
    fn a_reply_says_what_was_reached_what_is_allowed_and_whether_credits_carry() {
        let win = json!({ "used_percent": 100, "window_minutes": 300, "resets_at": 1792058400 });
        let none = rate_limits(&json!({ "rateLimits": { "primary": win } }))
            .unwrap()
            .unwrap();
        assert_eq!(
            (none.reached, none.allowed, none.credits),
            (None, None, false)
        );
        let all = rate_limits(&json!({ "ordinaryUsageAllowed": false, "rateLimits": {
            "primary": win, "rateLimitReachedType": "rate_limit_reached",
            "credits": { "hasCredits": true } } }))
        .unwrap()
        .unwrap();
        assert_eq!(all.reached.as_deref(), Some("rate_limit_reached"));
        assert_eq!(all.allowed, Some(false));
        assert!(all.credits);
        // unlimited carries too; an empty reached type and an allowed that
        // is not a bool say nothing
        let a = rate_limits(&json!({ "ordinaryUsageAllowed": "no", "rateLimits": {
            "primary": win, "rateLimitReachedType": "",
            "credits": { "unlimited": true } } }))
        .unwrap()
        .unwrap();
        assert_eq!((a.reached, a.allowed, a.credits), (None, None, true));
        let b = rate_limits(&json!({ "rateLimits": { "primary": win,
            "credits": { "hasCredits": "false", "unlimited": 0 } } }))
        .unwrap()
        .unwrap();
        assert!(!b.credits);
        // -eq $true reads the string "True" and the number 1 as true
        let c = rate_limits(&json!({ "rateLimits": { "primary": win,
            "credits": { "hasCredits": "True" } } }))
        .unwrap()
        .unwrap();
        assert!(c.credits);
    }
}
