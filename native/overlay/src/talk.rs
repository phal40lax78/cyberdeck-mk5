// The character's dialog hub (0.12.1): a click on the character opens a
// box of up to nine rows, each a node of the skin's `dialog` section
// (lines.json, docs/skin-pack.md "dialog"). The pick is the talk's one real
// choice: the row stays lit a moment and the box is cut, a beat of empty
// box follows (the clip's: ~60 ms held, ~100 ms empty, no glitch), and the
// node's turns run as a monologue - one box a turn, its speaker the skin's
// voice or, for a `you` turn, the user's character - then the node's `go`
// chains to the next, until the chain ends and the talk closes. A node may
// end on an `ask`: one row (cyan, or gold as `main`) under its last box that, picked, goes to
// the ask's node instead, and left alone for `ASK_MS` is cut and the
// node's `go` taken, the answer skipped. A node may carry a report: lines
// the engine builds from the snapshot when the node is entered (usage, the
// chats, the machine), the pack supplying only the text around the
// engine's slots.
//
// The engine opens one node itself, with no hub: `weekly` (WEEKLY), as the
// week's usage passes each 5% step (events.rs `weekly`). Its turns, and its
// chain's, fill the usage slots ({provider} {percent} {left} {reset_time})
// from that window; a turn with a slot it has no value for is not said.
//
// The pacing is the game's, measured off its footage (docs/skin-pack.md
// "dialog"), and the talk's own, not speech.rs's: a box is held by its
// length and cut, the box stays empty a moment, then the next turn comes.
// There is no cap on a hold; a click on the box hurries
// the turn.
//
// Pure: it touches no window, timer or clock. Time and the snapshot are
// arguments (Facts), the glue is app/dialog.rs. The skin's section is
// checked once as it loads (load); one that fails is logged and the
// built-in one stands in (dialog).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::clock::{self, Wall};
use crate::hud::{self, Reply};
use crate::model::{self, eq, is_in};
use crate::pick::fill;
use crate::selflog;
use crate::skin::{Mood, Skin};
use crate::speech;

/// Rows at most: the picker's keys are 1-9.
const MAX_REPLIES: usize = 9;
/// Usage lines at most in a report: one box each.
const MAX_USAGE: usize = 6;
/// Chats named in a report line, the rest counted as `+N`.
const NAMED: usize = 2;
/// The node ids that are the engine's: the hub, and the talk's end.
const HUB: &str = "hub";
const NONE: &str = "none";
/// The node the engine opens at the week's every 5% (App::talk_weekly).
pub const WEEKLY: &str = "weekly";

/// A box is held `TALK_BASE_MS` and `TALK_CH_MS` a character, `TALK_FLOOR_MS`
/// at the least, with no cap (the game's subtitles: 125 characters hold
/// more than eleven seconds).
pub const TALK_FLOOR_MS: i64 = 1300;
pub const TALK_BASE_MS: i64 = 150;
pub const TALK_CH_MS: i64 = 90;
/// The box empty between one turn and the next.
pub const TALK_GAP_MS: i64 = 130;
/// A pick, the clip's: the row held lit ~60 ms (the picker still up), the
/// box cut, ~100 ms empty before the next line; no glitch.
pub const PICK_HELD_MS: i64 = 60;
pub const PICK_BEAT_MS: i64 = 100;
/// An ask's row stays up this long at the least from when it comes, its box
/// held longer if its length says so, before it is let go.
pub const ASK_MS: i64 = 5000;

/// How long a box of `chars` characters is held before it is cut.
pub fn hold_ms(chars: usize) -> i64 {
    (TALK_BASE_MS + TALK_CH_MS * chars as i64).max(TALK_FLOOR_MS)
}

/// A row of the hub: its text, whether it is gold (`main`) or cyan
/// (`optional`), and the node it goes to.
#[derive(Clone, Debug, PartialEq)]
pub struct Opt {
    pub t: String,
    pub primary: bool,
    pub go: String,
}

/// What a node reports, built from the snapshot as it is entered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    Usage,
    Gigs,
    Deck,
    Tokens,
}

/// One box of a node's words: the skin's voice, or the user's character
/// (`you`, the dialog's name for them).
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub you: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub say: Vec<Turn>,
    pub mood: Option<String>,
    /// the node it chains to once read; none ends the talk
    pub go: Option<String>,
    /// a cyan row under the last box, its node taken in place of `go` if
    /// it is picked in time
    pub ask: Option<Opt>,
    pub report: Option<Report>,
    /// the report's templates by kind, the first that fills used
    pub lines: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub say: String,
    /// the user's character: with it the picked row is spoken first, and
    /// a node may have `you` turns
    pub you: Option<String>,
    pub mood: Option<String>,
    pub rows: Vec<Opt>,
    pub nodes: BTreeMap<String, Node>,
    /// the skin's maxChars: a report box longer is wrapped onto more boxes
    /// (chat names are said whole, so a long one would overflow)
    pub max: usize,
}

/// What the report builders read: the snapshot, and the time and wall
/// clock the words are said at.
pub struct Facts<'a> {
    pub snap: &'a Value,
    pub now_ms: i64,
    pub wall: Wall<'a>,
}

/// What an input did to the talk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// nothing to draw
    Stay,
    /// a new turn, stage or node: drawn anew
    Moved,
    /// the talk is over
    Close,
}

/// Where the box is in its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// a turn on show (the hub's last waits for a pick)
    Say,
    /// the box empty between two turns
    Gap,
    /// a row picked, lit
    Held,
    /// the rows cut, the box empty
    Cut,
}

/// The row picked and where it goes.
#[derive(Clone, Debug)]
struct Pick {
    row: usize,
    go: String,
    /// the row's text, spoken first by `you`
    echo: Option<String>,
}

/// The talk under way: the node on show, its turns, its rows.
#[derive(Clone, Debug)]
pub struct Talk {
    /// bumps on every node entered: the box's key, `talk:{n}`
    pub n: u64,
    /// "hub" or a node id
    pub node: String,
    /// the rows, ids "0".."8"; none in a node
    pub replies: Vec<Reply>,
    pub mood: Option<String>,
    turns: Vec<Turn>,
    i: usize,
    you: Option<String>,
    stage: Stage,
    /// when the stage began, epoch ms
    at: i64,
    /// where each row goes
    gos: Vec<String>,
    /// where the node goes after its last turn; none is the end
    go: Option<String>,
    pick: Option<Pick>,
    /// the slots its turns fill; none for the hub's talk
    vars: Vars,
}

/// A talk's slots by name.
pub type Vars = BTreeMap<&'static str, String>;

impl Talk {
    /// The hub, from `now`.
    pub fn open(d: &Dialog, now: i64) -> Talk {
        let turns = speech::split_turn(&d.say)
            .into_iter()
            .map(|text| Turn { you: false, text })
            .collect();
        let mut t = Talk::start(HUB, 1, now, turns, d);
        t.replies = d
            .rows
            .iter()
            .enumerate()
            .map(|(i, o)| Reply {
                id: i.to_string(),
                label: o.t.clone(),
                primary: o.primary,
            })
            .collect();
        t.gos = d.rows.iter().map(|o| o.go.clone()).collect();
        t
    }

    /// Node `id` opened by the engine, from `now`, no hub before it: its
    /// turns and its chain's filled from `vars`. None with no such node, or
    /// none of its turns filled.
    pub fn at(d: &Dialog, id: &str, now: i64, vars: Vars, f: &Facts) -> Option<Talk> {
        enter(d, id, 1, now, None, &vars, f)
    }

    fn start(node: &str, n: u64, at: i64, turns: Vec<Turn>, d: &Dialog) -> Talk {
        Talk {
            n,
            node: node.into(),
            replies: Vec::new(),
            mood: d.mood.clone(),
            // load refuses a node with no words
            turns,
            i: 0,
            you: d.you.clone(),
            stage: Stage::Say,
            at,
            gos: Vec::new(),
            go: None,
            pick: None,
            vars: Vars::new(),
        }
    }

    /// The turn on show.
    pub fn turn(&self) -> &str {
        &self.turns[self.i].text
    }

    /// Who says it: the user's character for a `you` turn, else none (the
    /// skin's voice).
    pub fn speaker(&self) -> Option<&str> {
        self.turns[self.i]
            .you
            .then_some(self.you.as_deref())
            .flatten()
    }

    #[cfg(test)]
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The last turn is up.
    pub fn last(&self) -> bool {
        self.i + 1 == self.turns.len()
    }

    /// The box shows nothing: between two turns, or the rows cut.
    pub fn blank(&self) -> bool {
        matches!(self.stage, Stage::Gap | Stage::Cut)
    }

    /// The rows show: on the hub's last turn, and through the pick.
    pub fn rows_up(&self) -> bool {
        !self.replies.is_empty() && self.last() && matches!(self.stage, Stage::Say | Stage::Held)
    }

    /// A pick is under way: input is ignored.
    pub fn picking(&self) -> bool {
        matches!(self.stage, Stage::Held | Stage::Cut)
    }

    /// The row picked, while it is being held.
    pub fn picked(&self) -> Option<usize> {
        self.pick.as_ref().map(|p| p.row)
    }

    /// Whether row `i` can be picked now.
    pub fn can_pick(&self, i: usize) -> bool {
        self.stage == Stage::Say && self.rows_up() && i < self.gos.len()
    }

    /// When the stage ends on its own; never for the hub waiting on a pick,
    /// and an ask's box not before its row has been up `ASK_MS` (the row
    /// comes once the line is said, hud::rows_wait_ms).
    fn due(&self) -> Option<i64> {
        let chars = self.turn().chars().count();
        let hold = hold_ms(chars);
        let ms = match self.stage {
            Stage::Say if !self.replies.is_empty() && self.last() => {
                if self.node == HUB {
                    return None;
                }
                hold.max(hud::rows_wait_ms(chars) + ASK_MS)
            }
            Stage::Say => hold,
            Stage::Gap => TALK_GAP_MS,
            Stage::Held => PICK_HELD_MS,
            Stage::Cut => PICK_BEAT_MS,
        };
        Some(self.at + ms)
    }

    /// When the box next changes on its own.
    pub fn wake(&self) -> Option<i64> {
        self.due()
    }

    /// Row `i` picked: held lit from now. Only on the hub's last turn, or
    /// an ask's while it is up.
    pub fn pick(&mut self, i: usize, f: &Facts) -> Step {
        if !self.can_pick(i) {
            return Step::Stay;
        }
        self.pick = Some(Pick {
            row: i,
            go: self.gos[i].clone(),
            echo: self.you.is_some().then(|| self.replies[i].label.clone()),
        });
        self.stage = Stage::Held;
        self.at = f.now_ms;
        Step::Moved
    }

