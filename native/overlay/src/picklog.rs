// The pickup log: what the chats have just done to the outside world - a
// commit, a push, a file made or gone - a line each at the lower left in
// Character view (app.rs LOG), from the snapshot's "pickups". The newest
// stands at the bottom and types itself out; each goes 12 s after the panel
// first saw it. Words alone on the screen, no plate, so that it stays out of
// the way; a rest on one brings its chat's card (App::entries_where). A usage
// window that begins anew has a line too, and that one alone shows in Panel view.

use std::collections::VecDeque;

use serde_json::Value;

use crate::banner;
use crate::card;
use crate::hud::{self, alpha};
use crate::model;
use crate::panel::Item;
use crate::scene::{Draw, Font, Measure, Prim};

/// The text's left edge in from the work area's left, and the last line's
/// foot above the work area's bottom, units.
const LEFT: f64 = 44.0;
const FOOT: f64 = 60.0;
/// The text's widest, its letters' size, the lines' pitch.
const WIDTH: f64 = 230.0;
const SIZE: f64 = 13.5;
const PITCH: f64 = 20.0;
/// The window's margin round the text: the shade's ring and the visor's
/// room.
const PAD: f64 = 8.0;
/// The entries and the lines shown at most.
const ENTRIES: usize = 5;
const LINES: usize = 6;
/// How long an entry stays from when the panel first saw it, ms, and its
/// fade after that, in 30ths (hud::step).
const LIFE: i64 = 12_000;
const FADE_STEPS: i64 = 15;
/// An entry's strength by its place from the newest.
const STRENGTH: [f64; ENTRIES] = [1.0, 1.0, 0.75, 0.55, 0.55];
/// Done longer ago than this, ms, a line is old news though it is new here:
/// the host may read a chat only once it is resumed.
const STALE: i64 = 5 * 60_000;
/// The ids remembered: the snapshot holds 12, so this is room to spare.
const SEEN: usize = 48;
/// The banner's top, as a share of the work area's height, and its tallest
/// (banner.rs): the log stays under its foot.
const BANNER_TOP: f64 = 0.44;
const BANNER_H: f64 = 180.0;
/// The field a line's row gains for the card: the entry it stands for
/// (App::is_log).
pub const MARK: &str = "pickup";

/// One thing done, as the log keeps it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub key: String,
    verb: &'static str,
    what: String,
    pub red: bool,
    /// when the panel first saw it, epoch ms
    born: i64,
    /// the time since then that a resting pointer kept from counting
    held: i64,
    /// it was the newest of those that came with it: it types itself out
    types: bool,
}

#[derive(Debug, Default)]
pub struct Log {
    seen: VecDeque<String>,
    /// a snapshot has been taken since the log could last be shown: what it
    /// held then was old news
    primed: bool,
    /// oldest first
    entries: Vec<Entry>,
    /// the pointer rests on the log since, epoch ms
    held: Option<i64>,
}

/// The verb's words; None for one this build does not know.
fn words_of(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "committed" => "COMMITTED",
        "pushed" => "PUSHED",
        "forcePushed" => "FORCE PUSHED",
        "created" => "CREATED",
        "deleted" => "DELETED",
        "installed" => "INSTALLED",
        "outside" => "OUTSIDE REPO",
        _ => return None,
    })
}

/// An entry is gone once it is `age` ms old; held still, with no fade.
pub fn over(age: i64, still: bool) -> bool {
    age >= LIFE + if still { 0 } else { hud::step_at(FADE_STEPS) }
}

/// An entry's strength at `age` ms: whole, then a 15th less each 30th.
fn fade(age: i64, still: bool) -> f64 {
    if still || age < LIFE {
        1.0
    } else {
        1.0 - hud::step(age - LIFE) as f64 / FADE_STEPS as f64
    }
}

/// The letters typed `t` ms in: two and a half a 30th, a full line in half
/// a second.
fn typed(t: i64) -> usize {
    ((hud::step(t) + 1) * 5 / 2) as usize
}

