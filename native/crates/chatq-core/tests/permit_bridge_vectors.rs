//! native/vectors/permit-bridge.json: [permitbridge] against the frozen
//! answers of both PowerShells: the MCP requests and their lines, the permit
//! call, its rule and digest, the pending request, plus PowerShell's `-like`
//! on the tools list.
//!
//! The generator's world is rebuilt here: a data folder under a home folder
//! (the placeholders in a case name its paths), the working directory the
//! case says, the request ids rid0000001, rid0000002, ..., the version the
//! case carries as `serverInfo.version`, and the files `<rid>.sent.json` and
//! `<rid>.ans.json` held by a [Host] that keeps what each pass was given.
//! The answer check is the generator's stub: the case says what each request
//! hears. The PowerShell paths are Windows ones: a Mac answers the `like` and
//! `frame` cases alone, its path rule having vectors of its own
//! (permit_mac_vectors.rs) and its server a process test (chatqd's
//! tests/permit_hook.rs).

#![cfg(any(windows, target_os = "macos"))]

mod common;

use chatq_core::permit::Where;
use chatq_core::permitbridge::{
    self, Effect, Env, Heard, Host, Pending, State, request, rule, update_pending, wildcard,
};
use chatq_core::permitrun;
use chatq_core::time::{Flavour, Instant};
use chrono::{DateTime, Utc};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_else(|| panic!("{k} in {v}"))
}

/// The folders of one case and the placeholders that name them.
struct World {
    paths: Vec<(&'static str, String)>,
    data: String,
    here: Where,
}

fn world(n: usize, input: &Value) -> World {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/permit-bridge")
        .join(format!("c{n}"));
    let _ = fs::remove_dir_all(&base);
    let leaf = format!("d{n}");
    let home = base.join("home");
    fs::create_dir_all(home.join(&leaf)).unwrap();
    let plain = |p: PathBuf| {
        let c = fs::canonicalize(p).unwrap().to_string_lossy().into_owned();
        c.strip_prefix(r"\\?\").unwrap_or(&c).to_string()
    };
    let home = plain(home);
    let data = format!("{home}\\{leaf}");
    let machine = "BOX";
    let drive = data[..1].to_string();
    let rest = &data[2..];
    let paths = vec![
        ("{data}", data.clone()),
        ("{data/}", data.replace('\\', "/")),
        (
            "{gb}",
            format!("/{}{}", drive.to_lowercase(), rest.replace('\\', "/")),
        ),
        ("{unc}", format!(r"\\localhost\{drive}${rest}")),
        ("{uncm}", format!(r"\\{machine}\{drive}${rest}")),
        ("{home}", home.clone()),
        ("{home/}", home.replace('\\', "/")),
        ("{leaf}", leaf),
        ("{machine}", machine.to_string()),
    ];
    let mut w = World {
        paths,
        data,
        here: Where {
            home: home.clone(),
            cwd: home,
            machine: machine.into(),
        },
    };
    if let Some(c) = input.get("cwd").and_then(Value::as_str) {
        w.here.cwd = expand(&w, c, false);
    }
    w
}

/// `Expand-NvPmText`: in a JSON line the backslashes are written doubled.
fn expand(w: &World, text: &str, json: bool) -> String {
    let mut t = text.to_string();
    for (k, v) in &w.paths {
        let v = if json {
            v.replace('\\', "\\\\")
        } else {
            v.clone()
        };
        t = t.replace(k, &v);
    }
    t
}

/// `Expand-NvPmValue`: the strings inside a value, never an object's keys.
fn expand_value(w: &World, v: &Value) -> Value {
    match v {
        Value::String(t) => Value::String(expand(w, t, false)),
        Value::Array(a) => Value::Array(a.iter().map(|x| expand_value(w, x)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), expand_value(w, x)))
                .collect::<Map<_, _>>(),
        ),
        _ => v.clone(),
    }
}

/// The files the generator leaves under the job's folder, as every step
/// has changed them, and what the answer check says of each request.
#[derive(Default)]
struct Files {
    sent: HashMap<String, String>,
    ans: HashMap<String, (String, i64)>,
    answers: HashMap<String, Value>,
}

impl Host for Files {
    fn sent(&mut self, rid: &str) -> Option<Value> {
        serde_json::from_str(self.sent.get(rid)?).ok()
    }

    fn ans_stamp(&mut self, rid: &str) -> Option<i64> {
        self.ans.get(rid).map(|a| a.1)
    }

    fn answer(&mut self, rid: &str, _p: &Pending) -> Result<Option<Heard>, String> {
        let Some((text, _)) = self.ans.get(rid) else {
            return Ok(None);
        };
        // the file reads as nothing: no check is made
        let read: Option<Value> = serde_json::from_str(text).ok();
        if !chatq_core::json::truthy(read.as_ref()) {
            return Ok(None);
        }
        let Some(a) = self.answers.get(rid) else {
            return Ok(Some(Heard::Wait(Some("no answer given".into()))));
        };
        if a["throw"].as_bool() == Some(true) {
            return Err("the check threw".into());
        }
        let text = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
        Ok(Some(match a["verdict"].as_str().unwrap_or("") {
            "allow" => Heard::Allow,
            "refuse" => Heard::Refuse(text("note")),
            "refuse-unverified" => Heard::RefuseUnverified,
            _ => Heard::Wait(text("why")),
        }))
    }
}

