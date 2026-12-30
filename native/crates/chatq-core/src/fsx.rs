//! The queue's file primitives (SPEC 2.1), and the
//! watcher lock (SPEC 4.3). Every handle here is std's default, never
//! inheritable, so no child chatqd starts can hold watcher.lock.

use crate::json::Tolerant;
use crate::time::Flavour;
use serde_json::Value;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

/// `fs::read_dir`'s entries, those that read, in the order `Get-ChildItem`
/// lists them on Windows: the one every listing whose order reaches an
/// answer goes through. NTFS gives names in order itself, so on Windows
/// they are left as they come; no other file system promises any order
/// (APFS's is arbitrary), and there they are put in it ([sort_listing]).
pub fn list_dir(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
    let entries: Vec<fs::DirEntry> = fs::read_dir(dir)?.flatten().collect();
    #[cfg(not(windows))]
    let entries = {
        let mut entries = entries;
        sort_listing(&mut entries, fs::DirEntry::file_name);
        entries
    };
    Ok(entries)
}

/// NTFS's order of names: each letter upper-cased to one letter (its table
/// maps one to one, so a `\u{df}` stays), then by UTF-16 unit. Two names that
/// differ in case alone, which NTFS cannot hold in one folder, go by
/// themselves, so the order is one whatever the listing gave.
pub fn sort_listing<T>(entries: &mut [T], name: impl Fn(&T) -> OsString) {
    entries.sort_by_cached_key(|e| {
        let name = name(e);
        let folded: Vec<u16> = name
            .to_string_lossy()
            .chars()
            .map(|c| {
                let mut up = c.to_uppercase();
                match (up.next(), up.next()) {
                    (Some(u), None) if c.len_utf16() == 1 => u,
                    _ => c,
                }
            })
            .collect::<String>()
            .encode_utf16()
            .collect();
        (folded, name)
    });
}

/// `.` dropped and `..` taking the name before it, by text, symlinks left
/// alone: what .NET's GetFullPath does off Windows, where
/// `std::path::absolute` keeps `..`. A root's `..` is the root.
pub fn drop_dots(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// UTF-8 without a BOM, written aside and
/// swapped in, so a reader never sees half a file. Up to 5 tries, 100·n ms
/// apart, as a reader holding the file open is waited out there.
pub fn save_text(path: &Path, text: &str) -> io::Result<()> {
    save_bytes(path, text.as_bytes())
}

/// [save_text] of bytes, for a file whose encoding is another writer's.
pub fn save_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    swap_in(path, |tmp| fs::write(tmp, bytes))
}

/// [save_text] for a file that holds a key or a topic (config.json,
/// replies.json): off Windows, where nothing seals them, the copy aside is
/// made 0600 before a byte goes in, so no other account reads it at any time.
pub fn save_private(path: &Path, text: &str) -> io::Result<()> {
    save_private_bytes(path, text.as_bytes())
}

/// [save_private] of bytes.
pub fn save_private_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    swap_in(path, |tmp| write_private(tmp, bytes))
}

/// A file that already holds a key, made the owner's alone off Windows: the
/// unreadable replies.json, once put aside.
pub fn make_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(unix)]
fn write_private(tmp: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    // a copy aside left over keeps its own mode: never written into
    match fs::remove_file(tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(tmp)?;
    // a umask may have taken the owner's own bits
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)
}

/// Windows: the folder's ACL stands, and the secrets are sealed (DPAPI).
#[cfg(not(unix))]
fn write_private(tmp: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::write(tmp, bytes)
}

fn swap_in(path: &Path, write: impl Fn(&Path) -> io::Result<()>) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = Path::new(&tmp);
    let mut tries = 1;
    loop {
        let r = write(tmp).and_then(|()| {
            if path.exists() {
                replace(tmp, path)
            } else {
                fs::rename(tmp, path)
            }
        });
        match r {
            Ok(()) => return Ok(()),
            Err(e) if tries == 5 => return Err(e),
            Err(_) => {
                sleep(Duration::from_millis(100 * tries));
                tries += 1;
            }
        }
    }
}

