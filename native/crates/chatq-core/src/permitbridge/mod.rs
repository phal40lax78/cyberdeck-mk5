//! The permit bridge's pure core (native/SPEC.md 5.5.2): what the bridge
//! computes between its reads and writes, over plain inputs. The MCP replies
//! byte for byte as the vector froze them (string concatenation for the
//! envelopes, `ConvertTo-Json -Compress` as `fl`'s PowerShell writes it for
//! the parts it serializes), the rule engine ([rule], [wildcard]), the request
//! a call becomes, its digest, the verdict texts, and the pending pass. The
//! loop, the files, the
//! clock and the phone's key are chatqd's (`hooks/permit.rs`): every file
//! and log line this wants is an [Effect], and the files it reads come
//! through a [Host]. The answer check is `chatq-send`'s answer::permit,
//! whose verdict the host hands back as a [Heard].
//!
//! Strict JSON, as native/SPEC.md 5.5.6 D3 says: a line serde_json refuses is
//! "not JSON". Vector: native/vectors/permit-bridge.json.

pub mod rule;
pub mod wildcard;

use crate::json::{get, ieq, to_ps_string, truthy};
use crate::jsonraw;
use crate::permit::Where;
use crate::permitrun::{self, json_compact, json_text};
use crate::time::{Flavour, Instant, Zone, stamp_utc};
use crate::wire::b64url_encode;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The MCP protocol versions answered.
const PROTOCOLS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

/// What every refusal to the run ends with.
pub(crate) const RETRY: &str =
    ". Do not retry it; finish what you can without it and say what is left.";

/// The text a fault inside one call or one request's pass answers with.
pub const FAILED: &str = "chatq's permission bridge failed - denied";

/// A request the bridge holds for the phone: one entry of
/// `$State.Pending`.
#[derive(Clone, Debug, Default)]
pub struct Pending {
    pub rid: String,
    /// the call's id as it came, raw text
    pub id: String,
    pub tool: String,
    pub input_raw: String,
    pub digest: String,
    pub at: Instant,
    pub until: Instant,
    pub tool_use_id: String,
    /// the alert's answer id, once `<rid>.sent.json` says it
    pub aid: Option<String>,
    pub sent_seen: bool,
    /// the write ticks of `<rid>.ans.json` last read
    pub ans_stamp: Option<i64>,
}

/// What the bridge holds for
/// one run. The used nonces and answer ids are the answer check's
/// (chatq-send's `answer::Used`).
#[derive(Clone, Debug)]
pub struct State {
    pub job_id: String,
    pub run_id: String,
    pub wait_seconds: i64,
    pub tools: Vec<String>,
    pub max_per_run: i64,
    /// in the order they were asked
    pub pending: Vec<Pending>,
    /// the call's raw id to its request id
    pub by_id: Vec<(String, String)>,
    pub asked: i64,
    /// a request of this run timed out
    pub missed: bool,
    /// the bridge read a device answer key at its start; each request says so
    pub device_key: bool,
}

impl State {
    /// `-WaitSeconds` (the tests' short deadline, 0 for none) or the
    /// config's minutes.
    pub fn new(job_id: &str, run_id: &str, wait_seconds: i64, cfg: &permitrun::Config) -> State {
        State {
            job_id: job_id.into(),
            run_id: run_id.into(),
            wait_seconds: if wait_seconds > 0 {
                wait_seconds
            } else {
                i64::from(cfg.wait_minutes) * 60
            },
            tools: cfg.tools.clone(),
            max_per_run: i64::from(cfg.max_per_run),
            pending: Vec::new(),
            by_id: Vec::new(),
            asked: 0,
            missed: false,
            device_key: false,
        }
    }

    fn rid_of(&self, id: &str) -> Option<&str> {
        self.by_id
            .iter()
            .find(|(k, _)| ieq(k, id))
            .map(|(_, v)| v.as_str())
    }

    fn drop_id(&mut self, id: &str) {
        self.by_id.retain(|(k, _)| !ieq(k, id));
    }

    fn position(&self, rid: &str) -> Option<usize> {
        self.pending.iter().position(|p| ieq(&p.rid, rid))
    }
}

/// What a line's handling reads of the machine and the moment.
pub struct Env<'a> {
    /// `serverInfo.version`: chatqd's own
    pub version: &'a str,
    /// whose `ConvertTo-Json` the replies and the request file follow
    pub fl: Flavour,
    pub now: Instant,
    /// chatq's data folder, which the rules guard
    pub data: &'a str,
    pub here: &'a Where,
    /// a fresh request id (10 random letters), asked only for a call
    /// that goes to the phone
    pub rid: &'a dyn Fn() -> String,
}

