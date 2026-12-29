//! native/vectors/index-sync.json:
//! [index::sync_ask], the Rust writer of data/chat-index.csv, against
//! Sync-ChatIndex under both flavours. Each case's transcripts, thread names,
//! index seed and tombstones are written again here, as the generator wrote
//! them, with their write times set, over a folder of the case's own; every
//! step is one sync, and what it leaves is compared whole: the rows
//! Get-ChatIndex reads from the file ([read_index] here), the file's text
//! (so the bytes Rust writes are the bytes Save-ChatIndex writes, which
//! PowerShell then reads as the same rows), data/rewritten.txt, the files left
//! on disk and how many were read, written and taken.
//!
//! pwsh 7's Export-Csv -Encoding UTF8 writes no byte-order mark, and the Rust
//! writer is Windows PowerShell 5.1's: under Core a file this run wrote is
//! compared without the mark.
//!
//! A `read` case is Get-ChatIndex over a file as written.

mod common;

#[path = "../../../crates/chatq-core/tests/common/agydb.rs"]
mod agydb;

use chatq_core::culture::Culture;
use chatq_core::live::index::{IndexRow, read_index};
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::index::{Ask, Homes, Provider, sync_ask};
use chatq_overlay_collect::types::Env;
use chrono::{DateTime, FixedOffset, Utc};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

const BOM: char = '\u{FEFF}';

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(true)
}

fn zone(z: &Value) -> Zone {
    let m = z["utcOffsetMinutes"].as_i64().expect("minutes") as i32;
    Zone::Fixed(FixedOffset::east_opt(m * 60).expect("an offset"))
}

/// A case's folder, and what stands for it in the vector: {D}, with the
/// drive letter upper case as the generator's folder has it, whatever case
/// the folder came in.
struct Names {
    up: String,
    low: String,
}

impl Names {
    fn new(data: &Path) -> Names {
        let (up, low) = common::two_cases(&common::native(&data.to_string_lossy()));
        Names { up, low }
    }

    /// Convert-NvIdxBack
    fn back(&self, t: &str) -> String {
        common::vector_paths(t.replace(&self.up, "{D}").replace(&self.low, "{D}"))
    }

    fn back_opt(&self, t: &Option<String>) -> Value {
        match t {
            Some(t) => json!(self.back(t)),
            None => Value::Null,
        }
    }
}

/// One case's folder and the files it has written, by key.
struct World {
    data: PathBuf,
    names: Names,
    files: BTreeMap<String, PathBuf>,
    /// the index file is one this run's writer made, not a seed
    ours: bool,
}

impl World {
    /// Expand-NvIdxText; `json` doubles the backslashes, as a line of a
    /// transcript holds them. {size:k} and {ticks:k} are the file k's length
    /// and write time in ticks.
    fn expand(&self, t: &str, json: bool) -> String {
        let d = if json {
            self.names.up.replace('\\', "\\\\")
        } else {
            self.names.up.clone()
        };
        let t = common::native_template(t, json).replace("{D}", &d);
        let re = Regex::new(r"\{(size|ticks):([A-Za-z0-9_-]+)\}").expect("a pattern");
        re.replace_all(&t, |c: &regex::Captures| {
            let p = self
                .files
                .get(&c[2])
                .unwrap_or_else(|| panic!("no file {}", &c[2]));
            let m = fs::metadata(p).expect("the file");
            if &c[1] == "size" {
                m.len().to_string()
            } else {
                ticks(p).to_string()
            }
        })
        .into_owned()
    }
}

/// `LastWriteTimeUtc.Ticks`
fn ticks(p: &Path) -> i64 {
    let d = fs::metadata(p)
        .and_then(|m| m.modified())
        .expect("a write time")
        .duration_since(UNIX_EPOCH)
        .expect("after 1970");
    (d.as_nanos() / 100) as i64 + 621_355_968_000_000_000
}

fn set_mtime(p: &Path, at: &str) {
    let t = DateTime::parse_from_rfc3339(at).unwrap_or_else(|e| panic!("{at}: {e}"));
    let secs = u64::try_from(t.timestamp()).expect("after 1970");
    fs::OpenOptions::new()
        .write(true)
        .open(p)
        .expect("the file")
        .set_modified(UNIX_EPOCH + Duration::new(secs, t.timestamp_subsec_nanos()))
        .expect("set the write time");
}