fn run_session(n: usize, fl: Flavour, input: &Value) -> Value {
    let w = world(n, input);
    let cfg = match input.get("config") {
        Some(c) if !c.is_null() => c.clone(),
        _ => json!({}),
    };
    let mut st = State::new(
        "job1",
        "run1",
        input["wait"].as_i64().unwrap_or(0),
        &permitrun::config(&cfg, fl),
    );
    let version = s(input, "version");
    let counter = Cell::new(0u32);
    let rid = || {
        counter.set(counter.get() + 1);
        format!("rid{:07}", counter.get())
    };
    let mut files = Files::default();
    let mut steps = Vec::new();
    for step in input["steps"].as_array().unwrap() {
        let now = utc(s(step, "now"));
        let mut reply = Value::Null;
        let mut sent = Vec::new();
        let mut wrote = Vec::new();
        let mut updates = Vec::new();
        let effects = if s(step, "kind") == "line" {
            let line = expand(&w, s(step, "line"), true);
            let h = request(
                &line,
                &mut st,
                &Env {
                    version,
                    fl,
                    now,
                    data: &w.data,
                    here: &w.here,
                    rid: &rid,
                },
            );
            if let Some(r) = h.reply {
                reply = Value::String(r);
            }
            h.effects
        } else {
            if let Some(m) = step["sent"].as_object() {
                for (k, v) in m {
                    match v.as_str() {
                        Some(t) => files.sent.insert(k.clone(), t.to_string()),
                        None => files.sent.remove(k),
                    };
                }
            }
            if let Some(m) = step["ans"].as_object() {
                for (k, v) in m {
                    files.ans.insert(
                        k.clone(),
                        (s(v, "text").to_string(), v["stamp"].as_i64().unwrap()),
                    );
                }
            }
            files.answers = step["answers"]
                .as_object()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default();
            update_pending(&mut st, now, fl, &mut files)
        };
        for e in effects {
            match e {
                Effect::Send(t) => sent.push(Value::String(t)),
                Effect::Write { rid, text } => wrote.push(json!({"rid": rid, "text": text})),
                Effect::Update { rid, fields } => {
                    let f: Map<String, Value> = fields.into_iter().collect();
                    updates.push(json!({"rid": rid, "fields": f}));
                }
                Effect::Log(_) => {}
            }
        }
        steps.push(json!({
            "reply": reply,
            "sent": sent,
            "wrote": wrote,
            "updates": updates,
            "pending": st.pending.iter().map(|p| p.rid.clone()).collect::<Vec<_>>(),
            "asked": st.asked,
            "missed": st.missed,
        }));
    }
    json!({ "steps": steps })
}

fn run_rule(n: usize, fl: Flavour, input: &Value) -> Value {
    let w = world(n, input);
    let mut st = State::new("rules", "rulesrun", 30, &permitrun::config(&json!({}), fl));
    if let Some(t) = input.get("tools").and_then(Value::as_array) {
        st.tools = t
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
    }
    if let Some(a) = input.get("asked").and_then(Value::as_i64) {
        st.asked = a;
    }
    if let Some(m) = input.get("missed").and_then(Value::as_bool) {
        st.missed = m;
    }
    if let Some(m) = input.get("maxPerRun").and_then(Value::as_i64) {
        st.max_per_run = m;
    }
    for i in 0..input["waiting"].as_i64().unwrap_or(0) {
        st.pending.push(Pending {
            rid: format!("w{i}"),
            ..Pending::default()
        });
    }
    let ti = expand_value(&w, &input["input"]);
    match rule::rule(s(input, "tool"), Some(&ti), &st, &w.data, &w.here) {
        Ok(r) => json!({"rule": r, "error": false}),
        Err(_) => json!({"rule": null, "error": true}),
    }
}

fn run_like(input: &Value) -> Value {
    match wildcard::like(s(input, "text"), s(input, "pattern")) {
        Ok(b) => json!({"like": b, "error": false}),
        Err(_) => json!({"like": false, "error": true}),
    }
}

/// The first line of a text, its byte-order
/// marks off; None at the end of the text.
fn run_frame(input: &Value) -> Value {
    let text = s(input, "text");
    if text.is_empty() {
        return json!({"eof": true, "line": null, "blank": true});
    }
    let first = text.split('\n').next().unwrap_or("");
    let first = first.strip_suffix('\r').unwrap_or(first);
    let line = permitbridge::trim_bom(first);
    json!({"eof": false, "line": line, "blank": permitbridge::is_blank(line)})
}

#[test]
fn permit_bridge_vectors() {
    let mut report = Report::new("permit-bridge");
    for (n, case) in load("permit-bridge").iter().enumerate() {
        check(&mut report, n, case);
    }
    report.finish();
}

fn check(report: &mut Report, n: usize, case: &Case) {
    if !cfg!(windows) && !matches!(s(&case.input, "kind"), "like" | "frame") {
        return;
    }
    for fl in case.flavours() {
        let got = match s(&case.input, "kind") {
            "session" => run_session(n, fl, &case.input),
            "rule" => run_rule(n, fl, &case.input),
            "like" => run_like(&case.input),
            "frame" => run_frame(&case.input),
            k => panic!("permit-bridge: no kind '{k}'"),
        };
        report.check(case, fl, &got);
    }
}
