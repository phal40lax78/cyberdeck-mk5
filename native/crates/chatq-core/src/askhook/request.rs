//! The request file the hook writes to `data/ask/<rid>.req.json`: the
//! ordered object [Start-ChatqAskHook](src/ask.ps1) builds, the rewrites of
//! [Set-ChatqAskState](src/ask.ps1) and the text
//! [Save-ChatqJson](src/queue.ps1) makes of either. Both hooks run under
//! Windows PowerShell on Windows, so the text is 5.1's
//! ([permitrun::json_text] as `Desktop`, native/SPEC.md 5.5.6 Q10). The watcher,
//! the board and the overlay read the file back. Vector:
//! native/vectors/ask-hook.json.

use crate::permitrun::json_text;
use crate::time::Flavour;
use serde_json::{Map, Value, json};

/// What the hook knows when it writes a request.
pub struct Fields<'a> {
    pub rid: &'a str,
    /// `open` or `declined`
    pub state: &'a str,
    /// why it was declined
    pub why: Option<&'a str>,
    pub session: &'a str,
    pub cwd: &'a str,
    /// stdin's `permission_mode`
    pub mode: &'a str,
    pub questions_raw: &'a str,
    /// the call's id, None when it was not found in the transcript
    pub tool_use_id: Option<&'a str>,
    pub qh: &'a str,
    /// `'o'` stamps, UTC
    pub at: &'a str,
    pub until: &'a str,
    pub hook_pid: u32,
    pub cli_pid: i32,
    /// the registry entry's `procStart`, as it was read
    pub cli_start: Value,
    /// the hook holds `<rid>.lock`: the request says so, just before
    /// `changedAt`
    pub lock: bool,
    /// the hook read a device answer key, so the device's card may have
    /// buttons; the field is absent otherwise
    pub device_key: bool,
    pub changed_at: &'a str,
    /// a declined request's `cli` or `mode`, which come after `changedAt`
    /// (`mode` is there already, and stays where it is)
    pub extra: &'a [(&'a str, String)],
}

/// The request as the hook builds it: `v, rid, state, why, session, cwd,
/// mode, questionsRaw, toolUseId, qh, at, until, hookPid, cliPid, cliStart,
/// [lock,] [deviceKey,] changedAt`, then each `extra`.
pub fn build(f: &Fields) -> Value {
    let mut m = Map::new();
    m.insert("v".into(), json!(1));
    m.insert("rid".into(), json!(f.rid));
    m.insert("state".into(), json!(f.state));
    m.insert("why".into(), json!(f.why));
    m.insert("session".into(), json!(f.session));
    m.insert("cwd".into(), json!(f.cwd));
    m.insert("mode".into(), json!(f.mode));
    m.insert("questionsRaw".into(), json!(f.questions_raw));
    m.insert("toolUseId".into(), json!(f.tool_use_id));
    m.insert("qh".into(), json!(f.qh));
    m.insert("at".into(), json!(f.at));
    m.insert("until".into(), json!(f.until));
    m.insert("hookPid".into(), json!(f.hook_pid));
    m.insert("cliPid".into(), json!(f.cli_pid));
    m.insert("cliStart".into(), f.cli_start.clone());
    if f.lock {
        m.insert("lock".into(), json!(true));
    }
    if f.device_key {
        m.insert("deviceKey".into(), json!(true));
    }
    m.insert("changedAt".into(), json!(f.changed_at));
    for (k, v) in f.extra {
        m.insert((*k).into(), json!(v));
    }
    Value::Object(m)
}

/// [Set-ChatqAskState](src/ask.ps1) on the request as the file holds it: its
/// `state` and `changedAt` set and each of `more` put in, a key that is
/// there where it was and a new one at the end. None where nothing is
/// written: `from` is set and the file says another state (the watcher moves
/// a request that is still open, never one the hook has answered since).
pub fn set_state(
    req: &Value,
    state: &str,
    more: &[(&str, Value)],
    stamp: &str,
    from: Option<&str>,
) -> Option<Value> {
    let mut m = req.as_object()?.clone();
    if let Some(from) = from
        && !crate::json::ieq(&crate::json::to_ps_string(m.get("state")), from)
    {
        return None;
    }
    m.insert("state".into(), json!(state));
    m.insert("changedAt".into(), json!(stamp));
    for (k, v) in more {
        m.insert((*k).into(), v.clone());
    }
    Some(Value::Object(m))
}

/// The file's text: `ConvertTo-Json -Depth 8`, no final newline.
pub fn text(req: &Value) -> String {
    json_text(req, Flavour::Desktop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields<'a>(extra: &'a [(&'a str, String)]) -> Fields<'a> {
        Fields {
            rid: "r1",
            state: "open",
            why: None,
            session: "s1",
            cwd: "C:\\w",
            mode: "default",
            questions_raw: "[]",
            tool_use_id: None,
            qh: "qh",
            at: "2026-12-12T01:00:00.0000000Z",
            until: "2026-12-12T05:00:00.0000000Z",
            hook_pid: 42,
            cli_pid: 7,
            cli_start: json!("133"),
            lock: true,
            device_key: false,
            changed_at: "2026-12-12T01:00:01.0000000Z",
            extra,
        }
    }

    fn keys(v: &Value) -> Vec<&str> {
        v.as_object().unwrap().keys().map(String::as_str).collect()
    }

    #[test]
    fn the_lock_sits_just_before_changed_at() {
        let r = build(&fields(&[]));
        let k = keys(&r);
        assert_eq!(&k[k.len() - 3..], ["cliStart", "lock", "changedAt"]);
        assert_eq!(r["why"], Value::Null);
        assert_eq!(r["toolUseId"], Value::Null);
        let r = build(&Fields {
            lock: false,
            ..fields(&[])
        });
        assert!(!keys(&r).contains(&"lock"));
        assert!(!keys(&r).contains(&"deviceKey"));
        let r = build(&Fields {
            device_key: true,
            ..fields(&[])
        });
        let k = keys(&r);
        assert_eq!(&k[k.len() - 3..], ["lock", "deviceKey", "changedAt"]);
        assert_eq!(r["deviceKey"], json!(true));
    }

    #[test]
    fn a_declined_modes_extra_stays_in_place_and_a_cli_one_is_appended() {
        let e = [("mode", "plan".to_string())];
        let r = build(&Fields {
            mode: "plan",
            ..fields(&e)
        });
        assert_eq!(keys(&r).iter().filter(|k| **k == "mode").count(), 1);
        let e = [("cli", "2.0.1".to_string())];
        let r = build(&fields(&e));
        assert_eq!(keys(&r).last(), Some(&"cli"));
    }

    #[test]
    fn a_rewrite_keeps_the_keys_it_has_and_adds_the_rest_at_the_end() {
        let r = build(&fields(&[]));
        let w = set_state(&r, "answered", &[("answeredAt", json!("t"))], "t2", None).unwrap();
        let k = keys(&w);
        assert_eq!(keys(&r), k[..k.len() - 1]);
        assert_eq!(k.last(), Some(&"answeredAt"));
        assert_eq!(
            (w["state"].as_str(), w["changedAt"].as_str()),
            (Some("answered"), Some("t2"))
        );
        assert!(set_state(&w, "gone", &[], "t3", Some("open")).is_none());
        assert!(set_state(&w, "gone", &[], "t3", Some("ANSWERED")).is_some());
    }
}