/// [save_text] over a file that must
/// still be there, by the replace alone, so a file deleted meanwhile stays
/// deleted: false then, and the copy aside dropped. A failure with the file
/// still there is tried again as in [save_text].
pub fn update_text(path: &Path, text: &str) -> io::Result<bool> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = Path::new(&tmp);
    let mut tries = 1;
    loop {
        match fs::write(tmp, text.as_bytes()).and_then(|()| replace(tmp, path)) {
            Ok(()) => return Ok(true),
            Err(_) if !path.exists() => {
                let _ = fs::remove_file(tmp);
                return Ok(false);
            }
            Err(e) if tries == 5 => return Err(e),
            Err(_) => {
                sleep(Duration::from_millis(100 * tries));
                tries += 1;
            }
        }
    }
}

/// `File.Replace(tmp, path, null)`.
#[cfg(windows)]
fn replace(tmp: &Path, path: &Path) -> io::Result<()> {
    win::replace(tmp, path)
}

/// .NET's Unix File.Replace: the target must be there, then a rename.
#[cfg(not(windows))]
fn replace(tmp: &Path, path: &Path) -> io::Result<()> {
    fs::metadata(path)?;
    fs::rename(tmp, path)
}

/// std has no ReplaceFileW, so this calls it directly: a plain rename would
/// not keep the target's identity as .NET's File.Replace does. Nor has it a
/// way to ask who holds a file, which Restart Manager answers, or what kind
/// of drive a letter is. secret.rs's CryptUnprotectData is the crate's other
/// Win32 call.
#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use std::io;
    use std::path::Path;
    use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows::Win32::Storage::FileSystem::{
        GetDriveTypeW, GetLongPathNameW, REPLACE_FILE_FLAGS, ReplaceFileW,
    };
    use windows::Win32::System::RestartManager::{
        CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
        RmStartSession,
    };
    use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    /// The pids Restart Manager lists for one file.
    pub fn holders(path: &Path) -> Vec<u32> {
        let file = HSTRING::from(path.as_os_str());
        let mut session = 0;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: the key's buffer is as long as the call asks.
        if unsafe { RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) } != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut pids = Vec::new();
        // SAFETY: the name outlives the calls, and `list` is `n` long as told.
        unsafe {
            let names = [PCWSTR(file.as_ptr())];
            if RmRegisterResources(session, Some(&names), None, None) == ERROR_SUCCESS {
                let mut list = vec![RM_PROCESS_INFO::default(); 8];
                // the list can grow between two asks
                for _ in 0..3 {
                    let (mut needed, mut n, mut reasons) = (0, list.len() as u32, 0);
                    let at = Some(list.as_mut_ptr());
                    let got = RmGetList(session, &mut needed, &mut n, at, &mut reasons);
                    if got == ERROR_SUCCESS {
                        pids.extend(list[..n as usize].iter().map(|p| p.Process.dwProcessId));
                    }
                    if got != ERROR_MORE_DATA {
                        break;
                    }
                    list.resize(needed as usize, RM_PROCESS_INFO::default());
                }
            }
            let _ = RmEndSession(session);
        }
        pids
    }

    /// GetLongPathNameW: None when the path is not there.
    pub fn long(path: &str) -> Option<String> {
        let h = HSTRING::from(path);
        let mut buf = vec![0u16; 1024];
        // SAFETY: both strings are valid for the call.
        let mut n = unsafe { GetLongPathNameW(&h, Some(&mut buf)) } as usize;
        if n > buf.len() {
            buf = vec![0u16; n];
            // SAFETY: as above.
            n = unsafe { GetLongPathNameW(&h, Some(&mut buf)) } as usize;
        }
        (n > 0 && n <= buf.len()).then(|| String::from_utf16_lossy(&buf[..n]))
    }

    pub fn fixed_drive(letter: char) -> bool {
        let root = HSTRING::from(format!("{letter}:\\"));
        // SAFETY: the string is NUL-terminated and outlives the call.
        unsafe { GetDriveTypeW(&root) == DRIVE_FIXED }
    }

    pub fn replace(tmp: &Path, path: &Path) -> io::Result<()> {
        let target = HSTRING::from(path.as_os_str());
        let source = HSTRING::from(tmp.as_os_str());
        // No flags, as .NET passes for ignoreMetadataErrors = false: a merge
        // error fails the try, and save_text retries as Save-ChatqText does.
        // SAFETY: both strings are NUL-terminated and outlive the call; the
        // backup name, exclude and reserved pointers are null as allowed.
        unsafe {
            ReplaceFileW(
                &target,
                &source,
                PCWSTR::null(),
                REPLACE_FILE_FLAGS(0),
                None,
                None,
            )
        }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
    }
}

