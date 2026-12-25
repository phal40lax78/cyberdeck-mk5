//! native/vectors/overlay-autostates.json (tests/vectors/overlay-autostates.ps1):
//! auto-continue's states for the rows against Get-ChatqAutoRowStates, the
//! config against Get-ChatqAutoConfig, Test-ChatqAutoHeldElsewhere,
//! Format-ChatqAutoTime, Update-ChatOverlayAutoMarkers and the cadence of
//! Update-ChatOverlayAuto, under both flavours. Each case's files are
//! written again here, as the generator wrote them, and their write times set.

mod common;

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::autostate::{
    AutoConfig, AutoConfigWatch, AutoCtx, ChatPref, PassIn, Streak, format_time, held_elsewhere,
    row_states, wanted,
};
use chatq_overlay_collect::types::{CiMap, CutOff, Entry, JobView, Pass};
use chrono::{DateTime, FixedOffset};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .to_utc()
}

fn minutes(v: &Value) -> FixedOffset {
    FixedOffset::east_opt(v.as_i64().expect("minutes") as i32 * 60).expect("an offset")
}

fn zone(z: &Value) -> Zone {
    match z.get("change").and_then(Value::as_str) {
        Some(at) => Zone::Change {
            at: instant(at),
            before: minutes(&z["before"]),
            after: minutes(&z["after"]),
        },
        None => Zone::Fixed(minutes(&z["utcOffsetMinutes"])),
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn system_time(at: &str) -> SystemTime {
    let ms = instant(at).timestamp_millis();
    if ms >= 0 {
        UNIX_EPOCH + Duration::from_millis(ms as u64)
    } else {
        UNIX_EPOCH - Duration::from_millis((-ms) as u64)
    }
}

fn fresh_dir(name: &str, fl: Flavour) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("autostates")
        .join(format!("{}-{safe}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).expect("clear the case's folder");
    }
    fs::create_dir_all(&d).expect("the case's folder");
    d
}

/// The error a cast gives, as the vectors name it.
fn category(e: &str) -> String {
    if e.starts_with("Cannot convert") {
        "cast".into()
    } else {
        e.to_string()
    }
}

/// The paths a case lives in, as the generator's `$script:` ones.
struct Dirs {
    config: PathBuf,
    auto: PathBuf,
    marks: PathBuf,
    queue: PathBuf,
}

impl Dirs {
    fn new(d: &Path) -> Dirs {
        Dirs {
            config: d.join("config.json"),
            auto: d.join("auto-continue.json"),
            marks: d.join("auto"),
            queue: d.join("queue"),
        }
    }
}

/// Write-NvAutostatesFile: null removes the file, {text} or {json} writes it.
fn write_spec(p: &Path, spec: &Value) {
    if spec.is_null() {
        let _ = fs::remove_file(p);
        return;
    }
    fs::create_dir_all(p.parent().expect("a parent")).expect("a folder");
    let text = match spec.get("text").and_then(Value::as_str) {
        Some(t) => t.to_string(),
        None => spec["json"].to_string(),
    };
    fs::write(p, text).expect("a file");
    let at = spec
        .get("mtime")
        .and_then(Value::as_str)
        .unwrap_or("2026-10-19T00:00:00Z");
    fs::OpenOptions::new()
        .write(true)
        .open(p)
        .expect("open")
        .set_modified(system_time(at))
        .expect("set the write time");
}

/// Write-NvAutostatesFiles
fn write_files(dirs: &Dirs, files: &Value) {
    if files.is_null() {
        return;
    }
    if let Some(c) = files.get("config") {
        write_spec(&dirs.config, c);
    }
    if let Some(a) = files.get("auto") {
        write_spec(&dirs.auto, a);
    }
    for m in files["marks"].as_array().into_iter().flatten() {
        if m.is_null() {
            continue;
        }
        let p = dirs.marks.join(s(&m["name"]));
        if m.get("delete").and_then(Value::as_bool) == Some(true) {
            let _ = fs::remove_file(&p);
            continue;
        }
        write_spec(&p, m);
    }
    for j in files["queue"].as_array().into_iter().flatten() {
        if j.is_null() {
            continue;
        }
        write_spec(&dirs.queue.join(format!("{}.json", s(&j["json"]["id"]))), j);
    }
}

fn ms_of(v: &Value) -> Option<i64> {
    v.as_str()
        .filter(|t| !t.is_empty())
        .map(|t| instant(t).timestamp_millis())
}

fn cut_of(c: &Value) -> CutOff {
    CutOff {
        id: s(&c["id"]).to_string(),
        why: s(&c["why"]).to_string(),
        at: ms_of(&c["at"]),
        resets_at: ms_of(&c["resetsAt"]),
        limit_uuid: s(&c["limitUuid"]).to_string(),
        cause: s(&c["cause"]).to_string(),
        ..CutOff::default()
    }
}

fn cuts_of(v: &Value) -> Vec<CutOff> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|c| !c.is_null())
        .map(cut_of)
        .collect()
}

