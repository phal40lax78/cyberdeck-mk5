//! The registry and what makes an entry alive: the registry's read, the
//! process test of an entry, the registry branch of the live sessions
//! ([live_sessions]) and which pids still hold a chat ([still_there]). Moved
//! from the overlay collector's `registry`, which re-exports each at its old
//! path and keeps `what_runs` (the 10 s liveness refresh, `$alive`, `$live`,
//! `$order`, `$held`) and a wrapper for [is_session_alive] that takes its
//! `Seams`. Pinned by native/vectors/overlay-registry.json and, for the three
//! new functions, native/vectors/show-fresh.json.

use super::procs::is_claude_or_node;
use super::types::{CiMap, CiSet, Entry, Proc};
use crate::fsx::list_dir;
use crate::json::{self, ieq, to_ps_string, truthy};
use crate::time::{Flavour, Zone};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The `status` words this version knows: `busy`, `waiting` and `idle`, which
/// Claude Code documents, and `shell` - at the prompt with a background shell
/// still out - which its own list has beside them (the VS Code extension
/// 2.1.358; `claude agents --json` says busy for it). It reads as written and
/// is at rest here, as before: the transcript's background work is what holds
/// such a chat.
pub const STATUS_WORDS: [&str; 4] = ["busy", "waiting", "idle", "shell"];

/// A word outside [STATUS_WORDS] reads as `busy`, so nothing takes a chat at
/// some new work for one at rest: (the status, the word as written or `""`).
fn known_status(status: String) -> (String, String) {
    if status.is_empty() || STATUS_WORDS.iter().any(|w| ieq(w, &status)) {
        (status, String::new())
    } else {
        ("busy".into(), status)
    }
}

/// `$Ctx.Registry`: by file path, `@{ Key = "<Length>|<LastWriteTimeUtc.Ticks>"; Entry }`.
#[derive(Clone, Debug, Default)]
pub struct RegistryCache {
    pub files: CiMap<(String, Entry)>,
}

/// .NET ticks at 1601-01-01, the FILETIME epoch.
const FILETIME_TICKS: i64 = 504_911_232_000_000_000;
/// FILETIME at 1970-01-01.
const FILETIME_UNIX: i64 = 116_444_736_000_000_000;
/// The process test's 3 s, in FILETIME ticks.
const PROC_START_SLACK: i128 = 30_000_000;

// `\d` is Nd in .NET and in `regex`, but .NET tests one UTF-16 unit at a
// time, so a digit past the BMP (a surrogate pair) is none: the name's
// class is cut to the BMP. (FILETIME_DIGITS keeps `regex`'s: such a digit
// fails the `[int64]` after it, whose catch lets the entry pass as no
// match does.) `$` takes a final `\n`, which [no_final_lf] cuts first.
static REGISTRY_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^[\p{Nd}&&[\x{0}-\x{FFFF}]]+\.json$").expect("regex"));
static FILETIME_DIGITS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{17,}$").expect("regex"));
static WIN32_DOMAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^win32:(.+)$").expect("regex"));

/// .NET's `$`: the end, or just before a `\n` that ends the text.
fn no_final_lf(s: &str) -> &str {
    s.strip_suffix('\n').unwrap_or(s)
}

