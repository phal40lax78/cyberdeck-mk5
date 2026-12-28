//! native/vectors/overlay-usage-fetch.json (tests/vectors/overlay-usage-fetch.ps1):
//! what each provider's recorded raw reply becomes in the answer the host
//! takes in (src/usage_fetch/), against PowerShell's own fetch reading the
//! same reply, under both flavours. Only the reading of a reply is pinned:
//! the network, gh, codex app-server, agy and the Keychain are never asked.

mod common;

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::types::Env;
use chatq_overlay_collect::usage_fetch::{antigravity, claude, codex, copilot};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Value, json};

/// 2026-10-20T03:00:00Z, 12:00 in Korea.
fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-10-20T03:00:00Z")
        .expect("a stamp")
        .with_timezone(&Utc)
}

fn env(fl: Flavour) -> Env {
    Env {
        fl,
        zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("an offset")),
        culture: Culture::invariant(),
        claude_home: "C:\\nv\\claude".into(),
        codex_home: "C:\\nv\\codex".into(),
        copilot_home: "C:\\nv\\copilot".into(),
        user_home: "C:\\nv".into(),
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn token(raw: &str) -> Value {
    match claude::token_of(raw, now().timestamp_millis()) {
        Ok(t) => json!({ "token": t, "why": null, "auth": false }),
        Err((why, auth)) => json!({ "token": null, "why": why, "auth": auth }),
    }
}

fn answer(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    match text(&i["do"]) {
        "claude" => claude::answer(
            i["status"].as_u64().expect("a status") as u16,
            i["retryAfter"].as_str(),
            text(&i["body"]),
            now(),
            &env(fl),
        ),
        "token" => token(text(&i["raw"])),
        "keychain" => {
            let exit = i["exit"].as_i64().expect("an exit code") as i32;
            match claude::keychain_said(Some(exit), text(&i["raw"]).to_string()) {
                claude::Login::Text(t) => token(&t),
                claude::Login::None => token(""),
                _ => panic!("a refusal has no vector"),
            }
        }
        "copilot" => copilot::answer(
            i["exit"].as_i64().expect("an exit code") as i32,
            text(&i["out"]),
            text(&i["err"]),
        ),
        "codex" => codex::answer(
            i["why"].as_str(),
            Some(&i["result"]).filter(|r| !r.is_null()),
            i["error"].as_str(),
        ),
        "antigravity" => match i["exit"].as_i64() {
            None => antigravity::none(),
            Some(exit) => antigravity::answer(exit as i32, text(&i["out"]), &env(fl)),
        },
        other => panic!("no such do: {other}"),
    }
}

#[test]
fn overlay_usage_fetch_vectors() {
    let mut r = Report::new("overlay-usage-fetch.json");
    for case in common::load("overlay-usage-fetch") {
        for fl in case.flavours() {
            r.check(&case, fl, &answer(&case, fl));
        }
    }
    r.finish();
}
