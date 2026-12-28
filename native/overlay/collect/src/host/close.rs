//! The panel's close by hand, as the PowerShell headless host makes it
//! (Start-ChatOverlayHeadlessClose (removed in 0.12.0) and its undo):
//! said in a balloon, the panel hidden 4 s, then the host's end, the close
//! kept in overlay-state.json against this sign-in so that no auto start
//! brings the overlay back before the next ([mark],
//! [Set-ChatOverlayClosed](src/overlay-data.ps1)); lifted at every start
//! ([clear], [Clear-ChatOverlayClosed](src/overlay-data.ps1)). The loop's
//! part - the verbs taken while it runs, the restart that becomes a stop -
//! is [super::host]'s.
//!
//! The file is the panel's too (`App::save_place`), which keeps every key
//! it does not set: so do these, where PowerShell's
//! [Read-ChatOverlayState](src/overlay-data.ps1) writes its own list back.
//! A file that is no object - or that ConvertFrom-Json throws on, as on two
//! keys one but for case - is written as `closedSignIn` alone, which every
//! reader takes as PowerShell's defaults with the mark. So is one that
//! cannot be read through [fsx::read_json]'s three tries (held, or half
//! written): its place is lost, as Read-ChatqJson's `$null` loses it to
//! PowerShell's defaults, and the close is kept. A write that fails is not
//! said, as Save-ChatOverlayState says none.

use super::events::{Balloon, Events};
use crate::words::ps_int64;
use chatq_core::fsx;
use chatq_core::json::get;
use chatq_core::time::Flavour;
use serde_json::{Map, Value};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// From the close to the host's end, in which the overlay asked for again
/// takes it back.
pub const HOLD: Duration = Duration::from_secs(4);
/// The key the mark is kept under.
const KEY: &str = "closedSignIn";
/// [Test-ChatOverlayClosedByHand](src/overlay-data.ps1)'s: a mark this
/// near the sign-in's start is this sign-in's.
pub const NEAR_MS: i64 = 2000;

/// When this sign-in began ([crate::sys::procs::sign_in_at]), read once a
/// time is found: the host lives inside one sign-in, as Windows ends it at
/// the sign-out. One not found is looked for again at the next ask, as
/// [Get-ChatqSignInAt](src/overlay-data.ps1) looks at every call.
pub struct SignIn {
    read: fn() -> Option<i64>,
    got: Option<i64>,
}

impl SignIn {
    pub fn new(read: fn() -> Option<i64>) -> SignIn {
        SignIn { read, got: None }
    }

    /// The sign-in's start, epoch ms; a 0 none, as `-not $at` takes it.
    pub fn at(&mut self) -> Option<i64> {
        if self.got.is_none() {
            self.got = (self.read)().filter(|t| *t != 0);
        }
        self.got
    }
}

/// A close by hand on its way: `$H.Closing` while `at` is set, the host's
/// end at it (`CloseAt`).
#[derive(Debug, Default)]
pub struct Close {
    pub at: Option<Instant>,
}

impl Close {
    pub fn on(&self) -> bool {
        self.at.is_some()
    }

    /// Start-ChatOverlayHeadlessClose once the
    /// sign-in is known: the end [HOLD] past `now`, every balloon but its
    /// own held back ([Events::closing]), said in that balloon. The end,
    /// which the loop's wait is to stop at.
    pub fn start(
        &mut self,
        now: Instant,
        events: &mut Events,
        now_ms: i64,
        log: &mut dyn FnMut(String),
    ) -> Instant {
        let at = now + HOLD;
        self.at = Some(at);
        events.closing = true;
        let b = Balloon {
            ms: 4000,
            kind: "close".into(),
            ..Balloon::new(
                "Closed until you next sign in. Cyberdeck Mk.5 in the Start menu brings it back sooner.",
            )
        };
        events.balloon(&b, now_ms, log);
        at
    }

    /// Undo-ChatOverlayHeadlessClose: taken back,
    /// the balloons let through again; whether one was on its way.
    pub fn undo(&mut self, events: &mut Events) -> bool {
        events.closing = false;
        self.at.take().is_some()
    }

    /// The 4 s are up at `now`.
    pub fn due(&self, now: Instant) -> bool {
        self.at.is_some_and(|at| now >= at)
    }
}

