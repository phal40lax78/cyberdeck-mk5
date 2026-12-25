//! The overlay's PowerShell steps (SPEC 3.9): src/overlay-step.ps1 run
//! through chatq-core's [step runner](chatq_core::step), started with no
//! window ([crate::sys::spawn]) and never waited on: [Stepper::poll] looks
//! once a pass, and kills a step past its time ([STEP_MAX]). A step's
//! files are `D/native/ostep-<pid>-<n>.in.json` and `.out.json`, `<pid>`
//! the collector's own, apart from chatqd's `step-<n>`; [sweep] removes
//! those a gone collector left. The shadow's op is `look` in peek mode:
//! what PowerShell's cut-off look would show, worked out and nothing
//! written. The Rust host's are its acting verbs ([crate::host::act]), in
//! two lanes of their own, numbered apart ([Stepper::lane]).

use crate::paths::{OverlayPaths, user_home};
use crate::types::{CutOff, Proc};
use chatq_core::paths::join;
use chatq_core::step::{self, Answer, Files, Launch, Running};
use chatq_core::time::Flavour;
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant as Mono};

/// How often the shadow takes a peek look: PowerShell's own look cadence.
pub const LOOK_EVERY: Duration = Duration::from_secs(60);

/// How long a step may run before [Stepper::poll] kills it. A warm look
/// takes about 1.1 s and a cold one a few; one past this is hung (a read
/// that blocks, a handle that will not say). Under [LOOK_EVERY], so a hung
/// step costs one look and never stops the next.
pub const STEP_MAX: Duration = Duration::from_secs(30);

/// Kills in a row from which a [Stepper] is stalled ([Stepper::stalled]):
/// PowerShell itself is not starting, as on 2026-10-28's night when
/// Windows ran out of commit and every new PowerShell on the PC hung at
/// its start for 10-15 minutes. A step that ends on its own, whatever it
/// answers, ends the run.
pub const STALL_AT: u32 = 3;

/// The shadow's look cadence while its steps are stalled: one try in this
/// long, not a 30 s kill a minute.
pub const STALLED_EVERY: Duration = Duration::from_secs(600);

/// After a kill, how long the step's end is waited for before its files go.
const KILL_WAIT: Duration = Duration::from_millis(250);

/// FILETIME at 1970-01-01, in 100 ns.
const FILETIME_UNIX: u64 = 116_444_736_000_000_000;

/// R/src/overlay-step.ps1
pub fn script(paths: &OverlayPaths) -> PathBuf {
    PathBuf::from(join(&join(&paths.core.root, "src"), "overlay-step.ps1"))
}

/// Step `n` of the collector `pid`'s.
pub fn files(paths: &OverlayPaths, pid: u32, n: u32) -> Files {
    Files {
        step_in: paths.core.native_file(&format!("ostep-{pid}-{n}.in.json")),
        step_out: paths.core.native_file(&format!("ostep-{pid}-{n}.out.json")),
    }
}

/// The step files a gone collector left, removed: `ostep-<pid>-<n>`'s In
/// and Out, and the `.tmp` either is written through, of every pid `alive`
/// says no process has. `own`'s are removed too, as a gone collector's
/// whose pid this one was given: called before this collector's first
/// step, none is its own yet. What it removed, by path.
pub fn sweep(paths: &OverlayPaths, own: u32, alive: impl Fn(u32) -> bool) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(paths.core.native_dir()) else {
        return Vec::new();
    };
    let mut gone = Vec::new();
    for e in dir.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(step_pid) else {
            continue;
        };
        if (pid == own || !alive(pid)) && std::fs::remove_file(e.path()).is_ok() {
            gone.push(e.path());
        }
    }
    gone.sort();
    gone
}

/// The collector pid of a step file's name, `ostep-<pid>-<n>.in.json` or
/// `.out.json`, either with `.tmp` after; None for any other name.
fn step_pid(name: &str) -> Option<u32> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (pid, rest) = name.strip_prefix("ostep-")?.split_once('-')?;
    let rest = rest.strip_suffix(".tmp").unwrap_or(rest);
    let n = rest
        .strip_suffix(".in.json")
        .or_else(|| rest.strip_suffix(".out.json"))?;
    if !digits(pid) || !digits(n) {
        return None;
    }
    pid.parse().ok()
}

