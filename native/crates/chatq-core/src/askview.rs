//! What a needs input alert's page carries about the question its chat waits
//! on, and whether the phone may answer it,
//! over [pending_ask] and the requests on disk. Vector:
//! native/vectors/ask-view.json.

use crate::askhook::config::{ask_config, max_mode};
use crate::askhook::digest;
use crate::askhook::questions::{self, Question};
use crate::askpending::{Pending, pending_ask};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::permitrun::link_channel;
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use chrono::TimeDelta;
use serde_json::{Map, Value, json};
use std::path::Path;

/// The caps, in UTF-16 units.
const QUESTION: usize = 2000;
const HEADER: usize = 60;
const LABEL: usize = 300;
const DESCRIPTION: usize = 2000;
const TOTAL: usize = 16384;
const SQUEEZE: usize = 300;

/// What [view] reads.
pub struct Inputs<'a> {
    pub session_id: &'a str,
    /// the chat's own transcript: never one a request names
    pub path: &'a Path,
    /// the reply config's `Links`
    pub links: bool,
    /// config.json's value
    pub cfg: &'a Value,
    /// every request in `data/ask/`, as read
    pub requests: &'a [Value],
    pub now: Instant,
    pub fl: Flavour,
    /// the zone a zoneless stamp is read in
    pub zone: Zone,
}

fn len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// A text cut to `max` units, never
/// through a surrogate pair, and whether it was.
fn cut(text: &str, max: usize) -> (String, bool) {
    let u: Vec<u16> = text.encode_utf16().collect();
    if u.len() <= max {
        return (text.to_string(), false);
    }
    let split = max > 0 && (0xD800..0xDC00).contains(&u[max - 1]);
    let kept = String::from_utf16_lossy(&u[..max - usize::from(split)]);
    (format!("{}\u{2026}", kept.trim_end()), true)
}

struct Opt {
    l: String,
    d: String,
    x: bool,
}

struct Shown {
    h: String,
    t: String,
    m: bool,
    o: Vec<Opt>,
}

/// The questions as the phone is shown
/// them, how many are left out, and whether any text was cut.
fn shown(all: &[Question]) -> (Vec<Value>, usize, bool) {
    let mut more = all.len().saturating_sub(4);
    let mut any = false;
    let mut qs: Vec<Shown> = all
        .iter()
        .take(4)
        .map(|q| {
            more += q.o.len().saturating_sub(4);
            let (t, tc) = cut(&q.t, QUESTION);
            let (h, hc) = cut(&q.h, HEADER);
            any |= tc || hc;
            let o =
                q.o.iter()
                    .take(4)
                    .map(|(l, d)| {
                        let (l, lc) = cut(l, LABEL);
                        let (d, dc) = cut(d, DESCRIPTION);
                        any |= lc || dc;
                        Opt { l, d, x: lc || dc }
                    })
                    .collect();
            Shown { h, t, m: q.m, o }
        })
        .collect();
    // past the total: the longest description first, each cut once, until it
    // fits or none is left to cut
    let mut squeezed: Vec<(usize, usize)> = Vec::new();
    loop {
        let size: usize = qs
            .iter()
            .map(|q| {
                let o: usize = q.o.iter().map(|o| len(&o.l) + len(&o.d)).sum();
                len(&q.t) + len(&q.h) + o
            })
            .sum();
        if size <= TOTAL {
            break;
        }
        // the first of the longest
        let mut long: Option<(usize, usize, usize)> = None;
        for (i, q) in qs.iter().enumerate() {
            for (j, o) in q.o.iter().enumerate() {
                let n = len(&o.d);
                if !squeezed.contains(&(i, j)) && n > SQUEEZE && long.is_none_or(|(_, _, m)| n > m)
                {
                    long = Some((i, j, n));
                }
            }
        }
        let Some((i, j, _)) = long else { break };
        squeezed.push((i, j));
        let o = &mut qs[i].o[j];
        o.d = cut(&o.d, SQUEEZE - 1).0;
        o.x = true;
        any = true;
    }
    let out = qs
        .into_iter()
        .map(|q| {
            let o: Vec<Value> =
                q.o.into_iter()
                    .map(|o| {
                        let mut m = Map::new();
                        m.insert("l".into(), o.l.into());
                        m.insert("d".into(), o.d.into());
                        if o.x {
                            m.insert("x".into(), 1.into());
                        }
                        Value::Object(m)
                    })
                    .collect();
            json!({"h": q.h, "t": q.t, "m": q.m, "o": o})
        })
        .collect();
    (out, more, any)
}

