//! `chatq -Every`'s series: [Add-ChatqRepeat](src/commands.ps1) ([add]), the
//! next copy of a repeating job that has ended, over the schedule it is read
//! by ([ConvertFrom-ChatqEvery] in [Every::parse], [Get-ChatqEveryNext] in
//! [Every::next]). Vector: native/vectors/jobs-repeat.json.
//!
//! What differs from PowerShell, on purpose (SPEC 8): a Codex chat the index
//! does not hold is taken from the ended job's own record where PowerShell
//! describes its transcript, and so are an Antigravity chat, or its folder,
//! that agy's summaries do not give ([crate::agysums]) and the info of a Codex
//! chat [codexinfo] leaves undecided.

use crate::autoscan::state::format_time;
use crate::autoscan::{Env, row::row_by_id};
use crate::jobs::{find_exact, get_jobs, set_prop, state_in, update_job};
use crate::jobstore::{Info, Kind, NewJob, NewRow, create_job};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::live::index::index_rows;
use crate::paths::Paths;
use crate::time::{Flavour, Instant, date_of_in, stamp_utc};
use crate::{board, codexinfo, fsx, log, spare};
use chrono::{Datelike, Duration, NaiveDateTime, NaiveTime};
use regex::Regex;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// The states a job of a series still going is in.
const OPEN: &[&str] = &["queued", "running", "needs-input"];

/// `DayOfWeek`'s numbers
const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Slots {
    /// `Minutes`: an interval
    Minutes(i64),
    /// `Days` and `Time`: the listed days' time on the local clock
    Clock(Vec<usize>, NaiveTime),
}

/// `-Every`'s schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Every {
    /// the schedule as stored, normalised
    pub text: String,
    slots: Slots,
}

impl Every {
    /// [ConvertFrom-ChatqEvery](src/commands.ps1): `2h`, `90m` (15 minutes
    /// or more), `daily 09:00`, `weekdays 09:00`, `mon,thu 09:00`,
    /// case-blind. Err is the line it throws.
    pub fn parse(text: &str) -> Result<Every, String> {
        static INTERVAL: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^([0-9]{1,4})\s*(m|h)$").expect("the interval pattern is valid")
        });
        static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^(daily|weekdays|[a-z]{3}(?:\s*,\s*[a-z]{3})*)\s+([0-9]{1,2}):([0-9]{2})$")
                .expect("the clock pattern is valid")
        });
        let refused = || {
            format!(
                "-Every '{text}': use 2h or 90m (15 minutes or more), daily 09:00, weekdays 09:00 or mon,thu 09:00"
            )
        };
        let number = |s: &str| s.parse::<u32>().map_err(|_| refused());
        let s = text.trim().to_lowercase();
        if let Some(m) = INTERVAL.captures(&s) {
            let n = number(&m[1])?;
            let minutes = i64::from(n) * if &m[2] == "h" { 60 } else { 1 };
            if minutes < 15 {
                return Err(format!("-Every '{text}': 15 minutes is the shortest"));
            }
            return Ok(Every {
                text: format!("{n}{}", &m[2]),
                slots: Slots::Minutes(minutes),
            });
        }
        let m = CLOCK.captures(&s).ok_or_else(refused)?;
        let time =
            NaiveTime::from_hms_opt(number(&m[2])?, number(&m[3])?, 0).ok_or_else(refused)?;
        let (days, label) = match &m[1] {
            "daily" => ((0..7).collect(), "daily".to_string()),
            "weekdays" => ((1..6).collect(), "weekdays".to_string()),
            list => {
                let mut days = Vec::new();
                for d in list.split(',') {
                    let day = DAYS.iter().position(|n| *n == d.trim());
                    days.push(day.ok_or_else(refused)?);
                }
                // Monday first, each once
                days.sort_by_key(|d| (d + 6) % 7);
                days.dedup();
                let names: Vec<&str> = days.iter().map(|d| DAYS[*d]).collect();
                let label = names.join(",");
                (days, label)
            }
        };
        Ok(Every {
            text: format!("{label} {}", time.format("%H:%M")),
            slots: Slots::Clock(days, time),
        })
    }

    /// [Get-ChatqEveryNext](src/commands.ps1): the first time the schedule
    /// falls after `after`, both on the local clock: an interval adds its
    /// length, the others take the next listed day's time, so a clock change
    /// moves nothing in the schedule.
    pub fn next(&self, after: NaiveDateTime) -> NaiveDateTime {
        match &self.slots {
            Slots::Minutes(n) => after + Duration::minutes(*n),
            Slots::Clock(days, time) => (0..=7)
                .map(|d| after.date().and_time(*time) + Duration::days(d))
                .find(|at| {
                    *at > after && days.contains(&(at.weekday().num_days_from_sunday() as usize))
                })
                .expect("a listed day falls within a week"),
        }
    }
}

