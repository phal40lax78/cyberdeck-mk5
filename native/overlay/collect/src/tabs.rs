//! Open tabs: ports [Read-ChatHostFiles](src/chatrm.ps1),
//! [Read-ChatOpenTabs](src/overlay-data.ps1), the TabsAt refresh of
//! [Invoke-ChatOverlayCycle](src/overlay-data.ps1) and the snapshot's
//! `ui.tabs`, with the folders the same files name ([windows_of],
//! Read-ChatOpenWindows) as `ui.windows`. Read-only: a file PowerShell would remove (its host gone, or
//! its pid reused) is skipped as PowerShell skips it and reported in
//! `would_remove`, never removed. Vector: native/vectors/overlay-unread.json
//! (kinds `hostfiles` and `tabsDue`).

use crate::sys::procs::start_of;
use crate::tail::{invariant_date, utc, zoned_dates};
use crate::types::{CiMap, CiSet, OpenTab, OpenWindow, Pass, Proc, Seams};
use chatq_core::fsx::list_dir;
use chatq_core::json::{get, parse_dated_in, to_ps_string, truthy};
use chatq_core::time::{Flavour, Zone};
use chatq_core::utf8::read_text;
use chrono::{NaiveDateTime, TimeDelta};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One `<host pid>.json` of a folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostFile {
    pub path: PathBuf,
    pub host_pid: u32,
    pub data: Value,
}

/// What a file held when last read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostSeen {
    pub text: String,
    pub data: Value,
    /// when its host was last looked up (local wall-clock time)
    pub at: Option<NaiveDateTime>,
}

/// `$script:ChatHostFilesSeen` for one folder, by full path (case-blind).
#[derive(Clone, Debug, Default)]
pub struct HostFilesCache {
    pub seen: CiMap<HostSeen>,
}

/// Read-ChatHostFiles' result.
#[derive(Clone, Debug, Default)]
pub struct HostFilesRead {
    pub files: Vec<HostFile>,
    /// the dead or reused hosts' files PowerShell would remove
    pub would_remove: Vec<PathBuf>,
    /// what Read-ChatHostFiles throws: a file name's digits past an Int32
    /// (`[int]$Matches[1]`), which leaves the cache as it was
    pub error: Option<String>,
}

/// 100 ns ticks from 1601 (FILETIME's start) to 1970.
const EPOCH_TICKS: i64 = 116_444_736_000_000_000;

/// `[int64]$v` as PowerShell casts a JSON value; None where it throws.
fn ps_int64(v: &Value) -> Option<i64> {
    fn of_f64(f: f64) -> Option<i64> {
        let r = f.round_ties_even();
        (r.is_finite() && (-9.223_372_036_854_776e18..9.223_372_036_854_776e18).contains(&r))
            .then_some(r as i64)
    }
    match v {
        Value::Bool(b) => Some(*b as i64),
        Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => Some(i),
            (None, Some(_)) => None,
            _ => n.as_f64().and_then(of_f64),
        },
        Value::String(s) => {
            let t = s.trim();
            t.parse::<i64>()
                .ok()
                .or_else(|| t.parse::<f64>().ok().and_then(of_f64))
        }
        _ => None,
    }
}

/// `[math]::Abs(($p.StartTime - $began).TotalSeconds) -gt 300`, $began
/// `FromUnixTimeMilliseconds([int64]started)`: false where the cast or the
/// conversion throws (the `try`). A start that cannot be read is no throw:
/// PowerShell reads a getter that fails as `$null`, and `$null - $began` is
/// a span of -$began, so the pid counts as reused. Compared as instants;
/// PowerShell compares local times, an hour off across a DST change.
fn reused(created: Option<u64>, started: &Value) -> bool {
    let Some(ms) = ps_int64(started) else {
        return false;
    };
    if !(-62_135_596_800_000..=253_402_300_799_999).contains(&ms) {
        return false;
    }
    let Some(ft) = created else {
        return true;
    };
    let began = ms as i128 * 10_000 + EPOCH_TICKS as i128;
    (ft as i128 - began).abs() > 300 * 10_000_000
}

/// `$text.TrimStart([char]0xFEFF) | ConvertFrom-Json`, as `$r = ...` takes
/// it: pwsh 7 unrolls a top-level array (one item is that item, none is
/// `$null`), 5.1 hands it on whole. A string ConvertFrom-Json makes a
/// `[datetime]` of is held as its `[string]` (every field read here is
/// `[string]`ed, and a date is no number or session id either), and one out
/// of a DateTime's range throws: None, mid-write to the caller.
fn parse(text: &str, fl: Flavour, zone: Zone) -> Option<Value> {
    let t = text.trim_start_matches('\u{FEFF}');
    let (read, found) = parse_dated_in(t.as_bytes(), fl, utc());
    let mut v = read.value?;
    for (p, o) in zoned_dates(found, zone) {
        if let Some(s) = v.pointer_mut(&p) {
            *s = Value::String(invariant_date(&o));
        }
    }
    match (fl, v) {
        (Flavour::Core, Value::Array(a)) if a.len() < 2 => a.into_iter().next(),
        (_, v) => Some(v),
    }
}

