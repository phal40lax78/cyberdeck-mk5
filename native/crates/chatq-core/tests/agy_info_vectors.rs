//! native/vectors/agy-info.json: what agy's own files say of an Antigravity
//! chat, as [chatq_core::codexinfo::chat_info] and
//! [chatq_core::autoscan::row::row_by_id] answer it, over a db this test makes
//! through the same `winsqlite3.dll` the reader loads.

#![cfg(windows)]

mod common;

#[path = "common/agydb.rs"]
mod agydb;

use chatq_core::autoscan::Env;
use chatq_core::autoscan::row::row_by_id;
use chatq_core::codexinfo::chat_info;
use chatq_core::jobstore::NewRow;
use chatq_core::paths::Paths;
use chatq_core::time::Zone;
use common::{Report, load};
use serde_json::json;
use std::fs;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn every_chat_as_powershell_reads_it() {
    let mut r = Report::new("agy-info.json");
    let base = std::env::temp_dir().join(format!("chatq-agy-info-{}", std::process::id()));
    for (n, c) in load("agy-info").into_iter().enumerate() {
        let root = base.join(n.to_string());
        let home = root.join("antigravity-cli");
        fs::create_dir_all(home.join("cache")).unwrap();
        let i = &c.input;
        if !i["db"].is_null() {
            agydb::make_db(&root, &home, i);
        }
        if let Some(text) = i["last"].as_str() {
            fs::write(home.join("cache").join("last_conversations.json"), text).unwrap();
        }
        let id = i["id"].as_str().expect("id");
        let logs = home
            .join("brain")
            .join(i["in"].as_str().unwrap_or(id))
            .join(".system_generated")
            .join("logs");
        let path = logs.join("transcript.jsonl");
        if !i["in"].is_null() {
            fs::create_dir_all(&logs).unwrap();
            fs::write(&path, i["transcript"].as_str().unwrap()).unwrap();
            // the generator's: 2026-10-20T00:00:00Z
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(1_792_454_400))
                .unwrap();
        }
        let path = path.to_str().unwrap();
        let p = Paths::new(root.to_str().unwrap());
        let left = |what: &str| i["step"].as_array().unwrap().iter().any(|s| s == what);
        for fl in c.flavours() {
            let env = Env {
                fl,
                zone: Zone::Local,
                claude_home: root.join("claude"),
            };
            let row = NewRow {
                provider: "antigravity".into(),
                id: id.into(),
                title: String::new(),
                titled: String::new(),
                group: String::new(),
                path: path.into(),
                when: None,
            };
            let info = chat_info(&p, &row, &env).map(|r| r.expect("no words of its own"));
            let row = row_by_id(&p, &env, id, "antigravity", path, "");
            let mut got = json!({
                "info": info.map(|i| json!({
                    "error": null, "cwd": i.cwd, "mode": i.mode, "model": i.model })),
                "row": row.map(|r| json!({
                    "id": r.id, "title": r.title, "titled": r.titled, "group": r.group,
                    "whenMs": r.when.expect("a time").timestamp_millis() })),
            });
            // what Rust leaves to PowerShell is null here: no folder, whose
            // words are the step's, and the answers `step` names
            let want = c.expect(fl);
            for what in ["info", "row"] {
                if left(what) || !want[what]["error"].is_null() {
                    assert!(got[what].is_null(), "'{}': {what} is the step's", c.name);
                    got[what] = want[what].clone();
                }
            }
            r.check(&c, fl, &got);
        }
    }
    let _ = fs::remove_dir_all(&base);
    r.finish();
}
