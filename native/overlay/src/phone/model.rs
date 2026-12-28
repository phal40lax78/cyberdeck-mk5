// The phone setup window's state and what happens to it
// (docs/phone-setup-slint-spec.md 5 to 7): `update(&mut State, Msg, now) ->
// Vec<Effect>`, pure. No Slint type is in here, no clock is read and no file or
// process is touched: the shell applies the effects, feeds the messages
// back and shows the state. The rules are the WPF window's,
// ported from src/phone-setup.ps1 (a function below names its PowerShell where
// it still has one), and the ones PowerShell keeps as plain functions are
// pinned by native/vectors/phone-setup.json (tests/vectors/phone-setup.ps1).
//
// A secret typed into a box lives in `Form` and goes out only inside a
// `RunOp` input; `Debug` of the form, of a typed value and of an op's input
// masks them (D8, 4.7).

use std::collections::hash_map::DefaultHasher;
use std::fmt;
use std::hash::{Hash, Hasher};

use chatq_core::json::ieq;
use chatq_core::phonechange::same_device;
use chatq_core::phonesave::join_paste;
use chatq_core::phonesetup::is_group;
pub use chatq_core::phonesetup::{Row, device_list, split_join_device};
use chatq_core::time::{Instant, Zone};
use chrono::{DateTime, Duration};
use serde_json::{Map, Value, json};

use super::wording;

/// C4's link, and what `OpenUrl` opens.
pub const JOIN_SITE: &str = "https://joinjoaomgcd.appspot.com";
/// D12: a `save` refuses the close for this long.
pub const SAVE_REFUSES_CLOSE_SECS: i64 = 60;
/// 7.4: after a pairing starts, the watcher is looked for this long.
pub const LISTEN_WAIT_SECS: i64 = 20;
/// 6.4: the poll's rhythm while a pairing waits.
pub const POLL_MS: i64 = 1500;
/// 6.4: the timer's rhythm.
pub const TICK_MS: u64 = 500;
/// 4.5 `read-timeout`.
pub const READ_TIMEOUT_SECS: i64 = 30;
/// A first read that failed is tried again after this many seconds times
/// the failures so far, up to `FIRST_RETRY_MAX` times it.
pub const FIRST_RETRY_SECS: i64 = 5;
const FIRST_RETRY_MAX: i64 = 6;
/// 4.3 `devices`: the backstop for a helper hung outside its web call.
pub const DEVICES_BACKSTOP_SECS: i64 = 40;
/// B9: an op's elapsed words start here.
pub const ELAPSED_FROM_SECS: i64 = 3;

// ---------------------------------------------------------------------------
// the plain rules (5.3), each over plain values

/// [Format-ChatqPhoneSetupDevice](src/phone-setup.ps1): a device as the list
/// shows it.
pub fn device_row(id: &str, name: &str, model: &str) -> String {
    if is_group(id) {
        return format!("{name}  ({id})");
    }
    if name.is_empty() {
        return id.to_string();
    }
    if !model.is_empty() && !ieq(model, name) {
        return format!("{name}  \u{b7}  {model}");
    }
    name.to_string()
}

/// [Select-ChatqPhoneSetupDevice](src/phone-setup.ps1): these and only these
/// ticked, each by id or name; none of them in the list leaves the ticks.
pub fn select_device(rows: &[Row], ticks: &mut Vec<usize>, id: &str) {
    let wants = split_join_device(id);
    if wants.is_empty() {
        return;
    }
    let hit = |r: &Row| {
        wants
            .iter()
            .any(|w| ieq(&r.id, w) || (!r.name.is_empty() && ieq(&r.name, w)))
    };
    if !rows.iter().any(hit) {
        return;
    }
    *ticks = (0..rows.len()).filter(|&i| hit(&rows[i])).collect();
}

/// [Get-ChatqPhoneSetupTicks](src/phone-setup.ps1): a tick held to what Join
/// takes. The indexes ticked after, and the note or none.
pub fn device_ticks(
    rows: &[String],
    ticked: &[usize],
    clicked: usize,
    on: bool,
) -> (Vec<usize>, Option<String>) {
    let mut keep: Vec<usize> = Vec::new();
    for &i in ticked {
        if i != clicked && !keep.contains(&i) {
            keep.push(i);
        }
    }
    let mut note = None;
    if on {
        let clicked_group = rows.get(clicked).is_some_and(|r| is_group(r));
        keep.retain(|&i| !(clicked_group || rows.get(i).is_some_and(|r| is_group(r))));
        keep.push(clicked);
        if keep.len() > 5 {
            keep.retain(|&i| i != clicked);
            note = Some("Up to 5 devices, or one group - untick one first.".to_string());
        }
    }
    keep.sort_unstable();
    (keep, note)
}

/// [Test-ChatqPhoneSetupReplyChanged](src/phone-setup.ps1): the replies box
/// against the file.
pub fn reply_changed(ticked: bool, on: bool, fresh: bool, link: bool) -> bool {
    if fresh {
        if !ticked {
            return true;
        }
        return link;
    }
    ticked != on
}

/// [Get-ChatqPhoneSetupReplyLine](src/phone-setup.ps1): the replies line and
/// its colour.
pub fn reply_line(
    ticked: bool,
    on: bool,
    paired: bool,
    waiting: bool,
    link: bool,
    status: &str,
) -> (String, Tone) {
    let t = if ticked && !on {
        if paired {
            "on once saved"
        } else if link {
            "not paired - taps on alerts open nothing; Save pairs it"
        } else {
            "not paired - Save pairs it once Join is set"
        }
        .to_string()
    } else if !ticked && on {
        "off once saved".to_string()
    } else if !on {
        "off".to_string()
    } else if status == "not paired" && link {
        "not paired - taps on alerts open nothing".to_string()
    } else if !status.is_empty() {
        status.to_string()
    } else {
        "on".to_string()
    };
    let tone = if ticked && !paired && !waiting && link {
        Tone::Warn
    } else if ticked != on || !on {
        Tone::Dim
    } else if paired {
        Tone::Ok
    } else {
        Tone::Warn
    };
    (t, tone)
}

fn is_hex32(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

// ---------------------------------------------------------------------------
// words, notes and the values a read gives

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    #[default]
    Dim,
    Error,
}

impl Tone {
    pub fn name(self) -> &'static str {
        match self {
            Tone::Ok => "ok",
            Tone::Warn => "warn",
            Tone::Dim => "dim",
            Tone::Error => "error",
        }
    }

    pub fn from_name(s: &str) -> Tone {
        match s {
            "ok" => Tone::Ok,
            "warn" => Tone::Warn,
            "error" => Tone::Error,
            _ => Tone::Dim,
        }
    }
}

/// A line of words and its colour. Empty text is a
/// hint note collapsed; its tooltip is its whole text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub tone: Tone,
}

impl Note {
    fn new(text: impl Into<String>, tone: Tone) -> Note {
        Note {
            text: text.into(),
            tone,
        }
    }
}

/// The relay as saved: trimmed, no trailing slash.
fn relay_clean(s: &str) -> String {
    s.trim().trim_end_matches('/').to_string()
}

fn jstr(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn jbool(v: &Value, k: &str, default: bool) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(default)
}

fn jlist(v: &Value, k: &str) -> Vec<String> {
    match v.get(k) {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

/// A time the backend wrote with `.ToString('o')`.
pub fn parse_instant(s: &str) -> Option<Instant> {
    DateTime::parse_from_rfc3339(s.trim())
        .ok()
        .map(|d| d.with_timezone(&chrono::Utc))
}

fn jtime(v: &Value, k: &str) -> Option<Instant> {
    v.get(k).and_then(Value::as_str).and_then(parse_instant)
}

/// What `read` gives of the form (4.4), and so the baseline: the file as the
/// window last read it. `ask`, `reply_on` and `reply_fresh` are moved by the
/// jobs that change them (B23).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Was {
    pub has_key: bool,
    pub device: String,
    pub device_name: String,
    pub all_events: Vec<String>,
    pub events: Vec<String>,
    pub quiet: String,
    pub present: bool,
    pub live: bool,
    pub toast: bool,
    pub reply_on: bool,
    pub reply_fresh: bool,
    pub trust_join: bool,
    pub permit: bool,
    pub permit_wait: i64,
    /// permit.chats: approvals in the user's own chats (native/SPEC.md 5.5.9).
    pub permit_chats: bool,
    pub ask: bool,
    pub full: bool,
    pub compose: bool,
    pub listen: bool,
    pub tunnel: String,
    pub relay: String,
    pub has_topic: bool,
    pub has_token: bool,
    pub server: String,
    pub command: String,
    pub command_links: bool,
    pub usage: bool,
    pub usage_at: String,
    pub reset: bool,
    /// VS Code tasks' alerts on, and the seconds a task runs before it counts.
    pub tasks: bool,
    pub task_min: String,
    pub quiet_hours: bool,
    pub from: String,
    pub to: String,
    pub urgent: Vec<String>,
    pub say: Vec<String>,
    pub say_events: Vec<String>,
}

/// 4.7: the saved command is masked, as in [Form]'s `Debug`.
impl fmt::Debug for Was {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mask = |s: &String| if s.is_empty() { "<empty>" } else { "<filled>" };
        f.debug_struct("Was")
            .field("has_key", &self.has_key)
            .field("has_topic", &self.has_topic)
            .field("has_token", &self.has_token)
            .field("events", &self.events)
            .field("quiet", &self.quiet)
            .field("server", &self.server)
            .field("command", &mask(&self.command))
            .field("reply_on", &self.reply_on)
            .field("ask", &self.ask)
            .finish_non_exhaustive()
    }
}

impl Was {
    /// A phone channel nobody has set up yet: no Join key, no ntfy topic, no
    /// command. Only then do "Send even while I use this PC" and "Pair at once
    /// when only Join carries the pairing alert" open ticked (see
    /// [State::fill_from_was]); a config with a channel keeps what its file says.
    pub fn fresh_setup(&self) -> bool {
        !self.has_key && !self.has_topic && self.command.is_empty()
    }

    pub fn from_json(f: &Value) -> Was {
        Was {
            has_key: jbool(f, "hasKey", false),
            device: jstr(f, "device"),
            device_name: jstr(f, "deviceName"),
            all_events: jlist(f, "allEvents"),
            events: jlist(f, "events"),
            quiet: jstr(f, "quiet"),
            present: jbool(f, "present", false),
            live: jbool(f, "live", true),
            toast: jbool(f, "toast", true),
            reply_on: jbool(f, "replyOn", false),
            reply_fresh: jbool(f, "replyFresh", true),
            trust_join: jbool(f, "trustJoin", false),
            permit: jbool(f, "permit", false),
            permit_wait: f.get("permitWait").and_then(Value::as_i64).unwrap_or(10),
            permit_chats: jbool(f, "permitChats", true),
            ask: jbool(f, "ask", true),
            full: jbool(f, "full", true),
            compose: jbool(f, "compose", true),
            listen: jbool(f, "listen", false),
            tunnel: jstr(f, "tunnel"),
            relay: jstr(f, "relay"),
            has_topic: jbool(f, "hasTopic", false),
            has_token: jbool(f, "hasToken", false),
            server: jstr(f, "server"),
            command: jstr(f, "command"),
            command_links: jbool(f, "commandLinks", false),
            usage: jbool(f, "usage", true),
            usage_at: jstr(f, "usageAt"),
            reset: jbool(f, "reset", true),
            tasks: jbool(f, "tasks", true),
            task_min: jstr(f, "taskMin"),
            quiet_hours: jbool(f, "quietHours", false),
            from: jstr(f, "from"),
            to: jstr(f, "to"),
            urgent: jlist(f, "urgent"),
            say: jlist(f, "say"),
            say_events: jlist(f, "sayEvents"),
        }
    }

    /// The `was` a `save` sends back: the keys Get-ChatqPhoneSetupChangeSet reads.
    pub fn to_json(&self) -> Value {
        json!({
            "hasKey": self.has_key, "device": self.device, "deviceName": self.device_name,
            "events": self.events, "quiet": self.quiet, "present": self.present,
            "live": self.live, "toast": self.toast, "replyOn": self.reply_on,
            "replyFresh": self.reply_fresh, "trustJoin": self.trust_join,
            "permit": self.permit, "permitChats": self.permit_chats, "ask": self.ask,
            "full": self.full,
            "compose": self.compose, "listen": self.listen, "tunnel": self.tunnel,
            "relay": self.relay, "hasTopic": self.has_topic, "hasToken": self.has_token, "server": self.server,
            "command": self.command, "commandLinks": self.command_links,
            "usage": self.usage, "usageAt": self.usage_at, "reset": self.reset,
            "tasks": self.tasks, "taskMin": self.task_min,
            "quietHours": self.quiet_hours, "from": self.from, "to": self.to,
            "urgent": self.urgent, "say": self.say,
        })
    }
}

/// One answer to a waiting pairing (C16), as [ReplyState::pair_candidates](chatq_core::replystate::ReplyState::pair_candidates)
/// and the `read` op give it: the code already as `123 456`, the label as `a phone`
/// when there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cand {
    pub id: String,
    pub label: String,
    pub code: String,
    pub at: Option<Instant>,
}

impl Cand {
    pub fn from_json(v: &Value) -> Cand {
        Cand {
            id: jstr(v, "id"),
            label: jstr(v, "label"),
            code: jstr(v, "code"),
            at: jtime(v, "at"),
        }
    }
}

/// What `read` gives of the replies line (4.4) and what a poll updates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub link_channel: bool,
    pub phone_channel: bool,
    pub paired: bool,
    pub pair_id: Option<String>,
    pub until: Option<Instant>,
    pub trusted: bool,
    pub qr: bool,
    pub status: String,
    pub candidates: Vec<Cand>,
}

impl Reply {
    pub fn from_json(r: &Value) -> Reply {
        Reply {
            link_channel: jbool(r, "linkChannel", false),
            phone_channel: jbool(r, "phoneChannel", false),
            paired: jbool(r, "paired", false),
            pair_id: r.get("pairId").and_then(Value::as_str).map(str::to_string),
            until: jtime(r, "until"),
            trusted: jbool(r, "trusted", false),
            qr: jbool(r, "qr", false),
            status: jstr(r, "status"),
            candidates: match r.get("candidates") {
                Some(Value::Array(a)) => a.iter().map(Cand::from_json).collect(),
                _ => Vec::new(),
            },
        }
    }
}

/// An op's answer (4.2): the envelope, and what else the op said.
#[derive(Clone, PartialEq)]
pub struct Answer {
    pub ok: bool,
    pub code: Option<String>,
    pub error: Option<String>,
    pub lines: Vec<String>,
    pub body: Value,
}

/// 4.7: the body holds the whole read answer, command included: it is
/// never printed.
impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answer")
            .field("ok", &self.ok)
            .field("code", &self.code)
            .field("error", &self.error)
            .field("lines", &self.lines.len())
            .finish_non_exhaustive()
    }
}

impl Answer {
    pub fn from_json(v: Value) -> Answer {
        Answer {
            ok: jbool(&v, "ok", false),
            code: v
                .get("code")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(str::to_string),
            error: v.get("error").and_then(Value::as_str).map(str::to_string),
            lines: jlist(&v, "lines"),
            body: v,
        }
    }

    /// An op that did not answer, or answered no: `code` and the text.
    pub fn failed(code: &str, error: &str) -> Answer {
        Answer {
            ok: false,
            code: Some(code.to_string()),
            error: Some(error.to_string()),
            lines: Vec::new(),
            body: json!({"ok": false, "code": code, "error": error}),
        }
    }

