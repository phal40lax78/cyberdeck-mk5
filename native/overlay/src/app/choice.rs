// A waiting question's choices in the card (card/ask.rs draws them, ask.rs
// reads and answers them): what is ticked, the hold that sends, and what is
// said once it went. The card has no other state of its own for them.
//
// An answer is given only by the user's own hands: the pointer held on the
// bubble (App::card_hit) or the keyboard in the message box. Nothing that
// can only write a file in data/ (the drive, a scene, overlay-cmd) gets to
// ask::answer, as with a permission request (permits.rs).

use std::collections::HashMap;
use std::rc::Rc;

use chatq_core::askhook::questions::Question;
use chatq_core::time::Flavour;
use chatq_overlay_collect::paths::OverlayPaths;
use serde_json::Value;

use super::{App, CARD};
use crate::ask::{self, Choice, End};
use crate::card::ask::{AskQ, AskView, Sent, answer_times, hit_bubble};
use crate::model;
use crate::scene::Prim;
use crate::selflog;

/// The choices take no press this long after they appear or move under the
/// pointer: a click meant for what was there ticks nothing.
const ARM_MS: i64 = 600;
/// A press this short is a click: no gauge yet.
const GAUGE_MS: i64 = 150;
/// Held this long, the answer goes.
const SEND_MS: i64 = 800;
/// Still asked this long after it was sent: the answer did not get there.
const TAKE_MS: i64 = 15_000;
/// The UTF-16 units of a typed answer that reach Claude.
const OTHER_MAX: usize = 500;

/// What is kept of one request while its card is shut: the ticks, and why
/// an answer came back.
#[derive(Default)]
struct Ticks {
    picks: Vec<Vec<usize>>,
    why: String,
}

/// An answer written and not yet taken.
struct Sending {
    choice: Rc<Choice>,
    picks: Vec<Vec<usize>>,
    at: i64,
    /// the request's badAnswer as it was then: only a new one is about this
    bad: String,
    /// the talk's turns that already said these words (card::ask::answer_times)
    before: Vec<String>,
    /// the box's words sent, "" for ticks alone: given back if not taken
    typed: String,
}

/// An answer Claude took.
struct Done {
    view: AskView,
    before: Vec<String>,
    at: i64,
    /// its turn is bound, or there is none to bind
    bound: bool,
}

type Placed = (String, [i32; 4], (i32, i32), i64);

/// A press on the bubble, `part` the row (question, option) it was made on.
struct Press {
    rid: String,
    part: Option<(usize, usize)>,
    at: i64,
}

#[derive(Default)]
pub(super) struct Choosing {
    cache: ask::Cache,
    /// the question of the card up, by its chat
    now: Option<(String, Rc<Choice>)>,
    /// the request last seen for each chat, so its ticks go with it
    asked: HashMap<String, Rc<Choice>>,
    /// by request id
    ticks: HashMap<String, Ticks>,
    /// by chat
    sent: HashMap<String, Sending>,
    /// the answer Claude took, by chat, for the turn that holds it
    done: HashMap<String, Done>,
    /// the bubble as laid out: its request, its rect in the card's units,
    /// the card's place on the screen, and since when it has been there
    placed: Option<Placed>,
    hold: Option<Press>,
    /// the tall question last scrolled to its top: its chat and call
    opened: Option<(String, String)>,
    /// a test's stand-in for ask::answer: what it was given
    #[cfg(test)]
    calls: Option<Vec<Given>>,
}

/// An answer's picks and typed words.
#[cfg(test)]
type Given = (Vec<Vec<usize>>, Vec<String>);

/// Whether `b` is the question `a` was: a request gone from under a question
/// still asked (no rid) is the same one.
fn same(a: &Choice, b: &Choice) -> bool {
    a.session == b.session
        && a.tool_use_id == b.tool_use_id
        && chatq_core::askhook::questions::same(&a.questions, &b.questions)
        && (b.rid.is_empty() || a.rid == b.rid)
}

fn complete(picks: &[Vec<usize>], questions: usize) -> bool {
    questions > 0 && picks.len() == questions && picks.iter().all(|p| !p.is_empty())
}

fn ask_q(q: &Question) -> AskQ {
    AskQ {
        head: q.h.clone(),
        text: q.t.clone(),
        multi: q.m,
        options: q.o.clone(),
    }
}

fn view_of(c: &Choice, picks: Vec<Vec<usize>>, held: f64, sent: Sent, why: String) -> AskView {
    AskView {
        rid: c.rid.clone(),
        questions: c.questions.iter().map(ask_q).collect(),
        picks,
        held,
        sent,
        why,
        at: c.at,
        turn: None,
    }
}

impl App {
    /// The question of the open card's row, asked for with the card's tick:
    /// it reads files, so not with every frame.
    pub(super) fn choice_look(&mut self) {
        let row = (self.chip.entry.as_ref())
            .filter(|_| self.card.open)
            .map(|e| self.row_of(&e.key).unwrap_or(&e.row).clone());
        let chat = row.as_ref().and_then(super::compose::chat_of);
        let (Some(row), Some(chat)) = (row, chat) else {
            return self.choice_none();
        };
        let paths = OverlayPaths::from_data(&self.data.to_string_lossy());
        let found = ask::look(
            &self.data,
            &paths.core.config(),
            &row,
            &mut self.choose.cache,
            Flavour::Desktop,
            chrono::Utc::now(),
        );
        self.choice_took(&chat, found, crate::ui::epoch_ms());
    }

