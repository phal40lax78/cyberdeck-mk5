//! native/vectors/phone-job.json: the job [phonejob::plan_prompt] plans and
//! writes for a chat already picked, or that it plans none, as
//! New-ChatqPhoneJob does under each PowerShell.

mod common;

use chatq_core::board::read_prompt;
use chatq_core::jobstore::{Info, Kind, NewRow};
use chatq_core::paths::Paths;
use chatq_core::phonejob::{Ask, plan_prompt};
use chatq_core::time::{Flavour, Zone};
use chrono::Utc;
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

fn opt(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(str::to_string)
}

/// The case's text: a string, or `{unit, n}`, unit `astral` for U+1F600.
fn said(v: &Value) -> String {
    match v.as_str() {
        Some(s) => s.to_string(),
        None => {
            let unit = match text(v, "unit") {
                "astral" => "\u{1F600}",
                u => u,
            };
            unit.repeat(v["n"].as_u64().unwrap() as usize)
        }
    }
}

fn run(case: &Case, root: &Path, fl: Flavour) -> Value {
    let input = &case.input;
    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root).unwrap();
    let p = Paths::new(root.to_str().unwrap());
    let q = p.queue_dir();
    fs::create_dir_all(&q).unwrap();
    for j in input["queued"].as_array().into_iter().flatten() {
        let id = text(j, "id");
        let mut job = j.clone();
        job["promptFile"] = json!(format!("{id}.md"));
        job["history"] = json!([]);
        fs::write(q.join(format!("{id}.md")), text(j, "prompt")).unwrap();
        fs::write(q.join(format!("{id}.json")), job.to_string()).unwrap();
    }

    let r = &input["row"];
    let row = NewRow {
        provider: text(r, "provider").into(),
        id: text(r, "id").into(),
        title: text(r, "title").into(),
        titled: String::new(),
        group: "app".into(),
        path: String::new(),
        when: None,
    };
    let i = &input["info"];
    let info = match opt(i, "error") {
        Some(e) => Err(e),
        None => Ok(Info {
            cwd: text(i, "cwd").into(),
            mode: opt(i, "mode"),
            model: None,
            sandbox: opt(i, "sandbox"),
            network: false,
            effort: None,
            sandbox_unknown: None,
        }),
    };
    let words = said(&input["text"]);
    let ask = Ask {
        noun: "message",
        row: &row,
        kind: Kind::Prompt,
        text: &words,
        cap: text(input, "cap"),
        mode: text(input, "mode"),
        own_if_lower: input["ownIfLower"] == true,
        home: input.get("home").map(|h| h.as_str().map(str::to_string)),
    };
    let var = |name: &str| opt(&input["env"], name);
    let zone = Zone::Local;
    let Ok(plan) = plan_prompt(&p, &ask, || Some(info), &var, fl) else {
        return json!({ "refused": true });
    };
    let made = match plan.make(&p, fl, zone, Utc::now()) {
        Ok(made) => made,
        Err(e) => return json!({ "makeFailed": e }),
    };
    let file = fs::read_to_string(q.join(format!("{}.json", made.id))).unwrap();
    let job: Value = serde_json::from_str(&file).unwrap();
    let mut out = json!({
        "mode": job["mode"],
        "home": job["home"],
        "rule": job["rule"],
        "kind": job["kind"],
        "title": job["title"],
        "sandbox": job["sandbox"],
        "note": plan.note,
    });
    let prompt = read_prompt(&q.to_string_lossy(), &job)
        .unwrap()
        .unwrap_or_default();
    let units = prompt.encode_utf16().count();
    if units > 200 {
        out["promptUnits"] = json!(units);
    } else {
        out["prompt"] = json!(prompt);
    }
    out
}

#[test]
fn a_phone_prompt_makes_the_job_powershell_makes() {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/phone_job_vectors");
    let mut report = Report::new("phone-job.json");
    for (n, case) in common::load("phone-job").iter().enumerate() {
        for fl in case.flavours() {
            let root = base.join(format!("c{n}-{}", common::edition(fl)));
            report.check(case, fl, &run(case, &root, fl));
        }
    }
    report.finish();
}
