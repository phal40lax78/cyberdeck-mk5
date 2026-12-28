//! The permission gate of a run: whether a look at its requests has anything
//! to do ([crate::permittick::tick] does it).
//!
//! [due] is [Update-ChatqPermitRequests](src/permit.ps1)'s own triggers, a
//! superset: it may say yes where the function would do nothing, never no
//! where it would act. A look comes every 5 s, and a tick reads the
//! job, the settings and each open request's file again; the gate spares that
//! while nothing has moved.
//!
//! What it judges by between ticks is the function's own `Seen` and `Open`
//! ([crate::run::Seen], [crate::run::Open]), which chatqd holds for the run.

use crate::fsx::list_dir;
use crate::fsx::read_json;
use crate::json::{get, to_ps_string, truthy};
use crate::run::{Open, Seen};
use crate::time::{Flavour, Instant};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// How long a request may wait for the stream to show its tool call before
/// it is declined: `-lt 10` in Update-ChatqPermitRequests.
pub const WINDOW: Duration = Duration::from_secs(10);

const SUFFIX: &str = ".req.json";

/// One `<rid>.req.json` of the permit folder as the gate saw it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub rid: String,
    /// The file as [read_json] read it; None when it did not parse (a
    /// request mid-write), or was not read because the gate needs nothing of
    /// it ([list])
    pub parsed: Option<Value>,
    pub mtime: Option<SystemTime>,
}

/// The `*.req.json` files of `dir`, in name order, or None where the folder
/// is gone. A file is read only where the gate could need it: a request seen
/// and decided (`done`) and not open is skipped by the function before it
/// reads it, and so is here.
pub fn list(
    dir: &Path,
    fl: Flavour,
    seen: &BTreeMap<String, Seen>,
    open: &BTreeMap<String, Open>,
) -> Option<Vec<Listed>> {
    let rd = match list_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(_) => return Some(Vec::new()),
    };
    let mut out = Vec::new();
    for e in rd {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.len() <= SUFFIX.len() || !name.is_char_boundary(name.len() - SUFFIX.len()) {
            continue;
        }
        let (rid, tail) = name.split_at(name.len() - SUFFIX.len());
        if !tail.eq_ignore_ascii_case(SUFFIX) || !e.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let needed = open.contains_key(rid) || seen.get(rid).is_none_or(|s| !s.done);
        out.push(Listed {
            rid: rid.to_string(),
            parsed: if needed {
                read_json(&e.path(), fl)
            } else {
                None
            },
            mtime: e.metadata().and_then(|m| m.modified()).ok(),
        });
    }
    out.sort_by(|a, b| a.rid.cmp(&b.rid));
    Some(out)
}

/// Does the permission gate open at this tick? Four triggers, named in the body.
///
/// `tools_len` is how many `tool_use` lines St has taken, `tools_len_at_last`
/// how many it had at the last tick that ran (0 before the first). `listing` is
/// the folder as it is now ([list]); a folder that is gone is no trigger, and
/// the caller says `asking = false` itself ([asking_idle]).
pub fn due(
    listing: &[Listed],
    seen: &BTreeMap<String, Seen>,
    open: &BTreeMap<String, Open>,
    tools_len: usize,
    tools_len_at_last: usize,
    now: Instant,
) -> bool {
    // a request with something in it: the function skips what it reads as
    // nothing (`-not $req`), which stays a no-op however often it is asked
    let readable = |l: &Listed| truthy(l.parsed.as_ref());
    for l in listing {
        match seen.get(&l.rid) {
            // 1. new
            None if readable(l) => return true,
            // 2. pending, and maybe decidable now
            Some(s) if !s.done && readable(l) => {
                let waited = now - s.first >= chrono::TimeDelta::from_std(WINDOW).unwrap();
                if waited || tools_len > tools_len_at_last {
                    return true;
                }
            }
            _ => {}
        }
        // 3. open, and answered, withdrawn or rewritten
        if let Some(o) = open.get(&l.rid) {
            if let Some(p) = l.parsed.as_ref() {
                let answered = !to_ps_string(get(Some(p), "answer")).is_empty();
                if answered || truthy(get(Some(p), "withdrawn")) {
                    return true;
                }
            }
            // a recorded time that differs; a file with none recorded, or
            // gone, is not one (the function does nothing for either, and
            // would be asked again every tick)
            if let (Some(was), Some(is)) = (o.mtime, l.mtime)
                && was != is
            {
                return true;
            }
        }
    }
    // 4. open, past its time
    open.values().any(|o| now > o.until)
}