/// What the bridge asks its host to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// a line for `permit.log`
    Log(String),
    /// `<rid>.req.json`, the text as it is written
    Write { rid: String, text: String },
    /// fields added to `<rid>.req.json` (`withdrawn`, `answer`, `timedOut`)
    Update {
        rid: String,
        fields: Vec<(String, Value)>,
    },
    /// one reply line to claude
    Send(String),
}

/// The answer to one MCP request: the reply line (None
/// for a notification, a call left waiting and a line to ignore) and what
/// else it did.
#[derive(Debug, Default)]
pub struct Handled {
    pub reply: Option<String>,
    pub effects: Vec<Effect>,
}

/// A byte-order mark in front of a line is not part of it: the trim.
pub fn trim_bom(line: &str) -> &str {
    line.trim_start_matches('\u{feff}')
}

/// The loop's `$line.Trim()` test: a blank line is skipped.
pub fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

fn text_json(s: &str, fl: Flavour) -> String {
    json_compact(&Value::String(s.into()), fl)
}

/// A result reply: the id as it came.
pub fn result(id_raw: &str, result_json: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id_raw},\"result\":{result_json}}}")
}

/// An error reply
pub fn error(id_raw: &str, code: i32, message: &str, fl: Flavour) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id_raw},\"error\":{{\"code\":{code},\"message\":{}}}}}",
        text_json(message, fl)
    )
}

/// The tool's answer, one text
/// block holding the verdict's JSON. `deny` None is an allow, exactly
/// `{"behavior":"allow"}`; it names no updatedInput and no permissions.
pub fn verdict(id_raw: &str, deny: Option<&str>, fl: Flavour) -> String {
    let v = match deny {
        None => "{\"behavior\":\"allow\"}".to_string(),
        Some(m) => json_compact(&json!({"behavior": "deny", "message": m}), fl),
    };
    result(
        id_raw,
        &format!(
            "{{\"content\":[{{\"type\":\"text\",\"text\":{}}}]}}",
            text_json(&v, fl)
        ),
    )
}

/// What Claude reads for a call the user denied, with their note.
pub fn denied_say(note: Option<&str>) -> String {
    let mut say = "The user denied this. Do not retry it.".to_string();
    if let Some(n) = note.filter(|n| !n.is_empty()) {
        say.push_str(&format!(" Their note: \"{n}\""));
    }
    say
}

/// What binds an answer to one request: the base64url of the first 16 bytes
/// of SHA-256 over the request id, the tool and its input as Claude sent it.
pub fn digest(rid: &str, tool: &str, input_raw: &str) -> String {
    let h = Sha256::digest(format!("chatq-permit\n{rid}\n{tool}\n{input_raw}").as_bytes());
    b64url_encode(&h[..16])
}

/// What a caught panic said, for the log and the deny's why.
pub fn panic_text(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| e.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".into())
}

