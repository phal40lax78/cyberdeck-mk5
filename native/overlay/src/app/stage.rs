// Character view on the panel's windows (hud.rs): with the disguise
// off, whatever skin is worn, the panel's window draws
// the HUD's stage in place of the tile panel - its top right where the
// panel's is, so the place kept in overlay-state.json is the panel's
// either way (App::hud_dx) - and the say window floats the speech box
// beside it.
// The panel's machinery stays: the stage's tags and the quest window's rows
// (card::quest_list) are its items, so the chip and the card come up over
// them; the character is the mascot, poked by a rest and dragged to move
// it. The stage takes the pointer only on its marks (its region), so a
// right click on the character opens the menu (App::open_menu). The
// panel's bar of buttons stands
// in the stage's top strip in the HUD's style, up only while the pointer
// is on the character or the bar (App::hud_bar_check) (hud_bar_target,
// controls::hud_bar), the character under it.
//
// The box (hud::say) says a scene's box (cue.rs), else the skin's line,
// else the host's said as a
// STATUS line, else the ask with its picker - Continue n / Leave them, the
// chip's ask-go and ask-leave. The box flickers in, each new turn anew,
// and its picker once its last turn has been said (rows_at), never with
// the line; a selection's switch wipes in 4 steps, and the lit row's bar
// goes when the mouse leaves it (SayUp::away). Each wakes
// the say timer once at its next step, 30 a second, as does the ask's
// timer; a pick, a dismiss and the box's going cut it at once. The box's
// motion is its own, the game's look, whatever Windows' animations
// setting says (the user's call).
// The picker takes the pointer and, once a click on the box has given its
// window the keyboard (win32::keys_on_click, only while a choice waits),
// 1-9, the arrows and Enter (picker_key, App::say_key). Nothing gives it
// the keyboard but that click: the window can be activated only while a
// choice waits, and its keys count only when a click activated it
// (win32::keys_clicked), not Windows handing it on.
//
// The switch between looks (fade.rs, a 150 ms cross-fade always) runs over
// one window the size of both looks' rects, their prims as last drawn, on
// the fx timer; the unmask's line is offered once it is over. Windows'
// animations off, the stage's loops stand on their lit frame (the box
// still moves).

use std::time::Duration;

use slint::winit_030::winit;
use slint::{ComponentHandle, TimerMode};

use serde_json::{Value, json};

use super::bend::{self, Bent};
use super::{
    App, BAR, DONE, FLAT, GAUGE, LOAD, LOG, PANEL, QUESTS, SAY, banner, cue, dialog, picklog,
    pointer, rect_of, with_app,
};
use crate::art::P;
use crate::banner::Kind;
use crate::hud::{self, Colours, Motion, Picker, Reply};
use crate::model::{self, Rect, eq, s};
use crate::scene::{self, Prim};
use crate::{
    bars, brief, card, clock, controls, events, fade, flatlined, look, panel, skin, snapshot, ui,
    visor, win32,
};

/// What the box says now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Content {
    /// whose it is: the line's, a said's, the ask's - a new one appears
    pub(super) key: String,
    pub(super) label: String,
    pub(super) status: bool,
    pub(super) text: String,
    /// the mark that says part of `text`, and the words left beside it
    /// (brief::said_mark): drawn in their place, `text` kept whole for what
    /// reads it
    pub(super) mark: Option<(&'static str, String)>,
    /// a turn follows this one: the replies wait for the last
    pub(super) more: bool,
    pub(super) warn: bool,
    pub(super) replies: Vec<Reply>,
    /// replies a later turn of this box brings: the room it keeps for them
    pub(super) room: Vec<Reply>,
    /// the ask's keys, for its answers
    pub(super) keys: String,
    pub(super) speaker: String,
    /// the ask's deadline, epoch ms: its host answers it then
    pub(super) deadline: Option<i64>,
    /// the row a pick has lit, whatever was selected
    pub(super) lit: Option<usize>,
}

impl Content {
    /// Nothing to show: the talk's empty box (dialog.rs), drawn as no
    /// window at all.
    fn blank(&self) -> bool {
        !self.status && self.text.is_empty() && self.replies.is_empty()
    }
}

/// The box as it is up: what it says, its motions under way, the reply
/// selected, the replies' places in the say window.
#[derive(Default)]
pub(super) struct SayUp {
    now: Option<Content>,
    since: i64,
    /// when the turn up came: it is typed anew
    pub(super) turn: i64,
    /// a switch under way: the reply selected before, since when
    switch: Option<(usize, i64)>,
    sel: usize,
    /// the mouse left the lit row: no row is lit until it enters one or a
    /// key is pressed (the bar goes with the mouse)
    away: bool,
    /// when the reply list of the box up came, its last turn up
    list_at: Option<i64>,
    /// how long after that its rows show: the line's said (hud::rows_wait_ms)
    list_wait: i64,
    /// the timer's deadline and when the box first had it, its step's start
    pub(super) timed: Option<(i64, i64)>,
    rows: Vec<(String, [f64; 4])>,
    shown: bool,
    /// the ask answered by a reply, its key: not asked again until the
    /// host's ask changes or goes (the chip's hide_chip, for the box)
    answered: Option<String>,
    /// the permission requests looked at with See it, by their notice's key:
    /// their boxes do not come back
    seen: std::collections::BTreeSet<String>,
}

impl SayUp {
    /// The box cut at once, a pick's: no echo, no fade, its switch gone.
    pub(super) fn cut(&mut self) -> Option<Content> {
        self.switch = None;
        self.now.take()
    }
}

/// The switch between looks under way.
pub(super) struct Fx {
    /// the unmask's {minutes}, its line offered once the switch is over
    minutes: Option<i64>,
    old: (Vec<Prim>, (i32, i32), (i32, i32)),
    new: (Vec<Prim>, (i32, i32), (i32, i32)),
    /// the stage's own corner (the panel's `pos`), which `new`'s is not
    /// when the window reaches above the stage's box
    corner: (i32, i32),
    /// the union of both rects, screen pixels: the window meanwhile
    at: Rect,
}

/// The mouth as a fraction of the picture: the pack's anchor, or - left
/// where skin.json puts it by default, bottom centre - hud::MOUTH.
fn mouth_of(sk: &skin::Skin) -> P {
    let m = &sk.manifest.mascot;
    if m.anchor == [i64::from(m.w / 2), i64::from(m.h)] {
        return hud::MOUTH;
    }
    (
        m.anchor[0] as f64 / f64::from(m.w.max(1)),
        m.anchor[1] as f64 / f64::from(m.h.max(1)),
    )
}

fn working(status: &str) -> bool {
    eq(status, "busy") || eq(status, "running")
}

/// A key press the picker takes: the digits 1-9 of the top row or the
/// number pad - by place, so a layout's shifted digits count too - the up
/// and down arrows and Enter.
pub(super) fn picker_key(e: &winit::event::KeyEvent) -> Option<hud::Key> {
    match (e.state, e.physical_key) {
        (winit::event::ElementState::Pressed, winit::keyboard::PhysicalKey::Code(c)) => key_of(c),
        _ => None,
    }
}

fn key_of(c: winit::keyboard::KeyCode) -> Option<hud::Key> {
    use winit::keyboard::KeyCode as K;
    let d = match c {
        K::Digit1 | K::Numpad1 => 1,
        K::Digit2 | K::Numpad2 => 2,
        K::Digit3 | K::Numpad3 => 3,
        K::Digit4 | K::Numpad4 => 4,
        K::Digit5 | K::Numpad5 => 5,
        K::Digit6 | K::Numpad6 => 6,
        K::Digit7 | K::Numpad7 => 7,
        K::Digit8 | K::Numpad8 => 8,
        K::Digit9 | K::Numpad9 => 9,
        K::ArrowUp => return Some(hud::Key::Up),
        K::ArrowDown => return Some(hud::Key::Down),
        K::Enter | K::NumpadEnter => return Some(hud::Key::Enter),
        _ => return None,
    };
    Some(hud::Key::Digit(d))
}

impl App {
    /// The HUD shows: Character view, whatever skin is worn - the
    /// built-in's mascot fit on the stage as a pack's is. Folded too: only
    /// its quest list folds (card::quest_folded).
    pub(super) fn hud_on(&self) -> bool {
        self.st.disguise.is_none()
    }

    /// The tile panel's strip stands in for the panel: folded, in Panel
    /// view. Where `st.collapsed` alone is read, it is that the user folded.
    pub(super) fn strip(&self) -> bool {
        self.st.collapsed && self.st.disguise.is_some()
    }

    /// The bar shows: not under an effect, and in Character view only with
    /// the pointer on the character or the bar, or the menu open
    /// (App::hud_bar_check).
    pub(super) fn bar_on(&self) -> bool {
        self.fx.is_none() && (!self.hud_shown || self.hud_bar_hover)
    }

    /// The stage's window corner less the panel's, screen pixels: their
    /// top right corners together. The panel at the monitor's scale, the
    /// stage at the window's own, which the HUD size sets (App::rescale).
    pub(super) fn hud_dx(&self) -> i32 {
        let base = self.base_px();
        (panel::width() * base).ceil() as i32 - (hud::STAGE_W * self.px()).ceil() as i32
    }

    /// The HUD's bar (controls::hud_bar) and its corner, screen pixels:
    /// just over the character's art as last drawn (hud::Stage.say_at, its
    /// rect a hair out), its right end at the art's, so it moves with the
    /// stage and never meets the character; kept inside the stage's box.
    /// While the pointer is on it, the rect it was put on (App.bar_art):
    /// a new face's art would move it from under a click.
    pub(super) fn hud_bar_target(&self) -> (controls::Controls, (i32, i32)) {
        let c = Colours::of(look::look("dark"), &self.anim.skin().manifest.colours);
        let bar = controls::hud_bar(&c, self.st.collapsed, self.opacity(), self.queue_mark());
        // at the bar window's own scale, not the stage's: Character size
        // scales the stage alone (App::want_scale)
        let sc = f64::from(self.scenes[BAR].window().scale_factor());
        let (w, h) = ((bar.w * sc).ceil() as i32, (bar.h * sc).ceil() as i32);
        let [ax, ay, aw, _] = self.bar_art.unwrap_or(self.stage_marks.2);
        // the art's edges as a share of the stage's own pixels, as the box
        // is (say_layout); the bar's own size taken off in its pixels
        let r = self.rect;
        let right = r.x + (f64::from(r.w) * (ax + aw) / hud::STAGE_W).round() as i32;
        let art_top = r.y + (f64::from(r.h) * ay / hud::STAGE_H).round() as i32;
        (bar, ((right - w).max(r.x), (art_top - h).max(r.y)))
    }

    /// The boot-in begins (hud::boot): the stage flickers up from its
    /// first frame. None under a look switch, whose cross-fade is the
    /// entrance, nor with Windows' animations off. Nor over the startup loading
    /// chip, whose end is the boot-in's start (redraw_hud).
    pub(super) fn boot_start(&mut self) {
        if self.fx.is_some() || self.loading_at.is_some() {
            return;
        }
        self.motion = win32::animations_on();
        self.boot_at = self.motion.then(ui::epoch_ms);
        self.seen_primed = false;
    }

