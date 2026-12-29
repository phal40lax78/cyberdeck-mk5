//! A waiting question in the chat card: its words stay in Claude's bubbles,
//! and every choice sits in one bubble of yours, held to send. The card only
//! draws it; what is picked and how far a hold is come in with `AskView`.

use std::ops::Range;

use chatq_core::transcript::{net_trim, squash};
use serde_json::{Value, json};

use super::{
    Bubbles, In, META_MARK, MSG_BEVEL, MSG_PAD_X, MSG_PAD_Y, MSG_TAIL_H, MSG_W, MsgBox,
    bubble_frame, key_text, say_hit, view_mark,
};
use crate::art::Shape;
use crate::card::INNER;
use crate::hud::alpha;
use crate::model::{self, eq, is_in, s};
use crate::scene::{self, Draw, Font, Measure, Prim};

/// The room over the bubble for "Hold to send", kept whether it says it or
/// not, so nothing moves when the last pick is made.
pub(super) const HINT_H: f64 = 15.0;
// a row's mark and the words beside it
const LEAD: f64 = 15.0;
const END: &str = "Go ahead with that.";

/// One question: its header and words, whether several may be picked, and
/// its options as (label, about).
#[derive(Clone, Debug, PartialEq)]
pub struct AskQ {
    pub head: String,
    pub text: String,
    pub multi: bool,
    pub options: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sent {
    #[default]
    No,
    Sending,
    Done,
}

/// A question as its card shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AskView {
    /// the request an answer goes to; "" to show the choices only
    pub rid: String,
    pub questions: Vec<AskQ>,
    /// the options picked, by index, one list a question
    pub picks: Vec<Vec<usize>>,
    /// how far the hold has come, 0 to 1
    pub held: f64,
    pub sent: Sent,
    /// the small dim line under the bubble, "" for none
    pub why: String,
    /// when it was asked, Unix milliseconds
    pub at: Option<i64>,
    /// the At of the turn that answers it, once the talk has it
    pub turn: Option<String>,
}

impl AskView {
    fn picked(&self, q: usize) -> &[usize] {
        self.picks.get(q).map_or(&[], Vec::as_slice)
    }

    /// Every question has a pick.
    fn ready(&self) -> bool {
        (0..self.questions.len()).all(|q| !self.picked(q).is_empty())
    }

    /// A press on the bubble counts.
    fn live(&self) -> bool {
        !self.rid.is_empty() && self.sent == Sent::No
    }

    /// The words before a question's rows.
    fn lead(&self, q: usize) -> String {
        if self.questions.len() == 1 {
            let words = if self.picked(q).is_empty() {
                "Hmm, maybe"
            } else {
                "I'd go with"
            };
            return words.into();
        }
        let head = &self.questions[q].head;
        match (q, head.is_empty()) {
            (0, false) => format!("For {head}, I'd go with"),
            (0, true) => "I'd go with".into(),
            (_, false) => format!("And for {head},"),
            (_, true) => "And".into(),
        }
    }
}

/// A row's hit: a click toggles it, a press starts the hold.
pub fn hit_row(rid: &str, q: usize, o: usize) -> String {
    format!("choice:{rid}:{q}:{o}")
}

/// The bubble's hit, under the rows': a press starts the hold.
pub fn hit_bubble(rid: &str) -> String {
    format!("choice:{rid}:send")
}

/// Whether there is anything to pick: a question with no choices is its
/// words alone.
pub(super) fn has_bubble(v: &AskView) -> bool {
    v.questions.iter().any(|q| !q.options.is_empty())
}

/// The asking's time as the talk says a message's: the clock, the day before
/// it past today, the date past a week.
pub(super) fn when(v: &AskView, inp: &In) -> String {
    let Some(ms) = v.at else {
        return String::new();
    };
    let (at, now) = ((inp.wall)(ms), (inp.wall)(inp.now_ms));
    let form = match (now.date() - at.date()).num_days() {
        0 => "%H:%M",
        d if d < 7 => "%a %H:%M",
        _ => "%b %-d",
    };
    at.format(form).to_string()
}

fn question_turns<'a>(v: &'a AskView, at: &'a str) -> impl Iterator<Item = Value> + 'a {
    v.questions
        .iter()
        .map(move |q| json!({ "Who": "CLAUDE", "At": at, "Text": q.text }))
}

fn turns_of(md: &Value) -> Vec<Value> {
    model::list(md, "Turns").into_iter().cloned().collect()
}

