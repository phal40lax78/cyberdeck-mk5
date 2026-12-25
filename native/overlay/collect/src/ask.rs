//! The reset ask: which chats the limit, or a window's restart, cut off can
//! be offered a continue now, one prompt for all of them. A port of
//! [Get-ChatqResetAsk](src/queue.ps1) and of the `header.ask`
//! [Invoke-ChatOverlayCycle](src/overlay-data.ps1) makes of its answer. The
//! pass makes it from the cut-offs its own looks found ([crate::cutoff],
//! [crate::restarts]), held against the answered marks read at the look
//! ([AskCtx::asked]).

use crate::cutoff::{cut_key, sort_newest_by};
use crate::host::look::{AskTimer, keys_of};
use crate::restarts::busy_sessions;
use crate::types::{CiSet, CutOff, Env, JobView, ms_of_wall, wall_of_ms};
use crate::words::format_title;
use chatq_core::json::ieq;
use chatq_core::time::Zone;
use chrono::{Duration, NaiveDateTime};
use serde_json::{Map, Value};

/// `$script:ChatqAskAfterMinutes`: how long after its reset a limit's chat is
/// asked about.
const ASK_AFTER_MINUTES: i64 = 5;
/// A cut-off this old is no longer asked about.
const ASK_HOURS: i64 = 12;

/// What the ask keeps between passes: `$Ctx.AskState`, the answered marks
/// read at the last cut-off look (None until one is read), and
/// `$Ctx.AskDue`, the timer.
#[derive(Clone, Debug, Default)]
pub struct AskCtx {
    pub asked: Option<CiSet>,
    pub timer: AskTimer,
}

/// Get-ChatqResetAsk's answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// the latest reset of the limit's chats; none when only restarts are in
    pub resets_at: Option<NaiveDateTime>,
    /// the chats asked about, the newest cut-off first
    pub items: Vec<CutOff>,
    /// their keys ([cut_key]), in the same order
    pub keys: Vec<String>,
    /// how many of them a window's restart cut off
    pub restart: i64,
    /// `oom`, `crash` or `` ([reset_ask])
    pub cause: String,
    /// the chats held in a terminal, named for the ask; lost with it where
    /// nothing else is in
    pub left: Vec<String>,
}

/// The chats that can be asked about, or None.
#[allow(clippy::too_many_arguments)]
pub fn reset_ask(
    cut: &[CutOff],
    held: &CiSet,
    asked: &CiSet,
    jobs: &[JobView],
    limited: bool,
    now: NaiveDateTime,
    restart_only: bool,
    env: &Env,
) -> Option<Ask> {
    if limited {
        return None;
    }
    let busy = busy_sessions(jobs);
    let floor = now - Duration::hours(ASK_HOURS);
    let wall = |ms: Option<i64>| ms.and_then(|m| wall_of_ms(m, env.zone));
    let mut items: Vec<(CutOff, String, Option<NaiveDateTime>)> = Vec::new();
    let mut left = Vec::new();
    for r in cut {
        let mut reset = None;
        if ieq(&r.why, "restart") {
            match wall(r.at) {
                Some(at) if at > floor => {}
                _ => continue,
            }
        } else if !ieq(&r.why, "limit") || restart_only {
            continue;
        } else {
            // old records carry no reset: never asked about
            let Some(rs) = wall(r.resets_at) else {
                continue;
            };
            if rs + Duration::minutes(ASK_AFTER_MINUTES) > now || rs <= floor {
                continue;
            }
            reset = Some(rs);
        }
        if busy.contains_key(&r.id) {
            continue;
        }
        let Some(key) = cut_key(r) else {
            continue;
        };
        if asked.contains_key(&key) {
            continue;
        }
        if held.contains_key(&r.id) {
            left.push(format!(
                "{} - open in a terminal; its own claude continues it",
                format_title(&r.title, 60)
            ));
            continue;
        }
        items.push((r.clone(), key, reset));
    }
    if items.is_empty() {
        return None;
    }
    sort_newest_by(&mut items, |x| x.0.at, env);
    let resets_at = items.iter().filter_map(|x| x.2).max();
    let causes: Vec<&str> = items
        .iter()
        .filter(|x| ieq(&x.0.why, "restart"))
        .map(|x| x.0.cause.as_str())
        .collect();
    let ended = |c: &&str| ieq(c, "oom") || ieq(c, "crash");
    let cause = if causes.is_empty() || !causes.iter().all(ended) {
        ""
    } else if causes.iter().any(|c| ieq(c, "crash")) {
        "crash"
    } else {
        "oom"
    };
    Some(Ask {
        resets_at,
        restart: causes.len() as i64,
        cause: cause.into(),
        keys: items.iter().map(|x| x.1.clone()).collect(),
        items: items.into_iter().map(|x| x.0).collect(),
        left,
    })
}