    /// The event glitch begins: the character splits and jitters for 3
    /// steps (hud::GLITCH). Not over a boot-in, nor with Windows'
    /// animations off.
    pub(super) fn glitch_start(&mut self, now: i64) {
        self.motion = win32::animations_on();
        if self.motion && self.boot_at.is_none() {
            self.glitch_at = Some(now);
        }
    }

    /// A new face's swap begins: the pack's swap atlas played once where it
    /// ships one, else the picture gone a step, then popped in (hud::SWAP);
    /// redraw_hud picks which. Not over a boot-in, nor with Windows'
    /// animations off. A pack's own atlas is timed from after the new
    /// face's sheet and its own are decoded (on the UI thread, with the old
    /// face still up): a clock started before them would run through the
    /// decode and the warp would start a quarter of the way in.
    pub(super) fn swap_start(&mut self, now: i64) {
        self.motion = win32::animations_on();
        if self.motion && self.boot_at.is_none() {
            let mut from = now;
            if self.anim.swap_len().is_some() {
                self.anim.mascot();
                let _ = self.anim.swap();
                from = ui::epoch_ms();
            }
            self.swap_at = Some(from);
        }
    }

    /// A quest deleted: its banner at the screen's left (banner::Banner), in
    /// its turn (App::banner_put). Its title is the row's, as the list
    /// showed it: its project's for none.
    pub(super) fn done_start(&mut self, key: &str) {
        self.gone_start(key, Kind::Done);
    }

    /// A quest archived: its QUEST FAILED banner, as done_start's.
    pub(super) fn failed_start(&mut self, key: &str) {
        self.gone_start(key, Kind::Failed);
    }

    /// The banner of `kind` for the quest of `key` leaving the list.
    fn gone_start(&mut self, key: &str, kind: Kind) {
        let Some(row) = self.row_of(key) else {
            return;
        };
        let title = model::quest_title(row);
        self.banner_put(kind, key, title, ui::epoch_ms());
    }

    /// A banner to play once those before it have: at once with none on.
    /// One a chat waits, its latest, and banner::LINE_UP in all.
    fn banner_put(&mut self, kind: Kind, key: &str, title: String, now: i64) {
        self.banners.retain(|b| b.1 != key);
        self.banners.push((kind, key.to_string(), title));
        let room = banner::LINE_UP - usize::from(self.banner.is_some());
        if self.banners.len() > room {
            self.banners.remove(0);
        }
        self.banner_next(now);
    }

    /// The banner that is over goes and the next begins. None does while
    /// the overlay is hidden: it would run out unseen (the game holds its
    /// notices behind a menu the same way). A new quest whose row has left
    /// since is no news, and one titled since has that title.
    fn banner_next(&mut self, now: i64) {
        if !self.shown {
            return;
        }
        if self
            .banner
            .as_ref()
            .is_some_and(|(kind, _, _, at)| banner::over(*kind, now - at))
        {
            self.banner = None;
        }
        while self.banner.is_none() && !self.banners.is_empty() {
            let (kind, key, mut title) = self.banners.remove(0);
            if kind == Kind::New {
                let Some(row) = self.row_of(&key) else {
                    continue;
                };
                title = model::quest_title(row);
            }
            self.banner = Some((kind, key, title, now));
        }
    }

    /// The overlay hidden at `now`: the banner on stops where it is.
    pub(super) fn banner_hold(&mut self, now: i64) {
        self.banner_held = self.banner.is_some().then_some(now);
    }

    /// The overlay shown again at `now`: the banner goes on from there.
    pub(super) fn banner_resume(&mut self, now: i64) {
        if let Some(held) = self.banner_held.take()
            && let Some(b) = self.banner.as_mut()
        {
            b.3 += now - held;
        }
    }

    /// A 5 h window run out (its bar's key, "claude:5h"): its flatline
    /// begins over the screen, unless one plays already. The line under
    /// FLATLINED names the provider and the window's reset.
    pub(super) fn flat_start(&mut self, key: &str, now: i64) {
        if self.flat.is_some() {
            return;
        }
        let provider = key.trim_end_matches(":5h");
        let resets = model::active_usage(&self.snap)
            .into_iter()
            .filter(|u| eq(&s(u, "provider"), provider))
            .flat_map(|u| model::list(u, "windows"))
            .find(|w| eq(s(w, "label").trim(), "5h"))
            .and_then(|w| clock::ms_of(model::get(w, "resetsAt")));
        let mut info = format!("{} \u{b7} 5H LIMIT", provider.to_uppercase());
        if let Some(at) = resets {
            let when = clock::reset_at(Some(at), now, &clock::local_wall);
            info += &format!(" \u{b7} RESETS AT {}", when.to_uppercase());
        }
        self.flat = Some(flatlined::Run {
            info,
            at: now,
            hover: None,
            press: None,
        });
    }

    /// A quest new to the list: its NEW QUEST banner at the screen's left
    /// (banner::Banner), in the quest-done banner's window and in its turn
    /// (App::banner_put). Its title is the row's, as the list shows it: its
    /// project's for none.
    pub(super) fn begun_start(&mut self, key: &str, now: i64) {
        let Some(row) = self.row_of(key) else {
            return;
        };
        let title = model::quest_title(row);
        self.banner_put(Kind::New, key, title, now);
    }

    /// The bar's prims for the window: at the chrome's strength while the
    /// boot-in runs, as the stage's own chrome is, else as they are.
    pub(super) fn bar_prims(&self, prims: &[Prim]) -> Vec<Prim> {
        match self.boot_at {
            Some(b) => {
                let (chrome, ..) = hud::boot(Some(ui::epoch_ms() - b), !self.motion);
                fade::layer(prims, chrome, (0.0, 0.0))
            }
            None => prims.to_vec(),
        }
    }

    /// A row at work no longer: the stage glitches.
    pub(super) fn glitch_on_finish(&mut self) {
        let now = ui::epoch_ms();
        let rows: Vec<(String, String)> = model::list(&self.snap, "rows")
            .iter()
            .filter(|r| !model::row_task(r))
            .map(|r| (s(r, "key"), s(r, "status")))
            .collect();
        for (k, st) in &rows {
            if self.statuses.get(k).is_some_and(|was| working(was)) && !working(st) {
                self.glitch_start(now);
            }
        }
        self.statuses = rows.into_iter().collect();
    }

    /// The window between looks: the stage's corner from the panel's, or
    /// back. The window is moved
    /// there now: App::layout moves only a window whose place changed, and
    /// its place is this one from here on.
    pub(super) fn switch_look(&mut self, hud: bool) {
        if hud == self.hud_shown {
            return;
        }
        let dx = self.hud_dx();
        self.hud_shown = hud;
        let (x, y) = self.pos[PANEL];
        let x = x + if hud { dx } else { -dx };
        self.pos[PANEL] = (x, y);
        if self.placed {
            // moved at the new look's width in one go: the old look's width
            // at the new corner can sit mostly on the next monitor, and
            // Windows would flip the window's scale there and back
            let w = if hud {
                (hud::STAGE_W * self.px()).ceil() as i32
            } else {
                (panel::width() * self.base_px()).ceil() as i32
            };
            let r = win32::window_rect(self.h(PANEL));
            let top = y - self.stage_pad.0;
            // nor the old look's height past this monitor's foot (monitors
            // stacked): the new look sizes itself on its first draw
            let foot = win32::monitor_of(self.h(PANEL)).1.bottom;
            let r = crate::win32::RECT {
                bottom: r.bottom.min(r.top + (foot - top).max(1)),
                ..r
            };
            win32::set_rect(
                self.h(PANEL),
                crate::win32::RECT {
                    left: x,
                    top,
                    right: x + w,
                    bottom: top + (r.bottom - r.top),
                },
            );
            self.sizes[PANEL] = (0, 0);
        }
        if !hud {
            // Panel view cancels the boot-in, and the quests' banners: one
            // would come back mid-way at the switch back
            self.boot_at = None;
            self.banner = None;
            self.banners.clear();
            self.banner_held = None;
            self.begun_wait.clear();
            self.set_visible(DONE, false);
            // the log's file names and branches go with the view
            self.log.reset();
            self.log_items.clear();
            self.set_visible(LOG, false);
            self.flat = None;
            self.set_visible(FLAT, false);
            win32::set_region(self.h(PANEL), None);
            self.regions[PANEL] = None;
            self.hud_timer.stop();
            // the dialog is the stage's: it ends with it (set_say cuts its box)
            self.talk = None;
            self.set_say(None);
            // the tile panel draws no character: its atlas decodes again
            // when Character view next draws it (Anim::mascot)
            self.anim.release();
        }
        if hud {
            // the rows that came meanwhile are no new chats
            self.seen_primed = false;
        }
        // the look picks the stack (stack_order): in Panel view, the bar goes
        // over a card or chip already up now, not at the fifth tick
        if self.placed && self.shown {
            self.stack();
        }
    }

    /// Just switched to Character view, at the stage's own scale
    /// (App::rescale): the stage, wider and taller than the panel, moved
    /// onto the panel's monitor's work area, and its place kept (save_at).
    /// A panel at the screen's bottom left put it off the screen, the
    /// character wholly under the screen's foot (2026-11-09).
    pub(super) fn stage_onto_screen(&mut self) {
        let (x, y) = self.pos[PANEL];
        let (w, h) = (
            (hud::STAGE_W * self.px()).ceil() as i32,
            (hud::STAGE_H * self.px()).ceil() as i32,
        );
        let work = super::rect_of(win32::monitor_of(self.h(PANEL)).0);
        let to = model::inside(x, y, w, h, work);
        if to != (x, y) {
            crate::selflog::line(&format!("ui: the stage moved onto the screen from {x},{y}"));
            self.pos[PANEL] = to;
            self.save_at();
            self.stage_to_pos();
        }
    }

    /// The stage's window moved to pos[PANEL] now, once placed: App::layout
    /// moves only a window whose place changed, so a pos changed outside it
    /// (rescale, stage_onto_screen) left the window behind, the bar, box
    /// and hover placed from pos off the character drawn till a drag.
    pub(super) fn stage_to_pos(&self) {
        if self.placed {
            let (x, y) = self.pos[PANEL];
            win32::move_window(self.h(PANEL), x, y - self.stage_pad.0);
        }
    }

    /// An EXP line's reset come: its badge plays the level-up, and the log
    /// says so, in either view.
    pub(super) fn levels_step(&mut self, now_ms: i64) {
        let now = bars::levels(&self.gauge_fx.levels, &self.snap, now_ms);
        let was = std::mem::replace(&mut self.gauge_fx.levels, now);
        if !self.shown {
            return;
        }
        for u in model::active_usage(&self.snap) {
            let p = model::s(u, "provider").trim().to_lowercase();
            let up = self.gauge_fx.levels.get(&p).is_some_and(|l| l.at == now_ms);
            if up && was.get(&p).is_some_and(|l| l.at != now_ms) {
                self.log.window(&p, crate::card::counts_five(u), now_ms);
            }
        }
    }

