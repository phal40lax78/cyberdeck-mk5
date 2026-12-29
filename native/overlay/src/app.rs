// The panel (native/SPEC.md 8): the WPF overlay's five windows in
// Slint - the panel, the edges its top and foot are dragged by, the bar of
// buttons, the open chip and the hover card - drawn
// from the headless host's data/overlay.json, as `chatq-overlay.exe <data
// folder> --since <ms>`, which the PowerShell Start-ChatOverlayUi
// started. What is the host's - an open's end, a delete, an answer, a
// setting, the queue's column - goes back as a verb in data/overlay-cmd
// (App::cmd);
// what the WPF panel did itself - hide, fold, its place - it does and
// keeps in overlay-state.json as that panel did. A setting moved shows at
// once, held until the snapshot's config has it (Held). The tray icon, its
// balloons and hotkeys are trayicon.rs's, the menu's windows popup.rs's;
// the pointer's every move is pointer.rs's, the chip's open opening.rs's;
// ui.rs holds the snapshot.
//
// As the WPF overlay's Invoke-ChatOverlayTick and Invoke-ChatOverlayVerb did it:
// - a tick a second, 30 ms past it: the snapshot read, the host's commands
//   since its first panel started (--since) acted on once, its saids put on the
//   panel and its balloons in the tray one at a time; the panel drawn for
//   its clocks; a full screen, the open's end;
//   every fifth tick the windows topmost again, the screens looked at and
//   the theme 'system' read again;
// - each new snapshot read for the skin's line events (events.rs), and
//   each tick the line picker's next line, if any, on the said slot in the
//   skin's voice (pick.rs; App::lines_taken, App::lines_tick) - opened
//   out, turn by turn in its speech box (speech.rs; App::speech_step) - with
//   the clock's and the user's own: morning, late, back (App::clock_lines),
//   a poke on the mascot and a drag of the panel (pointer.rs);
// - overlay-ui.json every 2 s, or at once on a change: what it has seen,
//   whether something is under way, where the panel is (rect), and where the
//   queue's column goes beside it (queueAt, app/dock.rs);
// - under CHATQ_PANEL_DRIVE=<file> a test's lines (drive) stand in for the
//   pointer, the tray, the hotkeys and a full screen, and overlay-ui.json
//   says what is drawn; nothing then reads or moves the real pointer's
//   buttons, or looks for a real full screen;
// - under CHATQ_PANEL_SCENE=<file>, or from a <data>/scene-in to its `end`
//   (Demo mode on the live overlay), a director's lines (cue.rs) put its own
//   box up over every other - its name, words and replies, a pick sent
//   back as `scene <id>` - and hold the character's mood; the skin's, the
//   clock's and the user's lines are off, the pointer, the tray and the
//   hotkeys still the real ones.
// Every window's region and size is set only when it changed; nothing here
// moves the pointer, sends input or takes the foreground - an open's raise
// is open.rs's, at the user's click, and the menu's popup.rs's, at the
// click that opens it.

mod bend;
mod choice;
mod compose;
mod cue;
pub(crate) mod demo;
pub(crate) mod demorun;
mod dialog;
mod dock;
mod next;
mod opening;
mod permits;
mod pointer;
mod popup;
mod stage;
mod tasks;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{ComponentHandle, TimerMode};

use crate::cmdline;
use crate::controls;
use crate::look::Look;
use crate::model::{self, Rect, eq, get, n, s};
use crate::prefs::{self, Key, Val};
use crate::scene::{self, Measurer, Prim, Scene};
use crate::snapshot::Event;
use crate::win32::{HWND, RECT};
use crate::{
    anim, art, aside, banner, card, chip, clock, events, fade, flatlined, hud, look, menu, mood,
    notes, panel, pick, picklog, selflog, skin, speech, talk, tooltip, trayicon, ui, vstheme,
    win32,
};

const PANEL: usize = 0;
const EDGES: usize = 1;
const BAR: usize = 2;
const CHIP: usize = 3;
const CARD: usize = 4;
/// the hover card drawn this much over its window's scale: text, padding
/// and width alike (App::want_scale)
const CARD_ZOOM: f64 = 1.25;
/// the HUD's speech box, floating by the stage (stage.rs)
const SAY: usize = 5;
/// Character view's gauge window, fixed at the work area's top left
const GAUGE: usize = 6;
/// Character view's quest window, fixed at the work area's right edge
const QUESTS: usize = 7;
/// Character view's quest-done banner, at the work area's left edge
/// (banner.rs); click-through
const DONE: usize = 8;
/// Character view's flatline over the whole work area (flatlined.rs): a
/// 5 h window run out; its menu takes the pointer
const FLAT: usize = 9;
/// Character view's startup loading screen (hud::loading_screen), at the
/// work area's bottom centre; click-through
const LOAD: usize = 10;
/// the skin's line beside the panel, in Panel view, folded or not (aside.rs)
const ASIDE: usize = 11;
/// the notes' strip above the panel, in Panel view (notes.rs): its lines
/// alone take the pointer
const NOTES: usize = 12;
/// Character view's pickup log, at the work area's lower left (picklog.rs);
/// click-through
const LOG: usize = 13;
/// the menu's levels, the top first (popup.rs, menu::LEVELS)
const MENU: usize = 14;
const COUNT: usize = MENU + menu::LEVELS;
const NAMES: [&str; COUNT] = [
    "panel", "edges", "controls", "chip", "card", "say", "gauge", "quests", "done", "flat",
    "loading", "aside", "notes", "log", "menu", "menu-sub",
];
/// Where a window waits, made and hidden, until it is placed.
const OFF: i32 = -32000;
/// A row deleted here stays off the list until the host's snapshot drops
/// it, or this long: its delete is a PowerShell step that may wait behind
/// others, and one the host kept comes back after it (STEP_MAX is 30 s).
const DROP_HOLD: Duration = Duration::from_secs(45);
/// The longest the side card (aside.rs) shows one line, ms: a line held
/// for its chat (pick.rs's HELD_MS) leaves the card after it and stays on
/// the slot, as the panel's marker, until its chat moves on.
const CARD_MS: i64 = 30_000;
/// An opacity or rows step at rest this long, no button held, is sent
/// (Update-ChatOverlayHover).
const REST: Duration = Duration::from_millis(700);
/// App::hover's pace: its whole poll this often, and the pointer alone
/// this often while it is near Character view's gauges, quests or the
/// card (App::hover_pace), so a rest there is seen sooner
const HOVER_SLOW: Duration = Duration::from_millis(120);
const HOVER_FAST: Duration = Duration::from_millis(30);
/// The line picker's own file in the data folder, apart from
/// overlay-state.json (pick::State).
const LINES_STATE: &str = "skin-state.json";
/// A screen change heard: re-placed once quiet this long, looked at again
/// until every window has its new scale, or this long has gone.
const SETTLE: Duration = Duration::from_millis(500);
const GIVE_UP: Duration = Duration::from_secs(15);
/// The HUD sizes the Settings window offers, %: 150 is the game's (hud::CHAR_BOX).
pub(crate) const HUD_SIZES: [i64; 4] = [50, 100, 150, 200];
/// The card's model asked for again this often while it shows.
const CARD_AGAIN: Duration = Duration::from_secs(2);
/// An ask for earlier messages goes unanswered after this long: failed, and
/// the wheel asks again (CardUp::more_at).
const OLDER_WAIT: Duration = Duration::from_secs(20);
/// One wheel flick must not both reach the talk's top and ask for the
/// messages before it: the ask waits this long after a wheel event that
/// moved the talk.
const OLDER_GAP: Duration = Duration::from_millis(150);
/// One pulse of the gauges while a usage ask is out, ms.
const PULSE_MS: i64 = 900;
/// Character view's card slides in from the left over this long, ms, and
/// from this far, units.
pub const SLIDE_MS: i64 = 150;
const SLIDE_DX: f64 = 12.0;

/// How far in the card's slide is `now`, 0 to 1: whole with no start (the
/// animations off) or once SLIDE_MS is up.
fn slide(since: Option<i64>, now: i64) -> f64 {
    since.map_or(1.0, |at| {
        ((now - at) as f64 / SLIDE_MS as f64).clamp(0.0, 1.0)
    })
}
/// The chord that switches between Panel view and Character view (the
/// disguise on and off): fixed, held from the start (App::start).
pub(crate) const DISGUISE_KEY: &str = "Ctrl+Alt+Shift+D";

/// Built with the `panel-only` feature (Cargo.toml): Panel view alone.
/// The state reads as disguised (read_place), `disguise` and `skin` do
/// nothing (App::act), the Skin menu's picks nothing (App::menu_pick), and
/// the menu shows neither view nor the Skin menu (trayicon::menu_spec).
pub(crate) const PANEL_ONLY: bool = cfg!(feature = "panel-only");

/// The card's face and its window (App::card_target): size and corner in
/// screen pixels, and when it next needs drawing, epoch ms.
struct CardAt {
    prims: Vec<Prim>,
    size: (i32, i32),
    at: (i32, i32),
    wake: Option<i64>,
    /// how far its talk scrolls back, units (card::Talk); 0 for none
    talk_max: f64,
    /// the scroll that shows a tall choice's top (card::Card::talk_opens)
    talk_opens: f64,
}

impl CardAt {
    /// Its face done: the card's own hit over it, the chip's and replies'
    /// hits moved last (card::folds_last), then Character view's keys
    /// `keys_dx` across, over all.
    fn close(mut self, hit: Prim, keys: Option<(Vec<Prim>, f64)>, keys_dx: f64) -> CardAt {
        self.prims.push(hit);
        card::folds_last(&mut self.prims);
        if let Some((kp, _)) = keys {
            self.prims.extend(fade::layer(&kp, 1.0, (keys_dx, 0.0)));
        }
        self
    }
}

static NULL: Value = Value::Null;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// `f` on the panel's state: now, or - when a callback comes from inside
/// one of the state's own calls into Slint or Windows, which hold it - as
/// soon as that call is done. Each call is timed by where it was made
/// (uitime.rs), into the panel's log.
#[track_caller]
pub(crate) fn with_app(f: impl FnOnce(&mut App) + 'static) {
    with_app_from(std::panic::Location::caller(), f);
}

fn with_app_from(at: &'static std::panic::Location<'static>, f: impl FnOnce(&mut App) + 'static) {
    let f = APP.with(|a| match a.try_borrow_mut() {
        Ok(mut g) => {
            if let Some(app) = g.as_mut() {
                let start = Instant::now();
                let cpu0 = crate::uitime::cpu_now();
                f(app);
                crate::uitime::record(at, start, cpu0);
            }
            None
        }
        Err(_) => Some(f),
    });
    if let Some(f) = f {
        slint::Timer::single_shot(Duration::ZERO, move || with_app_from(at, f));
    }
}

/// A key of a row a scene made up (Demo mode's `demo:` keys): not the host's.
pub(crate) fn made_up(word: &str) -> bool {
    word.get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("demo:"))
}

/// The card's ask for the host: `card <key>`, or `card <key> <more>` for
/// `more` pages of earlier talk too.
fn card_verb(key: &str, more: usize) -> String {
    if more == 0 {
        format!("card {key}")
    } else {
        format!("card {key} {more}")
    }
}

/// What a card's model says of its earlier talk (`Older`): the pages it was
/// asked for, and whether the talk reaches the transcript's start. None for
/// a model with no such key: a Codex job's, the PowerShell host's.
fn older_of(m: &Value) -> Option<(usize, bool)> {
    let o = m.get("Older")?;
    Some((
        o.get("Asked")?.as_u64()? as usize,
        o.get("Start")?.as_bool()?,
    ))
}

