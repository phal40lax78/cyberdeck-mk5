//! native/vectors/run-launch.json: [launch] against New-ChatqRunLaunch
//! (src/queue.ps1) over the job, prompt, files, permit and carry of each
//! case. The fake [LaunchIo] stands for what the PowerShell vector stubs
//! (the CLI finder, Close-ChatqPermitRun) and for the files it lets the
//! tool write: the settings file Ultracode asks for, kept here as text.
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::paths::Paths;
use chatq_core::run::RUN_TIMEOUT;
use chatq_core::runlaunch::{Carry, Ctx, ExeFound, LaunchIo, PermitArgs, launch};
use chatq_core::runpre::AgyHub;
use chatq_core::time::Instant;
use common::{Report, load, units};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

/// The case's data folder as the generator's sandbox stood in for it: any
/// path with no white space or shell character, which is all the answers
/// need, since `%D%` is masked out of them.
const DATA: &str = r"C:\nvroot\data";

struct Fake {
    exe: ExeFound,
    chat_exists: bool,
    log: Vec<String>,
    files: BTreeMap<String, String>,
    closed: bool,
    ultracode: bool,
    /// the case's `hub` ({port}), the stub of Get-ChatAgyHub, and its
    /// `bridge` ({exe, script}), the stub of Get-ChatqAgyHubBridge
    hub: Option<AgyHub>,
    bridge: (String, String),
    /// the case's `codexSidebar` (the stub of Test-ChatCodexSidebar) and
    /// `codexBridge` ({exe, script}, the stub of Get-ChatqCodexSidebarBridge)
    sidebar: bool,
    sidebar_bridge: (String, String),
}

impl LaunchIo for Fake {
    fn agy_hub(&mut self, _: &str) -> Option<AgyHub> {
        self.hub.clone()
    }
    fn hub_bridge(&mut self) -> (String, String) {
        self.bridge.clone()
    }
    fn codex_sidebar(&mut self, _: &str) -> bool {
        self.sidebar
    }
    fn codex_bridge(&mut self) -> (String, String) {
        self.sidebar_bridge.clone()
    }
    fn exe(&mut self, _: &str) -> Result<ExeFound, String> {
        Ok(self.exe.clone())
    }
    fn fresh_chat(&mut self, job: &Value) -> bool {
        job["kind"].as_str() == Some("new") && !self.chat_exists
    }
    fn jobs_log(&mut self, text: &str) {
        self.log.push(text.to_string());
    }
    fn save_own_set(&mut self, path: &Path, text: &str) -> Result<(), String> {
        self.files
            .insert(path.to_string_lossy().into_owned(), text.to_string());
        Ok(())
    }
    fn remove_own_set(&mut self, path: &Path) {
        self.files.remove(path.to_string_lossy().as_ref());
    }
    fn permit_ultracode(&mut self) -> Result<(), String> {
        self.ultracode = true;
        Ok(())
    }
    fn close_permit(&mut self) {
        self.closed = true;
    }
    fn now(&mut self) -> Instant {
        chrono::DateTime::UNIX_EPOCH
    }
}

/// `%D%` the case's data folder.
fn open(s: &str) -> String {
    s.replace("%D%", DATA)
}

