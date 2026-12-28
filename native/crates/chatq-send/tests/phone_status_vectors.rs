//! native/vectors/phone-status.json (tests/vectors/phone-status.ps1): the
//! phone's Status as [Get-ChatqPhoneStatusReport](src/phone.ps1) words it,
//! made in the order chatqd's `status` has: the jobs read, those answered in
//! their chat closed ([close_answered]) and read again, the usage
//! ([Footer::status_usage]), the holds, [board::phone_status]. It lives here
//! for [Footer].

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::answered::close_answered;
use chatq_core::blockscan;
use chatq_core::board;
use chatq_core::culture::Culture;
use chatq_core::fsx::read_json;
use chatq_core::jobs::{get_jobs, state_in};
use chatq_core::json as cj;
use chatq_core::paths::{Paths, join};
use chatq_core::time::{Flavour, Zone, parse_stamp_in};
use chatq_core::{reserve, spare};
use chatq_send::footer::Footer;
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// An input's list, empty when the case has none.
fn list<'a>(input: &'a Value, field: &str) -> &'a [Value] {
    input
        .get(field)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The case's own data/, empty.
fn data_of(name: &str) -> Paths {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/phone_status_vectors")
        .join(safe);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data")).expect("a scratch data/");
    Paths::new(root.to_str().expect("a UTF-8 path"))
}

/// A job file from its recipe, as Get-NvBoardJobFile makes it (the board
/// vector's).
fn job_file(recipe: &Value) -> Value {
    let n = recipe["n"].as_i64().expect("a job number");
    let mut job = json!({
        "id": format!("j{n}"), "seq": n, "title": format!("chat {n}"), "provider": "claude",
        "cwd": "code\\app", "rule": "typed", "kind": "prompt", "promptFile": format!("p{n}.md"),
        "mode": "default", "state": "queued", "createdAt": format!("2026-10-14T08:{n:02}:00.0000000Z")
    });
    let fields = job.as_object_mut().expect("an object");
    for (k, v) in recipe.as_object().expect("a recipe") {
        if k == "n" {
            continue;
        }
        if v.is_null() {
            fields.shift_remove(k);
        } else {
            fields.insert(k.clone(), v.clone());
        }
    }
    job
}

fn answer(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let minutes = input["utcOffsetMinutes"].as_i64().expect("an offset");
    let zone = Zone::Fixed(FixedOffset::east_opt(minutes as i32 * 60).expect("an offset"));
    let p = data_of(&case.name);
    fs::create_dir_all(&p.queue).expect("data/queue");
    for recipe in list(input, "jobs") {
        let mut job = job_file(recipe);
        if let Some(path) = job["path"].as_str() {
            job["path"] = path.replace("%ROOT%", &p.data).into();
        }
        let n = recipe["n"].as_i64().expect("a job number");
        fs::write(join(&p.queue, &format!("j{n}.json")), job.to_string()).expect("a job file");
    }
    if let Some(state) = input.get("state") {
        fs::write(p.state(), state.to_string()).expect("state.json");
    }
    if let Some(config) = input.get("config") {
        fs::write(p.config(), config.to_string()).expect("config.json");
    }
    if let Some(overlay) = input.get("overlay") {
        let data = Value::from(p.data.as_str()).to_string();
        let text = overlay
            .to_string()
            .replace("%ROOT%", data.trim_matches('"'));
        fs::write(p.overlay(), text).expect("overlay.json");
    }
    for f in list(input, "files") {
        let file = Path::new(&p.data).join(f["path"].as_str().expect("a file's path"));
        let text: String = list(f, "lines")
            .iter()
            .map(|l| format!("{}\n", l.as_str().expect("a line")))
            .collect();
        fs::write(&file, text).expect("a file");
        let at = f["mtime"].as_str().expect("a file's mtime");
        let at = DateTime::parse_from_rfc3339(at).expect("a stamp");
        fs::File::options()
            .write(true)
            .open(&file)
            .and_then(|h| h.set_modified(at.into()))
            .expect("its time");
    }
    let arg = case.expect(fl)["culture"]
        .as_str()
        .expect("the answer's --culture argument");
    let culture = Culture::from_arg(arg).expect("a culture chatqd reads");
    let now = input["now"].as_str().expect("a case's now");
    let now = parse_stamp_in(now, fl, zone).expect("a stamp");

    let queue = Path::new(&p.queue);
    let mut jobs = get_jobs(queue, fl, zone);
    if close_answered(&p, &jobs, fl, zone, now) {
        jobs = get_jobs(queue, fl, zone);
    }
    let user_home = Path::new(&p.data).join("home");
    let state = read_json(&p.state(), fl);
    let blocks = if cj::truthy(cj::get(state.as_ref(), "listening")) {
        let env = blockscan::Env {
            fl,
            zone,
            user_home: &user_home,
        };
        blockscan::lanes(&jobs, now, &env).expect("lanes that scan")
    } else {
        board::blocks(state.as_ref(), now, fl, zone)
    };
    let claude = user_home.join(".claude");
    let claude = claude.to_str().expect("a UTF-8 path");
    let footer = Footer {
        paths: &p,
        user_home: &user_home,
        claude_config_dir: Some(claude),
        codex_home: None,
        now,
        zone,
        fl,
        culture: &culture,
    };
    let usage = footer.status_usage(&blocks);
    let queued: Vec<Value> = jobs
        .iter()
        .filter(|j| state_in(j, &["queued"]))
        .cloned()
        .collect();
    let report = board::phone_status(
        &jobs,
        &blocks,
        &reserve::holds(&p, &queued, now, fl),
        &spare::holds(&p, &queued, now, fl),
        board::slots(state.as_ref()),
        usage.as_deref(),
        now,
        fl,
        zone,
        &culture,
    );
    let after: Vec<Value> = list(input, "jobs")
        .iter()
        .map(|recipe| {
            let n = recipe["n"].as_i64().expect("a job number");
            let j = read_json(&queue.join(format!("j{n}.json")), fl).expect("its file");
            json!({"id": j["id"], "state": j["state"], "reason": j["result"]["reason"]})
        })
        .collect();
    let log = fs::read_to_string(p.log_dir().join("jobs.log")).unwrap_or_default();
    let log: Vec<&str> = log
        .lines()
        .map(|l| l.split_once("  ").map_or(l, |x| x.1))
        .collect();
    json!({"culture": arg, "report": report, "jobs": after, "log": log})
}

#[test]
fn status_as_get_chatqphonestatusreport_words_it() {
    let mut r = common::Report::new("phone-status");
    for case in common::load("phone-status") {
        for fl in case.flavours() {
            r.check(&case, fl, &answer(&case, fl));
        }
    }
    r.finish();
}
