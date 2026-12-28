//! native/vectors/permit-run.json: [permitrun] against src/permit.ps1's
//! Get-ChatqPermitConfig, Test-ChatqPermitReady, Get-ChatqPermitDataRule,
//! Get-ChatqPermitLaunch, New-ChatqPermitRun (its folder, mcp.json and
//! settings.json byte for byte) and Close-ChatqPermitRun (its answer,
//! replies.json and replies.log), under both PowerShells.
//!
//! Three places are the machine's and are masked out of both sides: the
//! case's data folder (`%D%`), the Documents folder the bridge's module path
//! is built from (`%DOCS%`: read here by the known-folder call, there by
//! .NET's) and the encoded command (`%ENC%`, checked by decoding it).
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chatq_core::config::read_config;
use chatq_core::json::truthy;
use chatq_core::paths::Paths;
use chatq_core::permitrun::{
    Bridge, BridgeEnv, PermitIo, bridge, close_read, close_write, config, data_rule,
    documents_folder, json_text, line, new_run, ready,
};
use chatq_core::runlaunch::ExeFound;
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

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// A case's folder, made empty: the data folder's parent, as Paths::new
/// takes it.
fn fresh(dir: &Path) -> Paths {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let root = dir.to_str().unwrap().replace('/', "\\");
    let root = root.as_str();
    assert!(
        !root.contains(['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}']),
        "the test folder holds a single quote, which would double inside the command: {root}"
    );
    let p = Paths::new(root);
    fs::create_dir_all(&p.data).unwrap();
    p
}

/// What the generator's `Hide-NvPermit` does: the data folder, then the
/// Documents folder as .NET gives it and as the JSON in a file holds it.
struct Mask {
    data: String,
    data_json: String,
    docs: String,
    docs_json: String,
    rule: String,
    /// the folder above the data folder, as a native launch names it
    root: String,
    root_json: String,
}

impl Mask {
    fn new(p: &Paths, fl: Flavour) -> Mask {
        let docs = documents_folder().expect("a Documents folder");
        let esc = |s: &str| {
            let j = json_text(&json!(s), fl);
            j[1..j.len() - 1].to_string()
        };
        Mask {
            data: p.data.clone(),
            data_json: esc(&p.data),
            docs_json: esc(&docs),
            docs,
            rule: data_rule(&p.data),
            root: p.root.clone(),
            root_json: esc(&p.root),
        }
    }

    fn hide(&self, s: &str) -> String {
        s.replace(&self.data_json, "%D%")
            .replace(&self.data, "%D%")
            .replace(&self.docs_json, "%DOCS%")
            .replace(&self.docs, "%DOCS%")
    }

    /// `hide`, and the root as `Hide-NvPermit` hides it for a native launch.
    fn hide_root(&self, s: &str) -> String {
        self.hide(s)
            .replace(&self.root_json, "%R%")
            .replace(&self.root, "%R%")
    }

    /// `Hide-NvPermit` and then the data folder's permission rule; with the
    /// root too for a case that names a native launch.
    fn all(&self, s: &str, native: bool) -> String {
        let t = if native {
            self.hide_root(s)
        } else {
            self.hide(s)
        };
        t.replace(&self.rule, "%RULE%")
    }
}

/// The bridge as the answer holds it: the encoded command checked and left
/// out, every path of the machine masked. A native launch has no encoded
/// command: every argument shows, the root as `%R%`.
fn launch_view(b: &Bridge, m: &Mask) -> Value {
    let env: serde_json::Map<String, Value> = b
        .env
        .iter()
        .map(|(k, v)| (k.clone(), json!(m.hide(v))))
        .collect();
    if b.command.is_empty() {
        return json!({
            "exe": m.hide_root(&b.exe),
            "args": b.args.iter().map(|a| m.hide_root(a)).collect::<Vec<_>>(),
            "encodedOk": true,
            "env": env,
            "command": "",
        });
    }
    let enc = b.args.last().expect("an encoded command");
    let bytes = STANDARD.decode(enc).expect("base64");
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let decoded = String::from_utf16(&units).expect("UTF-16");
    let mut args: Vec<String> = b.args[..b.args.len() - 1]
        .iter()
        .map(|a| m.hide(a))
        .collect();
    args.push("%ENC%".into());
    json!({
        "exe": m.hide(&b.exe),
        "args": args,
        "encodedOk": decoded == b.command,
        "env": env,
        "command": m.hide(&b.command),
    })
}

