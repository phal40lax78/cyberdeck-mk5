// What Send will do, said before it is pressed:
// `Get-ChatConsoleSendPreview` of the WPF console ported. The one sentence
// under the prompt is drawn on every key, so it is a function of values, not
// of the window: the chat, the plan the When choice made
// ([super::when::Plan]), the provider's block, the queue ahead and the watcher.
// The branches of its first clause run in the PowerShell's order, and the
// first that holds speaks: a time the plan itself holds back, a provider
// outage, a refused login, a probe that failed, a limit still ahead, jobs
// queued ahead, a job running, none of these.
//
// PowerShell's `-eq` and `-in` ignore case, so the kinds and states here are
// compared so too.

use super::job_status::overlay_when;
use super::when::Plan;
use chrono::{Duration, NaiveDateTime};

/// The chat Send goes to: the function's `-Target`.
#[derive(Clone, Debug, Default)]
pub struct Target {
    /// `chat` or `new`.
    pub kind: String,
    /// `busy`, `waiting`, `idle`, `cutoff`, or none when no window has it.
    pub live: Option<String>,
    /// `claude` or `codex`; none is Claude.
    pub provider: Option<String>,
}

/// A provider's block: the function's `-Block`, `@{ Until; Type; [Why] }`.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub kind: Option<String>,
    pub until: Option<NaiveDateTime>,
    pub why: Option<String>,
}

/// Where the queue stands: `-Ahead`, `-Watcher`, `-Running` and the clock.
#[derive(Clone, Copy, Debug)]
pub struct Queue {
    pub ahead: i32,
    pub watcher: bool,
    pub running: i32,
    /// the N the watcher runs with ([chatq_core::board::NO_CAP] is no
    /// limit); 1 says the words it always did
    pub slots: u32,
    pub now: NaiveDateTime,
}

fn is(v: &Option<String>, word: &str) -> bool {
    v.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(word))
}

fn hhmm(t: NaiveDateTime) -> String {
    t.format("%H:%M").to_string()
}

pub fn send_preview(
    target: Option<&Target>,
    plan: &Plan,
    block: Option<&Block>,
    queue: Queue,
) -> String {
    let Some(target) = target else {
        return "pick a chat on the left, or + New chat".to_string();
    };
    if let Some(e) = plan.error.as_deref().filter(|e| !e.is_empty()) {
        return e.to_string();
    }
    let Queue {
        ahead,
        watcher,
        running,
        slots,
        now,
    } = queue;
    let mut bits: Vec<String> = Vec::new();
    let until_ahead = block.and_then(|b| b.until).filter(|u| *u > now);
    if let Some(nb) = plan.not_before {
        bits.push(format!("sends {} at the earliest", overlay_when(nb, now)));
    } else if block.is_some_and(|b| is(&b.kind, "overloaded")) && is(&target.provider, "codex") {
        // a Codex outage waits on no status page, only on tries after 1, 2,
        // 5, 10, then every 15 minutes (Test-ChatqOutageOver)
        bits.push("Codex is overloaded - sends once a try gets through, after 1, 2, 5, 10, then every 15 min".to_string());
    } else if block.is_some_and(|b| is(&b.kind, "overloaded")) {
        bits.push("Claude is overloaded - sends once status.claude.com has it back".to_string());
    } else if let Some(b) = block.filter(|b| is(&b.kind, "login needed")) {
        // a refused login and a probe that failed hold the queue too, but no
        // limit is over at their time: the watcher only looks again then
        let said = b
            .why
            .as_deref()
            .filter(|w| {
                !w.is_empty() && !w.eq_ignore_ascii_case("probe") && !w.eq_ignore_ascii_case("run")
            })
            .unwrap_or("login refused");
        bits.push(format!(
            "{said} - log in or check the subscription; sends once the login works again, looked at every 15 min"
        ));
    } else if let Some(u) = block
        .filter(|b| is(&b.kind, "probe failed"))
        .and_then(|b| b.until)
    {
        bits.push(format!(
            "the limit could not be checked - looked at again {}",
            hhmm(u)
        ));
    } else if let Some(u) = until_ahead {
        bits.push(format!(
            "limited until {} - sends {}",
            hhmm(u),
            hhmm(u + Duration::minutes(1))
        ));
    } else if !plan.first && ahead > 0 {
        bits.push(format!("after the {ahead} queued ahead of it"));
    } else if running != 0 {
        bits.push(if slots >= chatq_core::board::NO_CAP {
            format!("sends once #{running}, running now, ends - one job per chat runs at a time")
        } else if slots > 1 {
            format!(
                "sends once #{running}, running now, ends - up to {slots} jobs run at once, one per chat"
            )
        } else {
            format!("sends once #{running}, running now, ends - one job runs at a time")
        });
    } else {
        bits.push("sends within a few seconds".to_string());
    }
    if target.kind.eq_ignore_ascii_case("new") {
        bits.push(
            "a new chat - a VS Code window on that folder is offered a reload to pick it up"
                .to_string(),
        );
    } else if is(&target.live, "busy") || is(&target.live, "waiting") {
        let every = if plan.send_now {
            ", looked at every 30 s"
        } else {
            ""
        };
        bits.push(format!(
            "that chat is working in VS Code - it goes once the chat is idle{every}"
        ));
    } else if is(&target.live, "idle") || is(&target.live, "cutoff") {
        bits.push("open in VS Code - reload that window to see the reply".to_string());
    }
    if !watcher {
        bits.push("the watcher starts for it".to_string());
    }
    bits.join(" - ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use serde_json::{Value, json};

    fn local(v: &Value) -> Option<NaiveDateTime> {
        v.as_str()
            .map(|s| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap())
    }

    fn word(v: &Value) -> Option<String> {
        v.as_str().map(str::to_string)
    }

    #[test]
    fn every_preview_case_says_what_powershell_said() {
        let n = testkit::check("preview", |input: &Value| -> Value {
            let t = &input["target"];
            let target = (!t.is_null()).then(|| Target {
                kind: word(&t["kind"]).unwrap_or_default(),
                live: word(&t["live"]),
                provider: word(&t["provider"]),
            });
            let p = &input["plan"];
            let plan = Plan {
                error: word(&p["error"]),
                not_before: local(&p["notBefore"]),
                first: p["first"].as_bool().unwrap(),
                send_now: p["sendNow"].as_bool().unwrap(),
            };
            let b = &input["block"];
            let block = (!b.is_null()).then(|| Block {
                kind: word(&b["type"]),
                until: local(&b["until"]),
                why: word(&b["why"]),
            });
            let queue = Queue {
                ahead: input["ahead"].as_i64().unwrap() as i32,
                watcher: input["watcher"].as_bool().unwrap(),
                running: input["running"].as_i64().unwrap() as i32,
                slots: input["slots"].as_u64().map_or(1, |n| n as u32),
                now: local(&input["now"]).unwrap(),
            };
            json!(send_preview(target.as_ref(), &plan, block.as_ref(), queue))
        });
        assert!(n >= 80, "cases: {n}");
    }
}