/// The registry over `<claudeHome>/sessions`. Err(message) where a pid
/// `[int]` cannot cast; the cache is then left unpruned.
pub fn read_registry(
    dir: &Path,
    cache: &mut RegistryCache,
    fl: Flavour,
) -> Result<Vec<Entry>, String> {
    if dir.as_os_str().is_empty() || !dir.exists() {
        return Ok(Vec::new());
    }
    let mut seen = CiSet::new();
    let mut out = Vec::new();
    let mut files = list_files(dir);
    if fl == Flavour::Core {
        // pwsh 7 sorts a folder's listing by the culture; for names of ASCII
        // digits that is this order
        files.sort_by_cached_key(|f| {
            f.name
                .encode_utf16()
                .map(|u| {
                    if (0x61..=0x7a).contains(&u) {
                        u - 0x20
                    } else {
                        u
                    }
                })
                .collect::<Vec<u16>>()
        });
    }
    for f in files {
        if !REGISTRY_NAME.is_match(&f.name) {
            continue;
        }
        let key = format!("{}|{}", f.len, f.ticks);
        let full = f.full;
        seen.insert(full.clone(), ());
        let hit = cache.files.get(&full).cloned();
        if let Some((k, e)) = &hit
            && k == &key
        {
            out.push(e.clone());
            continue;
        }
        // one try, no waiting: a file caught mid-write reads again next
        // pass, and until then the last good copy stands
        let o = std::fs::read(&full)
            .ok()
            .and_then(|b| json::parse_tolerant_in(&b, fl).value)
            .and_then(|v| unroll(v, fl));
        let pid = o.as_ref().and_then(member_pid);
        if !truthy(o.as_ref()) || !truthy(pid.as_ref()) {
            if let Some((_, e)) = hit {
                out.push(e);
            }
            continue;
        }
        // not guarded: one pid that does not cast throws the
        // whole registry away
        let pid = pid.expect("truthy");
        let Some(pid_n) = crate::jobs::ps_int(Some(&pid), fl) else {
            return Err(format!(
                "Cannot convert value \"{}\" to type \"System.Int32\".",
                to_ps_string(Some(&pid))
            ));
        };
        let fields = o.as_ref().filter(|v| v.is_object());
        let s = |name: &str| ps_string_field(json::get(fields, name), fl);
        let raw = |name: &str| json::get(fields, name).cloned();
        // only a string is a word; anything else reads as it did
        let (status, status_word) = match raw("status") {
            Some(Value::String(_)) => known_status(s("status")),
            _ => (s("status"), String::new()),
        };
        let mut e = Entry {
            pid: pid_n,
            session_id: s("sessionId"),
            cwd: s("cwd"),
            status,
            status_word,
            waiting_for: raw("waitingFor"),
            name: s("name"),
            kind: s("kind"),
            proc_start: raw("procStart"),
            started_at: raw("startedAt"),
            updated_at: raw("updatedAt"),
            status_updated_at: raw("statusUpdatedAt"),
            pid_domain: s("pidDomain"),
            entrypoint: s("entrypoint"),
            version: s("version"),
        };
        // the same session still in the same status keeps the time it was
        // first seen in it: Claude Code stamps statusUpdatedAt on every write
        if let Some((_, h)) = &hit
            && truthy(h.status_updated_at.as_ref())
            && ieq(&h.session_id, &e.session_id)
            && ieq(&h.status, &e.status)
        {
            e.status_updated_at = h.status_updated_at.clone();
        }
        cache.files.insert(full, (key, e.clone()));
        out.push(e);
    }
    cache.files.retain(|k, _| seen.contains_key(k));
    Ok(out)
}

struct Listed {
    name: String,
    full: String,
    len: u64,
    /// LastWriteTimeUtc.Ticks
    ticks: i64,
}

/// `Get-ChildItem -LiteralPath $Dir -Filter *.json -File`: files only, not
/// Hidden ones (no `-Force`; a System file is listed), in its order
/// ([list_dir]).
fn list_files(dir: &Path) -> Vec<Listed> {
    let Ok(rd) = list_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for d in rd {
        let Ok(m) = d.metadata() else { continue };
        let Some((len, ticks)) = plain_file(&m) else {
            continue;
        };
        let name = d.file_name().to_string_lossy().into_owned();
        if !ends_ci(&name, ".json") {
            continue;
        }
        out.push(Listed {
            full: dir.join(&name).to_string_lossy().into_owned(),
            name,
            len,
            ticks,
        });
    }
    out
}

fn ends_ci(s: &str, suffix: &str) -> bool {
    let n = s.len();
    n >= suffix.len()
        && s.is_char_boundary(n - suffix.len())
        && s[n - suffix.len()..].eq_ignore_ascii_case(suffix)
}

#[cfg(windows)]
fn plain_file(m: &std::fs::Metadata) -> Option<(u64, i64)> {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const DIRECTORY: u32 = 0x10;
    if m.file_attributes() & (HIDDEN | DIRECTORY) != 0 {
        return None;
    }
    Some((m.file_size(), FILETIME_TICKS + m.last_write_time() as i64))
}

#[cfg(not(windows))]
fn plain_file(m: &std::fs::Metadata) -> Option<(u64, i64)> {
    if !m.is_file() {
        return None;
    }
    let t = m.modified().ok()?;
    let ticks = match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => (d.as_nanos() / 100) as i64,
        Err(e) => -((e.duration().as_nanos() / 100) as i64),
    };
    Some((m.len(), FILETIME_TICKS + FILETIME_UNIX + ticks))
}

