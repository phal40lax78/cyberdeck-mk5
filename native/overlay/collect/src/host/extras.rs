//! The phone extras in the Rust host (SPEC 3.10 "The phone"): the usage
//! heads-ups, the tasks' alerts and the held summary's kick
//! (done on the act lane, [super::act::extras_job],
//! [crate::phonesteps::extras]). They are looked at once a minute ([EVERY]),
//! as the held kick is, and a job starts only when one of them has something
//! to do ([Extras::due]), on config.json as the live alerts read it:
//! - usage: a heads-up the usage alerts
//!   would weigh - `usage.alerts` not off, a Claude, Codex or Antigravity window
//!   it counts at or past a threshold of `usage.at`
//!   (read as the usage thresholds) - whose key
//!   (the window, its reset and the highest threshold crossed) no step has
//!   weighed yet, as `$Ctx.UsageSeen` keeps them; the step's own dedupe,
//!   data/usage-alerts.json under its lock, says whether it goes;
//! - held: the held kick's gates -
//!   `data/held.jsonl` there or a `held-*.sending` past 10 minutes
//!   (a held summary waiting), outside quiet hours, the outbox's sender not
//!   holding `data/outbox.lock`;
//! - tasks: a VS Code task's alert waiting
//!   (the task alerts) - a `*.json` in
//!   `data/task-alerts`, which the extension leaves for each task that
//!   ended and the step takes (and sends or drops). A file the extension
//!   wrote before the overlay was restarted (Try) waits there: the first
//!   look after the host starts finds it.
//!
//! Deliberate differences: a heads-up waits up to a minute more; its keys
//! are weighed once the step answers, so one that failed, was killed or
//! was dropped is tried again a minute on, but one whose dedupe could not
//! take its lock is not, where PowerShell tries again at the next pass.

use crate::paths::OverlayPaths;
use chatq_core::gates::unroll;
use chatq_core::json::{get, ieq, to_ps_string, truthy};
pub use chatq_core::phonesetup::thresholds;
use chatq_core::time::{Instant as Wall, Zone};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// How often the extras are looked at: the held kick's minute.
pub const EVERY: Duration = Duration::from_secs(60);

/// When the extras were last looked at, and the heads-ups' keys a step
/// has weighed (`$Ctx.UsageSeen`).
#[derive(Default)]
pub struct Extras {
    at: Option<Instant>,
    seen: HashSet<String>,
}

impl Extras {
    /// A `phone-extras` step due at `now`, with the heads-ups' keys it is
    /// to weigh: a minute since the last look, and a heads-up not weighed
    /// yet or something held to kick. `usage` is the snapshot's
    /// header.usage, `config` config.json as the live alerts read it,
    /// `now_ms` the wall clock in epoch ms, `wall` and `zone` the clock
    /// quiet hours are read on.
    #[allow(clippy::too_many_arguments)]
    pub fn due(
        &mut self,
        now: Instant,
        usage: Option<&Value>,
        config: &Value,
        paths: &OverlayPaths,
        now_ms: i64,
        wall: Wall,
        zone: Zone,
    ) -> Option<Vec<String>> {
        if self.at.is_some_and(|a| now.duration_since(a) < EVERY) {
            return None;
        }
        self.at = Some(now);
        let keys: Vec<String> = heads_ups(usage, config, now_ms)
            .into_iter()
            .filter(|k| !self.seen.contains(k))
            .collect();
        let held = || {
            chatq_core::gates::held_summary_due_quiet(
                &paths.core,
                config,
                None,
                SystemTime::now(),
                wall,
                wall,
                zone,
            ) && !chatq_core::fsx::lock_held(&paths.data().join("outbox.lock"))
        };
        (!keys.is_empty() || held() || task_waiting(&paths.task_alerts())).then_some(keys)
    }

    /// A step that answered: its keys weighed, not given to a step again,
    /// as the usage alerts mark `$Ctx.UsageSeen`.
    pub fn weighed(&mut self, keys: &[String]) {
        self.seen.extend(keys.iter().cloned());
    }
}

/// A VS Code task's alert waiting: a `*.json` in data/task-alerts, which the
/// extension writes whole - a `.tmp` is not one. Any error is none: the folder
/// is not there until a task has ended.
fn task_waiting(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|rd| {
        rd.flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".json"))
    })
}

/// One window the usage alerts would weigh: its figure, and the
/// thresholds of `usage.at` it is at or past, ascending and never empty.
pub struct Weighed {
    pub provider: String,
    pub label: String,
    pub percent: i64,
    /// `resetsAt`, epoch ms
    pub resets_at: Option<f64>,
    pub crossed: Vec<i64>,
}