/// How long until an entry next changes, ms: its next typing step while
/// `letters` of it are not out yet (`since` ms after it came), and unless
/// held, its fade's start or next step (`age` ms old). None while neither.
pub fn wake(age: i64, since: i64, letters: usize, still: bool, held: bool) -> Option<i64> {
    let typing =
        (!still && typed(since) < letters).then(|| hud::step_at(hud::step(since) + 1) - since);
    let fading = (!held && !over(age, still)).then(|| {
        if still || age < LIFE {
            // held still it goes at once; else the fade's first step shows
            // a 30th after it starts
            LIFE - age + if still { 0 } else { hud::step_at(1) }
        } else {
            hud::step_at(hud::step(age - LIFE) + 1) - (age - LIFE)
        }
    });
    [typing, fading].into_iter().flatten().min()
}

impl Log {
    /// The log cannot be shown (Character view off, folded or hidden): what
    /// it had goes, and what is there when it can again is old news.
    pub fn reset(&mut self) {
        self.entries.clear();
        self.primed = false;
        self.held = None;
    }

    /// How old `e` is at `now`, less the time a pointer rested on the log.
    fn age(&self, e: &Entry, now: i64) -> i64 {
        let resting = self.held.map_or(0, |h| (now - h.max(e.born)).max(0));
        now - e.born - e.held - resting
    }

    /// The pointer on the log (`on`) or off it: no entry ages while it
    /// rests there, as its card would be pulled away. True on a change.
    pub fn hold(&mut self, on: bool, now: i64) -> bool {
        match (self.held, on) {
            (None, true) => self.held = Some(now),
            (Some(h), false) => {
                for e in &mut self.entries {
                    e.held += (now - h.max(e.born)).max(0);
                }
                self.held = None;
            }
            _ => return false,
        }
        true
    }

    /// The snapshot's pickups taken at `now`: those not seen before are new,
    /// save on the first look. `allow` says whose chats may show (a demo's
    /// made-up ones alone, while a scene is on).
    pub fn take(&mut self, snap: &Value, now: i64, still: bool, allow: &dyn Fn(&str) -> bool) {
        if !snap.is_object() {
            return;
        }
        let mut kept = std::mem::take(&mut self.entries);
        kept.retain(|e| !over(self.age(e, now), still) && allow(&e.key));
        self.entries = kept;
        let mut came = Vec::new();
        for p in model::list(snap, "pickups") {
            let id = model::s(p, "id");
            if id.is_empty() || self.seen.contains(&id) {
                // a queued run's row goes as it ends: its line moves to the
                // chat's own
                if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
                    e.key = model::s(p, "key");
                }
                continue;
            }
            self.seen.push_back(id.clone());
            if self.seen.len() > SEEN {
                self.seen.pop_front();
            }
            let key = model::s(p, "key");
            let at = model::n(p, "at");
            if let Some(verb) = words_of(&model::s(p, "verb"))
                && self.primed
                && allow(&key)
                && (at == 0 || now - at < STALE)
            {
                came.push(Entry {
                    id,
                    key,
                    verb,
                    what: model::s(p, "what"),
                    red: model::t(p, "red"),
                    born: now,
                    held: 0,
                    types: false,
                });
            }
        }
        self.primed = true;
        self.add(came);
    }

    fn add(&mut self, mut came: Vec<Entry>) {
        if let Some(last) = came.last_mut() {
            last.types = true;
            // only the newest types: what was typing stands complete
            for e in &mut self.entries {
                e.types = false;
            }
            self.entries.append(&mut came);
            let extra = self.entries.len().saturating_sub(ENTRIES);
            self.entries.drain(..extra);
        }
    }

    /// A usage window of `provider` has begun anew (bars::levels), its 5h
    /// when `five`: a line of no chat's.
    pub fn window(&mut self, provider: &str, five: bool, now: i64) {
        self.add(vec![Entry {
            id: format!("window:{provider}:{now}"),
            key: String::new(),
            verb: if five { "NEW 5H WINDOW" } else { "NEW WINDOW" },
            what: provider.into(),
            red: false,
            born: now,
            held: 0,
            types: false,
        }]);
    }

    #[cfg(test)]
    pub fn verbs(&self) -> Vec<&'static str> {
        self.entries.iter().map(|e| e.verb).collect()
    }

    /// Whether a line is up at `now`; those past their time are dropped.
    pub fn live(&mut self, now: i64, still: bool) -> bool {
        let mut kept = std::mem::take(&mut self.entries);
        kept.retain(|e| !over(self.age(e, now), still));
        self.entries = kept;
        !self.entries.is_empty()
    }
}

