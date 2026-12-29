//! The overlay's own host-work notes: what it writes `-By overlay`, the
//! extension host of a chat and whether a note's host is alive.
//! Each VS Code chat at work - a turn, a prompt, background work, a
//! background command still running (`shell`) - noted by its window's extension host in `<dir>/<host pid>.json`, so a window that
//! goes down with no look before it still leaves its cut-offs for the
//! cut-off look. The Rust host writes data/host-work, as PowerShell's
//! does; the shadow writes data/native/host-work-shadow and holds its notes
//! against PowerShell's ([Compare]). A note of the overlay's own from before
//! it started, its host running, is taken over with its chats held as seen
//! for the 30 s grace, not dropped at once.
//!
//! Times: the 30 s, 10 min and 60 s are on the pass's wall clock, as
//! PowerShell's `$Now -` are; a file's stamp is its write time in 100 ns
//! units, compared only with itself.

use crate::background::{entry_start, instant_of_filetime, min_wall};
use crate::types::{BgInfo, CiMap, Entry, Env, JobView, Pass, Seams, TextState, fold};
use crate::unread::{PassProcs, is_code, process_chain};
use chatq_core::fsx::list_dir;
use chatq_core::fsx::{read_json, save_text};
use chatq_core::json::{eq_str, get, ieq, to_pretty, to_ps_string};
use chatq_core::time::{Instant, date_of_in, stamp_utc};
use chrono::{Duration, NaiveDateTime};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// `$script:ChatHostWorkGraceSeconds`: a chat seen working stays in its
/// host's note this long after it stops
const GRACE_S: i64 = 30;
/// `$script:ChatHostWorkRewriteMinutes`
const REWRITE_MIN: i64 = 10;
/// `$script:ChatHostWorkTheirsSeconds`: a note the extension's look wrote
/// stands this long
const THEIRS_S: i64 = 60;
/// `$script:ChatHostWorkHours`: notes older go at each write
const KEEP_HOURS: i64 = 12;

/// `$script:ChatHostAliveSeam`: (host pid, its start) to whether it runs.
pub type Alive = Box<dyn Fn(i32, Option<Instant>) -> bool + Send + Sync>;

/// An extension host.
#[derive(Clone, Debug, PartialEq)]
pub struct Host {
    pub pid: i32,
    /// its start from the process table; None where it gave none
    pub start: Option<Instant>,
}

/// A chat seen working (`$hw.Seen`).
#[derive(Clone, Debug)]
struct Seen {
    host: Host,
    sid: String,
    why: String,
    /// the background commands that ran under it (`shells` in the note)
    shells: i32,
    at: NaiveDateTime,
    /// its processes' oldest start, local wall time
    since: Option<NaiveDateTime>,
    cwd: String,
    file: String,
}

/// A note the overlay wrote, or took for written (`$hw.Notes`).
#[derive(Clone, Debug)]
struct Note {
    start: Option<Instant>,
    sig: String,
    /// None for MinValue: one taken over at the start
    at: Option<NaiveDateTime>,
    stamp: u64,
}

/// `$Ctx.HostWork`, and where the notes go.
#[derive(Default)]
pub struct State {
    /// the notes' folder; None runs none of it
    pub dir: Option<PathBuf>,
    /// the alive test in place of [alive_real], for tests
    pub alive: Option<Alive>,
    started: bool,
    /// by the chat process's folded pid key: its host, None for none
    hosts: HashMap<String, Option<Host>>,
    /// by `"<host pid>|<sid>"`
    seen: CiMap<Seen>,
    notes: BTreeMap<i32, Note>,
}

impl State {
    fn alive(&self, pid: i32, start: Option<Instant>) -> bool {
        match &self.alive {
            Some(f) => f(pid, start),
            None => alive_real(pid, start),
        }
    }
}

/// Whether the host is alive: a process with that pid that started within 5 s of
/// `start`; one whose start cannot be read, or a note with none, goes by
/// the pid alone. Get-Process's answer is the process's own start, else
/// whether the process table lists the pid.
pub fn alive_real(pid: i32, start: Option<Instant>) -> bool {
    alive_by(pid, start, &|p| {
        crate::sys::procs::table().is_some_and(|t| t.iter().any(|x| x.pid == p))
    })
}

