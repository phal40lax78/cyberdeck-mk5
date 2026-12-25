//! Tier 1 (TESTING.md): [usagehist] over this PC's real Claude chats, read only.
//! New, the PowerShell has no such test; its half is tests/live/real-usage-history.ps1,
//! which writes ps-<desktop|core>-<day|project>.json and now.txt into
//! <native>/target/test-data/real-usage. This writes rust-<desktop|core>-<day|project>.json
//! beside them, the rows as [{key, input, output, cacheWrite, cacheRead, turns}]
//! (an Err as {"error": text}), and rust-<flavour>-lenient.json, the per-day sum of
//! window_files, file_turns and count as {"rows": [...], "skipped": n}. 14 days, every
//! project, Zone::Local, `now` the instant in now.txt. The projects folder is
//! CLAUDE_CONFIG_DIR or <home>/.claude, then projects. Run with
//! `cargo test -p chatq-core --test usage_history_real -- --ignored`. It prints counts
//! and seconds, never a name.

use chatq_core::time::{Flavour, Zone};
use chatq_core::usagehist::{
    FileTurns, Query, Row, count, file_turns, usage_history_in, window_files,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant as Clock;

fn row_json(r: &Row) -> Value {
    json!({ "key": r.key, "input": r.input, "output": r.output,
            "cacheWrite": r.cache_write, "cacheRead": r.cache_read, "turns": r.turns })
}

#[test]
#[ignore = "Tier 1: reads this PC's real ~/.claude; run tests/live/real-usage-history.ps1 first"]
fn real_claude_sum() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/real-usage");
    let now_text = fs::read_to_string(out.join("now.txt"))
        .expect("now.txt: run tests/live/real-usage-history.ps1 first");
    let now: DateTime<Utc> = DateTime::parse_from_rfc3339(now_text.trim())
        .expect("now.txt holds an ISO instant")
        .with_timezone(&Utc);
    let claude = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE")).join(".claude")
        });
    let root = claude.join("projects");

    for (fl, name) in [(Flavour::Desktop, "desktop"), (Flavour::Core, "core")] {
        for (by_project, kind) in [(false, "day"), (true, "project")] {
            let q = Query {
                days: 14,
                by_project,
                all_projects: true,
                cwd: "",
                root: &root,
                now,
            };
            let clock = Clock::now();
            let body = match usage_history_in(&q, fl, Zone::Local) {
                Ok(rows) => Value::Array(rows.iter().map(row_json).collect()),
                Err(e) => json!({ "error": e }),
            };
            println!(
                "rust-{name}-{kind}: {} rows, {:.1} s",
                body.as_array().map_or(0, Vec::len),
                clock.elapsed().as_secs_f64()
            );
            fs::write(
                out.join(format!("rust-{name}-{kind}.json")),
                body.to_string(),
            )
            .expect("the result writes");
        }

        // the lenient path, summed per day
        let q = Query {
            days: 14,
            by_project: false,
            all_projects: true,
            cwd: "",
            root: &root,
            now,
        };
        let clock = Clock::now();
        let body = match window_files(&q, fl, Zone::Local) {
            Ok(keys) => {
                let files: Vec<FileTurns> = keys
                    .iter()
                    .map(|k| {
                        file_turns(&k.path, &q, fl, Zone::Local)
                            .unwrap_or(FileTurns { turns: Vec::new() })
                    })
                    .collect();
                let refs: Vec<&FileTurns> = files.iter().collect();
                let (turns, skipped) = count(&refs);
                let mut by_day: BTreeMap<String, Row> = BTreeMap::new();
                for t in &turns {
                    let key = t.day.format("%Y-%m-%d").to_string();
                    let r = by_day.entry(key.clone()).or_insert(Row {
                        key,
                        input: 0,
                        output: 0,
                        cache_write: 0,
                        cache_read: 0,
                        turns: 0,
                    });
                    r.input += t.input;
                    r.output += t.output;
                    r.cache_write += t.cache_write;
                    r.cache_read += t.cache_read;
                    r.turns += 1;
                }
                println!(
                    "rust-{name}-lenient: {} files, {} rows, skipped {skipped}, {:.1} s",
                    keys.len(),
                    by_day.len(),
                    clock.elapsed().as_secs_f64()
                );
                json!({ "rows": by_day.values().map(row_json).collect::<Vec<_>>(), "skipped": skipped })
            }
            Err(e) => json!({ "error": e }),
        };
        fs::write(
            out.join(format!("rust-{name}-lenient.json")),
            body.to_string(),
        )
        .expect("the result writes");
    }
}