    /// The box clicked: the turn on show is over at once (no gap), and the
    /// next begins; on a node's last turn, the node it chains to, or the
    /// end. The hub waiting on a pick, an ask's box (only its row or its
    /// time ends it), and a pick under way ignore it.
    pub fn click(&mut self, d: &Dialog, f: &Facts) -> Step {
        match self.stage {
            Stage::Say if !self.replies.is_empty() && self.last() => Step::Stay,
            Stage::Say | Stage::Gap => self.next(d, f.now_ms, f),
            Stage::Held | Stage::Cut => Step::Stay,
        }
    }

    /// The clock: the stages `now` has passed moved through, each begun
    /// where the one before ended, not at a late clock's `now`.
    pub fn tick(&mut self, d: &Dialog, f: &Facts) -> Step {
        let mut moved = false;
        while let Some(due) = self.due().filter(|&t| f.now_ms >= t) {
            if self.step(d, due, f) == Step::Close {
                return Step::Close;
            }
            moved = true;
        }
        if moved { Step::Moved } else { Step::Stay }
    }

    /// The stage that ended at `t` given way to the next.
    fn step(&mut self, d: &Dialog, t: i64, f: &Facts) -> Step {
        let next = match self.stage {
            Stage::Say if self.last() && self.go.is_none() => return Step::Close,
            Stage::Say => Stage::Gap,
            Stage::Gap => return self.next(d, t, f),
            Stage::Held => Stage::Cut,
            Stage::Cut => {
                let p = self.pick.take().expect("a pick is being shown");
                return self.goto(d, &p.go, t, p.echo, f);
            }
        };
        self.stage = next;
        self.at = t;
        Step::Moved
    }

    /// The turn after this one, begun at `t`; after the last, the node it
    /// chains to, or the end.
    fn next(&mut self, d: &Dialog, t: i64, f: &Facts) -> Step {
        if !self.last() {
            self.i += 1;
            self.stage = Stage::Say;
            self.at = t;
            return Step::Moved;
        }
        match self.go.clone() {
            Some(go) => self.goto(d, &go, t, None, f),
            None => Step::Close,
        }
    }

    fn goto(&mut self, d: &Dialog, id: &str, at: i64, echo: Option<String>, f: &Facts) -> Step {
        match enter(d, id, self.n + 1, at, echo, &self.vars, f) {
            Some(t) => {
                *self = t;
                Step::Moved
            }
            None => Step::Close,
        }
    }

    /// The stage begun `ms` earlier, so the clock finds it due: a test's
    /// way past the waits.
    #[cfg(test)]
    pub fn age(&mut self, ms: i64) {
        self.at -= ms;
    }
}

/// Node `id` entered as the talk's `n`th, from `at`: the picked row first
/// if `you` spoke it, the node's turns, its report; None for the talk's end.
fn enter(
    d: &Dialog,
    id: &str,
    n: u64,
    at: i64,
    echo: Option<String>,
    vars: &Vars,
    f: &Facts,
) -> Option<Talk> {
    if id == NONE {
        return None;
    }
    let node = d.nodes.get(id)?;
    let mut turns: Vec<Turn> = echo
        .into_iter()
        .map(|text| Turn { you: true, text })
        .collect();
    if vars.is_empty() {
        turns.extend(node.say.iter().cloned());
    } else {
        turns.extend(node.say.iter().filter_map(|t| {
            Some(Turn {
                you: t.you,
                text: fill(&t.text, vars)?,
            })
        }));
    }
    if turns.is_empty() && node.report.is_none() {
        return None;
    }
    if let Some(r) = &node.report {
        turns.extend(
            speech::split_turn(&report(r, node, f))
                .iter()
                .flat_map(|t| wrap(t, d.max))
                .map(|text| Turn { you: false, text }),
        );
    }
    let mut t = Talk::start(id, n, at, turns, d);
    t.vars = vars.clone();
    if node.mood.is_some() {
        t.mood = node.mood.clone();
    }
    t.go = node.go.clone();
    if let Some(a) = &node.ask {
        t.replies = vec![Reply {
            id: "0".into(),
            label: a.t.clone(),
            primary: a.primary,
        }];
        t.gos = vec![a.go.clone()];
    }
    Some(t)
}

// ---- loading -----------------------------------------------------------------

/// The skin's dialog: its own `dialog` section if it has one that passes
/// [load], else the built-in's. A section that fails is logged once, here,
/// at the skin's load.
pub fn dialog(skin: &Skin) -> Dialog {
    if let Some(v) = skin.bank.get("dialog") {
        match load(v, skin.id()) {
            Ok(mut d) => {
                d.max = skin.manifest.max_chars as usize;
                return d;
            }
            // load's reason already starts with the pack's id
            Err(e) => selflog::line(&format!("dialog: {e}")),
        }
    }
    Skin::default()
        .bank
        .get("dialog")
        .and_then(|v| load(v, "default").ok())
        .map(|mut d| {
            d.max = skin.manifest.max_chars as usize;
            d
        })
        .expect("the built-in lines.json carries a valid dialog")
}

/// A `dialog` section checked and read; the reason it is refused, else.
/// `id` is the pack's, for the messages' sake only.
pub fn load(v: &Value, id: &str) -> Result<Dialog, String> {
    let e = |m: String| format!("{id}: {m}");
    let o = v.as_object().ok_or_else(|| e("not an object".into()))?;
    let say = words(o.get("say")).ok_or_else(|| e("say: no words".into()))?;
    if o.contains_key("again") {
        return Err(e("again: gone, the hub never comes back".into()));
    }
    let you = match o.get("you") {
        None | Some(Value::Null) => None,
        Some(Value::String(y)) if !y.trim().is_empty() => Some(y.trim().to_string()),
        Some(_) => return Err(e("you: a name".into())),
    };
    let mood = mood_of(o.get("mood")).map_err(|m| e(format!("mood: {m}")))?;
    let nodes = match o.get("nodes") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Object(n)) => n.iter().collect(),
        Some(_) => return Err(e("nodes: not an object".into())),
    };
    let known = |go: &str| go == NONE || nodes.iter().any(|(k, _)| k.as_str() == go);
    let rows = opts(o.get("rows"), &known).map_err(|m| e(format!("rows: {m}")))?;
    if rows.is_empty() {
        return Err(e("rows: none".into()));
    }
    let mut out = BTreeMap::new();
    for &(k, n) in &nodes {
        if k == HUB || k == NONE {
            return Err(e(format!("node {k}: the name is the engine's")));
        }
        let node = node(n, you.is_some(), &known).map_err(|m| e(format!("node {k}: {m}")))?;
        out.insert(k.clone(), node);
    }
    for k in out.keys() {
        // a chain that comes back round would never end
        let mut at = k;
        for _ in 0..=out.len() {
            match out[at].go.as_ref() {
                Some(go) => at = go,
                None => break,
            }
            if at == k {
                return Err(e(format!("node {k}: go comes back round to it")));
            }
        }
    }
    Ok(Dialog {
        say,
        you,
        mood,
        rows,
        nodes: out,
        max: usize::MAX,
    })
}

/// `text` cut at its spaces into boxes of `max` characters at most; a word
/// longer than a box is cut where the box ends.
pub(crate) fn wrap(text: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let mut out = Vec::new();
    let mut cur = String::new();
    for w in text.split(' ') {
        let mut w = w.to_string();
        loop {
            let (cn, wn) = (cur.chars().count(), w.chars().count());
            let need = if cur.is_empty() { wn } else { cn + 1 + wn };
            if need <= max {
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(&w);
                break;
            }
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            let head: String = w.chars().take(max).collect();
            w = w.chars().skip(max).collect();
            out.push(head);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A string, or a list of them joined by `\n`, with a turn at least.
fn words(v: Option<&Value>) -> Option<String> {
    let text = match v? {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| x.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()?
            .join("\n"),
        _ => return None,
    };
    (!speech::split_turn(&text).is_empty()).then_some(text)
}

fn mood_of(v: Option<&Value>) -> Result<Option<String>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(m)) if Mood::parse(m).is_some() => Ok(Some(m.clone())),
        Some(m) => Err(format!("no such mood: {m}")),
    }
}

/// The hub's rows: at most nine, each with text, a kind and a `go` that
/// `known` accepts.
fn opts(v: Option<&Value>, known: &dyn Fn(&str) -> bool) -> Result<Vec<Opt>, String> {
    let list = match v {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a,
        Some(_) => return Err("not a list".into()),
    };
    if list.len() > MAX_REPLIES {
        return Err(format!("{} entries, {MAX_REPLIES} at most", list.len()));
    }
    list.iter()
        .enumerate()
        .map(|(i, r)| {
            let t = r.get("t").and_then(Value::as_str).unwrap_or("").trim();
            if t.is_empty() {
                return Err(format!("{}: no text", i + 1));
            }
            let primary = match r.get("kind").and_then(Value::as_str) {
                Some("main") => true,
                Some("optional") => false,
                _ => return Err(format!("{}: kind is main or optional", i + 1)),
            };
            let go = r.get("go").and_then(Value::as_str).unwrap_or("");
            if !known(go) {
                return Err(format!("{}: no node {go:?}", i + 1));
            }
            Ok(Opt {
                t: t.into(),
                primary,
                go: go.into(),
            })
        })
        .collect()
}

/// A node's `say`: a string, or a list of turns, each a string (the
/// skin's voice) or `{"you": text}` (the user's character, only where the
/// dialog names one); a `\n` in a text starts a turn.
fn turns(v: Option<&Value>, you: bool) -> Result<Vec<Turn>, String> {
    let items = match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(s @ Value::String(_)) => vec![s],
        _ => return Err("say: no words".into()),
    };
    let mut out = Vec::new();
    for x in items {
        let (is_you, text) = match x {
            Value::String(s) => (false, s.as_str()),
            Value::Object(o) if o.len() == 1 && o.get("you").is_some_and(Value::is_string) => {
                if !you {
                    return Err("say: a you turn, but the dialog names no you".into());
                }
                (true, o["you"].as_str().unwrap_or(""))
            }
            _ => return Err("say: a turn is a string or {\"you\": text}".into()),
        };
        out.extend(
            speech::split_turn(text)
                .into_iter()
                .map(|text| Turn { you: is_you, text }),
        );
    }
    if out.is_empty() {
        return Err("say: no words".into());
    }
    Ok(out)
}

