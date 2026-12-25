//! What a [Turn] would cost at Anthropic's list price, and what its cache
//! reads saved: [Table] (the prices), [Table::cost] and
//! [Table::cache_saving]. No PowerShell original and no contract vector:
//! this is new, unit-tested below only.
//!
//! List price is Anthropic's public per-token API price. It is a
//! comparison, never the user's bill: a plan is a flat fee, so the figure
//! says what the same tokens would have cost on the API, nothing more.
//!
//! Not priced, by decision: fast mode, the Batch API discount, the
//! US-only data residency 1.1x, cloud platform prices and web search
//! charges. A [Turn] does not carry them. A model with no row has no
//! price and its line is left out; a price is never guessed.
//!
//! UPDATE HERE when a price changes: the rows are in [Table::builtin]. The
//! user file `data/prices.json` overrides them without a rebuild; a row
//! there replaces the built-in row of the same model, and a model the
//! built-in table lacks is added:
//!
//! ```json
//! { "read": "2026-12-16",
//!   "models": [ { "model": "claude-haiku-5-5",
//!                 "input": 0.1, "output": 0.5,
//!                 "cache_write_5m": 0.125, "cache_write_1h": 0.2,
//!                 "cache_read": 0.01,
//!                 "long": { "over": 100000, "input": 0.5, "output": 2.5,
//!                           "cache_write_5m": 0.625, "cache_write_1h": 1,
//!                           "cache_read": 0.05 } } ] }
//! ```
//!
//! Prices are USD per million tokens. `read` (the date the prices were
//! read, yyyy-MM-dd) and `models` are required, and so is every price (a
//! finite number, 0 or more); `over` is an integer, 0 or more; `model` is
//! a non-empty string. `long` is optional: the prices of a request whose
//! prompt is over `over` tokens. Any other key is ignored.

use crate::usagehist::Turn;
use chrono::NaiveDate;
use serde_json::Value;
use std::path::Path;

/// USD per million tokens
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    /// A cache write kept five minutes
    pub cache_write_5m: f64,
    /// A cache write kept an hour
    pub cache_write_1h: f64,
    pub cache_read: f64,
}

/// The prices of a request whose prompt is over `over` tokens
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Long {
    pub over: i64,
    pub price: Price,
}

/// One model's prices; `long` where a long prompt is priced higher
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The id as the transcripts write it, without a date suffix
    pub model: String,
    pub price: Price,
    pub long: Option<Long>,
}

/// The price rows and the day they were read
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// The date the prices were read, yyyy-MM-dd
    pub read: String,
    pub rows: Vec<Row>,
}

