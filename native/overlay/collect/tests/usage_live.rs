//! native/vectors/overlay-usage-live.json (tests/vectors/overlay-usage-live.ps1):
//! usage's asks (src/host/usage.rs) against Update-ChatOverlayUsage driven
//! through its fetch seams, under both flavours. Each pass's asks are
//! answered at once with the pass's scripted answers, as the seams answer
//! them: the step's own wait is the fake-step tests' (src/host/usage.rs).
//! The login's file is written into a data/ of the case's own under
//! CARGO_TARGET_TMPDIR, and only its write time is read; so are Codex's
//! rollouts, the newest's write time the busy cadence's.

mod common;

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::host::usage::{Ask, Cfg, Hold, UsageAsk, cred_stamp};
use chatq_overlay_collect::usage::UsageCache;
use chrono::{DateTime, FixedOffset, NaiveDateTime, Timelike, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

fn stamp(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// `ToUniversalTime().ToString('o')`
fn o(t: &Instant) -> String {
    format!(
        "{}.{:07}Z",
        t.format("%Y-%m-%dT%H:%M:%S"),
        t.nanosecond() / 100
    )
}

fn wall_o(t: Option<NaiveDateTime>, zone: Zone) -> Value {
    t.map_or(Value::Null, |t| Value::from(o(&zone.instant_of(&t))))
}

fn opt(s: &Option<String>) -> Value {
    s.clone().map_or(Value::Null, Value::from)
}

/// A case's data/, where `@/x` points.
fn data_dir(case: &Case, fl: Flavour) -> String {
    let name: String = case
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-usage-live")
        .join(common::edition(fl))
        .join(name);
    if root.exists() {
        fs::remove_dir_all(&root).expect("an old case folder goes");
    }
    let dir = root.join("data");
    fs::create_dir_all(&dir).expect("the case folder makes");
    common::native(&dir.to_string_lossy())
}

fn at(dir: &str, s: &str) -> PathBuf {
    match s.strip_prefix("@/") {
        Some(rest) => PathBuf::from(format!("{dir}{}{}", common::SEP, common::native(rest))),
        None => PathBuf::from(s),
    }
}

/// Write-NvOverlayUsageFiles, for the text files these cases write
fn write_files(files: Option<&Value>, dir: &str) {
    for f in files.and_then(Value::as_array).into_iter().flatten() {
        let p = at(dir, f["path"].as_str().expect("a path"));
        fs::create_dir_all(p.parent().expect("a folder")).expect("its folder makes");
        fs::write(&p, f["text"].as_str().unwrap_or_default()).expect("the file writes");
        if let Some(t) = f["mtime"].as_str() {
            let file = fs::File::options().write(true).open(&p).expect("it opens");
            file.set_modified(SystemTime::from(stamp(t)))
                .expect("its time sets");
        }
    }
}

/// The newest rollout's write time under `root`, as the cycle's list has
/// it first. Listed every pass: the cases' passes are 5 minutes apart,
/// PowerShell's own listing's cadence.
fn newest_rollout(root: &std::path::Path) -> Option<Instant> {
    let mut best: Option<Instant> = None;
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        let p = e.path();
        let t = if p.is_dir() {
            newest_rollout(&p)
        } else if p.extension().is_some_and(|x| x == "jsonl") {
            e.metadata()
                .and_then(|m| m.modified())
                .ok()
                .map(Instant::from)
        } else {
            None
        };
        best = best.max(t);
    }
    best
}

fn hold(h: Option<Hold>) -> Value {
    match h {
        None => Value::Null,
        Some(Hold::Backoff) => "backoff".into(),
        Some(Hold::Auth) => "auth".into(),
        Some(Hold::Server) => "server".into(),
    }
}

fn live(case: &Case, fl: Flavour) -> Value {
    let input = &case.input;
    let dir = data_dir(case, fl);
    let zone = Zone::Fixed(
        FixedOffset::east_opt(input["off"].as_i64().expect("off") as i32 * 60).expect("an offset"),
    );
    let cfg = Cfg::of(&input["config"]);
    // Antigravity's ask and state are in the answer where the config names its flag
    let has_ag = input["config"].get("antigravityUsage").is_some();
    assert!(cfg.seconds > 0.0, "{}: no usageSeconds", case.name);
    let claude_home = at(&dir, "@/claude");
    let cx_home = at(&dir, "@/codex").to_string_lossy().into_owned();
    let cred = || cred_stamp(&claude_home);
    let mut st = UsageAsk::default();
    let mut cache = UsageCache::default();
    let mut out = Vec::new();
    for p in input["passes"].as_array().expect("passes") {
        let now = zone.wall(stamp(p["now"].as_str().expect("now")));
        let flag = |k: &str| p.get(k).and_then(Value::as_bool).unwrap_or(false);
        write_files(p.get("files"), &dir);
        if flag("refresh") {
            st.request(now, cfg, &mut cache);
        }
        st.relogin(now, cfg, cred);
        let newest = newest_rollout(&at(&dir, "@/codex/sessions")).map(|t| zone.wall(t));
        let ask = st.due(now, cfg, flag("busy"), flag("codexBusy"), newest, zone);
        let mut logs = Vec::new();
        if ask.any() {
            let part = |on: bool, k: &str| if on { p[k].clone() } else { Value::Null };
            let got = Ok(json!({
                "claude": part(ask.claude, "claude"),
                "copilot": part(ask.copilot, "copilot"),
                "codex": part(ask.codex, "codex"),
                "antigravity": part(ask.antigravity, "antigravity"),
            }));
            logs = st.take(now, cfg, ask, &got, &cx_home, cred, zone);
        }
        let shown = st.shown(now, cfg, zone);
        let mut usage: Vec<Value> = shown
            .adopted
            .live
            .iter()
            .map(|u| {
                let mut u = u.clone();
                if let Some(h) = u["home"]
                    .as_str()
                    .and_then(|h| h.strip_prefix(dir.as_str()))
                {
                    u["home"] = Value::from(format!("@{}", h.replace('\\', "/")));
                }
                u
            })
            .collect();
        // the pass's own stamp (usage::update), on what the asks show
        chatq_overlay_collect::usage::stamp_spent(&mut cache.spent, &mut usage);
        let Ask {
            claude,
            copilot,
            codex,
            antigravity,
        } = ask;
        let (c, x, g, a) = (&st.claude, &st.codex, &st.copilot, &st.antigravity);
        let mut row = json!({
            "asked": { "claude": claude, "copilot": copilot, "codex": codex },
            "claude": { "triedAt": wall_o(c.tried_at, zone), "holdUntil": wall_o(c.hold_until, zone),
                        "holdKind": hold(c.hold_kind), "why": opt(&c.why), "fails": c.fails,
                        "authHeld": c.auth_stamp != 0 },
            "codex": { "triedAt": wall_o(x.lane.tried_at, zone),
                       "holdUntil": wall_o(x.lane.hold_until, zone),
                       "why": opt(&x.lane.why), "fails": x.lane.fails },
            "copilot": { "triedAt": wall_o(g.tried_at, zone), "why": opt(&g.why) },
            "note": opt(&st.note(now, zone)),
            "usageWhy": shown.why, "liveHold": shown.hold, "logs": logs, "usage": usage,
        });
        if has_ag {
            row["asked"]["antigravity"] = antigravity.into();
            row["antigravity"] = json!({ "triedAt": wall_o(a.tried_at, zone),
                "holdUntil": wall_o(a.hold_until, zone), "why": opt(&a.why), "fails": a.fails });
        }
        out.push(row);
    }
    Value::Array(out)
}

#[test]
fn overlay_usage_live_vectors() {
    let mut r = Report::new("overlay-usage-live.json");
    for case in common::load("overlay-usage-live") {
        for fl in case.flavours() {
            r.check(&case, fl, &live(&case, fl));
        }
    }
    r.finish();
}