/// The data folder `%D%`, as the generator hides it from its answers.
fn hide(s: &str) -> String {
    s.replace(DATA, "%D%")
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

#[test]
fn every_launch_as_powershell_makes_it() {
    let mut r = Report::new("run-launch.json");
    let paths = Paths {
        root: r"C:\nvroot".into(),
        data: DATA.into(),
        logs: format!(r"{DATA}\logs"),
        queue: format!(r"{DATA}\queue"),
        native: format!(r"{DATA}\native"),
    };
    for c in load("run-launch") {
        let i = &c.input;
        let mut job = i["job"].clone();
        if let Some(p) = job["path"].as_str() {
            job["path"] = json!(open(p));
        }
        let prompt = match i["promptUnits"].as_array() {
            Some(_) => String::from_utf16_lossy(&units(&i["promptUnits"])),
            None => i["prompt"].as_str().expect("a prompt").to_string(),
        };
        let files = strs(&i["files"]);
        let permit = i["permit"].as_object().map(|p| PermitArgs {
            mcp_path: open(p["mcpPath"].as_str().expect("an mcpPath")),
            settings_path: open(p["settingsPath"].as_str().expect("a settingsPath")),
            timeout_ms: p["timeoutMs"].as_u64().expect("a timeoutMs"),
        });
        let carry = Carry {
            ultracode: i["carry"]["ultracode"].as_bool().expect("ultracode"),
            effort: opt_str(&i["carry"]["effort"]),
        };
        let parent: Vec<(String, String)> = i["parent"]
            .as_object()
            .expect("a parent")
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().expect("a value").to_string()))
            .collect();
        for fl in c.flavours() {
            let mut io = Fake {
                exe: ExeFound {
                    exe: opt_str(&i["exe"]),
                    version: opt_str(&i["version"]),
                },
                chat_exists: i["chatExists"].as_bool().expect("chatExists"),
                log: Vec::new(),
                files: BTreeMap::new(),
                closed: false,
                ultracode: false,
                hub: i["hub"]["port"].as_u64().map(|p| AgyHub {
                    port: p as u32,
                    pid: 0,
                }),
                bridge: (
                    i["bridge"]["exe"].as_str().unwrap_or_default().to_string(),
                    i["bridge"]["script"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                ),
                sidebar: i["codexSidebar"].as_bool().unwrap_or(false),
                sidebar_bridge: (
                    i["codexBridge"]["exe"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    i["codexBridge"]["script"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                ),
            };
            let cx = Ctx {
                paths: &paths,
                fl,
                parent: &parent,
            };
            let l = match launch(&mut io, &cx, &job, &prompt, &files, permit.as_ref(), &carry) {
                Ok(l) => l,
                Err(e) => {
                    r.fail(&c, fl, format!("launch threw: {e}"));
                    continue;
                }
            };
            let known = !l.exe.is_empty();
            let set_env: Map<String, Value> = l
                .set_env
                .iter()
                .map(|(k, v)| (k.clone(), json!(v)))
                .collect();
            let own_text = io
                .files
                .get(&paths.run_settings_file("j1").to_string_lossy().into_owned());
            let got = json!({
                "out": l.out,
                "exe": if known { json!(l.exe) } else { Value::Null },
                "args": l.args.iter().map(|a| hide(a)).collect::<Vec<_>>(),
                "argLine": hide(&l.arg_line),
                "cmdLine": hide(&l.cmd_line),
                "setEnv": Value::Object(set_env),
                "cwd": if known { json!(l.cwd) } else { Value::Null },
                "mode": l.mode,
                "stdin": if known {
                    json!({"length": l.stdin.len(), "sha256": hex_of(&Sha256::digest(&l.stdin))})
                } else {
                    Value::Null
                },
                "logPath": if known { json!(hide(&l.log.to_string_lossy())) } else { Value::Null },
                "ownSet": l.own_set.as_ref().map(|p| hide(&p.to_string_lossy())),
                "ownSetText": own_text,
                "runAt": l.run_at.is_some(),
                "timeoutSec": RUN_TIMEOUT.as_secs(),
                "jobsLog": io.log,
                "permit": permit.as_ref().map(|_| json!({"closed": io.closed, "ultracodeSaved": io.ultracode})),
            });
            let mut got = got;
            // a refusal's reason names paths of the case's data folder
            if let Some(reason) = got["out"]["reason"].as_str().map(hide) {
                got["out"]["reason"] = json!(reason);
            }
            r.check_ordered(&c, fl, &got);
        }
    }
    r.finish();
}

fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
