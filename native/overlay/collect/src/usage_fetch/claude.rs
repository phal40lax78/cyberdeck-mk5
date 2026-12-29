//! Claude's usage endpoint: the ask and the read of its reply. The login's
//! token is read here and in [crate::sys::http]'s
//! request alone - only the fetch thread reads the token; the host itself
//! never opens `.credentials.json` ([crate::host::usage]) - held nowhere
//! else: never logged, never written, never on a command line, and never
//! refreshed (a refresh rotates the refresh token too, which would sign
//! Claude Code itself out). The one child it is handed to is the system's
//! curl, on its stdin.
//!
//! On a Mac the login is in the Keychain: where the default home has no
//! `.credentials.json`, the fetch reads it there through Apple's own
//! `/usr/bin/security` ([login]), and only reads. The fetch is only asked
//! with `liveUsage` on ([crate::host::usage::UsageAsk::due]). What
//! `security` prints holds the token: neither its output nor its errors go
//! into a why, a log or a file.

use super::proc::{self, Cut, Ran};
use super::{Ctx, fail_claude, windows_json};
use crate::sys::http::Reply;
use crate::types::Env;
use crate::usage::from_utilization;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

const HOST: &str = "api.anthropic.com";
const PATH: &str = "/api/oauth/usage";

/// Apple's tool, by its full path: Claude Code writes its item with it, so
/// macOS should let it read without a question, and an Always Allow given to
/// it outlasts a new build of this exe.
const SECURITY: &str = "/usr/bin/security";

/// The read of the item Claude Code keeps its login in.
const FIND: [&str; 4] = [
    "find-generic-password",
    "-s",
    "Claude Code-credentials",
    "-w",
];

/// The Keychain read's own limit: macOS may be showing its Allow dialog, or
/// a locked Keychain's unlock, which a user reads and types into. The
/// request's time is not spent on it.
pub const KEYCHAIN_LIMIT: Duration = Duration::from_secs(120);

const REFUSED_WHY: &str = "the Keychain did not give Claude's login - refresh to ask again";
const UNANSWERED_WHY: &str = "the Keychain was not answered - refresh to ask again";
const UNREADABLE_WHY: &str = "the Keychain's item could not be read as text";
const FAILED_WHY: &str = "the Keychain could not be asked";

/// Why the Keychain is not asked again by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// its dialog, or `security`, said no
    Refused = 1,
    /// no answer in [KEYCHAIN_LIMIT]: nobody was there
    Unanswered = 2,
}

/// 0, or a [Held].
static HELD: AtomicU8 = AtomicU8::new(0);

/// What holds the Keychain's asks, so that its dialog does not come back at
/// every ask: the process's one, or a test's own. Lifted by a user's refresh
/// and by `liveUsage` going back on; the next host takes it back from the
/// snapshot's `header.keychainHeld` ([crate::host::usage::UsageAsk]).
#[derive(Clone, Copy, Debug)]
pub struct Latch(pub &'static AtomicU8);

impl Default for Latch {
    fn default() -> Latch {
        Latch(&HELD)
    }
}

impl Latch {
    pub fn held(self) -> Option<Held> {
        match self.0.load(Ordering::Relaxed) {
            1 => Some(Held::Refused),
            2 => Some(Held::Unanswered),
            _ => None,
        }
    }

    /// [Latch::held] as the snapshot says it.
    pub fn word(self) -> Option<&'static str> {
        self.held().map(|h| match h {
            Held::Refused => "refused",
            Held::Unanswered => "unanswered",
        })
    }

    /// [Latch::word] taken back.
    pub fn hold_word(self, word: &str) {
        match word {
            "refused" => self.hold(Held::Refused),
            "unanswered" => self.hold(Held::Unanswered),
            _ => {}
        }
    }

    pub fn hold(self, why: Held) {
        self.0.store(why as u8, Ordering::Relaxed);
    }

    pub fn clear(self) {
        self.0.store(0, Ordering::Relaxed);
    }
}

/// The login's text, or why there is none. No `Debug`: a text holds the
/// token.
pub enum Login {
    /// the file's or the Keychain item's text
    Text(String),
    /// no file that can be read, or no such item
    None,
    /// `security` ended with any other code: Deny, a cancelled or failed
    /// unlock, no window to ask in
    Refused,
    /// no answer in [KEYCHAIN_LIMIT]
    Unanswered,
    /// the item came as hex, `security`'s way with bytes it will not print
    Unreadable,
    /// `security` did not start, was killed, or the host is ending
    Failed,
}

