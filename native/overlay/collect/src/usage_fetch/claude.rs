//! Claude's usage endpoint, asked as [Start-ChatqUsageFetch](src/overlay-data.ps1)
//! asks it and its reply read as [Complete-ChatqUsageFetch](src/overlay-data.ps1)
//! reads it. The login's token is read here and in [crate::sys::http]'s
//! request alone - only the fetch thread reads the token; the host itself
//! never opens `.credentials.json` ([crate::host::usage]) - held nowhere
//! else: never logged, never written, never handed to a child process, and
//! never refreshed (a refresh rotates the refresh token too, which would
//! sign Claude Code itself out).

use super::{Ctx, fail_claude, windows_json};
use crate::types::Env;
use crate::usage::from_utilization;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

const HOST: &str = "api.anthropic.com";
const PATH: &str = "/api/oauth/usage";

/// [Get-ChatqClaudeToken](src/overlay-data.ps1) over the file's text: the
/// access token, or why there is none and whether that is a refusal of the
/// login (`auth`: it expired - Claude Code renews it when it next runs).
pub fn token_of(raw: &str, now_ms: i64) -> Result<String, (String, bool)> {
    const NONE: &str = "no Claude login found";
    let none = || (NONE.to_string(), false);
    let raw = raw.trim_start_matches('\u{feff}');
    if raw.is_empty() {
        return Err(none());
    }
    let o: Value = serde_json::from_str(raw).map_err(|_| none())?;
    let c = o.get("claudeAiOauth").ok_or_else(none)?;
    let tok = c
        .get("accessToken")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .ok_or_else(none)?;
    let expires = c
        .get("expiresAt")
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
        .filter(|e| *e != 0);
    if expires.is_some_and(|e| e < now_ms + 30_000) {
        return Err((
            "the login expired - Claude Code renews it when it next runs".into(),
            true,
        ));
    }
    Ok(tok.to_string())
}

/// [Get-ChatqRetryAfter](src/overlay-data.ps1): the seconds a Retry-After
/// asks for - a number of seconds, or a date (never less than 0) - or None.
pub fn retry_after(h: &str, now: DateTime<Utc>) -> Option<f64> {
    let h = h.trim();
    if let Ok(s) = h.parse::<u64>() {
        return Some(s as f64);
    }
    let at = DateTime::parse_from_rfc2822(h).ok()?;
    Some((at.with_timezone(&Utc) - now).num_milliseconds().max(0) as f64 / 1000.0)
}

/// What the endpoint's reply says, in the step's shape: `status`, the
/// Retry-After header's text and the body.
pub fn answer(
    status: u16,
    retry: Option<&str>,
    body: &str,
    now: DateTime<Utc>,
    env: &Env,
) -> Value {
    if status == 200 {
        let u: Option<Value> = serde_json::from_str(body.trim_start_matches('\u{feff}')).ok();
        return match from_utilization(u.as_ref(), env) {
            Err(e) => fail_claude(&e),
            Ok(w) if w.is_empty() => json!({ "ok": false, "status": 200, "windows": [],
                "why": "the usage answer held no windows", "retryAfter": null, "auth": false }),
            Ok(w) => json!({ "ok": true, "status": 200, "windows": windows_json(&w),
                "why": null, "retryAfter": null, "auth": false }),
        };
    }
    let ra = retry
        .and_then(|h| retry_after(h, now))
        .filter(|r| *r != 0.0);
    json!({ "ok": false, "status": status, "windows": [],
        "why": format!("the usage endpoint answered {status}"),
        "retryAfter": ra, "auth": matches!(status, 401 | 403) })
}

/// The fetch: the token from `home`'s `.credentials.json`, one GET.
pub fn fetch(home: &str, version: &str, env: &Env, ctx: &Ctx) -> Value {
    let file = Path::new(home).join(".credentials.json");
    let raw = std::fs::read(&file)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let now = Utc::now();
    let tok = match token_of(&raw, now.timestamp_millis()) {
        Ok(t) => t,
        Err((why, auth)) => {
            let mut v = fail_claude(&why);
            v["auth"] = Value::Bool(auth);
            return v;
        }
    };
    let ua = format!("Chat-Session-Agent-Mk5/{version}");
    let auth = format!("Bearer {tok}");
    let headers = [
        ("Authorization", auth.as_str()),
        ("anthropic-beta", "oauth-2025-04-20"),
        ("User-Agent", ua.as_str()),
    ];
    let limit = ctx.left().max(Duration::from_secs(1));
    match crate::sys::http::get(HOST, PATH, &headers, limit) {
        Ok(r) => answer(
            r.status,
            r.retry_after.as_deref(),
            &String::from_utf8_lossy(&r.body),
            Utc::now(),
            env,
        ),
        Err(e) => fail_claude(&e),
    }
}