/// One MCP request: initialize, ping, tools/list, tools/call (decide),
/// notifications/cancelled; anything else with an id is "Method not found".
/// `line` has its byte-order mark off already.
pub fn request(line: &str, st: &mut State, env: &Env) -> Handled {
    let fl = env.fl;
    let mut out = Handled::default();
    let m = match serde_json::from_str::<Value>(line) {
        Ok(v) if truthy(Some(&v)) => v,
        _ => {
            out.effects.push(Effect::Log(
                "bridge: a line that is not JSON - ignored".into(),
            ));
            return out;
        }
    };
    let method = to_ps_string(get(Some(&m), "method"));
    let id_raw = jsonraw::get_raw(line, "id").filter(|s| !s.is_empty());
    if wildcard::like(&method, "notifications/*").unwrap_or(false) {
        if ieq(&method, "notifications/cancelled")
            && let Some(rq) = jsonraw::get_raw(line, "params.requestId").filter(|s| !s.is_empty())
            && let Some(rid) = st.rid_of(&rq).map(str::to_string)
            && let Some(i) = st.position(&rid)
        {
            let rid = st.pending.remove(i).rid;
            st.drop_id(&rq);
            out.effects.push(Effect::Update {
                rid: rid.clone(),
                fields: vec![("withdrawn".into(), json!(true))],
            });
            out.effects
                .push(Effect::Log(format!("bridge: {rid} withdrawn by claude")));
        }
        return out;
    }
    let Some(id) = id_raw else {
        return out;
    };
    let params = get(Some(&m), "params");
    out.reply = if ieq(&method, "initialize") {
        let asked = to_ps_string(get(params, "protocolVersion"));
        let pv = if PROTOCOLS.iter().any(|p| ieq(p, &asked)) {
            asked.as_str()
        } else {
            "2025-06-18"
        };
        let r = json!({
            "protocolVersion": pv,
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "chatqpermit", "version": env.version},
        });
        Some(result(&id, &json_compact(&r, fl)))
    } else if ieq(&method, "ping") {
        Some(result(&id, "{}"))
    } else if ieq(&method, "tools/list") {
        let tool = json!({
            "name": "decide",
            "description": "chatq's own: routes this run's permission prompts to the user's phone. Never call it yourself.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tool_name": {"type": "string"},
                    "input": {"type": "object"},
                    "tool_use_id": {"type": "string"},
                },
                "required": ["tool_name", "input"],
            },
        });
        Some(result(
            &id,
            &format!("{{\"tools\":[{}]}}", json_compact(&tool, fl)),
        ))
    } else if ieq(&method, "tools/call") {
        let name = to_ps_string(get(params, "name"));
        if ieq(&name, "decide") {
            let r = catch_unwind(AssertUnwindSafe(|| {
                call(st, line, &m, &id, env, &mut out.effects)
            }));
            match r {
                Ok(Ok(reply)) => reply,
                Ok(Err(e)) => Some(call_failed(&e, &id, fl, &mut out.effects)),
                Err(p) => Some(call_failed(&panic_text(&*p), &id, fl, &mut out.effects)),
            }
        } else {
            Some(error(&id, -32602, &format!("no tool {name}"), fl))
        }
    } else {
        Some(error(&id, -32601, "Method not found", fl))
    };
    out
}

fn call_failed(why: &str, id: &str, fl: Flavour, fx: &mut Vec<Effect>) -> String {
    fx.push(Effect::Log(format!("bridge: the call failed - {why}")));
    verdict(id, Some(FAILED), fl)
}

/// One tools/call for decide,
/// denied at once by rule, or written as `<rid>.req.json` and left waiting
/// (None). Err is a throw, which the caller answers as failed.
fn call(
    st: &mut State,
    line: &str,
    m: &Value,
    id: &str,
    env: &Env,
    fx: &mut Vec<Effect>,
) -> Result<Option<String>, String> {
    let fl = env.fl;
    let args = get(get(Some(m), "params"), "arguments");
    let in_obj = get(args, "input").filter(|v| !v.is_null());
    let raw = jsonraw::get_raw(line, "params.arguments.input");
    let tool = match get(args, "tool_name") {
        Some(Value::String(s)) if (1..=100).contains(&s.encode_utf16().count()) => Some(s.clone()),
        _ => None,
    };
    let (Some(tool), Some(_), Some(raw)) = (tool, in_obj, raw.filter(|r| r.starts_with('{')))
    else {
        fx.push(Effect::Log(
            "bridge: a request it could not read - denied".into(),
        ));
        return Ok(Some(verdict(
            id,
            Some("chatq could not read the request - denied."),
            fl,
        )));
    };
    if let Some(why) = rule::rule(&tool, in_obj, st, env.data, env.here)? {
        fx.push(Effect::Log(format!(
            "bridge: {tool} denied by rule - {why}"
        )));
        return Ok(Some(verdict(id, Some(&why), fl)));
    }
    let rid = (env.rid)();
    let now = env.now;
    let until = now + chrono::Duration::seconds(st.wait_seconds);
    let tuid = to_ps_string(get(args, "tool_use_id"));
    let digest = digest(&rid, &tool, &raw);
    let mut req = json!({
        "v": 1, "rid": rid, "run": st.run_id, "tool": tool, "inputRaw": raw,
        "toolUseId": tuid, "at": stamp_utc(now), "until": stamp_utc(until), "digest": digest,
    });
    if st.device_key {
        req["deviceKey"] = json!(true);
    }
    fx.push(Effect::Write {
        rid: rid.clone(),
        text: json_text(&req, Flavour::Desktop),
    });
    st.asked += 1;
    st.pending.push(Pending {
        rid: rid.clone(),
        id: id.into(),
        tool: tool.clone(),
        input_raw: raw,
        digest,
        at: now,
        until,
        tool_use_id: tuid.clone(),
        ..Pending::default()
    });
    st.drop_id(id);
    st.by_id.push((id.into(), rid.clone()));
    fx.push(Effect::Log(format!(
        "bridge: {rid} {tool} asked ({tuid}), until {}",
        Zone::Local.wall(until).format("%H:%M:%S")
    )));
    Ok(None)
}