/// A FILETIME as an ISO UTC time, 7 digits of the second: the `o` form
/// every edition of PowerShell reads back the same.
pub fn iso(ft: u64) -> Option<String> {
    let since = ft.checked_sub(FILETIME_UNIX)?;
    let at = chrono::DateTime::from_timestamp((since / 10_000_000) as i64, 0)?;
    Some(format!(
        "{}.{:07}Z",
        at.format("%Y-%m-%dT%H:%M:%S"),
        since % 10_000_000
    ))
}

/// The process table a step is fed in place of its own (no C# compile, no
/// WMI query): the claude and node processes, each with its parent, name
/// and start, which is all the liveness test reads.
pub fn procs_arg(table: &[Proc]) -> Value {
    Value::Array(
        table
            .iter()
            .filter(|p| crate::sys::procs::is_claude_or_node(&p.name))
            .map(|p| {
                json!({
                    "pid": p.pid, "parent": p.parent, "name": p.name,
                    "start": p.created.and_then(iso),
                })
            })
            .collect(),
    )
}

/// In: `{v, op, version, hostPid, args}`, `hostPid` the collector's.
pub fn in_json(op: &str, version: &str, pid: u32, args: Value) -> Value {
    json!({ "v": 1, "op": op, "version": version, "hostPid": pid, "args": args })
}

/// An ISO time from a step, as epoch ms ([ConvertTo-ChatOverlayMs](src/overlay-data.ps1)'s).
fn ms_of(v: Option<&Value>) -> Option<i64> {
    let s = v?.as_str()?;
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|t| t.timestamp_millis())
}

/// What a peek look answered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// the rows the look would show, the 12 h keep applied
    pub cutoff: Vec<CutOff>,
    /// compiles and WMI queries the step was asked for and refused: 0
    pub compiles: i64,
    pub wmi: i64,
}

/// A look's `result`: `{cutOff: [{id, title, why, resetsAt, at, cwd, path,
/// cause}], compiles, wmi}`, times as ISO strings.
pub fn look_of(m: &Map<String, Value>) -> Option<Look> {
    let r = m.get("result")?.as_object()?;
    let rows = r.get("cutOff")?.as_array()?;
    let n = |k: &str| r.get(k).and_then(Value::as_i64).unwrap_or(0);
    Some(Look {
        cutoff: cutoffs_of(rows),
        compiles: n("compiles"),
        wmi: n("wmi"),
    })
}

/// A step's cut-off rows (a look's, an `act-look`'s), times as ISO strings.
pub fn cutoffs_of(rows: &[Value]) -> Vec<CutOff> {
    let s = |c: &Value, k: &str| c.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    rows.iter()
        .filter(|c| c.is_object())
        .map(|c| CutOff {
            id: s(c, "id"),
            title: s(c, "title"),
            why: s(c, "why"),
            resets_at: ms_of(c.get("resetsAt")),
            at: ms_of(c.get("at")),
            cwd: s(c, "cwd"),
            path: s(c, "path"),
            cause: s(c, "cause"),
            ..CutOff::default()
        })
        .collect()
}

/// A step that ended: its outcome and what it cost.
#[derive(Debug)]
pub struct Done<A = Look> {
    pub n: u32,
    pub op: String,
    pub code: i32,
    pub ms: u128,
    pub peak: Option<u64>,
    /// its CPU time, kernel and user ([StepChild::cpu_ms]): a step killed
    /// with ~0 never got to run PowerShell's own start
    pub cpu: Option<u128>,
    pub answer: Answer<A>,
    /// why it was killed, when it was: past its time, or still running at
    /// the shadow's stop; its answer is then none
    pub killed: Option<String>,
}

impl Done {
    /// The shadow log's line for it: wall time, exit code and peak
    /// private bytes, the H1 gate's figures; a killed one's then ends with
    /// the kill's exit code (-1: the kill was not seen to take) and its
    /// CPU time.
    pub fn line(&self) -> String {
        let peak = self.peak.map_or("?".into(), |b| b.to_string());
        let ended = match &self.killed {
            Some(_) => "killed".to_string(),
            None => format!("exited {}", self.code),
        };
        let mut l = format!(
            "ostep {} {} {ended} after {} ms peakPrivate={peak}",
            self.n, self.op, self.ms
        );
        match (&self.killed, &self.answer) {
            (Some(why), _) => {
                let cpu = self.cpu.map_or("?".into(), |c| c.to_string());
                l.push_str(&format!(
                    ": helper step {why} exit={} cpuMs={cpu}",
                    self.code
                ));
            }
            (None, Answer::Ok(k)) => l.push_str(&format!(
                " cutOff={} compiles={} wmi={}",
                k.cutoff.len(),
                k.compiles,
                k.wmi
            )),
            (None, a) => l.push_str(&format!(": helper step {}", a.reason().unwrap_or_default())),
        }
        l
    }
}

