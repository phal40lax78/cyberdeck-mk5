//! CHATQ_NATIVE_SEAMS (SPEC 6.5): a JSON file of test seams. chatqd itself
//! honours `spawn`, `capture`, `panic`, `clock`, `ntfyBase`, `statusUrl`,
//! `connectForbidden`, `idleSeconds`, `alive`, `handoverOff`,
//! `handoverWait`, `runTimeout`, `stDump`, `spawnFail`,
//! `dieAt`, `permitWait`, `permitExe`, `parallel` and `joinBase`; any other
//! name is another reader's.

use crate::http::{self, Fail, loopback, url_host};
use crate::send::Capture;
use chatq_core::blockscan::ps_double;
use chatq_core::fsx::{read_json, save_text};
use chatq_core::handover::Waits;
use chatq_core::json;
use chatq_core::time::{Flavour, Instant, date_of};
use chrono::{TimeDelta, Utc};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

/// `handoverWait`: each name the object has is
/// cast (`[double]` and `[int]`), one that is not there or whose cast throws
/// keeps the real wait.
fn handover_wait(w: &Value) -> Waits {
    let d = Waits::default();
    let cast = |name: &str| json::get(Some(w), name).and_then(|n| ps_double(Some(n)).ok());
    Waits {
        ack: cast("ackSeconds").unwrap_or(d.ack),
        poll_ms: cast("pollMs").map_or(d.poll_ms, |ms| ms.round_ties_even().max(0.0) as u64),
        ..d
    }
}

/// A GET under a deadline: [http::get_within], or the seam's refusal.
pub type Get = fn(&str, Duration) -> Result<String, Fail>;

