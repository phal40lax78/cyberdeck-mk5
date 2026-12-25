//! Auto-continue's states for the rows ([src/auto-continue.ps1](src/auto-continue.ps1)):
//! [Get-ChatqAutoConfig] ([AutoConfigWatch]), [Get-ChatqAutoState]
//! ([state]), [Get-ChatqAutoRowStates] ([row_states]) and the overlay pass's
//! cadence, [Update-ChatOverlayAuto] ([AutoCtx::pass]). The config and the
//! state itself are chatq-core's `autoscan` (re-exported below), the same code
//! chatqd's scan queues by; the rows' states and the pass are the panel's.
//! A thrown cast is an Err, and the pass's `auto-continue: ` error.
//!
//! Deferred: DEFERRED.md "Auto-continue and a registry entry that names no entrypoint"

use crate::types::{AutoState, CiMap, CiSet, CutOff, Entry, JobView};
use crate::words;
use chatq_core::fsx::read_json;
use chatq_core::jobs::get_jobs;
use chatq_core::json::{get, ieq, truthy};
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::NaiveDateTime;
use serde_json::Value;
use std::fs;
use std::path::Path;

// What the states are made of - the config the files give, the checks of
// Get-ChatqAutoState and the words they carry - is chatq-core's `autoscan`,
// which chatqd's auto scan runs too: one copy. Here stay the panel's own
// readers of it.
pub use chatq_core::autoscan::conf::{
    AutoConfig, ChatPref, Streak, held_elsewhere, read_auto, wanted,
};
pub use chatq_core::autoscan::cutoff::cut_id;
pub use chatq_core::autoscan::state::{format_time, seq_of, seqs_of, sid_of, state, state_with};

/// [Get-ChatqAutoStamp](src/auto-continue.ps1): `<write time ticks>|<length>`,
/// `0` for no file (a folder too), `-1` where it cannot be told.
pub fn stamp(p: &Path) -> String {
    match fs::metadata(p) {
        Ok(m) if m.is_file() => match m.modified() {
            Ok(t) => format!("{}|{}", crate::queue::ticks_of(t), m.len()),
            Err(_) => "-1".into(),
        },
        Ok(_) => "0".into(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "0".into(),
        Err(_) => "-1".into(),
    }
}

/// `$script:ChatqAutoCache`: [Get-ChatqAutoConfig](src/auto-continue.ps1),
/// read again only when either file's stamp moved. A read that throws is no
/// cache; one that finds nothing (an unreadable file) is, as the defaults.
#[derive(Clone, Debug, Default)]
pub struct AutoConfigWatch {
    sig: Option<String>,
    value: Option<AutoConfig>,
}

impl AutoConfigWatch {
    pub fn get(
        &mut self,
        cfg_path: &Path,
        auto_path: &Path,
        fl: Flavour,
        zone: Zone,
    ) -> Result<&AutoConfig, String> {
        let sig = format!(
            "{}|{}|{}",
            stamp(cfg_path),
            stamp(auto_path),
            auto_path.display()
        );
        if self.sig.as_deref() != Some(sig.as_str()) || self.value.is_none() {
            self.value = Some(read_auto(cfg_path, auto_path, fl, zone)?);
            self.sig = Some(sig);
        }
        self.value
            .as_ref()
            .ok_or_else(|| "no auto-continue config".to_string())
    }
}

/// The cycle's `$held`: the chats open where their own claude continues
/// them. An empty entrypoint may be VS Code, and is not held.
pub fn held_for_ask(alive: &[Entry]) -> CiSet {
    let mut out = CiSet::new();
    for e in alive {
        if e.session_id.is_empty() {
            continue;
        }
        let kind = !e.kind.is_empty() && !ieq(&e.kind, "interactive");
        let ep = !e.entrypoint.is_empty() && !ieq(&e.entrypoint, "claude-vscode");
        if kind || ep {
            out.insert(e.session_id.clone(), ());
        }
    }
    out
}

/// The queue read once, when a marker names jobs by number.
pub struct Every<'a> {
    dir: &'a Path,
    fl: Flavour,
    zone: Zone,
    jobs: Option<Vec<Value>>,
}

