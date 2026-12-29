//! chatqlog: what a run did, as the function of that name printed it.

use crate::out::{self, Colour};
use crate::req::Request;
use crate::target::find_job;
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::time::{Flavour, Zone, parse_stamp_in};
use chatq_core::{joblog, jobs};
use serde_json::Value;
use std::io::{BufRead, BufReader};

/// The job that started last.
fn last_started(all: &[Value], fl: Flavour) -> Option<&Value> {
    all.iter()
        .filter(|j| truthy(get(Some(j), "startedAt")))
        .max_by_key(|j| {
            get(Some(j), "startedAt")
                .and_then(Value::as_str)
                .and_then(|s| parse_stamp_in(s, fl, Zone::Local))
        })
}

pub fn run(r: &Request) -> i32 {
    let fl = r.flavour();
    let paths = r.paths();
    let all = jobs::get_jobs(&paths.queue_dir(), fl, Zone::Local);
    let reference = r.text("Ref");
    let job = if reference.is_empty() {
        last_started(&all, fl)
    } else {
        find_job(&all, reference)
    };
    let Some(job) = job else {
        out::say("  no such job", Colour::Yellow);
        return 1;
    };
    let word = |v: &Value, k: &str| to_ps_string(get(Some(v), k));
    out::line("");
    out::say(
        &format!(
            "  #{} '{}' \u{b7} {}",
            word(job, "seq"),
            word(job, "title"),
            word(job, "state")
        ),
        Colour::Cyan,
    );
    let history = match get(Some(job), "history") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v @ Value::Object(_)) => vec![v],
        _ => Vec::new(),
    };
    for h in history {
        let Some(at) = get(Some(h), "at")
            .and_then(Value::as_str)
            .and_then(|s| parse_stamp_in(s, fl, Zone::Local))
        else {
            continue;
        };
        out::say(
            &format!(
                "    {}  {:<11} {}",
                Zone::Local.wall(at).format("%m-%d %H:%M"),
                word(h, "state"),
                word(h, "why")
            ),
            Colour::DarkGray,
        );
    }
    let id = word(job, "id");
    let log = paths.log_dir().join(format!("{id}.jsonl"));
    if !log.is_file() {
        out::line("  no run yet");
        out::line("");
        return 0;
    }
    if r.flag("Raw") {
        return raw(&log);
    }
    out::line("");
    for e in joblog::entries(&paths, &id, 0, fl) {
        let t = &e.text;
        match e.kind {
            joblog::Kind::Init => out::say(&format!("  {t}"), Colour::DarkGray),
            joblog::Kind::Denied => out::say(&format!("  ! denied {t}"), Colour::Yellow),
            joblog::Kind::Text => {
                out::line("");
                out::line(t);
            }
            joblog::Kind::Tool => out::say(&format!("  > {t}"), Colour::DarkGray),
            joblog::Kind::Result => {
                out::line("");
                out::say(&format!("  = {t}"), Colour::DarkGray);
            }
            joblog::Kind::Error => out::say(&format!("  ! {t}"), Colour::Yellow),
        }
    }
    out::line("");
    0
}

/// The log's lines as they are, read a line at a time: a running job's grows.
fn raw(log: &std::path::Path) -> i32 {
    let Ok(f) = std::fs::File::open(log) else {
        out::error("  the log did not open");
        return 1;
    };
    let mut reader = BufReader::new(f);
    let mut line = Vec::new();
    let mut first = true;
    while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        let mut s = line.as_slice();
        s = s.strip_suffix(b"\n").unwrap_or(s);
        s = s.strip_suffix(b"\r").unwrap_or(s);
        if first {
            s = s.strip_prefix(b"\xef\xbb\xbf").unwrap_or(s);
            first = false;
        }
        out::line(&String::from_utf8_lossy(s));
        line.clear();
    }
    0
}