fn node(v: &Value, you: bool, known: &dyn Fn(&str) -> bool) -> Result<Node, String> {
    if v.get("opts").is_some() {
        return Err("opts: gone, the hub's rows are the only choice".into());
    }
    let say = turns(v.get("say"), you)?;
    let mood = mood_of(v.get("mood")).map_err(|m| format!("mood: {m}"))?;
    let go = match v.get("go") {
        None | Some(Value::Null) => None,
        Some(Value::String(g)) if known(g) => (g != NONE).then(|| g.clone()),
        Some(g) => return Err(format!("go: no node {g}")),
    };
    let ask = match v.get("ask") {
        None | Some(Value::Null) => None,
        Some(a @ Value::Object(_)) => {
            let t = a.get("t").and_then(Value::as_str).unwrap_or("").trim();
            let go = a.get("go").and_then(Value::as_str).unwrap_or("");
            if t.is_empty() {
                return Err("ask: no text".into());
            }
            if go == NONE || !known(go) {
                return Err(format!("ask: no node {go:?}"));
            }
            let primary = match a.get("kind").and_then(Value::as_str) {
                None | Some("optional") => false,
                Some("main") => true,
                Some(_) => return Err("ask: kind is main or optional".into()),
            };
            Some(Opt {
                t: t.into(),
                primary,
                go: go.into(),
            })
        }
        Some(_) => return Err("ask: {\"t\": text, \"go\": node}".into()),
    };
    let report = match v.get("report") {
        None | Some(Value::Null) => None,
        Some(Value::String(r)) => Some(match r.as_str() {
            "usage" => Report::Usage,
            "gigs" => Report::Gigs,
            "deck" => Report::Deck,
            "tokens" => Report::Tokens,
            other => return Err(format!("report: no such report {other:?}")),
        }),
        Some(_) => return Err("report: not a string".into()),
    };
    let lines = match (report, v.get("lines")) {
        (None, _) => BTreeMap::new(),
        (Some(_), Some(Value::Object(l))) => l
            .iter()
            .map(|(k, t)| {
                let list = t
                    .as_array()
                    .and_then(|a| {
                        a.iter()
                            .map(|x| x.as_str().map(str::to_string))
                            .collect::<Option<Vec<String>>>()
                    })
                    .filter(|l| !l.is_empty())
                    .ok_or_else(|| format!("lines.{k}: a list of templates"))?;
                Ok((k.clone(), list))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?,
        (Some(_), _) => return Err("report: lines are needed".into()),
    };
    if report.is_some() && !lines.contains_key(NONE) {
        return Err("report: lines.none is needed".into());
    }
    Ok(Node {
        say,
        mood,
        go,
        ask,
        report,
        lines,
    })
}

// ---- the reports -------------------------------------------------------------

/// One report line's kind and its slots.
type Items = Vec<(&'static str, BTreeMap<&'static str, String>)>;

/// The report's boxes, `\n` between: each item takes the first template
/// of its kind that fills; an item with none is dropped, and with none
/// left the `none` line is said.
pub fn report(r: &Report, node: &Node, f: &Facts) -> String {
    let items = match r {
        Report::Usage => usage(f),
        Report::Gigs => gigs(f),
        Report::Deck => deck(f),
        Report::Tokens => tokens(f),
    };
    let line = |kind: &str, v: &BTreeMap<&'static str, String>| {
        node.lines.get(kind)?.iter().find_map(|t| fill(t, v))
    };
    let mut boxes: Vec<String> = items.iter().filter_map(|(k, v)| line(k, v)).collect();
    if boxes.is_empty() {
        boxes.extend(line(NONE, &BTreeMap::new()));
    }
    boxes.join("\n")
}

fn header<'a>(f: &'a Facts) -> Option<&'a Value> {
    model::get(f.snap, "header")
}

/// `header.usage`: every window of the providers a row is open for, as the
/// usage bar shows them, in the snapshot's order.
fn usage(f: &Facts) -> Items {
    let mut out = Items::new();
    for u in model::active_usage(f.snap) {
        for w in model::list(u, "windows") {
            if out.len() == MAX_USAGE {
                return out;
            }
            let mut v = BTreeMap::new();
            v.insert("provider", clock::text(u.get("provider")));
            v.insert("window", clock::text(w.get("label")));
            if let Some(p) = clock::ms_of(w.get("percent")) {
                v.insert("percent", p.to_string());
                v.insert("left", (100 - p).max(0).to_string());
            }
            let at = clock::ms_of(w.get("resetsAt"));
            if let Some(t) = reset_phrase(at, f.now_ms, f.wall) {
                v.insert("reset_time", t);
            }
            let kind = if clock::truthy(w.get("limited")) {
                "limited"
            } else {
                "window"
            };
            out.push((kind, v));
        }
    }
    out
}

/// The weekly talk's slots: one usage window, as the usage report fills
/// them.
pub fn usage_vars(u: &crate::events::Usage, f: &Facts) -> Vars {
    let mut v = Vars::new();
    v.insert("provider", u.provider.clone());
    v.insert("window", u.window.clone());
    v.insert("percent", u.percent.to_string());
    v.insert("left", (100 - u.percent).max(0).to_string());
    if let Some(t) = reset_phrase(u.resets_at, f.now_ms, f.wall) {
        v.insert("reset_time", t);
    }
    // new: the token and cost facts of header.tokens, when the host wrote it
    if let Some(t) = tokens_of(f) {
        for (name_t, name_c, key) in [
            ("tokens_week", "cost_week", "week"),
            ("tokens_today", "cost_today", "today"),
        ] {
            // a period with no turn has nothing to say, not "0 tokens, $0.00"
            if let Some(p) = period(t, key).filter(|p| p.turns > 0) {
                v.insert(name_t, count_words(p.tokens));
                if let Some(c) = p.cost {
                    v.insert(name_c, money(c));
                }
            }
        }
    }
    v
}

/// When a window resets, as the slot says it: `in 2h 14m` inside a day,
/// `at Tue 13:00` after. None for none, or one past.
fn reset_phrase(ms: Option<i64>, now: i64, wall: Wall) -> Option<String> {
    let r = clock::reset(ms, now, wall);
    match r.chars().next()? {
        _ if r == "reset" => None,
        c if c.is_ascii_digit() => Some(format!("in {r}")),
        _ => Some(format!("at {r}")),
    }
}

/// `rows`: who needs the user, who is cut off, who works; else how many
/// are open.
fn gigs(f: &Facts) -> Items {
    let mut rows = model::list(f.snap, "rows");
    rows.retain(|r| !model::row_task(r));
    let status = |r: &&Value| model::s(r, "status");
    let of = |pred: &dyn Fn(&str) -> bool| -> Vec<&Value> {
        rows.iter().copied().filter(|r| pred(&status(r))).collect()
    };
    let groups = [
        (
            "waiting",
            of(&|s| is_in(s, &["waiting", "needs-input", "needsInput"])),
        ),
        ("cutoff", of(&|s| eq(s, "cutoff"))),
        ("working", of(&|s| is_in(s, &["busy", "running"]))),
    ];
    let mut out = Items::new();
    for (kind, g) in groups.iter().filter(|(_, g)| !g.is_empty()) {
        let mut v = BTreeMap::new();
        v.insert("count", g.len().to_string());
        let names = names(g);
        if !names.is_empty() {
            v.insert("names", names);
        }
        out.push((*kind, v));
    }
    if out.is_empty() && !rows.is_empty() {
        let mut v = BTreeMap::new();
        v.insert("count", rows.len().to_string());
        out.push(("quiet", v));
    }
    out
}

/// A chat's name: its title, else its project, else its folder. Spoken
/// whole, never cut: the user's ask.
fn name_of(r: &Value) -> String {
    let title = model::s(r, "title");
    if title.is_empty() {
        let p = model::s(r, "project");
        if p.is_empty() {
            let cwd = model::s(r, "cwd");
            cwd.trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("")
                .to_string()
        } else {
            p
        }
    } else {
        title
    }
}

/// Two names, and `+N` for the rest: `chat-a, chat-b +3`.
fn names(rows: &[&Value]) -> String {
    let named: Vec<String> = rows
        .iter()
        .map(|r| name_of(r))
        .filter(|n| !n.is_empty())
        .take(NAMED)
        .collect();
    let rest = rows.len() - named.len();
    let mut out = named.join(", ");
    if !named.is_empty() && rest > 0 {
        out += &format!(" +{rest}");
    }
    out
}

/// `header.tokens`: the Rust host's token and cost sums, an object, or none
/// until its first sum is in.
fn tokens_of<'a>(f: &'a Facts) -> Option<&'a Value> {
    header(f)
        .and_then(|h| model::get(h, "tokens"))
        .filter(|t| t.is_object())
}

/// One period of `header.tokens`: `today`, `week` or `lastWeek`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Period {
    pub(crate) tokens: i64,
    pub(crate) turns: i64,
    /// none when a turn of the period has no price
    pub(crate) cost: Option<f64>,
    saved: Option<f64>,
}

/// A period of `header.tokens`; none unless it is an object with a token
/// count.
pub(crate) fn period(t: &Value, key: &str) -> Option<Period> {
    let p = model::get(t, key).filter(|p| p.is_object())?;
    let num = |k: &str| model::get(p, k).and_then(Value::as_f64);
    Some(Period {
        tokens: clock::ms_of(model::get(p, "tokens"))?,
        turns: clock::ms_of(model::get(p, "turns")).unwrap_or(0),
        cost: num("cost"),
        saved: num("saved"),
    })
}

