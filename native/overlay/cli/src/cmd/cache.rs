//! chatcache: which Claude chats' prompt cache is still warm
//! (the oracle is native/vectors/cli-cache.json).

use super::digest::{clip, leaf_of, live_status};
use super::rows::{self, Ctx};
use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::json::get;
use chatq_core::live::index::{IndexRow, to_int};
use chatq_core::time::{Instant, parse_text};
use chatq_core::usagehist::format_count;
use chrono::Duration;
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a cache pattern")
}

static STAMP: LazyLock<Regex> = LazyLock::new(|| regex(r#""timestamp":"([^"]*)""#));
static MADE: LazyLock<Regex> = LazyLock::new(|| regex(r#""cache_creation_input_tokens":(\d+)"#));
static READ: LazyLock<Regex> = LazyLock::new(|| regex(r#""cache_read_input_tokens":(\d+)"#));
static HOUR: LazyLock<Regex> = LazyLock::new(|| regex(r#""ephemeral_1h_input_tokens":(\d+)"#));
static WROTE_HOUR: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"(?i)"ephemeral_1h_input_tokens":\s*[1-9]"#));

/// What a transcript's tail says of its prompt cache.
struct Usage {
    at: Instant,
    /// when the request that brought the last reply was sent
    sent: Instant,
    tokens: i64,
    wrote_1h: bool,
}

/// The cache use of a transcript: the last 512 KB, walked backwards.
fn usage(ctx: &Ctx, path: &Path) -> Option<Usage> {
    let (text, whole) = rows::tail(path, 524_288, ctx.fl)?;
    let mut lines: Vec<&str> = text.split('\n').collect();
    // the first line of a tail starts mid-record
    if !whole && !lines.is_empty() {
        lines.remove(0);
    }
    let mut last: Option<(Instant, i64)> = None;
    let (mut sent, mut met_sent, mut wrote) = (None, false, false);
    for line in lines.into_iter().rev() {
        if last.is_some()
            && !met_sent
            && line.contains(r#""type":"user""#)
            && !line.contains(r#""role":"assistant""#)
            && !line.contains(r#""isSidechain":true"#)
        {
            met_sent = true;
            sent = STAMP.captures(line).and_then(|m| parse_text(&m[1], ctx.fl));
            if wrote {
                break;
            }
            continue;
        }
        if !line.contains(r#""usage""#)
            || !line.contains(r#""type":"assistant""#)
            || line.contains(r#""isSidechain":true"#)
            || line.contains(r#""model":"<synthetic>""#)
        {
            continue;
        }
        if last.is_some() {
            if WROTE_HOUR.is_match(line) {
                wrote = true;
                if met_sent {
                    break;
                }
            }
            continue;
        }
        let (at, made, read, hour) = match serde_json::from_str::<Value>(line) {
            Ok(o) => {
                let Some(u) = o.get("message").and_then(|m| m.get("usage")) else {
                    continue;
                };
                let n = |v: Option<&Value>| {
                    v.and_then(|v| to_int(v, "System.Int64", i64::MIN, i64::MAX, ctx.fl).ok())
                        .unwrap_or(0)
                };
                (
                    o["timestamp"].as_str().unwrap_or("").to_string(),
                    n(get(Some(u), "cache_creation_input_tokens")),
                    n(get(Some(u), "cache_read_input_tokens")),
                    n(get(
                        get(Some(u), "cache_creation"),
                        "ephemeral_1h_input_tokens",
                    )),
                )
            }
            // cut or odd JSON: the figures off the text, the last of each
            Err(_) => {
                let of = |rx: &Regex| {
                    rx.captures_iter(line)
                        .last()
                        .map(|m| m[1].to_string())
                        .unwrap_or_default()
                };
                let n = |rx: &Regex| of(rx).parse().unwrap_or(0);
                (of(&STAMP), n(&MADE), n(&READ), n(&HOUR))
            }
        };
        let Some(at) = parse_text(&at, ctx.fl) else {
            continue;
        };
        wrote |= hour > 0;
        last = Some((at, made + read));
    }
    let (at, tokens) = last?;
    Some(Usage {
        at,
        sent: sent.unwrap_or(at),
        tokens,
        wrote_1h: wrote,
    })
}

pub struct Chat {
    pub row: IndexRow,
    /// busy, warm or cold
    pub state: &'static str,
    pub last_at: Instant,
    /// the TTL in minutes, where the usage was read
    pub ttl: Option<i64>,
    pub expires: Option<Instant>,
    pub remaining: Duration,
    /// what a cold resume sends again
    pub tokens: Option<i64>,
}

/// The caches over the last 24 hours; `busy` is the ids, in lower case, of the
/// sessions at work. Busy, then warm by the time left, then cold.
pub fn state(ctx: &Ctx, rows: Vec<IndexRow>, all: bool, busy: &HashSet<String>) -> Vec<Chat> {
    let mut chats: Vec<Chat> = rows::select_in_project(ctx, rows, all)
        .into_iter()
        .filter(|r| !r.hidden)
        .filter_map(|r| {
            let when = ctx.when(&r)?;
            let at_work = busy.contains(&r.id.to_lowercase());
            if !at_work && when < ctx.now - Duration::hours(24) {
                return None;
            }
            let u = (at_work || when >= ctx.now - Duration::hours(1))
                .then(|| usage(ctx, Path::new(&r.path)))
                .flatten();
            let mut c = Chat {
                state: "cold",
                last_at: when,
                ttl: None,
                expires: None,
                remaining: Duration::zero(),
                tokens: None,
                row: r,
            };
            if let Some(u) = u {
                let ttl = if u.wrote_1h { 60 } else { 5 };
                let expires = u.sent + Duration::minutes(ttl);
                c.last_at = u.at;
                c.ttl = Some(ttl);
                c.expires = Some(expires);
                c.remaining = (expires - ctx.now).max(Duration::zero());
                c.tokens = Some(u.tokens);
                if u.tokens > 0 && c.remaining > Duration::zero() {
                    c.state = "warm";
                }
            }
            if at_work {
                c.state = "busy";
            }
            Some(c)
        })
        .collect();
    let rank = |s: &str| match s {
        "busy" => 0,
        "warm" => 1,
        _ => 2,
    };
    // Title then Id break a tie
    let names = |c: &Chat| (c.row.title.to_lowercase(), c.row.id.to_lowercase());
    chats.sort_by(|a, b| {
        rank(a.state)
            .cmp(&rank(b.state))
            .then_with(|| match a.state {
                "warm" => a.remaining.cmp(&b.remaining),
                _ => b.last_at.cmp(&a.last_at),
            })
            .then_with(|| names(a).cmp(&names(b)))
    });
    chats
}

/// The ids of the live sessions whose status is busy.
fn at_work(live: HashMap<String, String>) -> HashSet<String> {
    live.into_iter()
        .filter(|(_, s)| rows::same(s, "busy"))
        .map(|(id, _)| id)
        .collect()
}

pub fn run(r: &Request) -> i32 {
    let provider = r.list("Provider");
    out::line("");
    if !provider.is_empty() && !provider.iter().any(|p| rows::same(p, "claude")) {
        out::say(
            "  Codex is not covered by the prompt cache check; only Claude is",
            Colour::Yellow,
        );
        out::line("");
        return 0;
    }
    let Some(ctx) = Ctx::of(r) else { return 1 };
    let all_projects = r.flag("AllProjects");
    let rows = rows::sync_said(&ctx, &["claude"], false).rows;
    let busy = at_work(live_status(&ctx));
    let chats = state(&ctx, rows, all_projects, &busy);
    out::say(
        "  prompt cache  ·  Claude only, Codex is not covered  ·  last 24 hours",
        Colour::Cyan,
    );
    if chats.is_empty() {
        out::say("  no Claude chats in that time", Colour::DarkGray);
        out::line("");
        return 0;
    }
    let width = out::width();
    let leaf = if all_projects { 16 } else { 0 };
    let live: Vec<&Chat> = chats.iter().filter(|c| c.state != "cold").collect();
    if live.is_empty() {
        out::say("  no chat has a warm cache", Colour::DarkGray);
    } else {
        // 2 + status 26 + 2 + tokens 7 + 2 + leaf + title
        let room = width.saturating_sub(39 + if leaf > 0 { leaf + 2 } else { 0 });
        out::say(
            &format!("  {:<26}  {:>7}  chat", "status", "cached"),
            Colour::DarkGray,
        );
        for c in &live {
            let secs = c.remaining.num_seconds();
            let left = if secs < 60 {
                format!("{secs}s")
            } else {
                format!("{}m", secs / 60)
            };
            let kind = match c.ttl {
                Some(60) => " (1h cache)",
                Some(_) => " (5m cache)",
                None => "",
            };
            let (status, tone) = if c.state == "busy" {
                (format!("at work now{kind}"), Colour::Green)
            } else {
                let tone = if secs < 120 {
                    Colour::Yellow
                } else {
                    Colour::Gray
                };
                (format!("warm {left} left{kind}"), tone)
            };
            let tokens = c.tokens.map_or_else(|| "?".to_string(), format_count);
            let folder = if leaf > 0 {
                format!("{}  ", out::cell(&leaf_of(&ctx, &c.row), leaf))
            } else {
                String::new()
            };
            out::part(&format!("  {status:<26}  {tokens:>7}  "), tone);
            out::line(&format!("{folder}{}", clip(&c.row.title, room)));
        }
    }
    let cold = chats.len() - live.len();
    if cold > 0 {
        out::say(
            &format!("  {cold} cold - a resume sends the whole prompt again"),
            Colour::DarkGray,
        );
    }
    out::line("");
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::time::Flavour;
    use serde_json::json;

    const NOW: &str = "2026-11-02T03:00:00Z";

    fn reply(ago: i64, read: i64, made: i64, hour: i64) -> Value {
        let at = rows::test::instant(NOW) - Duration::minutes(ago);
        json!({"type": "assistant", "isSidechain": false,
            "timestamp": at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            "message": {"role": "assistant", "model": "claude-opus-5",
                "content": [{"type": "text", "text": "x"}],
                "usage": {"cache_creation_input_tokens": made, "cache_read_input_tokens": read,
                    "cache_creation": {"ephemeral_1h_input_tokens": hour}}}})
    }

    /// The one chat of `lines`, its state at [NOW].
    fn one(name: &str, lines: &[String], busy: bool, when: Option<&str>) -> Vec<Chat> {
        let dir = std::env::temp_dir().join(format!("chatq-cache-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = rows::test::instant(NOW);
        let ctx = rows::test::ctx(&dir, Flavour::Desktop, "C:\\p", now);
        let chats = json!([{"at": "a.jsonl", "id": "aa", "title": "one", "lines": lines,
            "mtimeAgo": 60, "ago": 60, "cwd": "C:\\p", "provider": "claude"}]);
        let mut rows = rows::test::rows(&dir, &chats, now);
        if let Some(when) = when {
            rows[0].when = when.to_string();
        }
        let busy = busy.then(|| "aa".to_string()).into_iter().collect();
        let got = state(&ctx, rows, false, &busy);
        let _ = std::fs::remove_dir_all(&dir);
        got
    }

    #[test]
    fn a_reply_is_read_behind_a_long_record_and_with_keys_a_and_a() {
        let long =
            json!({"type": "user", "message": {"role": "user", "content": "y".repeat(700_000)}});
        let mut said = reply(1, 60_000, 800, 0);
        said["zz"] = json!({"a": 1, "A": 2});
        let c = one("long", &[long.to_string(), said.to_string()], false, None);
        assert_eq!((c[0].state, c[0].tokens), ("warm", Some(60_800)));
        assert_eq!(c[0].remaining.num_seconds(), 240);
    }

    #[test]
    fn a_one_hour_write_holds_past_many_replies_that_only_read() {
        let mut lines = vec![reply(30, 10_000, 40_000, 40_000).to_string()];
        lines.extend((0..25).map(|i| reply(29 - i / 2, 60_000, 0, 0).to_string()));
        let c = one("hour", &lines, false, None);
        assert_eq!(
            (c[0].state, c[0].ttl, c[0].tokens),
            ("warm", Some(60), Some(60_000))
        );
    }

    #[test]
    fn a_crlf_transcript_is_read() {
        let lines = [format!("{}\r", reply(2, 40_000, 500, 500))];
        let c = one("crlf", &lines, false, None);
        assert_eq!(
            (c[0].state, c[0].ttl, c[0].tokens),
            ("warm", Some(60), Some(40_500))
        );
    }

    #[test]
    fn a_chat_at_work_with_no_reply_is_busy_with_no_size_or_cache_kind() {
        let ask = json!({"type": "user", "message": {"role": "user", "content": "go"}});
        let c = one("noreply", &[ask.to_string()], true, None);
        assert_eq!((c[0].state, c[0].ttl, c[0].tokens), ("busy", None, None));
        assert_eq!(c[0].remaining, Duration::zero());
    }

    #[test]
    fn a_row_with_no_readable_date_is_left_out() {
        let lines = [reply(1, 1000, 0, 0).to_string()];
        assert_eq!(one("dated", &lines, false, None).len(), 1);
        assert!(one("nodate", &lines, false, Some("not a date")).is_empty());
    }

    #[test]
    fn only_a_live_session_that_is_busy_marks_a_chat_busy() {
        let live = [("aa", "busy"), ("bb", "waiting"), ("cc", "idle")]
            .map(|(id, s)| (id.to_string(), s.to_string()));
        assert_eq!(at_work(live.into()), HashSet::from(["aa".to_string()]));
        // a registry entry whose process is gone is no live session
        let dir = std::env::temp_dir().join(format!("chatq-cache-dead-{}", std::process::id()));
        let sessions = dir.join(".claude").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        let gone = json!({"pid": 999_999_999, "sessionId": "dd", "status": "busy",
            "kind": "interactive", "cwd": "C:\\p"});
        std::fs::write(sessions.join("999999999.json"), gone.to_string()).unwrap();
        let ctx = rows::test::ctx(&dir, Flavour::Desktop, "C:\\p", rows::test::instant(NOW));
        assert!(live_status(&ctx).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// native/vectors/cli-cache.json: each chat's state, times and tokens.
    #[test]
    fn the_cache_states_are_the_powershells() {
        rows::test::replay("cli-cache", |dir, fl, input, now| {
            let ctx = rows::test::ctx(dir, fl, input["cwd"].as_str().unwrap(), now);
            let rows = rows::test::rows(dir, &input["chats"], now);
            let busy = input["busy"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_lowercase))
                .collect();
            let time =
                |t: Option<Instant>| t.map_or(String::new(), |t| ctx.clock(t, "%Y-%m-%d %H:%M:%S"));
            state(&ctx, rows, input["allProjects"] == true, &busy)
                .iter()
                .map(|c| {
                    json!([
                        c.row.id,
                        c.state,
                        time(Some(c.last_at)),
                        c.ttl.map_or(String::new(), |t| t.to_string()),
                        time(c.expires),
                        c.remaining.num_seconds(),
                        c.tokens.map_or(String::new(), |t| t.to_string())
                    ])
                })
                .collect()
        });
    }
}