    /// The pickup log drawn at the lower left of `work`: when it next
    /// changes. Bent in Character view alone (App::bend).
    fn draw_log(&mut self, work: model::Rect, now_ms: i64) -> Option<i64> {
        let c = Colours::of(look::look("dark"), &self.anim.skin().manifest.colours);
        let lpx = f64::from(self.scenes[LOG].window().scale_factor());
        let log = picklog::draw(
            &picklog::In {
                log: &self.log,
                snap: &self.snap,
                face: self.face,
                ink: c.text,
                red: c.cut,
                now_ms,
                opacity: self.opacity(),
                scale: lpx,
                still: !self.motion,
                lines: picklog::room(work.h, lpx),
            },
            &self.m,
        );
        let (lw, lh) = picklog::size();
        let b = self.bend(
            LOG,
            log.prims,
            ((lw * lpx).ceil() as i32, (lh * lpx).ceil() as i32),
            picklog::corner(work, lpx),
            Some((work.y, work.bottom())),
            &|_, _| false,
        );
        self.size_px(LOG, b.size.0, b.size.1);
        let region: Vec<[f64; 4]> = log.region.iter().map(|r| b.rect(*r)).collect();
        self.region(LOG, &region);
        self.log_items = log.items.into_iter().map(|it| b.item(it)).collect();
        self.bent_at[LOG] = Some(b.origin);
        scene::show(&self.scenes[LOG], b.prims);
        log.wake
    }

    /// Panel view's part of the log: a new window's line, and nothing of the
    /// chats'. The panel's own picture is redrawn with it while it types.
    pub(super) fn panel_log(&mut self, now_ms: i64) {
        self.levels_step(now_ms);
        let live = self.log.live(now_ms, !self.motion);
        if !live && self.regions[LOG].as_ref().is_none_or(Vec::is_empty) {
            return;
        }
        let wake = self.draw_log(super::rect_of(self.work), now_ms);
        match wake {
            Some(t) => self.hud_timer.start(
                TimerMode::SingleShot,
                Duration::from_millis((t - now_ms).max(16) as u64),
                || with_app(|a| a.redraw()),
            ),
            None => self.hud_timer.stop(),
        }
    }

    /// The stage drawn anew (App::redraw for the HUD).
    pub(super) fn redraw_hud(&mut self, now_ms: i64) {
        // the gauges' bars: a usage ask just out makes them vanish and
        // come back, a share that moved plays its drop (bars.rs)
        let spin = self.spinning();
        if spin && !self.spun {
            self.gauge_fx.asked = Some(now_ms);
        }
        self.spun = spin;
        let bars_now = bars::after(&self.gauge_fx.bars, &self.snap, now_ms);
        // a 5 h window run out since: the flatline over the screen
        if let Some(k) = flatlined::ran_out(&self.gauge_fx.bars, &bars_now).first() {
            self.flat_start(k, now_ms);
        }
        self.gauge_fx.bars = bars_now;
        // a 5 h window that will not last, or will again: its bar's yellow
        self.gauge_fx.rush = bars::rushes(&self.gauge_fx.rush, &self.snap, now_ms);
        self.levels_step(now_ms);
        if self
            .flat
            .as_ref()
            .is_some_and(|f| flatlined::over(flatlined::shown_t(now_ms - f.at, !self.motion)))
        {
            self.flat = None;
        }
        let c = Colours::of(look::look("dark"), &self.anim.skin().manifest.colours);
        let mm = self.anim.mascot();
        let mouth = mouth_of(self.anim.skin());
        // Windows' setting read each redraw, so the loops follow it turned
        // off mid-run, not only at the next boot-in or glitch
        self.motion = win32::animations_on();
        // the startup loading chip: ends with the first snapshot in and its
        // least time out, and hands over to the boot-in
        let mut loading = None;
        // not run before the first show (App.loading_stamped)
        if let Some(s) = self.loading_at.filter(|_| self.loading_stamped) {
            if self.loaded_at.is_none() && !self.snap.is_null() {
                self.loaded_at = Some(now_ms);
            }
            let l = self.loaded_at.map(|l| l - s);
            if hud::loading(now_ms - s, l, !self.motion).is_some() {
                loading = Some((now_ms - s, l));
            } else {
                self.loading_at = None;
                self.boot_start();
            }
        }
        // the boot-in is over once its time is: the frame after is at rest;
        // under the chip the stage is held out (its first strengths)
        let boot = self.boot_at.map(|b| now_ms - b);
        let boot = if loading.is_some() { Some(0) } else { boot };
        if boot.is_some_and(|t| t >= hud::BOOT_MS) {
            self.boot_at = None;
        }
        let glitch = self.glitch_at.map(|g| now_ms - g);
        if glitch.is_some_and(|t| t >= hud::step_at(hud::GLITCH_STEPS)) {
            self.glitch_at = None;
        }
        // a new face's swap: the pack's own atlas where it ships one, which
        // App::swap_start decoded (Anim::swap) and which runs its own
        // length; else hud::SWAP's. A sheet that fails to decode leaves
        // the swap_len of a pack with none from here on.
        let swap = self.swap_at.map(|g| now_ms - g);
        let atlas_len = self.anim.swap_len();
        let swap_atlas = swap
            .filter(|&t| self.motion && atlas_len.is_some_and(|l| t < l))
            .and_then(|_| self.anim.swap());
        let swap_len = self
            .anim
            .swap_len()
            .unwrap_or(hud::step_at(hud::SWAP_STEPS));
        // the redraw that ends it draws the face at rest, not a swap's step
        let swap = swap.filter(|&t| t < swap_len);
        if swap.is_none() {
            self.swap_at = None;
            self.anim.swap_over();
        }
        // each chat new to the quest list since the last frame brings its
        // banner; not on the first frame from a snapshot, whose rows are the
        // list's start (card::signs_after's priming)
        if self.seen_primed {
            let new = card::arrivals(&self.quests_known, &self.snap);
            self.begun_wait.extend(new.into_iter().map(|k| (k, now_ms)));
        }
        // its banner once the AI has titled it, or its wait is up
        for (key, at) in std::mem::take(&mut self.begun_wait) {
            if card::titled(&self.snap, &key) || now_ms - at >= card::TITLE_WAIT {
                self.begun_start(&key, now_ms);
            } else {
                self.begun_wait.push((key, at));
            }
        }
        if !self.seen_primed {
            self.quests_known.clear();
        }
        self.quests_known.extend(card::quest_keys(&self.snap));
        self.banner_next(now_ms);
        let bg = self.banner.as_ref().map(|(kind, key, title, at)| {
            (
                *at,
                banner::Banner {
                    kind: *kind,
                    key: key.clone(),
                    title: title.clone(),
                    t: self.banner_held.unwrap_or(now_ms) - at,
                    still: !self.motion,
                },
            )
        });
        let inp = hud::StageIn {
            c: &c,
            now_ms,
            mascot: Some(&mm),
            mouth,
            moving: matches!(self.drag, Some(pointer::Drag::Move { .. })),
            still: !self.motion,
            boot,
            loading,
            glitch,
            swap,
            swap_atlas: swap_atlas.as_ref(),
            opacity: self.opacity(),
        };
        let st = hud::stage(&inp, &self.m);
        // primed by the first frame drawn from a snapshot: the rows the first
        // one brings are the list's start, not new
        self.quest_signs =
            card::signs_after(&self.quest_signs, &self.snap, now_ms, self.seen_primed);
        self.seen_primed = !self.snap.is_null();
        // the bar stands on the art's rect (hud_bar_target): a new rect, as
        // the first frame after a show brings, places it again
        let moved = self.stage_marks.2 != st.say_at;
        self.stage_marks = (st.mouth, st.marks_right, st.say_at);
        // the stage's next frame, or the banner's where that comes first: a
        // held one has none
        let done_wake = bg
            .as_ref()
            .filter(|_| self.banner_held.is_none())
            .and_then(|(at, b)| banner::wake(b.kind, b.t, b.still).map(|w| at + w))
            .into_iter()
            .chain(self.begun_wait.iter().map(|(_, at)| at + card::TITLE_WAIT))
            .min();
        let wake = st.wake;
        self.stage_flat = Some(st);
        self.put_stage(self.pos[PANEL]);
        if moved && self.shown {
            self.layout(self.pos[PANEL]);
        }
        // the gauge window, drawn with the stage: its bars' own motion
        let g = hud::gauges(
            &hud::GaugesIn {
                snap: &self.snap,
                c: &c,
                now_ms,
                wall: &clock::local_wall,
                opacity: self.opacity(),
                fx: &self.gauge_fx,
                scale: f64::from(self.scenes[GAUGE].window().scale_factor()),
                open: self.gauges_open,
            },
            &self.m,
        );
        let wake = wake.into_iter().chain(g.wake).min();
        // both bent by the visor, and held inside the work area
        let work = rect_of(self.work);
        let gpx = f64::from(self.scenes[GAUGE].window().scale_factor());
        let margin = (hud::GAUGE_MARGIN * gpx).round() as i32;
        let b = self.bend(
            GAUGE,
            self.bar_prims(&g.prims),
            ((g.w * gpx).ceil() as i32, (g.h * gpx).ceil() as i32),
            hud::gauge_corner(work, gpx),
            Some((
                work.y + (hud::GAUGE_TOP * gpx).round() as i32,
                work.bottom() - margin,
            )),
            &|_, _| false,
        );
        self.size_px(GAUGE, b.size.0, b.size.1);
        let region: Vec<[f64; 4]> = g.region.iter().map(|r| b.rect(*r)).collect();
        self.region(GAUGE, &region);
        self.gauge_drawn = !g.prims.is_empty();
        self.gauge_items = g.items.into_iter().map(|it| b.item(it)).collect();
        self.bent_at[GAUGE] = Some(b.origin);
        scene::show(&self.scenes[GAUGE], b.prims);
        // the quest window: the chats as the game's quests, drawn with the stage
        let qpx = f64::from(self.scenes[QUESTS].window().scale_factor());
        let cap_h = f64::from(rect_of(self.work).h) / qpx - hud::QUEST_TOP - hud::QUEST_MARGIN;
        // a new chat's open turns its row's mark: the wheel's step, which
        // App::frame draws the list anew for
        let spin = super::spin_step(self.ms());
        self.spin_drawn = self.quest_wheel().map(|_| spin);
        let list = if self.st.collapsed {
            card::quest_folded
        } else {
            card::quest_list
        };
        let quests = |a: &Self, cap_h: f64| {
            list(
                &card::QuestsIn {
                    snap: &a.snap,
                    now_ms,
                    opacity: a.opacity(),
                    scale: qpx,
                    cap_h,
                    signs: &a.quest_signs,
                    still: !a.motion,
                    new_at: a.quest_new_at.as_ref().map(|(k, sp)| (k.as_str(), *sp)),
                    opening: a.quest_wheel().map(|k| (k, super::spin_turn(spin))),
                },
                &a.m,
            )
        };
        let mut q = quests(self, cap_h);
        let margin = (hud::QUEST_MARGIN * qpx).round() as i32;
        // out from under the stage's marks, as its flat picture has them
        let mut size = ((q.w * qpx).ceil() as i32, (q.h * qpx).ceil() as i32);
        let mut corner = hud::quests_corner(work, size.0, qpx);
        let (top, foot) = hud::quests_clear(
            Rect::new(corner.0, corner.1, size.0, size.1),
            self.stage_marks_px(),
            work.bottom() - margin,
            margin,
        );
        if top != corner.1 || foot != work.bottom() - margin {
            q = quests(self, f64::from(foot - top) / qpx);
            size = ((q.w * qpx).ceil() as i32, (q.h * qpx).ceil() as i32);
            corner = (work.right() - size.0 - margin, top);
        }
        let flat_wake = self
            .flat
            .as_ref()
            .and_then(|f| flatlined::wake(now_ms - f.at, !self.motion).map(|w| f.at + w));
        let wake = wake
            .into_iter()
            .chain(q.wake)
            .chain(done_wake)
            .chain(flat_wake)
            .min();
        let b = self.bend(
            QUESTS,
            self.bar_prims(&q.prims),
            size,
            corner,
            Some((work.y + margin, work.bottom() - margin)),
            &|_, _| false,
        );
        self.size_px(QUESTS, b.size.0, b.size.1);
        // the window takes the pointer on its spots too: a foot zone is in no
        // row's region, and the hover finds the pointer by it
        let region: Vec<[f64; 4]> = q
            .region
            .iter()
            .chain(q.spots.iter().map(|sp| &sp.2))
            .map(|r| b.rect(*r))
            .collect();
        self.region(QUESTS, &region);
        self.quest_drawn = !region.is_empty();
        // as the items' rects, so a point on a bent row finds its spot
        self.quest_spots = q
            .spots
            .iter()
            .map(|(k, sp, r)| (k.clone(), *sp, b.moved(b.mid(*r))))
            .collect();
        self.quest_items = q.items.into_iter().map(|it| b.item(it)).collect();
        self.quest_titles = q
            .titles
            .into_iter()
            .map(|(k, r)| (k, b.moved(b.mid(r))))
            .collect();
        self.bent_at[QUESTS] = Some(b.origin);
        scene::show(&self.scenes[QUESTS], b.prims);
        // the quests' banner, a window of its own at the left edge
        let dpx = f64::from(self.scenes[DONE].window().scale_factor());
        let (prims, (dw, dh)) = match bg.as_ref() {
            Some((_, b)) => (
                banner::prims(&self.m, self.face, b, self.opacity(), dpx),
                banner::size(b.kind),
            ),
            None => (Vec::new(), banner::size(Kind::Done)),
        };
        let at = banner::corner(work, dpx);
        let b = self.bend(
            DONE,
            prims,
            ((dw * dpx).ceil() as i32, (dh * dpx).ceil() as i32),
            at,
            Some((work.y, work.bottom())),
            &|_, _| false,
        );
        self.size_px(DONE, b.size.0, b.size.1);
        self.bent_at[DONE] = Some(b.origin);
        scene::show(&self.scenes[DONE], b.prims);
        // the pickup log, a window of its own at the lower left; while a
        // scene is on, its made-up chats' lines alone
        if self.shown {
            let scene = self.cue.is_some();
            self.log.take(&self.snap, now_ms, !self.motion, &|key| {
                !scene || super::made_up(key)
            });
        } else {
            self.log.reset();
        }
        let log_wake = self.draw_log(work, now_ms);
        let wake = wake.into_iter().chain(log_wake).min();
        // the loading screen, a window of its own at the work area's bottom
        // centre (App::layout places it), unbent: off the character, so the
        // stage's region never cuts it
        let prims = loading
            .and_then(|(t, l)| {
                hud::loading(t, l, !self.motion).map(|k| {
                    hud::loading_screen(&self.m, &c, self.face, t, &k, !self.motion, self.opacity())
                })
            })
            .unwrap_or_default();
        let drawn = !prims.is_empty();
        self.size_units(LOAD, hud::LOAD_W, hud::LOAD_H);
        scene::show(&self.scenes[LOAD], prims);
        if drawn != self.load_drawn {
            self.load_drawn = drawn;
            if self.shown {
                self.layout(self.pos[PANEL]);
            }
        }
        // the flatline, the whole work area, unbent: it is no visor's
        let fpx = f64::from(self.scenes[FLAT].window().scale_factor());
        let prims = match self.flat.as_ref() {
            Some(f) => flatlined::prims(
                &self.m,
                self.face,
                &flatlined::Screen {
                    t: now_ms - f.at,
                    still: !self.motion,
                    info: &f.info,
                    lit: f
                        .hover
                        .unwrap_or_else(|| flatlined::lit_of(&self.auto_choice())),
                },
                f64::from(work.w) / fpx,
                f64::from(work.h) / fpx,
                1.0,
            ),
            None => Vec::new(),
        };
        self.size_px(FLAT, work.w, work.h);
        scene::show(&self.scenes[FLAT], prims);
        match wake {
            Some(t) => self.hud_timer.start(
                TimerMode::SingleShot,
                Duration::from_millis((t - now_ms).max(16) as u64),
                || with_app(|a| a.redraw()),
            ),
            None => self.hud_timer.stop(),
        }
        let content = self.say_content(now_ms);
        self.set_say(content);
    }