fn line(l: &Value, w: &World) -> String {
    match l {
        Value::String(t) => w.expand(t, true),
        _ => {
            let c = l["count"].as_u64().unwrap_or(0) as usize;
            format!(
                "{}{}{}",
                s(&l["head"]),
                s(&l["repeat"]).repeat(c),
                s(&l["tail"])
            )
        }
    }
}

/// Write-NvIdxFile
fn write_file(w: &mut World, f: &Value) {
    let mut dir = match s(&f["p"]) {
        "claude" => w.data.join("claude").join("projects"),
        "codex" => w.data.join("codex").join("sessions"),
        // gemini and copilot: under the home itself
        p @ ("gemini" | "copilot") => w.data.join(p),
        p => panic!("no home {p}"),
    };
    for seg in s(&f["dir"]).split('/').filter(|x| !x.is_empty()) {
        dir.push(seg);
    }
    fs::create_dir_all(&dir).expect("a folder");
    let ext = f.get("ext").and_then(Value::as_str).unwrap_or(".jsonl");
    let p = dir.join(format!("{}{ext}", s(&f["name"])));
    let eol = f.get("eol").and_then(Value::as_str).unwrap_or("\n");
    let lines: Vec<String> = f["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| line(l, w))
        .collect();
    let text = lines.join(eol) + eol;
    let bytes: Vec<u8> = if f.get("enc").and_then(Value::as_str) == Some("utf16le") {
        let mut b = vec![0xFF, 0xFE];
        b.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        b
    } else {
        let mut b = Vec::new();
        if flag(f, "bom") {
            b.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        b.extend_from_slice(text.as_bytes());
        b
    };
    fs::write(&p, bytes).expect("a transcript");
    set_mtime(&p, s(&f["mtime"]));
    if let Some(side) = f.get("sidecar").and_then(Value::as_str) {
        let sd = dir.join(s(&f["name"]));
        fs::create_dir_all(&sd).expect("a sidecar folder");
        fs::write(sd.join("custom-title.json"), side).expect("a sidecar");
    }
    w.files.insert(s(&f["k"]).to_string(), p);
}

/// Write-NvIdxText: `{text, bom}`, with {D}, {size:k} and {ticks:k} put in.
fn write_text(path: &Path, spec: &Value, w: &World) {
    let mut bytes = Vec::new();
    if flag(spec, "bom") {
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    bytes.extend_from_slice(w.expand(s(&spec["text"]), false).as_bytes());
    fs::write(path, bytes).expect("a text file");
}

fn rows_json(rows: &[IndexRow], names: &Names) -> Value {
    Value::Array(
        rows.iter()
            .map(|r| {
                json!({
                    "provider": r.provider, "path": names.back(&r.path), "size": r.size,
                    "mtime": r.mtime, "id": r.id, "title": r.title, "titled": r.titled,
                    "group": r.group, "cwd": names.back_opt(&r.cwd), "noCwd": r.no_cwd,
                    "hidden": r.hidden, "when": r.when, "first": r.first, "last": r.last,
                })
            })
            .collect(),
    )
}

fn read_rows(index: &Path, fl: Flavour) -> Vec<IndexRow> {
    fs::read(index)
        .ok()
        .and_then(|b| read_index(&b, fl))
        .unwrap_or_default()
}

fn text_of(p: &Path, names: &Names, strip: bool) -> Value {
    match fs::read(p) {
        Err(_) => Value::Null,
        Ok(b) => {
            let t = String::from_utf8_lossy(&b).into_owned();
            let t = if strip {
                t.strip_prefix(BOM).unwrap_or(&t).to_string()
            } else {
                t
            };
            json!(names.back(&t))
        }
    }
}

fn fresh_dir(n: usize, fl: Flavour) -> PathBuf {
    // by number, the drive letter upper case, as the generator's folder has it
    let base = env!("CARGO_TARGET_TMPDIR");
    let mut at = base.chars();
    let first = at.next().expect("a path").to_ascii_uppercase();
    let d = PathBuf::from(common::native(&format!("{first}{}", at.as_str())))
        .join("index-sync")
        .join(format!("{}-{n}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).expect("clear the case's folder");
    }
    fs::create_dir_all(&d).expect("the case's folder");
    d
}

/// A step's `providers` and `force`: claude, codex and no -Force where absent.
fn ask_of(st: &Value) -> Ask {
    let mut ask = Ask {
        force: flag(st, "force"),
        ..Ask::default()
    };
    if let Some(names) = st.get("providers").and_then(Value::as_array) {
        ask.names = names
            .iter()
            .map(|n| match s(n) {
                "antigravity" => Provider::Antigravity,
                "claude" => Provider::Claude,
                "codex" => Provider::Codex,
                "copilotcli" => Provider::CopilotCli,
                "gemini" => Provider::Gemini,
                n => panic!("no provider {n}"),
            })
            .collect();
    }
    ask
}

/// Write-NvIddDb: `n` names the folder the database is built in.
fn write_db(w: &World, d: &Value, n: usize) {
    let store = w.data.join("gemini").join(s(&d["store"]));
    fs::create_dir_all(&store).expect("a store");
    let db = store.join("conversation_summaries.db");
    if let Some(text) = d.get("text").and_then(Value::as_str) {
        fs::write(&db, text).expect("a file");
    } else {
        let built = w.data.join(format!("db-{n}"));
        let _ = fs::remove_dir_all(&built);
        agydb::make_db(&built, &store, d);
    }
    set_mtime(&db, s(&d["mtime"]));
    let wal = store.join("conversation_summaries.db-wal");
    if wal.exists() {
        set_mtime(&wal, s(d.get("walMtime").unwrap_or(&d["mtime"])));
    }
}

/// One step: its files and seeds written, one sync, what it left read back.
fn step(
    w: &mut World,
    st: &Value,
    env: &Env,
    now: DateTime<Utc>,
    fl: Flavour,
    fail: &mut Vec<String>,
) -> Value {
    let (index, tomb) = (w.data.join("chat-index.csv"), w.data.join("rewritten.txt"));
    for k in st["remove"].as_array().into_iter().flatten() {
        let p = w.files.get(s(k)).expect("a file to remove").clone();
        fs::remove_file(p).expect("remove");
    }
    for d in st["dirs"].as_array().into_iter().flatten() {
        let p = s(d).split('/').fold(w.data.clone(), |p, seg| p.join(seg));
        fs::create_dir_all(p).expect("a folder");
    }
    for f in st["files"].as_array().into_iter().flatten() {
        write_file(w, f);
    }
    for (n, d) in st["dbs"].as_array().into_iter().flatten().enumerate() {
        write_db(w, d, n);
    }
    if let Some(n) = st.get("names") {
        write_text(&w.data.join("codex").join("session_index.jsonl"), n, w);
    }
    if let Some(i) = st.get("index") {
        write_text(&index, i, w);
        w.ours = false;
    }
    if let Some(t) = st.get("tomb") {
        fs::write(&tomb, w.expand(s(t), false).as_bytes()).expect("a tomb file");
    }
    let homes = Homes {
        claude: w.data.join("claude"),
        codex: w.data.join("codex"),
        gemini: w.data.join("gemini"),
        copilot: w.data.join("copilot"),
        code_user: w.data.join("code-user"),
    };
    let out = sync_ask(&w.data, &homes, env, now, &ask_of(st));
    if let Some(e) = &out.save_error {
        fail.push(format!("the save failed: {e}"));
    }
    let rows = read_rows(&index, fl);
    let left = fs::read_dir(&w.data)
        .expect("the case's folder")
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with("agy-"));
    if left {
        fail.push("a data/agy-* folder is left".to_string());
    }
    // a file this run wrote carries the mark Windows PowerShell 5.1's writes
    w.ours |= out.wrote;
    let strip = fl == Flavour::Core && w.ours;
    let alive: Vec<&String> = w
        .files
        .iter()
        .filter(|(_, p)| p.exists())
        .map(|(k, _)| k)
        .collect();
    json!({
        "fresh": out.fresh, "wrote": out.wrote, "took": out.took,
        "rows": rows_json(&rows, &w.names),
        "csv": text_of(&index, &w.names, strip),
        "tomb": text_of(&tomb, &w.names, false),
        "alive": alive,
    })
}

fn sync_case(case: &common::Case, fl: Flavour, n: usize, fail: &mut Vec<String>) -> Value {
    let data = fresh_dir(n, fl);
    let mut w = World {
        names: Names::new(&data),
        data,
        files: BTreeMap::new(),
        ours: false,
    };
    fs::create_dir_all(w.data.join("claude")).expect("a claude home");
    fs::create_dir_all(w.data.join("codex")).expect("a codex home");
    let env = Env {
        fl,
        zone: zone(&case.input["zone"]),
        culture: Culture::invariant(),
        claude_home: w.data.join("claude"),
        codex_home: w.data.join("codex"),
        copilot_home: w.data.join("copilot"),
        user_home: w.data.clone(),
    };
    let now = DateTime::parse_from_rfc3339(s(&case.input["now"]))
        .expect("the clock")
        .with_timezone(&Utc);
    let passes: Vec<Value> = case.input["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .map(|st| step(&mut w, st, &env, now, fl, fail))
        .collect();
    json!({ "passes": passes })
}

fn read_case(case: &common::Case, fl: Flavour, n: usize) -> Value {
    let data = fresh_dir(n, fl);
    let w = World {
        names: Names::new(&data),
        data,
        files: BTreeMap::new(),
        ours: false,
    };
    let index = w.data.join("chat-index.csv");
    write_text(&index, &case.input["index"], &w);
    json!({ "rows": rows_json(&read_rows(&index, fl), &w.names) })
}

/// The other way round: the file text each of PowerShell's passes left
/// (what Save-ChatIndex wrote, or the seed it kept) is read by
/// [read_index] into the rows PowerShell's Get-ChatIndex read from it.
fn read_what_powershell_wrote(rep: &mut common::Report, case: &common::Case, fl: Flavour) {
    let names = Names {
        up: "{D}".into(),
        low: "{D}".into(),
    };
    for (i, pass) in case.expect(fl)["passes"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some(text) = pass["csv"].as_str() else {
            continue;
        };
        let rows = read_index(text.as_bytes(), fl).unwrap_or_default();
        let got = rows_json(&rows, &names);
        if common::same(&pass["rows"], &got) {
            rep.pass();
        } else {
            rep.fail(
                case,
                fl,
                format!(
                    "pass {i}: PowerShell's file reads as\n    want {}\n    got  {got}",
                    pass["rows"]
                ),
            );
        }
    }
}

#[test]
fn index_sync_matches_powershell() {
    let cases = common::load("index-sync");
    let mut rep = common::Report::new("index-sync");
    for (n, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            let mut fail = Vec::new();
            let got = match s(&case.input["kind"]) {
                "sync" => sync_case(case, fl, n, &mut fail),
                "read" => read_case(case, fl, n),
                k => panic!("case '{}': kind {k}", case.name),
            };
            for why in fail {
                rep.fail(case, fl, why);
            }
            rep.check(case, fl, &got);
            if s(&case.input["kind"]) == "sync" {
                read_what_powershell_wrote(&mut rep, case, fl);
            }
        }
    }
    rep.finish();
}

/// The harnesses' own rewrite, held on Windows too: a separator under a
/// root's stand-in turns, an escape and the text around it do not.
#[test]
fn a_stand_ins_path_changes_separators_and_nothing_else() {
    let line = r#"{"cwd":"{D}\\proj\\a b","t":"x\ny"} C:\keep"#;
    assert_eq!(
        common::swap_seps(line, r"\\", "/"),
        r#"{"cwd":"{D}/proj/a b","t":"x\ny"} C:\keep"#
    );
    let raw = r"{d}\claude\projects\{G}\x.jsonl, C:\keep";
    let posix = common::swap_seps(raw, r"\", "/");
    assert_eq!(posix, r"{d}/claude/projects/{G}/x.jsonl, C:\keep");
    assert_eq!(common::swap_seps(&posix, "/", r"\"), raw);
}