/// `$o` as `... | ConvertFrom-Json` assigns it: pwsh 7 unrolls a top-level
/// list (none is `$null`, one is that item); 5.1 keeps it whole.
fn unroll(v: Value, fl: Flavour) -> Option<Value> {
    match v {
        Value::Array(mut a) if fl == Flavour::Core => match a.len() {
            0 => None,
            1 => a.pop(),
            _ => Some(Value::Array(a)),
        },
        v => Some(v),
    }
}

/// `$o.pid`: an object's member, case-blind; on a list, member enumeration
/// as both PowerShells do it: every object item gives its `pid` or `$null`,
/// a list item is enumerated in turn, any other item gives nothing; one
/// result is itself, none `$null`.
fn member_pid(o: &Value) -> Option<Value> {
    fn walk(a: &[Value], out: &mut Vec<Value>) {
        for x in a {
            match x {
                Value::Object(_) => {
                    out.push(json::get(Some(x), "pid").cloned().unwrap_or(Value::Null))
                }
                Value::Array(inner) => walk(inner, out),
                _ => {}
            }
        }
    }
    match o {
        Value::Object(_) => json::get(Some(o), "pid").cloned(),
        Value::Array(a) => {
            let mut found = Vec::new();
            walk(a, &mut found);
            match found.len() {
                0 => None,
                1 => found.pop(),
                _ => Some(Value::Array(found)),
            }
        }
        _ => None,
    }
}

/// `[string]` of the field `name` of `o`. pwsh 7's ConvertFrom-Json has made
/// a `[datetime]` of an ISO or `/Date(ms)/` string, which `[string]` gives
/// as `MM/dd/yyyy HH:mm:ss`; whether a string is one depends on the string
/// alone, so it is asked of the string by itself.
fn ps_string_field(v: Option<&Value>, fl: Flavour) -> String {
    if fl == Flavour::Core
        && let Some(Value::String(s)) = v
        && let Some(w) = core_date(s)
    {
        return w.format("%m/%d/%Y %H:%M:%S").to_string();
    }
    to_ps_string(v)
}

/// The wall-clock time of the `[datetime]` pwsh 7's ConvertFrom-Json makes
/// of `s`, if it makes one (a zone offset taken at this machine's).
pub fn core_date(s: &str) -> Option<NaiveDateTime> {
    let doc = serde_json::to_vec(&serde_json::json!({ "v": s })).ok()?;
    let local = chrono::FixedOffset::east_opt(Zone::Local.offset_at(Utc::now()))?;
    let found = json::ps_dates_in(&doc, Flavour::Core, local);
    let (_, o) = found.first()?;
    NaiveDateTime::parse_from_str(o.get(..19)?, "%Y-%m-%dT%H:%M:%S").ok()
}

/// An entry's process test: a `claude*`/`node*` process whose start is
/// within 3 s of `procStart` (when that is 17+ digits).
pub fn is_claude_process(p: Option<&Proc>, proc_start: Option<&Value>) -> bool {
    let Some(p) = p else { return false };
    if !is_claude_or_node(&p.name) {
        return false;
    }
    // a FILETIME on Windows; macOS writes a date string, which says nothing
    // this comparison could use
    let text = to_ps_string(proc_start);
    if FILETIME_DIGITS.is_match(no_final_lf(&text)) {
        // StartTime unreadable, or [int64] throwing: the catch lets it pass
        if let (Some(created), Some(want)) = (p.created, ps_int64(proc_start, Flavour::Desktop))
            && (i128::from(created) - i128::from(want)).abs() > PROC_START_SLACK
        {
            return false;
        }
    }
    true
}

