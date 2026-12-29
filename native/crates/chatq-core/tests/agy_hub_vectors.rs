//! native/vectors/agy-hub.json: [agy_hub] over the files of a home's `daemon` folder and the
//! processes that run. A case's times are Unix seconds; the files are written
//! here with that write time, and the process table is the closure's.
//! A case with a `kind` is a run or a cancel through the hub: [hubrun].

mod common;

use chatq_core::hubrun::{self, HubIo};
use chatq_core::runpre::agy_hub;
use chatq_core::time::Instant;
use common::{Report, load};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

/// A Unix second as the FILETIME `procs::start_of` reads a process start in.
fn filetime(secs: u64) -> u64 {
    (secs + 11_644_473_600) * 10_000_000
}

fn write_case(dir: &Path, files: &Value) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let Some(files) = files.as_array() else {
        return;
    };
    let daemon = dir.join("daemon");
    std::fs::create_dir_all(&daemon).unwrap();
    for f in files {
        let p = daemon.join(f["name"].as_str().unwrap());
        std::fs::write(&p, f["text"].as_str().unwrap()).unwrap();
        let at = UNIX_EPOCH + Duration::from_secs(f["mtime"].as_u64().unwrap());
        std::fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }
}

#[test]
fn every_hub_as_powershell_finds_it() {
    let mut r = Report::new("agy-hub.json");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/agy-hub");
    for (n, c) in load("agy-hub").into_iter().enumerate() {
        if c.input.get("kind").is_some() {
            let got = scripted(&c.input);
            for fl in c.flavours() {
                r.check(&c, fl, &got);
            }
            continue;
        }
        let dir = root.join(n.to_string());
        write_case(&dir, &c.input["files"]);
        let procs = c.input["procs"].as_object().expect("procs").clone();
        let start_of = |pid: u32| {
            procs
                .get(&pid.to_string())
                .map(|s| filetime(s.as_u64().expect("a start")))
        };
        let got = match agy_hub(&dir.to_string_lossy(), &start_of) {
            Some(h) => json!({"found": true, "port": h.port, "pid": h.pid}),
            None => json!({"found": false, "port": null, "pid": null}),
        };
        for fl in c.flavours() {
            r.check(&c, fl, &got);
        }
    }
    r.finish();
}

/// The hub, the clock and the note of a run or cancel case.
struct Scripted {
    port: Option<u32>,
    answers: VecDeque<Result<Value, String>>,
    calls: Vec<Value>,
    lines: Vec<Value>,
    note_dir: bool,
    noted: bool,
    secs: f64,
}

impl Scripted {
    fn of(i: &Value) -> Scripted {
        let mut answers = VecDeque::new();
        for a in i["answers"].as_array().into_iter().flatten() {
            if a.is_null() {
                continue;
            }
            let answer = match a.get("throw") {
                Some(why) => Err(why.as_str().expect("words").to_string()),
                None => Ok(a["value"].clone()),
            };
            for _ in 0..a.get("times").and_then(Value::as_u64).unwrap_or(1) {
                answers.push_back(answer.clone());
            }
        }
        Scripted {
            port: i["hubPort"].as_u64().map(|p| p as u32),
            answers,
            calls: Vec::new(),
            lines: Vec::new(),
            note_dir: i["noteDir"].as_bool().expect("noteDir"),
            noted: i["noteBefore"].as_bool().expect("noteBefore"),
            secs: 0.0,
        }
    }
}

impl HubIo for Scripted {
    fn hub(&mut self) -> Option<u32> {
        self.port
    }
    fn call(&mut self, method: &str, body: &Value, limit: Duration) -> Result<Value, String> {
        self.calls
            .push(json!({"method": method, "body": body, "sec": limit.as_secs()}));
        self.answers
            .pop_front()
            .unwrap_or_else(|| Err("the script ran out".into()))
    }
    fn emit(&mut self, line: &Value) {
        self.lines.push(line.clone());
    }
    fn pause(&mut self) {
        self.secs += hubrun::POLL.as_secs_f64();
    }
    fn now(&mut self) -> Instant {
        chrono::DateTime::UNIX_EPOCH + chrono::TimeDelta::seconds(self.secs as i64)
    }
    fn note(&mut self) -> Result<(), String> {
        if !self.note_dir {
            return Err("<the note>".into());
        }
        self.noted = true;
        Ok(())
    }
    fn take_note(&mut self) -> bool {
        std::mem::take(&mut self.noted)
    }
}

fn scripted(i: &Value) -> Value {
    let mut io = Scripted::of(i);
    let port = i["port"].as_u64().expect("port") as u32;
    let id = i["id"].as_str().expect("id");
    let note = hubrun::note_name(id);
    if i["kind"] == "cancel" {
        let took = hubrun::cancel(&mut io, port, id);
        return json!({"took": took, "calls": io.calls, "note": note, "noted": io.noted});
    }
    let prompt = i["prompt"].as_str().expect("prompt");
    let code = hubrun::run(&mut io, port, id, prompt, hubrun::START);
    json!({"code": code, "lines": io.lines, "calls": io.calls, "note": note,
        "noted": io.noted, "waited": io.secs})
}