/// [alive_real], `listed` the process table's answer.
fn alive_by(pid: i32, start: Option<Instant>, listed: &dyn Fn(u32) -> bool) -> bool {
    let Ok(p) = u32::try_from(pid) else {
        return false;
    };
    // one that exited, still open by a handle VS Code holds: Get-Process
    // lists it not
    if p == 0 || crate::sys::procs::exited(p) {
        return false;
    }
    match crate::sys::procs::start_of(p).and_then(instant_of_filetime) {
        Some(st) => start.is_none_or(|s| (st - s).num_milliseconds().abs() <= 5_000),
        None => listed(p),
    }
}

/// [alive_real] for one look over many notes ([Compare::step]): each
/// answer kept, and the process table taken once, at its first need - the
/// notes of hosts long gone, kept up to 12 h, each cost a whole table.
pub fn alive_once() -> impl Fn(i32, Option<Instant>) -> bool {
    let table: std::cell::OnceCell<Option<Vec<u32>>> = std::cell::OnceCell::new();
    let kept: std::cell::RefCell<HashMap<(i32, Option<Instant>), bool>> = Default::default();
    move |pid, start| {
        if let Some(&a) = kept.borrow().get(&(pid, start)) {
            return a;
        }
        let a = alive_by(pid, start, &|p| {
            table
                .get_or_init(|| {
                    crate::sys::procs::table().map(|t| t.iter().map(|x| x.pid).collect())
                })
                .as_ref()
                .is_some_and(|t| t.contains(&p))
        });
        kept.borrow_mut().insert((pid, start), a);
        a
    }
}

/// A file's write time in 100 ns units, 0 when there is none.
fn stamp_of(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| (d.as_nanos() / 100) as u64)
}

/// `^\d{1,9}$`, as a note's name
fn host_pid_of(name: &str) -> Option<i32> {
    let b = name.strip_suffix(".json")?;
    (!b.is_empty() && b.len() <= 9 && b.bytes().all(|c| c.is_ascii_digit()))
        .then(|| b.parse().ok())
        .flatten()
}

/// The `*.json` files of `dir`.
fn notes_in(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rd) = list_dir(dir) else {
        return Vec::new();
    };
    rd.into_iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let ext = Path::new(&n).extension()?.to_string_lossy().into_owned();
            ext.eq_ignore_ascii_case("json").then(|| (n, e.path()))
        })
        .collect()
}

/// The first Code process above the chat's, kept by the chat process's pid
/// key; None, asked again next pass, where the table or the chat's process in
/// it is missing.
fn entry_host(
    hosts: &mut HashMap<String, Option<Host>>,
    chains: &mut HashMap<String, Vec<i32>>,
    e: &Entry,
    procs: &mut PassProcs,
    seams: &Seams,
) -> Option<Host> {
    let key = fold(&e.pid_key());
    if let Some(h) = hosts.get(&key) {
        return h.clone();
    }
    let chain = process_chain(chains, e, procs, seams);
    if chain.is_empty() {
        return None;
    }
    if !procs.taken {
        procs.taken = true;
        procs.table = (seams.procs)().map(|l| l.into_iter().map(|p| (p.pid, p)).collect());
    }
    let t = procs.table.as_ref()?;
    if !t.contains_key(&(chain[0] as u32)) {
        return None;
    }
    let found = chain[1..].iter().find_map(|&p| {
        let x = t.get(&(p as u32))?;
        is_code(&x.name).then(|| Host {
            pid: p,
            start: x.created.and_then(instant_of_filetime),
        })
    });
    hosts.insert(key, found.clone());
    found
}