    /// No card to ask for, or none of a chat: its ticks stay.
    pub(super) fn choice_none(&mut self) {
        self.choose.now = None;
        self.choice_close();
    }

    /// The card is going: no hold is left behind, and the choices arm anew.
    pub(super) fn choice_close(&mut self) {
        self.choose.hold = None;
        self.choose.placed = None;
    }

    /// What `chat` asks now, `now` the clock: a sent answer taken, turned
    /// down or waited on too long, and the ticks of a question gone dropped.
    fn choice_took(&mut self, chat: &str, found: Option<Choice>, now: i64) {
        let ch = &mut self.choose;
        let mut found = found.map(Rc::new);
        // typed words to give back to the box, and their question
        let mut back = None;
        if let Some(s) = ch.sent.get(chat) {
            match found.as_ref().filter(|c| same(&s.choice, c)) {
                Some(c) => {
                    let why = if !c.bad.is_empty() && c.bad != s.bad {
                        Some(format!("Claude did not take the answer ({}).", c.bad))
                    } else if now - s.at >= TAKE_MS {
                        Some("Claude has not taken the answer.".to_string())
                    } else {
                        None
                    };
                    match why {
                        Some(why) => {
                            ch.ticks.entry(s.choice.rid.clone()).or_default().why = why;
                            if !s.typed.is_empty() {
                                back = Some((s.typed.clone(), s.choice.rid.clone()));
                            }
                            ch.sent.remove(chat);
                        }
                        None => found = Some(s.choice.clone()),
                    }
                }
                None => {
                    let view = view_of(&s.choice, s.picks.clone(), 0.0, Sent::Done, String::new());
                    let done = Done {
                        view,
                        before: s.before.clone(),
                        at: now,
                        // a typed answer stays an ordinary message
                        bound: !s.typed.is_empty(),
                    };
                    ch.done.insert(chat.to_string(), done);
                    ch.sent.remove(chat);
                }
            }
        }
        if let Some(was) = ch.asked.get(chat)
            && found.as_ref().is_none_or(|c| !same(was, c))
        {
            ch.ticks.remove(&was.rid);
            ch.asked.remove(chat);
        }
        if let Some(c) = found.as_ref().filter(|c| !c.rid.is_empty()) {
            ch.asked.insert(chat.to_string(), c.clone());
        }
        ch.now = found.map(|c| (chat.to_string(), c));
        let rid = ch.now.as_ref().map_or("", |n| n.1.rid.as_str());
        if ch.hold.as_ref().is_some_and(|h| h.rid != rid) {
            ch.hold = None;
        }
        if let Some((text, rid)) = back {
            self.compose_restore(chat, text, rid);
        }
    }

    /// The turn of the answer Claude took, found once the card's model has
    /// it, and kept: the same words said later are only a message.
    pub(super) fn choice_bind(&mut self, now: i64) {
        let row = self.chip.entry.as_ref().filter(|e| e.key == self.card.key);
        let Some(chat) = row.and_then(|e| super::compose::chat_of(&e.row)) else {
            return;
        };
        let (Some(md), Some(d)) = (&self.card.model, self.choose.done.get_mut(&chat)) else {
            return;
        };
        if d.bound || model::s(md, "Tool") == "Asks" {
            return;
        }
        let said = answer_times(md, &d.view);
        let count = |of: &[String], t: &String| of.iter().filter(|x| *x == t).count();
        let new = said.iter().rev();
        d.view.turn = new
            .into_iter()
            .find(|t| count(&said, t) > count(&d.before, t))
            .cloned();
        d.bound = d.view.turn.is_some() || now - d.at >= TAKE_MS;
    }

    /// The bubble as sent, while the card's model is older than the answer
    /// Claude took and still shows the call: else it would go for a moment.
    pub(super) fn choice_lingers(&self, row: &Value, md: &Value, now: i64) -> Option<AskView> {
        let d = self.choose.done.get(&super::compose::chat_of(row)?)?;
        (now - d.at < TAKE_MS && model::s(md, "Tool") == "Asks").then(|| AskView {
            sent: Sent::Sending,
            ..d.view.clone()
        })
    }

    /// The question of `row`'s chat, if it is the one looked at.
    fn choice_of(&self, row: &Value) -> Option<(String, Rc<Choice>)> {
        let chat = super::compose::chat_of(row)?;
        let (of, c) = self.choose.now.as_ref()?;
        (*of == chat).then(|| (chat, c.clone()))
    }

