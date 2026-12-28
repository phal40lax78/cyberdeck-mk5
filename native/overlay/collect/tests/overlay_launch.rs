//! native/vectors/overlay-launch.json (tests/vectors/overlay-launch.ps1): the
//! overlay's launcher, as PowerShell's watch of a start does it and
//! [chatq_overlay_collect::host::launch] does it.
// its one test is Windows' own, so off it the rest would be unused
#![cfg(windows)]

mod common;

use chatq_overlay_collect::host::launch::{self, Look, Started};
use chatq_overlay_collect::paths::OverlayPaths;
use common::{Report, load};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

struct Fake {
    look: Look,
    killed: bool,
}

impl Started for Fake {
    fn pid(&self) -> u32 {
        4242
    }
    fn look(&mut self) -> Look {
        self.look
    }
    fn kill(&mut self) {
        self.killed = true;
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

fn fresh(i: usize) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-launch")
        .join(i.to_string());
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// The case's root built, and the exe the launcher would start, under it.
fn exe(input: &Value, dir: &Path) -> Option<String> {
    let root = dir.join(s(&input["root"]));
    fs::create_dir_all(&root).unwrap();
    for d in input["dirs"].as_array().unwrap() {
        fs::create_dir_all(root.join(s(d))).unwrap();
    }
    for f in input["files"].as_array().unwrap() {
        let p = root.join(s(f));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }
    if let Some(text) = input["loader"].as_str() {
        fs::write(root.join(chatq_core::paths::LOADER), text).unwrap();
    }
    let paths = OverlayPaths::from_data(&root.join("data").to_string_lossy());
    let found = launch::wanted(&paths)?;
    let under = found.strip_prefix(&root).unwrap();
    Some(under.to_string_lossy().replace('\\', "/"))
}

/// The case's wait: why the start is not good, and whether it was killed.
fn wait(input: &Value, dir: &Path) -> (Option<String>, bool) {
    let starts = dir.join("host-starts.json");
    if let Some(text) = input["starts"].as_str() {
        fs::write(&starts, text).unwrap();
    }
    let held = input["held"].as_bool().unwrap();
    let code = i32::try_from(input["code"].as_i64().unwrap()).unwrap();
    let mut c = Fake {
        look: if input["exited"].as_bool().unwrap() {
            Look::Exited(code)
        } else {
            Look::Running
        },
        killed: false,
    };
    let limit = Duration::from_millis(input["ms"].as_u64().unwrap());
    let why = launch::wait(&mut c, &|| held, &starts, limit);
    (why, c.killed)
}

#[test]
fn the_launcher_answers_as_powershells_watch() {
    let mut report = Report::new("overlay-launch");
    for (i, case) in load("overlay-launch").iter().enumerate() {
        let (input, dir) = (&case.input, fresh(i));
        let kind = s(&input["kind"]);
        let got = match kind {
            "exe" => json!(exe(input, &dir).unwrap_or_default()),
            "handover" => json!(exe(input, &dir)),
            "args" => json!(launch::host_words(
                s(&input["data"]),
                s(&input["open"]) == "console"
            )),
            "wait" => {
                let (why, killed) = wait(input, &dir);
                json!({ "why": why.unwrap_or_default(), "killed": killed })
            }
            "line" => json!(launch::failed_line(&wait(input, &dir).0.unwrap())),
            other => panic!("kind {other}"),
        };
        for fl in case.flavours() {
            if kind != "handover" {
                report.check(case, fl, &got);
                continue;
            }
            // PowerShell goes on with the version it loaded; the launcher
            // hands over
            if case.expect(fl) == "" || !got.is_null() {
                report.fail(
                    case,
                    fl,
                    format!("PowerShell finds an exe and Rust hands over, not {got}"),
                );
            }
        }
    }
    report.finish();
}
