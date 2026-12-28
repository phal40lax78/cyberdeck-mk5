//! native/vectors/jobs-editor.json: an editor job's two halves,
//! [jobstore::take_slot] and [jobstore::register_job], as New-ChatqJobSlot
//! and New-ChatqJobRecord with Register-ChatqJob make them under each
//! PowerShell. What happens while the tab is open (the files copied in, the
//! text, the re-pick's rename) is done here as the case says. They need
//! Windows' paths, so elsewhere no case is run.

#![cfg(windows)]

mod common;

use chatq_core::jobstore::{self, Info, Kind, NewJob, NewRow, Slot};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

fn row_of(r: &Value) -> NewRow {
    NewRow {
        provider: text(r, "provider").into(),
        id: text(r, "id").into(),
        title: text(r, "title").into(),
        titled: text(r, "titled").into(),
        group: text(r, "group").into(),
        path: text(r, "path").into(),
        // the shell gives it to `set`, as the text the index holds
        when: None,
    }
}

/// Every file and folder under the queue folder, a folder with a "/" after.
fn walk(dir: &Path, prefix: &str, names: &mut Vec<String>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let name = format!("{prefix}{}", e.file_name().to_string_lossy());
        if e.file_type().unwrap().is_dir() {
            walk(&e.path(), &format!("{name}/"), names);
            names.push(name + "/");
        } else {
            names.push(name);
        }
    }
}

/// `^<stamp>  `: a jobs.log line without it.
fn unstamp(line: &str) -> &str {
    line.split_once("  ").map_or(line, |(_, rest)| rest)
}

fn run(case: &Case, root: &Path, fl: Flavour) -> Value {
    let input = &case.input;
    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root).unwrap();
    let p = Paths::new(root.to_str().unwrap());
    let queue = p.queue_dir();
    for f in input["files"].as_array().into_iter().flatten() {
        fs::create_dir_all(&queue).unwrap();
        fs::write(queue.join(text(f, "name")), text(f, "text")).unwrap();
    }
    if let Some(h) = input["heldTitles"].as_str() {
        fs::create_dir_all(p.held_titles().parent().unwrap()).unwrap();
        fs::write(p.held_titles(), h).unwrap();
    }
    let mins = input["utcOffsetMinutes"].as_i64().unwrap() as i32;
    let zone = Zone::Fixed(FixedOffset::east_opt(mins * 60).unwrap());
    let now: Instant = DateTime::parse_from_rfc3339(text(input, "now"))
        .unwrap()
        .with_timezone(&Utc);

    let mut r = &input["row"];
    let mut row = row_of(r);
    let title = text(input, "title");
    let name = if title.is_empty() { &row.title } else { title };
    let mut slot: Slot = jobstore::take_slot(&p, &row, name, fl, zone, now).unwrap();
    let taken = json!({
        "seq": slot.seq, "id": slot.id, "file": slot.file, "header": slot.header,
    });
    for f in input["copied"].as_array().into_iter().flatten() {
        fs::write(queue.join(&slot.id).join(text(f, "name")), text(f, "text")).unwrap();
    }
    let mark = if input["bom"] == true { "\u{feff}" } else { "" };
    fs::write(
        &slot.path,
        format!("{mark}{}{}", slot.header, text(input, "text")),
    )
    .unwrap();
    if input["repick"].is_object() {
        r = &input["repick"]["row"];
        row = row_of(r);
        let file = text(&input["repick"], "file");
        fs::rename(&slot.path, queue.join(file)).unwrap();
        slot.path = queue.join(file);
        slot.file = file.into();
    }
    let i = &input["info"];
    let info = Info {
        cwd: text(i, "cwd").into(),
        mode: i["mode"].as_str().map(str::to_string),
        model: i["model"].as_str().map(str::to_string),
        ..Info::default()
    };
    // what `chatqd job register` is sent in `set`
    let mut set: Vec<(String, Value)> = Vec::new();
    if text(input, "kind") == "new" {
        set.push(("kind".into(), json!("new")));
    }
    let typed = Some(text(input, "typed")).filter(|t| !t.is_empty());
    set.push(("chatWhen".into(), r["when"].clone()));
    set.push(("typed".into(), json!(typed)));
    if input["first"] == true {
        set.push(("first".into(), json!(stamp_utc(now))));
    }
    if input["notBefore"].is_string() {
        set.push(("notBefore".into(), input["notBefore"].clone()));
    }
    for pair in input["set"].as_array().into_iter().flatten() {
        set.push((pair[0].as_str().unwrap().into(), pair[1].clone()));
    }
    let job = NewJob {
        row: &row,
        info: &info,
        kind: Kind::Prompt,
        prompt: "",
        rule: text(input, "rule"),
        no_links: false,
        set,
        log_note: None,
        home: None,
        mode: None,
        model: None,
    };
    let id = slot.id.clone();
    let path = slot.path.clone();
    let made = jobstore::register_job(&p, &job, slot, &row.title, false, true, zone, now).unwrap();
    let on_disk: Value =
        serde_json::from_str(&fs::read_to_string(queue.join(format!("{id}.json"))).unwrap())
            .unwrap();
    assert_eq!(on_disk, made.job, "{}: the answer is the file", case.name);
    let prompt = fs::read_to_string(path).unwrap();
    let mut names = Vec::new();
    walk(&queue, "", &mut names);
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let log = fs::read_to_string(p.log_dir().join("jobs.log")).unwrap();
    let files: Vec<Value> = made
        .files
        .iter()
        .map(|f| json!({ "name": f.name, "length": f.length }))
        .collect();
    json!({
        "slot": taken,
        "job": on_disk,
        "prompt": prompt.strip_prefix('\u{feff}').unwrap_or(&prompt),
        "queue": names,
        "log": log.lines().map(unstamp).collect::<Vec<_>>(),
        "files": files,
        "missed": made.missed,
    })
}

#[test]
fn jobs_editor_vectors() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/jobs-editor");
    let mut report = Report::new("jobs-editor");
    for (n, case) in common::load("jobs-editor").iter().enumerate() {
        for fl in case.flavours() {
            let root = base.join(format!("{n}-{}", common::edition(fl)));
            report.check_ordered(case, fl, &run(case, &root, fl));
        }
    }
    report.finish();
}