    /// The card's choices for `row`, as drawn at `now`.
    pub(super) fn choice_view(&self, row: &Value, now: i64) -> Option<AskView> {
        let (chat, c) = self.choice_of(row)?;
        let ch = &self.choose;
        // a request gone from under its question: its ticks are under its id
        let rid = match ch.asked.get(&chat) {
            Some(was) if c.rid.is_empty() => &was.rid,
            _ => &c.rid,
        };
        let ticks = ch.ticks.get(rid);
        let sent = ch.sent.get(&chat);
        let mut picks = match sent {
            Some(s) => s.picks.clone(),
            None => ticks.map_or_else(Vec::new, |t| t.picks.clone()),
        };
        picks.resize(c.questions.len(), Vec::new());
        let held = (ch.hold.as_ref())
            .filter(|h| h.rid == c.rid && complete(&picks, c.questions.len()))
            .map(|h| now - h.at)
            .filter(|t| *t >= GAUGE_MS)
            .map_or(0.0, |t| {
                ((t - GAUGE_MS) as f64 / (SEND_MS - GAUGE_MS) as f64).min(1.0)
            });
        // one that cannot be answered now says why, not what an older send did
        let why = ticks
            .map(|t| t.why.clone())
            .filter(|w| !w.is_empty() && (!c.rid.is_empty() || c.why.is_empty()))
            .unwrap_or_else(|| c.why.clone());
        let state = if sent.is_some() {
            Sent::Sending
        } else {
            Sent::No
        };
        Some(view_of(&c, picks, held, state, why))
    }

    /// The answer of `row`'s chat Claude took, for the turn that holds it.
    pub(super) fn choice_answered(&self, row: &Value) -> Option<&AskView> {
        let d = self.choose.done.get(&super::compose::chat_of(row)?)?;
        Some(&d.view)
    }

    /// `chat`'s question can be answered from this card now.
    pub(super) fn choice_open(&self, chat: &str) -> bool {
        self.choice_rid(chat).is_some()
    }

    /// The request `chat`'s question can be answered under now.
    pub(super) fn choice_rid(&self, chat: &str) -> Option<&str> {
        let (of, c) = self.choose.now.as_ref()?;
        (of == chat
            && !c.rid.is_empty()
            && c.until > chrono::Utc::now().timestamp_millis()
            && !self.choose.sent.contains_key(chat))
        .then_some(c.rid.as_str())
    }

    /// Scrolls the talk to `opens` (card::Card::talk_opens), once a
    /// question: the user's own scroll stands after. Whether it did.
    pub(super) fn choice_opens(&mut self, opens: f64) -> bool {
        let Some((chat, c)) = self.choose.now.as_ref().filter(|_| self.card.open) else {
            return false;
        };
        let of = (chat.clone(), c.tool_use_id.clone());
        if opens <= 0.0 || self.choose.opened.as_ref() == Some(&of) {
            return false;
        }
        self.choose.opened = Some(of);
        self.card.scroll = opens;
        // the place this card was left at would take it back (App::card_recall)
        self.card.recall = None;
        true
    }

    /// The card drawn with `prims` at `win`: where its bubble is, and since
    /// when. A card that moves takes the choices with it, under the pointer.
    pub(super) fn choice_placed(&mut self, prims: &[Prim], win: (i32, i32), now: i64) {
        let at = self.choose.now.as_ref().and_then(|(_, c)| {
            let id = hit_bubble(&c.rid);
            let p = prims.iter().find(|p| p.kind == 3 && p.id == id.as_str())?;
            let r = [p.x, p.y, p.w, p.h].map(|v| v.round() as i32);
            Some((c.rid.clone(), r))
        });
        let was = self.choose.placed.take();
        self.choose.placed = at.map(|(rid, r)| {
            let same = |w: &Placed| w.0 == rid && w.1 == r && w.2 == win;
            let since = was.filter(same).map_or(now, |w| w.3);
            (rid, r, win, since)
        });
    }

    /// The pointer is on the bubble of the card.
    fn on_bubble(&self) -> bool {
        let (Some(at), Some((_, r, ..))) = (self.cursor(), self.choose.placed.as_ref()) else {
            return false;
        };
        let win = self.win_rect(CARD);
        let px = f64::from(slint::ComponentHandle::window(&self.scenes[CARD]).scale_factor());
        let [x, y, w, h] = r.map(|v| (f64::from(v) * px).round() as i32);
        win.holds(at.0, at.1) && model::Rect::new(win.x + x, win.y + y, w, h).holds(at.0, at.1)
    }

    /// The bubble's and its rows' hits, from the pointer alone
    /// (App::card_hit).
    pub(super) fn choice_hit(&mut self, id: &str, kind: &str) {
        match kind {
            "down" => self.choice_down(id, crate::ui::epoch_ms()),
            "up" => self.choice_up(crate::ui::epoch_ms()),
            "cancel" if self.choose.hold.take().is_some() => self.layout(self.pos[super::PANEL]),
            _ => {}
        }
    }