fn live_of(v: &Value) -> Vec<Entry> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|e| !e.is_null())
        .map(|e| Entry {
            session_id: s(&e["sessionId"]).to_string(),
            kind: s(&e["kind"]).to_string(),
            entrypoint: s(&e["entrypoint"]).to_string(),
            ..Entry::default()
        })
        .collect()
}

fn jobs_of(v: &Value) -> Vec<Value> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|j| !j.is_null())
        .cloned()
        .collect()
}

fn eta_of(v: &Value) -> CiMap<String> {
    let mut m = CiMap::new();
    for (k, x) in v.as_object().into_iter().flatten() {
        m.insert(k.clone(), s(x).to_string());
    }
    m
}

fn mode_of(m: &str) -> &'static str {
    match m {
        "on" => "on",
        "off" => "off",
        _ => "ask",
    }
}

fn config_of(c: &Value, z: Zone) -> AutoConfig {
    let mut cfg = AutoConfig {
        mode: mode_of(s(&c["mode"])),
        since: ms_of(&c["since"]).map(|_| z.wall(instant(s(&c["since"])))),
        ..AutoConfig::default()
    };
    cfg.on = cfg.mode == "on";
    for (k, p) in c["chats"].as_object().into_iter().flatten() {
        cfg.chats.insert(
            k.clone(),
            ChatPref {
                auto: s(&p["auto"]).to_string(),
                ..ChatPref::default()
            },
        );
    }
    for (k, p) in c["streak"].as_object().into_iter().flatten() {
        let u = s(&p["uuid"]);
        cfg.streak.insert(
            k.clone(),
            Streak {
                n: p["n"].as_i64().unwrap_or(0),
                uuid: (!u.is_empty()).then(|| u.to_string()),
            },
        );
    }
    cfg
}

fn markers_of(v: &Value) -> Option<CiMap<Value>> {
    let o = v.as_object()?;
    let mut m = CiMap::new();
    for (k, x) in o {
        m.insert(k.clone(), x.clone());
    }
    Some(m)
}

fn states_value(states: &CiMap<chatq_overlay_collect::types::AutoState>) -> Value {
    let mut keys: Vec<&str> = states.keys().collect();
    keys.sort_unstable();
    let mut o = Map::new();
    for k in keys {
        let a = states.get(k).expect("a state");
        o.insert(
            k.to_string(),
            json!({
                "state": a.state, "words": a.words, "long": a.long, "tag": a.tag,
                "why": a.why, "at": a.at, "seq": a.seq, "jobId": a.job_id,
            }),
        );
    }
    Value::Object(o)
}

fn states_case(case: &common::Case, fl: Flavour) -> Value {
    let i = &case.input;
    let z = zone(&i["zone"]);
    let now = Pass::start(instant(s(&i["now"])), z).wall;
    let states = row_states(
        &cuts_of(&i["cuts"]),
        &jobs_of(&i["jobs"]),
        &live_of(&i["live"]),
        &config_of(&i["cfg"], z),
        markers_of(&i["markers"]).as_ref(),
        now,
        &eta_of(&i["eta"]),
        z,
        fl,
    );
    json!({ "states": states_value(&states) })
}

fn sorted_keys<'a>(it: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut v: Vec<String> = it.map(str::to_string).collect();
    v.sort();
    v
}

fn config_case(case: &common::Case, fl: Flavour) -> Value {
    let i = &case.input;
    let z = zone(&i["zone"]);
    let d = fresh_dir(&case.name, fl);
    let dirs = Dirs::new(&d);
    write_files(&dirs, &i["files"]);
    let mut w = AutoConfigWatch::default();
    let c = match w.get(&dirs.config, &dirs.auto, fl, z) {
        Ok(c) => c.clone(),
        Err(e) => return json!({ "error": category(&e) }),
    };
    let mut chats = Map::new();
    for k in sorted_keys(c.chats.keys()) {
        let p = c.chats.get(&k).expect("a chat");
        chats.insert(k, json!({ "auto": p.auto, "at": p.at, "title": p.title }));
    }
    let mut streak = Map::new();
    for k in sorted_keys(c.streak.keys()) {
        let p = c.streak.get(&k).expect("a streak");
        streak.insert(k, json!({ "n": p.n, "uuid": p.uuid }));
    }
    json!({
        "error": null, "mode": c.mode, "on": c.on,
        "sinceMs": c.since.map(|t| z.instant_of(&t).timestamp_millis()),
        "chats": chats, "streak": streak,
        "noticed": c.noticed, "told": c.told, "exists": c.exists, "wanted": wanted(&c),
    })
}