/// One step at a time, started when due, looked at once a pass and killed
/// past its time; `A` what a good answer is, as `good` takes it from Out.
pub struct Stepper<S: step::Spawn, A = Look> {
    spawn: S,
    ps: String,
    version: String,
    pid: u32,
    limit: Duration,
    good: fn(&Map<String, Value>) -> Option<A>,
    n: u32,
    /// what `n` goes up by: 1, or the count of lanes where one collector's
    /// steps run side by side ([Stepper::lane])
    by: u32,
    running: Option<(u32, String, Running<S::Child>)>,
    last: Option<Mono>,
    /// the steps killed in a row, and their CPU time ([STALL_AT])
    kills: u32,
    kills_cpu: u128,
}

/// What a [Stepper]'s child can say once it ended, and its kill.
pub trait StepChild {
    fn peak_private(&self) -> Option<u64>;
    /// Its own run time; None leaves the host's clock to time it, which
    /// can only see the end at the next pass.
    fn run_ms(&self) -> Option<u128>;
    /// Its CPU time so far, kernel and user; None where it cannot say.
    fn cpu_ms(&self) -> Option<u128> {
        None
    }
    /// Ends it at once; one that already ended is left as it is.
    fn kill(&mut self);
}

impl StepChild for crate::sys::spawn::Waited {
    fn peak_private(&self) -> Option<u64> {
        crate::sys::spawn::Waited::peak_private(self)
    }
    fn run_ms(&self) -> Option<u128> {
        crate::sys::spawn::Waited::run_ms(self)
    }
    fn cpu_ms(&self) -> Option<u128> {
        crate::sys::spawn::Waited::cpu_ms(self)
    }
    fn kill(&mut self) {
        crate::sys::spawn::Waited::kill(self)
    }
}

impl<S: step::Spawn> Stepper<S>
where
    S::Child: StepChild,
{
    /// Steps run by `ps` for the collector `pid`, In carrying `version`,
    /// each killed once it has run `limit`. `version` is the panel exe's
    /// own, which native/overlay/build.rs holds to the loader's
    /// `$ChatVersion`: the version the step checks In against. Its
    /// answers a look's ([look_of]).
    pub fn new(spawn: S, ps: &str, version: &str, pid: u32, limit: Duration) -> Self {
        Stepper::with(spawn, ps, version, pid, limit, look_of)
    }
}