#[derive(Clone, Default)]
pub struct Seams {
    /// where launches are recorded instead of started, when `spawn` is on
    pub capture: Option<PathBuf>,
    /// `capture` for the alerts chatqd sends itself:
    /// the toast, the push, Join and the down topic are recorded in
    /// `<capture>/<kind>-<n>.json` instead of made. Unlike `capture`, it does
    /// not wait for `spawn`: `[string]` of the value names the folder.
    pub alert_capture: Option<Capture>,
    /// the folder `alert_capture` writes to, for chatqd.log
    alert_dir: Option<PathBuf>,
    /// the first pass panics, so the panic strike and handoff are tested
    pub panic: bool,
    /// `clock`: the time quiet hours are judged at, frozen, as
    /// the clock seam gives it
    pub clock: Option<Instant>,
    /// `ntfyBase`: the reply server when config names none, taken only for
    /// a loopback host, so no test can point a poll at the network
    pub ntfy_base: Option<String>,
    /// an `ntfyBase` given and refused, for its chatqd.log line
    ntfy_refused: bool,
    /// `joinBase`: where `chatqd phone devices` asks in place of Join, taken
    /// only for a loopback host
    pub join_base: Option<String>,
    /// `statusUrl`: where the status page is read from instead of
    /// `chatq_core::lane::STATUS_URL`, as `[string]` of the value: an
    /// `http(s)://` URL, or a file the lane reads
    pub status_url: Option<String>,
    /// `connectForbidden`: every poll's and every status fetch's connect
    /// refused as a firewall refuses it
    /// ([http::get_forbidden](crate::http::get_forbidden)), so nothing
    /// reaches any server
    pub connect_forbidden: bool,
    /// `idleSeconds`: the user's idle time in place of `GetLastInputInfo`
    /// (`[double]` of the value)
    pub idle_seconds: Option<f64>,
    /// `alive`: every registry entry and every `Get-Process` asked of the
    /// run's live reads answers this (`[bool]` of the value)
    pub alive: Option<bool>,
    /// `handoverOff`: no run hands over to a window (`[bool]` of the value)
    pub handover_off: bool,
    /// `handoverWait` `{ackSeconds, pollMs}`: the handover's waits; a name the object lacks keeps [Waits::default]'s, and the wait for a
    /// closing tab's processes to leave stays [chatq_core::handover::LEAVE_WAIT]
    pub handover_wait: Option<Waits>,
    /// `runTimeout` (M5): a deadline in seconds for a run, which has none
    /// ([chatq_core::run::RUN_TIMEOUT]) (`[int]` of the value)
    pub run_timeout: Option<Duration>,
    /// `stDump` (M5): each run's stream state is written to
    /// `data/native/st-<id>.json` before its post-run, for a test to compare
    /// with the run's `.jsonl`
    pub st_dump: bool,
    /// `spawnFail` (M5): the run's spawn returns an error without trying
    pub spawn_fail: bool,
    /// `dieAt` (M5): `repeat`, before a repeating job's next copy is made
    /// ([Host::repeat](crate::watch)); else a post-run call's
    /// [chatq_core::journal] op name, or the
    /// name and `+`: chatqd exits at that call, before it, or with the `+`
    /// after its effect and before its mark
    pub die_at: Option<String>,
    /// `permitWait` (M5): the permit bridge's deadline in seconds in place of
    /// `permit.waitMinutes` (`[int]` of the value, 0 is none)
    pub permit_wait: Option<u32>,
    /// `permitExe` (M5): the exe the permit bridge's launch names in place of
    /// Windows PowerShell (`[string]` of the value, empty is none)
    pub permit_exe: Option<String>,
    /// `parallel`: N, the runs the loop
    /// holds at once, in place of config.json's `parallel` (which is no limit
    /// where absent): the tests' way to run at 1 whatever the file says (the M5
    /// twins) or to name an N with no config. `[int]` of the value, clamped
    /// to 1..=999 where it is read.
    pub parallel: Option<u32>,
    /// `codexSidebarProcs`: an extension's Codex app-server is taken to run
    /// (true) or not (false) in place of the process table, so a twin run never
    /// sees this PC's own VS Code Codex; the rollout's own hold is still
    /// looked at.
    pub codex_sidebar_procs: Option<bool>,
    /// `codexTakeSec`, `codexPollSec`, `codexGoneSec` and `codexRpcSec`:
    /// `chatqd sidebar-run`'s waits
    /// ([chatq_core::sidebarrun::Waits]), in seconds, fractions taken
    #[cfg_attr(not(windows), allow(dead_code))]
    pub codex_take: Option<Duration>,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub codex_poll: Option<Duration>,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub codex_gone: Option<Duration>,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub codex_rpc: Option<Duration>,
    /// `agyHubPollSec` and `agyHubStartSec`: `chatqd hub-run`'s waits, as the
    /// tests set `ChatAgyHubPollSec` and `ChatAgyHubStartSec` down
    #[cfg_attr(not(windows), allow(dead_code))]
    pub agy_hub_poll: Option<Duration>,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub agy_hub_start: Option<Duration>,
}

/// `[double]` of the seam `name` as a wait; a value that does not cast, or
/// is under nothing, leaves the real one.
fn seconds(v: Option<&Value>, name: &str) -> Option<Duration> {
    json::get(v, name)
        .and_then(|n| ps_double(Some(n)).ok())
        .and_then(|s| Duration::try_from_secs_f64(s).ok())
}

/// What `spawnFail` makes of a spawn: the run's catch path takes this text
/// in place of the system's message.
pub const SPAWN_FAIL: &str = "seam spawnFail: the process was not started";

impl Seams {
    pub fn load() -> Seams {
        let Some(path) = std::env::var_os("CHATQ_NATIVE_SEAMS").filter(|p| !p.is_empty()) else {
            return Seams::default();
        };
        // a test's own file, read before any flavour is known
        let Some(v) = read_json(&PathBuf::from(path), Flavour::Core) else {
            return Seams::default();
        };
        Seams::of(&v, Utc::now())
    }