/// libproc's own answer to who has a file open, which the libc crate does not
/// declare (xnu's libproc.h).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    const PROC_ALL_PIDS: u32 = 1;
    /// not one that only watches the file for changes
    const PROC_LISTPIDSPATH_EXCLUDE_EVTONLY: u32 = 2;

    // in libSystem, which std links
    unsafe extern "C" {
        fn proc_listpidspath(
            kind: u32,
            info: u32,
            path: *const c_char,
            flags: u32,
            buffer: *mut c_void,
            size: c_int,
        ) -> c_int;
    }

    pub fn holders(path: &Path) -> Vec<u32> {
        let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
            return Vec::new();
        };
        let mut pids = vec![0 as c_int; 1024];
        // SAFETY: the path ends with its NUL, and `size` is the buffer's.
        let bytes = unsafe {
            proc_listpidspath(
                PROC_ALL_PIDS,
                0,
                path.as_ptr(),
                PROC_LISTPIDSPATH_EXCLUDE_EVTONLY,
                pids.as_mut_ptr().cast(),
                size_of_val(pids.as_slice()) as c_int,
            )
        };
        pids.truncate(usize::try_from(bytes).unwrap_or(0) / size_of::<c_int>());
        pids.into_iter()
            .filter_map(|p| u32::try_from(p).ok().filter(|&p| p > 0))
            .collect()
    }
}

/// How long [folder_there] is given by whoever cannot wait longer.
pub const FOLDER_WAIT: Duration = Duration::from_secs(3);

/// What [folder_there] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    There,
    /// answered: no folder there
    Gone,
    /// no answer in time, which says nothing of the folder
    NoAnswer,
}

/// Whether `dir` is a folder, asked on a thread of its own and waited for no
/// longer than `wait`: a share or a mapped drive whose server is gone holds
/// the call for the network's timeout. A thread that never comes back is left
/// to itself.
pub fn folder_there(dir: &Path, wait: Duration) -> Folder {
    let dir = dir.to_path_buf();
    asked(wait, move || dir.is_dir())
}

fn asked(wait: Duration, ask: impl FnOnce() -> bool + Send + 'static) -> Folder {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(ask()));
    match rx.recv_timeout(wait) {
        Ok(true) => Folder::There,
        Ok(false) => Folder::Gone,
        Err(_) => Folder::NoAnswer,
    }
}

/// A drive Windows answers a folder test on at once: `GetDriveTypeW` says
/// fixed. A mapped drive whose server is gone (or a card reader, a disc) can
/// hold a `Path::is_dir` for the network's timeout: [folder_there] is the
/// test with a limit.
#[cfg(windows)]
pub fn is_fixed_drive(letter: char) -> bool {
    letter.is_ascii_alphabetic() && win::fixed_drive(letter.to_ascii_uppercase())
}

#[cfg(not(windows))]
pub fn is_fixed_drive(_letter: char) -> bool {
    true
}

