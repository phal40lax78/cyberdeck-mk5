// The open chip, as the WPF overlay had it: a see-through window over the
// row the pointer rests on, open as a ring round the row's tile
// (Set-ChatOverlayChipPlacement). The WPF overlay's other two parts are gone
// here: delete on the tile's bin, a row being deleted by swiping it away
// (App::swipe_let_go), and the other answers as words outside the panel,
// which are replies in the row's card (model::card_replies). What the chip
// says (click again) stands on the ring's right part, where the bin's room
// was. And the bookkeeping of when it comes and
// goes (Update-ChatOverlayChip) and what a click on it counts as
// (Register-ChatOverlayChipPress, Invoke-ChatOverlayChipRelease). Pure: its
// window, the tile drag and what a click asks for are app.rs's.

use serde_json::Value;

use crate::look::Look;
use crate::model::{self, Action, ChipState, Rect, eq, s};
use crate::scene::{self, Draw, Font, Measure, Prim};

const WORD: Font = Font::new(11.0);
/// the most room for what the chip says, and how far in from the ring's
/// right end it ends
const ROOM: f64 = 72.0;
const ROOM_IN: f64 = 5.0;
/// a press this long after the chip came up counts, under a pointer that
/// never left it (Test-ChatOverlayChipPressCounts)
pub const PRESS_MS: i64 = 300;

/// A drawn row as the chip goes by it, in screen pixels
/// (Get-ChatOverlayRowRects): its rect - its line too, a chat's row being
/// its tile alone and a note its drawn line - and the tile the ring goes
/// round, with its size in units.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: String,
    pub row: Value,
    pub rect: Rect,
    pub tile: Option<(Rect, f64, f64)>,
    /// a Character view quest row: no ring and no open hit, its card
    /// being what a click opens the chat on
    pub quest: bool,
}

/// Find-ChatOverlayRowAt: the first row whose rect holds the point.
pub fn row_at(entries: &[Entry], x: i32, y: i32) -> Option<&Entry> {
    entries.iter().find(|e| e.rect.holds(x, y))
}

/// The ring's light (Set-ChatOverlayNameLit): from clear to the accent and
/// back, eased out - 160 ms on, 110 off - or at once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fade {
    from: f64,
    to: f64,
    at: i64,
    ms: i64,
}

impl Fade {
    /// How lit, 0 to 1, at `now`.
    pub fn alpha(&self, now: i64) -> f64 {
        if self.ms <= 0 {
            return self.to;
        }
        let t = ((now - self.at) as f64 / self.ms as f64).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * (1.0 - (1.0 - t).powi(3))
    }

    /// Whether it is still on its way.
    pub fn moving(&self, now: i64) -> bool {
        self.ms > 0 && now - self.at < self.ms
    }

    pub fn set(&mut self, on: bool, at_once: bool, now: i64) {
        let to = if on { 1.0 } else { 0.0 };
        let from = self.alpha(now);
        *self = if at_once {
            Fade {
                from: to,
                to,
                at: now,
                ms: 0,
            }
        } else {
            Fade {
                from,
                to,
                at: now,
                ms: if on { 160 } else { 110 },
            }
        };
    }
}