/// Whether the host says the pages asked for could not be read (`Older.Failed`,
/// card::answer_in): its answer holds the tail alone.
fn older_unread(m: &Value) -> bool {
    m.get("Older")
        .and_then(|o| o.get("Failed"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// The panel's log line for its under-way answer (App::under_way_of):
/// what is on, by name, or that nothing is.
fn under_way_line(on: &[&str]) -> String {
    if on.is_empty() {
        "ui: nothing under way".into()
    } else {
        format!("ui: under way: {}", on.join(", "))
    }
}

/// The said line on the panel (Set-ChatOverlayOpenSay): the host's, by its
/// event id, or the panel's own open under way ('' id).
struct SaidSlot {
    id: String,
    said: panel::Said,
    until: Instant,
}

/// The host's saids (Add-ChatOverlaySaid, ui::pick_said) on the panel's
/// slot: the newest not seen goes on, unless it is on already, and the rest
/// are seen as they come - none waits its turn.
fn take_saids(
    slot: &mut Option<SaidSlot>,
    seen: &mut BTreeSet<String>,
    events: &[Event],
    now: Instant,
) {
    let (newest, rest) = ui::pick_said(events, seen);
    let x = newest
        .filter(|e| slot.as_ref().is_none_or(|x| x.id != e.id))
        .map(|e| SaidSlot {
            id: e.id.clone(),
            said: panel::Said {
                kind: e.said.clone(),
                tone: e.tone.clone(),
                text: e.text.clone(),
                about: e.about.clone(),
                word: String::new(),
            },
            until: now + ui::shown_for(e),
        });
    seen.extend(rest);
    if let Some(x) = x {
        put_said(slot, seen, x);
    }
}

/// A said in the slot in the place of the one there: the host's it takes
/// the place of is seen now, as one shown its time through is
/// (said_through) - until then it is not, so a panel a restart cut short
/// leaves it to the next, as a balloon is left (ui::Hold).
fn put_said(slot: &mut Option<SaidSlot>, seen: &mut BTreeSet<String>, x: SaidSlot) {
    if let Some(was) = slot.replace(x)
        && !was.id.is_empty()
        && slot.as_ref().is_some_and(|x| x.id != was.id)
    {
        seen.insert(was.id);
    }
}

/// The host's said shown its time through by `now`: gone, and seen.
fn said_through(slot: &mut Option<SaidSlot>, seen: &mut BTreeSet<String>, now: Instant) {
    if let Some(x) = slot.take_if(|x| now >= x.until)
        && !x.id.is_empty()
    {
        seen.insert(x.id);
    }
}

/// What the host's snapshot says of itself (its ui block).
#[derive(Default)]
struct Host {
    spin: bool,
    /// the queue's column's window while it shows, 0 for none
    console_win: isize,
    closing: bool,
    claude_home: String,
    /// VS Code's tabs: (session id, window name) - an open by name's
    tabs: Vec<(String, String)>,
}

/// overlay-state.json's (Read-ChatOverlayState).
#[derive(Debug, PartialEq)]
struct Place {
    x: Option<i32>,
    y: Option<i32>,
    hidden: bool,
    collapsed: bool,
    /// the skin picked in the Skin menu, `default` unset: kept while the
    /// default stands in for it (App::skin_gone) or the disguise is on,
    /// so it comes back
    skin: String,
    /// Disguise on (App::disguise): since when, epoch ms, 0 for unknown;
    /// None for off. On unless the state says off (read_place)
    disguise: Option<i64>,
    /// the queue's column is open beside the panel (app/dock.rs)
    queue: bool,
}

/// The balloon up: what a click on it means, and its words for the drive.
#[derive(Default)]
struct Balloon {
    kind: String,
    title: String,
    text: String,
}

/// The hover card: the row it is up for, the model the host wrote for it,
/// when that was asked for, and the quest tracker's motion since it showed
/// (reset with the key, as it is part of this). `since` is when the card
/// first came up for the key: in Character view a data/card.json older than
/// that is the last hover's, and is not shown.
#[derive(Default)]
struct CardUp {
    key: String,
    model: Option<Value>,
    read: Option<SystemTime>,
    since: Option<SystemTime>,
    asked: Option<Instant>,
    quest: card::Quest,
    /// the pointer has come onto the card: the full card, not the row's head
    /// alone. Reset with the chip (hide_chip), as the card is reused for the
    /// same row coming back.
    open: bool,
    /// when Character view's card came up, epoch ms: its titles' appear
    /// (card::appear) begins there, the dialog's, whatever Windows'
    /// animations say. None: not up, or not Character view's
    shown_at: Option<i64>,
    /// when the open card's body first had its model: its entrance begins
    /// there. None while shut, or with no model yet
    body_at: Option<i64>,
    /// Character view's keys under it a click was refused on, and when:
    /// each blinks, then stays dim (App::key_lit)
    refused: Vec<(&'static str, i64)>,
    /// keys under it clicked and taken, and when: each blinks as a refused
    /// one does, then is lit again (App::key_lit); a new click blinks anew
    pressed: Vec<(&'static str, i64)>,
    /// when the keys were last drawn, epoch ms: a blink's clock runs from
    /// its first frame and at most a step a frame (App::key_catch_up)
    keys_at: Option<i64>,
    /// ARCHIVE or DELETE done: the card stays for its key's blink, taking
    /// no more clicks, and goes after it (App::card_going)
    going: bool,
    /// how far its talk is scrolled back from the newest (card::In::scroll),
    /// and the most it goes as last drawn: the wheel's (App::card_wheel)
    scroll: f64,
    talk_max: f64,
    /// the pages of earlier talk asked for, past the model's newest ten
    /// entries (the `card <key> <more>` verb), the ask's time while it is
    /// unanswered, the wheel gone up past the first message, an ask that
    /// went unanswered, and the last wheel event that moved the talk: the
    /// older talk's state (App::card_older). All start over with the card
    more: usize,
    more_at: Option<Instant>,
    past_top: bool,
    older_failed: bool,
    last_moved: Option<Instant>,
    /// the runs of calls in its stream opened out by a click on their chip
    /// (card::In::open_runs, App::card_hit); a new row's card has none,
    /// unless its chat was left with some (App::card_kept)
    folds: Vec<String>,
    /// the scroll a chat's card is to be put back at (Kept): applied by
    /// App::layout once the card is open and its model has the pages, as
    /// `scroll` is clamped to the talk of whatever model is drawn, which
    /// may be an older one or a compact card with no talk
    recall: Option<f64>,
    /// the ids of the fold chips as last drawn ("fold:<key>"), for a driven
    /// run's checks (App::drawn); none with no card up
    fold_hits: Vec<String>,
    /// the reply of its foot under the pointer, by id (card::In::reply_lit):
    /// set and cleared by the hit's enter and leave
    reply_lit: Option<String>,
    /// the mark line under the pointer and the tooltip it asked for, by id
    /// and words: hidden by these, as the row's figures move under a rest
    meta_tip: Option<(String, String)>,
    /// the reply clicked: its row's key, its id, and the row's state
    /// (reply_state) when it was (card::In::reply_sent). Drawn as sending
    /// until the state
    /// moves on (App::reply_settle), or the card goes
    reply_sent: Option<(String, &'static str, String)>,
    /// a key under it held down to do its deed (App::hold_tick)
    hold: Option<Hold>,
}

/// Where a chat's talk was left when its card went to another chat's or
/// away (App::card_keep): how far back it was scrolled, the pages of earlier
/// talk asked for, and the runs opened out.
struct Kept {
    scroll: f64,
    more: usize,
    folds: Vec<String>,
}

/// A card key held: ARCHIVE or DELETE is done only once held HOLD_MS,
/// its spinner filling round its disc. `vk` the keyboard key held, polled
/// for its release; None for the mouse, whose release the card sees.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hold {
    id: &'static str,
    at: i64,
    vk: Option<u16>,
}

pub(crate) struct App {
    data: PathBuf,
    since: i64,
    t0: Instant,
    scenes: Vec<Scene>,
    hwnds: [HWND; COUNT],
    made: usize,
    started: bool,
    m: Measurer,
    hold: ui::Hold,
    /// the last good snapshot, whole
    snap: Rc<Value>,
    host: Host,
    /// the host's commands acted on, by id
    done: BTreeSet<i64>,
    st: Place,
    full_hidden: bool,
    full_kept: bool,
    placed: bool,
    shown: bool,
    visible: [bool; COUNT],
    pos: [(i32, i32); COUNT],
    sizes: [(i32, i32); COUNT],
    regions: [Option<Vec<RECT>>; COUNT],
    built: Option<panel::Built>,
    rect: Rect,
    said: Option<SaidSlot>,
    tray: Option<trayicon::Tray>,
    tip: Option<tooltip::Tip>,
    /// a tooltip waiting on its rest: its words, since when, and where
    tip_want: Option<(String, Instant)>,
    /// the menu level and row the waiting tip is of: it shows beside the
    /// list, not at the pointer, which would cover the rows under it
    tip_menu: Option<(usize, usize)>,
    tip_up: Option<Instant>,
    balloon: Balloon,
    showing_id: String,
    hide_told: bool,
    /// the hotkeys as registered: config.hotkey's, consoleHotkey's and
    /// nextHotkey's
    keys: [String; 3],
    /// where nextHotkey's walk is (app/next.rs)
    jump: next::Cursor,
    /// The permission requests' files, parsed once, and the ones open at the
    /// last tick, as the header has them (permits.rs).
    permits_seen: crate::device::cards::Pending,
    permits: Vec<Value>,
    /// the queue's column beside the panel (app/dock.rs)
    column: dock::Column,
    chip: chip::Chip,
    placed_chip: Option<chip::Placed>,
    card: CardUp,
    /// a waiting question's choices in the card (app/choice.rs)
    choose: choice::Choosing,
    /// the card's message box: what is typed for each chat (app/compose.rs)
    typing: compose::Typing,
    /// where each chat's talk was left, by key, for the session
    /// (App::card_keep): its card coming back to it is put there again
    card_kept: HashMap<String, Kept>,
    card_up: bool,
    /// Character view's card sliding in (SLIDE_MS): since when, epoch ms;
    /// None with Windows' animations off. Its next frame, and the single
    /// shot that draws it: also a short bar's drain
    card_since: Option<i64>,
    card_wake: Option<i64>,
    card_timer: slint::Timer,
    /// the side card on show and its fade (aside.rs), and the single shot
    /// that draws the fade's next frame (App::aside_frame)
    aside: aside::Up,
    aside_timer: slint::Timer,
    edges_shown: bool,
    edge_hits: Vec<(&'static str, [f64; 4])>,
    /// the edge lit: n, s or ''
    hint: String,
    ctl: Option<controls::Controls>,
    enter_at: Option<Instant>,
    over_at: Option<Instant>,
    spin_until: Option<Instant>,
    /// the pulse the gauges were last drawn at (App::pulse): the 16 ms
    /// frame draws them anew when it has moved
    pulse_drawn: f64,
    /// the opening wheel's step last drawn (spin_step), None with no open:
    /// the 16 ms frame draws the panel anew when it has moved
    spin_drawn: Option<i64>,
    /// the gauges' bars in motion (bars.rs), and whether a usage ask was
    /// out at the last HUD redraw: one going out makes the bars vanish
    gauge_fx: crate::bars::Fx,
    spun: bool,
    /// the settings sent and not yet in config.json: opacity, rows, recent,
    /// theme, cut-off chats, the HUD and Character sizes and Animations
    /// (prefs.rs)
    holds: prefs::Holds,
    pending_at: Option<Instant>,
    drag: Option<pointer::Drag>,
    tile: Option<pointer::Tile>,
    /// the drive's pointer, in the real one's place
    fake: Option<(i32, i32)>,
    /// a test's place of the press, in the message's (App::pressed_at)
    fake_press: Option<(i32, i32)>,
    /// the drive's left button, in the real one's place: down from its
    /// row-press to its row-release
    drive_down: bool,
    /// the drive's full screen, in the real one's place: the query's
    /// answer (QUERY_USER_NOTIFICATION_STATE), None for a query that failed
    fake_full: Option<i32>,
    pointer_in: bool,
    /// Character view: the pointer on the character or its bar, which
    /// brings the bar up (App::bar_on)
    hud_bar_hover: bool,
    /// the art's rect the bar stands on while hud_bar_hover holds, so a
    /// face change (each face's art has its own top) cannot move the bar
    /// from under the pointer (App::hud_bar_target)
    bar_art: Option<[f64; 4]>,
    opening: Option<opening::Opening>,
    raise: Option<opening::Raise>,
    /// what was asked of VS Code tasks and is not answered yet, oldest first
    task_asked: Vec<tasks::Asked>,
    task_timer: slint::Timer,
    ticks: u64,
    ui_sig: String,
    ui_at: Option<Instant>,
    /// the under-way line last logged (under_way_line)
    under_way_said: String,
    screens_sig: String,
    work: RECT,
    /// the whole of the monitor the panel is on (not its work area): the
    /// visor bends about its middle (app/bend.rs)
    monitor: RECT,
    dpi: u32,
    change: Option<(Instant, Instant)>,
    sys_dark: bool,
    /// VS Code's theme, for the theme `vscode` (vstheme.rs)
    vs: &'static vstheme::VsTheme,
    drive: Option<PathBuf>,
    /// a director's scene (cue.rs), under CHATQ_PANEL_SCENE only
    cue: Option<cue::Cues>,
    cloak: bool,
    tick_timer: slint::Timer,
    /// an open's child and its window looked at quicker than the tick
    open_timer: slint::Timer,
    hover_timer: slint::Timer,
    /// when App::hover last did its whole poll: a quick tick between
    /// (HOVER_FAST) looks at the pointer alone
    polls_at: Option<Instant>,
    /// where the pointer was at hover's last look: a quick tick with it
    /// still does nothing
    hover_last: Option<(i32, i32)>,
    frame_timer: slint::Timer,
    /// the running agents' marks' next step (App::marks_step)
    marks_timer: slint::Timer,
    /// the mascot: the skin on show (App::wear_skin), wearing the mood the
    /// snapshot gives (App::sync_mood)
    anim: anim::Anim,
    /// the Skin menu's packs, read at the start and on Refresh (skin::scan)
    skins: Vec<skin::Pack>,
    /// the mascot's frames, at its atlas's fps, only while it shows
    /// (App::sync_mascot)
    mascot_timer: slint::Timer,
    /// moodNow's memory between snapshots (mood::State)
    mood: mood::State,
    /// the skin's moodmap phrases, compiled as it loads; the line picker's
    /// to read
    phrases: mood::Phrases,
    /// the picked skin's id as asked for, itself and its phrases, held only
    /// while the disguise has its lines spoken (App::sync_speaker); the
    /// worn skin's speak otherwise (speaking)
    speaker: Option<(String, skin::Skin, mood::Phrases)>,
    /// the line events' memory between snapshots (events::Watch)
    watch: events::Watch,
    /// the last snapshot as the lines read it
    look: events::Look,
    /// the line picker, what lasts of it in data/skin-state.json
    lines: pick::Engine,
    /// the skin's line on the said slot, while it is
    line: Option<pick::Line>,
    /// when that line's time on the side card is up (CARD_MS at the most)
    card_until: Option<Instant>,
    /// that line's speech box: its turns and their typing (speech.rs)
    speech: Option<speech::Speech>,
    /// the box's next turn, only while it has one to come
    /// (App::sync_speech)
    speech_timer: slint::Timer,
    /// the dialog hub under way (dialog.rs): the character's click opens it
    talk: Option<talk::Talk>,
    /// the skin's dialog, or the built-in's (talk::dialog), read as a skin
    /// is worn
    dialog: talk::Dialog,
    /// a mouse button was down at the last poll of an open talk
    talk_held: bool,
    /// the mascot's pokes: rests and their cooldown (pointer.rs)
    pokes: pointer::Pokes,
    /// the press of the drag under way was on the mascot: a press that
    /// does not move the panel pokes it
    mascot_press: bool,
    /// the key of the gauge the press under way is on: let go unmoved, it
    /// asks for usage now (App::refresh_usage)
    gauge_press: Option<String>,
    /// a press on the folded panel's marks: a click if it is let go unmoved
    summary_press: bool,
    /// a press on a project's title: its folder (`hud::new_key`) and where
    title_press: Option<(String, (i32, i32))>,
    /// the press under way shut a swiped row or a pulled slot, and does only
    /// that
    press_shut: bool,
    /// Character view's titles that open something: each folder's
    /// `hud::new_key` and rect, in the quest window's units
    quest_titles: Vec<(String, [f64; 4])>,
    /// the quest window takes the pointer, the pointer being on such a title
    title_over: bool,
    /// the part of the card a press under way is on, the card or one of
    /// its keys: let go on it, it is a click (App::card_hit)
    card_press: Option<String>,
    /// the card's F, R, Z and X held as hotkeys: while the pointer is on
    /// Character view's card (App::card_shortcuts)
    card_keys_on: bool,
    /// the gauge window's cards, in its units (hud::gauges)
    gauge_items: Vec<panel::Item>,
    /// the notes' strip's lines, in its window's units (notes.rs)
    notes_items: Vec<panel::Item>,
    /// the gauge window shows every provider's card, not the first one's
    /// alone (App::gauges_check)
    gauges_open: bool,
    /// the gauge window has something drawn: cards or status boxes
    gauge_drawn: bool,
    /// the quest window's rows, in its units (card::quest_list)
    quest_items: Vec<panel::Item>,
    /// the pickup log's entries (picklog.rs), and those of its lines whose
    /// chat has a row, in its window's units as bent
    log: picklog::Log,
    log_items: Vec<panel::Item>,
    /// the quest window has something drawn: a chat's row, or the header of
    /// a project with no chat
    quest_drawn: bool,
    /// where the pointer brings a project's "(new chat)" row, in the quest
    /// window's units as bent (card::Quests.spots), and the one it is on:
    /// the project's folder key and which spot (App::quest_new_check)
    quest_spots: Vec<(String, crate::card::Spot, [f64; 4])>,
    quest_new_at: Option<(String, crate::card::Spot)>,
    /// the corner each window was last bent for (app/bend.rs): where the
    /// gauge and quest windows stand, once the visor has had its say; the
    /// stage's, to bend it anew when its own corner is not that
    bent_at: [Option<(i32, i32)>; COUNT],
    /// the stage as hud::stage drew it, flat, that it can be bent anew
    stage_flat: Option<hud::Stage>,
    /// how far the stage's window reaches above and below the stage's box
    /// for what the visor bent out of it, device pixels (App::put_stage).
    /// `pos` and `sizes` of the panel stay the stage's own box
    stage_pad: (i32, i32),
    /// the user's last input as last looked at, epoch ms; 0 before the
    /// first look (App::clock_lines)
    last_input: i64,
    /// Character view (stage.rs): the HUD's face as measured, whether
    /// the panel's window draws the stage now, the stage's mouth and the
    /// right end of the character as last drawn (hud::Stage.marks_right)
    face: &'static str,
    hud_shown: bool,
    stage_marks: (art::P, f64, [f64; 4]),
    /// the box by the stage, and its 16 ms motion timer
    say: stage::SayUp,
    say_timer: slint::Timer,
    /// the stage's loops, a single shot to the next step
    hud_timer: slint::Timer,
    /// the switch between looks under way, and the timer that ends it
    fx: Option<stage::Fx>,
    fx_timer: slint::Timer,
    /// each window's last bend, prim by prim (visor::WarpCache)
    warps: std::cell::RefCell<std::collections::HashMap<usize, crate::visor::WarpCache>>,
    /// what the panel's window last showed: the switch's old look
    last_prims: Vec<Prim>,
    /// whether the overlay moves (win32::animations_on: Settings'
    /// Animations, or Windows' own where it says so). For animation frames
    /// only, never a wait or a pace: the reply rows' wait was once gated on
    /// it, passed its tests with it forced true, and did nothing with
    /// animations off. Test what the user sees timed both ways
    motion: bool,
    /// the stage's boot-in under way (hud::boot), since when, epoch ms
    boot_at: Option<i64>,
    /// the startup loading chip (hud::loading): the process's first show,
    /// epoch ms (`loading_stamped`: that show came; till then it runs not,
    /// or a host that shows the panel late would find it over, unseen);
    /// None once it has handed over to the boot-in. The first snapshot's
    /// arrival, epoch ms, is `loaded_at`.
    loading_at: Option<i64>,
    loading_stamped: bool,
    loaded_at: Option<i64>,
    /// the LOAD window holds the loading screen's last frame
    load_drawn: bool,
    /// the stage's event glitch under way (hud::GLITCH), since when, epoch
    /// ms, and whether a frame from a snapshot has been drawn since the
    /// stage came up (the baseline the quest list's new chats and signs are
    /// measured against)
    glitch_at: Option<i64>,
    seen_primed: bool,
    /// each chat row's sign and since when (card::signs_after), for the
    /// quest list's blink
    quest_signs: crate::card::Signs,
    /// a new face's swap on the stage under way (hud::SWAP, or the pack's
    /// own atlas, Anim::swap), since when, epoch ms
    swap_at: Option<i64>,
    /// the quest banner on at the screen's left in Character view
    /// (banner::Banner) - one new to the list, deleted or archived: which,
    /// its row's key, its title, and since when, epoch ms
    banner: Option<(banner::Kind, String, String, i64)>,
    /// those waiting their turn, the next one first (App::banner_put)
    banners: Vec<(banner::Kind, String, String)>,
    /// the overlay hidden with `banner` on: since when, epoch ms. It goes
    /// on from there once shown (App::banner_resume)
    banner_held: Option<i64>,
    /// the quests new to the list whose rows still show their first prompt
    /// for a title (`titled` false): their keys and since when, epoch ms.
    /// Their banners wait for the AI's title, or card::TITLE_WAIT
    begun_wait: Vec<(String, i64)>,
    /// a 5 h window run out: its flatline over the work area
    /// (flatlined.rs), until a pick or its hold is up
    flat: Option<flatlined::Run>,
    /// every quest key the list has shown since Character view last came
    /// up (card::arrived): a row back after leaving is no new quest
    quests_known: std::collections::BTreeSet<String>,
    /// a tile or Recent line let go after a swipe, on its way out or back
    /// (pointer::SwipeEnd)
    swipe_end: Option<pointer::SwipeEnd>,
    /// the tile or Recent line held open at the kill distance, its red block
    /// waiting for a click (pointer::OpenRow): at most one
    swipe_open: Option<pointer::OpenRow>,
    /// a divider let go after a pull, on its way back (pointer::PullEnd)
    pull_end: Option<pointer::PullEnd>,
    /// the divider held open at panel::pull_kill, its "+" waiting for a
    /// click (pointer::PullOpen): at most one
    pull_open: Option<pointer::PullOpen>,
    /// the folder whose divider the pointer is on in Panel view, its "+"
    /// drawn (pointer::App::divider_check): its `hud::new_key`
    div_over: Option<String>,
    /// the divider's "+" pressed and not yet let go nor moved: its folder
    plus_press: Option<String>,
    /// rows deleted here and when (and its epoch ms): kept off the list
    /// while the host's snapshots still have them, until DROP_HOLD or the
    /// host says it was not taken (pointer::App::drop_row, keep_dropped)
    dropped: Vec<(String, Instant, i64)>,
    /// each row's status at the last snapshot
    statuses: BTreeMap<String, String>,
    /// the menu open (popup.rs): its levels as snapshotted at the open,
    /// a head's rest timer, and when a press outside last shut it
    popup: Option<popup::Popup>,
    menu_timer: slint::Timer,
    menu_shut: Option<Instant>,
}

/// The panel's run: its five windows made, then the loop until the host
/// goes (stdin closed).
pub fn run(data: PathBuf, since: Option<i64>) {
    selflog::line(&format!("ui: data {}", data.display()));
    // the host's quit: its end of the pipe closed, or the host gone
    std::thread::spawn(|| {
        let mut buf = [0u8; 64];
        let mut stdin = std::io::stdin();
        while matches!(stdin.read(&mut buf), Ok(n) if n > 0) {}
        let _ = slint::invoke_from_event_loop(|| {
            selflog::line("ui: stdin closed, quitting");
            let _ = slint::quit_event_loop();
        });
    });
    crate::han_fallbacks();
    crate::bundled_faces();
    let scenes: Vec<Scene> = (0..COUNT).map(|_| Scene::new().unwrap()).collect();
    for (i, sc) in scenes.iter().enumerate() {
        sc.on_hit(move |id, kind| {
            let (id, kind) = (id.to_string(), kind.to_string());
            with_app(move |a| a.hit(i, &id, &kind));
        });
        sc.on_wheel(move |_, dy| {
            if i == CARD {
                with_app(move |a| a.card_wheel(f64::from(dy)));
            }
        });
        if i == CARD {
            // the message box's input (app/compose.rs)
            sc.on_ed_changed(|| with_app(|a| a.compose_edited()));
            sc.on_ed_focus(|on| with_app(move |a| a.compose_focus(on)));
            sc.on_ed_key(|key| {
                let took = Rc::new(std::cell::Cell::new(false));
                let (put, key) = (took.clone(), key.to_string());
                with_app(move |a| put.set(a.compose_key(&key)));
                took.get()
            });
        }
        sc.window()
            .set_position(slint::PhysicalPosition::new(OFF, OFF));
    }
    let app = App::new(data, since.unwrap_or_else(ui::epoch_ms), scenes);
    let weak: Vec<slint::Weak<Scene>> = app.scenes.iter().map(|sc| sc.as_weak()).collect();
    APP.with(|a| *a.borrow_mut() = Some(app));
    for (i, w) in weak.into_iter().enumerate() {
        slint::spawn_local(async move {
            let Some(sc) = w.upgrade() else { return };
            let ww = sc.window().winit_window().await.expect("winit window");
            let h = win32::hwnd_of(&ww);
            win32::make_overlay(h);
            with_app(move |a| a.made(i, h));
        })
        .unwrap();
    }
    slint::run_event_loop_until_quit().unwrap();
    // two lines that place a crash on the way out: a Mac's first run
    // aborted on an Objective-C exception somewhere after the quit
    selflog::line("ui: event loop returned");
    let app = APP.with(|a| a.borrow_mut().take());
    drop(app);
    selflog::line("ui: app dropped");
}

/// No overlay window is resized by hand: only the app sizes them. Slint
/// takes a press on a frameless window as the start of a resize when the
/// last move it saw there was past an edge, and a swipe that began on the
/// chip's ring leaves just that: the press holds the pointer, so its moves
/// come from outside too. The next press on the ring then never reached the
/// app. Windows stretched the ring's window instead, its row left behind.
/// Slint makes the window resizable again whenever its content's size
/// limits change, so each such move is looked at, before Slint sees it. A
/// move inside starts no resize and is left alone: the switch restyles the
/// window.
fn no_hand_resize(w: &winit::window::Window, event: &winit::event::WindowEvent) {
    let winit::event::WindowEvent::CursorMoved { position: at, .. } = event else {
        return;
    };
    let size = w.inner_size();
    let inside = (0.0..=f64::from(size.width)).contains(&at.x)
        && (0.0..=f64::from(size.height)).contains(&at.y);
    if !inside && w.is_resizable() {
        w.set_resizable(false);
    }
}

fn rect_of(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// App::stack's order below the menus, top first. In Panel view the bar
/// is over the card and the chip: a card held on the screen can stand
/// over the panel's top strip, and the buttons always show. The flatline
/// over all of them: it is the whole screen. The notes' strip is under the
/// bar; the side card is under the controls, the hover card and the chip,
/// over the panel and its edges.
fn stack_order(hud: bool) -> [usize; 14] {
    if hud {
        [
            FLAT, LOAD, CARD, CHIP, BAR, NOTES, ASIDE, EDGES, PANEL, SAY, DONE, QUESTS, GAUGE, LOG,
        ]
    } else {
        [
            FLAT, LOAD, BAR, NOTES, CARD, CHIP, ASIDE, EDGES, PANEL, SAY, DONE, QUESTS, GAUGE, LOG,
        ]
    }
}

/// overlay-state.json as Read-ChatOverlayState reads it: disguised unless
/// `disguise` says off - a fresh
/// state, and one from before the key, start disguised. The WPF panel's
/// `locked` and `stageLocked` are not read: this panel has no lock. An `unmask` (the
/// earlier 0.11.11 build's disguise: `skin` the default, the pack kept
/// there) is read as that pack picked and the disguise on since
/// `unmaskAt`, so the pack is not lost; place_json drops the old keys.
fn read_place(v: &Value) -> Place {
    let num = |k: &str| get(v, k).filter(|x| !x.is_null()).map(|_| n(v, k) as i32);
    let flag = |k: &str, d: bool| {
        get(v, k)
            .filter(|x| !x.is_null())
            .map_or(d, |x| clock::truthy(Some(x)))
    };
    let named = |k: &str| get(v, k).and_then(Value::as_str).filter(|s| !s.is_empty());
    let key = get(v, "disguise").filter(|x| !x.is_null());
    let old = named("unmask").filter(|s| key.is_none() && *s != skin::DEFAULT);
    let disguise = match key {
        Some(x) => clock::truthy(Some(x)).then(|| n(v, "disguiseAt")),
        None => Some(old.map_or(0, |_| n(v, "unmaskAt"))),
    };
    let disguise = if PANEL_ONLY {
        disguise.or(Some(0))
    } else {
        disguise
    };
    Place {
        x: num("x"),
        y: num("y"),
        hidden: flag("hidden", false),
        collapsed: flag("collapsed", false),
        skin: old
            .or_else(|| named("skin"))
            .unwrap_or(skin::DEFAULT)
            .to_string(),
        disguise,
        queue: flag("queue", false),
    }
}

/// overlay-state.json as Save-ChatOverlayState writes it: `v`, the file
/// as read, with the panel's own keys set and any other kept.
fn place_json(mut v: Value, st: &Place) -> Value {
    if !v.is_object() {
        v = json!({});
    }
    let o = v.as_object_mut().unwrap();
    if let (Some(x), Some(y)) = (st.x, st.y) {
        o.insert("x".into(), json!(x));
        o.insert("y".into(), json!(y));
    }
    o.insert("hidden".into(), json!(st.hidden));
    o.insert("collapsed".into(), json!(st.collapsed));
    o.insert("queue".into(), json!(st.queue));
    o.insert("skin".into(), json!(st.skin));
    o.insert("disguise".into(), json!(st.disguise.is_some()));
    match st.disguise.filter(|&at| at > 0) {
        Some(at) => o.insert("disguiseAt".into(), json!(at)),
        None => o.remove("disguiseAt"),
    };
    o.remove("unmask");
    o.remove("unmaskAt");
    o.remove("locked");
    o.remove("stageLocked");
    o.remove("bare");
    v
}

/// The gauges' fill strength at `ms` on the app's clock: a cosine between
/// 0.45 and 1.0 over 900 ms while a usage ask is out (`spinning`), 1.0 at
/// rest. In steps of 0.05, so the 16 ms frame draws them anew only when it
/// has moved (App::frame).
fn pulse_at(spinning: bool, ms: i64) -> f64 {
    if !spinning {
        return 1.0;
    }
    let turn = (ms.rem_euclid(PULSE_MS) as f64 / PULSE_MS as f64) * std::f64::consts::TAU;
    let v = 0.725 + 0.275 * turn.cos();
    (v * 20.0).round() / 20.0
}

/// Between two steps of a running agent's mark (App::marks_step): short
/// enough that its fade or hop has no steps to see.
const MARKS_STEP: Duration = Duration::from_millis(50);

/// The opening wheel: a turn every SPIN_TURN_MS, in SPIN_STEPS steps, so
/// the 16 ms frame draws the panel anew only when it has moved
/// (App::frame), about 27 times a second.
const SPIN_TURN_MS: i64 = 900;
const SPIN_STEPS: i64 = 24;

/// The wheel's step at `ms` on the app's clock.
fn spin_step(ms: i64) -> i64 {
    ms.rem_euclid(SPIN_TURN_MS) * SPIN_STEPS / SPIN_TURN_MS
}

/// A step as the turn panel::Input wants, 0 to 1.
fn spin_turn(step: i64) -> f64 {
    step as f64 / SPIN_STEPS as f64
}

/// The skin worn: the built-in while the disguise is on - its tray still
/// and its voice - else the state's pick.
fn worn(st: &Place) -> &str {
    if st.disguise.is_some() {
        skin::DEFAULT
    } else {
        &st.skin
    }
}

/// The skin and phrases the lines are picked and voiced with: the held
/// speaker's (App::sync_speaker), else the worn skin's. The fields, not
/// `&self`, so the picker stays borrowable beside them.
fn speaking<'a>(
    speaker: &'a Option<(String, skin::Skin, mood::Phrases)>,
    anim: &'a anim::Anim,
    phrases: &'a mood::Phrases,
) -> (&'a skin::Skin, &'a mood::Phrases) {
    match speaker {
        Some((_, s, p)) => (s, p),
        None => (anim.skin(), phrases),
    }
}

/// Whether `id` is in the scan and loads: the host's `skin <id>` wears it
/// only then (App::host_skin).
fn wearable(packs: &[skin::Pack], id: &str) -> bool {
    packs.iter().any(|p| p.id == id && p.broken.is_none())
}

/// The pack overlay-state.json says is worn, as read_place reads it and the
/// Settings window shows it: the pick, the default where its pack does not
/// load - but a disguised pick is kept, being the one that comes back.
pub(crate) fn worn_skin(state: &Value, packs: &[skin::Pack]) -> String {
    let st = read_place(state);
    if st.disguise.is_some() || wearable(packs, &st.skin) {
        st.skin
    } else {
        skin::DEFAULT.to_string()
    }
}

/// Whether overlay-state.json reads as disguised (read_place).
pub(crate) fn disguised(state: &Value) -> bool {
    read_place(state).disguise.is_some()
}

/// A Skin menu pick: the state's skin, any disguise let go - the pick is
/// what shows.
fn pick_skin(st: &mut Place, id: &str) {
    st.skin = id.to_string();
    st.disguise = None;
}

/// Disguise on at `at` (epoch ms), whatever skin is picked, the built-in
/// included. False, nothing done, while it is on already.
fn put_on(st: &mut Place, at: i64) -> bool {
    if st.disguise.is_some() {
        return false;
    }
    st.disguise = Some(at);
    true
}

/// Disguise off at `at`: the minutes it was on, rounded, at least 1 (1
/// for a since unknown or ahead of `at`). None while it is not on.
fn take_off(st: &mut Place, at: i64) -> Option<i64> {
    let since = st.disguise.take()?;
    let mins = if since > 0 && since <= at {
        ((at - since) as f64 / events::MIN as f64).round() as i64
    } else {
        1
    };
    Some(mins.max(1))
}

fn read_json(path: &std::path::Path) -> Value {
    std::fs::read(path)
        .ok()
        .and_then(|b| {
            serde_json::from_slice::<Value>(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).ok()
        })
        .unwrap_or(Value::Null)
}

impl App {
    fn new(data: PathBuf, since: i64, scenes: Vec<Scene>) -> App {
        let m = Measurer::new(&scenes[PANEL]);
        let st = read_place(&read_json(&data.join("overlay-state.json")));
        let now = Instant::now();
        let skins = skin::scan(&data);
        let skin = skin::load_or_default(&data, worn(&st));
        let phrases = mood::Phrases::of(&skin);
        let dialog = talk::dialog(&skin);
        let anim = anim::Anim::new(skin, skin::Mood::Idle);
        let at = ui::epoch_ms();
        let lines = pick::Engine::new(pick::State::read(&data.join(LINES_STATE)), at as u64, at);
        App {
            since,
            t0: now,
            m,
            scenes,
            hwnds: [HWND::default(); COUNT],
            made: 0,
            started: false,
            hold: ui::Hold::new(now),
            snap: Rc::new(Value::Null),
            host: Host::default(),
            done: BTreeSet::new(),
            st,
            full_hidden: false,
            full_kept: false,
            placed: false,
            shown: false,
            visible: [false; COUNT],
            pos: [(OFF, OFF); COUNT],
            sizes: [(0, 0); COUNT],
            regions: Default::default(),
            built: None,
            rect: Rect::default(),
            said: None,
            tray: None,
            tip: None,
            tip_want: None,
            tip_menu: None,
            tip_up: None,
            balloon: Balloon::default(),
            showing_id: String::new(),
            hide_told: false,
            keys: [String::new(), String::new(), String::new()],
            jump: next::Cursor::default(),
            permits_seen: Default::default(),
            permits: Vec::new(),
            column: dock::Column::default(),
            chip: chip::Chip::default(),
            placed_chip: None,
            card: CardUp::default(),
            choose: choice::Choosing::default(),
            typing: compose::Typing::default(),
            card_kept: HashMap::new(),
            card_up: false,
            card_since: None,
            card_wake: None,
            card_timer: slint::Timer::default(),
            aside: aside::Up::default(),
            aside_timer: slint::Timer::default(),
            edges_shown: false,
            edge_hits: Vec::new(),
            hint: String::new(),
            ctl: None,
            enter_at: None,
            over_at: None,
            spin_until: None,
            pulse_drawn: 1.0,
            spin_drawn: None,
            gauge_fx: crate::bars::Fx::default(),
            spun: false,
            holds: prefs::Holds::default(),
            pending_at: None,
            drag: None,
            tile: None,
            fake: None,
            fake_press: None,
            drive_down: false,
            fake_full: Some(5),
            pointer_in: false,
            hud_bar_hover: false,
            bar_art: None,
            opening: None,
            raise: None,
            task_asked: Vec::new(),
            task_timer: slint::Timer::default(),
            ticks: 0,
            ui_sig: String::new(),
            ui_at: None,
            under_way_said: under_way_line(&[]),
            screens_sig: String::new(),
            work: RECT::default(),
            monitor: RECT::default(),
            dpi: 0,
            change: None,
            sys_dark: win32::system_dark(),
            vs: vstheme::read(&data),
            drive: std::env::var_os("CHATQ_PANEL_DRIVE")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            cue: cue::Cues::from_env(),
            cloak: std::env::var_os("CHATQ_CLOAK").is_some(),
            tick_timer: slint::Timer::default(),
            open_timer: slint::Timer::default(),
            hover_timer: slint::Timer::default(),
            polls_at: None,
            hover_last: None,
            frame_timer: slint::Timer::default(),
            marks_timer: slint::Timer::default(),
            anim,
            skins,
            mascot_timer: slint::Timer::default(),
            mood: mood::State::default(),
            phrases,
            speaker: None,
            watch: events::Watch::default(),
            look: events::Look::default(),
            lines,
            line: None,
            card_until: None,
            speech: None,
            speech_timer: slint::Timer::default(),
            talk: None,
            dialog,
            talk_held: false,
            pokes: pointer::Pokes::default(),
            mascot_press: false,
            gauge_press: None,
            summary_press: false,
            title_press: None,
            press_shut: false,
            quest_titles: Vec::new(),
            title_over: false,
            card_press: None,
            card_keys_on: false,
            gauge_items: Vec::new(),
            notes_items: Vec::new(),
            gauges_open: false,
            gauge_drawn: false,
            quest_items: Vec::new(),
            log: picklog::Log::default(),
            log_items: Vec::new(),
            quest_drawn: false,
            quest_spots: Vec::new(),
            quest_new_at: None,
            bent_at: [None; COUNT],
            stage_flat: None,
            stage_pad: (0, 0),
            last_input: 0,
            face: "",
            hud_shown: false,
            stage_marks: ((0.0, 0.0), 0.0, [0.0, 0.0, hud::STAGE_W, hud::STAGE_H]),
            say: stage::SayUp::default(),
            say_timer: slint::Timer::default(),
            hud_timer: slint::Timer::default(),
            fx: None,
            fx_timer: slint::Timer::default(),
            warps: Default::default(),
            last_prims: Vec::new(),
            motion: true,
            boot_at: None,
            loading_at: Some(at),
            loading_stamped: false,
            loaded_at: None,
            load_drawn: false,
            glitch_at: None,
            seen_primed: false,
            quest_signs: crate::card::Signs::new(),
            swap_at: None,
            banner: None,
            banners: Vec::new(),
            banner_held: None,
            begun_wait: Vec::new(),
            flat: None,
            quests_known: Default::default(),
            swipe_end: None,
            swipe_open: None,
            pull_end: None,
            pull_open: None,
            div_over: None,
            plus_press: None,
            dropped: Vec::new(),
            statuses: BTreeMap::new(),
            popup: None,
            menu_timer: slint::Timer::default(),
            menu_shut: None,
            data,
        }
    }

    /// Monotonic ms since the start: the chip's and the ring's clock.
    fn ms(&self) -> i64 {
        self.t0.elapsed().as_millis() as i64
    }

    fn h(&self, i: usize) -> HWND {
        self.hwnds[i]
    }

    /// The panel's scale: screen pixels a unit.
    fn px(&self) -> f64 {
        f64::from(self.scenes[PANEL].window().scale_factor())
    }

    fn cfg(&self) -> &Value {
        get(&self.snap, "config").unwrap_or(&NULL)
    }

    /// The setting `key` now, held or the config's (prefs::Holds::get).
    fn pref(&self, key: Key) -> Val {
        self.holds.get(key, self.cfg())
    }

    fn opacity(&self) -> f64 {
        self.pref(Key::Opacity).num()
    }

    fn max_rows(&self) -> i64 {
        if let Some(pointer::Drag::Size(z)) = &self.drag {
            return z.rows;
        }
        self.pref(Key::MaxRows).int()
    }

    /// the HUD size, %: one of HUD_SIZES, 150 (the game's size) where
    /// config.json has none or another.
    fn hud_size(&self) -> i64 {
        self.pref(Key::HudSize).int()
    }

    /// the Character size, %: as App::hud_size, of `characterSize`.
    fn character_size(&self) -> i64 {
        self.pref(Key::CharSize).int()
    }

    /// The scale window `i` draws at: the monitor's, and in Character view
    /// its windows that times a size over 150: the stage (the character and
    /// its tags) the Character size, the speech box, card, gauges, quests
    /// and banner the HUD size. Panel view, the bar, the chip and the menus
    /// keep the monitor's: the bar's buttons stay one size at any Character
    /// size. The hover card draws CARD_ZOOM over that, in both views.
    fn want_scale(&self, i: usize) -> f64 {
        let base = self.base_px() * if i == CARD { CARD_ZOOM } else { 1.0 };
        if !self.hud_shown {
            return base;
        }
        if i == PANEL {
            base * self.character_size() as f64 / 150.0
        } else if [CARD, SAY, GAUGE, QUESTS, DONE, FLAT, LOAD, LOG].contains(&i) {
            base * self.hud_size() as f64 / 150.0
        } else {
            base
        }
    }

    /// The monitor's scale: its dpi over 96, 1 before it is known.
    fn base_px(&self) -> f64 {
        if self.dpi > 0 {
            f64::from(self.dpi) / 96.0
        } else {
            1.0
        }
    }

    /// Each window put at the scale it wants (App::want_scale), Slint's own
    /// scale factor set past winit's, which only a screen change sets
    /// again (screen_poll redraws, and so comes back here). The stage's
    /// top right stays where it was: its corner moves by the change in
    /// App::hud_dx.
    fn rescale(&mut self) {
        let dx = self.hud_dx();
        let mut moved = false;
        for i in 0..MENU {
            let want = self.want_scale(i);
            let w = self.scenes[i].window();
            if (f64::from(w.scale_factor()) - want).abs() >= 0.001 {
                w.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
                    scale_factor: want as f32,
                });
                self.sizes[i] = (0, 0);
                self.bent_at[i] = None;
                self.regions[i] = None;
                moved |= i == PANEL;
            }
        }
        if moved && self.hud_shown {
            self.pos[PANEL].0 += self.hud_dx() - dx;
            self.stage_to_pos();
        }
    }

    fn recent_count(&self) -> i64 {
        if let Some(pointer::Drag::Size(z)) = &self.drag {
            return z.recent;
        }
        self.pref(Key::Recent).int()
    }

    fn theme_name(&self) -> String {
        self.pref(Key::Theme).text().into()
    }

    fn look(&self) -> &'static Look {
        let t = self.theme_name();
        if eq(&t, "system") {
            look::look(if self.sys_dark { "dark" } else { "light" })
        } else if eq(&t, "vscode") {
            self.vs.look
        } else {
            look::look(&t)
        }
    }

    /// Settings' Animations: on (the default), off, or windows, which
    /// follows Windows' own "Animation effects" (win32::animations_on).
    fn animations(&self) -> String {
        self.pref(Key::Animations).text().into()
    }

    /// A pick in Settings' Animations: worn at once, sent, shown as sent
    /// until the snapshot's config has it.
    fn animations_pick(&mut self, v: &str) {
        if !["on", "off", "windows"].contains(&v) {
            return;
        }
        self.hold_send(Key::Animations, Val::Text(v.into()), Instant::now());
        win32::set_animations(v);
        self.motion = win32::animations_on();
        self.redraw();
    }

    fn auto_choice(&self) -> String {
        self.pref(Key::Auto).text().into()
    }

    /// `v` held as sent at `now`, and sent: the host's verb for it
    /// (prefs::Spec::verb).
    fn hold_send(&mut self, key: Key, v: Val, now: Instant) {
        self.cmd(&(prefs::spec(key).verb)(&v));
        self.holds.hold(key, v, Some(now));
    }

    fn delay(&self) -> f64 {
        let d = model::f(self.cfg(), "chipDelayMs");
        if d > 0.0 { d } else { 400.0 }
    }

    /// The hotkey's words while it is held, for the fold button's tip.
    fn hotkey_words(&self) -> String {
        if self.tray.as_ref().is_some_and(|t| t.held(trayicon::MAIN)) {
            self.keys[0].clone()
        } else {
            String::new()
        }
    }

    /// One window made by Slint, hidden: the overlay's styles on it; once
    /// all five are, the panel starts.
    fn made(&mut self, i: usize, h: HWND) {
        self.hwnds[i] = h;
        self.made += 1;
        if i == SAY {
            // the picker's keys: a click on the box may give it the keyboard
            win32::keys_on_click(h);
        }
        if self.cloak {
            // drawn, never seen: the tests' windows (CHATQ_CLOAK)
            win32::set_cloak(h, true);
        }
        if self.made == COUNT {
            self.start();
        }
    }

    fn start(&mut self) {
        self.started = true;
        self.face = crate::hud::face(&self.m);
        self.motion = win32::animations_on();
        // the quest window never takes the pointer: it is too large to
        // stand in the way of what is under it, and its rows' cards open
        // their chats (App::card_hit)
        self.scenes[QUESTS]
            .window()
            .with_winit_window(|w| w.set_cursor_hittest(false).unwrap());
        win32::layered_opaque(self.h(QUESTS));
        // nor the gauge window: a rest on a gauge brings its card, whose
        // ASK key asks for usage (App::key_click)
        self.scenes[GAUGE]
            .window()
            .with_winit_window(|w| w.set_cursor_hittest(false).unwrap());
        win32::layered_opaque(self.h(GAUGE));
        // nor the quest-done banner
        self.scenes[DONE]
            .window()
            .with_winit_window(|w| w.set_cursor_hittest(false).unwrap());
        win32::layered_opaque(self.h(DONE));
        // nor the pickup log: its cards open their chats
        self.scenes[LOG]
            .window()
            .with_winit_window(|w| w.set_cursor_hittest(false).unwrap());
        win32::layered_opaque(self.h(LOG));
        // nor the loading screen
        self.scenes[LOAD]
            .window()
            .with_winit_window(|w| w.set_cursor_hittest(false).unwrap());
        win32::layered_opaque(self.h(LOAD));
        win32::on_screen_change(|h, dpi, text| {
            selflog::line(&format!("ui screen: {text}"));
            // a menu's window taking the scale of the screen it opened on
            // is the menu's own change, not the screens'
            with_app(move |a| {
                if dpi.is_some() && a.hwnds[MENU..].contains(&h) {
                    a.menu_rescale();
                } else {
                    a.heard();
                }
            });
        });
        // the box's window can be active, after a click for its keys: an
        // Alt+F4 there leaves it to the app, which hides it as it goes; the
        // menu's, which its open makes active, shuts the menu
        self.scenes[SAY]
            .window()
            .on_close_requested(|| slint::CloseRequestResponse::KeepWindowShown);
        for sc in &self.scenes[MENU..] {
            sc.window().on_close_requested(|| {
                with_app(|a| a.close_menu("close asked"));
                slint::CloseRequestResponse::KeepWindowShown
            });
        }
        for (i, (sc, name)) in self.scenes.iter().zip(NAMES).enumerate() {
            sc.window().on_winit_window_event(move |w, event| {
                w.with_winit_window(|w| no_hand_resize(w, event));
                if let winit::event::WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
                    selflog::line(&format!("ui screen: {name}: scale {scale_factor}"));
                    if i >= MENU {
                        with_app(|a| a.menu_rescale());
                    } else {
                        with_app(|a| a.heard());
                    }
                }
                if i >= MENU {
                    return popup::window_event(event);
                }
                // another program in front: nobody writes in the card now
                if i == CARD && matches!(event, winit::event::WindowEvent::Focused(false)) {
                    with_app(|a| a.compose_deactivated());
                }
                // the box's keys, once a click has given it the keyboard -
                // not Windows handing it on (win32::keys_clicked)
                if i == SAY
                    && win32::keys_clicked()
                    && let winit::event::WindowEvent::KeyboardInput { event, .. } = event
                    && let Some(k) = stage::picker_key(event)
                {
                    with_app(move |a| a.say_key(k));
                    return EventResult::PreventDefault;
                }
                EventResult::Propagate
            });
        }
        if std::env::var_os("CHATQ_NOTRAY").is_none() {
            self.tray = trayicon::Tray::new();
            if let Some(t) = self.tray.as_mut() {
                t.set_art(trayicon::still_of(self.anim.skin()));
                if !PANEL_ONLY
                    && let Ok(Some(hk)) = model::parse_hotkey(DISGUISE_KEY)
                    && !t.register(trayicon::DISGUISE, &hk)
                {
                    selflog::line(&format!(
                        "view hotkey {DISGUISE_KEY} is taken by another program"
                    ));
                }
            }
        }
        self.compose_sweep();
        self.tip = tooltip::Tip::new(self.h(PANEL));
        let (work, monitor) = win32::monitor_of(self.h(PANEL));
        self.work = work;
        self.monitor = monitor;
        self.dpi = win32::monitor_dpi(self.h(PANEL));
        self.screens_sig = screens_sig();
        self.hover_timer
            .start(TimerMode::Repeated, HOVER_SLOW, || with_app(|a| a.hover()));
        selflog::line(&format!(
            "ui: started, work area {}, {} dpi{}",
            win32::rect_text(work),
            self.dpi,
            if self.drive.is_some() { ", driven" } else { "" }
        ));
        self.tick();
    }

    // ---- the tick --------------------------------------------------------

    /// Invoke-ChatOverlayTick, once a second, 30 ms past it.
    fn tick(&mut self) {
        let now = Instant::now();
        let bytes = std::fs::read(self.data.join("overlay.json")).ok();
        if self.hold.take(bytes.as_deref(), now) {
            self.taken(now);
        }
        if self.hold.last.is_some()
            && self.hold.tick(now)
            && let Some((e, _)) = self
                .hold
                .showing
                .clone()
                .filter(|(e, _)| e.id != self.showing_id)
        {
            self.showing_id = e.id.clone();
            self.balloon_event(&e);
        }
        self.stale_note(now);
        // one stat (vstheme.rs)
        let was = std::mem::replace(&mut self.vs, vstheme::read(&self.data));
        if !std::ptr::eq(was, self.vs) && eq(&self.theme_name(), "vscode") {
            self.relook();
        }
        said_through(&mut self.said, &mut self.hold.seen, now);
        if self.hold.last.is_some() {
            self.clock_lines();
            self.lines_tick(now);
        }
        self.ticks += 1;
        if self.hold.last.is_some() {
            self.permits_tick();
            self.full_screen();
            self.open_tick();
            self.card_tick();
            self.compose_poll();
            self.skin_gone();
            if self.ticks.is_multiple_of(5) {
                self.fifth();
            }
            if self.drag.is_none() {
                self.redraw();
            }
            self.sync_shown();
            self.queue_stray();
            self.write_tick();
        }
        self.write_ui(false);
        let off = 1000 - ui::epoch_ms().rem_euclid(1000) + 30;
        self.tick_timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(off as u64),
            || with_app(|a| a.tick()),
        );
    }

    /// With no new snapshot for ui::STALE the last one stays drawn, and an
    /// error note put first in its header says since when: a line on the
    /// strip, the `!` box in Character view. The panel does not quit for it:
    /// a file the host cannot write for a while (a full drive, a program
    /// holding it) comes back, and three such exits had the host give up.
    /// A host that hung is ended by its own watchdog, and stdin's close then
    /// quits the panel. The next snapshot has no such note (App::taken).
    fn stale_note(&mut self, now: Instant) {
        let Some(at) = self.hold.last.as_ref().map(|l| l.at) else {
            return;
        };
        if !self.hold.stale(now) {
            return;
        }
        let mut notes: Vec<Value> = get(&self.snap, "header")
            .map_or_else(Vec::new, |h| model::list(h, "notes"))
            .into_iter()
            .cloned()
            .collect();
        if notes.iter().any(|x| s(x, "kind") == "stale") {
            return;
        }
        selflog::line("ui: no new snapshot for 20 s, the last one held");
        let since = clock::local_wall(at).format("%H:%M");
        let text = format!("the overlay has not updated since {since}");
        notes.insert(0, json!({ "kind": "stale", "tone": "error", "text": text }));
        let mut v = (*self.snap).clone();
        v["header"]["notes"] = notes.into();
        self.snap = Rc::new(v);
    }

    /// A new snapshot: the held settings it agrees with let go, the host's
    /// ui block, its commands and saids, the hotkeys and the theme.
    fn taken(&mut self, now: Instant) {
        // the Settings window can change the theme: the chip goes then, as
        // on a menu pick (App::choice)
        let theme = self.theme_name();
        self.snap = match self.cue.as_ref().is_some_and(|q| !q.patches.is_empty()) {
            // a demo's patches laid over (demo.rs)
            true => Rc::new(self.snap_now()),
            false => self
                .hold
                .last
                .as_ref()
                .map_or_else(|| Rc::new(Value::Null), |s| Rc::clone(&s.v)),
        };
        self.put_permits();
        self.keep_dropped(now);
        self.task_answered();
        self.sync_open();
        self.holds
            .release(get(&self.snap, "config").unwrap_or(&NULL), now);
        if theme != self.theme_name() {
            self.hide_chip();
        }
        win32::set_animations(&self.animations());
        let u = get(&self.snap, "ui").cloned().unwrap_or(Value::Null);
        let was = (self.host.console_win, self.host.closing);
        self.host = Host {
            spin: model::t(&u, "spin"),
            console_win: n(&u, "consoleWin") as isize,
            closing: model::t(&u, "closing"),
            claude_home: s(&u, "claudeHome"),
            tabs: model::list(&u, "tabs")
                .iter()
                .map(|t| (s(t, "sessionId"), s(t, "window")))
                .collect(),
        };
        let column_came = was.0 != self.host.console_win;
        if was != (self.host.console_win, self.host.closing) {
            selflog::line(&format!(
                "ui: console {}, closing {}",
                self.host.console_win != 0,
                self.host.closing
            ));
        }
        self.commands();
        self.saids(now);
        // the panelLines flip arrives here, before its events are picked
        self.sync_speaker();
        self.lines_taken();
        self.hotkeys();
        self.glitch_on_finish();
        // an ask the host has out (a tray Refresh, its own) pulses the
        // gauges too: the 16 ms frame draws them
        if self.spinning() {
            self.wake();
        }
        self.redraw();
        // a column just come up goes under the panel's windows at once
        if column_came && self.shown {
            self.stack();
        }
    }

    /// A new snapshot read for the skin's line events (events::Watch), each
    /// one offered to the picker (pick::Engine::emit). A P1 line whose chat
    /// moved on, or whose reload ask went, is done with (endIf), and so is
    /// a re-nag about that chat still waiting (pick::Engine::moved_on).
    /// The week's 5% step is the weekly talk's, not a line; with it up, the
    /// week's u75 or u90 of the same look goes unsaid, the talk says it.
    fn lines_taken(&mut self) {
        let at = pick::At {
            ms: ui::epoch_ms(),
            wall: &clock::local_wall,
        };
        let mut look = events::Look::of(&self.snap);
        let evs = self.watch.diff(&look, at.ms);
        look.last_work = self.watch.last_work();
        let talked = evs
            .iter()
            .filter(|e| e.id == "weekly")
            .filter_map(|e| e.usage.clone())
            .any(|u| self.talk_weekly(&u));
        let (skin, phrases) = speaking(&self.speaker, &self.anim, &self.phrases);
        let words = pick::Words::of(skin, phrases);
        // a demo with the skin's lines on: each event said, not diced
        let force = self.cue.as_ref().is_some_and(|q| q.lines);
        for mut e in evs {
            let week = e.usage.as_ref().is_some_and(|u| u.window == "week");
            if e.id == "weekly" || talked && week && matches!(e.id, "u75" | "u90") {
                continue;
            }
            e.force |= force;
            self.lines.emit(e, &words, &at);
        }
        if let Some(l) = self.line.as_ref().filter(|l| l.moved_on(&look))
            && self.said.as_ref().is_some_and(|x| x.said.kind == "line")
        {
            if let Some((key, _)) = &l.chat {
                self.lines.moved_on(key);
            }
            self.said = None;
        }
        self.look = look;
    }

    /// Each tick: the skin's line gone from the slot - its time up, done
    /// with, or a host's said in its place - ends (the 45 s gap counts from
    /// it); then the picker's next, if the slot is its: on the slot in the
    /// skin's voice, its mood held (mood::State::say). What lasts is
    /// written as it changes. The words are the skin's on show as the line
    /// is picked - in Panel view with the lines on the side card, the
    /// pick's (App::sync_speaker); a skin worn anew takes one already on the slot
    /// off (App::wear_skin), so no line speaks in the old voice. Never in a
    /// scene (cue.rs) or while the dialog is open (dialog.rs): only its
    /// lines speak.
    fn lines_tick(&mut self, now: Instant) {
        if self.scene_mutes() || self.talk.is_some() {
            return;
        }
        let at = pick::At {
            ms: ui::epoch_ms(),
            wall: &clock::local_wall,
        };
        let ours = self.said.as_ref().is_some_and(|x| x.said.kind == "line");
        if self.line.is_some() && !ours {
            self.line = None;
            self.speech = None;
            self.card_until = None;
            self.lines.ended(&at);
        }
        let live = match &self.said {
            None => None,
            Some(_) if ours => self.line.as_ref().map(|l| l.pri),
            Some(_) => Some(pick::Pri::Sys),
        };
        let (skin, phrases) = speaking(&self.speaker, &self.anim, &self.phrases);
        let words = pick::Words::of(skin, phrases);
        if let Some(l) = self.lines.pump(&self.look, &words, live, &at) {
            // for lines.log, taken before put_said borrows the app
            let worn = (skin.id().to_string(), skin.manifest.version.clone());
            let said = panel::Said {
                kind: "line".into(),
                tone: if l.pri == pick::Pri::P1 {
                    "warn"
                } else {
                    "dim"
                }
                .into(),
                text: l.text.clone(),
                about: String::new(),
                word: skin.voice().to_string(),
            };
            // the box's turns, each up and read, are how long it shows, its
            // own showing time the least; a turn past the pack's maxChars
            // pages as more boxes (the side card shows it whole)
            self.speech =
                speech::Speech::new(&l.text, at.ms, l.show_ms).map(|s| s.boxed(words.max));
            let end = self
                .speech
                .as_ref()
                .map_or(at.ms + l.show_ms, speech::Speech::end);
            // the side card's own end: the line read, never held for a chat
            let card = speech::Speech::new(&l.text, at.ms, l.show_ms.min(CARD_MS))
                .map_or(end, |s| s.end());
            self.card_until = Some(now + Duration::from_millis((card - at.ms).max(0) as u64));
            self.put_said(SaidSlot {
                id: String::new(),
                said,
                until: now + Duration::from_millis((end - at.ms).max(0) as u64),
            });
            self.mood.say(l.mood, at.ms + l.hold_ms);
            selflog::line(&format!("ui: line {} {}", l.id, l.pri.as_str()));
            selflog::said(&worn.0, &worn.1, l.id, &l.text);
            self.line = Some(l);
        }
        pick::save(&mut self.lines, &self.data.join(LINES_STATE), &at);
    }

    /// Each tick, but under the drive or in a scene: the clock's lines -
    /// morning once a day, its {count} the chats not at work or waiting,
    /// late once a night with the user there (input in the last minute) -
    /// and back, the user's return after 2 hours away with no chat at work
    /// (events::away_hours), each offered to the picker.
    fn clock_lines(&mut self) {
        if self.drive.is_some() || self.scene_mutes() || self.talk.is_some() {
            return;
        }
        let at = pick::At {
            ms: ui::epoch_ms(),
            wall: &clock::local_wall,
        };
        let idle = win32::idle_ms();
        let mut evs = Vec::new();
        if let Some(idle) = idle {
            let last = at.ms - idle;
            if let Some(hours) = events::away_hours(self.last_input, last, self.look.working()) {
                evs.push(events::Ev {
                    id: "back",
                    count: 1,
                    hours: Some(hours),
                    user: true,
                    ..events::Ev::default()
                });
            }
            self.last_input = last;
        }
        let present = idle.is_some_and(|i| i < events::MIN);
        evs.extend(self.lines.clock_events(&at, present));
        for e in evs.iter_mut().filter(|e| e.id == "morning") {
            e.n = Some(self.look.idle() as i64);
        }
        let (skin, phrases) = speaking(&self.speaker, &self.anim, &self.phrases);
        let words = pick::Words::of(skin, phrases);
        for e in evs {
            self.lines.emit(e, &words, &at);
        }
    }

    /// The user's own event - a poke, a drag - offered to the picker and,
    /// if it is said, on the slot at once rather than at the next tick.
    /// Never under the drive or in a scene.
    fn user_line(&mut self, ev: events::Ev) {
        if self.drive.is_some()
            || self.scene_mutes()
            || self.talk.is_some()
            || self.hold.last.is_none()
        {
            return;
        }
        let at = pick::At {
            ms: ui::epoch_ms(),
            wall: &clock::local_wall,
        };
        selflog::line(&format!("ui: {}", ev.id));
        let (skin, phrases) = speaking(&self.speaker, &self.anim, &self.phrases);
        let words = pick::Words::of(skin, phrases);
        self.lines.emit(ev, &words, &at);
        self.lines_tick(Instant::now());
        if self.drag.is_none() {
            self.redraw();
        }
    }

    /// The speech box as the HUD's box says it (App::say_content): not from
    /// the tile panel's strip, while the slot holds the skin's line, its
    /// turns moved on to now. A said gone from the slot takes the box with it.
    fn speech_view(&mut self, now: i64) -> Option<speech::View> {
        let v = self.line_view(now);
        v.filter(|_| !self.strip())
    }

    /// The skin's line as the slot holds it, its turns moved on to now,
    /// whether the HUD or the side card says it.
    fn line_view(&mut self, now: i64) -> Option<speech::View> {
        let said = self
            .said
            .as_ref()
            .map(|x| &x.said)
            .filter(|x| x.kind == "line");
        let Some(said) = said else {
            self.speech = None;
            return None;
        };
        let sp = self.speech.as_mut()?;
        sp.settle(now);
        Some(speech::View {
            voice: said.word.clone(),
            text: sp.part().to_string(),
            warn: said.tone == "warn",
        })
    }

    /// Show lines in Panel view: the skin's line on a
    /// card beside the panel (aside.rs) instead of only its marker.
    fn panel_lines(&self) -> bool {
        self.pref(Key::PanelLines).flag()
    }

    /// The skin's line goes on the side card (aside.rs): Show lines in Panel
    /// view and folded on, no HUD, no dialog, no scene's box
    /// (its click is the box's, App::cue_click), a line on the slot whose
    /// time on the card is not up (App::card_over).
    fn aside_line(&self) -> bool {
        self.panel_lines()
            && !self.card_over()
            && !self.hud_on()
            && self.talk.is_none()
            && !self.cue.as_ref().is_some_and(|q| q.up.is_some())
            && self.speech.is_some()
            && self.said.as_ref().is_some_and(|x| x.said.kind == "line")
    }

    /// The line's time on the side card is up (CARD_MS): one held for its
    /// chat is still on the slot, and the panel's marker has it again.
    fn card_over(&self) -> bool {
        self.card_until.is_some_and(|t| Instant::now() >= t)
    }

    /// The side card is up: its line, the panel shown, no view switch under
    /// way.
    fn aside_on(&self) -> bool {
        self.shown && self.fx.is_none() && self.aside_line()
    }

    /// The said the panel marks at its foot: the slot's, unless the side
    /// card says it (App::aside_line), so the marker steps aside for it.
    fn foot_said(&self) -> Option<&panel::Said> {
        let on = self.aside_line();
        self.said
            .as_ref()
            .map(|x| &x.said)
            .filter(|s| !(on && s.kind == "line"))
    }

    /// The turns the box's timer follows: App::turns, none while the side
    /// card says the line (App::aside_line) - it shows every turn at once,
    /// so only its slot's end (App::aside_end) is timed.
    fn timed(&mut self) -> Option<&mut speech::Speech> {
        if self.aside_on() { None } else { self.turns() }
    }

    /// When the side card's line's slot time is through (epoch ms), or its
    /// time on the card if that is sooner (App::card_over), so its fade
    /// out starts then and not at the tick that puts the said away.
    fn aside_end(&self) -> Option<i64> {
        let x = self.said.as_ref().filter(|_| self.aside_on())?;
        let until = self.card_until.map_or(x.until, |c| c.min(x.until));
        let left = until.saturating_duration_since(Instant::now());
        Some(ui::epoch_ms() + left.as_millis() as i64 + 1)
    }

    /// The box's timer: a single shot to its next turn - a scene's box's,
    /// else the skin line's (App::turns) - only while it shows - Character
    /// view, the panel shown, the box drawn - or the side card saying the
    /// skin's line (Show lines in Panel view) - and
    /// has one to come - the card, too, the slot's end (App::aside_end) - or
    /// the dialog's go node a move to make (dialog.rs);
    /// stopped otherwise, so an idle panel runs none.
    fn sync_speech(&mut self) {
        let now = ui::epoch_ms();
        let up = self.shown && !self.strip() && self.hud_shown;
        let on = (up && self.say_shown()) || self.aside_on();
        let wake = match &self.talk {
            // the dialog's: its next turn or stage. The box is no window
            // in the gap between turns and the pick's last beat (an empty
            // box), so it runs while the panel is up, drawn or not.
            Some(t) => t.wake().filter(|_| up),
            None => {
                let turn = self.timed().filter(|_| on).and_then(|sp| sp.wake());
                turn.or_else(|| self.aside_end())
            }
        };
        match wake {
            Some(t) => self.speech_timer.start(
                TimerMode::SingleShot,
                Duration::from_millis((t - now).max(1) as u64),
                || with_app(|a| a.speech_step()),
            ),
            None => self.speech_timer.stop(),
        }
    }

    /// A step of the box: a new turn drawn anew. A new turn under a move or
    /// size drag waits, the timer stopped, for the drag's end to draw it.
    fn speech_step(&mut self) {
        if self.talk.is_some() {
            self.talk_tick();
            return;
        }
        // a held line's time on the side card is up: the card fades, the
        // line stays on the slot
        if self.card_over() && self.aside.key.is_some() {
            self.redraw();
            return;
        }
        // the side card's line ran out: the card fades now, not at the tick
        if self.aside_on() {
            said_through(&mut self.said, &mut self.hold.seen, Instant::now());
            if self.said.is_none() {
                self.redraw();
            } else {
                // woken early: no turn to step (App::timed), the end again
                self.sync_speech();
            }
            return;
        }
        let now = ui::epoch_ms();
        let Some(sp) = self.timed() else {
            return;
        };
        if sp.settle(now) {
            if matches!(
                self.drag,
                Some(pointer::Drag::Move { .. } | pointer::Drag::Size(_))
            ) {
                self.speech_timer.stop();
            } else {
                self.redraw();
            }
            return;
        }
        self.sync_speech();
    }

    /// A click on the box: the next turn, else
    /// the line dismissed (pick::Engine::dismiss - three in 10 minutes
    /// back off the day). The slot's end follows the box's. A scene's box
    /// is its own (App::cue_click).
    pub(super) fn speech_click(&mut self) {
        if self.cue_click() {
            return;
        }
        let now = ui::epoch_ms();
        let Some(sp) = self.speech.as_mut() else {
            return;
        };
        match sp.click(now) {
            speech::Click::Next => {
                let end = sp.end();
                if let Some(x) = self.said.as_mut() {
                    x.until = Instant::now() + Duration::from_millis((end - now).max(0) as u64);
                }
            }
            speech::Click::Dismiss => self.line_dismiss(now),
        }
        self.redraw();
    }

    /// The skin's line put away, every turn left with it.
    pub(super) fn line_dismiss(&mut self, now: i64) {
        self.said = None;
        self.speech = None;
        self.line = None;
        let at = pick::At {
            ms: now,
            wall: &clock::local_wall,
        };
        self.lines.dismiss(&at);
        selflog::line("ui: line dismissed");
    }

    /// The host's commands for its panel (a shell's, the macOS menu's),
    /// each once: only those since its first panel started (--since), and
    /// none it says it has done (overlay-ui.json's done), which it drops -
    /// so a panel started again acts on those the last left.
    fn commands(&mut self) {
        let list: Vec<(i64, i64, String)> = model::list(&self.snap, "commands")
            .iter()
            .map(|c| (n(c, "id"), n(c, "at"), s(c, "verb")))
            .collect();
        self.done.retain(|id| list.iter().any(|c| c.0 == *id));
        for (id, at, verb) in list {
            if at <= self.since || !self.done.insert(id) {
                continue;
            }
            self.act(&verb, true);
        }
    }

    /// The host's saids on the panel (take_saids).
    fn saids(&mut self, now: Instant) {
        let Some(snap) = self.hold.last.as_ref() else {
            return;
        };
        take_saids(&mut self.said, &mut self.hold.seen, &snap.events, now);
    }

    /// A said on the panel in the place of the one there (put_said).
    fn put_said(&mut self, x: SaidSlot) {
        put_said(&mut self.said, &mut self.hold.seen, x);
    }

    /// Register-ChatOverlayHotkey, the console's and the next chat's: each
    /// registered anew when its words change. None under CHATQ_NOTRAY.
    fn hotkeys(&mut self) {
        let words = ["hotkey", "consoleHotkey", "nextHotkey"].map(|k| s(self.cfg(), k));
        for (k, (id, text)) in [trayicon::MAIN, trayicon::CONSOLE, trayicon::NEXT]
            .into_iter()
            .zip(words)
            .enumerate()
        {
            if self.keys[k] == text {
                continue;
            }
            self.keys[k] = text.clone();
            let Some(tray) = self.tray.as_mut() else {
                continue;
            };
            tray.unregister(id);
            match model::parse_hotkey(&text) {
                Err(e) => selflog::line(&format!("hotkey: {e}")),
                Ok(None) => {}
                Ok(Some(hk)) => {
                    if !tray.register(id, &hk) {
                        if id == trayicon::MAIN {
                            selflog::line(&format!("hotkey {text} is taken by another program"));
                            self.local_balloon(&format!("{text} is taken by another program - cyberdeck -Hotkey picks another"), 8000, "Info");
                        } else if id == trayicon::NEXT {
                            selflog::line(&format!(
                                "next hotkey {text} is taken by another program"
                            ));
                            self.local_balloon(&format!("{text} is taken by another program - cyberdeck -NextHotkey picks another"), 8000, "Info");
                        } else {
                            selflog::line(&format!(
                                "console hotkey {text} is taken by another program"
                            ));
                        }
                    }
                }
            }
        }
    }

    /// Every fifth tick: topmost again, the screens and the work area looked
    /// at, the controls re-placed, and the theme 'system' read again.
    fn fifth(&mut self) {
        if self.shown {
            self.stack();
        }
        let sig = screens_sig();
        let (work, monitor) = win32::monitor_of(self.h(PANEL));
        if sig != self.screens_sig || work != self.work || monitor != self.monitor {
            self.screens_sig = sig;
            self.work = work;
            self.monitor = monitor;
            selflog::line("ui screen: the screens changed");
            // the visor bends about the monitor: the windows drawn anew
            if self.hud_shown {
                self.redraw();
            }
            self.place();
        }
        if eq(&self.theme_name(), "system") {
            let dark = win32::system_dark();
            if dark != self.sys_dark {
                self.sys_dark = dark;
                self.relook();
            }
        }
    }

    /// The look changed under the panel, the theme's word as it was.
    fn relook(&mut self) {
        // the card too: what is written in its box is kept
        self.hide_chip();
        self.redraw();
    }

    /// Update-ChatOverlayFullScreen: out of a full screen's way, unless
    /// shown by hand during it. Driven, the drive's answer in the query's
    /// place, read as the real one is (win32::full_screen_of).
    fn full_screen(&mut self) {
        if self.st.hidden || self.host.closing {
            return;
        }
        // the flatline's own window covers the work area, and the query
        // counts it as another app's full screen: shown, it hid itself
        // for a second at a time. Its answer is not asked while it is up
        // (hidden for a real full screen it is not up, and the query runs)
        if self.visible[FLAT] && !self.full_hidden {
            return;
        }
        let full = if self.drive.is_some() {
            win32::full_screen_said(self.fake_full)
        } else {
            win32::full_screen()
        };
        if full {
            if !(self.full_hidden || self.full_kept) {
                self.full_hidden = true;
                selflog::line("ui: a full screen - out of its way");
            }
        } else {
            self.full_kept = false;
            if self.full_hidden {
                self.full_hidden = false;
                selflog::line("ui: the full screen is gone");
            }
        }
    }

    // ---- verbs -----------------------------------------------------------

    /// Invoke-ChatOverlayVerb: a verb from the host's commands
    /// (`from_host`), or one of the panel's own - its tray, menu, hotkey or
    /// buttons. The host's are carried out here; the rest go to it.
    fn act(&mut self, verb: &str, from_host: bool) {
        let (word, rest) = verb.split_once(' ').unwrap_or((verb, ""));
        // a column closed or gone is closed whatever the panel is doing
        if word == "queue" && rest == "off" {
            return self.queue_close();
        }
        if self.host.closing {
            // closing by hand: only a show, the hotkeys or the queue take it
            // back, the host's to do; the queue's are the console's verbs
            // there, which it hands back as `queue on` and `queue key`
            if !from_host && matches!(word, "show" | "hotkey" | "queue") {
                if word == "queue" {
                    self.grant_host();
                    self.cmd(if rest == "key" {
                        "console-key"
                    } else {
                        "console"
                    });
                } else {
                    self.cmd(word);
                }
            }
            return;
        }
        match word {
            "queue" => match rest {
                "on" => self.queue_open(None),
                "key" => self.queue_key(),
                "toggle" => self.queue_toggle(),
                _ => {}
            },
            "show" => {
                if self.st.hidden || self.full_hidden {
                    self.set_hidden(false);
                }
            }
            "hide" => {
                if !self.st.hidden {
                    self.set_hidden(true);
                }
            }
            "reset" => {
                self.st.x = None;
                self.st.y = None;
                self.place();
            }
            "hotkey" => {
                self.set_hidden(!(self.st.hidden || self.full_hidden));
            }
            "next" => self.next_chat(),
            // the column's pick: its card on the panel
            "write" if from_host => self.write_asked(),
            "collapse" | "expand" => {
                let c = word == "collapse";
                if c != self.st.collapsed {
                    self.set_collapsed(c);
                }
            }
            "disguise" | "skin" if PANEL_ONLY => {}
            "skin-refresh" | "demo" if PANEL_ONLY && from_host => {}
            "disguise" => self.disguise(rest),
            "skin" if from_host => self.host_skin(rest),
            // the Settings window's Refresh and Demo mode (settings/prefs.rs)
            "skin-refresh" if from_host => self.skin_verb("skin-refresh"),
            "demo" if from_host && self.cue.is_none() => self.demo(),
            _ if from_host => {}
            // the host starts the window, so it needs this panel's leave to
            // hand on: without it the Settings window's own raise is refused and
            // its taskbar button only flashes
            "phone" => {
                self.grant_host();
                self.cmd(word);
            }
            _ => self.cmd(if rest.is_empty() { word } else { verb }),
        }
    }

    /// The queue's column and the Phone alerts pages are the host's to bring
    /// forward (its console's `show`, its os_phone): this panel's leave
    /// to set the foreground handed to the host's process first.
    fn grant_host(&self) {
        if let Some(pid) = self.hold.last.as_ref().map(|s| s.pid).filter(|&p| p > 0) {
            crate::open::grant(&[pid as u32]);
        }
    }

    /// A line for the host (Send-ChatOverlayCommand): "<utc time> <verb>".
    /// Not one about a made-up row (`demo:` key) while a scene is on: the
    /// host has no such row, so its answer would be a refusal or a warn
    /// said of the key; the row is the scene's to keep (App::drop_row).
    fn cmd(&self, verb: &str) {
        if self.cue.is_some()
            && let Some(w) = verb.split(' ').find(|w| made_up(w))
        {
            selflog::line(&format!(
                "ui scene: {} of a made-up row kept off the host: {w}",
                verb.split(' ').next().unwrap_or("")
            ));
            return;
        }
        cmdline::send(&self.data, verb);
    }

    /// Set-ChatOverlayHidden.
    fn set_hidden(&mut self, on: bool) {
        if !on && self.full_hidden {
            self.full_kept = true;
        }
        self.full_hidden = false;
        self.st.hidden = on;
        self.save_place();
        self.sync_shown();
    }

    /// Set-ChatOverlayCollapsed.
    fn set_collapsed(&mut self, on: bool) {
        self.st.collapsed = on;
        // the stage's dialog ends where the strip takes its place; folded,
        // Character view keeps it, and unfolding it boots nothing in
        if self.strip() {
            self.talk_close();
        }
        self.hide_chip();
        self.save_place();
        self.redraw();
        self.queue_sync();
    }

    /// The menu (trayicon::menu_spec) from the state now, the tray icon's or
    /// the overlay's own.
    // Deferred: DEFERRED.md "The tray's ask items while the menu is open"
    fn menu(&self, tray: bool) -> Vec<trayicon::Item> {
        let header = get(&self.snap, "header").unwrap_or(&NULL);
        let ask = get(header, "ask").filter(|a| a.is_object());
        let snoozed = model::list(header, "snoozed");
        let version = self
            .hold
            .last
            .as_ref()
            .map_or(String::new(), |s| s.version.clone());
        trayicon::menu_spec(&trayicon::MenuIn {
            tray,
            queue_up: self.queue_up(),
            ask,
            scene_on: self.cue.is_some(),
            version: &version,
            hotkey_text: &self.keys[0],
            hotkey_held: self.tray.as_ref().is_some_and(|t| t.held(trayicon::MAIN)),
            skins: &self.skins,
            // disguised, the pick that comes back, not the built-in worn
            skin_on: if self.st.disguise.is_some() {
                &self.st.skin
            } else {
                self.anim.skin().id()
            },
            disguised: self.st.disguise.is_some(),
            snoozed: &snoozed,
            now_ms: ui::epoch_ms(),
        })
    }

    /// Demo mode: a console of its own holds the trigger menu, a key per
    /// scenario laid on this overlay as it is - its chats, settings and
    /// skin (tools/overlay_scene.py --menu --live, over `<data>/scene-in`:
    /// cue.rs); `p` there plays a scene. With no Python the user is
    /// asked to install it (demorun.rs). The director stands in for
    /// no host, so nothing it draws can fall behind the real one. Q, Esc or
    /// Ctrl+C there, the console closed or End demo (App::demo_end) gives
    /// the skin its lines back; the console stays for the director's log.
    #[cfg(windows)]
    fn demo(&self) {
        demorun::start(self.data.clone());
    }

    /// Its console is Windows' own: no demo mode elsewhere.
    #[cfg(not(windows))]
    fn demo(&self) {
        selflog::line("ui: demo mode not started: Windows only");
    }

    /// End demo: `scene ended` to the director first (overlay_scene.py
    /// stops its play on it), then the scene off as its own `end` would.
    fn demo_end(&mut self) {
        self.cue_send("ended");
        self.cue_line("end", ui::epoch_ms());
        self.redraw();
    }

    /// A pick in the menu: its verb, fixed as it opened. A skin pack is worn
    /// here; Settings... opens the window that holds every other setting.
    pub(crate) fn menu_pick(&mut self, name: &'static str, verb: &str) {
        selflog::line(&format!("ui: menu {name}"));
        match name {
            "skin-pack" if PANEL_ONLY => {}
            "skin-pack" if !verb.is_empty() => self.skin_verb(verb),
            "settings" => self.open_settings(),
            "demo" if verb == "end" => self.demo_end(),
            "row-open" | "row-read" | "snooze-pick" | "row-archive" | "task-show" | "task-go"
            | "task-clear" | "task-read" | "task-queue"
                if !verb.is_empty() =>
            {
                self.row_pick(name, verb)
            }
            _ if verb.is_empty() => {}
            _ => self.act(verb, false),
        }
    }

    /// Settings...: the Settings window, a process of its own, on the page it
    /// has or General (settings/launch.rs). The window is the answer; only a
    /// start that failed is said, in a balloon.
    #[cfg(windows)]
    fn open_settings(&mut self) {
        match crate::settings::launch::start(None, &self.data) {
            Ok(pid) => selflog::line(&format!("ui: settings window, pid {pid}")),
            Err(e) => {
                selflog::line(&format!("ui: settings window not started: {e}"));
                self.local_balloon(
                    &format!("Could not start the Settings window: {e}"),
                    10_000,
                    "warning",
                );
            }
        }
    }

    /// There is no Settings window on a Mac yet.
    // Deferred: DEFERRED.md "The Slint overlay on a Mac"
    #[cfg(not(windows))]
    fn open_settings(&mut self) {
        selflog::line("ui: no settings window on this system");
        self.local_balloon(
            "Settings has no window on a Mac yet. Edit config.json instead.",
            10_000,
            "warning",
        );
    }

    /// What the tray's window heard (trayicon::drain).
    pub(crate) fn tray(&mut self, ev: trayicon::Ev) {
        match ev {
            trayicon::Ev::Left => {
                let v = if self.st.hidden || self.full_hidden || self.host.closing {
                    "show"
                } else {
                    "hide"
                };
                self.act(v, false);
            }
            trayicon::Ev::Right => self.open_menu(true),
            trayicon::Ev::BalloonClick => {
                let kind = std::mem::take(&mut self.balloon.kind);
                if kind == "ask" {
                    self.act("queue on", false);
                }
            }
            trayicon::Ev::BalloonGone => self.balloon.kind.clear(),
            trayicon::Ev::Hotkey(trayicon::MAIN) => self.act("hotkey", false),
            trayicon::Ev::Hotkey(trayicon::DISGUISE) => self.act("disguise", false),
            trayicon::Ev::Hotkey(trayicon::NEXT) => self.act("next", false),
            trayicon::Ev::Hotkey(id) if trayicon::CARD_KEYS.iter().any(|k| k.0 == id) => {
                self.card_shortcut(id);
            }
            trayicon::Ev::Hotkey(_) => self.act("queue key", false),
            trayicon::Ev::Readd => {
                if let Some(t) = self.tray.as_mut() {
                    t.readd();
                }
            }
        }
    }

    /// One of the host's balloons up (Show-ChatOverlayBalloon's event).
    fn balloon_event(&mut self, e: &Event) {
        let ms = if e.ms > 0 { e.ms as u32 } else { 6000 };
        self.show_balloon(&e.title, &e.text, &e.icon, ms, &e.click);
    }

    /// One of the panel's own: titled Mk.5, as the host's are.
    fn local_balloon(&mut self, text: &str, ms: u32, icon: &str) {
        self.show_balloon("Mk.5", text, icon, ms, "");
    }

    fn show_balloon(&mut self, title: &str, text: &str, icon: &str, ms: u32, kind: &str) {
        // Character view shows no tray balloon at all; logged as dropped
        if self.hud_shown {
            selflog::line(&format!(
                "ui: balloon {} (character view, dropped)",
                if kind.is_empty() { "-" } else { kind }
            ));
            return;
        }
        self.balloon = Balloon {
            kind: kind.into(),
            title: title.into(),
            text: text.into(),
        };
        let up = self
            .tray
            .as_mut()
            .is_some_and(|t| t.balloon(title, text, icon, ms));
        // Logged whether or not the tray showed it, so a run with the tray
        // up still says which balloons came (the loopback reads this line).
        selflog::line(&format!(
            "ui: balloon {}{}",
            if kind.is_empty() { "-" } else { kind },
            if up { " (tray)" } else { "" }
        ));
    }

    // ---- showing and placing ---------------------------------------------

    fn want_shown(&self) -> bool {
        self.started
            && self.hold.last.is_some()
            && !self.st.hidden
            && !self.full_hidden
            && !self.host.closing
    }

    /// Set-ChatOverlayShown: the panel and its bar shown or hidden as its
    /// state says - placed first if it never was - the rest with them.
    /// The loading screen's clock from the first show at `now`, not the
    /// process's start; later shows leave it.
    fn stamp_loading(&mut self, now: i64) {
        if self.loading_stamped {
            return;
        }
        self.loading_stamped = true;
        if self.loading_at.is_some() {
            self.loading_at = Some(now);
            self.loaded_at = None;
        }
    }

    fn sync_shown(&mut self) {
        let want = self.want_shown();
        if want == self.shown {
            return;
        }
        self.shown = want;
        if want {
            if !self.placed {
                self.place();
            }
            self.banner_resume(ui::epoch_ms());
            self.layout(self.pos[PANEL]);
            self.stamp_loading(ui::epoch_ms());
            // the HUD flickers in from its first frame, drawn before shown
            if self.hud_on() {
                self.boot_start();
                self.redraw();
            }
            self.set_visible(PANEL, true);
            self.set_visible(BAR, self.bar_on());
            self.stack();
            selflog::line("ui: shown");
        } else {
            self.banner_hold(ui::epoch_ms());
            self.talk_close();
            self.close_menu("panel hidden");
            self.hide_chip();
            self.edges_shown = false;
            self.end_drag();
            self.hide_tip();
            self.aside.clear();
            self.aside_timer.stop();
            // what the log holds is old news when it shows again
            self.log.reset();
            for i in 0..COUNT {
                self.set_visible(i, false);
            }
            selflog::line("ui: hidden");
        }
        self.sync_mascot();
        self.sync_speech();
        self.queue_sync();
    }

    /// The mascot's timer on while the HUD shows (App::hud_on) and its
    /// atlas has frames to step, off otherwise - hidden, disguised (the
    /// tile panel draws no character), out of a full screen's way -
    /// and started again at a new face's fps (anim::tick); the menu open
    /// stops none of it.
    fn sync_mascot(&mut self) {
        let want =
            (self.shown && self.hud_on() && self.anim.animates()).then(|| self.anim.interval());
        let running = self
            .mascot_timer
            .running()
            .then(|| self.mascot_timer.interval());
        match anim::tick(running, want) {
            anim::Tick::Keep => {}
            anim::Tick::Start(every) => {
                self.mascot_timer
                    .start(TimerMode::Repeated, every, || with_app(|a| a.mascot_step()));
            }
            anim::Tick::Stop => self.mascot_timer.stop(),
        }
    }

    /// The mood switch: the true mood from the snapshot now
    /// (mood::State::now), its face on the mascot (Anim::set_mood). Run
    /// as the panel is drawn, so a new face's image takes the old one's
    /// place in the scene at once, letting the old sheet go, and the
    /// timer follows its fps (App::sync_mascot, after the draw). A change
    /// of the true mood is one log line. A scene's held mood is worn over
    /// it (cue.rs), else the open dialog's node's (dialog.rs). A new face
    /// on the stage starts its swap (App::swap_start).
    fn sync_mood(&mut self) {
        let ms = ui::epoch_ms();
        let mut now = self.mood.now(&self.snap, ms);
        if let Some(m) = self.cue.as_ref().and_then(|q| q.held(ms)) {
            now = mood::Now {
                mood: m,
                why: "a scene holds it",
            };
        } else if let Some(m) = self
            .talk
            .as_ref()
            .and_then(|t| t.mood.as_deref())
            .and_then(skin::Mood::parse)
        {
            now = mood::Now {
                mood: m,
                why: "the dialog holds it",
            };
        }
        let was = self.anim.mood();
        // a new face pops in on the stage, as the game's hologram does
        if self.anim.set_mood(now.mood) && self.hud_shown {
            self.swap_start(ms);
        }
        if now.mood != was {
            selflog::line(&format!(
                "ui: mood {}, the face {}: {}",
                now.mood.as_str(),
                self.anim.face().as_str(),
                now.why
            ));
        }
    }

    /// A Skin menu pick: `skin <id>` kept in the state and worn, a
    /// disguise let go with no line (pick_skin), or `skin-refresh`,
    /// data/skins/ read again and the kept one worn again, so a pack put
    /// back comes back.
    fn skin_verb(&mut self, verb: &str) {
        selflog::line(&format!("ui: {verb}"));
        if let Some(id) = verb.strip_prefix("skin ") {
            pick_skin(&mut self.st, id);
            self.save_place();
        } else {
            self.skins = skin::scan(&self.data);
        }
        self.wear_skin();
    }

    /// `skin <id>` from the host: a pack imported from VS Code
    /// (packcli's tell_overlay). data/skins/ is read again, and the pack
    /// worn as a Skin menu pick wears it, if it loads; else one line.
    fn host_skin(&mut self, id: &str) {
        self.skins = skin::scan(&self.data);
        if wearable(&self.skins, id) {
            self.skin_verb(&format!("skin {id}"));
        } else {
            selflog::line(&format!("ui: skin {id} from the host: no pack that loads"));
        }
    }

    /// Panel view and Character view - the disguise on and off - whatever
    /// skin is picked, the built-in included: `disguise` turns it over,
    /// `disguise on` and `disguise off` set it. On, Panel view: the tile
    /// panel alone in the built-in's voice and tray still, the pick kept
    /// in the state (put_on). Off, Character view: the HUD with
    /// the pick's character, the default standing in where its pack has
    /// gone as skin_gone has it, and its `unmask` line offered, forced
    /// past the gates (muted, not said), its {minutes} the disguise's.
    fn disguise(&mut self, rest: &str) {
        let on = match rest {
            "on" => true,
            "off" => false,
            _ => self.st.disguise.is_none(),
        };
        let now = ui::epoch_ms();
        if self.fx.is_some() {
            return;
        }
        // the menu shut: it was drawn for the view going
        self.close_menu("view switched");
        // a drag let go first: its origin is the old look's corner, and the
        // switch's window is both looks' union (App::save_at would keep it)
        if self.drag.is_some() {
            self.end_drag();
            self.tile = None;
        }
        let (corner, size) = self.panel_win();
        let old = (self.last_prims.clone(), corner, size);
        let was = self.hud_shown;
        if on {
            if put_on(&mut self.st, now) {
                selflog::line("ui: disguise on");
                self.save_place();
                self.wear_skin();
                if was && !self.hud_shown {
                    self.fx_start(old, None);
                }
            }
            return;
        }
        let Some(minutes) = take_off(&mut self.st, now) else {
            return;
        };
        selflog::line(&format!("ui: disguise off after {minutes} min"));
        self.save_place();
        self.wear_skin();
        if self.anim.skin().id() != self.st.skin {
            self.skins = skin::scan(&self.data);
        }
        // the switch to the HUD (fade.rs), the line once it is over
        if !was && self.hud_shown {
            self.fx_start(old, Some(minutes));
        } else {
            self.offer_unmask(Some(minutes));
        }
    }

    /// The state's skin on show - the built-in while disguised (worn) -
    /// the default where it does not load (one line,
    /// skin::load_or_default): the mascot on its mood at frame 0
    /// (Anim::set_skin), the phrases compiled again, the tray's still
    /// cut again, the old skin's line off the slot (lines_tick ends it),
    /// the lines' voice kept in step (sync_speaker), and the panel drawn.
    fn wear_skin(&mut self) {
        let skin = skin::load_or_default(&self.data, worn(&self.st));
        self.said.take_if(|x| x.said.kind == "line");
        // read again: Refresh may have changed the pack
        self.speaker = None;
        self.sync_speaker();
        self.phrases = mood::Phrases::of(&skin);
        self.dialog = talk::dialog(&skin);
        if let Some(t) = self.tray.as_mut() {
            t.set_art(trayicon::still_of(&skin));
        }
        self.anim.set_skin(skin);
        // the held rect was the old skin's art (App::hud_bar_check takes
        // the new one)
        self.bar_art = None;
        // an open dialog was in the old skin's voice
        self.talk_close();
        self.redraw();
        // the view may have changed with it: folded, only Panel view's strip
        // takes the queue's column
        self.queue_sync();
    }

    /// The lines' voice in Panel view: with the disguise on and Settings'
    /// Show lines in Panel view on, the state's skin's - loaded
    /// as skin::load_or_default has it - while the built-in stays worn,
    /// held only while it is another skin than the worn one and let go
    /// otherwise. Ids compared, the pack read from disk only on a change.
    /// On one, a line on the slot comes off, as App::wear_skin has it; the
    /// caller draws.
    fn sync_speaker(&mut self) {
        let want = Some(self.st.skin.as_str())
            .filter(|id| self.st.disguise.is_some() && self.panel_lines() && *id != skin::DEFAULT);
        if self.speaker.as_ref().map(|(id, ..)| id.as_str()) == want {
            return;
        }
        self.speaker = want.map(|id| {
            let skin = skin::load_or_default(&self.data, id);
            let phrases = mood::Phrases::of(&skin);
            (id.to_string(), skin, phrases)
        });
        self.said.take_if(|x| x.said.kind == "line");
    }

    /// The pack on show deleted while it shows: the default worn in its
    /// place, the state's skin kept, so Refresh or the next start brings
    /// it back. Every tick: one look for its skin.json.
    fn skin_gone(&mut self) {
        if self.anim.skin().gone() {
            self.skins = skin::scan(&self.data);
            self.wear_skin();
        }
    }

    /// A frame on: the mascot's prim moved to its cell in place, nothing
    /// else drawn or measured again. Not while a swap atlas plays: its
    /// frame is that prim, drawn by the stage at its own fps (hud::stage),
    /// and the new face waits at frame 0 for the redraw that ends the swap
    /// (App::redraw_hud) - so it starts there, never a step on.
    fn mascot_step(&mut self) {
        if self.swap_at.is_some() && self.anim.swap_len().is_some() {
            return;
        }
        self.anim.advance();
        if self.fx.is_none()
            && let Some(i) = self.built.as_ref().and_then(|b| b.mascot)
        {
            scene::set_clip(&self.scenes[PANEL], i, self.anim.art_clip());
        }
    }

    fn set_visible(&mut self, i: usize, on: bool) {
        if self.visible[i] == on {
            return;
        }
        self.visible[i] = on;
        let w = self.scenes[i].window();
        if on {
            if !self.cloak
                && (i == CHIP
                    || i == CARD
                    || i == ASIDE
                    || i == NOTES
                    || i == GAUGE
                    || i == QUESTS
                    || i == DONE
                    || i == LOG
                    || i == FLAT
                    || i == LOAD
                    || i >= MENU)
            {
                win32::cloak_until_painted(self.h(i));
            }
            let _ = w.show();
            // a window shown lands on top of the topmost band: under the
            // menu again
            if self.popup.is_some() && i < MENU {
                self.stack();
            }
        } else {
            let _ = w.hide();
        }
    }

    /// The windows shown, topmost in their order: the menu's levels, the
    /// deepest first, over the card over the chip over the bar (in Panel
    /// view the bar over those two, stack_order) over the edges over the
    /// panel over the HUD's box over the quests over the
    /// gauges. The panel (the character) is over the HUD's windows: one
    /// dropped under them could not be grabbed again with the mouse.
    fn stack(&self) {
        let top: Vec<HWND> = (MENU..COUNT)
            .rev()
            .chain(stack_order(self.hud_shown))
            .filter(|&i| self.visible[i])
            .map(|i| self.h(i))
            .collect();
        if !top.is_empty() {
            win32::stack_topmost(&top);
        }
        // the queue's column under all of them: the card, the chip, the bar
        // and the menus draw over it
        if let (Some(&last), Some((column, _))) =
            (top.last(), win32::other_window(self.host.console_win))
        {
            win32::under(column, last);
        }
    }

    /// Set-ChatOverlayPlacement: where it was left, while a corner of it
    /// is on some screen; else the main screen's top right.
    fn place(&mut self) {
        let wide = if self.sizes[PANEL].0 > 0 {
            self.sizes[PANEL].0
        } else {
            380
        };
        let tall = self.sizes[PANEL].1.max(24);
        let screens = win32::screens();
        let at = self.st.x.zip(self.st.y);
        let (mut x, mut y, moved) = model::placement(at, wide, tall, &screens);
        if let (true, Some((ox, oy))) = (moved, at) {
            selflog::line(&format!("ui: moved back onto a screen from {ox},{oy}"));
        }
        // the place kept is the panel's: the stage's top right on its own
        let dx = if self.hud_shown { self.hud_dx() } else { 0 };
        // model::placement asks only that a corner shows, and a stage
        // there may hang past the screen's edge: put back onto it, as at the
        // switch (App::stage_onto_screen)
        if self.hud_shown {
            let px = self.px();
            let (w, h) = (
                (hud::STAGE_W * px).ceil() as i32,
                (hud::STAGE_H * px).ceil() as i32,
            );
            let work = rect_of(win32::monitor_at(x + dx, y).0);
            let to = model::inside(x + dx, y, w, h, work);
            if to != (x + dx, y) {
                selflog::line(&format!(
                    "ui: the stage moved onto the screen from {},{y}",
                    x + dx
                ));
                (x, y) = (to.0 - dx, to.1);
            }
        }
        self.placed = true;
        if self.st.x != Some(x) || self.st.y != Some(y) {
            self.st.x = Some(x);
            self.st.y = Some(y);
            self.save_place();
        }
        self.layout((x + dx, y));
    }

    /// overlay-state.json, read and written back with the panel's own keys
    /// set, any other kept (Save-ChatOverlayState).
    fn save_place(&self) {
        let path = self.data.join("overlay-state.json");
        let v = place_json(read_json(&path), &self.st);
        ui::save(&path, &v.to_string());
    }

    /// The panel's height cap in units (Update-ChatOverlayMaxHeight): to
    /// the work area's foot, or during a top edge's drag up from its held
    /// foot to the area's top - never under a row (panel::cap_floor).
    fn cap(&self) -> f64 {
        let px = self.px();
        let row = self.built.as_ref().map_or(0.0, |b| b.row_h);
        let floor = panel::cap_floor(row);
        let area = rect_of(self.work);
        if let Some(pointer::Drag::Size(z)) = &self.drag
            && z.top
        {
            let max = model::height_cap(self.rect.y, area, px, floor, Some(z.bottom));
            return z.cap.max(max.min(z.want.unwrap_or(z.cap)));
        }
        model::height_cap(self.pos[PANEL].1, area, px, floor, None)
    }

    /// The panel drawn anew from the snapshot and the state, sized to it,
    /// and the rest placed by it.
    fn redraw(&mut self) {
        if !self.started || self.hold.last.is_none() {
            return;
        }
        self.sync_mood();
        let now_ms = ui::epoch_ms();
        let hud = self.hud_on();
        let entering = hud && !self.hud_shown;
        self.switch_look(hud);
        self.rescale();
        if entering && self.placed {
            self.stage_onto_screen();
        }
        let pulse = self.pulse();
        self.pulse_drawn = pulse;
        if hud {
            self.redraw_hud(now_ms);
            self.redrawn();
            return;
        }
        // read anew, as redraw_hud does: the setting comes by snapshot, or
        // is Windows' own
        self.motion = win32::animations_on();
        let spin = spin_step(self.ms());
        let inp = panel::Input {
            snap: &self.snap,
            look: self.look(),
            collapsed: self.strip(),
            max_rows: self.max_rows(),
            recent: self.recent_count(),
            cap: Some(self.cap()),
            now_ms,
            opacity: self.opacity(),
            pulse,
            still: !self.motion,
            swipe: self.swipe_now(),
            opening: self.wheel().map(|k| (k, spin_turn(spin))),
            pull: self.pull_now(),
            over: self.div_over.as_deref(),
        };
        let mut b = panel::build(&inp, &self.m);
        self.spin_drawn = self.wheel().map(|_| spin);
        // back in Panel view mid-open the frame loop may have stopped (the
        // HUD draws no wheel): start it, or the wheel stands still
        if self.wheel().is_some() {
            self.wake();
        }
        let prims = std::mem::take(&mut b.prims);
        self.put_panel(prims, b.width, b.height, None, (0, 0));
        self.built = Some(b);
        self.panel_log(now_ms);
        self.redrawn();
    }

    /// Marks of running agents in the picture just drawn move from here on, on
    /// a timer of their own: the panel's dots breathe, and the quest list's
    /// pips hop.
    fn marks_next(&mut self) {
        let moving = if self.hud_shown {
            scene::hops(&self.scenes[QUESTS])
        } else {
            scene::breathes(&self.scenes[PANEL])
        };
        if !self.shown || !moving {
            self.marks_timer.stop();
            return;
        }
        self.marks_timer.start(TimerMode::Repeated, MARKS_STEP, || {
            with_app(|a| a.marks_step())
        });
    }

    /// They go a step on in place, nothing laid out or measured again, till
    /// the overlay is hidden.
    fn marks_step(&mut self) {
        if !self.shown {
            self.marks_timer.stop();
            return;
        }
        let now = ui::epoch_ms();
        if self.hud_shown {
            scene::hop(&self.scenes[QUESTS], card::daemons::lift(now));
        } else {
            scene::breathe(&self.scenes[PANEL], card::daemons::breath(now));
        }
    }

    /// After either look's draw: the mascot's and the box's timers, the
    /// tray's dot, the satellites placed.
    fn redrawn(&mut self) {
        self.marks_next();
        self.sync_mascot();
        self.sync_speech();
        // the tray's dot in the state's colour, its tooltip the usage
        // (Set-ChatOverlayTrayColor): sent only when either changed
        let look = self.look();
        let dot = look.argb(model::tray_name(&self.snap));
        let tip = clock::tooltip(&self.snap, ui::epoch_ms(), &clock::local_wall);
        if let Some(t) = self.tray.as_mut() {
            t.set(dot, look.tray_ring, &tip);
        }
        self.chip_follow();
        if self.placed {
            self.layout(self.pos[PANEL]);
        }
    }

    /// A window's size in units at its own scale, set only when it changed.
    fn size_units(&mut self, i: usize, w: f64, h: f64) {
        let sc = f64::from(self.scenes[i].window().scale_factor());
        self.size_px(i, (w * sc).ceil() as i32, (h * sc).ceil() as i32);
    }

    fn size_px(&mut self, i: usize, w: i32, h: i32) {
        let (w, h) = (w.max(1), h.max(1));
        if self.sizes[i] != (w, h) {
            self.sizes[i] = (w, h);
            self.scenes[i]
                .window()
                .set_size(slint::PhysicalSize::new(w as u32, h as u32));
        }
    }

    /// A window's region from its parts in units, set only when it changed.
    fn region(&mut self, i: usize, parts: &[[f64; 4]]) {
        let sc = f64::from(self.scenes[i].window().scale_factor());
        let r = |v: f64| (v * sc).round() as i32;
        let rects: Vec<RECT> = parts
            .iter()
            .map(|p| RECT {
                left: r(p[0]),
                top: r(p[1]),
                right: r(p[0] + p[2]),
                bottom: r(p[1] + p[3]),
            })
            .collect();
        if self.regions[i].as_ref() != Some(&rects) {
            win32::set_region(self.h(i), Some(&rects));
            self.regions[i] = Some(rects);
        }
    }

    /// The panel's satellites placed by the panel's corner at `at`, and
    /// every window moved to its place in one go (win32::move_together).
    fn layout(&mut self, at: (i32, i32)) {
        // a card sent away with its row goes once its key's blink is over
        if self.card.going && self.key_wake(ui::epoch_ms()).is_none() {
            self.hide_chip();
        }
        self.reply_settle();
        if !self.started {
            return;
        }
        // the stage, bent for the corner it stands at: a drag moves it
        // without a redraw
        if self.hud_shown
            && self.fx.is_none()
            && self.placed
            && self.bent_at[PANEL] != Some(at)
            && self.stage_flat.is_some()
        {
            self.put_stage(at);
        }
        let px = self.px();
        let (pw, ph) = self.sizes[PANEL];
        self.rect = Rect::new(at.0, at.1, pw, ph);
        let mut to = self.pos;
        to[PANEL] = at;
        let look = self.look();
        let shown = self.shown;
        // the edges, round the panel; the HUD has none, its bar always up
        // in the stage's top strip - neither through the switch between
        // looks, its window both looks' union
        let hud = self.hud_shown;
        if hud {
            self.edges_shown = false;
        }
        let bar = self.bar_on();
        if shown && self.edges_shown {
            let r = model::edges_rect(self.rect, (controls::EDGE_OUT * px).round() as i32);
            let e = controls::edges(
                look,
                f64::from(r.w) / px,
                f64::from(r.h) / px,
                self.strip(),
                &self.hint,
            );
            self.size_px(EDGES, r.w, r.h);
            self.region(EDGES, &e.region);
            scene::show(&self.scenes[EDGES], e.prims);
            self.edge_hits = e.hits;
            to[EDGES] = (r.x, r.y);
        }
        // the bar, in the panel's top strip - or the HUD's bar
        // over the stage
        let target = match (shown && bar, hud) {
            (false, _) => None,
            (true, true) => Some(self.hud_bar_target()),
            (true, false) => self.controls_target().map(|(c, at)| (c, (at.x, at.y))),
        };
        if let Some((mut c, mut at)) = target {
            let prims = self.bar_prims(&c.prims);
            let sc = f64::from(self.scenes[BAR].window().scale_factor());
            let size = ((c.w * sc).ceil() as i32, (c.h * sc).ceil() as i32);
            let b = self.bend(BAR, prims, size, at, None, &|_, _| false);
            for hit in &mut c.hits {
                hit.1 = b.rect(hit.1);
            }
            for r in &mut c.region {
                *r = b.rect(*r);
            }
            at = b.origin;
            self.size_px(BAR, b.size.0, b.size.1);
            self.region(BAR, &c.region);
            scene::show(&self.scenes[BAR], b.prims);
            self.ctl = Some(c);
            to[BAR] = at;
        }
        // the chip over its row
        let mut placed = None;
        if shown && self.chip.visible && !self.chip.key().is_empty() {
            let work = rect_of(self.work);
            placed = self
                .chip
                .place(&self.m, work, px, look, self.opacity(), self.ms());
        }
        if let Some(p) = &placed {
            self.size_units(CHIP, p.w, p.h);
            self.region(CHIP, &p.region);
            scene::show(&self.scenes[CHIP], p.prims.clone());
            to[CHIP] = (p.x, p.y);
        }
        let chip_on = placed.is_some();
        self.placed_chip = placed;
        // the card beside the panel; Character view's slides in from where
        // it first shows
        if hud && !self.card_up && !self.chip.key().is_empty() {
            self.motion = win32::animations_on();
            self.card_since = self.motion.then(ui::epoch_ms);
            self.card.shown_at = Some(ui::epoch_ms());
        }
        // the open card's body enters when it first has its model
        if !self.card.open {
            self.card.body_at = None;
        } else if self.hud_shown && self.card.model.is_some() && self.card.body_at.is_none() {
            self.card.body_at = Some(ui::epoch_ms());
        }
        if shown {
            self.key_catch_up(ui::epoch_ms());
        }
        self.card_recall();
        self.choice_bind(ui::epoch_ms());
        let mut card = if shown { self.card_target() } else { None };
        // a choice taller than the view opens at its top
        if self.choice_opens(card.as_ref().map_or(0.0, |c| c.talk_opens)) {
            card = self.card_target();
        }
        let card_on = card.is_some();
        self.card_wake = card.as_ref().and_then(|c| c.wake);
        if let Some(c) = &card {
            self.card.talk_max = c.talk_max;
            // the view stays within the talk it has: an ask for earlier
            // messages leaves the scroll at the top, which grows (card_older).
            // A shut card is not one with a talk: Character view's compact
            // card has none, and the scroll a card is hidden at stays
            if self.card.open {
                self.card_clamp(c.talk_max);
            }
        }
        self.card.fold_hits = card.as_ref().map_or_else(Vec::new, |c| {
            c.prims
                .iter()
                .filter(|p| p.kind == 3 && p.id.starts_with("fold:"))
                .map(|p| p.id.to_string())
                .collect()
        });
        if let Some(c) = card {
            self.size_px(CARD, c.size.0, c.size.1);
            self.compose_place(&c.prims);
            self.choice_placed(&c.prims, c.at, ui::epoch_ms());
            scene::show(&self.scenes[CARD], c.prims);
            to[CARD] = c.at;
        }
        match self.card_wake {
            Some(t) => self.card_timer.start(
                TimerMode::SingleShot,
                Duration::from_millis((t - ui::epoch_ms()).max(16) as u64),
                || {
                    with_app(|a| {
                        a.hold_tick();
                        a.choice_tick(ui::epoch_ms());
                        if a.placed {
                            a.layout(a.pos[PANEL]);
                        }
                    })
                },
            ),
            None => self.card_timer.stop(),
        }
        // the skin's line on its card beside the panel
        let aside_on = self.aside_layout(&mut to);
        // the notes' strip above the panel
        let notes_on = self.notes_layout(&mut to);
        // the HUD's box beside the stage
        let say_at = if shown && hud && self.fx.is_none() {
            self.say_layout(self.rect)
        } else {
            None
        };
        if let Some(at) = say_at {
            to[SAY] = at;
        }
        // the gauges, fixed at the work area's top left, the quests at its
        // top right: where the visor left them standing (App::redraw_hud)
        to[GAUGE] =
            self.bent_at[GAUGE].unwrap_or_else(|| hud::gauge_corner(rect_of(self.work), px));
        to[QUESTS] = self.bent_at[QUESTS]
            .unwrap_or_else(|| hud::quests_corner(rect_of(self.work), self.sizes[QUESTS].0, px));
        // the quest-done banner at its left edge
        to[DONE] = self.bent_at[DONE].unwrap_or_else(|| banner::corner(rect_of(self.work), px));
        // the pickup log at its lower left
        to[LOG] = self.bent_at[LOG].unwrap_or_else(|| {
            let lpx = f64::from(self.scenes[LOG].window().scale_factor());
            picklog::corner(rect_of(self.work), lpx)
        });
        // the flatline over the whole work area
        to[FLAT] = (self.work.left, self.work.top);
        // the loading screen, low in the middle
        to[LOAD] = hud::loading_corner(
            rect_of(self.work),
            rect_of(self.monitor),
            f64::from(self.scenes[LOAD].window().scale_factor()),
        );
        // the stage's window reaches above its box by its pad
        let moves: Vec<(HWND, i32, i32)> = (0..COUNT)
            .filter(|&i| to[i] != self.pos[i] && (i == PANEL || shown))
            .map(|i| {
                let up = if i == PANEL { self.stage_pad.0 } else { 0 };
                (self.h(i), to[i].0, to[i].1 - up)
            })
            .collect();
        if !moves.is_empty() {
            win32::move_together(&moves);
        }
        self.pos = to;
        if shown {
            let say_was = self.visible[SAY];
            self.set_visible(BAR, bar);
            self.set_visible(SAY, say_at.is_some());
            self.set_say_shown(say_at.is_some());
            if say_at.is_some() && !say_was {
                self.stack();
            }
            self.set_visible(EDGES, self.edges_shown);
            let was = (self.visible[CHIP], self.visible[CARD]);
            self.set_visible(CHIP, chip_on);
            self.set_visible(CARD, card_on);
            self.card_up = card_on;
            if was != (chip_on, card_on) {
                self.stack();
            }
            let aside_was = self.visible[ASIDE];
            self.set_visible(ASIDE, aside_on);
            if aside_was != aside_on {
                self.stack();
            }
            let notes_was = self.visible[NOTES];
            self.set_visible(NOTES, notes_on);
            if notes_was != notes_on {
                self.stack();
            }
            // Character view's marks: the gauges, up whenever the stage is
            let marks = hud && self.fx.is_none();
            let gauge_was = self.visible[GAUGE];
            self.set_visible(GAUGE, marks && self.gauge_drawn);
            let quests_was = self.visible[QUESTS];
            self.set_visible(
                QUESTS,
                marks && (!self.quest_items.is_empty() || self.quest_drawn),
            );
            let done_was = self.visible[DONE];
            self.set_visible(DONE, marks && self.banner.is_some());
            let log_was = self.visible[LOG];
            // Panel view has the log for a new usage window, a disguise none
            let log = marks || !hud && self.fx.is_none() && self.st.disguise.is_none();
            self.set_visible(LOG, log && self.log_clear(to[LOG], say_at));
            let flat_was = self.visible[FLAT];
            self.set_visible(FLAT, marks && self.flat.is_some());
            let load_was = self.visible[LOAD];
            self.set_visible(LOAD, marks && self.load_drawn);
            if gauge_was != self.visible[GAUGE]
                || quests_was != self.visible[QUESTS]
                || done_was != self.visible[DONE]
                || log_was != self.visible[LOG]
                || flat_was != self.visible[FLAT]
                || load_was != self.visible[LOAD]
            {
                self.stack();
            }
        }
        // the queue's column beside what now stands where
        self.queue_place();
    }

    /// The notes' strip (notes.rs), drawn and put above the panel
    /// (model::notes_placement), under it where the screen's top is too
    /// near. True while it has a line to show: Panel view, the panel shown,
    /// no view switch under way.
    fn notes_layout(&mut self, to: &mut [(i32, i32); COUNT]) -> bool {
        if !self.shown || self.fx.is_some() || self.hud_shown {
            self.notes_items.clear();
            return false;
        }
        let n = notes::build(
            &notes::Input {
                snap: &self.snap,
                look: self.look(),
                said: self.foot_said(),
                now_ms: ui::epoch_ms(),
                wall: &clock::local_wall,
                opacity: self.opacity(),
            },
            &self.m,
        );
        if n.items.is_empty() {
            self.notes_items.clear();
            return false;
        }
        self.size_units(NOTES, n.w, n.h);
        self.region(NOTES, &n.region);
        scene::show(&self.scenes[NOTES], n.prims);
        let sc = f64::from(self.scenes[NOTES].window().scale_factor());
        let gap = (notes::GAP * sc).round() as i32;
        to[NOTES] = model::notes_placement(self.rect, self.sizes[NOTES], rect_of(self.work), gap);
        self.notes_items = n.items;
        true
    }

    /// The side card (aside.rs): the skin's line's turn on show, drawn and
    /// moved to the panel's side (aside::corner), its fade in or out the
    /// aside::Up's. Gone at once, no fade, where the panel is hidden, a
    /// view switch is under way or the HUD stands. True while it shows.
    fn aside_layout(&mut self, to: &mut [(i32, i32); COUNT]) -> bool {
        if !self.shown || self.fx.is_some() || self.hud_shown {
            self.aside.clear();
            self.aside_timer.stop();
            return false;
        }
        let now = ui::epoch_ms();
        let say = if self.aside_on() {
            self.line_view(now)
        } else {
            None
        };
        let look = self.look();
        let want = say.and_then(|v| {
            let sp = self.speech.as_ref()?;
            let face = aside::build(
                &aside::In {
                    turns: sp.turns(),
                    warn: v.warn,
                    look,
                    opacity: self.opacity(),
                },
                &self.m,
            );
            let key = aside::Key {
                text: sp.turns().join("\n"),
            };
            Some((key, face))
        });
        if want.as_ref().map(|w| &w.0) != self.aside.key.as_ref() {
            self.motion = win32::animations_on();
        }
        self.aside.to(want, self.motion, now);
        if let Some(f) = &self.aside.face {
            let (w, h) = (f.w, f.h);
            self.size_units(ASIDE, w, h);
            let sc = f64::from(self.scenes[ASIDE].window().scale_factor());
            let gap = (aside::GAP * sc).round() as i32;
            to[ASIDE] = aside::corner(self.rect, self.sizes[ASIDE], rect_of(self.work), gap);
        }
        self.aside_frame();
        self.aside.face.is_some()
    }

    /// The side card's prims at this moment; while its fade runs, the
    /// single shot to the next frame, and when a fade out is through, the
    /// window put away.
    fn aside_frame(&mut self) {
        let now = ui::epoch_ms();
        scene::show(&self.scenes[ASIDE], self.aside.prims(now));
        if self.aside.step(now) {
            self.aside_timer
                .start(TimerMode::SingleShot, Duration::from_millis(16), || {
                    with_app(|a| a.aside_frame())
                });
        } else {
            self.aside_timer.stop();
            if self.aside.key.is_none() && self.visible[ASIDE] {
                self.set_visible(ASIDE, false);
                self.stack();
            }
        }
    }

    /// The gauges' fill strength now (`pulse_at`): they pulse while a
    /// usage ask is out, where the again arrow turned (Update-ChatOverlaySpin).
    /// Character view's gauges do not pulse: their bars vanish and come
    /// back instead (stage.rs, redraw_hud).
    fn pulse(&self) -> f64 {
        pulse_at(self.spinning() && !self.hud_on(), self.ms())
    }

    /// The pickup log, its window at `at`, has lines to show and none of
    /// them would meet the speech box, placed at `say`: the box's drawn parts
    /// (its region), not its window's clear margins.
    fn log_clear(&self, at: (i32, i32), say: Option<(i32, i32)>) -> bool {
        let Some(log) = self.regions[LOG].as_ref().filter(|r| !r.is_empty()) else {
            return false;
        };
        let Some((x, y)) = say else { return true };
        let whole = [RECT {
            left: 0,
            top: 0,
            right: self.sizes[SAY].0,
            bottom: self.sizes[SAY].1,
        }];
        let boxed = self.regions[SAY].as_deref().unwrap_or(&whole);
        !log.iter().any(|a| {
            boxed.iter().any(|b| {
                at.0 + a.left < x + b.right
                    && x + b.left < at.0 + a.right
                    && at.1 + a.top < y + b.bottom
                    && y + b.top < at.1 + a.bottom
            })
        })
    }

    /// The chip's entry is a line of the pickup log: it stays one when its
    /// line has moved or gone, so the card holds its place.
    pub(super) fn is_log(&self, e: &chip::Entry) -> bool {
        self.hud_shown && e.row.get(picklog::MARK).is_some()
    }

    /// Where a log entry's line is drawn now, screen pixels: newer lines push
    /// it up under the card. Two may be one chat's, so it is found by its id.
    fn log_now(&self, e: &chip::Entry) -> Option<Rect> {
        if !(self.is_log(e) && self.visible[LOG]) {
            return None;
        }
        self.log_items
            .iter()
            .find(|it| it.row.get(picklog::MARK) == e.row.get(picklog::MARK))
            .map(|it| self.log_rect(it.rect))
    }

    /// The chip's entry is a quest row: one of the quest list's own items,
    /// by key and rect. The stage's tags may lie over the quest window and
    /// share a chat's key, and are not quests.
    fn in_quests(&self, e: &chip::Entry) -> bool {
        self.quest_now(e).is_some()
    }

    /// Where a quest's row is drawn now, screen pixels: a READ or UNREAD
    /// re-sorts the list under the card, so the row the chip found may
    /// have moved. Found by key: a stage tag of the same chat is no quest.
    pub(super) fn quest_now(&self, e: &chip::Entry) -> Option<Rect> {
        if !(self.hud_shown && self.visible[QUESTS] && e.quest) || self.is_log(e) {
            return None;
        }
        self.quest_items
            .iter()
            .find(|it| eq(&it.key, &e.key))
            .map(|it| self.quest_rect(it.rect))
    }

    /// The chip's entry is a gauge of the gauge window, by key and rect.
    fn in_gauges(&self, e: &chip::Entry) -> bool {
        self.hud_shown
            && self.visible[GAUGE]
            && self
                .gauge_items
                .iter()
                .any(|it| eq(&it.key, &e.key) && self.gauge_rect(it.rect) == e.rect)
    }

    /// The chip's entry is a line of the notes' strip, by key and rect.
    fn in_notes(&self, e: &chip::Entry) -> bool {
        !self.hud_shown
            && self.visible[NOTES]
            && self
                .notes_items
                .iter()
                .any(|it| eq(&it.key, &e.key) && self.notes_rect(it.rect) == e.rect)
    }

    /// The window rect, screen pixels, the card for `e` stands
    /// off: the quest window's for a quest, the gauge window's for a
    /// gauge, the notes' strip's for a note, else the panel's.
    fn entry_frame(&self, e: &chip::Entry) -> Rect {
        if self.is_log(e) {
            self.win_rect(LOG)
        } else if self.in_quests(e) {
            self.win_rect(QUESTS)
        } else if self.in_gauges(e) {
            self.win_rect(GAUGE)
        } else if self.in_notes(e) {
            self.win_rect(NOTES)
        } else {
            self.rect
        }
    }

    /// Get-ChatOverlayControlsTarget: the controls window's content, and
    /// where it goes: the bar alone in the panel's top strip (no box, so
    /// the placement gets none to make room for).
    fn controls_target(&self) -> Option<(controls::Controls, model::CtlAt)> {
        let px = self.px();
        let c = controls::build(&controls::In {
            look: self.look(),
            opacity: self.opacity(),
            panel_w: f64::from(self.rect.w) / px,
            collapsed: self.st.collapsed,
            queue: self.queue_mark(),
        });
        let r = |v: f64| (v * px).round() as i32;
        let size = ((c.w * px).ceil() as i32, (c.h * px).ceil() as i32);
        let at = model::controls_placement(
            self.rect,
            size,
            rect_of(self.work),
            0,
            false,
            r(controls::BAR_H),
            0,
            r(controls::BAR_INSET),
            r(controls::BAR_INDENT),
        );
        Some((c, at))
    }

    /// The card for the chip's row (Set-ChatOverlayCardPlacement): its face
    /// and window - size and corner, in screen pixels. None for a row whose
    /// card has nothing yet. In Character view the card is the HUD's
    /// (card::face_hud), slid in from the left; the last is when it next
    /// needs drawing, epoch ms: the slide's next frame, the quest tracker's
    /// (CardUp.quest), or a short bar's next step.
    /// What the talk's top line says of earlier messages (card::Older): an
    /// ask unanswered, one that failed, or the start passed with the wheel.
    fn card_older_line(&self, model: Option<&Value>) -> card::Older {
        if self.card.older_failed {
            card::Older::Failed
        } else if self.card.more_at.is_some() {
            card::Older::Loading
        } else if self.card.past_top && model.and_then(older_of).is_some_and(|(_, start)| start) {
            card::Older::Start
        } else {
            card::Older::More
        }
    }

    fn card_target(&self) -> Option<CardAt> {
        if self.popup.is_some() || self.chip.key().is_empty() || self.drag.is_some() {
            return None;
        }
        let e = self.chip.entry.as_ref()?;
        // a quest's card stands off its row where it is now, a log line's
        // off its line
        let moved = self
            .quest_now(e)
            .or_else(|| self.log_now(e))
            .filter(|r| *r != e.rect)
            .map(|rect| chip::Entry { rect, ..e.clone() });
        let e = moved.as_ref().unwrap_or(e);
        let said = self.said.as_ref().map(|x| &x.said);
        let modelv = self
            .card
            .model
            .as_ref()
            .filter(|_| eq(&self.card.key, &e.key));
        let now = ui::epoch_ms();
        let chara = self.hud_shown;
        let head = chara.then(|| {
            let c = hud::Colours::of(look::look("dark"), &self.anim.skin().manifest.colours);
            hud::hover_head(&c, &e.row, &self.snap, now, self.say.timed)
        });
        let open = self.card.open && eq(&self.card.key, &e.key);
        // Panel view's card opens as it comes (App::card_tick): until the
        // host's details are in it is not drawn, else its title alone
        // flashes up first. A gauge's or a notice's card is drawn from its
        // row alone (card::from_row) and no details ever come for it
        if !chara && open && modelv.is_none() && !card::from_row(&e.row) {
            return None;
        }
        // the quest tracker's motion, while it has any: the compact card
        // has no tracker to move
        let motion = modelv
            .filter(|_| chara && open)
            .and_then(|_| self.card.quest.motion(now, self.motion));
        let moving = motion.is_some();
        let px = f64::from(self.scenes[CARD].window().scale_factor());
        // from the snapshot's row, not the chip's: that one is as it was when
        // the pointer left the panel, and a reply clicked changes the state
        let replies = model::card_replies(self.row_of(&e.key).unwrap_or(&e.row));
        let compose = self.compose_view(&e.row);
        let ask = open
            .then(|| {
                let row = self.row_of(&e.key).unwrap_or(&e.row);
                (self.choice_view(row, now)).or_else(|| self.choice_lingers(row, modelv?, now))
            })
            .flatten();
        let answered = self.choice_answered(&e.row);
        // the same-file warning follows the row too
        let row = card::with_same_file(&e.row, self.row_of(&e.key));
        let inp = card::In {
            row: &row,
            model: modelv,
            open,
            said,
            look: if chara { look::hud_card() } else { self.look() },
            opacity: self.opacity(),
            now_ms: now,
            wall: &clock::local_wall,
            head,
            motion,
            scale: px,
            fx: None,
            gauge: card::Gauge::CARD,
            bare: chara && self.in_quests(e),
            scroll: self.card.scroll,
            open_runs: &self.card.folds,
            replies: &replies,
            reply_lit: self.card.reply_lit.as_deref(),
            reply_sent: self
                .card
                .reply_sent
                .as_ref()
                .filter(|r| eq(&r.0, &e.key))
                .map(|r| r.1),
            older: self.card_older_line(modelv),
            compose: compose.as_ref(),
            ask: ask.as_ref(),
            answered,
        };
        let c = card::build(&inp, &self.m)?;
        // a gauge's card is its keys alone: the gauge already says it
        // (a status box's is its note's card); a "(new chat)" row's card is
        // its NEW CHAT key alone, the row says the rest
        let keys_only = chara
            && (self.in_gauges(e) && eq(&model::s(&e.row, "kind"), "usage")
                || model::row_new(&e.row));
        let talk_max = c.talk.map_or(0.0, |t| t.max);
        let talk_opens = c.talk_opens();
        let w = if chara { c.hud_width() } else { card::WIDTH };
        // Character view's keys under the card (App::card_keys): the
        // window as wide as they need; a row with none has no keys' strip
        let ks: Vec<card::Key> = self
            .card_keys(&e.row)
            .into_iter()
            .map(|(id, letter, name, _)| card::Key {
                id,
                letter,
                name,
                lit: self.key_lit(id, now),
                hold: Self::held_key(id).then(|| self.hold_part(id, now)),
            })
            .collect();
        let keys = (chara && !ks.is_empty()).then(|| {
            // at their size before the card's zoom
            card::keys(
                &ks,
                if keys_only { 0.0 } else { c.height },
                &self.m,
                self.face,
                self.opacity(),
                1.0 / CARD_ZOOM,
            )
        });
        let cw = if keys_only { 0.0 } else { w };
        let w = keys.as_ref().map_or(cw, |k| cw.max(k.1));
        let h = if keys_only { 0.0 } else { c.height }
            + if keys.is_some() {
                card::KEYS_H / CARD_ZOOM
            } else {
                0.0
            };
        let size = ((w * px).ceil() as i32, (h * px).ceil() as i32);
        // in Character view the stage's window is wider than its character:
        // the card reaches back over that clear margin on the right, and on
        // the left over the room the character's art leaves clear; a quest's
        // card stands off the quest window, and a gauge's off the gauge
        // window, no pull
        // the gap and the pull are measured at the card's unzoomed scale, so
        // the card stands where it did against the panel and the character
        let at_px = px / CARD_ZOOM;
        let pull = if chara && !self.in_quests(e) && !self.in_gauges(e) && !self.is_log(e) {
            (
                (c.hud_pull_left(self.anim.art_left()) * at_px).round() as i32,
                (c.hud_pull(self.stage_marks.1) * at_px).round() as i32,
            )
        } else {
            (0, 0)
        };
        // e.rect is the row as it is drawn: in Character view the bent row
        let at = model::card_placement_pulled(
            self.entry_frame(e),
            e.rect,
            size,
            rect_of(self.work),
            (f64::from(model::CARD_GAP) * at_px).round() as i32,
            (0, 0),
            pull,
        );
        let tip = (f64::from(e.rect.y) + f64::from(e.rect.h) / 2.0 - f64::from(at.y)) / px;
        // the whole card takes the click that opens its chat (App::card_hit)
        let hit = scene::hit(
            "card",
            0.0,
            0.0,
            f64::from(size.0) / px,
            f64::from(size.1) / px,
            0.0,
            scene::HAND,
            0,
        );
        let Some(head) = &inp.head else {
            let (prims, _) = card::face(&c, self.look(), self.opacity(), at.left, tip);
            let face = CardAt {
                prims,
                size,
                at: (at.x, at.y),
                wake: self.choice_wake(now),
                talk_max,
                talk_opens,
            };
            return Some(face.close(hit, None, 0.0));
        };
        // a chat's and a gauge's card appear as the dialog's box does, from
        // the left whatever side of the stage it is on, whatever Windows'
        // animations say: the titles its line's appear, the body the
        // picker's entrance (the gauge's with its titles, in one step). A
        // marker's slides in
        let own = c.animates();
        let times = self.card.shown_at.map(|at| {
            let body = if c.usage { Some(at) } else { self.card.body_at };
            (at, body)
        });
        let (k, prims) = if own {
            let ap = times.map(|(at, body)| card::appear(at, body, now));
            (1.0, card::face_hud(&c, inp.look, head, self.opacity(), ap))
        } else {
            // the slide: from the left, whatever side of the stage it is on
            let k = slide(self.card_since, now);
            let prims = card::face_hud(&c, inp.look, head, self.opacity(), None);
            (k, fade::layer(&prims, k, (-SLIDE_DX * (1.0 - k), 0.0)))
        };
        // a timer short enough to move its bar by a unit in under a second
        // is drawn as it drains; a long one by the 1 s tick
        let span = head
            .bar
            .and(self.say.timed)
            .filter(|&(d, _)| d > now && eq(&s(&e.row, "kind"), "ask"))
            .map(|(d, from)| d - from);
        // the appear's next step, 30 a second as the dialog's, and none at rest
        let step = times
            .filter(|_| own)
            .and_then(|(at, body)| card::appear_wake(at, body, now));
        let wake = if k < 1.0 || moving {
            Some(now + 16)
        } else {
            let bar = span
                .map(|ms| ms / card::INNER as i64)
                .filter(|&per| self.motion && per < 1000)
                .map(|per| now + per.clamp(50, 1000));
            // a held key's spinner, 60 a second
            let held = self.card.hold.map(|_| now + 16);
            [step, bar, self.key_wake(now), held, self.choice_wake(now)]
                .into_iter()
                .flatten()
                .min()
        };
        // keys wider than the card: on the left of its row the card and the
        // keys stand at the window's right, against the row, the keys
        // reaching out left under it; on its right both start at the left
        let (card_dx, keys_dx) = match &keys {
            Some((_, kw)) if at.left => (w - cw, w - kw),
            _ => (0.0, 0.0),
        };
        let prims = if keys_only {
            Vec::new()
        } else {
            fade::layer(&prims, 1.0, (card_dx, 0.0))
        };
        let face = CardAt {
            prims,
            size,
            at: (at.x, at.y),
            wake,
            talk_max,
            talk_opens,
        };
        Some(face.close(hit, keys, keys_dx))
    }

    /// The chip gone, the card with it (Hide-ChatOverlayChip).
    fn hide_chip(&mut self) {
        // a reply's tooltip goes with it, and a mark line's: a window taken
        // from under a still pointer sends no leave
        if self.card.meta_tip.take().is_some() || self.card.reply_lit.is_some() {
            self.hide_tip();
        }
        self.compose_leave_now();
        self.choice_close();
        self.chip.hide();
        self.placed_chip = None;
        // a row pressed on the panel itself is no chip's to drop
        if self.tile.as_ref().is_none_or(|t| !t.panel) {
            self.tile = None;
        }
        if self.started {
            self.set_visible(CHIP, false);
            self.set_visible(CARD, false);
        }
        self.card_up = false;
        self.card_since = None;
        self.card_wake = None;
        self.card_timer.stop();
        self.card.open = false;
        self.card.shown_at = None;
        self.card.body_at = None;
        self.card.refused.clear();
        self.card.pressed.clear();
        self.card.going = false;
        // scroll, more and folds stay: the same chat's card coming back is
        // where it was (App::card_keep is for another chat's). What runs in
        // its background comes up folded on every card
        self.card.folds.retain(|k| k != card::daemons::KEY);
        self.card.more_at = None;
        self.card.past_top = false;
        self.card.older_failed = false;
        self.card.last_moved = None;
        self.card.reply_lit = None;
        self.card.reply_sent = None;
        self.card.hold = None;
        self.card_shortcuts(false);
    }

    /// The pointer come onto the card: it opens, for the chip's row. The
    /// tracker starts from the model if it came while the card was shut
    /// (card_tick).
    fn card_open(&mut self) {
        if self.card.open || !eq(&self.card.key, self.chip.key()) {
            return;
        }
        self.card.open = true;
        self.card_tick();
    }

    /// The scroll held within the talk drawn (`max`, card::Talk). A recall
    /// is spent only when the talk drawn held it: a shorter same-key
    /// card.json clamps it, and the fuller model after that still has it to
    /// put back (App::card_recall).
    fn card_clamp(&mut self, max: f64) {
        self.card.scroll = self.card.scroll.min(max);
        if self.card.recall == Some(self.card.scroll) {
            self.card.recall = None;
        }
    }

    /// A chat's kept scroll (App::card_keep) put back, once its card is open
    /// and its model has the pages it was left at: before that the model
    /// drawn may be an older one, or a compact card with no talk, and the
    /// clamp in App::layout to the talk drawn would take it.
    fn card_recall(&mut self) {
        if self.shown
            && self.card.open
            && eq(&self.card.key, self.chip.key())
            && let Some(r) = self.card.recall
            && let Some(m) = &self.card.model
            && (self.card.more == 0
                || older_of(m).is_some_and(|(asked, _)| asked >= self.card.more))
        {
            // it stays until App::layout has found the talk drawn long
            // enough to hold it
            self.card.scroll = r;
        }
    }

    /// The card up's scroll, pages and opened runs kept under its chat's
    /// key for the session, before the card is made over for another chat
    /// or its key cleared; a card at the newest with none of the rest keeps
    /// nothing. A card whose recall has not been put back yet keeps that.
    fn card_keep(&mut self) {
        if self.card.key.is_empty() {
            return;
        }
        let scroll = self.card.recall.unwrap_or(self.card.scroll);
        self.card.folds.retain(|k| k != card::daemons::KEY);
        if scroll <= 0.0 && self.card.more == 0 && self.card.folds.is_empty() {
            self.card_kept.remove(&self.card.key);
        } else {
            self.card_kept.insert(
                self.card.key.clone(),
                Kept {
                    scroll,
                    more: self.card.more,
                    folds: self.card.folds.clone(),
                },
            );
        }
    }

    /// The card's model asked of the host for the chip's row once, as the
    /// compact card shows, and asked again every 2 s while it is open;
    /// data/card.json read when it changed.
    fn card_tick(&mut self) {
        let key = self.chip.key().to_string();
        let row_ok = self
            .chip
            .entry
            .as_ref()
            .is_some_and(|e| model::card_row(&e.row));
        if key.is_empty() || !row_ok || self.popup.is_some() {
            self.card_keep();
            self.card.key.clear();
            self.choice_none();
            return;
        }
        // an ask for earlier messages with no answer in OLDER_WAIT: failed,
        // and the ask is back to what the model last said it had
        if self.card.more_at.is_some_and(|t| t.elapsed() >= OLDER_WAIT) {
            self.card.older_failed = true;
            self.card.more = self
                .card
                .model
                .as_ref()
                .and_then(older_of)
                .map_or(0, |(asked, _)| asked);
            self.card.more_at = None;
            self.layout(self.pos[PANEL]);
        }
        if !eq(&self.card.key, &key)
            || self.card.open && self.card.asked.is_none_or(|t| t.elapsed() >= CARD_AGAIN)
        {
            if !eq(&self.card.key, &key) {
                // a quest row's card is its box alone (card::In::bare): shut,
                // it draws nothing for the pointer to come onto, so it opens
                let bare =
                    self.hud_shown && self.chip.entry.as_ref().is_some_and(|e| self.in_quests(e));
                self.card_keep();
                // a chat left part way back comes up there again: its pages
                // and runs at once, its scroll when a model has the pages
                // (CardUp::recall)
                let kept = self.card_kept.get(&key);
                self.card = CardUp {
                    key: key.clone(),
                    more: kept.map_or(0, |k| k.more),
                    folds: kept.map_or_else(Vec::new, |k| k.folds.clone()),
                    recall: kept.map(|k| k.scroll),
                    since: Some(SystemTime::now()),
                    // a new card: its titles appear afresh
                    shown_at: self.hud_shown.then(ui::epoch_ms),
                    // Panel view skips the compact card: its details show
                    // at once, not when the pointer comes onto it
                    // a log line's too, as a quest row's, with its titles:
                    // the line does not name its chat
                    open: bare
                        || !self.hud_shown
                        || self.chip.entry.as_ref().is_some_and(|e| self.is_log(e)),
                    ..CardUp::default()
                };
            }
            self.card.asked = Some(Instant::now());
            // a VS Code task's is drawn from its row: the host has no more
            if !self
                .chip
                .entry
                .as_ref()
                .is_some_and(|e| model::row_task(&e.row))
            {
                self.cmd(&card_verb(&key, self.card.more));
            }
        }
        self.choice_look();
        // a scene's made-up row has no transcript for the host to read (its
        // `card` ask is kept off the host, App::cmd): its card's model is the
        // row's own `card`, set by the scene's patches, so a later patch moves
        // the tracker as a host's new answer would
        if self.cue.is_some() && made_up(&key) {
            let m = self
                .row_of(&key)
                .and_then(|r| r.get("card"))
                .filter(|m| m.is_object())
                .cloned();
            if let Some(m) = m.filter(|m| self.card.model.as_ref() != Some(m)) {
                self.card_took(m);
            } else {
                self.card_shown_late();
            }
            return;
        }
        let path = self.data.join("card.json");
        let at = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        // Character view waits for the host's answer to this card's own ask:
        // the file left by the last hover would fade the tracker in on a
        // list that may be out of date, and the answer then move it again
        let stale = self.hud_shown && at.zip(self.card.since).is_some_and(|(a, s)| a < s);
        if at.is_some() && at != self.card.read && !stale {
            self.card.read = at;
            if let Some(m) = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| card::model_of(&t, &key))
            {
                self.card_took(m);
            }
        } else if !stale {
            self.card_shown_late();
        }
    }

    /// A new model for the card up.
    fn card_took(&mut self, m: serde_json::Value) {
        // the todo list's changes start the tracker's motion; in Panel view
        // there is no tracker to move, and a shut card holds the model: its
        // fade would play unseen, so it starts when the card opens
        if self.hud_shown {
            if self.card.open {
                self.card.quest.update(&m, ui::epoch_ms(), self.motion);
            }
        } else {
            self.card.quest = card::Quest::default();
        }
        // an answer to the ask for earlier messages, or to a later one
        if older_of(&m).is_some_and(|(asked, _)| asked >= self.card.more) {
            self.card.more_at = None;
        }
        // a page that could not be read: failed now, and the depth back to 0,
        // not left to be asked again at the same depth every 2 s
        if self.card.more > 0 && older_unread(&m) {
            self.card.older_failed = true;
            self.card.more = 0;
            self.card.more_at = None;
        }
        self.card.model = Some(m);
        self.layout(self.pos[PANEL]);
        self.write_keys();
    }

    /// Panel view's card turned Character's, or a shut card opened: its
    /// model is already here, and the tracker shows from it now, not at the
    /// next write.
    fn card_shown_late(&mut self) {
        if !(self.hud_shown && self.card.open && self.card.quest.is_empty()) {
            return;
        }
        if let Some(m) = self.card.model.take() {
            self.card.quest.update(&m, ui::epoch_ms(), self.motion);
            self.card.model = Some(m);
            if !self.card.quest.is_empty() {
                self.layout(self.pos[PANEL]);
            }
        }
    }

    fn spinning(&self) -> bool {
        self.host.spin || self.spin_until.is_some_and(|t| Instant::now() < t)
    }

    // ---- screens ----------------------------------------------------------

    /// A screen change heard inside a window message: noted only.
    fn heard(&mut self) {
        let now = Instant::now();
        self.change = Some(self.change.map_or((now, now), |(first, _)| (first, now)));
    }

    /// The change re-placed once it has been quiet a while, and again
    /// while a window is still behind the new scale (the gate's
    /// screen_poll).
    fn screen_poll(&mut self) {
        let Some((first, last)) = self.change else {
            return;
        };
        if last.elapsed() < SETTLE {
            return;
        }
        // the menu shut: placed for the screens as they were
        self.close_menu("screen change");
        let (work, monitor) = win32::monitor_of(self.h(PANEL));
        self.work = work;
        self.monitor = monitor;
        self.dpi = win32::monitor_dpi(self.h(PANEL));
        self.screens_sig = screens_sig();
        // Windows moves a window itself for a new scale: read back, the
        // hidden ones too, so no later layout skips a move on a stale pos
        // (a bar hidden through the change)
        for i in 0..COUNT {
            let r = win32::window_rect(self.h(i));
            // the stage's own corner, not its window's
            let up = if i == PANEL { self.stage_pad.0 } else { 0 };
            self.pos[i] = (r.left, r.top + up);
        }
        self.sizes = [(0, 0); COUNT];
        self.stage_pad = (0, 0);
        self.bent_at = [None; COUNT];
        self.regions = Default::default();
        self.redraw();
        self.place();
        let behind = (0..MENU).any(|i| {
            win32::dpi(self.h(i)) != self.dpi
                || (f64::from(self.scenes[i].window().scale_factor()) - self.want_scale(i)).abs()
                    >= 0.001
        });
        if !behind || first.elapsed() >= GIVE_UP {
            selflog::line(&format!(
                "ui screen: change done, {} dpi, work area {}",
                self.dpi,
                win32::rect_text(work)
            ));
            self.change = None;
        } else {
            self.change = Some((first, Instant::now()));
        }
    }

    // ---- overlay-ui.json --------------------------------------------------

    fn under_way(&self) -> bool {
        !self.under_way_of().is_empty()
    }

    /// What is under way, by name, for overlay-ui.json's `underWay` and
    /// the panel's log ([under_way_line]).
    fn under_way_of(&self) -> Vec<&'static str> {
        [
            (self.pointer_in, "pointer"),
            (self.full_hidden, "full screen"),
            (self.drag.is_some(), "drag"),
            (self.tile.is_some(), "tile"),
            (self.pending(), "pending"),
            (self.opening.is_some(), "opening"),
            (self.popup.is_some(), "popup"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect()
    }

    fn pending(&self) -> bool {
        self.holds.resting(Key::Opacity).is_some() || self.holds.resting(Key::MaxRows).is_some()
    }

    /// The under-way line to log ([under_way_line]): only when the answer
    /// changed since the last one said, so each change is said once, with
    /// what holds it, and a host's restart held by it can be read back.
    fn under_way_news(&mut self) -> Option<String> {
        let said = under_way_line(&self.under_way_of());
        if said == self.under_way_said {
            return None;
        }
        self.under_way_said.clone_from(&said);
        Some(said)
    }

    /// overlay-ui.json: every 2 s, or at once when what it says changed.
    fn write_ui(&mut self, quick: bool) {
        if let Some(said) = self.under_way_news() {
            selflog::line(&said);
        }
        let r = self.rect;
        let mut v = ui::ui_json(
            self.under_way(),
            &self.hold.seen,
            &self.done,
            [r.x, r.y, r.w, r.h],
            self.column.at,
        );
        // Character view up: the alerts' Windows toast holds off, as the
        // tray balloon does (Test-ChatqCharacterView)
        v["hud"] = json!(self.hud_shown);
        if self.drive.is_some() {
            v["drawn"] = self.drawn();
        }
        let sig = v.to_string();
        let due = self
            .ui_at
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2));
        if sig == self.ui_sig && !due || quick && sig == self.ui_sig {
            return;
        }
        self.ui_sig = sig;
        self.ui_at = Some(Instant::now());
        v["at"] = json!(ui::epoch_ms());
        ui::save(&self.data.join("overlay-ui.json"), &v.to_string());
    }

    /// The side card as drawn, for a driven run's checks: whether it shows,
    /// its words (every turn, a space apart) and how many turns, whether its
    /// line is a warning, its screen rect and the fade under way (in, turn -
    /// one line's words to another's - out, or none).
    fn aside_drawn(&self) -> Value {
        let Some(k) = self
            .aside
            .key
            .as_ref()
            .filter(|_| self.aside.face.is_some())
        else {
            return json!({
                "shown": false, "text": "", "warn": false,
                "turns": 0, "rect": [0, 0, 0, 0], "fade": "",
            });
        };
        let turns: Vec<&str> = k.text.split('\n').collect();
        let (x, y) = self.pos[ASIDE];
        let (w, h) = self.sizes[ASIDE];
        json!({
            "shown": self.visible[ASIDE],
            "text": turns.join(" "),
            "warn": self.said.as_ref().is_some_and(|x| x.said.tone == "warn"),
            "turns": turns.len(),
            "rect": [x, y, w, h],
            "fade": match self.aside.fade {
                Some((aside::Fade::In, _)) => "in",
                Some((aside::Fade::Turn, _)) => "turn",
                Some((aside::Fade::Out, _)) => "out",
                None => "",
            },
        })
    }

    /// What is drawn, for a driven run's checks.
    fn drawn(&self) -> Value {
        let b = self.built.as_ref();
        json!({
            "shown": self.shown,
            "visible": self.visible,
            "collapsed": self.st.collapsed,
            "hidden": self.st.hidden,
            "fullHidden": self.full_hidden,
            "rows": b.map_or(0, |b| b.rows),
            "recent": b.map_or(0, |b| b.recent),
            "items": b
                .map_or(Vec::new(), |b| b.items.iter().map(|i| i.key.clone()).collect::<Vec<_>>())
                .into_iter()
                .chain(self.notes_items.iter().map(|i| i.key.clone()))
                .collect::<Vec<_>>(),
            "gauges": self.gauge_items.iter().map(|i| i.key.clone()).collect::<Vec<_>>(),
            "quests": self.quest_items.iter().map(|i| i.key.clone()).collect::<Vec<_>>(),
            "chip": self.chip.key(),
            // the chip's parts, then the card's replies that take a click,
            // which the drive's `click <id>` answers (App::reply_send)
            "acts": self
                .chip
                .acts
                .iter()
                .map(|a| a.id)
                // the row as the snapshot has it now, as App::reply_send reads it
                .chain(self.chip.entry.as_ref().into_iter().flat_map(|e| {
                    model::card_replies(self.row_of(&e.key).unwrap_or(&e.row))
                        .into_iter()
                        .filter(|r| !r.queued)
                        .map(|r| r.id)
                }))
                .collect::<Vec<_>>(),
            "hint": self.chip.hint.0,
            "card": if self.card_up { self.chip.key() } else { "" },
            // the card's fold chips (their hit ids) and the runs opened out
            "folds": self.card.fold_hits,
            "compose": if self.card_up { self.compose_drawn() } else { Value::Null },
            "open_runs": self.card.folds,
            "edges": self.edges_shown,
            "edge": self.hint,
            "balloon": { "title": self.balloon.title, "text": self.balloon.text, "kind": self.balloon.kind },
            "said": self.said.as_ref().map_or(String::new(), |x| x.said.text.clone()),
            "talk": self.talk.as_ref().map(|t| t.node.clone()),
            "say": self.say_drawn(),
            "aside": self.aside_drawn(),
            "theme": self.theme_name(),
            "look": self.look().name,
            "skin": self.anim.skin().id(),
            "hud": self.hud_shown,
            "opacity": self.opacity(),
            "maxRows": self.max_rows(),
            "recentCount": self.recent_count(),
            "auto": self.auto_choice(),
            "opening": self.opening.is_some(),
            "tip": self.tip.as_ref().and_then(|t| t.text()).unwrap_or(""),
            "menu": self.menu_drawn(),
            "pos": self.pos,
        })
    }
}

