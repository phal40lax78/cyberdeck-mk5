//! native/vectors/show-fresh.json (tests/vectors/show-fresh.ps1):
//! [show_it] (`-Via button`) and [after_run] (`-Via run`) against
//! Show-ChatFresh (src/live-chats.ps1), over a chat the case makes real: its
//! registry, transcripts, index, queue and the recorded processes. The
//! generator's head documents the schema; this follows it.
//!
//! The processes are the recorded ones, as the generator
//! records them: `procs` is the table, `alive(pid)` is
//! "in `alivePids`", `machine` is the case's, and `lookup` is
//! PowerShell's `ChatParentSeam`: the case's parents, never gone, the child's
//! start from the recorded row. A made-up pid is used as it is.
//!
//! The case's folder is the tool's data/ (as Enter-NvData makes it); the
//! Claude home is `h` in it, `e` the other home `envHome: "env"` names. A
//! `{D}` in a path is that folder. Both flavours answer every case; the
//! idle-ended text is Windows PowerShell's under both, so pwsh's
//! own is not the port's to write.

mod common;

use chatq_core::fresh::{FreshAsk, FreshSeams, Via, after_run, show_it, verdict_json};
use chatq_core::live::background::instant_of_filetime;
use chatq_core::live::idleended::{HostStarts, add_idle_ended};
use chatq_core::live::registry::{RegistryCache, read_registry};
use chatq_core::live::stop::{Lookup, Parent, StopSeams};
use chatq_core::live::transcript::slug_in;
use chatq_core::live::types::{Entry, Proc};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in};
use chrono::{DateTime, FixedOffset};
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// FILETIME at 1970-01-01.
const FILETIME_UNIX: i64 = 116_444_736_000_000_000;

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("a time, not {s}: {e}"))
        .with_timezone(&chrono::Utc)
}

fn zone_of(name: &str) -> Zone {
    match name {
        "Korea Standard Time" => Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("an offset")),
        other => panic!("a zone the generator uses, not {other}"),
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("an integer, not {v}"))
}

/// Where a file or an index row of `at` is: the generator's Get-NvFreshFolder.
struct Ctx {
    dir: PathBuf,
    /// `-ConfigDir`; empty for none
    cfg: PathBuf,
    env: PathBuf,
    cwd: String,
    slug: String,
    sid: String,
    machine: String,
    /// the recorded processes' starts by pid (their `created`)
    created: HashMap<i32, u64>,
}

impl Ctx {
    fn folder(&self, at: &str) -> PathBuf {
        if at == "@" {
            self.env.join("projects").join(&self.slug)
        } else if at == "c@" {
            self.cfg.join("projects").join(&self.slug)
        } else if let Some(d) = at.strip_prefix("e:") {
            self.env.join("projects").join(d)
        } else if let Some(d) = at.strip_prefix("c:") {
            self.cfg.join("projects").join(d)
        } else {
            panic!("a file or index row at '{at}': @, c@, e:<dir> or c:<dir>")
        }
    }

    fn file_path(&self, f: &Value) -> PathBuf {
        let name = f["name"].as_str().filter(|n| !n.is_empty());
        let name = name.map_or_else(|| format!("{}.jsonl", self.sid), str::to_string);
        self.folder(text(&f["at"])).join(name)
    }

    fn fill(&self, t: &str) -> String {
        t.replace("{D}", &self.dir.to_string_lossy())
    }

    /// Resolve-NvFreshNumber: a start as the file holds it.
    fn number(&self, v: &Value, field: &str) -> i64 {
        if let Some(o) = v.as_object() {
            let fp = int(&o["proc"]) as i32;
            let ft = *self.created.get(&fp).unwrap_or_else(|| {
                panic!("a start relative to pid {fp}, which procs does not make")
            }) as i64;
            if field == "startedAt" {
                (ft - FILETIME_UNIX) / 10_000 + int(&o["ms"])
            } else {
                ft + int(&o["ticks"])
            }
        } else {
            int(v)
        }
    }
}