    fn choice_down(&mut self, id: &str, now: i64) {
        let Some((chat, c)) = self.choose.now.clone() else {
            return;
        };
        // "choice:<rid>:send", or "choice:<rid>:<q>:<o>" for a row
        let Some(part) = (id.strip_prefix("choice:"))
            .and_then(|r| r.strip_prefix(c.rid.as_str()))
            .and_then(|r| r.strip_prefix(':'))
        else {
            return;
        };
        let part = part
            .split_once(':')
            .and_then(|(q, o)| Some((q.parse().ok()?, o.parse().ok()?)));
        let armed =
            (self.choose.placed.as_ref()).is_some_and(|p| p.0 == c.rid && now - p.3 >= ARM_MS);
        if self.card.going || !armed || !self.choice_open(&chat) || !self.on_bubble() {
            return;
        }
        self.choose.hold = Some(Press {
            rid: c.rid.clone(),
            part,
            at: now,
        });
        // the card's frames from here on (App::choice_tick)
        self.layout(self.pos[super::PANEL]);
    }

    /// The button let go: a click on a row ticks it. Nothing is ever sent
    /// from here.
    fn choice_up(&mut self, now: i64) {
        let Some(h) = self.choose.hold.take() else {
            return;
        };
        let Some((_, c)) = self.choose.now.clone() else {
            return;
        };
        let full =
            (self.choose.ticks.get(&h.rid)).is_some_and(|t| complete(&t.picks, c.questions.len()));
        // held long enough to send and let go: no click
        let click = !full || now - h.at < SEND_MS;
        if let Some((q, o)) = h
            .part
            .filter(|_| click && h.rid == c.rid && self.on_bubble())
        {
            self.choice_toggle(&c, q, o);
        }
        self.layout(self.pos[super::PANEL]);
    }

    fn choice_toggle(&mut self, c: &Choice, q: usize, o: usize) {
        let Some(question) = c.questions.get(q).filter(|x| o < x.o.len()) else {
            return;
        };
        let t = self.choose.ticks.entry(c.rid.clone()).or_default();
        t.picks.resize(c.questions.len(), Vec::new());
        t.why.clear();
        let p = &mut t.picks[q];
        if let Some(i) = p.iter().position(|&x| x == o) {
            p.remove(i);
        } else {
            if !question.m {
                p.clear();
            }
            p.push(o);
            p.sort_unstable();
        }
    }

    /// The card's frame while the bubble is pressed. The release is looked
    /// for here too: the card drawn anew under a press loses its "up", and
    /// an answer must not go from a button already let go.
    pub(super) fn choice_tick(&mut self, now: i64) {
        let Some(h) = self.choose.hold.as_ref() else {
            return;
        };
        let at = h.at;
        if !self.button_down() {
            return self.choice_up(now);
        }
        if !self.card.open || !self.on_bubble() {
            self.choose.hold = None;
            return;
        }
        let Some((chat, c)) = self.choose.now.clone() else {
            return;
        };
        let picks = (self.choose.ticks.get(&c.rid)).map_or_else(Vec::new, |t| t.picks.clone());
        if now - at >= SEND_MS && complete(&picks, c.questions.len()) && self.choice_open(&chat) {
            self.choose.hold = None;
            let other = vec![String::new(); c.questions.len()];
            self.choice_send(&chat, c, picks, other, now);
        }
    }

    /// When the card next needs drawing for a press on the bubble.
    pub(super) fn choice_wake(&self, now: i64) -> Option<i64> {
        self.choose.hold.as_ref().map(|_| now + 16)
    }

    /// The answer handed to ask.rs; whether it was written. One that was not
    /// keeps its ticks and says why.
    fn choice_send(
        &mut self,
        chat: &str,
        c: Rc<Choice>,
        picks: Vec<Vec<usize>>,
        other: Vec<String>,
        now: i64,
    ) -> bool {
        let md = self.card.model.as_ref();
        let sent_view = view_of(&c, picks.clone(), 0.0, Sent::Done, String::new());
        let before = md.map_or_else(Vec::new, |m| answer_times(m, &sent_view));
        let typed = other.iter().find(|o| !o.is_empty()).cloned();
        let end = self.choice_deliver(&c, &picks, &other);
        let why = match end {
            End::Sent => "",
            End::Answered => "Another answer was just sent.",
            End::Gone => "The question is gone.",
            End::NoKey => "No phone is paired.",
            End::Unwritten => "The answer could not be written.",
        };
        selflog::line(&format!("card: ask: answer, written {}", why.is_empty()));
        let t = self.choose.ticks.entry(c.rid.clone()).or_default();
        t.why = why.to_string();
        let sent = why.is_empty();
        // the ticks stay as they were: a typed answer's picks are the sending's
        if sent {
            let bad = c.bad.clone();
            let s = Sending {
                choice: c,
                picks,
                at: now,
                bad,
                before,
                typed: typed.unwrap_or_default(),
            };
            self.choose.sent.insert(chat.to_string(), s);
        }
        self.layout(self.pos[super::PANEL]);
        sent
    }

    fn choice_deliver(&mut self, c: &Choice, picks: &[Vec<usize>], other: &[String]) -> End {
        #[cfg(test)]
        if let Some(calls) = self.choose.calls.as_mut() {
            calls.push((picks.to_vec(), other.to_vec()));
            return End::Sent;
        }
        let paths = OverlayPaths::from_data(&self.data.to_string_lossy());
        ask::answer(
            &self.data,
            &paths.core.config(),
            c,
            picks,
            other,
            Flavour::Desktop,
            chrono::Utc::now(),
        )
    }

