//! The chats whose last turn you stopped yourself (Stop or Esc). It did not
//! finish and you know it, so its row gets no unread dot and carries
//! `stoppedByHand`, by which the panel says no `done` line and he is not
//! pleased. The phone and the toast have their own check
//! ([Test-ChatqLiveStoppedByHand](src/phone.ps1)). The Rust host's own:
//! PowerShell's has neither.

use crate::types::{CiMap, CiSet};
use chatq_core::json::ieq;

/// How long after a chat goes idle its transcript is still looked at, epoch
/// ms: the registry can say idle before the Stop's record is written.
const LOOK_MS: i64 = 5_000;

#[derive(Clone, Debug, Default)]
pub struct StopState {
    /// the chats busy or waiting at the last pass
    active: CiSet,
    /// the chats just gone idle, and since when
    fresh: CiMap<i64>,
    /// the idle chats you stopped
    pub stopped: CiSet,
}

/// One pass over `now`, each live chat's status
/// ([crate::unread::UnreadState::last_status]). `by_hand` reads whether a
/// chat's last message is a Stop, asked only just after it goes idle. The
/// chats found stopped in this pass.
pub fn step(
    st: &mut StopState,
    now: &CiMap<String>,
    now_ms: i64,
    by_hand: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut found = Vec::new();
    for (sid, s) in now.iter() {
        if !ieq(s, "idle") {
            st.active.insert(sid, ());
            st.fresh.remove(sid);
            st.stopped.remove(sid);
            continue;
        }
        if st.active.remove(sid).is_some() {
            st.fresh.insert(sid, now_ms);
        }
        let Some(&since) = st.fresh.get(sid) else {
            continue;
        };
        if by_hand(sid) {
            st.fresh.remove(sid);
            st.stopped.insert(sid, ());
            found.push(sid.to_string());
        } else if now_ms - since >= LOOK_MS {
            st.fresh.remove(sid);
        }
    }
    st.active.retain(|k, _| now.contains_key(k));
    st.fresh.retain(|k, _| now.contains_key(k));
    st.stopped.retain(|k, _| now.contains_key(k));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn at(s: &str) -> CiMap<String> {
        let mut m = CiMap::new();
        m.insert("s1", s.to_string());
        m
    }

    #[test]
    fn a_stop_is_found_as_the_chat_goes_idle_and_kept_until_it_works() {
        let mut st = StopState::default();
        let yes = |_: &str| true;
        // idle all along: never read
        assert!(step(&mut st, &at("idle"), 0, &yes).is_empty());
        step(&mut st, &at("busy"), 1_000, &yes);
        assert_eq!(step(&mut st, &at("idle"), 2_000, &yes), ["s1"]);
        // said once, and still stopped
        assert!(step(&mut st, &at("idle"), 4_000, &yes).is_empty());
        assert!(st.stopped.contains_key("s1"));
        step(&mut st, &at("busy"), 6_000, &yes);
        assert!(!st.stopped.contains_key("s1"));
        // a wait stopped counts too, and a chat that is gone is forgotten
        step(&mut st, &at("waiting"), 8_000, &yes);
        assert_eq!(step(&mut st, &at("idle"), 9_000, &yes), ["s1"]);
        step(&mut st, &CiMap::new(), 10_000, &yes);
        assert!(st.stopped.is_empty());
    }

    #[test]
    fn a_late_record_is_found_within_5_s_and_not_looked_for_after() {
        let reads = Cell::new(0);
        let no = |_: &str| {
            reads.set(reads.get() + 1);
            false
        };
        let mut st = StopState::default();
        step(&mut st, &at("busy"), 0, &no);
        assert!(step(&mut st, &at("idle"), 1_000, &no).is_empty());
        assert_eq!(step(&mut st, &at("idle"), 3_000, &|_| true), ["s1"]);

        let mut st = StopState::default();
        step(&mut st, &at("busy"), 0, &no);
        reads.set(0);
        for t in [1_000, 3_000, 6_000, 8_000, 10_000] {
            assert!(step(&mut st, &at("idle"), t, &no).is_empty());
        }
        assert_eq!(reads.get(), 3);
    }
}
