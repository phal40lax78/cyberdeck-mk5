//! What agy keeps of a chat outside its transcript: its title and its folder,
//! in `<home>\conversation_summaries.db` ([summaries] reads a whole store,
//! [summary] one
//! chat of it). Vectors: native/vectors/agy-info.json, and the index's.
//!
//! The db is SQLite in WAL mode and agy has it open, so it is never opened
//! where it lies: it and its `-wal` are copied into a scratch folder under
//! data/ and read there, as PowerShell does, through the system's own SQLite:
//! `winsqlite3.dll`, loaded when it is first asked for, so an exe runs
//! without it, or a Mac's `libsqlite3.dylib` (PowerShell has none there).
//!
//! [summary] is None for any doubt (no dll, a copy that fails, another
//! schema, an escape in a folder's address that is no UTF-8) and its caller
//! has another way: the console's step, a repeat's own ended job. The chat
//! index takes what there is instead ([Summaries::of]), as PowerShell's
//! degraded map does.

use crate::live::index::dto_try_parse;
use crate::live::signals::guid;
use crate::live::tail::{get_string, open_read};
use crate::time::{Flavour, Instant};
use crate::transcript::{AGY_PLAN, net_trim, unescape_json};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The tests' db maker.
#[cfg(all(test, any(windows, target_os = "macos")))]
#[path = "../tests/common/agydb.rs"]
#[allow(unsafe_code)]
mod agydb;

const DB: &str = "conversation_summaries.db";
/// The columns [summaries] asks for.
const ALL: &CStr = c"SELECT conversation_id, title, last_modified_time, workspace_uris, killed FROM conversation_summaries";

/// The first folder of `workspace_uris`, a JSON list read as text.
static FOLDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)"(file:(?:[^"\\]|\\.)*)""#).expect("folder regex"));
/// A folder and the chat it was last in, of last_conversations.json.
static LAST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#""((?:[^"\\]|\\.)*)"\s*:\s*"([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})""#,
    )
    .expect("last-conversations regex")
});

/// One chat of the map [summaries] gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// empty where agy gave it none
    pub title: String,
    pub cwd: Option<String>,
    pub killed: bool,
    pub modified: Option<Instant>,
}

/// The chats of one store, by id, from one copy of
/// its db. Ids are compared without case, as the keys of a PowerShell
/// hashtable are.
#[derive(Clone, Debug, Default)]
pub struct Summaries {
    by_id: HashMap<String, Summary>,
    /// ids whose folder's address has escapes that are no UTF-8
    bad: HashSet<String>,
    /// the db is there and did not read: the map then holds what
    /// last_conversations.json alone says, as PowerShell's does
    pub failed: bool,
}

impl Summaries {
    /// What there is of the chat `id`, doubts and all: a db that did not read
    /// leaves last_conversations.json's folder, and a folder address that
    /// cannot be read is no folder. None for a chat nothing names.
    pub fn of(&self, id: &str) -> Option<&Summary> {
        self.by_id.get(&id.to_lowercase())
    }

    /// The summary of the chat `id`, an empty one for a chat nothing names;
    /// None where only PowerShell can say.
    pub fn known(&self, id: &str) -> Option<Summary> {
        if self.failed || self.bad.contains(&id.to_lowercase()) {
            return None;
        }
        Some(self.of(id).cloned().unwrap_or_default())
    }
}

/// The summaries of the store `home`; `data` is where the scratch copy goes.
pub fn summaries(data: &Path, home: &Path, fl: Flavour) -> Summaries {
    let mut out = Summaries::default();
    if home.join(DB).exists() {
        match read_copy(data, home, ALL, fl) {
            // the last row of one id is the one PowerShell's map keeps
            Some(rows) => {
                for [id, title, at, uris, killed] in rows {
                    let id = id.to_lowercase();
                    let cwd = folder(&uris, fl);
                    if cwd.is_none() {
                        out.bad.insert(id.clone());
                    } else {
                        out.bad.remove(&id);
                    }
                    out.by_id.insert(
                        id,
                        Summary {
                            title: plain(&title),
                            cwd: cwd.flatten(),
                            killed: set(&killed),
                            modified: dto_try_parse(&at, fl),
                        },
                    );
                }
            }
            None => out.failed = true,
        }
    }
    // a chat the db gave no folder: the one it was last in, the first that is
    // not empty
    for (id, folder) in last_folders(home, fl) {
        let id = id.to_lowercase();
        if out.bad.contains(&id) {
            continue;
        }
        let sum = out.by_id.entry(id).or_default();
        if sum.cwd.as_deref().is_none_or(str::is_empty) {
            sum.cwd = Some(folder);
        }
    }
    out
}