impl<'a> Every<'a> {
    pub fn new(dir: &'a Path, fl: Flavour, zone: Zone) -> Self {
        Every {
            dir,
            fl,
            zone,
            jobs: None,
        }
    }

    /// `Get-ChatqJobs`: every job, not only the open ones the pass keeps.
    pub fn get(&mut self) -> &[Value] {
        self.jobs
            .get_or_insert_with(|| get_jobs(self.dir, self.fl, self.zone))
    }
}

/// The jobs a marker names that the pass does not keep (`open`, by id) -
/// ended ones, which say failed or declined
/// ([Update-ChatOverlayAutoMarkers](src/auto-continue.ps1)): with a jobId,
/// its file in the queue; with a seq list, the chat's jobs of those numbers.
pub fn marker_jobs(
    m: &Value,
    sid: &str,
    open: &CiSet,
    queue_dir: &Path,
    fl: Flavour,
    every: &mut Every,
) -> Vec<Value> {
    let id = words::text(get(Some(m), "jobId"));
    if !id.is_empty() {
        if open.contains_key(&id) || id.contains(['/', '\\']) {
            return Vec::new();
        }
        let p = queue_dir.join(format!("{id}.json"));
        return read_json(&p, fl)
            .filter(|x| truthy(Some(x)))
            .into_iter()
            .collect();
    }
    let seqs = seqs_of(m, fl);
    if seqs.is_empty() {
        return Vec::new();
    }
    every
        .get()
        .iter()
        .filter(|j| {
            ieq(&sid_of(j), sid)
                && seq_of(j, fl).is_some_and(|s| seqs.contains(&s))
                && !open.contains_key(&words::text(get(Some(j), "id")))
        })
        .cloned()
        .collect()
}

/// [Get-ChatqAutoRowStates](src/auto-continue.ps1): each cut-off's state
/// for its row, by session id.
#[allow(clippy::too_many_arguments)]
pub fn row_states(
    cut: &[CutOff],
    jobs: &[Value],
    live: &[Entry],
    cfg: &AutoConfig,
    markers: Option<&CiMap<Value>>,
    now: NaiveDateTime,
    eta: &CiMap<String>,
    zone: Zone,
    fl: Flavour,
) -> CiMap<AutoState> {
    row_states_with(
        cut,
        jobs,
        live,
        cfg,
        markers,
        now,
        eta,
        zone,
        fl,
        &mut CiSet::new(),
    )
}

#[allow(clippy::too_many_arguments)]
fn row_states_with(
    cut: &[CutOff],
    jobs: &[Value],
    live: &[Entry],
    cfg: &AutoConfig,
    markers: Option<&CiMap<Value>>,
    now: NaiveDateTime,
    eta: &CiMap<String>,
    zone: Zone,
    fl: Flavour,
    raw: &mut CiSet,
) -> CiMap<AutoState> {
    let idle = !wanted(cfg);
    let idle_cfg = cfg.idle();
    let (cfg, markers) = if idle {
        (&idle_cfg, None)
    } else {
        (cfg, markers)
    };
    let mut states = CiMap::new();
    for c in cut {
        if c.id.is_empty() {
            continue;
        }
        let mut transient = false;
        let st = state_with(
            c,
            jobs,
            live,
            cfg,
            markers,
            now,
            eta,
            zone,
            fl,
            &mut transient,
        );
        let mut keep = if idle {
            st.state == "off"
        } else {
            st.state != "overloaded" && st.state != "restart"
        };
        // an off held by a terminal has no chip: the row reads as before
        if keep && st.state == "off" && held_elsewhere(&c.id, live) {
            keep = false;
        }
        if keep {
            if transient {
                raw.insert(c.id.clone(), ());
            }
            states.insert(c.id.clone(), st);
        }
    }
    states
}

// ---------------------------------------------------------------- the pass

