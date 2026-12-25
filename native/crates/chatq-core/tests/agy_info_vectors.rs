//! native/vectors/agy-info.json: what agy's own files say of an Antigravity
//! chat, as [chatq_core::codexinfo::chat_info] and
//! [chatq_core::autoscan::row::row_by_id] answer it, over a db this test makes
//! through the same `winsqlite3.dll` the reader loads.

#![cfg(windows)]

mod common;

use chatq_core::autoscan::Env;
use chatq_core::autoscan::row::row_by_id;
use chatq_core::codexinfo::chat_info;
use chatq_core::jobstore::NewRow;
use chatq_core::paths::Paths;
use chatq_core::time::Zone;
use common::{Report, load};
use serde_json::{Value, json};
use std::ffi::{CString, c_char, c_int, c_void};
use std::fs;
use std::path::Path;
use std::ptr::{null, null_mut};

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        file: *const c_char,
        db: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_exec(
        db: *mut c_void,
        sql: *const c_char,
        call: *const c_void,
        arg: *mut c_void,
        err: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
}

struct Db(*mut c_void);

impl Db {
    fn open(path: &Path) -> Db {
        let file = CString::new(path.to_str().unwrap()).unwrap();
        let mut db = null_mut();
        // read-write, create
        let rc = unsafe { sqlite3_open_v2(file.as_ptr(), &mut db, 6, null()) };
        assert_eq!(rc, 0, "open {}", path.display());
        Db(db)
    }

    fn exec(&self, sql: &str) {
        let text = CString::new(sql).unwrap();
        let rc = unsafe { sqlite3_exec(self.0, text.as_ptr(), null(), null_mut(), null_mut()) };
        assert_eq!(rc, 0, "{sql}");
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        unsafe { sqlite3_close(self.0) };
    }
}

fn each(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|s| s.as_str().expect("sql"))
}

/// The db as agy leaves it while it runs: the `-wal` copied out under an open
/// connection.
fn make_db(root: &Path, home: &Path, input: &Value) {
    let made = root.join("build");
    fs::create_dir_all(&made).unwrap();
    let file = made.join("conversation_summaries.db");
    {
        let db = Db::open(&file);
        db.exec("PRAGMA journal_mode=WAL;");
        each(&input["db"]).for_each(|s| db.exec(s));
    }
    let db = Db::open(&file);
    each(&input["wal"]).for_each(|s| db.exec(s));
    for name in ["conversation_summaries.db", "conversation_summaries.db-wal"] {
        if made.join(name).exists() {
            fs::copy(made.join(name), home.join(name)).unwrap();
        }
    }
}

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
            make_db(&root, &home, i);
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