/// The summary of the chat `id` in the store `home` ([Summaries::known] of
/// [summaries]).
pub fn summary(data: &Path, home: &Path, id: &str, fl: Flavour) -> Option<Summary> {
    summaries(data, home, fl).known(id)
}

/// A title or a preview as a row shows it: a plan run's `/plan ` taken off.
fn plain(title: &str) -> String {
    net_trim(&AGY_PLAN.replace(net_trim(title), "")).to_string()
}

/// The first folder of a `workspace_uris`: None inside where it names none,
/// None at all where its escapes are no UTF-8.
fn folder(uris: &str, fl: Flavour) -> Option<Option<String>> {
    match FOLDER.captures(uris) {
        Some(m) => Some(Some(from_file_uri(&unescape_json(&m[1], fl))?)),
        None => Some(None),
    }
}

/// A boolean column as text.
fn set(v: &str) -> bool {
    matches!(v.as_bytes().first(), Some(b'1'..=b'9'))
}

/// What the db says of one chat that may be open: what the overlay's
/// Antigravity rows take.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub preview: String,
    pub cwd: Option<String>,
    /// its status is a running one
    pub running: bool,
    /// it has a step that waits for you
    pub waiting: bool,
    /// the chat it is a sub-agent of, '' where none
    pub parent: String,
    /// when its row was last written
    pub modified: Option<Instant>,
}

/// Every chat of the db in the store `home`, from one copy of it; None where
/// it cannot be read.
pub fn chats(data: &Path, home: &Path, fl: Flavour) -> Option<Vec<Chat>> {
    const SQL: &CStr = c"SELECT conversation_id, title, preview, workspace_uris, status, has_waiting_steps, parent_conversation_id, last_modified_time FROM conversation_summaries";
    let rows = read_copy(data, home, SQL, fl)?;
    Some(
        rows.into_iter()
            .map(
                |[id, title, preview, uris, status, waiting, parent, at]| Chat {
                    id,
                    title: plain(&title),
                    preview: plain(&preview),
                    cwd: folder(&uris, fl).flatten(),
                    running: status.contains("RUNNING"),
                    waiting: set(&waiting),
                    parent,
                    modified: dto_try_parse(&at, fl),
                },
            )
            .collect(),
    )
}

/// Each chat `cache\last_conversations.json` names, and the folder it says the
/// chat was last in; an empty folder is passed over. Read as text: agy writes
/// one folder under two drive-letter cases.
fn last_folders(home: &Path, fl: Flavour) -> Vec<(String, String)> {
    let Some(bytes) = read_all(&home.join("cache").join("last_conversations.json")) else {
        return Vec::new();
    };
    let text = get_string(&bytes, fl);
    LAST.captures_iter(&text)
        .map(|m| (m[2].to_string(), unescape_json(&m[1], fl)))
        .filter(|(_, folder)| !folder.is_empty())
        .collect()
}

fn read_all(path: &Path) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut open_read(path).ok()?, &mut out).ok()?;
    Some(out)
}