    /// The box's words as the answer to `chat`'s question: whether they were
    /// written, or why not, to be said under the box.
    pub(super) fn choice_typed(&mut self, chat: &str, text: &str) -> Result<bool, &'static str> {
        let Some((of, c)) = self.choose.now.clone() else {
            return Ok(false);
        };
        if of != chat {
            return Ok(false);
        }
        // what goes is cut there (answers::other_text), so none goes cut
        if text.encode_utf16().count() > OTHER_MAX {
            return Err("An answer takes 500 characters at most.");
        }
        let n = c.questions.len();
        let mut picks = (self.choose.ticks.get(&c.rid)).map_or_else(Vec::new, |t| t.picks.clone());
        picks.resize(n, Vec::new());
        let mut other = vec![String::new(); n];
        let q = if n == 1 {
            if !c.questions[0].m {
                picks[0].clear();
            }
            0
        } else {
            let mut open = (0..n).filter(|&i| picks[i].is_empty());
            match (open.next(), open.next()) {
                (Some(i), None) => i,
                _ => return Err("Pick for the others first."),
            }
        };
        other[q] = text.to_string();
        self.choose.hold = None;
        Ok(self.choice_send(chat, c, picks, other, crate::ui::epoch_ms()))
    }
}

#[cfg(test)]
mod tests {
    use chatq_core::fsx;
    use chatq_core::wire::b64url_encode;
    use serde_json::{Value, json};

    use super::*;
    use crate::app::test_app;
    use crate::card::ask::hit_row;
    use crate::card::compose::BOX;
    use crate::device::testkit;
    use crate::scene;

    const RID: &str = "r1";
    const CHAT: &str = "claude:s-1";

    fn row() -> Value {
        json!({ "key": "s:1", "kind": "session", "provider": "claude", "status": "waiting",
            "sessionId": "S-1", "cwd": "C:/w", "title": "Fix the build" })
    }

    /// A question per entry of `multi`, three options each.
    fn choice(rid: &str, multi: &[bool]) -> Choice {
        let questions = multi
            .iter()
            .enumerate()
            .map(|(i, &m)| Question {
                t: format!("Question {i}?"),
                h: format!("H{i}"),
                m,
                o: ["a", "b", "c"]
                    .map(|l| (l.to_string(), String::new()))
                    .to_vec(),
            })
            .collect();
        Choice {
            key: "s:1".into(),
            session: "S-1".into(),
            rid: rid.into(),
            qh: "qh".into(),
            until: chrono::Utc::now().timestamp_millis() + 600_000,
            tool_use_id: "toolu_1".into(),
            questions,
            why: String::new(),
            bad: String::new(),
            at: None,
        }
    }

    fn bubble(rid: &str) -> Vec<Prim> {
        vec![scene::hit(
            &hit_bubble(rid),
            0.0,
            0.0,
            100.0,
            100.0,
            0.0,
            scene::HAND,
            0,
        )]
    }

    /// The card open on the chat, its bubble long enough up to be armed, the
    /// pointer on it and the button down.
    fn app(name: &str, multi: &[bool]) -> App {
        let mut a = test_app(name);
        a.chip.entry = Some(crate::chip::Entry {
            key: "s:1".into(),
            row: row(),
            rect: model::Rect::new(0, 0, 10, 10),
            tile: None,
            quest: false,
        });
        a.card.key = "s:1".into();
        a.card.open = true;
        a.pos[CARD] = (0, 0);
        a.sizes[CARD] = (400, 400);
        a.drive = Some(a.data.join("drive"));
        a.drive_down = true;
        a.fake = Some((5, 5));
        a.choose.calls = Some(Vec::new());
        let now = crate::ui::epoch_ms();
        a.choice_took(CHAT, Some(choice(RID, multi)), now);
        a.choice_placed(&bubble(RID), (0, 0), now - ARM_MS);
        a
    }

    fn view(a: &App) -> AskView {
        a.choice_view(&row(), crate::ui::epoch_ms()).unwrap()
    }

    fn click(a: &mut App, q: usize, o: usize) {
        let id = hit_row(RID, q, o);
        a.card_hit(&id, "down");
        a.card_hit(&id, "up");
    }

    fn calls(a: &App) -> &[Given] {
        a.choose.calls.as_deref().unwrap()
    }

    /// A press on the bubble, held `ms` and then a frame.
    fn held(a: &mut App, id: &str, ms: i64) {
        a.card_hit(id, "down");
        if let Some(h) = a.choose.hold.as_mut() {
            h.at -= ms;
        }
        a.choice_tick(crate::ui::epoch_ms());
    }

    fn send(a: &mut App) {
        held(a, &hit_bubble(RID), SEND_MS);
    }

    #[test]
    fn a_click_ticks_one_or_several() {
        let mut a = app("choice-toggle", &[false, true]);
        click(&mut a, 0, 1);
        click(&mut a, 0, 2);
        click(&mut a, 1, 2);
        click(&mut a, 1, 0);
        assert_eq!(view(&a).picks, [vec![2], vec![0, 2]]);
        click(&mut a, 0, 2);
        click(&mut a, 1, 2);
        assert_eq!(view(&a).picks, [vec![], vec![0]]);
        assert!(calls(&a).is_empty());
    }