    /// The seams of file `v`, read at `now`.
    fn of(v: &Value, now: Instant) -> Seams {
        let v = Some(v);
        let capture = json::get(v, "capture")
            .and_then(Value::as_str)
            .filter(|_| json::truthy(json::get(v, "spawn")))
            .map(PathBuf::from);
        let alert_dir = json::get(v, "capture")
            .map(|c| json::to_ps_string(Some(c)))
            .filter(|c| !c.is_empty())
            .map(PathBuf::from);
        let alert_capture = alert_dir.clone().map(Capture::new);
        let panic = json::truthy(json::get(v, "panic"));
        // a number is seconds from now, else a
        // stamp read as a date
        let clock = match json::get(v, "clock") {
            Some(Value::Number(n)) => n
                .as_f64()
                .and_then(|s| TimeDelta::try_milliseconds((s * 1000.0) as i64))
                .map(|d| now + d),
            c => date_of(c.filter(|c| !c.is_null()), Flavour::Core),
        };
        // `[string]` of the value
        let base = json::get(v, "ntfyBase").map(|b| json::to_ps_string(Some(b)));
        let ntfy_refused = base.as_deref().is_some_and(|b| !loopback(url_host(b)));
        let ntfy_base = base.filter(|_| !ntfy_refused);
        let join_base = json::get(v, "joinBase")
            .map(|b| json::to_ps_string(Some(b)))
            .filter(|b| loopback(url_host(b)));
        Seams {
            capture,
            alert_capture,
            alert_dir,
            panic,
            clock,
            ntfy_base,
            ntfy_refused,
            join_base,
            // `[string]` of the value
            status_url: json::get(v, "statusUrl").map(|u| json::to_ps_string(Some(u))),
            connect_forbidden: json::truthy(json::get(v, "connectForbidden")),
            // present with null is present
            idle_seconds: json::get(v, "idleSeconds").and_then(|n| ps_double(Some(n)).ok()),
            alive: json::get(v, "alive").map(|a| json::truthy(Some(a))),
            handover_off: json::truthy(json::get(v, "handoverOff")),
            handover_wait: json::get(v, "handoverWait").map(handover_wait),
            // `[int]` of the value: a cast that
            // throws leaves the real deadline
            run_timeout: json::get(v, "runTimeout")
                .and_then(|n| ps_double(Some(n)).ok())
                .map(|s| Duration::from_secs(s.round_ties_even().max(0.0) as u64)),
            st_dump: json::truthy(json::get(v, "stDump")),
            spawn_fail: json::truthy(json::get(v, "spawnFail")),
            die_at: json::get(v, "dieAt")
                .map(|d| json::to_ps_string(Some(d)))
                .filter(|d| !d.is_empty()),
            // The permit wait in seconds, 0 where unset
            permit_wait: json::get(v, "permitWait")
                .and_then(|n| ps_double(Some(n)).ok())
                .map(|s| s.round_ties_even().clamp(0.0, f64::from(u32::MAX)) as u32)
                .filter(|s| *s > 0),
            permit_exe: json::get(v, "permitExe")
                .map(|e| json::to_ps_string(Some(e)))
                .filter(|e| !e.is_empty()),
            // a whole number or its text, a fraction half to even; a cast
            // that throws leaves N alone
            parallel: json::get(v, "parallel")
                .and_then(|n| ps_double(Some(n)).ok())
                .map(|n| n.round_ties_even().clamp(0.0, f64::from(u32::MAX)) as u32),
            codex_sidebar_procs: json::get(v, "codexSidebarProcs").map(|a| json::truthy(Some(a))),
            codex_take: seconds(v, "codexTakeSec"),
            codex_poll: seconds(v, "codexPollSec"),
            codex_gone: seconds(v, "codexGoneSec"),
            codex_rpc: seconds(v, "codexRpcSec"),
            agy_hub_poll: seconds(v, "agyHubPollSec"),
            agy_hub_start: seconds(v, "agyHubStartSec"),
        }
    }

    /// The status page's fetch: [http::get_within], or under
    /// `connectForbidden` the refused connect, which the lane reads as
    /// no answer. A `statusUrl` that names a file never reaches it.
    pub fn status_get(&self) -> Get {
        if self.connect_forbidden {
            |url, _| http::get_forbidden(url)
        } else {
            http::get_within
        }
    }