/// `file:///c:/dir/my%20x/` as
/// `c:\dir\my x`, a drive alone as `c:\`, `file://host/share` as
/// `\\host\share`. Off Windows an address with no drive and no host keeps its
/// slashes: `file:///Users/me` is `/Users/me`. None for escapes that are no
/// UTF-8, which .NET leaves as they are written.
pub fn from_file_uri(uri: &str) -> Option<String> {
    let rest = match uri.get(..7) {
        Some(p) if p.eq_ignore_ascii_case("file://") => &uri[7..],
        _ => uri,
    };
    let r = unescape_percent(rest)?;
    let b = r.as_bytes();
    let drive = b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':';
    let r = if drive {
        r[1..].to_string()
    } else if r.starts_with('/') {
        r
    } else {
        format!("//{r}")
    };
    if !cfg!(windows) && !drive && !r.starts_with("//") {
        let cut = r.trim_end_matches('/');
        return Some(if cut.is_empty() { "/" } else { cut }.to_string());
    }
    let mut r = r.replace('/', "\\").trim_end_matches('\\').to_string();
    let b = r.as_bytes();
    if b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        r.push('\\');
    }
    Some(r)
}

/// `[Uri]::UnescapeDataString`; a `%` with no two hex digits after it stays.
fn unescape_percent(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|c| (*c as char).to_digit(16));
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (hex(i + 1), hex(i + 2))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The scratch folder of one read, gone with it.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every row of one SELECT of `N` columns over a copy of the db, as text.
fn read_copy<const N: usize>(
    data: &Path,
    home: &Path,
    sql: &CStr,
    fl: Flavour,
) -> Option<Vec<[String; N]>> {
    let dir = Scratch(data.join(format!("agy-{}", guid().replace('-', ""))));
    fs::create_dir_all(&dir.0).ok()?;
    for name in [DB.to_string(), format!("{DB}-wal")] {
        let from = home.join(&name);
        if from.exists() {
            let mut out = fs::File::create(dir.0.join(&name)).ok()?;
            std::io::copy(&mut open_read(&from).ok()?, &mut out).ok()?;
        }
    }
    let rows = sqlite::query::<N>(&dir.0.join(DB), sql)?;
    Some(
        rows.into_iter()
            .map(|r| r.map(|b| get_string(&b, fl)))
            .collect(),
    )
}

/// The system's own SQLite, as far as one SELECT needs it: Windows'
/// `winsqlite3.dll`, macOS' `libsqlite3.dylib`.
#[cfg(any(windows, target_os = "macos"))]
#[allow(unsafe_code)]
mod sqlite {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::path::Path;
    use std::ptr::{null, null_mut};
    use std::sync::LazyLock;

    type Handle = *mut c_void;

    type OpenFn = unsafe extern "C" fn(*const c_char, *mut Handle, c_int, *const c_char) -> c_int;
    type PrepareFn = unsafe extern "C" fn(
        Handle,
        *const c_char,
        c_int,
        *mut Handle,
        *mut *const c_char,
    ) -> c_int;
    type TextFn = unsafe extern "C" fn(Handle, c_int) -> *const u8;
    type BytesFn = unsafe extern "C" fn(Handle, c_int) -> c_int;
    /// step, finalize and close
    type OneFn = unsafe extern "C" fn(Handle) -> c_int;

    struct Api {
        open: OpenFn,
        prepare: PrepareFn,
        step: OneFn,
        text: TextFn,
        bytes: BytesFn,
        finalize: OneFn,
        close: OneFn,
    }

    /// Loaded once, from the system alone, and never unloaded.
    static API: LazyLock<Option<Api>> = LazyLock::new(load);

    #[cfg(windows)]
    fn load() -> Option<Api> {
        use std::mem::transmute;
        use windows::Win32::System::LibraryLoader::{
            GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        };
        use windows::core::{PCSTR, w};
        /// What GetProcAddress gives for any name.
        type AnyFn = unsafe extern "system" fn() -> isize;

        // SAFETY: each name is an exported function of winsqlite3.dll, whose
        // C signature is the field's; the dll stays loaded.
        unsafe {
            let dll =
                LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let find = |name: &CStr| GetProcAddress(dll, PCSTR(name.as_ptr().cast()));
            Some(Api {
                open: transmute::<AnyFn, OpenFn>(find(c"sqlite3_open_v2")?),
                prepare: transmute::<AnyFn, PrepareFn>(find(c"sqlite3_prepare_v2")?),
                step: transmute::<AnyFn, OneFn>(find(c"sqlite3_step")?),
                text: transmute::<AnyFn, TextFn>(find(c"sqlite3_column_text")?),
                bytes: transmute::<AnyFn, BytesFn>(find(c"sqlite3_column_bytes")?),
                finalize: transmute::<AnyFn, OneFn>(find(c"sqlite3_finalize")?),
                close: transmute::<AnyFn, OneFn>(find(c"sqlite3_close")?),
            })
        }
    }