/// One pass of the notes, with the pass's live and alive entries, background
/// work, jobs and transcripts. Never fails: a file that cannot be read or
/// written is as PowerShell's `-EA SilentlyContinue` leaves it. The overlay's
/// own notes from before it started, whose host runs, are taken over at the
/// first pass, their chats held as seen working for the 30 s grace: a note
/// whose chats really stopped goes after it, one whose chats this overlay's
/// cold scan has yet to find stays.
/// Deferred: DEFERRED.md "Continue the chats a reload stopped"
#[allow(clippy::too_many_arguments)]
pub fn update(
    st: &mut State,
    chains: &mut HashMap<String, Vec<i32>>,
    live: &[Entry],
    alive: &[Entry],
    bg: &CiMap<BgInfo>,
    jobs: &[JobView],
    texts: &TextState,
    pass: &Pass,
    seams: &Seams,
    env: &Env,
) {
    let Some(dir) = st.dir.clone() else {
        return;
    };
    if !st.started {
        st.started = true;
        // the overlay's own notes from before it started, whose host runs,
        // their chats held as seen for the grace
        for (name, p) in notes_in(&dir) {
            let Some(hp) = host_pid_of(&name) else {
                continue;
            };
            let Some(n) = read_json(&p, env.fl) else {
                continue;
            };
            if !ieq(&to_ps_string(get(Some(&n), "by")), "overlay") {
                continue;
            }
            let ns = date_of_in(get(Some(&n), "hostStart"), env.fl, env.zone);
            if st.alive(hp, ns) {
                // Its chats are held as seen working this pass, so the 30 s
                // grace keeps the note: a fresh overlay after an Install/Try
                // restart knows background work only as its cold scan reaches
                // each transcript, and the host may go within seconds - a note
                // deleted as 'nothing at work' would leave that work no cut-off.
                // A look of this overlay's own that sees a chat overwrites it.
                for c in get(Some(&n), "chats")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let sid = to_ps_string(get(Some(c), "sessionId"));
                    let file = to_ps_string(get(Some(c), "file"));
                    let why = to_ps_string(get(Some(c), "why"));
                    if sid.is_empty()
                        || file.is_empty()
                        || !matches!(why.as_str(), "turn" | "prompt" | "background" | "shell")
                    {
                        continue;
                    }
                    st.seen.insert(
                        format!("{hp}|{sid}"),
                        Seen {
                            host: Host { pid: hp, start: ns },
                            sid,
                            why,
                            shells: shells_of(c),
                            at: pass.wall,
                            since: date_of_in(get(Some(c), "since"), env.fl, env.zone)
                                .map(|t| env.zone.wall(t)),
                            cwd: to_ps_string(get(Some(c), "cwd")),
                            file,
                        },
                    );
                }
                st.notes.insert(
                    hp,
                    Note {
                        start: ns,
                        sig: String::new(),
                        at: None,
                        stamp: stamp_of(&p),
                    },
                );
            }
        }
    }
    let mut running = CiMap::new();
    for j in jobs {
        let sid = to_ps_string(get(Some(&j.job), "sessionId"));
        if eq_str(get(Some(&j.job), "state"), "running") && !sid.is_empty() {
            running.insert(sid, ());
        }
    }
    // each chat of the window's extension, by its host
    let mut procs = PassProcs::default();
    let mut keys = BTreeSet::new();
    let mut groups: CiMap<(Host, String, Vec<&Entry>)> = CiMap::new();
    for e in live {
        if !ieq(&e.entrypoint, "claude-vscode") || e.session_id.is_empty() {
            continue;
        }
        keys.insert(fold(&e.pid_key()));
        let Some(h) = entry_host(&mut st.hosts, chains, e, &mut procs, seams) else {
            continue;
        };
        let k = format!("{}|{}", h.pid, e.session_id);
        match groups.get_mut(&k) {
            Some(g) => g.2.push(e),
            None => {
                groups.insert(k, (h, e.session_id.clone(), vec![e]));
            }
        }
    }
    st.hosts.retain(|k, _| keys.contains(k));
    let mut starts = None;
    for (k, (h, sid, es)) in groups.iter() {
        let why = if es.iter().any(|e| ieq(&e.status, "busy")) {
            "turn"
        } else if es.iter().any(|e| ieq(&e.status, "waiting")) {
            "prompt"
        } else if running.contains_key(sid) || crate::background::print_live(alive, sid) {
            ""
        } else if bg.get(sid).is_some_and(|b| b.workflows + b.agents > 0) {
            "background"
        } else if bg.get(sid).is_some_and(|b| b.shells > 0) {
            // the reload check waits for none, but a window going down ends it:
            // DEFERRED.md "Background shells and "safe to reload""
            "shell"
        } else {
            ""
        };
        let shells = match why {
            "background" | "shell" => bg.get(sid).map_or(0, |b| b.shells),
            _ => 0,
        };
        let file = texts
            .text
            .get(sid)
            .and_then(|t| t.path.as_ref())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        if why.is_empty() || file.is_empty() {
            continue;
        }
        let since = es
            .iter()
            .map(|e| entry_start(e, &mut starts, seams, env.zone))
            .filter(|s| *s > min_wall())
            .min();
        st.seen.insert(
            k.to_string(),
            Seen {
                host: h.clone(),
                sid: sid.clone(),
                why: why.into(),
                shells,
                at: pass.wall,
                since,
                cwd: es[0].cwd.clone(),
                file,
            },
        );
    }
    st.seen
        .retain(|_, s| pass.wall - s.at <= Duration::seconds(GRACE_S));
    let mut by_host: BTreeMap<i32, Vec<Seen>> = BTreeMap::new();
    for (_, s) in st.seen.iter() {
        by_host.entry(s.host.pid).or_default().push(s.clone());
    }
    let hps: BTreeSet<i32> = by_host.keys().chain(st.notes.keys()).copied().collect();
    for hp in hps {
        let mine = st.notes.get(&hp).cloned();
        let p = dir.join(format!("{hp}.json"));
        let stamp = stamp_of(&p);
        let Some(mut chats) = by_host.remove(&hp) else {
            // nothing at work there any more: the overlay's own note goes
            // while its host runs
            if let Some(m) = &mine
                && stamp != 0
                && stamp == m.stamp
                && st.alive(hp, m.start)
            {
                let _ = fs::remove_file(&p);
            }
            st.notes.remove(&hp);
            continue;
        };
        // Sort-Object: the culture's order, case-blind
        chats.sort_by_key(|c| c.sid.to_lowercase());
        let start = chats[0].host.start;
        let ms = start.map(|s| s.timestamp_millis());
        let sig = format!(
            "{}|{}",
            ms.map(|m| m.to_string()).unwrap_or_default(),
            chats
                .iter()
                .map(|c| format!("{}={}{}", c.sid, c.why, c.shells))
                .collect::<Vec<_>>()
                .join(",")
        );
        if let Some(m) = &mine
            && ieq(&m.sig, &sig)
            && stamp == m.stamp
            && m.at
                .is_some_and(|at| pass.wall - at < Duration::minutes(REWRITE_MIN))
        {
            continue;
        }
        if stamp != 0
            && !mine.as_ref().is_some_and(|m| stamp == m.stamp)
            && let Some(n) = read_json(&p, env.fl).filter(|n| !n.is_null())
        {
            // an earlier process given the same pid: the cut-off look's
            let ns = date_of_in(get(Some(&n), "hostStart"), env.fl, env.zone);
            if let (Some(ns), Some(s)) = (ns, start)
                && (ns - s).num_milliseconds().abs() > 5_000
            {
                st.notes.remove(&hp);
                continue;
            }
            // the extension's look, waiting to reload: its note stands a while
            let nat = date_of_in(get(Some(&n), "at"), env.fl, env.zone);
            if !ieq(&to_ps_string(get(Some(&n), "by")), "overlay")
                && nat.is_some_and(|t| pass.wall - env.zone.wall(t) < Duration::seconds(THEIRS_S))
            {
                continue;
            }
        }
        if !st.alive(hp, start) {
            continue;
        }
        save_note(&dir, hp, ms.unwrap_or(0), &chats, pass.now, env);
        st.notes.insert(
            hp,
            Note {
                start,
                sig,
                at: Some(pass.wall),
                stamp: stamp_of(&p),
            },
        );
    }
}