/// `md` with the questions as Claude's newest messages, and without the
/// foot's call that only said them again: the state's line stays.
pub fn with_questions(md: &Value, ask: &AskView, at: &str) -> Value {
    let mut turns = turns_of(md);
    turns.extend(question_turns(ask, at));
    // Claude's, then Copilot's call as the card names any it waits to make
    let asks = is_in(&s(md, "Tool"), &["Asks", "Allow ask_user"]);
    let mut out = md.clone();
    if let Some(o) = out.as_object_mut() {
        o.insert("Turns".into(), turns.into());
        if asks {
            for k in ["Tool", "What", "Call"] {
                o.insert(k.into(), "".into());
            }
        }
    }
    out
}

/// Whether a turn's words are the answer `v` holds: a line a question, the
/// labels picked joined by ", " (card/tail.rs answers_of). A typed answer is
/// no match, so its words stay as they were said.
fn answers(v: &AskView, text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    !v.questions.is_empty()
        && lines.len() == v.questions.len()
        && v.questions.iter().enumerate().all(|(q, question)| {
            let mut picks = v.picked(q).to_vec();
            picks.sort_unstable();
            let labels: Vec<&str> = picks
                .iter()
                .filter_map(|&o| question.options.get(o).map(|x| x.0.as_str()))
                .collect();
            !labels.is_empty()
                && net_trim(&squash(&labels.join(", "))) == net_trim(&squash(lines[q]))
        })
}

/// The At of each of your turns whose words are the answer `v` holds, the
/// oldest first.
pub(crate) fn answer_times(md: &Value, v: &AskView) -> Vec<String> {
    turns_of(md)
        .iter()
        .filter(|t| eq(&s(t, "Who"), "YOU") && answers(v, &s(t, "Text")))
        .map(|t| s(t, "At"))
        .collect()
}

/// `md` with the questions again before the turn that answered them (`v.turn`,
/// bound once by App::choice_bind: a later message of the same words is not
/// it), and that turn's place: the transcript keeps the answers alone, and the
/// questions stay with them. None with no such turn.
pub(super) fn with_answered(md: &Value, v: &AskView, at: &str) -> Option<(Value, usize)> {
    let turn = v.turn.as_deref()?;
    let mut turns = turns_of(md);
    let place = turns.iter().rposition(|t| {
        eq(&s(t, "Who"), "YOU") && s(t, "At") == turn && answers(v, &s(t, "Text"))
    })?;
    turns.splice(place..place, question_turns(v, at));
    let mut out = md.clone();
    out.as_object_mut()?.insert("Turns".into(), turns.into());
    Some((out, place + v.questions.len()))
}

/// Never cut: what is picked must be read whole first.
#[allow(clippy::too_many_arguments)]
fn words(out: &mut Vec<Prim>, x: f64, y: f64, w: f64, h: f64, t: &str, ink: u32, f: Font) {
    out.push(scene::text(x, y, w, h, t, ink, f, true, 0, 0));
}