impl<S: step::Spawn, A> Stepper<S, A>
where
    S::Child: StepChild,
{
    /// [Stepper::new] for steps whose good answer `good` takes from Out.
    pub fn with(
        spawn: S,
        ps: &str,
        version: &str,
        pid: u32,
        limit: Duration,
        good: fn(&Map<String, Value>) -> Option<A>,
    ) -> Self {
        Stepper {
            spawn,
            ps: ps.to_string(),
            version: version.to_string(),
            pid,
            limit,
            good,
            n: 0,
            by: 1,
            running: None,
            last: None,
            kills: 0,
            kills_cpu: 0,
        }
    }

    /// One of `by` lanes of one collector's steps, its steps numbered
    /// `first`, `first + by`, ...: no two lanes' files meet.
    pub fn lane(mut self, first: u32, by: u32) -> Self {
        self.by = by.max(1);
        self.n = first.wrapping_sub(self.by);
        self
    }

    /// [STALL_AT] or more of its steps killed in a row, none ended on its
    /// own since: PowerShell is not starting.
    pub fn stalled(&self) -> bool {
        self.kills >= STALL_AT
    }

    /// The stall in words: `3 killed at 30 s in a row, 0 ms CPU`.
    pub fn stall(&self) -> String {
        let at = if self.limit.subsec_millis() == 0 {
            format!("{} s", self.limit.as_secs())
        } else {
            format!("{} ms", self.limit.as_millis())
        };
        format!(
            "{} killed at {at} in a row, {} ms CPU",
            self.kills, self.kills_cpu
        )
    }

    /// No step runs.
    pub fn idle(&self) -> bool {
        self.running.is_none()
    }

    /// No step runs, and none started in the last `every`.
    pub fn due(&self, now: Mono, every: Duration) -> bool {
        self.running.is_none() && self.last.is_none_or(|l| now.duration_since(l) >= every)
    }

    /// Starts `op` with `args`: Err with the line to log when the launch
    /// failed (no file is left).
    pub fn start(
        &mut self,
        paths: &OverlayPaths,
        op: &str,
        args: Value,
        now: Mono,
    ) -> Result<(), String> {
        self.n = self.n.wrapping_add(self.by);
        self.last = Some(now);
        let n = self.n;
        let (script, cwd) = (script(paths), user_home().to_string_lossy().into_owned());
        let launch = Launch {
            ps: &self.ps,
            cwd: &cwd,
            script: &script,
            parent: self.pid,
            seams: None,
        };
        let input = in_json(op, &self.version, self.pid, args);
        match step::start(&self.spawn, &launch, files(paths, self.pid, n), &input) {
            Ok(r) => {
                self.running = Some((n, op.to_string(), r));
                Ok(())
            }
            Err(e) => Err(format!("ostep {n} {op}: helper step did not start ({e})")),
        }
    }

    /// The shadow's last act: the step that runs given up to `within` to
    /// end, then killed, so none outlives the shadow and none leaves a
    /// file. `within` and the kill's wait stay under the 2 s the host gives
    /// the shadow to go (Stop-ChatOverlayUi (removed in 0.12.0)).
    pub fn stop(&mut self, fl: Flavour, within: Duration) -> Option<Done<A>> {
        if let Some((_, _, r)) = self.running.as_mut() {
            r.wait(within);
        }
        match self.poll(fl) {
            Some(d) => Some(d),
            None => self.kill("still ran at stop".into()),
        }
    }

    /// The step, once it ended: its Out read (both files then removed) and
    /// classified; or, once it has run its time, killed. None while it
    /// runs within its time, or with none started. A step whose handle
    /// cannot say it ended is one that runs, until its time is up.
    pub fn poll(&mut self, fl: Flavour) -> Option<Done<A>> {
        let (_, _, r) = self.running.as_mut()?;
        let code = r.try_wait();
        let late = code.is_none() && r.elapsed() >= self.limit;
        match code {
            Some(code) => self.ended(fl, code),
            None if late => {
                let why = format!("ran past {} ms", self.limit.as_millis());
                self.kill(why)
            }
            None => None,
        }
    }

    fn ended(&mut self, fl: Flavour, code: i32) -> Option<Done<A>> {
        let (n, op, r) = self.running.take()?;
        let ms = r
            .child()
            .run_ms()
            .unwrap_or_else(|| r.elapsed().as_millis());
        let peak = r.child().peak_private();
        let cpu = r.child().cpu_ms();
        let answer = step::classify(r.finish(fl).as_ref(), code, self.good);
        (self.kills, self.kills_cpu) = (0, 0);
        Some(Done {
            n,
            op,
            code,
            ms,
            peak,
            cpu,
            answer,
            killed: None,
        })
    }

    /// The step that runs, ended now ([StepChild::kill]) and given
    /// [KILL_WAIT] to go; its files removed, and the `.tmp` either was
    /// being written through. Its exit code -1 where it did not say. One
    /// more killed in a row ([Stepper::stalled]).
    fn kill(&mut self, why: String) -> Option<Done<A>> {
        let (n, op, mut r) = self.running.take()?;
        r.child_mut().kill();
        let code = r.wait(KILL_WAIT).unwrap_or(-1);
        let ms = r
            .child()
            .run_ms()
            .unwrap_or_else(|| r.elapsed().as_millis());
        let peak = r.child().peak_private();
        let cpu = r.child().cpu_ms();
        self.kills = self.kills.saturating_add(1);
        self.kills_cpu += cpu.unwrap_or(0);
        let f = r.files();
        f.remove();
        for p in [&f.step_in, &f.step_out] {
            let _ = std::fs::remove_file(tmp_of(p));
        }
        Some(Done {
            n,
            op,
            code,
            ms,
            peak,
            cpu,
            answer: Answer::NoAnswer(code),
            killed: Some(why),
        })
    }
}