/// Is the session alive, over the pass's `claude*`/`node*` processes:
/// the seam, then pidDomain, then the process, then startedAt, whose
/// `[int64]` is the host's edition's (white space alone is 0 on pwsh 7, so
/// 1970, and throws on 5.1). `seam`: when set it replaces the whole check,
/// per entry. It is not the fresh-snapshot check of the idle-process stop
/// (`StopSeams.alive`). `machine` is `$env:COMPUTERNAME`.
pub fn is_session_alive(
    e: &Entry,
    procs: &HashMap<u32, Proc>,
    zone: Zone,
    seam: Option<&dyn Fn(&Entry) -> bool>,
    machine: &str,
    fl: Flavour,
) -> bool {
    if let Some(seam) = seam {
        return seam(e);
    }
    if e.pid == 0 {
        return false;
    }
    // "win32:<host>": a registry synced in from another machine names its own
    if let Some(c) = WIN32_DOMAIN.captures(no_final_lf(&e.pid_domain))
        && !ieq(&c[1], machine)
    {
        return false;
    }
    let pr = u32::try_from(e.pid).ok().and_then(|p| procs.get(&p));
    if !is_claude_process(pr, e.proc_start.as_ref()) {
        return false;
    }
    let pr = pr.expect("a claude process");
    if truthy(e.started_at.as_ref())
        && let Some(ms) = ps_int64(e.started_at.as_ref(), fl)
        && let Some(began) = from_unix_ms(ms).map(|t| zone.wall(t))
        && let Some(started) = pr
            .created
            .and_then(instant_of_filetime)
            .map(|t| zone.wall(t))
        && started - began > Duration::seconds(10)
    {
        // one-sided: a process started more than 10 s after the session did
        // is a later one with its pid
        return false;
    }
    true
}

/// `[DateTimeOffset]::FromUnixTimeMilliseconds`: None where it throws.
fn from_unix_ms(ms: i64) -> Option<DateTime<Utc>> {
    if !(-62_135_596_800_000..=253_402_300_799_999).contains(&ms) {
        return None;
    }
    DateTime::<Utc>::from_timestamp_millis(ms)
}

/// `DateTime.FromFileTime`'s instant.
fn instant_of_filetime(ft: u64) -> Option<DateTime<Utc>> {
    let t = i64::try_from(ft).ok()? - FILETIME_UNIX;
    DateTime::<Utc>::from_timestamp(
        t.div_euclid(10_000_000),
        (t.rem_euclid(10_000_000) * 100) as u32,
    )
}

/// `[int64]$v` of a value read from JSON, or None where it throws: a bool
/// 0 or 1, a fraction half to even, a string as an integer, `0x` hex or a
/// number with `,` separators, a fraction or an exponent (as `ps_int`
/// reads one, at 64 bits); lists and objects never convert.
fn ps_int64(v: Option<&Value>, fl: Flavour) -> Option<i64> {
    match v {
        None | Some(Value::Null) => Some(0),
        Some(Value::Bool(b)) => Some(i64::from(*b)),
        Some(Value::Number(n)) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => Some(i),
            (None, Some(_)) => None,
            _ => n.as_f64().and_then(round_to_i64),
        },
        Some(Value::String(s)) => {
            if s.is_empty() {
                return Some(0);
            }
            let t = s.trim();
            if t.is_empty() {
                return (fl == Flavour::Core).then_some(0);
            }
            if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                if h.is_empty() || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                return u64::from_str_radix(h, 16).ok().map(|u| u as i64);
            }
            if let Ok(i) = t.parse::<i64>() {
                return Some(i);
            }
            if t.bytes()
                .all(|b| b.is_ascii_digit() || b == b'+' || b == b'-')
            {
                // digits past a long: the double it falls back to overflows too
                return None;
            }
            ps_double_text(t).and_then(round_to_i64)
        }
        Some(_) => None,
    }
}

/// `Convert.ToInt64(double)`: half to even, out of range throws.
fn round_to_i64(f: f64) -> Option<i64> {
    let r = f.round_ties_even();
    (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0)
        .contains(&r)
        .then_some(r as i64)
}

/// A number as PowerShell's string conversion reads one: sign, digits with
/// `,` separators, fraction, exponent.
pub fn ps_double_text(t: &str) -> Option<f64> {
    static NUM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[+-]?(?:[0-9][0-9,]*(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?$")
            .expect("regex")
    });
    if !NUM.is_match(t) {
        return None;
    }
    t.replace(',', "").parse::<f64>().ok()
}