    /// The stage on the panel's window, bent by the visor for the corner
    /// `at` (screen pixels) it is to stand at: the character's art whole,
    /// the tags and the outline bent, the tags' items and the region with
    /// them, the window reaching past the stage's box for what the bend
    /// carried out of it (App.stage_pad). Not bent before the panel is
    /// placed, nor under the switch between looks. The tags' items stay in
    /// units from the stage's corner, as the panel's `pos` has it; the
    /// picture and its region are in the window's, which starts higher by
    /// the pad. The picture is bent for the corner it was drawn at: a drag
    /// moves the stage and bends it anew (App::layout).
    pub(super) fn put_stage(&mut self, at: (i32, i32)) {
        let Some(st) = self.stage_flat.take() else {
            return;
        };
        let px = f64::from(self.scenes[PANEL].window().scale_factor());
        let size = ((st.w * px).ceil() as i32, (st.h * px).ceil() as i32);
        let flat = !self.placed || self.fx.is_some();
        let prims = st.prims.clone();
        let b = if flat {
            Bent::flat(prims, size, at)
        } else {
            self.bend(PANEL, prims, size, at, None, &bend::art)
        };
        // the character's region comes first (hud::draw_stage): art, whole
        // and a swap frame's rect (Stage.reach), moved as the art is
        let region: Vec<[f64; 4]> = st
            .region
            .iter()
            .enumerate()
            .map(|(i, r)| if i == 0 { b.moved(*r) } else { b.rect(*r) })
            .chain(st.reach.map(|r| b.moved(r)))
            .collect();
        let items = st
            .items
            .iter()
            .cloned()
            .map(|mut it| {
                it.rect = b.mid(it.rect);
                it.tile = it.tile.map(|t| b.mid(t));
                it
            })
            .collect();
        // the mascot's prim may have pieces before it now
        let mascot = st.mascot.map(|i| b.at[i]);
        let (w, h, grow) = (st.w, st.h, b.grow);
        self.put_panel(b.prims, w, h, Some(&region), grow);
        self.built = Some(panel::Built {
            prims: Vec::new(),
            width: w,
            height: h,
            items,
            rows: 0,
            recent: 0,
            row_h: 0.0,
            recent_h: 0.0,
            line: 0.0,
            mascot,
            mascot_at: Some(st.character),
        });
        self.bent_at[PANEL] = (!flat).then_some(at);
        self.stage_flat = Some(st);
    }

    /// The panel's window as it stands: its corner and size, screen pixels,
    /// the stage's box and the pad above and below it.
    pub(super) fn panel_win(&self) -> ((i32, i32), (i32, i32)) {
        let (up, down) = self.stage_pad;
        let (x, y) = self.pos[PANEL];
        let (w, h) = self.sizes[PANEL];
        ((x, y - up), (w, h + up + down))
    }