/// A note's chat's `shells`: how many background commands ran under it.
pub(crate) fn shells_of(c: &Value) -> i32 {
    get(Some(c), "shells")
        .and_then(Value::as_i64)
        .and_then(|n| i32::try_from(n).ok())
        .unwrap_or(0)
}

/// The note written `-By overlay`: the notes past 12 hours pruned,
/// then `<dir>/<hp>.json`. `host_start` is epoch ms, 0 for none.
fn save_note(dir: &Path, hp: i32, host_start: i64, chats: &[Seen], now: Instant, env: &Env) {
    let old = now - Duration::hours(KEEP_HOURS);
    for (_, f) in notes_in(dir) {
        let t = fs::metadata(&f).and_then(|m| m.modified()).ok();
        if t.is_some_and(|t| chrono::DateTime::<chrono::Utc>::from(t) < old) {
            let _ = fs::remove_file(&f);
        }
    }
    if hp <= 0 {
        return;
    }
    let hs = if host_start > 0 {
        chrono::DateTime::from_timestamp_millis(host_start)
            .map_or(Value::Null, |t| stamp_utc(t).into())
    } else {
        Value::Null
    };
    let chats: Vec<Value> = chats
        .iter()
        .map(|c| {
            let size = fs::metadata(&c.file).map_or(0, |m| m.len() as i64);
            let mut o = json!({
                "sessionId": c.sid, "cwd": c.cwd, "file": c.file, "why": c.why, "size": size,
                "since": c.since.map_or(Value::Null, |s| stamp_utc(env.zone.instant_of(&s)).into()),
            });
            if c.shells > 0 {
                o["shells"] = c.shells.into();
            }
            o
        })
        .collect();
    let o = json!({
        "v": 1, "hostPid": hp, "hostStart": hs, "at": stamp_utc(now), "chats": chats, "by": "overlay",
    });
    let _ = save_text(&dir.join(format!("{hp}.json")), &to_pretty(&o));
}