fn text(job: &Value, name: &str) -> String {
    to_ps_string(get(Some(job), name))
}

/// `-like 'cancelled*'`
fn cancelled(s: &str) -> bool {
    s.get(..9).is_some_and(|p| ieq(p, "cancelled"))
}

/// [Find-ChatqSavedPrompt](src/commands.ps1)'s text: the prompt saved under
/// `name` in data/prompts.json, a blank one as if it were not there.
fn saved_prompt(p: &Paths, name: &str, env: &Env) -> Option<String> {
    let store = fsx::read_json(&p.prompts(), env.fl)?;
    store.as_object()?.iter().find_map(|(k, v)| {
        let t = to_ps_string(get(Some(v), "text"));
        (ieq(k, name) && !t.trim().is_empty()).then_some(t)
    })
}

/// The row of a Codex or Antigravity chat the index does not hold, from the
/// ended job, while its transcript is there. A chat the index holds hidden
/// is none.
fn own_row(p: &Paths, job: &Value, env: &Env) -> Option<NewRow> {
    let (provider, id, path) = (
        text(job, "provider"),
        text(job, "sessionId"),
        text(job, "path"),
    );
    let known = ["codex", "antigravity", "copilotcli"]
        .iter()
        .any(|p| ieq(&provider, p));
    if !known
        || id.is_empty()
        || !Path::new(&path).is_file()
        || index_rows(p, env.fl)
            .iter()
            .any(|r| ieq(&r.id, &id) && ieq(&r.provider, &provider))
    {
        return None;
    }
    Some(NewRow {
        provider,
        id,
        title: text(job, "title"),
        titled: String::new(),
        group: text(job, "group"),
        path,
        when: date_of_in(get(Some(job), "chatWhen"), env.fl, env.zone),
    })
}

/// [Get-ChatqJobInfo](src/commands.ps1), with the ended job's own record
/// where Rust does not read what PowerShell would.
fn info(p: &Paths, row: &NewRow, job: &Value, env: &Env) -> Result<Info, String> {
    if let Some(read) = codexinfo::chat_info(p, row, env) {
        return read;
    }
    let some = |name: &str| Some(text(job, name)).filter(|t| !t.is_empty());
    let agy = ieq(&row.provider, "antigravity");
    let copilot = ieq(&row.provider, "copilotcli");
    let cwd = some("cwd").ok_or_else(|| {
        let who = if agy {
            "Antigravity"
        } else if copilot {
            "Copilot CLI"
        } else {
            "Codex"
        };
        format!("can't tell which folder this {who} chat ran in")
    })?;
    if agy || copilot {
        return Ok(Info {
            cwd,
            mode: some("modeAtQueue")
                .filter(|_| copilot)
                .or_else(|| Some("default".into())),
            model: some("model"),
            ..Info::default()
        });
    }
    Ok(Info {
        cwd,
        mode: some("modeAtQueue"),
        model: some("model"),
        sandbox: some("sandbox"),
        network: truthy(get(Some(job), "network")),
        effort: some("effortAtQueue"),
        sandbox_unknown: some("sandboxUnknown"),
    })
}