fn font(face: &'static str) -> Font {
    Font::new(SIZE).weight(350).face(face)
}

fn width(m: &dyn Measure, s: &str, f: Font) -> f64 {
    m.size(s, f, None, 0).0
}

/// A verb and a path as two lines at most, the file's name kept readable:
/// the path whole under the verb, else whole folders gone from the front,
/// else the name cut in its middle. With `one` line of room, the verb and
/// the name alone on it. No ellipsis leads: it would read as "../".
fn path_lines(m: &dyn Measure, verb: &str, path: &str, f: Font, one: bool) -> Vec<String> {
    let whole = format!("{verb}: {path}");
    if width(m, &whole, f) <= WIDTH {
        return vec![whole];
    }
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let name = parts.last().copied().unwrap_or(path);
    if one {
        let verb = format!("{verb}: ");
        return vec![card::elide_mid(m, &verb, name, "", f, WIDTH)];
    }
    let second = std::iter::once(path.to_string())
        .chain((1..parts.len()).map(|i| parts[i..].join("/")))
        .find(|s| width(m, s, f) <= WIDTH)
        .unwrap_or_else(|| card::elide_mid(m, "", name, "", f, WIDTH));
    vec![format!("{verb}:"), second]
}

/// An entry's words in capitals, as its lines; `one` line of room is all
/// there is.
fn lines_of(m: &dyn Measure, face: &'static str, e: &Entry, one: bool) -> Vec<String> {
    let f = font(face);
    let what = e.what.trim().to_uppercase();
    if what.is_empty() {
        return vec![e.verb.to_string()];
    }
    // a path is cut in its folders, not wrapped
    if matches!(e.verb, "CREATED" | "DELETED" | "OUTSIDE REPO") {
        return path_lines(m, e.verb, &what, f, one);
    }
    let lines = banner::wrap(m, &format!("{}: {what}", e.verb), f, WIDTH);
    card::two_lines(m, lines, f, WIDTH)
}

/// The window's size, units.
pub fn size() -> (f64, f64) {
    (WIDTH + 2.0 * PAD, LINES as f64 * PITCH + 2.0 * PAD)
}

/// The window's corner on a work area, screen pixels at `px` a unit.
pub fn corner(work: model::Rect, px: f64) -> (i32, i32) {
    (
        work.x + ((LEFT - PAD) * px).round() as i32,
        work.bottom() - ((FOOT - PAD) * px).round() as i32 - (size().1 * px).ceil() as i32,
    )
}

/// The lines there is room for between the banner's foot and the log's, on
/// a work area `h` pixels high at `px` a unit.
pub fn room(h: i32, px: f64) -> usize {
    let top = BANNER_TOP * f64::from(h) + BANNER_H * px;
    let space = f64::from(h) - FOOT * px - top;
    ((space / (PITCH * px)).floor().max(0.0) as usize).min(LINES)
}

/// What the log is drawn from.
pub struct In<'a> {
    pub log: &'a Log,
    /// the snapshot, for each entry's chat row
    pub snap: &'a Value,
    pub face: &'static str,
    /// the HUD's cyan and red
    pub ink: u32,
    pub red: u32,
    pub now_ms: i64,
    pub opacity: f64,
    pub scale: f64,
    pub still: bool,
    /// the lines there is room for (room)
    pub lines: usize,
}

/// The log drawn, in the window's units.
#[derive(Default)]
pub struct Out {
    pub prims: Vec<Prim>,
    /// each shown entry's box: the window's region
    pub region: Vec<[f64; 4]>,
    /// those whose chat has a row: a rest brings its card
    pub items: Vec<Item>,
    /// when it next changes, epoch ms
    pub wake: Option<i64>,
}

fn row_of<'a>(snap: &'a Value, key: &str) -> Option<&'a Value> {
    if key.is_empty() {
        return None;
    }
    ["rows", "recent", "recentMore"]
        .into_iter()
        .flat_map(|k| model::list(snap, k))
        .find(|r| model::eq(&model::s(r, "key"), key))
}