/// An 8.3 short name in `p` expanded where the path, or a folder above it, is
/// there: what .NET's GetFullPath does. Off Windows, the path as it is.
#[cfg(windows)]
pub(crate) fn long_form(p: &str) -> String {
    if !p.contains('~') {
        return p.to_string();
    }
    let mut head = p;
    let mut tail = String::new();
    loop {
        if let Some(l) = win::long(head) {
            return format!("{l}{tail}");
        }
        match head.rfind('\\') {
            Some(i) if i > 2 => {
                tail = format!("{}{tail}", &head[i..]);
                head = &head[..i];
            }
            _ => return p.to_string(),
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn long_form(p: &str) -> String {
    p.to_string()
}

/// A JSON file read as the PowerShell `fl` reads it
/// ([json::parse_tolerant_in](crate::json::parse_tolerant_in)): None for a
/// missing file at once; a file that does not read or parse is tried 3
/// times, 100 ms apart, then None. The top level is not unrolled.
pub fn read_json(path: &Path, fl: Flavour) -> Option<Value> {
    read_json_raw(path, fl).and_then(|(_, t)| t.value)
}

/// [read_json], keeping the bytes read and whether the read was `repaired`
/// or `lossy` (SPEC 2.2), for a caller that may write the file back. The
/// value is always Some.
pub fn read_json_raw(path: &Path, fl: Flavour) -> Option<(Vec<u8>, Tolerant)> {
    for _ in 0..3 {
        match fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Ok(b) => {
                let t = crate::json::parse_tolerant_in(&b, fl);
                if t.value.is_some() {
                    return Some((b, t));
                }
            }
            Err(_) => {}
        }
        sleep(Duration::from_millis(100));
    }
    None
}

/// `Set-Content -Encoding ASCII -Value <text>`: the text and the platform's
/// newline. Not atomic, as Set-Content is not.
pub fn write_ascii_line(path: &Path, text: &str) -> io::Result<()> {
    let ascii: String = text
        .chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect();
    fs::write(path, format!("{ascii}{}", crate::paths::NEWLINE))
}

/// One try at the watcher lock, as the PS loop opens it:
/// `[IO.File]::Open(path, OpenOrCreate, ReadWrite, None)`. Held for as long
/// as the returned file lives.
pub fn try_lock(path: &Path) -> io::Result<File> {
    let f = open_none(path, true)?;
    #[cfg(unix)]
    unix_lock(&f)?;
    Ok(f)
}

/// The lock file opened with no sharing, or
/// None when `wait` runs out (PowerShell's is 3 s). The lock's folder is made
/// first. Each wait between tries is 15 to
/// 60 ms of its own, so two writers retrying in step do not take turns
/// forever. Held for as long as the returned file lives, as [try_lock]'s is.
pub fn lock_for(path: &Path, wait: Duration) -> Option<File> {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let until = std::time::Instant::now() + wait;
    loop {
        match try_lock(path) {
            Ok(f) => return Some(f),
            Err(_) if std::time::Instant::now() > until => return None,
            Err(_) => {
                use std::hash::{BuildHasher, RandomState};
                // std's hasher keys are the OS's, so each call is a new word
                let ms = 15 + RandomState::new().hash_one(until) % 45;
                sleep(Duration::from_millis(ms));
            }
        }
    }
}

/// [Test-ChatqLockHeld](src/shell.ps1): a missing file is not held, nor a
/// directory (`File.Exists` is false for one); one that opens with no
/// sharing is not held; any failure to open means held, a read-only one
/// too (native/vectors/overlay-watcher.json).
pub fn lock_held(path: &Path) -> bool {
    if !file_exists(path) {
        return false;
    }
    match open_none(path, false) {
        Ok(f) => {
            #[cfg(unix)]
            return unix_lock(&f).is_err();
            #[cfg(not(unix))]
            {
                drop(f);
                false
            }
        }
        Err(_) => true,
    }
}

/// `[IO.File]::Exists` on Windows: the attributes of the path itself, a
/// link not followed, and not a directory. A file symlink whose target is
/// gone exists, so it is held, as the open then fails; a directory
/// symlink does not (both PowerShells, native/vectors/overlay-watcher.json).
#[cfg(windows)]
fn file_exists(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY == 0)
}

#[cfg(not(windows))]
fn file_exists(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file())
}

#[cfg(windows)]
fn open_none(path: &Path, create: bool) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(create)
        .share_mode(0)
        .open(path)
}

#[cfg(not(windows))]
fn open_none(path: &Path, create: bool) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(create)
        .open(path)
}

/// Another process holds
/// the file open for writing - opening it for reading while asking that no
/// writer stays fails with a sharing violation. A missing file or any other
/// error is not held; so is every file off Windows.
/// Deferred: DEFERRED.md "Codex sidebar delivery is Windows-only"
#[cfg(windows)]
pub fn write_held(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
}

#[cfg(not(windows))]
pub fn write_held(_path: &Path) -> bool {
    false
}

/// The processes that have `path` open, by Windows' Restart Manager or a
/// Mac's libproc, this one left out: who runs the chat behind a rollout or a
/// presence lock. Empty where it will not say, and on any other system.
#[cfg(any(windows, target_os = "macos"))]
pub fn holders(path: &Path) -> Vec<u32> {
    #[cfg(windows)]
    let mut pids = win::holders(path);
    #[cfg(target_os = "macos")]
    let mut pids = mac::holders(path);
    pids.retain(|&p| p != std::process::id());
    pids
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn holders(_path: &Path) -> Vec<u32> {
    Vec::new()
}

/// .NET's FileShare.None on Unix is `flock(LOCK_EX|LOCK_NB)`; std's
/// try_lock is that call.
#[cfg(unix)]
fn unix_lock(f: &File) -> io::Result<()> {
    f.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => io::Error::from(io::ErrorKind::WouldBlock),
        fs::TryLockError::Error(e) => e,
    })
}