/// What one pass gives [AutoCtx::pass].
pub struct PassIn<'a> {
    /// config.json, data/auto-continue.json, data/auto and the queue
    pub cfg_path: &'a Path,
    pub auto_path: &'a Path,
    pub auto_dir: &'a Path,
    pub queue_dir: &'a Path,
    /// `$Ctx.CutOff`
    pub cut: &'a [CutOff],
    /// `$Ctx.Jobs`
    pub open: &'a [JobView],
    /// `$alive`: every alive entry, a terminal's and a background one too
    pub live: &'a [Entry],
    pub eta: &'a CiMap<String>,
    /// `$now`
    pub now: NaiveDateTime,
    /// the clock, for the markers' 8 days
    pub clock: Instant,
    /// the cut-off look ran in this pass (`$Ctx.CutAt -eq $Now`)
    pub look: bool,
    pub zone: Zone,
    pub fl: Flavour,
}

/// `AutoMarkers`, `AutoEnded` and `AutoStates` of the context, and
/// Get-ChatqAutoConfig's cache.
#[derive(Clone, Debug, Default)]
pub struct AutoCtx {
    pub watch: AutoConfigWatch,
    /// `AutoMarkers`: None where none is read
    pub markers: Option<CiMap<Value>>,
    /// `AutoEnded`
    pub ended: Vec<Value>,
    /// `AutoStates`
    pub states: CiMap<AutoState>,
    /// the chats whose declined state is a marker not yet finished
    /// ([state_with]): the PowerShell scan writes the marker before its job
    pub declined_raw: CiSet,
}

impl AutoCtx {
    /// [Test-ChatqAutoWanted](src/auto-continue.ps1) on the cached config;
    /// a read that throws wants nothing.
    pub fn wanted(&mut self, cfg_path: &Path, auto_path: &Path, fl: Flavour, zone: Zone) -> bool {
        self.watch
            .get(cfg_path, auto_path, fl, zone)
            .is_ok_and(wanted)
    }

    /// [Update-ChatOverlayAuto](src/auto-continue.ps1) without the scan:
    /// not wanted, no marker read and the idle states; wanted, the markers
    /// read again on a look (or none yet), and the states over the open
    /// jobs and the ended ones. An Err (a config cast that throws) leaves
    /// the states as they were.
    pub fn pass(&mut self, i: &PassIn) -> Result<(), String> {
        let cfg = self
            .watch
            .get(i.cfg_path, i.auto_path, i.fl, i.zone)?
            .clone();
        let mut jobs: Vec<Value> = i.open.iter().map(|j| j.job.clone()).collect();
        if !wanted(&cfg) {
            // AutoEnded is left as it was, as PowerShell leaves it: nothing
            // reads it until the markers are read again
            self.markers = None;
        } else {
            if i.look || self.markers.is_none() {
                self.read_markers(i);
            }
            jobs.extend(self.ended.iter().filter(|j| truthy(Some(j))).cloned());
        }
        let mut raw = CiSet::new();
        self.states = row_states_with(
            i.cut,
            &jobs,
            i.live,
            &cfg,
            self.markers.as_ref(),
            i.now,
            i.eta,
            i.zone,
            i.fl,
            &mut raw,
        );
        self.declined_raw = raw;
        Ok(())
    }

    /// [Update-ChatOverlayAutoMarkers](src/auto-continue.ps1): the markers
    /// of the chats cut off now, and the jobs they name that the pass does
    /// not keep.
    pub fn read_markers(&mut self, i: &PassIn) {
        let all = crate::marks::bodies(i.auto_dir, i.clock, i.fl);
        let mut want = CiSet::new();
        for c in i.cut {
            if !c.id.is_empty() {
                want.insert(c.id.clone(), ());
            }
        }
        let mut open = CiSet::new();
        for j in i.open {
            open.insert(words::text(get(Some(&j.job), "id")), ());
        }
        let mut mine = CiMap::new();
        let mut ended = Vec::new();
        let mut every = Every::new(i.queue_dir, i.fl, i.zone);
        for (k, m) in all.iter() {
            let sid = k.split('_').next().unwrap_or("");
            if !want.contains_key(sid) {
                continue;
            }
            ended.extend(marker_jobs(m, sid, &open, i.queue_dir, i.fl, &mut every));
            mine.insert(k, m.clone());
        }
        self.markers = Some(mine);
        self.ended = ended;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, NaiveDate};
    use serde_json::json;

