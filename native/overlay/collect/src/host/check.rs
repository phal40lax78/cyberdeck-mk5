//! A check day (SPEC 3.10): `overlay.hostCheck` true beside `overlay.host`
//! rust, read when the host starts. The PowerShell host's collector runs
//! beside this one as a checker, a process of its own
//! ([Start-ChatOverlayCheckHost](src/overlay-host.ps1)): Windows PowerShell
//! on its `-HostPid` command, its stdin a pipe the host holds, closed to tell
//! it to go. It writes `data/native/overlay-ps-check.json` every pass and
//! never takes the lock, nor writes overlay.pid or overlay.json, nor reads
//! overlay-cmd.
//!
//! Each pass this host saves a snapshot, that file is [diffed](crate::diff)
//! with it as the shadow diffs overlay.json: the same [MASKS], a difference
//! reported once it has held its passes ([Tracker]), the leaks left out
//! while the checker is young ([WarmUp]), the cut-off rows through
//! [cut_rows_of]. What it finds is a line each in `data/logs/overlay-check.log`.
//! A file missing, or one whose `at` is more than [STALE_MS] from now, is
//! compared with nothing and the trackers start again.
//!
//! A checker that ends is started again, 3 starts in 10 minutes at most
//! ([panel::MAX_STARTS]); past them it is left off for this run, said once,
//! with no fuse: a check day must never cost the host.

use super::console::{self, ConsoleChild};
use crate::diff::{CHECK_MASKS, MASKS, Tracker, WarmUp, cut_rows_of, diff};
use crate::paths::OverlayPaths;
use crate::shadow::{Log, diff_line, ps_private};
use crate::types::{Ctx, Pass};
use crate::words::ps_int64;
use chatq_core::fsx;
use chatq_core::json::{get, truthy};
use chatq_core::launch::{join_path, ps_quote};
use chatq_core::time::Flavour;
use serde_json::Value;
use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant as Mono};

/// The checker's file is compared only while its `at` is this near now.
pub const STALE_MS: i64 = 10_000;
/// A sample line this often.
const SAMPLE: Duration = Duration::from_secs(60);

/// What starts the checker's process: the OS, or a test's stand-in.
pub type Spawn = Box<dyn Fn() -> io::Result<Box<dyn ConsoleChild>>>;

/// Whether config.json at `config` asks for a check day: `overlay.hostCheck`
/// true. A file missing or unreadable is false.
pub fn wanted(config: &Path, fl: Flavour) -> bool {
    let cfg = fsx::read_json(config, fl);
    truthy(get(get(cfg.as_ref(), "overlay"), "hostCheck"))
}

/// The checker's command: the loader (the default parts, no
/// CHATQ_ALLPARTS), then Start-ChatOverlayCheckHost for `host_pid`; a failure
/// in `log_dir`'s overlay.log. No CHATQ_RUST_HOST: it is not a host.
pub fn check_command(
    script: &str,
    log_dir: &str,
    host_pid: u32,
    env: &dyn Fn(&str) -> Option<String>,
) -> String {
    let pre = format!("$env:CHATQ_OVERLAY='1'; {}", console::env_lines(env));
    let log = join_path(log_dir, "overlay.log", '\\');
    format!(
        "{pre}try {{ . {}; [void](Start-ChatOverlayCheckHost -HostPid {host_pid}) }} catch {{ try {{ [void][IO.Directory]::CreateDirectory({}); \
         [IO.File]::AppendAllText({}, (Get-Date).ToString('o') + '  check failed to start: ' + $_.Exception.Message + [char]10) }} catch {{}} }}",
        ps_quote(script),
        ps_quote(log_dir),
        ps_quote(&log)
    )
}