impl Table {
    /// USD per million tokens, from Anthropic's pricing page
    /// (<https://platform.claude.com/docs/en/about-claude/pricing>) as read
    /// on 2026-12-16. The page lists display names only; the ids follow
    /// the id pattern seen in real transcripts (claude-fable-5-2,
    /// claude-opus-5-5, claude-haiku-4-5-20251001). Haiku 5.5 is priced
    /// higher for a request whose prompt is over 100,000 tokens: "A
    /// request's prompt length counts all of its input tokens, including
    /// cache reads and cache writes. Each request is priced on its own: a
    /// request over the threshold pays the higher prices even when part of
    /// its prompt is a cache hit." UPDATE HERE when a price changes.
    /// New.
    pub fn builtin() -> Table {
        // (model, input, 5m cache write, 1h cache write, cache read, output)
        const ROWS: &[(&str, f64, f64, f64, f64, f64)] = &[
            ("claude-fable-5-2", 8.0, 10.0, 16.0, 0.20, 40.0),
            ("claude-mythos-5-2", 8.0, 10.0, 16.0, 0.20, 40.0),
            ("claude-fable-5-1", 10.0, 12.50, 20.0, 0.25, 50.0),
            ("claude-mythos-5-1", 10.0, 12.50, 20.0, 0.25, 50.0),
            ("claude-fable-5", 10.0, 12.50, 20.0, 1.0, 50.0),
            ("claude-mythos-5", 10.0, 12.50, 20.0, 1.0, 50.0),
            ("claude-opus-5-5", 4.0, 5.0, 8.0, 0.20, 20.0),
            ("claude-opus-5", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-8", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-7", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-6", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-5", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-1", 15.0, 18.75, 30.0, 1.50, 75.0),
            ("claude-opus-4", 15.0, 18.75, 30.0, 1.50, 75.0),
            ("claude-sonnet-5-5", 2.0, 2.50, 4.0, 0.10, 10.0),
            ("claude-sonnet-5", 2.0, 2.50, 4.0, 0.20, 10.0),
            ("claude-sonnet-4-6", 3.0, 3.75, 6.0, 0.30, 15.0),
            ("claude-sonnet-4-5", 3.0, 3.75, 6.0, 0.30, 15.0),
            ("claude-sonnet-4", 3.0, 3.75, 6.0, 0.30, 15.0),
            ("claude-haiku-4-5", 1.0, 1.25, 2.0, 0.10, 5.0),
        ];
        let price = |(_, input, w5, w1, read, output): (&str, f64, f64, f64, f64, f64)| Price {
            input,
            output,
            cache_write_5m: w5,
            cache_write_1h: w1,
            cache_read: read,
        };
        let mut rows: Vec<Row> = ROWS
            .iter()
            .map(|&r| Row {
                model: r.0.to_string(),
                price: price(r),
                long: None,
            })
            .collect();
        // Haiku 5.5: up to 100,000 tokens of prompt, then the higher prices
        rows.insert(
            19,
            Row {
                model: "claude-haiku-5-5".to_string(),
                price: price(("", 0.10, 0.125, 0.20, 0.01, 0.50)),
                long: Some(Long {
                    over: 100_000,
                    price: price(("", 0.50, 0.625, 1.0, 0.05, 2.50)),
                }),
            },
        );
        Table {
            read: "2026-12-16".to_string(),
            rows,
        }
    }

    /// The table in a prices.json text (the shape is in the module doc).
    /// Err names the model and the field that is wrong. New.
    pub fn from_json(text: &str) -> Result<Table, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        let read = match v.get("read") {
            Some(Value::String(s)) if NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok() => s.clone(),
            Some(_) => return Err("`read` must be a date, yyyy-MM-dd".to_string()),
            None => return Err("`read` is missing".to_string()),
        };
        let models = match v.get("models") {
            Some(Value::Array(a)) => a,
            Some(_) => return Err("`models` must be a list".to_string()),
            None => return Err("`models` is missing".to_string()),
        };
        let mut rows: Vec<Row> = Vec::new();
        for (i, m) in models.iter().enumerate() {
            let model = match m.get("model") {
                Some(Value::String(s)) if !s.is_empty() => s.clone(),
                _ => return Err(format!("models[{i}]: `model` must be a non-empty string")),
            };
            if rows.iter().any(|r| r.model == model) {
                return Err(format!("{model}: listed twice"));
            }
            let price = price_in(m, &model, "")?;
            let long = match m.get("long") {
                None => None,
                Some(l) => {
                    let over = match l.get("over") {
                        Some(Value::Number(n)) if n.as_i64().is_some_and(|o| o >= 0) => {
                            n.as_i64().unwrap_or(0)
                        }
                        _ => {
                            return Err(format!(
                                "{model}: `long.over` must be an integer, 0 or more"
                            ));
                        }
                    };
                    Some(Long {
                        over,
                        price: price_in(l, &model, "long.")?,
                    })
                }
            };
            rows.push(Row { model, price, long });
        }
        Ok(Table { read, rows })
    }

    /// `over`'s rows laid over this table: a row of `over` replaces the row
    /// of the same model, else is appended; `read` becomes over's. New.
    pub fn merged(mut self, over: Table) -> Table {
        for row in over.rows {
            match self.rows.iter_mut().find(|r| r.model == row.model) {
                Some(r) => *r = row,
                None => self.rows.push(row),
            }
        }
        self.read = over.read;
        self
    }