/// The bubble of choices, `bw` wide at (bx, top); `live` takes its hits and
/// shows its gauge. Its height, the tail not included.
pub(super) fn choices(
    d: &mut Draw,
    m: &dyn Measure,
    bub: &Bubbles,
    v: &AskView,
    (bx, top, bw): (f64, f64, f64),
    live: bool,
) -> f64 {
    let (f12, f10) = (Font::new(12.0), Font::new(10.0));
    let wide = bw - 2.0 * MSG_PAD_X;
    let tw = wide - LEAD;
    let small = alpha(bub.dim, 0.8);
    let mut at = top + MSG_PAD_Y;
    let mut out: Vec<Prim> = Vec::new();
    let mut rows: Vec<(usize, usize, f64, f64)> = Vec::new();
    for (q, question) in v.questions.iter().enumerate() {
        if question.options.is_empty() {
            continue;
        }
        let lead = v.lead(q);
        let h = m.size(&lead, f12, Some(wide), 0).1;
        words(
            &mut out,
            bx + MSG_PAD_X,
            at,
            wide,
            h,
            &lead,
            bub.sent_ink,
            f12,
        );
        at += h + 3.0;
        for (o, (label, about)) in question.options.iter().enumerate() {
            let from = at;
            let on = v.picked(q).contains(&o);
            let ink = if on { bub.sent_ink } else { bub.dim };
            let th = m.size(label, f12, Some(tw), 0).1;
            let (cx, cy) = (bx + MSG_PAD_X + 5.0, at + th / 2.0);
            // round: pick one; square: pick several
            let round = if question.multi { 1.0 } else { 4.5 };
            let (fill, edge) = if on {
                (bub.sent_edge, bub.sent_edge)
            } else {
                (0, ink)
            };
            out.push(scene::rect(
                cx - 4.5,
                cy - 4.5,
                9.0,
                9.0,
                round,
                fill,
                edge,
                1.0,
            ));
            if on {
                let tick = vec![(cx - 2.5, cy), (cx - 0.7, cy + 2.0), (cx + 2.8, cy - 2.2)];
                out.extend(scene::path(
                    &Shape::from_figures(&[(tick, false)]),
                    0,
                    0xFF0E_0E17,
                    1.4,
                    false,
                    true,
                ));
            }
            words(&mut out, bx + MSG_PAD_X + LEAD, at, tw, th, label, ink, f12);
            at += th;
            if !about.is_empty() {
                let h = m.size(about, f10, Some(tw), 0).1;
                let ink = if on { bub.dim } else { small };
                words(&mut out, bx + MSG_PAD_X + LEAD, at, tw, h, about, ink, f10);
                at += h;
            }
            at += 4.0;
            rows.push((q, o, from - 2.0, at - from));
        }
    }
    // its room is kept while a question has no pick
    let h = m.size(END, f12, None, 0).1;
    if v.ready() {
        words(
            &mut out,
            bx + MSG_PAD_X,
            at,
            wide,
            h,
            END,
            bub.sent_ink,
            f12,
        );
    }
    at += h;
    let bh = at + MSG_PAD_Y - top;
    let mb = MsgBox {
        x: bx,
        y: top,
        w: bw,
        h: bh,
    };
    bubble_frame(d, mb, true, bub.sent_fill, bub.sent_edge);
    if live && v.held > 0.0 {
        let g = (bw * v.held.min(1.0)).clamp(MSG_BEVEL, bw - 1.0);
        let foot = top + bh;
        let gauge = Shape::poly(&[
            (bx, top),
            (bx + g, top),
            (bx + g, foot),
            (bx + MSG_BEVEL, foot),
            (bx, foot - MSG_BEVEL),
        ]);
        d.add_opt(scene::path(
            &gauge,
            alpha(bub.sent_edge, 0.38),
            0,
            0.0,
            false,
            false,
        ));
    }
    for p in out {
        d.add(p);
    }
    if live {
        let id = hit_bubble(&v.rid);
        d.add(scene::hit(&id, bx, top, bw, bh, 0.0, scene::HAND, 0));
        for (q, o, y, h) in rows {
            let id = hit_row(&v.rid, q, o);
            d.add(scene::hit(&id, bx, y, bw, h, 0.0, scene::HAND, 0));
        }
    }
    bh
}

/// The waiting question's block from `y`: the hint's room, the bubble and
/// the line saying why. Its height, and the hint's prims, which a talk
/// scrolled into the bubble pins at its view's top.
pub(super) fn block(
    d: &mut Draw,
    m: &dyn Measure,
    inp: &In,
    bub: &Bubbles,
    v: &AskView,
    y: f64,
) -> (f64, Range<usize>) {
    let f10 = Font::new(10.0);
    let from = d.prims.len();
    if !v.rid.is_empty() {
        match v.sent {
            Sent::No if v.ready() => {
                let ink = if bub.hud { 0xFF5E_F6FF } else { bub.sent_edge };
                let mid = y + HINT_H / 2.0 - 0.5;
                key_text(d, 0.0, mid, INNER, "Hold to send", ink, f10, 2);
            }
            Sent::Sending => {
                let (x, top) = (INNER - META_MARK, y + (HINT_H - META_MARK) / 2.0);
                view_mark(
                    d,
                    bub.hud,
                    "hold",
                    x,
                    top,
                    META_MARK,
                    inp.look.argb("faint"),
                );
                say_hit(d, inp, "sending\u{2026}", x, top, META_MARK, META_MARK);
            }
            _ => {}
        }
    }
    let hint = from..d.prims.len();
    let bw = INNER * MSG_W;
    let top = y + HINT_H;
    let bh = choices(d, m, bub, v, (INNER - bw, top, bw), v.live());
    let mut at = top + bh + MSG_TAIL_H;
    if !v.why.is_empty() {
        let h = m.size(&v.why, f10, Some(INNER), 0).1;
        d.add(scene::text(
            0.0,
            at + 2.0,
            INNER,
            h,
            &v.why,
            bub.dim,
            f10,
            true,
            0,
            2,
        ));
        at += 2.0 + h;
    }
    (at + 4.0 - y, hint)
}