/// [Add-ChatqRepeat](src/commands.ps1): `job`, as its file holds it, has
/// ended for `why`. One with an `every` that is `done` or `failed` has its
/// next copy queued: the same chat, the prompt as its file reads now (or the
/// saved prompt its `use` names, while it is there), mode, model and config
/// dir, for the schedule's next time after now, or after the job's own
/// `notBefore` when that is later. None for a cancelled one, nor while a copy
/// of the series is open. The ended job keeps the copy's id (`repeatNext`).
/// What came of it is a line in jobs.log; it never fails the caller.
pub fn add(p: &Paths, job: &Value, why: &str, env: &Env, now: Instant) {
    let every = text(job, "every");
    if every.is_empty() || !state_in(job, &["done", "failed"]) {
        return;
    }
    if cancelled(why) || cancelled(&to_ps_string(get(get(Some(job), "result"), "reason"))) {
        return;
    }
    let jobs = get_jobs(&p.queue_dir(), env.fl, env.zone);
    let prior = text(job, "repeatNext");
    if !prior.is_empty() && find_exact(&jobs, &prior).is_some_and(|j| state_in(j, OPEN)) {
        return;
    }
    // an older run of the series, run again by chatqrun after a newer copy
    // was made, has no repeatNext of its own: an open job of the same chat
    // and schedule is that series still going
    let same = |j: &Value, name: &str| ieq(&text(j, name), &text(job, name));
    if jobs.iter().any(|j| {
        !same(j, "id")
            && state_in(j, OPEN)
            && same(j, "sessionId")
            && same(j, "provider")
            && same(j, "every")
    }) {
        return;
    }
    let came = queue_next(p, job, &every, env, now).unwrap_or_else(|e| format!("not queued - {e}"));
    let line = format!(
        "#{} repeats: {came} {DOT} {}",
        text(job, "seq"),
        text(job, "title")
    );
    // best effort, as Write-ChatqJobLog is
    let _ = log::add_log_line_in(&p.log_dir(), "jobs.log", &line, now, env.zone);
}

/// `data/native/repeat-<id>.json`
fn owed_file(p: &Paths, id: &str) -> PathBuf {
    p.native_file(&format!("repeat-{id}.json"))
}

/// The end of the repeating `job` is about to be written for `why`: noted
/// until [add] has looked at it ([settled]), so that a chatqd that dies in
/// between leaves the copy to the next watcher's start ([owed]). `next` is
/// the job's `repeatNext` before that. Best effort: with no note the end is
/// written all the same.
pub fn owe(p: &Paths, job: &Value, why: &str) {
    if !text(job, "every").is_empty() {
        let id = text(job, "id");
        let note = serde_json::json!({"id": id, "why": why, "next": text(job, "repeatNext")});
        let _ = fsx::save_text(&owed_file(p, &id), &note.to_string());
    }
}

/// The next copy of the job `id` was seen to, or none is due.
pub fn settled(p: &Paths, id: &str) {
    let _ = fs::remove_file(owed_file(p, id));
}

/// An end a chatqd that died left noted ([owe]).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Owed {
    pub id: String,
    pub why: String,
    next: String,
}

impl Owed {
    /// Whether `job`'s copy is still to make. One whose `repeatNext` has
    /// changed since the note had it made after all, and that copy may have
    /// been removed since to end the series.
    pub fn due(&self, job: &Value) -> bool {
        text(job, "repeatNext") == self.next
    }
}

/// The ends a chatqd that died left noted. [Add-ChatqRepeatOwed]
/// (src/commands.ps1) reads the same files.
pub fn owed(p: &Paths, fl: Flavour) -> Vec<Owed> {
    let mut left: Vec<Owed> = fs::read_dir(p.native_file(""))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_prefix("repeat-")?.strip_suffix(".json")?;
            let note = fsx::read_json(&e.path(), fl).unwrap_or_default();
            Some(Owed {
                id: id.to_string(),
                why: text(&note, "why"),
                next: text(&note, "next"),
            })
        })
        .collect();
    left.sort();
    left
}