fn held_case(case: &common::Case) -> Value {
    let i = &case.input;
    json!({ "held": held_elsewhere(s(&i["sid"]), &live_of(&i["live"])) })
}

fn time_case(case: &common::Case) -> Value {
    let i = &case.input;
    let z = zone(&i["zone"]);
    let now = z.wall(instant(s(&i["now"])));
    let text = match i["when"].as_str() {
        Some(w) => format_time(z.wall(instant(w)), now),
        None => String::new(),
    };
    json!({ "text": text })
}

fn open_of(v: &Value) -> Vec<JobView> {
    jobs_of(v)
        .into_iter()
        .map(|job| JobView {
            job,
            first: String::new(),
        })
        .collect()
}

fn ended_ids(ctx: &AutoCtx) -> Vec<String> {
    let mut v: Vec<String> = ctx
        .ended
        .iter()
        .filter(|j| !j.is_null())
        .map(|j| s(&j["id"]).to_string())
        .collect();
    v.sort();
    v
}

fn markers_case(case: &common::Case, fl: Flavour) -> Value {
    let i = &case.input;
    let z = zone(&i["zone"]);
    let d = fresh_dir(&case.name, fl);
    let dirs = Dirs::new(&d);
    write_files(&dirs, &i["files"]);
    let cuts = cuts_of(&i["cuts"]);
    let open = open_of(&i["jobs"]);
    let now = instant(s(&i["now"]));
    let eta = CiMap::new();
    let pass = PassIn {
        cfg_path: &dirs.config,
        auto_path: &dirs.auto,
        auto_dir: &dirs.marks,
        queue_dir: &dirs.queue,
        cut: &cuts,
        open: &open,
        live: &[],
        eta: &eta,
        now: z.wall(now),
        clock: now,
        look: true,
        zone: z,
        fl,
    };
    let mut ctx = AutoCtx::default();
    ctx.read_markers(&pass);
    let keys = ctx
        .markers
        .as_ref()
        .map(|m| sorted_keys(m.keys()))
        .unwrap_or_default();
    json!({ "markers": keys, "ended": ended_ids(&ctx) })
}

fn pass_case(case: &common::Case, fl: Flavour) -> Value {
    let i = &case.input;
    let z = zone(&i["zone"]);
    let d = fresh_dir(&case.name, fl);
    let dirs = Dirs::new(&d);
    write_files(&dirs, &i["files"]);
    let mut cuts = cuts_of(&i["cuts"]);
    let mut ctx = AutoCtx::default();
    let mut out = Vec::new();
    for p in i["passes"].as_array().into_iter().flatten() {
        write_files(&dirs, &p["files"]);
        if let Some(c) = p.get("cuts") {
            cuts = cuts_of(c);
        }
        let open = open_of(&p["jobs"]);
        let live = live_of(&p["live"]);
        let eta = eta_of(&p["eta"]);
        let now = instant(s(&p["now"]));
        let pass = PassIn {
            cfg_path: &dirs.config,
            auto_path: &dirs.auto,
            auto_dir: &dirs.marks,
            queue_dir: &dirs.queue,
            cut: &cuts,
            open: &open,
            live: &live,
            eta: &eta,
            now: z.wall(now),
            clock: now,
            look: p["look"].as_bool() == Some(true),
            zone: z,
            fl,
        };
        let error = match ctx.pass(&pass) {
            Ok(()) => Value::Null,
            Err(e) => json!(category(&e)),
        };
        let markers = match &ctx.markers {
            Some(m) => json!(sorted_keys(m.keys())),
            None => Value::Null,
        };
        out.push(json!({
            "states": states_value(&ctx.states), "markers": markers,
            "ended": ended_ids(&ctx), "error": error,
        }));
    }
    json!({ "passes": out })
}

#[test]
fn the_auto_states_read_as_powershell_does() {
    let mut report = common::Report::new("overlay-autostates.json");
    for case in common::load("overlay-autostates") {
        for fl in case.flavours() {
            let got = match s(&case.input["kind"]) {
                "states" => states_case(&case, fl),
                "config" => config_case(&case, fl),
                "held" => held_case(&case),
                "time" => time_case(&case),
                "markers" => markers_case(&case, fl),
                "pass" => pass_case(&case, fl),
                k => panic!("'{}': no kind {k}", case.name),
            };
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}
