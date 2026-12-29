//! `host-work --host-pid N [--host-start MS] [--claude DIR]`: the Claude
//! chats one VS Code window runs and what keeps each working
//! (and its line, as JSON) and the note it leaves.

use super::{Args, FL, ZONE};
use chatq_core::json::{get, ieq, to_pretty, to_ps_string};
use chatq_core::live::background::{
    background_tasks, entry_start, instant_of_filetime, min_wall, print_live, wall_of,
};
use chatq_core::live::chatidle::last_written;
use chatq_core::live::idleended::{HostStarts, host_is_here, read_notes};
use chatq_core::live::procs;
use chatq_core::live::registry::{RegistryCache, is_session_alive, read_registry, registry_dir};
use chatq_core::live::transcript::find_transcript_in;
use chatq_core::live::types::{Entry, Proc};
use chatq_core::paths::Paths;
use chatq_core::time::stamp_utc;
use chatq_core::{fsx, jobs, phoneboard, prelive};
use chatq_overlay_collect::types::Seams;
use chatq_overlay_collect::unread::{PassProcs, process_chain};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `$script:ChatIdleSeconds`
const SECONDS: i64 = 60;
/// `$script:ChatHostWorkHours`
const KEEP_HOURS: u64 = 12;

/// One chat of the window.
struct Chat {
    sid: String,
    pids: Vec<i32>,
    cwd: String,
    file: Option<PathBuf>,
    why: &'static str,
    written: bool,
    since: Option<NaiveDateTime>,
    shells: i32,
}

struct Look {
    known: bool,
    chats: Vec<Chat>,
}

pub(super) fn run(a: &Args) -> Result<Value, String> {
    let host: i32 = a
        .get("host-pid")
        .parse()
        .map_err(|_| "--host-pid is no number".to_string())?;
    let start: i64 = a.get("host-start").parse().unwrap_or(0);
    let claude = match a.get("claude") {
        "" => chatq_overlay_collect::paths::user_home().join(".claude"),
        dir => PathBuf::from(dir),
    };
    let paths = a.paths();
    let now = Utc::now();
    // no table, no answer: every chat would read as dead, and a reload would
    // go ahead over one that works. Failed here, the caller takes the chats
    // as not checked, and the window's note stays
    let list = super::processes(procs::table).ok_or("the processes cannot be listed")?;
    // the parents that tell one window's chats from another's: Windows alone
    let machine = Machine {
        list,
        parents: cfg!(windows),
        start_of: &procs::start_of,
    };
    let look = look(&paths, &claude, host, now, machine)?;
    save_note(&paths, host, start, &look, now);
    Ok(answer(host, &look))
}

/// The line the extension reads.
fn answer(host: i32, look: &Look) -> Value {
    let chats: Vec<Value> = look
        .chats
        .iter()
        .map(|c| {
            json!({
                "sessionId": c.sid,
                "pids": c.pids,
                "file": c.file.as_ref().map(|f| f.to_string_lossy()),
                "why": c.why,
                "written": c.written,
            })
        })
        .collect();
    json!({ "hostPid": host, "known": look.known, "chats": chats })
}

/// Whether `file` was written in the last [SECONDS], by a record of a turn.
fn written(file: Option<&Path>, cut: NaiveDateTime) -> bool {
    let Some(file) = file else { return false };
    let Some(wrote) = mtime(file) else {
        return false;
    };
    wrote > cut && last_written(file, wrote, FL, ZONE) > cut
}

fn mtime(file: &Path) -> Option<NaiveDateTime> {
    let t = std::fs::metadata(file).ok()?.modified().ok()?;
    Some(wall_of(t, ZONE))
}

/// The chat's transcript, for an id that is one.
fn transcript(claude: &Path, cwd: &str, sid: &str) -> Option<PathBuf> {
    if !phoneboard::is_guid(sid) {
        return None;
    }
    find_transcript_in(claude, cwd, sid, FL)
}

/// What [look] reads of the system, so that a test can stand in for it.
struct Machine<'a> {
    list: Vec<Proc>,
    /// parents can be read
    parents: bool,
    start_of: &'a dyn Fn(u32) -> Option<u64>,
}