    #[test]
    fn a_hold_sends_and_the_ticks_stay() {
        let mut a = app("choice-hold", &[false]);
        click(&mut a, 0, 1);
        send(&mut a);
        assert_eq!(calls(&a), [(vec![vec![1]], vec![String::new()])]);
        let v = view(&a);
        assert!(matches!(v.sent, Sent::Sending));
        assert_eq!(v.picks, [vec![1]]);
        // no second one while it is on its way
        send(&mut a);
        assert_eq!(calls(&a).len(), 1);
        // the question gone: the answer is kept for its turn
        a.choice_took(CHAT, None, crate::ui::epoch_ms());
        assert!(a.choice_view(&row(), 0).is_none());
        let done = a.choice_answered(&row()).unwrap();
        assert!(matches!(done.sent, Sent::Done));
        assert_eq!(done.picks, [vec![1]]);
    }

    #[test]
    fn let_go_early_or_not_all_picked_sends_nothing() {
        let mut a = app("choice-early", &[false, false]);
        click(&mut a, 0, 0);
        send(&mut a);
        assert!(calls(&a).is_empty(), "one question has no pick");
        assert_eq!(view(&a).held, 0.0);
        a.card_hit(&hit_bubble(RID), "up");
        click(&mut a, 1, 0);
        held(&mut a, &hit_bubble(RID), SEND_MS - 100);
        assert!(view(&a).held > 0.0, "the gauge");
        a.card_hit(&hit_bubble(RID), "up");
        assert!(calls(&a).is_empty() && a.choose.hold.is_none());
        // the "up" lost under a redraw: the frame sees the button
        held(&mut a, &hit_row(RID, 1, 2), 0);
        a.drive_down = false;
        a.choice_tick(crate::ui::epoch_ms());
        assert_eq!(view(&a).picks, [vec![0], vec![2]]);
        assert!(calls(&a).is_empty() && a.choose.hold.is_none());
    }

    #[test]
    fn choices_just_up_or_moved_take_no_press() {
        let mut a = app("choice-arm", &[false]);
        let now = crate::ui::epoch_ms();
        a.choice_close();
        a.choice_placed(&bubble(RID), (0, 0), now);
        click(&mut a, 0, 0);
        assert_eq!(view(&a).picks, [Vec::<usize>::new()]);
        a.choice_placed(&bubble(RID), (0, 0), now - ARM_MS);
        a.choice_placed(&bubble(RID), (0, 0), now - ARM_MS);
        click(&mut a, 0, 0);
        assert_eq!(
            view(&a).picks,
            [Vec::<usize>::new()],
            "the same bubble keeps its time"
        );
        a.choice_close();
        a.choice_placed(&bubble(RID), (0, 0), now - ARM_MS);
        click(&mut a, 0, 0);
        assert_eq!(view(&a).picks, [vec![0]]);
    }

    #[test]
    fn a_tall_question_opens_at_its_top_once() {
        let mut a = app("choice-opens", &[false]);
        assert!(!a.choice_opens(0.0), "one that fits");
        assert!(a.choice_opens(120.0));
        assert_eq!(a.card.scroll, 120.0);
        a.card.scroll = 0.0;
        assert!(!a.choice_opens(120.0), "the user's scroll stands");
        let mut next = choice("r2", &[false]);
        next.tool_use_id = "toolu_2".into();
        a.choice_took(CHAT, Some(next), crate::ui::epoch_ms());
        assert!(a.choice_opens(120.0));
    }

    #[test]
    fn the_pointer_leaving_stops_the_hold() {
        let mut a = app("choice-leave", &[false]);
        click(&mut a, 0, 0);
        a.card_hit(&hit_bubble(RID), "down");
        a.fake = Some((200, 200));
        a.choose.hold.as_mut().unwrap().at -= SEND_MS;
        a.choice_tick(crate::ui::epoch_ms());
        assert!(a.choose.hold.is_none() && calls(&a).is_empty());
    }

    #[test]
    fn ticks_outlast_the_card_and_go_with_the_question() {
        let mut a = app("choice-keep", &[false]);
        click(&mut a, 0, 2);
        a.choice_none();
        let now = crate::ui::epoch_ms();
        a.choice_took(CHAT, Some(choice(RID, &[false])), now);
        assert_eq!(view(&a).picks, [vec![2]]);
        a.choice_took(CHAT, Some(choice("r2", &[false])), now);
        assert_eq!(view(&a).picks, [Vec::<usize>::new()]);
        assert!(!a.choose.ticks.contains_key(RID));
    }