    /// A good answer with these fields (the fake's, and the tests').
    #[allow(dead_code)] // the tests use it
    pub fn good(fields: Value) -> Answer {
        let mut m = match fields {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        m.insert("ok".into(), Value::Bool(true));
        Answer::from_json(Value::Object(m))
    }

    fn text(&self) -> String {
        wording::say(
            self.code.as_deref().unwrap_or(""),
            self.error.as_deref().unwrap_or(""),
        )
    }

    fn unanswered(&self) -> bool {
        self.code.as_deref().is_some_and(wording::is_unanswered)
    }

    fn field(&self, k: &str) -> Option<&Value> {
        self.body.get(k).filter(|v| !v.is_null())
    }

    fn flag(&self, k: &str) -> bool {
        jbool(&self.body, k, false)
    }
}

// ---------------------------------------------------------------------------
// the ops, messages and effects

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Read,
    Save,
    Devices,
    Test,
    Pair,
    Pairqr,
    Confirm,
    Ask,
    Forget,
    Cancel,
}

impl Op {
    pub const ALL: [Op; 10] = [
        Op::Read,
        Op::Save,
        Op::Devices,
        Op::Test,
        Op::Pair,
        Op::Pairqr,
        Op::Confirm,
        Op::Ask,
        Op::Forget,
        Op::Cancel,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Op::Read => "read",
            Op::Save => "save",
            Op::Devices => "devices",
            Op::Test => "test",
            Op::Pair => "pair",
            Op::Pairqr => "pairqr",
            Op::Confirm => "confirm",
            Op::Ask => "ask",
            Op::Forget => "forget",
            Op::Cancel => "cancel",
        }
    }

    pub fn from_name(s: &str) -> Option<Op> {
        Op::ALL.into_iter().find(|o| o.name() == s)
    }

    /// D6: one job op at a time. `read` and `devices` run beside one.
    // Nothing calls it yet; it is for Cancel.
    #[allow(dead_code)]
    pub fn is_job(self) -> bool {
        !matches!(self, Op::Read | Op::Devices)
    }

    /// D12: the ops whose helper runs in the kill-on-close job
    /// ([ops::KillJob](super::ops)): `read` and `devices`, which a close
    /// stops (`do_close` sends their `KillOp`). `test` is stopped by that kill
    /// too but is not in the job: its alert may start the watcher, which is
    /// meant to outlive the window, and a job member's children are members.
    /// Every other op goes on after the window.
    pub fn in_kill_job(self) -> bool {
        matches!(self, Op::Read | Op::Devices)
    }

    /// 4.3 "After close": what the log says of a close while it runs.
    fn closing_what(self) -> &'static str {
        match self {
            Op::Pair => "the pairing alert",
            Op::Pairqr => "the QR pairing",
            Op::Confirm => "the confirmation",
            Op::Ask => "the question hook change",
            Op::Forget => "forgetting the phone",
            Op::Cancel => "cancelling the pairing",
            _ => "the work",
        }
    }
}

/// A value typed into a box: its `Debug` says how long, never what.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Typed(pub String);

impl fmt::Debug for Typed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} chars>", self.0.chars().count())
    }
}

impl From<&str> for Typed {
    fn from(s: &str) -> Typed {
        Typed(s.to_string())
    }
}

/// An op's input: its `Debug` names the op only (it may hold the typed
/// secrets and the command).
#[derive(Clone, PartialEq)]
pub struct Input(pub Value);

impl fmt::Debug for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "<input of {}>",
            self.0.get("op").and_then(Value::as_str).unwrap_or("?")
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Key,
    Topic,
    Server,
    Token,
    Command,
    Tunnel,
    Relay,
    /// One box of the "Usage at" row (0..=2): the form keeps the thresholds as
    /// one comma text, the box `i` is its `i`th part.
    UsageAt(u8),
    TaskMin,
    From,
    To,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Live,
    Toast,
    CommandLinks,
    TrustJoin,
    Permit,
    PermitChats,
    Ask,
    Full,
    Compose,
    Listen,
    Usage,
    Reset,
    Tasks,
    QuietHours,
    Reply,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Button {
    Find,
    Test,
    Pair,
    Qr,
    Forget,
    ForgetYes,
    ForgetKeep,
    Cancel,
    Save,
    Close,
    BarSave,
    BarDiscard,
    BarKeep,
    Confirm(String),
    Link,
    /// A tab of the strip.
    Tab(Tab),
    /// The next tab (`1`) or the one before (`-1`), round the strip.
    TabStep(i32),
    /// Next to the warning of a first read that failed: read again now.
    Retry,
    /// The `+` of the "Usage at" row: one more empty threshold box (up to 3).
    UsageAdd,
    /// The x of the threshold box `i` (0-based): that box goes (never the last).
    UsageDrop(usize),
}

/// The tabs under the title: one group of the form shows at a time. The tab
/// is the window's own and is not saved: it opens on `Connections` every time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Connections,
    Replies,
    Alerts,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Connections, Tab::Replies, Tab::Alerts];

    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    pub fn name(self) -> &'static str {
        match self {
            Tab::Connections => "Connections",
            Tab::Replies => "Replies",
            Tab::Alerts => "Alerts",
        }
    }

    /// The tab `by` places on, round the strip (a negative `by` goes back).
    pub fn step(self, by: i32) -> Tab {
        let n = Tab::ALL.len() as i32;
        Tab::ALL[(self.index() as i32 + by).rem_euclid(n) as usize]
    }
}

/// What a tab shows beside its name: nothing, an unsaved change, or a field
/// the last refused Save named (or a live warning).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    None,
    Changed,
    Error,
}

/// The tab of a control or note by its drive id. `None` for what is not on a
/// tab: the title, the strip, the footer and the bar.
pub fn home_of(id: &str) -> Option<Tab> {
    if id.starts_with("Confirm:") {
        return Some(Tab::Replies);
    }
    Some(match id {
        "KeyBox" | "KeyLink" | "KeyGhost" | "DevicePanel" | "DeviceNote" | "FindBtn"
        | "TestBtn" | "TestNote" | "NtfyTopicBox" | "NtfyServerBox" | "NtfyServerNote"
        | "NtfyTokenBox" | "NtfyTopicGhost" | "NtfyServerGhost" | "NtfyTokenGhost" | "RelayBox"
        | "RelayNote" | "CommandBox" | "CommandLinksBox" => Tab::Connections,
        "ReplyBox" | "ReplyStatus" | "PairBtn" | "QrBtn" | "ForgetBtn" | "CancelBtn"
        | "ForgetYes" | "ForgetKeep" | "ForgetAsk" | "QrImage" | "QrHint" | "Countdown"
        | "CandPanel" | "CandHint" | "PairNote" | "ListenerNote" | "MayPanel" | "PermitHint"
        | "TrustJoinBox" | "ListenBox" | "TunnelBox" => Tab::Replies,
        "EventsPanel" | "SayPanel" | "SayNote" | "AtPcPanel" | "QuietHoursBox" | "QuietFromBox"
        | "QuietToBox" | "UrgentPanel" | "UsageBox" | "UsageAtBox" | "UsageAt2Box"
        | "UsageAt3Box" | "UsageAddBtn" | "UsageDrop1Btn" | "UsageDrop2Btn" | "UsageDrop3Btn"
        | "TasksBox" | "TaskMinBox" | "AlsoPanel" => Tab::Alerts,
        _ => return None,
    })
}

/// The control a refused Save names, by the code it refused with.
fn refusal_field(code: &str) -> Option<&'static str> {
    Some(match code {
        "need-device" => "DevicePanel",
        "need-event" => "EventsPanel",
        "bad-quiet" => "AtPcPanel",
        "bad-usage" => "UsageAtBox",
        "bad-task-min" => "TaskMinBox",
        "bad-quiet-hours" => "QuietFromBox",
        "ntfy-no-topic" => "NtfyTopicBox",
        "ntfy-https" => "NtfyServerBox",
        _ => return None,
    })
}

/// A Save the change set refused, and what its tab held then: the error
/// stands until that tab's fields change.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Refusal {
    id: &'static str,
    snap: Typed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Esc,
    CtrlS,
    /// Enter in the key box: look the devices up now (B6).
    EnterInKeyBox,
}

/// What a poll read of the files (4.6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Poll {
    pub wanted: bool,
    pub key_present: bool,
    pub pair_id: Option<String>,
    pub pair_until: Option<Instant>,
    pub candidates: Vec<Cand>,
    /// A pairing is live but the native reader would not take replies.json
    /// (UTF-16, needs repair, ...): `candidates` is then not known, and the
    /// last read's stay.
    pub replies_unreadable: bool,
    pub watcher_alive: bool,
}

