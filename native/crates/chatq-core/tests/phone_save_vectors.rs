//! What the setup window's Save does to config.json, against the PowerShell
//! that wrote the answers: native/vectors/phone-save.json.
//! The plan, the edit under config.json's
//! lock and what is left to do after it, put together as the save op
//! answers. An input marked `declines` is one this side hands back, or
//! refuses in words of its own; either way nothing is written.
#![cfg(windows)]

mod common;

use chatq_core::config::read_config;
use chatq_core::configfile;
use chatq_core::paths::Paths;
use chatq_core::phonechange::{self, Stop as PlanStop};
use chatq_core::phonesave::{self, Cursor, Edited, Stop};
use chatq_core::replyconfig;
use chatq_core::secret;
use chatq_core::time::{Flavour, Instant, Zone};
use common::Report;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn now() -> Instant {
    Instant::from_timestamp(1_800_000_000, 0).expect("a time")
}

/// The input's `{seal}`s as config.json keeps a secret.
fn expand(v: &Value) -> Value {
    match v {
        Value::Object(m) if m.len() == 1 && m.contains_key("seal") => {
            configfile::protect(m["seal"].as_str().expect("a seal is a text")).expect("sealed")
        }
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), expand(x)))
                .collect::<Map<_, _>>(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(expand).collect()),
        x => x.clone(),
    }
}

/// A file's value with its secrets opened.
fn hide(v: &Value) -> Value {
    match v {
        Value::Object(m)
            if m.len() == 2 && m.contains_key("value") && m.contains_key("protected") =>
        {
            let t = secret::unprotect(Some(v))
                .map(|t| t.to_string())
                .unwrap_or_default();
            json!({"seal": t})
        }
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), hide(x)))
                .collect::<Map<_, _>>(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(hide).collect()),
        x => x.clone(),
    }
}

fn data_of(name: &str, fl: Flavour) -> Paths {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/phone_save_vectors")
        .join(format!("{safe}_{}", common::edition(fl)));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data")).expect("a scratch data/");
    Paths::new(root.to_str().expect("a UTF-8 path"))
}

/// The op's answer, or None where this side declines.
fn save(p: &Paths, i: &Value, fl: Flavour) -> Option<Value> {
    let paired = replyconfig::read_in(&read_config(&p.config(), fl), now(), fl, Zone::Local).paired;
    let pressed = i["pair"].as_bool().expect("pair");
    let mut next = json!({"pair": false, "ask": null, "askHeld": false});
    let (mut code, mut error, mut warn) = (Value::Null, Value::Null, Value::Null);
    let (mut nothing, mut messages, mut calls) = (false, Vec::new(), Vec::new());
    let line = |m: &phonesave::Msg| json!({"text": m.text, "code": m.code});
    match phonechange::plan(&i["form"], &i["was"], pressed, paired, fl) {
        Err(PlanStop::Theirs(_)) => return None,
        Err(PlanStop::Refused { code: c, error: e }) => {
            (code, error) = (json!(c), json!(e));
        }
        Ok(plan) if plan.nothing() => nothing = true,
        Ok(plan) => {
            let mut done: Option<Result<Edited, Stop>> = None;
            if !plan.changes.is_empty() {
                configfile::change(p, fl, |cfg| {
                    let r = phonesave::edit(cfg, &plan.changes, now(), fl, Zone::Local);
                    let write = r.as_ref().is_ok_and(|e| e.changed);
                    done = Some(r);
                    Ok(write)
                })
                .expect("config.json");
            }
            match done {
                Some(Err(Stop::Theirs(_))) => return None,
                Some(Err(Stop::Refused { error: e, msg, .. })) => {
                    (code, error) = (json!("refused"), json!(e));
                    messages.extend(msg.as_ref().map(line));
                }
                done => {
                    if let Some(Ok(e)) = done {
                        warn = e.warn.as_ref().map_or(Value::Null, line);
                        if e.due.held_summary {
                            calls.push("held");
                        }
                        if e.due.permit_chats.is_some() {
                            calls.push("permit-chats");
                        }
                        match e.due.cursor {
                            Some(Cursor::Close) => calls.push("cursor-close"),
                            Some(Cursor::Back) => calls.push("cursor-back"),
                            None => {}
                        }
                        match e.due.listen_always {
                            Some(true) => calls.push("standing-on"),
                            Some(false) => calls.push("standing-off"),
                            None => {}
                        }
                    }
                    let ask = plan.ask.map(|on| if on { "on" } else { "off" });
                    next = json!({"pair": plan.pair, "ask": ask, "askHeld": plan.ask_held});
                    if plan.no_way {
                        code = json!("no-way");
                        error = json!("Pairing needs Join or an ntfy topic first.");
                    }
                }
            }
        }
    }
    let config = fs::read_to_string(p.config()).map_or(Value::Null, |t| {
        hide(&serde_json::from_str(t.trim_start_matches('\u{feff}')).expect("JSON"))
    });
    Some(json!({
        "ok": code.is_null(), "code": code, "error": error, "nothing": nothing, "warn": warn,
        "next": next, "messages": messages, "config": config, "calls": calls,
    }))
}

#[test]
fn save_vectors() {
    let mut report = Report::new("phone-save.json");
    for case in common::load("phone-save") {
        let i = &case.input;
        for fl in case.flavours() {
            let p = data_of(&case.name, fl);
            if !i["config"].is_null() {
                fs::write(p.config(), expand(&i["config"]).to_string()).expect("config.json");
            }
            let before = fs::read(p.config()).ok();
            let theirs = match i["declines"].as_str() {
                Some("both") => true,
                Some("core") => fl == Flavour::Core,
                _ => false,
            };
            match save(&p, i, fl) {
                got if theirs && got.as_ref().is_none_or(|g| g["code"] == "refused") => {
                    assert_eq!(fs::read(p.config()).ok(), before, "{}: written", case.name);
                    report.pass();
                }
                None => report.fail(&case, fl, "declined"),
                Some(got) if theirs => report.fail(&case, fl, format!("to be declined, got {got}")),
                Some(got) => report.check(&case, fl, &got),
            }
        }
    }
    report.finish();
}
