//! native/vectors/send-down.json (tests/vectors/send-down.ps1) through
//! chatq_send::down and reply::update_full: Send-ChatqDown over a transport
//! that records each request, the day's count, the whole answer from a
//! transcript or a job's own log, and the link made again. Each case runs in
//! a data/ of its own, in KST at the case's clock. A sealed body is answered
//! as what opening it gives (the deflate differs by encoder, D6), and the
//! sealed length in an error's text as N.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate::DownKind;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in};
use chatq_send::down::{Ctx, add_down_count, send_down, send_reply_text};
use chatq_send::reply::{Registered, update_full};
use chatq_send::seal::{EXPAND_MAX, open_down};
use chatq_send::transport::{Method, Reply, Request, Transport};
use chrono::{FixedOffset, TimeDelta};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::time::Duration;

/// A request as the transport kept it; the body still sealed.
struct Call {
    method: &'static str,
    url: String,
    headers: Vec<(String, String)>,
    body: String,
}

/// The seam of the generator: records every request and fails the verbs the
/// case says to, with the text it gives.
struct Seam {
    calls: RefCell<Vec<Call>>,
    refuse: Vec<(String, String)>,
}

impl Transport for Seam {
    fn send(&self, r: &Request) -> Result<Reply, String> {
        let method = r.method.as_str();
        // the seam answers what the generator's does: text/plain, 8 s
        assert_eq!(r.content_type, Some("text/plain"));
        assert_eq!(r.timeout, Duration::from_secs(8));
        assert!(matches!(r.method, Method::Post | Method::Put));
        self.calls.borrow_mut().push(Call {
            method,
            url: r.url.to_string(),
            headers: r
                .headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body: String::from_utf8(r.body.to_vec()).unwrap(),
        });
        // a relay's keep route is refused apart from ntfy.sh's POST
        let verb = if r.url.contains("/keep?title=") {
            "KEEP"
        } else {
            method
        };
        match self.refuse.iter().find(|(m, _)| m == verb) {
            Some((_, why)) => Err(why.clone()),
            None => Ok(Reply {
                status: 200,
                body: String::new(),
            }),
        }
    }
}

/// `-replace '\d+ characters sealed', 'N characters sealed'`
fn mask_sealed(s: &str) -> String {
    const WORD: &str = " characters sealed";
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find(WORD) {
        let digits = rest[..at]
            .bytes()
            .rev()
            .take_while(u8::is_ascii_digit)
            .count();
        if digits == 0 {
            out.push_str(&rest[..at + WORD.len()]);
        } else {
            out.push_str(&rest[..at - digits]);
            out.push('N');
            out.push_str(WORD);
        }
        rest = &rest[at + WORD.len()..];
    }
    out.push_str(rest);
    out
}

fn at(v: &Value, fl: Flavour, zone: Zone) -> Instant {
    let s = v.as_str().unwrap_or_else(|| panic!("a stamp, not {v}"));
    parse_stamp_in(s, fl, zone).unwrap_or_else(|| panic!("a stamp, not {s}"))
}

/// A list of lines written one to a line, as the generator writes them.
fn lines(v: &Value) -> String {
    let all: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap())
        .collect();
    all.join("\n") + "\n"
}

/// replies.json as the generator reads it back: parsed, or its text where it
/// does not parse.
fn file_answer(p: &Paths) -> Value {
    let Ok(t) = fs::read_to_string(p.replies()) else {
        return Value::Null;
    };
    serde_json::from_str::<Value>(&t).unwrap_or_else(|_| json!({ "raw": t }))
}

/// replies.log as its lines.
fn log_answer(p: &Paths) -> Value {
    let t = fs::read_to_string(p.log_dir().join("replies.log")).unwrap_or_default();
    Value::Array(
        t.split('\n')
            .filter(|l| !l.is_empty())
            .map(|l| mask_sealed(l).into())
            .collect(),
    )
}