    /// The stage's marks (its region: the character and the tags) as one
    /// box, screen pixels, flat at the stage's corner: the bend moves them
    /// a few pixels, which the quests' gap takes up (hud::quests_clear).
    fn stage_marks_px(&self) -> Option<Rect> {
        let st = self.stage_flat.as_ref()?;
        let px = f64::from(self.scenes[PANEL].window().scale_factor());
        let (sx, sy) = self.pos[PANEL];
        let [x0, y0, x1, y1] = st.region.iter().fold(
            [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
            |[a, b, c, d], [x, y, w, h]| [a.min(*x), b.min(*y), c.max(x + w), d.max(y + h)],
        );
        (x1 > x0 && y1 > y0).then(|| {
            let (l, t) = (sx + (x0 * px).floor() as i32, sy + (y0 * px).floor() as i32);
            Rect::new(
                l,
                t,
                sx + (x1 * px).ceil() as i32 - l,
                sy + (y1 * px).ceil() as i32 - t,
            )
        })
    }

    /// The panel's window sized for the stage's box `size` and the pad
    /// above and below it, set only when either changed; moved up to the
    /// pad when that did.
    fn size_stage(&mut self, size: (i32, i32), pad: (i32, i32)) {
        let (w, h) = (size.0.max(1), size.1.max(1));
        if self.sizes[PANEL] == (w, h) && self.stage_pad == pad {
            return;
        }
        let moved = self.stage_pad != pad;
        self.sizes[PANEL] = (w, h);
        self.stage_pad = pad;
        self.scenes[PANEL]
            .window()
            .set_size(slint::PhysicalSize::new(
                w as u32,
                (h + pad.0 + pad.1) as u32,
            ));
        if moved && self.started {
            let (x, y) = self.pos[PANEL];
            win32::move_window(self.h(PANEL), x, y - pad.0);
        }
    }

    /// The panel's window given what to draw: shown, sized, its region
    /// set - or, with the switch under way, kept as the switch's new look.
    /// `pad`: how far the window reaches above and below the box `w` by `h`.
    pub(super) fn put_panel(
        &mut self,
        prims: Vec<Prim>,
        w: f64,
        h: f64,
        region: Option<&[[f64; 4]]>,
        pad: (i32, i32),
    ) {
        if let Some(fx) = self.fx.as_mut() {
            let px = f64::from(self.scenes[PANEL].window().scale_factor());
            fx.new.0 = prims;
            // the flat picture stands at the stage's own corner, not the
            // union's (pos[PANEL] is that, meanwhile)
            fx.new.1 = fx.corner;
            fx.new.2 = ((w * px).ceil() as i32, (h * px).ceil() as i32);
            self.fx_step();
            return;
        }
        let sc = f64::from(self.scenes[PANEL].window().scale_factor());
        self.size_stage(((w * sc).ceil() as i32, (h * sc).ceil() as i32), pad);
        match region {
            Some(r) => self.region(PANEL, r),
            None if self.regions[PANEL].is_some() => {
                win32::set_region(self.h(PANEL), None);
                self.regions[PANEL] = None;
            }
            None => {}
        }
        self.last_prims = prims.clone();
        scene::show(&self.scenes[PANEL], prims);
    }

    /// What the box says now: a scene's box, else the talk's (dialog.rs),
    /// else the skin's line, else the host's said, else a permission request,
    /// else the ask.
    pub(super) fn say_content(&mut self, now: i64) -> Option<Content> {
        if let Some(c) = self.scene_content(now) {
            return Some(c);
        }
        if let Some(c) = self.talk_content() {
            return Some(c);
        }
        if let Some(v) = self.speech_view(now) {
            let sp = self.speech.as_ref();
            return Some(Content {
                key: format!("line:{}", self.said.as_ref().map_or("", |x| x.id.as_str())),
                label: v.voice,
                text: v.text,
                more: sp.is_some_and(|sp| sp.more()),
                warn: v.warn,
                ..Content::default()
            });
        }
        // a host's said and the ask are in the skin's voice too: the
        // character says everything, nothing is a STATUS line
        let voice = self.anim.skin().voice().to_string();
        if let Some(x) = self.said.as_ref().filter(|x| x.said.kind != "line") {
            let text = x.said.text.clone();
            let mark = brief::said_mark(&x.said.kind, &x.said.tone, &text);
            return Some(Content {
                key: format!("said:{}", x.id),
                label: voice,
                text,
                mark,
                warn: eq(&x.said.tone, "error"),
                ..Content::default()
            });
        }
        // a queued run stopped at a permission prompt, the more urgent: the
        // box says so and opens the Queue window, where alone it is answered
        let permit = model::permits(&self.snap)
            .into_iter()
            .map(|p| model::permit_notice(p, &clock::local_wall))
            .find(|n| !self.say.seen.contains(&s(n, "key")));
        if let Some(notice) = permit {
            return Some(Content {
                key: s(&notice, "key"),
                label: voice,
                text: s(&notice, "text").lines().next().unwrap_or("").to_string(),
                replies: vec![Reply {
                    id: "permit-see".into(),
                    label: "See it".into(),
                    primary: true,
                }],
                keys: s(&notice, "job"),
                speaker: s(&notice, "title"),
                ..Content::default()
            });
        }
        let Some(ask) = model::get(&self.snap, "header")
            .and_then(|h| model::get(h, "ask"))
            .filter(|a| model::n(a, "count") > 0)
        else {
            self.say.answered = None;
            return None;
        };
        let notice = model::ask_notice(ask, now, &clock::local_wall);
        let text = s(&notice, "text").lines().next().unwrap_or("").to_string();
        let keys: Vec<String> = model::list(&notice, "keys")
            .iter()
            .map(|k| clock::text(Some(k)))
            .collect();
        let key = format!("ask:{}", keys.join(","));
        if self.say.answered.as_ref() == Some(&key) {
            return None;
        }
        self.say.answered = None;
        let count = model::n(ask, "count");
        Some(Content {
            key,
            label: voice,
            text,
            replies: vec![
                Reply {
                    id: "ask-go".into(),
                    label: format!("Continue {count}"),
                    primary: true,
                },
                Reply {
                    id: "ask-leave".into(),
                    label: "Leave them".into(),
                    primary: false,
                },
            ],
            keys: keys.join(","),
            speaker: model::list(ask, "titles")
                .first()
                .map(|t| clock::text(Some(t)))
                .filter(|_| keys.len() == 1)
                .unwrap_or_default(),
            deadline: snapshot::ask_deadline(ask),
            ..Content::default()
        })
    }

    /// A scene's box (cue.rs): its name, its turn moved on to now, its
    /// replies - each say a new box by its count.
    fn scene_content(&mut self, now: i64) -> Option<Content> {
        let up = self.cue.as_mut()?.up.as_mut()?;
        let (text, more) = up.speech.as_mut().map_or((String::new(), false), |sp| {
            sp.settle(now);
            (sp.part().to_string(), sp.more())
        });
        Some(Content {
            key: format!("{}{}", cue::KEY, up.n),
            label: up.name.clone(),
            text,
            more,
            replies: up.replies.clone(),
            ..Content::default()
        })
    }

    /// The box given what it says now: a new one appears, a new turn
    /// is typed anew, none any more is cut at once.
    pub(super) fn set_say(&mut self, next: Option<Content>) {
        let now = ui::epoch_ms();
        let was = self.say.now.take();
        match (&was, &next) {
            (None, Some(_)) => self.say_new(now),
            (Some(o), Some(n)) if o.key != n.key => self.say_new(now),
            (Some(o), Some(n)) if o.text != n.text => self.say.turn = now,
            _ => {}
        }
        // the reply list come with this box's last turn, or come to it: its
        // rows wait for that turn to be said
        let listed =
            |c: &Option<Content>| c.as_ref().is_some_and(|c| !c.replies.is_empty() && !c.more);
        let same = matches!((&was, &next), (Some(o), Some(n)) if o.key == n.key);
        if !listed(&next) {
            self.say.list_at = None;
        } else if !(same && listed(&was)) {
            self.say.list_at = Some(now);
            self.say.list_wait = next
                .as_ref()
                .map_or(0, |c| hud::rows_wait_ms(c.text.chars().count()));
        }
        // a deadline new to the box starts its timer's step
        let deadline = next.as_ref().and_then(|c| c.deadline);
        self.say.timed = deadline.map(|d| match self.say.timed {
            Some((was, from)) if was == d => (d, from),
            _ => (d, now),
        });
        self.say.now = next;
        self.say_wake();
        if self.placed {
            self.layout(self.pos[PANEL]);
        }
    }

    /// A new box from `now`: its line and its first reply anew.
    fn say_new(&mut self, now: i64) {
        self.say.since = now;
        self.say.turn = now;
        self.say.sel = 0;
        self.say.away = false;
        self.say.switch = None;
    }

    /// The box's motion is its own, the game's look, whatever Windows'
    /// animations setting says (the user's call): `motion` gates the rest of
    /// the overlay, never this.
    fn motion_now(&self, now: i64) -> Motion {
        hud::appear(
            now - self.say.turn,
            now - self.rows_at().unwrap_or(self.say.since),
        )
    }

    /// When the box's reply list shows: once its last turn has been said,
    /// never with the line - pacing, not motion; none before that turn is
    /// up.
    fn rows_at(&self) -> Option<i64> {
        self.say.list_at.map(|at| at + self.say.list_wait)
    }

    /// A choice waits on the box up: its replies shown, none picked yet.
    pub(super) fn say_waits(&self, now: i64) -> bool {
        self.say.now.is_some() && self.rows_at().is_some_and(|at| now >= at)
    }

    /// The box's replies still waiting for its line to be said.
    pub(super) fn rows_pending(&self, now: i64) -> bool {
        self.say.now.is_some() && self.rows_at().is_some_and(|at| now < at)
    }

    /// The turn up is still being typed.
    fn typing(&self, now: i64) -> bool {
        self.say.now.as_ref().is_some_and(|c| {
            let total = c.text.chars().count();
            hud::typed_at(hud::step(now - self.say.turn), total) < total
        })
    }

    /// The turn up whole now, hurried by a click on the box.
    fn typed_now(&mut self, now: i64) {
        self.say.turn = now - hud::step_at(hud::TYPE_REST);
        self.say_wake();
        self.layout(self.pos[PANEL]);
    }

    /// The replies shown now, the line whole, hurried by a click on the box.
    fn rows_now(&mut self, now: i64) {
        self.say.turn = self.say.turn.min(now - hud::step_at(hud::TYPE_REST));
        self.say.list_at = Some(now);
        self.say.list_wait = 0;
        self.say_wake();
        self.layout(self.pos[PANEL]);
    }

    /// The say timer: a single shot to the replies' coming, the next step
    /// of the line's typing, the picker's appear, its switch or the reply
    /// timer's drain; else none. The box's own, whatever Windows' animations
    /// setting says.
    pub(super) fn say_wake(&mut self) {
        let now = ui::epoch_ms();
        let s = &self.say;
        // the replies come when the line is said
        let rows = self.rows_at().filter(|&at| now < at);
        let steps = [
            hud::next_step(s.turn, hud::TYPE_REST, now),
            self.rows_at()
                .filter(|&at| now >= at)
                .and_then(|at| hud::next_step(at, hud::HUB_REST, now)),
            s.switch
                .and_then(|(_, at)| hud::next_step(at, hud::SWITCH_STEPS, now)),
        ];
        let timer = s
            .timed
            .filter(|_| self.say_waits(now))
            .and_then(|(d, _)| hud::timer_wake(d, now, true));
        let next = steps
            .into_iter()
            .chain([rows, timer])
            .flatten()
            .min()
            .filter(|_| self.hud_shown && s.now.is_some());
        match next {
            Some(t) => self.say_timer.start(
                TimerMode::SingleShot,
                Duration::from_millis((t - now).max(1) as u64),
                || with_app(|a| a.say_frame()),
            ),
            None => self.say_timer.stop(),
        }
    }

    fn say_frame(&mut self) {
        let now = ui::epoch_ms();
        if self
            .say
            .switch
            .is_some_and(|(_, at)| hud::step(now - at) >= hud::SWITCH_STEPS)
        {
            self.say.switch = None;
        }
        self.layout(self.pos[PANEL]);
        self.say_wake();
    }

    /// The say window placed by the stage at `stage` (screen pixels):
    /// drawn and its place in `to`; false for none to show.
    pub(super) fn say_layout(&mut self, stage: Rect) -> Option<(i32, i32)> {
        let now = ui::epoch_ms();
        let motion = self.motion_now(now);
        let waits = self.say_waits(now);
        // a click on the box gives it the keyboard only while a choice waits,
        // or is on its way: the click that hurries the rows in gives it too
        win32::keys_on(waits || self.rows_pending(now));
        let content = self.say.now.clone()?;
        if content.blank() {
            return None;
        }
        let px = f64::from(self.scenes[SAY].window().scale_factor());
        let c = Colours::of(look::look("dark"), &self.anim.skin().manifest.colours);
        // the rows are withheld while the line is said (rows_at), the box
        // placed with their room from the start
        let picker = Picker {
            rows: if content.replies.is_empty() {
                content.room.clone()
            } else {
                content.replies.clone()
            },
            sel: content.lit.unwrap_or(self.say.sel),
            speaker: content.speaker.clone(),
            switch: self
                .say
                .switch
                .map(|(from, at)| (from, hud::step(now - at))),
            // a pick's lit row stays, whatever the mouse did
            away: self.say.away && content.lit.is_none(),
        };
        let inp = hud::SayIn {
            c: &c,
            face: self.face,
            label: content.label.clone(),
            status: content.status,
            text: content
                .mark
                .as_ref()
                .map_or_else(|| content.text.clone(), |(_, words)| words.clone()),
            mark: content.mark.as_ref().map(|(name, _)| *name),
            warn: content.warn,
            picker: waits.then_some(&picker),
            // the ask's timer while its choice waits: gone with a pick
            timer: self
                .say
                .timed
                .filter(|_| waits)
                .map(|(d, from)| hud::ask_timer(d, from, now)),
            motion,
            scale: px,
        };
        let laid = hud::say_laid(&inp, &self.m);
        let r = |v: f64| v * px;
        let (mouth, marks_right, [ax, ay, aw, ah]) = self.stage_marks;
        // the stage's marks, the mouth and the rect the box is placed in, as
        // a share of the stage's own pixels (the character size sets them,
        // the HUD size the box): the whole stage as it stands, or the
        // character's
        let (sw, sh) = (f64::from(stage.w), f64::from(stage.h));
        let mouth_px = (
            f64::from(stage.x) + sw * (mouth.0 / hud::STAGE_W),
            f64::from(stage.y) + sh * (mouth.1 / hud::STAGE_H),
        );
        let work = rect_of_f(self.work);
        // the plate with its replies and name, and where the visor's bend
        // (App::bend, after the placing) will put their top and foot
        let timed = self.say.timed.is_some();
        let reach = hud::say_reach(&laid, Some(&picker), timed, self.face, &self.m, px);
        let m = self.monitor;
        let visor = (self.hud_shown && m.right > m.left && m.bottom > m.top)
            .then(|| [m.left, m.top, m.right, m.bottom].map(f64::from));
        let bent = |(x, y): (f64, f64)| {
            let [_, t, _, h] = visor.map_or(reach, |mon| {
                visor::warp_rect(&visor::Visor::new(mon, (x, y), px), reach)
            });
            (y + r(t), y + r(t + h))
        };
        let ((bx, by), _) = hud::place_say_bent(
            [
                f64::from(stage.x) + sw * (ax / hud::STAGE_W),
                f64::from(stage.y) + sh * (ay / hud::STAGE_H),
                sw * (aw / hud::STAGE_W),
                sh * (ah / hud::STAGE_H),
            ],
            f64::from(stage.x) + sw * (marks_right / hud::STAGE_W),
            mouth_px,
            (r(laid.box_w), r(laid.box_h)),
            reach.map(r),
            work,
            px,
            &bent,
        );
        let say = hud::say(&inp, &laid, &self.m);
        if say.prims.is_empty() {
            return None;
        }
        // bent for the corner it is to stand at, and grown to hold the bend
        let origin = (
            (bx - say.box_at.0 * px).round() as i32,
            (by - say.box_at.1 * px).round() as i32,
        );
        let size = ((say.w * px).ceil() as i32, (say.h * px).ceil() as i32);
        let b = self.bend(SAY, say.prims, size, origin, None, &|_, _| false);
        self.size_px(SAY, b.size.0, b.size.1);
        let region: Vec<[f64; 4]> = say.region.iter().map(|r| b.rect(*r)).collect();
        self.region(SAY, &region);
        self.say.rows = say.rows.into_iter().map(|(k, r)| (k, b.rect(r))).collect();
        scene::show(&self.scenes[SAY], b.prims);
        Some(b.origin)
    }

    /// The say window's TouchAreas: a click on the box is the next turn,
    /// or its replies at once while they wait for the line; a reply
    /// hovered is selected, its plate wiped across; one clicked is picked
    /// (App::say_pick).
    pub(super) fn say_hit(&mut self, id: &str, kind: &str) {
        let reply = id
            .strip_prefix("reply:")
            .and_then(|i| i.parse::<usize>().ok());
        let now = ui::epoch_ms();
        match (kind, reply) {
            ("up", None) if id == "speech" && self.rows_pending(now) => self.rows_now(now),
            ("up", None) if id == "speech" && self.typing(now) => self.typed_now(now),
            ("up", None) if id == "speech" && self.say_is_talk() => self.talk_click(),
            ("up", None) if id == "speech" => self.speech_click(),
            // the bar goes with the mouse: the lit row left, none is lit
            ("leave", Some(i))
                if i == self.say.sel
                    && !self.say.away
                    && !self.talk_picking()
                    && self.say_waits(now) =>
            {
                self.say.away = true;
                self.say.switch = None;
                self.say_wake();
                self.layout(self.pos[PANEL]);
            }
            ("enter", Some(i)) if self.say.away && !self.talk_picking() => self.say_light(i),
            ("enter", Some(i)) => self.say_select(i),
            ("up", Some(i)) => self.say_pick(i),
            _ => {}
        }
    }

    /// A key on the box, its window given the keyboard by a click: 1-9 and
    /// the arrows select a reply, Enter picks it (hud::on_key).
    pub(super) fn say_key(&mut self, k: hud::Key) {
        if !self.say_waits(ui::epoch_ms()) || self.talk_picking() {
            return;
        }
        let rows = self.say.now.as_ref().map_or(0, |c| c.replies.len());
        let Some((i, pick)) = hud::on_key(rows, self.say.sel, k) else {
            return;
        };
        // with no row lit a key only lights one, Enter too
        if self.say.away {
            self.say_light(i);
            return;
        }
        self.say_select(i);
        if pick {
            self.say_pick(i);
        }
    }

    /// Reply `i` lit again after the mouse left: its plate wiped in, with
    /// no old one to wipe out.
    fn say_light(&mut self, i: usize) {
        self.say.away = false;
        self.say.sel = i;
        self.say.switch = Some((i, ui::epoch_ms()));
        self.say_wake();
        self.layout(self.pos[PANEL]);
    }

    /// Reply `i` selected, its plate wiped across from the one before.
    fn say_select(&mut self, i: usize) {
        if i == self.say.sel || self.talk_picking() {
            return;
        }
        self.say.switch = Some((self.say.sel, ui::epoch_ms()));
        self.say.sel = i;
        self.say_wake();
        self.layout(self.pos[PANEL]);
    }

    /// The box up is the talk's (dialog.rs).
    fn say_is_talk(&self) -> bool {
        self.say
            .now
            .as_ref()
            .is_some_and(|c| c.key.starts_with(dialog::KEY))
    }

    /// The box as a driven run's check reads it: its key, turn and replies.
    pub(super) fn say_drawn(&self) -> Value {
        let c = self.say.now.as_ref();
        json!({
            "key": c.map_or("", |c| c.key.as_str()),
            "text": c.map_or("", |c| c.text.as_str()),
            "replies": c.map_or(Vec::new(), |c| c.replies.iter().map(|r| r.label.clone()).collect()),
        })
    }

    /// Reply `i` picked: sent at once, as the chip's ask answers are, and
    /// the box cut at once (SayUp::cut). A scene's goes to its director as
    /// `scene <id>`, its box ended; the talk's (dialog.rs) is its own,
    /// sent to no one.
    pub(super) fn say_pick(&mut self, i: usize) {
        let Some(c) = self.say.now.clone() else {
            return;
        };
        let Some(r) = c.replies.get(i) else {
            return;
        };
        if c.key.starts_with(dialog::KEY) {
            self.talk_pick(r.id.parse().ok());
            return;
        }
        // See it answers nothing: it opens the Queue window at the job
        if r.id == "permit-see" && !c.key.starts_with(cue::KEY) {
            self.say.seen.insert(c.key.clone());
            self.say.cut();
            self.say_wake();
            self.queue_open(Some(&format!("job:{}", c.keys)));
            self.layout(self.pos[PANEL]);
            return;
        }
        if c.key.starts_with(cue::KEY) {
            self.cue_send(&r.id);
            if let Some(q) = self.cue.as_mut() {
                q.up = None;
            }
        } else if c.keys.is_empty() {
            self.cmd(&r.id);
        } else {
            self.cmd(&format!("{} {}", r.id, c.keys));
        }
        self.say.answered = Some(c.key.clone());
        self.say.cut();
        self.say_wake();
        self.layout(self.pos[PANEL]);
    }

    // ---- the switch between looks ------------------------------------------

    /// The cross-fade from the look drawn as `old` to the one drawn now,
    /// over one window, either way; the unmask's line offered at its end,
    /// or at once with no switch to run.
    pub(super) fn fx_start(
        &mut self,
        old: (Vec<Prim>, (i32, i32), (i32, i32)),
        minutes: Option<i64>,
    ) {
        if !self.shown {
            self.offer_unmask(minutes);
            return;
        }
        self.motion = win32::animations_on();
        let corner = self.pos[PANEL];
        let (wat, wsize) = self.panel_win();
        let new = (self.last_prims.clone(), wat, wsize);
        let (ox, oy, ow, oh) = (old.1.0, old.1.1, old.2.0, old.2.1);
        let (nx, ny, nw, nh) = (new.1.0, new.1.1, new.2.0, new.2.1);
        let (x, y) = (ox.min(nx), oy.min(ny));
        let at = Rect::new(x, y, (ox + ow).max(nx + nw) - x, (oy + oh).max(ny + nh) - y);
        self.fx = Some(Fx {
            minutes,
            old,
            new,
            corner,
            at,
        });
        win32::set_region(self.h(PANEL), None);
        self.regions[PANEL] = None;
        // the switch's window is the union, flat: no pad of its own
        self.stage_pad = (0, 0);
        self.size_px(PANEL, at.w, at.h);
        self.layout((at.x, at.y));
        self.fx_step();
        // the fade runs in the Scene on Slint's frame clock (fade.rs); this
        // timer only ends it, so its tick's jitter shows nowhere
        self.scenes[PANEL].invoke_fx_begin();
        self.fx_timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(fade::FADE_MS),
            || with_app(|a| a.fx_end()),
        );
    }

