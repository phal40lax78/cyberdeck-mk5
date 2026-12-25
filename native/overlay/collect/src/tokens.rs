//! The token and cost facts of `header.tokens`: the turns of the last 14
//! days summed by period ([summary]) and the transcripts they come from kept
//! between sums, each read again only when it changed ([Cache], [sum]). The
//! Rust host alone writes the key; the thread that calls [sum] is
//! [crate::host::tokens]. No PowerShell original: new, unit-tested below
//! only.
//!
//! ```text
//! header.tokens = {
//!   at, priced, skipped, unpriced,
//!   today, week, lastWeek      each { tokens, turns, cost, saved },
//!   hour, project, model
//! }
//! ```
//!
//! `tokens` is input + output + cache write + cache read (the cache write
//! already holds its 1-hour part). `cost` and `saved` are the sums of
//! [Table::cost] and [Table::cache_saving] over the period's turns, null
//! when any turn of the period has no price or the table could not be read:
//! a part sum is never shown. The periods are the local day of now
//! (`today`), `now - 7 days < at <= now` (`week`) and
//! `now - 14 days < at <= now - 7 days` (`lastWeek`).

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::usagehist::{FileTurns, Query, Turn, count, file_turns, window_files};
use chatq_core::usageprice::Table;
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

const DAY_MS: i64 = 86_400_000;

/// The most models `unpriced` names.
const UNPRICED_MAX: usize = 5;

/// One period's sums: `cost` and `saved` are None from the first turn that
/// has no price.
struct Period {
    tokens: i64,
    turns: i64,
    cost: Option<f64>,
    saved: Option<f64>,
}

impl Period {
    /// Nothing summed yet: the cost and the saving are 0 where there is a
    /// table to price by, and unknown where there is none.
    fn new(table: Option<&Table>) -> Period {
        Period {
            tokens: 0,
            turns: 0,
            cost: table.map(|_| 0.0),
            saved: table.map(|_| 0.0),
        }
    }

    fn add(&mut self, t: &Turn, table: Option<&Table>) {
        self.tokens = self.tokens.saturating_add(tokens_of(t));
        self.turns += 1;
        self.cost = self.cost.and_then(|c| Some(c + table?.cost(t)?));
        self.saved = self.saved.and_then(|c| Some(c + table?.cache_saving(t)?));
    }

    fn to_json(&self) -> Value {
        json!({
            "tokens": self.tokens, "turns": self.turns,
            "cost": self.cost, "saved": self.saved,
        })
    }
}

/// A turn's tokens: input, output, cache write and cache read.
fn tokens_of(t: &Turn) -> i64 {
    t.input
        .saturating_add(t.output)
        .saturating_add(t.cache_write)
        .saturating_add(t.cache_read)
}

/// `a` before `b` as an ordinal comparison (UTF-16 code units, as .NET's
/// `StringComparison.Ordinal`).
fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// The name holding the most tokens, a tie going to the name first in
/// ordinal order, with its share of `total` rounded to a whole percent (0
/// where there are no tokens to share); null where there is no name.
fn top(by: &HashMap<&str, i64>, total: i64) -> Value {
    let best = by
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| ordinal(b.0, a.0)));
    let Some((name, tokens)) = best else {
        return Value::Null;
    };
    let share = if total > 0 {
        // half up, in integers: the sums can be too big for a float's units
        ((200 * i128::from(*tokens) + i128::from(total)) / (2 * i128::from(total))) as i64
    } else {
        0
    };
    json!({ "name": name, "share": share.clamp(0, 100) })
}

