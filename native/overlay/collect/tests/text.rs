//! native/vectors/overlay-text.json: what each open chat said last, as
//! tail.rs and text.rs read it, against Find-ChatTailRecords, the line
//! readers and Update-ChatOverlayText (tests/vectors/overlay-text.ps1).

mod common;

use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::tail;
use chatq_overlay_collect::text::{self, Open};
use chatq_overlay_collect::types::{Entry, Env, OpenTab, Pass, TailRecords, TextEntry, TextState};
use chrono::{DateTime, FixedOffset};
use common::{Case, Report, hex, load};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

fn n(v: &Value) -> u64 {
    v.as_u64().unwrap_or_else(|| panic!("a count, not {v}"))
}

fn has<'v>(v: &'v Value, k: &str) -> Option<&'v Value> {
    v.get(k).filter(|x| !x.is_null())
}

fn utc(t: &str) -> Instant {
    DateTime::parse_from_rfc3339(t)
        .unwrap_or_else(|e| panic!("{t}: {e}"))
        .to_utc()
}

/// Korea Standard Time, or the DST change the case names.
fn zone(input: &Value) -> Zone {
    match has(input, "zone") {
        None => Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
        Some(z) => {
            let off = |k: &str| FixedOffset::east_opt(z[k].as_i64().unwrap() as i32 * 60).unwrap();
            Zone::Change {
                at: utc(s(&z["at"])),
                before: off("before"),
                after: off("after"),
            }
        }
    }
}

fn env(fl: Flavour, zone: Zone, home: &Path) -> Env {
    Env {
        fl,
        zone,
        culture: Culture::invariant(),
        claude_home: home.to_path_buf(),
        codex_home: home.to_path_buf(),
        copilot_home: PathBuf::new(),
        user_home: home.to_path_buf(),
    }
}