/// How many passes in a row a difference holds before the shadow logs it:
/// a chat's 30 s grace and each side's own pass make them part ways a few
/// passes at a time.
pub const HOLD: u32 = 20;

/// The shadow's look at the notes: PowerShell's overlay notes in
/// data/host-work against its own, for the hosts that run, field by field
/// (`hostPid`, `hostStart`, and each chat's `sessionId`, `cwd`, `file`,
/// `why`, `since`; `at` and `size` move with each side's write).
#[derive(Default)]
pub struct Compare {
    /// by host pid: the passes in a row its notes differed, and the last
    /// difference's key
    held: BTreeMap<String, (u32, String)>,
}

impl Compare {
    /// The lines for the log this pass: a host's notes that differ [HOLD]
    /// passes in a row, however the difference changes meanwhile; a held
    /// one that changes again, logged as it changes; and `agree` once the
    /// host's notes no longer differ.
    pub fn step(
        &mut self,
        ps_dir: &Path,
        mine_dir: &Path,
        alive: &dyn Fn(i32, Option<Instant>) -> bool,
        env: &Env,
    ) -> Vec<String> {
        let now = differences(ps_dir, mine_dir, alive, env);
        let pid_of = |k: &str| k.split(' ').next().unwrap_or("").to_string();
        let mut out = Vec::new();
        let gone: Vec<String> = self
            .held
            .keys()
            .filter(|p| !now.iter().any(|(k, _)| pid_of(k) == **p))
            .cloned()
            .collect();
        for p in gone {
            if self.held.remove(&p).is_some_and(|(n, _)| n >= HOLD) {
                out.push(format!("hostwork: {p} agree"));
            }
        }
        for (k, line) in now {
            let (n, was) = self.held.entry(pid_of(&k)).or_default();
            *n += 1;
            if *n == HOLD || (*n > HOLD && *was != k) {
                out.push(format!("hostwork: {line}"));
            }
            *was = k;
        }
        out
    }
}