pub fn draw(inp: &In, m: &dyn Measure) -> Out {
    let mut d = Draw::new(inp.opacity);
    let mut out = Out::default();
    let f = font(inp.face);
    let th = m.size("AG", f, None, 0).1;
    let foot = size().1 - PAD;
    let mut used = 0;
    let live = inp
        .log
        .entries
        .iter()
        .rev()
        .filter(|e| !over(inp.log.age(e, inp.now_ms), inp.still));
    for (k, e) in live.enumerate() {
        let mut lines = lines_of(m, inp.face, e, inp.lines == 1);
        // the newest is cut to the room; an older one goes whole
        if k == 0 && lines.len() > inp.lines && inp.lines > 0 {
            lines.truncate(inp.lines);
            if let Some(last) = lines.pop() {
                lines.push(card::elide(m, &last, f, WIDTH));
            }
        }
        if used + lines.len() > inp.lines {
            break;
        }
        used += lines.len();
        let top = foot - used as f64 * PITCH;
        let age = inp.log.age(e, inp.now_ms);
        let since = inp.now_ms - e.born;
        let types = k == 0 && e.types;
        let letters: usize = lines.iter().map(|l| l.chars().count()).sum();
        if let Some(w) = wake(
            age,
            since,
            if types { letters } else { 0 },
            inp.still,
            inp.log.held.is_some(),
        ) {
            let at = inp.now_ms + w;
            out.wake = Some(out.wake.map_or(at, |o| o.min(at)));
        }
        let ink = alpha(
            if e.red { inp.red } else { inp.ink },
            STRENGTH[k.min(ENTRIES - 1)] * fade(age, inp.still),
        );
        let mut left = if types && !inp.still {
            typed(since)
        } else {
            letters
        };
        let haze = hud::Haze {
            tint: ink,
            glow: 0.0,
            shade: alpha(0xFF00_000C, 0.8 * f64::from(ink >> 24) / 255.0),
            under: &hud::RING,
            reach: &[],
        };
        let mut widest = 0.0_f64;
        for (i, l) in lines.iter().enumerate() {
            widest = widest.max(width(m, l, f));
            let n = l.chars().count();
            let shown: String = l.chars().take(left).collect();
            left = left.saturating_sub(n);
            if shown.is_empty() {
                continue;
            }
            let y = hud::dev(top + i as f64 * PITCH + (PITCH - th) / 2.0, inp.scale);
            hud::haze_text(&mut d, PAD, y, WIDTH + PAD, th, &shown, ink, &haze, f, 0);
        }
        let rect = [
            PAD - 2.0,
            top,
            widest.min(WIDTH) + 4.0,
            lines.len() as f64 * PITCH,
        ];
        out.region.push(rect);
        if let Some(row) = row_of(inp.snap, &e.key).filter(|r| r.is_object()) {
            let mut row = row.clone();
            row[MARK] = Value::from(e.id.as_str());
            out.items.push(Item {
                key: model::s(&row, "key"),
                row,
                rect,
                tile: None,
                tip: String::new(),
            });
        }
    }
    out.prims = d.prims;
    out
}