fn look(
    paths: &Paths,
    claude: &Path,
    host: i32,
    now: DateTime<Utc>,
    on: Machine,
) -> Result<Look, String> {
    let list = on.list;
    let table: HashMap<u32, Proc> = list.iter().map(|p| (p.pid, p.clone())).collect();
    let machine = chatq_overlay_collect::sys::machine_name();
    let sessions = registry_dir(&claude.to_string_lossy(), Path::new(""));
    let live: Vec<Entry> = read_registry(&sessions, &mut RegistryCache::default(), FL)?
        .into_iter()
        .filter(|e| is_session_alive(e, &table, ZONE, None, &machine, FL))
        .collect();

    let chain_table = on.parents.then_some(&table);
    let mut known = true;
    let mut mine: Vec<&Entry> = Vec::new();
    let seams = Seams::real();
    let mut chains = HashMap::new();
    let mut pass = PassProcs {
        taken: true,
        table: chain_table.cloned(),
        took_ms: 0,
    };
    for e in &live {
        if !e.kind.is_empty() && !ieq(&e.kind, "interactive") {
            continue;
        }
        if chain_table.is_none() {
            known = false;
            if e.entrypoint.is_empty() || ieq(&e.entrypoint, "claude-vscode") {
                mine.push(e);
            }
        } else if process_chain(&mut chains, e, &mut pass, &seams).contains(&host) {
            mine.push(e);
        }
    }
    let running: Vec<Value> = jobs::get_jobs(&paths.queue_dir(), FL, ZONE)
        .into_iter()
        .filter(|j| {
            ieq(&to_ps_string(get(Some(j), "state")), "running")
                && !to_ps_string(get(Some(j), "sessionId")).is_empty()
        })
        .collect();
    let ended: Vec<Value> = read_notes(&Path::new(&paths.data).join("idle-ended.json"))
        .into_iter()
        .filter(|n| {
            to_ps_string(get(Some(n), "hostPid")) == host.to_string()
                && print_live(&live, &to_ps_string(get(Some(n), "sessionId")))
        })
        .filter(|n| {
            if chain_table.is_none() {
                return true;
            }
            let mut starts = HostStarts::new();
            if let Ok(pid) = u32::try_from(host)
                && table.contains_key(&pid)
            {
                starts.insert(host, (on.start_of)(pid).and_then(instant_of_filetime));
            }
            host_is_here(n, &starts)
        })
        .collect();
    let cut = ZONE.wall(now - Duration::seconds(SECONDS));
    let shells = |pids: &[i32]| prelive::shell_child_count(&list, pids, cfg!(windows)).unwrap_or(0);

    // one chat a session, in the order first met
    let mut by_sid: Vec<(String, Vec<&Entry>)> = Vec::new();
    for e in mine {
        if e.session_id.is_empty() {
            continue;
        }
        match by_sid.iter_mut().find(|(s, _)| ieq(s, &e.session_id)) {
            Some((_, es)) => es.push(e),
            None => by_sid.push((e.session_id.clone(), vec![e])),
        }
    }
    let job_of = |sid: &str| {
        running
            .iter()
            .any(|j| ieq(&to_ps_string(get(Some(j), "sessionId")), sid))
    };
    let mut procs_once = Some(Some(list.clone()));
    let mut chats = Vec::new();
    for (sid, es) in &by_sid {
        let cwd = es[0].cwd.clone();
        let file = transcript(claude, &cwd, sid);
        let wrote = file.as_deref().and_then(mtime);
        let starts: Vec<NaiveDateTime> = es
            .iter()
            .map(|e| entry_start(e, &mut procs_once, &mut procs::table, ZONE))
            .collect();
        let status = |w: &str| es.iter().any(|e| ieq(&e.status, w));
        let why = if status("busy") {
            "turn"
        } else if status("waiting") {
            "prompt"
        } else if print_live(&live, sid) || job_of(sid) {
            "run"
        } else if let (Some(wrote), Some(file)) = (wrote, file.as_deref())
            // untouched since a process started: it has started nothing. No
            // print-mode run of it is alive, so what one started is dead
            && starts.iter().any(|&since| {
                wrote >= since && !background_tasks(file, since, true, FL, ZONE).is_empty()
            })
        {
            "background"
        } else {
            ""
        };
        let pids: Vec<i32> = es.iter().map(|e| e.pid).collect();
        let shells = if why == "run" { 0 } else { shells(&pids) };
        chats.push(Chat {
            sid: sid.clone(),
            written: written(file.as_deref(), cut),
            since: starts.into_iter().filter(|&s| s > min_wall()).min(),
            pids,
            cwd,
            file,
            why,
            shells,
        });
    }
    let listed = |chats: &[Chat], sid: &str| chats.iter().any(|c| ieq(&c.sid, sid));
    // the running jobs no process of this window held: a run each
    for j in &running {
        let sid = to_ps_string(get(Some(j), "sessionId"));
        if listed(&chats, &sid) {
            continue;
        }
        let path = to_ps_string(get(Some(j), "path"));
        let file = (!path.is_empty()).then(|| PathBuf::from(path));
        chats.push(Chat {
            sid,
            pids: Vec::new(),
            cwd: to_ps_string(get(Some(j), "cwd")),
            written: written(file.as_deref(), cut),
            file,
            why: "run",
            since: None,
            shells: 0,
        });
    }
    // the noted chats a claude -p goes into: a run each, with no pids
    for n in &ended {
        let sid = to_ps_string(get(Some(n), "sessionId"));
        if listed(&chats, &sid) {
            continue;
        }
        let cwd = live
            .iter()
            .find(|e| ieq(&e.session_id, &sid))
            .map_or_else(String::new, |e| e.cwd.clone());
        let file = transcript(claude, &cwd, &sid);
        chats.push(Chat {
            written: written(file.as_deref(), cut),
            sid,
            pids: Vec::new(),
            cwd,
            file,
            why: "run",
            since: None,
            shells: 0,
        });
    }
    Ok(Look { known, chats })
}