    #[test]
    fn a_bad_answer_or_a_long_wait_comes_back() {
        let mut a = app("choice-bad", &[false]);
        click(&mut a, 0, 1);
        send(&mut a);
        let now = crate::ui::epoch_ms();
        let mut bad = choice(RID, &[false]);
        bad.bad = "not one answer per question".into();
        a.choice_took(CHAT, Some(bad), now);
        let v = view(&a);
        assert!(matches!(v.sent, Sent::No));
        assert_eq!(v.picks, [vec![1]]);
        assert!(v.why.contains("not one answer per question"), "{}", v.why);
        a.choice_placed(&bubble(RID), (0, 0), now - ARM_MS);
        send(&mut a);
        assert_eq!(calls(&a).len(), 2);
        // no request file in between is still this question
        a.choice_took(CHAT, Some(choice("", &[false])), now);
        assert!(matches!(view(&a).sent, Sent::Sending));
        a.choice_took(CHAT, Some(choice(RID, &[false])), now + TAKE_MS + 1000);
        let v = view(&a);
        assert!(!v.rid.is_empty());
        assert!(matches!(v.sent, Sent::No));
        assert_eq!(
            (v.picks, v.why.as_str()),
            (vec![vec![1]], "Claude has not taken the answer.")
        );
    }

    fn typing(name: &str, multi: &[bool]) -> App {
        let mut a = app(name, multi);
        a.compose_place(&[scene::hit(BOX, 0.0, 0.0, 100.0, 24.0, 0.0, scene::TEXT, 0)]);
        a
    }

    fn enter(a: &mut App, text: &str) {
        a.compose_type(text);
        assert!(a.compose_key("send"));
    }

    fn said(a: &App) -> String {
        let c = a.compose_view(&row()).unwrap();
        c.said.map_or_else(String::new, |s| s.0)
    }

    #[test]
    fn typed_words_answer_one_question() {
        for (multi, want) in [(false, vec![]), (true, vec![1])] {
            let mut a = typing("choice-typed-one", &[multi]);
            assert_eq!(a.compose_view(&row()).unwrap().to, "Or type another answer");
            click(&mut a, 0, 1);
            enter(&mut a, " my own ");
            assert_eq!(calls(&a), [(vec![want], vec!["my own".to_string()])]);
            let c = a.compose_view(&row()).unwrap();
            assert!(c.text.is_empty() && !c.sending);
            assert_ne!(c.to, "Or type another answer", "sent: a message box again");
        }
    }

    #[test]
    fn typed_words_go_to_the_one_question_left() {
        let mut a = typing("choice-typed-two", &[false, false]);
        enter(&mut a, "both?");
        assert_eq!(said(&a), "Pick for the others first.");
        assert!(calls(&a).is_empty());
        click(&mut a, 1, 2);
        enter(&mut a, "mine");
        let other = vec!["mine".to_string(), String::new()];
        assert_eq!(calls(&a), [(vec![vec![], vec![2]], other)]);
    }

    #[test]
    fn the_box_is_as_ever_when_it_cannot_answer() {
        let mut a = typing("choice-box", &[false]);
        a.choice_took(CHAT, Some(choice("", &[false])), crate::ui::epoch_ms());
        assert_ne!(a.compose_view(&row()).unwrap().to, "Or type another answer");
        assert!(!a.choice_open(CHAT) && !a.box_answers(CHAT));
        a.choice_took(CHAT, Some(choice(RID, &[false])), crate::ui::epoch_ms());
        assert!(a.box_answers(CHAT));
        // a picked time makes it a message to queue
        a.compose_click("compose:pick:when:30m");
        assert!(a.choice_open(CHAT) && !a.box_answers(CHAT));
    }

    /// The card's model: the call still open, or your turns after it.
    fn talk(turns: &[(&str, &str)]) -> Value {
        let turns: Vec<Value> = turns
            .iter()
            .map(|(at, t)| json!({ "Who": "YOU", "At": at, "Text": t }))
            .collect();
        json!({ "Tool": "", "Turns": turns })
    }

    #[test]
    fn a_card_that_moved_arms_anew() {
        let mut a = app("choice-moved", &[false]);
        let now = crate::ui::epoch_ms();
        a.choice_placed(&bubble(RID), (0, -20), now);
        click(&mut a, 0, 0);
        assert_eq!(view(&a).picks, [Vec::<usize>::new()]);
        a.choice_placed(&bubble(RID), (0, -20), now);
        assert_eq!(a.choose.placed.as_ref().unwrap().3, now, "still there");
    }

    #[test]
    fn a_sent_bubble_stays_until_the_model_has_the_answer() {
        let mut a = app("choice-linger", &[false]);
        click(&mut a, 0, 1);
        a.card.model = Some(talk(&[("14:00", "b")]));
        send(&mut a);
        let now = crate::ui::epoch_ms();
        a.choice_took(CHAT, None, now);
        let stale = json!({ "Tool": "Asks", "Turns": [] });
        let v = a.choice_lingers(&row(), &stale, now).expect("kept");
        assert_eq!((v.sent, v.picks.clone()), (Sent::Sending, vec![vec![1]]));
        assert!(a.choice_lingers(&row(), &stale, now + TAKE_MS).is_none());
        a.card.model = Some(stale);
        a.choice_bind(now);
        assert_eq!(a.choice_answered(&row()).unwrap().turn, None);
        // caught up: the new turn, not the old one of the same words
        let md = talk(&[("14:00", "b"), ("14:10", "b")]);
        assert!(a.choice_lingers(&row(), &md, now).is_none());
        a.card.model = Some(md);
        a.choice_bind(now);
        let turn = |a: &App| a.choice_answered(&row()).unwrap().turn.clone();
        assert_eq!(turn(&a).as_deref(), Some("14:10"));
        a.card.model = Some(talk(&[("14:10", "b"), ("14:30", "b")]));
        a.choice_bind(now);
        assert_eq!(turn(&a).as_deref(), Some("14:10"), "bound once");
    }

