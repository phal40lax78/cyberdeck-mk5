//! The service-incident badge: the overlay host reads the status pages of
//! the two services chatq runs - status.claude.com's `summary.json` and,
//! where a Codex home exists, status.openai.com's `components.json` - every
//! [EVERY_MS], and shows an incident on the components that matter as a
//! note (`kind` service) and a box in the panel. The after-529 check
//! (`Get-ChatqClaudeStatus`) is its own and untouched.
//!
//! What counts: Claude Code and any Claude API component for Claude, CLI
//! and Codex API for OpenAI. The component's status decides: an open
//! incident on a component that reads operational shows nothing, and a
//! component in trouble with no incident to match shows the badge with no
//! title. A read that fails - curl, a status that is not 200, a body over
//! [BODY_MAX], HTML or bad JSON, no counted component - never makes a
//! badge and never clears a fresh one early: a reading is shown for
//! [STALE_MS] after it was read and then dropped.
//!
//! The setting is `overlay.serviceStatus` in config.json, on unless it
//! says false, read as the host starts and again whenever the file's write
//! time changes. It is read raw (not through [crate::config]), so a new key
//! needs no port of Get-ChatOverlayConfig.
//!
//! [Poll] is the host's: [Poll::tick] at each pass starts a poll on a thread
//! of its own once one is due, [Poll::land] takes its answer in, and
//! [Poll::value] is what the pass writes as `header.service`; [stamp]
//! writes it and its notes into the snapshot. All times are wall-clock ms,
//! so a sleep drops the old reading and makes a poll due at once.

use crate::sys::http::Reply;
use chatq_core::time::Zone;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::Duration;

/// Between two polls that every asked page answered.
pub const EVERY_MS: i64 = 120_000;
/// Between polls after a failed one, the first failure's wait first; the
/// last is the cap.
const BACKOFF_MS: [i64; 4] = [120_000, 240_000, 480_000, 900_000];
/// A reading is shown this long after it was read.
pub const STALE_MS: i64 = 600_000;
/// The longest body taken as an answer.
pub const BODY_MAX: usize = 512 * 1024;
/// One GET's whole time.
const LIMIT: Duration = Duration::from_secs(15);
/// The incidents and the title kept of them.
const INCIDENTS_MAX: usize = 3;
const TITLE_MAX: usize = 80;

const CLAUDE_PATH: &str = "/api/v2/summary.json";
const OPENAI_COMPONENTS: &str = "/api/v2/components.json";
const OPENAI_SUMMARY: &str = "/api/v2/summary.json";

const OPERATIONAL: &str = "operational";
/// Worst last; any other word is not a status.
const RANKS: [&str; 5] = [
    OPERATIONAL,
    "under_maintenance",
    "degraded_performance",
    "partial_outage",
    "major_outage",
];

/// How bad a status word is, None for a word that is none.
pub fn rank(status: &str) -> Option<usize> {
    let s = status.trim().to_ascii_lowercase();
    RANKS.iter().position(|r| *r == s)
}

/// The note's tone for a status: an outage is an error, trouble a warning,
/// a maintenance dim.
pub fn tone(status: &str) -> &'static str {
    match status {
        "major_outage" => "error",
        "partial_outage" | "degraded_performance" => "warn",
        _ => "dim",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Claude,
    Codex,
}

impl Provider {
    /// The word in `header.service`'s `provider`.
    pub fn word(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Codex => "Codex",
        }
    }

    pub fn host(self) -> &'static str {
        match self {
            Provider::Claude => "status.claude.com",
            Provider::Codex => "status.openai.com",
        }
    }

    pub fn page(self) -> String {
        format!("https://{}", self.host())
    }

    /// Where its schedule is in [Poll].
    fn index(self) -> usize {
        match self {
            Provider::Claude => 0,
            Provider::Codex => 1,
        }
    }

    fn from_word(w: &str) -> Option<Provider> {
        [Provider::Claude, Provider::Codex]
            .into_iter()
            .find(|p| p.word() == w)
    }
}

/// An open incident on a counted component.
#[derive(Clone, Debug, PartialEq)]
pub struct Incident {
    pub name: String,
    pub status: String,
    pub impact: String,
    pub link: String,
    /// when it began, epoch ms
    pub since: Option<i64>,
}

/// What one page said of its counted components.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub provider: Provider,
    /// when it was read, epoch ms (0 until [Poll::land] takes it in)
    pub at: i64,
    /// the worst status among the counted components
    pub status: String,
    /// the counted component that has it (the first, Claude Code before
    /// the API)
    pub worst: String,
    pub components: Vec<(String, String)>,
    /// only while a counted component is not operational
    pub incidents: Vec<Incident>,
}

impl Reading {
    /// What the badge names: the component, a Codex one with `Codex` before
    /// it (`CLI` alone says nothing).
    pub fn label(&self) -> String {
        if self.provider == Provider::Codex && !self.worst.to_lowercase().starts_with("codex") {
            format!("Codex {}", self.worst)
        } else {
            self.worst.clone()
        }
    }

    /// Whether the badge shows: a counted component is not operational.
    pub fn affected(&self) -> bool {
        self.status != OPERATIONAL
    }

    /// One of `header.service`'s providers.
    pub fn to_value(&self) -> Value {
        json!({
            "provider": self.provider.word(),
            "page": self.provider.page(),
            "label": self.label(),
            "at": self.at,
            "status": self.status,
            "worst": self.worst,
            "components": self.components.iter()
                .map(|(n, s)| json!({ "name": n, "status": s })).collect::<Vec<_>>(),
            "incidents": self.incidents.iter().map(|i| json!({
                "name": i.name, "status": i.status, "impact": i.impact,
                "link": i.link, "since": i.since,
            })).collect::<Vec<_>>(),
        })
    }

    /// [Reading::to_value] read back, as the host's start takes the last
    /// snapshot's.
    pub fn from_value(v: &Value) -> Option<Reading> {
        let str_of = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).map(str::to_string);
        let status = str_of(v, "status").filter(|s| rank(s).is_some())?;
        let components = v
            .get("components")
            .and_then(Value::as_array)?
            .iter()
            .filter_map(|c| Some((str_of(c, "name")?, str_of(c, "status")?)))
            .collect();
        let incidents = v
            .get("incidents")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|i| {
                Some(Incident {
                    name: str_of(i, "name")?,
                    status: str_of(i, "status").unwrap_or_default(),
                    impact: str_of(i, "impact").unwrap_or_default(),
                    link: str_of(i, "link")?,
                    since: i.get("since").and_then(Value::as_i64),
                })
            })
            .collect();
        Some(Reading {
            provider: Provider::from_word(&str_of(v, "provider")?)?,
            at: v.get("at").and_then(Value::as_i64).filter(|a| *a > 0)?,
            status,
            worst: str_of(v, "worst").filter(|w| !w.is_empty())?,
            components,
            incidents,
        })
    }
}

// ---- the pages -------------------------------------------------------------

/// The body of an answer as JSON: Err says why it is none - not 200 (a
/// redirect, 407, 429 and 5xx too), over [BODY_MAX], not JSON (an HTML page
/// as well). A BOM is stripped.
pub fn body_json(r: &Reply) -> Result<Value, String> {
    if r.status != 200 {
        return Err(format!("HTTP {}", r.status));
    }
    if r.body.len() > BODY_MAX {
        return Err("the answer was over 512 KiB".into());
    }
    let b = r.body.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&r.body);
    serde_json::from_slice(b).map_err(|_| "the answer was not JSON".to_string())
}

fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// `s` without control characters, at most `max` characters.
fn clean(s: &str, max: usize) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim();
    if s.chars().count() > max {
        let cut: String = s.chars().take(max - 3).collect();
        format!("{}...", cut.trim_end())
    } else {
        s.to_string()
    }
}

/// The components `counted` names, as (name, status): a status that is not
/// one is left out, a name listed twice (any case) takes its worse status.
fn counted(list: &[Value], is_counted: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for c in list {
        let name = text(c.get("name")).trim().to_string();
        if !is_counted(&name) {
            continue;
        }
        let status = text(c.get("status")).trim().to_ascii_lowercase();
        let Some(r) = rank(&status) else { continue };
        match out.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&name)) {
            Some(e) => {
                if r > rank(&e.1).unwrap_or(0) {
                    e.1 = status;
                }
            }
            None => out.push((name, status)),
        }
    }
    out
}

/// The reading of `comps`, the first of the worst status the worst.
fn reading(
    provider: Provider,
    comps: Vec<(String, String)>,
    what: &str,
) -> Result<Reading, String> {
    let mut worst: Option<&(String, String)> = None;
    for c in &comps {
        if worst.is_none_or(|w| rank(&c.1) > rank(&w.1)) {
            worst = Some(c);
        }
    }
    let Some((name, status)) = worst.cloned() else {
        return Err(format!("no {what} component with a status"));
    };
    Ok(Reading {
        provider,
        at: 0,
        status,
        worst: name,
        components: comps,
        incidents: Vec::new(),
    })
}

/// One incident as shown, None for one that is over.
fn incident(i: &Value, link: String) -> Option<Incident> {
    let status = text(i.get("status")).trim().to_ascii_lowercase();
    // an incident's end is resolved (then postmortem), a maintenance's completed
    if matches!(status.as_str(), "resolved" | "postmortem" | "completed") {
        return None;
    }
    let name = clean(&text(i.get("name")), TITLE_MAX);
    if name.is_empty() {
        return None;
    }
    Some(Incident {
        name,
        status: clean(&status, 40),
        impact: clean(&text(i.get("impact")), 40),
        link,
        since: i
            .get("created_at")
            .and_then(Value::as_str)
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.timestamp_millis()),
    })
}

