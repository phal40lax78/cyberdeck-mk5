//! native/vectors/reping.json (tests/vectors/reping.ps1): the reminders of the
//! jobs parked on needs-input ([chatq_core::reping::run]) against
//! Invoke-ChatqReping, under both flavours: over a data folder the case's
//! input makes (the queue, the transcripts), one call a pass at that pass's
//! clock, the zone UTC+9.

mod common;

use chatq_core::json::{get, to_ps_string};
use chatq_core::paths::Paths;
use chatq_core::reping::{Io, Ping, run};
use chatq_core::time::{Instant, Zone, stamp_utc};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Report, SEP, load, swap_seps};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;
use std::time::SystemTime;

fn instant(v: &Value) -> Instant {
    let s = v.as_str().expect("a stamp");
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn text<'a>(v: &'a Value, name: &str) -> &'a str {
    v[name].as_str().unwrap_or_else(|| panic!("no {name}"))
}

fn list<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

struct World {
    pings: Vec<Value>,
    log: Vec<String>,
}

impl Io for World {
    fn failed(&mut self, id: &str, why: &str) {
        panic!("{id} was not written: {why}");
    }
    fn ping(&mut self, p: Ping) {
        // the event and the priority are chatqd's own: watch/loop.rs, Reminders
        self.pings.push(
            json!({"event": "needs input", "text": p.text, "priority": 2,
            "job": to_ps_string(get(Some(&p.job), "id"))}),
        );
        self.log.push(p.line);
    }
}

#[test]
fn a_reminder_goes_when_powershell_sends_it() {
    let mut rep = Report::new("reping");
    for (i, c) in load("reping").iter().enumerate() {
        for fl in c.flavours() {
            let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("reping-{i}-{fl:?}"));
            let _ = fs::remove_dir_all(&root);
            let p = Paths::new(&root.to_string_lossy());
            fs::create_dir_all(p.queue_dir()).unwrap();
            let dir = root
                .to_string_lossy()
                .replace(['\\', '/'], SEP)
                .replace('\\', "\\\\");
            for j in list(&c.input, "jobs") {
                let mut body = text(j, "text").to_string();
                if !cfg!(windows) {
                    body = swap_seps(&body, r"\\", "/");
                }
                let body = body.replace("{D}", &dir);
                fs::write(p.queue_dir().join(text(j, "name")), body).unwrap();
            }
            for chat in list(&c.input, "chats") {
                let lines: Vec<&str> = list(chat, "lines")
                    .iter()
                    .map(|l| l.as_str().unwrap())
                    .collect();
                let file = root.join(text(chat, "name"));
                fs::write(&file, lines.join("\n") + "\n").unwrap();
                let f = fs::File::options().write(true).open(&file).unwrap();
                f.set_modified(SystemTime::from(instant(&chat["mtime"])))
                    .unwrap();
            }
            let mins = u32::try_from(c.input["mins"].as_u64().unwrap()).unwrap();
            let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
            let mut got = Vec::new();
            for at in list(&c.input, "passes") {
                let mut io = World {
                    pings: Vec::new(),
                    log: Vec::new(),
                };
                let next = run(&p, mins, instant(at), fl, zone, &mut io);
                let mut after = Map::new();
                for j in list(&c.input, "jobs") {
                    let name = text(j, "name");
                    let raw = fs::read(p.queue_dir().join(name)).unwrap();
                    let v: Value = serde_json::from_slice(&raw).unwrap();
                    let v = if v.is_array() { v[0].clone() } else { v };
                    after.insert(name.into(), v["repingAt"].clone());
                }
                got.push(
                    json!({"next": next.map(stamp_utc), "pings": io.pings, "log": io.log,
                    "repingAt": after}),
                );
            }
            rep.check(c, fl, &Value::Array(got));
            let _ = fs::remove_dir_all(&root);
        }
    }
    rep.finish();
}