/// data/host-work/<host pid>.json: what the window's chats were doing, kept
/// while one works so a reload that goes ahead leaves its cut-offs; removed
/// when none does. Notes past 12 h go. Never fails.
fn save_note(paths: &Paths, host: i32, start: i64, look: &Look, now: DateTime<Utc>) {
    let dir = Path::new(&paths.data).join("host-work");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(KEEP_HOURS * 3600);
    for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let json = f
            .path()
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        let stale = f
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t < old);
        if json && stale {
            let _ = std::fs::remove_file(f.path());
        }
    }
    if host <= 0 {
        return;
    }
    let path = dir.join(format!("{host}.json"));
    let work: Vec<Value> = look
        .chats
        .iter()
        .filter_map(|c| {
            let file = c.file.as_ref()?;
            let why = match c.why {
                "turn" | "prompt" | "background" => c.why,
                "" if c.shells > 0 => "shell",
                _ => return None,
            };
            let size = std::fs::metadata(file).map_or(0, |m| m.len());
            let since = c.since.as_ref().map(|s| stamp_utc(ZONE.instant_of(s)));
            let mut row = json!({
                "sessionId": c.sid, "cwd": c.cwd, "file": file.to_string_lossy(),
                "why": why, "size": size, "since": since,
            });
            if c.shells > 0 {
                row["shells"] = c.shells.into();
            }
            Some(row)
        })
        .collect();
    if !look.known || work.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let started = (start > 0)
        .then(|| DateTime::<Utc>::from_timestamp_millis(start).map(stamp_utc))
        .flatten();
    let note = json!({
        "v": 1, "hostPid": host, "hostStart": started, "at": stamp_utc(now), "chats": work,
    });
    let _ = std::fs::create_dir_all(&dir);
    let _ = fsx::save_text(&path, &to_pretty(&note));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::SystemTime;

    // two windows' extension hosts (200, 300) under one Code, and a
    // terminal's shell (400); each chat named by its first digit
    const H: [&str; 8] = [
        "00000000-0000-4000-8000-000000000000",
        "1d1d1d1d-1d1d-4d1d-8d1d-1d1d1d1d1d1d",
        "2d2d2d2d-2d2d-4d2d-8d2d-2d2d2d2d2d2d",
        "3d3d3d3d-3d3d-4d3d-8d3d-3d3d3d3d3d3d",
        "4d4d4d4d-4d4d-4d4d-8d4d-4d4d4d4d4d4d",
        "5d5d5d5d-5d5d-4d5d-8d5d-5d5d5d5d5d5d",
        "6d6d6d6d-6d6d-4d6d-8d6d-6d6d6d6d6d6d",
        "7d7d7d7d-7d7d-4d7d-8d7d-7d7d7d7d7d7d",
    ];
    /// a folder named in Hangul
    const HAN: &str = "\u{d55c}\u{ae00}";

    fn filetime(t: DateTime<Utc>) -> u64 {
        u64::try_from(t.timestamp()).unwrap() * 10_000_000 + 116_444_736_000_000_000
    }

    struct Home {
        base: PathBuf,
        now: DateTime<Utc>,
    }

    impl Drop for Home {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                let _ = fs::remove_dir_all(&self.base);
            }
        }
    }

    impl Home {
        fn new(name: &str) -> Home {
            let base =
                std::env::temp_dir().join(format!("chatq-hostwork-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(base.join("claude").join("sessions")).unwrap();
            fs::create_dir_all(base.join("root").join("data").join("queue")).unwrap();
            Home {
                base,
                now: Utc::now(),
            }
        }

        fn paths(&self) -> Paths {
            Paths::new(&self.base.join("root").to_string_lossy())
        }

        fn claude(&self) -> PathBuf {
            self.base.join("claude")
        }

        fn ago(&self, minutes: i64) -> DateTime<Utc> {
            self.now - Duration::minutes(minutes)
        }

        fn procs(&self) -> Vec<Proc> {
            [
                (10, 1, "explorer", 90),
                (100, 10, "Code", 89),
                (200, 100, "Code", 88),
                (300, 100, "Code", 88),
                (400, 10, "pwsh", 87),
                (1001, 200, "claude", 80),
                (1002, 200, "claude", 80),
                (1003, 200, "claude", 80),
                (1004, 200, "claude", 80),
                (1005, 300, "claude", 80),
                (1006, 400, "claude", 80),
                (1007, 400, "claude", 79),
                (1008, 400, "claude", 79),
            ]
            .into_iter()
            .map(|(pid, parent, name, ago)| Proc {
                pid,
                parent,
                name: name.into(),
                created: Some(filetime(self.ago(ago))),
            })
            .collect()
        }

        fn session(&self, pid: u32, chat: usize, status: &str, entrypoint: &str, kind: &str) {
            let cwd = if chat == 1 { HAN } else { "p" };
            let at = self.ago(60).timestamp_millis();
            let o = json!({"pid": pid, "sessionId": H[chat], "cwd": cwd, "startedAt": at,
                "kind": kind, "entrypoint": entrypoint, "status": status, "updatedAt": at,
                "pidDomain": format!("win32:{}", chatq_overlay_collect::sys::machine_name())});
            let file = self.claude().join("sessions").join(format!("{pid}.json"));
            fs::write(file, o.to_string()).unwrap();
        }

        fn gone(&self, pid: u32) {
            fs::remove_file(self.claude().join("sessions").join(format!("{pid}.json"))).unwrap();
        }

        fn transcript(&self, chat: usize) -> PathBuf {
            let dir = if chat == 1 { HAN } else { "p" };
            self.claude()
                .join("projects")
                .join(dir)
                .join(format!("{}.jsonl", H[chat]))
        }

        /// A record appended, the file then last written `minutes` ago.
        fn write(&self, chat: usize, record: &Value, minutes: i64) {
            let file = self.transcript(chat);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            let mut all = fs::read_to_string(&file).unwrap_or_default();
            all.push_str(&format!("{record}\n"));
            fs::write(&file, all).unwrap();
            self.touched(chat, minutes);
        }

        fn touched(&self, chat: usize, minutes: i64) {
            fs::File::options()
                .write(true)
                .open(self.transcript(chat))
                .unwrap()
                .set_modified(SystemTime::from(self.ago(minutes)))
                .unwrap();
        }

        fn said(&self, text: &str, minutes: i64) -> Value {
            json!({"type": "user", "timestamp": stamp_utc(self.ago(minutes)),
                "message": {"role": "user", "content": text}})
        }

        /// Chats 1 to 6: idle, busy, waiting, idle with a workflow out,
        /// another window's and a terminal's.
        fn window(&self) {
            for chat in 1..=6 {
                self.write(chat, &self.said("go", 30), 5);
            }
            let launch = json!({"type": "user", "timestamp": stamp_utc(self.ago(10)),
                "entrypoint": "claude-vscode",
                "message": {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "toolu_hw", "content": "launched"}]},
                "toolUseResult": {"status": "async_launched", "taskId": "whw0001",
                    "taskType": "local_workflow"}});
            self.write(4, &launch, 5);
            for (pid, chat, status) in [
                (1001, 1, "idle"),
                (1002, 2, "busy"),
                (1003, 3, "waiting"),
                (1004, 4, "idle"),
                (1005, 5, "busy"),
            ] {
                self.session(pid, chat, status, "claude-vscode", "interactive");
            }
            self.session(1006, 6, "busy", "cli", "interactive");
        }

        fn job(&self, id: &str, chat: usize) {
            let o = json!({"id": id, "seq": 1, "state": "running", "sessionId": H[chat],
                "title": "x", "cwd": "p", "createdAt": stamp_utc(self.ago(1))});
            fs::write(
                self.paths().queue_dir().join(format!("{id}.json")),
                o.to_string(),
            )
            .unwrap();
        }

        /// Chat `chat` noted as ended idle in the window of host `host`.
        fn ended(&self, chat: usize, host: i32, started_ago: i64) {
            let o = json!({"notes": [{"sessionId": H[chat], "hostPid": host,
                "hostStart": stamp_utc(self.ago(started_ago)), "at": stamp_utc(self.ago(1))}]});
            fs::write(
                self.base.join("root").join("data").join("idle-ended.json"),
                o.to_string(),
            )
            .unwrap();
        }

        fn look_on(&self, host: i32, list: Vec<Proc>, parents: bool) -> Look {
            let start_of = |pid: u32| list.iter().find(|p| p.pid == pid).and_then(|p| p.created);
            let on = Machine {
                list: list.clone(),
                parents,
                start_of: &start_of,
            };
            look(&self.paths(), &self.claude(), host, self.now, on).unwrap()
        }

        fn look(&self, host: i32) -> Look {
            self.look_on(host, self.procs(), true)
        }

        fn note(&self, host: i32) -> Option<Value> {
            let file = self
                .base
                .join("root")
                .join("data")
                .join("host-work")
                .join(format!("{host}.json"));
            serde_json::from_slice(&fs::read(file).ok()?).ok()
        }
    }

    /// `1= 2=turn`: each chat by its digit, why, and `+w` where written.
    fn whys(look: &Look) -> String {
        let mut all: Vec<String> = look
            .chats
            .iter()
            .map(|c| {
                let w = if c.written { "+w" } else { "" };
                format!("{}={}{w}", &c.sid[..1], c.why)
            })
            .collect();
        all.sort();
        all.join(" ")
    }

    #[test]
    fn a_window_lists_and_judges_its_own_chats_alone() {
        let h = Home::new("window");
        h.window();
        let at = h.look(200);
        assert!(at.known);
        // neither the other window's chat nor the terminal's
        assert_eq!(whys(&at), "1= 2=turn 3=prompt 4=background");
        assert_eq!(whys(&h.look(300)), "5=turn");
        // the workflow reports back: idle
        let done = "<task-notification>\n<task-id>whw0001</task-id>\n<status>completed</status>\n</task-notification>";
        h.write(4, &h.said(done, 4), 4);
        assert_eq!(whys(&h.look(200)), "1= 2=turn 3=prompt 4=");
        // a host with no chats, and a home with no registry
        let none = h.look(999);
        assert!(none.known && none.chats.is_empty());
        fs::remove_dir_all(h.claude().join("sessions")).unwrap();
        let none = h.look(200);
        assert!(none.known && none.chats.is_empty());
    }

    #[test]
    fn parents_not_known_lists_every_vs_code_chat() {
        let h = Home::new("parents");
        h.window();
        let at = h.look_on(200, h.procs(), false);
        assert!(!at.known);
        // another window's too, never the terminal's
        assert_eq!(whys(&at), "1= 2=turn 3=prompt 4=background 5=turn");
    }

    #[test]
    fn a_queued_run_holds_its_chat() {
        let h = Home::new("run");
        h.window();
        // a print-mode claude from a terminal into the idle chat
        h.session(1007, 1, "busy", "sdk-cli", "print");
        assert_eq!(whys(&h.look(200)), "1=run 2=turn 3=prompt 4=background");
        h.gone(1007);
        // a chatq job running into it, before its claude -p registers
        h.job("a", 1);
        assert_eq!(whys(&h.look(200)), "1=run 2=turn 3=prompt 4=background");
        // and into a chat no process of the window holds: a run with no pids
        h.job("a", 7);
        let at = h.look(999);
        assert_eq!(whys(&at), "7=run");
        assert!(at.chats[0].pids.is_empty());
    }

    #[test]
    fn a_print_run_into_an_ended_chat_holds_that_window_alone() {
        let h = Home::new("ended");
        h.window();
        h.write(7, &h.said("go", 30), 5);
        h.ended(7, 300, 88);
        h.session(1008, 7, "busy", "sdk-cli", "interactive");
        let at = h.look(300);
        assert_eq!(whys(&at), "5=turn 7=run");
        assert!(at.chats.iter().all(|c| c.why != "run" || c.pids.is_empty()));
        assert!(!whys(&h.look(200)).contains("7="));
        // another process of the host's pid
        h.ended(7, 300, 50);
        assert_eq!(whys(&h.look(300)), "5=turn");
        // parents not known: the note holds by its pid alone
        let at = h.look_on(300, h.procs(), false);
        assert!(!at.known);
        assert!(whys(&at).contains("7=run"), "{}", whys(&at));
        // and with no claude -p going into it, nothing
        h.ended(7, 300, 88);
        h.gone(1008);
        assert_eq!(whys(&h.look(300)), "5=turn");
    }

    #[test]
    fn written_is_a_turn_of_the_last_minute_said_apart_from_why() {
        let h = Home::new("written");
        h.window();
        // only touched: a record with no time, no turn
        h.write(1, &json!({"type": "cost-state", "costUSD": 0}), 0);
        assert_eq!(whys(&h.look(200)), "1= 2=turn 3=prompt 4=background");
        h.write(1, &h.said("more", 0), 0);
        assert_eq!(whys(&h.look(200)), "1=+w 2=turn 3=prompt 4=background");
    }

    #[test]
    fn the_note_holds_the_chats_at_work_and_goes_when_all_are_idle() {
        let h = Home::new("note");
        h.window();
        let start = h.ago(88).timestamp_millis();
        save_note(&h.paths(), 200, start, &h.look(200), h.now);
        let note = h.note(200).unwrap();
        assert_eq!(note["hostPid"], 200);
        let started = DateTime::<Utc>::from_timestamp_millis(start).unwrap();
        assert_eq!(note["hostStart"], stamp_utc(started).as_str());
        assert_eq!(note["at"], stamp_utc(h.now).as_str());
        let rows: Vec<String> = note["chats"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let sid = c["sessionId"].as_str().unwrap();
                format!("{}={}", &sid[..1], c["why"].as_str().unwrap())
            })
            .collect();
        assert_eq!(rows.join(" "), "2=turn 3=prompt 4=background");
        // every chat idle: the note goes
        for (pid, chat) in [(1002, 2), (1003, 3), (1004, 4)] {
            h.session(pid, chat, "idle", "claude-vscode", "interactive");
        }
        let done = "<task-notification>\n<task-id>whw0001</task-id>\n<status>completed</status>\n</task-notification>";
        h.write(4, &h.said(done, 4), 4);
        save_note(&h.paths(), 200, start, &h.look(200), h.now);
        assert!(h.note(200).is_none());
    }

    #[test]
    fn a_background_shell_is_no_why_but_is_noted_with_its_count() {
        let h = Home::new("shell");
        h.window();
        let mut list = h.procs();
        for (pid, parent) in [(2001, 1001), (2002, 1001), (2003, 1002), (2004, 1002)] {
            list.push(Proc {
                pid,
                parent,
                name: "bash".into(),
                created: Some(filetime(h.ago(5))),
            });
        }
        let at = h.look_on(200, list, true);
        // on Windows alone are the shells under a chat counted
        if !cfg!(windows) {
            return;
        }
        assert_eq!(whys(&at), "1= 2=turn 3=prompt 4=background");
        save_note(&h.paths(), 200, 1, &at, h.now);
        let note = h.note(200).unwrap();
        let row = |n: usize| {
            let rows = note["chats"].as_array().unwrap();
            rows.iter()
                .find(|c| c["sessionId"] == H[n])
                .unwrap()
                .clone()
        };
        assert_eq!(
            (row(1)["why"].as_str(), &row(1)["shells"]),
            (Some("shell"), &json!(2))
        );
        assert_eq!(
            (row(2)["why"].as_str(), &row(2)["shells"]),
            (Some("turn"), &json!(2))
        );
    }

    #[test]
    fn the_answer_is_json_with_a_hangul_path_whole_and_an_empty_list() {
        let h = Home::new("answer");
        h.window();
        let at = h.look(200);
        let first = at.chats.iter().find(|c| c.sid == H[1]).unwrap();
        let line = super::super::ascii(&answer(200, &at));
        assert!(line.is_ascii() && line.contains(r"\ud55c\uae00"), "{line}");
        let back: Value = serde_json::from_str(&line).unwrap();
        let row = back["chats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["sessionId"] == H[1])
            .unwrap();
        assert_eq!(row["file"], h.transcript(1).to_string_lossy().as_ref());
        assert_eq!(row["pids"], json!([1001]));
        assert!(first.file.is_some());
        assert_eq!(
            answer(999, &h.look(999)).to_string(),
            r#"{"hostPid":999,"known":true,"chats":[]}"#
        );
    }
}
