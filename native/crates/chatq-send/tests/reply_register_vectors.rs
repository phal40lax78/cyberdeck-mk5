//! native/vectors/reply-register.json (tests/vectors/reply-register.ps1)
//! through chatq_send::reply: New-ChatqReplyAlert over each case's
//! config.json and data/replies.json with the random bytes it draws fixed,
//! its answer and the file it leaves; the link alone; the window. Each case
//! runs in a data/ of its own, in KST at the case's clock.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::config::read_config;
use chatq_core::paths::Paths;
use chatq_core::replyconfig;
use chatq_core::replystate::Permit;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_utc};
use chatq_send::reply::{Ctx, LinkParts, NewReply, link, new_alert, open_window};
use chrono::FixedOffset;
use common::{Case, Report, hex};
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use std::path::Path;

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// A stamp as the case holds it, with a zone when it has none.
fn at(v: &Value, fl: Flavour, zone: Zone) -> Instant {
    let s = v.as_str().unwrap_or_else(|| panic!("a stamp, not {v}"));
    parse_stamp_in(s, fl, zone).unwrap_or_else(|| panic!("a stamp, not {s}"))
}

/// The permit as the case gives it, a hashtable of text and stamps.
fn permit(v: &Value, fl: Flavour, zone: Zone) -> Permit {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let t = |k: &str| v.get(k).filter(|x| !x.is_null()).map(|x| at(x, fl, zone));
    Permit {
        run: s("run"),
        rid: s("rid"),
        digest: s("digest"),
        until: t("until"),
        state: s("state"),
        tool: s("tool"),
        tool_use_id: s("toolUseId"),
        asked: t("asked"),
        answered_at: t("answeredAt"),
    }
}

/// replies.json read back as the generator does: parsed, or its text where
/// it does not parse; each alert's path with the data/ folder as `<data>`;
/// `since` a minute before the clock as `now-60`.
fn file_answer(p: &Paths, fwd: &str, now: Instant) -> Value {
    let Ok(t) = fs::read_to_string(p.replies()) else {
        return Value::Null;
    };
    let Ok(mut f) = serde_json::from_str::<Value>(&t) else {
        return json!({ "raw": t });
    };
    if let Some(alerts) = f.get_mut("alerts").and_then(Value::as_object_mut) {
        for a in alerts.values_mut() {
            let swapped = a
                .get("path")
                .and_then(Value::as_str)
                .and_then(|s| s.strip_prefix(fwd))
                .map(|rest| format!("<data>{rest}"));
            if let Some(s) = swapped {
                a["path"] = s.into();
            }
        }
    }
    if f["since"].as_i64() == Some(now.timestamp() - 60) {
        f["since"] = "now-60".into();
    }
    f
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
        match t["kind"].as_str() {
            Some("file") => fs::write(&path, vec![b'x'; t["bytes"].as_u64().unwrap() as usize]),
            Some("dir") => fs::create_dir_all(&path),
            _ => Ok(()),
        }
        .unwrap();
        job.as_mut().expect("a job to point at it")["path"] = path.into();
    }

    let zone = Zone::Fixed(
        FixedOffset::east_opt(i["utcOffsetMinutes"].as_i64().unwrap() as i32 * 60).unwrap(),
    );
    let now = at(&i["now"], fl, zone);
    let cfg = read_config(&p.config(), fl);
    let rc = replyconfig::read_in(&cfg, now, fl, zone);
    let ctx = Ctx {
        paths: &p,
        now,
        fl,
        zone,
    };
    let event = i["event"].as_str().unwrap_or_default();

    match i["op"].as_str().unwrap() {
        "new" => {
            let bytes = hex(i["random"].as_str().unwrap());
            let at_byte = Cell::new(0);
            let random = |buf: &mut [u8]| {
                let from = at_byte.get();
                buf.copy_from_slice(&bytes[from..from + buf.len()]);
                at_byte.set(from + buf.len());
            };
            let r = NewReply {
                event,
                job: job.as_ref(),
                usage_kind: text(i, "usageKind"),
                permit: i
                    .get("permit")
                    .filter(|v| !v.is_null())
                    .map(|v| permit(v, fl, zone)),
                card: text(i, "card"),
                seen_at: i
                    .get("seenAt")
                    .filter(|v| !v.is_null())
                    .map(|v| at(v, fl, zone)),
                status: text(i, "status"),
            };
            // an Err is PowerShell's $null (a failed write) or its throw,
            // which Send-ChatqAlert's catch turns into no link as well
            let returned = match new_alert(&ctx, &rc, &r, &random) {
                Ok(Some(g)) => json!({
                    "aid": g.aid, "link": g.link, "usageKind": g.usage_kind,
                    "card": g.card, "status": g.status,
                }),
                _ => Value::Null,
            };
            json!({ "returned": returned, "file": file_answer(&p, &fwd, now) })
        }
        "link" => {
            let parts = LinkParts {
                usage_kind: text(i, "usageKind"),
                card: text(i, "card").unwrap_or_default(),
                full: i["full"] == true,
                at: i["at"].as_i64().unwrap_or(0),
                status: text(i, "status"),
            };
            let aid = i["aid"].as_str().unwrap();
            json!({ "link": link(&rc, aid, event, job.as_ref(), &parts, fl) })
        }
        "window" => {
            let opened = open_window(&ctx, &rc).is_ok();
            json!({ "opened": opened, "file": file_answer(&p, &fwd, now) })
        }
        op => panic!("no such op: {op}"),
    }
}

#[test]
fn every_case_registers_as_powershell_does() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("reply_register_vectors");
    let mut r = Report::new("reply-register.json");
    for (n, case) in common::load("reply-register").iter().enumerate() {
        for fl in case.flavours() {
            let dir = root.join(format!("{n:03}-{}", common::edition(fl)));
            r.check_ordered(case, fl, &answer(case, fl, &dir));
        }
    }
    r.finish();
}

#[test]
fn a_stamp_reads_back_as_the_files_own() {
    // the runner's own: the stamps it feeds in are the 'o' form the file holds
    let t = at(
        &json!("2026-10-15T12:00:00.0000000Z"),
        Flavour::Core,
        Zone::Fixed(FixedOffset::east_opt(0).unwrap()),
    );
    assert_eq!(stamp_utc(t), "2026-10-15T12:00:00.0000000Z");
}