impl Ask {
    /// `header.ask` but for its `deadline` (the caller's), the keys in
    /// PowerShell's order.
    pub fn to_json(&self, zone: Zone) -> Value {
        let mut m = Map::new();
        m.insert("count".into(), self.items.len().into());
        m.insert(
            "resetsAt".into(),
            self.resets_at
                .map_or(Value::Null, |w| ms_of_wall(&w, zone).into()),
        );
        m.insert("keys".into(), self.keys.clone().into());
        m.insert("restart".into(), self.restart.into());
        m.insert("cause".into(), self.cause.clone().into());
        m.insert(
            "titles".into(),
            self.items
                .iter()
                .take(5)
                .map(|c| format_title(&c.title, 60))
                .collect::<Vec<_>>()
                .into(),
        );
        m.insert("left".into(), self.left.clone().into());
        Value::Object(m)
    }
}

/// A time for a step's rows: `ToString('o')` of the instant, 7 digits - from
/// the ticks where the row has them, which an old record's key
/// ([cut_key]) is made from - else from the ms.
fn iso(ms: Option<i64>, ticks: Option<i64>) -> Value {
    use chrono::TimeZone;
    let at = match (ticks, ms) {
        (Some(t), _) => {
            let rel = t - crate::cutoff::EPOCH_TICKS;
            chrono::Utc
                .timestamp_opt(
                    rel.div_euclid(10_000_000),
                    (rel.rem_euclid(10_000_000) * 100) as u32,
                )
                .single()
        }
        (None, Some(m)) => chrono::Utc.timestamp_millis_opt(m).single(),
        _ => None,
    };
    at.map_or(Value::Null, |t| chatq_core::time::stamp_utc(t).into())
}

/// One cut-off as PowerShell's step takes it (a `Get-ChatRestartCutOffs`
/// row): camelCase, its times ISO with 7 digits.
pub fn step_row(c: &CutOff) -> Value {
    serde_json::json!({
        "id": c.id, "title": c.title, "why": c.why,
        "resetsAt": iso(c.resets_at, None), "at": iso(c.at, c.at_ticks),
        "cwd": c.cwd, "path": c.path, "cause": c.cause, "group": c.group,
        "limitUuid": c.limit_uuid, "mid": c.mid, "hostPid": c.host_pid,
        "tasks": c.tasks.iter().map(|t| serde_json::json!(
            { "kind": t.kind, "id": t.id, "note": t.note })).collect::<Vec<_>>(),
    })
}

impl Ask {
    /// The ask as PowerShell's answer steps take it (`ask-answer`,
    /// `ask-phone`): what `Get-ChatqResetAsk` answers - count, the latest
    /// reset, the items in full, their keys, the restart count and cause,
    /// the chats left.
    pub fn to_step_json(&self, zone: Zone) -> Value {
        serde_json::json!({
            "count": self.items.len(),
            "resetsAt": self.resets_at.map_or(Value::Null, |w| iso(Some(ms_of_wall(&w, zone)), None)),
            "items": self.items.iter().map(step_row).collect::<Vec<_>>(),
            "keys": self.keys,
            "restart": self.restart,
            "cause": self.cause,
            "left": self.left,
        })
    }
}

