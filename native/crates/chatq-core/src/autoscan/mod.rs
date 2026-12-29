//! The auto-continue scan, in the core, and the watcher's own entry to it:
//! the look at the transcripts for the chats a limit or a 529 cut off, the
//! checks of each one's state, and for each that passes them all the marker,
//! the job and the log line.
//!
//! The one copy of the auto scan: chatqd, which does not link the collector,
//! runs it as [Source::Watcher]; the overlay collector (`lookstep`,
//! `autostate`, `marks`, `cutoff` and `jobrow`) re-exports its parts and runs
//! it as [Source::Overlay]. [Source] says who scans: the watcher's words, or
//! the overlay's. The collector keeps what only the panel uses: its cut-off
//! look with titles, the states of the rows, `put_continue` and the
//! respawn.
//! Vector: native/vectors/auto-scan.json.

pub mod conf;
pub mod cutoff;
pub mod marks;
pub mod read;
pub mod row;
pub mod scan;
pub mod state;

use crate::jobs::get_jobs;
use crate::json::{get, ieq, to_ps_string};
use crate::live::procs;
use crate::live::registry::{RegistryCache, live_sessions, read_registry, registry_dir};
use crate::live::types::{CiMap, CiSet, Entry, Proc};
use crate::paths::Paths;
use crate::time::{Flavour, Instant, Zone};
use conf::{read_auto, wanted};
use scan::{Inputs, Row, auto_scan};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use cutoff::{CutOff, Entry as CutEntry};

type Now = Arc<dyn Fn() -> Instant + Send + Sync>;
type Racer = Arc<dyn Fn(&Path, &str) + Send + Sync>;
type Alive = Arc<dyn Fn(&Entry) -> bool + Send + Sync>;
type Procs = Arc<dyn Fn() -> Option<Vec<Proc>> + Send + Sync>;
type Sink = Arc<dyn Fn(&str) + Send + Sync>;

/// `$script:ChatqAutoSaid`: the `not queued` lines already said, keyed in
/// lower case `<sid>|<cut-off>|<state>`, kept as long as the host.
pub type Said = Arc<Mutex<HashSet<String>>>;

/// Who scans: it decides the marker's `source` field and the words of the log
/// line for a queued continue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// the watcher's scan: `queued #N for <sid8> (scan)`
    Watcher,
    /// the overlay's: `queued #N for <sid8> (<title>), <when>`
    Overlay,
}

impl Source {
    /// `-Source`
    fn word(self) -> &'static str {
        match self {
            Source::Watcher => "watcher",
            Source::Overlay => "overlay",
        }
    }
}

/// What the readers need of the machine: the edition and zone the
/// PowerShell would run in, and the claude home.
#[derive(Clone, Debug)]
pub struct Env {
    pub fl: Flavour,
    pub zone: Zone,
    /// `$script:ChatClaudeHome`
    pub claude_home: PathBuf,
}

/// Where the host's log lines go: `always`, Write-ChatOverlayLog -Always's;
/// `quiet`, the ones it keeps once in 5 minutes. The watcher has one log, so
/// both are the same sink.
pub struct Out<'a> {
    pub always: &'a mut dyn FnMut(String),
    pub quiet: &'a mut dyn FnMut(String),
}

/// Where the scan reads and writes, the edition and zone it runs in, the
/// clock, and the machine's own things it asks (the process table, the
/// log) as values a test replaces.
#[derive(Clone)]
pub struct AutoEnv {
    pub paths: Paths,
    pub fl: Flavour,
    pub zone: Zone,
    /// `$script:ChatClaudeHome`
    pub claude_home: PathBuf,
    /// `$HOME`
    pub user_home: PathBuf,
    /// `$env:COMPUTERNAME`
    pub machine: String,
    pub now: Now,
    /// `$env:CLAUDE_CONFIG_DIR`, the job's `home`: only when the user set one
    pub config_dir: Option<String>,
    /// `$script:ChatqAliveSeam`: decides whether a registry entry is alive
    pub alive: Option<Alive>,
    /// The process table.
    pub procs: Procs,
    /// The watcher's log line.
    pub log: Sink,
    /// called with the auto folder and a marker's key just before the
    /// exclusive create of it: where a test has another scan make the marker
    /// first
    pub racer: Racer,
}