/// `$f.Name -match '^(\d+)\.json$'`: the digits. ASCII digits only, where
/// .NET's `\d` takes any Unicode digit.
fn host_digits(name: &str) -> Option<&str> {
    let n = name.len().checked_sub(5)?;
    let (d, ext) = (name.get(..n)?, name.get(n..)?);
    (ext.eq_ignore_ascii_case(".json") && !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        .then_some(d)
}

/// Read-ChatHostFiles over `dir` at `wall_now`, its JSON read as the host's
/// PowerShell `fl` reads it in the machine's `zone`. Hosts are looked up in
/// `seams.procs`, the table taken once a read and only if one is due; a
/// listing that failed counts every host alive and not reused, so nothing
/// is skipped for it (PowerShell asks `Get-Process -Id`, which does not
/// fail so).
pub fn read_host_files(
    dir: &Path,
    cache: &mut HostFilesCache,
    wall_now: NaiveDateTime,
    fl: Flavour,
    zone: Zone,
    seams: &Seams,
) -> HostFilesRead {
    let mut out = HostFilesRead::default();
    let Ok(list) = list_dir(dir) else {
        return out;
    };
    let mut seen = CiMap::new();
    let mut table: Option<Option<HashMap<u32, Proc>>> = None;
    // in Get-ChildItem's order ([list_dir]): the first of a session id is the
    // one kept
    for ent in list {
        let path = ent.path();
        let is_file = ent
            .file_type()
            .is_ok_and(|t| t.is_file() || (t.is_symlink() && path.is_file()));
        if !is_file {
            continue;
        }
        let name = ent.file_name();
        let Some(digits) = name.to_str().and_then(host_digits) else {
            continue;
        };
        let Ok(host_pid) = digits.parse::<i32>() else {
            out.error = Some(format!(
                "Cannot convert value \"{digits}\" to type \"System.Int32\". Error: \"Value was either too large or too small for an Int32.\""
            ));
            return out;
        };
        let text = std::fs::read(&path).ok().map(|b| read_text(&b, fl).0);
        let key = path.to_string_lossy().into_owned();
        let c = cache.seen.get(&key);
        let same = match (c, &text) {
            (Some(c), Some(t)) => c.text == *t,
            _ => false,
        };
        let r = match (same, c, &text) {
            (true, Some(c), _) => Some(c.data.clone()),
            (_, _, Some(t)) => parse(t, fl, zone),
            _ => None,
        };
        let mut at = if same { c.and_then(|c| c.at) } else { None };
        let due = match at {
            None => true,
            Some(a) => wall_now - a >= TimeDelta::seconds(10) || a > wall_now,
        };
        if due {
            let t = table.get_or_insert_with(|| {
                (seams.procs)().map(|l| l.into_iter().map(|p| (p.pid, p)).collect())
            });
            let gone = match t {
                None => false,
                Some(m) => match m.get(&(host_pid as u32)) {
                    None => true,
                    Some(p) => match get(r.as_ref(), "started") {
                        // the table reads the start of the claude and node processes
                        // and their parents alone: a window with no chat running is
                        // neither, and its start is read here
                        Some(s) if truthy(Some(s)) && truthy(r.as_ref()) => {
                            reused(p.created.or_else(|| start_of(p.pid)), s)
                        }
                        _ => false,
                    },
                },
            };
            if gone {
                out.would_remove.push(path);
                continue;
            }
            at = Some(wall_now);
        }
        // mid-write: not kept, so the next look parses it and looks it up
        let Some(r) = r.filter(|v| truthy(Some(v))) else {
            continue;
        };
        seen.insert(
            key,
            HostSeen {
                text: text.unwrap_or_default(),
                data: r.clone(),
                at,
            },
        );
        out.files.push(HostFile {
            path,
            host_pid: host_pid as u32,
            data: r,
        });
    }
    cache.seen = seen;
    out
}

/// `@(Get-ChatField $x 'name')`: a list's items, one value as itself, a
/// null as one null item.
pub(crate) fn items(v: Option<&Value>) -> Vec<&Value> {
    static NULL: Value = Value::Null;
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(x) => vec![x],
        None => vec![&NULL],
    }
}