/// Appends once, the file opened for append and closed again, so another
/// appender between two lines never interleaves within one.
pub fn append(path: &Path, text: &str) -> io::Result<()> {
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(text.as_bytes())
}

/// The SHA-256 of a file as 64 lowercase hex digits, read in 64 KB pieces:
/// what the setup export shows for its zip, for the user to compare by eye
/// with the one the import shows (docs/maintenance-spec.md 5.1.3).
pub fn sha256_file(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The SHA-256 of bytes in memory as 64 lowercase hex digits: the setup
/// export's plan id is the first 16 of it over the plan's text
/// (docs/maintenance-spec.md 4.3).
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_private_save_replaces_the_file_and_leaves_no_copy_aside() {
        let dir = std::env::temp_dir().join(format!("fsx-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("data").join("config.json");
        super::save_private(&path, "one").unwrap();
        std::fs::write(dir.join("data").join("config.json.tmp"), "left over").unwrap();
        super::save_private(&path, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert!(!dir.join("data").join("config.json.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Off Windows nothing seals a key: a new file, one that replaces a
    /// readable one and one over a left-over copy aside are all the owner's.
    #[cfg(unix)]
    #[test]
    fn a_private_save_is_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("fsx-mode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let tmp = dir.join("config.json.tmp");
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let open = |p: &std::path::Path, m: u32| {
            std::fs::write(p, "x").unwrap();
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        };
        super::save_private(&path, "new").unwrap();
        assert_eq!(mode(&path), 0o600);
        open(&path, 0o644);
        super::save_private(&path, "replaced").unwrap();
        assert_eq!(mode(&path), 0o600);
        open(&tmp, 0o666);
        super::save_private(&path, "over a leftover").unwrap();
        assert_eq!(mode(&path), 0o600);
        assert!(!tmp.exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "over a leftover");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_listing_sorts_as_ntfs_names_do() {
        // by upper case, so '_' is after every letter and case is nothing;
        // '\u{df}' has no one upper-case letter and stays where it is
        let mut names = vec![
            "b.json",
            "_x",
            "A.json",
            "a",
            "c",
            "99999999999.json",
            "100.json",
            "\u{df}",
            "S",
            "t",
            "B",
        ];
        sort_listing(&mut names, |n| OsString::from(*n));
        assert_eq!(
            names,
            [
                "100.json",
                "99999999999.json",
                "a",
                "A.json",
                "B",
                "b.json",
                "c",
                "S",
                "t",
                "_x",
                "\u{df}"
            ]
        );
        // two that differ in case alone: one order, whatever came in
        let mut pair = vec!["x", "X"];
        sort_listing(&mut pair, |n| OsString::from(*n));
        assert_eq!(pair, ["X", "x"]);
    }

    #[test]
    fn list_dir_gives_every_entry_in_that_order() {
        let d = std::env::current_exe()
            .expect("the test binary")
            .parent()
            .expect("its folder")
            .join("list-dir-order");
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("b")).expect("a folder");
        for f in ["c", "A", "_d"] {
            fs::write(d.join(f), "x").expect("a file");
        }
        let names: Vec<OsString> = list_dir(&d)
            .expect("listed")
            .iter()
            .map(fs::DirEntry::file_name)
            .collect();
        assert_eq!(names, ["A", "b", "c", "_d"]);
        assert!(list_dir(&d.join("none")).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn dots_are_dropped_by_text() {
        for (from, to) in [
            ("/h/claude/../claude/./projects", "/h/claude/projects"),
            ("/h/..", "/"),
            ("/..", "/"),
            ("/a/b/", "/a/b"),
        ] {
            assert_eq!(drop_dots(Path::new(from)), PathBuf::from(to), "{from}");
        }
    }

    use super::*;

    #[test]
    fn sha256_hex_is_the_known_digest_in_lowercase_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_file_is_the_known_digest_in_lowercase_hex() {
        let d = dir("sha256");
        let p = d.join("abc.txt");
        fs::write(&p, b"abc").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        fs::write(&p, b"").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert!(sha256_file(&d.join("missing")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_rollout_another_process_writes_is_write_held_and_a_free_or_missing_one_is_not() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("write-held");
        let p = d.join("rollout.jsonl");
        fs::write(&p, b"x").unwrap();
        assert!(!write_held(&p));
        let w = OpenOptions::new()
            .write(true)
            .share_mode(1 | 2)
            .open(&p)
            .unwrap();
        assert!(write_held(&p));
        drop(w);
        assert!(!write_held(&p));
        assert!(!write_held(&d.join("missing")));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_holders_of_a_file_are_the_other_processes_that_have_it_open() {
        use std::process::{Command, Stdio};
        let d = dir("holders");
        let p = d.join("held file.jsonl");
        fs::write(&p, b"x").unwrap();
        // this process is left out
        let mine = File::open(&p).unwrap();
        assert!(holders(&p).is_empty());
        drop(mine);
        // a child that keeps the file as its stdin until it is ended
        let (exe, args): (_, &[&str]) = if cfg!(windows) {
            ("ping", &["-n", "60", "127.0.0.1"])
        } else {
            ("sleep", &["60"])
        };
        let mut child = Command::new(exe)
            .args(args)
            .stdin(File::open(&p).unwrap())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let got = holders(&p);
        let _ = child.kill();
        let _ = child.wait();
        assert!(got.contains(&child.id()), "{got:?}");
        assert!(holders(&p).is_empty());
        assert!(holders(&d.join("missing")).is_empty());
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-fsx")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_replaces_and_leaves_no_tmp() {
        let d = dir("save");
        let p = d.join("a.json");
        save_text(&p, "one").unwrap();
        save_text(&p, "two ·").unwrap();
        assert_eq!(fs::read(&p).unwrap(), "two ·".as_bytes());
        assert!(!d.join("a.json.tmp").exists());
    }

    /// The chat index, while a reader has it: the save waits the reader out.
    #[cfg(windows)]
    #[test]
    fn save_waits_out_a_reader_that_has_the_file_a_moment() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir("save-held");
        let p = d.join("index.csv");
        fs::write(&p, "one").unwrap();
        // FILE_SHARE_READ alone: no replacing it while it is open
        let reader = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&p)
            .unwrap();
        let t = std::thread::spawn(move || {
            sleep(Duration::from_millis(250));
            drop(reader);
        });
        save_text(&p, "two").unwrap();
        t.join().unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
    }

    #[test]
    fn update_never_brings_a_file_back() {
        let d = dir("update");
        let p = d.join("a.json");
        assert!(!update_text(&p, "one").unwrap());
        assert!(!p.exists());
        assert!(!d.join("a.json.tmp").exists());
        fs::write(&p, "one").unwrap();
        assert!(update_text(&p, "two").unwrap());
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert!(!d.join("a.json.tmp").exists());
    }

    #[test]
    fn lock_excludes_and_probes() {
        let d = dir("lock");
        let p = d.join("watcher.lock");
        assert!(!lock_held(&p));
        let held = try_lock(&p).unwrap();
        assert!(lock_held(&p));
        assert!(try_lock(&p).is_err());
        drop(held);
        assert!(!lock_held(&p));
    }

    #[test]
    fn lock_for_makes_its_folder_and_gives_up_when_held() {
        let d = dir("lock-for");
        let p = d.join("deeper").join("signal.lock");
        let held = lock_for(&p, Duration::from_millis(200)).expect("a lock in a new folder");
        let t = std::time::Instant::now();
        assert!(lock_for(&p, Duration::from_millis(150)).is_none());
        assert!(t.elapsed() >= Duration::from_millis(150));
        drop(held);
        assert!(lock_for(&p, Duration::from_millis(200)).is_some());
    }

    #[test]
    fn json_read_with_a_bom() {
        let d = dir("read");
        let p = d.join("x.json");
        fs::write(&p, b"\xEF\xBB\xBF{\"id\":\"a\"}").unwrap();
        assert_eq!(read_json(&p, Flavour::Core).unwrap()["id"], "a");
        assert!(read_json(&d.join("missing.json"), Flavour::Core).is_none());
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;

    #[test]
    fn a_folder_that_does_not_answer_is_neither_there_nor_gone() {
        let quick = Duration::from_millis(20);
        assert_eq!(asked(quick, || true), Folder::There);
        assert_eq!(asked(quick, || false), Folder::Gone);
        let slow = asked(quick, || {
            std::thread::sleep(Duration::from_secs(1));
            true
        });
        assert_eq!(slow, Folder::NoAnswer);
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(folder_there(here, FOLDER_WAIT), Folder::There);
        assert_eq!(folder_there(&here.join("nope"), FOLDER_WAIT), Folder::Gone);
    }
}