/// `<p>.tmp`: what [save_text](chatq_core::fsx::save_text) and
/// [Save-ChatqText](src/queue.ps1) write through.
fn tmp_of(p: &std::path::Path) -> PathBuf {
    let mut t = p.as_os_str().to_owned();
    t.push(".tmp");
    PathBuf::from(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io;
    use std::path::Path;
    use std::process::Command;

    #[test]
    fn a_filetime_is_an_o_string() {
        // 2026-10-28T01:02:03.1234567Z
        let ft = FILETIME_UNIX + 1_793_149_323 * 10_000_000 + 1_234_567;
        assert_eq!(iso(ft).unwrap(), "2026-10-28T01:02:03.1234567Z");
        assert_eq!(iso(5), None);
    }

    // Windows' separators: chatq_core::paths::join is `\` there alone
    #[cfg(windows)]
    #[test]
    fn the_step_files_are_the_collectors_own() {
        let p = OverlayPaths::from_data(r"C:\t\data");
        let f = files(&p, 4242, 3);
        assert!(f.step_in.ends_with(r"native\ostep-4242-3.in.json"), "{f:?}");
        assert!(
            f.step_out.ends_with(r"native\ostep-4242-3.out.json"),
            "{f:?}"
        );
        assert!(script(&p).ends_with(r"src\overlay-step.ps1"));
    }

    #[test]
    fn only_claude_and_node_go_to_the_step() {
        let pr = |pid, name: &str, created| Proc {
            pid,
            parent: 1,
            name: name.into(),
            created,
        };
        let v = procs_arg(&[
            pr(5, "claude", Some(FILETIME_UNIX)),
            pr(6, "Code", None),
            pr(7, "node", None),
        ]);
        assert_eq!(
            v,
            json!([
                { "pid": 5, "parent": 1, "name": "claude", "start": "1970-01-01T00:00:00.0000000Z" },
                { "pid": 7, "parent": 1, "name": "node", "start": null },
            ])
        );
    }

    #[test]
    fn a_look_reads_its_rows_and_times() {
        let out = json!({ "v": 1, "ok": true, "error": null, "result": {
            "cutOff": [{ "id": "a", "title": "T", "why": "limit", "resetsAt": "2026-10-28T01:00:00.0000000Z",
                "at": "2026-10-28T10:00:00.5000000+09:00", "cwd": "C:\\w", "path": "C:\\p.jsonl", "cause": "" }],
            "compiles": 0, "wmi": 0 } });
        let Answer::Ok(k) = step::classify(Some(&out), 0, look_of) else {
            panic!("not ok");
        };
        assert_eq!(k.cutoff.len(), 1);
        let c = &k.cutoff[0];
        assert_eq!((c.id.as_str(), c.why.as_str()), ("a", "limit"));
        assert_eq!(c.resets_at, Some(1_793_149_200_000));
        assert_eq!(c.at, Some(1_793_149_200_500));
        // no cutOff list is no good answer
        let bad = json!({ "v": 1, "ok": true, "result": { "compiles": 0 } });
        assert_eq!(step::classify(Some(&bad), 0, look_of), Answer::NoAnswer(0));
        let v = json!({ "v": 1, "ok": false, "error": "version 0.11.1 is not 0.11.2" });
        assert_eq!(
            step::classify(Some(&v), 0, look_of),
            Answer::Failed("version 0.11.1 is not 0.11.2".into())
        );
    }

    #[test]
    fn a_done_line_carries_the_gates_figures() {
        let d = Done {
            n: 4,
            op: "look".into(),
            code: 0,
            ms: 812,
            peak: Some(70_000_000),
            cpu: Some(400),
            answer: Answer::Ok(Look::default()),
            killed: None,
        };
        assert_eq!(
            d.line(),
            "ostep 4 look exited 0 after 812 ms peakPrivate=70000000 cutOff=0 compiles=0 wmi=0"
        );
        let d = Done {
            peak: None,
            code: 3,
            answer: Answer::DidNotLoad,
            ..d
        };
        assert_eq!(
            d.line(),
            "ostep 4 look exited 3 after 812 ms peakPrivate=?: helper step did not load (exit 3)"
        );
        // a killed one's ends with the kill's exit code and its CPU time,
        // the old line's words first
        let d = Done {
            code: 1,
            cpu: Some(0),
            answer: Answer::NoAnswer(1),
            killed: Some("ran past 30000 ms".into()),
            ..d
        };
        assert_eq!(
            d.line(),
            "ostep 4 look killed after 812 ms peakPrivate=?: helper step ran past 30000 ms exit=1 cpuMs=0"
        );
        let d = Done {
            code: -1,
            cpu: None,
            ..d
        };
        assert!(d.line().ends_with(" exit=-1 cpuMs=?"), "{}", d.line());
    }

    #[test]
    fn a_sweep_takes_the_step_files_of_gone_collectors_and_no_other() {
        let p = data("sweep");
        let names = [
            "ostep-10-1.in.json",
            "ostep-10-2.out.json.tmp",
            "ostep-20-1.in.json",
            "ostep-20-1.out.json",
            "ostep-30-4.out.json",
            "ostep-x-1.in.json",
            "ostep-10-1.json",
            "step-1.in.json",
            "overlay-carry-look.clixml",
        ];
        for n in names {
            std::fs::write(p.core.native_file(n), "{}").unwrap();
        }
        // 10 gone, 20 alive, 30 this collector's own pid, a gone one's reused
        let gone = sweep(&p, 30, |pid| pid == 20 || pid == 30);
        let gone: Vec<String> = gone
            .iter()
            .map(|g| g.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            gone,
            [
                "ostep-10-1.in.json",
                "ostep-10-2.out.json.tmp",
                "ostep-30-4.out.json"
            ]
        );
        for n in &names[2..4] {
            assert!(p.core.native_file(n).exists(), "{n}");
        }
        for n in &names[5..] {
            assert!(p.core.native_file(n).exists(), "{n}");
        }
        // no native folder yet: nothing to sweep
        assert!(sweep(&OverlayPaths::from_data("no-such-folder-x"), 1, |_| false).is_empty());
    }

    // --- the Stepper, on a stub step ---------------------------------------

    /// A data folder of its own, data/native made.
    fn data(name: &str) -> OverlayPaths {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-ostep")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data").join("native")).unwrap();
        OverlayPaths::from_data(d.join("data").to_str().unwrap())
    }

    /// A look's good Out with one row, `a`, written beside the data
    /// folder: what a stub step copies to its Out.
    fn answer(p: &OverlayPaths) -> String {
        let a = Path::new(&p.core.root).join("answer.json");
        let out = json!({ "v": 1, "ok": true, "error": null, "result": {
            "cutOff": [{ "id": "a", "title": "A", "why": "limit", "resetsAt": null, "at": null,
                "cwd": "", "path": "", "cause": "" }],
            "compiles": 0, "wmi": 0 } });
        std::fs::write(&a, out.to_string()).unwrap();
        a.to_string_lossy().into_owned()
    }

    /// std's own child, killed by std.
    struct Kid(std::process::Child);

    impl step::Child for Kid {
        fn wait(&mut self, timeout: Duration) -> Option<i32> {
            let end = Mono::now() + timeout;
            loop {
                match self.0.try_wait() {
                    Ok(Some(s)) => return Some(s.code().unwrap_or(-1)),
                    Ok(None) if Mono::now() < end => std::thread::sleep(Duration::from_millis(20)),
                    _ => return None,
                }
            }
        }
    }

    impl StepChild for Kid {
        fn peak_private(&self) -> Option<u64> {
            Some(7)
        }
        fn run_ms(&self) -> Option<u128> {
            None
        }
        fn kill(&mut self) {
            let _ = self.0.kill();
        }
    }

    /// A stub step: after about `secs`, `copy` (when there is one) to the
    /// Out its command line names, then exit 0.
    struct Stub {
        secs: Cell<u64>,
        copy: Option<String>,
        launches: Cell<u32>,
    }

    fn stub(secs: u64, copy: Option<String>) -> Stub {
        Stub {
            secs: Cell::new(secs),
            copy,
            launches: Cell::new(0),
        }
    }

    impl step::Spawn for Stub {
        type Child = Kid;
        fn spawn(&self, _exe: &str, args: &[String], cwd: &str) -> io::Result<Kid> {
            self.launches.set(self.launches.get() + 1);
            let out = &args[args.iter().position(|a| a == "-Out").unwrap() + 1];
            shell(self.secs.get(), self.copy.as_deref(), out)
                .current_dir(cwd)
                .spawn()
                .map(Kid)
        }
        fn own_start_ticks(&self) -> io::Result<i64> {
            Ok(1)
        }
    }

    #[cfg(windows)]
    fn shell(secs: u64, copy: Option<&str>, out: &str) -> Command {
        use std::os::windows::process::CommandExt;
        let mut line = String::new();
        if secs > 0 {
            // ping's wait: cmd has no sleep of its own
            line.push_str(&format!("ping -n {} 127.0.0.1 >nul & ", secs + 1));
        }
        if let Some(c) = copy {
            line.push_str(&format!("copy /y \"{c}\" \"{out}\" >nul & "));
        }
        line.push_str("exit /b 0");
        let mut c = Command::new(std::env::var("ComSpec").unwrap());
        c.raw_arg("/d /c").raw_arg(&line);
        c
    }

    #[cfg(unix)]
    fn shell(secs: u64, copy: Option<&str>, out: &str) -> Command {
        let mut line = String::new();
        if secs > 0 {
            line.push_str(&format!("sleep {secs}; "));
        }
        if let Some(c) = copy {
            line.push_str(&format!("cp '{c}' '{out}'; "));
        }
        line.push_str("exit 0");
        let mut c = Command::new("/bin/sh");
        c.arg("-c").arg(line);
        c
    }

    fn until_done(st: &mut Stepper<Stub>) -> Done {
        for _ in 0..300 {
            if let Some(d) = st.poll(Flavour::Desktop) {
                return d;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the stub never ended");
    }

    #[test]
    fn one_step_at_a_time_and_the_next_a_minute_after_the_last_began() {
        let p = data("one");
        let mut st = Stepper::new(stub(1, Some(answer(&p))), "ps.exe", "9.9.9", 4242, STEP_MAX);
        let t0 = Mono::now();
        assert!(st.due(t0, LOOK_EVERY));
        assert!(st.poll(Flavour::Desktop).is_none(), "none started");
        st.start(&p, "look", json!({ "peek": true }), t0).unwrap();
        let f = files(&p, 4242, 1);
        let input: Value =
            serde_json::from_str(&std::fs::read_to_string(&f.step_in).unwrap()).unwrap();
        assert_eq!(
            input,
            json!({ "v": 1, "op": "look", "version": "9.9.9", "hostPid": 4242, "args": { "peek": true } })
        );
        // while it runs: never due, however late, and polled without a wait
        assert!(!st.due(t0 + LOOK_EVERY * 2, LOOK_EVERY));
        let t = Mono::now();
        assert!(st.poll(Flavour::Desktop).is_none());
        assert!(
            t.elapsed() < Duration::from_millis(500),
            "{:?}",
            t.elapsed()
        );
        let d = until_done(&mut st);
        assert_eq!(
            (d.n, d.op.as_str(), d.code, d.peak, d.killed.as_deref()),
            (1, "look", 0, Some(7), None)
        );
        let Answer::Ok(k) = &d.answer else {
            panic!("{d:?}")
        };
        assert_eq!(k.cutoff[0].id, "a");
        assert!(!f.step_in.exists() && !f.step_out.exists());
        // the next a minute after the last began, not after it ended
        assert!(!st.due(t0 + Duration::from_secs(59), LOOK_EVERY));
        assert!(st.due(t0 + LOOK_EVERY, LOOK_EVERY));
        assert_eq!(st.spawn.launches.get(), 1);
    }

    #[test]
    fn a_step_past_its_time_is_killed_and_leaves_no_file() {
        let p = data("late");
        let limit = Duration::from_millis(300);
        let mut st = Stepper::new(stub(5, None), "ps.exe", "9.9.9", 4242, limit);
        let t0 = Mono::now();
        st.start(&p, "look", json!({}), t0).unwrap();
        let f = files(&p, 4242, 1);
        // an Out half written when the kill comes
        std::fs::write(tmp_of(&f.step_out), "{").unwrap();
        // polled until it is killed: a first poll is not asserted to find it
        // still within its 300 ms, which a loaded machine can have passed
        // by then ([one_step_at_a_time_and_the_next_a_minute_after_the_last_began]
        // is the one that polls a step within its time)
        let mut d = None;
        let mut took = Duration::ZERO;
        for _ in 0..600 {
            let t = Mono::now();
            d = st.poll(Flavour::Desktop);
            took = t.elapsed();
            if d.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let d = d.expect("killed");
        // the kill ends the stub (5 s), it does not wait for it
        assert!(took < Duration::from_secs(4), "{took:?}");
        assert_eq!(d.killed.as_deref(), Some("ran past 300 ms"));
        assert!(matches!(d.answer, Answer::NoAnswer(_)), "{d:?}");
        assert!(
            d.line().starts_with("ostep 1 look killed after ")
                && d.line().contains(": helper step ran past 300 ms exit="),
            "{}",
            d.line()
        );
        // std's kill is TerminateProcess with exit code 1, and was seen to take;
        // on a loaded PC the stub can take longer than KILL_WAIT to end, and
        // the code is then -1, as kill says (seen 4 in 20 under load)
        #[cfg(windows)]
        assert!(
            d.line().ends_with(" exit=1 cpuMs=?") || d.line().ends_with(" exit=-1 cpuMs=?"),
            "{}",
            d.line()
        );
        assert!(!f.step_in.exists() && !f.step_out.exists() && !tmp_of(&f.step_out).exists());
        // gone: the next look starts when due
        assert!(st.poll(Flavour::Desktop).is_none());
        assert!(st.due(t0 + LOOK_EVERY, LOOK_EVERY));
    }

    #[test]
    fn three_kills_in_a_row_are_a_stall_and_a_step_that_ends_ends_it() {
        let p = data("stall");
        let limit = Duration::from_millis(150);
        let mut st = Stepper::new(stub(5, None), "ps.exe", "9.9.9", 4242, limit);
        let kill = |st: &mut Stepper<Stub>| {
            st.start(&p, "look", json!({}), Mono::now()).unwrap();
            std::thread::sleep(Duration::from_millis(200));
            st.poll(Flavour::Desktop).expect("killed")
        };
        for n in 1..=2 {
            kill(&mut st);
            assert!(!st.stalled(), "{n} killed");
        }
        kill(&mut st);
        assert!(st.stalled());
        assert_eq!(st.stall(), "3 killed at 150 ms in a row, 0 ms CPU");
        kill(&mut st);
        assert!(st.stalled());
        assert!(st.stall().starts_with("4 killed "), "{}", st.stall());
        // one that ends on its own, its answer none, ends the run: given the
        // step's whole time, as the 150 ms is the kills' and a cmd that has
        // to start on a loaded machine can take longer than it
        st.spawn.secs.set(0);
        st.limit = STEP_MAX;
        st.start(&p, "look", json!({}), Mono::now()).unwrap();
        let d = until_done(&mut st);
        assert_eq!((d.killed, d.answer), (None, Answer::NoAnswer(0)));
        assert!(!st.stalled());
        // and the count starts again from none
        st.limit = limit;
        st.spawn.secs.set(5);
        kill(&mut st);
        kill(&mut st);
        assert!(!st.stalled());
        assert_eq!(STALL_AT, 3);
        let at = Stepper::new(stub(5, None), "ps.exe", "9.9.9", 4242, STEP_MAX);
        assert_eq!(at.stall(), "0 killed at 30 s in a row, 0 ms CPU");
    }

    #[test]
    fn at_stop_a_step_is_given_the_wait_then_killed() {
        let p = data("stop");
        let mut st = Stepper::new(stub(5, None), "ps.exe", "9.9.9", 4242, STEP_MAX);
        assert!(
            st.stop(Flavour::Desktop, Duration::from_millis(100))
                .is_none(),
            "none runs"
        );
        st.start(&p, "look", json!({}), Mono::now()).unwrap();
        let f = files(&p, 4242, 1);
        let within = Duration::from_millis(500);
        let t = Mono::now();
        let d = st.stop(Flavour::Desktop, within).expect("killed");
        let took = t.elapsed();
        assert!(
            took >= within && took < within + KILL_WAIT + within,
            "{took:?}"
        );
        assert_eq!(d.killed.as_deref(), Some("still ran at stop"));
        assert!(!f.step_in.exists() && !f.step_out.exists());
        // one that ends within the wait is taken as any other
        let mut st = Stepper::new(stub(0, Some(answer(&p))), "ps.exe", "9.9.9", 4242, STEP_MAX);
        st.start(&p, "look", json!({}), Mono::now()).unwrap();
        let d = st
            .stop(Flavour::Desktop, Duration::from_secs(10))
            .expect("ended");
        assert_eq!(d.killed, None);
        assert!(matches!(d.answer, Answer::Ok(_)), "{d:?}");
    }
}
