//! native/vectors/overlay-rows.json (tests/vectors/overlay-rows.ps1)
//! against src/rows.rs, words.rs and notes.rs, every case under both
//! flavours. The vector's zones are the few it uses, as fixed offsets or one
//! DST change (Pacific's 2026 fall back, right from Mar 2026 to Mar 2027).

mod common;

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::notes::notes;
use chatq_overlay_collect::rows::{RowsIn, counts, rows};
use chatq_overlay_collect::types::{
    AutoState, BgInfo, CiMap, CiSet, CutOff, Entry, Env, JobView, OpenTab, PromptKind, Row,
    TextEntry, TextState,
};
use chatq_overlay_collect::words::{
    background_words, chat_age, cut_off_reset, cut_off_words, deferral, row_clock, state_text,
    state_words, where_of,
};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report, units};
use regex::Regex;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

fn hours(h: f64) -> FixedOffset {
    FixedOffset::east_opt((h * 3600.0) as i32).unwrap()
}

fn zone(id: &str) -> Zone {
    match id {
        "Korea Standard Time" => Zone::Fixed(hours(9.0)),
        "India Standard Time" => Zone::Fixed(hours(5.5)),
        "UTC" => Zone::Fixed(hours(0.0)),
        "Pacific Standard Time" => Zone::Change {
            at: instant("2026-11-01T09:00:00Z"),
            before: hours(-7.0),
            after: hours(-8.0),
        },
        z => panic!("no zone '{z}' in this runner"),
    }
}

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn instant_ms(ms: i64) -> Instant {
    DateTime::<Utc>::from_timestamp_millis(ms).expect("an instant")
}

fn env(fl: Flavour, z: Zone) -> Env {
    Env {
        fl,
        zone: z,
        culture: Culture::invariant(),
        claude_home: PathBuf::new(),
        codex_home: PathBuf::new(),
        copilot_home: PathBuf::new(),
        user_home: PathBuf::new(),
    }
}