impl Weighed {
    /// What names one window in a key: the reset's minute, `x` with none.
    pub fn reset_key(&self) -> String {
        self.resets_at.map_or_else(
            || "x".to_string(),
            |r| ((r / 60000.0).floor() as i64).to_string(),
        )
    }
}

/// The windows a heads-up is weighed for, the one reading of the snapshot's
/// usage that the look ([Extras::due]) and the act
/// ([crate::phonesteps::extras]) share. None with the heads-ups off.
pub fn weigh(usage: Option<&Value>, config: &Value, now_ms: i64) -> Vec<Weighed> {
    let block = unroll(get(Some(config), "usage"));
    let off = get(block, "alerts") == Some(&Value::Bool(false));
    let Some(list) = usage.and_then(Value::as_array).filter(|_| !off) else {
        return Vec::new();
    };
    let at = thresholds(config);
    let mut out = Vec::new();
    for u in list {
        let prov = to_ps_string(get(Some(u), "provider"));
        // -notin, case-blind
        if !["claude", "codex", "antigravity"]
            .iter()
            .any(|p| ieq(&prov, p))
        {
            continue;
        }
        if truthy(get(Some(u), "stale")) {
            continue;
        }
        let when = get(Some(u), "at").and_then(Value::as_f64);
        if !when.is_some_and(|a| a != 0.0 && (now_ms as f64 - a) <= 30.0 * 60000.0) {
            continue;
        }
        for w in get(Some(u), "windows")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let label = to_ps_string(get(Some(w), "label"));
            let l = label.to_ascii_lowercase();
            let ok = l == "5h" || l == "week" || (l.len() > 5 && l.ends_with(" week"));
            if !ok || truthy(get(Some(w), "limited")) {
                continue;
            }
            // [int], to even
            let p = get(Some(w), "percent")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .round_ties_even();
            if p >= 100.0 {
                continue;
            }
            let crossed: Vec<i64> = at.iter().copied().filter(|t| p >= *t as f64).collect();
            if crossed.is_empty() {
                continue;
            }
            out.push(Weighed {
                provider: prov.clone(),
                label,
                percent: p as i64,
                resets_at: get(Some(w), "resetsAt")
                    .and_then(Value::as_f64)
                    .filter(|r| *r != 0.0),
                crossed,
            });
        }
    }
    out
}