/// The file as an object to write back: itself where it is one, else an
/// empty one.
fn state_object(path: &Path, fl: Flavour) -> Map<String, Value> {
    match fsx::read_json(path, fl) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// `closedSignIn` set to `v`, its key in any other case dropped - a reader
/// takes the name in any case - and the file written, pretty, as
/// Save-ChatqJson writes it.
fn write_mark(path: &Path, mut m: Map<String, Value>, v: Value) -> io::Result<()> {
    m.retain(|k, _| k == KEY || !k.eq_ignore_ascii_case(KEY));
    m.insert(KEY.into(), v);
    fsx::save_text(path, &serde_json::to_string_pretty(&Value::Object(m))?)
}

/// [Set-ChatOverlayClosed](src/overlay-data.ps1) with no state of the
/// panel's: the file read now - the panel saves its place as it goes - and
/// its mark set to this sign-in's start, `at` (epoch ms).
pub fn mark(path: &Path, at: i64, fl: Flavour) -> io::Result<()> {
    write_mark(path, state_object(path, fl), Value::from(at))
}

/// [Clear-ChatOverlayClosed](src/overlay-data.ps1): a mark that is there
/// and not null set to null, the rest kept; whether the file was written.
/// One with none is not written.
pub fn clear(path: &Path, fl: Flavour) -> io::Result<bool> {
    let m = state_object(path, fl);
    if matches!(get_ci(&m), None | Some(Value::Null)) {
        return Ok(false);
    }
    write_mark(path, m, Value::Null).map(|()| true)
}

/// The key a host leaves as it hands over to the next, epoch ms.
const HANDOFF: &str = "handoff";
/// The panel's own key for a hide by hand (`App::save_place`).
const HIDDEN: &str = "hidden";
/// From a host's handoff stamp to the next host's start, in which the start
/// is a restart's, not a fresh one.
pub const HANDOFF_MS: i64 = 120_000;
/// How far a stamp may lie ahead of this clock and still be a recent one.
const SLACK_MS: i64 = 10_000;

/// Why a hide is kept by a restart and not by a start: the panel reads
/// `hidden` as it starts, so a hide would outlive every start - the sign-in,
/// `cyberdeck`, a crash - and show the user nothing, while an update's
/// restart is no start of theirs and must not pop the panel up. So the host
/// that restarts stamps the file as it hands over, and the host that starts
/// takes the hide on only for a stamp this fresh ([start_shown]). A file
/// that is no object is left as it is: its place is not ours to lose, and a
/// start finds no stamp in it.
pub fn hand_off(path: &Path, now: i64, fl: Flavour) -> io::Result<()> {
    let Some(Value::Object(mut m)) = fsx::read_json(path, fl) else {
        return Ok(());
    };
    m.insert(HANDOFF.into(), Value::from(now));
    fsx::save_text(path, &serde_json::to_string_pretty(&Value::Object(m))?)
}

/// A start at `now` (epoch ms): `hidden` set to false unless a [hand_off]
/// stamp within [HANDOFF_MS] says this is a restart's, the stamp dropped
/// either way and the rest kept; whether the file was written. One with
/// neither a hide nor a stamp is not written.
pub fn start_shown(path: &Path, now: i64, fl: Flavour) -> io::Result<bool> {
    let mut m = state_object(path, fl);
    let stamp = m.remove(HANDOFF);
    let fresh = stamp
        .as_ref()
        .and_then(|v| ps_int64(Some(v)))
        .and_then(|was| now.checked_sub(was))
        .is_some_and(|d| (-SLACK_MS..=HANDOFF_MS).contains(&d));
    let hide = !fresh && !matches!(m.get(HIDDEN), None | Some(Value::Null | Value::Bool(false)));
    if hide {
        m.insert(HIDDEN.into(), Value::Bool(false));
    }
    if stamp.is_none() && !hide {
        return Ok(false);
    }
    fsx::save_text(path, &serde_json::to_string_pretty(&Value::Object(m))?).map(|()| true)
}

fn get_ci(m: &Map<String, Value>) -> Option<&Value> {
    m.get(KEY).or_else(|| {
        m.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(KEY))
            .map(|(_, v)| v)
    })
}

