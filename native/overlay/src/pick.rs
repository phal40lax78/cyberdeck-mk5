// The line picker, docs/skin-pack.md section 6's fourth piece: the
// prototype's skEmit, skPump, pickLine and slotVals (the private prototype,
// kept local), ported for the events events.rs reads from the snapshot.
//
// Pacing (Engine::emit, as skEmit): each event's rank is its bank `pri`
// (P1 to P4, else SYS); muted, a P1 is held and the rest dropped; chatter
// off drops P3 and P4; no hour of the day is quiet (the prototype's 23:00
// to 08:00 is gone: the lines make no sound); then the PACE table's dice,
// global and per-chat cooldowns and day caps, the dice and the caps halved on a backoff day; the same COAL event
// still waiting within 45 s takes the new one's count. Engine::pump, as
// skPump: a P3 or P4 waiting over 60 s and a P2 over 10 minutes are old
// news; the most urgent goes first; a P1 takes the place of small talk on
// show, anything else waits for the slot; below P1 and SYS a line needs
// 45 s since the last one ended, room under the CAPS hour and day caps,
// and is not the event just said (a re-nag is); a P1 or SYS needs 400 ms.
// The prototype ran a sim clock beside the real one; with one clock its
// real-time 1.5 s and 2.5 s gaps sit inside the 45 s. The user's own
// doing (a poke, a drag: Ev.user) skips the 45 s; a forced event (three
// quick pokes, the disguise off: Ev.force) passes the gates but its day
// cap and takes the place of small talk on show; a demo's (Ev.demo) passes
// the day cap too and counts toward none. Small talk only into
// silence: not muted, chatter not off, 45 s after the
// last line, 10 minutes after a P1, 3 after a P2, under the caps, at the
// chatter's gap.
//
// The words (pick_line, as pickLine): the event's pool in the mode
// (`killer`), or its `extra` pool by label - COALESCED for a count, RE-NAG
// for a re-nag; a shuffle bag per event, mode and pool, so every line
// plays once before any repeats, skipping a line said lately (the last 30,
// or in 48 hours) and one that opens with the label just said; a line
// whose slots do not all fill is out of the draw, and one longer than
// maxChars - 5 filled is out while a shorter one is in (else trim2 and the
// maxChars cut). The mood is the event's, else the moodmap's section, then
// moodFor.
//
// Deterministic: the time comes in (At), the dice are a seeded SplitMix64
// (Rng), the dice drawn in the prototype's order. What lasts - bags,
// what was said, cooldowns, day counts, backoff, mute, the last line's
// marks - is data/skin-state.json (State::to_json, State::of), kept apart
// from overlay-state.json. native/vectors/skin-pick.json pins it with
// synthetic banks; the tests below run it.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{NaiveDateTime, Timelike};
use regex::Regex;
use serde_json::{Value, json};

use crate::clock::Wall;
use crate::events::{COAL, Ev, Look, MIN, token_slots};
use crate::mood::Phrases;
use crate::skin::{Mood, Skin};
use crate::{selflog, ui};

const H: i64 = 60 * MIN;
/// Before anything: far enough back that no gap is still open.
const NEVER: i64 = -1_000_000_000_000_000;
/// A P1 held until what it is about moves on: shown this long at most.
const HELD_MS: i64 = 12 * H;

/// A line's rank: P1 urgent, SYS the engine's own, then P2 to P4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pri {
    P1,
    Sys,
    P2,
    P3,
    P4,
}

impl Pri {
    pub fn parse(s: &str) -> Pri {
        match s {
            "P1" => Pri::P1,
            "P2" => Pri::P2,
            "P3" => Pri::P3,
            "P4" => Pri::P4,
            _ => Pri::Sys,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Pri::P1 => "P1",
            Pri::Sys => "SYS",
            Pri::P2 => "P2",
            Pri::P3 => "P3",
            Pri::P4 => "P4",
        }
    }

    fn small(self) -> bool {
        matches!(self, Pri::P3 | Pri::P4)
    }
}

/// PACE: an event's global and per-chat cooldowns (ms), its dice and its
/// day cap (0 none).
struct Pace {
    g: i64,
    c: i64,
    p: Option<f64>,
    day: u32,
}

fn pace(id: &str) -> Pace {
    let (g, c, p, day) = match id {
        "start" => (10 * MIN, 3 * MIN, Some(0.35), 0),
        "m5" => (0, 0, Some(0.3), 0),
        "m20" => (0, 0, Some(0.6), 0),
        "done" => (2 * MIN, 0, None, 0),
        // six a day, 45 min apart: three were all spent in a few short
        // breaks, often away from the screen (user call)
        "allidle" => (45 * MIN, 0, None, 6),
        "queue" => (5 * MIN, 0, Some(0.5), 0),
        "o529" => (15 * MIN, 0, None, 0),
        "drag" => (10 * MIN, 0, None, 4),
        "back" => (0, 0, None, 2),
        "unmask" => (0, 0, None, 4),
        _ => (0, 0, None, 0),
    };
    Pace { g, c, p, day }
}

/// How much he talks: CAPS by level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chatter {
    Normal,
    Low,
    Off,
}

impl Chatter {
    pub fn parse(s: &str) -> Chatter {
        match s {
            "low" => Chatter::Low,
            "off" => Chatter::Off,
            _ => Chatter::Normal,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Chatter::Normal => "normal",
            Chatter::Low => "low",
            Chatter::Off => "off",
        }
    }
}

/// CAPS: P3 and P4 an hour, P4 an hour, P4 a day, the dice factor, and the
/// minutes between small talks.
struct Caps {
    a: f64,
    b: f64,
    d: f64,
    p3: f64,
    gap: (f64, f64),
}

fn caps(c: Chatter) -> Caps {
    match c {
        Chatter::Normal => Caps {
            a: 8.0,
            b: 3.0,
            d: 20.0,
            p3: 1.0,
            gap: (12.0, 25.0),
        },
        Chatter::Low => Caps {
            a: 4.0,
            b: 1.0,
            d: 6.0,
            p3: 0.5,
            gap: (40.0, 70.0),
        },
        Chatter::Off => Caps {
            a: 0.0,
            b: 0.0,
            d: 0.0,
            p3: 0.0,
            gap: (1e9, 1e9),
        },
    }
}

/// SplitMix64: the dice, seeded, so a test knows them.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Math.random: [0, 1), 53 bits.
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// floor(random * n)
    fn below(&mut self, n: usize) -> usize {
        ((self.f64() * n as f64) as usize).min(n.saturating_sub(1))
    }

    /// The prototype's shuffle: Fisher-Yates from the end.
    fn shuffle<T>(&mut self, a: &mut [T]) {
        for i in (1..a.len()).rev() {
            let j = self.below(i + 1);
            a.swap(i, j);
        }
    }
}

/// The time: epoch ms, and the wall clock it reads as (the morning, the
/// day, {time}).
#[derive(Clone, Copy)]
pub struct At<'a> {
    pub ms: i64,
    pub wall: Wall<'a>,
}

impl At<'_> {
    fn local(&self, ms: i64) -> NaiveDateTime {
        (self.wall)(ms)
    }

    fn day(&self, ms: i64) -> String {
        self.local(ms).format("%Y-%m-%d").to_string()
    }

    fn today(&self) -> String {
        self.day(self.ms)
    }

    fn hour(&self) -> u32 {
        self.local(self.ms).hour()
    }

    /// Past 23:30: the late line's half hour.
    fn late(&self) -> bool {
        let t = self.local(self.ms);
        t.hour() == 23 && t.minute() >= 30
    }

    fn hhmm(&self, ms: i64) -> String {
        self.local(ms).format("%H:%M").to_string()
    }

    /// From 08:00: the morning line's day has begun.
    fn morning(&self) -> bool {
        self.hour() >= 8
    }
}

/// A line said, as recentLine and the caps count them: its template.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    pub id: String,
    pub pri: Pri,
    pub at: i64,
}

/// What lasts between starts: data/skin-state.json.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// the shuffle bags, by event/mode and pool (+c coalesced, +r re-nag)
    pub bags: BTreeMap<String, Vec<String>>,
    /// the last 400 lines said
    pub hist: Vec<Said>,
    /// cooldowns: an event's, or event#chat's, last line
    pub cool: BTreeMap<String, i64>,
    /// day caps: event@day, lines
    pub day_n: BTreeMap<String, u32>,
    /// three dismissals in 10 minutes halve P3 and P4 for the day
    pub backoff_day: String,
    pub dismissals: Vec<i64>,
    pub mute_until: i64,
    /// P1 events that came while muted: their ids
    pub held: Vec<String>,
    pub last_ev: String,
    pub last_label: String,
    pub last_topic: String,
    pub last_end: i64,
    pub last_p1: i64,
    pub last_p2: i64,
    pub next_talk: i64,
    pub chatter: Chatter,
    pub mode: String,
    /// the day the morning line was asked for, and the night (its
    /// evening's day) the late one was
    pub day_morn: String,
    pub day_late: String,
}