fn de<T: DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{v}: {e}"))
}

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn obj(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn s(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn ms(v: &Value) -> Option<i64> {
    v.as_i64()
}

fn text_entry(t: &Value, _z: Zone) -> TextEntry {
    let kind = t["promptKind"].as_str().and_then(|k| match k {
        "last" => Some(PromptKind::Last),
        "user" => Some(PromptKind::User),
        "command" => Some(PromptKind::Command),
        _ => None,
    });
    TextEntry {
        path: s(&t["path"]).map(PathBuf::from),
        active_at: ms(&t["activeAt"]),
        mtime: ms(&t["mtime"]).and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis),
        custom_title: s(&t["customTitle"]),
        sidecar: s(&t["sidecar"]),
        ai_title: s(&t["aiTitle"]),
        first: s(&t["first"]),
        prompt: s(&t["prompt"]),
        prompt_kind: kind,
        pending: ms(&t["pending"]),
        mode: s(&t["mode"]),
        ..TextEntry::default()
    }
}

/// The generator's ResetsAt and At are LocalDateTime of the ms, which keeps
/// .NET's repeated-hour bit: their ms are the input's own.
fn cut_off(c: &Value) -> CutOff {
    de(c)
}

fn job_views(v: &Value) -> Vec<JobView> {
    list(v)
        .iter()
        .map(|j| JobView {
            job: j["job"].clone(),
            first: j["first"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

/// A row's answer as the generator writes it: the stateText's age cut off,
/// hasAge right after it.
fn answer(row: &Row) -> Value {
    let age_re = Regex::new(r"^(now|\d+(m|h|d|mo|y))$").unwrap();
    let status = row
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let since = row.get("since").unwrap_or(&Value::Null);
    let truthy = match since {
        Value::Null => false,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(x) => !x.is_empty(),
        Value::Bool(b) => *b,
        _ => true,
    };
    let aged =
        !status.eq_ignore_ascii_case("cutoff") && truthy && !status.eq_ignore_ascii_case("queued");
    let mut out = Map::new();
    for (k, v) in row {
        if k != "stateText" {
            out.insert(k.clone(), v.clone());
            continue;
        }
        let mut st = v.as_str().unwrap_or("").to_string();
        if aged {
            let i = st.rfind(' ').map_or(0, |i| i + 1);
            assert!(age_re.is_match(&st[i..]), "no age at the end of '{st}'");
            st = st[..i.saturating_sub(1)].to_string();
        }
        out.insert("stateText".into(), Value::from(st));
        out.insert("hasAge".into(), Value::from(aged));
    }
    Value::Object(out)
}

fn rows_answer(input: &Value, now: Instant, e: &Env) -> Value {
    let z = e.zone;
    let sessions: Vec<Entry> = list(&input["sessions"]).iter().map(de).collect();
    let mut texts = TextState::default();
    for (k, t) in obj(&input["texts"]) {
        texts.text.insert(k, text_entry(&t, z));
    }
    let jobs = job_views(&input["jobs"]);
    let eta: CiMap<String> = de(&input["eta"]);
    let cut: Vec<CutOff> = list(&input["cutoff"]).iter().map(cut_off).collect();
    let mut unread = CiSet::new();
    for u in list(&input["unread"]) {
        if let Some(u) = u.as_str().filter(|u| !u.is_empty()) {
            unread.insert(u, ());
        }
    }
    let auto: CiMap<AutoState> = de(&input["auto"]);
    let background: CiMap<BgInfo> = de(&input["background"]);
    let tabs: Vec<OpenTab> = list(&input["tabs"]).iter().map(de).collect();
    let mut send_at: CiMap<Instant> = CiMap::new();
    for (k, v) in obj(&input["sendAt"]) {
        send_at.insert(k, instant_ms(v.as_i64().expect("ms")));
    }
    let i = RowsIn {
        sessions: &sessions,
        texts: &texts,
        jobs: &jobs,
        eta: &eta,
        now,
        cutoff: &cut,
        unread: &unread,
        auto: &auto,
        background: &background,
        tabs: &tabs,
        send_at: &send_at,
    };
    let rs = rows(&i, now, e);
    json!({
        "rows": rs.iter().map(answer).collect::<Vec<_>>(),
        "counts": counts(&rs, &jobs).to_value(),
    })
}

/// One session row, the rest empty.
fn one_row(entry: Entry, texts: TextState, now: Instant, e: &Env) -> Row {
    let i = RowsIn {
        sessions: std::slice::from_ref(&entry),
        texts: &texts,
        jobs: &[],
        eta: &CiMap::new(),
        now,
        cutoff: &[],
        unread: &CiSet::new(),
        auto: &CiMap::new(),
        background: &CiMap::new(),
        tabs: &[],
        send_at: &CiMap::new(),
    };
    let mut rs = rows(&i, now, e);
    assert_eq!(rs.len(), 1, "one row");
    rs.remove(0)
}

fn row_of(v: &Value) -> Row {
    obj(v)
}

fn answer_of(case: &Case, fl: Flavour) -> Value {
    let input = &case.input;
    let z = zone(input["zone"].as_str().expect("a zone"));
    let now = instant(input["now"].as_str().expect("a now"));
    let e = env(fl, z);
    match input["kind"].as_str().expect("a kind") {
        "rows" => rows_answer(input, now, &e),
        "row" => {
            let r = row_of(&input["row"]);
            let mut st = Row::new();
            st.insert(
                "status".into(),
                r.get("status").cloned().unwrap_or(Value::Null),
            );
            st.insert(
                "since".into(),
                r.get("since").cloned().unwrap_or(Value::Null),
            );
            st.insert("stateText".into(), Value::from(state_text(&r, now, z)));
            let a = answer(&st);
            let c = row_clock(&r);
            json!({
                "stateWords": state_words(&r),
                "stateText": a["stateText"],
                "hasAge": a["hasAge"],
                "clock": { "from": c.from, "to": c.to, "hold": c.hold },
            })
        }
        "stateAge" => json!({ "stateText": state_text(&row_of(&input["row"]), now, z) }),
        "age" => json!({ "age": chat_age(input["age"].as_i64().expect("an age") * 1000) }),
        "cutOff" => {
            let c = cut_off(&input["cutoff"]);
            let a: Option<AutoState> = match &input["auto"] {
                Value::Null => None,
                v => Some(de(v)),
            };
            json!({
                "words": cut_off_words(&c, a.as_ref(), now, z),
                "reset": cut_off_reset(&c),
            })
        }
        "deferral" => json!({ "wait": deferral(&input["job"], now, &e) }),
        "background" => json!({ "words": background_words(&de(&input["info"])) }),
        "where" => json!({ "where": where_of(input["entrypoint"].as_str().unwrap_or("")) }),
        "leaf" => {
            let en = Entry {
                pid: 1,
                session_id: "leaf".into(),
                status: "waiting".into(),
                cwd: input["cwd"].as_str().unwrap_or("").into(),
                name: "n".into(),
                ..Entry::default()
            };
            let r = one_row(en, TextState::default(), now, &e);
            json!({ "project": r["project"] })
        }
        "cut" => {
            let en = Entry {
                pid: 1,
                session_id: "cut".into(),
                status: "busy".into(),
                cwd: "C:\\x".into(),
                name: "n".into(),
                ..Entry::default()
            };
            let mut t = TextState::default();
            t.text.insert(
                "cut",
                TextEntry {
                    path: Some(PathBuf::from("C:\\t\\cut.jsonl")),
                    first: Some(String::from_utf16_lossy(&units(&input["title"]))),
                    prompt: Some(String::from_utf16_lossy(&units(&input["prompt"]))),
                    prompt_kind: Some(PromptKind::User),
                    ..TextEntry::default()
                },
            );
            let r = one_row(en, t, now, &e);
            json!({ "title": r["title"], "prompt": r["prompt"] })
        }
        "notes" => json!({ "notes": notes(&row_of(&input["header"]), now, &e) }),
        "counts" => {
            let rs: Vec<Row> = list(&input["rows"]).iter().map(row_of).collect();
            json!({ "counts": counts(&rs, &job_views(&input["jobs"])).to_value() })
        }
        k => panic!("a case of kind '{k}'"),
    }
}

/// The expected answer, its UTF-16 units read as Rust reads a lone
/// surrogate (U+FFFD) where a cut kind gives units.
fn want(case: &Case, fl: Flavour) -> Value {
    let w = case.expect(fl).clone();
    if case.input["kind"] != "cut" {
        return w;
    }
    json!({
        "title": String::from_utf16_lossy(&units(&w["title"])),
        "prompt": String::from_utf16_lossy(&units(&w["prompt"])),
    })
}

#[test]
fn overlay_rows_vectors() {
    let mut rep = Report::new("overlay-rows");
    for case in common::load("overlay-rows") {
        for fl in case.flavours() {
            let got = answer_of(&case, fl);
            let w = want(&case, fl);
            if common::same_ordered(&w, &got) {
                rep.pass();
            } else {
                rep.fail(&case, fl, format!("\n    want {w}\n    got  {got}"));
            }
        }
    }
    rep.finish();
}
