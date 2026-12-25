//! native/vectors/probe.json: the lane's probe as PowerShell answers it, the
//! sets chatq-core answers so far. set `blocks`: [blockscan]'s readers on a
//! home the case builds, file times set and the clock at 2026-10-15T09:00Z,
//! in India time, under both flavours; the answer is `Until`, `Type`,
//! `Source` and `At` of the block (`At` from the `_at` readers), none, or
//! `threw`. set `find`: [clifind::exe_pick]
//! over a folder tree the case builds, with the case's PATH, PATHEXT and
//! homes (Windows: the rows name `.exe` and `.cmd`). set `run`:
//! [probe::probe] over a scripted [ProbeIo] (the stream fixtures' lines, the
//! row's CLI and reply), under UTC, India and SA Pacific: the calls it makes
//! and all ten fields it returns, or the throw. set `livelimit`:
//! [probe::live_limit] on a recorded reply, in India time. set `limittext`:
//! [outcome::limit_text], which reads less than .NET does (native/SPEC.md 8 risk 3): a row marked
//! `grammar` gives PowerShell's instant, any other row none or PowerShell's
//! own instant. A row whose stub throws (`rpc.throw`) is not run: the native
//! session has no throw to give, it answers None. A set this runner does not
//! know fails.

mod common;