/// `header.tokens`, new (no PowerShell original; the panel's own): what was
/// spent today, this week against last, the cache's saving, the busiest
/// hour, project and model, and the month the week's pace comes to. No
/// header.tokens, or no turn this week, says nothing.
fn tokens(f: &Facts) -> Items {
    let mut out = Items::new();
    let Some(t) = tokens_of(f) else {
        return out;
    };
    let Some(week) = period(t, "week").filter(|w| w.turns > 0) else {
        return out;
    };
    let cost = |v: &mut BTreeMap<&'static str, String>, c: Option<f64>| {
        if let Some(c) = c {
            v.insert("cost", money(c));
        }
    };
    if let Some(today) = period(t, "today").filter(|d| d.turns > 0) {
        let mut v = BTreeMap::new();
        v.insert("tokens", count_words(today.tokens));
        v.insert("turns", today.turns.to_string());
        cost(&mut v, today.cost);
        out.push(("today", v));
    }
    let last = period(t, "lastWeek").map_or(0, |l| l.tokens);
    let mut v = BTreeMap::new();
    v.insert("tokens", count_words(week.tokens));
    v.insert("turns", week.turns.to_string());
    if last > 0 {
        v.insert("last", count_words(last));
    }
    cost(&mut v, week.cost);
    let diff = week.tokens.abs_diff(last);
    let kind = if last <= 0 {
        "week"
    } else {
        // the change in whole percent, cut not rounded, so that "5" always
        // means the 5% that tells up or down from level
        v.insert("change", (diff * 100 / last as u64).to_string());
        match (diff * 20 >= last as u64, week.tokens > last) {
            (true, true) => "week_up",
            (true, false) => "week_down",
            (false, _) => "week_level",
        }
    };
    out.push((kind, v));
    if let Some(saved) = week.saved.filter(|s| *s > 0.0) {
        let mut v = BTreeMap::new();
        v.insert("saved", money(saved));
        cost(&mut v, week.cost);
        out.push(("saved", v));
    }
    // the hour is said as the clock shows it on the hour (`14:00`): the
    // clock helper behind pick.rs's {time} is a private hh:mm of an
    // instant, and no instant is at hand
    if let Some(h) = clock::ms_of(model::get(t, "hour")).filter(|h| (0..24).contains(h)) {
        let mut v = BTreeMap::new();
        v.insert("hour", format!("{h:02}:00"));
        out.push(("hour", v));
    }
    let top = |key: &str| {
        let o = model::get(t, key).filter(|o| o.is_object())?;
        let name = model::s(o, "name");
        let share = clock::ms_of(model::get(o, "share"))?;
        (!name.is_empty()).then(|| (name, share.to_string()))
    };
    if let Some((name, share)) = top("project") {
        let mut v = BTreeMap::new();
        v.insert("project", name);
        v.insert("share", share);
        out.push(("project", v));
    }
    if let Some((name, share)) = top("model") {
        let mut v = BTreeMap::new();
        v.insert("model", model_words(&name));
        v.insert("share", share);
        out.push(("model", v));
    }
    if let Some(c) = week.cost.filter(|c| *c > 0.0) {
        let mut v = BTreeMap::new();
        v.insert("cost", money(c * 30.0 / 7.0));
        out.push(("month", v));
    }
    out
}

/// A token count as it is spoken, new: Format-ChatUsageCount's steps
/// (usagehist::format_count: `12.3k` to 99.9k, `123k` to 999k, `4.1M`, `123M`)
/// carried on to `B` from a billion, a trailing `.0` dropped (`45k`, not
/// `45.0k`).
pub(crate) fn count_words(n: i64) -> String {
    let n = n.max(0);
    if n < 1000 {
        return n.to_string();
    }
    let units = [(1_000, "k"), (1_000_000, "M"), (1_000_000_000, "B")];
    for (i, (div, unit)) in units.into_iter().enumerate() {
        // 99.95 and 999.5 of the unit: where the rounding of one step
        // reaches the next
        if n < div * 9995 / 100 {
            let t = (n * 10 + div / 2) / div;
            return if t % 10 == 0 {
                format!("{}{unit}", t / 10)
            } else {
                format!("{}.{}{unit}", t / 10, t % 10)
            };
        }
        if n < div * 9995 / 10 || i == units.len() - 1 {
            return format!("{}{unit}", (n + div / 2) / div);
        }
    }
    unreachable!("the last unit takes every count")
}

/// A cost as it is spoken, new: `$3.20` under ten dollars, whole dollars
/// with thousands commas from ten (`$1,234`), never `$0.00` for a cost
/// above nothing.
pub(crate) fn money(x: f64) -> String {
    if x > 0.0 && x < 0.005 {
        return "under $0.01".into();
    }
    if x < 9.995 {
        return format!("${x:.2}");
    }
    let digits = (x.round() as i64).to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("${out}")
}

/// A model id as it is spoken, new: `claude-fable-5-2` is `Fable 5.2`,
/// `claude-haiku-4-5-20251001` `Haiku 4.5`, `claude-opus-5` `Opus 5`. An id
/// of another shape is said as it is.
fn model_words(id: &str) -> String {
    if id.starts_with("claude-") {
        chatq_overlay_collect::words::model_words(id)
    } else {
        id.into()
    }
}

/// `header.sys`: the memory, and the data folder's drive.
fn deck(f: &Facts) -> Items {
    let Some(sys) = header(f)
        .and_then(|h| model::get(h, "sys"))
        .filter(|s| s.is_object())
    else {
        return Items::new();
    };
    let num = |k: &str| sys.get(k).and_then(Value::as_f64);
    let mut out = Items::new();
    if let Some(p) = num("memPct") {
        let mut v = BTreeMap::new();
        v.insert("percent", (p.round() as i64).to_string());
        if let Some(x) = num("memFreeGB") {
            v.insert("free", gb(x));
        }
        if let Some(x) = num("memTotalGB") {
            v.insert("total", gb(x));
        }
        out.push(("memory", v));
    }
    if let (Some(free), Some(total)) = (num("diskFreeGB"), num("diskTotalGB")) {
        let mut v = BTreeMap::new();
        v.insert("drive", clock::text(sys.get("diskDrive")));
        v.insert("free", gb(free));
        v.insert("total", gb(total));
        out.push(("disk", v));
    }
    out
}

