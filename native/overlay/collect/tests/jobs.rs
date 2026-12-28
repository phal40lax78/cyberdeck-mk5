//! native/vectors/overlay-jobs.json (tests/vectors/overlay-jobs.ps1): the
//! queue part of the collector (src/queue.rs) against PowerShell's answers.
//! Each case's files are written as the generator writes them, into a
//! data/ of its own under CARGO_TARGET_TMPDIR, under both flavours.
//!
//! A transcript is read by a small tail of this file's own ([mini_tail]):
//! the real one (src/tail.rs) is the text area's and pinned by its own
//! vectors; where it runs, the cases are checked through it too.

mod common;

use chatq_core::culture::Culture;
use chatq_core::fsx::read_json;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::queue::{self, QueueCache, Seen};
use chatq_overlay_collect::types::{CiMap, Env, Pass, TextEntry, TextState};
use chrono::{DateTime, Duration, FixedOffset, Timelike, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn stamp(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// `ToUniversalTime().ToString('o')`
fn o(t: &Instant) -> String {
    format!(
        "{}.{:07}Z",
        t.format("%Y-%m-%dT%H:%M:%S"),
        t.nanosecond() / 100
    )
}

fn set_mtime(p: &Path, t: Instant) {
    let f = fs::File::options()
        .write(true)
        .open(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    f.set_modified(SystemTime::from(t))
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
}

fn write(p: &Path, text: &str, mtime: Option<Instant>) {
    fs::create_dir_all(p.parent().expect("a file has a folder")).expect("its folder makes");
    fs::write(p, text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    if let Some(t) = mtime {
        set_mtime(p, t);
    }
}

/// A case's data/ and what '@/x' stands for in it.
struct Data {
    dir: String,
}

impl Data {
    fn new(case: &Case, fl: Flavour, real: bool) -> Data {
        let name: String = case
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("overlay-jobs")
            .join(if real { "real-tail" } else { "mini-tail" })
            .join(common::edition(fl))
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).expect("an old case folder goes");
        }
        let dir = root.join("data");
        fs::create_dir_all(&dir).expect("the case folder makes");
        Data {
            dir: common::native(&dir.to_string_lossy()),
        }
    }

    fn expand(&self, v: &Value) -> Value {
        match v.as_str().and_then(|s| s.strip_prefix("@/")) {
            Some(rest) => Value::from(format!(
                "{}{}{}",
                self.dir,
                common::SEP,
                common::native(rest)
            )),
            None => v.clone(),
        }
    }

    fn path(&self, s: &str) -> PathBuf {
        PathBuf::from(
            self.expand(&Value::from(s))
                .as_str()
                .expect("a path")
                .to_string(),
        )
    }

    fn queue(&self) -> PathBuf {
        PathBuf::from(&self.dir).join("queue")
    }

    fn back(&self, s: &str) -> String {
        let s = s.replace(&self.dir, "@");
        // `@\x` in the vector, whatever joined it here
        match s.split_once('@') {
            Some((head, path)) if !cfg!(windows) => format!("{head}@{}", path.replace('/', "\\")),
            _ => s,
        }
    }

    fn paths(&self) -> OverlayPaths {
        OverlayPaths::from_data(&self.dir)
    }
}

/// Get-NvOverlayJobsFile
fn job_file(e: &Value, data: &Data) -> Value {
    let n = e["n"].as_i64().expect("a recipe has n");
    let mut j = Map::new();
    j.insert("id".into(), json!(format!("j{n}")));
    j.insert("seq".into(), json!(n));
    j.insert("title".into(), json!(format!("chat {n}")));
    j.insert("provider".into(), json!("claude"));
    j.insert("cwd".into(), json!("code\\app"));
    j.insert("rule".into(), json!("typed"));
    j.insert("kind".into(), json!("prompt"));
    j.insert("promptFile".into(), json!(format!("p{n}.md")));
    j.insert("mode".into(), json!("default"));
    j.insert("state".into(), json!("queued"));
    j.insert(
        "createdAt".into(),
        json!(format!("2026-10-14T08:{n:02}:00.0000000Z")),
    );
    for (k, v) in e.as_object().expect("a recipe is an object") {
        if k == "n" {
            continue;
        }
        if v.is_null() {
            j.remove(k);
        } else {
            j.insert(k.clone(), data.expand(v));
        }
    }
    Value::Object(j)
}

/// Write-NvOverlayJobsFiles
fn write_files(input: &Value, data: &Data, now: Instant) {
    let q = data.queue();
    if let Some(jobs) = input.get("jobs").and_then(Value::as_array) {
        if let Ok(rd) = fs::read_dir(&q) {
            for e in rd.flatten() {
                let json = e
                    .file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".json");
                if json && e.file_type().is_ok_and(|t| t.is_file()) {
                    fs::remove_file(e.path()).expect("an old job file goes");
                }
            }
        }
        fs::create_dir_all(&q).expect("the queue folder makes");
        let prompts = input.get("prompts").and_then(Value::as_object);
        for e in jobs {
            let n = e["n"].as_i64().expect("n");
            let at = now - Duration::hours(1) + Duration::seconds(n);
            let text = serde_json::to_string_pretty(&job_file(e, data)).expect("a job serialises");
            write(&q.join(format!("j{n}.json")), &text, Some(at));
            let pf = match e.get("promptFile") {
                Some(v) => v.as_str().map(str::to_string),
                None => Some(format!("p{n}.md")),
            };
            if let Some(pf) = pf.filter(|p| !p.is_empty())
                && !prompts.is_some_and(|p| p.contains_key(&pf))
            {
                write(&q.join(&pf), &format!("Prompt {n}."), None);
            }
        }
    }
    if let Some(p) = input.get("prompts").and_then(Value::as_object) {
        for (k, v) in p {
            write(&q.join(k), v.as_str().unwrap_or_default(), None);
        }
    }
    for f in input
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let text: String = f["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .map(|l| format!("{}\n", l.as_str().expect("a line")))
            .collect();
        let mtime = f["mtime"].as_str().filter(|s| !s.is_empty()).map(stamp);
        write(
            &data.path(f["path"].as_str().expect("a path")),
            &text,
            mtime,
        );
    }
    if let Some(s) = input.get("state") {
        write(
            &PathBuf::from(&data.dir).join("state.json"),
            &serde_json::to_string_pretty(s).expect("state serialises"),
            None,
        );
    }
}

fn env_of(input: &Value, fl: Flavour, data: &Data) -> Env {
    let off = input["utcOffsetMinutes"].as_i64().expect("an offset") as i32;
    let home = PathBuf::from(&data.dir).join("home");
    Env {
        fl,
        zone: Zone::Fixed(FixedOffset::east_opt(off * 60).expect("an offset")),
        culture: Culture::invariant(),
        claude_home: home.join(".claude"),
        codex_home: home.join(".codex"),
        copilot_home: home.join(".copilot"),
        user_home: home,
    }
}

/// Find-ChatTailRecords' UserAt and CommandAt as Get-ChatTypedAt joins
/// them, for the plain transcripts the vectors write: the newest user
/// record typed (a string, no tool result, no meta, no compaction summary)
/// or slash command, by its timestamp.
fn mini_tail(p: &Path) -> Result<Option<i64>, String> {
    let Ok(text) = fs::read_to_string(p) else {
        return Ok(None);
    };
    let mut at = None;
    for l in text.lines() {
        if [
            "tool_result",
            "\"isMeta\":true",
            "system-reminder",
            "\"isCompactSummary\":true",
        ]
        .iter()
        .any(|x| l.contains(x))
        {
            continue;
        }
        let Ok(o) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        if o["type"] != "user" || !o["message"]["content"].is_string() {
            continue;
        }
        if let Some(t) = o["timestamp"].as_str() {
            let ms = stamp(t).timestamp_millis();
            if at.is_none_or(|a| ms > a) {
                at = Some(ms);
            }
        }
    }
    Ok(at)
}

/// Whether src/tail.rs is written yet: its stub panics with todo!.
fn real_tail_runs() -> bool {
    let env = Env::real(Flavour::Desktop);
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = std::panic::catch_unwind(|| {
        let _ = chatq_overlay_collect::tail::find_tail_records(&p, 0, 1 << 20, false, &env);
    });
    std::panic::set_hook(prev);
    r.is_ok()
}

fn block_json(blocks: &[(String, chatq_core::board::Block)], data: &Data) -> Value {
    let mut out = Map::new();
    for (lane, b) in blocks {
        out.insert(
            data.back(lane),
            json!({
                "until": b.until.as_ref().map(o),
                "type": b.kind,
                "source": b.source,
                "status": b.status,
                "since": b.since.as_ref().map(o),
            }),
        );
    }
    Value::Object(out)
}

fn run_pass(case: &Case, fl: Flavour, real: bool) -> Value {
    let data = Data::new(case, fl, real);
    let env = env_of(&case.input, fl, &data);
    let paths = data.paths();
    let mut cache = QueueCache::default();
    let mut out = Vec::new();
    for p in case.input["passes"].as_array().expect("passes") {
        let now = stamp(p["now"].as_str().expect("a pass has now"));
        write_files(p, &data, now);
        let pass = Pass::start(now, env.zone);
        let mut texts = TextState::default();
        if let Some(t) = p.get("texts").and_then(Value::as_object) {
            for (sid, v) in t {
                let e = TextEntry {
                    typed_at: v.as_i64(),
                    ..TextEntry::default()
                };
                texts.text.insert(sid.clone(), e);
            }
        }
        if let Some(a) = p.get("answered").and_then(Value::as_object) {
            for (id, v) in a {
                let s = Seen {
                    len: v["len"].as_i64().expect("len"),
                    at: Some(pass.wall - Duration::seconds(v["ageSec"].as_i64().expect("age"))),
                    typed_at: v["typedAt"].as_i64(),
                };
                cache.answered.insert(id.clone(), s);
            }
        }
        let watcher = p["watcher"].as_bool().unwrap_or(false);
        let q = if real {
            queue::pass(&mut cache, &paths, &texts, &pass, &env, &|| watcher)
        } else {
            queue::pass_with(
                &mut cache,
                &paths,
                &texts,
                &pass,
                &env,
                &|| watcher,
                &mini_tail,
            )
        };
        let by_id = |m: &CiMap<String>| -> Value {
            Value::Object(m.iter().map(|(k, v)| (k.to_string(), json!(v))).collect())
        };
        let answered: Map<String, Value> = cache
            .answered
            .iter()
            .map(|(k, s)| {
                (
                    k.to_string(),
                    json!({ "len": s.len, "typedAt": s.typed_at }),
                )
            })
            .collect();
        out.push(json!({
            "sig": cache.sig.clone().unwrap_or_default(),
            "views": q.jobs.iter().map(|v| json!({
                "id": chatq_core::json::to_ps_string(v.job.get("id")),
                "first": v.first,
            })).collect::<Vec<_>>(),
            "gone": q.would_close,
            "eta": by_id(&q.eta),
            "sendAt": Value::Object(q.send_at.iter().map(|(k, t)| (k.to_string(), json!(o(t)))).collect()),
            "next": q.next,
            "running": q.running,
            "queued": q.queued_count,
            "needsInput": q.needs_input,
            "error": q.error.as_deref().map(|e| e.split(':').next().unwrap_or_default().to_string()),
            "answered": answered,
        }));
    }
    Value::Array(out)
}

fn run(case: &Case, fl: Flavour, real: bool) -> Value {
    let input = &case.input;
    match input["do"].as_str().expect("do") {
        "pass" => run_pass(case, fl, real),
        "answered" => {
            let data = Data::new(case, fl, real);
            let env = env_of(input, fl, &data);
            let f = data.queue().join("j1.json");
            write(
                &f,
                &serde_json::to_string_pretty(&input["job"]).expect("job"),
                None,
            );
            let job = read_json(&f, fl).unwrap_or(Value::Null);
            json!(queue::job_answered(&job, input["typedAt"].as_i64(), &env))
        }
        "blocks" => {
            let data = Data::new(case, fl, real);
            let env = env_of(input, fl, &data);
            let now = stamp(input["now"].as_str().expect("now"));
            write_files(input, &data, now);
            let watcher = input["watcher"].as_bool().unwrap_or(false);
            block_json(
                &queue::get_blocks(&data.paths(), &|| watcher, now, &env),
                &data,
            )
        }
        d => panic!("no such do: {d}"),
    }
}

#[test]
fn overlay_jobs_vectors() {
    let mut r = Report::new("overlay-jobs.json");
    for case in common::load("overlay-jobs") {
        for fl in case.flavours() {
            r.check(&case, fl, &run(&case, fl, false));
        }
    }
    r.finish();
}

#[test]
fn overlay_jobs_vectors_through_the_real_tail() {
    if !real_tail_runs() {
        eprintln!("src/tail.rs is not written yet: the real tail is not checked");
        return;
    }
    let mut r = Report::new("overlay-jobs.json, real tail");
    for case in common::load("overlay-jobs") {
        for fl in case.flavours() {
            r.check(&case, fl, &run(&case, fl, true));
        }
    }
    r.finish();
}

#[test]
fn the_sig_counts_files_and_their_newest_write() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overlay-jobs-sig");
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("old");
    }
    assert_eq!(queue::jobs_sig(&dir), "");
    fs::create_dir_all(dir.join("sub.json")).expect("dir");
    assert_eq!(queue::jobs_sig(&dir), "0|0");
    write(
        &dir.join("a.json"),
        "{}",
        Some(stamp("1970-01-01T00:00:01Z")),
    );
    write(
        &dir.join("b.JSON"),
        "{}",
        Some(stamp("1970-01-01T00:00:00Z")),
    );
    write(
        &dir.join("c.txt"),
        "{}",
        Some(stamp("2000-01-01T00:00:00Z")),
    );
    assert_eq!(queue::jobs_sig(&dir), "2|621355968010000000");
}