/// What `security`'s end says: 0 its text, 44 no such item, any other code a
/// refusal. No code is a signal's end, which is nobody's answer. Text that is
/// hex digits alone is no login's JSON: `security -w` prints an item so when
/// it holds bytes it will not print.
pub fn keychain_said(code: Option<i32>, out: String) -> Login {
    let hex = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    match code {
        Some(0) if hex(out.trim()) => Login::Unreadable,
        Some(0) => Login::Text(out),
        Some(44) => Login::None,
        Some(_) => Login::Refused,
        None => Login::Failed,
    }
}

/// What the login is read with: whether this is a Mac, the latch, and the
/// run of `security`.
struct Os<R> {
    mac: bool,
    latch: Latch,
    run: R,
}

/// `.credentials.json`'s text; on a Mac, where the default home has no such
/// file, the Keychain's item. A file that is there and cannot be read is no
/// login. Another `CLAUDE_CONFIG_DIR` asks the Keychain
/// nothing, since Claude Code may name its item otherwise and the plain name
/// could be another account's login.
fn login<R>(home: &str, user_home: &Path, os: Os<R>, ctx: &Ctx) -> Login
where
    R: FnOnce(Command, &Ctx) -> Result<Ran, Cut>,
{
    let e = match std::fs::read(Path::new(home).join(".credentials.json")) {
        Ok(b) => return Login::Text(String::from_utf8_lossy(&b).into_owned()),
        Err(e) => e,
    };
    let default = Path::new(home) == user_home.join(".claude");
    if !os.mac || e.kind() != ErrorKind::NotFound || !default {
        return Login::None;
    }
    match os.latch.held() {
        Some(Held::Refused) => return Login::Refused,
        Some(Held::Unanswered) => return Login::Unanswered,
        None => {}
    }
    let own = Ctx {
        deadline: Instant::now() + KEYCHAIN_LIMIT,
        stop: ctx.stop.clone(),
    };
    let said = match (os.run)(proc::command(Path::new(SECURITY), &FIND), &own) {
        Ok(r) => keychain_said(r.code, r.out),
        Err(Cut::Timeout) => Login::Unanswered,
        Err(Cut::Start(_) | Cut::Stopped) => Login::Failed,
    };
    match said {
        Login::Refused => os.latch.hold(Held::Refused),
        Login::Unanswered => os.latch.hold(Held::Unanswered),
        _ => {}
    }
    said
}

/// The credentials file's text read: the access token, or why there is none
/// and whether that is a refusal of the login (`auth`: it expired - Claude
/// Code renews it when it next runs).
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

/// The seconds a Retry-After asks for - a number of seconds, or a date (never
/// less than 0) - or None.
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

/// The fetch: the token from [login], one GET.
pub fn fetch(home: &str, version: &str, env: &Env, ctx: &Ctx) -> Value {
    let os = Os {
        mac: cfg!(target_os = "macos"),
        latch: Latch::default(),
        run: proc::run,
    };
    fetch_with(home, version, env, ctx, os, |headers, limit| {
        crate::sys::http::get(HOST, PATH, headers, limit)
    })
}