/// status.claude.com's `summary.json`: Claude Code and every `Claude API*`
/// component; while one is in trouble, the unresolved incidents whose
/// components name a counted one that is itself in trouble (an incident on
/// the API does not explain Claude Code's badge), their shortlink the link
/// where it is https.
pub fn parse_claude(v: &Value) -> Result<Reading, String> {
    let mut comps = counted(array(v, "components"), |n| {
        n == "Claude Code" || n.starts_with("Claude API")
    });
    // Claude Code first: it is the worst of a tie
    comps.sort_by_key(|(n, _)| n != "Claude Code");
    let mut r = reading(Provider::Claude, comps, "Claude Code or Claude API")?;
    if r.affected() {
        let page = Provider::Claude.page();
        r.incidents = array(v, "incidents")
            .iter()
            .filter(|i| {
                array(i, "components").iter().any(|c| {
                    let n = text(c.get("name"));
                    r.components
                        .iter()
                        .any(|(m, s)| s != OPERATIONAL && m.eq_ignore_ascii_case(n.trim()))
                })
            })
            .filter_map(|i| {
                let link = text(i.get("shortlink"));
                let ok = link.starts_with("https://")
                    && link.len() <= 200
                    && !link.chars().any(|c| c.is_whitespace() || c.is_control());
                incident(i, if ok { link } else { page.clone() })
            })
            .take(INCIDENTS_MAX)
            .collect();
    }
    Ok(r)
}

/// status.openai.com's `components.json`: CLI and Codex API, any case.
pub fn parse_openai(v: &Value) -> Result<Reading, String> {
    let comps = counted(array(v, "components"), |n| {
        n.eq_ignore_ascii_case("CLI") || n.eq_ignore_ascii_case("Codex API")
    });
    reading(Provider::Codex, comps, "CLI or Codex API")
}

fn codex_title() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bcodex\b|\bcli\b").expect("a fixed pattern"))
}

/// status.openai.com's `summary.json` into a reading in trouble: its
/// unresolved incidents whose title says Codex or CLI (they carry no
/// components, and incidents/unresolved.json answers 404 there), the page
/// the link.
pub fn attach_openai_incidents(r: &mut Reading, summary: &Value) {
    if !r.affected() {
        return;
    }
    let page = Provider::Codex.page();
    r.incidents = array(summary, "incidents")
        .iter()
        .filter(|i| codex_title().is_match(&text(i.get("name"))))
        .filter_map(|i| incident(i, page.clone()))
        .take(INCIDENTS_MAX)
        .collect();
}

// ---- the lane --------------------------------------------------------------

/// One HTTPS GET of a status page.
pub trait Get: Send + Sync {
    fn get(&self, host: &str, path: &str) -> Result<Reply, String>;
}

/// The GET that asks the network, through [crate::sys::http].
pub struct Real {
    pub version: String,
}

impl Get for Real {
    fn get(&self, host: &str, path: &str) -> Result<Reply, String> {
        let ua = format!("Chat-Session-Agent-Mk5/{}", self.version);
        crate::sys::http::get(
            host,
            path,
            &[("User-Agent", ua.as_str()), ("Accept", "application/json")],
            LIMIT,
        )
    }
}

/// What the host reads the status pages with.
#[derive(Clone)]
pub struct Kit {
    pub get: Arc<dyn Get>,
}