    /// Both looks drawn once, tagged for the Scene to fade: at the start,
    /// and again when a redraw changes the new one (App::put_panel).
    fn fx_step(&mut self) {
        let Some(fx) = self.fx.as_ref() else {
            return;
        };
        let px = f64::from(self.scenes[PANEL].window().scale_factor());
        let off = |at: (i32, i32)| {
            (
                f64::from(at.0 - fx.at.x) / px,
                f64::from(at.1 - fx.at.y) / px,
            )
        };
        let mut prims = fade::tagged(&fx.old.0, 1, off(fx.old.1));
        prims.extend(fade::tagged(&fx.new.0, 2, off(fx.new.1)));
        scene::show(&self.scenes[PANEL], prims);
    }

    fn fx_end(&mut self) {
        self.fx_timer.stop();
        self.scenes[PANEL].set_fx_on(false);
        let Some(fx) = self.fx.take() else { return };
        self.sizes[PANEL] = (0, 0);
        self.stage_pad = (0, 0);
        self.bent_at[PANEL] = None;
        self.layout(fx.corner);
        self.redraw();
        self.offer_unmask(fx.minutes);
    }

    /// The unmask's line, forced past the gates (muted, not said), its
    /// {minutes} the disguise's.
    pub(super) fn offer_unmask(&mut self, minutes: Option<i64>) {
        let Some(minutes) = minutes else { return };
        self.user_line(events::Ev {
            id: "unmask",
            count: 1,
            n: Some(minutes),
            minutes: Some(minutes),
            user: true,
            force: true,
            ..events::Ev::default()
        });
    }

    /// The switch under way: drags, hovers and redraws wait for it.
    pub(super) fn switching(&self) -> bool {
        self.fx.is_some()
    }

    /// The say window: shown while the box is.
    pub(super) fn say_shown(&self) -> bool {
        self.say.shown
    }

    pub(super) fn set_say_shown(&mut self, on: bool) {
        self.say.shown = on;
    }
}