/// What the answer check made of the phone's answer (chatq-send's
/// `answer::permit`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    Allow,
    /// with the phone's note, none when it sent none
    Refuse(Option<String>),
    /// a refuse that did not verify: it still refuses, with no note
    RefuseUnverified,
    /// anything else: the deadline decides. The reason is logged.
    Wait(Option<String>),
}

/// What the pending pass reads from files.
pub trait Host {
    /// `<rid>.sent.json` as the watcher wrote it; None when there is none
    /// or it reads as nothing
    fn sent(&mut self, rid: &str) -> Option<Value>;
    /// the write ticks of `<rid>.ans.json`; None when there is none
    fn ans_stamp(&mut self, rid: &str) -> Option<i64>;
    /// `<rid>.ans.json` read and checked against the phone's key as it is
    /// now; None when it reads as nothing. Err is a throw.
    fn answer(&mut self, rid: &str, p: &Pending) -> Result<Option<Heard>, String>;
}

struct Look {
    say: Option<String>,
    allow: bool,
    mark: Option<&'static str>,
    missed: bool,
}

fn look(
    p: &mut Pending,
    wait_seconds: i64,
    now: Instant,
    host: &mut dyn Host,
    fx: &mut Vec<Effect>,
) -> Result<Look, String> {
    let mut l = Look {
        say: None,
        allow: false,
        mark: None,
        missed: false,
    };
    if !p.sent_seen
        && let Some(s) = host.sent(&p.rid).filter(|s| truthy(Some(s)))
    {
        p.sent_seen = true;
        let dec = to_ps_string(get(Some(&s), "declined"));
        if dec.is_empty() {
            p.aid = Some(to_ps_string(get(Some(&s), "aid")));
        } else {
            l.say = Some(format!("Nobody can approve this right now: {dec}{RETRY}"));
            l.mark = Some("declined");
        }
    }
    // an answer is read only once the alert it answers is known: one seen a
    // step before its .sent.json would fail on the aid, and a sealed permit
    // would then sit unread until its file changed
    if l.say.is_none()
        && p.sent_seen
        && let Some(stamp) = host.ans_stamp(&p.rid)
        && Some(stamp) != p.ans_stamp
    {
        p.ans_stamp = Some(stamp);
        match host.answer(&p.rid, p)? {
            Some(Heard::Allow) => {
                l.allow = true;
                l.mark = Some("allowed");
            }
            Some(Heard::Refuse(note)) => {
                l.say = Some(denied_say(note.as_deref()));
                l.mark = Some("refused");
            }
            Some(Heard::RefuseUnverified) => {
                l.say = Some(denied_say(None));
                l.mark = Some("refused");
            }
            Some(Heard::Wait(why)) => fx.push(Effect::Log(format!(
                "bridge: {} an answer that does not hold - {}; still waiting",
                p.rid,
                why.unwrap_or_default()
            ))),
            None => {}
        }
    }
    if !l.allow && l.say.is_none() && now > p.until {
        let mins = ((wait_seconds as f64 / 60.0).round_ties_even() as i64).max(1);
        l.say = Some(format!(
            "Nobody approved this within {mins} minute{}, so it was denied{RETRY}",
            if mins == 1 { "" } else { "s" }
        ));
        l.mark = Some("timeout");
        l.missed = true;
    }
    Ok(l)
}

