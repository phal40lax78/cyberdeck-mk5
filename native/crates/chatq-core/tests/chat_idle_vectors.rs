//! native/vectors/chat-idle.json (tests/vectors/chat-idle.ps1):
//! [chat_idle] against Test-ChatIdle (src/chatrm.ps1), over a project the
//! case makes real: its index (data/chat-index.csv), its transcripts, the
//! Claude home's session registry and the live list, the answer `true`,
//! `false` or `null`.
//!
//! The case's own folder is the tool's data/ (as Enter-NvData makes it); the
//! Claude home is `h` in it, and `e` is the other home `envHome: "env"`
//! names (`CLAUDE_CONFIG_DIR`, which gives only `projects/<slug>`).
//! A `{D}` in a path is that folder. Both flavours answer every case.

mod common;

use chatq_core::live::chatidle::chat_idle;
use chatq_core::live::transcript::slug_in;
use chatq_core::live::types::Entry;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const SID: &str = "aaaaaaaa-1111-4111-8111-000000000001";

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

/// Where a file or an index row of `at` is: the generator's Get-NvIdleFolder.
struct Ctx {
    dir: PathBuf,
    cfg: PathBuf,
    env: PathBuf,
    slug: String,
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

    /// Get-NvIdlePath
    fn path(&self, f: &Value) -> PathBuf {
        let name = f["name"].as_str().filter(|n| !n.is_empty());
        let name = name.map_or_else(|| format!("{SID}.jsonl"), str::to_string);
        self.folder(f["at"].as_str().expect("an at")).join(name)
    }

    fn fill(&self, text: &str) -> String {
        text.replace("{D}", &self.dir.to_string_lossy())
    }
}

/// Write-NvIdleFiles
fn write_files(input: &Value, ctx: &Ctx) {
    for f in input["files"].as_array().expect("files") {
        let p = ctx.path(f);
        fs::create_dir_all(p.parent().expect("a folder")).expect("a project folder");
        let mut lines: Vec<String> = f["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .map(|l| l.as_str().expect("a line").to_string())
            .collect();
        let pad = f.get("pad").and_then(Value::as_u64).unwrap_or(0);
        if pad > 0 {
            let filler = format!(
                "{{\"type\":\"attachment\",\"note\":\"{}\"}}",
                "x".repeat(158)
            );
            let at = 1.min(lines.len());
            lines.splice(at..at, (0..pad).map(|_| filler.clone()));
        }
        let eol = if f.get("crlf").and_then(Value::as_bool) == Some(true) {
            "\r\n"
        } else {
            "\n"
        };
        let mut bytes = Vec::new();
        if f.get("bom").and_then(Value::as_bool) == Some(true) {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        for l in &lines {
            bytes.extend_from_slice(l.as_bytes());
            bytes.extend_from_slice(eol.as_bytes());
        }
        fs::write(&p, bytes).expect("a transcript");
        let mtime = SystemTime::from(instant(f["mtime"].as_str().expect("an mtime")));
        fs::File::options()
            .write(true)
            .open(&p)
            .expect("the transcript")
            .set_modified(mtime)
            .expect("its time");
    }
}

/// Write-NvIdleIndex: data/chat-index.csv as Export-Csv writes it.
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
        let group = match r["group"].as_str().expect("a group") {
            "@" => ctx.slug.clone(),
            g => g.to_string(),
        };
        let path = ctx.path(r);
        let cols = [
            "claude",
            &path.to_string_lossy(),
            "1",
            "1",
            SID,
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

/// Write-NvIdleRegistry: the Claude home's sessions/<pid>.json.
fn write_registry(input: &Value, ctx: &Ctx) {
    for e in input["registry"].as_array().expect("registry") {
        let d = ctx.cfg.join("sessions");
        fs::create_dir_all(&d).expect("sessions/");
        let pid = e["pid"].as_i64().expect("a pid");
        let mut o = json!({ "pid": pid, "sessionId": e["sid"] });
        if let Some(c) = e.get("cwd").and_then(Value::as_str) {
            o["cwd"] = json!(ctx.fill(c));
        }
        o["status"] = json!("idle");
        fs::write(d.join(format!("{pid}.json")), o.to_string()).expect("a registry entry");
    }
}

/// Get-NvIdleLive: no pid is running, so a start the entry does not give
/// is MinValue.
fn live_of(input: &Value, ctx: &Ctx) -> Vec<Entry> {
    let text = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).map(str::to_string);
    input["live"]
        .as_array()
        .expect("live")
        .iter()
        .map(|e| Entry {
            pid: e["pid"].as_i64().expect("a pid") as i32,
            session_id: text(e, "sid").expect("a sid"),
            status: text(e, "status").expect("a status"),
            kind: text(e, "kind").unwrap_or_default(),
            entrypoint: text(e, "entrypoint").unwrap_or_default(),
            started_at: e.get("startedAt").cloned(),
            cwd: text(e, "cwd").map(|c| ctx.fill(&c)).unwrap_or_default(),
            ..Entry::default()
        })
        .collect()
}

fn answer(case: &common::Case, n: usize, fl: Flavour) -> Value {
    let input = &case.input;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("chat_idle_vectors")
        .join(format!("c{n:03}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch folder");
    let cwd = input["cwd"]
        .as_str()
        .expect("a cwd")
        .replace("{D}", &dir.to_string_lossy());
    let cfg = dir.join("h");
    let env = if input["envHome"].as_str() == Some("env") {
        dir.join("e")
    } else {
        cfg.clone()
    };
    let ctx = Ctx {
        dir: dir.clone(),
        cfg: cfg.clone(),
        env: env.clone(),
        slug: slug_in(&cwd, fl),
    };
    write_files(input, &ctx);
    write_index(input, &ctx);
    write_registry(input, &ctx);
    let live = live_of(input, &ctx);
    let except = input.get("except").filter(|e| !e.is_null()).map(|e| {
        let p = ctx.path(e).to_string_lossy().into_owned();
        if e.get("upper").and_then(Value::as_bool) == Some(true) {
            p.to_uppercase()
        } else {
            p
        }
    });
    let mut p = Paths::new(&dir.to_string_lossy());
    p.data = dir.to_string_lossy().into_owned();
    let idle = chat_idle(
        &p,
        &env,
        &cfg,
        &cwd,
        except.as_deref(),
        input["seconds"].as_i64().expect("seconds"),
        &live,
        &mut || Some(Vec::new()),
        instant(input["now"].as_str().expect("a now")),
        fl,
        zone_of(input["zone"].as_str().expect("a zone")),
    );
    json!({ "idle": idle })
}

#[test]
fn chat_idle_matches_powershell() {
    let mut r = common::Report::new("chat-idle");
    for (n, case) in common::load("chat-idle").iter().enumerate() {
        for fl in case.flavours() {
            r.check(case, fl, &answer(case, n, fl));
        }
    }
    r.finish();
}