/// `$sid -match '^[0-9a-fA-F-]{36}$'`, .NET's `$` letting a final `\n` past.
fn is_sid(s: &str) -> bool {
    let t = s.strip_suffix('\n').unwrap_or(s);
    t.len() == 36 && t.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// A tab's `endedAt`: epoch ms, a whole number only. A string, a bool, a
/// null or a fraction is no time (Read-ChatOpenTabs' `-is [int]`, `[long]`
/// and an integral double or decimal under 9e15).
fn ended_at(v: Option<&Value>) -> Option<i64> {
    let Some(Value::Number(n)) = v else {
        return None;
    };
    if let Some(i) = n.as_i64() {
        return Some(i);
    }
    let f = n.as_f64().filter(|f| f.is_finite())?;
    (f == f.floor() && f.abs() < 9e15).then_some(f as i64)
}

/// Read-ChatOpenTabs' loop over the files read: one tab a session id
/// (case-blind), the first file's and the first in it, but one with no
/// `job` over a job's watch tab (another window's ended job must not hide a
/// plain Claude tab); in front where any of its tabs is.
pub fn tabs_of(files: &[HostFile]) -> Vec<OpenTab> {
    let mut out: Vec<OpenTab> = Vec::new();
    let mut seen: CiMap<usize> = CiMap::new();
    for h in files {
        let window = to_ps_string(get(Some(&h.data), "window"));
        for t in items(get(Some(&h.data), "tabs")) {
            let sid = to_ps_string(get(Some(t), "sessionId"));
            if !is_sid(&sid) {
                continue;
            }
            let front = truthy(get(Some(t), "front"));
            let shared = truthy(get(Some(t), "shared"));
            let tab = OpenTab {
                front,
                shared,
                session_id: sid,
                cwd: to_ps_string(get(Some(t), "cwd")),
                label: to_ps_string(get(Some(t), "label")),
                window: window.clone(),
                host_pid: h.host_pid,
                provider: to_ps_string(get(Some(t), "provider")),
                job: to_ps_string(get(Some(t), "job")),
                state: to_ps_string(get(Some(t), "state")),
                title: to_ps_string(get(Some(t), "title")),
                ended_at: ended_at(get(Some(t), "endedAt")),
            };
            if let Some(&i) = seen.get(&tab.session_id) {
                let front = out[i].front | tab.front;
                // a window that is sure of its tab says it for both
                let shared = out[i].shared && tab.shared;
                if !out[i].job.is_empty() && tab.job.is_empty() {
                    out[i] = tab;
                }
                out[i].front = front;
                out[i].shared = shared;
                continue;
            }
            seen.insert(tab.session_id.clone(), out.len());
            out.push(tab);
        }
    }
    out
}

/// Get-ChatFolderKey: a folder's path with `\` as `/`, its trailing `/`
/// cut and its ASCII letters lower-cased, which is what two spellings of
/// one folder share. ASCII only, so that .NET's and Rust's case tables
/// cannot part on a letter.
pub fn folder_key(path: &str) -> String {
    path.replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

/// Read-ChatOpenWindows' loop over the files read: one entry a folder of
/// each file's `folders` (the files in the order read, a file's folders in
/// its order), the first of a [folder_key] kept. A file whose `folders` is
/// missing, null or not a list gives none; so does a folder that is no
/// string or has no key.
pub fn windows_of(files: &[HostFile]) -> Vec<OpenWindow> {
    let mut out: Vec<OpenWindow> = Vec::new();
    // PowerShell's `@{}` too: a key's non-ASCII letters meet case-blind
    let mut seen = CiSet::new();
    for h in files {
        let Some(Value::Array(folders)) = get(Some(&h.data), "folders") else {
            continue;
        };
        let window = to_ps_string(get(Some(&h.data), "window"));
        for f in folders {
            let Value::String(cwd) = f else {
                continue;
            };
            let key = folder_key(cwd);
            if key.is_empty() || seen.contains_key(&key) {
                continue;
            }
            seen.insert(key, ());
            out.push(OpenWindow {
                window: window.clone(),
                cwd: cwd.clone(),
            });
        }
    }
    out
}

/// Read-ChatOpenTabs: the tabs, or what it throws; and the files it would
/// have removed.
pub fn read_open_tabs(
    dir: &Path,
    cache: &mut HostFilesCache,
    wall_now: NaiveDateTime,
    fl: Flavour,
    zone: Zone,
    seams: &Seams,
) -> (Result<Vec<OpenTab>, String>, Vec<PathBuf>) {
    let r = read_host_files(dir, cache, wall_now, fl, zone, seams);
    match r.error {
        Some(e) => (Err(e), r.would_remove),
        None => (Ok(tabs_of(&r.files)), r.would_remove),
    }
}

/// `$Ctx.Tabs`, `$Ctx.Windows`, `$Ctx.TabsAt`, and the open-tabs file cache.
#[derive(Clone, Debug, Default)]
pub struct TabsCache {
    pub tabs: Vec<OpenTab>,
    /// the folders the same read found (Read-ChatOpenWindows)
    pub windows: Vec<OpenWindow>,
    pub at: Option<NaiveDateTime>,
    pub files: HostFilesCache,
    /// the last read's files PowerShell would have removed, for the log
    pub would_remove: Vec<PathBuf>,
}

/// The cycle's 2 s rule for TabsAt and ReloadsAt: never read, 2 s or more
/// ago, or the clock gone back past it.
pub fn due(at: Option<NaiveDateTime>, now: NaiveDateTime) -> bool {
    match at {
        None => true,
        Some(a) => now - a >= TimeDelta::seconds(2) || a > now,
    }
}

/// The TabsAt refresh. Some(`open tabs: <message>`) on an error, which the
/// cycle puts in `$err`. The read is at the pass's wall time, where the
/// cycle calls Read-ChatOpenTabs with a fresh `Get-Date`. The folder is
/// read once for tabs and windows both (PowerShell reads it for each, which
/// comes to the same lists); an error empties both.
pub fn refresh_tabs(
    cache: &mut TabsCache,
    dir: &Path,
    pass: &Pass,
    fl: Flavour,
    zone: Zone,
    seams: &Seams,
) -> Option<String> {
    if !due(cache.at, pass.wall) {
        return None;
    }
    cache.at = Some(pass.wall);
    let r = read_host_files(dir, &mut cache.files, pass.wall, fl, zone, seams);
    cache.would_remove = r.would_remove;
    match r.error {
        None => {
            cache.tabs = tabs_of(&r.files);
            cache.windows = windows_of(&r.files);
            None
        }
        Some(m) => {
            cache.tabs.clear();
            cache.windows.clear();
            Some(format!("open tabs: {m}"))
        }
    }
}

/// The snapshot's `ui.tabs`: `[{sessionId, window}]`, always a list.
pub fn ui_tabs(tabs: &[OpenTab]) -> Value {
    Value::Array(
        tabs.iter()
            .map(|t| json!({ "sessionId": t.session_id, "window": t.window }))
            .collect(),
    )
}

/// The snapshot's `ui.windows`: `[{window, cwd}]`, always a list.
pub fn ui_windows(windows: &[OpenWindow]) -> Value {
    Value::Array(
        windows
            .iter()
            .map(|w| json!({ "window": w.window, "cwd": w.cwd }))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_sids_as_the_regexes_read_them() {
        assert_eq!(host_digits("100.json"), Some("100"));
        assert_eq!(host_digits("7.JSON"), Some("7"));
        assert_eq!(host_digits(".json"), None);
        assert_eq!(host_digits("x7.json"), None);
        assert!(is_sid("0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c04"));
        assert!(is_sid("0C0C0C0C-0c0c-40c0-80c0-0c0c0c0c0c04\n"));
        assert!(!is_sid("0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c0"));
    }

    #[test]
    fn a_reused_pid_is_over_300_s_apart() {
        let ms = 1_772_000_000_000_i64;
        let ft = |d: i64| Some(((ms + d) * 10_000 + EPOCH_TICKS) as u64);
        assert!(!reused(ft(300_000), &json!(ms)));
        assert!(reused(ft(300_001), &json!(ms)));
        assert!(reused(ft(-300_001), &json!(ms.to_string())));
        assert!(reused(None, &json!(ms)));
        assert!(!reused(None, &json!("abc")));
        assert!(!reused(ft(999_999), &json!("abc")));
    }

    /// A window with no chat running: the process table has its pid with no
    /// start ([crate::sys::procs::table]), which is read for the file's.
    #[cfg(windows)]
    #[test]
    fn a_window_with_no_chat_running_is_no_reused_pid() {
        let pid = std::process::id();
        let began = (start_of(pid).expect("own start") as i64 - EPOCH_TICKS) / 10_000;
        let dir = std::env::temp_dir().join(format!("chatq-host-files-{pid}"));
        std::fs::create_dir_all(&dir).unwrap();
        let read = |started: i64| {
            let f = json!({ "v": 1, "pid": pid, "started": started });
            std::fs::write(dir.join(format!("{pid}.json")), f.to_string()).unwrap();
            let seams = Seams {
                procs: Box::new(move || {
                    Some(vec![Proc {
                        pid,
                        ..Proc::default()
                    }])
                }),
                ..Seams::real()
            };
            let wall = NaiveDateTime::default();
            let (mut cache, zone) = (HostFilesCache::default(), Zone::Fixed(utc()));
            let r = read_host_files(&dir, &mut cache, wall, Flavour::Core, zone, &seams);
            (r.files.len(), r.would_remove.len())
        };
        assert_eq!(read(began), (1, 0));
        assert_eq!(read(began - 600_000), (0, 1), "a pid used again");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
