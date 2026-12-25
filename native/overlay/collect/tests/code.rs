//! native/vectors/overlay-code.json (tests/vectors/overlay-code.ps1): the
//! variables a child that starts code drops ([code::env_drops]), the exe and
//! arguments of `code -n <folder>` ([code::code_launch]) and the command
//! found ([code::find_code]), against Windows PowerShell 5.1's answers. The
//! port replays the Desktop answer alone (the open's child is
//! powershell.exe), so pwsh 7's is not asked.

mod common;

use chatq_core::time::Flavour;
use chatq_overlay_collect::code::{Where, code_launch, env_drops, find_code};
use serde_json::{Value, json};

use std::{fs, path::PathBuf};

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_else(|| panic!("no text '{k}'"))
}

/// A path with the case's folder as `<D>`, slashes forward.
fn norm(p: &str, dir: &str) -> String {
    let rest = match p.get(..dir.len()) {
        Some(head) if head.eq_ignore_ascii_case(dir) => format!("<D>{}", &p[dir.len()..]),
        _ => p.to_string(),
    };
    rest.replace('\\', "/")
}

fn find(input: &Value, i: usize) -> Value {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-code")
        .join(i.to_string());
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for f in input["files"].as_array().unwrap() {
        let p = dir.join(f.as_str().unwrap());
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "x").unwrap();
    }
    let d = dir.to_string_lossy().into_owned();
    let fill = |s: &str| s.replace("{D}", &d);
    let w = Where {
        chatq_code: fill(text(input, "chatqCode")),
        running: input["running"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| fill(e.as_str().unwrap()))
            .collect(),
        path: fill(text(input, "path")),
        pathext: fill(text(input, "pathext")),
        local_app_data: fill(text(input, "localAppData")),
        program_files: fill(text(input, "programFiles")),
    };
    match find_code(&w) {
        Some(c) => json!(norm(&c, &d)),
        None => Value::Null,
    }
}

#[test]
fn overlay_code_vectors() {
    let mut r = common::Report::new("overlay-code");
    for (i, case) in common::load("overlay-code").iter().enumerate() {
        let input = &case.input;
        let got = match text(input, "kind") {
            "drops" => {
                let names: Vec<&str> = input["names"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.as_str().unwrap())
                    .collect();
                json!(env_drops(names.into_iter()))
            }
            "launch" => {
                match code_launch(
                    text(input, "code"),
                    text(input, "folder"),
                    input["windows"].as_bool().unwrap(),
                    text(input, "comspec"),
                ) {
                    Some(l) => json!({"exe": l.exe, "args": l.args}),
                    None => Value::Null,
                }
            }
            // its paths are Windows' (; and \), so it runs there alone
            "find" if cfg!(windows) => find(input, i),
            "find" => continue,
            k => panic!("no kind '{k}'"),
        };
        r.check(case, Flavour::Desktop, &got);
    }
    r.finish();
}