use chatq_core::blockscan::{self, Env};
#[cfg(windows)]
use chatq_core::clifind;
use chatq_core::outcome;
use chatq_core::probe::{self, Call, Pick, Probe, ProbeIo, Proc, Ran, Stopped};
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, NaiveTime, Utc};
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// `$script:NvProbeT0`
fn t0() -> Instant {
    DateTime::parse_from_rfc3339("2026-10-15T09:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// A fresh folder for a case, in the workspace's test-data like every other
/// test's.
fn case_dir(tag: &str, n: usize) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data")
        .join(format!("core-probe-vectors-{tag}-{n}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// A case's relative path under a folder, in the platform's separators as
/// `Join-Path` writes them.
fn under(root: &Path, rel: &str) -> PathBuf {
    root.join(if cfg!(windows) {
        rel.replace('/', "\\")
    } else {
        rel.to_string()
    })
}

fn blocks_case(name: &str, input: &Value, expect: &Value, fl: Flavour, n: usize) {
    let root = case_dir(&format!("blocks-{fl:?}"), n);
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    for f in input["files"].as_array().unwrap() {
        let p = under(&home, f["rel"].as_str().unwrap());
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, f["text"].as_str().unwrap()).unwrap();
        let age = f["ageSeconds"].as_f64().unwrap();
        let when = t0() - chrono::Duration::milliseconds((age * 1000.0) as i64);
        fs::OpenOptions::new()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(SystemTime::from(when))
            .unwrap();
    }
    let user = root.join("u");
    fs::create_dir_all(&user).unwrap();
    let env = Env {
        fl,
        zone: Zone::Fixed(FixedOffset::east_opt(330 * 60).unwrap()),
        user_home: &user,
    };
    let h = home.to_string_lossy();
    let got_at = if input["provider"] == "codex" {
        blockscan::codex_block_at(&h, t0(), &env)
    } else {
        blockscan::claude_block_at(&h, t0(), &env)
    };
    let got = if input["provider"] == "codex" {
        blockscan::codex_block(&h, t0(), &env)
    } else {
        blockscan::claude_block(&h, t0(), &env)
    };
    let who = format!("{name} under {fl:?}");
    // the plain reader is the `_at` one without the time
    assert_eq!(
        got.as_ref().map(|o| o.as_ref().map(|b| b.until)),
        got_at.as_ref().map(|o| o.as_ref().map(|b| Some(b.until))),
        "{who}: the plain reader and the `_at` one differ"
    );
    if expect["threw"] == true {
        assert!(got.is_err(), "{who}: it should throw, gave {got:?}");
        return;
    }
    let got = got.unwrap_or_else(|e| panic!("{who}: threw {e}"));
    match expect.get("result").filter(|r| !r.is_null()) {
        None => assert!(got.is_none(), "{who}: no block expected, got {got:?}"),
        Some(r) => {
            let b = got.unwrap_or_else(|| panic!("{who}: a block expected, got none"));
            assert_eq!(
                b.until,
                Some(instant(r["Until"].as_str().unwrap())),
                "{who}: Until"
            );
            assert_eq!(b.kind, r["Type"], "{who}: Type");
            assert_eq!(b.source, r["Source"], "{who}: Source");
            let a = got_at
                .unwrap_or_else(|e| panic!("{who}: threw {e}"))
                .unwrap_or_else(|| panic!("{who}: a block expected from the `_at` reader"));
            let want = r.get("At").filter(|v| !v.is_null());
            assert_eq!(
                a.at,
                want.map(|v| instant(v.as_str().unwrap())),
                "{who}: At"
            );
        }
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_block_readers_answer_as_powershell_does() {
    let mut n = 0;
    for (i, c) in common::load("probe").iter().enumerate() {
        match c.input["set"].as_str().unwrap() {
            "blocks" => {
                for fl in c.flavours() {
                    blocks_case(&c.name, &c.input, c.expect(fl), fl, i);
                }
                n += 1;
            }
            "find" | "run" | "livelimit" | "limittext" => {}
            other => panic!("{}: no probe set '{other}'", c.name),
        }
    }
    assert!(n > 0, "no blocks rows");
}

/// A path as the rows write it: forward slashes, the case's folder as `<root>`.
#[cfg(windows)]
fn masked(path: &str, root: &Path) -> String {
    let s = path.replace('\\', "/");
    let d = root.to_string_lossy().replace('\\', "/");
    let d = d.trim_end_matches('/');
    match s.get(..d.len()) {
        Some(p) if p.eq_ignore_ascii_case(d) => format!("<root>{}", &s[d.len()..]),
        _ => s,
    }
}

#[cfg(windows)]
fn find_case(c: &common::Case, n: usize) {
    let input = &c.input;
    let root = case_dir("find", n);
    for d in input["dirs"].as_array().unwrap() {
        fs::create_dir_all(under(&root, d.as_str().unwrap())).unwrap();
    }
    for f in input["files"].as_array().unwrap() {
        let p = under(&root, f.as_str().unwrap());
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "").unwrap();
    }
    let home = under(&root, input["profile"].as_str().unwrap());
    let claude_home = match input.get("configDir").and_then(Value::as_str) {
        Some(d) => under(&root, d),
        None => home.join(".claude"),
    };
    let dirs: Vec<PathBuf> = input["path"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| under(&root, d.as_str().unwrap()))
        .collect();
    let fill = |s: &str| s.replace("{root}", &root.to_string_lossy());
    let over = |k: &str| {
        input
            .get("override")
            .and_then(|o| o.get(k))
            .and_then(Value::as_str)
            .map(fill)
            .unwrap_or_default()
    };
    let env = clifind::Env {
        chatq_claude: over("CHATQ_CLAUDE"),
        chatq_codex: over("CHATQ_CODEX"),
        chatq_antigravity: over("CHATQ_ANTIGRAVITY"),
        chatq_copilotcli: over("CHATQ_COPILOTCLI"),
        home,
        claude_home,
        path: std::env::join_paths(&dirs).unwrap(),
        pathext: input
            .get("pathext")
            .and_then(Value::as_str)
            .unwrap_or(".COM;.EXE;.BAT;.CMD")
            .to_string(),
        windows: true,
    };
    let got = clifind::exe_pick(input["provider"].as_str().unwrap(), &env);
    let e = c.expect(Flavour::Desktop);
    assert!(
        c.same_for_both() || c.expect(Flavour::Core) == e,
        "{}: the editions differ",
        c.name
    );
    match (e["Path"].as_str(), &got) {
        (None, None) => {}
        (Some(path), Some(p)) => {
            assert_eq!(masked(&p.path, &root), path, "{}: Path", c.name);
            assert_eq!(Some(p.from), e["From"].as_str(), "{}: From", c.name);
        }
        _ => panic!("{}: expected {e}, got {got:?}", c.name),
    }
    let _ = fs::remove_dir_all(&root);
}

#[cfg(windows)]
#[test]
fn the_finder_picks_as_powershell_does() {
    let mut n = 0;
    for (i, c) in common::load("probe").iter().enumerate() {
        if c.input["set"] == "find" {
            find_case(c, i);
            n += 1;
        }
    }
    assert!(n > 0, "no find rows");
}

/// The row's zone: the offset the generator names.
fn zone_of(minutes: i64) -> Zone {
    Zone::Fixed(FixedOffset::east_opt(i32::try_from(minutes * 60).unwrap()).unwrap())
}

/// `Get-NvStreamStateFixture`: tests/fixtures/stream/<name>.jsonl as lines,
/// its placeholders filled with the values the generator fills.
fn fixture(name: &str) -> Vec<String> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/fixtures/stream")
        .join(format!("{name}.jsonl"));
    let text = fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("{{SESSION}}", "11111111-2222-4333-8444-555555555555")
        .replace("{{RESETS}}", "1790000000")
        .replace("{{LONG}}", &"z".repeat(400));
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// The world `Invoke-NvProbeRunVariant` stands in for the probe, writing the
/// calls as the rows do: the case's folder is `<root>`, the profile `<home>`.
struct Fake {
    zone: Zone,
    fl: Flavour,
    exe: Option<String>,
    rpc: Option<Value>,
    scripts: VecDeque<Value>,
    calls: Vec<Value>,
    log: Vec<String>,
}

impl ProbeIo for Fake {
    fn now(&mut self) -> Instant {
        t0()
    }
    fn zone(&self) -> Zone {
        self.zone
    }
    fn flavour(&self) -> Flavour {
        self.fl
    }
    fn find_exe(&mut self, provider: &str) -> Option<Pick> {
        self.calls
            .push(json!({ "op": "find", "provider": provider }));
        self.exe.clone().map(|path| Pick { path, from: "PATH" })
    }
    fn exists(&mut self, path: &str) -> bool {
        path == "<root>/cwd"
    }
    fn data_dir(&self) -> String {
        "<root>".into()
    }
    fn codex_home(&self, home: &str) -> String {
        if home.is_empty() {
            "<home>/.codex".into()
        } else {
            home.into()
        }
    }
    fn rate_limits(&mut self, codex_home: &str) -> Option<Value> {
        self.calls.push(json!({ "op": "rpc",
            "method": "account/rateLimits/read", "codexHome": codex_home, "timeoutSec": 10 }));
        self.rpc.clone()
    }
    fn run(&mut self, call: &Call) -> Result<Ran, String> {
        let env: Map<String, Value> = call
            .set_env
            .iter()
            .map(|(k, v)| (k.clone(), v.clone().map_or(Value::Null, Value::String)))
            .collect();
        self.calls
            .push(json!({ "op": "process", "exe": call.exe, "args": call.args,
            "workDir": call.work_dir, "setEnv": env, "stdin": call.stdin,
            "timeoutSec": call.timeout.as_secs() }));
        let p = self
            .scripts
            .pop_front()
            .expect("the code ran the CLI once more than the case says");
        if let Some(t) = p.get("throw").and_then(Value::as_str) {
            return Err(t.to_string());
        }
        let lines = match (p.get("fixture"), p.get("lines")) {
            (Some(f), _) => fixture(f.as_str().unwrap()),
            (None, Some(l)) => l
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect(),
            _ => Vec::new(),
        };
        Ok(Ran {
            lines,
            proc: Proc {
                exit_code: p.get("exitCode").and_then(Value::as_i64).unwrap_or(0) as i32,
                std_err: p.get("stderr").and_then(Value::as_str).unwrap_or("").into(),
                stopped: p.get("stopped").map(|s| {
                    assert_eq!(s, "timeout");
                    Stopped::Timeout
                }),
                pid: 4242,
            },
        })
    }
    fn log(&mut self, line: &str) {
        self.log.push(line.to_string());
    }
}

fn fake(zone: Zone, fl: Flavour) -> Fake {
    Fake {
        zone,
        fl,
        exe: None,
        rpc: None,
        scripts: VecDeque::new(),
        calls: Vec::new(),
        log: Vec::new(),
    }
}

/// The ten fields as a row writes them.
fn same_probe(got: &Probe, e: &Value, who: &str) {
    let flag = |k: &str| e[k].as_bool().unwrap_or_else(|| panic!("{who}: {k}"));
    let text = |k: &str| e[k].as_str().map(str::to_string);
    assert_eq!(got.allowed, flag("Allowed"), "{who}: Allowed");
    assert_eq!(got.limited, flag("Limited"), "{who}: Limited");
    assert_eq!(got.overloaded, flag("Overloaded"), "{who}: Overloaded");
    assert_eq!(got.auth, flag("Auth"), "{who}: Auth");
    assert_eq!(got.refused, flag("Refused"), "{who}: Refused");
    assert_eq!(got.no_turn, flag("NoTurn"), "{who}: NoTurn");
    assert_eq!(got.until, e["Until"].as_str().map(instant), "{who}: Until");
    assert_eq!(got.kind, text("Type"), "{who}: Type");
    assert_eq!(got.error, text("Error"), "{who}: Error");
    assert_eq!(got.detail, text("Detail"), "{who}: Detail");
}

fn run_case(c: &common::Case) {
    let input = &c.input;
    let mut job = Map::new();
    if let Some(p) = input.get("provider").filter(|p| !p.is_null()) {
        job.insert("provider".into(), p.clone());
    }
    let j = input.get("job");
    for k in ["model", "runModel", "home"] {
        if let Some(v) = j.and_then(|j| j.get(k)) {
            job.insert(k.into(), v.clone());
        }
    }
    if let Some(cwd) = j.and_then(|j| j.get("cwd")).and_then(Value::as_str) {
        let dir = if cwd == "real" { "cwd" } else { "nowhere" };
        job.insert("cwd".into(), json!(format!("<root>/{dir}")));
    }
    let job = Value::Object(job);
    for fl in c.flavours() {
        let want = c.expect(fl).as_array().expect("a list over the zones");
        assert_eq!(want.len(), 3, "{}: the zones", c.name);
        for z in want {
            let who = format!("{} under {fl:?} in {}", c.name, z["zone"]);
            let mut io = fake(zone_of(z["utcOffsetMinutes"].as_i64().unwrap()), fl);
            io.exe = input["exe"].as_str().map(str::to_string);
            io.rpc = input.get("rpc").and_then(|r| r.get("result")).cloned();
            io.scripts = input["runs"].as_array().unwrap().iter().cloned().collect();
            let got = probe::probe(&mut io, &job, false);
            assert!(
                common::same(&Value::Array(io.calls), &z["calls"]),
                "{who}: the calls"
            );
            if z["threw"] == true {
                assert!(got.is_err(), "{who}: it should throw, gave {got:?}");
            } else {
                let got = got.unwrap_or_else(|e| panic!("{who}: threw {e}"));
                same_probe(&got, &z["result"], &who);
            }
        }
    }
}

#[test]
fn the_probe_asks_and_answers_as_powershell_does() {
    let (mut n, mut stubbed) = (0, 0);
    for c in common::load("probe") {
        if c.input["set"] != "run" {
            continue;
        }
        // the app-server session answers None for whatever goes wrong, so
        // there is no throw of its own to give where PowerShell's stub throws
        if c.input.get("rpc").is_some_and(|r| r.get("throw").is_some()) {
            stubbed += 1;
            continue;
        }
        run_case(&c);
        n += 1;
    }
    assert!(n > 100, "{n} run rows");
    assert_eq!(stubbed, 1, "the rows whose stub throws");
}

#[test]
fn the_live_limit_answers_as_powershell_does() {
    let (mut n, mut stubbed) = (0, 0);
    for c in common::load("probe") {
        if c.input["set"] != "livelimit" {
            continue;
        }
        let rpc = c.input.get("rpc");
        if rpc.is_some_and(|r| r.get("throw").is_some()) {
            stubbed += 1;
            continue;
        }
        let reply = rpc.and_then(|r| r.get("result"));
        for fl in c.flavours() {
            let who = format!("{} under {fl:?}", c.name);
            let e = c.expect(fl);
            let got = probe::live_limit(reply, t0(), fl);
            if e["threw"] == true {
                assert!(got.is_err(), "{who}: it should throw, gave {got:?}");
                continue;
            }
            let got = got.unwrap_or_else(|m| panic!("{who}: threw {m}"));
            match (&e["result"], got) {
                (Value::Null, None) => {}
                (r, Some(p)) if r.is_object() => same_probe(&p, r, &who),
                (r, p) => panic!("{who}: expected {r}, got {p:?}"),
            }
        }
        n += 1;
    }
    assert!(n > 40, "{n} livelimit rows");
    assert_eq!(stubbed, 1, "the rows whose stub throws");
}

#[test]
fn the_reset_in_prose_reads_the_narrow_grammar() {
    let (mut read, mut beyond) = (0, 0);
    for c in common::load("probe") {
        if c.input["set"] != "limittext" {
            continue;
        }
        let text = c.input["text"].as_str().unwrap();
        let grammar = c.input["grammar"] == true;
        for fl in c.flavours() {
            for z in c.expect(fl).as_array().unwrap() {
                let who = format!("{} {text:?} under {fl:?} in {}", c.name, z["zone"]);
                let zone = zone_of(z["utcOffsetMinutes"].as_i64().unwrap());
                let mut io = fake(zone, fl);
                let got = outcome::limit_text(text, &mut io);
                if z["threw"] == true {
                    assert!(got.is_err(), "{who}: it should throw, gave {got:?}");
                    continue;
                }
                let got = got.unwrap_or_else(|m| panic!("{who}: threw {m}"));
                // ToUniversalTime stops at DateTime.MaxValue; chrono goes on
                // into year 10000, which no stamp can write
                let max = instant("9999-12-31T23:59:59.9999999Z");
                let got = got.map(|t| t.min(max));
                // the instant PowerShell read, or none
                let want = match z["kind"].as_str().unwrap() {
                    "none" => None,
                    "instant" => Some(instant(z["at"].as_str().unwrap())),
                    "time" => {
                        // only the wall time is pinned: today's date, by the
                        // clock the zone is read at
                        let w = NaiveTime::parse_from_str(z["wall"].as_str().unwrap(), "%H:%M")
                            .unwrap();
                        Some(zone.instant_of(&zone.wall(t0()).date().and_time(w)))
                    }
                    k => panic!("{who}: kind {k}"),
                };
                if grammar {
                    assert_eq!(got, want, "{who}");
                    read += 1;
                } else {
                    // what the grammar does not read is none; it never
                    // reads what PowerShell does not, nor reads it differently
                    assert!(
                        got.is_none() || got == want,
                        "{who}: {got:?}, PowerShell {want:?}"
                    );
                    beyond += 1;
                }
            }
        }
    }
    assert!(read > 40, "{read} grammar rows");
    assert!(beyond > 40, "{beyond} rows beyond the grammar");
}
