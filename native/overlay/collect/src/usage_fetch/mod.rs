//! Usage's fetch in Rust (SPEC 3.9): what the PowerShell usage step
//! (`Invoke-ChatOverlayUsageStep`) was - Claude's endpoint, `gh api` and
//! `codex app-server`, asked side by side - now run by the host on threads
//! of its own ([crate::host::usage::Net]), no step process between. The
//! answer is the step's, key for key:
//!
//! ```text
//! {claude:      {ok, status, windows, why, retryAfter, auth},
//!  copilot:     {ok, windows, why, quiet},
//!  codex:       {ok, windows, planType, why, quiet},
//!  antigravity: {ok, windows, why, quiet}}
//! ```
//!
//! each window `{label, percent, resetsAt (ISO, UTC), severity}`, a
//! provider not asked null. [ask] runs each asked provider on a thread of
//! its own and waits for it to its own deadline ([Limits]): one that is
//! slow, fails or panics is that provider's failure alone. The fetch itself
//! is behind [Fetch], so the host's tests ask no network; [Real] is the one
//! that does. What a reply means - [claude::answer], [copilot::answer],
//! [codex::answer], [antigravity::answer] - is pure, pinned by native/vectors/overlay-usage-fetch.json.

pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod copilot;
pub mod proc;

use crate::types::Env;
use crate::usage::UsageWindow;
use chatq_core::time::Instant;
#[cfg(test)]
use chrono::DateTime;
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Which providers an ask is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Want {
    pub claude: bool,
    pub copilot: bool,
    pub codex: bool,
    pub antigravity: bool,
}

/// The homes an ask runs under: Claude's (its login) and Codex's.
#[derive(Clone, Debug, Default)]
pub struct Homes {
    pub claude: String,
    pub codex: String,
}

/// How long each provider is given, and the grace past it for a fetch that
/// keeps its own deadline ([Ctx::deadline]) to say so itself.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub claude: Duration,
    pub copilot: Duration,
    pub codex: Duration,
    pub antigravity: Duration,
    pub grace: Duration,
}

impl Limits {
    /// The step's: 15 s for Claude's endpoint, 20 for gh, codex app-server
    /// and agy. A Mac's Keychain read is on top of Claude's
    /// ([Fetch::keychain_wait]).
    pub const REAL: Limits = Limits {
        claude: Duration::from_secs(15),
        copilot: Duration::from_secs(20),
        codex: Duration::from_secs(20),
        antigravity: Duration::from_secs(20),
        grace: Duration::from_secs(2),
    };
}

/// What a provider's fetch is given: when it must be done, and the host's
/// stop - set when the host ends, on which a fetch ends its child.
#[derive(Clone)]
pub struct Ctx {
    pub deadline: std::time::Instant,
    pub stop: Arc<AtomicBool>,
}

impl Ctx {
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn left(&self) -> Duration {
        self.deadline
            .saturating_duration_since(std::time::Instant::now())
    }
}

/// One provider's answer, in the step's shape ([fail_claude] and the
/// others are its failures).
pub trait Fetch: Send + Sync + 'static {
    fn claude(&self, home: &str, ctx: &Ctx) -> Value;
    fn copilot(&self, ctx: &Ctx) -> Value;
    fn codex(&self, home: &str, ctx: &Ctx) -> Value;
    fn antigravity(&self, ctx: &Ctx) -> Value;

    /// How long past [Limits::claude] Claude's fetch may take: the Keychain
    /// read's own limit, on a Mac ([claude::KEYCHAIN_LIMIT]).
    fn keychain_wait(&self) -> Duration {
        Duration::ZERO
    }
}

pub fn fail_claude(why: &str) -> Value {
    json!({ "ok": false, "status": 0, "windows": [], "why": why,
        "retryAfter": null, "auth": false })
}

pub fn fail_copilot(why: &str, quiet: bool) -> Value {
    json!({ "ok": false, "windows": [], "why": why, "quiet": quiet })
}

pub fn fail_codex(why: &str, quiet: bool) -> Value {
    json!({ "ok": false, "windows": [], "planType": null, "why": why, "quiet": quiet })
}

pub fn fail_antigravity(why: &str, quiet: bool) -> Value {
    json!({ "ok": false, "windows": [], "why": why, "quiet": quiet })
}