    /// Linked, not looked up: every macOS has it.
    #[cfg(target_os = "macos")]
    fn load() -> Option<Api> {
        #[link(name = "sqlite3")]
        unsafe extern "C" {
            fn sqlite3_open_v2(
                file: *const c_char,
                db: *mut Handle,
                flags: c_int,
                vfs: *const c_char,
            ) -> c_int;
            fn sqlite3_prepare_v2(
                db: Handle,
                sql: *const c_char,
                n: c_int,
                stmt: *mut Handle,
                tail: *mut *const c_char,
            ) -> c_int;
            fn sqlite3_step(stmt: Handle) -> c_int;
            fn sqlite3_column_text(stmt: Handle, col: c_int) -> *const u8;
            fn sqlite3_column_bytes(stmt: Handle, col: c_int) -> c_int;
            fn sqlite3_finalize(stmt: Handle) -> c_int;
            fn sqlite3_close(db: Handle) -> c_int;
        }
        Some(Api {
            open: sqlite3_open_v2,
            prepare: sqlite3_prepare_v2,
            step: sqlite3_step,
            text: sqlite3_column_text,
            bytes: sqlite3_column_bytes,
            finalize: sqlite3_finalize,
            close: sqlite3_close,
        })
    }

    /// The open db and its statement, closed whatever happens.
    struct Open {
        api: &'static Api,
        db: Handle,
        stmt: Handle,
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: both are this struct's own, and both calls take null.
            unsafe {
                (self.api.finalize)(self.stmt);
                (self.api.close)(self.db);
            }
        }
    }

    const READONLY: c_int = 1;
    const ROW: c_int = 100;
    const DONE: c_int = 101;

    /// Every row of one SELECT of `N` columns, the db opened read-only.
    pub fn query<const N: usize>(path: &Path, sql: &CStr) -> Option<Vec<[Vec<u8>; N]>> {
        let api = API.as_ref()?;
        let file = CString::new(path.to_str()?).ok()?;
        let mut o = Open {
            api,
            db: null_mut(),
            stmt: null_mut(),
        };
        let mut rows = Vec::new();
        // SAFETY: the strings outlive the calls, the handles are what the
        // calls gave, and a column's bytes are copied before the next step.
        unsafe {
            if (api.open)(file.as_ptr(), &mut o.db, READONLY, null()) != 0
                || (api.prepare)(o.db, sql.as_ptr(), -1, &mut o.stmt, null_mut()) != 0
            {
                return None;
            }
            loop {
                match (api.step)(o.stmt) {
                    DONE => return Some(rows),
                    ROW => rows.push(std::array::from_fn(|i| {
                        let at = (api.text)(o.stmt, i as c_int);
                        let n = (api.bytes)(o.stmt, i as c_int);
                        if at.is_null() || n <= 0 {
                            Vec::new()
                        } else {
                            std::slice::from_raw_parts(at, n as usize).to_vec()
                        }
                    })),
                    _ => return None,
                }
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod sqlite {
    pub fn query<const N: usize>(
        _: &std::path::Path,
        _: &std::ffi::CStr,
    ) -> Option<Vec<[Vec<u8>; N]>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_whose_escapes_are_no_utf8_is_left_to_powershell() {
        assert_eq!(from_file_uri("file:///c:/a%FFb"), None);
        assert_eq!(
            from_file_uri("FILE:///c:/a%20b/").as_deref(),
            Some("c:\\a b")
        );
        assert_eq!(
            from_file_uri("file:///c:/5%zz").as_deref(),
            Some("c:\\5%zz")
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn a_folder_with_no_drive_keeps_its_slashes_off_windows() {
        for (uri, want) in [
            ("file:///Users/me/my%20x/", "/Users/me/my x"),
            ("file:///", "/"),
        ] {
            assert_eq!(from_file_uri(uri).as_deref(), Some(want), "{uri}");
        }
    }

    /// A db of `sql` in `home`, made and closed.
    #[cfg(any(windows, target_os = "macos"))]
    fn make_db(home: &Path, sql: &[&str]) {
        let input = serde_json::json!({ "db": sql, "wal": [] });
        super::agydb::make_db(home, home, &input);
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn a_stores_summaries_from_one_copy() {
        const TABLE: &str = "CREATE TABLE conversation_summaries (conversation_id text, title text, last_modified_time text, workspace_uris text, killed numeric);";
        let row = |id: &str, title: &str, uris: &str, killed: u8| {
            format!(
                "INSERT INTO conversation_summaries VALUES ('{id}', '{title}', '2026-10-19 09:00:00', '{uris}', {killed});"
            )
        };
        let root = std::env::temp_dir().join(format!("agysums-{}", guid()));
        let (home, data) = (root.join("home"), root.join("data"));
        fs::create_dir_all(home.join("cache")).unwrap();
        fs::create_dir_all(&data).unwrap();
        let rows = [
            row("AB", "first", r#"["file:///c:/one"]"#, 1),
            row("ab", "last", r#"["file:///c:/two"]"#, 0),
            row("bad", "kept", r#"["file:///c:/a%FF"]"#, 0),
            row("bare", "no folder", "[]", 0),
        ];
        let mut sql = vec![TABLE];
        sql.extend(rows.iter().map(String::as_str));
        make_db(&home, &sql);
        fs::write(
            home.join("cache").join("last_conversations.json"),
            r#"{"c:\\l":"00000000-0000-0000-0000-00000000000a","":"00000000-0000-0000-0000-00000000000b"}"#,
        )
        .unwrap();
        let s = summaries(&data, &home, Flavour::Core);
        assert!(!s.failed);
        // ids without case, the last row wins
        let ab = s.known("Ab").unwrap();
        assert_eq!((ab.title.as_str(), ab.killed), ("last", false));
        assert_eq!(ab.cwd.as_deref(), Some("c:\\two"));
        // one address that is no UTF-8 hurts that chat alone
        assert_eq!(s.known("bad"), None);
        assert_eq!(s.of("bad").unwrap().cwd, None);
        assert_eq!(s.of("bad").unwrap().title, "kept");
        assert!(s.known("bare").is_some());
        // last_conversations.json: a chat the db lacks, an empty folder none
        let a = s.known("00000000-0000-0000-0000-00000000000A").unwrap();
        assert_eq!(a.cwd.as_deref(), Some("c:\\l"));
        assert!(s.of("00000000-0000-0000-0000-00000000000b").is_none());
        // a db that does not read: last_conversations alone, and known to none
        fs::write(home.join(DB), "not a database, and longer than its header").unwrap();
        let _ = fs::remove_file(home.join(format!("{DB}-wal")));
        let s = summaries(&data, &home, Flavour::Core);
        assert!(s.failed);
        assert!(s.of("ab").is_none());
        assert!(s.of("00000000-0000-0000-0000-00000000000a").is_some());
        assert_eq!(s.known("00000000-0000-0000-0000-00000000000a"), None);
        assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn a_db_that_is_no_db_is_none_and_leaves_no_scratch_folder() {
        let root = std::env::temp_dir().join(format!("agysums-{}", guid()));
        let (home, data) = (root.join("home"), root.join("data"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&data).unwrap();
        // no db at all: a chat agy says nothing of
        let none = summary(&data, &home, "x", Flavour::Core);
        assert_eq!(none, Some(Summary::default()));
        fs::write(home.join(DB), "not a database, and longer than its header").unwrap();
        assert_eq!(summary(&data, &home, "x", Flavour::Core), None);
        assert_eq!(fs::read_dir(&data).unwrap().count(), 0);
        fs::remove_dir_all(&root).unwrap();
    }
}
