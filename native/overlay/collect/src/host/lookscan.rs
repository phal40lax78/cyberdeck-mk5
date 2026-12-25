//! The cut-off look's scan on a thread of its own (SPEC 3.10 "The look"):
//! what [Invoke-ChatOverlayCycle](src/overlay-data.ps1) does when its cadence
//! says look - the transcripts read for a limit or a 529
//! ([crate::cutoff::scan]), the answered marks read and the old ones pruned
//! ([crate::marks::prune]), and the restart notes read and written
//! ([crate::restarts::cutoffs] with `prune`) - so the loop never waits on a
//! disk. The cadence stays in the pass ([crate::cycle]): it hands back a
//! [ScanJob], the caches moved into it (`std::mem::take`, no sharing, no
//! lock), and they come back with the result ([ScanOut]), which lands at the
//! start of the next pass ([Scanner::poll]). One scan at a time: the pass
//! holds the cadence while one is out, so a look that comes due meanwhile is
//! taken the pass it lands. A scan past [crate::ostep::STEP_MAX] is
//! abandoned with its caches, as the card's read is
//! ([crate::card::worker]).

use crate::background::BackgroundCache;
use crate::types::{CiMap, CiSet, CutOff, Entry, Env, JobView, Proc, Seams};
use chatq_core::time::Instant;
use chrono::NaiveDateTime;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

/// Everything one scan reads and keeps, owned: [Seams] are not `Send`, so
/// the few values the scan takes from them are carried and the seams made
/// again on the thread.
pub struct ScanJob {
    pub env: Env,
    /// the clock at the scan, and the pass's wall time
    pub clock: Instant,
    pub wall: NaiveDateTime,
    /// the pass's monotonic ms as the cadence counts it, for `CutAgain`
    pub mono_ms: i64,
    /// the chats busy or waiting, left out of the scan
    pub working: CiSet,
    pub cut_cache: CiMap<crate::cutoff::Entry>,
    pub reads: u64,
    pub restart: crate::restarts::RestartState,
    /// whether the restart notes are looked at: cutOff, the ask, the crash
    /// continue (`$askAny -or cutOff -or crashOn`)
    pub restart_on: bool,
    pub alive: Vec<Entry>,
    pub jobs: Vec<JobView>,
    pub host_work: PathBuf,
    pub auto_dir: PathBuf,
    pub procs: Option<Vec<Proc>>,
    pub code_logs: Option<Vec<PathBuf>>,
    pub is_windows: bool,
    /// a test's alive test, in place of the machine's
    pub host_alive: Option<crate::hostwork::Alive>,
    /// the transcripts' background scan state the notes' look shares with
    /// the pass: its own, kept between scans by the [Scanner]
    pub background: BackgroundCache,
}

impl std::fmt::Debug for ScanJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScanJob")
            .field("mono_ms", &self.mono_ms)
            .finish_non_exhaustive()
    }
}

/// What a scan found, and the caches it hands back.
pub struct ScanOut {
    pub mono_ms: i64,
    /// the cut-off rows, or the `cut off: ` error's words
    pub cut: Result<Vec<CutOff>, String>,
    pub cut_cache: CiMap<crate::cutoff::Entry>,
    pub reads: u64,
    /// the state with the rows in `scan`: the last look's where this one
    /// threw
    pub restart: crate::restarts::RestartState,
    /// the `restart: ` error's words
    pub restart_err: Option<String>,
    /// a window waits on VS Code's log: looked at again in 2 s
    pub pending: bool,
    /// the answered marks, read after the old ones were pruned
    pub asked: CiSet,
    pub host_alive: Option<crate::hostwork::Alive>,
    pub background: BackgroundCache,
    pub took_ms: u128,
}