/// A note's compared fields, None for no overlay note of a host that runs.
fn note_view(
    p: &Path,
    hp: i32,
    alive: &dyn Fn(i32, Option<Instant>) -> bool,
    env: &Env,
) -> Option<Value> {
    let n = read_json(p, env.fl)?;
    if !ieq(&to_ps_string(get(Some(&n), "by")), "overlay") {
        return None;
    }
    let hs = get(Some(&n), "hostStart").cloned().unwrap_or(Value::Null);
    if !alive(hp, date_of_in(Some(&hs), env.fl, env.zone)) {
        return None;
    }
    let chats: Vec<Value> = get(Some(&n), "chats")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|c| {
                    let f = |k: &str| get(Some(c), k).cloned().unwrap_or(Value::Null);
                    json!({ "sessionId": f("sessionId"), "cwd": f("cwd"), "file": f("file"), "why": f("why"), "since": f("since") })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(
        json!({ "hostPid": get(Some(&n), "hostPid").cloned().unwrap_or(Value::Null), "hostStart": hs, "chats": chats }),
    )
}

/// Each difference as (its key, its line): a note one side alone has, or
/// the fields two differ at.
fn differences(
    ps_dir: &Path,
    mine_dir: &Path,
    alive: &dyn Fn(i32, Option<Instant>) -> bool,
    env: &Env,
) -> Vec<(String, String)> {
    let mut pids = BTreeSet::new();
    for d in [ps_dir, mine_dir] {
        pids.extend(notes_in(d).iter().filter_map(|(n, _)| host_pid_of(n)));
    }
    let mut out = Vec::new();
    for hp in pids {
        let f = format!("{hp}.json");
        let a = note_view(&ps_dir.join(&f), hp, alive, env);
        let b = note_view(&mine_dir.join(&f), hp, alive, env);
        match (a, b) {
            (None, None) => {}
            (Some(_), None) => {
                out.push((format!("{hp} ps"), format!("{hp} PowerShell's note alone")))
            }
            (None, Some(_)) => out.push((
                format!("{hp} mine"),
                format!("{hp} the shadow's note alone"),
            )),
            (Some(a), Some(b)) => {
                let d = crate::diff::diff(&a, &b, &[]);
                if !d.is_empty() {
                    let at = d
                        .iter()
                        .map(|d| d.path.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push((format!("{hp} differ {at}"), format!("{hp} differ at {at}")));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_name_is_up_to_nine_digits() {
        assert_eq!(host_pid_of("123.json"), Some(123));
        assert_eq!(host_pid_of("123456789.json"), Some(123_456_789));
        assert_eq!(host_pid_of("1234567890.json"), None);
        assert_eq!(host_pid_of("12a.json"), None);
        assert_eq!(host_pid_of(".json"), None);
    }

    #[test]
    fn no_pid_is_no_host() {
        assert!(!alive_real(0, None));
        assert!(!alive_real(-4, None));
    }

    /// A host that exited while a handle to it stays open (VS Code's main
    /// process holds its extension hosts'): gone, as Get-Process has it.
    #[cfg(windows)]
    #[test]
    fn an_exited_host_held_open_is_gone() {
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "exit"])
            .spawn()
            .expect("cmd starts");
        let pid = child.id() as i32;
        child.wait().expect("cmd ends");
        // `child` still holds its handle: the pid opens, its start reads
        assert!(crate::sys::procs::start_of(pid as u32).is_some());
        assert!(!alive_real(pid, None));
        drop(child);
        assert!(alive_real(std::process::id() as i32, None));
    }

    /// A fresh overlay's note of a live host, its chat neither busy nor in
    /// the background listing yet (the cold scan has not reached it): the
    /// note stays through the 30 s grace and goes after it.
    #[test]
    fn an_adopted_note_is_held_for_the_grace() {
        use chatq_core::time::{Flavour, Zone};
        let d = std::env::temp_dir().join(format!("chatq-hostwork-adopt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let note = d.join("7.json");
        fs::write(
            &note,
            json!({ "v": 1, "hostPid": 7, "hostStart": null, "at": "2026-03-01T00:00:00Z", "by": "overlay",
                "chats": [{ "sessionId": "s", "cwd": "c", "file": "f.jsonl", "why": "background", "size": 1, "since": "2026-02-28T23:00:00Z" }] })
            .to_string(),
        )
        .unwrap();
        let mut st = State {
            dir: Some(d.clone()),
            alive: Some(Box::new(|_, _| true)),
            ..Default::default()
        };
        let mut env = Env::real(Flavour::Desktop);
        env.zone = Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap());
        let seams = Seams::real();
        let (bg, texts) = (CiMap::new(), TextState::default());
        let mut chains = HashMap::new();
        let t0 = chrono::DateTime::parse_from_rfc3339("2026-03-01T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let mut pass = |sec: i64, st: &mut State| {
            let p = Pass::start(t0 + Duration::seconds(sec), env.zone);
            update(
                st,
                &mut chains,
                &[],
                &[],
                &bg,
                &[],
                &texts,
                &p,
                &seams,
                &env,
            );
        };
        pass(0, &mut st);
        assert!(note.exists(), "deleted on the first pass");
        pass(29, &mut st);
        assert!(note.exists(), "deleted inside the grace");
        let kept = read_json(&note, env.fl).unwrap();
        assert_eq!(kept["chats"][0]["sessionId"], "s");
        assert_eq!(kept["chats"][0]["why"], "background");
        pass(31, &mut st);
        assert!(!note.exists(), "kept past the grace");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_difference_is_logged_once_held_then_its_end() {
        let d = std::env::temp_dir().join(format!("chatq-hostwork-cmp-{}", std::process::id()));
        let (a, b) = (d.join("ps"), d.join("mine"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let note = |why: &str| {
            json!({ "v": 1, "hostPid": 7, "hostStart": null, "at": "x", "by": "overlay",
                "chats": [{ "sessionId": "s", "cwd": "c", "file": "f", "why": why, "size": 1, "since": null }] })
            .to_string()
        };
        fs::write(a.join("7.json"), note("turn")).unwrap();
        fs::write(b.join("7.json"), note("prompt")).unwrap();
        let env = Env::real(chatq_core::time::Flavour::Desktop);
        let yes = |_: i32, _: Option<Instant>| true;
        let mut c = Compare::default();
        for _ in 1..HOLD {
            assert!(c.step(&a, &b, &yes, &env).is_empty());
        }
        let l = c.step(&a, &b, &yes, &env);
        assert_eq!(l.len(), 1);
        assert!(l[0].starts_with("hostwork: 7 differ at chats"), "{l:?}");
        assert!(c.step(&a, &b, &yes, &env).is_empty());
        // one that changes while held: no agree, the new one logged at once
        fs::remove_file(b.join("7.json")).unwrap();
        assert_eq!(
            c.step(&a, &b, &yes, &env),
            ["hostwork: 7 PowerShell's note alone"]
        );
        assert!(c.step(&a, &b, &yes, &env).is_empty());
        fs::write(b.join("7.json"), note("turn")).unwrap();
        assert_eq!(c.step(&a, &b, &yes, &env), ["hostwork: 7 agree"]);
        // a host that is gone is no one's to compare
        fs::write(b.join("7.json"), note("prompt")).unwrap();
        let no = |_: i32, _: Option<Instant>| false;
        for _ in 0..=HOLD {
            assert!(c.step(&a, &b, &no, &env).is_empty());
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// A pid Windows gave another process since is no host: the start must
    /// be the noted one, to 5 s.
    #[test]
    fn a_host_is_gone_when_its_pid_has_another_start_or_no_process() {
        let me = std::process::id();
        let started = crate::sys::procs::start_of(me)
            .and_then(instant_of_filetime)
            .expect("this process's start");
        let me = me as i32;
        assert!(alive_real(me, Some(started + chrono::Duration::seconds(2))));
        assert!(alive_real(me, None));
        assert!(!alive_real(
            me,
            Some(started - chrono::Duration::minutes(10))
        ));
        assert!(!alive_real(2_147_483_000, None));
    }
}
