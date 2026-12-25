//! native/vectors/run-carry.json: what a queued Claude run carries of its
//! chat's session-only settings, and what it took,
//! as PowerShell answers it: the transcript reader of
//! src/chatrm.ps1 and the carry of src/queue.ps1, read by [runcarry].
//! A transcript is `lines` (or a case of tests/fixtures/session-vector.json,
//! `fixture`), each `@PAD@` filled with `pad` x's, a newline after each line
//! and `tail` after the last, written one byte a char; the kinds that read
//! files (rules, carry) take `files` under a folder of the case's own, with
//! the job's path, cwd and home as `paths` names in it, and the user's home
//! that folder's `home` (`.claude` under it). Every case is answered under
//! both flavours. A kind this runner does not know fails.

mod common;

use chatq_core::runcarry::{
    CarryCx, EffortSay, Rec, RunCarry, SESSION_SCAN_BUDGET, Took, carry, carry_words, confirm,
    effort_say, held_words, iso_time, read_json_text, record, rules, session_settings, took,
};
use chatq_core::time::Flavour;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A fresh folder for a case, in the workspace's test-data like every other
/// test's.
fn case_dir(tag: &str, n: usize) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data")
        .join(format!("core-run-carry-{tag}-{n}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// A case's relative path under a folder, in the platform's separators as
/// `Join-Path` writes them.
fn under(root: &Path, rel: &str) -> PathBuf {
    root.join(if cfg!(windows) {
        rel.replace('/', "\\")
    } else {
        rel.to_string()
    })
}

/// tests/fixtures/session-vector.json
fn fixture() -> &'static Value {
    static FX: OnceLock<Value> = OnceLock::new();
    FX.get_or_init(|| {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fixtures/session-vector.json");
        let text = fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    })
}

/// A string as the generator's Latin-1 holds it: one byte a char.
fn latin1(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| {
            u8::try_from(u32::from(c)).unwrap_or_else(|_| panic!("U+{:04X} is no byte", c as u32))
        })
        .collect()
}