/// The ask's deadline, epoch ms: PowerShell's where its ask has the keys
/// (their case and order) and restart count this one has - it counts the
/// wait from when its host first had the ask - else `own`, from this
/// host's timer ([AskTimer::step]).
pub fn deadline(ps_ask: Option<&Value>, ask: Option<&Ask>, own: Option<i64>) -> Option<i64> {
    let (Some(ps), Some(a)) = (ps_ask, ask) else {
        return own;
    };
    if keys_of(ps) == Some((a.keys.clone(), a.restart)) {
        return ps.get("deadline").and_then(Value::as_i64);
    }
    own
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::time::Flavour;
    use serde_json::json;

    const NOW_MS: i64 = 1_793_149_200_000;

    fn env() -> Env {
        Env {
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap()),
            ..Env::real(Flavour::Core)
        }
    }

    fn now() -> NaiveDateTime {
        wall_of_ms(NOW_MS, env().zone).unwrap()
    }

    fn min(m: i64) -> i64 {
        m * 60_000
    }

    /// A limit cut-off at `at` minutes from now, its reset at `reset`.
    fn limit(id: &str, at: i64, reset: i64) -> CutOff {
        CutOff {
            id: id.into(),
            title: format!("title {id}"),
            why: "limit".into(),
            at: Some(NOW_MS + min(at)),
            resets_at: Some(NOW_MS + min(reset)),
            limit_uuid: format!("u{id}"),
            ..CutOff::default()
        }
    }

    fn restart(id: &str, at: i64, cause: &str) -> CutOff {
        CutOff {
            id: id.into(),
            title: format!("title {id}"),
            why: "restart".into(),
            at: Some(NOW_MS + min(at)),
            cause: cause.into(),
            limit_uuid: format!("u{id}"),
            ..CutOff::default()
        }
    }

    fn set(ids: &[&str]) -> CiSet {
        ids.iter().map(|k| (k.to_string(), ())).collect()
    }

    fn job(sid: &str, state: &str) -> JobView {
        JobView {
            job: json!({ "sessionId": sid, "state": state }),
            ..JobView::default()
        }
    }

    fn ask(cut: &[CutOff]) -> Option<Ask> {
        reset_ask(cut, &set(&[]), &set(&[]), &[], false, now(), false, &env())
    }

    fn keys(a: Option<Ask>) -> Vec<String> {
        a.map(|a| a.keys).unwrap_or_default()
    }

    #[test]
    fn limited_asks_nothing() {
        let cut = [limit("a", -60, -30), restart("b", -10, "oom")];
        let a = reset_ask(&cut, &set(&[]), &set(&[]), &[], true, now(), false, &env());
        assert_eq!(a, None);
    }

    #[test]
    fn a_limit_asks_five_minutes_after_its_reset() {
        assert_eq!(keys(ask(&[limit("a", -60, -5)])), ["a_ua"]);
        let mut late = limit("a", -60, -5);
        late.resets_at = late.resets_at.map(|m| m + 1000);
        assert_eq!(ask(&[late]), None);
        assert_eq!(ask(&[limit("a", -60, 30)]), None);
    }

    #[test]
    fn a_limit_older_than_twelve_hours_is_not_asked() {
        assert_eq!(ask(&[limit("a", -800, -720)]), None);
        let mut young = limit("a", -800, -720);
        young.resets_at = young.resets_at.map(|m| m + 1000);
        assert_eq!(keys(ask(&[young])), ["a_ua"]);
    }

    #[test]
    fn a_limit_with_no_reset_is_not_asked() {
        let mut c = limit("a", -60, -30);
        c.resets_at = None;
        assert_eq!(ask(&[c]), None);
    }

    #[test]
    fn a_restart_needs_its_at_and_twelve_hours() {
        assert_eq!(keys(ask(&[restart("a", -10, "oom")])), ["a_ua"]);
        assert_eq!(ask(&[restart("a", -720, "oom")]), None);
        assert_eq!(keys(ask(&[restart("a", -719, "oom")])), ["a_ua"]);
        let mut none = restart("a", -10, "oom");
        none.at = None;
        assert_eq!(ask(&[none]), None);
    }

    #[test]
    fn restart_only_leaves_the_limits_out() {
        let cut = [limit("a", -60, -30), restart("b", -10, "crash")];
        let go =
            |cut: &[CutOff]| reset_ask(cut, &set(&[]), &set(&[]), &[], false, now(), true, &env());
        assert_eq!(keys(go(&cut)), ["b_ub"]);
        assert_eq!(go(&cut[..1]), None);
    }

    #[test]
    fn why_is_compared_without_case() {
        let mut l = limit("a", -60, -30);
        l.why = "LIMIT".into();
        let mut r = restart("b", -10, "oom");
        r.why = "Restart".into();
        assert_eq!(keys(ask(&[l, r])), ["b_ub", "a_ua"]);
        let mut o = limit("c", -60, -30);
        o.why = "overloaded".into();
        assert_eq!(ask(&[o]), None);
    }

    #[test]
    fn a_busy_chat_is_not_asked_and_needs_input_is_not_busy() {
        let cut = [limit("a", -60, -30)];
        let go = |jobs: &[JobView]| {
            reset_ask(
                &cut,
                &set(&[]),
                &set(&[]),
                jobs,
                false,
                now(),
                false,
                &env(),
            )
        };
        assert_eq!(go(&[job("A", "Queued")]), None);
        assert_eq!(go(&[job("a", "running")]), None);
        assert!(go(&[job("a", "needs-input")]).is_some());
        assert!(go(&[job("a", "done")]).is_some());
        assert!(go(&[job("", "queued")]).is_some());
    }

    #[test]
    fn an_asked_key_is_not_asked_again_without_case() {
        let cut = [limit("a", -60, -30)];
        let go =
            |asked: &CiSet| reset_ask(&cut, &set(&[]), asked, &[], false, now(), false, &env());
        assert_eq!(go(&set(&["A_UA"])), None);
        assert!(go(&set(&["a_other"])).is_some());
    }

    #[test]
    fn a_held_chat_is_named_in_left_after_busy_and_asked() {
        // a is held; b is asked already; c is busy: none of b and c is named
        let cut = [
            limit("a", -60, -30),
            limit("b", -50, -30),
            limit("c", -40, -30),
        ];
        let held = set(&["A", "b", "c"]);
        let jobs = [job("c", "queued")];
        let a = reset_ask(
            &cut,
            &held,
            &set(&["b_ub"]),
            &jobs,
            false,
            now(),
            false,
            &env(),
        );
        assert_eq!(a, None, "nothing is asked, so what is left is lost");
        let cut = [limit("a", -60, -30), limit("d", -50, -30)];
        let a = reset_ask(
            &cut,
            &set(&["A"]),
            &set(&[]),
            &[],
            false,
            now(),
            false,
            &env(),
        )
        .unwrap();
        assert_eq!(a.keys, ["d_ud"]);
        assert_eq!(
            a.left,
            ["title a - open in a terminal; its own claude continues it"]
        );
    }

    #[test]
    fn all_held_asks_nothing_and_left_is_lost() {
        let cut = [limit("a", -60, -30)];
        let a = reset_ask(
            &cut,
            &set(&["a"]),
            &set(&[]),
            &[],
            false,
            now(),
            false,
            &env(),
        );
        assert_eq!(a, None);
    }

    #[test]
    fn a_row_with_no_key_is_skipped() {
        let mut no_id = limit("", -60, -30);
        no_id.limit_uuid = "u".into();
        let mut bad = limit("a b", -60, -30);
        bad.limit_uuid = "u".into();
        let mut no_time = limit("c", -60, -30);
        no_time.limit_uuid.clear();
        no_time.at = None;
        assert_eq!(ask(&[no_id, bad, no_time]), None);
        let mut ticks = limit("c", -60, -30);
        ticks.limit_uuid.clear();
        let want = 621_355_968_000_000_000_i64 + (NOW_MS - min(60)) * 10_000;
        assert_eq!(keys(ask(&[ticks])), [format!("c_{want}")]);
    }

    #[test]
    fn the_items_are_newest_first_and_a_missing_at_last() {
        let mut none = limit("n", -60, -30);
        none.at = None;
        let cut = [
            none,
            limit("a", -90, -30),
            restart("r", -10, "oom"),
            limit("b", -60, -30),
        ];
        assert_eq!(keys(ask(&cut)), ["r_ur", "b_ub", "a_ua", "n_un"]);
    }

    #[test]
    fn resets_at_is_the_latest_reset() {
        let cut = [
            limit("a", -90, -30),
            limit("b", -90, -20),
            restart("r", -10, "oom"),
        ];
        let a = ask(&cut).unwrap();
        assert_eq!(a.resets_at, wall_of_ms(NOW_MS - min(20), env().zone));
        assert_eq!(ask(&[restart("r", -10, "oom")]).unwrap().resets_at, None);
    }

    #[test]
    fn the_cause_is_crash_oom_or_none() {
        let cause = |cs: &[&str]| {
            let cut: Vec<CutOff> = cs
                .iter()
                .enumerate()
                .map(|(i, c)| restart(&format!("r{i}"), -10, c))
                .collect();
            ask(&cut).unwrap().cause
        };
        assert_eq!(cause(&["oom"]), "oom");
        assert_eq!(cause(&["OOM", "oom"]), "oom");
        assert_eq!(cause(&["crash", "crash"]), "crash");
        assert_eq!(cause(&["oom", "crash"]), "crash");
        assert_eq!(cause(&["oom", "other"]), "");
        assert_eq!(cause(&[""]), "");
        // limits alone have no restart, so no cause
        let a = ask(&[limit("a", -60, -30)]).unwrap();
        assert_eq!((a.cause.as_str(), a.restart), ("", 0));
    }

    #[test]
    fn the_header_has_five_titles_of_sixty() {
        let mut cut: Vec<CutOff> = (0..7)
            .map(|i| limit(&format!("c{i}"), -60 - i, -30))
            .collect();
        cut[0].title = "x".repeat(61);
        cut[1].title = String::new();
        let j = ask(&cut).unwrap().to_json(env().zone);
        let titles = j["titles"].as_array().unwrap();
        assert_eq!(titles.len(), 5);
        assert_eq!(titles[0], format!("{}...", "x".repeat(60)));
        assert_eq!(titles[1], "(empty)");
        assert_eq!(j["count"], 7);
    }

    #[test]
    fn the_header_keys_are_in_powershells_order() {
        let j = ask(&[limit("a", -60, -30)]).unwrap().to_json(env().zone);
        let ks: Vec<&str> = j.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            ks,
            [
                "count", "resetsAt", "keys", "restart", "cause", "titles", "left"
            ]
        );
        assert_eq!(j["resetsAt"], NOW_MS - min(30));
    }

    #[test]
    fn the_deadline_is_powershells_where_the_keys_match() {
        let a = ask(&[limit("a", -60, -30)]).unwrap();
        let ps = json!({ "keys": ["a_ua"], "restart": 0, "deadline": 5 });
        assert_eq!(deadline(Some(&ps), Some(&a), Some(9)), Some(5));
        let case = json!({ "keys": ["A_ua"], "restart": 0, "deadline": 5 });
        assert_eq!(deadline(Some(&case), Some(&a), Some(9)), Some(9));
        let none = json!({ "keys": ["a_ua"], "restart": 0 });
        assert_eq!(deadline(Some(&none), Some(&a), Some(9)), None);
        assert_eq!(deadline(None, Some(&a), Some(9)), Some(9));
        assert_eq!(deadline(Some(&ps), None, None), None);
    }
}