impl Kit {
    pub fn real(version: &str) -> Kit {
        Kit {
            get: Arc::new(Real {
                version: version.to_string(),
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Want {
    claude: bool,
    codex: bool,
}

/// A poll's answer: each asked provider's reading or why it gave none.
#[derive(Default)]
struct Answer {
    claude: Option<Result<Reading, String>>,
    codex: Option<Result<Reading, String>>,
    /// failures that do not fail the poll
    quiet: Vec<String>,
    /// OpenAI's incident titles were asked for and not read: the reading
    /// has none of its own, and [Poll::land] keeps the last one's
    titles_missing: bool,
}

fn fetch(get: &dyn Get, p: Provider, path: &str) -> Result<Value, String> {
    body_json(&get.get(p.host(), path)?)
}

/// The pages of `want`, one GET after another, none once `stop` is set.
fn ask(get: &dyn Get, want: Want, stop: &AtomicBool) -> Answer {
    let mut a = Answer::default();
    if want.claude && !stop.load(Ordering::Relaxed) {
        a.claude = Some(fetch(get, Provider::Claude, CLAUDE_PATH).and_then(|v| parse_claude(&v)));
    }
    if want.codex && !stop.load(Ordering::Relaxed) {
        let r = fetch(get, Provider::Codex, OPENAI_COMPONENTS).and_then(|v| parse_openai(&v));
        a.codex = Some(r.map(|mut r| {
            // the incidents' titles are all the summary is for
            if r.affected() {
                match fetch(get, Provider::Codex, OPENAI_SUMMARY) {
                    Ok(s) => attach_openai_incidents(&mut r, &s),
                    Err(e) => {
                        a.titles_missing = true;
                        a.quiet.push(format!(
                            "service: {}: incidents: {e}",
                            Provider::Codex.host()
                        ));
                    }
                }
            }
            r
        }));
    }
    a
}

/// What a tick or a landing has to say: lines for the log, and whether what
/// the pass shows changed (the next pass is then due at once).
#[derive(Debug, Default, PartialEq)]
pub struct Lines {
    pub said: Vec<String>,
    pub quiet: Vec<String>,
    pub changed: bool,
}

/// `overlay.serviceStatus` of the config.json at `config`: true unless it
/// says false (or 0), a file missing too. None for a file that cannot be
/// read or parsed (it may be mid-write): the setting then stays as it was.
fn read_setting(config: &Path) -> Option<bool> {
    let bytes = match std::fs::read(config) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(true),
        Err(_) => return None,
    };
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let v: Value = serde_json::from_slice(b).ok()?;
    let on = v.get("overlay").and_then(|o| o.get("serviceStatus"));
    Some(!match on {
        Some(Value::Bool(false)) => true,
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        _ => false,
    })
}

fn incidents_said(n: usize) -> String {
    match n {
        0 => "no incident".into(),
        1 => "1 incident".into(),
        n => format!("{n} incidents"),
    }
}

/// Whether a reading read at `at` is shown at `now_ms`: not past
/// [STALE_MS], and not from the future either (the wall clock was set back:
/// a reading must not stay up for as long as the step).
fn fresh(at: i64, now_ms: i64) -> bool {
    at <= now_ms && now_ms - at <= STALE_MS
}

/// When one page is asked again, by itself: a page that fails must not hold
/// back the other's refresh (a Claude outage would drop off at [STALE_MS]
/// while Codex's page is in back-off).
#[derive(Clone, Debug, Default)]
struct Sched {
    /// the next ask is due at this wall-clock ms
    next: i64,
    /// asks in a row that failed
    fails: u32,
    /// why the last one did, `host: why`
    why: Option<String>,
}

/// The host's reading of the status pages: its schedule, its readings and
/// the poll out.
pub struct Poll {
    kit: Kit,
    config: PathBuf,
    /// config.json's write ticks as last read
    ticks: Option<i64>,
    on: bool,
    readings: Vec<Reading>,
    /// each page's own schedule, Claude's first ([Provider::index])
    sched: [Sched; 2],
    checked_at: Option<i64>,
    out: Option<mpsc::Receiver<Answer>>,
    asked: Want,
    stop: Arc<AtomicBool>,
    /// what the log last said of each provider's trouble: its label and
    /// its component and status
    said: Vec<(Provider, String, String)>,
}

impl Poll {
    /// A poll reading the setting from the config.json at `config`.
    pub fn new(kit: Kit, config: PathBuf) -> Poll {
        let ticks = crate::sys::write_ticks(&config);
        let on = read_setting(&config);
        Poll {
            kit,
            ticks: on.map(|_| ticks),
            on: on.unwrap_or(true),
            config,
            readings: Vec::new(),
            sched: Default::default(),
            checked_at: None,
            out: None,
            asked: Want::default(),
            stop: Arc::new(AtomicBool::new(false)),
            said: Vec::new(),
        }
    }

    /// A poll is out.
    pub fn busy(&self) -> bool {
        self.out.is_some()
    }

    pub fn on(&self) -> bool {
        self.on
    }

    /// The setting read again where config.json's write time changed. Off
    /// drops what was read and any poll out; on makes a poll due at once.
    fn setting(&mut self) {
        let ticks = crate::sys::write_ticks(&self.config);
        if self.ticks == Some(ticks) {
            return;
        }
        let Some(on) = read_setting(&self.config) else {
            return;
        };
        self.ticks = Some(ticks);
        if on == self.on {
            return;
        }
        self.on = on;
        self.out = None;
        self.sched = Default::default();
        self.readings.clear();
        self.said.clear();
        self.checked_at = None;
    }

    /// Why the pages last read failed, if any did.
    fn why(&self) -> Option<String> {
        let all: Vec<&str> = self.sched.iter().filter_map(|s| s.why.as_deref()).collect();
        (!all.is_empty()).then(|| all.join("; "))
    }

    /// At a pass, at `now_ms`: the setting looked at, a reading past
    /// [STALE_MS] (or from the future) dropped, and a poll started of the
    /// pages that are due - OpenAI's asked for only where `codex_home` is a
    /// folder, and its reading gone with it.
    pub fn tick(&mut self, now_ms: i64, codex_home: &str) -> Lines {
        let mut lines = Lines::default();
        self.setting();
        if !self.on {
            return lines;
        }
        let codex_here = !codex_home.is_empty() && Path::new(codex_home).is_dir();
        if !codex_here {
            self.sched[Provider::Codex.index()] = Sched::default();
        }
        let kept = self.readings.len();
        self.readings
            .retain(|r| fresh(r.at, now_ms) && (codex_here || r.provider != Provider::Codex));
        if self.readings.len() < kept {
            let live: Vec<Provider> = self.readings.iter().map(|r| r.provider).collect();
            self.said.retain(|(p, _, _)| live.contains(p));
            lines.changed = true;
        }
        // no wait is longer than the longest back-off: a due time further
        // ahead is a clock set back, and a poll is due at once, as after a
        // sleep
        let cap = now_ms + BACKOFF_MS[BACKOFF_MS.len() - 1];
        for s in &mut self.sched {
            if s.next > cap {
                s.next = now_ms;
            }
        }
        if self.out.is_some() {
            return lines;
        }
        let want = Want {
            claude: now_ms >= self.sched[Provider::Claude.index()].next,
            codex: codex_here && now_ms >= self.sched[Provider::Codex.index()].next,
        };
        if !want.claude && !want.codex {
            return lines;
        }
        let (tx, rx) = mpsc::channel();
        let (get, stop) = (self.kit.get.clone(), self.stop.clone());
        let started = std::thread::Builder::new()
            .name("service".into())
            .spawn(move || {
                let _ = tx.send(ask(&*get, want, &stop));
            });
        match started {
            Ok(_) => {
                self.asked = want;
                self.out = Some(rx);
            }
            Err(e) => {
                let why = format!("the status read did not start: {e}");
                lines.quiet.push(format!("service: {why}"));
                for p in [Provider::Claude, Provider::Codex] {
                    if [want.claude, want.codex][p.index()] {
                        self.fail(p, now_ms, why.clone());
                    }
                }
            }
        }
        lines
    }

    /// `p`'s ask failed: its next by the back-off, its why kept.
    fn fail(&mut self, p: Provider, now_ms: i64, why: String) {
        let s = &mut self.sched[p.index()];
        s.fails += 1;
        let i = (s.fails as usize - 1).min(BACKOFF_MS.len() - 1);
        s.next = now_ms + BACKOFF_MS[i];
        s.why = Some(why);
    }

    /// The poll that ended since the last look, taken in at `now_ms`: each
    /// page that answered is a reading now and is asked again [EVERY_MS]
    /// on; each that did not leaves what there was, is said quiet and is
    /// asked again by its own back-off.
    pub fn land(&mut self, now_ms: i64) -> Lines {
        let mut lines = Lines::default();
        let Some(rx) = self.out.as_ref() else {
            return lines;
        };
        let a = match rx.try_recv() {
            Ok(a) => a,
            Err(mpsc::TryRecvError::Empty) => return lines,
            Err(mpsc::TryRecvError::Disconnected) => {
                let end = || Some(Err("the status read ended without an answer".to_string()));
                Answer {
                    claude: self.asked.claude.then(end).flatten(),
                    codex: self.asked.codex.then(end).flatten(),
                    ..Answer::default()
                }
            }
        };
        self.out = None;
        let before = (self.view(now_ms), self.why());
        let mut any = false;
        let asked = [self.asked.claude, self.asked.codex];
        for (p, got) in [(Provider::Claude, a.claude), (Provider::Codex, a.codex)] {
            // a page not asked keeps its reading and its schedule; one
            // asked and given no answer (a stop) too
            if !asked[p.index()] {
                continue;
            }
            match got {
                None => {}
                Some(Ok(mut r)) => {
                    r.at = now_ms;
                    any = true;
                    if a.titles_missing && p == Provider::Codex && r.affected() {
                        // the same trouble as before keeps its titles
                        if let Some(old) = self
                            .readings
                            .iter()
                            .find(|x| x.provider == p && x.worst == r.worst && x.status == r.status)
                        {
                            r.incidents = old.incidents.clone();
                        }
                    }
                    self.take(r, &mut lines);
                    self.sched[p.index()] = Sched {
                        next: now_ms + EVERY_MS,
                        ..Sched::default()
                    };
                }
                Some(Err(why)) => {
                    lines.quiet.push(format!("service: {}: {why}", p.host()));
                    self.fail(p, now_ms, format!("{}: {why}", p.host()));
                }
            }
        }
        lines.quiet.extend(a.quiet);
        if any {
            self.checked_at = Some(now_ms);
        }
        lines.changed = before != (self.view(now_ms), self.why());
        lines
    }

    /// `r` in place of its provider's reading, a change of its trouble
    /// said.
    fn take(&mut self, r: Reading, lines: &mut Lines) {
        let key = format!("{}|{}", r.worst, r.status);
        let was = self.said.iter().position(|(p, _, _)| *p == r.provider);
        if r.affected() {
            let same = was.is_some_and(|i| self.said[i].2 == key);
            if !same {
                lines.said.push(format!(
                    "service: {} {} ({})",
                    r.label(),
                    r.status,
                    incidents_said(r.incidents.len())
                ));
                let entry = (r.provider, r.label(), key);
                match was {
                    Some(i) => self.said[i] = entry,
                    None => self.said.push(entry),
                }
            }
        } else if let Some(i) = was {
            let (_, label, _) = self.said.remove(i);
            lines
                .said
                .push(format!("service: {label} operational again"));
        }
        self.readings.retain(|x| x.provider != r.provider);
        self.readings.push(r);
    }

    /// The readings still fresh at `now_ms`, Claude's first, as values.
    fn shown(&self, now_ms: i64) -> Vec<Value> {
        let mut fresh: Vec<&Reading> = self
            .readings
            .iter()
            .filter(|r| fresh(r.at, now_ms))
            .collect();
        fresh.sort_by_key(|r| r.provider == Provider::Codex);
        fresh.into_iter().map(Reading::to_value).collect()
    }

    /// [Poll::shown] without when each was read: what a pass shows that a
    /// poll finding the same changes not.
    fn view(&self, now_ms: i64) -> Vec<Value> {
        let mut v = self.shown(now_ms);
        for p in &mut v {
            if let Some(o) = p.as_object_mut() {
                o.remove("at");
            }
        }
        v
    }

    /// `header.service` at `now_ms`:
    /// `{on, checkedAt, why, providers:[{provider, page, label, at, status,
    /// worst, components:[{name, status}], incidents:[{name, status, impact,
    /// link, since}]}]}`; off, none of it.
    pub fn value(&self, now_ms: i64) -> Value {
        if !self.on {
            return json!({ "on": false, "checkedAt": null, "why": null, "providers": [] });
        }
        json!({
            "on": true,
            "checkedAt": self.checked_at,
            "why": self.why(),
            "providers": self.shown(now_ms),
        })
    }

    /// At the host's start: the last snapshot's readings no older than
    /// [STALE_MS] at `now_ms` taken back, the next poll due [EVERY_MS]
    /// after the last one, so a restart is no gap and no extra GET.
    pub fn restore(&mut self, last: Option<&Value>, now_ms: i64) {
        if !self.on {
            return;
        }
        let Some(s) = last
            .and_then(|s| s.get("header"))
            .and_then(|h| h.get("service"))
        else {
            return;
        };
        for r in s
            .get("providers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Reading::from_value)
            .filter(|r| fresh(r.at, now_ms))
        {
            // told already: no line of its own for a restart
            if r.affected() {
                self.said
                    .push((r.provider, r.label(), format!("{}|{}", r.worst, r.status)));
            }
            self.readings.retain(|x| x.provider != r.provider);
            self.readings.push(r);
        }
        if let Some(c) = s.get("checkedAt").and_then(Value::as_i64) {
            self.checked_at = Some(c);
            // a `checkedAt` ahead of now (a clock set back) is no later
            // than a poll 120 s on
            let next = (c + EVERY_MS).min(now_ms + EVERY_MS);
            for s in &mut self.sched {
                s.next = next;
            }
        }
    }

    /// The host's end: a poll still out told to stop and its answer
    /// dropped; no state outlives the host but overlay.json.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.out = None;
    }
}

// ---- the snapshot ----------------------------------------------------------

/// `ms` as HH:mm in `zone`.
fn hm(ms: i64, zone: Zone) -> Option<String> {
    DateTime::<Utc>::from_timestamp_millis(ms).map(|t| zone.wall(t).format("%H:%M").to_string())
}

/// The notes of a `header.service`: one `{kind: "service", tone, text}` per
/// provider in trouble. The text, a line each: the component, its status
/// and the first incident's title; then each incident as `<title> -
/// <status>, since HH:mm` and its link (the page's where there is none);
/// then `<page>, checked HH:mm` (when that page was read, its `at`). The
/// first line is what the strip shows.
pub fn notes(service: &Value, zone: Zone) -> Vec<Value> {
    service
        .get("providers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let str_of = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or_default();
            let status = str_of("status");
            if status == OPERATIONAL || rank(status).is_none() {
                return None;
            }
            let label = Some(str_of("label"))
                .filter(|l| !l.is_empty())
                .unwrap_or(str_of("worst"));
            let page = str_of("page");
            let incs = p
                .get("incidents")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            let mut head = format!("{label}: {}", status.replace('_', " "));
            if let Some(first) = incs.first() {
                head.push_str(" - ");
                head.push_str(
                    first
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                );
            }
            let mut lines = vec![head];
            if incs.is_empty() {
                lines.push(page.to_string());
            }
            for i in incs {
                let s = |k: &str| i.get(k).and_then(Value::as_str).unwrap_or_default();
                let mut l = format!("{} - {}", s("name"), s("status"));
                if let Some(t) = i
                    .get("since")
                    .and_then(Value::as_i64)
                    .and_then(|t| hm(t, zone))
                {
                    l.push_str(&format!(", since {t}"));
                }
                lines.push(l);
                lines.push(s("link").to_string());
            }
            let host = page.strip_prefix("https://").unwrap_or(page);
            // when this page was read: the other's read is not its
            let checked = p
                .get("at")
                .and_then(Value::as_i64)
                .and_then(|t| hm(t, zone));
            lines.push(match &checked {
                Some(t) => format!("{host}, checked {t}"),
                None => host.to_string(),
            });
            Some(json!({ "kind": "service", "tone": tone(status), "text": lines.join("\n") }))
        })
        .collect()
}

/// `service` (a [Poll::value], Null for a rig with no kit: nothing then) as
/// the snapshot's `header.service`, its [notes] after the pass's own.
pub fn stamp(snap: &mut Value, service: Value, zone: Zone) {
    if service.is_null() {
        return;
    }
    let notes = notes(&service, zone);
    let Some(h) = snap.get_mut("header").and_then(Value::as_object_mut) else {
        return;
    };
    h.insert("service".into(), service);
    if notes.is_empty() {
        return;
    }
    match h.get_mut("notes") {
        Some(Value::Array(a)) => a.extend(notes),
        _ => {
            h.insert("notes".into(), Value::Array(notes));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::FixedOffset;
    use std::sync::Mutex;
    use std::time::Instant;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../tests/fixtures/status")
                .join(name),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn reply(status: u16, body: &str) -> Reply {
        Reply {
            status,
            retry_after: None,
            body: body.as_bytes().to_vec(),
        }
    }

    fn json_of(name: &str) -> Value {
        body_json(&reply(200, &fixture(name))).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn utc() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(0).unwrap())
    }

    /// A summary with Claude Code at `status` and the incidents given.
    fn summary(code: &str, api: &str, incidents: Value) -> Value {
        json!({
            "components": [
                { "name": "claude.ai", "status": "operational" },
                { "name": "Claude API (api.anthropic.com)", "status": api },
                { "name": "Claude Code", "status": code },
            ],
            "incidents": incidents,
        })
    }

    fn inc(name: &str, status: &str, on: &[&str], link: &str) -> Value {
        json!({ "name": name, "status": status, "impact": "major", "shortlink": link,
            "created_at": "2026-12-05T13:40:12.000Z",
            "components": on.iter().map(|n| json!({ "name": n })).collect::<Vec<_>>() })
    }

    // ---- the fixtures

    #[test]
    fn claude_all_operational_is_no_badge() {
        let r = parse_claude(&json_of("claude-summary-ok.json")).unwrap();
        assert_eq!(
            (r.status.as_str(), r.worst.as_str()),
            ("operational", "Claude Code")
        );
        assert!(!r.affected() && r.incidents.is_empty());
        assert_eq!(r.components.len(), 2);
        assert!(notes(&json!({ "providers": [r.to_value()] }), utc()).is_empty());
    }

    #[test]
    fn claude_code_in_partial_outage_has_its_incident_and_a_warn_note() {
        let mut r = parse_claude(&json_of("claude-summary-incident.json")).unwrap();
        assert_eq!(r.provider, Provider::Claude);
        assert_eq!(
            (r.status.as_str(), r.worst.as_str()),
            ("partial_outage", "Claude Code")
        );
        // the API stays operational
        assert!(
            r.components
                .iter()
                .any(|(n, s)| n.starts_with("Claude API") && s == "operational")
        );
        assert_eq!(r.incidents.len(), 1);
        let i = &r.incidents[0];
        assert_eq!(i.name, "Elevated errors on Claude Code");
        assert_eq!(
            (i.status.as_str(), i.impact.as_str()),
            ("investigating", "major")
        );
        assert_eq!(i.link, "https://stspg.io/fx0example");
        assert_eq!(i.since, Some(1_796_478_012_000));
        r.at = 1_796_479_200_000;
        let v = json!({ "on": true, "checkedAt": r.at, "why": null, "providers": [r.to_value()] });
        let n = notes(&v, utc());
        assert_eq!(n.len(), 1);
        assert_eq!(n[0]["kind"], "service");
        assert_eq!(n[0]["tone"], "warn");
        let t = n[0]["text"].as_str().unwrap();
        assert_eq!(
            t.lines().collect::<Vec<_>>(),
            [
                "Claude Code: partial outage - Elevated errors on Claude Code",
                "Elevated errors on Claude Code - investigating, since 13:40",
                "https://stspg.io/fx0example",
                "status.claude.com, checked 14:00",
            ]
        );
    }

    #[test]
    fn a_claude_ai_only_incident_is_no_badge() {
        let r = parse_claude(&json_of("claude-summary-claudeai-only.json")).unwrap();
        assert!(!r.affected(), "{r:?}");
        assert!(r.incidents.is_empty());
    }

    #[test]
    fn openai_agents_degraded_is_no_badge() {
        let r = parse_openai(&json_of("openai-components-ok.json")).unwrap();
        assert_eq!(r.provider, Provider::Codex);
        assert!(!r.affected(), "{r:?}");
        let names: Vec<&str> = r.components.iter().map(|c| c.0.as_str()).collect();
        assert_eq!(names, ["Codex API", "CLI"], "the page's order");
        // the 37 components, Login twice among them, are read all the same
        assert_eq!(
            json_of("openai-components-ok.json")["components"]
                .as_array()
                .unwrap()
                .len(),
            37
        );
    }

    #[test]
    fn openai_cli_down_is_a_badge_with_no_title_and_the_page_as_its_link() {
        let mut r = parse_openai(&json_of("openai-components-cli-down.json")).unwrap();
        assert_eq!(
            (r.status.as_str(), r.worst.as_str()),
            ("partial_outage", "CLI")
        );
        assert_eq!(r.label(), "Codex CLI");
        // the capture's two incidents: the Agents API's does not match, the
        // Codex Cloud tasks' title says Codex
        attach_openai_incidents(&mut r, &json_of("openai-summary.json"));
        let names: Vec<&str> = r.incidents.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            ["Intermittent errors starting and resuming Codex Cloud tasks"]
        );
        assert_eq!(r.incidents[0].link, "https://status.openai.com");
        assert_eq!(r.incidents[0].since, Some(1_796_411_439_000));
        r.at = 1_796_479_200_000;
        let n = notes(
            &json!({ "checkedAt": r.at, "providers": [r.to_value()] }),
            utc(),
        );
        assert_eq!(n[0]["tone"], "warn");
        assert_eq!(
            n[0]["text"].as_str().unwrap().lines().collect::<Vec<_>>(),
            [
                "Codex CLI: partial outage - Intermittent errors starting and resuming Codex Cloud tasks",
                "Intermittent errors starting and resuming Codex Cloud tasks - monitoring, since 19:10",
                "https://status.openai.com",
                "status.openai.com, checked 14:00"
            ]
        );
        // with no summary read (its fetch failed), no title: the page alone
        r.incidents.clear();
        let n = notes(
            &json!({ "checkedAt": r.at, "providers": [r.to_value()] }),
            utc(),
        );
        assert_eq!(
            n[0]["text"].as_str().unwrap().lines().collect::<Vec<_>>(),
            [
                "Codex CLI: partial outage",
                "https://status.openai.com",
                "status.openai.com, checked 14:00"
            ]
        );
    }

    #[test]
    fn an_openai_incident_is_attached_by_its_title_with_the_page_as_its_link() {
        let mut r = parse_openai(&json_of("openai-components-cli-down.json")).unwrap();
        let s = json!({ "incidents": [
            { "name": "Elevated error rates in the Agents API", "status": "monitoring", "impact": "minor" },
            { "name": "Codex elevated errors", "status": "investigating", "impact": "major",
              "created_at": "2026-12-05T10:00:00Z" },
            { "name": "CLI is down", "status": "identified", "impact": "major" },
            { "name": "Codex was down", "status": "resolved", "impact": "major" },
            { "name": "Decoded", "status": "identified", "impact": "minor" },
        ] });
        attach_openai_incidents(&mut r, &s);
        let names: Vec<&str> = r.incidents.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Codex elevated errors", "CLI is down"]);
        assert!(
            r.incidents
                .iter()
                .all(|i| i.link == "https://status.openai.com")
        );
        // a reading that is operational takes none
        let mut ok = parse_openai(&json_of("openai-components-ok.json")).unwrap();
        attach_openai_incidents(&mut ok, &s);
        assert!(ok.incidents.is_empty());
    }

    #[test]
    fn the_captures_agents_incident_names_neither_codex_nor_cli() {
        let s = json_of("openai-summary.json");
        let hit: Vec<bool> = s["incidents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| codex_title().is_match(i["name"].as_str().unwrap()))
            .collect();
        assert_eq!(hit, [false, true]);
    }

    #[test]
    fn the_404_page_is_no_answer() {
        let html = fixture("openai-404.html");
        assert_eq!(body_json(&reply(404, &html)).unwrap_err(), "HTTP 404");
        // even as a 200: HTML is not JSON
        assert_eq!(
            body_json(&reply(200, &html)).unwrap_err(),
            "the answer was not JSON"
        );
    }

    // ---- what is no answer

    #[test]
    fn a_status_other_than_200_an_oversize_or_bad_body_is_no_answer() {
        for code in [301, 302, 407, 429, 500, 503] {
            assert_eq!(
                body_json(&reply(code, "{}")).unwrap_err(),
                format!("HTTP {code}")
            );
        }
        let big = format!("{{\"components\":[],\"pad\":\"{}\"}}", "x".repeat(BODY_MAX));
        assert!(
            body_json(&reply(200, &big))
                .unwrap_err()
                .contains("512 KiB")
        );
        let at_cap = format!("{{\"pad\":\"{}\"}}", "x".repeat(BODY_MAX - 10));
        assert!(body_json(&reply(200, &at_cap)).is_ok());
        assert!(body_json(&reply(200, "{\"components\": [")).is_err());
        assert!(body_json(&reply(200, "")).is_err());
        // a BOM is stripped
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice(b"{\"a\":1}");
        let r = Reply {
            status: 200,
            retry_after: None,
            body: bom,
        };
        assert_eq!(body_json(&r).unwrap()["a"], 1);
    }

    #[test]
    fn an_unknown_status_word_or_a_missing_component_is_no_badge() {
        // Claude Code says a word that is none, the API is not there
        let v = json!({ "components": [
            { "name": "Claude Code", "status": "on_fire" },
            { "name": "claude.ai", "status": "major_outage" },
        ] });
        assert!(parse_claude(&v).is_err());
        assert!(parse_claude(&json!({ "components": [] })).is_err());
        assert!(parse_claude(&json!({})).is_err());
        assert!(parse_claude(&json!([1, 2])).is_err());
        // an unknown word is passed over, the other counted component read
        let v = summary("on_fire", "major_outage", json!([]));
        let r = parse_claude(&v).unwrap();
        assert_eq!(
            r.components,
            [(
                "Claude API (api.anthropic.com)".to_string(),
                "major_outage".to_string()
            )]
        );
        assert!(
            parse_openai(
                &json!({ "components": [{ "name": "Agents", "status": "major_outage" }] })
            )
            .is_err()
        );
        assert!(
            parse_openai(&json!({ "components": [{ "name": "CLI", "status": "bad" }] })).is_err()
        );
    }

    // ---- which components and incidents count

    #[test]
    fn the_worse_of_claude_code_and_the_api_shows_and_a_tie_is_claude_code() {
        let r = parse_claude(&summary("degraded_performance", "major_outage", json!([]))).unwrap();
        assert_eq!(
            (r.status.as_str(), r.worst.as_str()),
            ("major_outage", "Claude API (api.anthropic.com)")
        );
        let r = parse_claude(&summary("partial_outage", "partial_outage", json!([]))).unwrap();
        assert_eq!(r.worst, "Claude Code");
        let r = parse_claude(&summary("under_maintenance", "operational", json!([]))).unwrap();
        assert_eq!(
            (r.status.as_str(), r.worst.as_str()),
            ("under_maintenance", "Claude Code")
        );
        assert_eq!(tone("under_maintenance"), "dim");
        assert_eq!(tone("major_outage"), "error");
        assert_eq!(tone("degraded_performance"), "warn");
    }

    #[test]
    fn a_name_listed_twice_takes_its_worse_status_and_any_case() {
        let v = json!({ "components": [
            { "name": "CLI", "status": "operational" },
            { "name": "Login", "status": "major_outage" },
            { "name": "cli", "status": "degraded_performance" },
            { "name": "Codex api", "status": "operational" },
        ] });
        let r = parse_openai(&v).unwrap();
        assert_eq!(r.components.len(), 2);
        assert_eq!(
            (r.status.as_str(), r.worst.as_str()),
            ("degraded_performance", "CLI")
        );
    }

    #[test]
    fn an_incident_on_a_component_that_reads_operational_shows_nothing() {
        let inc = inc(
            "Elevated errors",
            "investigating",
            &["Claude Code"],
            "https://stspg.io/a",
        );
        let r = parse_claude(&summary("operational", "operational", json!([inc.clone()]))).unwrap();
        assert!(!r.affected() && r.incidents.is_empty());
        // the same incident with the component in trouble
        let r = parse_claude(&summary("partial_outage", "operational", json!([inc]))).unwrap();
        assert_eq!(r.incidents.len(), 1);
    }

    #[test]
    fn a_component_in_trouble_with_no_incident_has_none() {
        let r = parse_claude(&summary("partial_outage", "operational", json!([]))).unwrap();
        assert!(r.affected() && r.incidents.is_empty());
        // an incident on claude.ai alone does not match
        let other = inc(
            "claude.ai down",
            "investigating",
            &["claude.ai"],
            "https://stspg.io/a",
        );
        let r = parse_claude(&summary("partial_outage", "operational", json!([other]))).unwrap();
        assert!(r.incidents.is_empty());
        let n = notes(
            &json!({ "providers": [{ "status": "partial_outage", "label": "Claude Code",
            "page": "https://status.claude.com", "incidents": [] }] }),
            utc(),
        );
        assert_eq!(
            n[0]["text"].as_str().unwrap(),
            "Claude Code: partial outage\nhttps://status.claude.com\nstatus.claude.com"
        );
    }

    #[test]
    fn titles_are_cleaned_and_capped_and_links_are_https_or_the_page() {
        let long = format!("A{}\u{7}B\nC{}", "x".repeat(40), "y".repeat(100));
        let list = json!([
            inc(
                &long,
                "investigating",
                &["Claude Code"],
                "https://stspg.io/ok"
            ),
            inc(
                "Plain link",
                "identified",
                &["Claude Code"],
                "http://stspg.io/plain"
            ),
            inc("No link", "identified", &["Claude Code"], ""),
            inc(
                "Space in link",
                "identified",
                &["Claude Code"],
                "https://stspg.io/a b"
            ),
            inc(
                "Fourth",
                "identified",
                &["Claude Code"],
                "https://stspg.io/4"
            ),
            inc(
                "Resolved one",
                "resolved",
                &["Claude Code"],
                "https://stspg.io/r"
            ),
        ]);
        let r = parse_claude(&summary("partial_outage", "operational", list)).unwrap();
        assert_eq!(r.incidents.len(), INCIDENTS_MAX, "at most three");
        let t = &r.incidents[0].name;
        assert_eq!(t.chars().count(), TITLE_MAX);
        assert!(
            t.ends_with("...") && t.starts_with('A') && !t.contains(['\u{7}', '\n']),
            "{t:?}"
        );
        assert_eq!(r.incidents[0].link, "https://stspg.io/ok");
        for i in &r.incidents[1..] {
            assert_eq!(i.link, "https://status.claude.com", "{i:?}");
        }
        // a resolved incident is passed over, so the fourth is the third
        let r = parse_claude(&summary(
            "partial_outage",
            "operational",
            json!([
                inc(
                    "Resolved one",
                    "resolved",
                    &["Claude Code"],
                    "https://stspg.io/r"
                ),
                inc("Open", "monitoring", &["Claude Code"], "https://stspg.io/o"),
            ]),
        ))
        .unwrap();
        assert_eq!(r.incidents.len(), 1);
        assert_eq!(r.incidents[0].name, "Open");
    }

    #[test]
    fn the_notes_tone_is_by_the_status_and_one_note_is_made_per_provider_in_trouble() {
        let mk = |p: &str, s: &str| {
            json!({ "provider": p, "page": "https://x.example", "label": "L",
            "status": s, "worst": "L", "incidents": [] })
        };
        let v = json!({ "checkedAt": null, "providers": [mk("Claude", "major_outage"),
            mk("Codex", "under_maintenance"), mk("Claude", "operational"), mk("Claude", "bogus")] });
        let n = notes(&v, utc());
        assert_eq!(n.len(), 2);
        assert_eq!(
            (n[0]["tone"].as_str(), n[1]["tone"].as_str()),
            (Some("error"), Some("dim"))
        );
        assert!(notes(&Value::Null, utc()).is_empty());
    }

    #[test]
    fn the_log_counts_incidents_in_words() {
        assert_eq!(incidents_said(0), "no incident");
        assert_eq!(incidents_said(1), "1 incident");
        assert_eq!(incidents_said(3), "3 incidents");
    }

    #[test]
    fn a_reading_comes_back_from_its_value() {
        let mut r = parse_claude(&json_of("claude-summary-incident.json")).unwrap();
        r.at = 5;
        assert_eq!(Reading::from_value(&r.to_value()), Some(r.clone()));
        let mut v = r.to_value();
        v["status"] = json!("weird");
        assert_eq!(Reading::from_value(&v), None);
        let mut v = r.to_value();
        v["at"] = json!(0);
        assert_eq!(Reading::from_value(&v), None);
        assert_eq!(Reading::from_value(&json!({})), None);
    }

    // ---- stamp

    #[test]
    fn stamp_with_null_leaves_the_snapshot_and_a_value_is_written_with_its_notes() {
        let base = json!({ "header": { "notes": [{ "text": "a", "tone": "dim" }] }, "rows": [] });
        let mut s = base.clone();
        stamp(&mut s, Value::Null, utc());
        assert_eq!(s, base);
        // off: the value, no note
        let off = json!({ "on": false, "checkedAt": null, "why": null, "providers": [] });
        stamp(&mut s, off.clone(), utc());
        assert_eq!(s["header"]["service"], off);
        assert_eq!(s["header"]["notes"].as_array().unwrap().len(), 1);
        // in trouble: the note after the pass's own
        let mut r = parse_claude(&json_of("claude-summary-incident.json")).unwrap();
        r.at = 1_796_479_200_000;
        let v = json!({ "on": true, "checkedAt": r.at, "why": null, "providers": [r.to_value()] });
        let mut s = base.clone();
        stamp(&mut s, v.clone(), utc());
        assert_eq!(s["header"]["service"], v);
        let notes = s["header"]["notes"].as_array().unwrap();
        assert_eq!(
            (
                notes.len(),
                notes[0]["text"].as_str(),
                notes[1]["kind"].as_str()
            ),
            (2, Some("a"), Some("service"))
        );
        // no notes list yet: made
        let mut s = json!({ "header": {} });
        stamp(&mut s, v, utc());
        assert_eq!(s["header"]["notes"].as_array().unwrap().len(), 1);
        // no header: nothing to write into
        let mut s = json!({ "rows": [] });
        stamp(&mut s, json!({ "on": true }), utc());
        assert_eq!(s, json!({ "rows": [] }));
    }

    // ---- the schedule

    /// A GET that answers from the fixtures and counts what it was asked.
    #[derive(Clone, Default)]
    struct Fake {
        asked: Arc<Mutex<Vec<String>>>,
        /// the failures to come, `curl`, `503` or `html`
        fail: Arc<Mutex<Vec<&'static str>>>,
        claude: Arc<Mutex<&'static str>>,
        openai: Arc<Mutex<&'static str>>,
        /// OpenAI's `components.json` and its `summary.json` that say 503
        openai_down: Arc<Mutex<bool>>,
        summary_down: Arc<Mutex<bool>>,
    }

    impl Fake {
        fn new() -> Fake {
            let f = Fake::default();
            *f.claude.lock().unwrap() = "claude-summary-ok.json";
            *f.openai.lock().unwrap() = "openai-components-ok.json";
            f
        }

        fn kit(&self) -> Kit {
            Kit {
                get: Arc::new(self.clone()),
            }
        }

        fn calls(&self) -> usize {
            self.asked.lock().unwrap().len()
        }
    }

    impl Get for Fake {
        fn get(&self, host: &str, path: &str) -> Result<Reply, String> {
            self.asked.lock().unwrap().push(format!("{host}{path}"));
            // each failure once, in order, on Claude's page
            if host == "status.claude.com" {
                let mut f = self.fail.lock().unwrap();
                if !f.is_empty() {
                    return match f.remove(0) {
                        "curl" => Err("Could not resolve host".into()),
                        "503" => Ok(reply(503, "down")),
                        _ => Ok(reply(200, "<html>")),
                    };
                }
            }
            if host == "status.openai.com" {
                let down = if path == OPENAI_COMPONENTS {
                    &self.openai_down
                } else {
                    &self.summary_down
                };
                if *down.lock().unwrap() {
                    return Ok(reply(503, "down"));
                }
            }
            let name = match (host, path) {
                ("status.claude.com", _) => *self.claude.lock().unwrap(),
                (_, OPENAI_COMPONENTS) => *self.openai.lock().unwrap(),
                _ => "openai-summary.json",
            };
            Ok(reply(200, &fixture(name)))
        }
    }

    const T0: i64 = 1_800_000_000_000;

    fn dir(name: &str) -> PathBuf {
        let d = crate::host::test_data().join("service").join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A poll on no config.json (on), its codex home a real folder or none.
    fn poll(f: &Fake, name: &str) -> (Poll, String, PathBuf) {
        let d = dir(name);
        let home = d.join("codex");
        std::fs::create_dir_all(&home).unwrap();
        let cfg = d.join("config.json");
        (
            Poll::new(f.kit(), cfg.clone()),
            home.to_string_lossy().into_owned(),
            cfg,
        )
    }

    /// `tick` at `now`, then the poll's end taken in at `now` too.
    fn run(p: &mut Poll, now: i64, home: &str) -> Lines {
        let mut l = p.tick(now, home);
        let t = Instant::now();
        while p.busy() && t.elapsed() < Duration::from_secs(10) {
            let got = p.land(now);
            if got != Lines::default() || !p.busy() {
                l.said.extend(got.said);
                l.quiet.extend(got.quiet);
                l.changed |= got.changed;
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!p.busy(), "the poll did not end");
        l
    }

    #[test]
    fn a_poll_every_120_seconds_and_each_reading_is_stamped() {
        let f = Fake::new();
        let (mut p, home, _) = poll(&f, "cadence");
        let l = run(&mut p, T0, &home);
        // Claude's page, OpenAI's components (all operational: no summary)
        assert_eq!(f.calls(), 2, "{:?}", f.asked.lock().unwrap());
        assert!(l.quiet.is_empty() && l.said.is_empty());
        let v = p.value(T0);
        assert_eq!(v["on"], true);
        assert_eq!(v["checkedAt"], T0);
        assert_eq!(v["why"], Value::Null);
        assert_eq!(v["providers"].as_array().unwrap().len(), 2);
        assert_eq!(v["providers"][0]["provider"], "Claude");
        assert_eq!(v["providers"][1]["provider"], "Codex");
        // not due until 120 s on
        p.tick(T0 + 119_999, &home);
        assert!(!p.busy());
        assert_eq!(f.calls(), 2);
        run(&mut p, T0 + 120_000, &home);
        assert_eq!(f.calls(), 4);
    }

    #[test]
    fn a_page_in_trouble_is_said_once_and_again_when_it_is_over() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        *f.openai.lock().unwrap() = "openai-components-cli-down.json";
        let (mut p, home, _) = poll(&f, "said");
        let l = run(&mut p, T0, &home);
        assert_eq!(
            l.said,
            [
                "service: Claude Code partial_outage (1 incident)",
                "service: Codex CLI partial_outage (1 incident)"
            ]
        );
        assert!(l.changed);
        // OpenAI's summary asked for its incident titles
        assert!(
            f.asked
                .lock()
                .unwrap()
                .iter()
                .any(|a| a == "status.openai.com/api/v2/summary.json")
        );
        // the same again: nothing said, nothing changed
        let l = run(&mut p, T0 + EVERY_MS, &home);
        assert!(l.said.is_empty(), "{l:?}");
        assert!(!l.changed);
        // over: said again
        *f.claude.lock().unwrap() = "claude-summary-ok.json";
        let l = run(&mut p, T0 + 2 * EVERY_MS, &home);
        assert_eq!(l.said, ["service: Claude Code operational again"]);
        assert!(l.changed);
        assert_eq!(
            p.value(T0 + 2 * EVERY_MS)["providers"][0]["status"],
            "operational"
        );
    }

    #[test]
    fn a_failed_poll_backs_off_120_240_480_then_900_and_a_success_resets() {
        let f = Fake::new();
        let (mut p, home, _) = poll(&f, "backoff");
        f.fail.lock().unwrap().extend(["curl"; 6]);
        let mut now = T0;
        let mut waits = Vec::new();
        for _ in 0..5 {
            let l = run(&mut p, now, &home);
            assert!(
                l.quiet
                    .iter()
                    .any(|q| q.starts_with("service: status.claude.com: ")),
                "{l:?}"
            );
            waits.push(p.sched[0].next - now);
            now = p.sched[0].next;
        }
        assert_eq!(waits, [120_000, 240_000, 480_000, 900_000, 900_000]);
        // one more failure is still the cap, a success resets
        f.fail.lock().unwrap().clear();
        run(&mut p, now, &home);
        assert_eq!(p.sched[0].next - now, EVERY_MS);
        assert_eq!(p.value(now)["why"], Value::Null);
        // and the next failure is 120 again
        f.fail.lock().unwrap().push("503");
        let now = p.sched[0].next;
        let l = run(&mut p, now, &home);
        assert_eq!(l.quiet[0], "service: status.claude.com: HTTP 503");
        assert_eq!(p.sched[0].next - now, 120_000);
        assert_eq!(p.value(now)["why"], "status.claude.com: HTTP 503");
    }

    #[test]
    fn a_failure_never_makes_a_badge_nor_clears_a_fresh_one() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        let (mut p, home, _) = poll(&f, "keeps");
        run(&mut p, T0, &home);
        let shown = p.value(T0)["providers"][0].clone();
        assert_eq!(shown["status"], "partial_outage");
        for why in ["html", "503", "curl"] {
            f.fail.lock().unwrap().push(why);
            let now = p.sched[0].next;
            run(&mut p, now, &home);
            // the old reading is the one shown, as it was read
            assert_eq!(p.value(now)["providers"][0], shown, "{why}");
            assert!(p.value(now)["why"].is_string());
        }
        // no badge from a failure alone
        let f = Fake::new();
        f.fail.lock().unwrap().push("html");
        let (mut p, home, _) = poll(&f, "no-badge");
        run(&mut p, T0, &home);
        assert!(notes(&p.value(T0), utc()).is_empty());
        assert_eq!(
            p.value(T0)["providers"].as_array().unwrap().len(),
            1,
            "OpenAI's read stands"
        );
    }

    #[test]
    fn a_reading_is_shown_600_seconds_and_gone_at_601() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        let (mut p, home, _) = poll(&f, "stale");
        run(&mut p, T0, &home);
        assert!(
            !p.value(T0 + 600_000)["providers"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(
            p.value(T0 + 600_001)["providers"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        // a tick past it drops the reading and what was said of it: the
        // poll it starts, failing, leaves Claude with none
        f.fail.lock().unwrap().push("curl");
        run(&mut p, T0 + 601_000, &home);
        assert!(p.readings.iter().all(|r| r.provider != Provider::Claude));
        assert!(p.said.is_empty());
    }

    #[test]
    fn after_a_sleep_the_old_reading_is_dropped_and_a_poll_is_due_at_once() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        let (mut p, home, _) = poll(&f, "sleep");
        run(&mut p, T0, &home);
        let calls = f.calls();
        // the wall clock a day on: due, the reading past STALE
        let later = T0 + 86_400_000;
        assert!(p.value(later)["providers"].as_array().unwrap().is_empty());
        let l = p.tick(later, &home);
        assert!(p.busy(), "due at once");
        assert!(l.changed, "the dropped reading is a change");
        let _ = run(&mut p, later, &home);
        assert!(f.calls() > calls);
    }

    /// `text` written to `cfg`, until its write ticks are not `was`.
    fn rewrite(cfg: &Path, text: &str, was: Option<i64>) {
        for _ in 0..100 {
            std::fs::write(cfg, text).unwrap();
            if Some(crate::sys::write_ticks(cfg)) != was {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the write time did not change");
    }

    #[test]
    fn off_asks_nothing_and_clears_and_on_asks_at_once() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        let (mut p, home, cfg) = poll(&f, "setting");
        run(&mut p, T0, &home);
        assert_eq!(p.value(T0)["providers"].as_array().unwrap().len(), 2);
        let calls = f.calls();
        rewrite(&cfg, "{\"overlay\":{\"serviceStatus\":false}}", p.ticks);
        // due by the clock, but off: seen within the pass
        let l = p.tick(T0 + 10 * EVERY_MS, &home);
        assert!(!p.on() && !p.busy());
        assert_eq!(l, Lines::default());
        let off = json!({ "on": false, "checkedAt": null, "why": null, "providers": [] });
        assert_eq!(p.value(T0 + 10 * EVERY_MS), off);
        assert_eq!(f.calls(), calls, "off asks nothing");
        // stamped off: the value, no badge note
        let mut s = json!({ "header": { "notes": [] } });
        stamp(&mut s, p.value(T0), utc());
        assert_eq!(s["header"]["service"], off);
        assert!(s["header"]["notes"].as_array().unwrap().is_empty());
        // on again, with no restart: asked at once, from nothing
        rewrite(&cfg, "{\"overlay\":{\"serviceStatus\":true}}", p.ticks);
        p.tick(T0 + 10 * EVERY_MS + 1, &home);
        assert!(p.on() && p.busy());
        assert!(p.readings.is_empty());
    }

    #[test]
    fn the_setting_is_on_unless_it_says_false() {
        let d = dir("read-setting");
        let path = d.join("config.json");
        assert_eq!(read_setting(&path), Some(true), "no file");
        let cases = [
            ("{}", Some(true)),
            ("{\"overlay\":{}}", Some(true)),
            ("{\"overlay\":{\"serviceStatus\":null}}", Some(true)),
            ("{\"overlay\":{\"serviceStatus\":true}}", Some(true)),
            ("{\"overlay\":{\"serviceStatus\":false}}", Some(false)),
            ("{\"overlay\":{\"serviceStatus\":0}}", Some(false)),
            (
                "\u{feff}{\"overlay\":{\"serviceStatus\":false}}",
                Some(false),
            ),
            ("{\"overlay\":{\"serviceStatus\":fal", None),
            ("", None),
        ];
        for (text, want) in cases {
            std::fs::write(&path, text).unwrap();
            assert_eq!(read_setting(&path), want, "{text:?}");
        }
    }

    #[test]
    fn a_bad_config_keeps_the_setting_as_it_was() {
        let f = Fake::new();
        let (mut p, home, cfg) = poll(&f, "bad-config");
        std::fs::write(&cfg, "{\"overlay\":{\"serviceStatus\":false").unwrap();
        p.tick(T0, &home);
        assert!(p.on() && p.busy(), "a half-written file is not off");
    }

    #[test]
    fn with_no_codex_home_openai_is_never_asked() {
        let f = Fake::new();
        *f.openai.lock().unwrap() = "openai-components-cli-down.json";
        let d = dir("no-codex");
        let mut p = Poll::new(f.kit(), d.join("config.json"));
        let none = d.join("no-such-home").to_string_lossy().into_owned();
        let l = run(&mut p, T0, &none);
        assert_eq!(
            f.asked.lock().unwrap().as_slice(),
            ["status.claude.com/api/v2/summary.json"]
        );
        assert!(l.quiet.is_empty());
        assert_eq!(p.value(T0)["providers"].as_array().unwrap().len(), 1);
        // the home gone later: OpenAI's reading no longer stands
        let home = d.join("codex");
        std::fs::create_dir_all(&home).unwrap();
        run(&mut p, T0 + EVERY_MS, &home.to_string_lossy());
        assert_eq!(
            p.value(T0 + EVERY_MS)["providers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        run(&mut p, T0 + 2 * EVERY_MS, &none);
        assert_eq!(
            p.value(T0 + 2 * EVERY_MS)["providers"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // an empty home is none
        run(&mut p, T0 + 3 * EVERY_MS, "");
        assert_eq!(
            p.value(T0 + 3 * EVERY_MS)["providers"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn a_restart_takes_back_what_is_fresh_and_polls_120_seconds_after_the_last() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        let (mut p, home, _) = poll(&f, "restore-from");
        run(&mut p, T0, &home);
        let last = json!({ "header": { "service": p.value(T0) } });
        // the next host, 60 s on
        let f2 = Fake::new();
        let (mut q, home, _) = poll(&f2, "restore-to");
        q.restore(Some(&last), T0 + 60_000);
        assert_eq!(q.value(T0 + 60_000)["providers"], p.value(T0)["providers"]);
        assert_eq!(q.value(T0 + 60_000)["checkedAt"], T0);
        // not due until checkedAt + 120 s, and no line for what was said
        q.tick(T0 + 119_999, &home);
        assert!(!q.busy());
        let l = run(&mut q, T0 + 120_000, &home);
        assert_eq!(f2.calls(), 2);
        // it reads operational now: said as over
        assert_eq!(l.said, ["service: Claude Code operational again"]);
        // too old: dropped, and the poll is due at once
        let (mut r, home, _) = poll(&f2, "restore-old");
        r.restore(Some(&last), T0 + STALE_MS + 1);
        assert!(
            r.value(T0 + STALE_MS + 1)["providers"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        r.tick(T0 + STALE_MS + 1, &home);
        assert!(r.busy());
        // nothing to restore from
        let (mut n, _, _) = poll(&f2, "restore-none");
        n.restore(None, T0);
        n.restore(Some(&json!({ "header": { "service": null } })), T0);
        n.restore(Some(&json!({ "header": {} })), T0);
        assert_eq!(n.sched[0].next, 0);
    }

    #[test]
    fn a_restore_while_off_takes_nothing() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        let (mut p, home, _) = poll(&f, "restore-off-from");
        run(&mut p, T0, &home);
        let last = json!({ "header": { "service": p.value(T0) } });
        let (q, _, cfg) = poll(&f, "restore-off-to");
        std::fs::write(&cfg, "{\"overlay\":{\"serviceStatus\":false}}").unwrap();
        let mut q = Poll::new(q.kit.clone(), cfg);
        assert!(!q.on());
        q.restore(Some(&last), T0 + 1);
        assert!(q.readings.is_empty());
    }

    /// A GET held until released: what it was asked is noted at once, its
    /// answer (Claude's fixture, OpenAI's components) comes when `release`
    /// is sent to. For a test of a poll stopped while out.
    pub(crate) struct Gate {
        asked: Arc<Mutex<Vec<String>>>,
        release: Mutex<mpsc::Receiver<()>>,
    }

    impl Get for Gate {
        fn get(&self, host: &str, path: &str) -> Result<Reply, String> {
            self.asked.lock().unwrap().push(format!("{host}{path}"));
            let _ = self
                .release
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10));
            let name = if host == "status.claude.com" {
                "claude-summary-ok.json"
            } else {
                "openai-components-ok.json"
            };
            Ok(reply(200, &fixture(name)))
        }
    }

    /// A kit on a [Gate], what it was asked and the sender that releases one
    /// GET.
    pub(crate) fn gate() -> (Kit, Arc<Mutex<Vec<String>>>, mpsc::Sender<()>) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = mpsc::channel();
        let g = Gate {
            asked: asked.clone(),
            release: Mutex::new(rx),
        };
        (Kit { get: Arc::new(g) }, asked, tx)
    }

    /// Until `asked` has `n` entries (at most 5 s).
    pub(crate) fn wait_asked(asked: &Mutex<Vec<String>>, n: usize) {
        let t = Instant::now();
        while asked.lock().unwrap().len() < n && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            asked.lock().unwrap().len() >= n,
            "{:?}",
            asked.lock().unwrap()
        );
    }

    #[test]
    fn a_poll_out_when_the_host_ends_is_dropped_and_asks_no_further_page() {
        let (kit, asked, release) = gate();
        let d = dir("stop");
        let home = d.join("codex");
        std::fs::create_dir_all(&home).unwrap();
        let mut p = Poll::new(kit, d.join("config.json"));
        p.tick(T0, &home.to_string_lossy());
        // Claude's page is out, OpenAI's not yet asked
        wait_asked(&asked, 1);
        p.stop();
        assert!(!p.busy());
        assert_eq!(p.land(T0), Lines::default());
        release.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            ["status.claude.com/api/v2/summary.json"],
            "OpenAI's page was asked after the stop"
        );
    }

    // ---- what a review found

    #[test]
    fn an_incident_on_an_operational_counted_component_is_not_attached_to_one_in_trouble() {
        let on_api = inc(
            "API errors",
            "investigating",
            &["Claude API (api.anthropic.com)"],
            "https://stspg.io/api",
        );
        let on_code = inc(
            "Code errors",
            "investigating",
            &["Claude Code"],
            "https://stspg.io/code",
        );
        // Claude Code is down, the API reads operational: the API's incident is not Code's
        let r = parse_claude(&summary(
            "partial_outage",
            "operational",
            json!([on_api.clone()]),
        ))
        .unwrap();
        assert!(r.affected() && r.incidents.is_empty(), "{r:?}");
        // and the other way round
        let r = parse_claude(&summary(
            "operational",
            "major_outage",
            json!([on_code.clone()]),
        ))
        .unwrap();
        assert!(r.affected() && r.incidents.is_empty(), "{r:?}");
        // the one in trouble has its own, whatever else is open
        let r = parse_claude(&summary(
            "partial_outage",
            "operational",
            json!([on_api, on_code.clone()]),
        ))
        .unwrap();
        let names: Vec<&str> = r.incidents.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Code errors"]);
        // both in trouble: both
        let r = parse_claude(&summary(
            "partial_outage",
            "degraded_performance",
            json!([on_code]),
        ))
        .unwrap();
        assert_eq!(r.incidents.len(), 1);
    }

    #[test]
    fn a_completed_maintenance_is_over_like_a_resolved_incident() {
        let done = inc(
            "Maintenance",
            "completed",
            &["Claude Code"],
            "https://stspg.io/m",
        );
        let live = inc(
            "Maintenance",
            "in_progress",
            &["Claude Code"],
            "https://stspg.io/m",
        );
        let r = parse_claude(&summary(
            "under_maintenance",
            "operational",
            json!([done, live]),
        ))
        .unwrap();
        assert_eq!(r.incidents.len(), 1);
        assert_eq!(r.incidents[0].status, "in_progress");
    }

    #[test]
    fn each_note_says_when_its_own_page_was_read() {
        let mut c = parse_claude(&json_of("claude-summary-incident.json")).unwrap();
        let mut o = parse_openai(&json_of("openai-components-cli-down.json")).unwrap();
        // Claude read at 13:51, OpenAI at 14:00, the poll's last at 14:00
        c.at = 1_796_479_200_000 - 9 * 60_000;
        o.at = 1_796_479_200_000;
        let v = json!({ "on": true, "checkedAt": o.at, "why": null,
            "providers": [c.to_value(), o.to_value()] });
        let n = notes(&v, utc());
        let last = |i: usize| {
            n[i]["text"]
                .as_str()
                .unwrap()
                .lines()
                .last()
                .unwrap()
                .to_string()
        };
        assert_eq!(last(0), "status.claude.com, checked 13:51");
        assert_eq!(last(1), "status.openai.com, checked 14:00");
    }

    #[test]
    fn a_page_that_fails_does_not_hold_back_the_other_ones_refresh() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        *f.openai_down.lock().unwrap() = true;
        let (mut p, home, _) = poll(&f, "starve");
        // an hour of 120 s passes: Claude's badge is never gone, however
        // long OpenAI's page has been failing
        for k in 0..30 {
            let now = T0 + k * EVERY_MS;
            run(&mut p, now, &home);
            let v = p.value(now);
            assert_eq!(v["providers"][0]["provider"], "Claude", "at {k}");
            assert_eq!(
                v["providers"][0]["at"], now,
                "Claude is read at each pass, {k}"
            );
        }
        let asked = f.asked.lock().unwrap();
        let of = |h: &str| asked.iter().filter(|a| a.starts_with(h)).count();
        assert_eq!(of("status.claude.com"), 30);
        assert!(
            of("status.openai.com") <= 8,
            "OpenAI backs off: {}",
            of("status.openai.com")
        );
        drop(asked);
        // and OpenAI's failure is its own: why says it, not Claude's reading
        assert_eq!(
            p.value(T0 + 29 * EVERY_MS)["why"],
            "status.openai.com: HTTP 503"
        );
    }

    #[test]
    fn when_claude_fails_and_codex_reads_the_checked_time_is_each_pages_own() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        let (mut p, home, _) = poll(&f, "own-checked");
        run(&mut p, T0, &home);
        f.fail.lock().unwrap().push("curl");
        run(&mut p, T0 + EVERY_MS, &home);
        let v = p.value(T0 + EVERY_MS);
        // the poll's last good read is Codex's, now; Claude's is T0 (08:00)
        assert_eq!(v["checkedAt"], T0 + EVERY_MS);
        assert_eq!(v["providers"][0]["at"], T0);
        let n = notes(&v, utc());
        let t = n[0]["text"].as_str().unwrap();
        assert!(t.ends_with("status.claude.com, checked 08:00"), "{t}");
    }

    #[test]
    fn a_failed_titles_fetch_keeps_the_reading_and_the_titles_it_had() {
        let f = Fake::new();
        *f.openai.lock().unwrap() = "openai-components-cli-down.json";
        *f.summary_down.lock().unwrap() = true;
        let (mut p, home, _) = poll(&f, "titles");
        // the first read: a badge, no title, said quiet, not a failed poll
        let l = run(&mut p, T0, &home);
        assert!(
            l.quiet
                .iter()
                .any(|q| q.starts_with("service: status.openai.com: incidents: HTTP 503")),
            "{l:?}"
        );
        assert_eq!(p.sched[1].fails, 0);
        assert_eq!(p.sched[1].next, T0 + EVERY_MS);
        let v = p.value(T0);
        assert_eq!(v["providers"][1]["status"], "partial_outage");
        assert!(
            v["providers"][1]["incidents"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(v["why"], Value::Null);
        // read: its title
        *f.summary_down.lock().unwrap() = false;
        run(&mut p, T0 + EVERY_MS, &home);
        let titled = p.value(T0 + EVERY_MS)["providers"][1].clone();
        assert_eq!(titled["incidents"].as_array().unwrap().len(), 1);
        // fails once: the same trouble keeps its title
        *f.summary_down.lock().unwrap() = true;
        let l = run(&mut p, T0 + 2 * EVERY_MS, &home);
        assert!(l.said.is_empty() && !l.changed, "{l:?}");
        assert_eq!(
            p.value(T0 + 2 * EVERY_MS)["providers"][1]["incidents"],
            titled["incidents"]
        );
        // another status is another trouble: no title of the old one
        p.readings.iter_mut().for_each(|r| {
            if r.provider == Provider::Codex {
                r.status = "degraded_performance".into();
            }
        });
        run(&mut p, T0 + 3 * EVERY_MS, &home);
        assert!(
            p.value(T0 + 3 * EVERY_MS)["providers"][1]["incidents"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_wall_clock_set_back_drops_the_reading_and_polls_at_once() {
        let f = Fake::new();
        *f.claude.lock().unwrap() = "claude-summary-incident.json";
        let (mut p, home, _) = poll(&f, "clock-back");
        run(&mut p, T0, &home);
        let back = T0 - 3_600_000;
        // read in the future of this clock: not shown
        assert!(p.value(back)["providers"].as_array().unwrap().is_empty());
        let calls = f.calls();
        let l = p.tick(back, &home);
        assert!(l.changed && p.busy(), "due at once, not an hour on");
        let _ = run(&mut p, back, &home);
        assert!(f.calls() > calls);
        assert_eq!(p.value(back)["providers"][0]["at"], back);
    }

    #[test]
    fn a_checked_time_ahead_of_now_polls_no_later_than_120_seconds_on() {
        let f = Fake::new();
        let (mut p, _, _) = poll(&f, "restore-ahead");
        let last = json!({ "header": { "service": { "on": true, "checkedAt": T0 + 3_600_000,
            "why": null, "providers": [] } } });
        p.restore(Some(&last), T0);
        assert_eq!(p.sched[0].next, T0 + EVERY_MS);
        assert_eq!(p.sched[1].next, T0 + EVERY_MS);
    }

    /// Asks the network, once: run by hand, `--ignored`.
    #[test]
    #[ignore = "asks the network"]
    fn the_real_status_pages_answer_and_read() {
        let get = Real {
            version: "test".into(),
        };
        let c =
            body_json(&get.get("status.claude.com", CLAUDE_PATH).expect("a reply")).expect("JSON");
        let r = parse_claude(&c).expect("Claude Code or Claude API in it");
        assert!(rank(&r.status).is_some());
        let o = body_json(
            &get.get("status.openai.com", OPENAI_COMPONENTS)
                .expect("a reply"),
        )
        .expect("JSON");
        let r = parse_openai(&o).expect("CLI or Codex API in it");
        assert!(rank(&r.status).is_some());
    }
}