impl Default for State {
    fn default() -> State {
        State {
            bags: BTreeMap::new(),
            hist: Vec::new(),
            cool: BTreeMap::new(),
            day_n: BTreeMap::new(),
            backoff_day: String::new(),
            dismissals: Vec::new(),
            mute_until: 0,
            held: Vec::new(),
            last_ev: String::new(),
            last_label: String::new(),
            last_topic: String::new(),
            last_end: NEVER,
            last_p1: NEVER,
            last_p2: NEVER,
            next_talk: 0,
            chatter: Chatter::Normal,
            mode: "killer".into(),
            day_morn: String::new(),
            day_late: String::new(),
        }
    }
}

fn strs(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect()
}

impl State {
    /// skin-state.json's body. Cooldowns an hour old, day counts of
    /// other days and dismissals 10 minutes old are left out: nothing
    /// reads them again.
    pub fn to_json(&self, now: i64, today: &str) -> Value {
        let cool: BTreeMap<&String, i64> = self
            .cool
            .iter()
            .filter(|(_, at)| now - **at < H)
            .map(|(k, at)| (k, *at))
            .collect();
        let day_n: BTreeMap<&String, u32> = self
            .day_n
            .iter()
            .filter(|(k, _)| k.ends_with(&format!("@{today}")))
            .map(|(k, n)| (k, *n))
            .collect();
        let dismissals: Vec<i64> = self
            .dismissals
            .iter()
            .copied()
            .filter(|t| now - t < 10 * MIN)
            .collect();
        json!({
            "schema": 1,
            "bags": self.bags,
            "hist": self.hist.iter().map(|x| json!({ "text": x.text, "id": x.id, "pri": x.pri.as_str(), "at": x.at })).collect::<Vec<_>>(),
            "cool": cool,
            "dayN": day_n,
            "backoffDay": self.backoff_day,
            "dismissals": dismissals,
            "muteUntil": self.mute_until,
            "held": self.held,
            "lastEv": self.last_ev,
            "lastLabel": self.last_label,
            "lastTopic": self.last_topic,
            "lastEnd": self.last_end,
            "lastP1": self.last_p1,
            "lastP2": self.last_p2,
            "nextTalk": self.next_talk,
            "chatter": self.chatter.as_str(),
            "mode": self.mode,
            "dayMorn": self.day_morn,
            "dayLate": self.day_late,
        })
    }

    /// skin-state.json read back; what is missing or not its shape is the
    /// default's. Times are held to NEVER..-NEVER, so `now - t` cannot
    /// overflow on a hand-edited file, and `hist` to its last 400.
    pub fn of(v: &Value) -> State {
        let d = State::default();
        let t = |x: i64| x.clamp(NEVER, -NEVER);
        let int = |k: &str, d: i64| v.get(k).and_then(Value::as_i64).map_or(d, t);
        let text = |k: &str, d: &str| v.get(k).and_then(Value::as_str).unwrap_or(d).to_string();
        let map = |k: &str| {
            v.get(k)
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(k, x)| x.as_i64().map(|n| (k.clone(), t(n))))
                .collect::<BTreeMap<String, i64>>()
        };
        let mut hist: Vec<Said> = v
            .get("hist")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|x| {
                Some(Said {
                    text: x.get("text")?.as_str()?.to_string(),
                    id: x
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    pri: Pri::parse(x.get("pri").and_then(Value::as_str).unwrap_or("")),
                    at: t(x.get("at")?.as_i64()?),
                })
            })
            .collect();
        hist.drain(..hist.len().saturating_sub(400));
        State {
            bags: v
                .get("bags")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .map(|(k, x)| (k.clone(), strs(Some(x))))
                .collect(),
            hist,
            cool: map("cool"),
            day_n: map("dayN")
                .into_iter()
                .map(|(k, n)| (k, n.clamp(0, u32::MAX as i64) as u32))
                .collect(),
            backoff_day: text("backoffDay", ""),
            dismissals: v
                .get("dismissals")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .map(t)
                .collect(),
            mute_until: int("muteUntil", d.mute_until),
            held: strs(v.get("held")),
            last_ev: text("lastEv", ""),
            last_label: text("lastLabel", ""),
            last_topic: text("lastTopic", ""),
            last_end: int("lastEnd", d.last_end),
            last_p1: int("lastP1", d.last_p1),
            last_p2: int("lastP2", d.last_p2),
            next_talk: int("nextTalk", d.next_talk),
            chatter: Chatter::parse(&text("chatter", "normal")),
            mode: text("mode", "killer"),
            day_morn: text("dayMorn", ""),
            day_late: text("dayLate", ""),
        }
    }

    /// skin-state.json from the data folder: none is the default, quietly;
    /// one that does not parse is the default and one self-log line.
    pub fn read(path: &Path) -> State {
        let Ok(b) = std::fs::read(path) else {
            return State::default();
        };
        match serde_json::from_slice::<Value>(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)) {
            Ok(v) if v.is_object() => State::of(&v),
            _ => {
                selflog::line("skin-state.json: not JSON; the lines start afresh");
                State::default()
            }
        }
    }
}

/// The skin's words as the picker reads them.
pub struct Words<'a> {
    pub bank: &'a Value,
    /// manifest.maxChars
    pub max: usize,
    pub sections: &'a BTreeMap<String, Mood>,
    pub phrases: &'a Phrases,
}

impl<'a> Words<'a> {
    pub fn of(skin: &'a Skin, phrases: &'a Phrases) -> Words<'a> {
        Words {
            bank: skin.bank.value(),
            max: skin.manifest.max_chars as usize,
            sections: &skin.moodmap.sections,
            phrases,
        }
    }

    /// The bank's event `id`. A pack from before `restart` had an id of its
    /// own says its `crash` lines for one, as it did then.
    fn event(&self, id: &str) -> Option<&'a Value> {
        let events = self.bank.get("events")?.as_array()?;
        let find = |id: &str| {
            events
                .iter()
                .find(|e| e.get("id").and_then(Value::as_str) == Some(id))
        };
        find(id).or_else(|| (id == "restart").then(|| find("crash")).flatten())
    }
}

/// A line to say: its words and mood, how long it shows and the mood
/// holds, and what ends a P1 early - its chat's state changing, or the
/// reload ask going.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: &'static str,
    pub text: String,
    pub mood: Mood,
    pub pri: Pri,
    pub show_ms: i64,
    pub hold_ms: i64,
    /// a P1's chat: its key and status as it was said
    pub chat: Option<(String, String)>,
    /// a P1 about the reload ask
    pub reload: bool,
}

impl Line {
    /// A P1 is done with once what it is about has moved on (endIf).
    pub fn moved_on(&self, look: &Look) -> bool {
        if self.pri != Pri::P1 {
            return false;
        }
        if self.reload {
            return look.reloads == 0;
        }
        self.chat.as_ref().is_some_and(|(k, st)| {
            look.rows
                .iter()
                .find(|r| &r.key == k)
                .is_none_or(|r| &r.status != st)
        })
    }
}

#[derive(Clone, Debug)]
struct Pend {
    ev: Ev,
    pri: Pri,
    at: i64,
}

/// labelOf: a line's opening label ("Status:", "Note."), lower case.
pub fn label_of(t: &str) -> String {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([A-Z][A-Za-z']+(?: [A-Za-z']+)?)[.:!]").unwrap())
        .captures(t)
        .map_or(String::new(), |c| c[1].to_lowercase())
}

/// A line that opens with the label just said. The prototype compares
/// labels even when both are none, which kept every unlabelled line out of
/// the first pick after an unlabelled one; here none is no label.
fn same_label(t: &str, last: &str) -> bool {
    let l = label_of(t);
    !l.is_empty() && l == last
}

/// trim2: a line of at most `max` chars - cut after its second sentence,
/// else its first, else hard with an ellipsis.
pub fn trim2(s: &str, max: usize) -> String {
    let n = |x: &str| x.chars().count();
    if n(s) <= max {
        return s.to_string();
    }
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"[.!?]\s+").unwrap());
    let mut parts = Vec::new();
    let mut from = 0;
    for m in re.find_iter(s) {
        let end = m.start() + 1;
        parts.push(&s[from..end]);
        from = m.end();
    }
    parts.push(&s[from..]);
    let mut o = parts.iter().take(2).copied().collect::<Vec<_>>().join(" ");
    if n(&o) > max {
        o = parts[0].to_string();
    }
    if n(&o) > max {
        o = o.chars().take(max - 1).collect::<String>() + "\u{2026}";
    }
    o
}

/// A slot's value cut to 24 chars.
fn cut24(s: &str) -> String {
    if s.chars().count() > 24 {
        s.chars().take(23).collect::<String>() + "\u{2026}"
    } else {
        s.to_string()
    }
}

/// The slot key of the chat's title uncut (Engine::slots).
const WHOLE: &str = "chat!";