impl Poll {
    fn signature(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}",
            self.wanted,
            self.key_present,
            self.pair_id.as_deref().unwrap_or(""),
            self.pair_until.map(|t| t.timestamp_millis()).unwrap_or(0),
            self.candidates
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>()
                .join(","),
            self.replies_unreadable
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    /// The window is built: the first read starts.
    Open,
    /// The form from config.json's non-secret fields, shown while the first
    /// `read` runs (section 14, "Op start cost").
    Sketch(Box<Was>),
    Text(Field, Typed),
    Flag(Flag, bool),
    Device(usize, bool),
    Event(String, bool),
    Urgent(String, bool),
    Say(String, bool),
    /// A pick of the "At this PC" box: `None` is `send`, else the quiet
    /// minutes ([State::at_pc_choices]).
    AtPc(Option<String>),
    Click(Button),
    Key(Key),
    /// The title bar's X, Alt+F4 (B3).
    CloseAsked,
    /// The window took the focus.
    Focused,
    Tick,
    Polled(Poll),
    ReadDone {
        gen_: u32,
        answer: Answer,
    },
    OpDone(Op, Answer),
    /// A handler failed (B10).
    Fault(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    RunOp {
        op: Op,
        input: Input,
        gen_: u32,
    },
    KillOp(Op),
    PollNow,
    TimerOn(u64),
    TimerOff,
    Focus(&'static str),
    OpenUrl(&'static str),
    Log(String),
    Close,
    ShowBar,
    /// The pasted key written back to its box under the pasting guard.
    SetField(&'static str, Typed),
}

// ---------------------------------------------------------------------------
// the state

/// Every C-row value as the user has it now (5.1). The three secrets and the
/// command are masked in `Debug` (4.7).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Form {
    pub key: String,
    pub events: Vec<String>,
    pub quiet: String,
    pub present: bool,
    pub live: bool,
    pub toast: bool,
    pub topic: String,
    pub server: String,
    pub token: String,
    pub command: String,
    pub command_links: bool,
    pub reply: bool,
    pub trust_join: bool,
    pub permit: bool,
    pub permit_chats: bool,
    pub ask: bool,
    pub full: bool,
    pub compose: bool,
    pub listen: bool,
    pub tunnel: String,
    pub relay: String,
    pub usage: bool,
    pub usage_at: String,
    pub reset: bool,
    pub tasks: bool,
    pub task_min: String,
    pub quiet_hours: bool,
    pub from: String,
    pub to: String,
    pub urgent: Vec<String>,
    pub say: Vec<String>,
}

/// The most thresholds the "Usage at" row holds, and its boxes' drive ids.
const USAGE_BOXES: usize = 3;

/// The quiet minutes the "At this PC" box offers, besides `send`.
const QUIET_MINUTES: [&str; 5] = ["1", "5", "10", "15", "30"];
const USAGE_BOX_IDS: [&str; USAGE_BOXES] = ["UsageAtBox", "UsageAt2Box", "UsageAt3Box"];

impl Form {
    /// The "Usage at" boxes: `usage_at` split on commas, each part trimmed,
    /// empty parts kept, the first three. `""` is one empty box.
    pub fn usage_boxes(&self) -> Vec<String> {
        self.usage_at
            .split(',')
            .map(|p| p.trim().to_string())
            .take(USAGE_BOXES)
            .collect()
    }

    /// `usage_at` as the file will hold it: the parts trimmed, the empty ones
    /// (a + not yet typed into) dropped, joined. What the dirty check goes
    /// by, so a + alone is no change; the empty box lives in the view only.
    fn usage_clean(&self) -> String {
        self.usage_at
            .split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The box a refused `bad-usage` names: the first whose text is not a
    /// whole percent from 1 to 99 (an empty one does not count while another
    /// box has text, as the change set drops it); else the first box.
    pub fn usage_box_refused(&self) -> &'static str {
        let boxes = self.usage_boxes();
        let any_text = boxes.iter().any(|b| !b.is_empty());
        let good = |b: &str| {
            b.len() <= 2
                && b.bytes().all(|c| c.is_ascii_digit())
                && b.parse::<u32>().is_ok_and(|n| (1..=99).contains(&n))
        };
        boxes
            .iter()
            .position(|b| if b.is_empty() { !any_text } else { !good(b) })
            .map_or(USAGE_BOX_IDS[0], |i| USAGE_BOX_IDS[i])
    }
}

impl fmt::Debug for Form {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mask = |s: &String| if s.is_empty() { "<empty>" } else { "<filled>" };
        f.debug_struct("Form")
            .field("key", &mask(&self.key))
            .field("topic", &mask(&self.topic))
            .field("token", &mask(&self.token))
            .field("command", &mask(&self.command))
            .field("events", &self.events)
            .field("quiet", &self.quiet)
            .field("server", &self.server)
            .field("reply", &self.reply)
            .field("ask", &self.ask)
            .finish_non_exhaustive()
    }
}

/// How the lookup's key is told apart from another: the typed one by a hash,
/// or the saved one (which the window never holds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ident {
    Saved,
    Typed(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lookup {
    pub started: Instant,
    pub ident: Ident,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub rows: Vec<Row>,
    pub ticks: Vec<usize>,
    /// The device a pasted URL named, until a lookup shows it (PowerShell's `$U.Want`).
    pub want: String,
    pub fetched: Option<Ident>,
    pub lookup: Option<Lookup>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Nothing,
    Test,
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub op: Op,
    pub started: Instant,
    /// the answer's label, for a confirmation
    pub label: String,
    /// `on` or `off`, for the question hook
    pub arg: String,
    /// a `save`: what follows it
    pub then: Then,
    /// a `save` for Pair phone / QR code: the pairing is by QR
    pub qr: bool,
    /// a pairing: a phone was paired when it started
    pub replaced: bool,
}

impl Job {
    fn new(op: Op, now: Instant) -> Job {
        Job {
            op,
            started: now,
            label: String::new(),
            arg: String::new(),
            then: Then::Nothing,
            qr: false,
            replaced: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wait {
    pub pair_id: Option<String>,
    pub until: Instant,
    pub next_look: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListenCheck {
    pub deadline: Instant,
    pub said: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Qr {
    pub version: u32,
    pub size: usize,
    pub rows: Vec<String>,
    pub until: Option<Instant>,
}

/// 4.7: the QR rows are never logged, only how many there are.
impl fmt::Debug for Qr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Qr")
            .field("version", &self.version)
            .field("size", &self.size)
            .field("rows", &self.rows.len())
            .field("until", &self.until)
            .finish()
    }
}

/// A save that answered with no fresh read: the next read fills the whole form
/// and `was`, as the save's own would have, and then puts back what the save's
/// answer had left in the boxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FullRead {
    /// the questions box as ticked, for an install still to come
    pub ask: Option<bool>,
    /// `no-way` leaves the replies box ticked
    pub reply_on: bool,
}

#[derive(Clone, Debug)]
pub struct State {
    /// the zone the clock times are shown in
    pub zone: Zone,
    pub form: Form,
    pub was: Was,
    pub reply: Reply,
    /// the snapshot of the form as it was last filled
    /// (a `Typed`: the snapshot holds the command, so `Debug` says only its size)
    pub baseline: Typed,
    /// the form's groups as they were when it was last filled: the tabs'
    /// own baselines, for the dots (`group_snaps`)
    baseline_groups: [Typed; 3],
    pub devices: Devices,
    pub job: Option<Job>,
    pub read_gen: u32,
    pub read_in_flight: Option<(u32, Instant)>,
    pub read_again: bool,
    /// The first read failed `.0` times; the next try is due at `.1`.
    first_retry: (u32, Option<Instant>),
    pub reading_first: bool,
    /// the next read, once it lands, moves the reply box to the file (B23)
    pub follow_reply_box: bool,
    /// the next read, once it lands, is applied as a save's own
    pub full_read: Option<FullRead>,
    pub status: Note,
    pub device_note: Note,
    pub test_note: Note,
    pub pair_note: Note,
    pub wait: Option<Wait>,
    pub pair_failed: bool,
    /// the answers the files last showed (poll or read)
    pub reply_cands: Vec<Cand>,
    /// the rows shown, and when they last changed (B25)
    pub cands: Vec<Cand>,
    pub cand_sig: String,
    pub cand_rev: u32,
    pub qr: Option<Qr>,
    /// The pairing the code belongs to: bound by the first read after the
    /// QR job, so a pairing started elsewhere later can be told from it.
    pub qr_pair: Option<String>,
    pub forget_asked: bool,
    pub listen: Option<ListenCheck>,
    /// Start-ChatqWatcherProcess's reason, from the last pairing op (4.1)
    pub watcher: Option<String>,
    pub watcher_alive: bool,
    pub expired_at: Option<Instant>,
    pub poll_sig: Option<String>,
    /// a confirm said `paired with <label>`: the wait's end keeps that line (B18)
    keep_status: bool,
    pub bar: bool,
    pub closing: bool,
    /// the tab shown: the window's own, never saved (it opens on Connections)
    pub tab: Tab,
    /// the last Save the change set refused, and the field it named
    refused: Option<Refusal>,
    pub focused: bool,
    first_focus_pending: bool,
    pasting: bool,
    timer_on: bool,
}

impl Default for State {
    fn default() -> State {
        State::new()
    }
}

impl State {
    pub fn new() -> State {
        State {
            zone: Zone::Local,
            form: Form::default(),
            was: Was::default(),
            reply: Reply::default(),
            baseline: Typed::default(),
            baseline_groups: Default::default(),
            devices: Devices::default(),
            job: None,
            read_gen: 1,
            read_in_flight: None,
            read_again: false,
            first_retry: (0, None),
            reading_first: true,
            follow_reply_box: false,
            full_read: None,
            status: Note::new("reading the settings...", Tone::Dim),
            device_note: Note::default(),
            test_note: Note::default(),
            pair_note: Note::default(),
            wait: None,
            pair_failed: false,
            reply_cands: Vec::new(),
            cands: Vec::new(),
            cand_sig: String::new(),
            cand_rev: 0,
            qr: None,
            qr_pair: None,
            forget_asked: false,
            listen: None,
            watcher: None,
            watcher_alive: false,
            expired_at: None,
            poll_sig: None,
            keep_status: false,
            bar: false,
            closing: false,
            tab: Tab::Connections,
            refused: None,
            focused: false,
            first_focus_pending: false,
            pasting: false,
            timer_on: false,
        }
    }

    // ---- derived values, what the view shows

    /// The devices ticked, as (id, name).
    pub fn picked(&self) -> Vec<(String, String)> {
        self.devices
            .ticks
            .iter()
            .filter_map(|&i| self.devices.rows.get(i))
            .filter(|r| !r.id.is_empty())
            .map(|r| (r.id.clone(), r.name.clone()))
            .collect()
    }

    /// What the form says (6.2), but the replies box and the questions box,
    /// which are held against the file by their own rules.
    pub fn snapshot(&self) -> String {
        let f = &self.form;
        let picked = self.picked();
        let dev = if picked.is_empty() {
            String::new()
        } else if same_device(&self.was.device, &picked) {
            "=".to_string()
        } else {
            picked
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let parts = [
            f.key.clone(),
            dev,
            f.events.join(","),
            f.quiet.trim().to_string(),
            f.present.to_string(),
            f.live.to_string(),
            f.toast.to_string(),
            f.topic.clone(),
            f.server.trim().trim_end_matches('/').to_string(),
            f.token.clone(),
            f.command.clone(),
            f.command_links.to_string(),
            f.trust_join.to_string(),
            f.permit.to_string(),
            f.permit_chats.to_string(),
            format!("{}|{}|{}|{}", f.full, f.compose, f.listen, f.tunnel.trim()),
            relay_clean(&f.relay),
        ];
        let extras = [
            f.usage.to_string(),
            f.usage_clean(),
            f.tasks.to_string(),
            f.task_min.trim().to_string(),
            f.reset.to_string(),
            f.quiet_hours.to_string(),
            f.from.trim().to_string(),
            f.to.trim().to_string(),
            f.urgent.join(","),
            f.say.join(","),
        ];
        format!("{}\n{}", parts.join("\n"), extras.join("\n"))
    }

    /// The form by group, as `snapshot` holds it: one string per tab
    /// (Connections, Replies, Alerts). Every field of the snapshot is in
    /// exactly one tab, so a form that differs from its baseline differs in
    /// at least one of them. The reply box and the questions box are not
    /// here: they are held against the file (`reply_dirty`, `ask_dirty`).
    fn group_snaps(&self) -> [String; 3] {
        let f = &self.form;
        let picked = self.picked();
        let dev = if picked.is_empty() {
            String::new()
        } else if same_device(&self.was.device, &picked) {
            "=".to_string()
        } else {
            picked
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let join = |parts: &[String]| parts.join("\n");
        [
            join(&[
                f.key.clone(),
                dev,
                f.topic.clone(),
                f.server.trim().trim_end_matches('/').to_string(),
                f.token.clone(),
                relay_clean(&f.relay),
                f.command.clone(),
                f.command_links.to_string(),
            ]),
            join(&[
                f.permit.to_string(),
                f.permit_chats.to_string(),
                f.full.to_string(),
                f.compose.to_string(),
                f.trust_join.to_string(),
                f.listen.to_string(),
                f.tunnel.trim().to_string(),
            ]),
            join(&[
                f.events.join(","),
                f.say.join(","),
                f.quiet.trim().to_string(),
                f.present.to_string(),
                f.live.to_string(),
                f.toast.to_string(),
                f.usage.to_string(),
                f.usage_clean(),
                f.tasks.to_string(),
                f.task_min.trim().to_string(),
                f.reset.to_string(),
                f.quiet_hours.to_string(),
                f.from.trim().to_string(),
                f.to.trim().to_string(),
                f.urgent.join(","),
            ]),
        ]
    }

    /// Something unsaved in the tab: its fields against the baseline, and for
    /// Replies the reply box and the questions box against the file.
    pub fn tab_dirty(&self, t: Tab) -> bool {
        !self.reading_first
            && (self.group_snaps()[t.index()] != self.baseline_groups[t.index()].0
                || (t == Tab::Replies && (self.reply_dirty() || self.ask_dirty())))
    }

    /// A field the last refused Save named is in the tab and has not been
    /// touched since. `id`'s home is its tab.
    fn refusal_in(&self, tab: Tab) -> bool {
        let Some(r) = &self.refused else {
            return false;
        };
        home_of(r.id) == Some(tab) && self.group_snaps()[tab.index()] == r.snap.0
    }

    /// A field of the tab already shows a warning that Save would refuse:
    /// plain http for the ntfy server, a bad reply relay (both Connections).
    fn live_error(&self, tab: Tab) -> bool {
        let warn = |n: Note| n.tone == Tone::Warn && !n.text.is_empty();
        match tab {
            Tab::Connections => warn(self.server_note()) || warn(self.relay_note()),
            Tab::Replies | Tab::Alerts => false,
        }
    }

    /// The dot after a tab's name.
    pub fn tab_dot(&self, t: Tab) -> Dot {
        if self.refusal_in(t) || self.live_error(t) {
            Dot::Error
        } else if self.tab_dirty(t) {
            Dot::Changed
        } else {
            Dot::None
        }
    }

    /// The window goes to the tab that holds the control `id`, then asks for
    /// the keys there. The shell shows the window as it
    /// now is before it carries the effect out, so the control is on view.
    pub(super) fn focus(&mut self, id: &'static str, fx: &mut Vec<Effect>) {
        if let Some(tab) = home_of(id) {
            self.tab = tab;
        }
        fx.push(Effect::Focus(id));
    }

    /// [Test-ChatqPhoneSetupReplyDirty](src/phone-setup.ps1)
    pub fn reply_dirty(&self) -> bool {
        let link = if self.was.reply_fresh && self.form.reply {
            self.reply.link_channel
        } else {
            false
        };
        reply_changed(
            self.form.reply,
            self.was.reply_on,
            self.was.reply_fresh,
            link,
        )
    }

    pub fn ask_dirty(&self) -> bool {
        self.form.ask != self.was.ask
    }

    /// [Test-ChatqPhoneSetupDirty](src/phone-setup.ps1): something unsaved. Nothing
    /// is while the first read runs.
    pub fn dirty(&self) -> bool {
        !self.reading_first
            && (self.snapshot() != self.baseline.0 || self.reply_dirty() || self.ask_dirty())
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// C41: Save is live while there is something to save and no job runs.
    pub fn save_enabled(&self) -> bool {
        self.dirty() && !self.busy()
    }

    /// C2's ghost and whether it shows (C3).
    pub fn key_ghost(&self) -> (&'static str, bool) {
        (
            if self.was.has_key {
                "saved - paste to replace"
            } else {
                "paste the API key, or the whole push URL"
            },
            self.form.key.is_empty(),
        )
    }

    pub fn topic_ghost(&self) -> (&'static str, bool) {
        (
            if self.was.has_topic {
                "saved - paste to replace"
            } else {
                "a long random topic, e.g. chatq-7f3a9c1e2b5d"
            },
            self.form.topic.is_empty(),
        )
    }

    pub fn token_ghost(&self) -> (&'static str, bool) {
        (
            if self.was.has_token {
                "saved - paste to replace"
            } else {
                "none"
            },
            self.form.token.is_empty(),
        )
    }

    pub fn server_ghost(&self) -> (&'static str, bool) {
        ("https://ntfy.sh", self.form.server.is_empty())
    }

    /// C36: plain http said at once, not only on Save.
    pub fn server_note(&self) -> Note {
        if self
            .form
            .server
            .trim()
            .to_lowercase()
            .starts_with("http://")
        {
            Note::new(
                "https only - over plain http anyone on the way reads the alerts.",
                Tone::Warn,
            )
        } else {
            Note::default()
        }
    }

    /// The reply relay: https only, no userinfo, query or hash (as
    /// Get-ChatqReplyConfig takes it). A change reaches a paired phone only at its
    /// next pairing.
    pub fn relay_note(&self) -> Note {
        let r = relay_clean(&self.form.relay);
        let low = r.to_lowercase();
        let rest = low.strip_prefix("https://");
        let authority = rest.map(|x| x.split('/').next().unwrap_or(""));
        if !r.is_empty()
            && (rest.is_none()
                || authority.is_some_and(|a| a.contains('@'))
                || r.contains('?')
                || r.contains('#'))
        {
            Note::new(
                "an https address with no login, ? or # in it, like https://relay.example.",
                Tone::Warn,
            )
        } else if r != relay_clean(&self.was.relay) && self.reply.paired {
            Note::new("Pair the phone again to use it.", Tone::Dim)
        } else {
            Note::default()
        }
    }

    /// C19
    pub fn permit_hint(&self) -> String {
        format!(
            "Allow once or Deny on the phone; a run waits {} min.",
            self.was.permit_wait
        )
    }

    /// C18 and C20: only while replies are ticked, nothing else answers them.
    pub fn permit_enabled(&self) -> bool {
        self.form.reply
    }

    /// As `permit_enabled`: only the phone's reply answers from away.
    pub fn permit_chats_enabled(&self) -> bool {
        self.form.reply
    }

    pub fn ask_enabled(&self) -> bool {
        self.form.reply
    }

    /// C5
    pub fn find_enabled(&self) -> bool {
        self.devices.lookup.is_none()
    }

    /// The "At this PC" box's choices, in order. `None` is `send`: alerts
    /// reach the phone while you are at the PC too (phoneWhilePresent). `Some`
    /// stays quiet for that many minutes after a key or the mouse
    /// (quietMinutes). A number that is saved, or in the form, and is none of
    /// those offered is one more choice, in its place
    pub fn at_pc_choices(&self) -> Vec<Option<String>> {
        let n = |s: &str| s.trim().parse::<i64>().unwrap_or(i64::MAX);
        let mut all: Vec<String> = QUIET_MINUTES.map(str::to_string).into();
        for v in [&self.was.quiet, &self.form.quiet] {
            if !v.is_empty() && !all.contains(v) {
                let at = all.iter().position(|m| n(m) > n(v));
                all.insert(at.unwrap_or(all.len()), v.clone());
            }
        }
        std::iter::once(None)
            .chain(all.into_iter().map(Some))
            .collect()
    }

    /// The choice in force.
    pub fn at_pc(&self) -> Option<String> {
        (!self.form.present).then(|| self.form.quiet.clone())
    }

    /// C27: the times, and C30's thresholds
    pub fn quiet_times_enabled(&self) -> bool {
        self.form.quiet_hours
    }

    pub fn usage_at_enabled(&self) -> bool {
        self.form.usage
    }

    /// The seconds box is in use while VS Code tasks' alerts are on.
    pub fn task_min_enabled(&self) -> bool {
        self.form.tasks
    }

    /// C28: only for an event the phone gets, with quiet hours ticked.
    pub fn urgent_enabled(&self, ev: &str) -> bool {
        self.form.quiet_hours && self.form.events.iter().any(|e| e == ev)
    }

    /// C10, the panel: a Join key saved or typed.
    pub fn say_panel_enabled(&self) -> bool {
        self.was.has_key || !self.form.key.trim().is_empty()
    }

    /// C10, a box: `test`, or an event the phone gets.
    pub fn say_enabled(&self, ev: &str) -> bool {
        ev == "test" || self.form.events.iter().any(|e| e == ev)
    }

    /// C11.
    pub fn say_note(&self) -> Note {
        let join = self.say_panel_enabled();
        let lost: Vec<&str> = self
            .form
            .say
            .iter()
            .filter(|e| !self.say_enabled(e))
            .map(String::as_str)
            .collect();
        if !join {
            Note::new("Needs a Join key.", Tone::Dim)
        } else if !lost.is_empty() {
            Note::new(
                format!(
                    "Not sent to the phone, so left out on Save: {}.",
                    lost.join(", ")
                ),
                Tone::Warn,
            )
        } else {
            Note::default()
        }
    }

    pub fn hhmm(&self, t: Instant) -> String {
        self.zone.wall(t).format("%H:%M").to_string()
    }

    pub fn hhmmss(&self, t: Instant) -> String {
        self.zone.wall(t).format("%H:%M:%S").to_string()
    }

    /// C16: a row's tooltip on the label.
    pub fn cand_tip(&self, c: &Cand) -> String {
        match c.at {
            Some(at) => format!(
                "{} answered at {} - code {}",
                c.label,
                self.hhmmss(at),
                c.code
            ),
            None => format!("{} answered - code {}", c.label, c.code),
        }
    }

    /// C16: the tooltip of Confirm.
    pub fn confirm_tip(c: &Cand) -> String {
        format!("Pair this phone - only when your phone shows {}", c.code)
    }

    /// A row's time, `HH:mm`.
    pub fn cand_time(&self, c: &Cand) -> String {
        c.at.map(|t| self.hhmm(t)).unwrap_or_default()
    }

    fn pair_job(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| matches!(j.op, Op::Pair | Op::Pairqr))
    }

    fn confirm_job(&self) -> Option<&Job> {
        self.job.as_ref().filter(|j| j.op == Op::Confirm)
    }

    /// A pairing is open and unanswered.
    pub fn waiting(&self, now: Instant) -> bool {
        self.was.reply_on
            && !self.reply.paired
            && self.reply.until.is_some_and(|u| u > now)
            && !(self.pair_failed)
            && !self.pair_job()
    }

    /// B15: C13's words and tone.
    pub fn reply_note(&self, now: Instant) -> Note {
        if self.pair_job() {
            return Note::new("sending the pairing alert...", Tone::Dim);
        }
        if let Some(j) = self.confirm_job() {
            return Note::new(format!("pairing with {}...", j.label), Tone::Dim);
        }
        if self.pair_failed && !self.reply.paired && self.form.reply == self.was.reply_on {
            return Note::new("not paired - the pairing alert did not go out", Tone::Warn);
        }
        let status = if self.form.reply && self.was.reply_on {
            self.reply.status.as_str()
        } else {
            ""
        };
        let (t, tone) = reply_line(
            self.form.reply,
            self.was.reply_on,
            self.reply.paired,
            self.waiting(now),
            self.reply.link_channel,
            status,
        );
        Note::new(t, tone)
    }

    /// 7.2: `Forget phone` shows when a phone is paired and no pairing waits.
    pub fn forget_visible(&self, now: Instant) -> bool {
        self.reply.paired && !self.waiting(now)
    }

    /// `Retry` shows from the first failed first read until a read has
    /// answered, beside the warning the failure left in Status.
    pub fn retry_visible(&self) -> bool {
        self.reading_first && self.first_retry.0 > 0
    }

    /// `Retry` can be pressed unless a read is already on its way.
    pub fn retry_enabled(&self) -> bool {
        self.retry_visible() && self.read_in_flight.is_none()
    }

    /// 7.2: `Cancel pairing` shows while a pairing waits.
    pub fn cancel_visible(&self, now: Instant) -> bool {
        self.waiting(now)
    }

    /// 7.3: `M:SS left to answer`, `MM:SS` from ten minutes.
    pub fn countdown(&self, now: Instant) -> Option<String> {
        let w = self.wait.as_ref()?;
        let ms = (w.until - now).num_milliseconds();
        if ms <= 0 {
            return None;
        }
        let secs = (ms + 999) / 1000;
        let (m, s) = (secs / 60, secs % 60);
        Some(if m >= 10 {
            format!("{m:02}:{s:02} left to answer")
        } else {
            format!("{m}:{s:02} left to answer")
        })
    }

    /// 7.3: the line that takes the countdown's place after `until`.
    pub fn expiry_line(&self) -> Option<String> {
        self.expired_at.map(|t| {
            format!(
                "the pairing ran out at {} - nobody confirmed; Pair phone or QR code starts another",
                self.hhmm(t)
            )
        })
    }

    /// 7.1: the two lines under the QR image.
    pub fn qr_lines(&self) -> Option<(String, String)> {
        let q = self.qr.as_ref()?;
        let by = q.until.map(|u| self.hhmm(u)).unwrap_or_default();
        Some((
            format!("scan it with the phone's camera by {by}, then Pair on the page that opens"),
            "whoever scans it can only ask to pair - confirm only the code your own phone shows"
                .to_string(),
        ))
    }

    /// 7.4: the warn line in PairNote, once the check has run out its wait.
    pub fn listener_line(&self) -> Option<String> {
        let l = self.listen.as_ref()?;
        if !l.said || self.watcher_alive {
            return None;
        }
        Some(match self.watcher.as_deref().filter(|w| !w.is_empty()) {
            Some(why) => format!(
                "nothing on this PC is reading the answer yet - the watcher did not start: {why}"
            ),
            None => "nothing on this PC is reading the answer yet - the watcher did not start; data/logs/watcher.log may say why".to_string(),
        })
    }

    // ---- the form, filled from a read

    /// The form is the file's, but on a fresh setup (`Was::fresh_setup`) two
    /// boxes start ticked while `was` keeps the file's truth: an absent key
    /// means off to every reader, and "off removes the key", so the file cannot
    /// carry the default. The baseline is taken from this form, so the bar stays
    /// shut; the first Save that differs from `was` writes the key (`present`
    /// for the first, `trust_join` only while replies were never chosen), and an
    /// unticked box writes nothing. The unticked choice is not remembered by a
    /// file with no key, so a fresh window that was saved without a channel
    /// opens ticked again.
    fn fill_from_was(&mut self, keep_devices: bool) {
        let w = self.was.clone();
        let fresh = w.fresh_setup();
        self.form = Form {
            key: String::new(),
            events: w.events.clone(),
            quiet: w.quiet.clone(),
            present: w.present || fresh,
            live: w.live,
            toast: w.toast,
            topic: String::new(),
            server: w.server.clone(),
            token: String::new(),
            command: w.command.clone(),
            command_links: w.command_links,
            reply: w.reply_on || w.reply_fresh,
            trust_join: w.trust_join || (fresh && w.reply_fresh),
            permit: w.permit,
            permit_chats: w.permit_chats,
            ask: w.ask,
            full: w.full,
            compose: w.compose,
            listen: w.listen,
            tunnel: w.tunnel.clone(),
            relay: w.relay.clone(),
            usage: w.usage,
            usage_at: w.usage_at.clone(),
            reset: w.reset,
            tasks: w.tasks,
            task_min: w.task_min.clone(),
            quiet_hours: w.quiet_hours,
            from: w.from.clone(),
            to: w.to.clone(),
            urgent: w.urgent.clone(),
            say: w.say.clone(),
        };
        if keep_devices && !self.devices.rows.is_empty() {
            select_device(&self.devices.rows, &mut self.devices.ticks, &w.device);
        } else {
            self.set_devices(Vec::new(), &w.device);
        }
        self.baseline = Typed(self.snapshot());
        self.baseline_groups = self.group_snaps().map(Typed);
        self.refused = None;
    }

    /// The list again from
    /// what a lookup found (or the rows there were), ticking `want`, else what
    /// was ticked, else the only real device.
    fn set_devices(&mut self, found: Vec<Row>, want: &str) {
        let was: Vec<String> = self.picked().into_iter().map(|(id, _)| id).collect();
        let (rows, ticks) = device_list(
            &found,
            &split_join_device(&self.was.device),
            &split_join_device(&self.was.device_name),
            want,
            &was,
        );
        self.devices.rows = rows;
        self.devices.ticks = ticks;
    }

    fn apply_read(&mut self, form: &Value, reply: &Value, keep_devices: bool) {
        self.was = Was::from_json(form);
        self.reply = Reply::from_json(reply);
        self.fill_from_was(keep_devices);
        self.reply_cands = self.reply.candidates.clone();
        self.poll_sig = None;
    }

    // ---- the pieces of update

    fn start_read(&mut self, now: Instant, fx: &mut Vec<Effect>) {
        if self.read_in_flight.is_some() {
            self.read_again = true;
            return;
        }
        self.read_in_flight = Some((self.read_gen, now));
        fx.push(Effect::RunOp {
            op: Op::Read,
            input: Input(json!({"op": "read"})),
            gen_: self.read_gen,
        });
    }

    /// 6.5 step 3: a job's end bumps the generation, so a read that began
    /// before it is dropped, and asks for the read of the file as it is now.
    fn read_after_job(&mut self, now: Instant, fx: &mut Vec<Effect>) {
        self.read_gen += 1;
        self.start_read(now, fx);
    }

    fn set_status(&mut self, text: impl Into<String>, tone: Tone) {
        self.status = Note::new(text, tone);
    }

    fn start_job(&mut self, mut job: Job, input: Value, now: Instant, fx: &mut Vec<Effect>) {
        job.started = now;
        let op = job.op;
        self.job = Some(job);
        fx.push(Effect::RunOp {
            op,
            input: Input(input),
            gen_: 0,
        });
    }

    fn key_ident(&self) -> Option<Ident> {
        let typed = self.form.key.trim();
        if typed.is_empty() {
            return self.was.has_key.then_some(Ident::Saved);
        }
        let mut h = DefaultHasher::new();
        typed.hash(&mut h);
        Some(Ident::Typed(h.finish()))
    }

    /// [Start-ChatqPhoneSetupFind](src/phone-setup.ps1)
    fn start_find(&mut self, force: bool, now: Instant, fx: &mut Vec<Effect>) {
        if self.devices.lookup.is_some() {
            return;
        }
        let Some(ident) = self.key_ident() else {
            self.device_note = Note::new(wording::say("no-key", ""), Tone::Warn);
            self.focus("KeyBox", fx);
            return;
        };
        if !force && self.devices.fetched == Some(ident) {
            return;
        }
        self.devices.lookup = Some(Lookup {
            started: now,
            ident,
        });
        self.device_note = Note::new("Asking Join...", Tone::Dim);
        fx.push(Effect::RunOp {
            op: Op::Devices,
            input: Input(json!({"op": "devices", "key": self.form.key.trim()})),
            gen_: 0,
        });
    }

    /// A change of the key box.
    fn key_changed(&mut self, now: Instant, fx: &mut Vec<Effect>) {
        let x = join_paste(&self.form.key);
        if x.from_url && !x.key.is_empty() {
            self.form.key = x.key.clone();
            self.pasting = true;
            fx.push(Effect::SetField("KeyBox", Typed(x.key.clone())));
            if let Some(dev) = x.device {
                self.devices.want = dev.clone();
                let known = self.devices.rows.clone();
                let missing = split_join_device(&dev)
                    .into_iter()
                    .any(|w| !known.iter().any(|r| ieq(&r.id, &w) || ieq(&r.name, &w)));
                if missing {
                    self.set_devices(known, &dev);
                } else {
                    select_device(&self.devices.rows, &mut self.devices.ticks, &dev);
                }
            }
            self.set_status("took the key out of the URL you pasted", Tone::Dim);
        }
        let key = self.form.key.trim().to_string();
        if is_hex32(&key) && self.key_ident() != self.devices.fetched {
            self.start_find(false, now, fx);
        }
    }

    fn set_in_order(list: &mut Vec<String>, all: &[String], name: &str, on: bool) {
        list.retain(|e| e != name);
        if on {
            list.push(name.to_string());
        }
        list.sort_by_key(|e| all.iter().position(|a| a == e).unwrap_or(usize::MAX));
    }

    fn edit_text(&mut self, f: Field, v: String, now: Instant, fx: &mut Vec<Effect>) {
        match f {
            Field::Key => {
                // the echo of the key written back (SetField) is not a paste
                if self.pasting {
                    self.pasting = false;
                    if v == self.form.key {
                        return;
                    }
                }
                self.form.key = v;
                self.key_changed(now, fx);
            }
            Field::Topic => self.form.topic = v,
            Field::Server => self.form.server = v,
            Field::Token => self.form.token = v,
            Field::Command => self.form.command = v,
            Field::Tunnel => self.form.tunnel = v,
            Field::Relay => self.form.relay = v,
            Field::UsageAt(i) => {
                // a comma typed in a box must not split it into two
                let i = usize::from(i).min(2);
                let mut parts = self.form.usage_boxes();
                parts.resize(parts.len().max(i + 1), String::new());
                parts[i] = v.replace(',', "");
                self.form.usage_at = parts.join(", ");
            }
            Field::TaskMin => self.form.task_min = v,
            Field::From => self.form.from = v,
            Field::To => self.form.to = v,
        }
    }

    fn edit_flag(&mut self, f: Flag, on: bool) {
        let m = &mut self.form;
        match f {
            Flag::Live => m.live = on,
            Flag::Toast => m.toast = on,
            Flag::CommandLinks => m.command_links = on,
            Flag::TrustJoin => m.trust_join = on,
            Flag::Permit => m.permit = on,
            Flag::PermitChats => m.permit_chats = on,
            Flag::Ask => m.ask = on,
            Flag::Full => m.full = on,
            Flag::Compose => m.compose = on,
            Flag::Listen => m.listen = on,
            Flag::Usage => m.usage = on,
            Flag::Reset => m.reset = on,
            Flag::Tasks => m.tasks = on,
            Flag::QuietHours => m.quiet_hours = on,
            Flag::Reply => m.reply = on,
        }
    }

    /// The form as `save` takes it (4.3, [Get-ChatqPhoneSetupChangeSet](src/phone-setup.ps1)).
    fn save_input(&self, quiet: bool, pair: bool) -> Value {
        let f = &self.form;
        let devices: Vec<Value> = self
            .devices
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.id.is_empty())
            .map(|(i, r)| {
                json!({"id": r.id, "name": r.name, "ticked": self.devices.ticks.contains(&i)})
            })
            .collect();
        let usable = |list: &[String], ok: &dyn Fn(&str) -> bool| -> Vec<String> {
            list.iter().filter(|e| ok(e)).cloned().collect()
        };
        let form = json!({
            "key": f.key, "hasKey": self.was.has_key, "devices": devices,
            "events": f.events, "quiet": f.quiet, "present": f.present, "live": f.live,
            "toast": f.toast, "replyOn": f.reply, "trustJoin": f.trust_join,
            "permit": f.permit, "permitChats": f.permit_chats, "ask": f.ask,
            "topic": f.topic, "token": f.token,
            "hasTopic": self.was.has_topic, "server": f.server, "command": f.command,
            "commandLinks": f.command_links, "full": f.full, "compose": f.compose,
            "listen": f.listen, "tunnel": f.tunnel, "relay": relay_clean(&f.relay),
            "usage": f.usage,
            "usageAt": f.usage_at, "reset": f.reset, "tasks": f.tasks, "taskMin": f.task_min,
            "quietHours": f.quiet_hours,
            "from": f.from, "to": f.to, "urgent": f.urgent,
            "urgentUsable": usable(&f.urgent, &|e| self.urgent_enabled(e)),
            "say": f.say, "sayUsable": usable(&f.say, &|e| self.say_enabled(e)),
            "sayEnabled": self.say_panel_enabled(),
        });
        json!({"op": "save", "form": form, "was": self.was.to_json(), "pair": pair, "quiet": quiet})
    }

    /// Save: refuse while a job runs,
    /// else the `save` op, whose answer carries what comes next. A form with
    /// nothing unsaved needs no helper: the answer would be `nothing`.
    fn begin_save(
        &mut self,
        quiet: bool,
        pair: bool,
        qr: bool,
        then: Then,
        now: Instant,
        fx: &mut Vec<Effect>,
    ) {
        if self.job.is_some() {
            self.set_status("wait - a push is still on its way", Tone::Warn);
            return;
        }
        if !pair && !self.dirty() {
            if !quiet {
                self.set_status("nothing to save", Tone::Dim);
            }
            self.after_save(then, false, false, now, fx);
            return;
        }
        let mut job = Job::new(Op::Save, now);
        job.then = then;
        job.qr = qr;
        // this save's answer says what the form is to show
        self.full_read = None;
        let input = self.save_input(quiet, pair);
        self.start_job(job, input, now, fx);
    }

    /// What follows a save that went (or had nothing to do): B21's test, B20's
    /// pairing, the bar's close. `chained`: a job was started already.
    fn after_save(
        &mut self,
        then: Then,
        chained: bool,
        _unused: bool,
        now: Instant,
        fx: &mut Vec<Effect>,
    ) {
        match then {
            Then::Test if !chained => {
                if self.job.is_none() {
                    self.start_job(Job::new(Op::Test, now), json!({"op": "test"}), now, fx);
                    self.test_note = Note::new("sending...", Tone::Dim);
                }
            }
            Then::Close => self.do_close(now, fx),
            _ => {}
        }
    }

    fn start_pair(&mut self, qr: bool, now: Instant, fx: &mut Vec<Effect>) {
        self.pair_failed = false;
        self.keep_status = false;
        self.expired_at = None;
        self.qr = None;
        self.listen = None;
        self.forget_asked = false;
        let mut job = Job::new(if qr { Op::Pairqr } else { Op::Pair }, now);
        job.replaced = self.reply.paired;
        let op = job.op;
        self.start_job(job, json!({"op": op.name()}), now, fx);
        self.pair_note = Note::new("sending - closing the window does not stop it", Tone::Dim);
    }

    fn save_done(&mut self, job: Job, ans: Answer, now: Instant, fx: &mut Vec<Effect>) {
        let no_way = ans.code.as_deref() == Some("no-way");
        if !ans.ok && !no_way {
            let (text, tone) = match ans.code.as_deref() {
                Some("config-busy") => (ans.text(), Tone::Error),
                Some("refused") => (ans.text(), Tone::Error),
                _ if ans.unanswered() => (ans.text(), Tone::Error),
                _ => (ans.text(), Tone::Warn),
            };
            self.set_status(text, tone);
            // the change set refused a field: its tab shows, and the box
            // takes the keys; the tab's dot is the error's until the tab's
            // fields change
            let named = match ans.code.as_deref() {
                // the box of the row that is wrong, not always the first
                Some("bad-usage") => Some(self.form.usage_box_refused()),
                code => code.and_then(refusal_field),
            };
            if let Some(id) = named {
                if let Some(tab) = home_of(id) {
                    let snaps = self.group_snaps();
                    self.refused = Some(Refusal {
                        id,
                        snap: Typed(snaps[tab.index()].clone()),
                    });
                }
                self.focus(id, fx);
            }
            // the settings may be saved: the files are looked at again, the
            // boxes left as typed, and `was` stale, so Save sends the same
            // changes once more
            if ans.code.as_deref() == Some("doubt") {
                self.read_after_job(now, fx);
            }
            return;
        }
        if ans.flag("nothing") {
            if !job_quiet(&job) {
                self.set_status("nothing to save", Tone::Dim);
            }
            self.after_save(job.then, false, false, now, fx);
            return;
        }
        if let Some(r) = ans.field("read") {
            let (form, reply) = (
                r.get("form").cloned().unwrap_or(Value::Null),
                r.get("reply").cloned().unwrap_or(Value::Null),
            );
            self.apply_read(&form, &reply, true);
            // 6.4: a read that began before this save saw the file without it
            if self.read_in_flight.is_some() {
                self.read_gen += 1;
                self.read_again = true;
            }
        }
        let warn = ans
            .field("warn")
            .map(|w| wording::say(&jstr(w, "code"), &jstr(w, "text")));
        match warn {
            Some(w) => self.set_status(format!("saved - {w}"), Tone::Warn),
            None => {
                let at = self.hhmm(now);
                self.set_status(format!("saved {at}"), Tone::Ok)
            }
        }
        let next = ans.field("next").cloned().unwrap_or(Value::Null);
        let ask = next.get("ask").and_then(Value::as_str).map(str::to_string);
        let held = jbool(&next, "askHeld", false);
        let pair = jbool(&next, "pair", false);
        if let Some(a) = &ask {
            // the form read back put the questions box as the file has it: it
            // stays as ticked until the install ends, or the next Save
            self.form.ask = a == "on";
        }
        let mut chained = false;
        if no_way {
            self.form.reply = true;
        }
        // saved, but the read after it failed
        if ans.field("read").is_none() {
            self.full_read = Some(FullRead {
                ask: ask.as_ref().map(|a| a == "on"),
                reply_on: no_way,
            });
            self.read_after_job(now, fx);
        }
        if ask.is_some() && held {
            self.set_status(
                "question hook: Save again once the phone is paired",
                Tone::Warn,
            );
        } else if let Some(a) = &ask {
            let mut j = Job::new(Op::Ask, now);
            j.arg = a.clone();
            self.start_job(j, json!({"op": "ask", "on": a == "on"}), now, fx);
            self.set_status(
                format!(
                    "{} the question hook...",
                    if a == "on" { "installing" } else { "removing" }
                ),
                Tone::Dim,
            );
            chained = true;
            if job.then == Then::Test {
                self.test_note = Note::new(
                    "saved - test again once the question hook is in",
                    Tone::Warn,
                );
            }
        }
        if no_way {
            self.pair_note = Note::new(wording::say("no-way", ""), Tone::Warn);
            return;
        }
        if !chained && pair {
            self.start_pair(job.qr, now, fx);
            chained = true;
            if job.then == Then::Test {
                self.test_note = Note::new(
                    "the pairing alert goes instead - same way to the phone",
                    Tone::Dim,
                );
            }
        }
        self.after_save(job.then, chained, false, now, fx);
    }

    fn test_done(&mut self, ans: Answer, now: Instant, fx: &mut Vec<Effect>) {
        // a doubt: it may have gone, so never "not sent"
        let doubt = ans.code.as_deref() == Some("doubt");
        let (mut say, tone) = if doubt {
            (ans.text(), Tone::Error)
        } else if let Some(e) = ans.unanswered().then(|| ans.text()) {
            (format!("not sent: {e}"), Tone::Error)
        } else if ans.ok && ans.flag("sent") {
            ("sent - check your phone".to_string(), Tone::Ok)
        } else if ans.code.as_deref() == Some("no-channel") {
            (wording::say("no-channel", ""), Tone::Warn)
        } else {
            ("not sent".to_string(), Tone::Warn)
        };
        if !ans.lines.is_empty() {
            say.push_str(&format!(" ({})", ans.lines.join("; ")));
        }
        self.test_note = Note::new(say, tone);
        self.read_after_job(now, fx);
    }

    fn pair_done(&mut self, job: Job, ans: Answer, now: Instant, fx: &mut Vec<Effect>) {
        let qr = job.op == Op::Pairqr;
        self.follow_reply_box = true;
        let old_suffix = || " (the old pairing no longer works)";
        let suffix_code = matches!(ans.code.as_deref(), Some("qr") | Some("not-sent"));
        if !ans.ok {
            self.pair_failed = true;
            let base = if ans.error.as_deref().is_none_or(str::is_empty) && ans.code.is_none() {
                String::new()
            } else {
                ans.text()
            };
            // a doubt says itself what may have happened
            let mut text = if ans.code.as_deref() == Some("doubt") {
                base
            } else if qr {
                format!("pairing not shown: {base}")
            } else if base.is_empty() {
                "pairing not sent".to_string()
            } else {
                format!("pairing not sent: {base}")
            };
            if job.replaced && suffix_code {
                text.push_str(old_suffix());
            }
            if !ans.lines.is_empty() && !qr {
                text.push_str(&format!(" ({})", ans.lines.join("; ")));
            }
            let tone = if qr || ans.unanswered() {
                Tone::Error
            } else {
                Tone::Warn
            };
            self.pair_note = Note::new(text, tone);
        } else {
            self.pair_failed = false;
            self.watcher = ans
                .field("watcher")
                .and_then(Value::as_str)
                .map(str::to_string);
            if ans.flag("paired") {
                self.pair_note = Note::default();
                self.set_status("the phone is paired", Tone::Ok);
            } else {
                if qr {
                    self.pair_note = Note::default();
                    let rows = match ans.field("qr").and_then(|q| q.get("rows")) {
                        Some(Value::Array(a)) => a
                            .iter()
                            .filter_map(|r| r.as_str().map(str::to_string))
                            .collect(),
                        _ => Vec::new(),
                    };
                    let q = ans.field("qr").cloned().unwrap_or(Value::Null);
                    self.qr_pair = None;
                    self.qr = Some(Qr {
                        version: q.get("version").and_then(Value::as_u64).unwrap_or(0) as u32,
                        size: q.get("size").and_then(Value::as_u64).unwrap_or(0) as usize,
                        rows,
                        until: jtime(&ans.body, "until"),
                    });
                } else {
                    let mut text = if ans.flag("trusted") {
                        "sent through Join alone - tap it on the phone, then Pair; that pairs it"
                    } else {
                        "sent - tap it on the phone, then Pair; confirm its code here"
                    }
                    .to_string();
                    if job.replaced {
                        text.push_str(old_suffix());
                    }
                    self.pair_note = Note::new(text, Tone::Ok);
                }
                self.listen = Some(ListenCheck {
                    deadline: now + Duration::seconds(LISTEN_WAIT_SECS),
                    said: false,
                });
            }
        }
        self.read_after_job(now, fx);
    }

    fn confirm_done(&mut self, ans: Answer, now: Instant, fx: &mut Vec<Effect>) {
        if !ans.ok {
            let why = match ans.error.as_deref() {
                _ if ans.code.is_some() && !ans.text().is_empty() => ans.text(),
                _ => "it did not say why".to_string(),
            };
            // no answer says nothing: the key may be saved already
            let text = if ans.code.as_deref() == Some("ended") {
                format!("{why} - the phone may be paired")
            } else {
                format!("not paired: {why}")
            };
            self.pair_note = Note::new(text, Tone::Error);
        } else {
            let label = ans
                .field("label")
                .and_then(Value::as_str)
                .filter(|l| !l.is_empty())
                .unwrap_or("the phone")
                .to_string();
            self.pair_note = Note::default();
            self.keep_status = true;
            if ans.body.get("sent").and_then(Value::as_bool) == Some(false) {
                let lines = if ans.lines.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", ans.lines.join("; "))
                };
                self.set_status(
                    format!("paired with {label} - the push to say so did not go out{lines}"),
                    Tone::Warn,
                );
            } else {
                self.set_status(format!("paired with {label}"), Tone::Ok);
            }
        }
        self.read_after_job(now, fx);
    }

    fn ask_done(&mut self, job: Job, ans: Answer, now: Instant, fx: &mut Vec<Effect>) {
        let wanted = job.arg == "on";
        // the box follows the file from here on
        if let Some(keep) = &mut self.full_read {
            keep.ask = None;
        }
        let file = ans.body.get("on").and_then(Value::as_bool);
        if let Some(now_on) = file {
            if self.form.ask == wanted {
                self.form.ask = now_on;
            }
            self.was.ask = now_on;
        }
        let msgs: Vec<(String, Tone)> = match ans.body.get("messages") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|m| {
                    let tone = Tone::from_name(&jstr(m, "tone"));
                    matches!(tone, Tone::Ok | Tone::Warn)
                        .then(|| (wording::say(&jstr(m, "code"), &jstr(m, "text")), tone))
                })
                .filter(|(t, _)| !t.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        let (text, tone) = if ans.unanswered() {
            (format!("the question hook: {}", ans.text()), Tone::Error)
        } else if !ans.ok {
            (format!("the question hook: {}", ans.text()), Tone::Warn)
        } else {
            let say = if msgs.is_empty() {
                "the question hook is done".to_string()
            } else {
                msgs.iter()
                    .map(|(t, _)| t.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            let warned = msgs.iter().any(|(_, t)| *t == Tone::Warn);
            let agrees = file.is_none_or(|f| f == wanted);
            (
                say,
                if agrees && !warned {
                    Tone::Ok
                } else {
                    Tone::Warn
                },
            )
        };
        self.set_status(text, tone);
        self.read_after_job(now, fx);
    }

    fn forget_cancel_done(&mut self, job: &Job, ans: Answer, now: Instant, fx: &mut Vec<Effect>) {
        let forget = job.op == Op::Forget;
        if !ans.ok {
            self.set_status(
                format!(
                    "{}: {}",
                    if forget {
                        "not forgotten"
                    } else {
                        "not cancelled"
                    },
                    ans.text()
                ),
                Tone::Error,
            );
        } else if forget {
            if ans.flag("was") {
                self.set_status(
                    "the phone is forgotten - Pair phone pairs one again",
                    Tone::Ok,
                );
            } else {
                self.set_status("no phone was paired", Tone::Dim);
            }
        } else if ans.flag("was") {
            self.pair_note = Note::default();
            self.set_status("pairing cancelled", Tone::Ok);
        } else {
            self.set_status("no pairing was waiting", Tone::Dim);
        }
        if ans.ok {
            self.pair_failed = false;
            self.qr = None;
            self.listen = None;
            self.expired_at = None;
        }
        self.read_after_job(now, fx);
    }

    fn devices_done(&mut self, ans: Answer, now: Instant, fx: &mut Vec<Effect>) {
        let Some(l) = self.devices.lookup.take() else {
            return;
        };
        // the key changed while this one was asked about: the answer is the
        // old key's, so it is dropped
        let now_ident = self.key_ident();
        if Some(l.ident) != now_ident {
            let typed = self.form.key.trim();
            let whole = is_hex32(typed) || (typed.is_empty() && self.was.has_key);
            if whole {
                self.start_find(true, now, fx);
            } else {
                self.device_note = Note::new("Key changed - Find devices looks it up.", Tone::Dim);
            }
            return;
        }
        if !ans.ok {
            self.device_note = Note::new(ans.text(), Tone::Warn);
            return;
        }
        self.devices.fetched = Some(l.ident);
        let found: Vec<Row> = match ans.body.get("devices") {
            Some(Value::Array(a)) => a.iter().map(Row::from_json).collect(),
            _ => Vec::new(),
        };
        let want = if self.devices.want.is_empty() {
            self.was.device.clone()
        } else {
            self.devices.want.clone()
        };
        self.devices.want.clear();
        self.set_devices(found.clone(), &want);
        let n = found.iter().filter(|d| !d.is_group()).count();
        let mut say = if n == 1 {
            "Found 1 device.".to_string()
        } else {
            format!("Found {n} devices.")
        };
        say.push_str(if self.devices.ticks.is_empty() {
            " Tick where alerts go."
        } else {
            " Send test, then Save."
        });
        self.device_note = Note::new(say, Tone::Ok);
    }

    /// Until the first read has answered the form is not live, so a failed one
    /// is tried again, later each time, rather than left for a reopen.
    fn first_read_failed(&mut self, now: Instant) {
        if self.reading_first {
            let n = self.first_retry.0 + 1;
            let wait = FIRST_RETRY_SECS * i64::from(n).min(FIRST_RETRY_MAX);
            self.first_retry = (n, Some(now + Duration::seconds(wait)));
        }
    }

    fn read_done(&mut self, gen_: u32, ans: Answer, now: Instant, fx: &mut Vec<Effect>) {
        self.read_in_flight = None;
        if gen_ >= self.read_gen {
            if !ans.ok {
                self.full_read = None;
                self.set_status(ans.text(), Tone::Warn);
                self.first_read_failed(now);
            } else {
                let form = ans.body.get("form").cloned().unwrap_or(Value::Null);
                let reply = ans.body.get("reply").cloned().unwrap_or(Value::Null);
                if self.reading_first {
                    self.apply_read(&form, &reply, false);
                    self.reading_first = false;
                    self.set_status("", Tone::Dim);
                    self.first_focus_pending = true;
                    self.fire_first_focus(fx);
                } else {
                    if let Some(keep) = self.full_read.take() {
                        self.apply_read(&form, &reply, true);
                        if let Some(ask) = keep.ask {
                            self.form.ask = ask;
                        }
                        if keep.reply_on {
                            self.form.reply = true;
                        }
                    }
                    self.apply_reply_part(&form, &reply);
                }
            }
        }
        if self.read_again {
            self.read_again = false;
            self.start_read(now, fx);
        }
    }

    /// B23: after a job the reply part is refreshed, and the reply box and
    /// its baseline only after a pairing; never the rest of the form.
    fn apply_reply_part(&mut self, form: &Value, reply: &Value) {
        let new = Was::from_json(form);
        self.reply = Reply::from_json(reply);
        self.reply_cands = self.reply.candidates.clone();
        self.poll_sig = None;
        // the code is one pairing's link: another pairing (started in a
        // terminal or another window) makes it a dead link under a live
        // countdown, so it goes (spec 7.1)
        if self.qr.is_some()
            && let Some(id) = self.reply.pair_id.clone()
        {
            match &self.qr_pair {
                None => self.qr_pair = Some(id),
                Some(bound) if *bound != id => {
                    self.qr = None;
                    self.qr_pair = None;
                    self.listen = None;
                    self.expired_at = None;
                }
                Some(_) if !self.reply.qr => {
                    self.qr = None;
                    self.qr_pair = None;
                }
                Some(_) => {}
            }
        }
        if self.follow_reply_box {
            self.follow_reply_box = false;
            // the box follows the file unless it was changed meanwhile
            if self.form.reply == self.was.reply_on {
                self.form.reply = new.reply_on;
            }
            self.was.reply_on = new.reply_on;
            self.was.reply_fresh = new.reply_fresh;
        }
        // what the poll watches also moves the file's idea of who is paired
        if self.pair_failed && (self.reply.paired || self.reply.until.is_some()) {
            self.pair_failed = false;
        }
    }

    fn fire_first_focus(&mut self, fx: &mut Vec<Effect>) {
        if self.first_focus_pending && self.focused && !self.reading_first {
            self.first_focus_pending = false;
            // a tab the user went to meanwhile is not taken from them
            if !self.was.has_key && self.tab == Tab::Connections {
                self.focus("KeyBox", fx);
            }
        }
    }

    fn polled(&mut self, p: Poll, now: Instant, fx: &mut Vec<Effect>) {
        self.watcher_alive = p.watcher_alive;
        if p.watcher_alive {
            self.listen = None;
        }
        // an unreadable file says nothing of the candidates: the signature
        // change below has the PowerShell `read` answer them
        if !p.replies_unreadable {
            self.reply_cands = p.candidates.clone();
        }
        let sig = p.signature();
        match &self.poll_sig {
            Some(old) if *old != sig => {
                self.poll_sig = Some(sig);
                self.start_read(now, fx);
            }
            Some(_) => {}
            // the first poll after a read: the read's own view of the pairing
            // is the baseline, so a change in between is not missed
            None => {
                self.poll_sig = Some(sig);
                if !self.reading_first
                    && (p.pair_id != self.reply.pair_id || p.pair_until != self.reply.until)
                {
                    self.start_read(now, fx);
                }
            }
        }
    }

    fn tick(&mut self, now: Instant, fx: &mut Vec<Effect>) {
        // B9: the elapsed words
        if let Some(j) = &self.job {
            let sec = (now - j.started).num_seconds();
            if sec >= ELAPSED_FROM_SECS {
                match j.op {
                    Op::Test => {
                        self.test_note = Note::new(format!("sending... {sec} s"), Tone::Dim)
                    }
                    Op::Pair | Op::Pairqr => {
                        self.pair_note = Note::new(
                            format!("still sending - {sec} s; closing does not stop it"),
                            Tone::Dim,
                        )
                    }
                    Op::Confirm => {
                        self.pair_note = Note::new(
                            format!("pairing - {sec} s; closing does not stop it"),
                            Tone::Dim,
                        )
                    }
                    Op::Ask => {
                        let what = if j.arg == "on" {
                            "installing"
                        } else {
                            "removing"
                        };
                        self.status = Note::new(
                            format!(
                                "{what} the question hook... {sec} s; closing does not stop it"
                            ),
                            Tone::Dim,
                        )
                    }
                    _ => {}
                }
            }
        }
        // the lookup's and the read's backstops
        if let Some(l) = &self.devices.lookup
            && (now - l.started).num_seconds() >= DEVICES_BACKSTOP_SECS
        {
            self.devices.lookup = None;
            fx.push(Effect::KillOp(Op::Devices));
            self.device_note = Note::new(wording::say("join-timeout", ""), Tone::Warn);
        }
        if self.reading_first
            && self.read_in_flight.is_none()
            && self.first_retry.1.is_some_and(|t| now >= t)
        {
            self.first_retry.1 = None;
            self.start_read(now, fx);
        }
        if let Some((_, at)) = self.read_in_flight
            && (now - at).num_seconds() >= READ_TIMEOUT_SECS
        {
            self.read_in_flight = None;
            self.full_read = None;
            fx.push(Effect::KillOp(Op::Read));
            self.set_status(wording::say("read-timeout", ""), Tone::Warn);
            self.first_read_failed(now);
            if self.read_again {
                self.read_again = false;
                self.start_read(now, fx);
            }
        }
        // 7.4: the watcher is looked for until the deadline
        if let Some(l) = &mut self.listen
            && now >= l.deadline
        {
            l.said = true;
        }
        // 6.4: the poll while a pairing waits
        if let Some(w) = &mut self.wait
            && now >= w.next_look
        {
            w.next_look = now + Duration::milliseconds(POLL_MS);
            fx.push(Effect::PollNow);
        }
        if self
            .qr
            .as_ref()
            .and_then(|q| q.until)
            .is_some_and(|u| now >= u)
        {
            self.qr = None;
        }
    }

    /// [Request-ChatqPhoneSetupClose](src/phone-setup.ps1): straight away when
    /// all is saved, else the bar asks.
    fn request_close(&mut self, now: Instant, fx: &mut Vec<Effect>) {
        if self.dirty() {
            self.bar = true;
            fx.push(Effect::ShowBar);
            fx.push(Effect::Focus("BarSave"));
            return;
        }
        self.do_close(now, fx);
    }

    /// [Close-ChatqPhoneSetup](src/phone-setup.ps1) and D12: what the helpers do.
    fn do_close(&mut self, now: Instant, fx: &mut Vec<Effect>) {
        if let Some(j) = &self.job {
            match j.op {
                Op::Save => {
                    if (now - j.started).num_seconds() < SAVE_REFUSES_CLOSE_SECS {
                        self.set_status("wait - saving", Tone::Warn);
                        return;
                    }
                    fx.push(Effect::Log("closed while saving - it goes on".into()));
                }
                Op::Test => {
                    fx.push(Effect::KillOp(Op::Test));
                    fx.push(Effect::Log(
                        "closed while the test alert was on its way - stopped".into(),
                    ));
                }
                op => fx.push(Effect::Log(format!(
                    "closed while {} was on its way - it goes on",
                    op.closing_what()
                ))),
            }
        }
        if self.devices.lookup.take().is_some() {
            fx.push(Effect::KillOp(Op::Devices));
        }
        if self.read_in_flight.take().is_some() {
            fx.push(Effect::KillOp(Op::Read));
        }
        self.closing = true;
        self.wait = None;
        self.qr = None;
        self.listen = None;
        self.expired_at = None;
        self.bar = false;
        fx.push(Effect::Close);
    }

    // ---- after every message

    /// The waiting pairing (6.4): starts and ends with what the file says,
    /// B24's words at its end.
    fn refresh_wait(&mut self, now: Instant) {
        let waiting = !self.closing && self.waiting(now);
        match (waiting, self.wait.is_some()) {
            (true, false) => {
                self.expired_at = None;
                self.wait = Some(Wait {
                    pair_id: self.reply.pair_id.clone(),
                    until: self.reply.until.unwrap_or(now),
                    next_look: now + Duration::milliseconds(POLL_MS),
                });
            }
            (true, true) => {
                if let (Some(w), Some(u)) = (self.wait.as_mut(), self.reply.until) {
                    w.until = u;
                    w.pair_id = self.reply.pair_id.clone();
                }
            }
            (false, true) => {
                let w = self.wait.take().expect("wait is some");
                if self.closing {
                    return;
                }
                self.qr = None;
                // nothing waits, so nothing is left to check the watcher for
                self.listen = None;
                let keep = std::mem::take(&mut self.keep_status);
                if self.reply.paired {
                    self.pair_note = Note::default();
                    if !keep {
                        self.set_status("the phone is paired", Tone::Ok);
                    }
                    self.expired_at = None;
                } else if self.job.is_none() {
                    self.pair_note = Note::default();
                    if w.until <= now {
                        self.expired_at = Some(w.until);
                    }
                }
            }
            (false, false) => {}
        }
    }

    /// C16: shown while waiting or confirming, and never for a trusted pairing.
    fn refresh_cands(&mut self, now: Instant) {
        let show = (self.waiting(now) || self.confirm_job().is_some()) && !self.reply.trusted;
        let list = if show {
            self.reply_cands.clone()
        } else {
            Vec::new()
        };
        let sig = list
            .iter()
            .map(|c| format!("{}|{}|{}", c.id, c.code, c.label))
            .collect::<Vec<_>>()
            .join(";");
        if sig != self.cand_sig {
            self.cand_sig = sig;
            self.cand_rev += 1;
        }
        self.cands = list;
    }

    fn settle(&mut self, now: Instant, fx: &mut Vec<Effect>) {
        if self.bar && !self.dirty() && !self.reading_first {
            self.bar = false;
        }
        self.refresh_wait(now);
        self.refresh_cands(now);
        let want = self.job.is_some()
            || self.devices.lookup.is_some()
            || self.wait.is_some()
            || self.listen.is_some()
            || self.read_in_flight.is_some()
            || (self.reading_first && self.first_retry.1.is_some())
            || self.qr.is_some();
        if want && !self.timer_on && !self.closing {
            self.timer_on = true;
            fx.push(Effect::TimerOn(TICK_MS));
        } else if (!want || self.closing) && self.timer_on {
            self.timer_on = false;
            fx.push(Effect::TimerOff);
        }
    }

    fn step(&mut self, msg: Msg, now: Instant, fx: &mut Vec<Effect>) {
        if self.closing {
            return;
        }
        // until the first read the form is not the file's: only a close counts
        let live = !self.reading_first;
        match msg {
            Msg::Open => self.start_read(now, fx),
            Msg::Sketch(w) => {
                if self.reading_first {
                    self.was = *w;
                    self.fill_from_was(false);
                }
            }
            Msg::Focused => {
                self.focused = true;
                self.fire_first_focus(fx);
            }
            Msg::Tick => self.tick(now, fx),
            Msg::Polled(p) => self.polled(p, now, fx),
            Msg::ReadDone { gen_, answer } => self.read_done(gen_, answer, now, fx),
            Msg::Fault(m) => {
                self.set_status(format!("something went wrong: {m}"), Tone::Error);
                fx.push(Effect::Log(format!("error: {m}")));
            }
            Msg::CloseAsked => self.request_close(now, fx),
            Msg::Key(Key::Esc) => {
                if self.forget_asked {
                    self.forget_asked = false;
                } else if self.bar {
                    self.bar = false;
                } else {
                    self.request_close(now, fx);
                }
            }
            Msg::Click(Button::Close) => self.request_close(now, fx),
            Msg::Click(Button::BarDiscard) => self.do_close(now, fx),
            Msg::Click(Button::BarKeep) => self.bar = false,
            // the form is not live yet, so this one is let through above the
            // `live` gate: a read now, the failures and the timer's retry
            // left as they are
            Msg::Click(Button::Retry) => {
                if self.retry_enabled() {
                    self.start_read(now, fx);
                }
            }
            // the tabs are the window's own, not the form: they work while
            // the first read runs
            Msg::Click(Button::Tab(t)) => self.tab = t,
            Msg::Click(Button::TabStep(by)) => self.tab = self.tab.step(by),
            Msg::OpDone(op, ans) => {
                if op == Op::Devices {
                    self.devices_done(ans, now, fx);
                    return;
                }
                let Some(job) = self.job.take_if(|j| j.op == op) else {
                    return;
                };
                match op {
                    Op::Save => self.save_done(job, ans, now, fx),
                    Op::Test => self.test_done(ans, now, fx),
                    Op::Pair | Op::Pairqr => self.pair_done(job, ans, now, fx),
                    Op::Confirm => self.confirm_done(ans, now, fx),
                    Op::Ask => self.ask_done(job, ans, now, fx),
                    Op::Forget | Op::Cancel => self.forget_cancel_done(&job, ans, now, fx),
                    Op::Read | Op::Devices => {}
                }
            }
            _ if !live => {}
            Msg::Text(f, v) => self.edit_text(f, v.0, now, fx),
            Msg::Flag(f, on) => self.edit_flag(f, on),
            Msg::Device(i, on) => {
                let ids: Vec<String> = self.devices.rows.iter().map(|r| r.id.clone()).collect();
                if i < ids.len() {
                    let (ticks, note) = device_ticks(&ids, &self.devices.ticks, i, on);
                    self.devices.ticks = ticks;
                    if let Some(n) = note {
                        self.device_note = Note::new(n, Tone::Warn);
                    }
                }
            }
            Msg::Event(e, on) => {
                let all = self.was.all_events.clone();
                Self::set_in_order(&mut self.form.events, &all, &e, on);
            }
            Msg::Urgent(e, on) => {
                let all = self.was.all_events.clone();
                Self::set_in_order(&mut self.form.urgent, &all, &e, on);
            }
            Msg::Say(e, on) => {
                let all = self.was.say_events.clone();
                Self::set_in_order(&mut self.form.say, &all, &e, on);
            }
            Msg::AtPc(choice) => {
                // `send` puts the minutes back as they were saved, so a number
                // picked and left again writes nothing
                self.form.present = choice.is_none();
                self.form.quiet = choice.unwrap_or_else(|| self.was.quiet.clone());
            }
            Msg::Key(Key::CtrlS) => self.begin_save(false, false, false, Then::Nothing, now, fx),
            Msg::Key(Key::EnterInKeyBox) => self.start_find(true, now, fx),
            Msg::Click(b) => self.click(b, now, fx),
        }
    }

    fn click(&mut self, b: Button, now: Instant, fx: &mut Vec<Effect>) {
        match b {
            Button::Find => self.start_find(true, now, fx),
            Button::Test => {
                if self.job.is_none() {
                    self.begin_save(true, false, false, Then::Test, now, fx);
                }
            }
            Button::Pair | Button::Qr => {
                if self.job.is_none() {
                    self.form.reply = true;
                    self.begin_save(true, true, b == Button::Qr, Then::Nothing, now, fx);
                }
            }
            Button::Save => {
                if self.save_enabled() {
                    self.begin_save(false, false, false, Then::Nothing, now, fx);
                }
            }
            Button::BarSave => {
                if self.job.is_none() {
                    self.begin_save(false, false, false, Then::Close, now, fx);
                }
            }
            Button::Confirm(id) => {
                if self.job.is_some() {
                    return;
                }
                let Some(c) = self.cands.iter().find(|c| c.id == id).cloned() else {
                    return;
                };
                let mut j = Job::new(Op::Confirm, now);
                j.label = c.label.clone();
                self.start_job(j, json!({"op": "confirm", "id": c.id}), now, fx);
                self.pair_note = Note::new(
                    format!("pairing with {} - code {}...", c.label, c.code),
                    Tone::Dim,
                );
            }
            Button::Forget => {
                if self.job.is_none() {
                    self.forget_asked = true;
                }
            }
            Button::ForgetYes => {
                if self.job.is_none() {
                    self.forget_asked = false;
                    self.start_job(Job::new(Op::Forget, now), json!({"op": "forget"}), now, fx);
                }
            }
            Button::ForgetKeep => self.forget_asked = false,
            Button::Cancel => {
                if self.job.is_none() {
                    self.start_job(Job::new(Op::Cancel, now), json!({"op": "cancel"}), now, fx);
                }
            }
            Button::Link => fx.push(Effect::OpenUrl(JOIN_SITE)),
            Button::UsageAdd => {
                let mut boxes = self.form.usage_boxes();
                if self.form.usage && boxes.len() < USAGE_BOXES {
                    let n = boxes.len();
                    boxes.push(String::new());
                    self.form.usage_at = boxes.join(", ");
                    self.focus(USAGE_BOX_IDS[n], fx);
                }
            }
            Button::UsageDrop(i) => {
                let mut boxes = self.form.usage_boxes();
                if self.form.usage && boxes.len() >= 2 && i < boxes.len() {
                    boxes.remove(i);
                    self.form.usage_at = boxes.join(", ");
                    self.focus(USAGE_BOX_IDS[i.saturating_sub(1)], fx);
                }
            }
            Button::Close
            | Button::BarDiscard
            | Button::BarKeep
            | Button::Retry
            | Button::Tab(_)
            | Button::TabStep(_) => {}
        }
    }
}

/// The save was one of Send test, Pair phone, QR code: those say nothing of
/// "nothing to save" (-Quiet). Only the Save button and Ctrl+S start a
/// `Then::Nothing` save that is not for a pairing.
fn job_quiet(j: &Job) -> bool {
    j.then == Then::Test
}

/// 6.1's one entry: `update(&mut State, Msg, now) -> Vec<Effect>`.
pub fn update(s: &mut State, msg: Msg, now: Instant) -> Vec<Effect> {
    let mut fx = Vec::new();
    s.step(msg, now, &mut fx);
    s.settle(now, &mut fx);
    fx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::{ops, testkit};

    fn t(s: &str) -> Instant {
        parse_instant(s).unwrap()
    }

    fn clock() -> Instant {
        t("2026-10-15T09:00:00Z")
    }

    fn strs(v: &Value, k: &str) -> Vec<String> {
        jlist(v, k)
    }

    // ---- V: the pure rules against what PowerShell answered

    #[test]
    fn v_join_paste() {
        let n = testkit::check("joinPaste", |i| {
            let p = join_paste(i["text"].as_str().unwrap());
            json!({"key": p.key, "device": p.device, "fromUrl": p.from_url})
        });
        assert!(n >= 7);
    }

    #[test]
    fn v_device_row() {
        testkit::check(
            "deviceRow",
            |i| json!({"text": device_row(&jstr(i, "id"), &jstr(i, "name"), &jstr(i, "model"))}),
        );
    }

    #[test]
    fn v_same_device() {
        testkit::check("sameDevice", |i| {
            let picked: Vec<(String, String)> = i["picked"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| (jstr(p, "id"), jstr(p, "name")))
                .collect();
            json!({"same": same_device(&jstr(i, "device"), &picked)})
        });
    }

    #[test]
    fn v_device_list() {
        testkit::check("deviceList", |i| {
            let found: Vec<Row> = i["found"]
                .as_array()
                .unwrap()
                .iter()
                .map(Row::from_json)
                .collect();
            let (rows, ticks) = device_list(
                &found,
                &strs(i, "saved"),
                &strs(i, "savedNames"),
                &jstr(i, "want"),
                &strs(i, "ticked"),
            );
            json!({"rows": rows.iter().map(Row::to_json).collect::<Vec<_>>(), "ticks": ticks})
        });
    }

    #[test]
    fn v_device_tick() {
        testkit::check("deviceTick", |i| {
            let ticked: Vec<usize> = i["ticked"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap() as usize)
                .collect();
            let (ticks, note) = device_ticks(
                &strs(i, "rows"),
                &ticked,
                i["clicked"].as_u64().unwrap() as usize,
                i["on"].as_bool().unwrap(),
            );
            json!({"ticks": ticks, "note": note})
        });
    }

    #[test]
    fn v_reply_dirty() {
        testkit::check("replyDirty", |i| {
            json!({"dirty": reply_changed(
                jbool(i, "ticked", false), jbool(i, "on", false),
                jbool(i, "fresh", false), jbool(i, "link", false))})
        });
    }

    #[test]
    fn v_reply_line() {
        testkit::check("replyLine", |i| {
            let (text, tone) = reply_line(
                jbool(i, "ticked", false),
                jbool(i, "on", false),
                jbool(i, "paired", false),
                jbool(i, "waiting", false),
                jbool(i, "link", false),
                &jstr(i, "status"),
            );
            json!({"text": text, "tone": tone.name()})
        });
    }

    #[test]
    fn v_candidates() {
        use chatq_core::replystate::ReplyState;
        use chatq_core::time::{Flavour, stamp_utc};
        testkit::check("candidates", |i| {
            let rows: Vec<Value> = i["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let mut r = r.clone();
                    r["d"] = json!("ZGF0YQ");
                    r["expires"] = json!("2026-10-15T09:20:00.0000000Z");
                    r
                })
                .collect();
            let s = ReplyState::from_json(
                &json!({"pairCandidates": rows}),
                Flavour::Desktop,
                Zone::Local,
            )
            .expect("reads");
            let (id, until) = match i["pairing"].as_object() {
                Some(g) => (
                    g["id"].as_str().map(str::to_string),
                    g["expires"].as_str().and_then(parse_instant),
                ),
                None => (None, None),
            };
            let got = ops::candidates(id.as_deref(), until, Some(&s), clock());
            json!({"candidates": got.iter().map(|c| json!({
                "id": c.id, "label": c.label, "code": c.code,
                "at": c.at.map(stamp_utc)})).collect::<Vec<_>>()})
        });
    }

    // ---- the state, as the shell drives it

    fn form_json() -> Value {
        json!({
            "hasKey": false, "device": "", "deviceName": "", "devices": [],
            "allEvents": ["done", "failed", "question"], "events": ["done", "failed", "question"],
            "quiet": "5", "present": false, "live": true, "toast": true,
            "replyOn": false, "replyFresh": true, "trustJoin": false,
            "permit": false, "permitWait": 10, "ask": true,
            "full": true, "compose": true, "listen": false, "tunnel": "", "relay": "",
            "hasTopic": false, "hasToken": false, "server": "", "command": "",
            "commandLinks": false, "usage": true, "usageAt": "90", "reset": true,
            "tasks": true, "taskMin": "30",
            "quietHours": false, "from": "00:00", "to": "07:00",
            "urgent": ["failed"], "say": [], "sayEvents": ["done", "failed", "question", "test"]
        })
    }

    fn reply_json() -> Value {
        json!({"linkChannel": false, "phoneChannel": false, "paired": false, "pairId": null,
               "until": null, "trusted": false, "qr": false, "status": "not paired", "candidates": []})
    }

    fn read_ok(form: Value, reply: Value) -> Answer {
        Answer::good(json!({"form": form, "reply": reply}))
    }

    fn with(mut v: Value, k: &str, x: Value) -> Value {
        v[k] = x;
        v
    }

    /// A window past its first read, with these form and reply values.
    fn ready_with(form: Value, reply: Value) -> State {
        let mut s = State::new();
        s.focused = true;
        let fx = update(&mut s, Msg::Open, clock());
        assert!(matches!(fx[0], Effect::RunOp { op: Op::Read, .. }));
        update(
            &mut s,
            Msg::ReadDone {
                gen_: 1,
                answer: read_ok(form, reply),
            },
            clock(),
        );
        assert!(!s.reading_first);
        s
    }

    fn ready() -> State {
        ready_with(form_json(), reply_json())
    }

    fn at(s: i64) -> Instant {
        clock() + Duration::seconds(s)
    }

    fn run_ops(fx: &[Effect]) -> Vec<(Op, Value)> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::RunOp { op, input, .. } => Some((*op, input.0.clone())),
                _ => None,
            })
            .collect()
    }

    fn say(s: &State) -> (&str, Tone) {
        (s.status.text.as_str(), s.status.tone)
    }

    #[test]
    fn first_read_fills_the_form_and_focuses_the_key_box() {
        let mut s = State::new();
        s.focused = true;
        assert!(s.reading_first);
        assert!(!s.save_enabled());
        update(&mut s, Msg::Open, clock());
        let fx = update(
            &mut s,
            Msg::ReadDone {
                gen_: 1,
                answer: read_ok(form_json(), reply_json()),
            },
            clock(),
        );
        assert!(fx.contains(&Effect::Focus("KeyBox")));
        assert!(!s.dirty());
        assert_eq!(s.form.events.len(), 3);
        assert_eq!(s.status.text, "");
    }

    #[test]
    fn first_focus_rule_no_focus_when_a_key_is_saved() {
        let mut s = State::new();
        s.focused = true;
        update(&mut s, Msg::Open, clock());
        let fx = update(
            &mut s,
            Msg::ReadDone {
                gen_: 1,
                answer: read_ok(with(form_json(), "hasKey", json!(true)), reply_json()),
            },
            clock(),
        );
        assert!(!fx.iter().any(|e| matches!(e, Effect::Focus(_))));
    }

    #[test]
    fn sketch_shows_the_form_but_stays_reading() {
        let mut s = State::new();
        let w = Was::from_json(&with(form_json(), "quiet", json!("9")));
        update(&mut s, Msg::Sketch(Box::new(w)), clock());
        assert!(s.reading_first);
        assert_eq!(s.form.quiet, "9");
        assert!(!s.save_enabled());
        assert_eq!(say(&s).0, "reading the settings...");
    }

    #[test]
    fn read_generation_drops_stale() {
        let mut s = ready();
        // a job's end bumps the generation and asks for a read
        let fx = update(&mut s, Msg::Click(Button::Cancel), clock());
        assert_eq!(run_ops(&fx)[0].0, Op::Cancel);
        let fx = update(
            &mut s,
            Msg::OpDone(Op::Cancel, Answer::good(json!({"was": true}))),
            at(1),
        );
        assert!(matches!(
            fx[0],
            Effect::RunOp {
                op: Op::Read,
                gen_: 2,
                ..
            }
        ));
        // an answer of the old generation is dropped, the form stays
        s.form.quiet = "77".into();
        update(
            &mut s,
            Msg::ReadDone {
                gen_: 1,
                answer: read_ok(form_json(), reply_json()),
            },
            at(2),
        );
        assert_eq!(s.form.quiet, "77");
        // the current one lands
        update(
            &mut s,
            Msg::ReadDone {
                gen_: 2,
                answer: read_ok(form_json(), reply_json()),
            },
            at(3),
        );
        assert_eq!(s.form.quiet, "77", "a read after a job keeps the form");
    }

    #[test]
    fn one_read_in_flight_and_one_again() {
        let mut s = ready();
        let a = update(
            &mut s,
            Msg::Polled(Poll {
                wanted: true,
                ..Poll::default()
            }),
            at(1),
        );
        assert!(
            run_ops(&a).is_empty(),
            "the first poll only learns the signature"
        );
        let b = update(
            &mut s,
            Msg::Polled(Poll {
                wanted: false,
                ..Poll::default()
            }),
            at(2),
        );
        assert_eq!(run_ops(&b).len(), 1);
        let c = update(
            &mut s,
            Msg::Polled(Poll {
                wanted: true,
                ..Poll::default()
            }),
            at(3),
        );
        assert!(run_ops(&c).is_empty());
        assert!(s.read_again);
        let d = update(
            &mut s,
            Msg::ReadDone {
                gen_: 1,
                answer: read_ok(form_json(), reply_json()),
            },
            at(4),
        );
        assert_eq!(
            run_ops(&d).len(),
            1,
            "the read asked for meanwhile runs after it"
        );
    }

    #[test]
    fn a_failed_first_read_is_tried_again() {
        let mut s = State::new();
        update(&mut s, Msg::Open, clock());
        let fx = update(
            &mut s,
            Msg::ReadDone {
                gen_: 1,
                answer: Answer::failed("load", "the backend would not load"),
            },
            clock(),
        );
        assert!(!fx.contains(&Effect::TimerOff), "the timer runs on");
        assert!(s.reading_first);
        assert!(run_ops(&update(&mut s, Msg::Tick, at(2))).is_empty());
        let fx = update(&mut s, Msg::Tick, at(FIRST_RETRY_SECS));
        assert_eq!(run_ops(&fx).len(), 1, "the read starts again");
        update(
            &mut s,
            Msg::ReadDone {
                gen_: 1,
                answer: read_ok(form_json(), reply_json()),
            },
            at(FIRST_RETRY_SECS + 1),
        );
        assert!(!s.reading_first);
    }

    #[test]
    fn an_unreadable_replies_file_keeps_the_candidates_and_asks_a_read() {
        let mut s = ready();
        let cand = Cand {
            id: "c1".into(),
            label: "a phone".into(),
            code: "123 456".into(),
            at: None,
        };
        update(
            &mut s,
            Msg::Polled(Poll {
                candidates: vec![cand.clone()],
                ..Poll::default()
            }),
            at(1),
        );
        assert_eq!(s.reply_cands, vec![cand.clone()]);
        let fx = update(
            &mut s,
            Msg::Polled(Poll {
                replies_unreadable: true,
                ..Poll::default()
            }),
            at(2),
        );
        assert_eq!(s.reply_cands, vec![cand], "an unreadable file is not none");
        assert_eq!(run_ops(&fx).len(), 1, "the PowerShell read answers them");
    }

    #[test]
    fn state_debug_masks_secrets_and_command() {
        let mut s = ready();
        s.form.key = "0123456789abcdef0123456789abcdef".into();
        s.form.topic = "chatq-secret-topic".into();
        s.form.token = "tok-secret".into();
        s.form.command = "do-secret-thing".into();
        let d = format!("{s:?} {:?}", s.form);
        for x in [
            "0123456789abcdef",
            "secret-topic",
            "tok-secret",
            "do-secret-thing",
        ] {
            assert!(!d.contains(x), "{x} in Debug");
        }
        let fx = update(&mut s, Msg::Click(Button::Test), clock());
        let d = format!("{fx:?}");
        assert!(!d.contains("tok-secret") && !d.contains("do-secret-thing"));
    }

    #[test]
    fn debug_masks_the_saved_command_and_the_qr() {
        // the saved command arrives in a read answer, and so in Was, Answer,
        // Msg::ReadDone and Msg::Sketch
        let f = with(form_json(), "command", json!("curl token=saved-secret"));
        let ans = read_ok(f.clone(), reply_json());
        let s = ready_with(f, reply_json());
        assert_eq!(s.was.command, "curl token=saved-secret");
        let sketch = Msg::Sketch(Box::new(s.was.clone()));
        let done = Msg::ReadDone {
            gen_: 1,
            answer: ans.clone(),
        };
        let op = Msg::OpDone(Op::Read, ans);
        let qr = Qr {
            version: 3,
            size: 29,
            rows: vec!["#qr-row-secret".into()],
            until: None,
        };
        let d = format!("{s:?} {:?} {sketch:?} {done:?} {op:?} {qr:?}", s.was);
        for x in ["saved-secret", "qr-row-secret"] {
            assert!(!d.contains(x), "{x} in Debug");
        }
    }

    #[test]
    fn ghosts_follow_saved_flags() {
        let mut s = ready_with(
            with(
                with(form_json(), "hasKey", json!(true)),
                "hasTopic",
                json!(true),
            ),
            reply_json(),
        );
        assert_eq!(s.key_ghost().0, "saved - paste to replace");
        assert_eq!(s.topic_ghost().0, "saved - paste to replace");
        assert_eq!(s.token_ghost().0, "none");
        assert!(s.key_ghost().1);
        s.form.key = "x".into();
        assert!(!s.key_ghost().1);
    }

    #[test]
    fn key_link_opens_join_site() {
        let mut s = ready();
        let fx = update(&mut s, Msg::Click(Button::Link), clock());
        assert_eq!(fx, vec![Effect::OpenUrl(JOIN_SITE)]);
    }

    #[test]
    fn a_pasted_url_gives_the_key_and_the_device_and_looks_up() {
        let mut s = ready();
        let key = "0123456789abcdef0123456789abcdef";
        let url = format!(
            "https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?apikey={key}&deviceId=aaaa1111"
        );
        let fx = update(&mut s, Msg::Text(Field::Key, Typed(url)), clock());
        assert_eq!(s.form.key, key);
        assert!(fx.contains(&Effect::SetField("KeyBox", Typed(key.into()))));
        assert_eq!(run_ops(&fx)[0].0, Op::Devices);
        assert_eq!(say(&s).0, "took the key out of the URL you pasted");
        assert_eq!(s.devices.want, "aaaa1111");
    }

    #[test]
    fn find_without_a_key_asks_for_one() {
        let mut s = ready();
        let fx = update(&mut s, Msg::Click(Button::Find), clock());
        assert!(fx.contains(&Effect::Focus("KeyBox")));
        assert_eq!(s.device_note.tone, Tone::Warn);
        assert!(run_ops(&fx).is_empty());
    }

    #[test]
    fn lookup_answers_and_stale_key_is_dropped() {
        let mut s = ready();
        let key = "0123456789abcdef0123456789abcdef";
        update(&mut s, Msg::Text(Field::Key, Typed(key.into())), clock());
        assert!(!s.find_enabled());
        // the key changes while it runs: the answer is the old key's
        update(&mut s, Msg::Text(Field::Key, Typed("abc".into())), at(1));
        let fx = update(
            &mut s,
            Msg::OpDone(
                Op::Devices,
                Answer::good(
                    json!({"devices": [{"id":"aaaa1111","name":"Pixel 8","model":"Pixel 8","type":"phone"}]}),
                ),
            ),
            at(2),
        );
        assert!(run_ops(&fx).is_empty());
        assert!(
            s.devices.rows.iter().all(Row::is_group),
            "only Join's groups"
        );
        assert!(s.find_enabled());
    }

    #[test]
    fn lookup_finds_devices_and_says_so() {
        let mut s = ready();
        let key = "0123456789abcdef0123456789abcdef";
        update(&mut s, Msg::Text(Field::Key, Typed(key.into())), clock());
        update(
            &mut s,
            Msg::OpDone(
                Op::Devices,
                Answer::good(
                    json!({"devices": [{"id":"aaaa1111","name":"Pixel 8","model":"Pixel 8","type":"phone"}]}),
                ),
            ),
            at(2),
        );
        assert_eq!(
            s.device_note,
            Note::new("Found 1 device. Send test, then Save.", Tone::Ok)
        );
        assert_eq!(s.devices.ticks.len(), 1, "the only real device is ticked");
    }

    #[test]
    fn device_note_words() {
        let mut s = ready();
        let key = "0123456789abcdef0123456789abcdef";
        update(&mut s, Msg::Text(Field::Key, Typed(key.into())), clock());
        update(
            &mut s,
            Msg::OpDone(
                Op::Devices,
                Answer::failed("join-unreachable", "could not reach Join: boom"),
            ),
            at(2),
        );
        assert_eq!(s.device_note.tone, Tone::Warn);
        assert!(s.device_note.text.contains("boom"));
    }

    #[test]
    fn lookup_backstop_kills_the_helper() {
        let mut s = ready();
        let key = "0123456789abcdef0123456789abcdef";
        update(&mut s, Msg::Text(Field::Key, Typed(key.into())), clock());
        let fx = update(&mut s, Msg::Tick, at(41));
        assert!(fx.contains(&Effect::KillOp(Op::Devices)));
        assert!(s.find_enabled());
    }

    /// The "At this PC" box writes what the typed minutes and the tick wrote:
    /// for every choice, over each saved state, the whole input of the Save is
    /// the one those two controls gave. Get-ChatqPhoneSetupChangeSet reads
    /// `quiet` and `present` from it and writes each only where it differs
    /// from `was`, so config.json is written as it was.
    #[test]
    fn at_this_pc_saves_what_the_box_and_the_tick_saved() {
        for (has_key, quiet, present) in [
            (true, "5", false),
            (true, "5", true),
            (true, "7", false),
            (true, "0", true),
            (false, "5", false),
        ] {
            let read = || {
                let mut form = with(form_json(), "hasKey", json!(has_key));
                form = with(form, "quiet", json!(quiet));
                ready_with(with(form, "present", json!(present)), reply_json())
            };
            for choice in read().at_pc_choices() {
                // as it was: the tick set, and the minutes typed in their box
                let mut was = read();
                was.form.present = choice.is_none();
                if let Some(min) = &choice {
                    was.form.quiet = min.clone();
                }
                let mut now = read();
                update(&mut now, Msg::AtPc(choice.clone()), clock());
                let at = format!("{has_key} {quiet} {present} {choice:?}");
                assert_eq!(
                    now.save_input(false, false),
                    was.save_input(false, false),
                    "{at}"
                );
                assert_eq!(now.save_enabled(), was.save_enabled(), "{at}");
                assert_eq!(now.at_pc(), choice, "{at}");
            }
            // a number picked and left for `send` writes no quietMinutes
            let mut s = read();
            update(&mut s, Msg::AtPc(Some("30".into())), clock());
            update(&mut s, Msg::AtPc(None), clock());
            assert_eq!(s.save_input(false, false)["form"]["quiet"], quiet);
        }
    }

    /// The box offers the set times, and a saved one of another number in its
    /// place among them.
    #[test]
    fn at_this_pc_offers_the_saved_number_too() {
        let choices = |quiet: &str| {
            let form = with(form_json(), "quiet", json!(quiet));
            let all = ready_with(form, reply_json()).at_pc_choices();
            all.into_iter()
                .map(|c| c.unwrap_or_else(|| "send".into()))
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(choices("5"), "send 1 5 10 15 30");
        assert_eq!(choices("7"), "send 1 5 7 10 15 30");
        assert_eq!(choices("0"), "send 0 1 5 10 15 30");
        assert_eq!(choices("45"), "send 1 5 10 15 30 45");
    }

    #[test]
    fn save_enabled_rule() {
        let mut s = ready();
        assert!(!s.save_enabled());
        update(&mut s, Msg::AtPc(Some("9".into())), clock());
        assert!(s.save_enabled());
        // back to `send`, which a first setup starts with
        update(&mut s, Msg::AtPc(None), clock());
        assert!(!s.save_enabled());
        update(&mut s, Msg::AtPc(Some("5".into())), clock());
        assert!(s.save_enabled());
        update(&mut s, Msg::Click(Button::Save), clock());
        assert!(!s.save_enabled(), "a job runs");
    }

    #[test]
    fn ctrl_s_not_gated() {
        let mut s = ready();
        update(&mut s, Msg::AtPc(Some("5".into())), clock());
        assert!(s.save_enabled());
        let fx = update(&mut s, Msg::Key(Key::CtrlS), clock());
        assert_eq!(run_ops(&fx)[0].0, Op::Save);
        // nothing to save: answered here, no helper
        let mut c = ready();
        let fx = update(&mut c, Msg::Key(Key::CtrlS), clock());
        assert!(run_ops(&fx).is_empty());
        assert_eq!(say(&c), ("nothing to save", Tone::Dim));
    }

    #[test]
    fn save_input_carries_the_form_and_was() {
        let mut s = ready();
        update(&mut s, Msg::Text(Field::Topic, Typed("tp".into())), clock());
        let fx = update(&mut s, Msg::Click(Button::Save), clock());
        let (op, input) = &run_ops(&fx)[0];
        assert_eq!(*op, Op::Save);
        assert_eq!(input["form"]["topic"], "tp");
        assert_eq!(
            input["form"]["events"],
            json!(["done", "failed", "question"])
        );
        assert_eq!(input["was"]["quiet"], "5");
        assert_eq!(input["pair"], false);
    }

    /// permit.chats is on until cleared, and rides the save as `permitChats`,
    /// in the form and in the baseline (native/SPEC.md 5.5.9).
    #[test]
    fn save_input_carries_permit_chats() {
        let mut s = ready();
        assert!(s.was.permit_chats && s.form.permit_chats);
        assert!(!Was::from_json(&json!({"permitChats": false})).permit_chats);
        update(&mut s, Msg::Flag(Flag::PermitChats, false), clock());
        assert!(s.save_enabled());
        let fx = update(&mut s, Msg::Click(Button::Save), clock());
        let (_, input) = &run_ops(&fx)[0];
        assert_eq!(input["form"]["permitChats"], false);
        assert_eq!(input["was"]["permitChats"], true);
    }

    /// VS Code tasks' alerts ride the save as `tasks` and `taskMin`, in the
    /// form and in the baseline the change set compares with.
    #[test]
    fn save_input_carries_tasks_and_task_min() {
        let mut s = ready();
        assert!(s.form.tasks);
        assert_eq!(s.form.task_min, "30");
        update(&mut s, Msg::Flag(Flag::Tasks, false), clock());
        update(
            &mut s,
            Msg::Text(Field::TaskMin, Typed("90".into())),
            clock(),
        );
        assert!(!s.task_min_enabled());
        let fx = update(&mut s, Msg::Click(Button::Save), clock());
        let (op, input) = &run_ops(&fx)[0];
        assert_eq!(*op, Op::Save);
        assert_eq!(input["form"]["tasks"], false);
        assert_eq!(input["form"]["taskMin"], "90");
        assert_eq!(input["was"]["tasks"], true);
        assert_eq!(input["was"]["taskMin"], "30");
    }

    fn with_usage_at(text: &str) -> State {
        ready_with(with(form_json(), "usageAt", json!(text)), reply_json())
    }

    #[test]
    fn usage_boxes_split_the_text() {
        let boxes = |t: &str| {
            Form {
                usage_at: t.into(),
                ..Form::default()
            }
            .usage_boxes()
        };
        assert_eq!(boxes(""), [""]);
        assert_eq!(boxes("90"), ["90"]);
        assert_eq!(boxes("75, 90"), ["75", "90"]);
        assert_eq!(boxes(" 75 ,90,95"), ["75", "90", "95"]);
        // empty parts stay boxes; a fourth part has no box
        assert_eq!(boxes("75, , 90"), ["75", "", "90"]);
        assert_eq!(boxes("90, "), ["90", ""]);
        assert_eq!(boxes("1,2,3,4"), ["1", "2", "3"]);
    }

    #[test]
    fn a_box_edit_keeps_the_others_and_drops_commas() {
        let mut s = with_usage_at("75, 90");
        update(
            &mut s,
            Msg::Text(Field::UsageAt(1), Typed("95".into())),
            clock(),
        );
        assert_eq!(s.form.usage_at, "75, 95");
        update(
            &mut s,
            Msg::Text(Field::UsageAt(0), Typed("6".into())),
            clock(),
        );
        assert_eq!(s.form.usage_at, "6, 95");
        // a comma typed in a box does not split it into two
        update(
            &mut s,
            Msg::Text(Field::UsageAt(0), Typed("6,5".into())),
            clock(),
        );
        assert_eq!(s.form.usage_at, "65, 95");
        assert_eq!(s.form.usage_boxes().len(), 2);
        // a box that is not there yet is made, the ones before it kept
        let mut one = with_usage_at("90");
        update(
            &mut one,
            Msg::Text(Field::UsageAt(2), Typed("50".into())),
            clock(),
        );
        assert_eq!(one.form.usage_at, "90, , 50");
    }

    #[test]
    fn add_stops_at_three_and_focuses_the_new_box() {
        let mut s = ready();
        let fx = update(&mut s, Msg::Click(Button::UsageAdd), clock());
        assert_eq!(s.form.usage_boxes(), ["90", ""]);
        assert!(fx.contains(&Effect::Focus("UsageAt2Box")));
        let fx = update(&mut s, Msg::Click(Button::UsageAdd), clock());
        assert_eq!(s.form.usage_boxes(), ["90", "", ""]);
        assert!(fx.contains(&Effect::Focus("UsageAt3Box")));
        // a fourth is not made
        let fx = update(&mut s, Msg::Click(Button::UsageAdd), clock());
        assert_eq!(s.form.usage_boxes().len(), 3);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Focus(_))));
        // an unticked row does nothing
        let mut off = ready();
        update(&mut off, Msg::Flag(Flag::Usage, false), clock());
        update(&mut off, Msg::Click(Button::UsageAdd), clock());
        assert_eq!(off.form.usage_boxes(), ["90"]);
    }

    #[test]
    fn an_empty_added_box_is_no_unsaved_change() {
        let mut s = ready();
        assert!(!s.tab_dirty(Tab::Alerts));
        let before = s.snapshot();
        update(&mut s, Msg::Click(Button::UsageAdd), clock());
        assert_eq!(s.form.usage_at, "90, ");
        assert!(!s.tab_dirty(Tab::Alerts), "a + alone is not a change");
        assert_eq!(s.snapshot(), before);
        // typing into it is one
        update(
            &mut s,
            Msg::Text(Field::UsageAt(1), Typed("75".into())),
            clock(),
        );
        assert!(s.tab_dirty(Tab::Alerts));
    }

    #[test]
    fn drop_keeps_one_and_focuses_the_box_before() {
        let mut s = with_usage_at("60, 75, 90");
        let fx = update(&mut s, Msg::Click(Button::UsageDrop(2)), clock());
        assert_eq!(s.form.usage_at, "60, 75");
        assert!(fx.contains(&Effect::Focus("UsageAt2Box")));
        let fx = update(&mut s, Msg::Click(Button::UsageDrop(1)), clock());
        assert_eq!(s.form.usage_at, "60");
        assert!(fx.contains(&Effect::Focus("UsageAtBox")));
        // the last box has no x
        let fx = update(&mut s, Msg::Click(Button::UsageDrop(0)), clock());
        assert_eq!(s.form.usage_at, "60");
        assert!(!fx.iter().any(|e| matches!(e, Effect::Focus(_))));
        // the first of two goes, the one left takes the first box, and the
        // keys go to it
        let mut two = with_usage_at("75, 90");
        let fx = update(&mut two, Msg::Click(Button::UsageDrop(0)), clock());
        assert_eq!(two.form.usage_at, "90");
        assert!(fx.contains(&Effect::Focus("UsageAtBox")));
        // an x past the boxes does nothing
        let mut past = with_usage_at("75, 90");
        update(&mut past, Msg::Click(Button::UsageDrop(2)), clock());
        assert_eq!(past.form.usage_at, "75, 90");
    }

    #[test]
    fn bad_usage_names_the_first_bad_box() {
        let named = |text: &str| {
            Form {
                usage_at: text.into(),
                ..Form::default()
            }
            .usage_box_refused()
        };
        assert_eq!(named("90"), "UsageAtBox");
        assert_eq!(named("75, x"), "UsageAt2Box");
        assert_eq!(named("75, 90, 100"), "UsageAt3Box");
        assert_eq!(named("0, 90, x"), "UsageAtBox");
        assert_eq!(named("x, 90"), "UsageAtBox");
        // an empty box is no fault while another has text
        assert_eq!(named("75, , 120"), "UsageAt3Box");
        assert_eq!(named(", "), "UsageAtBox");
        // the refused Save focuses it, on its tab
        let mut s = with_usage_at("75, 90");
        update(
            &mut s,
            Msg::Text(Field::UsageAt(1), Typed("9x".into())),
            clock(),
        );
        update(&mut s, Msg::Click(Button::Save), clock());
        let fx = update(
            &mut s,
            Msg::OpDone(Op::Save, Answer::failed("bad-usage", "no")),
            at(1),
        );
        assert!(fx.contains(&Effect::Focus("UsageAt2Box")));
        assert_eq!(s.tab_dot(Tab::Alerts), Dot::Error);
    }

    #[test]
    fn save_result_words() {
        let mut s = ready();
        update(&mut s, Msg::AtPc(Some("5".into())), clock());
        update(&mut s, Msg::Click(Button::Save), clock());
        let ans = Answer::good(json!({"nothing": false, "warn": null,
            "read": {"form": with(form_json(), "present", json!(true)), "reply": reply_json()},
            "next": {"pair": false, "ask": null, "askHeld": false}}));
        update(&mut s, Msg::OpDone(Op::Save, ans), at(30));
        assert_eq!(s.status.tone, Tone::Ok);
        assert!(s.status.text.starts_with("saved "), "{}", s.status.text);
        assert!(!s.dirty());
    }
}
