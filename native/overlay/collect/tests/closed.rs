//! native/vectors/overlay-closed.json (tests/vectors/overlay-closed.ps1):
//! the close by hand kept in overlay-state.json by [close::mark], lifted by
//! [close::clear] and read by [close::closed_by_hand]; and the hide a start
//! lifts ([close::start_shown]) unless a restart's stamp ([close::hand_off])
//! is fresh - against the PowerShell overlay's answers under both flavours.

mod common;

use chatq_core::fsx;
use chatq_core::json::get;
use chatq_overlay_collect::host::close;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn bytes(p: &Path) -> Option<Vec<u8>> {
    fs::read(p).ok()
}

#[test]
fn overlay_closed_vectors() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overlay-closed");
    let mut r = common::Report::new("overlay-closed");
    for (i, case) in common::load("overlay-closed").iter().enumerate() {
        let input = &case.input;
        for fl in case.flavours() {
            let dir = root.join(format!("{i}-{}", common::edition(fl)));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            let p = dir.join("overlay-state.json");
            if let Some(t) = input["state"].as_str() {
                fs::write(&p, t).unwrap();
            }
            // the sign-in as close::SignIn gives it: a 0 none
            let sign = input["signIn"].as_i64().filter(|t| *t != 0);
            let got = match input["kind"].as_str().unwrap() {
                "closed" => json!(close::closed_by_hand(fsx::read_json(&p, fl).as_ref(), sign)),
                "mark" => {
                    let before = bytes(&p);
                    let kept = match input["op"].as_str().unwrap() {
                        // as the host's end: kept only where the sign-in is told
                        "set" => {
                            if let Some(at) = sign {
                                close::mark(&p, at, fl).unwrap();
                            }
                            json!(sign.is_some())
                        }
                        "clear" => {
                            close::clear(&p, fl).unwrap();
                            Value::Null
                        }
                        op => panic!("no op '{op}'"),
                    };
                    let written = bytes(&p) != before;
                    let s = fsx::read_json(&p, fl);
                    let f = |k| get(s.as_ref(), k).cloned().unwrap_or(Value::Null);
                    json!({
                        "kept": kept,
                        "written": written,
                        "closedSignIn": f("closedSignIn"),
                        "x": f("x"),
                        "skin": f("skin"),
                    })
                }
                kind @ ("start" | "handoff") => {
                    let now = input["now"].as_i64().unwrap();
                    let before = bytes(&p);
                    if kind == "start" {
                        close::start_shown(&p, now, fl).unwrap();
                    } else {
                        close::hand_off(&p, now, fl).unwrap();
                    }
                    let written = bytes(&p) != before;
                    let s = fsx::read_json(&p, fl);
                    // the names in this case only, as both sides read them
                    let f = |k: &str| {
                        s.as_ref()
                            .and_then(|v| v.get(k))
                            .cloned()
                            .unwrap_or(Value::Null)
                    };
                    json!({
                        "written": written,
                        "hidden": f("hidden"),
                        "handoff": f("handoff"),
                        "x": f("x"),
                        "skin": f("skin"),
                    })
                }
                k => panic!("no kind '{k}'"),
            };
            r.check(case, fl, &got);
        }
    }
    r.finish();
}
