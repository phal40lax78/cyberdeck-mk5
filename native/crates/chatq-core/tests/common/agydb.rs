//! agy's `conversation_summaries.db` as a test makes it, through the same
//! SQLite the reader loads, the system's own. A test binary takes it by
//! `#[path = "common/agydb.rs"]`.

use serde_json::Value;
use std::ffi::{CString, c_char, c_int, c_void};
use std::fs;
use std::path::Path;
use std::ptr::{null, null_mut};

#[cfg_attr(windows, link(name = "winsqlite3", kind = "raw-dylib"))]
#[cfg_attr(not(windows), link(name = "sqlite3"))]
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

/// The db of the case's `db` and `wal` in `home`, as agy leaves it while it
/// runs: the `-wal` copied out under an open connection.
pub fn make_db(root: &Path, home: &Path, input: &Value) {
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