impl AutoEnv {
    /// The machine's clock, process table and environment; `log` is where
    /// the watcher's log lines go.
    pub fn new(
        paths: Paths,
        fl: Flavour,
        zone: Zone,
        claude_home: PathBuf,
        user_home: PathBuf,
        log: Sink,
    ) -> AutoEnv {
        #[cfg(windows)]
        let var = "COMPUTERNAME";
        #[cfg(not(windows))]
        let var = "HOSTNAME";
        AutoEnv {
            paths,
            fl,
            zone,
            claude_home,
            user_home,
            machine: std::env::var(var).unwrap_or_default(),
            now: Arc::new(chrono::Utc::now),
            config_dir: std::env::var("CLAUDE_CONFIG_DIR").ok(),
            alive: None,
            procs: Arc::new(procs::table),
            log,
            racer: Arc::new(|_, _| {}),
        }
    }

    fn env(&self) -> Env {
        Env {
            fl: self.fl,
            zone: self.zone,
            claude_home: self.claude_home.clone(),
        }
    }
}

/// The hours of transcripts the watcher's scan looks back over.
const WATCH_HOURS: i64 = 24;

/// The watcher's own
/// scan. `cache` is `$W.CutCache`, kept between scans; `said` the lines
/// already said. Never fails: an error is logged as `auto-continue: <msg>`.
/// How many it queued.
pub fn watch_scan(env: &AutoEnv, cache: &mut CiMap<CutEntry>, said: &Said) -> usize {
    match try_watch_scan(env, cache, said) {
        Ok(n) => n,
        Err(e) => {
            (env.log)(&format!("auto-continue: {e}"));
            0
        }
    }
}

