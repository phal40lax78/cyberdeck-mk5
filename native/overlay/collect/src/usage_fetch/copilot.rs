//! Copilot's quota, asked of the GitHub CLI as
//! [Start-ChatqCopilotFetch](src/overlay-data.ps1) asks it - `gh api
//! copilot_internal/user`; gh keeps its own login and hands none of it
//! over, so this process never sees a token - and read as
//! [Complete-ChatqCopilotFetch](src/overlay-data.ps1) reads it.
//! No gh (`CHATQ_GH` names another), or one not logged in, is no Copilot
//! line. Deferred: DEFERRED.md "Copilot usage without the GitHub CLI"

use super::proc::{self, Cut};
use super::{Ctx, fail_copilot, windows_json};
use crate::queue::prop;
use crate::types::Env;
use crate::usage::UsageWindow;
use chatq_core::blockscan::ps_double;
use chatq_core::json::{to_ps_string, truthy};
use chrono::{NaiveDate, TimeZone, Utc};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

static QUIET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)gh auth login|HTTP 404|HTTP 401").expect("a valid pattern"));

/// [ConvertFrom-ChatqCopilotQuota](src/overlay-data.ps1): premium first, a
/// kind unlimited or not in the plan (entitlement 0) left out, the percent
/// used what is not remaining, the month's reset at midnight UTC.
pub fn quota(u: &Value) -> Result<Vec<UsageWindow>, String> {
    let mut out = Vec::new();
    let Some(snaps) = prop(u, "quota_snapshots").filter(|s| truthy(Some(*s))) else {
        return Ok(out);
    };
    let reset = prop(u, "quota_reset_date")
        .filter(|d| truthy(Some(*d)))
        .and_then(|d| NaiveDate::parse_from_str(&to_ps_string(Some(d)), "%Y-%m-%d").ok())
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| Utc.from_utc_datetime(&d));
    for (key, label) in [
        ("premium_interactions", "premium"),
        ("chat", "chat"),
        ("completions", "code"),
    ] {
        let Some(s) = prop(snaps, key).filter(|s| truthy(Some(*s))) else {
            continue;
        };
        if truthy(prop(s, "unlimited")) || ps_double(prop(s, "entitlement"))? == 0.0 {
            continue;
        }
        let Some(left) = prop(s, "percent_remaining").filter(|v| !v.is_null()) else {
            continue;
        };
        out.push(UsageWindow {
            label: label.into(),
            percent: (100.0 - ps_double(Some(left))?).max(0.0),
            resets_at: reset,
            severity: String::new(),
        });
    }
    Ok(out)
}

/// What gh's end says, in the step's shape: its exit code and what it
/// wrote. Not logged in, or no Copilot on the account, is quiet: no line,
/// and no nagging.
pub fn answer(exit: i32, out: &str, err: &str) -> Value {
    if exit != 0 {
        let why = err.split('\n').find(|l| !l.trim().is_empty()).unwrap_or("");
        return fail_copilot(&format!("gh: {why}"), QUIET.is_match(err));
    }
    let u: Option<Value> = serde_json::from_str(out.trim_start_matches('\u{feff}')).ok();
    match u.as_ref().map(quota).transpose() {
        Err(e) => fail_copilot(&format!("gh: {e}"), false),
        Ok(Some(w)) if !w.is_empty() => {
            json!({ "ok": true, "windows": windows_json(&w), "why": null, "quiet": false })
        }
        Ok(_) => fail_copilot("no Copilot quota in the answer", true),
    }
}

/// The fetch: gh run to its end, ended at 20 s.
pub fn fetch(_env: &Env, ctx: &Ctx) -> Value {
    let Some(gh) = proc::find_gh() else {
        return fail_copilot("no GitHub CLI", true);
    };
    match proc::run(proc::command(&gh, &["api", "copilot_internal/user"]), ctx) {
        Ok(r) => answer(r.code.unwrap_or(-1), &r.out, &r.err),
        Err(Cut::Start(e)) => fail_copilot(&format!("gh: {e}"), false),
        Err(Cut::Timeout | Cut::Stopped) => fail_copilot("gh gave no answer in 20 s", false),
    }
}