/// `registry_dir`: the Claude home over a job's or the panel's `config_dir`,
/// then `sessions`: the config dir when it is not empty, else
/// `<user_home>/.claude`. `CLAUDE_CONFIG_DIR` is never read here, which is
/// what separates it from the home `projects/<slug>` is looked for in.
pub fn registry_dir(config_dir: &str, user_home: &Path) -> PathBuf {
    let home = if config_dir.is_empty() {
        user_home.join(".claude")
    } else {
        PathBuf::from(config_dir)
    };
    home.join("sessions")
}

/// The registry branch of the live sessions: the entries that are alive
/// ([is_session_alive]), each re-made as PowerShell's `[pscustomobject]` makes
/// it, with `SessionId, Pid, Status, Kind, WaitingFor, ProcStart, StartedAt`
/// `Entrypoint`, `Version` and `StatusWord` kept and `cwd`, `name`,
/// `updated_at`, `status_updated_at` and `pid_domain` cleared.
pub fn live_sessions(
    registry: Vec<Entry>,
    procs: &HashMap<u32, Proc>,
    zone: Zone,
    seam: Option<&dyn Fn(&Entry) -> bool>,
    machine: &str,
    fl: Flavour,
) -> Vec<Entry> {
    registry
        .into_iter()
        .filter(|e| is_session_alive(e, procs, zone, seam, machine, fl))
        .map(|e| Entry {
            session_id: e.session_id,
            pid: e.pid,
            status: e.status,
            kind: e.kind,
            waiting_for: e.waiting_for,
            proc_start: e.proc_start,
            started_at: e.started_at,
            entrypoint: e.entrypoint,
            version: e.version,
            status_word: e.status_word,
            ..Entry::default()
        })
        .collect()
}