/// The OS's checker: Windows PowerShell on [check_command], for this host.
pub fn os_spawn(paths: &OverlayPaths) -> Spawn {
    let script = paths.script().to_string_lossy().into_owned();
    let logs = paths.core.logs.clone();
    Box::new(move || {
        let cmd = check_command(&script, &logs, std::process::id(), &console::env_now);
        let c = console::powershell(console::console_args(&cmd), std::process::Stdio::piped())
            .spawn()?;
        Ok(Box::new(c))
    })
}

/// The checker and what the host keeps of it.
pub struct Check<'a> {
    spawn: &'a Spawn,
    proc: Option<Box<dyn ConsoleChild>>,
    starts: VecDeque<Mono>,
    tracker: Tracker,
    cut_tracker: Tracker,
    warm: WarmUp,
    log: Log,
    json: PathBuf,
    sampled: Option<Mono>,
}

impl<'a> Check<'a> {
    pub fn new(spawn: &'a Spawn, paths: &OverlayPaths) -> Check<'a> {
        Check {
            spawn,
            proc: None,
            starts: VecDeque::new(),
            tracker: Tracker::default(),
            cut_tracker: Tracker::default(),
            warm: WarmUp::default(),
            log: Log::new(&paths.check_log()),
            json: paths.check_json(),
            sampled: None,
        }
    }

    /// The first start, after the panel's: a file a gone checker left is
    /// removed first, so nothing old is compared.
    pub fn start(&mut self, now: Mono) {
        let _ = std::fs::remove_file(&self.json);
        self.launch(now);
    }

    fn launch(&mut self, now: Mono) {
        self.starts.push_back(now);
        match (self.spawn)() {
            Ok(c) => {
                self.log.line(&format!("check: started {}", c.pid()));
                self.proc = Some(c);
            }
            Err(e) => {
                self.log.line(&format!(
                    "check: the checker did not start: {e} - off for this run"
                ));
            }
        }
    }

    /// One pass with a saved snapshot `snap`, `p` its clock and `ctx` the
    /// pass's state: the checker looked at, then its file compared.
    pub fn step(&mut self, snap: &Value, ctx: &Ctx, p: &Pass, fl: Flavour, now: Mono) {
        // none started yet, or none left: left off for this run
        if self.proc.is_none() {
            return;
        }
        if let Some(code) = self.proc.as_mut().and_then(|c| c.exited()) {
            let pid = self.proc.take().map_or(0, |c| c.pid());
            self.log.line(&format!("check: {pid} ended ({code})"));
            self.starts
                .retain(|t| now.saturating_duration_since(*t) < super::panel::WINDOW);
            if self.starts.len() >= super::panel::MAX_STARTS {
                self.log
                    .line("check: the checker keeps ending - off for this run");
                return;
            }
            self.launch(now);
        }
        let now_ms = p.now.timestamp_millis();
        let file = fsx::read_json(&self.json, fl).filter(|f| {
            ps_int64(get(Some(f), "at")).is_some_and(|at| (now_ms - at).abs() <= STALE_MS)
        });
        let (mut diffs, mut cut_diffs) = (0, 0);
        let mut check_pid = None;
        match &file {
            // no checker's word to compare: what was held starts again
            None => {
                self.tracker = Tracker::default();
                self.cut_tracker = Tracker::default();
            }
            Some(f) => {
                check_pid = ps_int64(get(Some(f), "pid"));
                let mut masks = MASKS.to_vec();
                masks.extend_from_slice(CHECK_MASKS);
                // the Rust host's own, stamped on: the checker reads no
                // pickups and marks no shared file
                masks.extend_from_slice(&["pickups", "rows[*].sameFile"]);
                if self.warm.step(check_pid, now) {
                    masks.push("header.leaks");
                }
                let step = self.tracker.step(diff(f, snap, &masks));
                self.say(&step.new, &step.gone);
                diffs = step.held.len();
                let step = self.cut_tracker.step(cut_rows_of(f, snap));
                self.say(&step.new, &step.gone);
                cut_diffs = step.held.len();
            }
        }
        if self
            .sampled
            .is_none_or(|s| now.saturating_duration_since(s) >= SAMPLE)
        {
            self.sampled = Some(now);
            let private = crate::sys::own_private_bytes().unwrap_or(0);
            let theirs = ps_private(ctx, check_pid, p)
                .map(|b| format!(" checkPrivate={b}"))
                .unwrap_or_default();
            self.log.line(&format!(
                "sample private={private}{theirs} diffs={diffs} cutDiffs={cut_diffs}"
            ));
        }
    }

    fn say(&self, new: &[crate::diff::FieldDiff], gone: &[String]) {
        for d in new {
            self.log.line(&diff_line(d));
        }
        for g in gone {
            self.log.line(&format!("agree {g}"));
        }
    }

    /// The checker told to go ([console::STOP_WAIT]), its file removed.
    pub fn stop(&mut self) {
        if let Some(mut c) = self.proc.take() {
            c.stop(console::STOP_WAIT);
        }
        let _ = std::fs::remove_file(&self.json);
    }
}

#[cfg(test)]
mod tests {
    use super::console::tests::Spawner;
    use super::*;
    use crate::diff::{CUT_HOLD, LEAK_WARM_UP};
    use chatq_core::time::Zone;
    use serde_json::json;