/// What a look answers when no tick ran: the function's own return, which
/// is whether anything is open, and false for a folder that is gone.
pub fn asking_idle(folder_exists: bool, open: &BTreeMap<String, Open>) -> bool {
    folder_exists && !open.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use serde_json::json;
    use std::fs;
    use std::time::UNIX_EPOCH;

    fn t(secs: i64) -> Instant {
        Utc.with_ymd_and_hms(2026, 10, 15, 9, 0, 0).unwrap() + chrono::TimeDelta::seconds(secs)
    }

    fn req(rid: &str, v: Value) -> Listed {
        Listed {
            rid: rid.into(),
            parsed: Some(v),
            mtime: Some(UNIX_EPOCH + Duration::from_secs(1000)),
        }
    }

    fn maps(
        seen: &[(&str, i64, bool)],
        open: &[(&str, i64, Option<u64>)],
    ) -> (BTreeMap<String, Seen>, BTreeMap<String, Open>) {
        (
            seen.iter()
                .map(|(r, f, d)| {
                    (
                        r.to_string(),
                        Seen {
                            first: t(*f),
                            done: *d,
                        },
                    )
                })
                .collect(),
            open.iter()
                .map(|(r, u, m)| {
                    (
                        r.to_string(),
                        Open {
                            until: t(*u),
                            tool: "Bash".into(),
                            mtime: m.map(|s| UNIX_EPOCH + Duration::from_secs(s)),
                        },
                    )
                })
                .collect(),
        )
    }

    #[test]
    fn a_new_request_opens_it_and_one_that_reads_as_nothing_does_not() {
        let (s, o) = maps(&[], &[]);
        let r = req("a", json!({"tool": "Bash"}));
        assert!(due(&[r], &s, &o, 0, 0, t(0)));
        for nothing in [json!(null), json!(false), json!(0), json!(""), json!([])] {
            assert!(!due(&[req("a", nothing)], &s, &o, 0, 0, t(0)));
        }
        // mid-write: no value at all
        let half = Listed {
            parsed: None,
            ..req("a", json!(null))
        };
        assert!(!due(&[half], &s, &o, 0, 0, t(0)));
        assert!(!due(&[], &s, &o, 0, 0, t(0)));
    }

    #[test]
    fn a_pending_request_waits_for_its_ten_seconds_or_a_tool_use() {
        let (s, o) = maps(&[("a", 0, false)], &[]);
        let l = [req("a", json!({"tool": "Bash"}))];
        assert!(!due(&l, &s, &o, 3, 3, t(9)));
        assert!(due(&l, &s, &o, 3, 3, t(10)));
        assert!(due(&l, &s, &o, 4, 3, t(1)));
        // decided, or its file unreadable or gone: nothing to ask
        let (s, o) = maps(&[("a", 0, true)], &[]);
        assert!(!due(&l, &s, &o, 9, 0, t(99)));
        let (s, o) = maps(&[("a", 0, false)], &[]);
        let half = Listed {
            parsed: None,
            ..l[0].clone()
        };
        assert!(!due(&[half], &s, &o, 9, 0, t(99)));
        assert!(!due(&[], &s, &o, 9, 0, t(99)));
    }

    #[test]
    fn an_open_request_answered_withdrawn_rewritten_or_late_opens_it() {
        let (s, o) = maps(&[("a", 0, true)], &[("a", 600, Some(1000))]);
        let quiet = [req("a", json!({"tool": "Bash"}))];
        assert!(!due(&quiet, &s, &o, 0, 0, t(30)));
        for (k, v) in [
            ("answer", json!("allowed")),
            ("answer", json!(0)),
            ("withdrawn", json!(true)),
            ("WITHDRAWN", json!(1)),
        ] {
            let mut m = serde_json::Map::new();
            m.insert(k.into(), v);
            assert!(
                due(&[req("a", Value::Object(m))], &s, &o, 0, 0, t(30)),
                "{k}"
            );
        }
        for v in [
            json!({"answer": ""}),
            json!({"answer": null}),
            json!({"withdrawn": false}),
        ] {
            assert!(!due(&[req("a", v)], &s, &o, 0, 0, t(30)));
        }
        // rewritten, whatever it now holds
        let mut moved = req("a", json!({"tool": "Bash"}));
        moved.mtime = Some(UNIX_EPOCH + Duration::from_secs(1001));
        assert!(due(&[moved.clone()], &s, &o, 0, 0, t(30)));
        moved.parsed = None;
        assert!(due(&[moved], &s, &o, 0, 0, t(30)));
        // none recorded, or the file gone: no trigger
        let (s, o) = maps(&[("a", 0, true)], &[("a", 600, None)]);
        let mut moved = req("a", json!({"tool": "Bash"}));
        moved.mtime = Some(UNIX_EPOCH + Duration::from_secs(1001));
        assert!(!due(&[moved], &s, &o, 0, 0, t(30)));
        let (s, o) = maps(&[("a", 0, true)], &[("a", 600, Some(1000))]);
        assert!(!due(&[], &s, &o, 0, 0, t(30)));
        // past its time, with or without a file
        assert!(!due(&[], &s, &o, 0, 0, t(600)));
        assert!(due(&[], &s, &o, 0, 0, t(601)));
    }

    #[test]
    fn idle_asks_for_what_is_open_and_nothing_with_no_folder() {
        let (_, o) = maps(&[], &[("a", 600, None)]);
        assert!(asking_idle(true, &o));
        assert!(!asking_idle(false, &o));
        assert!(!asking_idle(true, &BTreeMap::new()));
    }

    #[test]
    fn the_listing_reads_what_the_gate_can_need_and_a_gone_folder_is_none() {
        let dir = std::env::temp_dir().join(format!("chatq-gate-list-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(
            list(&dir, Flavour::Core, &BTreeMap::new(), &BTreeMap::new()),
            None
        );
        fs::create_dir_all(&dir).unwrap();
        for (n, text) in [
            ("a.req.json", r#"{"tool":"Bash"}"#),
            ("b.req.json", r#"{"tool":"Bash"}"#),
            ("c.req.json", r#"{"tool":"Bash"}"#),
            ("d.REQ.JSON", r#"{"tool":"Bash"}"#),
            ("a.sent.json", "{}"),
            ("mcp.json", "{}"),
            (".req.json", "{}"),
        ] {
            fs::write(dir.join(n), text).unwrap();
        }
        // a is decided and shut, b open, c pending, d new
        let (s, o) = maps(
            &[("a", 0, true), ("b", 0, true), ("c", 0, false)],
            &[("b", 600, None)],
        );
        let l = list(&dir, Flavour::Core, &s, &o).unwrap();
        let got: Vec<(&str, bool)> = l
            .iter()
            .map(|x| (x.rid.as_str(), x.parsed.is_some()))
            .collect();
        assert_eq!(got, [("a", false), ("b", true), ("c", true), ("d", true)]);
        assert!(l.iter().all(|x| x.mtime.is_some()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