fn env_of(v: &Value, documents: String) -> BridgeEnv {
    BridgeEnv {
        system_root: opt_str(&v["SystemRoot"]),
        user_profile: opt_str(&v["USERPROFILE"]),
        app_data: opt_str(&v["APPDATA"]),
        local_app_data: opt_str(&v["LOCALAPPDATA"]),
        program_files: opt_str(&v["ProgramFiles"]),
        documents,
        host: None,
    }
}

fn seam(v: &Value) -> Option<String> {
    opt_str(v)
}

fn write_config(p: &Paths, input: &Value) {
    let text = match input["configText"].as_str() {
        Some(t) => t.to_string(),
        None => input["config"].to_string(),
    };
    fs::write(p.config(), text).unwrap();
}

fn run_config(p: &Paths, fl: Flavour, input: &Value) -> Value {
    write_config(p, input);
    let cfg = read_config(&p.config(), fl);
    let c = config(&cfg, fl);
    json!({"on": c.on, "waitMinutes": c.wait_minutes, "tools": c.tools, "maxPerRun": c.max_per_run})
}

fn run_ready(p: &Paths, fl: Flavour, input: &Value) -> Value {
    write_config(p, input);
    let cfg = read_config(&p.config(), fl);
    let mut calls: Vec<&str> = Vec::new();
    let exe = ExeFound {
        exe: opt_str(&input["exe"]),
        version: opt_str(&input["version"]),
    };
    let r = ready(&cfg, &input["job"], Utc::now(), fl, || {
        calls.push("exe claude");
        calls.push("version");
        Ok(exe)
    })
    .expect("the stubs do not throw");
    json!({"ok": r.ok, "why": r.why, "calls": calls})
}

fn wait_of(v: &Value) -> u32 {
    u32::try_from(v.as_i64().unwrap_or(0).max(0)).unwrap_or(0)
}

/// The exe the case's hooks decision names, `native: true`: the file the
/// generator makes under the data folder.
fn native_of(p: &Paths, input: &Value) -> Option<String> {
    (input["native"] == true).then(|| format!("{}\\chatqd-under-test.exe", p.data))
}

fn run_launch(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let m = Mask::new(p, fl);
    let env = env_of(&input["env"], m.docs.clone());
    let b = bridge(
        p,
        input["script"].as_str().unwrap(),
        input["jobId"].as_str().unwrap(),
        input["runId"].as_str().unwrap(),
        wait_of(&input["waitSeconds"]),
        seam(&input["exeSeam"]).as_deref(),
        native_of(p, input).as_deref(),
        &env,
    )
    .expect("a bridge");
    launch_view(&b, &m)
}

struct Fake {
    run_id: String,
    saved: Vec<Value>,
    log: Vec<String>,
}

impl PermitIo for Fake {
    fn random_name(&mut self, len: usize) -> String {
        assert_eq!(len, 10);
        self.run_id.clone()
    }
    fn save_run_id(&mut self, run_id: &str) -> Result<(), String> {
        self.saved
            .push(json!({"runId": run_id, "permitWaiting": null}));
        Ok(())
    }
    fn watch_log(&mut self, text: &str) {
        self.log.push(text.to_string());
    }
}