/// [add]'s copy, made and saved on `job`: what the jobs.log line says of it.
fn queue_next(
    p: &Paths,
    job: &Value,
    every: &str,
    env: &Env,
    now: Instant,
) -> Result<String, String> {
    const GONE: &str = "its chat or its prompt is gone";
    let every = Every::parse(every)?;
    let (id, seq, uses) = (text(job, "id"), text(job, "seq"), text(job, "use"));
    let row = row_by_id(
        p,
        env,
        &text(job, "sessionId"),
        &text(job, "provider"),
        &text(job, "path"),
        &text(job, "cwd"),
    )
    .or_else(|| own_row(p, job, env))
    .ok_or(GONE)?;
    let saved = if uses.is_empty() {
        None
    } else {
        saved_prompt(p, &uses, env)
    };
    let prompt = match saved {
        Some(t) => t,
        None => board::read_prompt(&p.queue, job)
            .map_err(|e| e.to_string())?
            .filter(|t| !t.is_empty())
            .ok_or(GONE)?,
    };
    let wall = env.zone.wall(now);
    let at = |name: &str| date_of_in(get(Some(job), name), env.fl, env.zone);
    // run early from the console's When ([crate::jobedit::set_when]): a
    // schedule by the clock counts from the slot it left, or that slot sends
    // it again; an interval counts from now
    let slot = match every.slots {
        Slots::Minutes(_) => None,
        Slots::Clock(..) => at("repeatFrom"),
    };
    let from = [at("notBefore"), slot]
        .into_iter()
        .flatten()
        .map(|t| env.zone.wall(t))
        .fold(wall, NaiveDateTime::max);
    let next = every.next(from);
    let mut set = vec![(
        "notBefore".to_string(),
        Value::from(stamp_utc(env.zone.instant_of(&next))),
    )];
    let typed = text(job, "typed");
    if !typed.is_empty() {
        set.push(("typed".into(), typed.into()));
    }
    set.push(("every".into(), every.text.clone().into()));
    if !uses.is_empty() {
        set.push(("use".into(), uses.into()));
    }
    // a series for spare quota stays one (chatq -WhenSpare)
    if let Some(n) = spare::minutes_of(job) {
        set.push(("whenSpare".into(), n.into()));
    }
    let made = create_job(
        p,
        &NewJob {
            row: &row,
            info: &info(p, &row, job, env)?,
            kind: Kind::Prompt,
            prompt: &prompt,
            rule: "repeat",
            no_links: false,
            set,
            log_note: Some(&format!("repeat of #{seq}")),
            home: Some(&text(job, "home")),
            mode: Some(&text(job, "mode")),
            model: Some(&text(job, "runModel")),
        },
        env.fl,
        env.zone,
        now,
    )?;
    update_job(p, &id, env.fl, |j| {
        set_prop(j, "repeatNext", Value::from(made.id.clone()));
        true
    })
    .map_err(|e| e.to_string())?;
    Ok(format!(
        "queued #{} for {}",
        made.seq,
        format_time(next, wall)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tests/sections/watcher.ps1 "recurring jobs" holds PowerShell to the
    /// same grammar.
    #[test]
    fn the_grammar_is_chatq_everys() {
        for (given, want) in [
            ("2h", "2h"),
            ("90M", "90m"),
            (" 15m ", "15m"),
            ("02h", "2h"),
            ("DAILY 9:05", "daily 09:05"),
            ("Weekdays 09:00", "weekdays 09:00"),
            ("thu,MON 09:00", "mon,thu 09:00"),
            ("sat 23:59", "sat 23:59"),
            ("mon, mon ,fri 00:00", "mon,fri 00:00"),
            ("sun,mon 08:00", "mon,sun 08:00"),
        ] {
            assert_eq!(Every::parse(given).map(|e| e.text), Ok(want.into()));
        }
        for bad in [
            "",
            "hourly",
            "2d",
            "2.5h",
            "daily",
            "daily 24:00",
            "daily 09:60",
            "monday 09:00",
            "foo 09:00",
            "mon,xyz 09:00",
            "09:00",
            "every 2h",
        ] {
            let e = Every::parse(bad).expect_err(bad);
            assert!(e.starts_with(&format!("-Every '{bad}': use 2h or 90m")));
        }
        for short in ["10m", "14m", "0h"] {
            assert_eq!(
                Every::parse(short),
                Err(format!("-Every '{short}': 15 minutes is the shortest"))
            );
        }
    }

    #[test]
    fn the_next_time_is_the_first_after() {
        let at = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").expect(s);
        // a Friday
        for (every, after, want) in [
            ("2h", "2026-12-04 10:00", "2026-12-04 12:00"),
            ("daily 11:30", "2026-12-04 10:00", "2026-12-04 11:30"),
            ("daily 10:00", "2026-12-04 10:00", "2026-12-05 10:00"),
            ("weekdays 09:00", "2026-12-04 10:00", "2026-12-07 09:00"),
            ("mon,thu 09:00", "2026-12-07 10:00", "2026-12-10 09:00"),
            ("fri 09:00", "2026-12-04 10:00", "2026-12-11 09:00"),
        ] {
            let e = Every::parse(every).expect(every);
            assert_eq!(e.next(at(after)), at(want), "{every}");
        }
    }

    /// The vector leaves these out: PowerShell describes the transcript.
    #[test]
    fn a_codex_or_antigravity_chat_the_index_lost_is_the_jobs_own() {
        let root = std::env::temp_dir().join(format!("chatq-repeat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).expect("a data folder");
        let p = Paths::new(root.to_str().expect("a UTF-8 path"));
        let file = root.join("rollout.jsonl");
        std::fs::write(&file, "{}\n").expect("a transcript");
        let env = Env {
            fl: crate::time::Flavour::Core,
            zone: crate::time::Zone::Local,
            claude_home: root.join("claude"),
        };
        let job = |provider: &str, path: &Path| {
            serde_json::json!({
                "provider": provider, "sessionId": "c-1", "title": "T", "group": "g",
                "path": path, "chatWhen": "2026-10-19T11:00:00Z",
            })
        };
        for provider in ["codex", "antigravity"] {
            let row = own_row(&p, &job(provider, &file), &env).expect(provider);
            assert_eq!((row.id.as_str(), row.title.as_str()), ("c-1", "T"));
            assert!(row.when.is_some());
            let gone = root.join("gone.jsonl");
            assert!(own_row(&p, &job(provider, &gone), &env).is_none());
        }
        // a Claude chat is looked for, never taken from the job
        assert!(own_row(&p, &job("claude", &file), &env).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_end_is_owed_its_copy_until_settled() {
        let root = std::env::temp_dir().join(format!("chatq-owed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let p = Paths::new(root.to_str().expect("a UTF-8 path"));
        std::fs::create_dir_all(p.native_file("")).expect("a data folder");
        let fl = Flavour::Core;
        assert!(owed(&p, fl).is_empty());
        owe(&p, &serde_json::json!({"id": "once"}), "finished");
        let mut job = serde_json::json!({"id": "j-1", "every": "2h", "repeatNext": "j-0"});
        owe(&p, &job, "finished");
        let left = owed(&p, fl);
        assert_eq!(left.len(), 1);
        assert_eq!((&*left[0].id, &*left[0].why), ("j-1", "finished"));
        // run again after its first copy ended: that copy is not this end's
        assert!(left[0].due(&job));
        job["repeatNext"] = "j-2".into();
        assert!(!left[0].due(&job), "made after all");
        settled(&p, "j-1");
        assert!(owed(&p, fl).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cancelled_end_is_told_by_its_first_word() {
        assert!(cancelled("cancelled"));
        assert!(cancelled("Cancelled - its watcher was already gone"));
        assert!(!cancelled("cancel"));
        assert!(!cancelled("was cancelled"));
        assert!(!cancelled("\u{AC00}\u{AC00}\u{AC00}\u{AC00}"));
    }
}
