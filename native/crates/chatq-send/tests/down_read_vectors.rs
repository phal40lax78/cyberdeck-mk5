//! native/vectors/down-read.json (tests/vectors/down-read.ps1): what the
//! phone's board reads of a chat: the last turn with its switches, a page of
//! the talk before it, and the board's `read` and `earlier` up to their send,
//! against both PowerShells.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::autoscan;
use chatq_core::paths::Paths;
use chatq_core::replystate;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chatq_send::down::{Look, Part, TurnOpts, earlier_within, last_turn, plan_earlier, plan_read};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const SID: &str = "0a1b2c3d-1111-2222-3333-444455556666";

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn now() -> Instant {
    DateTime::parse_from_rfc3339("2026-10-15T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn parts(p: &[Part]) -> Value {
    p.iter()
        .map(|p| json!({"t": p.t, "s": p.s}))
        .collect::<Vec<_>>()
        .into()
}

/// An offset of a case: as written, or "L<n>" the end of line n with "+k".
fn offset(v: &Value, ends: &[i64]) -> Option<i64> {
    let Some(s) = v.as_str() else {
        return v.as_i64();
    };
    let Some(s) = s.strip_prefix('L') else {
        return s.parse().ok();
    };
    let (line, more) = match s.find(['+', '-']) {
        Some(i) => (&s[..i], s[i..].parse::<i64>().unwrap()),
        None => (s, 0),
    };
    Some(ends[line.parse::<usize>().unwrap() - 1] + more)
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let input = &case.input;
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let who = input["provider"].as_str().unwrap_or("claude");
    let path = if who == "copilotcli" {
        dir.join(SID).join("events.jsonl")
    } else {
        dir.join(format!("{SID}.jsonl"))
    };
    let mut lines: Vec<String> = input["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| l.as_str().unwrap().to_string())
        .collect();
    if let Some(n) = input["long"].as_u64() {
        lines.insert(1, "x".repeat(n as usize));
    }
    let mut ends: Vec<i64> = Vec::new();
    if !input["lines"].is_null() {
        let mut bytes = String::new();
        for l in &lines {
            bytes.push_str(l);
            bytes.push('\n');
            ends.push(bytes.len() as i64);
        }
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
    }
    let max = input["max"].as_i64().unwrap();
    let got = match input["op"].as_str().unwrap() {
        "turn" => {
            let opts = TurnOpts {
                skip_summary: input["skipSummary"] == true,
                end: offset(&input["end"], &ends).unwrap(),
            };
            match last_turn(&path, max, who, opts, fl, zone()) {
                Some(t) => json!({"parts": parts(&t.turn.parts), "cut": t.turn.cut,
                    "from": t.from, "at": t.turn.at.map(stamp_utc)}),
                None => Value::Null,
            }
        }
        "earlier" => {
            let before = offset(&input["before"], &ends).unwrap();
            let size = |k: &str| input[k].as_u64().unwrap();
            let window = (size("window"), size("cap"));
            match earlier_within(&path, before, max, who, window, fl, zone()) {
                Some(e) => json!({"parts": parts(&e.parts), "cut": e.cut, "from": e.from,
                    "top": e.top}),
                None => Value::Null,
            }
        }
        _ => act(input, fl, dir, &path, who, &ends),
    };
    report.check(case, fl, &got);
}

/// The `read` or `earlier` of the handle `abcdef`, as chatqd plans it, what
/// goes down, and the length the handle keeps after a `read`.
fn act(input: &Value, fl: Flavour, dir: &Path, path: &Path, who: &str, ends: &[i64]) -> Value {
    let p = Paths::new(&dir.to_string_lossy());
    let other = dir.join("other.jsonl");
    let meant = if input["pickPath"] == true {
        &other
    } else {
        path
    };
    let mut pick = json!({"kind": "chat", "sessionId": SID, "provider": who,
        "path": meant.to_string_lossy(), "cwd": dir.to_string_lossy(), "home": null,
        "expires": "2099-01-01T00:00:00Z"});
    if !input["len"].is_null() {
        pick["len"] = offset(&input["len"], ends).unwrap().into();
    }
    let replies = p.replies();
    fs::create_dir_all(replies.parent().unwrap()).unwrap();
    fs::write(&replies, json!({"picks": {"abcdef": pick}}).to_string()).unwrap();
    let st = replystate::read(&replies, fl, zone()).unwrap();
    let mut pick = st.pick("abcdef").unwrap().clone();
    // the handle means another file than the row's own
    if input["pickPath"] == true {
        pick.path = Some(path.to_string_lossy().into_owned());
    }
    let env = autoscan::Env {
        fl,
        zone: zone(),
        claude_home: dir.join("claude"),
    };
    let full = input["full"] == true;
    let max = input["max"].as_i64().unwrap();
    let look = if input["act"] == "read" {
        plan_read(&p, &env, &pick, full, max)
    } else {
        let from = match &input["from"] {
            v @ Value::String(s) if s.starts_with('L') => offset(v, ends).map(Value::from),
            Value::Null => None,
            v => Some(v.clone()),
        };
        let of = (&pick, input["alert"] == true);
        plan_earlier(&p, &env, of, from.as_ref(), full, max)
    }
    .expect("read here");
    let mut body = look.body("klmnopqrst", 0);
    if let Some(m) = body.as_mut().and_then(Value::as_object_mut) {
        m.remove("ref");
        m.remove("ts");
    }
    if let Look::Read { path, len, .. } = &look {
        replystate::use_state(&p, 12.0, now(), fl, zone(), |s| {
            s.set_pick_seen("abcdef", now(), path, *len)
        })
        .unwrap();
    }
    let st = replystate::read(&replies, fl, zone()).unwrap();
    let kept = st.pick("abcdef").and_then(|p| p.len);
    let say = match look {
        Look::Refused(say) => Some(say),
        _ => None,
    };
    json!({"say": say, "body": body, "len": kept})
}

#[test]
fn a_chat_is_read_as_powershell_reads_it() {
    let cases = common::load("down-read");
    // with no `..` in it, as a pick's path has none: a row's path is made full
    // on Windows, and the length is kept only where the two are the same
    let root = std::path::absolute(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/down_read_vectors"),
    )
    .unwrap();
    let mut report = Report::new("down-read.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            let dir = root.join(format!("{i:03}-{}", common::edition(fl)));
            run(&mut report, case, fl, &dir);
        }
    }
    report.finish();
}