/// [Invoke-ChatOverlayCycle](src/overlay-data.ps1)'s look, the scan part:
/// the cut-off scan, `Read-ChatqAskState` (the marks over 8 days old
/// deleted), `Get-ChatRestartCutOffs -Prune`.
pub fn scan(mut j: ScanJob) -> ScanOut {
    let t0 = std::time::Instant::now();
    let env = j.env.clone();
    let cut = crate::cutoff::scan(
        &env,
        env.zone.wall(j.clock),
        crate::cutoff::SCAN_HOURS,
        &j.working,
        &mut j.cut_cache,
        &mut j.reads,
    )
    .map_err(|e| format!("cut off: {e}"));
    crate::marks::prune(&j.auto_dir, j.clock);
    let asked = crate::restarts::ask_marks(&j.auto_dir, ".json", j.clock);
    let mut restart_err = None;
    let mut pending = false;
    if j.restart_on {
        let clock = j.clock;
        let mut seams = Seams::real();
        seams.clock = Box::new(move || clock);
        let procs = j.procs.take();
        seams.procs = Box::new(move || procs.clone());
        seams.code_logs = j.code_logs.take();
        seams.is_windows = j.is_windows;
        let real = crate::hostwork::alive_once();
        let hw = j.host_alive.take();
        let host_alive = |pid: i32, start: Option<Instant>| match &hw {
            Some(f) => f(pid, start),
            None => real(pid, start),
        };
        let i = crate::restarts::Inputs {
            dir: &j.host_work,
            live: &j.alive,
            asked: &asked,
            jobs: &j.jobs,
            now: j.wall,
            host_alive: &host_alive,
            prune: true,
        };
        match crate::restarts::cutoffs(&mut j.restart, &mut j.background, &i, &seams, &env) {
            Ok(f) => {
                j.restart.scan = f.rows;
                pending = f.pending;
            }
            Err(e) => restart_err = Some(format!("restart: {e}")),
        }
        j.host_alive = hw;
    } else {
        j.restart.scan.clear();
    }
    ScanOut {
        mono_ms: j.mono_ms,
        cut,
        cut_cache: j.cut_cache,
        reads: j.reads,
        restart: j.restart,
        restart_err,
        pending,
        asked,
        host_alive: j.host_alive,
        background: j.background,
        took_ms: t0.elapsed().as_millis(),
    }
}

/// A scan out: its answer's end, and when it began.
struct Out {
    rx: mpsc::Receiver<ScanOut>,
    began: std::time::Instant,
    /// the clock when it began, against an answer's end
    started: Instant,
}

/// The scan thread: one scan at a time.
#[derive(Default)]
pub struct Scanner {
    out: Option<Out>,
    /// a scan given up on whose thread still runs: it may yet write the
    /// restart notes, so no other scan starts until it ends
    abandoned: Option<mpsc::Receiver<ScanOut>>,
    /// the notes' look's own background cache, between scans
    background: BackgroundCache,
    /// a test's wait for a scan's answer ([Scanner::poll]): the passes of a
    /// rig are a count of the scan's lands, not a race with its thread
    pub settle: Option<Duration>,
}

impl std::fmt::Debug for Scanner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scanner")
            .field("out", &self.out.is_some())
            .finish()
    }
}

/// How a scan that did not come back is worded after `cut off: `.
pub const TOO_LONG: &str = "the look did not end in 30 s";
/// Why no scan starts while one given up on still runs.
pub const STILL_RUNNING: &str = "an abandoned look is still running";
/// A scan that ended without an answer: its thread panicked.
pub const NO_ANSWER: &str = "the look ended without an answer";