/// [Test-ChatOverlayClosedByHand](src/overlay-data.ps1): `state`, the
/// file as read ([fsx::read_json]), holds a mark within [NEAR_MS] of `now`,
/// this sign-in's start. A mark of a sign-in before, none, or no sign-in
/// known (`-not $now`) holds nothing, and so does one `[int64]` cannot cast,
/// or whose distance overflows it. The reader the mark is written for:
/// pinned here so the Rust host's mark is the one PowerShell's auto start
/// takes.
pub fn closed_by_hand(state: Option<&Value>, now: Option<i64>) -> bool {
    let was = match get(state, KEY) {
        None | Some(Value::Null) => return false,
        Some(v) => v,
    };
    let Some(now) = now.filter(|n| *n != 0) else {
        return false;
    };
    let Some(was) = ps_int64(Some(was)) else {
        return false;
    };
    now.checked_sub(was)
        .and_then(i64::checked_abs)
        .is_some_and(|d| d < NEAR_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let d = super::super::test_data().join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("overlay-state.json")
    }

    fn read(p: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn a_sign_in_found_is_read_once_and_one_not_found_again() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static READS: AtomicU32 = AtomicU32::new(0);
        let mut s = SignIn::new(|| {
            READS.fetch_add(1, Ordering::SeqCst);
            Some(7)
        });
        assert_eq!(s.at(), Some(7));
        assert_eq!(s.at(), Some(7));
        assert_eq!(READS.load(Ordering::SeqCst), 1);
        static NONE: AtomicU32 = AtomicU32::new(0);
        let mut n = SignIn::new(|| {
            NONE.fetch_add(1, Ordering::SeqCst);
            None
        });
        assert_eq!(n.at(), None);
        assert_eq!(n.at(), None);
        assert_eq!(NONE.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn the_mark_keeps_the_panels_keys_and_takes_the_name_in_any_case() {
        let p = dir("collect-host-close-mark");
        // no file, then one in no shape: the mark alone
        mark(&p, 5, Flavour::Desktop).unwrap();
        assert_eq!(read(&p), json!({ "closedSignIn": 5 }));
        std::fs::write(&p, "[1,").unwrap();
        mark(&p, 6, Flavour::Desktop).unwrap();
        assert_eq!(read(&p), json!({ "closedSignIn": 6 }));
        std::fs::write(&p, r#"{"x":10,"closedSignIn":2,"skin":"k","locked":false}"#).unwrap();
        mark(&p, 7, Flavour::Desktop).unwrap();
        let v = read(&p);
        assert_eq!(
            v,
            json!({ "x": 10, "closedSignIn": 7, "skin": "k", "locked": false })
        );
        // in its place
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["x", "closedSignIn", "skin", "locked"]);
        // its name in another case: that one dropped, the mark at the end
        std::fs::write(&p, r#"{"x":10,"ClosedSignIn":1,"skin":"k"}"#).unwrap();
        mark(&p, 8, Flavour::Desktop).unwrap();
        let v = read(&p);
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["x", "skin", "closedSignIn"]);
        assert_eq!(v["closedSignIn"], 8);
    }

    #[test]
    fn a_clear_writes_only_a_mark_that_is_there() {
        let p = dir("collect-host-close-clear");
        assert!(!clear(&p, Flavour::Desktop).unwrap());
        assert!(!p.exists());
        for text in [r#"{"x":1}"#, r#"{"x":1,"closedSignIn":null}"#, "[1,"] {
            std::fs::write(&p, text).unwrap();
            assert!(!clear(&p, Flavour::Desktop).unwrap(), "{text}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        }
        std::fs::write(&p, r#"{"x":1,"CLOSEDSIGNIN":0,"y":2}"#).unwrap();
        assert!(clear(&p, Flavour::Desktop).unwrap());
        assert_eq!(read(&p), json!({ "x": 1, "y": 2, "closedSignIn": null }));
    }

    #[test]
    fn a_fresh_start_shows_the_panel_and_a_recent_handoff_keeps_the_hide() {
        let p = dir("collect-host-close-shown");
        let fl = Flavour::Desktop;
        let now = 10_000_000;
        // no hide, no stamp: not written
        std::fs::write(&p, r#"{"x":1,"hidden":false}"#).unwrap();
        assert!(!start_shown(&p, now, fl).unwrap());
        assert_eq!(read(&p), json!({ "x": 1, "hidden": false }));
        // a hide and no stamp: shown, the rest kept
        std::fs::write(&p, r#"{"x":1,"hidden":true,"skin":"k"}"#).unwrap();
        assert!(start_shown(&p, now, fl).unwrap());
        assert_eq!(read(&p), json!({ "x": 1, "hidden": false, "skin": "k" }));
        // a recent stamp: the hide kept, the stamp gone
        for was in [now - 1, now - HANDOFF_MS, now + 5_000] {
            std::fs::write(&p, format!(r#"{{"hidden":true,"handoff":{was},"x":1}}"#)).unwrap();
            assert!(start_shown(&p, now, fl).unwrap());
            assert_eq!(read(&p), json!({ "hidden": true, "x": 1 }), "{was}");
        }
        // a stale or future stamp, or one that is no number: shown, the stamp gone
        for was in [
            json!(now - HANDOFF_MS - 1),
            json!(now + 60_000),
            json!("soon"),
        ] {
            let text = json!({ "hidden": true, "handoff": was, "x": 1 }).to_string();
            std::fs::write(&p, text).unwrap();
            assert!(start_shown(&p, now, fl).unwrap());
            assert_eq!(read(&p), json!({ "hidden": false, "x": 1 }), "{was}");
        }
        // a stamp with no hide: only the stamp goes
        std::fs::write(&p, r#"{"handoff":1,"x":1}"#).unwrap();
        assert!(start_shown(&p, now, fl).unwrap());
        assert_eq!(read(&p), json!({ "x": 1 }));
    }

    #[test]
    fn a_start_with_no_file_or_a_garbled_one_writes_nothing() {
        let p = dir("collect-host-close-shown-none");
        assert!(!start_shown(&p, 5, Flavour::Desktop).unwrap());
        assert!(!p.exists());
        for text in ["[1,", "[true]"] {
            std::fs::write(&p, text).unwrap();
            assert!(!start_shown(&p, 5, Flavour::Desktop).unwrap(), "{text}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
            hand_off(&p, 5, Flavour::Desktop).unwrap();
            assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        }
        std::fs::remove_file(&p).unwrap();
        hand_off(&p, 5, Flavour::Desktop).unwrap();
        assert!(!p.exists());
    }

    #[test]
    fn a_handoff_stamps_the_file_keeping_the_rest() {
        let p = dir("collect-host-close-handoff");
        std::fs::write(&p, r#"{"x":10,"hidden":true,"handoff":1,"skin":"k"}"#).unwrap();
        hand_off(&p, 99, Flavour::Desktop).unwrap();
        let v = read(&p);
        assert_eq!(
            v,
            json!({ "x": 10, "hidden": true, "handoff": 99, "skin": "k" })
        );
        // and a start right after it keeps the hide
        assert!(start_shown(&p, 100, Flavour::Desktop).unwrap());
        assert_eq!(read(&p), json!({ "x": 10, "hidden": true, "skin": "k" }));
    }

    #[test]
    fn a_mark_holds_within_2_s_of_this_sign_in() {
        let s = |v: Value| json!({ "closedSignIn": v });
        let now = Some(1_000_000);
        assert!(closed_by_hand(Some(&s(json!(1_000_000))), now));
        assert!(closed_by_hand(Some(&s(json!(998_001))), now));
        assert!(!closed_by_hand(Some(&s(json!(998_000))), now));
        assert!(closed_by_hand(Some(&s(json!(1_001_999))), now));
        assert!(!closed_by_hand(Some(&s(json!(1_002_000))), now));
        assert!(closed_by_hand(Some(&s(json!("1000000"))), now));
        assert!(!closed_by_hand(Some(&s(Value::Null)), now));
        assert!(!closed_by_hand(Some(&json!({})), now));
        assert!(!closed_by_hand(None, now));
        assert!(!closed_by_hand(Some(&s(json!(1_000_000))), None));
        assert!(!closed_by_hand(Some(&s(json!(0))), Some(0)));
        assert!(!closed_by_hand(Some(&s(json!("x"))), now));
        assert!(!closed_by_hand(Some(&s(json!(i64::MIN))), now));
    }
}
