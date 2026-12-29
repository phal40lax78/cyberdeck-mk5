//! native/vectors/ask-hook.json: [jsonraw] and [askhook] against the answers
//! of both PowerShells, frozen: the raw JSON of a value, the digest, the
//! questions, their comparing and the answers, the decision, the config, the
//! gates, and the request file the hook saves and then rewrites with its
//! state.
//!
//! The request's text and the answers (whose Other text drops the format
//! characters .NET's tables know) are checked for Windows PowerShell 5.1
//! only: both hooks run under it on Windows (native/SPEC.md 5.5.6 Q10). The gates' lock files are
//! held here as the generator holds them, which off Windows is an flock. The
//! paths a case holds are Windows ones, and no case here opens them, so a Mac
//! answers the same.

#![cfg(any(windows, target_os = "macos"))]

mod common;

use chatq_core::askhook::{self, answers, config, gates, questions, request};
use chatq_core::config::read_config;
use chatq_core::fsx;
use chatq_core::jsonraw;
use chatq_core::live::registry::{RegistryCache, read_registry};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report, load};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn fresh(dir: &Path) -> Paths {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let root = dir.to_str().unwrap();
    let p = if cfg!(windows) {
        Paths::new(&root.replace('/', "\\"))
    } else {
        Paths::new(root)
    };
    fs::create_dir_all(&p.data).unwrap();
    p
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_else(|| panic!("{k} in {v}"))
}

fn view(qs: &[questions::Question]) -> Value {
    qs.iter()
        .map(|q| {
            json!({
                "t": q.t, "h": q.h, "m": q.m,
                "o": q.o.iter().map(|(l, d)| json!({"l": l, "d": d})).collect::<Vec<_>>(),
            })
        })
        .collect()
}

fn run_answers(input: &Value) -> Value {
    let raw = s(input, "raw");
    let qs = questions::of_raw(raw);
    match answers::convert(&qs, input.get("a"), input.get("o")) {
        Ok(a) => json!({
            "ok": true, "why": null,
            "answers": a.iter().map(|(k, v)| json!({"k": k, "v": v})).collect::<Vec<_>>(),
            "line": askhook::decision(raw, &a),
        }),
        Err(why) => json!({"ok": false, "why": why, "answers": [], "line": null}),
    }
}

fn run_config(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let text = match input["configText"].as_str() {
        Some(t) => t.to_string(),
        None => input["config"].to_string(),
    };
    fs::write(p.config(), text).unwrap();
    let cfg = read_config(&p.config(), fl);
    let c = config::ask_config(&cfg, fl);
    json!({"on": c.on, "waitMinutes": c.wait_minutes, "maxOpen": c.max_open, "maxMode": config::max_mode(&cfg)})
}

fn run_gates(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let chome = format!("{}{}claude-home", p.data, common::SEP);
    let sess = Path::new(&chome).join("sessions");
    fs::create_dir_all(&sess).unwrap();
    for e in input["entries"].as_array().unwrap() {
        let pid = e["pid"].as_i64().unwrap();
        fs::write(sess.join(format!("{pid}.json")), e.to_string()).unwrap();
    }
    fs::write(
        p.config(),
        match input["configText"].as_str() {
            Some(t) => t.to_string(),
            None => input["config"].to_string(),
        },
    )
    .unwrap();
    fs::create_dir_all(p.ask_dir()).unwrap();
    for (i, r) in input["requests"].as_array().unwrap().iter().enumerate() {
        let name = match r["rid"].as_str().filter(|n| !n.is_empty()) {
            Some(n) => n.to_string(),
            None => format!("x{}", i + 1),
        };
        fs::write(p.ask_dir().join(format!("{name}.req.json")), r.to_string()).unwrap();
    }
    let alive: Vec<i64> = input["alive"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_i64)
        .collect();
    // the generator's FileStream with no sharing, held to the end of the case
    let held: Vec<fs::File> = input["locked"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rid| {
            fsx::try_lock(&p.ask_dir().join(format!("{}.lock", rid.as_str().unwrap()))).unwrap()
        })
        .collect();
    let cfg = read_config(&p.config(), fl);
    let entries = read_registry(&sess, &mut RegistryCache::default(), fl).expect("a registry");
    let requests: Vec<Value> = fs::read_dir(p.ask_dir())
        .unwrap()
        .filter_map(|f| f.ok())
        .filter(|f| f.file_name().to_string_lossy().ends_with(".req.json"))
        .filter_map(|f| serde_json::from_slice(&fs::read(f.path()).unwrap()).ok())
        .collect();
    let zone = zone_of(s(input, "zone"));
    let stdin = &input["stdin"];
    let raw = input["questionsRaw"].as_str().unwrap_or("");
    let ask_dir = p.ask_dir();
    let g = gates::check(
        &gates::Inputs {
            stdin,
            questions_raw: raw,
            cfg: &cfg,
            entries: &entries,
            requests: &requests,
            now: utc(s(input, "now")),
            fl,
            zone,
        },
        &|e| alive.contains(&i64::from(e.pid)),
        &|r| gates::alive_by_lock(r, &ask_dir).unwrap_or(false),
    );
    drop(held);
    let extra: serde_json::Map<String, Value> = g
        .extra
        .iter()
        .map(|(k, v)| ((*k).to_string(), json!(v)))
        .collect();
    json!({
        "ok": g.ok, "silent": g.silent, "why": g.why, "extra": extra,
        "entryPid": g.entry.as_ref().map(|e| e.pid),
    })
}

