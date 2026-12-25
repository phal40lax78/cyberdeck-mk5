//! What agy keeps of a chat outside its transcript: its title and its folder,
//! in `<home>\conversation_summaries.db` ([summary], the port of
//! [Get-AgySummaries](src/providers.ps1) for one chat). Vector:
//! native/vectors/agy-info.json.
//!
//! The db is SQLite in WAL mode and agy has it open, so it is never opened
//! where it lies: it and its `-wal` are copied into a scratch folder under
//! data/ and read there, as PowerShell does, through Windows' own
//! `winsqlite3.dll`. The dll is loaded when it is first asked for, so an exe
//! runs without it.
//!
//! [summary] is None for any doubt (no dll, a copy that fails, another
//! schema, an escape in a folder's address that is no UTF-8) and its caller
//! has another way: the console's step, a repeat's own ended job.

use crate::live::index::dto_try_parse;
use crate::live::signals::guid;
use crate::live::tail::{get_string, open_read};
use crate::time::{Flavour, Instant};
use crate::transcript::{AGY_PLAN, net_trim, unescape_json};
use regex::Regex;
use std::ffi::CStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const DB: &str = "conversation_summaries.db";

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

/// One chat of [Get-AgySummaries](src/providers.ps1)'s map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// empty where agy gave it none
    pub title: String,
    pub cwd: Option<String>,
    pub killed: bool,
    pub modified: Option<Instant>,
}

/// The summary of the chat `id` in the store `home`; `data` is where the
/// scratch copy goes. A chat neither the db nor last_conversations.json
/// names is an empty one; None where only PowerShell can say.
pub fn summary(data: &Path, home: &Path, id: &str, fl: Flavour) -> Option<Summary> {
    let mut sum = Summary::default();
    if home.join(DB).exists() {
        // ids are the map's keys, which PowerShell compares without case; the
        // last row of one id is the one it keeps
        const ALL: &CStr = c"SELECT conversation_id, title, last_modified_time, workspace_uris, killed FROM conversation_summaries";
        for row in read_copy(data, home, ALL, fl)? {
            let [key, title, at, uris, killed] = row;
            if !key.eq_ignore_ascii_case(id) {
                continue;
            }
            sum = Summary {
                title: plain(&title),
                cwd: folder(&uris, fl)?,
                killed: set(&killed),
                modified: dto_try_parse(&at, fl),
            };
        }
    }
    if sum.cwd.as_deref().is_none_or(str::is_empty) {
        sum.cwd = last_folder(home, id, fl);
    }
    Some(sum)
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

/// The folder `cache\last_conversations.json` says the chat was last in. Read
/// as text: agy writes one folder under two drive-letter cases.
fn last_folder(home: &Path, id: &str, fl: Flavour) -> Option<String> {
    let bytes = read_all(&home.join("cache").join("last_conversations.json"))?;
    let text = get_string(&bytes, fl);
    LAST.captures_iter(&text)
        .filter(|m| m[2].eq_ignore_ascii_case(id))
        .map(|m| unescape_json(&m[1], fl))
        .find(|f| !f.is_empty())
}

fn read_all(path: &Path) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut open_read(path).ok()?, &mut out).ok()?;
    Some(out)
}

/// [ConvertFrom-AgyFileUri](src/providers.ps1): `file:///c:/dir/my%20x/` as
/// `c:\dir\my x`, a drive alone as `c:\`, `file://host/share` as
/// `\\host\share`. None for escapes that are no UTF-8, which .NET leaves as
/// they are written.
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

/// `winsqlite3.dll`, as far as one SELECT needs it.
#[cfg(windows)]
#[allow(unsafe_code)]
mod sqlite {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::mem::transmute;
    use std::path::Path;
    use std::ptr::{null, null_mut};
    use std::sync::LazyLock;
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::core::{PCSTR, w};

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
    /// What GetProcAddress gives for any name.
    type AnyFn = unsafe extern "system" fn() -> isize;

    struct Api {
        open: OpenFn,
        prepare: PrepareFn,
        step: OneFn,
        text: TextFn,
        bytes: BytesFn,
        finalize: OneFn,
        close: OneFn,
    }

    /// Loaded once, from System32 alone, and never unloaded.
    static API: LazyLock<Option<Api>> = LazyLock::new(load);

    fn load() -> Option<Api> {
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

#[cfg(not(windows))]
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

    #[cfg(windows)]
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