/// The value of `header.tokens` from `turns` (each counted once, as
/// [count] returns them), `skipped` the turns left out for a figure that is
/// no number, `table` the prices (None where `data/prices.json` could not be
/// read: no cost or saving then), `now_ms` the sum's clock (epoch ms),
/// `today` the local day of it and `done_ms` when the sum finished. New.
pub fn summary(
    turns: &[Turn],
    skipped: i64,
    table: Option<&Table>,
    now_ms: i64,
    today: NaiveDate,
    done_ms: i64,
) -> Value {
    let (mut day, mut week, mut last) =
        (Period::new(table), Period::new(table), Period::new(table));
    let mut hours = [0i64; 24];
    let mut projects: HashMap<&str, i64> = HashMap::new();
    let mut models: HashMap<&str, i64> = HashMap::new();
    let mut week_total = 0i64;
    // the models met in the three periods that have no price row; a turn
    // with no model id has nothing to name
    let mut unpriced: BTreeSet<&str> = BTreeSet::new();
    for t in turns {
        let in_today = t.day == today;
        let in_week = t.at_ms > now_ms - 7 * DAY_MS && t.at_ms <= now_ms;
        let in_last = t.at_ms > now_ms - 14 * DAY_MS && t.at_ms <= now_ms - 7 * DAY_MS;
        if in_today {
            day.add(t, table);
        }
        if in_week {
            week.add(t, table);
            let n = tokens_of(t);
            week_total = week_total.saturating_add(n);
            if let Some(h) = hours.get_mut(t.hour as usize) {
                *h = h.saturating_add(n);
            }
            let p = projects.entry(t.project.as_str()).or_insert(0);
            *p = p.saturating_add(n);
            // a turn with no model id has no model to name
            if !t.model.is_empty() {
                let m = models.entry(t.model.as_str()).or_insert(0);
                *m = m.saturating_add(n);
            }
        }
        if in_last {
            last.add(t, table);
        }
        if (in_today || in_week || in_last)
            && !t.model.is_empty()
            && table.is_some_and(|tb| tb.cost(t).is_none())
        {
            unpriced.insert(t.model.as_str());
        }
    }
    // the earlier hour wins a tie: only a larger sum takes the place
    let hour = (week.turns > 0).then(|| {
        let mut best = 0;
        for (h, n) in hours.iter().enumerate() {
            if *n > hours[best] {
                best = h;
            }
        }
        best
    });
    json!({
        "at": done_ms,
        "priced": table.map(|t| t.read.as_str()),
        "skipped": skipped,
        "unpriced": unpriced.into_iter().take(UNPRICED_MAX).collect::<Vec<_>>(),
        "today": day.to_json(),
        "week": week.to_json(),
        "lastWeek": last.to_json(),
        "hour": hour,
        "project": top(&projects, week_total),
        "model": top(&models, week_total),
    })
}

/// The transcripts [sum] has read: path to the last write and length it
/// was read at and what it held. A file is read again only when either
/// differs from what a window listing says now.
#[derive(Default)]
pub struct Cache {
    files: HashMap<PathBuf, (i64, u64, FileTurns)>,
    /// How many files [sum] has read in all: for a test to see which it
    /// read again.
    pub reads: usize,
}