/// A window as the step sends it: `ConvertTo-ChatOverlayStepTime`'s ISO
/// for its reset, to the millisecond.
pub fn windows_json(ws: &[UsageWindow]) -> Value {
    Value::Array(
        ws.iter()
            .map(|w| {
                json!({ "label": w.label, "percent": w.percent,
                    "resetsAt": w.resets_at.as_ref().map(iso), "severity": w.severity })
            })
            .collect(),
    )
}

/// `DateTimeOffset.UtcDateTime.ToString('o')` of a time known to the ms.
pub fn iso(t: &Instant) -> String {
    format!(
        "{}.{:03}0000Z",
        t.format("%Y-%m-%dT%H:%M:%S"),
        t.timestamp_subsec_millis()
    )
}

/// Asks `want` of `f`, each provider on its own thread, and waits for each
/// to its own deadline: the step's answer, a provider not asked null. Blocks
/// up to the longest limit; the host runs it on a thread of its own.
pub fn ask(
    f: &Arc<dyn Fetch>,
    want: Want,
    homes: &Homes,
    limits: Limits,
    stop: &Arc<AtomicBool>,
) -> Value {
    let began = std::time::Instant::now();
    let launch = |on: bool,
                  limit: Duration,
                  fail: fn(&str) -> Value,
                  run: fn(&dyn Fetch, &Homes, &Ctx) -> Value| {
        if !on {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let (f, homes) = (f.clone(), homes.clone());
        let ctx = Ctx {
            deadline: began + limit,
            stop: stop.clone(),
        };
        let spawned = std::thread::Builder::new()
            .name("usage-fetch".into())
            .spawn(move || {
                let r = catch_unwind(AssertUnwindSafe(|| run(&*f, &homes, &ctx)));
                let _ = tx.send(r);
            });
        Some((spawned.map(|_| rx), began + limit + limits.grace, fail))
    };
    let mut waits = [
        launch(want.claude, limits.claude, fail_claude, |f, h, c| {
            f.claude(&h.claude, c)
        }),
        launch(
            want.copilot,
            limits.copilot,
            |w| fail_copilot(w, false),
            |f, _, c| f.copilot(c),
        ),
        launch(
            want.codex,
            limits.codex,
            |w| fail_codex(w, false),
            |f, h, c| f.codex(&h.codex, c),
        ),
        launch(
            want.antigravity,
            limits.antigravity,
            |w| fail_antigravity(w, false),
            |f, _, c| f.antigravity(c),
        ),
    ];
    if let Some(claude) = waits[0].as_mut() {
        claude.1 += f.keychain_wait();
    }
    let words = [
        "no answer in 15 s",
        "gh gave no answer in 20 s",
        "codex app-server: timed out",
        "agy gave no answer in 20 s",
    ];
    let mut out = Vec::new();
    for (i, w) in waits.into_iter().enumerate() {
        out.push(match w {
            None => Value::Null,
            Some((Err(e), _, fail)) => fail(&format!("the fetch did not start: {e}")),
            Some((Ok(rx), until, fail)) => {
                let left = until.saturating_duration_since(std::time::Instant::now());
                match rx.recv_timeout(left) {
                    Ok(Ok(v)) => v,
                    Ok(Err(_)) => fail("the fetch panicked"),
                    Err(_) => fail(words[i]),
                }
            }
        });
    }
    let mut it = out.into_iter();
    let (c, g, x, a) = (it.next(), it.next(), it.next(), it.next());
    json!({ "claude": c, "copilot": g, "codex": x, "antigravity": a })
}

/// The fetch that asks the network and runs `gh`, `codex` and `agy`.
pub struct Real {
    pub version: String,
    pub env: Env,
}

impl Fetch for Real {
    fn claude(&self, home: &str, ctx: &Ctx) -> Value {
        claude::fetch(home, &self.version, &self.env, ctx)
    }

    fn copilot(&self, ctx: &Ctx) -> Value {
        copilot::fetch(&self.env, ctx)
    }

    fn codex(&self, home: &str, ctx: &Ctx) -> Value {
        codex::fetch(home, &self.version, &self.env, ctx)
    }

    fn antigravity(&self, ctx: &Ctx) -> Value {
        antigravity::fetch(&self.env, ctx)
    }

    fn keychain_wait(&self) -> Duration {
        if cfg!(target_os = "macos") {
            claude::KEYCHAIN_LIMIT
        } else {
            Duration::ZERO
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Copilot's fetch waits for its gate, which the test holds until the
    /// ask is over: it cannot answer in time, however the machine is loaded.
    struct Odd(std::sync::Mutex<mpsc::Receiver<()>>);

    impl Fetch for Odd {
        fn claude(&self, _: &str, _: &Ctx) -> Value {
            panic!("boom")
        }

        fn copilot(&self, _: &Ctx) -> Value {
            let _ = self.0.lock().unwrap().recv();
            fail_copilot("late", false)
        }

        fn codex(&self, _: &str, _: &Ctx) -> Value {
            json!({ "ok": true, "windows": [], "planType": null, "why": null, "quiet": false })
        }

        fn antigravity(&self, _: &Ctx) -> Value {
            panic!("boom")
        }
    }

    #[test]
    fn a_panic_or_a_slow_provider_fails_alone_and_one_not_asked_is_null() {
        let (gate, hold) = mpsc::channel();
        let f: Arc<dyn Fetch> = Arc::new(Odd(std::sync::Mutex::new(hold)));
        // Claude's panic is an answer the moment its thread runs, which a
        // loaded machine can be late to: its time is long. Copilot's is the
        // short one it must pass.
        let limits = Limits {
            claude: Duration::from_secs(30),
            copilot: Duration::from_millis(100),
            codex: Duration::from_secs(30),
            antigravity: Duration::from_secs(30),
            grace: Duration::from_millis(50),
        };
        let got = ask(
            &f,
            Want {
                claude: true,
                copilot: true,
                codex: false,
                antigravity: true,
            },
            &Homes::default(),
            limits,
            &Arc::default(),
        );
        drop(gate);
        assert_eq!(got["claude"]["why"], "the fetch panicked");
        assert_eq!(got["claude"]["ok"], false);
        assert_eq!(got["copilot"]["why"], "gh gave no answer in 20 s");
        assert_eq!(got["codex"], Value::Null);
        assert_eq!(got["antigravity"]["why"], "the fetch panicked");
    }

    /// Claude answers past its limit, as after a slow Keychain dialog.
    struct Slow(Duration);

    impl Fetch for Slow {
        fn claude(&self, _: &str, _: &Ctx) -> Value {
            std::thread::sleep(Duration::from_millis(300));
            json!({ "ok": true })
        }

        fn copilot(&self, _: &Ctx) -> Value {
            Value::Null
        }

        fn codex(&self, _: &str, _: &Ctx) -> Value {
            Value::Null
        }

        fn antigravity(&self, _: &Ctx) -> Value {
            Value::Null
        }

        fn keychain_wait(&self) -> Duration {
            self.0
        }
    }

    #[test]
    fn the_wait_for_claude_grows_by_the_keychains() {
        let limits = Limits {
            claude: Duration::from_millis(1),
            grace: Duration::from_millis(1),
            ..Limits::REAL
        };
        let want = Want {
            claude: true,
            ..Want::default()
        };
        let got = |wait| {
            let f: Arc<dyn Fetch> = Arc::new(Slow(wait));
            ask(&f, want, &Homes::default(), limits, &Arc::default())
        };
        assert_eq!(got(Duration::from_secs(30))["claude"]["ok"], true);
        assert_eq!(got(Duration::ZERO)["claude"]["why"], "no answer in 15 s");
    }

    #[test]
    fn an_iso_time_is_the_steps() {
        let t = DateTime::parse_from_rfc3339("2026-10-20T06:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        assert_eq!(iso(&t), "2026-10-20T06:00:00.0000000Z");
    }

    /// The network, once, by hand: `cargo test -- --ignored usage_endpoint`.
    /// No token, so the endpoint answers 401 (429 once asked too often) -
    /// which proves the request went out and came back.
    #[test]
    #[ignore = "asks the network"]
    fn usage_endpoint_refuses_a_request_with_no_login() {
        let r = crate::sys::http::get(
            "api.anthropic.com",
            "/api/oauth/usage",
            &[("anthropic-beta", "oauth-2025-04-20")],
            Duration::from_secs(10),
        )
        .expect("a reply");
        assert!(matches!(r.status, 401 | 403 | 429), "{}", r.status);
    }
}