impl Scanner {
    /// A scan is out, or one given up on still runs.
    pub fn busy(&mut self) -> bool {
        if self.out.is_some() {
            return true;
        }
        let running = self
            .abandoned
            .as_ref()
            .is_some_and(|rx| matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        if !running {
            self.abandoned = None;
        }
        running
    }

    /// `job` started on a thread of its own; Err with why it did not.
    pub fn start(&mut self, mut job: ScanJob) -> Result<(), String> {
        if self.busy() {
            return Err(format!("cut off: {STILL_RUNNING}"));
        }
        job.background = std::mem::take(&mut self.background);
        let started = job.clock;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("lookscan".into())
            .spawn(move || {
                let _ = tx.send(scan(job));
            })
            .map_err(|e| format!("cut off: the look did not start: {e}"))?;
        self.out = Some(Out {
            rx,
            began: std::time::Instant::now(),
            started,
        });
        Ok(())
    }

    /// The scan that ended since the last look, with the clock it began
    /// at: its result, or why it gave none - then its caches are lost, and
    /// made again empty. None while it runs.
    pub fn poll(&mut self, limit: Duration) -> Option<(Instant, Result<ScanOut, String>)> {
        let o = self.out.as_ref()?;
        let started = o.started;
        let heard = match self.settle {
            Some(w) => o.rx.recv_timeout(w).map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => mpsc::TryRecvError::Empty,
                mpsc::RecvTimeoutError::Disconnected => mpsc::TryRecvError::Disconnected,
            }),
            None => o.rx.try_recv(),
        };
        let got = match heard {
            Ok(mut r) => {
                self.background = std::mem::take(&mut r.background);
                Ok(r)
            }
            Err(mpsc::TryRecvError::Empty) if o.began.elapsed() < limit => return None,
            Err(mpsc::TryRecvError::Empty) => {
                // the thread runs on: held, not dropped, to know when it ends
                self.abandoned = self.out.take().map(|o| o.rx);
                Err(format!("cut off: {TOO_LONG}"))
            }
            Err(mpsc::TryRecvError::Disconnected) => Err(format!("cut off: {NO_ANSWER}")),
        };
        self.out = None;
        Some((started, got))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::time::Flavour;

    fn job(dir: &std::path::Path) -> ScanJob {
        let mut env = Env::real(Flavour::Core);
        env.claude_home = dir.join("claude");
        ScanJob {
            env,
            clock: chrono::Utc::now(),
            wall: chrono::Local::now().naive_local(),
            mono_ms: 1,
            working: CiSet::new(),
            cut_cache: CiMap::new(),
            reads: 0,
            restart: Default::default(),
            restart_on: true,
            alive: Vec::new(),
            jobs: Vec::new(),
            host_work: dir.join("host-work"),
            auto_dir: dir.join("auto"),
            procs: None,
            code_logs: Some(Vec::new()),
            is_windows: false,
            host_alive: None,
            background: BackgroundCache::default(),
        }
    }

    fn dir(name: &str) -> PathBuf {
        let d = super::super::test_data()
            .join("collect-lookscan")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("a folder");
        d
    }

    #[test]
    fn a_scan_on_a_thread_comes_back_with_its_caches() {
        let d = dir("thread");
        let mut s = Scanner::default();
        s.start(job(&d)).expect("started");
        assert!(s.busy());
        let mut got = None;
        for _ in 0..200 {
            if let Some(r) = s.poll(Duration::from_secs(30)) {
                got = Some(r);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (_, r) = got.expect("an answer");
        let r = r.expect("a scan");
        assert!(r.cut.expect("rows").is_empty());
        assert!(r.restart_err.is_none() && !r.pending);
        assert!(!s.busy());
    }

    #[test]
    fn a_scan_past_its_time_is_abandoned_with_its_words() {
        let d = dir("late");
        let mut s = Scanner::default();
        // a job whose thread never answers: the sender held, not sent
        let (tx, rx) = mpsc::channel::<ScanOut>();
        s.out = Some(Out {
            rx,
            began: std::time::Instant::now() - Duration::from_secs(31),
            started: chrono::Utc::now(),
        });
        let (_, r) = s.poll(Duration::from_secs(30)).expect("past its time");
        assert_eq!(
            r.err().as_deref(),
            Some("cut off: the look did not end in 30 s")
        );
        // its thread still runs: no other scan starts until it ends
        assert!(s.busy());
        let e = s.start(job(&d)).expect_err("held");
        assert_eq!(e, "cut off: an abandoned look is still running");
        drop(tx);
        assert!(!s.busy());
        drop(d);
    }

    #[test]
    fn a_scan_that_panicked_says_it_gave_no_answer() {
        let mut s = Scanner::default();
        let (tx, rx) = mpsc::channel::<ScanOut>();
        drop(tx);
        s.out = Some(Out {
            rx,
            began: std::time::Instant::now(),
            started: chrono::Utc::now(),
        });
        let (_, r) = s.poll(Duration::from_secs(30)).expect("ended");
        assert_eq!(
            r.err().as_deref(),
            Some("cut off: the look ended without an answer")
        );
    }
}