impl Cache {
    /// The files held.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// One sum of the last 14 days of the transcripts under `root` (Claude's
/// projects folder), priced by the table in `data` (the data folder), at
/// `now` in `zone`, `cache` holding what earlier sums read. Only a file
/// that is new or whose write time or length differs from the cache's is
/// read; a file no longer in the window is forgotten. The window is 15
/// local days: the 14 days of the periods reach into the day before the
/// 14th. A table that cannot be read gives the sum without prices
/// (`priced` null). Err where the window cannot be listed. New.
pub fn sum(
    cache: &mut Cache,
    root: &Path,
    data: &Path,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> Result<Value, String> {
    let q = Query {
        days: 15,
        by_project: false,
        all_projects: true,
        cwd: "",
        root,
        now,
    };
    let keys = window_files(&q, fl, zone)?;
    for k in &keys {
        let held = cache
            .files
            .get(&k.path)
            .is_some_and(|(at, len, _)| *at == k.modified_ms && *len == k.len);
        if !held {
            cache.reads += 1;
            // a file that would not read is not kept, so the next sum tries
            // it again rather than counting it as empty until it changes
            if let Ok(got) = file_turns(&k.path, &q, fl, zone) {
                cache
                    .files
                    .insert(k.path.clone(), (k.modified_ms, k.len, got));
            }
        }
    }
    let live: HashSet<&Path> = keys.iter().map(|k| k.path.as_path()).collect();
    cache.files.retain(|p, _| live.contains(p.as_path()));
    let files: Vec<&FileTurns> = keys
        .iter()
        .filter_map(|k| cache.files.get(&k.path).map(|(_, _, f)| f))
        .collect();
    let (turns, skipped) = count(&files);
    let table = Table::load(data).ok();
    Ok(summary(
        &turns,
        skipped,
        table.as_ref(),
        now.timestamp_millis(),
        zone.wall(now).date(),
        chrono::Utc::now().timestamp_millis(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use std::fs;

    const NOW: i64 = 1_800_000_000_000;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 20).unwrap()
    }

    fn other_day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 18).unwrap()
    }

    /// A turn at `at` ms, of `project` and `model`, `n` tokens of `kind`
    /// (`i` input, `o` output, `w` cache write, `r` cache read), at local
    /// `hour`; on `today` unless [on] says otherwise.
    fn turn(at: i64, project: &str, model: &str, kind: char, n: i64, hour: u32) -> Turn {
        let mut t = Turn {
            day: today(),
            project: project.into(),
            model: model.into(),
            input: 0,
            output: 0,
            cache_write: 0,
            cache_write_1h: 0,
            cache_read: 0,
            at_ms: at,
            hour,
        };
        match kind {
            'i' => t.input = n,
            'o' => t.output = n,
            'w' => t.cache_write = n,
            _ => t.cache_read = n,
        }
        t
    }

    fn on(mut t: Turn, day: NaiveDate) -> Turn {
        t.day = day;
        t
    }

    const M: i64 = 1_000_000;
    const OPUS: &str = "claude-opus-5";

    fn sum_of(turns: &[Turn], table: Option<&Table>) -> Value {
        summary(turns, 0, table, NOW, today(), NOW + 5)
    }

    #[test]
    fn every_key_is_pinned_in_the_contracts_order() {
        let table = Table::builtin();
        let turns = [
            turn(NOW - 3_600_000, "p1", OPUS, 'i', M, 5),
            on(turn(NOW - 2 * DAY_MS, "p2", OPUS, 'r', M, 5), other_day()),
            on(
                turn(NOW - 10 * DAY_MS, "p1", "claude-sonnet-5", 'o', M, 9),
                other_day(),
            ),
        ];
        let v = summary(&turns, 3, Some(&table), NOW, today(), NOW + 5);
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "at", "priced", "skipped", "unpriced", "today", "week", "lastWeek", "hour",
                "project", "model"
            ]
        );
        assert_eq!(
            v,
            json!({
                "at": NOW + 5,
                "priced": table.read,
                "skipped": 3,
                "unpriced": [],
                "today": { "tokens": M, "turns": 1, "cost": 5.0, "saved": 0.0 },
                "week": { "tokens": 2 * M, "turns": 2, "cost": 5.5, "saved": 4.5 },
                "lastWeek": { "tokens": M, "turns": 1, "cost": 10.0, "saved": 0.0 },
                // both hours' tokens are 5: the sums are by hour, p1 and p2
                // tie at 1 M of 2 M, and the first name takes the tie
                "hour": 5,
                "project": { "name": "p1", "share": 50 },
                "model": { "name": OPUS, "share": 100 },
            })
        );
        let w = v["week"].as_object().unwrap();
        assert_eq!(
            w.keys().map(String::as_str).collect::<Vec<_>>(),
            ["tokens", "turns", "cost", "saved"]
        );
    }

    #[test]
    fn the_periods_end_exactly_at_seven_and_fourteen_days() {
        let table = Table::builtin();
        let at = |ms: i64| turn(ms, "p", OPUS, 'i', 1, 0);
        // the day is `other_day` for each so that only the instants count
        let turns: Vec<Turn> = [
            NOW - 14 * DAY_MS,     // outside every period
            NOW - 14 * DAY_MS + 1, // last week
            NOW - 7 * DAY_MS,      // last week: week is after now - 7 d
            NOW - 7 * DAY_MS + 1,  // week
            NOW,                   // week
            NOW + 1,               // neither: after now
        ]
        .into_iter()
        .map(|ms| on(at(ms), other_day()))
        .collect();
        let v = sum_of(&turns, Some(&table));
        assert_eq!(v["week"]["turns"], 2);
        assert_eq!(v["lastWeek"]["turns"], 2);
        assert_eq!(v["today"]["turns"], 0);
        // the day is the turn's own: the one after now is today's when it is
        let mut late = at(NOW + 1);
        late.day = today();
        let v = sum_of(&[late], Some(&table));
        assert_eq!(v["today"]["turns"], 1);
        assert_eq!(v["week"]["turns"], 0);
    }

    #[test]
    fn a_turn_with_no_price_leaves_its_periods_cost_and_saving_null() {
        let table = Table::builtin();
        let turns = [
            turn(NOW - 3_600_000, "p", OPUS, 'r', M, 1),
            // last week, no row: only last week's figures go null
            on(
                turn(NOW - 10 * DAY_MS, "p", "claude-zzz", 'i', 7, 1),
                other_day(),
            ),
        ];
        let v = sum_of(&turns, Some(&table));
        assert_eq!(v["week"]["cost"], 0.5);
        assert_eq!(v["week"]["saved"], 4.5);
        assert_eq!(v["lastWeek"]["cost"], Value::Null);
        assert_eq!(v["lastWeek"]["saved"], Value::Null);
        assert_eq!(v["lastWeek"]["tokens"], 7, "the tokens are counted");
        assert_eq!(v["unpriced"], json!(["claude-zzz"]));
        // in the same period it is never a part sum
        let turns = [
            turn(NOW - 3_600_000, "p", OPUS, 'r', M, 1),
            turn(NOW - 3_600_000, "p", "claude-zzz", 'i', 7, 1),
        ];
        let v = sum_of(&turns, Some(&table));
        assert_eq!(v["week"]["cost"], Value::Null);
        assert_eq!(v["today"]["cost"], Value::Null);
        assert_eq!(v["week"]["tokens"], M + 7);
    }

    #[test]
    fn a_dated_model_id_is_priced_and_an_unpriced_list_is_sorted_and_capped() {
        let table = Table::builtin();
        let mut turns = vec![turn(NOW - 1, "p", "claude-haiku-4-5-20251001", 'i', 1, 0)];
        for (i, m) in ["m7", "m3", "m6", "m1", "m5", "m2", "m4"]
            .iter()
            .enumerate()
        {
            // spread over today, the week and last week
            let at = [NOW - 1, NOW - 3 * DAY_MS, NOW - 9 * DAY_MS][i % 3];
            turns.push(turn(at, "p", m, 'i', 1, 0));
        }
        // a model met only 15 days ago, and one with no id, are not named
        turns.push(on(
            turn(NOW - 15 * DAY_MS, "p", "a-too-old", 'i', 1, 0),
            other_day(),
        ));
        turns.push(turn(NOW - 1, "p", "", 'i', 1, 0));
        let v = sum_of(&turns, Some(&table));
        assert_eq!(v["unpriced"], json!(["m1", "m2", "m3", "m4", "m5"]));
    }

    #[test]
    fn the_busiest_hour_project_and_model_with_their_ties_and_shares() {
        let table = Table::builtin();
        let t = |h: u32, p: &str, m: &str, n: i64| turn(NOW - 1000, p, m, 'i', n, h);
        // hours 7 and 3 tie at 4 and 10 has 3: the earlier, 3, wins
        let v = sum_of(
            &[
                t(7, "b", OPUS, 4),
                t(3, "a", OPUS, 2),
                t(3, "a", OPUS, 2),
                t(10, "a", OPUS, 3),
            ],
            Some(&table),
        );
        assert_eq!(v["hour"], 3);
        // a has 7 of 11 (63.6), b has 4
        assert_eq!(v["project"], json!({ "name": "a", "share": 64 }));
        // a model's share: 1 of 3 and 2 of 3
        let v = sum_of(&[t(0, "p", "x", 1), t(0, "p", "y", 2)], Some(&table));
        assert_eq!(v["model"], json!({ "name": "y", "share": 67 }));
        let v = sum_of(&[t(0, "p", "x", 2), t(0, "p", "y", 1)], Some(&table));
        assert_eq!(v["model"], json!({ "name": "x", "share": 67 }));
        // a half is rounded up
        let v = sum_of(
            &[t(0, "p", "x", 3), t(0, "q", "y", 3), t(0, "r", "z", 2)],
            Some(&table),
        );
        assert_eq!(v["project"], json!({ "name": "p", "share": 38 }), "37.5");
        // a tie by ordinal order: capitals come before small letters
        let v = sum_of(&[t(0, "a", "x", 1), t(0, "B", "x", 1)], Some(&table));
        assert_eq!(v["project"]["name"], "B");
        // turns that are not of the week do not count
        let v = sum_of(
            &[
                t(7, "w", OPUS, 1),
                turn(NOW - 8 * DAY_MS, "old", OPUS, 'i', 9, 2),
            ],
            Some(&table),
        );
        assert_eq!(v["hour"], 7);
        assert_eq!(v["project"]["name"], "w");
    }

    #[test]
    fn a_turn_with_no_model_id_is_no_model_of_the_week() {
        let table = Table::builtin();
        let t = |m: &str, n: i64| turn(NOW - 1000, "p", m, 'i', n, 0);
        // the share is of the week's tokens, the nameless ones included
        let v = sum_of(&[t("", 100), t(OPUS, 10)], Some(&table));
        assert_eq!(v["model"], json!({ "name": OPUS, "share": 9 }));
        assert_eq!(v["week"]["tokens"], 110);
        let v = sum_of(&[t("", 100)], Some(&table));
        assert_eq!(v["model"], Value::Null);
        assert_eq!(v["project"], json!({ "name": "p", "share": 100 }));
    }

    #[test]
    fn an_empty_week_has_nulls_and_zero_counts() {
        let table = Table::builtin();
        for turns in [
            Vec::new(),
            vec![on(
                turn(NOW - 20 * DAY_MS, "p", OPUS, 'i', 5, 4),
                other_day(),
            )],
        ] {
            let v = summary(&turns, 2, Some(&table), NOW, today(), NOW + 5);
            for k in ["today", "week", "lastWeek"] {
                assert_eq!(
                    v[k],
                    json!({ "tokens": 0, "turns": 0, "cost": 0.0, "saved": 0.0 }),
                    "{k}"
                );
            }
            assert_eq!(v["hour"], Value::Null);
            assert_eq!(v["project"], Value::Null);
            assert_eq!(v["model"], Value::Null);
            assert_eq!(v["skipped"], 2);
            assert_eq!(v["priced"], table.read.as_str());
        }
    }

    #[test]
    fn no_table_means_no_price_and_no_cost_anywhere() {
        let turns = [
            turn(NOW - 1000, "p", OPUS, 'i', 5, 4),
            turn(NOW - 1000, "p", "claude-zzz", 'i', 5, 4),
        ];
        let v = sum_of(&turns, None);
        assert_eq!(v["priced"], Value::Null);
        for k in ["today", "week", "lastWeek"] {
            assert_eq!(v[k]["cost"], Value::Null, "{k}");
            assert_eq!(v[k]["saved"], Value::Null, "{k}");
        }
        assert_eq!(v["week"]["tokens"], 10);
        assert_eq!(v["unpriced"], json!([]), "no table has no unpriced model");
        assert_eq!(v["project"], json!({ "name": "p", "share": 100 }));
    }

    #[test]
    fn a_week_of_turns_with_no_tokens_has_a_share_of_zero() {
        let v = sum_of(
            &[turn(NOW - 1, "p", OPUS, 'i', 0, 6)],
            Some(&Table::builtin()),
        );
        assert_eq!(v["hour"], 0);
        assert_eq!(v["project"], json!({ "name": "p", "share": 0 }));
    }

    // ------------------------------------------------------------ sum

    fn utc() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(0).unwrap())
    }

    /// A fresh folder of the test `case`: its `projects` root and `data`.
    fn folders(case: &str) -> (PathBuf, PathBuf) {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-tokens")
            .join(case);
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("projects")).unwrap();
        fs::create_dir_all(base.join("data")).unwrap();
        (base.join("projects"), base.join("data"))
    }

    /// An assistant record of message `id` at `at`, `input` tokens in.
    fn rec(at: Instant, id: &str, model: &str, input: &str) -> String {
        format!(
            "{{\"type\":\"assistant\",\"requestId\":\"req_{id}\",\"timestamp\":\"{}\",\"message\":{{\"id\":\"msg_{id}\",\"model\":\"{model}\",\"usage\":{{\"input_tokens\":{input}}}}}}}",
            at.format("%Y-%m-%dT%H:%M:%S%.3fZ")
        )
    }

    fn write(root: &Path, project: &str, file: &str, lines: &[String]) {
        let p = root.join(project).join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, lines.join("\n") + "\n").unwrap();
    }

    #[test]
    fn a_file_is_read_once_again_only_when_it_changed_and_forgotten_when_it_left() {
        let (root, data) = folders("cache");
        let now = chrono::Utc::now();
        let at = now - chrono::Duration::seconds(5);
        write(&root, "-p", "a.jsonl", &[rec(at, "1", OPUS, "10")]);
        write(&root, "-p", "b.jsonl", &[rec(at, "2", OPUS, "20")]);
        let mut cache = Cache::default();
        let run = |c: &mut Cache, n: Instant| sum(c, &root, &data, n, Flavour::Desktop, utc());
        let v = run(&mut cache, now).unwrap();
        assert_eq!(cache.reads, 2);
        assert_eq!(v["week"]["tokens"], 30);
        assert_eq!(v["priced"], Table::builtin().read);
        assert_eq!(v["unpriced"], json!([]));
        // unchanged: nothing read
        let v = run(&mut cache, now).unwrap();
        assert_eq!(cache.reads, 2);
        assert_eq!(v["week"]["tokens"], 30);
        // a file that grew: that one only
        write(
            &root,
            "-p",
            "a.jsonl",
            &[rec(at, "1", OPUS, "10"), rec(at, "3", OPUS, "100")],
        );
        let v = run(&mut cache, now).unwrap();
        assert_eq!(cache.reads, 3);
        assert_eq!(v["week"]["tokens"], 130);
        assert_eq!(v["week"]["turns"], 3);
        // a message met in two files counts once, as in the core's count
        write(&root, "-q", "c.jsonl", &[rec(at, "1", OPUS, "10")]);
        let v = run(&mut cache, now).unwrap();
        assert_eq!(cache.reads, 4);
        assert_eq!(v["week"]["tokens"], 130);
        assert_eq!(cache.len(), 3);
        // a day far on: every file is out of the window and forgotten
        let later = now + chrono::Duration::days(40);
        let v = run(&mut cache, later).unwrap();
        assert!(cache.is_empty());
        assert_eq!(v["week"]["tokens"], 0);
        assert_eq!(v["project"], Value::Null);
        // back inside it, they are read again
        run(&mut cache, now).unwrap();
        assert_eq!(cache.reads, 7);
    }

    #[test]
    fn a_figure_that_is_no_number_is_skipped_and_counted() {
        let (root, data) = folders("skipped");
        let now = chrono::Utc::now();
        let at = now - chrono::Duration::seconds(5);
        write(
            &root,
            "-p",
            "a.jsonl",
            &[rec(at, "1", OPUS, "10"), rec(at, "2", OPUS, "\"lots\"")],
        );
        let v = sum(
            &mut Cache::default(),
            &root,
            &data,
            now,
            Flavour::Core,
            utc(),
        )
        .unwrap();
        assert_eq!(v["skipped"], 1);
        assert_eq!(v["week"]["turns"], 1);
    }

    #[test]
    fn a_bad_prices_file_gives_no_price_and_a_good_one_is_used() {
        let (root, data) = folders("prices");
        let now = chrono::Utc::now();
        let at = now - chrono::Duration::seconds(5);
        write(&root, "-p", "a.jsonl", &[rec(at, "1", OPUS, "1000000")]);
        fs::write(data.join("prices.json"), "{ not json").unwrap();
        let mut cache = Cache::default();
        let v = sum(&mut cache, &root, &data, now, Flavour::Desktop, utc()).unwrap();
        assert_eq!(v["priced"], Value::Null);
        assert_eq!(v["week"]["cost"], Value::Null);
        assert_eq!(v["week"]["tokens"], 1_000_000, "the tokens still count");
        // mended: priced again, on the file already read
        let user = json!({ "read": "2027-01-02", "models": [{
            "model": OPUS, "input": 1.0, "output": 2.0,
            "cache_write_5m": 1.0, "cache_write_1h": 1.0, "cache_read": 0.5 }] });
        fs::write(data.join("prices.json"), user.to_string()).unwrap();
        let v = sum(&mut cache, &root, &data, now, Flavour::Desktop, utc()).unwrap();
        assert_eq!(cache.reads, 1);
        assert_eq!(v["priced"], "2027-01-02");
        assert_eq!(v["week"]["cost"], 1.0);
    }

    /// Reads the real transcripts of this user and prints the value: a
    /// look at what the panel will be given. Reads only. Run on its own:
    /// `cargo test -p chatq-overlay-collect --lib real_tokens_prints -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the real ~/.claude/projects"]
    fn real_tokens_prints() {
        let root = crate::paths::user_home().join(".claude").join("projects");
        let (_, data) = folders("real");
        let t = std::time::Instant::now();
        let mut cache = Cache::default();
        let v = sum(
            &mut cache,
            &root,
            &data,
            chrono::Utc::now(),
            Flavour::Desktop,
            Zone::Local,
        )
        .unwrap();
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
        println!("{} files read in {:?}", cache.reads, t.elapsed());
        let (before, t) = (cache.reads, std::time::Instant::now());
        sum(
            &mut cache,
            &root,
            &data,
            chrono::Utc::now(),
            Flavour::Desktop,
            Zone::Local,
        )
        .unwrap();
        println!(
            "the second sum read {} more, in {:?}",
            cache.reads - before,
            t.elapsed()
        );
    }
}