/// Write-NvFreshRegistry: one entry's file, `<pid>.json` under a home.
fn write_registry(e: &Value, ctx: &Ctx) {
    let home = if text(&e["home"]) == "env" {
        ctx.env.clone()
    } else {
        ctx.cfg.clone()
    };
    assert!(
        !home.as_os_str().is_empty(),
        "a registry entry for a case with no --home: it says home = env"
    );
    let d = home.join("sessions");
    fs::create_dir_all(&d).expect("sessions/");
    let pid = int(&e["pid"]);
    let mut o = Map::new();
    o.insert("pid".into(), json!(pid));
    o.insert("sessionId".into(), e["sid"].clone());
    let cwd = e.get("cwd").and_then(Value::as_str);
    o.insert(
        "cwd".into(),
        json!(cwd.map_or_else(|| ctx.cwd.clone(), |c| ctx.fill(c))),
    );
    o.insert("status".into(), e["status"].clone());
    for k in ["kind", "entrypoint"] {
        if let Some(v) = e.get(k).filter(|v| !v.is_null()) {
            o.insert(k.into(), v.clone());
        }
    }
    for k in ["startedAt", "procStart"] {
        if let Some(v) = e.get(k).filter(|v| !v.is_null()) {
            o.insert(k.into(), json!(ctx.number(v, k)));
        }
    }
    if let Some(d) = e.get("pidDomain").and_then(Value::as_str) {
        o.insert(
            "pidDomain".into(),
            json!(
                d.replace("{M}", &ctx.machine)
                    .replace("{m}", &ctx.machine.to_lowercase())
            ),
        );
    }
    fs::write(d.join(format!("{pid}.json")), Value::Object(o).to_string()).expect("an entry");
}

/// Write-NvFreshFiles
fn write_files(input: &Value, ctx: &Ctx) {
    for f in input["files"].as_array().expect("files") {
        let p = ctx.file_path(f);
        fs::create_dir_all(p.parent().expect("a folder")).expect("a project folder");
        let lines: Vec<&str> = f["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .map(text)
            .collect();
        let body = if lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", lines.join("\n"))
        };
        fs::write(&p, body).expect("a transcript");
        let mtime = SystemTime::from(instant(text(&f["mtime"])));
        fs::File::options()
            .write(true)
            .open(&p)
            .expect("the transcript")
            .set_modified(mtime)
            .expect("its time");
    }
}

/// Write-NvFreshIndex: data/chat-index.csv as Export-Csv writes it.
fn write_index(input: &Value, ctx: &Ctx) {
    let rows = input["index"].as_array().expect("index");
    if rows.is_empty() {
        return;
    }
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut csv = String::from(
        "\"Provider\",\"Path\",\"Size\",\"Mtime\",\"Id\",\"Title\",\"Titled\",\"Group\",\"Hidden\",\"When\",\"First\",\"Last\",\"Cwd\",\"NoCwd\"\r\n",
    );
    for r in rows {
        let group = match text(&r["group"]) {
            "@" => ctx.slug.clone(),
            g => g.to_string(),
        };
        let path = ctx.file_path(r);
        let cols = [
            "claude",
            &path.to_string_lossy(),
            "1",
            "1",
            &ctx.sid,
            "t",
            "t",
            &group,
            "False",
            "",
            "",
            "",
            "",
            "False",
        ];
        let line: Vec<String> = cols.iter().map(|c| q(c)).collect();
        csv.push_str(&line.join(","));
        csv.push_str("\r\n");
    }
    fs::write(ctx.dir.join("chat-index.csv"), csv).expect("chat-index.csv");
}

/// Write-NvFreshJobs: queue files.
fn write_jobs(input: &Value, ctx: &Ctx) {
    for j in input["jobs"].as_array().expect("jobs") {
        let d = ctx.dir.join("queue");
        fs::create_dir_all(&d).expect("queue/");
        let o = json!({
            "id": j["id"], "seq": j["seq"], "kind": "prompt", "state": j["state"],
            "sessionId": j["sid"], "createdAt": "2026-12-04T04:00:00.000Z"
        });
        fs::write(d.join(format!("{}.json", text(&j["id"]))), o.to_string()).expect("a job");
    }
}

/// Invoke-NvFreshAction: a side effect of onAlive or onSleep, a registry
/// file deleted and/or written.
fn act(a: &Value, ctx: &Ctx) {
    if let Some(pid) = a.get("remove").filter(|v| !v.is_null()) {
        let p = ctx.cfg.join("sessions").join(format!("{}.json", int(pid)));
        let _ = fs::remove_file(p);
    }
    if let Some(w) = a.get("write").filter(|v| !v.is_null()) {
        write_registry(w, ctx);
    }
}

/// A live row of the input as the `live` list.
fn live_of(input: &Value) -> Vec<Entry> {
    let opt = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).map(str::to_string);
    input["live"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|e| Entry {
            pid: int(&e["pid"]) as i32,
            session_id: text(&e["sid"]).to_string(),
            status: text(&e["status"]).to_string(),
            kind: opt(e, "kind").unwrap_or_default(),
            entrypoint: opt(e, "entrypoint").unwrap_or_default(),
            started_at: e.get("startedAt").filter(|v| !v.is_null()).cloned(),
            ..Entry::default()
        })
        .collect()
}