/// Get-NvOverlayTextBytes: a recipe's bytes.
fn bytes(items: &Value, eol: &str) -> Vec<u8> {
    let eol = if eol.is_empty() { "\n" } else { eol };
    let mut b = Vec::new();
    for it in items
        .as_array()
        .unwrap_or_else(|| panic!("a recipe, not {items}"))
    {
        if let Some(l) = it.as_str() {
            b.extend_from_slice(l.as_bytes());
            b.extend_from_slice(eol.as_bytes());
        } else if let Some(h) = has(it, "hex") {
            b.extend(hex(s(h)));
        } else if let Some(o) = has(it, "open") {
            b.extend_from_slice(s(o).as_bytes());
        } else if let Some(p) = has(it, "pad") {
            let y = "y".repeat(n(p) as usize);
            b.extend_from_slice(
                format!(
                    r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","content":"{y}"}}]}}}}{eol}"#
                )
                .as_bytes(),
            );
        } else if let Some(k) = has(it, "repeat") {
            for _ in 0..n(k) {
                b.extend_from_slice(s(&it["line"]).as_bytes());
                b.extend_from_slice(eol.as_bytes());
            }
        } else if let Some(f) = has(it, "fill") {
            let z = "z".repeat(n(f) as usize);
            let m = has(it, "mode").map_or(String::new(), |m| {
                format!(r#","permissionMode":"{}""#, s(m))
            });
            b.extend_from_slice(format!(r#"{{"type":"system","pad":"{z}"{m}}}{eol}"#).as_bytes());
        } else {
            panic!("an item of no known kind: {it}");
        }
    }
    b
}

/// A fresh folder for one case and flavour, under the target's temp dir.
fn scratch(case: &Case, fl: Flavour) -> PathBuf {
    let name: String = case
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-text")
        .join(format!("{name}-{}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    fs::create_dir_all(&d).unwrap();
    d
}

fn records(r: &TailRecords) -> Value {
    json!({
        "prompt": r.prompt, "promptKind": r.prompt_kind.map(|k| k.as_str()), "last": r.last,
        "after": r.after, "userAt": r.user_at, "commandAt": r.command_at, "pending": r.pending,
        "settled": r.settled, "activeAt": r.active_at, "aiTitle": r.ai_title,
        "customTitle": r.custom_title, "mode": r.mode, "length": r.length,
        "lineEnd": r.line_end, "scanned": r.scanned
    })
}

fn tail_case(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    let dir = scratch(case, fl);
    let p = dir.join("t.jsonl");
    if !has(i, "missing").is_some_and(|m| m.as_bool() == Some(true)) {
        let eol = has(i, "eol").map_or("", s);
        fs::write(&p, bytes(&i["lines"], eol)).unwrap();
    }
    let e = env(fl, zone(i), &dir);
    let r = tail::find_tail_records(
        &p,
        n(&i["from"]),
        n(&i["budget"]),
        i["mode"] == json!(true),
        &e,
    )
    .unwrap_or_else(|x| panic!("{}: {x}", case.name));
    records(&r)
}

fn line_case(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    let t = s(&i["text"]);
    let z = zone(i);
    match s(&i["fn"]) {
        "prompt" => json!(tail::read_claude_prompt_in(t, fl, z)),
        "slash" => json!(tail::read_slash_command_in(t, fl, z)),
        "noise" => json!(tail::is_noise_in(t, fl)),
        "slug" => json!(text::slug_in(t, fl)),
        "lastStamp" => json!(tail::last_stamp(t, z)),
        "lastMode" => json!(tail::last_mode(t)),
        "lineStamp" => {
            let e = env(fl, z, Path::new("."));
            json!(tail::line_stamp(t, n(&i["at"]) as usize, &e))
        }
        "jsonLines" => json!(tail::json_lines_in(
            t,
            s(&i["marker"]),
            n(&i["count"]) as usize,
            fl
        )),
        f => panic!("no line fn {f}"),
    }
}

fn set_mtime(p: &Path, at: Instant) {
    let f = fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(at.into()).unwrap();
}

fn update_case(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    let dir = scratch(case, fl);
    let home = dir.join("home");
    fs::create_dir_all(home.join("projects")).unwrap();
    let sid = s(&i["sid"]);
    let cwd = s(&i["cwd"]);
    let z = zone(i);
    let e = env(fl, z, &home);
    let mut st = TextState::default();
    let mut clock = utc(s(&i["clock"]));
    let mut file: Option<PathBuf> = None;
    let mut out = Vec::new();
    for step in i["steps"].as_array().unwrap() {
        match s(&step["op"]) {
            "write" => {
                let folder =
                    has(step, "dir").map_or_else(|| text::slug_in(cwd, fl), |d| s(d).to_string());
                let fd = home.join("projects").join(folder);
                fs::create_dir_all(&fd).unwrap();
                let f = fd.join(format!("{sid}.jsonl"));
                fs::write(&f, bytes(&step["lines"], has(step, "eol").map_or("", s))).unwrap();
                set_mtime(&f, clock);
                file = Some(f);
            }
            "append" => {
                let f = file.as_ref().unwrap();
                let mut h = fs::OpenOptions::new().append(true).open(f).unwrap();
                h.write_all(&bytes(&step["lines"], "")).unwrap();
                drop(h);
                set_mtime(f, clock);
            }
            "delete" => fs::remove_file(file.as_ref().unwrap()).unwrap(),
            "sidecar" => {
                let sd = file.as_ref().unwrap().parent().unwrap().join(sid);
                fs::create_dir_all(&sd).unwrap();
                let b = has(step, "hex")
                    .map_or_else(|| s(&step["text"]).as_bytes().to_vec(), |h| hex(s(h)));
                fs::write(sd.join("custom-title.json"), b).unwrap();
            }
            "clock" => clock = utc(s(&step["at"])),
            "update" => {
                let tab = has(step, "tab").is_some_and(|t| t.as_bool() == Some(true));
                let o = Open {
                    sid,
                    cwd,
                    status: if tab {
                        None
                    } else {
                        has(step, "status").map(s)
                    },
                };
                let r = text::update_text(&mut st, &home, &o, z.wall(clock), &e);
                let t = st.text.get(sid).unwrap();
                let path = t.path.as_ref().map(|p| {
                    p.strip_prefix(&home)
                        .unwrap_or_else(|_| panic!("{} is not under home", p.display()))
                        .to_string_lossy()
                        .replace('\\', "/")
                });
                let mut v = json!({
                    "path": path, "len": t.len, "lineEnd": t.line_end, "prompt": t.prompt,
                    "promptKind": t.prompt_kind.map(|k| k.as_str()), "last": t.last,
                    "commandAt": t.command_at, "pending": t.pending, "aiTitle": t.ai_title,
                    "customTitle": t.custom_title, "sidecar": t.sidecar, "first": t.first,
                    "mtime": t.mtime.map(|m| m.timestamp_millis()), "typedAt": t.typed_at,
                    "mode": t.mode, "activeAt": t.active_at,
                    "missing": st.missing.get(sid).is_some()
                });
                if r.is_err() {
                    v["error"] = json!(true);
                }
                out.push(v);
            }
            op => panic!("no step {op}"),
        }
    }
    Value::Array(out)
}

/// Find-ChatOverlayTranscript over a made home: the path under it, or null.
fn find_case(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    let home = make_home(i, &scratch(case, fl), fl);
    match text::find_transcript_in(&home, s(&i["cwd"]), s(&i["sid"]), fl) {
        Some(p) => json!(
            p.strip_prefix(&home)
                .unwrap_or_else(|_| panic!("{} is not under home", p.display()))
                .to_string_lossy()
                .replace('\\', "/")
        ),
        None => Value::Null,
    }
}

/// Find-ChatTranscriptPath over the case's home and the index its rows
/// make: the answer is under the case's folder, as an index row may name
/// one outside the home.
fn findpath_case(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    let dir = scratch(case, fl);
    let home = make_home(i, &dir, fl);
    let (sid, cwd) = (s(&i["sid"]), s(&i["cwd"]));
    let q = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
    let mut csv = String::from(
        "\"Provider\",\"Path\",\"Size\",\"Mtime\",\"Id\",\"Title\",\"Titled\",\"Group\",\"Hidden\",\"When\",\"First\",\"Last\",\"Cwd\",\"NoCwd\"\r\n",
    );
    for r in i["index"].as_array().unwrap() {
        let base = if has(r, "at").is_some_and(|a| s(a) == "home") {
            home.join("projects")
        } else {
            dir.join("out")
        };
        let fd = base.join(s(&r["dir"]));
        let path = fd.join(format!("{sid}.jsonl"));
        if !has(r, "absent").is_some_and(|a| a.as_bool() == Some(true)) {
            fs::create_dir_all(&fd).unwrap();
            fs::write(&path, "{}").unwrap();
        }
        let group = match s(&r["group"]) {
            "@" => text::slug_in(cwd, fl),
            g => g.to_string(),
        };
        let provider = has(r, "provider").map_or("claude", s);
        let row_cwd = has(r, "rowCwd").map_or("", s);
        let path = path.to_string_lossy();
        let fields = [
            provider, &path, "1", "1", sid, "t", "t", &group, "False", "", "", "", row_cwd, "False",
        ];
        let line: Vec<String> = fields.iter().map(|f| q(f)).collect();
        csv.push_str(&format!("{}\r\n", line.join(",")));
    }
    fs::write(dir.join("chat-index.csv"), csv).unwrap();
    // `data` is the case's folder, which holds the index
    let mut p = Paths::new("");
    p.data = dir.to_string_lossy().into_owned();
    match text::find_chat_transcript_path(&p, &home, &home, cwd, sid, fl) {
        Some(f) => json!(
            f.strip_prefix(&dir)
                .unwrap_or_else(|_| panic!("{} is not under the case", f.display()))
                .to_string_lossy()
                .replace('\\', "/")
        ),
        None => Value::Null,
    }
}

/// The case's Claude home under `dir`, with what its `files` list made.
fn make_home(i: &Value, dir: &Path, fl: Flavour) -> PathBuf {
    let home = dir.join("home");
    let root = home.join("projects");
    let sid = s(&i["sid"]);
    let cwd = s(&i["cwd"]);
    if !has(i, "noProjects").is_some_and(|m| m.as_bool() == Some(true)) {
        fs::create_dir_all(&root).unwrap();
    }
    for f in i["files"].as_array().unwrap() {
        let d = s(&f["dir"]);
        let d = match d.strip_prefix('@') {
            Some("") => text::slug_in(cwd, fl),
            Some(other) => text::slug_in(other, fl),
            None => d.to_string(),
        };
        if has(f, "plain").is_some_and(|p| p.as_bool() == Some(true)) {
            fs::write(root.join(&d), "x").unwrap();
            continue;
        }
        let fd = root.join(&d);
        fs::create_dir_all(&fd).unwrap();
        let name = has(f, "name").map_or_else(|| format!("{sid}.jsonl"), |n| s(n).to_string());
        fs::write(fd.join(name), "{}").unwrap();
    }
    home
}

/// The cycle's text part as [text::plan_texts] and [text::prune_texts] do
/// it: each read (sid, cwd, Status), then the Text and Missing keys left.
fn refresh_case(case: &Case) -> Value {
    let i = &case.input;
    let list = |k: &str| i[k].as_array().cloned().unwrap_or_default();
    let live: Vec<Entry> = list("live")
        .iter()
        .map(|e| Entry {
            session_id: s(&e["sid"]).into(),
            cwd: s(&e["cwd"]).into(),
            status: s(&e["status"]).into(),
            updated_at: has(e, "updatedAt").cloned(),
            ..Entry::default()
        })
        .collect();
    let tabs: Vec<OpenTab> = list("tabs")
        .iter()
        .map(|t| OpenTab {
            session_id: s(&t["sid"]).into(),
            cwd: s(&t["cwd"]).into(),
            provider: t["provider"].as_str().unwrap_or_default().into(),
            ..OpenTab::default()
        })
        .collect();
    let mut st = TextState::default();
    for k in list("text") {
        st.text.insert(s(&k), TextEntry::default());
    }
    for k in list("missing") {
        st.missing.insert(s(&k), chrono::NaiveDateTime::default());
    }
    let mut pass = Pass::start(chrono::Utc::now(), Zone::Local);
    pass.fixed_elapsed = Some(n(&i["elapsed"]) as i64);
    let (reads, open) = text::plan_texts(&st, &live, &tabs, pass.past_slice());
    let reads: Vec<Value> = reads
        .iter()
        .map(|(o, _)| json!({ "sid": o.sid, "cwd": o.cwd, "status": o.status }))
        .collect();
    text::prune_texts(&mut st, &open);
    let sorted = |mut k: Vec<String>| {
        k.sort();
        k
    };
    json!({
        "reads": reads,
        "text": sorted(st.text.keys().map(str::to_string).collect()),
        "missing": sorted(st.missing.keys().map(str::to_string).collect()),
    })
}

#[test]
fn overlay_text_matches_powershell() {
    let mut rep = Report::new("overlay-text");
    for case in load("overlay-text") {
        for fl in case.flavours() {
            let got = match s(&case.input["kind"]) {
                "tail" => tail_case(&case, fl),
                "line" => line_case(&case, fl),
                "update" => update_case(&case, fl),
                "find" => find_case(&case, fl),
                "findpath" => findpath_case(&case, fl),
                "refresh" => refresh_case(&case),
                k => panic!("no kind {k}"),
            };
            rep.check(&case, fl, &got);
        }
    }
    rep.finish();
}