    /// One line per honoured seam, for chatqd.log.
    pub fn honoured(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(c) = &self.capture {
            out.push(format!("seam spawn: launches recorded in {}", c.display()));
        }
        if let Some(d) = &self.alert_dir {
            out.push(format!(
                "seam capture: toasts and pushes recorded in {}",
                d.display()
            ));
        }
        if self.panic {
            out.push("seam panic: the first pass panics".into());
        }
        if let Some(c) = self.clock {
            let at = chatq_core::time::stamp_utc(c);
            out.push(format!("seam clock: quiet hours judged at {at}"));
        }
        if let Some(b) = &self.ntfy_base {
            out.push(format!("seam ntfyBase: the default reply server is {b}"));
        }
        if let Some(b) = &self.join_base {
            out.push(format!("seam joinBase: Join's devices are asked of {b}"));
        }
        if self.ntfy_refused {
            out.push("seam ntfyBase refused: not a loopback host".into());
        }
        if let Some(u) = &self.status_url {
            out.push(format!("seam statusUrl: the status page is read from {u}"));
        }
        if self.connect_forbidden {
            out.push(
                "seam connectForbidden: every poll's and status fetch's connect is refused".into(),
            );
        }
        if let Some(s) = self.idle_seconds {
            out.push(format!("seam idleSeconds: the user has been idle {s} s"));
        }
        if let Some(a) = self.alive {
            out.push(format!(
                "seam alive: every session is {}",
                if a { "alive" } else { "gone" }
            ));
        }
        if self.handover_off {
            out.push("seam handoverOff: no run hands over to a window".into());
        }
        if let Some(w) = self.handover_wait {
            out.push(format!(
                "seam handoverWait: the windows are given {} s to answer, asked every {} ms",
                w.ack, w.poll_ms
            ));
        }
        if let Some(t) = self.run_timeout {
            out.push(format!(
                "seam runTimeout: a run's deadline is {} s",
                t.as_secs()
            ));
        }
        if self.st_dump {
            out.push("seam stDump: each run's stream state is written to data/native".into());
        }
        if self.spawn_fail {
            out.push("seam spawnFail: no run's process is started".into());
        }
        if let Some(d) = &self.die_at {
            out.push(format!("seam dieAt: chatqd exits at the post-run call {d}"));
        }
        if let Some(s) = self.permit_wait {
            out.push(format!("seam permitWait: the permit bridge waits {s} s"));
        }
        if let Some(e) = &self.permit_exe {
            out.push(format!(
                "seam permitExe: the permit bridge is started as {e}"
            ));
        }
        if let Some(n) = self.parallel {
            out.push(format!("seam parallel: {n} runs at once"));
        }
        if let Some(a) = self.codex_sidebar_procs {
            out.push(format!(
                "seam codexSidebarProcs: an extension's Codex app-server is taken {}",
                if a { "to run" } else { "not to run" }
            ));
        }
        out
    }