/// ChatParentSeam's answer for an entry: the case's parents by pid, else
/// `Code`, 4242, no start.
fn parent_of(input: &Value, pid: i32) -> Option<Parent> {
    match input["parents"].get(pid.to_string()) {
        None => Some(Parent {
            pid: 4242,
            name: "Code".into(),
            start: None,
        }),
        Some(Value::Null) => None,
        Some(v) => Some(Parent {
            pid: int(&v["pid"]) as u32,
            name: text(&v["name"]).to_string(),
            start: v["start"].as_i64().map(|s| s as u64),
        }),
    }
}

/// The process table the idle-ended note reads: the parents the case names
/// and the default one.
fn host_table(input: &Value) -> HashMap<i32, Option<Instant>> {
    let mut t: HashMap<i32, Option<Instant>> = HashMap::new();
    t.insert(4242, None);
    if let Some(o) = input["parents"].as_object() {
        for v in o.values().filter(|v| !v.is_null()) {
            t.insert(
                int(&v["pid"]) as i32,
                v["start"]
                    .as_i64()
                    .and_then(|s| instant_of_filetime(s as u64)),
            );
        }
    }
    t
}

/// `ConvertTo-NvFreshPath`: the case's folder as `<D>`, its cwd's slug as
/// `<G>`, slashes forward.
fn mask_path(v: &Value, ctx: &Ctx) -> Value {
    let Some(s) = v.as_str() else {
        return v.clone();
    };
    let dir = ctx.dir.to_string_lossy();
    let mut s = s.to_string();
    if s.len() >= dir.len()
        && s.is_char_boundary(dir.len())
        && s[..dir.len()].eq_ignore_ascii_case(&dir)
    {
        s = format!("<D>{}", &s[dir.len()..]);
    }
    if !ctx.slug.is_empty() {
        s = s.replace(&ctx.slug, "<G>");
    }
    json!(s.replace('\\', "/"))
}

/// Get-NvFreshRequest: data/reload-request parsed, null when none.
fn read_request(ctx: &Ctx) -> Value {
    let Ok(t) = fs::read_to_string(ctx.dir.join("reload-request")) else {
        return Value::Null;
    };
    let o: Map<String, Value> =
        serde_json::from_str(&t).unwrap_or_else(|e| panic!("reload-request: {e}: {t}"));
    let mut out = Map::new();
    for (k, v) in &o {
        let v = match k.as_str() {
            "id" if looks_like_guid(text(v)) => json!("<id>"),
            "cwd" | "home" | "file" => mask_path(v, ctx),
            _ => v.clone(),
        };
        out.insert(k.clone(), v);
    }
    out.insert(
        "<order>".into(),
        Value::Array(o.keys().map(|k| json!(k)).collect()),
    );
    Value::Object(out)
}

fn looks_like_guid(s: &str) -> bool {
    s.len() == 36
        && s.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => matches!(c, '0'..='9' | 'a'..='f'),
        })
}

/// Get-NvFreshLog: a line each, with a show line's laps masked.
fn mask_log(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|l| {
            // `^(show \(.*) in \d+ ms \((.*)\)$`
            let masked = (|| {
                if !l.starts_with("show (") {
                    return None;
                }
                let at = l.rfind(" ms (")?;
                let head = &l[..at];
                let laps = l[at + 5..].strip_suffix(')')?;
                let (head, ms) = head.rsplit_once(" in ")?;
                if ms.is_empty() || !ms.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let laps: Vec<String> = laps
                    .split(", ")
                    .map(|lap| match lap.rsplit_once(' ') {
                        Some((n, d)) if !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()) => {
                            format!("{n} #")
                        }
                        _ => lap.to_string(),
                    })
                    .collect();
                Some(format!("{head} in # ms ({})", laps.join(", ")))
            })();
            json!(masked.unwrap_or_else(|| l.clone()))
        })
        .collect()
}