/// The request that stands for a pending
/// question, whatever its state.
fn matching<'a>(i: &Inputs<'a>, p: &Pending) -> Option<&'a Value> {
    let mut best: Option<(&'a Value, Option<Instant>)> = None;
    for q in i.requests {
        let text = |n: &str| to_ps_string(get(Some(q), n));
        if !truthy(Some(q)) || !ieq(&text("session"), i.session_id) {
            continue;
        }
        let tid = text("toolUseId");
        let at = date_of_in(get(Some(q), "at"), i.fl, i.zone);
        if !tid.is_empty() {
            if !ieq(&tid, &p.tool_use_id) {
                continue;
            }
        } else if let (Some(asked), Some(at)) = (p.at, at)
            && at < asked - TimeDelta::seconds(5)
        {
            continue;
        }
        if !questions::same(&questions::of_raw(&text("questionsRaw")), &p.questions) {
            continue;
        }
        let newer = match best {
            None => true,
            Some((_, b)) => matches!((at, b), (Some(a), Some(b)) if a > b),
        };
        if newer {
            best = Some((q, at));
        }
    }
    best.map(|(q, _)| q)
}

/// `{k, at, more, cut, q}` - `k` the call
/// id's last 12 - then `can` with the request's `rid`, `qh` and `until`, or
/// `can` false and `why`. None when nothing is pending. `hook_alive` is
/// the test of whether a request's hook is alive.
pub fn view(i: &Inputs, hook_alive: &dyn Fn(&Value) -> bool) -> Option<Value> {
    let p = pending_ask(i.path, i.fl, i.zone)?;
    if p.questions.is_empty() {
        return None;
    }
    let (q, more, any) = shown(&p.questions);
    let id: Vec<u16> = p.tool_use_id.encode_utf16().collect();
    let mut v = Map::new();
    v.insert(
        "k".into(),
        String::from_utf16_lossy(&id[id.len().saturating_sub(12)..]).into(),
    );
    v.insert(
        "at".into(),
        p.at.map_or(Value::Null, |t| stamp_utc(t).into()),
    );
    v.insert("more".into(), more.into());
    v.insert("cut".into(), any.into());
    v.insert("q".into(), Value::Array(q));
    answerable(i, &p, hook_alive, &mut v);
    Some(Value::Object(v))
}

/// The second half of the view: whether the phone may answer, and what the
/// page's words need when it may not.
fn answerable(
    i: &Inputs,
    p: &Pending,
    hook_alive: &dyn Fn(&Value) -> bool,
    v: &mut Map<String, Value>,
) {
    let no = |v: &mut Map<String, Value>, why: &str| {
        v.insert("can".into(), false.into());
        v.insert("why".into(), why.into());
    };
    if !ask_config(i.cfg, i.fl).on || !i.links || !link_channel(i.cfg) {
        return no(v, "off");
    }
    // Deferred: DEFERRED.md "A question open before the ask hook loaded"
    let Some(req) = matching(i, p) else {
        return no(v, "hook");
    };
    let text = |n: &str| to_ps_string(get(Some(req), n));
    let until = date_of_in(get(Some(req), "until"), i.fl, i.zone);
    let state = text("state");
    if ieq(&state, "declined") {
        let why = text("why");
        no(v, &why);
        if ieq(&why, "mode") {
            v.insert("mode".into(), text("mode").into());
            v.insert("cap".into(), max_mode(i.cfg).into());
        }
        if ieq(&why, "cli") {
            v.insert("cli".into(), text("cli").into());
        }
        return;
    }
    if ieq(&state, "open") && until.is_some_and(|u| u > i.now) && hook_alive(req) {
        v.insert("can".into(), true.into());
        v.insert("rid".into(), text("rid").into());
        let qh = digest(&text("rid"), &text("session"), &text("questionsRaw"));
        v.insert("qh".into(), qh.into());
        v.insert("until".into(), until.map(stamp_utc).into());
        return;
    }
    no(v, "late");
    if let Some(u) = until {
        v.insert("until".into(), stamp_utc(u).into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Still past the total with every description squeezed (labels and
    /// questions alone fill it): the squeeze ends all the same.
    #[test]
    fn a_question_too_big_for_the_squeeze_still_ends() {
        let q = Question {
            t: "t".repeat(QUESTION),
            h: "h".repeat(HEADER),
            m: false,
            o: vec![("l".repeat(LABEL), "d".repeat(DESCRIPTION)); 4],
        };
        let (out, more, cut) = shown(&[q.clone(), q.clone(), q.clone(), q]);
        assert_eq!((out.len(), more, cut), (4, 0, true));
        for o in out.iter().flat_map(|q| q["o"].as_array().unwrap()) {
            assert_eq!(len(o["d"].as_str().unwrap()), SQUEEZE);
        }
    }
}