/// Which of `pids` still hold the chat, a registry file
/// naming it (case-blind) whose process is still that session. An empty
/// `pids` (a pid 0 is none, as `Where-Object { $_ }` drops it) gives empty
/// without reading; otherwise the registry under `dir` is read fresh and
/// `procs` is the caller's table of this poll. A registry that will not read
/// leaves every pid there: nothing is proven gone.
#[allow(clippy::too_many_arguments)]
pub fn still_there(
    dir: &Path,
    sid: &str,
    pids: &[i32],
    procs: &HashMap<u32, Proc>,
    zone: Zone,
    seam: Option<&dyn Fn(&Entry) -> bool>,
    machine: &str,
    fl: Flavour,
) -> Vec<i32> {
    let want: Vec<i32> = pids.iter().copied().filter(|&p| p != 0).collect();
    if want.is_empty() {
        return Vec::new();
    }
    let Ok(reg) = read_registry(dir, &mut RegistryCache::default(), fl) else {
        return want;
    };
    want.into_iter()
        .filter(|&p| {
            reg.iter().any(|e| {
                e.pid == p
                    && ieq(&e.session_id, sid)
                    && is_session_alive(e, procs, zone, seam, machine, fl)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int64_casts_as_powershell_does() {
        let s = |t: &str| ps_int64(Some(&Value::from(t)), Flavour::Desktop);
        assert_eq!(s("134346197461820071"), Some(134_346_197_461_820_071));
        assert_eq!(s("134346197461820071\n"), Some(134_346_197_461_820_071));
        assert_eq!(s("99999999999999999999"), None);
        assert_eq!(s("2.5"), Some(2));
        assert_eq!(s("abc"), None);
        assert_eq!(ps_int64(Some(&Value::from(3.5)), Flavour::Desktop), Some(4));
    }

    #[test]
    fn a_status_word_not_known_reads_as_busy() {
        let dir = std::env::temp_dir().join(format!("chatq-status-word-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("7.json");
        let mut cache = RegistryCache::default();
        let read = |status: &str, at: i32, cache: &mut RegistryCache| {
            let body = format!(r#"{{"pid":7,"sessionId":"s",{status}"statusUpdatedAt":{at}}}"#);
            std::fs::write(&p, body).unwrap();
            let e = read_registry(&dir, cache, Flavour::Desktop)
                .unwrap()
                .remove(0);
            (e.status, e.status_word, e.status_updated_at)
        };
        let is = |got: (String, String, Option<Value>), status: &str, word: &str| {
            assert_eq!((got.0.as_str(), got.1.as_str()), (status, word));
        };
        for w in ["busy", "waiting", "idle", "shell", "Busy"] {
            is(read(&format!(r#""status":"{w}","#), 1, &mut cache), w, "");
        }
        is(read(r#""status":"","#, 1, &mut cache), "", "");
        is(read("", 1, &mut cache), "", "");
        is(read(r#""status":5,"#, 1, &mut cache), "5", "");
        is(
            read(r#""status":"compacting","#, 10, &mut cache),
            "busy",
            "compacting",
        );
        // the carry holds across a rewrite that left it where it was
        let got = read(r#""status":"compacting","#, 2000, &mut cache);
        assert_eq!(got.2, Some(Value::from(10)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_filetime_is_its_instant() {
        let t = instant_of_filetime(FILETIME_UNIX as u64 + 15).unwrap();
        assert_eq!(t.timestamp_nanos_opt(), Some(1500));
    }

    fn entry(pid: i32, sid: &str) -> Entry {
        Entry {
            pid,
            session_id: sid.into(),
            cwd: "C:/w".into(),
            name: "n".into(),
            status: "busy".into(),
            kind: "interactive".into(),
            waiting_for: Some(Value::from("x")),
            proc_start: Some(Value::from("1")),
            started_at: Some(Value::from(2)),
            updated_at: Some(Value::from(3)),
            status_updated_at: Some(Value::from(4)),
            pid_domain: "win32:BOX".into(),
            entrypoint: "claude-vscode".into(),
            version: "2.0".into(),
            status_word: "w".into(),
        }
    }

    #[test]
    fn the_re_map_clears_four_fields_and_keeps_ten() {
        let always = |_: &Entry| true;
        let got = live_sessions(
            vec![entry(7, "S")],
            &HashMap::new(),
            Zone::Local,
            Some(&always),
            "BOX",
            Flavour::Desktop,
        );
        assert_eq!(got.len(), 1);
        let e = &got[0];
        assert_eq!(
            (
                e.session_id.as_str(),
                e.pid,
                e.status.as_str(),
                e.kind.as_str()
            ),
            ("S", 7, "busy", "interactive")
        );
        assert_eq!(e.waiting_for, Some(Value::from("x")));
        assert_eq!(e.proc_start, Some(Value::from("1")));
        assert_eq!(e.started_at, Some(Value::from(2)));
        assert_eq!(e.entrypoint, "claude-vscode");
        assert_eq!(e.cwd, "");
        assert_eq!(e.name, "");
        assert_eq!(e.updated_at, None);
        assert_eq!(e.status_updated_at, None);
        assert_eq!(e.pid_domain, "");
        assert_eq!(e.version, "2.0");
        assert_eq!(e.status_word, "w");
    }

    #[test]
    fn live_sessions_drops_the_dead() {
        let by_pid = |e: &Entry| e.pid == 1;
        let got = live_sessions(
            vec![entry(1, "A"), entry(2, "B")],
            &HashMap::new(),
            Zone::Local,
            Some(&by_pid),
            "BOX",
            Flavour::Desktop,
        );
        assert_eq!(got.iter().map(|e| e.pid).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn the_registry_dir_never_reads_the_environment() {
        let home = Path::new("U");
        assert_eq!(
            registry_dir("", home),
            Path::new("U").join(".claude").join("sessions")
        );
        assert_eq!(
            registry_dir("C:/cfg", home),
            Path::new("C:/cfg").join("sessions")
        );
    }

    #[test]
    fn still_there_is_empty_for_no_pids_and_for_no_registry() {
        let dir = Path::new("no-such-folder-for-still-there");
        let ask = |pids: &[i32]| {
            still_there(
                dir,
                "S",
                pids,
                &HashMap::new(),
                Zone::Local,
                None,
                "BOX",
                Flavour::Desktop,
            )
        };
        assert!(ask(&[]).is_empty());
        assert!(ask(&[0]).is_empty());
        // a folder with no registry: no entry names the pid
        assert!(ask(&[5]).is_empty());
    }

    /// The hook's own children under a claude - its shell and chatqd - are
    /// not taken for a claude.
    #[test]
    fn a_hooks_shell_and_chatqd_are_no_claude() {
        let p = |name: &str| Proc {
            pid: 2,
            parent: 1,
            name: name.into(),
            created: None,
        };
        assert!(is_claude_process(Some(&p("claude")), None));
        for child in ["bash", "chatqd", "cmd", "pwsh"] {
            assert!(!is_claude_process(Some(&p(child)), None), "{child}");
        }
    }
}