    /// The built-in table, merged with `<data_dir>/prices.json` when that
    /// file exists. A missing file is not an error; an unreadable or
    /// malformed one is an Err naming it. New.
    pub fn load(data_dir: &Path) -> Result<Table, String> {
        let path = data_dir.join("prices.json");
        let text = match std::fs::read(&path) {
            Ok(b) => String::from_utf8(b).map_err(|e| format!("{}: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Table::builtin()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let user = Table::from_json(text.strip_prefix('\u{feff}').unwrap_or(&text))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Table::builtin().merged(user))
    }

    /// The prices of `model` for a request whose prompt is `prompt` tokens:
    /// the row whose model is the id exactly, or the id and a dash and
    /// eight digits (a dated id, claude-haiku-4-5-20251001); nothing
    /// looser, so claude-opus-4-9 does not fall back to claude-opus-4. The
    /// long tier where the row has one and the prompt is over it. None for
    /// a model with no row. New.
    pub fn price(&self, model: &str, prompt: i64) -> Option<Price> {
        let row = self.rows.iter().find(|r| {
            model == r.model
                || model
                    .strip_prefix(r.model.as_str())
                    .and_then(|rest| rest.strip_prefix('-'))
                    .is_some_and(|d| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()))
        })?;
        Some(match row.long {
            Some(l) if prompt > l.over => l.price,
            _ => row.price,
        })
    }

    /// What `t` would have cost at list price, in USD; None for a model
    /// with no row. The 1-hour part of the cache write is priced at the
    /// 1-hour price and the rest at the 5-minute one. New.
    pub fn cost(&self, t: &Turn) -> Option<f64> {
        let p = self.price(&t.model, prompt_of(t))?;
        // a record can carry a negative figure; it prices nothing, and must
        // not inflate the 5-minute part
        let one_hour = t.cache_write_1h.max(0);
        let five_min = t.cache_write.saturating_sub(one_hour).max(0);
        let sum = t.input as f64 * p.input
            + t.output as f64 * p.output
            + five_min as f64 * p.cache_write_5m
            + one_hour as f64 * p.cache_write_1h
            + t.cache_read as f64 * p.cache_read;
        Some(sum / 1_000_000.0)
    }

    /// What `t`'s cache reads saved, in USD: they would have cost the input
    /// price as fresh input, and cost the cache read price. Same row and
    /// tier as [Table::cost]; None for a model with no row. New.
    pub fn cache_saving(&self, t: &Turn) -> Option<f64> {
        let p = self.price(&t.model, prompt_of(t))?;
        Some(t.cache_read as f64 * (p.input - p.cache_read) / 1_000_000.0)
    }
}

/// The prompt length of a request: all its input tokens, cache writes
/// (which already hold the 1-hour part) and cache reads included
fn prompt_of(t: &Turn) -> i64 {
    t.input
        .saturating_add(t.cache_write)
        .saturating_add(t.cache_read)
}

/// The five prices in the object `o` of `model` (`prefix` names the
/// `long` object in an error)
fn price_in(o: &Value, model: &str, prefix: &str) -> Result<Price, String> {
    let get = |field: &str| -> Result<f64, String> {
        match o.get(field).and_then(Value::as_f64) {
            Some(x) if x.is_finite() && x >= 0.0 => Ok(x),
            _ => Err(format!(
                "{model}: `{prefix}{field}` must be a number, 0 or more"
            )),
        }
    };
    Ok(Price {
        input: get("input")?,
        output: get("output")?,
        cache_write_5m: get("cache_write_5m")?,
        cache_write_1h: get("cache_write_1h")?,
        cache_read: get("cache_read")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    fn turn(model: &str, input: i64, output: i64, write: i64, write_1h: i64, read: i64) -> Turn {
        Turn {
            day: NaiveDate::from_ymd_opt(2026, 12, 16).unwrap(),
            project: "p".to_string(),
            model: model.to_string(),
            input,
            output,
            cache_write: write,
            cache_write_1h: write_1h,
            cache_read: read,
            at_ms: 0,
            hour: 0,
        }
    }

    /// A fresh folder of the test `case`, under the crate's test-data
    fn scratch(case: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/usageprice")
            .join(case);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        std::path::absolute(&d).unwrap()
    }

    const GOOD: &str = r#"{ "read": "2026-12-20", "extra": 1, "models": [
        { "model": "claude-haiku-5-5", "input": 0.2, "output": 0.6,
          "cache_write_5m": 0.25, "cache_write_1h": 0.4, "cache_read": 0.02,
          "long": { "over": 50000, "input": 0.6, "output": 3,
                    "cache_write_5m": 0.75, "cache_write_1h": 1.2,
                    "cache_read": 0.06, "note": "x" } },
        { "model": "claude-new-1", "input": 1, "output": 2,
          "cache_write_5m": 3, "cache_write_1h": 4, "cache_read": 5 } ] }"#;

    #[test]
    fn every_builtin_row_has_the_pages_five_prices() {
        // (model, input, 5m cache write, 1h cache write, cache read, output),
        // written out again from the pricing page
        let page: &[(&str, f64, f64, f64, f64, f64)] = &[
            ("claude-fable-5-2", 8.0, 10.0, 16.0, 0.20, 40.0),
            ("claude-mythos-5-2", 8.0, 10.0, 16.0, 0.20, 40.0),
            ("claude-fable-5-1", 10.0, 12.50, 20.0, 0.25, 50.0),
            ("claude-mythos-5-1", 10.0, 12.50, 20.0, 0.25, 50.0),
            ("claude-fable-5", 10.0, 12.50, 20.0, 1.0, 50.0),
            ("claude-mythos-5", 10.0, 12.50, 20.0, 1.0, 50.0),
            ("claude-opus-5-5", 4.0, 5.0, 8.0, 0.20, 20.0),
            ("claude-opus-5", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-8", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-7", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-6", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-5", 5.0, 6.25, 10.0, 0.50, 25.0),
            ("claude-opus-4-1", 15.0, 18.75, 30.0, 1.50, 75.0),
            ("claude-opus-4", 15.0, 18.75, 30.0, 1.50, 75.0),
            ("claude-sonnet-5-5", 2.0, 2.50, 4.0, 0.10, 10.0),
            ("claude-sonnet-5", 2.0, 2.50, 4.0, 0.20, 10.0),
            ("claude-sonnet-4-6", 3.0, 3.75, 6.0, 0.30, 15.0),
            ("claude-sonnet-4-5", 3.0, 3.75, 6.0, 0.30, 15.0),
            ("claude-sonnet-4", 3.0, 3.75, 6.0, 0.30, 15.0),
            ("claude-haiku-5-5", 0.10, 0.125, 0.20, 0.01, 0.50),
            ("claude-haiku-4-5", 1.0, 1.25, 2.0, 0.10, 5.0),
        ];
        let t = Table::builtin();
        assert_eq!(t.read, "2026-12-16");
        assert_eq!(t.rows.len(), page.len());
        for &(model, input, w5, w1, read, output) in page {
            let row = t
                .rows
                .iter()
                .find(|r| r.model == model)
                .unwrap_or_else(|| panic!("{model} has no row"));
            near(row.price.input, input);
            near(row.price.cache_write_5m, w5);
            near(row.price.cache_write_1h, w1);
            near(row.price.cache_read, read);
            near(row.price.output, output);
            assert_eq!(row.long.is_some(), model == "claude-haiku-5-5", "{model}");
        }
        let long = t.rows.iter().find_map(|r| r.long).unwrap();
        assert_eq!(long.over, 100_000);
        near(long.price.input, 0.50);
        near(long.price.cache_write_5m, 0.625);
        near(long.price.cache_write_1h, 1.0);
        near(long.price.cache_read, 0.05);
        near(long.price.output, 2.50);
    }

    #[test]
    fn cache_writes_are_one_and_a_quarter_and_two_times_input() {
        for row in Table::builtin().rows {
            let tiers = std::iter::once(row.price).chain(row.long.map(|l| l.price));
            for p in tiers {
                near(p.cache_write_5m, 1.25 * p.input);
                near(p.cache_write_1h, 2.0 * p.input);
            }
        }
    }

    #[test]
    fn a_model_matches_by_its_id_or_its_dated_id_and_nothing_looser() {
        let t = Table::builtin();
        near(t.price("claude-opus-4", 0).unwrap().input, 15.0);
        near(t.price("claude-haiku-4-5-20251001", 0).unwrap().input, 1.0);
        near(t.price("claude-opus-4-1-20250805", 0).unwrap().input, 15.0);
        assert_eq!(t.price("claude-opus-4-9", 0), None);
        assert_eq!(t.price("claude-fable-5-2-x", 0), None);
        assert_eq!(t.price("claude-fable-5-2-2025101", 0), None);
        assert_eq!(t.price("claude-fable-5-2-202510011", 0), None);
        assert_eq!(t.price("claude-fable-5-2-2025101a", 0), None);
        assert_eq!(t.price("", 0), None);
        assert_eq!(t.price("<synthetic>", 0), None);
    }

    #[test]
    fn fable_5_2_takes_its_own_row_not_fable_5() {
        let t = Table::builtin();
        near(t.price("claude-fable-5-2", 0).unwrap().input, 8.0);
        near(t.price("claude-fable-5-2", 0).unwrap().cache_read, 0.20);
        near(t.price("claude-fable-5", 0).unwrap().input, 10.0);
        near(t.price("claude-fable-5", 0).unwrap().cache_read, 1.0);
        near(t.price("claude-fable-5-20251001", 0).unwrap().input, 10.0);
    }

    #[test]
    fn haiku_5_5_changes_tier_just_past_100_000_tokens_of_prompt() {
        let t = Table::builtin();
        // a prompt made only of cache reads
        let low = turn("claude-haiku-5-5", 0, 0, 0, 0, 100_000);
        let high = turn("claude-haiku-5-5", 0, 0, 0, 0, 100_001);
        near(t.cost(&low).unwrap(), 100_000.0 * 0.01 / 1e6);
        near(t.cost(&high).unwrap(), 100_001.0 * 0.05 / 1e6);
        // the prompt counts input and cache writes too
        let mixed = turn("claude-haiku-5-5", 40_000, 0, 30_000, 0, 30_001);
        near(
            t.cost(&mixed).unwrap(),
            (40_000.0 * 0.5 + 30_000.0 * 0.625 + 30_001.0 * 0.05) / 1e6,
        );
        // the 1-hour write is part of the cache write, not on top of it:
        // 60_000 written (all of it for an hour) is a 60_000 prompt, low tier
        let hour = turn("claude-haiku-5-5", 0, 0, 60_000, 60_000, 0);
        near(t.cost(&hour).unwrap(), 60_000.0 * 0.20 / 1e6);
    }

    #[test]
    fn a_negative_one_hour_write_prices_nothing_and_adds_no_five_minute_part() {
        let t = Table::builtin();
        let x = turn("claude-sonnet-4-5", 0, 0, 0, -5, 0);
        near(t.cost(&x).unwrap(), 0.0);
    }

    #[test]
    fn a_turn_with_all_five_kinds_costs_what_the_hand_sum_says() {
        let t = Table::builtin();
        // sonnet 4.5: 3 in, 15 out, 3.75 write 5m, 6 write 1h, 0.30 read;
        // 3000 write of which 1000 is 1 hour, so 2000 is 5 minutes
        let x = turn("claude-sonnet-4-5", 1000, 2000, 3000, 1000, 10_000);
        near(
            t.cost(&x).unwrap(),
            (3000.0 + 30_000.0 + 7500.0 + 6000.0 + 3000.0) / 1e6,
        );
        near(t.cost(&x).unwrap(), 0.0495);
        let dated = turn("claude-sonnet-4-5-20250929", 1000, 2000, 3000, 1000, 10_000);
        near(t.cost(&dated).unwrap(), 0.0495);
    }

    #[test]
    fn a_one_hour_write_past_the_write_total_leaves_no_five_minute_part() {
        let t = Table::builtin();
        let x = turn("claude-sonnet-4-5", 0, 0, 500, 800, 0);
        near(t.cost(&x).unwrap(), 800.0 * 6.0 / 1e6);
    }

    #[test]
    fn an_unknown_model_has_no_cost_and_no_saving() {
        let t = Table::builtin();
        let x = turn("<synthetic>", 1, 1, 1, 0, 1);
        assert_eq!(t.cost(&x), None);
        assert_eq!(t.cache_saving(&x), None);
    }

    #[test]
    fn the_saving_is_the_reads_at_input_price_less_at_read_price() {
        let t = Table::builtin();
        let x = turn("claude-sonnet-4-5", 1000, 2000, 3000, 1000, 10_000);
        near(t.cache_saving(&x).unwrap(), 10_000.0 * (3.0 - 0.30) / 1e6);
        near(t.cache_saving(&x).unwrap(), 0.027);
        // the long tier's own prices
        let h = turn("claude-haiku-5-5", 0, 0, 0, 0, 200_000);
        near(t.cache_saving(&h).unwrap(), 200_000.0 * (0.50 - 0.05) / 1e6);
    }

    #[test]
    fn from_json_reads_a_good_file_and_ignores_extra_keys() {
        let t = Table::from_json(GOOD).unwrap();
        assert_eq!(t.read, "2026-12-20");
        assert_eq!(t.rows.len(), 2);
        let h = &t.rows[0];
        assert_eq!(h.model, "claude-haiku-5-5");
        assert_eq!(
            h.price,
            Price {
                input: 0.2,
                output: 0.6,
                cache_write_5m: 0.25,
                cache_write_1h: 0.4,
                cache_read: 0.02
            }
        );
        let l = h.long.unwrap();
        assert_eq!(l.over, 50_000);
        assert_eq!(l.price.output, 3.0);
        assert_eq!(l.price.cache_write_1h, 1.2);
        assert_eq!(t.rows[1].long, None);
        assert_eq!(t.rows[1].price.cache_read, 5.0);
    }

    #[test]
    fn from_json_names_the_model_and_the_field_that_is_wrong() {
        let model =
            |body: &str| format!(r#"{{ "read": "2026-12-16", "models": [ {{ {body} }} ] }}"#);
        let five =
            r#""input": 1, "output": 2, "cache_write_5m": 3, "cache_write_1h": 4, "cache_read": 5"#;
        let err = |text: &str| Table::from_json(text).unwrap_err();

        assert!(err("nope").starts_with("not JSON"));
        assert!(err(r#"{ "models": [] }"#).contains("`read`"));
        assert!(err(r#"{ "read": "yesterday", "models": [] }"#).contains("`read`"));
        assert!(err(r#"{ "read": 5, "models": [] }"#).contains("`read`"));
        assert!(err(r#"{ "read": "2026-12-16" }"#).contains("`models`"));
        assert!(err(r#"{ "read": "2026-12-16", "models": {} }"#).contains("`models`"));

        let e = err(&model(five));
        assert!(e.contains("models[0]") && e.contains("`model`"), "{e}");
        let e = err(&model(&format!(r#""model": "", {five}"#)));
        assert!(e.contains("`model`"), "{e}");
        let e = err(&model(&format!(r#""model": 7, {five}"#)));
        assert!(e.contains("`model`"), "{e}");

        for field in [
            "input",
            "output",
            "cache_write_5m",
            "cache_write_1h",
            "cache_read",
        ] {
            let without: Vec<String> = five
                .split(", ")
                .filter(|kv| !kv.starts_with(&format!("\"{field}\"")))
                .map(str::to_string)
                .collect();
            let e = err(&model(&format!(r#""model": "m1", {}"#, without.join(", "))));
            assert!(e.contains("m1") && e.contains(&format!("`{field}`")), "{e}");
        }
        for bad in ["-1", "\"3\"", "null"] {
            let e = err(&model(&format!(
                r#""model": "m1", "input": {bad}, "output": 2, "cache_write_5m": 3, "cache_write_1h": 4, "cache_read": 5"#
            )));
            assert!(e.contains("m1") && e.contains("`input`"), "{e}");
        }

        let long = |inner: &str| model(&format!(r#""model": "m1", {five}, "long": {{ {inner} }}"#));
        let e = err(&long(
            r#""input": 1, "output": 2, "cache_write_5m": 3, "cache_write_1h": 4, "cache_read": 5"#,
        ));
        assert!(e.contains("m1") && e.contains("`long.over`"), "{e}");
        for over in ["-1", "1.5", "\"9\""] {
            let e = err(&long(&format!(r#""over": {over}, {five}"#)));
            assert!(e.contains("m1") && e.contains("`long.over`"), "{e}");
        }
        let e = err(&long(
            r#""over": 9, "input": 1, "output": 2, "cache_write_5m": 3, "cache_write_1h": 4"#,
        ));
        assert!(e.contains("m1") && e.contains("`long.cache_read`"), "{e}");

        let twice = format!(
            r#"{{ "read": "2026-12-16", "models": [ {{ "model": "m1", {five} }}, {{ "model": "m1", {five} }} ] }}"#
        );
        assert!(err(&twice).contains("m1"));

        let ok = long(&format!(r#""over": 0, {five}"#));
        assert_eq!(Table::from_json(&ok).unwrap().rows[0].long.unwrap().over, 0);
    }

    #[test]
    fn merged_replaces_a_row_of_the_same_model_and_appends_the_rest() {
        let built = Table::builtin();
        let n = built.rows.len();
        let user = Table::from_json(GOOD).unwrap();
        let m = built.merged(user);
        assert_eq!(m.read, "2026-12-20");
        assert_eq!(m.rows.len(), n + 1);
        let h = m
            .rows
            .iter()
            .find(|r| r.model == "claude-haiku-5-5")
            .unwrap();
        near(h.price.input, 0.2);
        assert_eq!(h.long.unwrap().over, 50_000);
        assert_eq!(m.rows.last().unwrap().model, "claude-new-1");
        near(m.price("claude-opus-4", 0).unwrap().input, 15.0);
        near(m.price("claude-new-1-20261220", 0).unwrap().output, 2.0);
    }

    #[test]
    fn load_is_the_builtin_without_a_file() {
        let d = scratch("nofile");
        assert_eq!(Table::load(&d).unwrap(), Table::builtin());
    }

    #[test]
    fn load_lays_a_good_file_over_the_builtin() {
        let d = scratch("good");
        fs::write(d.join("prices.json"), format!("\u{feff}{GOOD}")).unwrap();
        let t = Table::load(&d).unwrap();
        assert_eq!(t.read, "2026-12-20");
        near(t.price("claude-haiku-5-5", 0).unwrap().input, 0.2);
        near(t.price("claude-new-1", 0).unwrap().cache_read, 5.0);
        near(t.price("claude-sonnet-4-5", 0).unwrap().input, 3.0);
    }

    #[test]
    fn load_names_a_bad_file() {
        let d = scratch("bad");
        fs::write(
            d.join("prices.json"),
            r#"{ "read": "2026-12-20", "models": [ { "model": "m1" } ] }"#,
        )
        .unwrap();
        let e = Table::load(&d).unwrap_err();
        assert!(
            e.contains("prices.json") && e.contains("m1") && e.contains("`input`"),
            "{e}"
        );

        fs::write(d.join("prices.json"), "{").unwrap();
        assert!(Table::load(&d).unwrap_err().contains("prices.json"));

        // a folder where the file should be is unreadable, not missing
        fs::remove_file(d.join("prices.json")).unwrap();
        fs::create_dir(d.join("prices.json")).unwrap();
        assert!(Table::load(&d).unwrap_err().contains("prices.json"));
    }
}