/// The line said for template `t`, filled `f` with the title cut to 24
/// (the pick, its fit and trim2 go by that): a fit line with the title
/// whole instead (2026-11-09: a long title came cut in a chat-done line).
/// Its turns stay whole here: the speech box cuts one past `max` onto more
/// boxes where it pages them (speech::Speech::boxed), and the side card,
/// which shows every turn at once, wraps it by width alone (2026-12-04: a
/// cut made here came out on the card as a turn's gap inside a sentence).
fn said(t: &str, f: &str, vals: &BTreeMap<&'static str, String>, max: usize) -> String {
    let cut = trim2(f, max);
    if cut != f {
        return cut;
    }
    let mut v = vals.clone();
    if let Some(w) = vals.get(WHOLE) {
        v.insert("chat", w.clone());
    }
    fill(t, &v).unwrap_or(cut)
}

/// The picker: what lasts (State), the events waiting their turn, the
/// dice. `dirty` once the state changed since it was last written.
pub struct Engine {
    pub st: State,
    pend: Vec<Pend>,
    rng: Rng,
    start: i64,
    pub dirty: bool,
}

impl Engine {
    /// The state read back, the dice seeded, `start` the session's start
    /// ({minutes} with no chat). The first small talk waits a gap from it.
    pub fn new(st: State, seed: u64, start: i64) -> Engine {
        let mut e = Engine {
            st,
            pend: Vec::new(),
            rng: Rng::new(seed),
            start,
            dirty: false,
        };
        let g = caps(e.st.chatter).gap;
        e.st.next_talk = e.st.next_talk.max(start + (g.0 * MIN as f64) as i64);
        e
    }

    fn muted(&self, now: i64) -> bool {
        now < self.st.mute_until
    }

    /// The backoff day's halving.
    fn bo(&self, at: &At) -> f64 {
        if !self.st.backoff_day.is_empty() && self.st.backoff_day == at.today() {
            0.5
        } else {
            1.0
        }
    }

    /// Muted now (a poke is not said then).
    pub fn is_muted(&self, now: i64) -> bool {
        self.muted(now)
    }

    /// The events the clock makes: morning, the first look of a day from
    /// 08:00; late, once a night past 23:30 with the user `present`
    /// (input lately) - its night the day 12 hours back.
    pub fn clock_events(&mut self, at: &At, present: bool) -> Vec<Ev> {
        let mut out = Vec::new();
        let today = at.today();
        if self.st.day_morn != today && at.morning() {
            self.st.day_morn = today;
            self.dirty = true;
            out.push(Ev {
                id: "morning",
                count: 1,
                ..Ev::default()
            });
        }
        let night = at.day(at.ms - 12 * H);
        if present && at.late() && self.st.day_late != night {
            self.st.day_late = night;
            self.dirty = true;
            out.push(Ev {
                id: "late",
                count: 1,
                ..Ev::default()
            });
        }
        out
    }

    /// skEmit: an event asks to speak. Muted, a P1 is held; the gates that
    /// do not hang on the slot drop the rest or let it wait its turn. A
    /// forced one passes the gates but its day cap (unmask's).
    pub fn emit(&mut self, ev: Ev, words: &Words, at: &At) {
        let n = at.ms;
        // small talk is no event of the bank's (pump makes it, P4): a demo's
        // `fire talk` asks for it here
        let pri = match words.event(ev.id) {
            Some(e) => Pri::parse(e.get("pri").and_then(Value::as_str).unwrap_or("")),
            None if ev.id == "talk" => Pri::P4,
            None => return,
        };
        let pc = pace(ev.id);
        let cap = caps(self.st.chatter);
        let bo = self.bo(at);
        if self.muted(n) {
            if pri == Pri::P1 {
                self.st.held.push(ev.id.to_string());
                self.dirty = true;
            }
            return;
        }
        let day_key = format!("{}@{}", ev.id, at.today());
        let day_full = pc.day > 0 && self.st.day_n.get(&day_key).copied().unwrap_or(0) >= pc.day;
        if ev.demo {
            self.pend.push(Pend { ev, pri, at: n });
            return;
        }
        if ev.force {
            if day_full {
                return;
            }
            if pc.day > 0 {
                *self.st.day_n.entry(day_key).or_insert(0) += 1;
            }
            self.dirty = true;
            self.pend.push(Pend { ev, pri, at: n });
            return;
        }
        if self.st.chatter == Chatter::Off && pri.small() {
            return;
        }
        if let Some(p) = pc.p
            && self.rng.f64() > p * cap.p3 * bo
        {
            return;
        }
        let since = |k: &str| n - self.st.cool.get(k).copied().unwrap_or(NEVER);
        let chat_key = ev.chat.as_ref().map(|c| format!("{}#{}", ev.id, c.key));
        if pc.g > 0 && since(ev.id) < pc.g {
            return;
        }
        if pc.c > 0
            && let Some(k) = &chat_key
            && since(k) < pc.c
        {
            return;
        }
        if day_full {
            return;
        }
        if COAL.contains(&ev.id)
            && let Some(same) = self
                .pend
                .iter_mut()
                .find(|x| x.ev.id == ev.id && n - x.at < 45_000)
        {
            same.ev.count += ev.count;
            return;
        }
        if pc.g > 0 {
            self.st.cool.insert(ev.id.to_string(), n);
        }
        if pc.c > 0
            && let Some(k) = chat_key
        {
            self.st.cool.insert(k, n);
        }
        if pc.day > 0 {
            *self.st.day_n.entry(day_key).or_insert(0) += 1;
        }
        self.dirty = true;
        self.pend.push(Pend { ev, pri, at: n });
    }

    /// capCounts: P3 and P4 said in the last hour, P4 in the last hour,
    /// P4 today.
    fn counts(&self, at: &At) -> (usize, usize, usize) {
        let h = || self.st.hist.iter().filter(|x| at.ms - x.at < H);
        let today = at.today();
        (
            h().filter(|x| x.pri.small()).count(),
            h().filter(|x| x.pri == Pri::P4).count(),
            self.st
                .hist
                .iter()
                .filter(|x| x.pri == Pri::P4 && at.day(x.at) == today)
                .count(),
        )
    }

    /// capOk: room under the hour and day caps, halved on a backoff day.
    fn cap_ok(&self, pri: Pri, at: &At) -> bool {
        if !pri.small() {
            return true;
        }
        let c = caps(self.st.chatter);
        let bo = self.bo(at);
        let (a, b, d) = self.counts(at);
        if a as f64 >= (c.a * bo).floor() {
            return false;
        }
        pri != Pri::P4 || ((b as f64) < (c.b * bo).floor() && (d as f64) < (c.d * bo).floor())
    }

    /// skPump, each second: the most urgent line waiting, if the slot is
    /// its - `live` the rank of what is on it (a host's said is SYS) - else
    /// small talk into silence. None: nothing to say now.
    pub fn pump(&mut self, look: &Look, words: &Words, live: Option<Pri>, at: &At) -> Option<Line> {
        let n = at.ms;
        if !self.muted(n) && !self.st.held.is_empty() {
            self.st.held.clear();
            self.dirty = true;
        }
        self.pend.retain(|p| {
            !(p.pri.small() && n - p.at > 60_000) && !(p.pri == Pri::P2 && n - p.at > 10 * MIN)
        });
        self.pend.sort_by_key(|p| (p.pri, p.at));
        if live.is_none_or(Pri::small)
            && let Some(i) = self.pend.iter().position(|p| p.ev.force)
        {
            let p = self.pend.remove(i);
            return self.show(p, look, words, at);
        }
        if let Some(p) = self.pend.first() {
            let pri = p.pri;
            if pri == Pri::P1 && live.is_some_and(Pri::small) {
                let p = self.pend.remove(0);
                return self.show(p, look, words, at);
            }
            if live.is_some() {
                return None;
            }
            if pri != Pri::P1 && pri != Pri::Sys {
                if n - self.st.last_end < 45_000 && !p.ev.user {
                    return None;
                }
                if !self.cap_ok(pri, at) || (p.ev.id == self.st.last_ev && !p.ev.renag) {
                    self.pend.remove(0);
                    return None;
                }
            } else if n - self.st.last_end < 400 {
                // the prototype's real-time 400 ms: one line's end is not
                // the next one's start
                return None;
            }
            let p = self.pend.remove(0);
            return self.show(p, look, words, at);
        }
        if live.is_some()
            || self.st.chatter == Chatter::Off
            || self.muted(n)
            || n < self.st.next_talk
        {
            return None;
        }
        if n - self.st.last_end < 45_000
            || n - self.st.last_p1 < 10 * MIN
            || n - self.st.last_p2 < 3 * MIN
        {
            return None;
        }
        self.dirty = true;
        if !self.cap_ok(Pri::P4, at) {
            self.st.next_talk = n + 5 * MIN;
            return None;
        }
        let g = caps(self.st.chatter).gap;
        self.st.next_talk = n + ((g.0 + self.rng.f64() * (g.1 - g.0)) * MIN as f64) as i64;
        let p = Pend {
            ev: Ev {
                id: "talk",
                count: 1,
                ..Ev::default()
            },
            pri: Pri::P4,
            at: n,
        };
        self.show(p, look, words, at)
    }