/// Each of [weigh]'s windows by the key [Extras::due] remembers it under:
/// provider, label, the highest threshold crossed and the reset's minute.
fn heads_ups(usage: Option<&Value>, config: &Value, now_ms: i64) -> Vec<String> {
    weigh(usage, config, now_ms)
        .iter()
        .map(|w| {
            let top = w.crossed.last().copied().unwrap_or(0);
            format!("{}|{}|{top}|{}", w.provider, w.label, w.reset_key())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn paths(name: &str) -> OverlayPaths {
        let d = super::super::test_data().join("collect-extras").join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        OverlayPaths::from_data(d.join("data").to_str().unwrap())
    }

    fn usage(p: f64, at: i64) -> Value {
        json!([{ "provider": "Claude", "stale": false, "at": at,
            "windows": [{ "label": "5h", "percent": p, "resetsAt": 9_000_000, "limited": false }] }])
    }

    fn wall() -> Wall {
        chrono::Utc::now()
    }

    #[test]
    fn thresholds_are_read_as_powershell_reads_them() {
        for (at, want) in [
            (json!(null), vec![90]),
            (json!(75), vec![75]),
            (json!("95, 80"), vec![80, 95]),
            (json!([95, 60, 95]), vec![60, 95]),
            (json!("1,2,3,4"), vec![90]),
            (json!(100), vec![90]),
            (json!("x"), vec![90]),
            (json!(90.5), vec![90]),
        ] {
            assert_eq!(thresholds(&json!({ "usage": { "at": at } })), want, "{at}");
        }
    }

    #[test]
    fn a_heads_up_not_weighed_is_due_a_minute_on_until_a_step_answers() {
        let p = paths("usage");
        let mut x = Extras::default();
        let t0 = Instant::now();
        let now = 10_000_000_i64;
        let cfg = json!({});
        let z = Zone::Local;
        // under 90: nothing to look at
        assert_eq!(
            x.due(t0, Some(&usage(50.0, now)), &cfg, &p, now, wall(), z),
            None
        );
        let t1 = t0 + EVERY;
        let k = vec!["Claude|5h|90|150".to_string()];
        assert_eq!(
            x.due(t1, Some(&usage(91.0, now)), &cfg, &p, now, wall(), z),
            Some(k.clone())
        );
        // within the minute: not again
        let soon = t1 + Duration::from_secs(5);
        assert_eq!(
            x.due(soon, Some(&usage(93.0, now)), &cfg, &p, now, wall(), z),
            None
        );
        // no answer yet: again a minute on; weighed, a figure that moves
        // within the threshold is nothing more
        let t2 = t1 + EVERY;
        assert_eq!(
            x.due(t2, Some(&usage(93.0, now)), &cfg, &p, now, wall(), z),
            Some(k.clone())
        );
        x.weighed(&k);
        let t3 = t2 + EVERY;
        assert_eq!(
            x.due(t3, Some(&usage(97.0, now)), &cfg, &p, now, wall(), z),
            None
        );
        // a threshold added under the window's figure: its own key
        let more = json!({ "usage": { "at": "90,95" } });
        let t4 = t3 + EVERY;
        assert_eq!(
            x.due(t4, Some(&usage(97.0, now)), &more, &p, now, wall(), z),
            Some(vec!["Claude|5h|95|150".to_string()])
        );
        // a user's own threshold under 90
        let low = json!({ "usage": { "at": [75] } });
        assert_eq!(
            heads_ups(Some(&usage(80.0, now)), &low, now),
            ["Claude|5h|75|150"]
        );
        // [int] to even: 89.5 is 90, 90.5 is 90, 99.5 is 100 (none)
        assert_eq!(heads_ups(Some(&usage(89.5, now)), &cfg, now).len(), 1);
        assert!(heads_ups(Some(&usage(88.5, now)), &cfg, now).is_empty());
        assert!(heads_ups(Some(&usage(99.5, now)), &cfg, now).is_empty());
        // off, stale, old, limited or another provider: nothing
        let off = json!({ "usage": { "alerts": false } });
        assert!(heads_ups(Some(&usage(95.0, now)), &off, now).is_empty());
        assert!(heads_ups(Some(&usage(95.0, now - 31 * 60000)), &cfg, now).is_empty());
        let mut u = usage(95.0, now);
        u[0]["windows"][0]["limited"] = json!(true);
        assert!(heads_ups(Some(&u), &cfg, now).is_empty());
        let mut u = usage(95.0, now);
        u[0]["provider"] = json!("Copilot");
        assert!(heads_ups(Some(&u), &cfg, now).is_empty());
        let mut u = usage(95.0, now);
        u[0]["provider"] = json!("Antigravity");
        u[0]["windows"][0]["label"] = json!("week");
        assert_eq!(heads_ups(Some(&u), &cfg, now), ["Antigravity|week|90|150"]);
        let mut u = usage(95.0, now);
        u[0]["windows"][0]["label"] = json!("Opus week");
        u[0]["windows"][0]["resetsAt"] = Value::Null;
        assert_eq!(heads_ups(Some(&u), &cfg, now), ["Claude|Opus week|90|x"]);
    }

    #[test]
    fn something_held_is_due_each_minute_but_in_quiet_hours_or_while_sending() {
        let p = paths("held");
        let mut x = Extras::default();
        let t0 = Instant::now();
        let z = Zone::Local;
        let cfg = json!({});
        assert_eq!(x.due(t0, None, &cfg, &p, 0, wall(), z), None);
        std::fs::write(p.data().join("held.jsonl"), "{}\n").unwrap();
        let t1 = t0 + Duration::from_secs(30);
        assert_eq!(x.due(t1, None, &cfg, &p, 0, wall(), z), None);
        assert_eq!(
            x.due(t0 + EVERY, None, &cfg, &p, 0, wall(), z),
            Some(Vec::new())
        );
        assert_eq!(
            x.due(t0 + EVERY * 2, None, &cfg, &p, 0, wall(), z),
            Some(Vec::new())
        );
        // quiet hours round the clock but a minute: none
        let now = chrono::Local::now();
        let to = (now + chrono::Duration::minutes(2))
            .format("%H:%M")
            .to_string();
        let from = (now + chrono::Duration::minutes(1))
            .format("%H:%M")
            .to_string();
        let quiet = json!({ "quietHours": { "from": from, "to": to } });
        let t3 = t0 + EVERY * 3;
        assert_eq!(x.due(t3, None, &quiet, &p, 0, wall(), z), Some(Vec::new()));
        let quiet = json!({ "quietHours": { "from": to, "to": from } });
        assert_eq!(x.due(t3 + EVERY, None, &quiet, &p, 0, wall(), z), None);
        // the sender holding its lock: none
        std::fs::write(p.data().join("outbox.lock"), "").unwrap();
        let held = chatq_core::fsx::try_lock(&p.data().join("outbox.lock")).unwrap();
        assert_eq!(x.due(t3 + EVERY * 2, None, &cfg, &p, 0, wall(), z), None);
        drop(held);
        assert_eq!(
            x.due(t3 + EVERY * 3, None, &cfg, &p, 0, wall(), z),
            Some(Vec::new())
        );
    }

    #[test]
    fn a_task_file_waiting_makes_the_extras_due() {
        let p = paths("task-due");
        let mut x = Extras::default();
        let t0 = Instant::now();
        let z = Zone::Local;
        let cfg = json!({});
        // no folder, an empty one: nothing
        assert_eq!(x.due(t0, None, &cfg, &p, 0, wall(), z), None);
        std::fs::create_dir_all(p.task_alerts()).unwrap();
        assert_eq!(x.due(t0 + EVERY, None, &cfg, &p, 0, wall(), z), None);
        // a file the extension left, as it names them: due, with no keys
        std::fs::write(p.task_alerts().join("1765987200000-4312-3.json"), "{}").unwrap();
        assert_eq!(
            x.due(t0 + EVERY * 2, None, &cfg, &p, 0, wall(), z),
            Some(Vec::new())
        );
        // a step that did not take it: due again a minute on
        assert_eq!(
            x.due(t0 + EVERY * 3, None, &cfg, &p, 0, wall(), z),
            Some(Vec::new())
        );
        // taken: nothing more
        std::fs::remove_file(p.task_alerts().join("1765987200000-4312-3.json")).unwrap();
        assert_eq!(x.due(t0 + EVERY * 4, None, &cfg, &p, 0, wall(), z), None);
    }

    #[test]
    fn a_task_file_waits_the_minute_like_the_rest() {
        let p = paths("task-minute");
        let mut x = Extras::default();
        let t0 = Instant::now();
        let z = Zone::Local;
        let cfg = json!({});
        std::fs::create_dir_all(p.task_alerts()).unwrap();
        // the first look after the host starts: a file that waited through
        // the overlay's restart goes at once
        std::fs::write(p.task_alerts().join("1765987200000-4312-1.json"), "{}").unwrap();
        assert_eq!(x.due(t0, None, &cfg, &p, 0, wall(), z), Some(Vec::new()));
        // a second file within the minute waits for it
        std::fs::write(p.task_alerts().join("1765987200000-4312-2.json"), "{}").unwrap();
        assert_eq!(
            x.due(t0 + Duration::from_secs(30), None, &cfg, &p, 0, wall(), z),
            None
        );
        assert_eq!(
            x.due(t0 + EVERY, None, &cfg, &p, 0, wall(), z),
            Some(Vec::new())
        );
    }

    #[test]
    fn a_tmp_task_file_is_not_due() {
        let p = paths("task-tmp");
        let mut x = Extras::default();
        let t0 = Instant::now();
        let cfg = json!({});
        std::fs::create_dir_all(p.task_alerts()).unwrap();
        std::fs::write(p.task_alerts().join("1765987200000-4312-1.json.tmp"), "{").unwrap();
        std::fs::write(p.task_alerts().join("notes.txt"), "x").unwrap();
        assert_eq!(x.due(t0, None, &cfg, &p, 0, wall(), Zone::Local), None);
        assert!(!task_waiting(&p.task_alerts()));
        assert!(!task_waiting(&p.data().join("not-there")));
    }

    /// What a step has weighed is not given to a step again - so the step's
    /// lock is not asked for - till the window is a new one.
    #[test]
    fn a_figure_that_stays_over_is_no_step_again_and_a_new_window_is() {
        let p = paths("stays-over");
        let mut x = Extras::default();
        let t0 = Instant::now();
        let now = 10_000_000_i64;
        let cfg = json!({});
        let z = Zone::Local;
        let u = usage(91.0, now);
        let keys = x
            .due(t0, Some(&u), &cfg, &p, now, wall(), z)
            .expect("a step");
        x.weighed(&keys);
        assert_eq!(x.due(t0 + EVERY, Some(&u), &cfg, &p, now, wall(), z), None);
        let mut next = u.clone();
        next[0]["windows"][0]["resetsAt"] = json!(18_000_000);
        assert!(
            x.due(t0 + EVERY * 2, Some(&next), &cfg, &p, now, wall(), z)
                .is_some()
        );
    }
}