fn answer(case: &common::Case, n: usize, fl: Flavour) -> Value {
    let input = &case.input;
    let tag = if fl == Flavour::Desktop { "d" } else { "c" };
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("sf")
        .join(format!("c{n:03}{tag}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch folder");
    let zone = zone_of(text(&input["zone"]));
    let now = instant(text(&input["now"]));
    let cwd = text(&input["cwd"]).replace("{D}", &dir.to_string_lossy());
    let cfg = if text(&input["config"]) == "home" {
        dir.join("h")
    } else {
        PathBuf::new()
    };
    let env = if text(&input["envHome"]) == "env" {
        dir.join("e")
    } else {
        dir.join("h")
    };
    let procs: Vec<Proc> = input["procs"]
        .as_array()
        .expect("procs")
        .iter()
        .map(|r| Proc {
            pid: int(&r["pid"]) as u32,
            parent: int(&r["parent"]) as u32,
            name: text(&r["name"]).to_string(),
            created: r["created"].as_i64().map(|c| c as u64),
        })
        .collect();
    let ctx = Ctx {
        dir: dir.clone(),
        cfg: cfg.clone(),
        env: env.clone(),
        cwd: cwd.clone(),
        slug: slug_in(&cwd, fl),
        sid: text(&input["sid"]).to_string(),
        machine: text(&input["machine"]).to_string(),
        created: procs
            .iter()
            .filter_map(|p| p.created.map(|c| (p.pid as i32, c)))
            .collect(),
    };
    if input["make"].as_bool() == Some(true) {
        fs::create_dir_all(&cwd).expect("the cwd");
    }
    write_files(input, &ctx);
    write_index(input, &ctx);
    for e in input["registry"].as_array().expect("registry") {
        write_registry(e, &ctx);
    }
    write_jobs(input, &ctx);
    if let Some(t) = input["earlier"].as_str() {
        fs::write(dir.join("reload-request"), t).expect("an earlier request");
    }

    let mut p = Paths::new(&dir.to_string_lossy());
    p.data = dir.to_string_lossy().into_owned();
    p.logs = dir.join("logs").to_string_lossy().into_owned();
    p.queue = dir.join("queue").to_string_lossy().into_owned();

    // the seams
    let alive_pids: Vec<i32> = input["alivePids"]
        .as_array()
        .expect("alivePids")
        .iter()
        .map(|v| int(v) as i32)
        .collect();
    let alive = |pid: i32| alive_pids.contains(&pid);
    let calls: RefCell<HashMap<i32, usize>> = RefCell::new(HashMap::new());
    let alive_seam = |e: &Entry| -> bool {
        let n = {
            let mut c = calls.borrow_mut();
            let n = c.entry(e.pid).or_insert(0);
            *n += 1;
            *n
        };
        let seq = input["alive"]
            .get(e.pid.to_string())
            .or_else(|| input["alive"].get("*"))
            .and_then(Value::as_array)
            .filter(|s| !s.is_empty());
        let ans = seq.is_none_or(|s| s[n.min(s.len()) - 1].as_bool().unwrap_or(true));
        for a in input["onAlive"].as_array().expect("onAlive") {
            if int(&a["pid"]) == i64::from(e.pid) && int(&a["call"]) == n as i64 {
                act(a, &ctx);
            }
        }
        ans
    };
    let table = procs.clone();
    let mut procs_seam = move || Some(table.clone());
    let lookup = |e: &Entry| Lookup {
        gone: false,
        child_start: ctx.created.get(&e.pid).copied(),
        parent: parent_of(input, e.pid),
    };
    let mut registry =
        |d: &Path| read_registry(d, &mut RegistryCache::default(), fl).unwrap_or_default();
    let sleeps = Cell::new(0usize);
    let mut sleep = |_ms: u32| {
        sleeps.set(sleeps.get() + 1);
        for a in input["onSleep"].as_array().expect("onSleep") {
            if int(&a["step"]) == sleeps.get() as i64 {
                act(a, &ctx);
            }
        }
    };
    let mut stop_seam = |e: &Entry| -> String {
        text(
            input["stop"]
                .get(e.pid.to_string())
                .unwrap_or(&input["stopDefault"]),
        )
        .to_string()
    };
    let mut kill = |pid: i32| -> bool { panic!("kill({pid}): ChatStopSeam stands in for it") };
    let mut before_end = || {};
    let log: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let mut log_seam = |t: &str| log.borrow_mut().push(t.to_string());
    let host_t = host_table(input);
    let mut note = |host: i32, start: Option<Instant>| {
        add_idle_ended(
            &dir,
            &ctx.sid,
            host,
            start,
            now,
            &mut |pids: &[i32]| -> HostStarts {
                host_t
                    .iter()
                    .filter(|(p, _)| pids.contains(p))
                    .map(|(p, s)| (*p, *s))
                    .collect()
            },
        );
    };
    let now_seam = move || now;
    let alive_seam: Option<&dyn Fn(&Entry) -> bool> = if input["alive"].is_null() {
        None
    } else {
        Some(&alive_seam)
    };
    let user_home = PathBuf::new();
    let mut seams = FreshSeams {
        stop: StopSeams {
            procs: &mut procs_seam,
            lookup: Some(&lookup),
            alive_seam,
            alive: &alive,
            machine: &ctx.machine,
            registry: &mut registry,
            sleep: &mut sleep,
            stop: Some(&mut stop_seam),
            kill: &mut kill,
            before_end: &mut before_end,
            log: &mut log_seam,
            note: &mut note,
            is_windows: true,
        },
        now: &now_seam,
        env_home: &env,
        user_home: &user_home,
    };

    let button = text(&input["via"]) == "button";
    let transcript = if text(&input["runTranscript"]) == "file" {
        input["files"]
            .as_array()
            .expect("files")
            .iter()
            .find(|f| {
                let name = text(&f["name"]);
                name.is_empty() || name == format!("{}.jsonl", ctx.sid)
            })
            .map(|f| ctx.file_path(f).to_string_lossy().into_owned())
    } else {
        None
    };
    let handover: Vec<i32> = input["handoverPids"]
        .as_array()
        .expect("handoverPids")
        .iter()
        .map(|v| int(v) as i32)
        .collect();
    let started_before = input["startedBefore"]
        .as_str()
        .map(|t| parse_stamp_in(t, fl, zone).unwrap_or_else(|| panic!("a startedBefore, not {t}")));
    let cfg_s = cfg.to_string_lossy().into_owned();
    let ask = FreshAsk {
        via: if button { Via::Button } else { Via::Run },
        sid: &ctx.sid,
        cwd: &cwd,
        title: text(&input["title"]),
        config_dir: &cfg_s,
        transcript: if button { None } else { transcript.as_deref() },
        seconds: if button { 60 } else { int(&input["seconds"]) },
        away: input["away"].as_bool(),
        auto: input["auto"].as_bool() == Some(true),
        handover_pids: &handover,
        job_id: text(&input["jobId"]),
        judge_only: button && input["judgeOnly"].as_bool() == Some(true),
        grace_seconds: if button {
            int(&input["grace"]) as u32
        } else {
            0
        },
        host_pid: if button {
            int(&input["hostPid"]) as i32
        } else {
            0
        },
        started_before: if button { started_before } else { None },
    };
    let r = if button {
        show_it(&p, &ask, &mut seams, fl, zone)
    } else {
        after_run(&p, &ask, &live_of(input), &mut seams, fl, zone)
    }
    .unwrap_or_else(|e| panic!("'{}' ({fl:?}): {e}", case.name));

    let idle_ended = fs::read(dir.join("idle-ended.json"))
        .ok()
        .map(|b| String::from_utf8(b).expect("UTF-8"));
    json!({
        "result": {
            "outcome": r.outcome,
            "exitCode": r.exit_code,
            "busy": r.busy,
            "oldProcess": r.old_process.word(),
            "hostPids": r.host_pids,
            "stopped": r.stopped,
            "judgedOnly": r.judged_only,
        },
        "verdict": verdict_json(&r),
        "sleeps": sleeps.get(),
        "log": mask_log(&log.borrow()),
        "request": read_request(&ctx),
        "idleEnded": idle_ended,
    })
}

#[test]
fn show_fresh_matches_powershell() {
    let mut r = common::Report::new("show-fresh");
    for (n, case) in common::load("show-fresh").iter().enumerate() {
        for fl in case.flavours() {
            let got = answer(case, n, fl);
            // the idle-ended text is Windows PowerShell's under both;
            // so is the carried `earlier` of a request: pwsh 7 turns the
            // ISO text of a prior request's `at` into a date on the way in
            // and writes it back shorter, the Rust carry keeps the text
            let want = case.expect(fl);
            let desk = case.expect(Flavour::Desktop);
            let differs = |k: &str| match k {
                "earlier" => want["request"].get("earlier") != desk["request"].get("earlier"),
                _ => want.get(k) != desk.get(k),
            };
            if fl == Flavour::Core && (differs("idleEnded") || differs("earlier")) {
                let mut w = want.clone();
                w["idleEnded"] = desk["idleEnded"].clone();
                if let Some(e) = desk["request"].get("earlier") {
                    w["request"]["earlier"] = e.clone();
                }
                if common::same(&w, &got) {
                    r.pass();
                } else {
                    r.fail(case, fl, format!("want {w}\n    got  {got}"));
                }
                continue;
            }
            r.check(case, fl, &got);
        }
    }
    r.finish();
}
