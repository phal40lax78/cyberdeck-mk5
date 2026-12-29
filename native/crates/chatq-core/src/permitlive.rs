//! A permission prompt of a chat the user runs, held for the phone, the
//! Queue window and the desk device by `chatqd permit-hook` (native/SPEC.md
//! 5.5.9): its files in `data/permit-live/`, and the one rule for whether a
//! request still waits. A queued run's requests are [crate::permitgate]'s.

use crate::askhook::gates::alive_by_lock;
use crate::askhook::leftovers;
use crate::fsx;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::permitbridge::digest;
use crate::time::{Flavour, Instant, Zone, date_of_in};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// What stands where a queued run has its job: a card's and an answer's
/// `job`, and the registry entry's `permit.run`. No queue job's id is it.
pub const LIVE: &str = "live";

/// `permit.chats`: on by default. The hook stands aside while no phone is
/// paired.
pub fn on(cfg: &Value) -> bool {
    chosen(cfg).unwrap_or(true)
}

/// `permit.chats` as it was set, None where it never was. JSON true alone is
/// on, since a phone's Allow runs a command here.
pub fn chosen(cfg: &Value) -> Option<bool> {
    get(get(Some(cfg), "permit"), "chats")
        .filter(|v| !v.is_null())
        .map(|v| *v == Value::Bool(true))
}

pub fn request_file(dir: &Path, rid: &str) -> PathBuf {
    dir.join(format!("{rid}.req.json"))
}

pub fn sent_file(dir: &Path, rid: &str) -> PathBuf {
    dir.join(format!("{rid}.sent.json"))
}

pub fn answer_file(dir: &Path, rid: &str) -> PathBuf {
    dir.join(format!("{rid}.ans.json"))
}

/// Can the request still be answered at `now`, all but the aid: open, in
/// time, its hook holding the lock, and its digest that of its call.
pub fn is_open(req: &Value, dir: &Path, now: Instant, fl: Flavour, zone: Zone) -> bool {
    let text = |k: &str| to_ps_string(get(Some(req), k));
    ieq(&text("state"), "open")
        && date_of_in(get(Some(req), "until"), fl, zone).is_some_and(|u| u > now)
        && text("digest") == digest(&text("rid"), &text("tool"), &text("inputRaw"))
        && alive_by_lock(req, dir) == Some(true)
}

/// The aid an answer is sealed for, of a `sent.json`; None for none.
pub fn aid_of(sent: &Value) -> Option<String> {
    Some(to_ps_string(get(Some(sent), "aid"))).filter(|a| !a.is_empty())
}

/// Is a request that [is_open] the hook's to ring the phone about: not once
/// its push was held or failed (`noPush`), when `needs input` goes as ever.
pub fn rings(req: &Value) -> bool {
    !truthy(get(Some(req), "noPush"))
}

/// Does the chat `session` have a request that waits and [rings]: its
/// `needs input` alert is then the hook's to send.
pub fn session_waits(dir: &Path, session: &str, now: Instant, fl: Flavour, zone: Zone) -> bool {
    !session.is_empty()
        && leftovers::read_requests(dir, fl).iter().any(|(_, r)| {
            ieq(&to_ps_string(get(Some(r), "session")), session)
                && rings(r)
                && is_open(r, dir, now, fl, zone)
        })
}