/// Gigabytes to one place, a trailing `.0` dropped: `11.8`, `32`.
fn gb(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, NaiveDateTime};
    use serde_json::json;

    const NOW: i64 = 1_800_000_000_000;
    /// A pick from its press to the node's first turn.
    const PICKED: i64 = PICK_HELD_MS + PICK_BEAT_MS;

    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::from_timestamp_millis(ms).unwrap().naive_utc()
    }

    fn facts(snap: &Value, now_ms: i64) -> Facts<'_> {
        Facts {
            snap,
            now_ms,
            wall: &utc,
        }
    }

    fn sample() -> Value {
        json!({
            "say": "Hub.",
            "you": "V",
            "mood": "idle",
            "rows": [
                { "t": "Usage", "kind": "main", "go": "usage" },
                { "t": "Chat", "kind": "optional", "go": "chat" },
            ],
            "nodes": {
                "usage": { "say": "Usage.", "mood": "pleased", "report": "usage",
                    "lines": { "window": ["{provider} {window}: {percent}%, resets {reset_time}.",
                                          "{provider} {window}: {percent}%."],
                               "limited": ["{provider} {window} is out."],
                               "none": ["No usage."] } },
                "chat": { "say": ["One.", { "you": "Two." }, "Three."], "go": "more" },
                "more": { "say": "More.", "mood": "angry" },
            }
        })
    }

    fn dialog_of(v: &Value) -> Dialog {
        load(v, "test").unwrap()
    }

    /// The talk with row `i` picked at NOW, run through the pick to the
    /// node's first turn, which came up at `NOW + PICKED`.
    fn into(d: &Dialog, i: usize) -> Talk {
        let snap = json!({});
        let mut t = Talk::open(d, NOW);
        assert_eq!(t.pick(i, &facts(&snap, NOW)), Step::Moved);
        assert_eq!(t.tick(d, &facts(&snap, NOW + PICKED)), Step::Moved);
        assert_eq!(t.stage(), Stage::Say);
        t
    }

    /// The hub says its words and lists its rows - gold for `main`, cyan
    /// for `optional` - once its last turn is up, and waits there.
    #[test]
    fn the_hub_opens_with_its_rows_gold_and_cyan() {
        let d = dialog_of(&sample());
        let snap = json!({});
        let mut t = Talk::open(&d, NOW);
        assert_eq!((t.n, t.node.as_str(), t.turn()), (1, "hub", "Hub."));
        assert!(t.last() && t.rows_up() && !t.blank() && !t.picking());
        assert_eq!(t.speaker(), None, "the skin's voice");
        assert_eq!(t.mood.as_deref(), Some("idle"));
        let rows: Vec<_> = t
            .replies
            .iter()
            .map(|r| (r.id.as_str(), r.label.as_str(), r.primary))
            .collect();
        assert_eq!(rows, [("0", "Usage", true), ("1", "Chat", false)]);
        assert_eq!(t.wake(), None, "the hub waits for a pick");
        assert_eq!(t.tick(&d, &facts(&snap, NOW + 999_999)), Step::Stay);
        assert_eq!(t.click(&d, &facts(&snap, NOW + 5)), Step::Stay);
    }

    /// A box is held 1300 ms at the least, else 150 ms and 90 a character,
    /// and nothing caps it.
    #[test]
    fn a_box_is_held_1300_ms_at_least_then_90_ms_a_character_with_no_cap() {
        assert_eq!(hold_ms(0), TALK_FLOOR_MS);
        assert_eq!(hold_ms(12), 1300, "150 + 1080 is under the floor");
        assert_eq!(hold_ms(13), 1320);
        assert_eq!(hold_ms(95), 150 + 90 * 95);
        assert_eq!(hold_ms(125), 11_400);
        assert_eq!(hold_ms(1000), 90_150);
        assert_eq!(
            (TALK_FLOOR_MS, TALK_BASE_MS, TALK_CH_MS, TALK_GAP_MS),
            (1300, 150, 90, 130)
        );
    }

    /// A pick, the clip's: the row held lit 60 ms, the rows cut and the box
    /// empty 100 ms, then the node starts. Keys and clicks do nothing in
    /// between, and each stage has its wake.
    #[test]
    fn a_pick_holds_60_ms_cuts_and_waits_100_ms_with_input_ignored() {
        let d = dialog_of(&sample());
        let snap = json!({});
        let mut t = Talk::open(&d, NOW);
        let f = |ms: i64| facts(&snap, NOW + ms);
        assert!(t.can_pick(1) && !t.can_pick(2));
        assert_eq!(t.pick(1, &f(0)), Step::Moved);
        assert_eq!(
            (t.stage(), t.picked(), t.node.as_str()),
            (Stage::Held, Some(1), "hub")
        );
        assert!(t.rows_up() && t.picking() && !t.blank());
        assert_eq!(t.wake(), Some(NOW + 60));
        // nothing moves it: not a pick, a click, nor the clock before its time
        assert_eq!(t.pick(0, &f(10)), Step::Stay);
        assert_eq!(t.click(&d, &f(10)), Step::Stay);
        assert_eq!(t.tick(&d, &f(59)), Step::Stay);
        assert_eq!(t.picked(), Some(1), "the first pick stands");

        assert_eq!(t.tick(&d, &f(60)), Step::Moved);
        assert_eq!(t.stage(), Stage::Cut);
        assert!(t.blank() && !t.rows_up() && t.picking());
        assert_eq!(t.wake(), Some(NOW + 160));
        assert_eq!(t.pick(0, &f(100)), Step::Stay);
        assert_eq!(t.click(&d, &f(100)), Step::Stay);
        assert_eq!(t.tick(&d, &f(159)), Step::Stay);
        assert_eq!(t.node, "hub");

        assert_eq!(t.tick(&d, &f(160)), Step::Moved);
        assert_eq!((t.n, t.node.as_str(), t.stage()), (2, "chat", Stage::Say));
        assert!(!t.picking() && t.picked().is_none());
        assert_eq!(t.wake(), Some(NOW + 160 + hold_ms(4)));
    }

    /// With a `you`, the picked row is spoken first by them, then the
    /// node's turns, each by its own speaker; the node's mood wins over
    /// the hub's.
    #[test]
    fn the_picked_row_is_echoed_by_you_then_each_turn_has_its_speaker() {
        let d = dialog_of(&sample());
        let mut t = into(&d, 1);
        let snap = json!({});
        let mut seen = Vec::new();
        for k in 0..4 {
            seen.push((t.turn().to_string(), t.speaker().map(str::to_string)));
            let at = t.wake().unwrap() + TALK_GAP_MS;
            assert_eq!(t.tick(&d, &facts(&snap, at)), Step::Moved, "turn {k}");
        }
        assert_eq!(
            seen,
            [
                ("Chat".to_string(), Some("V".to_string())),
                ("One.".into(), None),
                ("Two.".into(), Some("V".into())),
                ("Three.".into(), None),
            ]
        );
        // the last of the chat node gave way to the node it chains to
        assert_eq!((t.n, t.node.as_str(), t.turn()), (3, "more", "More."));
        assert_eq!(t.mood.as_deref(), Some("angry"));
        assert_eq!(t.speaker(), None, "no echo when chained");
    }

    /// With no `you` there is no echo, and the first box is the node's.
    #[test]
    fn without_a_you_there_is_no_echo() {
        let d = dialog_of(&json!({
            "say": "Hub.", "rows": [{ "t": "Go", "kind": "main", "go": "n" }],
            "nodes": { "n": { "say": "N." } }
        }));
        assert!(d.you.is_none());
        let t = into(&d, 0);
        assert_eq!((t.node.as_str(), t.turn(), t.speaker()), ("n", "N.", None));
        assert!(t.last());
    }

    /// When `into` starts the node.
    const AT: i64 = NOW + PICKED;

    fn asking() -> Dialog {
        dialog_of(&json!({
            "say": "Hub.", "rows": [{ "t": "Go", "kind": "main", "go": "q" }],
            "nodes": {
                "q": { "say": ["One.", "Two."], "go": "skip",
                       "ask": { "t": "Why?", "go": "why" } },
                "why": { "say": "Because." },
                "skip": { "say": "Anyway." }
            }
        }))
    }

    /// An ask's cyan row is up under the node's last box only, for
    /// ASK_MS; picked, it runs the pick and goes to its node.
    #[test]
    fn a_picked_ask_goes_to_its_answer() {
        let (d, snap) = (asking(), json!({}));
        let mut t = into(&d, 0);
        assert_eq!(t.turn(), "One.");
        assert!(!t.rows_up() && !t.can_pick(0));
        t.age(hold_ms(4));
        t.tick(&d, &facts(&snap, AT));
        t.age(TALK_GAP_MS);
        t.tick(&d, &facts(&snap, AT));
        assert_eq!(t.turn(), "Two.");
        assert!(t.rows_up());
        assert_eq!(t.replies[0].label, "Why?");
        assert!(!t.replies[0].primary, "an ask is cyan");
        assert_eq!(
            t.click(&d, &facts(&snap, AT)),
            Step::Stay,
            "a box click waits"
        );
        t.age(ASK_MS - 1);
        assert_eq!(t.tick(&d, &facts(&snap, AT)), Step::Stay, "up for ASK_MS");
        assert_eq!(t.pick(0, &facts(&snap, AT)), Step::Moved);
        t.tick(&d, &facts(&snap, AT + PICKED));
        assert_eq!((t.node.as_str(), t.turn()), ("why", "Because."));
        assert!(t.replies.is_empty());
    }

    /// The engine's own node: opened with no hub, its turns and its
    /// chain's filled from the talk's slots, a turn whose slot has no value
    /// left out; no such node, or nothing it can say, no talk.
    #[test]
    fn the_engine_opens_a_node_with_its_slots() {
        let d = dialog_of(&json!({
            "say": "Hub.", "rows": [{ "t": "Go", "kind": "main", "go": "weekly" }],
            "nodes": {
                "weekly": { "say": ["Weekly.", "Resets {reset_time}."],
                            "ask": { "t": "Anything.", "kind": "main", "go": "joke" },
                            "go": "report" },
                "joke": { "say": "Ha.", "go": "report" },
                "report": { "say": "{provider}: {percent}%." },
                "bare": { "say": "{reset_time}" }
            }
        }));
        let snap = json!({});
        let f = facts(&snap, NOW);
        let u = crate::events::Usage {
            provider: "Claude".into(),
            window: "week".into(),
            percent: 35,
            limited: false,
            resets_at: None,
        };
        let vars = usage_vars(&u, &f);
        let mut t = Talk::at(&d, WEEKLY, NOW, vars.clone(), &f).unwrap();
        assert_eq!((t.n, t.node.as_str(), t.turn()), (1, "weekly", "Weekly."));
        assert!(t.last(), "the turn with no reset is left out");
        assert_eq!(t.replies[0].label, "Anything.");
        assert!(t.replies[0].primary, "a main ask is gold");
        t.pick(0, &f);
        let later = facts(&snap, NOW + PICKED);
        t.tick(&d, &later);
        assert_eq!(t.turn(), "Ha.");
        t.age(hold_ms(3));
        t.tick(&d, &later);
        t.age(TALK_GAP_MS);
        t.tick(&d, &later);
        assert_eq!((t.node.as_str(), t.turn()), ("report", "Claude: 35%."));
        assert!(Talk::at(&d, "bare", NOW, vars.clone(), &f).is_none());
        assert!(Talk::at(&d, "ghost", NOW, vars, &f).is_none());
    }

    /// Left alone, the ask's row is cut ASK_MS after it came (its line
    /// said first) and the node's own `go` taken: the answer is skipped.
    #[test]
    fn an_ask_left_alone_is_skipped() {
        let (d, snap) = (asking(), json!({}));
        let mut t = into(&d, 0);
        t.age(hold_ms(4));
        t.tick(&d, &facts(&snap, AT));
        t.age(TALK_GAP_MS);
        t.tick(&d, &facts(&snap, AT));
        t.age(hud::rows_wait_ms(4) + ASK_MS - 1);
        assert_eq!(
            t.tick(&d, &facts(&snap, AT)),
            Step::Stay,
            "up ASK_MS from when its row comes"
        );
        t.age(1);
        t.tick(&d, &facts(&snap, AT));
        assert!(t.blank() && !t.rows_up() && !t.can_pick(0));
        t.age(TALK_GAP_MS);
        t.tick(&d, &facts(&snap, AT));
        assert_eq!((t.node.as_str(), t.turn()), ("skip", "Anyway."));
    }

    /// An ask with no `go` of its node's own ends the talk when left.
    #[test]
    fn an_ask_left_alone_with_no_go_ends_the_talk() {
        let d = dialog_of(&json!({
            "say": "Hub.", "rows": [{ "t": "Go", "kind": "main", "go": "q" }],
            "nodes": { "q": { "say": "No.", "ask": { "t": "Why?", "go": "why" } },
                       "why": { "say": "Because." } }
        }));
        let mut t = into(&d, 0);
        t.age(hud::rows_wait_ms(3) + ASK_MS);
        assert_eq!(t.tick(&d, &facts(&json!({}), AT)), Step::Close);
    }

    /// A turn is held, then cut and the box empty 130 ms, then the next is
    /// up; the late clock counts each stage from where the last ended.
    #[test]
    fn a_turn_is_held_then_the_box_is_empty_then_the_next() {
        let d = dialog_of(&sample());
        let snap = json!({});
        let t0 = NOW + PICKED;
        let mut t = into(&d, 1);
        assert_eq!(t.turn(), "Chat");
        assert_eq!(t.wake(), Some(t0 + 1300));
        assert_eq!(t.tick(&d, &facts(&snap, t0 + 1299)), Step::Stay);
        assert_eq!(t.tick(&d, &facts(&snap, t0 + 1300)), Step::Moved);
        assert_eq!(t.stage(), Stage::Gap);
        assert!(t.blank() && !t.rows_up());
        assert_eq!(t.wake(), Some(t0 + 1430));
        assert_eq!(t.tick(&d, &facts(&snap, t0 + 1429)), Step::Stay);
        assert_eq!(t.tick(&d, &facts(&snap, t0 + 1430)), Step::Moved);
        assert_eq!((t.stage(), t.turn()), (Stage::Say, "One."));
        assert_eq!(t.wake(), Some(t0 + 1430 + 1300));

        // a clock late by a good deal lands where the stages put it
        let mut late = into(&d, 1);
        assert_eq!(
            late.tick(&d, &facts(&snap, t0 + 1430 + 1300 + 50)),
            Step::Moved
        );
        assert_eq!((late.stage(), late.turn()), (Stage::Gap, "One."));
        assert_eq!(late.wake(), Some(t0 + 1430 + 1300 + 130));
        // and one past the whole chain closes the talk
        let mut gone = into(&d, 1);
        assert_eq!(gone.tick(&d, &facts(&snap, t0 + 10_000_000)), Step::Close);
    }

    /// A long box is held by its length: 150 ms and 90 a character.
    #[test]
    fn a_long_turn_is_held_by_its_length() {
        let long = "x".repeat(60);
        let d = dialog_of(&json!({
            "say": "Hub.", "rows": [{ "t": "Go", "kind": "main", "go": "n" }],
            "nodes": { "n": { "say": long } }
        }));
        let t = into(&d, 0);
        assert_eq!(t.wake(), Some(NOW + PICKED + 150 + 90 * 60));
    }

    /// The chain ends the talk: the last node's last box is held as any
    /// other, then the talk closes with no empty box and no hub back.
    #[test]
    fn the_end_of_the_chain_closes_the_talk() {
        let d = dialog_of(&sample());
        let snap = json!({});
        let mut t = into(&d, 1);
        while t.node != "more" {
            let at = t.wake().unwrap() + TALK_GAP_MS;
            t.tick(&d, &facts(&snap, at));
        }
        let at = t.wake().unwrap();
        assert_eq!(t.tick(&d, &facts(&snap, at - 1)), Step::Stay);
        assert_eq!(t.tick(&d, &facts(&snap, at)), Step::Close);
        // a node with no go ends it the same way, the report's boxes read
        let mut u = into(&d, 0);
        assert_eq!(u.node, "usage");
        let mut boxes = 0;
        loop {
            let at = u.wake().unwrap() + TALK_GAP_MS;
            boxes += 1;
            if u.tick(&d, &facts(&snap, at)) == Step::Close {
                break;
            }
            assert!(boxes < 10, "the usage node never closed");
        }
        assert_eq!(boxes, 3, "its echo, its opener and the report's `none`");
    }

    /// A click on the box ends the turn at once, with no empty box: the
    /// next turn, the node it chains to, or the end.
    #[test]
    fn a_click_hurries_a_turn_a_chain_and_the_end() {
        let d = dialog_of(&sample());
        let snap = json!({});
        let f = |ms: i64| facts(&snap, NOW + PICKED + ms);
        let mut t = into(&d, 1);
        assert_eq!(t.click(&d, &f(5)), Step::Moved);
        assert_eq!((t.stage(), t.turn()), (Stage::Say, "One."));
        assert_eq!(
            t.wake(),
            Some(NOW + PICKED + 5 + 1300),
            "held from the click"
        );
        t.click(&d, &f(6));
        t.click(&d, &f(7));
        assert_eq!(t.turn(), "Three.");
        assert_eq!(t.click(&d, &f(8)), Step::Moved, "the chain");
        assert_eq!((t.n, t.node.as_str(), t.turn()), (3, "more", "More."));
        assert_eq!(t.click(&d, &f(9)), Step::Close, "the end");
        // in the empty box between two turns, it goes on too
        let mut g = into(&d, 1);
        g.tick(&d, &f(1300));
        assert_eq!(g.stage(), Stage::Gap);
        assert_eq!(g.click(&d, &f(1310)), Step::Moved);
        assert_eq!((g.stage(), g.turn()), (Stage::Say, "One."));
    }

    /// Rows pick only on the hub's last turn, and the earlier turns of a
    /// hub go by on the talk's pacing.
    #[test]
    fn rows_wait_for_the_hubs_last_turn() {
        let d = dialog_of(&json!({
            "say": ["One.", "Two."],
            "rows": [{ "t": "Go", "kind": "main", "go": "n" }],
            "nodes": { "n": { "say": "N." } }
        }));
        let snap = json!({});
        let mut t = Talk::open(&d, NOW);
        assert!(!t.last() && !t.rows_up());
        assert_eq!(
            t.pick(0, &facts(&snap, NOW)),
            Step::Stay,
            "turn one still up"
        );
        assert_eq!(t.wake(), Some(NOW + 1300));
        t.click(&d, &facts(&snap, NOW + 10));
        assert_eq!(t.turn(), "Two.");
        assert!(t.last() && t.rows_up());
        assert_eq!(t.pick(0, &facts(&snap, NOW + 11)), Step::Moved);
        assert_eq!(t.pick(9, &facts(&snap, NOW + 12)), Step::Stay);
    }

    /// The usage node says its opener then the report's boxes, in the
    /// skin's voice, and ends the talk.
    #[test]
    fn a_report_node_says_its_opener_then_the_report() {
        let d = dialog_of(&sample());
        let snap = json!({ "rows": [{ "provider": "claude" }], "header": { "usage": [
            { "provider": "Claude", "windows": [{ "label": "5h", "percent": 42 }] }] } });
        let mut t = Talk::open(&d, NOW);
        t.pick(0, &facts(&snap, NOW));
        t.tick(&d, &facts(&snap, NOW + PICKED));
        assert_eq!(t.mood.as_deref(), Some("pleased"));
        assert_eq!(t.turn(), "Usage");
        let at = t.wake().unwrap() + TALK_GAP_MS;
        t.tick(&d, &facts(&snap, at));
        assert_eq!(t.turn(), "Usage.");
        let at = t.wake().unwrap() + TALK_GAP_MS;
        t.tick(&d, &facts(&snap, at));
        assert_eq!(t.turn(), "Claude 5h: 42%.");
        assert!(t.last());
        assert_eq!(t.tick(&d, &facts(&snap, t.wake().unwrap())), Step::Close);
    }

    /// A section that breaks a rule is refused with the reason.
    #[test]
    fn a_bad_dialog_is_refused_with_its_reason() {
        let row = json!({ "t": "A", "kind": "main", "go": "n" });
        let ok = |extra: Value| {
            let mut v = json!({ "say": "Hi.", "you": "V", "rows": [row.clone()],
                "nodes": { "n": { "say": "N." } } });
            for (k, x) in extra.as_object().unwrap() {
                v[k] = x.clone();
            }
            v
        };
        assert!(load(&ok(json!({})), "t").is_ok());
        let bad = |v: Value, why: &str| {
            let e = load(&v, "t").unwrap_err();
            assert!(e.contains(why), "{e} lacks {why}");
        };
        bad(ok(json!({ "rows": [] })), "rows");
        bad(
            ok(json!({ "rows": [{ "t": "A", "kind": "main", "go": "ghost" }] })),
            "no node",
        );
        bad(
            ok(json!({ "rows": [{ "t": "A", "kind": "main", "go": "hub" }] })),
            "no node",
        );
        bad(
            ok(json!({ "rows": [{ "t": "A", "kind": "red", "go": "n" }] })),
            "kind",
        );
        bad(
            ok(json!({ "rows": [{ "t": "", "kind": "main", "go": "n" }] })),
            "no text",
        );
        bad(ok(json!({ "rows": vec![row.clone(); 10] })), "9 at most");
        bad(ok(json!({ "say": "" })), "say");
        bad(ok(json!({ "mood": "glum" })), "mood");
        bad(ok(json!({ "again": "Back." })), "again");
        bad(ok(json!({ "you": 3 })), "you");
        bad(ok(json!({ "you": " " })), "you");
        bad(
            ok(json!({ "nodes": { "n": { "say": "N.",
                "opts": [{ "t": "B", "kind": "main", "go": "n" }] } } })),
            "opts",
        );
        for ask in [
            json!("Why?"),
            json!({ "t": "", "go": "n" }),
            json!({ "t": "Why?", "go": "ghost" }),
            json!({ "t": "Why?", "go": "none" }),
        ] {
            bad(
                ok(json!({ "nodes": { "n": { "say": "N.", "ask": ask } } })),
                "ask",
            );
        }
        bad(
            ok(json!({ "nodes": { "n": { "say": "N.", "report": "usage" } } })),
            "lines",
        );
        bad(
            ok(json!({ "nodes": { "n": { "say": "N.", "report": "usage",
                "lines": { "window": ["x"] } } } })),
            "none",
        );
        bad(
            ok(json!({ "nodes": { "n": { "say": "N.", "report": "weather",
                "lines": { "none": ["x"] } } } })),
            "no such report",
        );
        bad(
            ok(json!({ "rows": [{ "t": "A", "kind": "main", "go": "hub" }],
                "nodes": { "hub": { "say": "N." } } })),
            "engine's",
        );
        bad(
            ok(json!({ "nodes": { "n": { "say": "N.", "go": "ghost" } } })),
            "go",
        );
        bad(
            ok(json!({ "nodes": { "n": { "say": "N.", "go": "hub" } } })),
            "go",
        );
        bad(ok(json!({ "nodes": { "n": { "say": [] } } })), "say");
        bad(ok(json!({ "nodes": { "n": { "say": [3] } } })), "say");
        bad(
            ok(json!({ "nodes": { "n": { "say": [{ "you": "A", "x": 1 }] } } })),
            "say",
        );
        bad(
            ok(
                json!({ "nodes": { "n": { "say": "N.", "go": "m" }, "m": { "say": "M.", "go": "n" } } }),
            ),
            "round",
        );
        bad(
            ok(json!({ "nodes": { "n": { "say": "N.", "go": "n" } } })),
            "round",
        );
        // `go: none` is the end, said out
        assert!(
            load(
                &ok(json!({ "nodes": { "n": { "say": "N.", "go": "none" } } })),
                "t"
            )
            .is_ok()
        );
    }

    /// A `you` turn needs the dialog to name one.
    #[test]
    fn a_you_turn_without_a_you_is_refused() {
        let mut v = sample();
        assert!(load(&v, "t").is_ok());
        v.as_object_mut().unwrap().remove("you");
        let e = load(&v, "t").unwrap_err();
        assert!(e.contains("you"), "{e}");
        // and the node without one loads
        v["nodes"]["chat"] = json!({ "say": ["One.", "Two."] });
        assert!(load(&v, "t").is_ok());
    }

    /// The built-in lines.json carries a dialog that loads, and the
    /// default skin's reads it: four gold rows, no `you`, every node a
    /// report that ends the talk.
    #[test]
    fn the_built_in_dialog_loads() {
        let d = Skin::default();
        let v = d.bank.get("dialog").expect("the built-in has a dialog");
        let dlg = load(v, "default").unwrap();
        assert_eq!(dlg.rows.len(), 4);
        assert!(dlg.rows.iter().all(|r| r.primary));
        assert!(dlg.you.is_none());
        assert!(
            dlg.nodes
                .values()
                .all(|n| n.go.is_none() && n.report.is_some())
        );
        let skinned = dialog(&d);
        assert_eq!(skinned.max, d.manifest.max_chars as usize);
        assert_eq!(
            Dialog {
                max: dlg.max,
                ..skinned
            },
            dlg
        );
    }

    /// Every template of the built-in report fills from the slots the
    /// engine offers: a full map drops none.
    #[test]
    fn every_built_in_template_fills_from_the_engines_slots() {
        let full: BTreeMap<&'static str, String> = [
            "provider",
            "window",
            "percent",
            "left",
            "reset_time",
            "count",
            "names",
            "drive",
            "free",
            "total",
            "tokens",
            "turns",
            "last",
            "change",
            "cost",
            "saved",
            "hour",
            "project",
            "share",
            "model",
        ]
        .into_iter()
        .map(|k| (k, "x".to_string()))
        .collect();
        let dlg = dialog(&Skin::default());
        for (id, n) in &dlg.nodes {
            for (kind, ts) in &n.lines {
                for t in ts {
                    assert!(fill(t, &full).is_some(), "{id}.{kind}: {t}");
                }
            }
        }
    }

    // ---- the reports

    /// The built-in dialog's node for a report.
    fn node_of(r: Report) -> Node {
        let id = match r {
            Report::Usage => "usage",
            Report::Gigs => "gigs",
            Report::Deck => "deck",
            // the built-in dialog has no tokens node: a test one
            Report::Tokens => return tokens_node(),
        };
        dialog(&Skin::default()).nodes[id].clone()
    }

    fn said(r: Report, snap: &Value) -> Vec<String> {
        let out = report(&r, &node_of(r), &facts(snap, NOW));
        out.split('\n').map(str::to_string).collect()
    }

    /// Every window of each provider a row is open for, a reset a
    /// countdown or a clock time; a past reset takes the template without
    /// it; a limited window its own. A provider with no row, as on the
    /// usage bar, is not said.
    #[test]
    fn report_usage_lists_every_active_window_with_its_reset() {
        let snap = json!({ "rows": [{ "provider": "claude" }, { "provider": "Codex" }],
            "header": { "usage": [
            { "provider": "Gemini", "windows": [{ "label": "day", "percent": 5 }] },
            { "provider": "Claude", "windows": [
                { "label": "5h", "percent": 42, "resetsAt": NOW + 8_040_000 },
                { "label": "week", "percent": 81, "resetsAt": NOW + 200_000_000 }] },
            { "provider": "Codex", "windows": [
                { "label": "5h", "percent": 100, "limited": true, "resetsAt": NOW + 600_000 },
                { "label": "week", "percent": 10, "resetsAt": NOW - 5 },
                { "label": "mo", "percent": 3 }] },
            null,
            { "provider": "Copilot", "windows": [] },
        ] } });
        assert_eq!(
            said(Report::Usage, &snap),
            [
                "Claude 5h: 42% used, resets in 2h 14m.",
                "Claude week: 81% used, resets at Sun 15:33.",
                "Codex 5h: limit reached, resets in 10m.",
                "Codex week: 10% used.",
                "Codex mo: 3% used.",
            ]
        );
    }

    /// No more than MAX_USAGE boxes, the first ones, across providers.
    #[test]
    fn report_usage_stops_at_six_windows() {
        let win = |l: &str| json!({ "label": l, "percent": 1 });
        let snap = json!({ "rows": [{ "provider": "A" }, { "provider": "B" }], "header": { "usage": [
            { "provider": "A", "windows": [win("1"), win("2"), win("3"), win("4")] },
            { "provider": "B", "windows": [win("5"), win("6"), win("7"), win("8")] },
        ] } });
        let said = said(Report::Usage, &snap);
        assert_eq!(said.len(), MAX_USAGE);
        assert!(said[5].starts_with("B 6:"), "{said:?}");
    }

    #[test]
    fn report_usage_with_no_usage_says_none() {
        for snap in [
            json!({}),
            json!({ "header": {} }),
            json!({ "header": { "usage": [] } }),
            json!({ "header": { "usage": null } }),
            json!({ "header": { "usage": [{ "provider": "Claude", "windows": [{ "label": "5h" }] }] } }),
        ] {
            assert_eq!(said(Report::Usage, &snap), ["No usage data."], "{snap}");
        }
    }

    fn rows(statuses: &[(&str, &str)]) -> Value {
        let rows: Vec<Value> = statuses
            .iter()
            .enumerate()
            .map(|(i, (s, t))| json!({ "key": format!("k{i}"), "status": s, "title": t }))
            .collect();
        json!({ "rows": rows })
    }

    /// Who needs the user is named, two at most and the rest counted;
    /// cut off and working chats follow in their order.
    #[test]
    fn report_gigs_counts_and_names_who_needs_the_user() {
        let snap = rows(&[
            ("waiting", "a"),
            ("needs-input", "b"),
            ("waiting", "c"),
            ("cutoff", "d"),
            ("busy", "a very long chat title indeed"),
            ("idle", "z"),
        ]);
        assert_eq!(
            said(Report::Gigs, &snap),
            [
                "3 waiting for input: a, b +1.",
                "1 cut off: d.",
                "1 working: a very long chat title indeed.",
            ]
        );
    }

    /// A box over max wraps at its spaces; a word over max is cut.
    #[test]
    fn a_long_box_wraps_at_spaces() {
        assert_eq!(
            wrap("1 working: a long title", 12),
            ["1 working: a", "long title"]
        );
        assert_eq!(wrap("abcdefgh", 3), ["abc", "def", "gh"]);
        assert_eq!(wrap("short", 95), ["short"]);
    }

    #[test]
    fn report_gigs_with_no_chats_says_none() {
        assert_eq!(said(Report::Gigs, &json!({})), ["No chats open."]);
        assert_eq!(
            said(Report::Gigs, &json!({ "rows": [] })),
            ["No chats open."]
        );
    }

    #[test]
    fn report_gigs_with_idle_chats_only_says_quiet() {
        let snap = rows(&[("idle", "a"), ("done", "b")]);
        assert_eq!(said(Report::Gigs, &snap), ["2 open, none working."]);
    }

    /// A chat with no title is named by its project, then its folder.
    #[test]
    fn a_chat_is_named_by_its_title_project_or_folder() {
        let snap = json!({ "rows": [
            { "status": "waiting", "title": "", "project": "atlas" },
            { "status": "waiting", "cwd": "C:/w/forge/" },
            { "status": "waiting" },
        ] });
        assert_eq!(
            said(Report::Gigs, &snap),
            ["3 waiting for input: atlas, forge +1."]
        );
    }

    #[test]
    fn report_deck_reads_memory_and_disk() {
        let snap = json!({ "header": { "sys": { "memPct": 63, "memFreeGB": 11.8,
            "memTotalGB": 32.0, "diskDrive": "D:", "diskFreeGB": 412.64,
            "diskTotalGB": 931.5 } } });
        assert_eq!(
            said(Report::Deck, &snap),
            [
                "Memory: 63% used, 11.8 GB of 32 GB free.",
                "Drive D:: 412.6 GB of 931.5 GB free."
            ]
        );
    }

    #[test]
    fn report_deck_without_disk_says_memory_only() {
        let snap = json!({ "header": { "sys": { "memPct": 63, "memFreeGB": 11.8,
            "memTotalGB": 31.9, "diskDrive": null, "diskFreeGB": null,
            "diskTotalGB": null } } });
        assert_eq!(
            said(Report::Deck, &snap),
            ["Memory: 63% used, 11.8 GB of 31.9 GB free."]
        );
    }

    #[test]
    fn report_deck_on_an_old_host_says_none() {
        for snap in [
            json!({ "header": {} }),
            json!({ "header": { "sys": null } }),
            json!({}),
        ] {
            assert_eq!(said(Report::Deck, &snap), ["No machine data."], "{snap}");
        }
    }

    /// A tokens node of two templates a kind, the first naming {cost}
    /// where the kind has one.
    fn tokens_node() -> Node {
        let d = dialog_of(&json!({
            "say": "Hub.", "rows": [{ "t": "Go", "kind": "main", "go": "tokens" }],
            "nodes": { "tokens": { "say": "Tokens.", "report": "tokens", "lines": {
                "today": ["Today {tokens} in {turns}, {cost}.", "Today {tokens} in {turns}."],
                "week_up": ["Up {change}% from {last} to {tokens}, {cost}.",
                            "Up {change}% from {last} to {tokens}."],
                "week_down": ["Down {change}% from {last} to {tokens}, {cost}.",
                              "Down {change}% from {last} to {tokens}."],
                "week_level": ["Level {change}% at {tokens}, {cost}.",
                               "Level {change}% at {tokens}."],
                "week": ["Week {tokens} in {turns}, {cost}.", "Week {tokens} in {turns}.",
                         "Week {last}."],
                "saved": ["Saved {saved} of {cost}.", "Saved {saved}."],
                "hour": ["Busy at {hour}."],
                "project": ["{project} {share}%."],
                "model": ["{model} {share}%."],
                "month": ["Month {cost}."],
                "none": ["No token data."]
            } } }
        }));
        d.nodes["tokens"].clone()
    }

    /// A full header.tokens: today 45k, this week 1.2M against 1M.
    fn tokens_snap() -> Value {
        json!({ "header": { "tokens": {
            "at": NOW, "priced": "2026-12-01", "skipped": 0, "unpriced": [],
            "today": { "tokens": 45_000, "turns": 12, "cost": 3.2, "saved": 0.5 },
            "week": { "tokens": 1_200_000, "turns": 80, "cost": 21.5, "saved": 4.25 },
            "lastWeek": { "tokens": 1_000_000, "turns": 70, "cost": 19.0, "saved": 3.0 },
            "hour": 14,
            "project": { "name": "atlas", "share": 62 },
            "model": { "name": "claude-fable-5-2", "share": 71 }
        } } })
    }

    fn with_tokens(edit: impl FnOnce(&mut Value)) -> Value {
        let mut snap = tokens_snap();
        edit(&mut snap["header"]["tokens"]);
        snap
    }

    /// Each kind is said from its slots, in the order of the report.
    #[test]
    fn report_tokens_says_every_kind_in_order() {
        assert_eq!(
            said(Report::Tokens, &tokens_snap()),
            [
                "Today 45k in 12, $3.20.",
                "Up 20% from 1M to 1.2M, $22.",
                "Saved $4.25 of $22.",
                "Busy at 14:00.",
                "atlas 62%.",
                "Fable 5.2 71%.",
                "Month $92.",
            ]
        );
    }

    /// Each item is left out when its data is not there; the rest stand.
    #[test]
    fn report_tokens_leaves_out_what_has_no_data() {
        let said = |edit: &dyn Fn(&mut Value)| said(Report::Tokens, &with_tokens(|t| edit(t)));
        let no_today = said(&|t| t["today"]["turns"] = json!(0));
        assert!(no_today[0].starts_with("Up "), "{no_today:?}");
        assert_eq!(no_today.len(), 6);
        let no_saved = said(&|t| t["week"]["saved"] = json!(0));
        assert!(
            !no_saved.iter().any(|l| l.starts_with("Saved")),
            "{no_saved:?}"
        );
        let null_saved = said(&|t| t["week"]["saved"] = Value::Null);
        assert!(!null_saved.iter().any(|l| l.starts_with("Saved")));
        let no_hour = said(&|t| t["hour"] = Value::Null);
        assert!(
            !no_hour.iter().any(|l| l.starts_with("Busy")),
            "{no_hour:?}"
        );
        let no_project = said(&|t| t["project"] = Value::Null);
        assert!(!no_project.iter().any(|l| l.starts_with("atlas")));
        let no_model = said(&|t| t["model"] = Value::Null);
        assert!(!no_model.iter().any(|l| l.starts_with("Fable")));
        let free = said(&|t| t["week"]["cost"] = json!(0.0));
        assert!(!free.iter().any(|l| l.starts_with("Month")), "{free:?}");
        let unpriced = said(&|t| t["week"]["cost"] = Value::Null);
        assert!(!unpriced.iter().any(|l| l.starts_with("Month")));
    }

    /// 5% of last week and over is up or down, under it level; the change
    /// is the whole percent, cut.
    #[test]
    fn report_tokens_tells_the_week_at_five_percent() {
        let week = |tokens: i64| {
            let snap = with_tokens(|t| {
                t["week"]["tokens"] = json!(tokens);
                t["lastWeek"]["tokens"] = json!(1000);
            });
            said(Report::Tokens, &snap)[1].clone()
        };
        assert_eq!(week(1050), "Up 5% from 1k to 1.1k, $22.");
        assert_eq!(week(1049), "Level 4% at 1k, $22.");
        assert_eq!(week(1000), "Level 0% at 1k, $22.");
        assert_eq!(week(951), "Level 4% at 951, $22.");
        assert_eq!(week(950), "Down 5% from 1k to 950, $22.");
        assert_eq!(week(500), "Down 50% from 1k to 500, $22.");
        assert_eq!(week(2999), "Up 199% from 1k to 3k, $22.");
    }

    /// No last week: the plain week kind, with no `last`, so a template
    /// that names it is dropped.
    #[test]
    fn report_tokens_with_no_last_week_says_the_plain_week() {
        for last in [
            json!({ "tokens": 0, "turns": 0, "cost": 0.0, "saved": 0.0 }),
            Value::Null,
        ] {
            let snap = with_tokens(|t| t["lastWeek"] = last.clone());
            assert_eq!(said(Report::Tokens, &snap)[1], "Week 1.2M in 80, $22.");
        }
        let snap = with_tokens(|t| {
            t["lastWeek"] = Value::Null;
            t["week"]["cost"] = Value::Null;
        });
        assert_eq!(said(Report::Tokens, &snap)[1], "Week 1.2M in 80.");
    }

    /// A cost that is null drops the templates that name {cost} and no
    /// others: each kind falls to its second.
    #[test]
    fn report_tokens_without_a_cost_drops_only_the_cost_templates() {
        let snap = with_tokens(|t| {
            t["today"]["cost"] = Value::Null;
            t["week"]["cost"] = Value::Null;
        });
        assert_eq!(
            said(Report::Tokens, &snap),
            [
                "Today 45k in 12.",
                "Up 20% from 1M to 1.2M.",
                "Saved $4.25.",
                "Busy at 14:00.",
                "atlas 62%.",
                "Fable 5.2 71%.",
            ]
        );
    }

    /// The host not having summed, or a quiet week, says the none line.
    #[test]
    fn report_tokens_with_no_week_says_none() {
        for snap in [
            json!({}),
            json!({ "header": {} }),
            json!({ "header": { "tokens": null } }),
            json!({ "header": { "tokens": [] } }),
            json!({ "header": { "tokens": {} } }),
            with_tokens(|t| t["week"]["turns"] = json!(0)),
            with_tokens(|t| t["week"] = Value::Null),
        ] {
            assert_eq!(said(Report::Tokens, &snap), ["No token data."], "{snap}");
        }
    }

    /// The hour is said on the hour, 24-hour, two digits; one out of the
    /// day is not said.
    #[test]
    fn report_tokens_words_the_hour_on_the_hour() {
        let hour = |h: Value| {
            let said = said(Report::Tokens, &with_tokens(|t| t["hour"] = h));
            said.into_iter().find(|l| l.starts_with("Busy"))
        };
        assert_eq!(hour(json!(0)).as_deref(), Some("Busy at 00:00."));
        assert_eq!(hour(json!(9)).as_deref(), Some("Busy at 09:00."));
        assert_eq!(hour(json!(23)).as_deref(), Some("Busy at 23:00."));
        assert_eq!(hour(json!(24)), None);
        assert_eq!(hour(json!(-1)), None);
    }

    #[test]
    fn model_ids_are_worded_for_speech() {
        for (id, said) in [
            ("claude-fable-5-2", "Fable 5.2"),
            ("claude-haiku-4-5-20251001", "Haiku 4.5"),
            ("claude-opus-5", "Opus 5"),
            ("claude-opus-4-20250514", "Opus 4"),
            ("claude-sonnet-4-5", "Sonnet 4.5"),
            ("claude-opus", "Opus"),
            // another shape, as it is
            ("claude-3-5-sonnet-20241022", "claude-3-5-sonnet-20241022"),
            ("gpt-5", "gpt-5"),
            ("fable-5-2", "fable-5-2"),
            ("claude-opus-4-5-preview", "claude-opus-4-5-preview"),
            ("claude-", "claude-"),
            ("claude-opus-123", "claude-opus-123"),
            ("", ""),
        ] {
            assert_eq!(model_words(id), said, "{id}");
        }
    }

    /// A count to one place under 100 of a unit, whole above, `.0` dropped,
    /// a step carried at its rounding.
    #[test]
    fn counts_are_worded_at_their_edges() {
        for (n, said) in [
            (-5, "0"),
            (0, "0"),
            (950, "950"),
            (999, "999"),
            (1000, "1k"),
            (1234, "1.2k"),
            (45_000, "45k"),
            (45_049, "45k"),
            (45_050, "45.1k"),
            (99_949, "99.9k"),
            (99_950, "100k"),
            (123_456, "123k"),
            (999_499, "999k"),
            (999_500, "1M"),
            (1_200_000, "1.2M"),
            (45_000_000, "45M"),
            (99_949_999, "99.9M"),
            (99_950_000, "100M"),
            (999_499_999, "999M"),
            (999_500_000, "1B"),
            (1_200_000_000, "1.2B"),
            (45_000_000_000, "45B"),
            (123_000_000_000, "123B"),
            (4_500_000_000_000, "4500B"),
        ] {
            assert_eq!(count_words(n), said, "{n}");
        }
    }

    #[test]
    fn costs_are_worded_in_dollars() {
        for (x, said) in [
            (0.0, "$0.00"),
            (0.001, "under $0.01"),
            (0.0049, "under $0.01"),
            (0.005, "$0.01"),
            (0.5, "$0.50"),
            (3.2, "$3.20"),
            (9.99, "$9.99"),
            (9.996, "$10"),
            (10.0, "$10"),
            (21.5, "$22"),
            (999.4, "$999"),
            (1234.0, "$1,234"),
            (1234567.8, "$1,234,568"),
        ] {
            assert_eq!(money(x), said, "{x}");
        }
    }

    /// The weekly talk's slots carry the token and cost figures when the
    /// host wrote them, a cost only when it is a number, and the usage
    /// ones as ever.
    #[test]
    fn usage_vars_carry_the_tokens_when_there_are_some() {
        let u = crate::events::Usage {
            provider: "Claude".into(),
            window: "week".into(),
            percent: 35,
            limited: false,
            resets_at: None,
        };
        let vars = |snap: &Value| usage_vars(&u, &facts(snap, NOW));
        let v = vars(&tokens_snap());
        assert_eq!(v["tokens_week"], "1.2M");
        assert_eq!(v["tokens_today"], "45k");
        assert_eq!(v["cost_week"], "$22");
        assert_eq!(v["cost_today"], "$3.20");
        assert_eq!(
            (v["provider"].as_str(), v["percent"].as_str()),
            ("Claude", "35")
        );
        let v = vars(&with_tokens(|t| {
            t["today"]["cost"] = Value::Null;
            t["week"]["cost"] = Value::Null;
        }));
        assert_eq!(
            (v["tokens_week"].as_str(), v["tokens_today"].as_str()),
            ("1.2M", "45k")
        );
        assert!(!v.contains_key("cost_week") && !v.contains_key("cost_today"));
        // a quiet day: no slot, where the week still has its own
        let v = vars(&with_tokens(|t| {
            t["today"] = json!({ "tokens": 0, "turns": 0, "cost": 0.0, "saved": 0.0 });
        }));
        assert!(!v.contains_key("tokens_today") && !v.contains_key("cost_today"));
        assert_eq!(v["tokens_week"], "1.2M");
        for snap in [
            json!({}),
            json!({ "header": {} }),
            json!({ "header": { "tokens": null } }),
        ] {
            let v = vars(&snap);
            assert!(
                !["tokens_week", "tokens_today", "cost_week", "cost_today"]
                    .iter()
                    .any(|k| v.contains_key(k)),
                "{snap}"
            );
            assert_eq!(v["left"], "65");
        }
    }

    /// The reset words: a countdown inside a day, a clock time after, none
    /// for none or one past.
    #[test]
    fn reset_phrase_counts_down_inside_a_day() {
        let p = |ms: Option<i64>| reset_phrase(ms, NOW, &utc);
        assert_eq!(p(Some(NOW + 840_000)).as_deref(), Some("in 14m"));
        assert_eq!(p(Some(NOW + 8_040_000)).as_deref(), Some("in 2h 14m"));
        assert_eq!(p(Some(NOW + 200_000_000)).as_deref(), Some("at Sun 15:33"));
        assert_eq!(p(Some(NOW - 1)), None);
        assert_eq!(p(Some(0)), None);
        assert_eq!(p(None), None);
    }

    #[test]
    fn gigabytes_keep_one_place_and_drop_a_trailing_zero() {
        assert_eq!(gb(11.8), "11.8");
        assert_eq!(gb(32.0), "32");
        assert_eq!(gb(31.96), "32");
        assert_eq!(gb(931.54), "931.5");
        assert_eq!(gb(0.04), "0");
    }

    /// Skippy's pack, where the checkout has one: every box of its dialog
    /// filled with the longest values fits the pack's maxChars. Skipped
    /// with no pack (data/skins/ is ignored by git).
    #[test]
    fn skippy_dialog_boxes_fit_max_chars() {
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
        let d = load(&lines["dialog"], "skippy").unwrap();
        // names are said whole: a long title, wrapped onto more boxes
        let long = "word ".repeat(30);
        let slots: BTreeMap<&'static str, String> = [
            ("provider", "Copilot".to_string()),
            ("window", "week".into()),
            ("percent", "100".into()),
            ("left", "100".into()),
            ("reset_time", "at Wed 13:00".into()),
            ("count", "99".into()),
            ("names", format!("{long}, {long} +99")),
            ("drive", "D:".into()),
            ("free", "931.5".into()),
            ("total", "931.5".into()),
        ]
        .into();
        let mut boxes: Vec<String> = Vec::new();
        let mut text = |t: &str| boxes.extend(speech::split_turn(t));
        text(&d.say);
        // a picked row is echoed as a box of its own
        for r in &d.rows {
            text(&r.t);
        }
        for n in d.nodes.values() {
            for t in &n.say {
                text(&t.text);
            }
            for t in n.lines.values().flatten() {
                // a report's box is wrapped at the engine, as enter does
                let filled = fill(t, &slots).unwrap_or_default();
                let wrapped: Vec<String> = speech::split_turn(&filled)
                    .iter()
                    .flat_map(|b| wrap(b, max))
                    .collect();
                text(&wrapped.join("\n"));
            }
        }
        assert!(boxes.len() > 10);
        for b in boxes {
            assert!(
                b.chars().count() <= max,
                "{} > {max}: {b}",
                b.chars().count()
            );
        }
    }
}