    const FL: Flavour = Flavour::Core;

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(0).expect("utc"))
    }

    fn at(h: u32, m: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 9, 27)
            .and_then(|d| d.and_hms_opt(h, m, s))
            .expect("a time")
    }

    fn ms(t: NaiveDateTime) -> i64 {
        t.and_utc().timestamp_millis()
    }

    fn now() -> NaiveDateTime {
        at(12, 41, 0)
    }

    fn sandbox(name: &str) -> std::path::PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-autostate")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("a sandbox");
        d
    }

    /// a limit cut-off of `sid1`, 11 minutes old, its reset at 13:00
    fn cut() -> CutOff {
        CutOff {
            id: "sid1".into(),
            why: "limit".into(),
            at: Some(ms(at(12, 30, 0))),
            resets_at: Some(ms(at(13, 0, 0))),
            limit_uuid: "u1".into(),
            ..CutOff::default()
        }
    }

    fn on() -> AutoConfig {
        AutoConfig {
            mode: "on",
            on: true,
            since: Some(at(0, 0, 0)),
            ..AutoConfig::default()
        }
    }

    fn pref(a: &str) -> ChatPref {
        ChatPref {
            auto: a.into(),
            ..ChatPref::default()
        }
    }

    fn live(sid: &str, kind: &str, ep: &str) -> Entry {
        Entry {
            session_id: sid.into(),
            kind: kind.into(),
            entrypoint: ep.into(),
            ..Entry::default()
        }
    }

    fn job(id: &str, seq: i64, state: &str) -> Value {
        json!({ "id": id, "seq": seq, "sessionId": "sid1", "state": state, "auto": true })
    }

    fn marks(items: &[(&str, Value)]) -> CiMap<Value> {
        items
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    fn st(
        c: &CutOff,
        jobs: &[Value],
        l: &[Entry],
        cfg: &AutoConfig,
        m: Option<&CiMap<Value>>,
    ) -> AutoState {
        state(c, jobs, l, cfg, m, now(), &CiMap::new(), zone(), FL)
    }

    fn write(d: &Path, name: &str, text: &str) -> std::path::PathBuf {
        let p = d.join(name);
        fs::write(&p, text).expect("a file");
        p
    }

    #[test]
    fn stamp_missing_dir_and_file() {
        let d = sandbox("stamp");
        assert_eq!(stamp(&d.join("none.json")), "0");
        assert_eq!(stamp(&d), "0");
        let f = write(&d, "a.json", "{}");
        assert!(stamp(&f).ends_with("|2"));
    }

    #[test]
    fn config_cached_by_stamp() {
        let d = sandbox("cached");
        let cfg = write(&d, "config.json", r#"{"autoContinue":"on"}"#);
        let auto = d.join("auto-continue.json");
        let mut w = AutoConfigWatch::default();
        assert!(w.get(&cfg, &auto, FL, zone()).expect("read").on);
        // the same sig: the cached value, though the file says otherwise
        // within the stamp's reach is not testable; a changed length is
        fs::write(&cfg, r#"{"autoContinue":"off" }"#).expect("rewrite");
        let c = w.get(&cfg, &auto, FL, zone()).expect("read");
        assert_eq!(c.mode, "off");
        assert!(!c.on);
    }

    #[test]
    fn config_error_not_cached() {
        let d = sandbox("error");
        let cfg = write(&d, "config.json", r#"{"autoContinue":"on"}"#);
        let auto = write(&d, "auto-continue.json", r#"{"streak":{"a":{"n":"abc"}}}"#);
        let mut w = AutoConfigWatch::default();
        let e = w
            .get(&cfg, &auto, FL, zone())
            .expect_err("a cast that throws");
        assert!(e.starts_with("Cannot convert value \"abc\""));
        assert!(w.sig.is_none() && w.value.is_none());
        fs::write(&auto, r#"{"streak":{"a":{"n":3}}}"#).expect("fixed");
        assert_eq!(
            w.get(&cfg, &auto, FL, zone())
                .expect("read")
                .streak
                .get("a")
                .map(|s| s.n),
            Some(3)
        );
    }

    #[test]
    fn config_null_read_cached() {
        let d = sandbox("null");
        let cfg = d.join("config.json");
        let auto = write(&d, "auto-continue.json", "{ not json");
        let mut w = AutoConfigWatch::default();
        let c = w.get(&cfg, &auto, FL, zone()).expect("defaults").clone();
        assert!(!c.exists && c.chats.is_empty() && c.since.is_none());
        assert_eq!(c.mode, "ask");
        assert!(w.sig.is_some());
    }

    #[test]
    fn mode_bool_and_strings() {
        let d = sandbox("mode");
        let auto = d.join("auto-continue.json");
        let cases = [
            ("true", "ask"),
            ("false", "off"),
            ("\" ON \"", "on"),
            ("\"False\"", "off"),
            ("\"maybe\"", "ask"),
            ("1", "ask"),
        ];
        for (raw, want) in cases {
            let cfg = write(&d, "config.json", &format!(r#"{{"autoContinue":{raw}}}"#));
            let mut w = AutoConfigWatch::default();
            let c = w.get(&cfg, &auto, FL, zone()).expect("read");
            assert_eq!((c.mode, c.on), (want, want == "on"), "{raw}");
        }
    }

    #[test]
    fn chats_keep_always_never_only() {
        let d = sandbox("chats");
        let cfg = d.join("config.json");
        let auto = write(
            &d,
            "auto-continue.json",
            r#"{"chats":{"a":{"auto":"ALWAYS","at":"x","title":"T"},"b":{"auto":"never"},"c":{"auto":"default"},"d":"always"},"noticed":true,"told":1}"#,
        );
        let mut w = AutoConfigWatch::default();
        let c = w.get(&cfg, &auto, FL, zone()).expect("read");
        assert_eq!(c.chats.keys().collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(c.chats.get("A").map(|p| p.title.as_str()), Some("T"));
        assert!(c.noticed && c.told && c.exists);
        assert!(wanted(c));
    }

    #[test]
    fn streak_shapes() {
        let d = sandbox("streak");
        let cfg = d.join("config.json");
        let auto = write(
            &d,
            "auto-continue.json",
            r#"{"streak":{"a":2,"b":{"n":1,"uuid":"u"},"c":"text","d":null,"e":{"n":"3"}}}"#,
        );
        let mut w = AutoConfigWatch::default();
        let c = w.get(&cfg, &auto, FL, zone()).expect("read");
        assert_eq!(c.streak.get("a"), Some(&Streak { n: 2, uuid: None }));
        assert_eq!(
            c.streak.get("b"),
            Some(&Streak {
                n: 1,
                uuid: Some("u".into())
            })
        );
        assert_eq!(c.streak.get("c"), Some(&Streak { n: 0, uuid: None }));
        assert!(!c.streak.contains_key("d"));
        assert_eq!(c.streak.get("e").map(|s| s.n), Some(3));
    }

    #[test]
    fn wanted_on_or_always() {
        let mut c = AutoConfig::default();
        assert!(!wanted(&c));
        c.chats.insert("a", pref("never"));
        assert!(!wanted(&c));
        c.chats.insert("b", pref("Always"));
        assert!(wanted(&c));
        assert!(wanted(&on()));
    }

    #[test]
    fn held_elsewhere_empty_entrypoint_held() {
        assert!(held_elsewhere("sid1", &[live("sid1", "interactive", "")]));
        assert!(held_elsewhere("SID1", &[live("sid1", "", "cli")]));
        assert!(held_elsewhere(
            "sid1",
            &[live("sid1", "print", "claude-vscode")]
        ));
        assert!(!held_elsewhere(
            "sid1",
            &[live("sid1", "Interactive", "claude-vscode")]
        ));
        assert!(!held_elsewhere(
            "sid1",
            &[live("sid1", "", "claude-vscode")]
        ));
        assert!(!held_elsewhere("sid1", &[live("other", "print", "cli")]));
    }

    #[test]
    fn held_for_ask_empty_entrypoint_free() {
        let h = held_for_ask(&[
            live("a", "interactive", ""),
            live("b", "print", "claude-vscode"),
            live("c", "", "codex"),
            live("d", "interactive", "claude-vscode"),
            live("", "print", "cli"),
        ]);
        assert_eq!(h.keys().collect::<Vec<_>>(), ["b", "c"]);
    }

    #[test]
    fn order_restart_before_job() {
        let mut c = cut();
        c.why = "restart".into();
        c.cause = "oom".into();
        let s = st(&c, &[job("j", 1, "queued")], &[], &on(), None);
        assert_eq!(
            (s.state.as_str(), s.words.as_str()),
            ("restart", "cut off - VS Code ran out of memory")
        );
    }

    #[test]
    fn order_job_before_never() {
        let mut cfg = on();
        cfg.chats.insert("sid1", pref("never"));
        let s = st(&cut(), &[job("j", 4, "queued")], &[], &cfg, None);
        assert_eq!(s.state, "armed");
        assert_eq!(s.words, "#4 auto 13:01");
        assert_eq!(s.job_id, json!("j"));
        assert_eq!(s.seq, json!(4));
        let r = st(&cut(), &[job("j", 4, "running")], &[], &cfg, None);
        assert_eq!(
            (r.state.as_str(), r.words.as_str()),
            ("running", "#4 running")
        );
    }

    #[test]
    fn order_never_before_off() {
        let mut cfg = AutoConfig {
            mode: "ask",
            ..AutoConfig::default()
        };
        cfg.chats.insert("sid1", pref("never"));
        let s = st(&cut(), &[], &[], &cfg, None);
        assert_eq!((s.state.as_str(), s.tag.as_str()), ("never", "never auto"));
        assert_eq!(s.words, "resets 13:00 \u{b7} never");
        let off = st(
            &cut(),
            &[],
            &[],
            &AutoConfig {
                mode: "ask",
                ..AutoConfig::default()
            },
            None,
        );
        assert_eq!(
            (off.state.as_str(), off.words.as_str()),
            ("off", "cut off - resets 13:00")
        );
    }

    #[test]
    fn order_terminal_before_stopped() {
        let mut cfg = on();
        cfg.streak.insert("sid1", Streak { n: 2, uuid: None });
        let s = st(&cut(), &[], &[live("sid1", "", "cli")], &cfg, None);
        assert_eq!(s.state, "terminal");
        assert_eq!(s.words, "resets 13:00 \u{b7} terminal");
    }

    #[test]
    fn order_stopped_before_marker() {
        let mut cfg = on();
        cfg.streak.insert(
            "sid1",
            Streak {
                n: 2,
                uuid: Some("u1".into()),
            },
        );
        let m = marks(&[("sid1_u1", json!({ "jobId": "j" }))]);
        assert_eq!(st(&cut(), &[], &[], &cfg, Some(&m)).state, "stopped");
        // another cut-off's streak does not stop this one
        cfg.streak.insert(
            "sid1",
            Streak {
                n: 2,
                uuid: Some("u0".into()),
            },
        );
        assert_eq!(st(&cut(), &[], &[], &cfg, Some(&m)).state, "declined");
    }

    #[test]
    fn order_marker_before_far() {
        let mut cfg = on();
        cfg.since = Some(at(12, 40, 0));
        let m = marks(&[("sid1_u1", json!({ "jobId": "j" }))]);
        assert_eq!(st(&cut(), &[], &[], &cfg, Some(&m)).state, "declined");
        assert_eq!(st(&cut(), &[], &[], &cfg, Some(&marks(&[]))).state, "far");
    }

    #[test]
    fn order_far_before_late() {
        let mut c = cut();
        c.resets_at = Some(ms(at(11, 0, 0)));
        let mut cfg = on();
        assert_eq!(st(&c, &[], &[], &cfg, Some(&marks(&[]))).state, "late");
        cfg.since = Some(at(12, 40, 0));
        let s = st(&c, &[], &[], &cfg, Some(&marks(&[])));
        assert_eq!(s.state, "far");
        assert_eq!(
            s.why,
            "it was cut off before auto-continue was on here - continue it yourself"
        );
    }

    fn chain_eta(end: &str) -> (Vec<Value>, CiMap<String>) {
        let mut jobs = vec![job("jm", 0, "queued")];
        let mut eta = CiMap::new();
        eta.insert("jm", "after #1".to_string());
        for n in 1..=60 {
            jobs.push(job(&format!("j{n}"), n, "queued"));
            eta.insert(format!("j{n}"), format!("after #{}", n + 1));
        }
        if !end.is_empty() {
            eta.insert("j3", end.to_string());
        }
        (jobs, eta)
    }

    #[test]
    fn after_chain_stops_at_50() {
        let (jobs, eta) = chain_eta("");
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(s.words, "#0 auto 13:01");
    }

    #[test]
    fn a_multibyte_eta_text_does_not_panic_the_after_test() {
        // byte 6 of "aéééé" falls inside a character
        let jobs = vec![job("jm", 0, "queued")];
        let mut eta = CiMap::new();
        eta.insert("jm", "a\u{e9}\u{e9}\u{e9}\u{e9}".to_string());
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(s.state, "armed");
    }

    #[test]
    fn behind_wait_keeps_at() {
        let (jobs, eta) = chain_eta("13:05");
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(s.words, "#0 auto after #1");
        assert_eq!(s.state, "armed");
    }

    /// With N jobs side by side an `after #n` names the job N places back or
    /// the chat's last, not the one just before it:
    /// any #n is followed, to the time it waits for or the end of its chain.
    #[test]
    fn an_after_names_any_job_and_is_followed_to_its_time() {
        let jobs = vec![
            job("jm", 0, "queued"),
            job("j5", 5, "queued"),
            job("j9", 9, "queued"),
        ];
        let mut eta = CiMap::new();
        eta.insert("jm", "after #5".to_string());
        eta.insert("j5", "after #9".to_string());
        eta.insert("j9", "13:05 (retry)".to_string());
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(
            (s.words.as_str(), s.state.as_str()),
            ("#0 auto after #5", "armed")
        );
        // the chain ends at a job that is free: the reset's time is the cut-off's own
        eta.insert("j9", "next".to_string());
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(s.words, "#0 auto 13:01");
    }

    fn sibling(reset: &str, sid: &str) -> CiMap<Value> {
        marks(&[(
            "sid1_other",
            json!({ "sessionId": sid, "resetsAt": reset, "jobId": "j9" }),
        )])
    }

    #[test]
    fn sibling_within_60s_utc() {
        let ms_ = Some(sibling("2026-09-27T13:00:59Z", "sid1"));
        assert_eq!(st(&cut(), &[], &[], &on(), ms_.as_ref()).state, "declined");
        let out = Some(sibling("2026-09-27T13:01:01Z", "sid1"));
        assert_eq!(st(&cut(), &[], &[], &on(), out.as_ref()).state, "ready");
        let other = Some(sibling("2026-09-27T13:00:00Z", "sid2"));
        assert_eq!(st(&cut(), &[], &[], &on(), other.as_ref()).state, "ready");
    }

    #[test]
    fn sibling_skips_failed_job() {
        let m = Some(sibling("2026-09-27T13:00:00Z", "sid1"));
        let failed = json!({ "id": "j9", "seq": 9, "sessionId": "sid1", "state": "failed" });
        assert_eq!(st(&cut(), &[failed], &[], &on(), m.as_ref()).state, "ready");
        let m = Some(marks(&[(
            "sid1_other",
            json!({ "sessionId": "sid1", "resetsAt": "2026-09-27T13:00:00Z", "error": "x" }),
        )]));
        assert_eq!(st(&cut(), &[], &[], &on(), m.as_ref()).state, "ready");
    }

    #[test]
    fn marker_without_jobid_declined_raw() {
        let m = marks(&[("sid1_u1", json!({ "at": null }))]);
        let mut raw = CiSet::new();
        let s = row_states_with(
            &[cut()],
            &[],
            &[],
            &on(),
            Some(&m),
            now(),
            &CiMap::new(),
            zone(),
            FL,
            &mut raw,
        );
        assert_eq!(s.get("sid1").map(|a| a.state.as_str()), Some("declined"));
        assert!(raw.contains_key("sid1"));
        let m = marks(&[("sid1_u1", json!({ "jobId": "j" }))]);
        let mut raw = CiSet::new();
        row_states_with(
            &[cut()],
            &[],
            &[],
            &on(),
            Some(&m),
            now(),
            &CiMap::new(),
            zone(),
            FL,
            &mut raw,
        );
        assert!(raw.is_empty());
    }

    fn rs(cuts: &[CutOff], l: &[Entry], cfg: &AutoConfig) -> CiMap<AutoState> {
        row_states(
            cuts,
            &[],
            l,
            cfg,
            Some(&marks(&[])),
            now(),
            &CiMap::new(),
            zone(),
            FL,
        )
    }

    #[test]
    fn row_states_idle_keeps_off_only() {
        let mut never = AutoConfig {
            mode: "ask",
            ..AutoConfig::default()
        };
        never.chats.insert("sid1", pref("never"));
        // a chat set to never reads as any other: off, with the chip
        let s = rs(&[cut()], &[], &never);
        assert_eq!(s.get("sid1").map(|a| a.state.as_str()), Some("off"));
        let mut ov = cut();
        ov.why = "overloaded".into();
        assert!(rs(&[ov], &[], &never).is_empty());
    }

    #[test]
    fn row_states_drop_overloaded_restart() {
        let mut ov = cut();
        ov.why = "overloaded".into();
        ov.id = "sid2".into();
        let mut re = cut();
        re.why = "restart".into();
        re.id = "sid3".into();
        let mut none = cut();
        none.id = String::new();
        // wanted by another chat's always; this one's switch is off, so a
        // 529 reads overloaded and a restart reads restart: both dropped
        let mut cfg = AutoConfig {
            mode: "ask",
            ..AutoConfig::default()
        };
        cfg.chats.insert("other", pref("always"));
        let s = rs(&[cut(), ov, re, none], &[], &cfg);
        assert_eq!(s.keys().collect::<Vec<_>>(), ["sid1"]);
    }

    #[test]
    fn row_states_drop_off_held() {
        let cfg = AutoConfig {
            mode: "off",
            ..AutoConfig::default()
        };
        let held = [live("sid1", "", "cli")];
        assert!(rs(&[cut()], &held, &cfg).is_empty());
        assert_eq!(rs(&[cut()], &[], &cfg).len(), 1);
        // in the automatic mode a terminal's chat is its own state
        assert_eq!(
            rs(&[cut()], &held, &on())
                .get("sid1")
                .map(|a| a.state.as_str()),
            Some("terminal")
        );
    }

    #[test]
    fn seq_marker_ended_jobs() {
        let d = sandbox("ended");
        let q = d.join("queue");
        fs::create_dir_all(&q).expect("queue");
        for (id, seq, sid) in [("a", 1, "sid1"), ("b", 2, "sid1"), ("c", 1, "sid2")] {
            write(
                &q,
                &format!("{id}.json"),
                &json!({ "id": id, "seq": seq, "sessionId": sid, "state": "done" }).to_string(),
            );
        }
        let mut open = CiSet::new();
        open.insert("b", ());
        let mut every = Every::new(&q, FL, zone());
        let m = json!({ "seq": [1, 2] });
        let ids = |v: Vec<Value>| {
            v.iter()
                .map(|j| j["id"].as_str().unwrap_or("").to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(marker_jobs(&m, "sid1", &open, &q, FL, &mut every)),
            ["a"]
        );
        // a jobId: the queue's file, unless the job is open
        assert_eq!(
            ids(marker_jobs(
                &json!({ "jobId": "c" }),
                "sid2",
                &open,
                &q,
                FL,
                &mut every
            )),
            ["c"]
        );
        assert!(
            marker_jobs(&json!({ "jobId": "b" }), "sid1", &open, &q, FL, &mut every).is_empty()
        );
        assert!(
            marker_jobs(&json!({ "jobId": "zz" }), "sid1", &open, &q, FL, &mut every).is_empty()
        );
        assert!(marker_jobs(&json!({}), "sid1", &open, &q, FL, &mut every).is_empty());
    }
}