    /// A held P1 done with (Line::moved_on): a P1 still waiting about the
    /// same chat - its re-nag - is old news too.
    pub fn moved_on(&mut self, key: &str) {
        self.pend
            .retain(|p| p.pri != Pri::P1 || p.ev.chat.as_ref().is_none_or(|c| c.key != key));
    }

    /// The events waiting their turn dropped: too old by now (device/talk.rs).
    pub fn forget(&mut self) {
        self.pend.clear();
    }

    /// The line on show has gone: the 45 s gap counts from now.
    pub fn ended(&mut self, at: &At) {
        self.st.last_end = at.ms;
        self.dirty = true;
    }

    /// A line dismissed: three in 10 minutes halve P3 and P4 for the day.
    pub fn dismiss(&mut self, at: &At) {
        self.ended(at);
        self.st.dismissals.retain(|t| at.ms - t < 10 * MIN);
        self.st.dismissals.push(at.ms);
        if self.st.dismissals.len() >= 3 {
            self.st.backoff_day = at.today();
        }
    }

    /// Muted until `until`: a P1 is held, the rest not said.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn mute(&mut self, until: i64) {
        self.st.mute_until = until;
        self.dirty = true;
    }

    /// Unmuted: what was held is let go, unsaid (skMute's off).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn unmute(&mut self) {
        self.st.mute_until = 0;
        self.st.held.clear();
        self.dirty = true;
    }

    /// show: the words picked and filled, what was said kept, and the
    /// line's times and mood.
    fn show(&mut self, p: Pend, look: &Look, words: &Words, at: &At) -> Option<Line> {
        let talk = p.ev.id == "talk";
        let (raw, text, topic) = if talk {
            self.talk(&p, look, words, at)?
        } else {
            let (raw, text) = self.pick_line(&p, look, words, at)?;
            (raw, text, String::new())
        };
        let n = at.ms;
        self.st.hist.push(Said {
            text: raw,
            id: p.ev.id.to_string(),
            pri: p.pri,
            at: n,
        });
        if self.st.hist.len() > 400 {
            self.st.hist.remove(0);
        }
        self.st.last_ev = p.ev.id.to_string();
        self.st.last_label = label_of(&text);
        if talk {
            self.st.last_topic = topic.clone();
        }
        match p.pri {
            Pri::P1 => self.st.last_p1 = n,
            Pri::P2 => self.st.last_p2 = n,
            _ => {}
        }
        self.dirty = true;
        let e = words.event(p.ev.id);
        let base = if talk {
            words
                .bank
                .get("talkMood")
                .and_then(|m| m.get(&topic))
                .and_then(Value::as_str)
                .and_then(Mood::parse)
                .or_else(|| words.sections.get("talk").copied())
                .unwrap_or(Mood::Pleased)
        } else {
            e.and_then(|e| e.get("mood"))
                .and_then(Value::as_str)
                .and_then(Mood::parse)
                .or_else(|| words.sections.get("events").copied())
                .unwrap_or(Mood::Ready)
        };
        let mood = words.phrases.mood_for(&text, base, false);
        let len = text.chars().count() as i64;
        let read = (2500 + 60 * len).min(8000);
        let type_ms = len * 18;
        static HOLD: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let hold_re = HOLD.get_or_init(|| Regex::new(r"^(\d+)s").unwrap());
        let hold_ms = if talk {
            4000
        } else {
            e.and_then(|e| e.get("hold"))
                .and_then(Value::as_str)
                .and_then(|h| hold_re.captures(h))
                .and_then(|c| c[1].parse::<i64>().ok())
                .map_or((type_ms + read).min(12_000), |s| s * 1000)
        };
        let mut show_ms = type_ms + read;
        if p.pri == Pri::P1 {
            // one that ends with what it is about (Line::moved_on) shows as
            // long as that lasts, as the state's mood does; any other 30 s
            show_ms = if p.ev.chat.is_some() || p.ev.id == "reload" {
                HELD_MS
            } else {
                show_ms.max(30_000)
            };
        }
        Some(Line {
            id: p.ev.id,
            text,
            mood,
            pri: p.pri,
            show_ms,
            hold_ms,
            chat: p
                .ev
                .chat
                .as_ref()
                .filter(|_| p.pri == Pri::P1)
                .map(|c| (c.key.clone(), c.status.clone())),
            reload: p.pri == Pri::P1 && p.ev.id == "reload",
        })
    }

    /// slotVals: the slots a line may fill, for this event now. Two part
    /// from the prototype on purpose: {reset_time} is the event's chat's
    /// own reset first (a cut-off row knows when its limit lifts), then
    /// the window's; {provider} with no usage window is the chat's. Not
    /// ported: the cut-off's blame split and its {pct} and {rest}, the
    /// roast's (FUTURE_WORK.md); a line that names them is out of the draw.
    fn slots(&self, p: &Pend, look: &Look, at: &At) -> BTreeMap<&'static str, String> {
        let n = at.ms;
        let c = p.ev.chat.as_ref();
        let latest = |w: bool| {
            look.rows
                .iter()
                .filter(|r| !w || r.working())
                .max_by_key(|r| r.since.unwrap_or(0))
        };
        let lead = c.or_else(|| latest(true)).or_else(|| latest(false));
        let u =
            p.ev.usage
                .as_ref()
                .or_else(|| look.usage.iter().find(|u| u.limited))
                .or_else(|| look.usage.first());
        let mut v = BTreeMap::new();
        v.insert(
            "project",
            cut24(lead.map_or("your project", |r| r.project.as_str())),
        );
        v.insert(
            "chat",
            cut24(lead.map_or("that chat", |r| r.title.as_str())),
        );
        // the title whole, for the line said (said); a key no template
        // can name
        if let Some(r) = lead {
            v.insert(WHOLE, r.title.clone());
        }
        let active =
            c.filter(|r| r.working() || r.status == "waiting" || r.status == "needs-input");
        let minutes = p.ev.minutes.unwrap_or_else(|| {
            let from = active.and_then(|r| r.since).unwrap_or(self.start);
            ((n - from) / MIN).max(1)
        });
        v.insert("minutes", minutes.to_string());
        let hours = p
            .ev
            .hours
            .unwrap_or_else(|| (((n - look.last_work) as f64 / H as f64).round() as i64).max(1));
        v.insert("hours", hours.to_string());
        v.insert("percent", u.map_or(0, |u| u.percent).to_string());
        let provider = u.map(|u| u.provider.clone()).or_else(|| {
            c.map(|r| r.provider.clone())
                .filter(|p| !p.is_empty())
                .map(|p| {
                    let mut ch = p.chars();
                    ch.next().map_or(String::new(), |f| {
                        f.to_uppercase().collect::<String>() + ch.as_str()
                    })
                })
        });
        v.insert("provider", provider.unwrap_or_else(|| "Claude".into()));
        v.insert("window", u.map_or("5h".into(), |u| u.window.clone()));
        let reset = c
            .and_then(|r| r.resets_at)
            .or_else(|| u.and_then(|u| u.resets_at));
        v.insert("reset_time", reset.map_or("--:--".into(), |r| at.hhmm(r)));
        v.insert("time", at.hhmm(n));
        let count = if p.ev.count > 1 {
            i64::from(p.ev.count)
        } else {
            p.ev.n.unwrap_or(look.working() as i64)
        };
        v.insert("count", count.to_string());
        v.insert("waiting", look.waiting().to_string());
        v.insert("n_working", look.working().to_string());
        // small talk about the tokens: today's and the week's figures as
        // tokheavy and tokfirst word them, each only where the sums have it
        if p.ev.id == "talk"
            && let Some(t) = &look.tokens
        {
            v.extend(token_slots("tokheavy", t));
            v.extend(token_slots("tokfirst", t));
        }
        // a token event's figures, only where the sums had them: a line
        // that names one the event lacks is out of the draw
        v.extend(p.ev.slots.iter().map(|(k, s)| (*k, s.clone())));
        v
    }

    /// pickLine for an event: its pool, the bag's next, filled. None for an
    /// event, pool or mode the bank has not, or no line whose slots fill.
    fn pick_line(
        &mut self,
        p: &Pend,
        look: &Look,
        words: &Words,
        at: &At,
    ) -> Option<(String, String)> {
        let e = words.event(p.ev.id)?;
        let m = self.st.mode.clone();
        let pool = |v: &Value| strs(v.get(&m));
        let ex = |lb: &str| {
            e.get("extra")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|x| {
                    x.get("lb")
                        .and_then(Value::as_str)
                        .is_some_and(|l| l.contains(lb))
                })
        };
        let mut src = pool(e);
        let mut vk = "";
        if p.ev.count > 1
            && let Some(co) = ex("COALESCED")
        {
            let mut s = pool(co);
            if s.is_empty() && co["lb"].as_str().is_some_and(|l| l.contains("BOTH")) {
                s = strs(co.get("killer"));
            }
            if !s.is_empty() {
                src = s;
                vk = "+c";
            }
        } else if p.ev.renag
            && let Some(rn) = ex("RE-NAG")
        {
            src = pool(rn);
            vk = "+r";
        }
        // a morning line said after noon: none that says morning
        if p.ev.id == "morning" && at.hour() >= 12 {
            static MORN: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
            let re = MORN.get_or_init(|| Regex::new(r"(?i)morning").unwrap());
            src.retain(|t| !re.is_match(t));
        }
        let vals = self.slots(p, look, at);
        let filled: Vec<(String, String)> = src
            .iter()
            .filter_map(|t| fill(t, &vals).map(|f| (t.clone(), f)))
            .collect();
        let fits = |f: &String| f.chars().count() + 5 <= words.max;
        let mut cand: Vec<&(String, String)> = filled.iter().filter(|(_, f)| fits(f)).collect();
        if cand.is_empty() {
            cand = filled.iter().collect();
        }
        if cand.is_empty() {
            return None;
        }
        let has = |t: &String| cand.iter().any(|(c, _)| c == t);
        let k = format!("{}/{}{}", p.ev.id, m, vk);
        if !self.st.bags.get(&k).is_some_and(|b| b.iter().any(has)) {
            let mut b: Vec<String> = cand.iter().map(|(t, _)| t.clone()).collect();
            self.rng.shuffle(&mut b);
            self.st.bags.insert(k.clone(), b);
        }
        let i = {
            let bag = &self.st.bags[&k];
            let fresh = |t: &String| {
                !recent(&self.st.hist, t, at.ms) && !same_label(t, &self.st.last_label)
            };
            bag.iter()
                .position(|t| has(t) && fresh(t))
                .or_else(|| bag.iter().position(has))
                .unwrap()
        };
        let t = self.st.bags.get_mut(&k).unwrap().remove(i);
        let f = cand.iter().find(|(c, _)| *c == t).unwrap().1.clone();
        let said = said(&t, &f, &vals, words.max);
        Some((t, said))
    }

    /// pickLine for small talk: a line of the mode for the hour and the
    /// desk, not said lately, not the last topic or label; one that fits
    /// the moment 60% of the time when there is one.
    fn talk(
        &mut self,
        p: &Pend,
        look: &Look,
        words: &Words,
        at: &At,
    ) -> Option<(String, String, String)> {
        let talk = words.bank.get("talk")?.as_array()?;
        let h = at.hour();
        let nw = look.working();
        let idle = nw == 0 && at.ms - look.last_work >= 15 * MIN;
        let ok = |w: &str| match w {
            "any" => true,
            "morning" => (5..12).contains(&h),
            "afternoon" => (12..17).contains(&h),
            "evening" => (17..22).contains(&h),
            "late-night" => !(5..22).contains(&h),
            "many-chats-working" => nw >= 3,
            "long-idle" => idle,
            _ => false,
        };
        static BUSY: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let busy =
            BUSY.get_or_init(|| Regex::new(r"\{n_working\}|chats: busy|chats busy").unwrap());
        let vals = self.slots(p, look, at);
        let m = self.st.mode.as_str();
        let s = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let base: Vec<(String, String, String, String)> = talk
            .iter()
            .filter(|x| {
                let md = s(x, "mode");
                (md == "both" || md == m) && ok(&s(x, "when"))
            })
            .filter(|x| !(nw == 0 && busy.is_match(&s(x, "text"))))
            .filter_map(|x| {
                let t = s(x, "text");
                let f = fill(&t, &vals)?;
                (f.chars().count() + 5 <= words.max).then(|| (t, f, s(x, "topic"), s(x, "when")))
            })
            .collect();
        let mut pool: Vec<&(String, String, String, String)> = base
            .iter()
            .filter(|(t, _, topic, _)| {
                !recent(&self.st.hist, t, at.ms)
                    && *topic != self.st.last_topic
                    && !same_label(t, &self.st.last_label)
            })
            .collect();
        if pool.is_empty() {
            pool = base.iter().collect();
        }
        let fit: Vec<&(String, String, String, String)> =
            pool.iter().copied().filter(|x| x.3 != "any").collect();
        let from = if !fit.is_empty() && self.rng.f64() < 0.6 {
            fit
        } else {
            pool
        };
        if from.is_empty() {
            return None;
        }
        let x = from[self.rng.below(from.len())];
        Some((x.0.clone(), said(&x.0, &x.1, &vals, words.max), x.2.clone()))
    }
}