/// What each request carried, opened as the page does, its `ts` the case's
/// clock written as now.
fn calls_answer(calls: &[Call], rc: &ReplyConfig, now: Instant) -> Value {
    let master = rc
        .master
        .as_deref()
        .map_or(&[][..], |m| m.as_slice())
        .to_vec();
    Value::Array(
        calls
            .iter()
            .map(|c| {
                let mut headers = Map::new();
                for (k, v) in &c.headers {
                    headers.insert(k.clone(), v.clone().into());
                }
                let did = c.headers.iter().find(|(k, _)| k == "X-Title");
                let body =
                    match open_down(&c.body, &master, did.map(|(_, v)| v.as_str()), EXPAND_MAX) {
                        Ok(plain) => {
                            let mut b: Value = serde_json::from_str(&plain).unwrap();
                            if b.get("ts").and_then(Value::as_i64) == Some(now.timestamp_millis()) {
                                b["ts"] = "now".into();
                            }
                            b
                        }
                        Err(e) => json!({ "unreadable": e }),
                    };
                json!({
                    "method": c.method, "url": c.url,
                    "headers": Value::Object(headers), "body": body,
                })
            })
            .collect(),
    )
}

fn answer(case: &Case, fl: Flavour, dir: &Path) -> Value {
    let i = &case.input;
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let p = Paths::new(dir.to_str().unwrap());
    fs::create_dir_all(&p.data).unwrap();
    fs::write(p.config(), i["config"].to_string()).unwrap();
    if let Some(f) = i.get("file").filter(|f| !f.is_null()) {
        let body = match f.get("text") {
            Some(t) => t.as_str().unwrap().to_string(),
            None => f["json"].to_string(),
        };
        fs::write(p.replies(), body).unwrap();
    }
    let fwd = p.data.replace('\\', "/");
    let mut job = i.get("job").filter(|j| !j.is_null()).cloned();
    if let Some(t) = i.get("transcript") {
        let path = format!("{fwd}/chat.jsonl");
        fs::write(&path, lines(&t["lines"])).unwrap();
        if let Some(j) = job.as_mut() {
            j["path"] = path.into();
        }
    }
    if let Some(l) = i.get("jobLog") {
        fs::create_dir_all(p.log_dir()).unwrap();
        let id = l["id"].as_str().unwrap();
        fs::write(p.log_dir().join(format!("{id}.jsonl")), lines(&l["lines"])).unwrap();
    }

    let zone = Zone::Fixed(
        FixedOffset::east_opt(i["utcOffsetMinutes"].as_i64().unwrap() as i32 * 60).unwrap(),
    );
    let now = at(&i["now"], fl, zone);
    let cfg = read_config(&p.config(), fl);
    let rc = replyconfig::read_in(&cfg, now, fl, zone);
    let refuse = i
        .get("refuse")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.to_ascii_uppercase(), v.as_str().unwrap().to_string()))
                .collect()
        })
        .unwrap_or_default();
    let seam = Seam {
        calls: RefCell::new(Vec::new()),
        refuse,
    };
    let watch = RefCell::new(Vec::<String>::new());
    let culture = Culture::invariant();
    // the IV is the same each time, as the generator's
    let random = |buf: &mut [u8]| {
        for (n, b) in buf.iter_mut().enumerate() {
            *b = 0x10 + n as u8;
        }
    };
    let log = |s: &str| watch.borrow_mut().push(mask_sealed(s));
    // chatqd has no question to ask (D9): the vectors never have one
    let ask = |_: &Value| None;
    let cx_at = |now: Instant| Ctx {
        paths: &p,
        rc: &rc,
        transport: &seam,
        now,
        fl,
        zone,
        culture: &culture,
        random: &random,
        log: &log,
        ask: &ask,
    };
    let mut err_at: Option<Instant> = None;
    let mut ans = Map::new();

    match i["op"].as_str().unwrap() {
        "down" => {
            let sends = if i.get("again").is_some() { 2 } else { 1 };
            let mut res = Vec::new();
            // -Count and -NoFallback
            let kind = i.get("count").map(|k| match k.as_str().unwrap() {
                "full" => DownKind::Full,
                _ => DownKind::Other,
            });
            let fallback = kind.filter(|_| i["noFallback"] != true);
            for n in 0..sends {
                let when = if n == 0 {
                    now
                } else {
                    now + TimeDelta::minutes(i["again"].as_i64().unwrap())
                };
                let r = send_down(
                    &cx_at(when),
                    &mut err_at,
                    i["did"].as_str().unwrap(),
                    i["body"].clone(),
                    fallback,
                );
                let bytes_match = r.ok
                    && seam
                        .calls
                        .borrow()
                        .last()
                        .is_some_and(|c| c.body.len() == r.bytes);
                let mut one = json!({
                    "ok": r.ok,
                    "error": r.error.as_deref().map(mask_sealed),
                    "attached": r.attached,
                    "cut": r.cut,
                    "bytesMatch": bytes_match,
                });
                if r.kept {
                    one["kept"] = true.into();
                }
                if r.spent {
                    one["spent"] = true.into();
                }
                res.push(one);
            }
            ans.insert(
                "returned".into(),
                if res.len() == 1 {
                    res.remove(0)
                } else {
                    Value::Array(res)
                },
            );
        }
        "count" => {
            let res: Vec<Value> = i["kinds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| {
                    let kind = match k.as_str().unwrap() {
                        "full" => DownKind::Full,
                        _ => DownKind::Other,
                    };
                    add_down_count(&cx_at(now), kind).into()
                })
                .collect();
            ans.insert("returned".into(), Value::Array(res));
        }
        "text" => {
            let r = send_reply_text(
                &cx_at(now),
                &mut err_at,
                i["aid"].as_str().unwrap(),
                i["event"].as_str().unwrap(),
                job.as_ref(),
                i["again"] == true,
            );
            ans.insert("returned".into(), r.sent.into());
            ans.insert("why".into(), r.why.map_or(Value::Null, Value::from));
        }
        "update" => {
            let r = &i["reply"];
            let text = |k: &str| r[k].as_str().unwrap_or_default();
            let some = |k: &str| Some(text(k).to_string()).filter(|s| !s.is_empty());
            let mut reg = Registered {
                aid: text("aid").to_string(),
                link: r
                    .get("link")
                    .and_then(Value::as_str)
                    .unwrap_or("stale")
                    .to_string(),
                usage_kind: some("usageKind"),
                card: text("card").to_string(),
                status: some("status"),
            };
            update_full(
                &cx_at(now),
                &mut err_at,
                &mut reg,
                i["event"].as_str().unwrap(),
                job.as_ref(),
            );
            // the time of the link is the real clock's in PowerShell: NOW
            let o = format!("&o={}", now.timestamp());
            let link = match reg.link.find(&o) {
                Some(at) => {
                    let end = at + o.len();
                    let more = reg.link[end..]
                        .bytes()
                        .take_while(u8::is_ascii_digit)
                        .count();
                    // a longer number is some other time
                    if more == 0 {
                        format!("{}&o=NOW{}", &reg.link[..at], &reg.link[end..])
                    } else {
                        reg.link.clone()
                    }
                }
                None => reg.link.clone(),
            };
            ans.insert("link".into(), link.into());
        }
        op => panic!("no such op: {op}"),
    }
    if i["op"] != "count" {
        ans.insert("calls".into(), calls_answer(&seam.calls.borrow(), &rc, now));
    }
    ans.insert("file".into(), file_answer(&p));
    ans.insert("log".into(), log_answer(&p));
    ans.insert(
        "watch".into(),
        Value::Array(watch.take().into_iter().map(Into::into).collect()),
    );
    Value::Object(ans)
}

#[test]
fn every_case_sends_as_powershell_does() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("send_down_vectors");
    let mut r = Report::new("send-down.json");
    for (n, case) in common::load("send-down").iter().enumerate() {
        for fl in case.flavours() {
            let dir = root.join(format!("{n:03}-{}", common::edition(fl)));
            r.check_ordered(case, fl, &answer(case, fl, &dir));
        }
    }
    r.finish();
}

#[test]
fn the_sealed_length_in_a_text_is_masked() {
    assert_eq!(
        mask_sealed("4012 characters sealed, too long to go inline"),
        "N characters sealed, too long to go inline"
    );
    assert_eq!(
        mask_sealed("down: 12 characters sealed - a characters sealed"),
        "down: N characters sealed - a characters sealed"
    );
}
