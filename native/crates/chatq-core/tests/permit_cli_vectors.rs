//! Codex's and Copilot CLI's hook files against the PowerShell that wrote
//! the answers: native/vectors/permit-cli-hooks.json.
//! The user's own text is part of the
//! contract, so each file is compared byte for byte.
#![cfg(windows)]

mod common;

use chatq_core::permitclifile::{self, Ctx, Tool};
use chatq_core::time::Flavour;
use common::Report;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str, fl: Flavour) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/permit_cli_vectors")
        .join(format!("{safe}_{}", common::edition(fl)));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("codex")).expect("codex");
    fs::create_dir_all(root.join("copilot").join("hooks")).expect("copilot");
    root
}

fn read(path: &Path) -> Value {
    fs::read(path).map_or(Value::Null, |b| {
        json!(String::from_utf8_lossy(&b).into_owned())
    })
}

fn run(dir: &Path, i: &Value, fl: Flavour) -> Value {
    let (codex, copilot) = (dir.join("codex"), dir.join("copilot"));
    let exe = i["exe"].as_str().filter(|s| !s.is_empty());
    let ctx = Ctx {
        codex_home: &codex,
        copilot_home: &copilot,
        root: i["root"].as_str().expect("a root"),
        exe,
        fl,
    };
    for (key, tool) in [("codex", Tool::Codex), ("copilot", Tool::Copilot)] {
        let bytes = match &i[key] {
            Value::Null => continue,
            Value::String(s) => s.as_bytes().to_vec(),
            v => v
                .as_array()
                .expect("bytes")
                .iter()
                .map(|b| u8::try_from(b.as_u64().expect("a byte")).expect("a byte"))
                .collect(),
        };
        fs::write(ctx.file(tool), bytes).expect("a hook file");
    }
    let rounds: Vec<Value> = i["rounds"]
        .as_array()
        .expect("rounds")
        .iter()
        .map(|cfg| {
            let synced = permitclifile::sync(&ctx, cfg, None, &mut Vec::new());
            let lines: Vec<Value> = synced
                .lines
                .iter()
                .map(|l| {
                    let text = l
                        .text
                        .replace(codex.to_str().expect("UTF-8"), "<codex>")
                        .replace(copilot.to_str().expect("UTF-8"), "<copilot>");
                    json!({"text": text, "tone": l.tone, "code": l.code})
                })
                .collect();
            let mut out = serde_json::Map::new();
            out.insert("lines".into(), json!(lines));
            for (key, tool) in [("codex", Tool::Codex), ("copilot", Tool::Copilot)] {
                let path = ctx.file(tool);
                let mut bak = path.clone().into_os_string();
                bak.push(".bak");
                out.insert(key.into(), read(&path));
                out.insert(format!("{key}Bak"), read(Path::new(&bak)));
            }
            Value::Object(out)
        })
        .collect();
    json!({ "rounds": rounds })
}

#[test]
fn permit_cli_vectors() {
    let mut report = Report::new("permit-cli-hooks.json");
    for case in common::load("permit-cli-hooks") {
        for fl in case.flavours() {
            let dir = scratch(&case.name, fl);
            report.check(&case, fl, &run(&dir, &case.input, fl));
        }
    }
    report.finish();
}