/// recentLine: among the last 30 said, or said in the last 48 hours.
fn recent(hist: &[Said], t: &str, now: i64) -> bool {
    hist.iter().rev().take(30).any(|x| x.text == t)
        || hist.iter().any(|x| x.text == t && now - x.at < 48 * H)
}

/// A template filled; None when a slot has no value (the line is out of
/// the draw - it never prints a brace).
pub(crate) fn fill(t: &str, v: &BTreeMap<&'static str, String>) -> Option<String> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\{(\w+)\}").unwrap());
    let mut out = String::new();
    let mut last = 0;
    for c in re.captures_iter(t) {
        let m = c.get(0).unwrap();
        out.push_str(&t[last..m.start()]);
        out.push_str(v.get(&c[1])?);
        last = m.end();
    }
    out.push_str(&t[last..]);
    Some(out.replace("\u{2026}.", "\u{2026}"))
}

/// skin-state.json written, if the state changed.
pub fn save(engine: &mut Engine, path: &Path, at: &At) {
    if !engine.dirty {
        return;
    }
    engine.dirty = false;
    let text = serde_json::to_string(&engine.st.to_json(at.ms, &at.today())).unwrap_or_default();
    ui::save(path, &text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Row, Usage};
    use crate::skin::Moodmap;
    use chrono::DateTime;

    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::from_timestamp_millis(ms).unwrap().naive_utc()
    }

    /// 2027-01-15 12:00 UTC, a Friday noon.
    const NOON: i64 = 1_800_014_400_000;

    fn at(ms: i64) -> At<'static> {
        At { ms, wall: &utc }
    }

    fn vectors() -> Value {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/skin-pick.json");
        serde_json::from_str(&std::fs::read_to_string(path).expect("skin-pick.json")).unwrap()
    }

    fn sections(v: &Value) -> BTreeMap<String, Mood> {
        v.as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, m)| Some((k.clone(), Mood::parse(m.as_str()?)?)))
            .collect()
    }

    fn phrases(v: &Value) -> Phrases {
        let map = Moodmap {
            phrases: v
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| crate::skin::Phrase {
                    mood: Mood::parse(p["mood"].as_str().unwrap()).unwrap(),
                    matches: strs(p.get("match")),
                    regex: strs(p.get("regex")),
                })
                .collect(),
            ..Moodmap::default()
        };
        Phrases::compile("mini", &map).0
    }

    fn leak(s: &str) -> &'static str {
        Box::leak(s.to_string().into_boxed_str())
    }

    fn row_of(v: &Value) -> Row {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Row {
            key: s("key"),
            provider: s("provider"),
            project: s("project"),
            title: s("title"),
            status: s("status"),
            since: v["since"].as_i64(),
            resets_at: v["resetsAt"].as_i64(),
            ..Row::default()
        }
    }

    fn usage_of(v: &Value) -> Usage {
        Usage {
            provider: v["provider"].as_str().unwrap_or("").into(),
            window: v["window"].as_str().unwrap_or("").into(),
            percent: v["percent"].as_i64().unwrap_or(0),
            limited: v["limited"].as_bool().unwrap_or(false),
            resets_at: v["resetsAt"].as_i64(),
        }
    }

    fn ev_of(v: &Value) -> Ev {
        let o = |k: &str| v[k].as_i64();
        Ev {
            id: leak(v["id"].as_str().unwrap()),
            chat: (!v["chat"].is_null()).then(|| row_of(&v["chat"])),
            usage: (!v["usage"].is_null()).then(|| usage_of(&v["usage"])),
            count: o("count").unwrap_or(1) as u32,
            n: o("n"),
            minutes: o("minutes"),
            hours: o("hours"),
            renag: v["renag"].as_bool().unwrap_or(false),
            user: v["user"].as_bool().unwrap_or(false),
            force: v["force"].as_bool().unwrap_or(false),
            demo: false,
            slots: v["slots"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, s)| (leak(k), s.as_str().unwrap().to_string()))
                .collect(),
        }
    }

    /// Every case of skin-pick.json: its bank, state, seed and look; each
    /// step's events emitted and, the slot as the step says, the pump's
    /// line - its text, mood and rank - or none. All mismatches at once.
    /// The dice cases' expected lines were worked out by a separate
    /// SplitMix64 and shuffle in Python, not by this crate.
    #[test]
    fn every_pick_vector_says_its_lines() {
        let file = vectors();
        let banks = file["banks"].as_object().unwrap();
        let cases = file["cases"].as_array().unwrap();
        assert!(cases.len() >= 20, "cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let b = &banks[c["bank"].as_str().unwrap()];
            let ph = phrases(&b["phrases"]);
            let sec = sections(&b["sections"]);
            let words = Words {
                bank: &b["lines"],
                max: b["maxChars"].as_u64().unwrap_or(95) as usize,
                sections: &sec,
                phrases: &ph,
            };
            let t0 = c["now"].as_i64().unwrap_or(NOON);
            let st = State::of(&c["state"]);
            let mut e = Engine::new(st, c["seed"].as_u64().unwrap_or(1), t0 - H);
            // small talk only where the state says when
            if c["state"].get("nextTalk").is_none() {
                e.st.next_talk = i64::MAX;
            }
            let lk = if c["look"].is_null() {
                &file["look"]
            } else {
                &c["look"]
            };
            let look = Look {
                tasks: vec![],
                rows: lk["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(row_of)
                    .collect(),
                usage: lk["usage"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(usage_of)
                    .collect(),
                reloads: lk["reloads"].as_u64().unwrap_or(0) as usize,
                reload_window: "VS Code".into(),
                tokens: None,
                last_work: lk["lastWork"].as_i64().unwrap_or(t0),
                usage_at: vec![90],
            };
            for (i, s) in c["steps"].as_array().unwrap().iter().enumerate() {
                let now = at(t0 + s["at"].as_i64().unwrap_or(0));
                if s["ended"].as_bool().unwrap_or(false) {
                    e.ended(&now);
                }
                for x in s["emit"].as_array().into_iter().flatten() {
                    e.emit(ev_of(x), &words, &now);
                }
                let live = s["live"].as_str().map(Pri::parse);
                let got = e.pump(&look, &words, live, &now);
                let got = got.map(|l| {
                    json!({ "text": l.text, "mood": l.mood.as_str(), "pri": l.pri.as_str(),
                        "showMs": l.show_ms, "holdMs": l.hold_ms })
                });
                let want = &s["expect"];
                let same = match (&got, want) {
                    (None, Value::Null) => true,
                    (Some(g), w) if !w.is_null() => ["text", "mood", "pri", "showMs", "holdMs"]
                        .iter()
                        .all(|k| w[k].is_null() || g[k] == w[k]),
                    _ => false,
                };
                if !same {
                    bad.push(format!("{name}, step {i}: got {got:?}, want {want}"));
                }
                if got.is_some() && !s["keep"].as_bool().unwrap_or(false) {
                    e.ended(&now);
                }
            }
        }
        assert!(bad.is_empty(), "{} differ\n{}", bad.len(), bad.join("\n"));
    }

    /// The state written and read back is the same state, with what no one
    /// reads again left out: an hour-old cooldown, another day's count.
    #[test]
    fn the_state_round_trips() {
        let mut st = State::default();
        st.bags
            .insert("start/killer".into(), vec!["a".into(), "b \u{2026}".into()]);
        st.hist.push(Said {
            text: "x".into(),
            id: "done".into(),
            pri: Pri::P2,
            at: NOON - 1,
        });
        st.cool.insert("start".into(), NOON - 5 * MIN);
        st.cool.insert("o529".into(), NOON - 2 * H);
        st.day_n.insert("allidle@2027-01-15".into(), 2);
        st.day_n.insert("allidle@2027-01-14".into(), 3);
        st.backoff_day = "2027-01-15".into();
        st.dismissals = vec![NOON - MIN, NOON - 20 * MIN];
        st.mute_until = NOON + H;
        st.held = vec!["perm".into()];
        st.last_ev = "done".into();
        st.last_label = "status".into();
        st.last_topic = "musing".into();
        st.last_end = NOON - 30_000;
        st.last_p1 = NOON - H;
        st.last_p2 = NOON - 2 * H;
        st.next_talk = NOON + 12 * MIN;
        st.chatter = Chatter::Low;
        st.day_morn = "2027-01-15".into();
        st.day_late = "2027-01-14".into();
        let v = st.to_json(NOON, "2027-01-15");
        let text = serde_json::to_string(&v).unwrap();
        let back = State::of(&serde_json::from_str(&text).unwrap());
        let mut want = st.clone();
        want.cool.remove("o529");
        want.day_n.remove("allidle@2027-01-14");
        want.dismissals = vec![NOON - MIN];
        assert_eq!(back, want);
        assert_eq!(State::of(&json!({})), State::default());
        assert_eq!(
            State::of(&json!({ "hist": "no", "cool": [1] })),
            State::default()
        );
        // a file: none is the default; one written is read back
        let dir = std::env::temp_dir().join(format!("chatq-pick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("skin-state.json");
        assert_eq!(State::read(&path), State::default());
        let mut e = Engine::new(st, 1, NOON);
        e.dirty = true;
        save(&mut e, &path, &at(NOON));
        assert!(!e.dirty);
        assert_eq!(
            State::read(&path),
            State::of(&e.st.to_json(NOON, "2027-01-15"))
        );
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(State::read(&path), State::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A hand-edited state: times past any clock held in range, so the
    /// gaps cannot overflow; a hist over 400 cut to its newest 400.
    #[test]
    fn a_wild_state_is_held_in_range() {
        let hist: Vec<Value> = (0..450)
            .map(|i| json!({ "text": format!("l{i}"), "pri": "P4", "at": i }))
            .collect();
        let st = State::of(&json!({
            "lastEnd": i64::MIN, "lastP1": i64::MAX, "cool": { "start": i64::MIN },
            "dismissals": [i64::MAX], "hist": hist,
        }));
        assert_eq!(st.last_end, NEVER);
        assert_eq!(st.last_p1, -NEVER);
        assert_eq!(st.hist.len(), 400);
        assert_eq!(st.hist[0].text, "l50");
        let b = bank();
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let mut e = Engine::new(st, 1, NOON);
        e.emit(
            Ev {
                id: "start",
                count: 1,
                ..Ev::default()
            },
            &words,
            &at(NOON),
        );
        e.pump(&Look::default(), &words, None, &at(NOON));
        e.dismiss(&at(NOON));
        e.st.to_json(NOON, "2027-01-15");
    }

    /// A P1 waits 400 ms after the last line ends, then goes.
    #[test]
    fn a_p1_waits_400_ms() {
        let b = bank();
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let look = Look::default();
        let mut e = Engine::new(State::default(), 1, NOON);
        e.ended(&at(NOON));
        e.emit(
            Ev {
                id: "perm",
                count: 1,
                ..Ev::default()
            },
            &words,
            &at(NOON),
        );
        assert!(e.pump(&look, &words, None, &at(NOON + 399)).is_none());
        assert!(e.pump(&look, &words, None, &at(NOON + 400)).is_some());
    }

    /// The dice: SplitMix64 from its seed, as the reference has it.
    #[test]
    fn the_dice_are_splitmix64() {
        let mut r = Rng::new(1234567);
        assert_eq!(r.next_u64(), 6457827717110365317);
        assert_eq!(r.next_u64(), 3203168211198807973);
        let mut r = Rng::new(0);
        let x = r.f64();
        assert!((0.0..1.0).contains(&x));
    }

    /// labelOf, trim2 and the slot fill as the prototype has them.
    #[test]
    fn label_trim_and_fill() {
        assert_eq!(label_of("Status: fine."), "status");
        assert_eq!(label_of("Good news! It works."), "good news");
        assert_eq!(label_of("all fine."), "");
        assert_eq!(trim2("One. Two. Three.", 10), "One. Two.");
        assert_eq!(trim2("One two. Three four five.", 10), "One two.");
        assert_eq!(trim2("abcdefghijkl", 5), "abcd\u{2026}");
        let mut v = BTreeMap::new();
        v.insert("chat", "x\u{2026}".to_string());
        assert_eq!(fill("{chat}. ok", &v).as_deref(), Some("x\u{2026} ok"));
        assert_eq!(fill("{nope} ok", &v), None);
        assert_eq!(
            cut24("abcdefghijklmnopqrstuvwxyz"),
            "abcdefghijklmnopqrstuvw\u{2026}"
        );
    }

    /// A long title is said whole and in one turn, however long (the
    /// speech box cuts it, speech::Speech::boxed); a short one, or a line
    /// trim2 cuts, as before.
    #[test]
    fn a_long_title_is_said_whole_in_one_turn() {
        let long = "Make the phone page read the whole title";
        let mut v = BTreeMap::new();
        v.insert("chat", cut24(long));
        v.insert(WHOLE, long.to_string());
        let t = "{chat} finished.";
        let f = fill(t, &v).unwrap();
        assert_eq!(said(t, &f, &v, 40), format!("{long} finished."));
        assert_eq!(said(t, &f, &v, 95), format!("{long} finished."));
        v.insert("chat", "Tidy".into());
        v.insert(WHOLE, "Tidy".into());
        assert_eq!(said(t, "Tidy finished.", &v, 30), "Tidy finished.");
        let f = fill("{chat} done. More. Words here.", &v).unwrap();
        assert_eq!(
            said("{chat} done. More. Words here.", &f, &v, 20),
            "Tidy done. More."
        );
    }

    /// Every Skippy event line naming `{chat}`, said for a 120-character
    /// title: the title whole and never cut across turns, no box of the
    /// speech box's past the pack's maxChars. Skipped with no pack
    /// (data/skins/ is ignored by git).
    #[test]
    fn skippy_event_lines_say_a_long_title_whole() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pack = root.join("data/skins/skippy");
        let (Ok(lines), Ok(skin)) = (
            std::fs::read_to_string(pack.join("lines.json")),
            std::fs::read_to_string(pack.join("skin.json")),
        ) else {
            return;
        };
        let lines: Value = serde_json::from_str(&lines).unwrap();
        let max = serde_json::from_str::<Value>(&skin).unwrap()["maxChars"]
            .as_u64()
            .unwrap() as usize;
        let long = "Make the phone page and the HUD read every chat title whole ".repeat(2);
        let long = long.trim();
        let slot = Regex::new(r"\{(\w+)\}").unwrap();
        let mut seen = 0;
        for e in lines["events"].as_array().unwrap() {
            let mut pools = vec![&e["killer"]];
            for x in e["extra"].as_array().into_iter().flatten() {
                pools.push(&x["killer"]);
            }
            for t in pools.iter().filter_map(|p| p.as_array()).flatten() {
                let t = t.as_str().unwrap();
                if !t.contains("{chat}") {
                    continue;
                }
                let mut v: BTreeMap<&'static str, String> = BTreeMap::new();
                for c in slot.captures_iter(t) {
                    v.insert(Box::leak(c[1].to_string().into_boxed_str()), "7".into());
                }
                v.insert("chat", cut24(long));
                v.insert(WHOLE, long.to_string());
                let f = fill(t, &v).unwrap();
                if trim2(&f, max) != f {
                    continue; // the template's own length: trim2 as before
                }
                let out = said(t, &f, &v, max);
                assert!(out.contains(long), "{t}: {out}");
                let sp = crate::speech::Speech::new(&out, 0, 0).unwrap().boxed(max);
                assert!(sp.turns().iter().any(|x| x.contains(long)), "{t}: {out}");
                for b in sp.boxes() {
                    assert!(b.chars().count() <= max, "{t}: {b}");
                }
                seen += 1;
            }
        }
        assert!(seen > 50, "{seen}");
    }

    fn bank() -> Value {
        json!({ "events": [
            { "id": "start", "pri": "P3", "mood": "ready", "killer": ["{project} started."] },
            { "id": "perm", "pri": "P1", "mood": "ready", "killer": ["{project} needs permission."] },
            { "id": "done", "pri": "P2", "mood": "pleased", "hold": "5s", "killer": ["{project} finished."] },
        ] })
    }

    /// A restart says the pack's `restart` lines, its COALESCED ones for a
    /// count; a pack with none says its `crash` lines.
    #[test]
    fn a_restart_has_its_own_lines_or_the_crash_ones() {
        let crash = json!({ "id": "crash", "pri": "P1", "killer": ["{project} crashed."] });
        let restart = json!({ "id": "restart", "pri": "P1", "killer": ["{project} restarted."],
            "extra": [{ "lb": "COALESCED", "killer": ["{count} restarted."] }] });
        let said = |events: Value, count: u32| {
            let b = json!({ "events": events });
            let sec = BTreeMap::new();
            let ph = Phrases::default();
            let words = Words {
                bank: &b,
                max: 95,
                sections: &sec,
                phrases: &ph,
            };
            let mut e = Engine::new(State::default(), 1, NOON);
            let ev = Ev {
                id: "restart",
                count,
                chat: Some(Row {
                    key: "s:1".into(),
                    project: "proj".into(),
                    ..Row::default()
                }),
                ..Ev::default()
            };
            e.emit(ev, &words, &at(NOON));
            e.pump(&Look::default(), &words, None, &at(NOON))
                .unwrap()
                .text
        };
        let both = json!([crash.clone(), restart]);
        assert_eq!(said(both.clone(), 1), "proj restarted.");
        assert_eq!(said(both, 3), "3 restarted.");
        assert_eq!(said(json!([crash]), 1), "proj crashed.");
    }

    /// Muted: a P1 held, the rest dropped, nothing said; unmuted, what was
    /// held is let go. A dismissal three times in 10 minutes backs off the
    /// day.
    #[test]
    fn mute_holds_a_p1_and_dismissals_back_off() {
        let b = bank();
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let look = Look::default();
        let mut e = Engine::new(State::default(), 1, NOON);
        e.mute(NOON + H);
        let chat = Row {
            key: "s:1".into(),
            project: "proj".into(),
            status: "waiting".into(),
            ..Row::default()
        };
        let ev = |id| Ev {
            id,
            count: 1,
            chat: Some(chat.clone()),
            ..Ev::default()
        };
        e.emit(ev("perm"), &words, &at(NOON));
        e.emit(ev("done"), &words, &at(NOON));
        assert_eq!(e.st.held, ["perm"]);
        assert!(e.pump(&look, &words, None, &at(NOON)).is_none());
        e.unmute();
        assert!(e.st.held.is_empty());
        e.emit(ev("perm"), &words, &at(NOON + 1));
        let l = e.pump(&look, &words, None, &at(NOON + 1)).unwrap();
        assert_eq!(l.text, "proj needs permission.");
        assert_eq!(l.show_ms, HELD_MS, "held while its chat waits");
        assert_eq!(l.chat, Some(("s:1".into(), "waiting".into())));
        let mut moved = look.clone();
        assert!(l.moved_on(&moved), "its chat gone");
        moved.rows.push(chat.clone());
        assert!(!l.moved_on(&moved));
        moved.rows[0].status = "busy".into();
        assert!(l.moved_on(&moved));
        // its re-nag still waiting goes with it; another chat's stays
        let other = Row {
            key: "s:2".into(),
            ..chat.clone()
        };
        e.emit(ev("perm"), &words, &at(NOON + 2));
        e.emit(
            Ev {
                chat: Some(other),
                ..ev("perm")
            },
            &words,
            &at(NOON + 2),
        );
        e.moved_on("s:1");
        let keys: Vec<_> = e
            .pend
            .iter()
            .filter_map(|p| p.ev.chat.as_ref())
            .map(|c| c.key.as_str())
            .collect();
        assert_eq!(keys, ["s:2"]);
        e.pend.clear();
        for i in 0..3 {
            e.dismiss(&at(NOON + i * MIN));
        }
        assert_eq!(e.st.backoff_day, "2027-01-15");
        assert_eq!(e.bo(&at(NOON)), 0.5);
        assert_eq!(e.bo(&at(NOON + 12 * H)), 1.0, "the next day");
    }

    fn pokes() -> Value {
        json!({ "events": [
            { "id": "poke", "pri": "P4", "mood": "pleased", "hold": "2s", "killer": ["Poked."] },
            { "id": "drag", "pri": "P4", "mood": "sad", "killer": ["Moved."] },
            { "id": "morning", "pri": "P3", "killer": ["Good morning at {time}.", "Up at {time}."] },
            { "id": "late", "pri": "P4", "killer": ["It is {time}."] },
            { "id": "start", "pri": "P3", "mood": "ready", "killer": ["{project} started."] },
        ] })
    }

    /// The user's own doing skips the 45 s gap; a forced poke passes the
    /// gates and takes the place of small talk on show. Muted, even a
    /// forced one is not said.
    #[test]
    fn a_user_event_skips_the_gap_and_a_forced_one_the_gates() {
        let b = pokes();
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let look = Look::default();
        let mut e = Engine::new(State::default(), 1, NOON);
        e.ended(&at(NOON));
        let ev = |id, user, force| Ev {
            id,
            count: 1,
            user,
            force,
            ..Ev::default()
        };
        e.emit(ev("drag", false, false), &words, &at(NOON));
        assert!(
            e.pump(&look, &words, None, &at(NOON + 1000)).is_none(),
            "45 s after the last"
        );
        e.pend.clear();
        e.st.cool.clear();
        e.emit(ev("drag", true, false), &words, &at(NOON + 1000));
        let l = e.pump(&look, &words, None, &at(NOON + 1000)).unwrap();
        assert_eq!((l.text.as_str(), l.mood), ("Moved.", Mood::Sad));
        // a forced poke at midnight, over small talk on show
        let night = NOON + 12 * H;
        e.emit(ev("poke", true, true), &words, &at(night));
        let l = e.pump(&look, &words, Some(Pri::P4), &at(night)).unwrap();
        assert_eq!(l.text, "Poked.");
        // not over a P1; muted, not at all
        e.emit(ev("poke", true, true), &words, &at(night));
        assert!(e.pump(&look, &words, Some(Pri::P1), &at(night)).is_none());
        e.pend.clear();
        e.mute(night + H);
        assert!(e.is_muted(night));
        e.emit(ev("poke", true, true), &words, &at(night));
        assert!(e.pump(&look, &words, None, &at(night)).is_none());
    }

    /// A chat deleted from the panel (events::deleted) is said at once, 45 s
    /// or not after the last line, with the deleted chat's own title ({chat})
    /// and project in the line.
    #[test]
    fn a_deleted_chat_is_said_at_once_about_its_row() {
        let b = json!({ "events": [
            { "id": "del", "pri": "P3", "mood": "sad", "killer": ["{project}: {chat} is gone."] },
        ] });
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let mut e = Engine::new(State::default(), 1, NOON);
        e.ended(&at(NOON));
        let gone = crate::events::deleted(&json!({
            "key": "c:1", "provider": "claude", "project": "proj", "title": "Old"
        }));
        e.emit(gone, &words, &at(NOON + 1000));
        let l = e
            .pump(&Look::default(), &words, None, &at(NOON + 1000))
            .unwrap();
        assert_eq!((l.text.as_str(), l.mood), ("proj: Old is gone.", Mood::Sad));
    }

    /// All chats idle: 45 minutes apart at least, six a day.
    #[test]
    fn all_idle_keeps_45_minutes_apart_six_a_day() {
        let b = json!({ "events": [
            { "id": "allidle", "pri": "P4", "killer": ["Idle."] },
        ] });
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let mut e = Engine::new(State::default(), 1, NOON);
        let ev = || Ev {
            id: "allidle",
            count: 1,
            ..Ev::default()
        };
        e.emit(ev(), &words, &at(NOON));
        assert_eq!(e.pend.len(), 1);
        e.pend.clear();
        e.emit(ev(), &words, &at(NOON + 30 * MIN));
        assert!(e.pend.is_empty(), "30 min on: too soon");
        e.emit(ev(), &words, &at(NOON + 46 * MIN));
        assert_eq!(e.pend.len(), 1, "46 min on");
        e.pend.clear();
        let day = format!("allidle@{}", at(NOON).today());
        e.st.day_n.insert(day, 6);
        e.emit(ev(), &words, &at(NOON + 2 * H));
        assert!(e.pend.is_empty(), "the seventh");
    }

    /// A demo's `fire talk`: small talk is no event of the bank's, yet a
    /// forced one is said at once, a P4 from the talk list; any other id
    /// the bank lacks says nothing. A demo's fire passes a full day cap and
    /// leaves the count as it was.
    #[test]
    fn a_demo_fire_says_talk_and_passes_the_day_cap() {
        let b = json!({ "events": [
            { "id": "allidle", "pri": "P4", "killer": ["Idle."] },
        ], "talk": [
            { "mode": "both", "topic": "musing", "when": "any", "text": "Hmm." },
        ] });
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let look = Look::default();
        let mut e = Engine::new(State::default(), 1, NOON);
        e.ended(&at(NOON - 1000));
        let ev = |id, demo| Ev {
            id,
            count: 1,
            user: true,
            force: true,
            demo,
            ..Ev::default()
        };
        e.emit(ev("nosuch", true), &words, &at(NOON));
        assert!(e.pend.is_empty(), "no event, no line");
        e.emit(ev("talk", true), &words, &at(NOON));
        let l = e.pump(&look, &words, None, &at(NOON)).unwrap();
        assert_eq!((l.text.as_str(), l.pri), ("Hmm.", Pri::P4));
        let day = format!("allidle@{}", at(NOON).today());
        e.st.day_n.insert(day.clone(), 6);
        e.emit(ev("allidle", false), &words, &at(NOON));
        assert!(e.pend.is_empty(), "a forced one stops at the cap");
        e.emit(ev("allidle", true), &words, &at(NOON));
        let l = e.pump(&look, &words, None, &at(NOON)).unwrap();
        assert_eq!(l.text, "Idle.");
        assert_eq!(e.st.day_n[&day], 6, "the demo's not counted");
    }

    /// Small talk about the tokens: a talk line fills today's and the
    /// week's figures from the host's sums as the token events word them,
    /// and with no sums, or none for the period, it is out of the draw.
    #[test]
    fn small_talk_says_the_token_sums_where_there_are_some() {
        let b = json!({ "talk": [
            { "mode": "both", "topic": "token report", "when": "any",
              "text": "Today: {tokens_today}. Week: {tokens_week}, {cost_week}." },
        ] });
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let talk = |look: &Look| {
            let mut e = Engine::new(State::default(), 1, NOON);
            e.ended(&at(NOON - 1000));
            e.emit(
                Ev {
                    id: "talk",
                    count: 1,
                    user: true,
                    force: true,
                    demo: true,
                    ..Ev::default()
                },
                &words,
                &at(NOON),
            );
            e.pump(look, &words, None, &at(NOON)).map(|l| l.text)
        };
        let mut look = Look::default();
        assert_eq!(talk(&look), None, "no sums");
        let period = |tokens, cost| {
            let mut p = crate::talk::Period::default();
            p.tokens = tokens;
            p.turns = 9;
            p.cost = cost;
            p
        };
        look.tokens = Some(crate::events::Tokens {
            today: period(45_000, None),
            week: period(1_200_000, Some(14.0)),
            last_week: 0,
        });
        assert_eq!(talk(&look).as_deref(), Some("Today: 45k. Week: 1.2M, $14."));
        look.tokens.as_mut().unwrap().today = period(0, None);
        assert_eq!(talk(&look), None, "a day of no tokens has no figure");
    }

    /// The disguise off (App::disguise): unmask, the user's and forced,
    /// said at once - at midnight, 1 s after a line - its {minutes} and
    /// {count} the minutes it was on, once; four a day, the fifth dropped
    /// until the next day. Muted, not said. The built-in skin has its own,
    /// as its toggle works as a pack's does.
    #[test]
    fn an_unmask_is_said_once_with_its_minutes() {
        let b = json!({ "events": [
            { "id": "unmask", "pri": "P2", "mood": "smug", "killer": ["{minutes} minutes plain ({count})."] },
        ] });
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let look = Look::default();
        let night = NOON + 12 * H;
        let mut e = Engine::new(State::default(), 1, NOON);
        e.ended(&at(night - 1000));
        let ev = Ev {
            id: "unmask",
            count: 1,
            n: Some(12),
            minutes: Some(12),
            user: true,
            force: true,
            ..Ev::default()
        };
        e.emit(ev.clone(), &words, &at(night));
        let l = e.pump(&look, &words, None, &at(night)).unwrap();
        assert_eq!(
            (l.text.as_str(), l.mood, l.pri),
            ("12 minutes plain (12).", Mood::Smug, Pri::P2)
        );
        e.ended(&at(night));
        assert!(
            e.pump(&look, &words, None, &at(night + 1000)).is_none(),
            "once"
        );
        for i in 1..4 {
            e.emit(ev.clone(), &words, &at(night));
            assert_eq!(e.pend.len(), i, "unmask {}", i + 1);
        }
        e.emit(ev.clone(), &words, &at(night));
        assert_eq!(e.pend.len(), 3, "the fifth today");
        e.emit(ev.clone(), &words, &at(night + 24 * H));
        assert_eq!(e.pend.len(), 4, "the next day");
        e.pend.clear();
        e.mute(night + 48 * H);
        e.emit(ev.clone(), &words, &at(night + 25 * H));
        assert!(e.pend.is_empty(), "muted");
        // the built-in skin's own, its toggle as a pack's
        let default = Skin::default();
        let dw = Words::of(&default, &ph);
        let mut d = Engine::new(State::default(), 1, NOON);
        d.ended(&at(night - 1000));
        d.emit(ev.clone(), &dw, &at(night));
        let l = d.pump(&look, &dw, None, &at(night)).unwrap();
        assert_eq!(l.text, "Out of Panel view after 12 min.");
    }

    /// Morning once a day from 08:00, none of its lines saying morning
    /// past noon; late once a night past 23:30, with the user there.
    #[test]
    fn morning_and_late_come_once_from_the_clock() {
        let b = pokes();
        let sec = BTreeMap::new();
        let ph = Phrases::default();
        let words = Words {
            bank: &b,
            max: 95,
            sections: &sec,
            phrases: &ph,
        };
        let look = Look::default();
        let mut e = Engine::new(State::default(), 1, NOON);
        let ids = |v: Vec<Ev>| v.iter().map(|x| x.id).collect::<Vec<_>>();
        // 07:00: no morning yet
        assert!(e.clock_events(&at(NOON - 5 * H), true).is_empty());
        let evs = e.clock_events(&at(NOON), false);
        assert_eq!(ids(evs.clone()), ["morning"]);
        assert!(e.clock_events(&at(NOON + H), true).is_empty(), "once a day");
        for x in evs {
            e.emit(x, &words, &at(NOON));
        }
        let l = e.pump(&look, &words, None, &at(NOON)).unwrap();
        assert_eq!(l.text, "Up at 12:00.");
        // 23:40, the user there: late, once; after midnight, the same night
        let late = NOON + 11 * H + 40 * MIN;
        assert!(e.clock_events(&at(late), false).is_empty(), "nobody there");
        let evs = e.clock_events(&at(late), true);
        assert_eq!(ids(evs.clone()), ["late"]);
        assert!(e.clock_events(&at(late + 10 * MIN), true).is_empty());
        e.ended(&at(late - H));
        for x in evs {
            e.emit(x, &words, &at(late));
        }
        let l = e.pump(&look, &words, None, &at(late)).unwrap();
        assert_eq!(l.text, "It is 23:40.");
        // the next morning
        assert_eq!(ids(e.clock_events(&at(NOON + 21 * H), true)), ["morning"]);
    }
}
