//! Antigravity's weekly bucket, asked of agy as
//! [Start-ChatqAgyUsageFetch](src/overlay-data.ps1) asks it - `agy usage
//! --json`: about 5 s, no model turn and no chat; agy keeps its own
//! login and hands none of it over - and read as
//! [Complete-ChatqAgyUsageFetch](src/overlay-data.ps1) reads it. No agy
//! (`CHATQ_ANTIGRAVITY` names another) is no Antigravity line. Every why is
//! a fixed word: agy's own text and an error's message can hold a path, a
//! name or an email, so neither stderr nor an error ever reaches one.

use super::proc::{self, Cut};
use super::{Ctx, fail_antigravity, windows_json};
use crate::queue::prop;
use crate::types::Env;
use crate::usage::{UsageWindow, reset_date};
use chatq_core::blockscan::ps_double;
use chatq_core::clifind;
use chatq_core::json::{to_ps_string, truthy};
use serde_json::{Value, json};

/// [ConvertFrom-ChatqAgyUsage](src/overlay-data.ps1): `command.data.groups[]
/// .buckets[]`, only the weekly ones, as `week`, the percent used what is
/// not remaining. `name`, `description` and `conversation_id` are never
/// read. An answer whose `status` is present and not exactly SUCCESS has no
/// usage in it. Err where a fraction is not a number, as the parse throws.
pub fn windows(u: &Value, env: &Env) -> Result<Vec<UsageWindow>, String> {
    let mut out = Vec::new();
    if prop(u, "status").is_some_and(|s| to_ps_string(Some(s)) != "SUCCESS") {
        return Ok(out);
    }
    let Some(groups) = prop(u, "command")
        .filter(|c| truthy(Some(*c)))
        .and_then(|c| prop(c, "data"))
        .filter(|d| truthy(Some(*d)))
        .and_then(|d| prop(d, "groups"))
    else {
        return Ok(out);
    };
    for g in each(groups) {
        let Some(buckets) = prop(g, "buckets") else {
            continue;
        };
        for b in each(buckets) {
            if to_ps_string(prop(b, "window")) != "weekly" {
                continue;
            }
            let Some(f) = prop(b, "remaining_fraction").filter(|f| !f.is_null()) else {
                continue;
            };
            let number = match f {
                Value::Number(_) => true,
                Value::String(s) => !s.trim().is_empty(),
                _ => false,
            };
            if !number {
                return Err("remaining_fraction is not a number".into());
            }
            let left = ps_double(Some(f))?;
            // "NaN" and "Infinity" parse, and Max(0.0, NaN) is NaN: no figure, like text
            if !left.is_finite() {
                return Err("remaining_fraction is not a number".into());
            }
            out.push(UsageWindow {
                label: "week".into(),
                percent: (100.0 - 100.0 * left).max(0.0),
                resets_at: reset_date(prop(b, "reset_time"), env),
                severity: String::new(),
            });
        }
    }
    Ok(out)
}

/// `@($x)` of the objects in it: a list's, or the one.
fn each(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().filter(|x| x.is_object()).collect(),
        v if v.is_object() => vec![v],
        _ => Vec::new(),
    }
}

/// No agy at all: quiet, no line and nothing logged.
pub fn none() -> Value {
    fail_antigravity("no agy CLI", true)
}

/// What agy's end says, in the step's shape: its exit code and what it
/// wrote. Only the exit code is ever said of a failure.
pub fn answer(exit: i32, out: &str, env: &Env) -> Value {
    if exit != 0 {
        return fail_antigravity(&format!("agy exited {exit}"), false);
    }
    let u: Option<Value> = serde_json::from_str(out.trim_start_matches('\u{feff}')).ok();
    match u.as_ref().map(|u| windows(u, env)) {
        Some(Ok(w)) if !w.is_empty() => {
            json!({ "ok": true, "windows": windows_json(&w), "why": null, "quiet": false })
        }
        _ => fail_antigravity("no usage in its answer", false),
    }
}

/// The fetch: agy run to its end, ended at 20 s.
pub fn fetch(env: &Env, ctx: &Ctx) -> Value {
    let found = clifind::exe_pick(
        "antigravity",
        &clifind::Env::process(&env.user_home, &env.claude_home),
    );
    let Some(agy) = found
        .map(|p| std::path::PathBuf::from(p.path))
        .filter(|p| p.exists())
    else {
        return none();
    };
    match proc::run(proc::command(&agy, &["usage", "--json"]), ctx) {
        Ok(r) => answer(r.code.unwrap_or(-1), &r.out, env),
        Err(Cut::Start(_)) => fail_antigravity("agy did not start", false),
        Err(Cut::Timeout | Cut::Stopped) => fail_antigravity("agy gave no answer in 20 s", false),
    }
}