/// What a click asks for: the chip's (Invoke-ChatOverlayChipRelease), or a
/// reply's in the row's card (answer).
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    /// open the row's chat (Invoke-ChatOverlayOpen)
    Open,
    /// the banner's answers: ask-go or ask-leave, and the keys it names
    Ask(&'static str, String),
    /// a reload's: `reload-answer <pid>:<id> reload|later`
    Reload(String, &'static str),
    /// auto-continue's: `auto-chip <key> dont|continue`
    Auto(String, &'static str),
    /// a held task queue's `go` or `clear` (App::task_ask)
    Task(&'static str),
    /// a permission request's `see it`: the job the Queue window opens at,
    /// where it is answered (App::clicked)
    Permit(String),
}

/// What the reply `id` of `row`'s card (model::card_replies) asks for; None
/// where the row has nothing to send it to.
pub fn answer(row: &Value, id: &'static str) -> Option<Click> {
    match id {
        "continue" | "dont" => Some(Click::Auto(s(row, "key"), id)),
        "ask-go" | "ask-leave" => {
            let keys: Vec<String> = model::list(row, "keys")
                .into_iter()
                .map(|k| crate::clock::text(Some(k)))
                .filter(|k| !k.is_empty())
                .collect();
            Some(Click::Ask(id, keys.join(",")))
        }
        "task-go" => Some(Click::Task("go")),
        "task-clear" => Some(Click::Task("clear")),
        "permit-see" => {
            let job = s(row, "job");
            (!job.is_empty()).then_some(Click::Permit(job))
        }
        "reload-go" | "reload-later" => {
            let (pid, ask) = (model::n(row, "pid"), s(row, "id"));
            (pid != 0 && !ask.is_empty()).then(|| {
                let act = if id == "reload-go" { "reload" } else { "later" };
                Click::Reload(format!("{pid}:{ask}"), act)
            })
        }
        _ => None,
    }
}

/// What the chip's window is to do after a pointer check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Up {
    /// no chip, and none to come
    Idle,
    /// it went, and the card with it
    Gone,
    /// up for a new row: placed, then shown if it has something to offer,
    /// and the card shown with it
    Shown,
    /// on the same row: placed again where it shows, and the card
    Kept,
}

/// One pointer check (Update-ChatOverlayChip's arguments), in screen pixels.
pub struct Check<'a> {
    pub entries: &'a [Entry],
    pub at: (i32, i32),
    pub down: bool,
    pub now: i64,
    /// the pointer on the panel and not on its controls
    pub on_panel: bool,
    /// on the chip's window as it shows
    pub on_chip: bool,
    /// the chip's part under the pointer as it shows (part_at), '' for none
    pub part: &'a str,
    /// on the card's window as it shows: the pointer keeps the card as the
    /// chip's does, and is no press on the chip (the armed logic is not fed it)
    pub on_card: bool,
    /// mid-drag
    pub blocked: bool,
    pub collapsed: bool,
    /// config chipDelayMs, 400 unless set
    pub delay: f64,
}

/// Where the chip goes and what it draws.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// the window's corner, screen pixels
    pub x: i32,
    pub y: i32,
    /// its size, units
    pub w: f64,
    pub h: f64,
    pub prims: Vec<Prim>,
    /// what of it shows and takes the pointer, units from its corner - its
    /// window's region
    pub region: Vec<[f64; 4]>,
    /// each part a release is matched to, bottom first, units: id and rect
    pub hits: Vec<(&'static str, [f64; 4])>,
}

/// The chip's state between checks: the host's Chip* keys.
#[derive(Clone, Debug, Default)]
pub struct Chip {
    /// under, its rest, the row shown for (key), spent, armed
    pub st: ChipState,
    pub entry: Option<Entry>,
    pub acts: Vec<Action>,
    /// the actions and the ring the face was made for (Get-ChatOverlayChipSig,
    /// Get-ChatOverlayChipNameSig)
    sig: String,
    name_sig: String,
    /// its window shows: a row with something to offer
    pub visible: bool,
    shown_tick: Option<i64>,
    pressed: bool,
    pressed_id: String,
    /// what it says, and in which colour: on the ring's right part, where
    /// the bin's room was (place)
    pub hint: (String, &'static str),
    /// a click said click again: the face made anew next time it comes
    dirty: bool,
    pub ring: Fade,
}

fn sig(acts: &[Action]) -> String {
    acts.iter()
        .map(|a| format!("{}={}={}", a.id, a.label, a.tip))
        .collect::<Vec<_>>()
        .join("|")
}

fn name_sig(e: &Entry) -> String {
    e.tile
        .map_or(String::new(), |(_, w, h)| format!("tile:{w}:{h}"))
}

impl Chip {
    /// The row the chip shows for, '' for none.
    pub fn key(&self) -> &str {
        &self.st.key
    }

    /// What the chip offers for `row`: open alone. Not delete, a row being
    /// deleted by swiping it right (App::swipe_let_go), though the shared
    /// model lists it as the WPF overlay's chip shows it; nor any answer,
    /// which is a reply in the row's card (model::card_replies).
    fn actions(&self, row: &Value) -> Vec<Action> {
        let mut acts = model::chip_actions(row);
        acts.retain(|a| a.id == "open");
        acts
    }

    fn act(&self, id: &str) -> Option<&Action> {
        self.acts.iter().find(|a| a.id == id)
    }

    /// The ring's tile: the row's, when open is among its actions.
    fn ring_tile(&self) -> Option<(Rect, f64, f64)> {
        self.act("open")?;
        self.entry.as_ref()?.tile.filter(|t| t.0.w > 0)
    }

    /// Set-ChatOverlayChipHint.
    pub fn say(&mut self, text: &str, color: &'static str) {
        self.hint = (text.into(), color);
    }

    /// The face made anew (New-ChatOverlayChipContent): nothing said, no
    /// click again. An open under way says nothing here: its row's mark is
    /// a wheel till it ends (panel::Input's opening).
    fn anew(&mut self) {
        self.sig = sig(&self.acts);
        self.name_sig = self.entry.as_ref().map(name_sig).unwrap_or_default();
        self.say("", "dim");
        self.dirty = false;
    }

    /// Show-ChatOverlayChip: up for `e`, lit as it comes. Armed is the
    /// app's to set once it is placed: only off a pointer already on it.
    pub fn show(&mut self, e: &Entry, now: i64) {
        self.st.key = e.key.clone();
        self.entry = Some(e.clone());
        self.st.over_at = Some(now);
        self.st.spent = e.key.clone();
        self.pressed = false;
        self.pressed_id.clear();
        let acts = self.actions(&e.row);
        if sig(&acts) != self.sig || self.dirty || name_sig(e) != self.name_sig {
            self.acts = acts;
            self.anew();
        }
        if self.acts.is_empty() {
            self.visible = false;
            self.st.armed = false;
            self.shown_tick = None;
            return;
        }
        self.ring.set(false, true, now);
        self.ring.set(true, false, now);
        self.visible = true;
        self.shown_tick = Some(now);
    }

    /// Hide-ChatOverlayChip: gone, the card with it.
    pub fn hide(&mut self) {
        self.visible = false;
        self.st.key.clear();
        self.entry = None;
        self.st.armed = false;
        self.shown_tick = None;
        self.pressed = false;
        self.pressed_id.clear();
    }

    /// Update-ChatOverlayChip: one pointer check. The tile drag's is the
    /// app's: none comes here while one is under way.
    pub fn update(&mut self, c: &Check) -> Up {
        let on_chip = !self.st.key.is_empty() && self.visible && c.on_chip;
        let mut entry = None;
        let mut acts = Vec::new();
        if (c.on_panel || on_chip) && !c.blocked {
            entry = row_at(c.entries, c.at.0, c.at.1).cloned();
            // folded, the gauges' and the notes' alone
            if entry.as_ref().is_some_and(|e| {
                c.collapsed
                    && !model::is_in(
                        &s(&e.row, "kind"),
                        &["usage", "notice", "ask", "reload", "permit"],
                    )
            }) {
                entry = None;
            }
            if let Some(e) = &entry {
                acts = self.actions(&e.row);
                if acts.is_empty() && !model::card_row(&e.row) && !model::row_new(&e.row) {
                    entry = None;
                }
            }
        }
        let under = entry.as_ref().map_or(String::new(), |e| e.key.clone());
        model::step(
            &mut self.st,
            &under,
            &format!("{},{}", c.at.0, c.at.1),
            on_chip,
            c.now,
        );
        // the pointer on the card keeps the row as on the chip, but is not
        // step's on_chip: that would unarm the chip's press
        let on_card = !self.st.key.is_empty() && c.on_card;
        if on_card {
            self.st.over_at = Some(c.now);
        }
        let rested = self.st.under_at.map_or(0.0, |at| (c.now - at) as f64);
        let since = self.st.over_at.map_or(f64::MAX, |at| (c.now - at) as f64);
        let target = model::chip_target(
            &self.st.key,
            &under,
            rested,
            on_chip || on_card,
            since,
            c.down,
            c.blocked,
            &self.st.spent,
            c.delay,
            model::CARD_GRACE_MS,
        );
        if target.is_empty() {
            if self.st.key.is_empty() {
                return Up::Idle;
            }
            self.hide();
            return Up::Gone;
        }
        if !eq(&target, &self.st.key) {
            let e = entry.expect("a new target is the row under the pointer");
            self.show(&e, c.now);
            return Up::Shown;
        }
        // the same row: followed, should it have moved, and what it offers
        // now - the banner's count can change under a resting pointer
        if let Some(e) = entry.filter(|e| eq(&e.key, &self.st.key)) {
            let ring_was = self.name_sig.clone();
            self.entry = Some(e.clone());
            if sig(&acts) != self.sig {
                if !acts.is_empty() && !self.visible {
                    self.show(&e, c.now);
                    return Up::Shown;
                }
                self.acts = acts;
                self.anew();
                self.ring.set(true, true, c.now);
                self.shown_tick = Some(c.now);
                // a face made anew under the pointer is unarmed, as one come
                // up under it is - but not on the ring: open or watch, it is
                // the same tile's click
                if !armed_as_it_comes(on_chip, c.part) {
                    self.st.armed = false;
                }
                if self.acts.is_empty() {
                    self.visible = false;
                }
            } else if self.act("open").is_some() && name_sig(&e) != ring_was {
                // the ring drawn anew round a tile grown wider, lit already
                self.name_sig = name_sig(&e);
                self.ring.set(true, true, c.now);
            }
        }
        Up::Kept
    }

    /// A press on a part of it (MouseLeftButtonDown): it counts once the
    /// chip is armed, or has been up long enough to be seen.
    pub fn press(&mut self, id: &str, now: i64) {
        self.pressed = self.st.armed || model::press_counts(self.shown_tick, now, PRESS_MS);
        self.pressed_id = id.into();
        if id == "open" {
            self.ring.set(true, true, now);
        }
    }

    /// A press given up without a release on it - a tile drag's, or one
    /// the system took back.
    pub fn unpress(&mut self) {
        self.pressed = false;
        self.pressed_id.clear();
    }

    /// The release after a press, over the part `on` ('' for none): acts
    /// only on the part it was pressed on, and only when the press counted;
    /// one that did not is no click, but not a silent one - the chip says
    /// click again, and is armed for it. `opening`: an open under way.
    pub fn release(&mut self, on: &str, now: i64, opening: bool) -> Option<Click> {
        let was = std::mem::take(&mut self.pressed_id);
        let armed = std::mem::replace(&mut self.pressed, false);
        if was == "open" {
            self.ring.set(true, true, now);
        }
        if !was.is_empty() && was == on && !armed {
            self.st.armed = true;
            if !opening {
                self.say("click again", "dim");
                self.dirty = true;
            }
            return None;
        }
        if !armed || was != on {
            return None;
        }
        (on == "open").then_some(Click::Open)
    }

    /// Set-ChatOverlayChipPlacement and the face: the ring where
    /// Get-ChatOverlayChipLayout puts it, `px` screen pixels a unit, on the
    /// work area `screen`, at the panel's `opacity`.
    pub fn place(
        &self,
        m: &dyn Measure,
        screen: Rect,
        px: f64,
        look: &Look,
        opacity: f64,
        now: i64,
    ) -> Option<Placed> {
        let e = self.entry.as_ref()?;
        let (_, th) = m.size("x", WORD, None, 0);
        let ring = self.ring_tile();
        let names: Vec<Rect> = ring.iter().map(|t| t.0).collect();
        let at = model::chip_layout(
            e.rect,
            e.rect,
            (0, 0),
            (0, 0),
            screen,
            &names,
            None,
            0,
            None,
        )?;
        let unit = |o: (i32, i32)| (f64::from(o.0) / px, f64::from(o.1) / px);
        let (mut w, mut h) = (0.0_f64, 0.0_f64);
        let mut grow = |x: f64, y: f64, pw: f64, ph: f64| {
            w = w.max(x + pw);
            h = h.max(y + ph);
        };
        let mut d = Draw::new(1.0);
        let mut region = Vec::new();
        let mut hits = Vec::new();
        // the ring, under the rest, as faint as the panel. A quest row has
        // neither ring nor open hit: its click goes through the quest
        // window, and its card opens the chat (App::card_hit)
        if !e.quest
            && let (Some((_, tw, tht)), Some(o)) = (ring, at.name_at)
        {
            let (x, y) = unit(o);
            let a = (self.ring.alpha(now) * 255.0).round() as u32;
            let accent = look.argb("accent");
            let mut rd = Draw::new(opacity);
            rd.border(
                x,
                y,
                tw,
                tht,
                6.0,
                0,
                (a << 24) | (accent & 0x00FF_FFFF),
                2.0,
            );
            d.prims.extend(rd.prims);
            d.add(scene::hit("open", x, y, tw, tht, 6.0, scene::HAND, 0));
            region.push([x, y, tw, tht]);
            hits.push(("open", [x, y, tw, tht]));
            grow(x, y, tw, tht);
            // what it says, on the tile's right part against the ring's
            // end, or past it where a Recent line's ring is too short; it
            // is the ring's too, a press there being a press on the tile
            if !self.hint.0.is_empty() {
                let hw = (m.size(&self.hint.0, WORD, None, 0).0 + 8.0).min(ROOM);
                let (hx, hy) = (x + (tw - ROOM_IN).max(hw) - hw, y + (tht - th - 1.0) / 2.0);
                d.add(scene::rect(
                    hx,
                    hy,
                    hw,
                    th + 1.0,
                    3.0,
                    look.argb("panel"),
                    0,
                    0.0,
                ));
                d.add(scene::text(
                    hx + 4.0,
                    hy,
                    hw - 8.0,
                    th,
                    &self.hint.0,
                    look.argb(self.hint.1),
                    WORD,
                    false,
                    0,
                    0,
                ));
                d.add(scene::hit(
                    "open",
                    hx,
                    hy,
                    hw,
                    th + 1.0,
                    3.0,
                    scene::HAND,
                    0,
                ));
                region.push([hx, hy, hw, th + 1.0]);
                hits.push(("open", [hx, hy, hw, th + 1.0]));
                grow(hx, hy, hw, th + 1.0);
            }
        }
        // nothing to show: no window over the row
        if region.is_empty() {
            return None;
        }
        Some(Placed {
            x: at.x,
            y: at.y,
            w,
            h,
            prims: d.prims,
            region,
            hits,
        })
    }
}

/// The part of `p` at (x, y), units from its corner: the topmost, '' for
/// none - what a release is let go on.
pub fn part_at(p: &Placed, x: f64, y: f64) -> &'static str {
    p.hits
        .iter()
        .rev()
        .find(|(_, r)| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
        .map_or("", |(id, _)| id)
}

/// Armed as it comes up (App::chip_check): off a pointer not already on
/// it, or one on its ring (`part`, the part under the pointer). The ring
/// stands on the very tile the pointer rested on, where a click meant
/// nothing else, so the first one opens - no `click again`.
pub fn armed_as_it_comes(on_chip: bool, part: &str) -> bool {
    !on_chip || part == "open"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look;
    use crate::scene::Fixed;
    use serde_json::json;

    const SID: &str = "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c";
    const PANEL: Rect = Rect::new(1000, 100, 136, 300);
    const SCREEN: Rect = Rect::new(0, 0, 1920, 1040);

    fn chat(key: &str, status: &str) -> Value {
        json!({ "key": key, "kind": "session", "provider": "claude", "status": status, "where": "vscode",
            "sessionId": SID, "cwd": "C:/w", "title": "Fix the build" })
    }

    /// a chat's row on the panel at `PANEL`, its tile at the stack's left
    fn entry(row: Value, top: i32) -> Entry {
        let rect = Rect::new(PANEL.x + 12, PANEL.y + top, 112, 36);
        let tile = Rect::new(rect.x, rect.y, 112, 36);
        Entry {
            key: s(&row, "key"),
            row,
            rect,
            tile: Some((tile, crate::panel::tile_width(), 36.0)),
            quest: false,
        }
    }

    fn check<'a>(entries: &'a [Entry], at: (i32, i32), now: i64) -> Check<'a> {
        Check {
            entries,
            at,
            down: false,
            now,
            on_panel: true,
            on_chip: false,
            part: "",
            on_card: false,
            blocked: false,
            collapsed: false,
            delay: 400.0,
        }
    }

    #[test]
    fn the_rings_light_eases_out_and_can_come_at_once() {
        let mut f = Fade::default();
        f.set(true, false, 1000);
        assert_eq!(f.alpha(1000), 0.0);
        assert!(
            (f.alpha(1080) - 0.875).abs() < 1e-9,
            "half the time, 1 - 0.5^3"
        );
        assert_eq!(f.alpha(1160), 1.0);
        assert!(f.moving(1100) && !f.moving(1160));
        // off from where it is, in 110 ms
        f.set(false, false, 1080);
        assert!((f.alpha(1080) - 0.875).abs() < 1e-9);
        assert_eq!(f.alpha(1190), 0.0);
        f.set(true, true, 1200);
        assert_eq!(f.alpha(1200), 1.0);
    }

    #[test]
    fn it_comes_after_a_rest_and_a_click_under_a_parked_pointer_asks_again() {
        let es = [entry(chat("s:1", "idle"), 29)];
        let mut c = Chip::default();
        let at = (PANEL.x + 40, PANEL.y + 40);
        // the pointer onto the row: 400 ms on it, moving or not, and it comes
        assert_eq!(c.update(&check(&es, at, 1000)), Up::Idle);
        assert_eq!(c.update(&check(&es, at, 1300)), Up::Idle);
        assert_eq!(c.update(&check(&es, (at.0 + 1, at.1), 1400)), Up::Shown);
        // a row that comes under a parked pointer starts no rest until it moves
        let mut c = Chip::default();
        assert_eq!(c.update(&check(&[], at, 1000)), Up::Idle);
        assert_eq!(c.update(&check(&es, at, 1100)), Up::Idle);
        assert_eq!(c.update(&check(&es, at, 2000)), Up::Idle, "parked: no rest");
        assert_eq!(c.update(&check(&es, (at.0 + 1, at.1), 2100)), Up::Idle);
        assert_eq!(c.update(&check(&es, (at.0 + 1, at.1), 2500)), Up::Shown);
        assert!(c.visible);
        assert_eq!(c.acts.iter().map(|a| a.id).collect::<Vec<_>>(), ["open"]);
        // a click at once, the pointer never off it: no open, click again
        c.st.armed = false;
        c.press("open", 2550);
        assert_eq!(c.release("open", 2600, false), None);
        assert_eq!(c.hint, ("click again".to_string(), "dim"));
        // armed now: the next counts
        c.press("open", 2650);
        assert_eq!(c.release("open", 2700, false), Some(Click::Open));
        // pressed on open, let go elsewhere: nothing
        c.press("open", 2710);
        assert_eq!(c.release("", 2750, false), None);
        // a press 300 ms after it came up counts even unarmed
        c.st.armed = false;
        c.press("open", 2500 + PRESS_MS);
        assert_eq!(c.release("open", 2850, false), Some(Click::Open));
    }

    /// It comes up as its ring on the tile the pointer rested on: armed
    /// as it comes, so the first click opens.
    #[test]
    fn its_ring_under_the_pointer_is_armed_as_it_comes() {
        let mut row = chat("s:3", "cutoff");
        row["auto"] = json!({ "state": "off" });
        let es = [entry(row, 29)];
        let mut c = Chip::default();
        let at = (PANEL.x + 40, PANEL.y + 40);
        c.update(&check(&es, at, 0));
        c.update(&check(&es, (at.0 + 1, at.1), 10));
        assert_eq!(c.update(&check(&es, (at.0 + 1, at.1), 500)), Up::Shown);
        let p = c
            .place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000)
            .unwrap();
        let part = |x: i32, y: i32| part_at(&p, f64::from(x - p.x), f64::from(y - p.y));
        assert_eq!(part(at.0 + 1, at.1), "open", "the ring on the tile");
        assert!(armed_as_it_comes(true, "open"));
        assert!(armed_as_it_comes(false, ""));
        assert!(
            p.hits.iter().all(|h| h.0 == "open"),
            "a cut-off row's answers are replies in its card, not the chip's words"
        );
        // the ring armed as it came: a click at once opens
        c.st.armed = armed_as_it_comes(true, "open");
        c.press("open", 510);
        assert_eq!(c.release("open", 520, false), Some(Click::Open));
        assert_eq!(c.hint.0, "", "no click again");
    }

    /// The row's actions change under a resting pointer (open turns watch
    /// as a queued prompt starts): on the ring, the chip stays armed; on
    /// any other part of it, the face made anew is unarmed.
    #[test]
    fn a_face_made_anew_under_the_ring_stays_armed() {
        let at = (PANEL.x + 40, PANEL.y + 40);
        for (part, armed) in [("open", true), ("", false)] {
            let idle = [entry(chat("s:1", "idle"), 29)];
            let mut c = Chip::default();
            c.update(&check(&idle, at, 0));
            c.update(&check(&idle, (at.0 + 1, at.1), 10));
            assert_eq!(c.update(&check(&idle, (at.0 + 1, at.1), 500)), Up::Shown);
            c.st.armed = true;
            let mut row = chat("s:1", "busy");
            row["job"] = json!({ "state": "running" });
            let running = [entry(row, 29)];
            let mut ck = check(&running, (at.0 + 1, at.1), 600);
            ck.on_chip = true;
            ck.part = part;
            assert_eq!(c.update(&ck), Up::Kept, "{part:?}");
            assert_eq!(c.act("open").map(|a| a.label.as_str()), Some("watch"));
            assert_eq!(c.st.armed, armed, "{part:?}");
        }
    }

    #[test]
    fn it_stays_while_the_pointer_crosses_to_it_and_goes_with_another_row() {
        let es = [
            entry(chat("s:1", "idle"), 29),
            entry(chat("s:2", "idle"), 71),
        ];
        let mut c = Chip::default();
        let on1 = (PANEL.x + 40, PANEL.y + 40);
        c.update(&check(&es, on1, 0));
        c.update(&check(&es, (on1.0, on1.1 + 1), 10));
        assert_eq!(c.update(&check(&es, (on1.0, on1.1 + 1), 500)), Up::Shown);
        // off the panel, onto nothing: kept for the grace, from the last
        // moment it was over the row (500)
        let mut off = check(&es, (PANEL.x - 50, on1.1), 600);
        off.on_panel = false;
        assert_eq!(c.update(&off), Up::Kept);
        off.now = 500 + model::CARD_GRACE_MS as i64;
        assert_eq!(c.update(&off), Up::Gone);
        assert_eq!(c.key(), "");
        // back on the same row: spent until it leaves it
        c.update(&check(&es, on1, 1100));
        assert_eq!(
            c.update(&check(&es, (on1.0 + 1, on1.1), 2000)),
            Up::Shown,
            "spent went with the pointer off it"
        );
        // another row: gone at once
        assert_eq!(c.update(&check(&es, (on1.0, PANEL.y + 80), 2100)), Up::Gone);
    }

    #[test]
    fn the_pointer_on_the_card_keeps_the_chip_and_leaving_both_hides_it() {
        let es = [entry(chat("s:1", "idle"), 29)];
        let mut c = Chip::default();
        let on1 = (PANEL.x + 40, PANEL.y + 40);
        c.update(&check(&es, on1, 0));
        c.update(&check(&es, (on1.0, on1.1 + 1), 10));
        assert_eq!(c.update(&check(&es, (on1.0, on1.1 + 1), 500)), Up::Shown);
        // on the card, far past the grace: kept
        let away = (PANEL.x - 200, on1.1);
        let mut on = check(&es, away, 600);
        on.on_panel = false;
        on.on_card = true;
        for now in [600, 900, 5000] {
            on.now = now;
            assert_eq!(c.update(&on), Up::Kept, "{now}");
        }
        // off the card and the panel: kept for the grace, then gone
        let mut off = check(&es, away, 5100);
        off.on_panel = false;
        assert_eq!(c.update(&off), Up::Kept);
        off.now = 5000 + model::CARD_GRACE_MS as i64;
        assert_eq!(c.update(&off), Up::Gone);
        assert_eq!(c.key(), "");
        // no chip, no card to be on: nothing comes of it
        on.now = 6000;
        assert_eq!(c.update(&on), Up::Idle);
    }

    /// The card's 500 ms: the pointer off the row and the card, the chip (and
    /// the card with it) is up until the 500th ms and gone at it; back on the
    /// row or the card before that, it is the same chip - kept, not shown
    /// anew, so the card is not shut and asked for again.
    #[test]
    fn the_card_waits_half_a_second_and_a_return_keeps_it() {
        assert_eq!(model::CARD_GRACE_MS, 500.0);
        let es = [entry(chat("s:1", "idle"), 29)];
        let on1 = (PANEL.x + 40, PANEL.y + 40);
        let away = (PANEL.x - 200, on1.1);
        let up = |c: &mut Chip| {
            c.update(&check(&es, on1, 0));
            c.update(&check(&es, (on1.0, on1.1 + 1), 10));
            assert_eq!(c.update(&check(&es, (on1.0, on1.1 + 1), 500)), Up::Shown);
        };
        let gone = |now: i64| {
            let mut off = check(&es, away, now);
            off.on_panel = false;
            off
        };
        // left at 600, last over the row at 500: still up at 999
        let mut c = Chip::default();
        up(&mut c);
        for now in [600, 800, 999] {
            assert_eq!(c.update(&gone(now)), Up::Kept, "{now}");
            assert_eq!(c.key(), "s:1");
        }
        assert_eq!(c.update(&gone(1000)), Up::Gone);
        assert_eq!(c.key(), "");
        // back on the row within the 500: the same chip, not a new one
        let mut c = Chip::default();
        up(&mut c);
        assert_eq!(c.update(&gone(900)), Up::Kept);
        assert_eq!(c.update(&check(&es, on1, 950)), Up::Kept);
        // and the clock starts again from there
        assert_eq!(c.update(&gone(1400)), Up::Kept);
        assert_eq!(c.update(&gone(1450)), Up::Gone);
        // back on the card within the 500: kept too
        let mut c = Chip::default();
        up(&mut c);
        assert_eq!(c.update(&gone(900)), Up::Kept);
        let mut on = gone(950);
        on.on_card = true;
        assert_eq!(c.update(&on), Up::Kept);
        assert_eq!(c.update(&gone(1400)), Up::Kept);
        assert_eq!(c.update(&gone(1450)), Up::Gone);
    }

    #[test]
    fn the_banners_and_reloads_answers_name_what_they_answer() {
        let ask = json!({ "key": "ask", "kind": "ask", "tone": "cutoff", "count": 2, "restart": 0, "keys": ["k1", "k2"], "titles": ["One", "Two"] });
        let rl = json!({ "key": "reload:7", "kind": "reload", "tone": "dim", "pid": 7, "id": "x9", "window": "w" });
        for (row, id, want) in [
            (ask.clone(), "ask-go", Click::Ask("ask-go", "k1,k2".into())),
            (ask, "ask-leave", Click::Ask("ask-leave", "k1,k2".into())),
            (
                rl.clone(),
                "reload-go",
                Click::Reload("7:x9".into(), "reload"),
            ),
            (rl, "reload-later", Click::Reload("7:x9".into(), "later")),
        ] {
            assert_eq!(answer(&row, id), Some(want));
        }
        // a reload with no window or no ask to name sends nothing
        for row in [
            json!({ "kind": "reload", "id": "x9" }),
            json!({ "kind": "reload", "pid": 7 }),
        ] {
            assert_eq!(answer(&row, "reload-go"), None, "{row}");
        }
        assert_eq!(answer(&json!({}), "task-go"), Some(Click::Task("go")));
        assert_eq!(answer(&json!({}), "task-clear"), Some(Click::Task("clear")));
        assert_eq!(
            answer(&json!({ "key": "s:1" }), "dont"),
            Some(Click::Auto("s:1".into(), "dont"))
        );
        assert_eq!(answer(&json!({ "key": "s:1" }), "open"), None);
        // a permission request's one reply names the job to open at
        let permit = json!({ "key": "permit:j1:r1", "kind": "permit", "job": "j1" });
        assert_eq!(
            answer(&permit, "permit-see"),
            Some(Click::Permit("j1".into()))
        );
        assert_eq!(answer(&json!({ "kind": "permit" }), "permit-see"), None);
    }

    /// The ask, a reload and a held task queue put nothing outside the
    /// panel: their answers are replies in their cards
    /// (model::card_replies). The first two have no ring, so no chip at all.
    #[test]
    fn no_answer_is_a_word_of_the_chip() {
        for (row, tile, want) in [
            (
                json!({ "key": "ask", "kind": "ask", "count": 2, "keys": ["k1", "k2"] }),
                false,
                0,
            ),
            (
                json!({ "key": "reload:7", "kind": "reload", "pid": 7, "id": "x9" }),
                false,
                0,
            ),
            (
                json!({ "key": "t:7:held-5", "kind": "task", "status": "waiting" }),
                true,
                1,
            ),
        ] {
            let mut e = entry(row, 29);
            e.tile = e.tile.filter(|_| tile);
            let mut c = Chip::default();
            c.show(&e, 0);
            assert_eq!(c.visible, tile, "{}", e.key);
            let p = c.place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000);
            assert_eq!(p.map_or(0, |p| p.hits.len()), want, "{}", e.key);
        }
    }

    /// A cut-off chat's chip is its ring alone, whatever its auto state:
    /// "continue" and "don't continue" are replies in its card
    /// (model::card_replies), so no word stands out past the panel. A quest
    /// row whose only words they were has no chip at all.
    #[test]
    fn a_cut_off_rows_chip_is_its_ring_alone() {
        for state in [
            "off", "never", "declined", "failed", "stopped", "far", "late", "ready", "armed", "due",
        ] {
            let mut row = chat("s:3", "cutoff");
            row["auto"] = json!({ "state": state });
            let mut e = entry(row, 29);
            let mut c = Chip::default();
            c.show(&e, 0);
            assert_eq!(
                c.acts.iter().map(|a| a.id).collect::<Vec<_>>(),
                ["open"],
                "{state}"
            );
            let place = |c: &Chip| c.place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000);
            let p = place(&c).unwrap();
            assert_eq!(p.hits.len(), 1, "{state}: the ring");
            assert_eq!(p.x, e.rect.x, "{state}: nothing past the panel");
            e.quest = true;
            let mut q = Chip::default();
            q.show(&e, 0);
            assert!(place(&q).is_none(), "{state}: a quest row has no chip");
        }
    }

    #[test]
    fn its_ring_goes_on_the_tile() {
        let mut row = chat("s:3", "cutoff");
        row["auto"] = json!({ "state": "off" });
        let e = entry(row, 29);
        let mut c = Chip::default();
        c.show(&e, 0);
        let p = c
            .place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000)
            .unwrap();
        // a cut-off row's answers are not words: the ring alone, exactly over
        // the tile
        assert_eq!(p.x, e.rect.x);
        let hit = |id: &str| p.hits.iter().find(|h| h.0 == id).unwrap().1;
        let ring = hit("open");
        assert_eq!(ring[0], 0.0);
        assert_eq!(ring[2], crate::panel::tile_width());
        assert_eq!(part_at(&p, ring[0] + 2.0, ring[1] + 2.0), "open");
        assert_eq!(p.region.len(), 1, "the ring, no word, no bin");
    }

    /// No bin anywhere in Panel view: a tile is deleted by swiping it away
    /// (App::swipe_let_go), so no row's chip offers delete or draws it -
    /// an idle row's or a refused one's - and a press on where it was
    /// finds nothing.
    #[test]
    fn no_bin_anywhere_in_panel_view() {
        for status in ["idle", "busy", "waiting"] {
            let es = [entry(chat("s:1", status), 29)];
            let at = (PANEL.x + 40, PANEL.y + 40);
            let mut c = Chip::default();
            let mut ck = check(&es, at, 0);
            c.update(&ck);
            ck.at = (at.0 + 1, at.1);
            ck.now = 10;
            c.update(&ck);
            ck.now = 500;
            assert_eq!(c.update(&ck), Up::Shown, "{status}");
            assert_eq!(c.acts.iter().map(|a| a.id).collect::<Vec<_>>(), ["open"]);
            assert!(c.act("delete").is_none(), "{status}");
            let p = c
                .place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000)
                .unwrap();
            let hits: Vec<_> = p.hits.iter().map(|h| h.0).collect();
            assert_eq!(hits, ["open"], "{status}: the ring alone");
            assert!(p.prims.iter().all(|q| q.kind != 2), "{status}: no glyph");
            // a click on the old bin's place is none
            c.st.armed = true;
            c.press("delete", 600);
            assert_eq!(c.release("delete", 610, false), None);
            assert_eq!(c.hint.0, "", "{status}");
        }
    }

    /// The WPF panel's hint hung left of the bin, so a narrow Recent line on a
    /// panel flush to the screen's left edge lost its first letters there. The
    /// hint now starts at the ring's start and runs right, so nothing is cut
    /// at the edge: the window stays on the screen, and the ring (the tile's
    /// own place) and the hint box sit wholly inside it.
    #[test]
    fn a_hint_on_a_recent_line_flush_left_is_not_cut() {
        let panel = Rect::new(0, 100, 136, 300);
        let rect = Rect::new(panel.x + 12, panel.y + 29, 61, 20);
        let line = Entry {
            tile: Some((rect, 61.0, 20.0)),
            rect,
            ..entry(chat("s:1", "idle"), 29)
        };
        let mut c = Chip::default();
        c.show(&line, 0);
        for said in ["click again", "opening 3s"] {
            c.say(said, "dim");
            let p = c
                .place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000)
                .unwrap();
            let (ring, box_) = (p.hits[0].1, p.hits[1].1);
            assert_eq!(p.x, rect.x, "{said}: the window starts at the ring");
            assert!(p.x >= SCREEN.x, "{said}");
            assert_eq!(box_[0], ring[0], "{said}: the hint from the ring's start");
            assert!(
                ring[0] >= 0.0 && box_[0] >= 0.0,
                "{said}: nothing left of the window"
            );
            assert!(
                p.w >= box_[0] + box_[2],
                "{said}: the whole hint in the window"
            );
        }
    }

    /// A quest row of Character view has no chip: no ring, no open hit,
    /// nothing said; the panel's tile keeps both.
    #[test]
    fn a_quest_row_has_no_chip() {
        let place = |c: &Chip| c.place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000);
        let mut tile = entry(chat("s:1", "idle"), 29);
        let (mut c, mut q) = (Chip::default(), Chip::default());
        c.show(&tile, 0);
        tile.quest = true;
        q.show(&tile, 0);
        c.ring.set(true, true, 1000);
        q.ring.set(true, true, 1000);
        assert_eq!(place(&c).unwrap().prims.len(), 2, "the ring and the hit");
        q.say("click again", "dim");
        assert!(place(&q).is_none());
    }

    /// What the chip says - click again, or any word - stands on the ring's
    /// right part, where the bin's room was, 5 in from its end; it is the
    /// ring's too, a press on it being a press on the tile; and a Recent
    /// line's ring being short it goes out past its end, inside the window.
    #[test]
    fn what_it_says_stands_on_the_tile_and_is_the_rings_too() {
        let e = entry(chat("s:1", "idle"), 29);
        let mut c = Chip::default();
        c.show(&e, 0);
        let place = |c: &Chip| {
            c.place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000)
                .unwrap()
        };
        assert!(place(&c).prims.iter().all(|q| q.kind != 1), "nothing said");
        for said in ["click again", "opening"] {
            c.say(said, "dim");
            let p = place(&c);
            let word = p.prims.iter().find(|q| q.text == said).expect(said);
            let hits: Vec<_> = p.hits.iter().map(|h| h.0).collect();
            assert_eq!(hits, ["open", "open"], "{said}: the ring and its words");
            let (ring, box_) = (p.hits[0].1, p.hits[1].1);
            assert_eq!(box_[0] + box_[2], ring[0] + ring[2] - ROOM_IN, "{said}");
            assert!(box_[0] > ring[0] && box_[2] <= ROOM, "{said}");
            assert!(f64::from(word.x) >= box_[0] && f64::from(word.y) >= box_[1]);
            // the middle of the tile's height
            assert!((box_[1] + box_[3] / 2.0 - (ring[1] + ring[3] / 2.0)).abs() < 1e-9);
            assert_eq!(part_at(&p, box_[0] + 1.0, box_[1] + 1.0), "open", "{said}");
            assert!(p.region.contains(&box_), "{said}: it shows");
            assert!(p.w >= box_[0] + box_[2], "{said}: in the window");
        }
        // a Recent line's ring is short: the words go out past its end
        let line = Entry {
            tile: Some((Rect::new(PANEL.x + 12, PANEL.y + 29, 61, 20), 61.0, 20.0)),
            ..entry(chat("s:1", "idle"), 29)
        };
        let mut c = Chip::default();
        c.show(&line, 0);
        c.say("click again", "dim");
        let p = place(&c);
        let (ring, box_) = (p.hits[0].1, p.hits[1].1);
        assert_eq!(box_[0], ring[0], "from the ring's start");
        assert!(box_[0] + box_[2] > ring[0] + ring[2], "past its end");
        assert!(p.w >= box_[0] + box_[2] && p.region.contains(&box_));
        // a hint with no ring to stand on is not drawn: no window at all
        let ask = json!({ "key": "ask", "kind": "ask", "tone": "cutoff", "count": 3, "restart": 0, "keys": ["k1"], "titles": [] });
        let mut c = Chip::default();
        c.show(
            &Entry {
                key: "ask".into(),
                row: ask,
                rect: Rect::new(1012, 130, 112, 20),
                tile: None,
                quest: false,
            },
            0,
        );
        c.say("opening", "dim");
        assert!(
            c.place(&Fixed, SCREEN, 1.0, look("dark"), 1.0, 1000)
                .is_none()
        );
    }

    fn golden(name: &str, c: &Chip, theme: &str) {
        let (scene, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene);
        let p = c.place(&m, SCREEN, 1.0, look(theme), 0.9, 10_000).unwrap();
        let (w, h) = (p.w.ceil() as u32, p.h.ceil() as u32);
        scene::show(&scene, p.prims);
        let rgb = scene::golden::render(&scene, &win, w, h);
        scene::golden::check(name, w, h, &rgb);
    }

    #[test]
    fn golden_chip_open_says_click_again() {
        let mut c = Chip::default();
        c.show(&entry(chat("s:1", "idle"), 29), 0);
        c.say("click again", "dim");
        golden("chip-open-says", &c, "dark");
    }

    #[test]
    fn golden_chip_open_ring() {
        let mut c = Chip::default();
        c.show(&entry(chat("s:1", "waiting"), 29), 0);
        golden("chip-open-ring", &c, "dark");
    }
}