    const FL: Flavour = Flavour::Desktop;

    struct Day {
        paths: OverlayPaths,
        sp: Spawner,
        spawn: Spawn,
    }

    fn day(name: &str) -> Day {
        let d = super::super::test_data().join(name);
        let _ = std::fs::remove_dir_all(&d);
        let data = d.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        std::fs::create_dir_all(paths.check_json().parent().unwrap()).unwrap();
        let sp = Spawner::default();
        let s2 = sp.clone();
        let spawn: Spawn = Box::new(move || {
            use console::ConsoleSpawn;
            s2.spawn("check")
        });
        Day { paths, sp, spawn }
    }

    fn log(d: &Day) -> String {
        std::fs::read_to_string(d.paths.check_log()).unwrap_or_default()
    }

    /// A pass at the real clock; the checker's file written with `at` now
    /// less `age_ms`, then the host's `snap` stepped against it.
    fn pass(c: &mut Check, d: &Day, file: Value, snap: Value, age_ms: i64, now: Mono) {
        let p = Pass::start(chrono::Utc::now(), Zone::Local);
        let mut file = file;
        file["at"] = json!(p.now.timestamp_millis() - age_ms);
        std::fs::write(d.paths.check_json(), file.to_string()).unwrap();
        c.step(&snap, &Ctx::default(), &p, FL, now);
    }