/// [fetch], with `security`'s run and the request the caller's.
fn fetch_with<R, G>(home: &str, version: &str, env: &Env, ctx: &Ctx, os: Os<R>, get: G) -> Value
where
    R: FnOnce(Command, &Ctx) -> Result<Ran, Cut>,
    G: FnOnce(&[(&str, &str)], Duration) -> Result<Reply, String>,
{
    let began = Instant::now();
    let raw = match login(home, &env.user_home, os, ctx) {
        Login::Text(t) => t,
        Login::None => String::new(),
        Login::Refused => return fail_claude(REFUSED_WHY),
        Login::Unanswered => return fail_claude(UNANSWERED_WHY),
        Login::Unreadable => return fail_claude(UNREADABLE_WHY),
        Login::Failed => return fail_claude(FAILED_WHY),
    };
    // the Keychain's wait is not the request's: it has what this ask had
    let limit = ctx
        .deadline
        .saturating_duration_since(began)
        .max(Duration::from_secs(1));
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
    match get(&headers, limit) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::culture::Culture;
    use chatq_core::time::{Flavour, Zone};

    /// A user home with no `.claude` in it.
    const NOWHERE: &str = "nv-no-such-user-home";

    /// Made-up words: the token `security` prints, and what it says in
    /// trouble.
    const TOKEN: &str = "made-up-token-word";
    const NOISE: &str = "made-up-stderr-word";

    fn default_home(user: &str) -> String {
        Path::new(user)
            .join(".claude")
            .to_string_lossy()
            .into_owned()
    }

    fn latch() -> Latch {
        Latch(Box::leak(Box::default()))
    }

    fn env(user: &str) -> Env {
        Env {
            fl: Flavour::Core,
            zone: Zone::Local,
            culture: Culture::invariant(),
            claude_home: default_home(user).into(),
            codex_home: "".into(),
            copilot_home: "".into(),
            user_home: user.into(),
        }
    }

    fn ctx() -> Ctx {
        Ctx {
            deadline: Instant::now() + Duration::from_secs(15),
            stop: Default::default(),
        }
    }

    fn whole() -> String {
        format!("{{\"claudeAiOauth\":{{\"accessToken\":\"{TOKEN}\"}}}}\n")
    }

    fn ran(code: Option<i32>, out: &str) -> Result<Ran, Cut> {
        Ok(Ran {
            code,
            out: out.into(),
            err: NOISE.into(),
        })
    }

    fn holds_nothing(v: &Value) {
        let said = v.to_string();
        assert!(!said.contains(TOKEN) && !said.contains(NOISE), "{said}");
    }

    /// The request's headers and its limit.
    type Sent = Option<(String, Duration)>;

    /// One fetch on a Mac with no credentials file: the answer, whether
    /// `security` was run, and the request, if one was made. It answers 401.
    fn ask(l: Latch, security: impl FnOnce() -> Result<Ran, Cut>) -> (Value, bool, Sent) {
        let mut ran = false;
        let mut sent = None;
        let os = Os {
            mac: true,
            latch: l,
            run: |_: Command, _: &Ctx| {
                ran = true;
                security()
            },
        };
        let env = env(NOWHERE);
        let v = fetch_with(&default_home(NOWHERE), "0", &env, &ctx(), os, |h, limit| {
            sent = Some((format!("{h:?}"), limit));
            Ok(Reply {
                status: 401,
                retry_after: None,
                body: Vec::new(),
            })
        });
        (v, ran, sent)
    }

    #[test]
    fn security_is_asked_to_read_the_item_and_nothing_else() {
        let l = latch();
        let mut seen = None;
        let os = Os {
            mac: true,
            latch: l,
            run: |c: Command, own: &Ctx| {
                let args: Vec<String> = c
                    .get_args()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect();
                let program = c.get_program().to_string_lossy().into_owned();
                seen = Some((program, args, own.left()));
                ran(Some(44), "")
            },
        };
        let got = login(&default_home(NOWHERE), Path::new(NOWHERE), os, &ctx());
        assert!(matches!(got, Login::None));
        let (program, args, left) = seen.expect("a run");
        assert_eq!(program, "/usr/bin/security");
        let want = [
            "find-generic-password",
            "-s",
            "Claude Code-credentials",
            "-w",
        ];
        assert_eq!(args, want);
        // its own limit, not the ask's 15 s
        assert!(left > Duration::from_secs(100), "{left:?}");
        assert_eq!(l.held(), None);
    }

    #[test]
    fn the_keychain_token_goes_to_the_requests_header_alone() {
        let (v, _, sent) = ask(latch(), || ran(Some(0), &whole()));
        let (headers, _) = sent.expect("a request");
        assert!(headers.contains(&format!("Bearer {TOKEN}")));
        holds_nothing(&v);
    }

    #[test]
    fn a_slow_allow_leaves_the_request_its_whole_time() {
        let (_, _, sent) = ask(latch(), || {
            std::thread::sleep(Duration::from_secs(2));
            ran(Some(0), &whole())
        });
        let (_, limit) = sent.expect("a request");
        assert!(limit > Duration::from_millis(14_500), "{limit:?}");
    }

    #[test]
    fn a_refusal_is_held_and_says_nothing_security_said() {
        for code in [36, 51, 128] {
            let l = latch();
            let (v, asked, sent) = ask(l, || ran(Some(code), &whole()));
            assert!(asked && sent.is_none(), "{code}");
            assert_eq!(l.held(), Some(Held::Refused), "{code}");
            assert_eq!(v["why"], REFUSED_WHY);
            assert_eq!(v["auth"], false);
            holds_nothing(&v);
            // asked no more: nothing is started
            let (v, asked, sent) = ask(l, || ran(Some(0), &whole()));
            assert!(!asked && sent.is_none());
            assert_eq!(v["why"], REFUSED_WHY);
            l.clear();
            let (_, asked, sent) = ask(l, || ran(Some(0), &whole()));
            assert!(asked && sent.is_some());
        }
    }

    #[test]
    fn a_dialog_nobody_answers_is_not_shown_again_and_is_no_refusal() {
        let l = latch();
        let (v, asked, sent) = ask(l, || Err(Cut::Timeout));
        assert!(asked && sent.is_none());
        assert_eq!(l.held(), Some(Held::Unanswered));
        assert_eq!(v["why"], UNANSWERED_WHY);
        // asked no more, in the same words
        let (v, asked, sent) = ask(l, || ran(Some(0), &whole()));
        assert!(!asked && sent.is_none());
        assert_eq!(v["why"], UNANSWERED_WHY);
        l.clear();
        let (_, asked, sent) = ask(l, || ran(Some(0), &whole()));
        assert!(asked && sent.is_some());
    }

    #[test]
    fn a_failed_run_holds_nothing_back() {
        for end in [
            Err(Cut::Start(NOISE.into())),
            Err(Cut::Stopped),
            ran(None, &whole()),
        ] {
            let l = latch();
            let (v, _, sent) = ask(l, || end);
            assert!(sent.is_none());
            assert_eq!(l.held(), None);
            assert_eq!(v["why"], FAILED_WHY);
            holds_nothing(&v);
            let (_, asked, sent) = ask(l, || ran(Some(0), &whole()));
            assert!(asked && sent.is_some());
        }
    }

    #[test]
    fn an_item_printed_as_hex_is_unreadable_and_none_of_it_is_said() {
        // the made-up login's bytes, as `security` prints ones it will not show
        let hex: String = whole().bytes().map(|b| format!("{b:02x}")).collect();
        for out in [hex.clone(), format!("{}\n", hex.to_uppercase())] {
            let l = latch();
            let (v, _, sent) = ask(l, || ran(Some(0), &out));
            assert!(sent.is_none());
            assert_eq!(l.held(), None);
            assert_eq!(v["why"], UNREADABLE_WHY);
            assert!(!v.to_string().contains(&out.trim()[..16]), "{v}");
            holds_nothing(&v);
        }
    }

    #[test]
    fn junk_or_no_item_is_no_login_and_holds_nothing_of_it() {
        for (code, out) in [(0, NOISE), (44, TOKEN)] {
            let l = latch();
            let (v, _, sent) = ask(l, || ran(Some(code), out));
            assert!(sent.is_none() && l.held().is_none());
            assert_eq!(v["why"], "no Claude login found");
            holds_nothing(&v);
        }
    }

    #[test]
    fn only_a_mac_with_the_default_home_and_no_file_asks() {
        let never = |mac: bool, home: &str, user: &str| {
            let os = Os {
                mac,
                latch: latch(),
                run: |_: Command, _: &Ctx| -> Result<Ran, Cut> { panic!("asked") },
            };
            login(home, Path::new(user), os, &ctx())
        };
        // another system, and another home
        let home = default_home(NOWHERE);
        assert!(matches!(never(false, &home, NOWHERE), Login::None));
        assert!(matches!(never(true, "nv-other-home", NOWHERE), Login::None));
        // a file, then one that is there and cannot be read: a folder
        let exe = std::env::current_exe().expect("the test binary");
        let user = exe
            .parent()
            .expect("its folder")
            .join(format!("claude-login-{}", std::process::id()));
        let user = user.to_string_lossy().into_owned();
        let home = default_home(&user);
        let file = Path::new(&home).join(".credentials.json");
        std::fs::create_dir_all(&home).expect("a folder");
        std::fs::write(&file, "made-up").expect("a file");
        assert!(matches!(never(true, &home, &user), Login::Text(t) if t == "made-up"));
        std::fs::remove_file(&file).expect("removed");
        std::fs::create_dir(&file).expect("a folder");
        assert!(matches!(never(true, &home, &user), Login::None));
        std::fs::remove_dir_all(&user).expect("removed");
    }

    /// The lines a failed ask leaves for the log say why and hold nothing of
    /// the login.
    #[test]
    fn a_failed_ask_is_logged_and_the_token_is_not() {
        use crate::host::usage::{Ask, Cfg, UsageAsk};
        let (v, _, sent) = ask(latch(), || ran(Some(0), &whole()));
        assert!(sent.is_some(), "the token was used");
        let cfg = Cfg {
            live: true,
            codex: false,
            copilot: false,
            antigravity: false,
            seconds: 300.0,
        };
        let claude = Ask {
            claude: true,
            ..Ask::default()
        };
        let mut u = UsageAsk::default();
        let got = Ok(json!({ "claude": v }));
        let now = Utc::now().naive_utc();
        let logs = u.take(now, cfg, claude, &got, "", || 0, Zone::Local);
        assert_eq!(logs, ["usage: the usage endpoint answered 401"]);
        holds_nothing(&json!(logs));
        holds_nothing(&json!(u.claude.why));
    }
}
