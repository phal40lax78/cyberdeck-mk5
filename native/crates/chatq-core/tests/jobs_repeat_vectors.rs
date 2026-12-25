//! native/vectors/jobs-repeat.json (tests/vectors/jobs-repeat.ps1): the next
//! copy [chatq_core::repeat::add] queues for a repeating job that has ended,
//! against Add-ChatqRepeat under both PowerShells: a data folder the case's
//! input makes, one call at its clock, and the queue it leaves.
#![cfg(windows)] // the cases' paths are Windows paths

mod common;

use chatq_core::autoscan::Env;
use chatq_core::jobs::{find_exact, get_jobs};
use chatq_core::live::transcript::slug_in;
use chatq_core::paths::Paths;
use chatq_core::repeat;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Report, load};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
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
    v[name].as_array().map_or(&[], Vec::as_slice)
}

/// The case's folder and the slug of its proj folder, for {D} and {G}.
struct Names {
    dir: String,
    slug: String,
}

impl Names {
    fn expand(&self, t: &str, json: bool) -> String {
        let dir = if json {
            self.dir.replace('\\', "\\\\")
        } else {
            self.dir.clone()
        };
        t.replace("{D}", &dir).replace("{G}", &self.slug)
    }

    fn back(&self, v: &Value) -> Value {
        match v {
            Value::String(t) => json!(t.replace(&self.dir, "{D}").replace(&self.slug, "{G}")),
            Value::Array(a) => a.iter().map(|x| self.back(x)).collect(),
            Value::Object(m) => m.iter().map(|(k, x)| (k.clone(), self.back(x))).collect(),
            x => x.clone(),
        }
    }
}

fn put(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn run(input: &Value, root: &Path, fl: Flavour) -> Value {
    let _ = fs::remove_dir_all(root);
    let p = Paths::new(root.to_str().unwrap());
    let data = PathBuf::from(p.data.replace('/', "\\"));
    let dir = data.to_str().unwrap().to_string();
    let slug = slug_in(&format!("{dir}\\proj"), fl);
    let names = Names { dir, slug };
    for d in ["proj", "claude\\projects"] {
        fs::create_dir_all(data.join(d)).unwrap();
    }
    for f in list(input, "files") {
        let path = data.join(names.expand(text(f, "path"), false).replace('/', "\\"));
        let lines: Vec<String> = list(f, "lines")
            .iter()
            .map(|l| names.expand(l.as_str().unwrap(), true))
            .collect();
        put(&path, &(lines.join("\n") + "\n"));
        let f_ = fs::File::options().write(true).open(&path).unwrap();
        f_.set_modified(SystemTime::from(instant(&f["mtime"])))
            .unwrap();
    }
    for f in list(input, "queue") {
        let body = names.expand(text(f, "text"), true);
        put(&p.queue_dir().join(text(f, "name")), &body);
    }
    if let Some(t) = input["index"].as_str() {
        put(&data.join("chat-index.csv"), &names.expand(t, false));
    }
    if let Some(t) = input["prompts"].as_str() {
        put(&p.prompts(), t);
    }

    let mins = i32::try_from(input["zone"]["utcOffsetMinutes"].as_i64().unwrap()).unwrap();
    let env = Env {
        fl,
        zone: Zone::Fixed(FixedOffset::east_opt(mins * 60).unwrap()),
        claude_home: data.join("claude"),
    };
    let jobs = get_jobs(&p.queue_dir(), fl, env.zone);
    let job = find_exact(&jobs, text(input, "id")).expect("the job");
    repeat::add(&p, job, text(input, "why"), &env, instant(&input["now"]));

    let mut found: Vec<PathBuf> = fs::read_dir(p.queue_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    found.sort();
    let (mut jobs, mut prompts) = (Map::new(), Map::new());
    for f in found {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let t = fs::read_to_string(&f).unwrap();
        if name.ends_with(".json") {
            jobs.insert(name, names.back(&serde_json::from_str(&t).unwrap()));
        } else {
            prompts.insert(name, json!(t));
        }
    }
    let log = fs::read_to_string(p.log_dir().join("jobs.log")).unwrap_or_default();
    // a line is its stamp, two spaces and the words
    let log: Vec<&str> = log
        .lines()
        .map(|l| l.split_once("  ").expect("a stamp").1)
        .collect();
    json!({"jobs": jobs, "prompts": prompts, "log": log})
}

#[test]
fn a_repeating_jobs_next_copy_is_powershells() {
    // the drive letter upper case, as the generator's folder has it
    let base = env!("CARGO_TARGET_TMPDIR");
    let base = PathBuf::from(format!("{}{}", base[..1].to_uppercase(), &base[1..])).join("repeat");
    let mut rep = Report::new("jobs-repeat");
    for (n, c) in load("jobs-repeat").iter().enumerate() {
        for fl in c.flavours() {
            let root = base.join(format!("{n}-{}", common::edition(fl)));
            let got = run(&c.input, &root, fl);
            rep.check(c, fl, &got);
        }
    }
    rep.finish();
}