/// The screens' work areas and which is the main one, as one string.
fn screens_sig() -> String {
    win32::screens()
        .iter()
        .map(|(r, p)| {
            format!(
                "{},{},{},{}{}",
                r.x,
                r.y,
                r.w,
                r.h,
                if *p { "*" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// A panel for the tests: its windows the off-screen renderer's, never
/// started, so nothing is placed or shown; its data folder `name` under
/// the test exe's data/, as the other tests' scratch, emptied first. The
/// folder is `name.<pid>`: two runs of the same exe at once (another
/// session's cargo test, a second terminal) would otherwise empty each
/// other's folder under a test mid-way, and fail it at random.
#[cfg(test)]
fn test_app(name: &str) -> App {
    let root = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("data");
    // the folders of runs long over go, so the pid in the name does not pile
    // them up
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(|| {
        let old = Duration::from_secs(3600);
        for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let pid = n.rsplit_once('.').map(|(_, p)| p);
            let aged = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > old));
            if aged && pid.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    });
    let data = root.join(format!("{name}.{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let scenes = (0..COUNT).map(|_| scene::golden::scene().0).collect();
    let mut a = App::new(data, 0, scenes);
    // the startup loading screen is hud's own tests': a stage's frames here
    // are its own, none handed to the boot-in
    a.loading_at = None;
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test's folder is its run's own: another run of the same exe at once
    /// (its test_app) cannot empty it under the test, which failed the
    /// pointer tests at random whenever two cargo test runs overlapped.
    #[test]
    fn a_tests_data_folder_is_its_runs_own() {
        let a = test_app("data-folder-per-run");
        let n = a.data.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(n, format!("data-folder-per-run.{}", std::process::id()));
        assert!(a.data.is_dir());
    }

    /// The loading screen's clock starts at the first show, a late one too
    /// (a host that shows the panel seconds after the start); a second
    /// show leaves it.
    #[test]
    fn the_loading_screen_starts_at_the_first_show() {
        let mut a = test_app("loading-first-show");
        a.loading_at = Some(1_000);
        a.loaded_at = Some(1_200);
        a.stamp_loading(9_000);
        assert_eq!((a.loading_at, a.loaded_at), (Some(9_000), None));
        a.stamp_loading(20_000);
        assert_eq!(a.loading_at, Some(9_000), "a later show leaves it");
        let mut b = test_app("loading-first-show-over");
        b.stamp_loading(9_000);
        assert_eq!(b.loading_at, None, "over is over");
    }

    /// A press's move past the window's edge, as a swipe off the chip's ring
    /// makes: Slint asks is_resizable next, and starts no resize from a
    /// window that is not. Again after Slint has made it resizable, and the
    /// app's own sizes still land. A real window, never shown, in a child run
    /// of this test alone: a process has one winit event loop, and the
    /// glyphs' test needs it here.
    #[cfg(windows)]
    #[test]
    fn a_move_past_the_edge_starts_no_resize_by_hand() {
        const CHILD: &str = "CHATQ_TEST_RESIZE_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "app::tests::a_move_past_the_edge_starts_no_resize_by_hand",
                    "--test-threads=1",
                ])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(7), "{out:?}");
            return;
        }
        use winit::platform::windows::EventLoopBuilderExtWindows as _;
        let events = winit::event_loop::EventLoop::builder()
            .with_any_thread(true)
            .build()
            .unwrap();
        #[allow(deprecated)]
        let w = events
            .create_window(
                winit::window::Window::default_attributes()
                    .with_visible(false)
                    .with_active(false)
                    .with_decorations(false),
            )
            .unwrap();
        let moved = |x: f64, y: f64| winit::event::WindowEvent::CursorMoved {
            device_id: winit::event::DeviceId::dummy(),
            position: winit::dpi::PhysicalPosition::new(x, y),
        };
        for size in [(700, 300), (900, 400)] {
            let size = winit::dpi::PhysicalSize::new(size.0, size.1);
            let _ = w.request_inner_size(size);
            assert_eq!(w.inner_size(), size, "the app still sizes it");
            let (r, b) = (f64::from(size.width), f64::from(size.height));
            for (x, y) in [(-1.0, 20.0), (r + 1.0, 20.0), (20.0, -1.0), (20.0, b + 1.0)] {
                w.set_resizable(true);
                for (x, y) in [(0.0, 0.0), (20.0, 20.0), (r, b)] {
                    no_hand_resize(&w, &moved(x, y));
                }
                assert!(w.is_resizable(), "a move inside is left alone");
                no_hand_resize(&w, &moved(x, y));
                assert!(!w.is_resizable(), "past the edge at {x}, {y}");
            }
        }
        std::process::exit(7);
    }

    /// The under-way line names what is on, in under_way_of's order, or
    /// says nothing is.
    #[test]
    fn the_under_way_line_names_what_is_on() {
        assert_eq!(under_way_line(&[]), "ui: nothing under way");
        assert_eq!(
            under_way_line(&["popup", "pending"]),
            "ui: under way: popup, pending"
        );
        assert_eq!(under_way_line(&["pointer"]), "ui: under way: pointer");
    }

    /// write_ui's log (App::under_way_news): nothing for a fresh panel
    /// with nothing on, each change said once, the same answer again not.
    #[test]
    fn each_change_of_the_under_way_answer_is_said_once() {
        let mut a = test_app("under-way-news");
        assert_eq!(a.under_way_news(), None);
        a.pointer_in = true;
        assert_eq!(
            a.under_way_news().as_deref(),
            Some("ui: under way: pointer")
        );
        assert_eq!(a.under_way_news(), None);
        a.full_hidden = true;
        assert_eq!(
            a.under_way_news().as_deref(),
            Some("ui: under way: pointer, full screen")
        );
        a.pointer_in = false;
        a.full_hidden = false;
        assert_eq!(a.under_way_news().as_deref(), Some("ui: nothing under way"));
        assert_eq!(a.under_way_news(), None);
    }

    /// App::full_screen: the shell's "busy" answer, asked while the
    /// flatline's window is up, is that window's own, not another app's:
    /// it hides nothing, and the query runs again once the window is down.
    #[test]
    fn the_flatlines_own_window_is_no_full_screen() {
        let mut a = test_app("full-screen-flat");
        a.drive = Some(a.data.join("drive"));
        a.fake_full = Some(2);
        a.visible[FLAT] = true;
        a.full_screen();
        assert!(!a.full_hidden, "the flatline up: busy is its own");
        a.visible[FLAT] = false;
        a.full_screen();
        assert!(a.full_hidden, "no flatline: busy is another app's");
        a.fake_full = Some(5);
        a.full_screen();
        assert!(!a.full_hidden, "and it is gone when the full screen is");
    }

    /// The stage's box on the panel's monitor, screen pixels, and that
    /// monitor's work area (App::stage_onto_screen's own sums).
    fn stage_box(a: &App) -> ((i32, i32), Rect) {
        let size = (
            (hud::STAGE_W * a.px()).ceil() as i32,
            (hud::STAGE_H * a.px()).ceil() as i32,
        );
        (size, rect_of(win32::monitor_of(a.h(PANEL)).0))
    }

    /// A stage let go past the screen's foot comes back onto the screen
    /// (the switch into Character view did it alone before); one let go
    /// on it stays, and so does a panel in Panel view.
    #[test]
    fn a_stage_let_go_past_the_screens_edge_comes_back_onto_it() {
        let mut a = test_app("stage-let-go");
        let ((w, h), work) = stage_box(&a);
        let off = (work.right() - w / 2, work.bottom() - h / 2);
        let drag = |a: &mut App, to: (i32, i32)| {
            a.pos[PANEL] = to;
            a.drag = Some(pointer::Drag::Move {
                mx: 0,
                my: 0,
                x: 0,
                y: 0,
            });
            a.end_drag();
        };
        a.hud_shown = true;
        drag(&mut a, off);
        let want = model::inside(off.0, off.1, w, h, work);
        assert_ne!(want, off);
        assert_eq!(a.pos[PANEL], want, "back onto the screen");
        let on = (work.x + 5, work.y + 5);
        drag(&mut a, on);
        assert_eq!(a.pos[PANEL], on, "on it: left as it is");
        a.hud_shown = false;
        drag(&mut a, off);
        assert_eq!(a.pos[PANEL], off, "Panel view: not the stage's rule");
    }

    /// A start puts a stage kept past the screen's foot back onto it:
    /// model::placement asks only that a corner of the panel shows.
    #[test]
    fn a_start_puts_the_stage_back_onto_its_screen() {
        let mut a = test_app("stage-start");
        a.hud_shown = true;
        let ((w, h), work) = stage_box(&a);
        a.st.x = Some(work.right() - 100);
        a.st.y = Some(work.bottom() - 100);
        a.place();
        // the kept place is the panel's: the stage stands at x + hud_dx
        let (x, y) = (a.st.x.unwrap() + a.hud_dx(), a.st.y.unwrap());
        assert!(
            y + h <= work.bottom() && x + w <= work.right(),
            "the stage at {x},{y} on a work area {:?}",
            (work.x, work.y, work.right(), work.bottom())
        );
    }

    /// HUD size: config.json's hudSize where it is one of HUD_SIZES, else
    /// 150; Character view's HUD windows scale by it over 150 on the
    /// monitor's scale, Panel view and the chip at the monitor's; a menu
    /// pick is held and sent, one off the list is dropped.
    #[test]
    fn the_hud_size_scales_character_view_only() {
        let mut a = test_app("hud-size");
        a.dpi = 144;
        a.hud_shown = true;
        assert_eq!(a.hud_size(), 150);
        assert!((a.want_scale(SAY) - 1.5).abs() < 1e-9);
        a.snap = std::rc::Rc::new(json!({"config": {"hudSize": 100}}));
        assert_eq!(a.hud_size(), 100);
        for i in [SAY, GAUGE, QUESTS, DONE, LOG] {
            assert!((a.want_scale(i) - 1.0).abs() < 1e-9, "window {i}");
        }
        assert!(
            (a.want_scale(CARD) - CARD_ZOOM).abs() < 1e-9,
            "the card's zoom"
        );
        for i in [PANEL, BAR] {
            assert!((a.want_scale(i) - 1.5).abs() < 1e-9, "the character's {i}");
        }
        assert!((a.want_scale(CHIP) - 1.5).abs() < 1e-9);
        assert!((a.want_scale(EDGES) - 1.5).abs() < 1e-9);
        a.snap = std::rc::Rc::new(json!({"config": {"hudSize": 120}}));
        assert_eq!(a.hud_size(), 150, "off the list is the default");
        a.hud_shown = false;
        assert!((a.want_scale(PANEL) - 1.5).abs() < 1e-9, "Panel view");
        assert!(
            (a.want_scale(CARD) - 1.5 * CARD_ZOOM).abs() < 1e-9,
            "Panel view's card zoomed too"
        );
        a.hud_shown = true;
        let now = Instant::now();
        a.choice("hud:120", now);
        assert_eq!(a.hud_size(), 150, "off the list is dropped");
        a.choice("hud:200", now);
        assert_eq!(a.hud_size(), 200);
        assert!((a.want_scale(SAY) - 2.0).abs() < 1e-9);
        let sent = std::fs::read_to_string(a.data.join("overlay-cmd")).unwrap();
        assert!(sent.ends_with(" config hudSize 200\n"), "{sent}");
        assert_eq!(sent.lines().count(), 1);
    }

    /// Character size: config.json's characterSize, as the HUD size, scales
    /// the stage alone, not its bar; a menu pick is held and sent.
    #[test]
    fn the_character_size_scales_the_stage_not_its_bar() {
        let mut a = test_app("char-size");
        a.dpi = 144;
        a.hud_shown = true;
        assert_eq!(a.character_size(), 150);
        a.snap = std::rc::Rc::new(json!({"config": {"characterSize": 100, "hudSize": 200}}));
        assert_eq!(a.character_size(), 100);
        assert!((a.want_scale(PANEL) - 1.0).abs() < 1e-9, "the stage");
        assert!(
            (a.want_scale(BAR) - 1.5).abs() < 1e-9,
            "the bar at its default"
        );
        for i in [SAY, GAUGE, QUESTS, DONE, LOG] {
            assert!((a.want_scale(i) - 2.0).abs() < 1e-9, "the HUD's {i}");
        }
        assert!((a.want_scale(CARD) - 2.0 * CARD_ZOOM).abs() < 1e-9);
        assert!((a.want_scale(CHIP) - 1.5).abs() < 1e-9);
        a.snap = std::rc::Rc::new(json!({"config": {"characterSize": 120}}));
        assert_eq!(a.character_size(), 150, "off the list is the default");
        a.hud_shown = false;
        assert!((a.want_scale(PANEL) - 1.5).abs() < 1e-9, "Panel view");
        a.hud_shown = true;
        let now = Instant::now();
        a.choice("char:120", now);
        assert_eq!(a.character_size(), 150, "off the list is dropped");
        a.choice("char:50", now);
        assert_eq!(a.character_size(), 50);
        assert_eq!(a.hud_size(), 150, "the HUD's own untouched");
        assert!((a.want_scale(PANEL) - 0.5).abs() < 1e-9);
        let sent = std::fs::read_to_string(a.data.join("overlay-cmd")).unwrap();
        assert!(sent.ends_with(" config characterSize 50\n"), "{sent}");
        assert_eq!(sent.lines().count(), 1);
    }

    /// Under a Character size off 150 the bar still ends at the art's
    /// right edge: its width is taken at the bar window's scale, not the
    /// stage's.
    #[test]
    fn the_hud_bar_ends_at_the_art_under_any_character_size() {
        let mut a = test_app("char-size-bar");
        a.dpi = 96;
        a.hud_shown = true;
        a.snap = std::rc::Rc::new(json!({"config": {"characterSize": 100}}));
        a.rescale();
        assert!((a.px() - 2.0 / 3.0).abs() < 1e-6, "the stage at 100 %");
        a.rect = Rect::new(1000, 300, 400, 312);
        a.stage_marks.2 = [186.0, 121.0, 286.0, 309.0];
        let (bar, (x, y)) = a.hud_bar_target();
        let sc = f64::from(a.scenes[BAR].window().scale_factor());
        assert!((sc - 1.0).abs() < 1e-9, "the bar at its default");
        let art_right = 1000 + (400.0 * 472.0 / hud::STAGE_W).round() as i32;
        assert_eq!(x + (bar.w * sc).ceil() as i32, art_right);
        // its foot on the art's top, not lower by the scales' difference
        let art_top = 300 + (312.0 * 121.0 / hud::STAGE_H).round() as i32;
        assert_eq!(y + (bar.h * sc).ceil() as i32, art_top);
    }

    /// Panel view's bar is over the card and the chip, so nothing covers
    /// its buttons; Character view's keeps under them. The side card is
    /// under all three, over the edges and the panel, the notes' strip under
    /// the bar, and every window
    /// below the menus is in the order once.
    #[test]
    fn panel_views_bar_stacks_over_the_card_and_chip() {
        let at = |hud: bool, i: usize| stack_order(hud).iter().position(|&w| w == i).unwrap();
        assert!(at(false, BAR) < at(false, CARD) && at(false, BAR) < at(false, CHIP));
        assert!(at(true, CARD) < at(true, BAR) && at(true, CHIP) < at(true, BAR));
        for hud in [false, true] {
            for over in [BAR, CARD, CHIP] {
                assert!(at(hud, over) < at(hud, ASIDE));
            }
            assert!(at(hud, ASIDE) < at(hud, EDGES) && at(hud, ASIDE) < at(hud, PANEL));
            // the pickup log is under everything, the banner and the box too
            assert_eq!(at(hud, LOG), MENU - 1);
            // the notes' strip is right under the bar, over the panel
            assert!(at(hud, BAR) < at(hud, NOTES) && at(hud, NOTES) < at(hud, PANEL));
            let mut all = stack_order(hud).to_vec();
            all.sort_unstable();
            assert_eq!(all, (0..MENU).collect::<Vec<_>>());
        }
    }

    /// A quest swiped away in Character view puts its banner in the DONE
    /// window at the work area's left edge (banner::corner), bent and held
    /// inside the work area; Panel view takes it away and hides the window.
    #[test]
    fn the_done_banner_stands_at_the_left_edge_and_panel_view_ends_it() {
        let mut a = test_app("done-window");
        a.shown = true;
        a.hud_shown = true;
        a.placed = true;
        a.monitor = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        a.work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.pos[PANEL] = (700, 400);
        a.snap = std::rc::Rc::new(json!({"rows": [
            {"key": "a", "kind": "session", "provider": "claude", "status": "idle",
             "cwd": "C:/w/atlas", "project": "Atlas", "title": "Draw the map"}]}));
        a.done_start("a");
        assert!(a.banner.is_some());
        // a second in: its first frames are blank, as the capture's
        let now = ui::epoch_ms() + 1000;
        a.redraw_hud(now);
        assert!(a.banner.is_some(), "still on");
        let (at, size) = (a.bent_at[DONE].unwrap(), a.sizes[DONE]);
        assert_eq!(
            at.0,
            banner::corner(rect_of(a.work), 1.0).0,
            "the left edge"
        );
        let want = (0.44 * 1040.0) as i32;
        assert!((at.1 - want).abs() < 40, "{at:?} near the 44 % line");
        assert!(size.0 >= banner::size(banner::Kind::Done).0 as i32 && size.1 > 0);
        assert!(at.1 >= 0 && at.1 + size.1 <= 1040, "held in the work area");
        assert!(
            slint::Model::row_count(&a.scenes[DONE].get_prims()) > 0,
            "drawn"
        );
        a.visible[DONE] = true;
        // no real window to move
        a.placed = false;
        a.switch_look(false);
        assert!(a.banner.is_none());
        assert!(!a.visible[DONE], "hidden in Panel view");
    }

    /// A usage window begun anew has its line in Panel view too, where a
    /// chat's pickups have none; it goes after its time.
    #[test]
    fn a_new_usage_window_is_in_the_log_in_both_views() {
        for hud in [true, false] {
            let mut a = test_app(if hud { "window-hud" } else { "window-panel" });
            a.shown = true;
            a.hud_shown = hud;
            a.placed = true;
            a.monitor = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            };
            a.work = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            };
            a.pos[PANEL] = (700, 400);
            let now = ui::epoch_ms();
            let snap = |reset: i64, picks: Value| {
                std::rc::Rc::new(json!({
                    "rows": [{"key": "s:1", "kind": "session", "provider": "claude",
                              "status": "idle", "title": "Draw the map"}],
                    "pickups": picks,
                    "header": {"usage": [{"provider": "claude", "at": now, "windows": [
                        {"label": "5h", "percent": 40, "resetsAt": reset}]}]}}))
            };
            let draw = |a: &mut App, now: i64| {
                if hud {
                    a.redraw_hud(now);
                } else {
                    a.panel_log(now);
                }
            };
            a.snap = snap(now + 1000, json!([]));
            draw(&mut a, now);
            assert!(a.log.verbs().is_empty(), "none has begun");
            a.snap = snap(
                now + 5 * 3_600_000,
                json!([{"id": "p", "key": "s:1", "verb": "pushed", "what": "main",
                        "red": false, "at": 0}]),
            );
            draw(&mut a, now + 2000);
            assert!(a.log.verbs().contains(&"NEW 5H WINDOW"), "hud {hud}");
            assert_eq!(a.log.verbs().len(), if hud { 2 } else { 1 });
            assert!(a.log_clear(a.bent_at[LOG].expect("drawn"), None));
            draw(&mut a, now + 60_000);
            assert!(a.log.verbs().is_empty() && !a.log_clear(a.pos[LOG], None));
        }
    }

    /// The pickup log in its window at the lower left: what the first
    /// snapshot holds is old news; a new one shows, its line is an entry
    /// with its chat's row, under a stage row laid over it; a rest holds it
    /// past its time and brings the card with its titles, which follows the
    /// line as a newer one pushes it up; the speech box over it hides it;
    /// Panel view drops it. While a scene is on, real chats' lines do not show.
    #[test]
    fn the_pickup_log_shows_new_lines_and_panel_view_drops_them() {
        let mut a = test_app("pickup-log");
        a.shown = true;
        a.hud_shown = true;
        a.placed = true;
        a.monitor = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        a.work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.pos[PANEL] = (700, 400);
        let snap = |picks: &[&str]| {
            let picks: Vec<Value> = picks
                .iter()
                .map(|id| {
                    json!({"id": id, "key": "s:1", "verb": "pushed", "what": "main",
                           "red": false, "at": 0})
                })
                .collect();
            std::rc::Rc::new(json!({"rows": [
                {"key": "s:1", "kind": "session", "provider": "claude", "status": "idle",
                 "cwd": "C:/w/atlas", "project": "Atlas", "title": "Draw the map"}],
                "pickups": picks}))
        };
        let now = ui::epoch_ms();
        a.snap = snap(&["a"]);
        a.redraw_hud(now);
        assert!(a.log_items.is_empty(), "old news");
        assert!(!a.log_clear(a.pos[LOG], None), "nothing to show");
        a.snap = snap(&["a", "b"]);
        a.redraw_hud(now);
        assert_eq!(a.log_items.len(), 1);
        let (at, size) = (a.bent_at[LOG].unwrap(), a.sizes[LOG]);
        assert!(at.0 >= 0 && at.0 < 100, "at the left: {at:?}");
        assert!(at.1 + size.1 <= 1040 && at.1 > 700, "at the foot: {at:?}");
        a.pos[LOG] = at;
        a.visible[LOG] = true;
        let line = a.log_rect(a.log_items[0].rect);
        let e = a
            .entries()
            .into_iter()
            .find(|e| a.is_log(e))
            .expect("the line is an entry");
        assert_eq!((e.rect, e.quest, e.key.as_str()), (line, true, "s:1"));
        assert_eq!(a.entry_frame(&e), a.win_rect(LOG));
        assert!(!a.in_quests(&e) && a.quest_now(&e).is_none());
        // a stage row over the line has the pointer, the stage being over
        // the log
        let mid = (line.x + line.w / 2, line.y + line.h / 2);
        let unit = |v: i32| f64::from(v) / a.px();
        let tag = panel::Item {
            key: "s:2".into(),
            row: json!({"key": "s:2", "kind": "session"}),
            rect: [
                unit(line.x - a.pos[PANEL].0),
                unit(line.y - a.pos[PANEL].1),
                unit(line.w),
                unit(line.h),
            ],
            tile: None,
            tip: String::new(),
        };
        let had = std::mem::replace(&mut a.built.as_mut().expect("a stage").items, vec![tag]);
        let under: Vec<String> = a
            .entries()
            .into_iter()
            .filter(|e| e.rect.holds(mid.0, mid.1))
            .map(|e| e.key)
            .collect();
        assert_eq!(under, ["s:2", "s:1"]);
        a.built.as_mut().expect("a stage").items = had;
        // its card opens at once, titles and all, though the line names no
        // chat. The log is moved up, so that the card is not held at the
        // screen's foot
        a.pos[LOG] = (at.0, 500);
        let e = a
            .entries()
            .into_iter()
            .find(|e| a.is_log(e))
            .expect("the line is an entry");
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e.clone());
        a.card_tick();
        assert!(a.card.open, "open as it comes");
        let card = a.card_target().expect("the card");
        // (its title is being typed: hud::typed_at)
        let title = |t: &str| t.starts_with("Dr") && "Draw the map".starts_with(t);
        assert!(card.prims.iter().any(|p| title(&p.text)));
        // a newer line pushes it up: the card goes with it
        a.snap = snap(&["a", "b", "c"]);
        a.redraw_hud(now);
        a.pos[LOG] = (at.0, 500);
        let up = a.log_now(&e).expect("still its line");
        assert!(up.y < e.rect.y, "pushed up");
        let moved = a.card_target().expect("the card");
        assert_eq!(moved.at.1 - card.at.1, up.y - e.rect.y);
        // a rest on the log holds it past its time; off it, it goes
        a.pos[LOG] = a.bent_at[LOG].unwrap();
        let on = a.log_rect(a.log_items[0].rect);
        a.log_hold_check((on.x + on.w / 2, on.y + on.h / 2));
        a.redraw_hud(now + 60_000);
        assert_eq!(a.log_items.len(), 2, "held");
        a.log_hold_check((-5000, -5000));
        a.redraw_hud(now + 60_000);
        assert!(a.log_items.is_empty(), "aged out");
        a.hide_chip();
        a.log.reset();
        a.snap = snap(&["a"]);
        a.redraw_hud(now);
        a.snap = snap(&["a", "d"]);
        a.redraw_hud(now);
        let at = a.bent_at[LOG].unwrap();
        a.pos[LOG] = at;
        let line = a.log_rect(a.log_items[0].rect);
        // the speech box over its line, then clear of it
        a.sizes[SAY] = (400, 200);
        a.regions[SAY] = None;
        assert!(!a.log_clear(at, Some((line.x, line.y))));
        assert!(a.log_clear(at, Some((900, 100))));
        // a scene: the real chat's line goes
        a.cue = Some(cue::Cues::new(std::path::PathBuf::new()));
        a.redraw_hud(now);
        assert!(a.log_items.is_empty());
        a.cue = None;
        a.snap = snap(&["a", "d", "f"]);
        a.redraw_hud(now);
        assert_eq!(a.log_items.len(), 1);
        // no real window to move
        a.placed = false;
        a.switch_look(false);
        assert!(a.log_items.is_empty() && !a.visible[LOG]);
        a.switch_look(true);
        a.redraw_hud(now);
        assert!(a.log_items.is_empty(), "old news after Panel view");
    }

    /// A new quest whose row still shows its first prompt (`titled` false)
    /// waits for its AI title, else card::TITLE_WAIT, before its banner.
    #[test]
    fn a_new_quest_waits_for_its_ai_title() {
        let mut a = test_app("begun-titled");
        a.shown = true;
        a.hud_shown = true;
        a.placed = true;
        a.monitor = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        a.work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.pos[PANEL] = (700, 400);
        let row = |k: &str, t: &str, titled: bool| {
            json!({"key": k, "kind": "session", "provider": "claude", "status": "idle",
                   "cwd": "C:/w/atlas", "project": "Atlas", "title": t, "titled": titled})
        };
        a.snap = std::rc::Rc::new(json!({"rows": [row("a", "Draw the map", true)]}));
        let now = ui::epoch_ms();
        a.redraw_hud(now);
        a.snap = std::rc::Rc::new(json!({"rows": [
            row("a", "Draw the map", true), row("b", "hey can you name the", false)]}));
        a.redraw_hud(now + 10);
        assert!(a.banner.is_none(), "it waits for its title");
        a.snap = std::rc::Rc::new(json!({"rows": [
            row("a", "Draw the map", true), row("b", "Name the rivers", true)]}));
        a.redraw_hud(now + 2000);
        let (_, key, title, _) = a.banner.clone().expect("its banner");
        assert_eq!((key.as_str(), title.as_str()), ("b", "Name the rivers"));
        // one never titled: its first prompt, once the wait is up
        a.banner = None;
        a.snap = std::rc::Rc::new(json!({"rows": [
            row("a", "Draw the map", true), row("b", "Name the rivers", true),
            row("c", "fix it", false)]}));
        a.redraw_hud(now + 3000);
        a.redraw_hud(now + 3000 + card::TITLE_WAIT - 1);
        assert!(a.banner.is_none());
        a.redraw_hud(now + 3000 + card::TITLE_WAIT);
        assert_eq!(a.banner.as_ref().map(|b| b.2.as_str()), Some("fix it"));
    }

    /// A chat new to the quest list brings its NEW QUEST banner to the DONE
    /// window, not one the first snapshot brings; it plays after the
    /// quest-done banner on, and a fold ends them all.
    #[test]
    fn a_new_quest_brings_its_banner_and_the_first_snapshot_none() {
        let mut a = test_app("begun-window");
        a.shown = true;
        a.hud_shown = true;
        a.placed = true;
        a.monitor = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        a.work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.pos[PANEL] = (700, 400);
        let row = |k: &str, t: &str| {
            json!({"key": k, "kind": "session", "provider": "claude", "status": "idle",
                   "cwd": "C:/w/atlas", "project": "Atlas", "title": t})
        };
        a.snap = std::rc::Rc::new(json!({"rows": [row("a", "Draw the map")]}));
        let now = ui::epoch_ms();
        a.redraw_hud(now);
        assert!(
            a.banner.is_none(),
            "the first snapshot's rows are the start"
        );
        a.redraw_hud(now + 10);
        assert!(a.banner.is_none(), "nothing new");
        a.snap = std::rc::Rc::new(json!({"rows": [
            row("a", "Draw the map"), row("b", "Name the rivers")]}));
        a.redraw_hud(now + 20);
        let (kind, key, title, _) = a.banner.clone().expect("its banner");
        assert_eq!(
            (kind, key.as_str(), title.as_str()),
            (banner::Kind::New, "b", "Name the rivers")
        );
        // held, a second in: drawn at its corner, and not begun again
        a.redraw_hud(now + 1020);
        assert_eq!(
            a.banner.as_ref().map(|b| b.3),
            Some(now + 20),
            "not begun again"
        );
        assert!(
            slint::Model::row_count(&a.scenes[DONE].get_prims()) > 0,
            "drawn"
        );
        assert_eq!(
            a.bent_at[DONE].unwrap().0,
            banner::corner(rect_of(a.work), 1.0).0
        );
        // a restored tab the window lists late is no new quest
        let mut tab = row("t", "Old chat");
        tab["tab"] = json!(true);
        a.snap = std::rc::Rc::new(json!({"rows": [
            row("a", "Draw the map"), row("b", "Name the rivers"), tab]}));
        a.redraw_hud(now + 1025);
        assert!(a.begun_wait.is_empty(), "a listed tab is not begun");
        // a row gone and back - a delete the host refused - is no new quest
        a.snap = std::rc::Rc::new(json!({"rows": [row("b", "Name the rivers")]}));
        a.redraw_hud(now + 1030);
        a.snap = std::rc::Rc::new(json!({"rows": [
            row("a", "Draw the map"), row("b", "Name the rivers")]}));
        a.redraw_hud(now + 1040);
        assert_eq!(
            a.banner.as_ref().map(|b| (b.1.as_str(), b.3)),
            Some(("b", now + 20)),
            "a back is not begun"
        );
        a.done_start("b");
        assert_eq!(
            (a.banner.as_ref().map(|b| b.0), a.banners.len()),
            (Some(banner::Kind::New), 1),
            "a delete's waits its turn"
        );
        a.visible[DONE] = true;
        a.placed = false;
        a.switch_look(false);
        assert!(
            a.banner.is_none() && a.banners.is_empty() && !a.visible[DONE],
            "Panel view ends them"
        );
    }

    /// Three chats in the list, shown, for the banners' turns.
    fn banner_app(name: &str) -> App {
        let mut a = test_app(name);
        a.shown = true;
        a.hud_shown = true;
        let rows: Vec<_> = ["a", "b", "c", "d"]
            .iter()
            .map(|k| {
                json!({"key": k, "kind": "session", "provider": "claude", "status": "idle",
                       "cwd": "C:/w/atlas", "project": "Atlas", "title": k})
            })
            .collect();
        a.snap = std::rc::Rc::new(json!({ "rows": rows }));
        a
    }

    /// Banners take turns, each begun as the one before is over; a chat
    /// waits with its latest alone, and past banner::LINE_UP the oldest
    /// waiting goes. A new chat gone by its turn is skipped.
    #[test]
    fn banners_play_in_turn_three_at_most() {
        use banner::Kind::{Done, New};
        let mut a = banner_app("banner-turns");
        let on = |a: &App| a.banner.as_ref().map(|b| (b.0, b.1.clone()));
        let line = |a: &App| -> Vec<_> { a.banners.iter().map(|b| (b.0, b.1.clone())).collect() };
        let k = |s: &str| s.to_string();
        let now = ui::epoch_ms();
        a.begun_start("a", now);
        a.begun_start("b", now + 10);
        a.begun_start("c", now + 20);
        assert_eq!(on(&a), Some((New, k("a"))), "the first keeps its place");
        assert_eq!(line(&a), [(New, k("b")), (New, k("c"))]);
        a.done_start("b");
        assert_eq!(line(&a), [(New, k("c")), (Done, k("b"))], "one a chat");
        a.begun_start("d", now + 30);
        assert_eq!(line(&a), [(Done, k("b")), (New, k("d"))], "c, the oldest");
        // the first over, the next begins that moment, in full
        let end = now + hud::step_at(banner::BEGUN_END);
        a.redraw_hud(end - 1);
        assert_eq!(on(&a), Some((New, k("a"))));
        a.redraw_hud(end);
        assert_eq!(on(&a), Some((Done, k("b"))));
        assert_eq!(a.banner.as_ref().unwrap().3, end);
        // d left the list before its turn
        let rows = a.snap["rows"].as_array().unwrap()[..3].to_vec();
        a.snap = std::rc::Rc::new(json!({ "rows": rows }));
        a.redraw_hud(end + hud::step_at(banner::DONE_END));
        assert_eq!((on(&a), line(&a).len()), (None, 0));
    }

    /// Two chats new in one snapshot bring a banner each.
    #[test]
    fn two_new_quests_at_once_bring_two_banners() {
        let mut a = banner_app("banner-two");
        let all = a.snap.clone();
        a.snap = std::rc::Rc::new(json!({ "rows": all["rows"].as_array().unwrap()[..2] }));
        let now = ui::epoch_ms();
        a.redraw_hud(now);
        a.snap = all;
        a.redraw_hud(now + 10);
        assert_eq!(a.banner.as_ref().map(|b| b.1.as_str()), Some("c"));
        assert_eq!(a.banners.len(), 1);
        assert_eq!(a.banners[0].1, "d");
    }

    /// Hidden, as for another app's full screen, a banner stands still and
    /// none begins: both play once the overlay is back.
    #[test]
    fn a_banner_waits_out_a_hidden_overlay() {
        let mut a = banner_app("banner-hidden");
        let now = ui::epoch_ms();
        a.done_start("a");
        let at = a.banner.as_ref().unwrap().3;
        a.banner_hold(now + 2000);
        a.shown = false;
        a.begun_start("b", now + 3000);
        a.redraw_hud(now + 600_000);
        assert_eq!(a.banner.as_ref().unwrap().1, "a", "not over unseen");
        assert_eq!(a.banners.len(), 1, "nor the next begun");
        a.shown = true;
        a.banner_resume(now + 600_000);
        a.redraw_hud(now + 600_000);
        assert_eq!(
            a.banner.as_ref().unwrap().3,
            at + 598_000,
            "on from where it stood"
        );
        a.redraw_hud(at + 598_000 + hud::step_at(banner::DONE_END));
        assert_eq!(a.banner.as_ref().unwrap().1, "b");
        // one that came with none on: it begins at the show
        let mut a = banner_app("banner-hidden-new");
        a.shown = false;
        a.banner_hold(now);
        a.begun_start("c", now);
        assert!(a.banner.is_none());
        a.shown = true;
        a.banner_resume(now + 60_000);
        a.redraw_hud(now + 60_000);
        assert_eq!(a.banner.as_ref().unwrap().3, now + 60_000);
    }

    /// App::rescale puts each window at its App::want_scale through Slint's
    /// own scale factor, forgets what was drawn at the old one, and keeps
    /// the stage's top right: its corner moves by the change in hud_dx.
    #[test]
    fn a_rescale_keeps_the_stages_top_right() {
        let mut a = test_app("hud-rescale");
        a.dpi = 96;
        a.hud_shown = true;
        a.rescale();
        let x = a.pos[PANEL].0;
        let right = x + (hud::STAGE_W * a.px()).ceil() as i32;
        a.snap = std::rc::Rc::new(json!({"config": {"characterSize": 50}}));
        a.sizes[PANEL] = (1, 1);
        a.rescale();
        assert!((f64::from(a.scenes[PANEL].window().scale_factor()) - 1.0 / 3.0).abs() < 1e-6);
        assert!((f64::from(a.scenes[CHIP].window().scale_factor()) - 1.0).abs() < 1e-6);
        assert_eq!(a.sizes[PANEL], (0, 0));
        let right2 = a.pos[PANEL].0 + (hud::STAGE_W * a.px()).ceil() as i32;
        assert_eq!(right2, right);
        let x = a.pos[PANEL].0;
        a.rescale();
        assert_eq!(a.pos[PANEL].0, x, "no change, no move");
    }

    /// The Skin menu's pick round-trips through overlay-state.json: written
    /// with the panel's keys, the host's own kept, read back the same; no
    /// skin key, or an empty one, is the default.
    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn the_skin_round_trips_through_the_state() {
        let st = Place {
            x: Some(10),
            y: Some(-20),
            hidden: false,
            collapsed: true,
            skin: "mini".into(),
            disguise: None,
            queue: true,
        };
        let v = place_json(json!({"recentCount": 3, "skin": "old"}), &st);
        assert_eq!(v["recentCount"], json!(3), "the host's own key kept");
        assert_eq!(v["skin"], json!("mini"));
        assert_eq!(read_place(&v), st);
        let text = v.to_string();
        assert_eq!(read_place(&serde_json::from_str(&text).unwrap()), st);
        assert_eq!(read_place(&json!({})).skin, skin::DEFAULT);
        assert_eq!(read_place(&json!({"skin": ""})).skin, skin::DEFAULT);
        assert_eq!(read_place(&json!({"skin": 7})).skin, skin::DEFAULT);
    }

    fn mini_place() -> Place {
        Place {
            x: None,
            y: None,
            hidden: false,
            collapsed: false,
            skin: "mini".into(),
            disguise: None,
            queue: false,
        }
    }

    /// There is no Character only: the `bare` key an older state holds is
    /// not read, and written back it is gone, the other keys kept.
    #[test]
    fn an_old_bare_key_is_read_past_and_written_away() {
        let old = json!({"bare": true, "skin": "mini", "x": 4, "recentCount": 3});
        let st = read_place(&old);
        assert_eq!(st, read_place(&json!({"skin": "mini", "x": 4})));
        let v = place_json(old, &st);
        assert!(v.get("bare").is_none());
        assert_eq!((&v["skin"], &v["x"]), (&json!("mini"), &json!(4)));
        assert_eq!(v["recentCount"], json!(3));
        assert_eq!(read_place(&v), st);
    }

    /// There is no lock: the `locked` and `stageLocked` keys an older state
    /// (or the WPF panel) holds are not read, and written back they are
    /// gone, the host's own keys kept.
    #[test]
    fn an_old_states_lock_keys_are_ignored_and_dropped() {
        let old = json!({"locked": false, "stageLocked": true, "recentCount": 3});
        let st = read_place(&old);
        assert_eq!(st, read_place(&json!({"recentCount": 3})));
        let v = place_json(old, &st);
        assert!(v.get("locked").is_none() && v.get("stageLocked").is_none());
        assert_eq!(v["recentCount"], json!(3));
        assert_eq!(read_place(&v), st);
    }

    /// A fresh state - no file, or one with no `disguise` key - starts
    /// disguised, its since unknown, the pick kept and the built-in worn;
    /// written back, `disguise` true and no `disguiseAt`. `disguise` false
    /// is off, the pick worn.
    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn a_fresh_state_starts_disguised() {
        for v in [json!({}), Value::Null, json!({"skin": "mini"})] {
            let st = read_place(&v);
            assert_eq!(st.disguise, Some(0), "{v}");
            assert_eq!(worn(&st), skin::DEFAULT, "{v}");
            let w = place_json(v.clone(), &st);
            assert_eq!(w["disguise"], json!(true), "{v}");
            assert!(w.get("disguiseAt").is_none(), "{v}");
            assert_eq!(read_place(&w), st, "{v}");
        }
        assert_eq!(read_place(&json!({"skin": "mini"})).skin, "mini");
        let off = read_place(&json!({"skin": "mini", "disguise": false}));
        assert_eq!((off.disguise, worn(&off)), (None, "mini"));
        let on = read_place(&json!({"disguise": true, "disguiseAt": 5}));
        assert_eq!(on.disguise, Some(5));
    }

    /// The earlier 0.11.11 build's disguise - `skin` the default, the pack
    /// in `unmask`, since `unmaskAt` - reads as that pack picked and the
    /// disguise on since then, so the pack is not lost; written back, the
    /// old keys go. An `unmask` naming the default, or none, is no pack;
    /// beside a `disguise` key it is passed over.
    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn the_old_unmask_keys_migrate_to_the_pick_disguised() {
        let t = 1_800_000_000_000;
        let old = json!({"skin": "default", "unmask": "mini", "unmaskAt": t, "recentCount": 3});
        let st = read_place(&old);
        assert_eq!((st.skin.as_str(), st.disguise), ("mini", Some(t)));
        let v = place_json(old, &st);
        assert!(v.get("unmask").is_none() && v.get("unmaskAt").is_none());
        assert_eq!(
            (
                &v["skin"],
                &v["disguise"],
                &v["disguiseAt"],
                &v["recentCount"]
            ),
            (&json!("mini"), &json!(true), &json!(t), &json!(3))
        );
        assert_eq!(read_place(&v), st);
        for v in [json!({"unmask": "default"}), json!({"unmask": ""})] {
            let st = read_place(&v);
            assert_eq!(
                (st.skin.as_str(), st.disguise),
                (skin::DEFAULT, Some(0)),
                "{v}"
            );
        }
        let both = read_place(&json!({"skin": "zed", "unmask": "mini", "disguise": false}));
        assert_eq!((both.skin.as_str(), both.disguise), ("zed", None));
    }

    /// Disguise on and off, through overlay-state.json: on, `disguise`
    /// true with its since in `disguiseAt`, the pick unchanged and the
    /// built-in worn; read back the same; off, `disguise` false and no
    /// `disguiseAt`, the pick worn, the minutes rounded. Not twice.
    #[test]
    fn a_disguise_round_trips_through_the_state() {
        let t = 1_800_000_000_000;
        let mut st = mini_place();
        assert!(put_on(&mut st, t));
        assert_eq!((st.skin.as_str(), st.disguise), ("mini", Some(t)));
        assert_eq!(worn(&st), skin::DEFAULT);
        assert!(!put_on(&mut st, t + 1), "on already");
        let v = place_json(json!({"recentCount": 3}), &st);
        assert_eq!(
            (&v["skin"], &v["disguise"], &v["disguiseAt"]),
            (&json!("mini"), &json!(true), &json!(t))
        );
        let text = v.to_string();
        let mut back = read_place(&serde_json::from_str(&text).unwrap());
        assert_eq!(back, st);
        assert_eq!(take_off(&mut back, t + 150 * 1000), Some(3), "2.5 min");
        assert_eq!((worn(&back), back.disguise), ("mini", None));
        assert_eq!(take_off(&mut back, t), None, "off already");
        let v = place_json(v, &back);
        assert!(v.get("disguiseAt").is_none());
        assert_eq!(
            (&v["skin"], &v["disguise"], &v["recentCount"]),
            (&json!("mini"), &json!(false), &json!(3))
        );
        // a minute's part, a since unknown or ahead: at least 1
        for (since, at, want) in [
            (t, t + 20_000, 1),
            (0, t, 1),
            (t + 5, t, 1),
            (t, t + 89_999, 1),
        ] {
            let mut s = mini_place();
            s.disguise = Some(since);
            assert_eq!(take_off(&mut s, at), Some(want), "{since} -> {at}");
        }
    }

    /// The toggle on the built-in skin as on a pack: on, off and on again,
    /// the built-in worn throughout, its minutes given as it comes off.
    #[test]
    fn the_toggle_works_on_the_built_in_skin() {
        let mut st = read_place(&json!({}));
        assert_eq!(take_off(&mut st, 60_000), Some(1), "since unknown");
        assert_eq!((worn(&st), st.disguise), (skin::DEFAULT, None));
        assert!(put_on(&mut st, 60_000));
        assert_eq!((worn(&st), st.disguise), (skin::DEFAULT, Some(60_000)));
        assert_eq!(take_off(&mut st, 60_000 + 4 * events::MIN), Some(4));
        assert_eq!(st.skin, skin::DEFAULT);
    }

    /// A Skin menu pick while disguised is that pick, the disguise gone,
    /// so it shows - no unmask line.
    #[test]
    fn a_skin_menu_pick_lets_the_disguise_go() {
        let mut st = mini_place();
        assert!(put_on(&mut st, 1));
        pick_skin(&mut st, "zed");
        assert_eq!((worn(&st), st.disguise), ("zed", None));
        assert_eq!(take_off(&mut st, 2), None);
        let mut st = mini_place();
        assert!(put_on(&mut st, 1));
        pick_skin(&mut st, skin::DEFAULT);
        assert_eq!((worn(&st), st.disguise), (skin::DEFAULT, None));
    }

    /// The host's `skin <id>` (a pack imported from VS Code) wears a pack
    /// only if the scan has it and it loads: not a broken one, not one that
    /// is not there, not an empty id; the built-in always.
    #[test]
    fn a_host_skin_verb_wears_only_a_pack_that_loads() {
        let pack = |id: &str, broken: bool| skin::Pack {
            id: id.into(),
            name: id.into(),
            version: String::new(),
            broken: broken.then(|| skin::SkinError {
                file: "skin.json".into(),
                rule: "missing".into(),
            }),
        };
        let packs = [
            pack("default", false),
            pack("good", false),
            pack("bad", true),
        ];
        assert!(wearable(&packs, "good"));
        assert!(wearable(&packs, skin::DEFAULT));
        assert!(!wearable(&packs, "bad"), "broken");
        assert!(!wearable(&packs, "gone"), "not in the scan");
        assert!(!wearable(&packs, ""), "no id");
        assert!(!wearable(&[], "good"));
    }

    /// The Settings window's Refresh comes back through the host as a bare
    /// verb and reads data/skins/ again; every other bare verb from the host
    /// but Demo mode's, which would open its console here, is still dropped,
    /// and a panel-only build ignores both.
    #[test]
    fn the_host_may_refresh_the_skins_and_nothing_else_bare() {
        let mut a = test_app("host-bare-verbs");
        // a folder put there since: no pack that loads, listed all the same
        std::fs::create_dir_all(a.data.join("skins").join("late")).unwrap();
        let listed = |a: &App| a.skins.iter().any(|p| p.id == "late");
        assert!(!listed(&a));
        a.act("phone", true);
        a.act("restart-now", true);
        assert!(!a.data.join("overlay-cmd").exists());
        a.act("skin-refresh", true);
        assert_eq!(listed(&a), !PANEL_ONLY);
    }

    /// Unmasked with the pack gone meanwhile: the state keeps the pack's id
    /// as skin_gone does, and the default loads in its place with one
    /// line; its unmask line is the built-in's (pick's
    /// an_unmask_is_said_once_with_its_minutes).
    #[test]
    fn an_unmask_with_its_pack_gone_wears_the_default() {
        // under the test exe's data/, as the other tests' scratch; nothing
        // is made there, so the pack is not found
        let data = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("unmask-test");
        let mut st = mini_place();
        assert!(put_on(&mut st, 1));
        assert_eq!(take_off(&mut st, 1 + 10 * events::MIN), Some(10));
        let s = skin::load_or_default(&data, worn(&st));
        assert_eq!(
            (s.id(), s.notes.as_slice()),
            (
                skin::DEFAULT,
                &["skin mini: skins/mini: not found; using default".to_string()][..]
            )
        );
        assert_eq!(st.skin, "mini", "kept, so Refresh brings it back");
    }

    /// A said the panel had up when it was started again is not seen, so
    /// the host keeps it and the next panel shows it again for its whole
    /// time; the one it took the place of, and one shown its time through,
    /// are seen.
    #[test]
    fn a_said_outlives_a_restart_of_the_panel() {
        let said = |id: &str, at: i64| Event {
            id: id.into(),
            at,
            kind: "said".into(),
            text: id.into(),
            ms: 5000,
            ..Event::default()
        };
        let on = |slot: &Option<SaidSlot>| slot.as_ref().map(|x| x.id.clone());
        let t = Instant::now();
        let (mut slot, mut seen) = (None, BTreeSet::new());
        take_saids(&mut slot, &mut seen, &[said("9-1", 1), said("9-2", 2)], t);
        assert_eq!(on(&slot).as_deref(), Some("9-2"));
        assert_eq!(
            seen,
            BTreeSet::from(["9-1".to_string()]),
            "9-2 not seen yet"
        );
        // the panel started again 2 s on: the host dropped what it saw
        let t2 = t + Duration::from_secs(2);
        let (mut slot, mut seen) = (None, BTreeSet::new());
        take_saids(&mut slot, &mut seen, &[said("9-2", 2)], t2);
        assert_eq!(on(&slot).as_deref(), Some("9-2"), "shown again");
        assert!(
            slot.as_ref()
                .is_some_and(|x| x.until == t2 + Duration::from_secs(5))
        );
        assert!(seen.is_empty());
        take_saids(
            &mut slot,
            &mut seen,
            &[said("9-2", 2)],
            t2 + Duration::from_secs(1),
        );
        assert!(seen.is_empty(), "the same said, on already");
        // a newer one takes its place: 9-2 seen now
        take_saids(&mut slot, &mut seen, &[said("9-2", 2), said("9-3", 3)], t2);
        assert_eq!(on(&slot).as_deref(), Some("9-3"));
        assert_eq!(seen, BTreeSet::from(["9-2".to_string()]));
        said_through(&mut slot, &mut seen, t2 + Duration::from_millis(4999));
        assert_eq!(on(&slot).as_deref(), Some("9-3"), "still up");
        said_through(&mut slot, &mut seen, t2 + Duration::from_secs(5));
        assert!(slot.is_none());
        assert_eq!(seen, BTreeSet::from(["9-2", "9-3"].map(String::from)));
    }

    /// The gauges' pulse: 1.0 with no ask out; while one is, a cosine
    /// between 0.45 and 1.0 over 900 ms, in steps of 0.05, whole at the
    /// start of each cycle.
    #[test]
    fn the_gauges_pulse_only_while_an_ask_is_out() {
        for ms in [0, 137, 450, 899, 123_456] {
            assert_eq!(pulse_at(false, ms), 1.0, "{ms}");
        }
        assert_eq!(pulse_at(true, 0), 1.0);
        assert_eq!(pulse_at(true, 450), 0.45);
        assert_eq!(pulse_at(true, 900), 1.0, "a cycle is 900 ms");
        assert_eq!(pulse_at(true, 900 + 450), 0.45);
        let seen: Vec<f64> = (0..900).step_by(15).map(|ms| pulse_at(true, ms)).collect();
        assert!(seen.iter().all(|v| (0.45..=1.0).contains(v)), "{seen:?}");
        assert!(seen.iter().any(|&v| v != 1.0), "it moves");
        // a negative clock still lands in the cycle
        assert!((0.45..=1.0).contains(&pulse_at(true, -100)));
    }

    /// Character view's card: out at its start, linear to whole at 150 ms,
    /// whole for good after - and whole with no start (animations off).
    #[test]
    fn the_slide_rests_at_150() {
        assert_eq!(slide(Some(1000), 1000), 0.0);
        assert_eq!(slide(Some(1000), 1075), 0.5);
        assert_eq!(slide(Some(1000), 1000 + SLIDE_MS), 1.0);
        assert_eq!(slide(Some(1000), 9000), 1.0);
        assert_eq!(slide(Some(1000), 900), 0.0, "a clock behind the start");
        assert_eq!(slide(None, 1000), 1.0);
    }

    /// No new snapshot for 20 s: the last one stays, one error note first in
    /// its header, on the strip and as Character view's `!`, the host's own
    /// notes kept; the next snapshot takes it away. Nothing read yet, no note.
    #[test]
    fn a_stale_snapshot_is_held_and_said_until_the_next() {
        let mut a = test_app("stale-note");
        let t0 = Instant::now();
        let late = t0 + ui::STALE + Duration::from_secs(1);
        a.stale_note(late);
        assert!(a.snap.is_null(), "no snapshot yet");
        let host = |at: i64| {
            json!({ "schema": 1, "at": at, "rows": [{ "key": "s:1", "title": "one" }],
                "header": { "notes": [{ "kind": "leak", "tone": "warn", "text": "chrome grew" }] } })
            .to_string()
            .into_bytes()
        };
        let texts = |a: &App| -> Vec<String> {
            model::head_notices(&a.snap, 0, &clock::local_wall)
                .iter()
                .map(|r| s(r, "text"))
                .collect()
        };
        let alert = |a: &App| {
            hud::status_boxes(&a.snap, 0)
                .iter()
                .any(|b| b.kind == hud::BoxKind::Alert)
        };
        let at = ui::epoch_ms();
        assert!(a.hold.take(Some(&host(at)), t0));
        a.taken(t0);
        a.stale_note(t0 + ui::STALE);
        assert_eq!(texts(&a), ["chrome grew"], "20 s is not yet stale");
        assert!(!alert(&a));
        a.stale_note(late);
        a.stale_note(late + Duration::from_secs(1));
        let said = format!(
            "the overlay has not updated since {}",
            clock::local_wall(at).format("%H:%M")
        );
        assert_eq!(texts(&a), [said.as_str(), "chrome grew"], "said once");
        assert!(alert(&a));
        assert_eq!(model::list(&a.snap, "rows").len(), 1, "the rows stay");
        assert!(a.hold.take(Some(&host(at + 1)), late));
        a.taken(late);
        a.stale_note(late);
        assert_eq!(texts(&a), ["chrome grew"], "back");
        assert!(!alert(&a));
    }

    /// `text` on the said slot as the skin's line (`tone`), and its turns on
    /// the box's clock, for the side card's tests.
    fn say_line(a: &mut App, text: &str, tone: &str) {
        a.said = Some(SaidSlot {
            id: String::new(),
            said: panel::Said {
                kind: "line".into(),
                tone: tone.into(),
                text: text.into(),
                about: String::new(),
                word: "Voice".into(),
            },
            until: Instant::now() + Duration::from_secs(60),
        });
        a.speech = speech::Speech::new(text, ui::epoch_ms(), 0);
    }

    fn panel_lines_on(a: &mut App, on: bool) {
        let v = if on { "on" } else { "off" };
        a.snap = json!({ "config": { "panelLines": v } }).into();
    }

    /// The side card says a skin's line only with `panelLines` on, in Panel
    /// view, folded or not, and the line's marker steps aside for it alone.
    #[test]
    fn the_card_says_the_line_only_with_panel_lines_on() {
        let mut a = test_app("aside-option");
        say_line(&mut a, "Hello.", "dim");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, false);
        assert!(!a.aside_on());
        assert_eq!(a.foot_said().map(|s| s.text.as_str()), Some("Hello."));
        panel_lines_on(&mut a, true);
        assert!(a.aside_on(), "Panel view");
        assert!(a.foot_said().is_none(), "its marker steps aside");
        a.st.collapsed = true;
        assert!(a.aside_on(), "folded, in Panel view");
        a.st.disguise = None;
        assert!(!a.aside_on(), "folded, Character view's box has it");
    }

    /// A host's said keeps its marker, the card's rule or not; a line in
    /// Character view, folded or not, is the HUD's box's, and keeps its marker.
    #[test]
    fn the_marker_hides_only_when_the_card_shows() {
        let mut a = test_app("aside-marker");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        a.said = Some(SaidSlot {
            id: String::new(),
            said: panel::Said {
                kind: "done".into(),
                tone: "warn".into(),
                text: "t".into(),
                about: "a".into(),
                word: String::new(),
            },
            until: Instant::now() + Duration::from_secs(60),
        });
        a.speech = speech::Speech::new("t", ui::epoch_ms(), 0);
        assert!(!a.aside_on());
        assert_eq!(a.foot_said().map(|s| s.kind.as_str()), Some("done"));
        say_line(&mut a, "Hello.", "dim");
        a.st.disguise = None;
        assert!(!a.aside_on(), "Character view opened out");
        assert_eq!(a.foot_said().map(|s| s.kind.as_str()), Some("line"));
        a.st.collapsed = true;
        assert!(!a.aside_on(), "folded in Character view");
        assert_eq!(a.foot_said().map(|s| s.kind.as_str()), Some("line"));
        a.st.disguise = Some(0);
        assert!(a.aside_on(), "folded in Panel view");
        assert!(a.foot_said().is_none());
    }

    /// The card is gone for a dialog, a scene's box and a hidden panel (a
    /// view switch's is stage.rs's test).
    #[test]
    fn the_card_goes_for_a_dialog_a_scenes_box_and_a_hidden_panel() {
        let mut a = test_app("aside-goes");
        let now = ui::epoch_ms();
        say_line(&mut a, "Hello.", "dim");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        assert!(a.aside_on());
        a.shown = false;
        assert!(!a.aside_on() && a.aside_line(), "a hidden panel");
        a.shown = true;
        a.talk = Some(talk::Talk::open(&a.dialog, now));
        assert!(!a.aside_on() && !a.aside_line(), "a dialog");
        a.talk = None;
        let mut q = cue::Cues::new(std::path::PathBuf::new());
        q.up = Some(cue::Up {
            n: 1,
            name: String::new(),
            replies: Vec::new(),
            speech: speech::Speech::new("Last.", now, 0),
        });
        a.cue = Some(q);
        assert!(!a.aside_on() && !a.aside_line(), "a scene's box");
        assert!(a.foot_said().is_some());
        a.cue = None;
        assert!(a.aside_on());
    }

    /// The card shows every turn at once: with the option on the box's
    /// timer runs only to the slot's end and never steps a turn; none runs
    /// with it off.
    #[test]
    fn the_cards_timer_follows_the_line() {
        let mut a = test_app("aside-timer");
        say_line(&mut a, "One.\nTwo.", "dim");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        a.speech_timer.stop();
        a.sync_speech();
        assert!(a.speech_timer.running(), "the slot's end is to come");
        assert!(a.timed().is_none(), "no turn is timed");
        panel_lines_on(&mut a, false);
        a.sync_speech();
        assert!(!a.speech_timer.running());
    }

    /// Character view, folded or not, is as it was, the option on or off: the
    /// HUD's box shows the line and its timer is the box's.
    #[test]
    fn the_hud_box_is_as_it_was() {
        let mut a = test_app("aside-hud");
        say_line(&mut a, "One.\nTwo.", "warn");
        a.shown = true;
        a.hud_shown = true;
        a.st.disguise = None;
        for (on, folded) in [(false, false), (true, false), (false, true), (true, true)] {
            panel_lines_on(&mut a, on);
            a.st.collapsed = folded;
            assert!(!a.aside_on(), "option {on}, folded {folded}");
            assert_eq!(a.foot_said().map(|s| s.kind.as_str()), Some("line"));
            let v = a.speech_view(ui::epoch_ms()).expect("the box's line");
            assert_eq!((v.text.as_str(), v.warn), ("One.", true));
            a.set_say_shown(false);
            a.speech_timer.stop();
            a.sync_speech();
            assert!(!a.speech_timer.running(), "no box drawn, no timer");
            a.set_say_shown(true);
            a.sync_speech();
            assert!(a.speech_timer.running(), "the box's turn to come");
        }
    }

    /// A release on the card puts the line away at once, every turn with
    /// it - it shows them all, so there is no next turn to click to.
    #[test]
    fn a_click_on_the_card_puts_the_line_away() {
        let mut a = test_app("aside-click");
        say_line(&mut a, "One.\nTwo.", "dim");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        a.hit(ASIDE, "aside", "down");
        assert!(a.speech.is_some());
        a.hit(ASIDE, "aside", "up");
        assert!(a.said.is_none() && a.speech.is_none());
    }

    /// The drive's `aside-click` is that click at the card's middle, and
    /// `hover aside` puts the pointer there; with no card up, neither
    /// does anything.
    #[test]
    fn the_drive_clicks_and_hovers_the_card() {
        let mut a = test_app("aside-drive");
        say_line(&mut a, "One.\nTwo.", "dim");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        a.drive_line("aside-click");
        a.drive_line("hover aside");
        assert!(a.speech.is_some());
        assert_eq!(a.fake, None);
        a.visible[ASIDE] = true;
        a.pos[ASIDE] = (100, 200);
        a.sizes[ASIDE] = (300, 72);
        a.drive_line("hover aside");
        assert_eq!(a.fake, Some((250, 236)));
        a.fake = None;
        a.drive_line("aside-click");
        assert!(a.speech.is_none());
        assert_eq!(a.fake, None);
    }

    /// The card is laid out beside the panel, bottom to bottom, on the side
    /// toward the screen's middle, and fades out - or goes at once, with
    /// Animations off - when its line ends; a hidden panel takes it with no
    /// fade.
    #[test]
    fn the_card_is_laid_beside_the_panel_and_cleared_with_it() {
        let mut a = test_app("aside-layout");
        say_line(&mut a, "One.\nTwo.", "dim");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        a.work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.rect = Rect::new(1700, 200, 136, 600);
        let mut to = a.pos;
        assert!(a.aside_layout(&mut to));
        let (w, h) = a.sizes[ASIDE];
        assert!(w > 0 && h > 0);
        assert_eq!(to[ASIDE].0 + w + 8, 1700, "left of a panel at the right");
        assert_eq!(to[ASIDE].1 + h, 800, "bottom to bottom");
        let k = a.aside.key.clone().unwrap();
        assert_eq!(k.text, "One.\nTwo.");
        a.said = None;
        a.speech = None;
        let mut to = a.pos;
        a.motion = false;
        assert!(a.aside_layout(&mut to) || a.aside.key.is_none());
        say_line(&mut a, "Again.", "dim");
        let mut to = a.pos;
        assert!(a.aside_layout(&mut to));
        a.shown = false;
        assert!(!a.aside_layout(&mut to));
        assert!(a.aside.key.is_none() && a.aside.face.is_none());
        assert!(!a.aside_timer.running());
    }

    /// The panel hiding takes the card with it through App::sync_shown: no
    /// key, no face, the window not visible, no fade timer.
    #[test]
    fn the_card_is_cleared_when_the_panel_hides() {
        let mut a = test_app("aside-hide");
        say_line(&mut a, "One.", "dim");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        a.work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.rect = Rect::new(1700, 200, 136, 600);
        let mut to = a.pos;
        assert!(a.aside_layout(&mut to));
        assert!(a.aside.key.is_some());
        assert!(!a.want_shown(), "the test app never started");
        a.sync_shown();
        assert!(!a.shown);
        assert!(a.aside.key.is_none() && a.aside.face.is_none());
        assert!(!a.visible[ASIDE]);
        assert!(!a.aside_timer.running());
    }

    /// A one-turn line on the card still has the timer on, to its slot's
    /// end, and the step there puts the said away so the card fades at the
    /// line's read time.
    #[test]
    fn the_card_fades_when_its_line_runs_out() {
        let mut a = test_app("aside-end");
        say_line(&mut a, "One.", "dim");
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        a.speech_timer.stop();
        a.sync_speech();
        assert!(a.speech_timer.running(), "the slot's end is to come");
        a.speech_timer.stop();
        a.speech_step();
        assert!(a.said.is_some(), "its time is not through");
        assert!(a.speech_timer.running(), "woken early, the end again");
        a.said.as_mut().unwrap().until = Instant::now();
        a.speech_step();
        assert!(a.said.is_none(), "put away at its end, not at the tick");
        a.sync_speech();
        assert!(!a.speech_timer.running());
    }

    /// A line held for its chat leaves the side card when its time there
    /// is up and stays on the slot: the panel's marker has it again, and
    /// no click is needed. The timer runs to the card's end, not the
    /// slot's.
    #[test]
    fn a_held_line_leaves_the_card_and_keeps_its_slot() {
        let mut a = test_app("aside-held");
        say_line(&mut a, "One.", "warn");
        a.said.as_mut().unwrap().until = Instant::now() + Duration::from_secs(12 * 3600);
        a.card_until = Some(Instant::now() + Duration::from_secs(30));
        a.shown = true;
        a.st.disguise = Some(0);
        panel_lines_on(&mut a, true);
        assert!(a.aside_on());
        let left = a.aside_end().unwrap() - ui::epoch_ms();
        assert!(left <= 30_001, "the card's end, not the slot's: {left}");
        a.card_until = Some(Instant::now());
        assert!(!a.aside_on(), "its time on the card is up");
        assert!(a.said.is_some(), "still on the slot");
        assert_eq!(a.foot_said().map(|s| s.kind.as_str()), Some("line"));
        a.sync_speech();
        assert!(!a.speech_timer.running());
    }

    /// A face switch on the stage: with the pack's swap atlas the stage's
    /// picture is the swap's frame at each time, the mascot's timer step is
    /// held, and when it is over the new face shows from frame 0 and steps
    /// on; the same switch in a pack without one steps at once and pops as
    /// hud::SWAP has it. (With Windows' animations off there is no swap at
    /// all: the face steps from the first tick.)
    #[test]
    fn a_swap_atlas_holds_the_face_and_ends_on_its_frame_0() {
        let motion = win32::animations_on();
        for atlas in [true, false] {
            let mut a = test_app(if atlas {
                "swap-atlas-yes"
            } else {
                "swap-atlas-no"
            });
            voiced_pack(&a.data);
            if atlas {
                let dir = a.data.join("skins").join("mini").join("moods");
                std::fs::write(
                    dir.join("swap.json"),
                    r#"{ "frames": 4, "fps": 40, "w": 8, "h": 6, "cols": 2 }"#,
                )
                .unwrap();
                let mut sheet = Vec::new();
                {
                    let mut e = png::Encoder::new(&mut sheet, 16, 12);
                    e.set_color(png::ColorType::Grayscale);
                    e.set_depth(png::BitDepth::One);
                    let mut w = e.write_header().unwrap();
                    w.write_image_data(&[0; 2 * 12]).unwrap();
                    w.finish().unwrap();
                }
                std::fs::write(dir.join("swap.png"), &sheet).unwrap();
            }
            let skin = skin::load_or_default(&a.data, "mini");
            assert_eq!(skin.id(), "mini");
            assert_eq!(skin.swap().is_some(), atlas);
            a.anim.set_skin(skin);
            a.shown = true;
            a.hud_shown = true;
            a.monitor = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            };
            a.work = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            };
            a.pos[PANEL] = (700, 400);
            a.redraw_hud(ui::epoch_ms());
            // a chat at work: the mood is ready, a new face
            a.snap = std::rc::Rc::new(json!({"rows": [{"key": "s:1", "status": "busy"}]}));
            a.sync_mood();
            assert_eq!(a.anim.face(), skin::Mood::Ready);
            if !motion {
                assert!(a.swap_at.is_none(), "no swap with animations off");
                a.mascot_step();
                assert_eq!(a.anim.frame(), 1);
                continue;
            }
            let t = a.swap_at.expect("the swap began");
            // the sheets are decoded before the swap's clock starts, not in
            // its first redraw: the warp loses none of its frames to them
            assert_eq!(
                (a.anim.bytes() > 0, a.anim.swap_bytes() > 0),
                (atlas, atlas),
                "{atlas}: decoded at the switch"
            );
            // what the stage's picture is: its sheet's height and its cell
            let pic = |a: &App| {
                let st = a.stage_flat.as_ref().expect("the stage");
                let p = &st.prims[st.mascot.expect("the picture")];
                (
                    p.img.size().height,
                    [p.clip_x, p.clip_y, p.clip_w, p.clip_h],
                    p.opacity,
                )
            };
            a.mascot_step();
            assert_eq!(
                a.anim.frame(),
                u32::from(!atlas),
                "{atlas}: held or stepped"
            );
            if atlas {
                // 4 frames at 40 a second, 100 ms: frame k at 25k ms; shorter
                // than hud::SWAP's, whose step the end must not draw
                for (at, cell) in [(0, [0, 0, 8, 6]), (25, [8, 0, 8, 6]), (99, [8, 6, 8, 6])] {
                    a.redraw_hud(t + at);
                    assert_eq!(pic(&a), (12, cell, 1.0), "{at}");
                    a.mascot_step();
                    assert_eq!(a.anim.frame(), 0, "{at}: the face waits at frame 0");
                }
                assert!(a.swap_at.is_some());
                a.redraw_hud(t + 100);
                assert!(a.swap_at.is_none(), "over");
                assert_eq!(a.anim.swap_bytes(), 0, "its sheet let go");
                assert_eq!(pic(&a), (6, [0, 0, 8, 6], 1.0), "the face, from frame 0");
                // the end's own redraw is the face at rest, not a pop's step
                let rect = |a: &App| {
                    let st = a.stage_flat.as_ref().expect("the stage");
                    let p = &st.prims[st.mascot.expect("the picture")];
                    (p.x, p.y, p.w, p.h)
                };
                let ended = rect(&a);
                a.redraw_hud(t + 500);
                assert_eq!(ended, rect(&a), "no scaling after the end");
                a.mascot_step();
                assert_eq!(a.anim.frame(), 1, "and stepping on");
            } else {
                // the pop: gone for its first step, the face's own sheet
                a.redraw_hud(t);
                assert_eq!(pic(&a).0, 6);
                assert_eq!(pic(&a).2, 0.0);
                a.redraw_hud(t + hud::step_at(hud::SWAP_STEPS));
                assert!(a.swap_at.is_none());
                assert_eq!(pic(&a).2, 1.0);
            }
        }
    }

    /// A pack `mini` in <data>/skins/ with a voice and a line of its own:
    /// 8 x 6 mascot, idle and ready, a poke that says "Mini pokes.".
    fn voiced_pack(data: &std::path::Path) {
        let dir = data.join("skins").join("mini");
        std::fs::create_dir_all(dir.join("moods")).unwrap();
        std::fs::write(
            dir.join("skin.json"),
            r#"{ "format": 1, "id": "mini", "name": "Mini", "voice": "MINI",
            "mascot": { "w": 8, "h": 6, "scale": 1 }, "moods": ["idle", "ready"] }"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("lines.json"),
            r#"{ "events": [{ "id": "poke", "pri": "P4", "mood": "pleased", "killer": ["Mini pokes."] }] }"#,
        )
        .unwrap();
        let mut sheet = Vec::new();
        {
            let mut e = png::Encoder::new(&mut sheet, 16, 6);
            e.set_color(png::ColorType::Grayscale);
            e.set_depth(png::BitDepth::One);
            let mut w = e.write_header().unwrap();
            w.write_image_data(&[0; 2 * 6]).unwrap();
            w.finish().unwrap();
        }
        for m in ["idle", "ready"] {
            std::fs::write(
                dir.join(format!("moods/{m}.json")),
                r#"{ "frames": 2, "fps": 10, "w": 8, "h": 6, "cols": 2 }"#,
            )
            .unwrap();
            std::fs::write(dir.join(format!("moods/{m}.png")), &sheet).unwrap();
        }
    }

    /// Panel view with `panelLines` on speaks the picked skin's lines -
    /// its voice, its bank - while the built-in stays worn; off, or with
    /// the disguise off, or with the built-in picked, the worn skin speaks
    /// and no speaker is held. A flip, as the snapshot's echo brings it,
    /// takes the line on the slot off, so none stays in the old voice.
    #[test]
    fn panel_view_speaks_the_picks_lines_only_with_panel_lines_on() {
        let mut a = test_app("panel-lines-speaker");
        voiced_pack(&a.data);
        a.st.skin = "mini".into();
        a.st.disguise = Some(0);
        a.wear_skin();
        let mut at = ui::epoch_ms();
        let mut echo = |a: &mut App, lines: &str| {
            at += 1;
            let snap = json!({ "schema": 1, "at": at, "config": { "panelLines": lines } });
            let bytes = serde_json::to_vec(&snap).unwrap();
            assert!(a.hold.take(Some(&bytes), Instant::now()));
            a.taken(Instant::now());
        };
        let poke = |a: &mut App| {
            a.user_line(events::Ev {
                id: "poke",
                count: 1,
                user: true,
                force: true,
                ..events::Ev::default()
            });
            a.said
                .as_ref()
                .map(|x| (x.said.word.clone(), x.said.text.clone()))
        };
        let built_in = skin::Skin::default();
        let id = |a: &App| a.speaker.as_ref().map(|(id, ..)| id.clone());

        echo(&mut a, "off");
        assert_eq!(id(&a), None);
        let said = poke(&mut a).expect("a line");
        assert_eq!(said.0, built_in.voice(), "the worn skin's voice");
        assert_ne!(said.1, "Mini pokes.");

        echo(&mut a, "on");
        assert_eq!(id(&a).as_deref(), Some("mini"));
        assert!(a.said.is_none(), "the old voice's line is off the slot");
        assert_eq!(a.anim.skin().id(), skin::DEFAULT, "the built-in stays worn");
        assert_eq!(
            poke(&mut a),
            Some(("MINI".to_string(), "Mini pokes.".to_string()))
        );
        assert_eq!(a.anim.skin().id(), skin::DEFAULT);

        echo(&mut a, "off");
        assert_eq!(id(&a), None, "the flip drops the speaker");
        assert!(a.said.is_none());

        echo(&mut a, "on");
        assert!(poke(&mut a).is_some());
        a.st.disguise = None;
        a.wear_skin();
        assert_eq!(id(&a), None, "Character view wears the pick itself");
        assert!(a.said.is_none());
        assert_eq!(a.anim.skin().id(), "mini");

        a.st.skin = skin::DEFAULT.into();
        a.st.disguise = Some(1);
        a.wear_skin();
        assert_eq!(id(&a), None, "the built-in is the pick: nothing to hold");
    }
}