/// The sweep a watcher's start makes: the questions' own
/// ([leftovers::sweep]), the call of a request whose hook died before it
/// could take it out, and the `sent.json` whose request is gone.
pub fn sweep(dir: &Path, now: Instant, fl: Flavour, zone: Zone) {
    leftovers::sweep(dir, now, fl, zone);
    for (path, r) in leftovers::read_requests(dir, fl) {
        if !ieq(&to_ps_string(get(Some(&r), "state")), "open") && truthy(get(Some(&r), "inputRaw"))
        {
            let _ = fsx::save_text(&path, &without_call(&r).to_string());
        }
    }
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if let Ok(name) = e.file_name().into_string()
            && let Some(rid) = name.strip_suffix(".sent.json")
            && !request_file(dir, rid).exists()
        {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// The request as it is kept once over: without its call, which may hold what
/// nobody wants on disk, and nothing reads it any more.
pub fn without_call(req: &Value) -> Value {
    let mut r = req.clone();
    if let Some(m) = r.as_object_mut()
        && truthy(m.get("inputRaw"))
    {
        m.insert("inputRaw".into(), Value::String(String::new()));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::stamp_utc;
    use chrono::{TimeDelta, Utc};
    use serde_json::json;

    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("permitlive-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn req(rid: &str, now: Instant) -> Value {
        json!({"v": 1, "rid": rid, "state": "open", "session": "s-1", "tool": "Bash",
            "inputRaw": "{\"command\":\"ls\"}", "digest": digest(rid, "Bash", "{\"command\":\"ls\"}"),
            "at": stamp_utc(now), "until": stamp_utc(now + TimeDelta::hours(1)), "lock": true,
            "changedAt": stamp_utc(now)})
    }

    #[test]
    fn on_by_default_and_once_set_for_json_true_alone() {
        for c in [
            json!({}),
            json!({"permit": {"on": true}}),
            json!({"permit": {"chats": null}}),
        ] {
            assert!(on(&c) && chosen(&c).is_none(), "{c}");
        }
        assert_eq!(chosen(&json!({"permit": {"chats": true}})), Some(true));
        for c in [json!(false), json!("true"), json!(1)] {
            let c = json!({"permit": {"chats": c}});
            assert!(!on(&c) && chosen(&c) == Some(false), "{c}");
        }
    }

    #[test]
    fn a_request_waits_while_its_hook_holds_the_lock() {
        let (d, now) = (dir("waits"), Utc::now());
        let r = req("aaaaaaaaaa", now);
        fsx::save_text(&request_file(&d, "aaaaaaaaaa"), &r.to_string()).unwrap();
        let open = |r: &Value| is_open(r, &d, now, Flavour::Core, Zone::Local);
        assert!(!open(&r), "no lock");
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let held = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(d.join("aaaaaaaaaa.lock"))
                .unwrap();
            assert!(open(&r));
            assert!(session_waits(&d, "S-1", now, Flavour::Core, Zone::Local));
            assert!(!session_waits(&d, "s-2", now, Flavour::Core, Zone::Local));
            let mut quiet = r.clone();
            quiet["noPush"] = json!(true);
            fsx::save_text(&request_file(&d, "aaaaaaaaaa"), &quiet.to_string()).unwrap();
            assert!(open(&quiet), "still answered from the Queue window");
            assert!(!session_waits(&d, "s-1", now, Flavour::Core, Zone::Local));
            for (k, v) in [
                ("state", json!("pc")),
                ("until", json!(stamp_utc(now))),
                ("inputRaw", json!("{\"command\":\"rm\"}")),
            ] {
                let mut other = r.clone();
                other[k] = v;
                assert!(!open(&other), "{k}");
            }
            drop(held);
        }
    }

    #[test]
    fn the_sweep_ends_what_no_hook_holds_and_drops_an_orphan_aid() {
        let (d, now) = (dir("sweep"), Utc::now());
        fsx::save_text(
            &request_file(&d, "aaaaaaaaaa"),
            &req("aaaaaaaaaa", now).to_string(),
        )
        .unwrap();
        for rid in ["aaaaaaaaaa", "bbbbbbbbbb"] {
            fsx::save_text(&sent_file(&d, rid), "{\"aid\":\"x\"}").unwrap();
        }
        sweep(&d, now, Flavour::Core, Zone::Local);
        let r = fsx::read_json(&request_file(&d, "aaaaaaaaaa"), Flavour::Core).unwrap();
        assert_eq!(r["state"], "gone");
        assert_eq!(r["inputRaw"], "");
        assert!(sent_file(&d, "aaaaaaaaaa").exists());
        assert!(!sent_file(&d, "bbbbbbbbbb").exists());
    }

    #[test]
    fn a_request_that_is_over_keeps_no_call() {
        let r = without_call(&req("aaaaaaaaaa", Utc::now()));
        assert_eq!(r["inputRaw"], "");
        assert_eq!(r["tool"], "Bash");
    }

    #[cfg(windows)]
    #[test]
    fn the_sweep_keeps_the_call_of_a_request_still_waiting() {
        use std::os::windows::fs::OpenOptionsExt;
        let (d, now) = (dir("sweep-waits"), Utc::now());
        let r = req("aaaaaaaaaa", now);
        fsx::save_text(&request_file(&d, "aaaaaaaaaa"), &r.to_string()).unwrap();
        let _held = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(d.join("aaaaaaaaaa.lock"))
            .unwrap();
        sweep(&d, now, Flavour::Core, Zone::Local);
        let kept = fsx::read_json(&request_file(&d, "aaaaaaaaaa"), Flavour::Core).unwrap();
        assert_eq!(kept["state"], "open");
        assert_eq!(kept["inputRaw"], r["inputRaw"]);
    }
}