/// The log's prims alone, for a window of `size()`.
#[cfg(test)]
pub fn prims(inp: &In, m: &dyn Measure) -> Vec<Prim> {
    draw(inp, m).prims
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{self, Fixed};
    use serde_json::json;

    const T: i64 = 1_800_000_000_000;
    const CYAN: u32 = 0xFF5E_F6FF;
    const RED: u32 = 0xFFF7_5049;

    fn pick(id: &str, verb: &str, what: &str) -> Value {
        json!({ "id": id, "key": "s:1", "verb": verb, "what": what,
                "red": matches!(verb, "deleted" | "forcePushed" | "installed" | "outside"),
                "at": T })
    }

    fn snap(picks: &[Value]) -> Value {
        json!({ "rows": [{ "key": "s:1", "kind": "session" }], "pickups": picks })
    }

    fn all(_: &str) -> bool {
        true
    }

    /// A log primed on an empty snapshot, then given `picks` at T.
    fn with(picks: &[Value]) -> Log {
        let mut l = Log::default();
        l.take(&snap(&[]), T - 1, false, &all);
        l.take(&snap(picks), T, false, &all);
        l
    }

    fn drawn(log: &Log, now_ms: i64, still: bool, lines: usize) -> Out {
        draw(
            &In {
                log,
                snap: &snap(&[]),
                face: "",
                ink: CYAN,
                red: RED,
                now_ms,
                opacity: 1.0,
                scale: 1.0,
                still,
                lines,
            },
            &Fixed,
        )
    }

    #[test]
    fn a_line_already_up_follows_its_rows_new_key() {
        let mut queued = pick("a", "committed", "x");
        queued["key"] = "j:7".into();
        let mut l = with(&[queued]);
        assert_eq!(l.entries[0].key, "j:7");
        l.take(&snap(&[pick("a", "committed", "x")]), T + 1, false, &all);
        assert_eq!(l.entries.len(), 1);
        assert_eq!(l.entries[0].key, "s:1");
    }

    /// A new window's line: typed out like the rest, no chat's, so no card
    /// comes from it, and gone after its time.
    #[test]
    fn a_new_window_has_a_line_of_its_own() {
        let mut l = with(&[pick("a", "committed", "x")]);
        l.window("claude", true, T);
        l.window("copilot", false, T);
        let words: Vec<String> = l
            .entries
            .iter()
            .flat_map(|e| lines_of(&Fixed, "", e, false))
            .collect();
        assert_eq!(
            words,
            [
                "COMMITTED: X",
                "NEW 5H WINDOW: CLAUDE",
                "NEW WINDOW: COPILOT"
            ]
        );
        assert!(l.entries[2].types && !l.entries[1].types);
        let out = drawn(&l, T + 2000, false, 6);
        assert_eq!((out.region.len(), out.items.len()), (3, 1));
        assert!(l.live(T + LIFE - 1, true));
        assert!(!l.live(T + LIFE, true) && l.entries.is_empty());
    }

    /// The inks on top of the shade, one a line drawn, top to bottom.
    fn inks(o: &Out) -> Vec<(String, u32)> {
        let mut v: Vec<(f32, String, u32)> = o
            .prims
            .chunks(5)
            .map(|c| {
                let p = &c[4];
                (p.y, p.text.to_string(), p.fill.as_argb_encoded())
            })
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.into_iter().map(|(_, t, c)| (t, c)).collect()
    }

    fn texts(o: &Out) -> Vec<String> {
        inks(o).into_iter().map(|(t, _)| t).collect()
    }

    #[test]
    fn each_verb_has_its_words_and_colour() {
        for (verb, words, red) in [
            ("committed", "COMMITTED", false),
            ("pushed", "PUSHED", false),
            ("forcePushed", "FORCE PUSHED", true),
            ("created", "CREATED", false),
            ("deleted", "DELETED", true),
            ("installed", "INSTALLED", true),
            ("outside", "OUTSIDE REPO", true),
        ] {
            let o = drawn(&with(&[pick("a", verb, "x")]), T + 2000, false, 6);
            assert_eq!(
                inks(&o),
                [(format!("{words}: X"), if red { RED } else { CYAN })]
            );
            let o = drawn(&with(&[pick("a", verb, "")]), T + 2000, false, 6);
            assert_eq!(texts(&o), [words], "no colon with nothing after it");
        }
        assert!(with(&[pick("a", "juggled", "x")]).entries.is_empty());
    }

    #[test]
    fn words_wrap_to_two_lines_and_a_path_keeps_its_name() {
        let f = font("");
        let of =
            |v: &str, w: &str, one| lines_of(&Fixed, "", &with(&[pick("a", v, w)]).entries[0], one);
        let line = |v: &str, w: &str| of(v, w, false);
        let l = line("committed", &"round once ".repeat(12));
        assert_eq!(l.len(), 2);
        assert!(l[1].ends_with('\u{2026}'));
        assert!(l.iter().all(|s| width(&Fixed, s, f) <= WIDTH));
        assert_eq!(line("created", "docs/theme.md"), ["CREATED: DOCS/THEME.MD"]);
        // under the verb, whole where it fits there
        assert_eq!(
            line("created", "source/billing/invoice/totals.rs"),
            ["CREATED:", "SOURCE/BILLING/INVOICE/TOTALS.RS"]
        );
        // whole folders go from the front, with no ellipsis for them
        assert_eq!(
            line("deleted", "source/checkout/legacy/old_total.rs"),
            ["DELETED:", "CHECKOUT/LEGACY/OLD_TOTAL.RS"]
        );
        let l = line("outside", &format!("tmp/{}.log", "n".repeat(90)));
        assert!(
            l[1].starts_with('N') && l[1].contains('\u{2026}') && l[1].ends_with("NNN.LOG"),
            "{l:?}"
        );
        assert!(width(&Fixed, &l[1], f) <= WIDTH);
        // a name with spaces is a path too: its ending stays
        let spaced = "Quarterly billing reconciliation notes for the finance team.md";
        for verb in ["created", "deleted", "outside"] {
            let l = line(verb, spaced);
            assert!(l.len() == 2 && l[1].ends_with("TEAM.MD"), "{l:?}");
            assert!(l[1].starts_with("QUARTERLY"), "{l:?}");
        }
        // one line of room: the verb and the name on it
        assert_eq!(
            of("deleted", "docs/guide/the-old-billing-api.md", true),
            ["DELETED: THE-OLD-BILLING-API.MD"]
        );
        let l = of("deleted", "docs/old-guide-to-the-billing-api.md", true);
        assert_eq!(l.len(), 1);
        assert!(
            l[0].starts_with("DELETED: OLD-") && l[0].ends_with("API.MD"),
            "{l:?}"
        );
        assert!(width(&Fixed, &l[0], f) <= WIDTH);
        // and as drawn
        let log = with(&[pick("a", "deleted", "docs/old-guide-to-the-billing-api.md")]);
        assert_eq!(texts(&drawn(&log, T + 2000, false, 1)), l);
    }

    #[test]
    fn five_entries_and_six_lines_the_oldest_dropping_first() {
        let many: Vec<Value> = (0..7)
            .map(|i| pick(&format!("i{i}"), "pushed", &format!("b{i}")))
            .collect();
        let log = with(&many);
        assert_eq!(log.entries.len(), ENTRIES);
        let o = drawn(&log, T + 2000, false, 6);
        assert_eq!(
            texts(&o),
            [
                "PUSHED: B2",
                "PUSHED: B3",
                "PUSHED: B4",
                "PUSHED: B5",
                "PUSHED: B6"
            ]
        );
        let a: Vec<u32> = inks(&o).iter().map(|x| x.1 >> 24).collect();
        assert_eq!(a, [140, 140, 191, 255, 255], "newest at the bottom, full");
        assert_eq!(texts(&drawn(&log, T + 2000, false, 2)).len(), 2);
        assert!(drawn(&log, T + 2000, false, 0).prims.is_empty());
        // three wrapped ones fill the six lines
        let long = "round once ".repeat(12);
        let wrapped: Vec<Value> = (0..5)
            .map(|i| pick(&format!("w{i}"), "committed", &long))
            .collect();
        let o = drawn(&with(&wrapped), T + 2000, false, 6);
        assert_eq!((o.region.len(), texts(&o).len()), (3, 6));
        // one line of room: the newest, cut to it
        let t = texts(&drawn(&with(&wrapped), T + 2000, false, 1));
        assert!(t.len() == 1 && t[0].ends_with('\u{2026}'), "{t:?}");
    }

    #[test]
    fn the_lines_stay_under_the_banner() {
        assert_eq!(room(1080, 1.0), 6);
        assert_eq!(room(1080, 2.0), 3);
        assert_eq!(room(600, 2.0), 0);
        let work = model::Rect::new(100, 50, 1920, 1000);
        let (x, y) = corner(work, 1.0);
        assert_eq!(x + PAD as i32, 144, "the text's left");
        assert_eq!(y + (size().1 - PAD) as i32, 990, "the last line's foot");
    }

    #[test]
    fn only_the_newest_types_letter_by_letter() {
        let log = with(&[
            pick("a", "pushed", "main"),
            pick("b", "committed", "fix checkout rounding totals"),
        ]);
        let at = |t| texts(&drawn(&log, T + t, false, 6));
        assert_eq!(at(0), ["PUSHED: MAIN", "CO"]);
        assert_eq!(at(100), ["PUSHED: MAIN", "COMMITTED:"]);
        assert_eq!(
            at(1000)[1..],
            ["COMMITTED: FIX CHECKOUT ROUNDING", "TOTALS"]
        );
        // the box does not grow as it types
        assert_eq!(
            drawn(&log, T, false, 6).region,
            drawn(&log, T + 1000, false, 6).region
        );
        // Windows' animations off: all of it at once
        let still = texts(&drawn(&log, T, true, 6));
        assert_eq!(still[1..], ["COMMITTED: FIX CHECKOUT ROUNDING", "TOTALS"]);
        // a later arrival: the one typing stands complete
        let mut log = with(&[pick("a", "committed", "fix checkout rounding totals")]);
        log.take(
            &snap(&[pick("a", "committed", "x"), pick("c", "pushed", "main")]),
            T + 50,
            false,
            &all,
        );
        let t = texts(&drawn(&log, T + 50, false, 6));
        assert_eq!(t, ["COMMITTED: FIX CHECKOUT ROUNDING", "TOTALS", "PU"]);
    }

    #[test]
    fn an_entry_fades_after_12_s_and_is_gone() {
        let log = with(&[pick("a", "pushed", "main")]);
        let a = |t| {
            inks(&drawn(&log, T + t, false, 6))
                .first()
                .map(|x| x.1 >> 24)
        };
        assert_eq!(a(LIFE), Some(255));
        assert_eq!(a(LIFE + 100), Some(204));
        assert_eq!(a(LIFE + 499), Some(17));
        assert_eq!(a(LIFE + 500), None);
        // held still: whole to the end, then gone
        assert_eq!(drawn(&log, T + LIFE - 1, true, 6).prims.len(), 5);
        assert!(drawn(&log, T + LIFE, true, 6).prims.is_empty());
    }

    #[test]
    fn the_wake_is_only_the_next_change() {
        // typing: the next 30th
        assert_eq!(wake(0, 0, 12, false, false), Some(34));
        assert_eq!(wake(40, 40, 30, false, false), Some(27));
        // at rest: the fade's first step, then each step
        assert_eq!(wake(2000, 2000, 12, false, false), Some(LIFE - 2000 + 34));
        assert_eq!(wake(LIFE + 34, LIFE + 34, 0, false, false), Some(33));
        assert_eq!(wake(LIFE + 500, LIFE + 500, 0, false, false), None);
        assert_eq!(wake(2000, 2000, 0, true, false), Some(LIFE - 2000));
        // held: typing goes on, nothing fades
        assert_eq!(wake(2000, 2000, 0, false, true), None);
        assert_eq!(wake(0, 0, 12, false, true), Some(34));
        let log = with(&[pick("a", "pushed", "main")]);
        assert_eq!(drawn(&log, T + 2000, false, 6).wake, Some(T + LIFE + 34));
        assert_eq!(drawn(&Log::default(), T, false, 6).wake, None);
    }

    #[test]
    fn what_was_there_first_is_old_news() {
        let a = pick("a", "pushed", "main");
        let mut l = Log::default();
        l.take(&Value::Null, T, false, &all);
        l.take(&snap(std::slice::from_ref(&a)), T, false, &all);
        assert!(l.entries.is_empty(), "the first snapshot primes");
        l.take(&snap(std::slice::from_ref(&a)), T, false, &all);
        assert!(l.entries.is_empty());
        let b = pick("b", "pushed", "dev");
        l.take(&snap(&[a.clone(), b.clone()]), T, false, &all);
        assert_eq!(l.entries.len(), 1);
        // hidden, then shown: what came meanwhile is old news too
        l.reset();
        let c = pick("c", "pushed", "x");
        l.take(&snap(&[a, b, c]), T, false, &all);
        assert!(l.entries.is_empty());
        // a chat that may not show is seen all the same
        let mut l = with(&[]);
        let d = snap(&[pick("d", "pushed", "x")]);
        l.take(&d, T, false, &|_| false);
        l.take(&d, T, false, &all);
        assert!(l.entries.is_empty());
        // read late, long after it was done
        let e = snap(&[pick("e", "pushed", "x")]);
        let mut late = with(&[]);
        late.take(&e, T + STALE, false, &all);
        assert!(late.entries.is_empty());
        late.take(&e, T, false, &all);
        assert!(late.entries.is_empty(), "seen all the same");
        let mut soon = with(&[]);
        soon.take(&e, T + STALE - 1, false, &all);
        assert_eq!(soon.entries.len(), 1);
        // the ids kept are bounded
        for i in 0..200 {
            l.take(
                &snap(&[pick(&format!("n{i}"), "pushed", "x")]),
                T,
                false,
                &all,
            );
        }
        assert_eq!((l.seen.len(), l.entries.len()), (SEEN, ENTRIES));
    }

    #[test]
    fn a_resting_pointer_stops_the_ageing() {
        let mut l = with(&[pick("a", "pushed", "main")]);
        assert!(l.hold(true, T + 10_000));
        assert!(!l.hold(true, T + 20_000));
        let o = drawn(&l, T + 60_000, false, 6);
        assert_eq!((inks(&o)[0].1 >> 24, o.wake), (255, None));
        // one that came while it rested counts from the pointer's leaving
        l.take(
            &snap(&[pick("b", "pushed", "dev")]),
            T + 30_000,
            false,
            &all,
        );
        assert_eq!(l.entries.len(), 2);
        assert!(l.hold(false, T + 60_000));
        assert_eq!(l.age(&l.entries[0], T + 60_000), 10_000);
        assert_eq!(l.age(&l.entries[1], T + 60_000), 0);
        assert!(drawn(&l, T + 62_500, false, 6).region.len() == 1);
    }

    #[test]
    fn a_line_stands_for_its_chat_only_while_it_has_a_row() {
        let mut other = pick("b", "pushed", "dev");
        other["key"] = json!("s:gone");
        let log = with(&[pick("a", "pushed", "main"), other, pick("c", "pushed", "x")]);
        let o = drawn(&log, T + 2000, false, 6);
        assert_eq!(o.region.len(), 3);
        let ids: Vec<&str> = o
            .items
            .iter()
            .map(|i| i.row[MARK].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["c", "a"], "two may share a key");
        assert!(o.items.iter().all(|i| i.key == "s:1"));
    }

    #[test]
    fn a_line_stands_for_a_codex_or_a_copilot_chat_too() {
        let mut second = pick("b", "pushed", "dev");
        second["key"] = json!("s:2");
        let log = with(&[pick("a", "pushed", "main"), second]);
        let snap = json!({ "rows": [
            { "key": "s:1", "kind": "session", "provider": "codex" },
            { "key": "s:2", "kind": "session", "provider": "copilotcli" }] });
        let o = draw(
            &In {
                log: &log,
                snap: &snap,
                face: "",
                ink: CYAN,
                red: RED,
                now_ms: T + 2000,
                opacity: 1.0,
                scale: 1.0,
                still: false,
                lines: 6,
            },
            &Fixed,
        );
        let mut keys: Vec<&str> = o.items.iter().map(|i| i.key.as_str()).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["s:1", "s:2"]);
    }

    /// The log's frame over a dark ground, `t` ms after its four came.
    fn golden(name: &str, t: i64) {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let mut log = Log::default();
        log.take(&snap(&[]), T - 1, false, &all);
        let older = [
            pick("a", "created", "docs/theme.md"),
            pick("b", "committed", "fix checkout rounding on totals"),
            pick("c", "deleted", "src/checkout/legacy/old_total.rs"),
        ];
        log.take(&snap(&older), T - 2000, false, &all);
        let mut four = older.to_vec();
        four.push(pick("d", "pushed", "feature/rounding"));
        log.take(&snap(&four), T, false, &all);
        let (w, h) = size();
        let (gw, gh) = (w.ceil() as u32 + 16, h.ceil() as u32 + 16);
        let mut ps = vec![scene::rect(
            0.0,
            0.0,
            f64::from(gw),
            f64::from(gh),
            0.0,
            0xFF3A_4250,
            0,
            0.0,
        )];
        let p = prims(
            &In {
                log: &log,
                snap: &snap(&[]),
                face: hud::face(&m),
                ink: CYAN,
                red: RED,
                now_ms: T + t,
                opacity: 1.0,
                scale: 1.0,
                still: false,
                lines: LINES,
            },
            &m,
        );
        ps.extend(crate::fade::layer(&p, 1.0, (8.0, 8.0)));
        scene::show(&sc, ps);
        let rgb = scene::golden::render(&sc, &win, gw, gh);
        scene::golden::check(name, gw, gh, &rgb);
    }

    #[test]
    fn golden_log_held() {
        golden("hud-log", 3000);
    }

    /// "PUSHED: FEATURE/ROUNDING" half out: 12 of its 24 letters.
    #[test]
    fn golden_log_typing() {
        golden("hud-log-typing", 134);
    }
}