fn rect_of_f(r: crate::win32::RECT) -> [f64; 4] {
    [
        f64::from(r.left),
        f64::from(r.top),
        f64::from(r.right - r.left),
        f64::from(r.bottom - r.top),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::KeyCode as K;

    /// The desk device's converter restates [mouth_of] (device/pack.rs).
    #[test]
    fn the_device_pack_has_this_mouth() {
        let mut sk = skin::Skin::default();
        for anchor in [[80, 128], [80, 79], [-3, 200]] {
            sk.manifest.mascot.anchor = anchor;
            assert_eq!(crate::device::pack::mouth(&sk), mouth_of(&sk), "{anchor:?}");
        }
    }

    /// The picker's keys by place: the top row's digits and the number
    /// pad's alike, the arrows up and down, both Enters; 0, the side
    /// arrows and letters are not its.
    #[test]
    fn the_picker_keys_by_place() {
        assert_eq!(key_of(K::Digit1), Some(hud::Key::Digit(1)));
        assert_eq!(key_of(K::Numpad9), Some(hud::Key::Digit(9)));
        assert_eq!(key_of(K::Digit5), key_of(K::Numpad5));
        assert_eq!(key_of(K::ArrowUp), Some(hud::Key::Up));
        assert_eq!(key_of(K::ArrowDown), Some(hud::Key::Down));
        assert_eq!(key_of(K::Enter), Some(hud::Key::Enter));
        assert_eq!(key_of(K::NumpadEnter), Some(hud::Key::Enter));
        for k in [
            K::Digit0,
            K::Numpad0,
            K::ArrowLeft,
            K::ArrowRight,
            K::KeyA,
            K::Escape,
        ] {
            assert_eq!(key_of(k), None, "{k:?}");
        }
    }

    /// A pick cuts the box at once: no echo, no fade, its switch gone.
    #[test]
    fn a_pick_cuts_the_box_at_once() {
        let asked = Content {
            key: "ask".into(),
            ..Content::default()
        };
        let mut say = SayUp {
            now: Some(asked.clone()),
            switch: Some((0, 1000)),
            ..SayUp::default()
        };
        assert_eq!(say.cut(), Some(asked));
        assert!(say.now.is_none() && say.switch.is_none());
        assert_eq!(say.cut(), None);
    }

    /// A redraw during the switch keeps the new look at the stage's own
    /// corner, not at the union window's (where `pos` stands meanwhile).
    #[test]
    fn a_redraw_in_the_switch_keeps_the_new_look_at_the_stages_corner() {
        let mut a = super::super::test_app("fx-redraw");
        a.pos[PANEL] = (10, 20);
        a.fx = Some(Fx {
            minutes: None,
            old: (Vec::new(), (10, 20), (50, 50)),
            new: (Vec::new(), (10, 20), (50, 50)),
            corner: (40, 70),
            at: Rect::new(10, 20, 80, 80),
        });
        a.put_panel(Vec::new(), 50.0, 50.0, None, (0, 0));
        assert_eq!(a.fx.as_ref().unwrap().new.1, (40, 70));
    }

    /// A view switch takes the side card with no fade, and its line's
    /// marker stays hidden through it, so it does not flash back.
    #[test]
    fn a_view_switch_takes_the_side_card_without_a_fade() {
        use super::super::{ASIDE, SaidSlot};
        let mut a = super::super::test_app("fx-aside");
        a.said = Some(SaidSlot {
            id: String::new(),
            said: crate::panel::Said {
                kind: "line".into(),
                tone: "dim".into(),
                text: "Hello.".into(),
                about: String::new(),
                word: "Voice".into(),
            },
            until: std::time::Instant::now() + std::time::Duration::from_secs(60),
        });
        a.speech = crate::speech::Speech::new("Hello.", crate::ui::epoch_ms(), 0);
        a.snap = serde_json::json!({ "config": { "panelLines": "on" } }).into();
        a.shown = true;
        a.st.disguise = Some(0);
        a.work = crate::win32::RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.rect = Rect::new(1700, 200, 136, 600);
        let mut to = a.pos;
        assert!(a.aside_layout(&mut to));
        a.fx = Some(Fx {
            minutes: None,
            old: (Vec::new(), (0, 0), (50, 50)),
            new: (Vec::new(), (0, 0), (50, 50)),
            corner: (0, 0),
            at: Rect::new(0, 0, 50, 50),
        });
        assert!(!a.aside_on() && a.aside_line());
        assert!(a.foot_said().is_none());
        assert!(!a.aside_layout(&mut to));
        assert!(a.aside.key.is_none() && a.aside.fade.is_none());
        assert!(!a.visible[ASIDE]);
    }

    /// A snooze, an archive and a delete reach the box as a mark and what is
    /// left, their words whole in `text`; one not done, and a skin's line,
    /// as words alone.
    #[test]
    fn a_said_reaches_the_box_as_its_mark() {
        let mut a = super::super::test_app("say-mark");
        let mut content = |kind: &str, tone: &str, text: &str| {
            a.said = Some(super::super::SaidSlot {
                id: "x".into(),
                said: panel::Said {
                    kind: kind.into(),
                    tone: tone.into(),
                    text: text.into(),
                    about: String::new(),
                    word: String::new(),
                },
                until: std::time::Instant::now() + Duration::from_secs(60),
            });
            let c = a.say_content(ui::epoch_ms()).unwrap();
            assert_eq!(c.text, text);
            c.mark
        };
        let some = |mark, words: &str| Some((mark, words.to_string()));
        assert_eq!(
            content("snooze", "dim", "snoozed 'T' until 14:05"),
            some("hold", "T \u{b7} 14:05")
        );
        assert_eq!(
            content("archive", "dim", "Archived \"T\"."),
            some("box", "T")
        );
        assert_eq!(content("delete", "dim", "Deleted \"T\"."), some("bin", "T"));
        assert_eq!(content("delete", "warn", "Deleted \"T\"."), None);
        assert_eq!(content("delete", "warn", "\"T\" is at work."), None);
    }

    const SCENE_SAY: &str = r#"say {"name":"Ada","text":"Ready when you are.","replies":[{"id":"go","label":"Go","primary":true},{"id":"wait","label":"Wait"}]}"#;

    fn scene_app(name: &str) -> App {
        let mut a = super::super::test_app(name);
        a.cue = Some(cue::Cues::new(a.data.join("scene.txt")));
        a
    }

    /// The director's picks, in scene-out beside the scene's file.
    fn sent(a: &App) -> Vec<String> {
        std::fs::read_to_string(a.data.join("scene-out"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split_once(' ').unwrap().1.to_string())
            .collect()
    }

    /// A scene's box goes over the skin's line and the ask - its name,
    /// words and replies - and a clear gives the box back to the line.
    #[test]
    fn a_scene_say_outranks_a_skin_line_and_the_ask() {
        let mut a = scene_app("scene-outranks");
        let now = ui::epoch_ms();
        a.snap =
            serde_json::json!({ "header": { "ask": { "count": 1, "keys": ["c:1"], "at": now } } })
                .into();
        let key = |a: &mut App| a.say_content(now).map(|c| c.key);
        assert_eq!(key(&mut a).as_deref(), Some("ask:c:1"));
        a.said = Some(super::super::SaidSlot {
            id: String::new(),
            said: panel::Said {
                kind: "line".into(),
                tone: "dim".into(),
                text: "Hello.".into(),
                about: String::new(),
                word: "Voice".into(),
            },
            until: std::time::Instant::now() + Duration::from_secs(60),
        });
        a.speech = crate::speech::Speech::new("Hello.", now, 0);
        assert_eq!(key(&mut a).as_deref(), Some("line:"));
        assert!(a.cue_line(SCENE_SAY, now));
        let c = a.say_content(now).unwrap();
        assert_eq!(
            (c.key.as_str(), c.label.as_str(), c.text.as_str(), c.status),
            ("scene:1", "Ada", "Ready when you are.", false)
        );
        assert_eq!(
            c.replies
                .iter()
                .map(|r| (r.id.as_str(), r.primary))
                .collect::<Vec<_>>(),
            [("go", true), ("wait", false)]
        );
        assert!(a.cue_line(SCENE_SAY, now));
        assert_eq!(key(&mut a).as_deref(), Some("scene:2"), "a new box");
        assert!(!a.cue_line("say {", now));
        assert_eq!(
            key(&mut a).as_deref(),
            Some("scene:2"),
            "a bad line skipped"
        );
        assert!(a.cue_line("clear", now));
        assert_eq!(key(&mut a).as_deref(), Some("line:"));
    }

    /// A permission request is said over the ask to continue. See it opens the
    /// Queue window at its job, and that request's box does not come back;
    /// another request's does.
    #[test]
    fn a_permission_request_goes_over_the_ask_until_see_it() {
        let mut a = super::super::test_app("say-permit");
        let now = ui::epoch_ms();
        let snap = |rid: &str| {
            serde_json::json!({ "header": {
                "ask": { "count": 1, "keys": ["c:1"], "at": now },
                "permit": [{ "job": "j1", "rid": rid, "seq": 12, "title": "Fix the login",
                    "tool": "Bash", "until": now + 600_000 }] } })
        };
        a.snap = snap("r1").into();
        let c = a.say_content(now).unwrap();
        assert_eq!(
            (c.key.as_str(), c.text.as_str(), c.speaker.as_str()),
            ("permit:j1:r1", "#12 asks: Bash", "Fix the login")
        );
        assert_eq!(
            c.replies
                .iter()
                .map(|r| (r.id.as_str(), r.label.as_str()))
                .collect::<Vec<_>>(),
            [("permit-see", "See it")]
        );
        a.set_say(Some(c));
        a.say_pick(0);
        let verbs: Vec<String> = std::fs::read_to_string(a.data.join("overlay-cmd"))
            .unwrap()
            .lines()
            .map(|l| l.split_once(' ').unwrap().1.to_string())
            .collect();
        assert_eq!(verbs, ["queue-show job:j1"]);
        let key = |a: &mut App| a.say_content(now).map(|c| c.key);
        assert_eq!(key(&mut a).as_deref(), Some("ask:c:1"), "the ask under it");
        a.snap = snap("r2").into();
        assert_eq!(key(&mut a).as_deref(), Some("permit:j1:r2"), "a new one");
    }

    /// A pick of a scene's reply writes `scene <id>` to scene-out, never
    /// overlay-cmd, and ends the box; a click on a box with no reply pages its turns, then
    /// writes `scene click` and leaves the box up.
    #[test]
    fn a_scene_pick_writes_scene_and_its_id() {
        let mut a = scene_app("scene-pick");
        let now = ui::epoch_ms();
        assert!(a.cue_line(SCENE_SAY, now));
        let c = a.say_content(now);
        a.set_say(c);
        a.say_pick(1);
        assert_eq!(sent(&a), ["scene wait"]);
        assert!(!a.data.join("overlay-cmd").exists(), "not the host's");
        assert!(a.say.now.is_none());
        assert!(a.cue.as_ref().unwrap().up.is_none());
        assert!(a.say_content(now).is_none());
        assert!(a.cue_line(r#"say {"text":"One.\nTwo."}"#, now));
        assert!(a.cue_click());
        assert_eq!(sent(&a).len(), 1, "the next turn, nothing sent");
        assert_eq!(a.say_content(now).unwrap().text, "Two.");
        assert!(a.cue_click());
        assert_eq!(sent(&a), ["scene wait", "scene click"]);
        assert!(a.say_content(now).is_some(), "still up");
        a.cue = None;
        assert!(!a.cue_click(), "no scene: the line's click");
    }

    /// A scene's box with its two replies up, shown and long since come.
    fn rows_app(name: &str) -> App {
        let mut a = scene_app(name);
        a.hud_shown = true;
        let now = ui::epoch_ms();
        assert!(a.cue_line(SCENE_SAY, now));
        let c = a.say_content(now);
        a.set_say(c);
        a.say.list_at = Some(now - 10_000);
        a.say.list_wait = 0;
        assert!(a.say_waits(now));
        a
    }

    /// Low on the screen and by its right edge, a box with four replies has
    /// every one on the work area once they come, visor bend and all, and
    /// its plate stands where it did while the line was said.
    #[test]
    fn the_box_keeps_room_for_its_replies() {
        use slint::Model;
        let mut a = super::super::test_app("say-foot");
        a.shown = true;
        a.hud_shown = true;
        a.placed = true;
        a.st.disguise = None;
        a.st.collapsed = false;
        let screen = |bottom| crate::win32::RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom,
        };
        (a.monitor, a.work) = (screen(1080), screen(1040));
        let now = ui::epoch_ms();
        let replies = (0..4)
            .map(|i| Reply {
                id: format!("r{i}"),
                label: format!("Still got eddies to burn, number {i}?"),
                primary: i == 0,
            })
            .collect();
        for (sx, sy) in [(700, 760), (1650, 760), (1650, 100)] {
            a.pos[PANEL] = (sx, sy);
            a.redraw_hud(now);
            a.set_say(Some(Content {
                key: format!("line:{sx}.{sy}"),
                label: "Mira".into(),
                text: "Well?".into(),
                replies: Vec::clone(&replies),
                speaker: "Draw the map".into(),
                ..Content::default()
            }));
            let r = Rect::new(sx, sy, a.sizes[PANEL].0, a.sizes[PANEL].1);
            // the plate on the screen: its click target's corner
            let plate = |a: &App, at: (i32, i32)| {
                let p = a.scenes[SAY].get_prims();
                let p = p.iter().find(|p| p.id.as_str() == "speech").unwrap();
                let px = a.scenes[SAY].window().scale_factor();
                (at.0 as f32 + p.x * px, at.1 as f32 + p.y * px)
            };
            (a.say.list_at, a.say.list_wait) = (Some(now + 600_000), 0);
            let at = a.say_layout(r).expect("the box shows");
            assert!(a.say.rows.is_empty());
            let before = plate(&a, at);
            // an earlier turn of a talk, its replies only to come
            let full = a.say.now.clone().unwrap();
            let early = Content {
                replies: Vec::new(),
                room: Vec::clone(&replies),
                ..full.clone()
            };
            a.say.now = Some(early);
            let at = a.say_layout(r).expect("the box shows");
            assert_eq!(plate(&a, at), before, "{sx} {sy}");
            a.say.now = Some(full);
            (a.say.list_at, a.say.list_wait) = (Some(now - 10_000), 0);
            let at = a.say_layout(r).expect("the box shows");
            let after = plate(&a, at);
            assert!(
                (before.0 - after.0).abs() <= 1.0 && (before.1 - after.1).abs() <= 1.0,
                "{sx} {sy}: {before:?} {after:?}"
            );
            assert_eq!(a.say.rows.len(), 4);
            let px = f64::from(a.scenes[SAY].window().scale_factor());
            for (id, [x, y, w, h]) in &a.say.rows {
                let (l, t) = (f64::from(at.0) + x * px, f64::from(at.1) + y * px);
                assert!(
                    l >= -1.0 && l + w * px <= 1921.0 && t >= 0.0 && t + h * px <= 1041.0,
                    "{sx} {sy} {id}: {l} {t} {w} {h}"
                );
            }
        }
    }

    /// The box animates whatever Windows' animations say: its entrance
    /// is not the still look just after the rows come, its wake is set, and
    /// a hover wipes (the user's call; App::motion is the rest of the
    /// overlay's).
    #[test]
    fn the_box_moves_with_windows_animations_off() {
        let mut a = rows_app("say-motion-off");
        a.motion = false;
        let now = ui::epoch_ms();
        a.say.list_at = Some(now);
        a.say.list_wait = 0;
        a.say.turn = now;
        assert_ne!(a.motion_now(now), Motion::STILL);
        assert_eq!(a.motion_now(now).hub, 0);
        assert_eq!(a.motion_now(now + 10_000), Motion::STILL);
        a.say_wake();
        assert!(a.say_timer.running(), "the entrance's next step");
        a.say_hit("reply:1", "enter");
        assert!(a.say.sel == 1 && matches!(a.say.switch, Some((0, _))));
    }

    /// A click on a box still being typed shows all of it, and its replies;
    /// it does not turn the page or dismiss the line.
    #[test]
    fn a_click_on_a_box_being_typed_makes_it_whole() {
        let mut a = rows_app("say-typing");
        let now = ui::epoch_ms();
        a.say.turn = now;
        a.say.list_at = None;
        assert!(a.typing(now) && !a.rows_pending(now));
        let key = a.say.now.as_ref().map(|c| c.key.clone());
        a.say_hit("speech", "up");
        let now = ui::epoch_ms();
        assert!(!a.typing(now));
        assert_eq!(a.motion_now(now).line, hud::TYPE_REST);
        assert_eq!(a.say.now.as_ref().map(|c| c.key.clone()), key);
        // with replies on their way, one click brings both
        a.say.turn = now;
        a.say.list_at = Some(now);
        a.say.list_wait = 5_000;
        a.say_hit("speech", "up");
        let now = ui::epoch_ms();
        assert!(!a.typing(now) && a.say_waits(now));
    }

    /// The bar goes with the mouse: leaving the lit row lights none, entering
    /// a row lights it with a wipe in, leaving another does nothing, a key
    /// only lights (Enter too), and a click still picks.
    #[test]
    fn the_bar_goes_with_the_mouse() {
        let mut a = rows_app("say-away");
        a.say_hit("reply:1", "leave");
        assert!(!a.say.away, "an unlit row's leave is nothing");
        a.say_hit("reply:0", "leave");
        assert!(a.say.away && a.say.switch.is_none() && a.say.sel == 0);
        a.say_hit("reply:1", "enter");
        assert!(!a.say.away && a.say.sel == 1);
        assert!(
            matches!(a.say.switch, Some((1, _))),
            "a wipe in, no old row"
        );
        // a key lights the row it gives; Enter never picks with none lit
        a.say_hit("reply:1", "leave");
        assert!(a.say.away);
        a.say_key(hud::Key::Digit(1));
        assert!(!a.say.away && a.say.sel == 0 && a.say.switch.is_some());
        a.say_hit("reply:0", "leave");
        a.say_key(hud::Key::Enter);
        assert!(!a.say.away && a.say.sel == 0);
        assert!(
            a.say.now.is_some() && sent(&a).is_empty(),
            "lit, not picked"
        );
        a.say_key(hud::Key::Enter);
        assert_eq!(sent(&a), ["scene go"]);
        // a click picks with none lit
        let mut a = rows_app("say-away-click");
        a.say_hit("reply:0", "leave");
        a.say_hit("reply:1", "up");
        assert_eq!(sent(&a), ["scene wait"]);
    }

    /// The scene's file is taken whole and gone, its taken copy too: a BOM
    /// dropped, a bad line skipped and the rest run; a file not UTF-8 is
    /// skipped lines, not a file left. The drive's `say-pick 0` then
    /// picks the box's first reply as a click would.
    #[test]
    fn a_scene_file_is_taken_and_a_drive_pick_answers_it() {
        let mut a = scene_app("scene-file");
        let file = a.data.join("scene.txt");
        let taken = a.data.join(format!("scene.txt.{}", std::process::id()));
        std::fs::write(&file, format!("\u{feff}mood angry\nsay {{\n{SCENE_SAY}\n")).unwrap();
        a.cue_poll();
        assert!(!file.exists() && !taken.exists());
        let q = a.cue.as_ref().unwrap();
        assert_eq!(q.up.as_ref().map(|u| u.n), Some(1));
        assert_eq!(q.held(ui::epoch_ms()), Some(crate::skin::Mood::Angry));
        let utf16: Vec<u8> = "\u{feff}clear\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        std::fs::write(&file, utf16).unwrap();
        a.cue_poll();
        assert!(!file.exists() && !taken.exists());
        assert!(a.cue.as_ref().unwrap().up.is_some(), "not read as a clear");
        // a test's redraw draws nothing: the box put up as App::redraw_hud
        // puts it
        let c = a.say_content(ui::epoch_ms());
        a.set_say(c);
        let drive = a.data.join("drive");
        std::fs::write(&drive, "say-pick 0\n").unwrap();
        a.drive = Some(drive.clone());
        a.drive_poll();
        assert!(!drive.exists());
        assert_eq!(sent(&a), ["scene go"]);
        assert!(a.cue.as_ref().unwrap().up.is_none());
    }

    /// Demo mode on the live overlay: with no CHATQ_PANEL_SCENE, no
    /// scene until a `<data>/scene-in` comes; it then puts its box up over
    /// the ask, and `end` turns the scene off, the ask's box back.
    #[test]
    fn a_live_scene_starts_at_scene_in_and_ends_on_end() {
        let mut a = super::super::test_app("scene-live");
        let now = ui::epoch_ms();
        a.snap =
            serde_json::json!({ "header": { "ask": { "count": 1, "keys": ["c:1"], "at": now } } })
                .into();
        a.cue_poll();
        assert!(a.cue.is_none(), "no file, no scene");
        let file = a.data.join("scene-in");
        std::fs::write(&file, format!("{SCENE_SAY}\n")).unwrap();
        a.cue_poll();
        assert!(!file.exists() && a.cue.is_some());
        let key = |a: &mut App| a.say_content(ui::epoch_ms()).map(|c| c.key);
        assert_eq!(key(&mut a).as_deref(), Some("scene:1"));
        std::fs::write(&file, "end\n").unwrap();
        a.cue_poll();
        assert!(!file.exists() && a.cue.is_none());
        assert_eq!(key(&mut a).as_deref(), Some("ask:c:1"));
    }
    /// Folded in Character view, the stage, the gauges and their window stay
    /// and only the quest list folds, to titles with no row to find. The same
    /// flag is Panel view's strip, through a switch and back; unfolding boots
    /// nothing in.
    #[test]
    fn a_fold_folds_the_quest_list_alone() {
        let mut a = super::super::test_app("fold-quests");
        a.shown = true;
        a.hud_shown = true;
        a.placed = true;
        a.st.disguise = None;
        a.st.collapsed = false;
        let screen = |bottom| crate::win32::RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom,
        };
        (a.monitor, a.work) = (screen(1080), screen(1040));
        a.pos[PANEL] = (700, 400);
        let chat = |key: &str, status: &str, cwd: &str| {
            json!({ "key": key, "kind": "session", "provider": "claude", "status": status,
                "cwd": cwd, "title": key })
        };
        let usage = json!([{ "provider": "claude", "status": "2m ago", "windows": [
            { "label": "5h", "percent": 30, "severity": "normal" }] }]);
        a.snap = json!({ "schema": 1, "header": { "usage": usage }, "rows": [
            chat("a", "idle", "C:/w/atlas"),
            chat("b", "busy", "C:/w/forge"),
            chat("c", "waiting", "C:/w/forge"),
        ] })
        .into();
        // App::redraw draws nothing before a run has started: the HUD by hand
        let draw = |a: &mut App| a.redraw_hud(crate::ui::epoch_ms());
        draw(&mut a);
        assert_eq!(a.quest_items.len(), 3);
        assert!(!a.quest_spots.is_empty());

        let folded = |a: &App| {
            assert!(a.hud_on() && !a.strip() && a.hud_shown);
            assert!(a.quest_items.is_empty() && a.quest_spots.is_empty());
            assert!(a.quest_titles.len() == 1 && a.quest_drawn);
            assert!(a.gauge_drawn && !a.gauge_items.is_empty());
            assert!(a.entries().iter().all(|e| !e.quest));
        };
        a.set_collapsed(true);
        draw(&mut a);
        folded(&a);
        // Panel view while folded: the strip, and back to the folded list
        a.placed = false;
        a.st.disguise = Some(0);
        a.switch_look(false);
        assert!(a.strip() && !a.hud_on() && !a.hud_shown);
        a.st.disguise = None;
        a.switch_look(true);
        draw(&mut a);
        folded(&a);
        // unfolding, the character never left: no boot-in, animations on
        a.boot_at = None;
        a.motion = true;
        a.set_collapsed(false);
        draw(&mut a);
        assert!(a.boot_at.is_none());
        assert_eq!(a.quest_items.len(), 3);
    }
}