    #[test]
    fn a_check_day_is_asked_for_by_one_true_word() {
        let d = day("collect-check-wanted");
        let cfg = d.paths.core.config();
        let ask = |text: &str| {
            std::fs::write(&cfg, text).unwrap();
            wanted(&cfg, FL)
        };
        assert!(ask(r#"{"overlay":{"hostCheck":true}}"#));
        assert!(!ask(r#"{"overlay":{"hostCheck":false}}"#));
        assert!(!ask(r#"{"overlay":{"host":"rust"}}"#));
        assert!(!ask("{ not json"));
        let _ = std::fs::remove_file(&cfg);
        assert!(!wanted(&cfg, FL));
    }

    #[test]
    fn the_command_is_the_default_parts_for_this_host() {
        let env = |n: &str| (n == "CLAUDE_CONFIG_DIR").then(|| "C:\\c h".to_string());
        let cmd = check_command("C:\\r\\Chat.ps1", "C:\\r\\data\\logs", 4242, &env);
        assert!(cmd.starts_with("$env:CHATQ_OVERLAY='1'; "), "{cmd}");
        assert!(cmd.contains("$env:CLAUDE_CONFIG_DIR='C:\\c h'; "), "{cmd}");
        assert!(cmd.contains(". 'C:\\r\\Chat.ps1'"), "{cmd}");
        assert!(
            cmd.contains("Start-ChatOverlayCheckHost -HostPid 4242"),
            "{cmd}"
        );
        assert!(cmd.contains("check failed to start"), "{cmd}");
        assert!(cmd.contains("'C:\\r\\data\\logs\\overlay.log'"), "{cmd}");
        assert!(!cmd.contains("CHATQ_ALLPARTS"), "{cmd}");
        assert!(!cmd.contains("CHATQ_RUST_HOST"), "{cmd}");
    }

    #[test]
    fn a_difference_is_logged_once_it_holds_two_passes_and_agreed_once_it_is_gone() {
        let d = day("collect-check-diff");
        let mut c = Check::new(&d.spawn, &d.paths);
        c.start(Mono::now());
        let t = Mono::now();
        let ps = || json!({ "pid": 7, "counts": { "idle": 1 } });
        let rust = |n| json!({ "pid": 9, "counts": { "idle": n } });
        pass(&mut c, &d, ps(), rust(2), 0, t);
        assert!(!log(&d).contains("diff counts.idle"), "{}", log(&d));
        pass(&mut c, &d, ps(), rust(2), 0, t);
        assert!(log(&d).contains("  diff counts.idle ps=1 rust=2\n"));
        pass(&mut c, &d, ps(), rust(2), 0, t);
        assert_eq!(log(&d).matches("diff counts.idle").count(), 1);
        pass(&mut c, &d, ps(), rust(1), 0, t);
        assert_eq!(log(&d).matches("agree counts.idle").count(), 1);
    }

    #[test]
    fn what_the_masks_cover_is_never_logged() {
        let d = day("collect-check-masks");
        let mut c = Check::new(&d.spawn, &d.paths);
        c.start(Mono::now());
        let t = Mono::now();
        let ps = json!({ "pid": 7, "ui": { "spin": true }, "header": { "ask": { "count": 1 } },
            "rows": [{ "key": "a", "auto": 1 }] });
        let rust = json!({ "pid": 9, "ui": { "spin": false }, "header": { "ask": { "count": 2 } },
            "rows": [{ "key": "a", "auto": 2 }] });
        for _ in 0..4 {
            pass(&mut c, &d, ps.clone(), rust.clone(), 0, t);
        }
        assert!(!log(&d).contains("  diff "), "{}", log(&d));
    }

    #[test]
    fn the_leaks_are_left_out_while_the_checker_is_young() {
        let d = day("collect-check-warm");
        let mut c = Check::new(&d.spawn, &d.paths);
        c.start(Mono::now());
        let t = Mono::now();
        let ps = json!({ "pid": 7, "header": { "leaks": [{ "name": "x", "grewGB": 2.0, "nowGB": 3.0, "minutes": 10, "pid": 5 }] } });
        let rust = json!({ "pid": 9, "header": { "leaks": [] } });
        // the hold is 40 passes
        for _ in 0..45 {
            pass(&mut c, &d, ps.clone(), rust.clone(), 0, t);
        }
        assert!(!log(&d).contains("header.leaks"), "{}", log(&d));
        let later = t + LEAK_WARM_UP + Duration::from_secs(1);
        for _ in 0..45 {
            pass(&mut c, &d, ps.clone(), rust.clone(), 0, later);
        }
        assert!(log(&d).contains("  diff header.leaks"), "{}", log(&d));
    }

    #[test]
    fn a_stale_file_is_not_compared_and_starts_what_was_held_again() {
        let d = day("collect-check-stale");
        let mut c = Check::new(&d.spawn, &d.paths);
        c.start(Mono::now());
        let t = Mono::now();
        let ps = || json!({ "pid": 7, "counts": { "idle": 1 } });
        let rust = json!({ "pid": 9, "counts": { "idle": 2 } });
        pass(&mut c, &d, ps(), rust.clone(), 0, t);
        pass(&mut c, &d, ps(), rust.clone(), 11_000, t);
        // the stale pass reset the run: this is the first again
        pass(&mut c, &d, ps(), rust.clone(), 0, t);
        assert!(!log(&d).contains("  diff "), "{}", log(&d));
        pass(&mut c, &d, ps(), rust, 0, t);
        assert!(log(&d).contains("  diff counts.idle"), "{}", log(&d));
    }

    #[test]
    fn a_cut_row_on_the_checkers_side_alone_is_said_after_the_cut_hold() {
        let d = day("collect-check-cut");
        let mut c = Check::new(&d.spawn, &d.paths);
        c.start(Mono::now());
        let t = Mono::now();
        let ps = json!({ "pid": 7, "rows": [{ "key": "c:a", "status": "cutoff", "since": 1000, "title": "A" }] });
        let rust = json!({ "pid": 9, "rows": [] });
        for _ in 0..CUT_HOLD - 1 {
            pass(&mut c, &d, ps.clone(), rust.clone(), 0, t);
        }
        assert!(!log(&d).contains("cut[c:a]"), "{}", log(&d));
        pass(&mut c, &d, ps, rust, 0, t);
        assert!(log(&d).contains("  diff cut[c:a] ps={"), "{}", log(&d));
    }

    #[test]
    fn a_checker_that_ends_is_started_again_and_the_third_start_is_the_last() {
        let d = day("collect-check-ends");
        let mut c = Check::new(&d.spawn, &d.paths);
        let t = Mono::now();
        c.start(t);
        let snap = json!({});
        let p = Pass::start(chrono::Utc::now(), Zone::Local);
        for n in 1..=3u32 {
            let pid = 4100 + n;
            d.sp.rec.borrow_mut().gone.push(pid);
            c.step(&snap, &Ctx::default(), &p, FL, t);
            assert_eq!(d.sp.rec.borrow().spawns.len(), (n as usize + 1).min(3));
        }
        let l = log(&d);
        assert_eq!(l.matches("check: started ").count(), 3, "{l}");
        assert_eq!(
            l.matches("keeps ending - off for this run").count(),
            1,
            "{l}"
        );
        c.step(&snap, &Ctx::default(), &p, FL, t);
        assert_eq!(log(&d).matches("keeps ending").count(), 1);
        assert_eq!(d.sp.rec.borrow().spawns.len(), 3);
    }

    #[test]
    fn a_checker_that_will_not_start_is_said_once() {
        let d = day("collect-check-fail");
        let spawn: Spawn = Box::new(|| Err(io::Error::other("no powershell")));
        let mut c = Check::new(&spawn, &d.paths);
        let t = Mono::now();
        c.start(t);
        let p = Pass::start(chrono::Utc::now(), Zone::Local);
        c.step(&json!({}), &Ctx::default(), &p, FL, t);
        c.step(&json!({}), &Ctx::default(), &p, FL, t);
        let l = log(&d);
        assert_eq!(
            l.matches("check: the checker did not start: no powershell - off for this run")
                .count(),
            1,
            "{l}"
        );
    }

    #[test]
    fn stopping_it_stops_the_child_and_removes_its_file() {
        let d = day("collect-check-stop");
        let mut c = Check::new(&d.spawn, &d.paths);
        c.start(Mono::now());
        std::fs::write(d.paths.check_json(), "{}").unwrap();
        c.stop();
        assert!(d.sp.rec.borrow().lines.contains(&"4101 closed".to_string()));
        assert!(!d.paths.check_json().exists());
    }

    #[test]
    fn a_start_removes_a_file_a_gone_checker_left() {
        let d = day("collect-check-stale-start");
        std::fs::write(d.paths.check_json(), "{}").unwrap();
        let mut c = Check::new(&d.spawn, &d.paths);
        c.start(Mono::now());
        assert!(!d.paths.check_json().exists());
        assert!(log(&d).contains("  check: started 4101\n"));
    }
}