/// `Get-NvCarryLines`: a transcript's lines, `@PAD@` filled.
fn lines(input: &Value) -> Vec<String> {
    let mut pad = 0usize;
    let ls: Vec<String> = if let Some(name) = input.get("fixture").and_then(Value::as_str) {
        let c = fixture()["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap_or_else(|| panic!("no fixture case '{name}'"));
        if let Some(p) = c.get("pad").and_then(Value::as_u64) {
            pad = usize::try_from(p).unwrap();
        }
        c["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_string())
            .collect()
    } else {
        input["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .map(|l| l.as_str().unwrap().to_string())
            .collect()
    };
    if let Some(p) = input.get("pad").and_then(Value::as_u64).filter(|&p| p > 0) {
        pad = usize::try_from(p).unwrap();
    }
    if pad == 0 {
        return ls;
    }
    let x = "x".repeat(pad);
    ls.iter().map(|l| l.replace("@PAD@", &x)).collect()
}

/// `Get-NvCarryText`: the transcript's text, a newline after each line, and
/// `tail` after the last.
fn text(input: &Value) -> String {
    let ls = lines(input);
    let mut t = if ls.is_empty() {
        String::new()
    } else {
        ls.join("\n") + "\n"
    };
    if let Some(tail) = input.get("tail").and_then(Value::as_str) {
        t += tail;
    }
    t
}

fn flag(input: &Value, key: &str) -> bool {
    input.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// `Write-NvCarryFiles`
fn write_files(input: &Value, root: &Path) {
    for f in input["files"].as_array().expect("files") {
        let p = under(root, f["rel"].as_str().unwrap());
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let body = match f.get("text").and_then(Value::as_str) {
            Some(t) => t.to_string(),
            None => text(f),
        };
        fs::write(&p, latin1(&body)).unwrap();
    }
}

/// `Get-NvCarryJob`: the job, its path names made paths in the folder.
fn job(input: &Value, root: &Path) -> Value {
    let mut j = input["job"].clone();
    if let Some(paths) = input.get("paths").and_then(Value::as_object) {
        for (k, v) in paths {
            j[k] = match v.as_str() {
                Some(rel) => json!(under(root, rel).to_string_lossy()),
                None => Value::Null,
            };
        }
    }
    j
}

fn opt_str(s: &Option<String>) -> Value {
    json!(s)
}

fn say_json(s: &EffortSay) -> Value {
    json!({ "ultracode": s.ultracode, "level": s.level, "effort": s.effort })
}

fn rec_json(r: Option<Rec>) -> Value {
    match r {
        None => Value::Null,
        Some(Rec::Notice { own, on }) => json!({ "k": "N", "own": own, "on": on }),
        Some(Rec::Boundary { ts }) => json!({ "k": "B", "ts": ts.map(|t| t as i64) }),
        Some(Rec::Human { ts }) => json!({ "k": "H", "ts": ts.map(|t| t as i64) }),
        Some(Rec::User) => json!({ "k": "F" }),
        Some(Rec::Turn { effort }) => json!({ "k": "A", "effort": effort }),
        Some(Rec::Say(s)) => {
            let mut m = say_json(&s);
            m["k"] = json!("S");
            m
        }
    }
}

fn took_json(t: &Took) -> Value {
    json!({ "ultracode": t.ultracode, "effort": t.effort })
}

/// The case's answer under `fl`.
fn answer(input: &Value, root: &Path, fl: Flavour) -> Value {
    let budget = input
        .get("budget")
        .and_then(Value::as_i64)
        .unwrap_or(SESSION_SCAN_BUDGET);
    match input["kind"].as_str().unwrap() {
        "say" => {
            let (t, v) = match input.get("say").and_then(Value::as_u64) {
                Some(i) => {
                    let s = &fixture()["says"][usize::try_from(i).unwrap()];
                    (
                        s["text"].as_str().unwrap().to_string(),
                        s["version"].as_str().unwrap().to_string(),
                    )
                }
                None => (
                    input["text"].as_str().unwrap().to_string(),
                    input["version"].as_str().unwrap_or("").to_string(),
                ),
            };
            say_json(&effort_say(&t, &v))
        }
        "time" => json!({ "ms": iso_time(input["text"].as_str().unwrap()).map(|m| m as i64) }),
        "jsontext" => {
            json!({ "text": read_json_text(&latin1(input["token"].as_str().unwrap())) })
        }
        "record" => json!({ "rec": rec_json(record(&latin1(input["line"].as_str().unwrap()))) }),
        "records" => {
            let recs: Vec<Value> = lines(input)
                .iter()
                .map(|l| rec_json(record(&latin1(l))))
                .collect();
            json!({ "recs": recs })
        }
        "settings" | "took" => {
            let f = root.join("chat.jsonl");
            if !flag(input, "noFile") {
                fs::write(&f, latin1(&text(input))).unwrap();
            }
            if input["kind"] == "settings" {
                let s = session_settings(&f, budget);
                return json!({ "ultracode": s.ultracode, "effort": s.effort });
            }
            let mut from = 0i64;
            if let Some(n) = input.get("fromLine").and_then(Value::as_u64) {
                let ls = lines(input);
                from = ls[..usize::try_from(n).unwrap()]
                    .iter()
                    .map(|l| i64::try_from(l.len()).unwrap() + 1)
                    .sum();
            }
            if let Some(n) = input.get("from").and_then(Value::as_i64) {
                from = n;
            }
            let path = if flag(input, "noPath") {
                PathBuf::new()
            } else {
                f
            };
            took_json(&took(&path, from, budget))
        }
        "rules" => {
            write_files(input, root);
            let r = rules(&job(input, root), &root.join("home"), fl);
            json!({ "workflow": r.workflow, "workflowIn": r.workflow_in, "effortEnv": r.effort_env })
        }
        "carry" => {
            write_files(input, root);
            let home = root.join("home");
            let cx = CarryCx {
                user_home: &home,
                fl,
                effort_env_set: input
                    .get("effortEnv")
                    .and_then(Value::as_str)
                    .is_some_and(|e| !e.is_empty()),
            };
            let c = carry(&job(input, root), &cx);
            json!({
                "ultracode": c.ultracode,
                "effort": opt_str(&c.effort),
                "held": opt_str(&c.ultracode_held),
                "heldBy": opt_str(&c.held_by),
                "ruleIn": opt_str(&c.rule_in),
            })
        }
        "held" => {
            let c = &input["carry"];
            let s = |k: &str| c[k].as_str().map(str::to_string);
            let carry = RunCarry {
                ultracode: false,
                effort: None,
                ultracode_held: s("held"),
                held_by: s("heldBy"),
                rule_in: s("ruleIn"),
            };
            json!({ "text": held_words(&carry) })
        }
        "words" => json!({ "text": carry_words(&input["job"]) }),
        "confirm" => {
            let mut j = input["job"].clone();
            let t = input.get("took").filter(|t| !t.is_null()).map(|t| Took {
                ultracode: t["ultracode"].as_bool(),
                effort: t["effort"].as_str().map(str::to_string),
            });
            let words = confirm(&mut j, t.as_ref());
            json!({ "text": words, "job": j })
        }
        other => panic!("no run-carry kind '{other}'"),
    }
}

#[test]
fn a_runs_carry_is_read_as_powershell_reads_it() {
    let mut rep = common::Report::new("run-carry");
    let mut kinds: Map<String, Value> = Map::new();
    for (n, c) in common::load("run-carry").iter().enumerate() {
        let k = c.input["kind"].as_str().unwrap().to_string();
        let seen = kinds.get(&k).and_then(Value::as_u64).unwrap_or(0);
        kinds.insert(k, json!(seen + 1));
        for fl in c.flavours() {
            let root = case_dir(&format!("{fl:?}"), n);
            let got = answer(&c.input, &root, fl);
            rep.check(c, fl, &got);
            let _ = fs::remove_dir_all(&root);
        }
    }
    for k in [
        "say", "time", "jsontext", "record", "records", "settings", "took", "rules", "carry",
        "held", "words", "confirm",
    ] {
        assert!(
            kinds.get(k).and_then(Value::as_u64).unwrap_or(0) > 5,
            "rows of kind {k}: {kinds:?}"
        );
    }
    rep.finish();
}