    #[test]
    fn an_older_why_does_not_hide_why_it_cannot_be_answered() {
        let mut a = app("choice-why", &[false]);
        click(&mut a, 0, 1);
        send(&mut a);
        let now = crate::ui::epoch_ms();
        a.choice_took(CHAT, Some(choice(RID, &[false])), now + TAKE_MS + 1000);
        let mut shut = choice("", &[false]);
        shut.why = "That chat has ended.".into();
        a.choice_took(CHAT, Some(shut), now);
        assert_eq!(view(&a).why, "That chat has ended.");
    }

    #[test]
    fn a_tall_question_is_not_scrolled_back_by_the_kept_place() {
        let mut a = app("choice-recall", &[false]);
        a.card.recall = Some(0.0);
        assert!(a.choice_opens(120.0));
        assert_eq!(a.card.recall, None);
    }

    #[test]
    fn words_begun_before_the_question_do_not_answer_it() {
        let mut a = typing("choice-draft", &[false]);
        a.choice_none();
        a.compose_type("also update the docs");
        let now = crate::ui::epoch_ms();
        a.choice_took(CHAT, Some(choice(RID, &[false])), now);
        assert!(a.choice_open(CHAT));
        assert!(!a.box_answers(CHAT) && !a.send_answers());
        // nor words begun for the question before this one
        a.compose_type("");
        a.compose_type("yes");
        assert!(a.box_answers(CHAT));
        a.choice_took(CHAT, Some(choice("r2", &[false])), now);
        assert!(!a.box_answers(CHAT));
        assert!(calls(&a).is_empty());
    }

    #[test]
    fn a_typed_answer_too_long_is_not_cut() {
        let mut a = typing("choice-long", &[false]);
        let long = "x".repeat(OTHER_MAX + 1);
        enter(&mut a, &long);
        assert_eq!(said(&a), "An answer takes 500 characters at most.");
        assert!(calls(&a).is_empty());
        assert_eq!(a.compose_view(&row()).unwrap().text, long);
        enter(&mut a, &"x".repeat(OTHER_MAX));
        assert_eq!(calls(&a).len(), 1);
    }

    #[test]
    fn a_typed_answer_not_taken_comes_back_with_the_tick() {
        let mut a = typing("choice-typed-back", &[false]);
        click(&mut a, 0, 1);
        enter(&mut a, "hotfix");
        assert!(a.compose_view(&row()).unwrap().text.is_empty());
        let now = crate::ui::epoch_ms();
        a.choice_took(CHAT, Some(choice(RID, &[false])), now + TAKE_MS + 1000);
        assert_eq!(view(&a).picks, [vec![1]]);
        assert_eq!(a.compose_view(&row()).unwrap().text, "hotfix");
        assert!(a.box_answers(CHAT), "still this question's words");
    }

    /// The drive, a scene, overlay-cmd and the panel's parts are all reached
    /// by a write in data/: none of them ticks or answers, a box full of
    /// words or not.
    #[test]
    fn no_file_reaches_an_answer() {
        let mut a = typing("choice-files", &[false]);
        click(&mut a, 0, 0);
        a.compose_type("typed");
        let key = json!({"value": testkit::protect(&b64url_encode(&[5; 32])), "protected": true});
        let cfg = json!({"reply": {"on": true, "key": key}});
        fsx::save_text(&a.data.join("config.json"), &cfg.to_string()).unwrap();
        let ids = [hit_bubble(RID), hit_row(RID, 0, 1)];
        let mut lines = vec!["click compose:send".to_string()];
        for id in &ids {
            for verb in ["click", "key", "menu"] {
                lines.push(format!("{verb} {id}"));
            }
        }
        lines.push("say-pick 0".into());
        for l in &lines {
            a.drive_line(l);
            a.press_part(&ids[0]);
            a.choice_tick(crate::ui::epoch_ms() + SEND_MS);
        }
        // the same through a scene's file
        let cue: Vec<String> = lines.iter().map(|l| format!("drive {l}")).collect();
        fsx::save_text(&a.data.join("scene-in"), &cue.join("\n")).unwrap();
        a.cue_poll();
        let verbs = format!("{}\nchoice:{RID}:send\n", ids[1]);
        fsx::save_text(&a.data.join("overlay-cmd"), &verbs).unwrap();
        a.choice_tick(crate::ui::epoch_ms() + SEND_MS);
        assert!(calls(&a).is_empty());
        assert!(a.choose.hold.is_none());
        assert_eq!(view(&a).picks, [vec![0]]);
        assert_eq!(a.compose_view(&row()).unwrap().text, "typed");
        // the user's own Enter does answer
        assert!(a.compose_key("send"));
        assert_eq!(calls(&a).len(), 1);
    }
}
