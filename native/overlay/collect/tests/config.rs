//! native/vectors/overlay-config.json (tests/vectors/overlay-config.ps1):
//! every case's config.json read by [read_overlay_config] under both
//! flavours, its [config_value] against the PowerShell's answer, key order
//! and all.

mod common;

use chatq_overlay_collect::config::{Plat, config_value, read_overlay_config};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

#[test]
fn overlay_config_vectors() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overlay-config");
    let mut failed = Vec::new();
    let cases = common::load("overlay-config");
    for (i, case) in cases.iter().enumerate() {
        let dir = root.join(i.to_string());
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        if let Some(t) = case.input["text"].as_str() {
            fs::write(&path, t).unwrap();
        }
        let plat = Plat {
            windows: case.input["windows"].as_bool().unwrap(),
            mac: case.input["mac"].as_bool().unwrap(),
        };
        for fl in case.flavours() {
            let got =
                read_overlay_config(&path, plat, fl).map_or(Value::Null, |c| config_value(&c));
            let want = case.expect(fl);
            if !common::same_ordered(&got, want) {
                failed.push(format!(
                    "{} [{}]\n  got  {got}\n  want {want}",
                    case.name,
                    common::edition(fl)
                ));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "{} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