fn try_watch_scan(
    act: &AutoEnv,
    cache: &mut CiMap<CutEntry>,
    said: &Said,
) -> Result<usize, String> {
    let cfg = read_auto(
        &act.paths.config(),
        &act.paths.auto_state(),
        act.fl,
        act.zone,
    )?;
    if !wanted(&cfg) {
        return Ok(0);
    }
    let jobs = get_jobs(&act.paths.queue_dir(), act.fl, act.zone);
    // the live sessions of the Claude home, from the registry only
    let table: HashMap<u32, Proc> = (act.procs)()
        .ok_or_else(|| "the process table could not be read".to_string())?
        .into_iter()
        .map(|p| (p.pid, p))
        .collect();
    let dir = registry_dir(&act.claude_home.to_string_lossy(), &act.user_home);
    let reg = read_registry(&dir, &mut RegistryCache::default(), act.fl)?;
    let seam: Option<&dyn Fn(&Entry) -> bool> = act.alive.as_deref().map(|f| f as _);
    let live = live_sessions(reg, &table, act.zone, seam, &act.machine, act.fl);
    // the chats working now, and those a job is queued or running for:
    // neither is cut off
    let mut skip = CiSet::new();
    for e in &live {
        if (ieq(&e.status, "busy") || ieq(&e.status, "waiting")) && !e.session_id.is_empty() {
            skip.insert(e.session_id.clone(), ());
        }
    }
    for j in &jobs {
        let state = to_ps_string(get(Some(j), "state"));
        let sid = to_ps_string(get(Some(j), "sessionId"));
        if (ieq(&state, "queued") || ieq(&state, "running")) && !sid.is_empty() {
            skip.insert(sid, ());
        }
    }
    let now = (act.now)();
    let env = act.env();
    let cut = cutoff::scan(&env, act.zone.wall(now), WATCH_HOURS, &skip, cache)?;
    let rows: Vec<Row> = cut
        .into_iter()
        .map(|cut| Row {
            at: cut.at_ticks.and_then(read::instant_of_ticks),
            resets: cut
                .resets_at
                .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis),
            cut,
        })
        .collect();
    let i = Inputs { now, alive: live };
    let sink = act.log.clone();
    let (mut always, mut quiet) = (|t: String| sink(&t), |t: String| sink(&t));
    let mut out = Out {
        always: &mut always,
        quiet: &mut quiet,
    };
    Ok(auto_scan(act, &env, &i, &rows, jobs, &mut out, said, Source::Watcher).len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::stamp_utc;
    use chrono::{Duration, Utc};
    use serde_json::Value;
    use std::fs;
    use std::sync::Mutex;

    const SID1: &str = "01010101-0b0b-40b0-80b0-0b0b0b0b0001";
    const SID8: &str = "01010101";

    /// A case's folder: data/, a claude home and the chat's project folder.
    struct Rig {
        root: PathBuf,
        act: AutoEnv,
        now: Instant,
        lines: Arc<Mutex<Vec<String>>>,
        said: Said,
        cache: CiMap<CutEntry>,
    }

    fn rig(name: &str) -> Rig {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/autoscan-watch")
            .join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("proj")).expect("a folder");
        fs::create_dir_all(root.join("claude").join("projects")).expect("a folder");
        let root = root.canonicalize().expect("a path");
        // the extended prefix canonicalize gives on Windows is no path to the
        // chat's cwd as the transcript writes it
        let root = PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
        let now = Utc::now();
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = lines.clone();
        let mut act = AutoEnv::new(
            Paths::new(&root.to_string_lossy()),
            Flavour::Core,
            Zone::Fixed(chrono::FixedOffset::east_opt(0).expect("an offset")),
            root.join("claude"),
            root.clone(),
            Arc::new(move |t: &str| sink.lock().expect("a lock").push(t.to_string())),
        );
        act.now = Arc::new(move || now);
        act.config_dir = None;
        act.procs = Arc::new(|| Some(Vec::new()));
        act.alive = Some(Arc::new(|_| true));
        Rig {
            root,
            act,
            now,
            lines,
            said: Said::default(),
            cache: CiMap::new(),
        }
    }

    impl Rig {
        fn put(&self, path: &Path, text: &str) {
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, text).expect("a file");
        }

        fn auto(&self, config: &str, state: &str) {
            self.put(&self.act.paths.config(), config);
            if !state.is_empty() {
                self.put(&self.act.paths.auto_state(), state);
            }
        }

        /// the state file of a scan that has been on for an hour
        fn on(&self) {
            let since = stamp_utc(self.now - Duration::hours(1));
            self.auto(
                r#"{"autoContinue":"on"}"#,
                &format!(r#"{{"v":1,"since":"{since}","chats":{{}},"streak":{{}}}}"#),
            );
        }

        /// a chat whose last record is a limit hit `ago` minutes back, its
        /// reset `reset` minutes from now (negative: passed)
        fn chat(&self, ago: i64, reset: i64) {
            let cwd = self
                .root
                .join("proj")
                .to_string_lossy()
                .replace('\\', "\\\\");
            let at = (self.now - Duration::minutes(ago)).format("%Y-%m-%dT%H:%M:%S%.3fZ");
            let resets = (self.now + Duration::minutes(reset)).timestamp();
            let dir = self.root.join("claude").join("projects").join("grp");
            self.put(
                &dir.join(format!("{SID1}.jsonl")),
                &format!(
                    "{{\"type\":\"user\",\"timestamp\":\"{at}\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"Fix the build\"}}}}\n\
                     {{\"type\":\"assistant\",\"uuid\":\"u1\",\"timestamp\":\"{at}\",\"cwd\":\"{cwd}\",\"error\":\"rate_limit\",\"quotaLimits\":{{\"resetsAt\":{resets}}},\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"limit\"}}]}}}}\n"
                ),
            );
        }

        /// a registry entry for the chat, as a terminal or a panel holds it
        fn held(&self, entrypoint: &str, status: &str) {
            self.put(
                &self.root.join("claude").join("sessions").join("4242.json"),
                &format!(
                    "{{\"pid\":4242,\"sessionId\":\"{SID1}\",\"kind\":\"interactive\",\"entrypoint\":\"{entrypoint}\",\"status\":\"{status}\"}}"
                ),
            );
        }

        fn scan(&mut self) -> usize {
            watch_scan(&self.act, &mut self.cache, &self.said)
        }

        fn log(&self) -> Vec<String> {
            self.lines.lock().expect("a lock").clone()
        }

        fn marker(&self) -> Option<Value> {
            let key = fs::read_dir(self.act.paths.auto_dir())
                .ok()?
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|x| x == "json"))?;
            serde_json::from_str(&fs::read_to_string(key).ok()?).ok()
        }

        fn jobs(&self) -> Vec<Value> {
            get_jobs(&self.act.paths.queue_dir(), self.act.fl, self.act.zone)
        }

        fn state_file(&self) -> Value {
            let t = fs::read_to_string(self.act.paths.auto_state()).expect("the state file");
            serde_json::from_str(&t).expect("json")
        }
    }

    #[test]
    fn a_limit_is_queued_with_the_watchers_words_and_source() {
        let mut r = rig("queued");
        r.on();
        r.chat(10, 10);
        assert_eq!(r.scan(), 1);
        let log = r.log();
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(
            log[0].starts_with("auto-continue: queued #")
                && log[0].ends_with(&format!(" for {SID8} (scan)")),
            "{log:?}"
        );
        let m = r.marker().expect("a marker");
        assert_eq!(m["source"], "watcher");
        assert_eq!(m["answer"], "continue");
        assert_eq!(m["why"], "limit");
        assert_eq!(m["sessionId"], SID1);
        assert!(m["jobId"].is_string());
        assert_eq!(m["seq"].as_array().map(Vec::len), Some(1));
        let jobs = r.jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["auto"], true);
        assert_eq!(jobs[0]["sessionId"], SID1);
        // a second scan finds a job queued for it, and a marker: nothing more
        assert_eq!(r.scan(), 0);
        assert_eq!(r.log().len(), 1);
        assert_eq!(r.jobs().len(), 1);
    }

    #[test]
    fn a_row_by_its_id_is_exact_in_any_case_and_never_fuzzy() {
        let r = rig("row-by-id");
        r.put(
            &Path::new(&r.act.paths.data).join("chat-index.csv"),
            "\"Provider\",\"Path\",\"Size\",\"Mtime\",\"Id\",\"Title\",\"Titled\",\"Group\",\"Hidden\",\"When\"\n\
             \"codex\",\"x.jsonl\",\"1\",\"1\",\"abcd-ef01\",\"Parser\",\"auto\",\"g\",\"False\",\"\"\n",
        );
        let env = r.act.env();
        let find = |id: &str| row::row_by_id(&r.act.paths, &env, id, "", "", "").map(|x| x.title);
        assert_eq!(find("abcd-ef01").as_deref(), Some("Parser"));
        assert_eq!(find("ABCD-EF01").as_deref(), Some("Parser"));
        for near in ["abcd", "abcd-ef0", "abcd-ef012", "bcd-ef01", "Parser"] {
            assert_eq!(find(near), None, "{near}");
        }
    }

    #[test]
    fn a_chat_a_new_job_made_is_found_by_its_id_and_takes_the_next_prompt() {
        let r = rig("made-chat");
        r.chat(10, 10);
        let path = r
            .root
            .join("claude")
            .join("projects")
            .join("grp")
            .join(format!("{SID1}.jsonl"));
        let env = r.act.env();
        let at = path.to_string_lossy();
        let found = row::row_by_id(&r.act.paths, &env, SID1, "", &at, "").expect("the chat");
        assert_eq!(found.title, "Fix the build");
        let info = row::job_info(&found, &env).expect("its folder");
        let next = crate::jobstore::NewJob {
            row: &found,
            info: &info,
            kind: crate::jobstore::Kind::Prompt,
            prompt: "now the tests",
            rule: "picked",
            no_links: false,
            set: Vec::new(),
            log_note: None,
            home: None,
            mode: None,
            model: None,
        };
        let made = crate::jobstore::create_job(&r.act.paths, &next, r.act.fl, r.act.zone, r.now)
            .expect("a job");
        assert_eq!(made.job["sessionId"], SID1);
        assert_eq!(made.job["path"], found.path.as_str());

        // and a chat whose transcript is gone is refused
        std::fs::remove_file(&path).expect("removed");
        assert_eq!(
            row::job_info(&found, &env).err().as_deref(),
            Some("that chat's transcript is gone")
        );
    }

    #[test]
    fn a_job_with_no_session_does_not_break_the_scan() {
        let mut r = rig("no-session");
        r.on();
        r.chat(10, 10);
        r.put(
            &r.act.paths.queue_dir().join("j0.json"),
            r#"{"id":"j0","seq":1,"state":"queued","title":"T","kind":"prompt","provider":"claude","sessionId":null}"#,
        );
        assert_eq!(r.scan(), 1, "{:?}", r.log());
    }

    /// A continue nobody's scan queued - a prompt a run left at the limit, one
    /// you queued - has no marker, and removing it must not bring it back.
    #[test]
    fn a_waiting_continue_removed_is_not_queued_again() {
        for (name, kind) in [("removed-left", "prompt"), ("removed-asked", "continue")] {
            let mut r = rig(name);
            r.on();
            r.chat(10, 10);
            let path = r
                .root
                .join("claude")
                .join("projects")
                .join("grp")
                .join(format!("{SID1}.jsonl"));
            let job = serde_json::json!({
                "id": "j1", "seq": 1, "state": "queued", "title": "T", "kind": kind,
                "retryAs": if kind == "prompt" { Some("continue") } else { None },
                "provider": "claude", "sessionId": SID1, "path": path.to_string_lossy(),
            });
            r.put(&r.act.paths.queue_dir().join("j1.json"), &job.to_string());
            assert_eq!(r.scan(), 0, "{name}: it has a job");
            let gone = crate::jobstore::remove_job(
                &r.act.paths,
                &job,
                "the console",
                r.act.fl,
                r.act.zone,
                r.now,
            );
            assert_eq!(gone, crate::jobstore::Removed::Ok);
            assert_eq!(r.scan(), 0, "{name}: {:?}", r.log());
            assert!(r.jobs().is_empty(), "{name}");
            let m = r.marker().expect("a marker");
            assert_eq!(m["source"], "the console");
            assert_eq!(m["why"], "limit");
        }
    }

    /// The overlay's scan over the rig's data folder, as the collector runs
    /// it: the cut-offs read from the transcripts, `every` the jobs it read
    /// before (the pass's, so possibly stale), `Source::Overlay`. What it
    /// queued.
    fn overlay_scan(r: &Rig, act: &AutoEnv, every: Vec<Value>) -> Vec<Value> {
        let env = act.env();
        let wall = act.zone.wall(r.now);
        let cut = cutoff::scan(&env, wall, 168, &CiSet::new(), &mut CiMap::new()).expect("a scan");
        let rows: Vec<Row> = cut
            .into_iter()
            .map(|cut| Row {
                at: cut.at_ticks.and_then(read::instant_of_ticks),
                resets: cut
                    .resets_at
                    .and_then(chrono::DateTime::<Utc>::from_timestamp_millis),
                cut,
            })
            .collect();
        let i = Inputs {
            now: r.now,
            alive: Vec::new(),
        };
        let sink = r.lines.clone();
        let (mut always, mut quiet) = (
            |t: String| sink.lock().expect("a lock").push(t),
            |t: String| sink.lock().expect("a lock").push(t),
        );
        let mut out = Out {
            always: &mut always,
            quiet: &mut quiet,
        };
        auto_scan(
            act,
            &env,
            &i,
            &rows,
            every,
            &mut out,
            &Said::default(),
            Source::Overlay,
        )
    }

    /// How many markers the auto folder holds.
    fn markers(r: &Rig) -> usize {
        fs::read_dir(r.act.paths.auto_dir())
            .map(|d| {
                d.flatten()
                    .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                    .count()
            })
            .unwrap_or(0)
    }

    /// Two scanners over one data folder in the same minute (docs/m7-spec.md
    /// 5.4): chatqd's first, then the overlay's, which read the queue before
    /// it and so holds no job for the chat. The exclusive marker is made
    /// once, by the first: one job, one marker, the watcher's words.
    #[test]
    fn the_overlay_scanning_after_chatqd_in_the_same_minute_makes_nothing_more() {
        let mut r = rig("back-to-back");
        r.on();
        r.chat(10, 10);
        assert_eq!(r.scan(), 1);
        let act = r.act.clone();
        assert!(overlay_scan(&r, &act, Vec::new()).is_empty());
        assert_eq!(r.jobs().len(), 1);
        assert_eq!(markers(&r), 1);
        assert_eq!(r.marker().expect("a marker")["source"], "watcher");
        assert_eq!(r.log().len(), 1, "{:?}", r.log());
    }

    /// The same two scanners at the instant between the overlay's check and
    /// its marker: chatqd's scan runs in the racer, before the overlay's
    /// exclusive create. The overlay's create then fails and it queues
    /// nothing; the one job and marker are chatqd's.
    #[test]
    fn the_overlay_losing_the_marker_race_to_chatqd_queues_nothing() {
        let r = rig("back-to-back-race");
        r.on();
        r.chat(10, 10);
        let theirs = r.act.clone();
        let mut act = r.act.clone();
        act.racer = Arc::new(move |_, _| {
            let _ = watch_scan(&theirs, &mut CiMap::new(), &Said::default());
        });
        assert!(overlay_scan(&r, &act, Vec::new()).is_empty());
        assert_eq!(r.jobs().len(), 1);
        assert_eq!(markers(&r), 1);
        assert_eq!(r.marker().expect("a marker")["source"], "watcher");
        // and the other way round: the overlay's scan first, chatqd's after
        let mut r = rig("back-to-back-overlay-first");
        r.on();
        r.chat(10, 10);
        let act = r.act.clone();
        assert_eq!(overlay_scan(&r, &act, Vec::new()).len(), 1);
        assert_eq!(r.scan(), 0);
        assert_eq!(r.jobs().len(), 1);
        assert_eq!(markers(&r), 1);
        assert_eq!(r.marker().expect("a marker")["source"], "overlay");
    }

    #[test]
    fn the_switch_off_queues_nothing_and_says_nothing() {
        let mut r = rig("off");
        r.auto(r#"{"autoContinue":"ask"}"#, "");
        r.chat(10, 10);
        assert_eq!(r.scan(), 0);
        assert!(r.log().is_empty());
        assert!(r.jobs().is_empty());
    }

    #[test]
    fn a_chat_working_now_is_not_looked_at() {
        let mut r = rig("busy");
        r.on();
        r.chat(10, 10);
        r.held("claude-vscode", "BUSY");
        assert_eq!(r.scan(), 0);
        assert!(r.log().is_empty());
        assert!(r.jobs().is_empty());
    }

    /// the one `not queued` line of a scan over a chat the state turns away
    fn said_once(r: &mut Rig, words: &str) {
        assert_eq!(r.scan(), 0);
        assert_eq!(
            r.log(),
            [format!("auto-continue: {SID8} not queued - {words}")]
        );
        // the same cut-off, the same state: said once in the host's life
        assert_eq!(r.scan(), 0);
        assert_eq!(r.log().len(), 1, "said again");
        assert!(r.jobs().is_empty());
        assert!(r.marker().is_none());
    }

    #[test]
    fn never_auto_is_said_once() {
        let mut r = rig("never");
        r.auto(
            r#"{"autoContinue":"on"}"#,
            &format!(
                r#"{{"v":1,"since":"{}","chats":{{"{SID1}":{{"auto":"never"}}}},"streak":{{}}}}"#,
                stamp_utc(r.now - Duration::hours(1))
            ),
        );
        r.chat(10, 10);
        said_once(&mut r, "never auto");
    }

    #[test]
    fn a_terminal_is_said_once() {
        let mut r = rig("terminal");
        r.on();
        r.chat(10, 10);
        r.held("cli", "idle");
        said_once(&mut r, "in a terminal");
    }

    #[test]
    fn far_is_said_once_and_the_scan_writes_since() {
        let mut r = rig("far");
        r.auto(r#"{"autoContinue":"on"}"#, "");
        r.chat(10, 10);
        assert!(!r.act.paths.auto_state().exists());
        said_once(&mut r, "far");
        // no `since` was set: this scan wrote it, now
        let since = r.state_file()["since"]
            .as_str()
            .expect("a time")
            .to_string();
        let got = chrono::DateTime::parse_from_rfc3339(&since)
            .expect("a time")
            .with_timezone(&Utc);
        assert!((got - r.now).num_seconds().abs() < 2, "{since}");
        assert_eq!(r.state_file()["v"], 1);
    }

    #[test]
    fn late_is_said_once() {
        let mut r = rig("late");
        r.on();
        r.chat(50, -40);
        said_once(&mut r, "late");
    }

    #[test]
    fn stopped_is_said_once() {
        let mut r = rig("stopped");
        r.auto(
            r#"{"autoContinue":"on"}"#,
            &format!(
                r#"{{"v":1,"since":"{}","chats":{{}},"streak":{{"{SID1}":{{"n":99,"uuid":null}}}}}}"#,
                stamp_utc(r.now - Duration::hours(1))
            ),
        );
        r.chat(10, 10);
        said_once(&mut r, "stopped");
    }

    #[test]
    fn the_said_set_is_per_state_and_kept_across_scans() {
        let mut r = rig("said");
        r.on();
        r.chat(50, -40);
        assert_eq!(r.scan(), 0);
        assert_eq!(r.said.lock().expect("a lock").len(), 1);
        // the state changes: said anew, once
        r.held("cli", "idle");
        r.chat(10, 10);
        assert_eq!(r.scan(), 0);
        assert_eq!(r.scan(), 0);
        let log = r.log();
        assert_eq!(log.len(), 2, "{log:?}");
        assert!(log[0].ends_with("not queued - late"));
        assert!(log[1].ends_with("not queued - in a terminal"));
        assert_eq!(r.said.lock().expect("a lock").len(), 2);
        // a fresh set says the first again
        r.said = Said::default();
        assert_eq!(r.scan(), 0);
        assert_eq!(r.log().len(), 3);
    }

    #[test]
    fn a_job_that_cannot_be_made_is_an_error_line_and_the_marker_keeps_it() {
        let mut r = rig("error");
        r.on();
        r.chat(10, 10);
        // the transcript goes after the scan found it and before the marker,
        // by the racer hook: the job cannot be made
        let path = r
            .root
            .join("claude/projects/grp")
            .join(format!("{SID1}.jsonl"));
        let gone = path.clone();
        let cache_keep = r.scan_with_racer(Arc::new(move |_, _| {
            let _ = fs::remove_file(&gone);
        }));
        assert_eq!(cache_keep, 0);
        let log = r.log();
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(
            log[0].starts_with(&format!("auto-continue: {SID8} not queued - error: ")),
            "{log:?}"
        );
        let m = r.marker().expect("a marker");
        assert_eq!(m["jobId"], Value::Null);
        assert!(m["error"].is_string());
        assert!(r.jobs().is_empty());
    }

    impl Rig {
        fn scan_with_racer(&mut self, racer: Racer) -> usize {
            self.act.racer = racer;
            self.scan()
        }
    }

    #[test]
    fn a_marker_made_by_another_scan_first_is_left_alone() {
        let mut r = rig("racer");
        r.on();
        r.chat(10, 10);
        let made = Arc::new(Mutex::new(false));
        let flag = made.clone();
        let n = r.scan_with_racer(Arc::new(move |dir, key| {
            // the other scan's marker, there just before this one's
            let _ = fs::create_dir_all(dir);
            let _ = fs::write(dir.join(format!("{key}.json")), r#"{"source":"overlay"}"#);
            *flag.lock().expect("a lock") = true;
        }));
        assert!(*made.lock().expect("a lock"));
        assert_eq!(n, 0);
        assert!(r.log().is_empty());
        assert!(r.jobs().is_empty());
        assert_eq!(r.marker().expect("a marker")["source"], "overlay");
    }

    #[test]
    fn an_unreadable_process_table_is_logged_as_an_error() {
        let mut r = rig("procs");
        r.on();
        r.chat(10, 10);
        r.act.procs = Arc::new(|| None);
        assert_eq!(r.scan(), 0);
        assert_eq!(
            r.log(),
            ["auto-continue: the process table could not be read"]
        );
    }
}