/// The generator's Get-NvAskCharset: every UTF-16 unit but the surrogates,
/// as ranges, for [jsonraw::ws] and [answers::other_text].
fn charset(which: &str) -> Value {
    let mut set: Vec<(u32, u32)> = Vec::new();
    for c in (0..=0xFFFFu32).filter_map(char::from_u32) {
        let hit = if which == "white" {
            jsonraw::ws(&c.to_string(), 0) != 0
        } else {
            let t = format!("x{c}y");
            answers::other_text(Some(&Value::String(t.clone()))) != t
        };
        if !hit {
            continue;
        }
        let n = u32::from(c);
        match set.last_mut() {
            Some(r) if r.1 + 1 == n => r.1 = n,
            _ => set.push((n, n)),
        }
    }
    json!({ which: set.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>() })
}

fn zone_of(name: &str) -> Zone {
    let hours = match name {
        "UTC" => 0,
        "Korea Standard Time" => 9,
        "SA Pacific Standard Time" => -5,
        other => panic!("a zone the generator uses, not {other}"),
    };
    Zone::Fixed(FixedOffset::east_opt(hours * 3600).expect("an offset"))
}

fn run_request(input: &Value) -> Value {
    let extra: Vec<(String, String)> = input["extra"]
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
                .collect()
        })
        .unwrap_or_default();
    let extra: Vec<(&str, String)> = extra.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let req = request::build(&request::Fields {
        rid: s(input, "rid"),
        state: s(input, "state"),
        why: input["why"].as_str(),
        session: s(input, "session"),
        cwd: s(input, "cwd"),
        mode: s(input, "mode"),
        questions_raw: s(input, "questionsRaw"),
        tool_use_id: input["toolUseId"].as_str(),
        device_key: false,
        qh: s(input, "qh"),
        at: s(input, "at"),
        until: s(input, "until"),
        hook_pid: u32::try_from(input["hookPid"].as_u64().unwrap()).unwrap(),
        cli_pid: i32::try_from(input["cliPid"].as_i64().unwrap()).unwrap(),
        cli_start: input["cliStart"].clone(),
        lock: input["lock"] == true,
        changed_at: s(input, "changedAt"),
        extra: &extra,
    });
    let mut text = request::text(&req);
    let mut texts = vec![text.clone()];
    for step in input["steps"].as_array().unwrap() {
        let on_disk: Value = serde_json::from_str(&text).expect("the file reads back");
        let now = s(step, "now");
        let more: Vec<(&str, Value)> = if step["answered"] == true {
            vec![("answeredAt", json!(now))]
        } else if let Some(bad) = step["bad"].as_str() {
            vec![("badAnswer", json!(bad))]
        } else {
            vec![]
        };
        let from = Some(s(step, "from")).filter(|f| !f.is_empty());
        if let Some(w) = request::set_state(&on_disk, s(step, "state"), &more, now, from) {
            text = request::text(&w);
        }
        texts.push(text.clone());
    }
    // off Windows the file's own line ends are LF, as PowerShell's are there
    if cfg!(not(windows)) {
        texts = texts.iter().map(|t| t.replace('\n', "\r\n")).collect();
    }
    json!({"texts": texts})
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let input = &case.input;
    let kind = input["kind"].as_str().unwrap();
    let got = match kind {
        "raw" => json!({"raw": jsonraw::get_raw(s(input, "json"), s(input, "path"))}),
        "digest" => {
            json!({"digest": askhook::digest(s(input, "rid"), s(input, "session"), s(input, "raw"))})
        }
        "jsonstring" => json!({"json": askhook::json_string(s(input, "text"))}),
        "questions" => json!({"questions": view(&questions::of_raw(s(input, "raw")))}),
        "same" => {
            json!({"same": questions::same(&questions::of_raw(s(input, "a")), &questions::of_raw(s(input, "b")))})
        }
        "answers" => {
            // pwsh 7's Unicode tables hold format characters 5.1's lack
            if fl != Flavour::Desktop {
                return;
            }
            run_answers(input)
        }
        "charset" => {
            // as `answers`: the control set is 5.1's
            if s(input, "set") == "control" && fl != Flavour::Desktop {
                return;
            }
            charset(s(input, "set"))
        }
        "rank" => json!({"rank": config::mode_rank(s(input, "mode"))}),
        "config" => run_config(&fresh(dir), fl, input),
        "gates" => run_gates(&fresh(dir), fl, input),
        "request" => {
            if fl != Flavour::Desktop {
                return;
            }
            run_request(input)
        }
        k => return report.fail(case, fl, format!("no kind '{k}'")),
    };
    report.check(case, fl, &got);
}

#[test]
fn every_ask_hook_answer_as_powershell_gives_it() {
    let cases = load("ask-hook");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/ask_hook_vectors");
    let mut report = Report::new("ask-hook.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            run(
                &mut report,
                case,
                fl,
                &root.join(format!("{i:03}-{}", common::edition(fl))),
            );
        }
    }
    report.finish();
}
