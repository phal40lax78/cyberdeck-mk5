//! chatusage: [chatq_core::usagehist]'s rows as the function printed them.

use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::time::Zone;
use chatq_core::usagehist::{Query, Row, format_count, usage_history_in};
use serde_json::Value;

fn line(what: &str, cols: [&str; 5]) -> String {
    let [i, o, cw, cr, t] = cols;
    format!("  {what}  {i:>8}  {o:>8}  {cw:>10}  {cr:>10}  {t:>6}")
}

fn counts(what: &str, r: &Row) -> String {
    line(
        what,
        [
            &format_count(r.input),
            &format_count(r.output),
            &format_count(r.cache_write),
            &format_count(r.cache_read),
            &r.turns.to_string(),
        ],
    )
}

pub fn run(r: &Request) -> i32 {
    out::line("");
    let providers: Vec<&str> = r
        .args
        .get("Provider")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !providers.is_empty() && !providers.iter().any(|p| p.eq_ignore_ascii_case("claude")) {
        out::say(
            "  Codex rollouts are not read for token counts yet; only Claude is",
            Colour::Yellow,
        );
        out::line("");
        return 0;
    }
    if r.claude.is_empty() {
        out::error("  the request names no Claude folder");
        return 64;
    }
    let days = r.args.get("Days").and_then(Value::as_i64).unwrap_or(7);
    let by_project = r.flag("ByProject");
    let root = std::path::Path::new(&r.claude).join("projects");
    let query = Query {
        days: i32::try_from(days).unwrap_or(7),
        by_project,
        all_projects: r.flag("AllProjects"),
        cwd: &r.cwd,
        root: &root,
        now: chrono::Utc::now(),
    };
    let rows = match usage_history_in(&query, r.flavour(), Zone::Local) {
        Ok(rows) => rows,
        Err(why) => {
            out::error(&format!("  chatusage: {why}"));
            return 1;
        }
    };
    let s = if days == 1 { "" } else { "s" };
    out::say(
        &format!("  last {days} day{s}  \u{b7}  Claude  \u{b7}  tokens, no cost"),
        Colour::Cyan,
    );
    if rows.is_empty() {
        out::say("  nothing recorded in that time", Colour::DarkGray);
        out::line("");
        return 0;
    }
    let width = if by_project {
        let longest = rows.iter().map(|r| r.key.encode_utf16().count()).max();
        longest.unwrap_or(0).clamp(7, 30)
    } else {
        10
    };
    let what = if by_project { "project" } else { "date" };
    out::say(
        &line(
            &format!("{what:<width$}"),
            ["input", "output", "cache write", "cache read", "turns"],
        ),
        Colour::DarkGray,
    );
    let mut sum = Row {
        key: String::new(),
        input: 0,
        output: 0,
        cache_write: 0,
        cache_read: 0,
        turns: 0,
    };
    for row in &rows {
        out::line(&counts(&out::cell(&row.key, width), row));
        sum.input = sum.input.saturating_add(row.input);
        sum.output = sum.output.saturating_add(row.output);
        sum.cache_write = sum.cache_write.saturating_add(row.cache_write);
        sum.cache_read = sum.cache_read.saturating_add(row.cache_read);
        sum.turns += row.turns;
    }
    out::say(&counts(&format!("{:<width$}", "total"), &sum), Colour::Cyan);
    out::line("");
    0
}