fn run_new_run(p: &Paths, fl: Flavour, input: &Value) -> Value {
    write_config(p, input);
    let cfg = read_config(&p.config(), fl);
    let m = Mask::new(p, fl);
    let job = &input["job"];
    let dir = p.permit_dir().join(job["id"].as_str().unwrap());
    if input["leftover"] == true {
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("old.req.json"), "{}").unwrap();
        fs::write(dir.join("mcp.json"), "old").unwrap();
    }
    let mut io = Fake {
        run_id: input["runId"].as_str().unwrap().to_string(),
        saved: Vec::new(),
        log: Vec::new(),
    };
    let env = env_of(&input["env"], m.docs.clone());
    let run = new_run(
        &mut io,
        p,
        fl,
        &cfg,
        job,
        input["script"].as_str().unwrap(),
        wait_of(&input["waitSeconds"]),
        None,
        native_of(p, input).as_deref(),
        &env,
    )
    .expect("a permit run");
    let native = input["native"] == true;
    // a native launch has no encoded command, and no argument of it is one
    let enc = (!run.bridge.command.is_empty()).then(|| run.bridge.args.last().unwrap().clone());
    let mcp_bytes = fs::read(&run.mcp_path).unwrap();
    let mcp = String::from_utf8(mcp_bytes.clone()).unwrap();
    let set = fs::read_to_string(&run.settings_path).unwrap();
    let mut files: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    let deny: Vec<String> = run.settings["permissions"]["deny"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| m.all(d.as_str().unwrap(), native))
        .collect();
    let path = |p: &Path| m.all(&p.to_string_lossy(), native);
    let mcp = match &enc {
        Some(e) => mcp.replace(e, "%ENC%"),
        None => mcp,
    };
    json!({
        "run": {
            "jobId": run.job_id, "runId": run.run_id, "dir": path(&run.dir),
            "mcpPath": path(&run.mcp_path), "settingsPath": path(&run.settings_path),
            "waitMinutes": run.wait_minutes, "timeoutMs": run.timeout_ms, "deny": deny,
        },
        "launch": launch_view(&run.bridge, &m),
        "mcpText": m.all(&mcp, native),
        "mcpBom": mcp_bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "settingsText": m.all(&set, native),
        "settingsUltracodeText": m.all(&run.settings_with_ultracode(fl), native),
        "files": files,
        "jobSaved": io.saved,
        "watcherLog": io.log,
    })
}

fn run_close(p: &Paths, fl: Flavour, input: &Value) -> Value {
    match &input["replies"] {
        Value::Null => {}
        Value::String(t) => fs::write(p.replies(), t).unwrap(),
        v => fs::write(p.replies(), v.to_string()).unwrap(),
    }
    let dir = p.permit_dir().join("j1");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("r1.req.json"), "{}").unwrap();
    for q in input["requests"].as_array().into_iter().flatten() {
        let name = format!("{}.req.json", q["rid"].as_str().unwrap());
        fs::write(dir.join(name), q.to_string()).unwrap();
    }
    let now = utc(input["now"].as_str().unwrap());
    let zone = Zone::Fixed(FixedOffset::east_opt(0).unwrap());
    let run_id = input["runId"].as_str().unwrap();
    let read = close_read(p, fl, zone, now, run_id, &dir);
    let mut watcher: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    match close_write(p, fl, zone, now, run_id, &dir) {
        Ok(moved) => {
            for g in moved.iter().filter(|g| !g.rid.is_empty()) {
                lines.push(line(&g.rid, "7", &g.tool, &g.state));
            }
        }
        Err(_) => watcher.push("#7 permit: *".into()),
    }
    let (mut refused, mut no_answer) = match read {
        Ok(c) => (c.refused, c.no_answer),
        Err(_) => (Vec::new(), Vec::new()),
    };
    // the entries the write moved are what the read lists as timed out or
    // refused too: the read ran first, on the same file, and is the answer
    refused.sort();
    no_answer.sort();
    lines.sort();
    // `if ($job.permitWaiting) { Set-ChatqProp $Job 'permitWaiting' $null }`:
    // natively one field of post-run's one job write, so the
    // vector pins the value that write holds
    let waiting = if truthy(Some(&input["permitWaiting"])) {
        Value::Null
    } else {
        input["permitWaiting"].clone()
    };
    let after = match fs::read_to_string(p.replies()) {
        Ok(t) => serde_json::from_str::<Value>(&t).unwrap_or_else(|_| json!("unreadable")),
        Err(_) => Value::Null,
    };
    json!({
        "refused": refused, "noAnswer": no_answer, "permitWaiting": waiting, "dirGone": !dir.exists(),
        "repliesAfter": after, "repliesLog": lines, "watcherLog": watcher,
    })
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let input = &case.input;
    let p = fresh(dir);
    let got = match input["kind"].as_str().unwrap() {
        "config" => run_config(&p, fl, input),
        "ready" => run_ready(&p, fl, input),
        "rule" => json!({"rule": data_rule(input["path"].as_str().unwrap())}),
        "launch" => run_launch(&p, fl, input),
        "new-run" => run_new_run(&p, fl, input),
        "close" => run_close(&p, fl, input),
        k => return report.fail(case, fl, format!("no kind '{k}'")),
    };
    report.check(case, fl, &got);
}

#[test]
fn every_permit_run_as_powershell_makes_it() {
    let cases = load("permit-run");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/permit_run_vectors");
    let mut report = Report::new("permit-run.json");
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