/// The pending pass: each request still waiting, the
/// watcher's word on it (sent, or declined), the phone's answer and the
/// deadline, answered in whatever order they settle. Each request's pass is
/// guarded: a fault answers that request with [FAILED] and marks it
/// `failed`, and the others go on waiting.
pub fn update_pending(
    st: &mut State,
    now: Instant,
    fl: Flavour,
    host: &mut dyn Host,
) -> Vec<Effect> {
    let mut fx = Vec::new();
    let rids: Vec<String> = st.pending.iter().map(|p| p.rid.clone()).collect();
    for rid in rids {
        let Some(i) = st.position(&rid) else {
            continue;
        };
        let wait = st.wait_seconds;
        let r = catch_unwind(AssertUnwindSafe(|| {
            look(&mut st.pending[i], wait, now, host, &mut fx)
        }));
        let l = match r {
            Ok(Ok(l)) => l,
            Ok(Err(e)) => failed(&rid, &e, &mut fx),
            Err(p) => failed(&rid, &panic_text(&*p), &mut fx),
        };
        if !l.allow && l.say.is_none() {
            continue;
        }
        st.missed |= l.missed;
        let p = st.pending.remove(i);
        st.drop_id(&p.id);
        fx.push(Effect::Send(verdict(&p.id, l.say.as_deref(), fl)));
        let mark = l.mark.unwrap_or("failed");
        let mut fields = vec![("answer".to_string(), json!(mark))];
        if mark == "timeout" {
            fields.push(("timedOut".into(), json!(true)));
        }
        fx.push(Effect::Update {
            rid: rid.clone(),
            fields,
        });
        fx.push(Effect::Log(format!("bridge: {rid} {} {mark}", p.tool)));
    }
    fx
}

fn failed(rid: &str, why: &str, fx: &mut Vec<Effect>) -> Look {
    fx.push(Effect::Log(format!("bridge: {rid} - {why}")));
    Look {
        say: Some(FAILED.into()),
        allow: false,
        mark: Some("failed"),
        missed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    struct Boom;

    impl Host for Boom {
        fn sent(&mut self, rid: &str) -> Option<Value> {
            if rid == "a" {
                panic!("the file vanished");
            }
            None
        }
        fn ans_stamp(&mut self, _: &str) -> Option<i64> {
            None
        }
        fn answer(&mut self, _: &str, _: &Pending) -> Result<Option<Heard>, String> {
            Ok(None)
        }
    }

    fn waiting(rid: &str, id: &str, now: Instant) -> Pending {
        Pending {
            rid: rid.into(),
            id: id.into(),
            tool: "Bash".into(),
            at: now,
            until: now + chrono::Duration::seconds(600),
            ..Pending::default()
        }
    }

    #[test]
    fn a_panic_in_one_requests_pass_denies_it_and_the_others_go_on_waiting() {
        let now = chrono::Utc
            .with_ymd_and_hms(2026, 10, 15, 12, 0, 0)
            .unwrap();
        let cfg = permitrun::config(&json!({}), Flavour::Core);
        let mut st = State::new("j", "r", 0, &cfg);
        st.pending = vec![waiting("a", "1", now), waiting("b", "2", now)];
        let fx = update_pending(&mut st, now, Flavour::Core, &mut Boom);
        assert_eq!(st.pending.len(), 1);
        assert_eq!(st.pending[0].rid, "b");
        assert!(!st.missed);
        let sent: Vec<&Effect> = fx.iter().filter(|e| matches!(e, Effect::Send(_))).collect();
        assert_eq!(
            sent,
            [&Effect::Send(verdict("1", Some(FAILED), Flavour::Core))]
        );
        assert!(fx.contains(&Effect::Update {
            rid: "a".into(),
            fields: vec![("answer".into(), json!("failed"))],
        }));
    }

    #[test]
    fn a_bridge_with_a_device_key_says_so_in_its_request() {
        let now = chrono::Utc
            .with_ymd_and_hms(2026, 10, 15, 12, 0, 0)
            .unwrap();
        let cfg = permitrun::config(&json!({}), Flavour::Core);
        let here = Where {
            home: "C:\\Users\\nobody".into(),
            cwd: "C:\\w".into(),
            machine: "pc".into(),
        };
        let rid = || "r".to_string();
        let env = Env {
            version: "1",
            fl: Flavour::Core,
            now,
            data: "C:\\w\\data",
            here: &here,
            rid: &rid,
        };
        let line = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"decide","arguments":{"tool_name":"Bash","input":{"command":"ls"},"tool_use_id":"t"}}}"#;
        for key in [true, false] {
            let mut st = State::new("j", "r", 0, &cfg);
            st.device_key = key;
            let out = request(line, &mut st, &env);
            let text = out.effects.iter().find_map(|e| match e {
                Effect::Write { text, .. } => Some(text),
                _ => None,
            });
            let req: Value = serde_json::from_str(text.expect("a request written")).unwrap();
            assert_eq!(req.get("deviceKey"), key.then_some(&json!(true)), "{key}");
        }
    }
}