    /// Records a launch as `<capture>/spawn-<n>.json` when the seam is on,
    /// and says whether it did, so the caller starts nothing.
    pub fn capture(&self, record: &Value) -> bool {
        let Some(dir) = &self.capture else {
            return false;
        };
        let n = (1..)
            .find(|n| !dir.join(format!("spawn-{n}.json")).exists())
            .unwrap_or(1);
        let text = serde_json::to_string_pretty(record).unwrap_or_default();
        let _ = save_text(&dir.join(format!("spawn-{n}.json")), &text);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ntfy_base_is_taken_only_for_a_loopback_host() {
        let now = Utc::now();
        for ok in [
            "http://127.0.0.1:8080",
            "http://localhost:1",
            "http://[::1]:2",
        ] {
            let s = Seams::of(&json!({"ntfyBase": ok}), now);
            assert_eq!(s.ntfy_base.as_deref(), Some(ok));
            assert!(s.honoured()[0].starts_with("seam ntfyBase: "));
        }
        for off in [
            "https://ntfy.sh",
            "http://127.0.0.1.example:80",
            "http://10.0.0.1",
        ] {
            let s = Seams::of(&json!({"ntfyBase": off}), now);
            assert_eq!(s.ntfy_base, None, "{off}");
            assert_eq!(s.honoured(), ["seam ntfyBase refused: not a loopback host"]);
        }
        assert_eq!(Seams::of(&json!({}), now).ntfy_base, None);
    }

    #[test]
    fn connect_forbidden_is_a_switch() {
        let now = Utc::now();
        let s = Seams::of(&json!({"connectForbidden": true}), now);
        assert!(s.connect_forbidden);
        assert_eq!(
            s.honoured(),
            ["seam connectForbidden: every poll's and status fetch's connect is refused"]
        );
        assert!(!Seams::of(&json!({}), now).connect_forbidden);
    }

    #[test]
    fn status_url_is_a_string_a_url_or_a_file() {
        let now = Utc::now();
        for u in ["http://127.0.0.1:9/c.json", r"C:\t\status.json", ""] {
            let s = Seams::of(&json!({"statusUrl": u}), now);
            assert_eq!(s.status_url.as_deref(), Some(u));
            assert_eq!(
                s.honoured(),
                [format!("seam statusUrl: the status page is read from {u}")]
            );
        }
        // [string] of a number
        let s = Seams::of(&json!({"statusUrl": 5}), now);
        assert_eq!(s.status_url.as_deref(), Some("5"));
        assert_eq!(Seams::of(&json!({}), now).status_url, None);
        assert!(Seams::of(&json!({}), now).honoured().is_empty());
    }

    #[test]
    fn connect_forbidden_refuses_the_status_fetch_too() {
        let now = Utc::now();
        let s = Seams::of(&json!({"connectForbidden": true}), now);
        let get = s.status_get();
        // nothing is sent: the refusal is made before any connect
        for url in ["http://127.0.0.1:9/c.json", "https://status.claude.com/x"] {
            assert_eq!(
                get(url, Duration::from_secs(15)),
                Err(Fail::Forbidden),
                "{url}"
            );
        }
        // statusUrl and connectForbidden together are both honoured
        let both = json!({"connectForbidden": true, "statusUrl": "http://127.0.0.1:9/"});
        assert_eq!(Seams::of(&both, now).honoured().len(), 2);
    }

    #[test]
    fn idle_seconds_and_alive_are_cast_as_the_step_casts_them() {
        let now = Utc::now();
        let s = Seams::of(&json!({"idleSeconds": 99999, "alive": true}), now);
        assert_eq!(s.idle_seconds, Some(99999.0));
        assert_eq!(s.alive, Some(true));
        assert_eq!(
            s.honoured(),
            [
                "seam idleSeconds: the user has been idle 99999 s",
                "seam alive: every session is alive"
            ]
        );
        // [double] of text and of null, [bool] of 0 and of text
        let s = Seams::of(&json!({"idleSeconds": "12.5", "alive": 0}), now);
        assert_eq!((s.idle_seconds, s.alive), (Some(12.5), Some(false)));
        let s = Seams::of(&json!({"idleSeconds": null, "alive": "no"}), now);
        assert_eq!((s.idle_seconds, s.alive), (Some(0.0), Some(true)));
        // a cast that throws leaves the seam off
        assert_eq!(
            Seams::of(&json!({"idleSeconds": "soon"}), now).idle_seconds,
            None
        );
        let none = Seams::of(&json!({}), now);
        assert_eq!((none.idle_seconds, none.alive), (None, None));
    }

    #[test]
    fn handover_off_is_a_switch_and_the_waits_keep_what_they_are_not_given() {
        let now = Utc::now();
        let none = Seams::of(&json!({}), now);
        assert!(!none.handover_off);
        assert_eq!(none.handover_wait, None);
        assert!(none.honoured().is_empty());
        let s = Seams::of(&json!({"handoverOff": true}), now);
        assert!(s.handover_off);
        assert_eq!(
            s.honoured(),
            ["seam handoverOff: no run hands over to a window"]
        );
        // [bool] of 0 and of null
        for off in [json!(0), json!(null), json!(false), json!("")] {
            assert!(!Seams::of(&json!({"handoverOff": off}), now).handover_off);
        }
        let d = Waits::default();
        let s = Seams::of(
            &json!({"handoverWait": {"ackSeconds": 1, "pollMs": 100}}),
            now,
        );
        assert_eq!(
            s.handover_wait,
            Some(Waits {
                ack: 1.0,
                poll_ms: 100,
                ..d
            })
        );
        assert_eq!(
            s.honoured(),
            ["seam handoverWait: the windows are given 1 s to answer, asked every 100 ms"]
        );
        // one name alone; a text; a fraction half to even; a cast that throws
        let s = Seams::of(&json!({"handoverWait": {"ackSeconds": "0.5"}}), now);
        assert_eq!(s.handover_wait, Some(Waits { ack: 0.5, ..d }));
        let s = Seams::of(&json!({"handoverWait": {"pollMs": 2.5}}), now);
        assert_eq!(s.handover_wait, Some(Waits { poll_ms: 2, ..d }));
        let s = Seams::of(
            &json!({"handoverWait": {"ackSeconds": "soon", "pollMs": 40}}),
            now,
        );
        assert_eq!(s.handover_wait, Some(Waits { poll_ms: 40, ..d }));
        // present and empty is present: the real waits
        assert_eq!(
            Seams::of(&json!({"handoverWait": {}}), now).handover_wait,
            Some(d)
        );
        assert_eq!(
            Seams::of(&json!({"handoverWait": null}), now).handover_wait,
            Some(d)
        );
    }

    #[test]
    fn the_run_seams_are_cast_as_the_step_casts_them() {
        let now = Utc::now();
        let none = Seams::of(&json!({}), now);
        assert_eq!(none.run_timeout, None);
        assert!(!none.st_dump && !none.spawn_fail && none.die_at.is_none());
        assert!(none.honoured().is_empty());
        // [int]: text and a fraction (half to even); a cast that throws is off
        for (v, secs) in [
            (json!(3), 3),
            (json!("4"), 4),
            (json!(2.5), 2),
            (json!(0), 0),
        ] {
            let s = Seams::of(&json!({"runTimeout": v}), now);
            assert_eq!(s.run_timeout, Some(Duration::from_secs(secs)));
        }
        assert_eq!(
            Seams::of(&json!({"runTimeout": "soon"}), now).run_timeout,
            None
        );
        for off in [json!(0), json!(null), json!(false), json!("")] {
            let s = Seams::of(&json!({"stDump": off.clone(), "spawnFail": off}), now);
            assert!(!s.st_dump && !s.spawn_fail);
        }
        let s = Seams::of(
            &json!({"runTimeout": 3, "stDump": true, "spawnFail": true, "dieAt": "complete_job+"}),
            now,
        );
        assert_eq!(s.die_at.as_deref(), Some("complete_job+"));
        assert_eq!(
            s.honoured(),
            [
                "seam runTimeout: a run's deadline is 3 s",
                "seam stDump: each run's stream state is written to data/native",
                "seam spawnFail: no run's process is started",
                "seam dieAt: chatqd exits at the post-run call complete_job+"
            ]
        );
        // an empty name is no seam
        assert_eq!(Seams::of(&json!({"dieAt": ""}), now).die_at, None);
    }

    #[test]
    fn the_permit_seams_are_cast_as_the_launch_casts_them() {
        let now = Utc::now();
        let none = Seams::of(&json!({}), now);
        assert!(none.permit_wait.is_none() && none.permit_exe.is_none());
        // `if ($seam) { [int]$seam } else { 0 }`: a number or its text, a
        // fraction half to even, none and 0 are no deadline of their own
        for (v, secs) in [
            (json!(15), Some(15)),
            (json!("20"), Some(20)),
            (json!(2.5), Some(2)),
        ] {
            assert_eq!(Seams::of(&json!({"permitWait": v}), now).permit_wait, secs);
        }
        for off in [json!(0), json!(null), json!("soon"), json!(-3)] {
            assert_eq!(
                Seams::of(&json!({"permitWait": off}), now).permit_wait,
                None
            );
        }
        // `[string]`, and an empty one is no seam
        assert_eq!(Seams::of(&json!({"permitExe": ""}), now).permit_exe, None);
        let s = Seams::of(
            &json!({"permitWait": 15, "permitExe": "C:\\no\\bridge.exe"}),
            now,
        );
        assert_eq!(s.permit_exe.as_deref(), Some("C:\\no\\bridge.exe"));
        assert_eq!(
            s.honoured(),
            [
                "seam permitWait: the permit bridge waits 15 s",
                "seam permitExe: the permit bridge is started as C:\\no\\bridge.exe"
            ]
        );
    }

    #[test]
    fn parallel_is_cast_as_a_whole_number() {
        let now = Utc::now();
        assert_eq!(Seams::of(&json!({}), now).parallel, None);
        for (v, n) in [
            (json!(3), 3),
            (json!("4"), 4),
            (json!(2.5), 2),
            (json!(0), 0),
        ] {
            assert_eq!(Seams::of(&json!({"parallel": v}), now).parallel, Some(n));
        }
        assert_eq!(Seams::of(&json!({"parallel": "x"}), now).parallel, None);
        assert_eq!(
            Seams::of(&json!({"parallel": 3}), now).honoured(),
            ["seam parallel: 3 runs at once"]
        );
    }

    #[test]
    fn codex_sidebar_procs_is_true_false_or_absent() {
        let now = Utc::now();
        assert_eq!(Seams::of(&json!({}), now).codex_sidebar_procs, None);
        let s = Seams::of(&json!({"codexSidebarProcs": true, "codexTakeSec": 3}), now);
        assert_eq!(s.codex_sidebar_procs, Some(true));
        assert_eq!(
            s.honoured(),
            ["seam codexSidebarProcs: an extension's Codex app-server is taken to run"]
        );
        let s = Seams::of(&json!({"codexSidebarProcs": false}), now);
        assert_eq!(s.codex_sidebar_procs, Some(false));
        assert_eq!(
            s.honoured(),
            ["seam codexSidebarProcs: an extension's Codex app-server is taken not to run"]
        );
    }

    #[test]
    fn the_alert_capture_waits_for_no_spawn() {
        let now = Utc::now();
        // `alert_capture` takes `capture` as it is; only the launch record
        // also needs `spawn`
        let s = Seams::of(&json!({"capture": "C:\\t\\cap"}), now);
        assert!(s.alert_capture.is_some() && s.capture.is_none());
        assert_eq!(
            s.honoured(),
            ["seam capture: toasts and pushes recorded in C:\\t\\cap"]
        );
        let s = Seams::of(&json!({"capture": "C:\\t\\cap", "spawn": true}), now);
        assert!(s.alert_capture.is_some() && s.capture.is_some());
        // `[string]` of the value, and an empty one is no folder
        assert!(
            Seams::of(&json!({"capture": ""}), now)
                .alert_capture
                .is_none()
        );
        assert!(Seams::of(&json!({}), now).alert_capture.is_none());
    }

    #[test]
    fn the_clock_is_seconds_from_now_or_a_stamp() {
        let now = Utc::now();
        let s = Seams::of(&json!({"clock": 90}), now);
        assert_eq!(s.clock, Some(now + TimeDelta::seconds(90)));
        let s = Seams::of(&json!({"clock": "2026-10-15T03:00:00.0000000Z"}), now);
        assert_eq!(
            s.clock.map(chatq_core::time::stamp_utc).as_deref(),
            Some("2026-10-15T03:00:00.0000000Z")
        );
        assert_eq!(Seams::of(&json!({"clock": null}), now).clock, None);
    }
}
