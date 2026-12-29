// Character view: with the disguise off, whatever skin
// is worn, the tile panel gives way to a frameless HUD - no frame, its bar
// of buttons always up in a strip along its top (controls::hud_bar), no
// plate behind it, every mark drawn over a dark halo of its
// own so it reads on any wallpaper. Two windows: the stage - the skin's
// character in the middle (the built-in's badge too), the alert tags down its
// left - and the speech box floating
// beside it, level with the character's mouth, its replies under it as a
// picker and, for a timed default, a red timer of its own over those.
// The gauge cards (`gauges`) stand in a window of their own at the work
// area's top left, the quest list (card::quest_list) in another at its right. Corners are cut, never
// rounded (art::chamfer); text is in the HUD face (`face`), caps and
// tracked for tags. The speech box and its picker are the game's dialogue
// as the measured dialogue spec has it, at its 1080p sizes as units: the
// line on a soft see-through plate with no edge, its name flickered in and
// its words typed (typed_at); the replies as rows with a plate under the one selected, the
// speaker's tag and a key badge left of them; the line and tag in the
// bundled Rajdhani (SAY_FACE), the rows in the HUD's face, stepped at 30
// a second (step), cut at once on a pick or its going. Pure but for the measure: prims in units from each
// window's corner, as panel::build gives its own; app.rs places the
// windows (App::redraw_hud), and fade.rs runs the switch between looks.

use serde_json::Value;

use crate::anim::{Mascot, Swap};
use crate::art::{self, P, Shape};
use crate::card;
use crate::look::Look;
use crate::model::{self, eq, s};
use crate::panel::Item;
use crate::scene::{self, Draw, Font, Measure, Prim};
use crate::speech;

/// The stage: its window, the strip along its top that the bar's own
/// window stands in at its top (app/stage.rs), 12 clear under the bar, and
/// every mark under that.
pub const STAGE_W: f64 = 596.0;
pub const STAGE_H: f64 = 436.0 + BAR_STRIP;
pub const BAR_STRIP: f64 = 32.0;
/// The character's box: a square portrait lands 384 x 384 at x 140. The
/// game's size: Skippy's hologram stands about 300 tall at 1080p
/// (design/skippy), his figure 78 % of a 160 x 128 frame's height.
const CHAR_BOX: [f64; 4] = [92.0, 22.0 + BAR_STRIP, 480.0, 384.0];
/// The character's rect on the stage - x, y, width, height - for a picture
/// `w` by `h` units: fit in CHAR_BOX by its frame's shape, centred.
pub fn character_rect(w: f64, h: f64) -> [f64; 4] {
    let [bx, by, bw, bh] = CHAR_BOX;
    let k = (bw / w.max(1.0)).min(bh / h.max(1.0));
    let (w, h) = (w * k, h * k);
    [bx + (bw - w) / 2.0, by + (bh - h) / 2.0, w, h]
}
/// The picture at `frame` on the stage cut to its art's box (Mascot.art, a
/// swap's Swap.art) - `clip` its frame's cell of the sheet, `art` the box
/// in it: the cut's rect, at the frame's scale, and its clip in the sheet.
fn art_cut(frame: [f64; 4], clip: [u32; 4], art: [u32; 4]) -> ([f64; 4], [u32; 4]) {
    let [_, _, cw, ch] = clip;
    let [l, t, r, b] = art;
    let kx = frame[2] / f64::from(cw.max(1));
    let ky = frame[3] / f64::from(ch.max(1));
    let rect = [
        frame[0] + f64::from(l) * kx,
        frame[1] + f64::from(t) * ky,
        f64::from(r - l) * kx,
        f64::from(b - t) * ky,
    ];
    (rect, crate::anim::cut(clip, art))
}
/// Where a picture `w` by `h` units has its art begin, on the stage: the
/// character's left edge plus `frac` (0 to 1) of its width, `frac` the
/// share of a frame left clear of art on its left.
pub fn art_edge(w: f64, h: f64, frac: f64) -> f64 {
    let [x, _, cw, _] = character_rect(w, h);
    x + cw * frac
}
/// The mouth, as a fraction of the picture, for a pack that left its
/// anchor where skin.json puts it by default (bottom centre).
pub const MOUTH: P = (0.32, 0.66);

/// The HUD's face: Bahnschrift SemiCondensed, else Bahnschrift, else the
/// scene's Segoe UI ('') - whichever the measure finds first. The name finds
/// the family only: Slint never asks for a font width, so the renderer draws
/// Bahnschrift's default instance (wdth 100), not the SemiCondensed one. A face the
/// system lacks is drawn in the text stack's own fallback, not the scene's
/// Segoe UI and not as wide, so a face is told from a name surely missing,
/// never from ''. No face is bundled (DEFERRED.md "The dark look's serif
/// in a bundled face").
pub fn face(m: &dyn Measure) -> &'static str {
    let probe = |f: &'static str| m.size("MMMM", Font::new(13.0).face(f), None, 0).0;
    let missing = probe(NO_FACE);
    ["Bahnschrift SemiCondensed", "Bahnschrift"]
        .into_iter()
        .find(|f| (probe(f) - missing).abs() > 0.5)
        .unwrap_or("")
}

/// A face no system has: what a missing one measures as.
const NO_FACE: &str = "chatq no such face";

// the type table: size, weight, tracking - each style at its own weight,
// 500 to 700, not the one 600 the spec's face line names for Bahnschrift:
// the user's call (0.11.11)
fn timer_font(f: &'static str) -> Font {
    Font::new(11.0 * SAY_K).weight(600).tracking(SAY_K).face(f)
}

/// The speech box's face, built into the exe (main.rs bundled_faces): the
/// game's dialogue face; the rest of the HUD keeps `face`.
pub const SAY_FACE: &str = "Rajdhani";

// the speech box's type, the measured dialogue spec's: the line SemiBold
// 29 and the tag and the key badge SemiBold 19; the rows
// are set in the HUD's face (`row_font`), not the game's
// the box is drawn at the game's 1080p px (the subtitle line 29), so
// `SAY_K` is 1; every length is written as the spec's number times it
pub(crate) const SAY_K: f64 = 1.0;
/// The motion and bloom scale of the card's head (`face_hud`): the speech
/// box's old scale, kept so the card does not grow with `SAY_K`.
pub(crate) const CARD_K: f64 = 17.0 / 29.0;
const LINE_FONT: Font = Font::new(29.0 * SAY_K).weight(600).face(SAY_FACE);
const TAG_FONT: Font = Font::new(20.0 * SAY_K).weight(600).face(SAY_FACE);
/// A reply row's type, lit or not: the HUD's face `f` (as the card's
/// titles get it) Regular at the spec's 25 rounded to a whole unit.
fn row_font(f: &'static str) -> Font {
    Font::new((25.0 * SAY_K).round()).weight(400).face(f)
}
/// The face's ascent and cap height, of its size: a text prim's top is
/// its baseline less the ascent.
const ASCENT: f64 = 0.93;
const CAP: f64 = 0.643;

// the line: its pitch, the text's wrap (the name not counted), name to
// text, and the plate past the text block - left, over the first
// baseline, right, under the last - its feather out of that
const LINE_PITCH: f64 = 36.0 * SAY_K;
const LINE_WRAP: f64 = 785.0 * SAY_K;
const LINE_GAP: f64 = 13.0 * SAY_K;
const PAD: [f64; 4] = [13.0 * SAY_K, 30.0 * SAY_K, 19.0 * SAY_K, 17.0 * SAY_K];
const FEATHER: f64 = 9.0 * SAY_K;
// a mark in the words' place: its square, how far over the first baseline
// its top stands, and the space after it
const SAY_MARK: f64 = 22.0 * SAY_K;
const SAY_MARK_RISE: f64 = 20.0 * SAY_K;
const SAY_MARK_GAP: f64 = 12.0 * SAY_K;
/// The name's appear, a step each 30th of a second: its x offset, its
/// strength, its bloom; the last its rest. The words are typed meanwhile
/// (`typed_at`). The x offsets are game px (times `SAY_K` in the box,
/// `CARD_K` in the card).
const LINE_SEQ: [(f64, f64, f64); 9] = [
    (-11.0, 0.35, 0.0),
    (-10.0, 0.7, 0.2),
    (-9.0, 1.0, 0.5),
    (-7.0, 1.0, 1.0),
    (-6.0, 1.0, 1.0),
    (-4.0, 1.0, 0.9),
    (-2.0, 1.0, 0.6),
    (0.0, 1.0, 0.45),
    (0.0, 1.0, 0.35),
];
// the rows: height, pitch, text from the plates' left (P), a plate the
// text and this, the plate's cut. The pitch is a whole unit and each
// row's top and text are rounded to whole device pixels (`row_top`), so
// every row meets the pixel grid alike - a fractional pitch put each
// row on its own phase and their shadows differed row to row.
const ROW_H: f64 = 32.0 * SAY_K;
const ROW_PITCH: f64 = 35.0;
const ROW_TEXT: f64 = 21.0 * SAY_K;
const ROW_PAD: f64 = 43.0 * SAY_K;
const ROW_CUT: f64 = 12.0 * SAY_K;
/// How far left of a row's plate its target starts: the key badge and the
/// pointer are in it.
const ROW_REACH: f64 = 50.0 * SAY_K;
// the speaker's tag: height, P to its right edge, its bottom-left cut, its
// text's padding left and right
const TAG_H: f64 = 32.0 * SAY_K;
const TAG_GAP: f64 = 57.0 * SAY_K;
const TAG_CUT: f64 = 12.0 * SAY_K;
const TAG_PADS: (f64, f64) = (18.0 * SAY_K, 9.0 * SAY_K);

/// The HUD's colours: the look's `hud*` tokens, four of them a pack's own
/// where its skin.json colours say (text, name, box, primary). A pack's
/// `text` colours the spoken words too, and its `primary` the reply
/// picker's primary plate as well as the stage's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colours {
    pub text: u32,
    /// the spoken words
    pub words: u32,
    pub dim: u32,
    pub name: u32,
    pub chrome: u32,
    pub line: u32,
    pub primary: u32,
    /// the picker's: the primary plate, text on it and on the other one,
    /// the selected plate's thin dark edge and the primary one's bloom
    pub say_primary: u32,
    pub on_primary: u32,
    pub on_optional: u32,
    pub edge: u32,
    pub bloom: u32,
    /// the speaker's tag: its outline and caps, its fill top to bottom
    pub tag: u32,
    pub tag_top: u32,
    pub tag_bottom: u32,
    /// the speech box's texts' drop shadow
    pub shadow: u32,
    pub on_plate: u32,
    pub work: u32,
    pub cut: u32,
    pub idle: u32,
    pub plate: u32,
    pub tag_fill: u32,
    pub halo: u32,
    pub track: u32,
    pub timer: u32,
    pub timer_edge: u32,
    pub timer_ring: u32,
    pub box_track: u32,
    /// the look's own text: the usage caret
    pub ink: u32,
}

/// "#rrggbb" as 0xRRGGBB; None for anything else.
pub(crate) fn hex6(v: &str) -> Option<u32> {
    let h = v.strip_prefix('#').filter(|h| h.len() == 6)?;
    u32::from_str_radix(h, 16).ok()
}

impl Colours {
    pub fn of(look: &Look, pack: &std::collections::BTreeMap<String, String>) -> Colours {
        let own = |key: &str, token: &str| {
            let base = look.hud(token);
            pack.get(key)
                .and_then(|v| hex6(v))
                .map_or(base, |rgb| (base & 0xFF00_0000) | rgb)
        };
        Colours {
            text: own("text", "hudText"),
            words: own("text", "hudInk"),
            dim: look.hud("hudTextDim"),
            name: own("name", "hudName"),
            chrome: look.hud("hudChrome"),
            line: look.hud("hudLine"),
            primary: own("primary", "hudPrimary"),
            say_primary: own("primary", "hudSayPrimary"),
            on_primary: look.hud("hudSayOnPrimary"),
            on_optional: look.hud("hudSayOnOptional"),
            edge: look.hud("hudSayEdge"),
            bloom: look.hud("hudSayBloom"),
            tag: look.hud("hudTag"),
            tag_top: look.hud("hudTagTop"),
            tag_bottom: look.hud("hudTagBottom"),
            shadow: look.hud("hudSayShadow"),
            on_plate: look.hud("hudOnPlate"),
            work: look.hud("hudWork"),
            cut: look.hud("hudCut"),
            idle: look.hud("hudIdle"),
            plate: own("box", "hudPlate"),
            tag_fill: look.hud("hudTagFill"),
            halo: look.hud("hudHalo"),
            track: look.hud("hudTrack"),
            timer: look.hud("hudTimer"),
            timer_edge: look.hud("hudTimerEdge"),
            timer_ring: look.hud("hudTimerRing"),
            box_track: look.hud("hudBoxTrack"),
            ink: look.argb("text"),
        }
    }
}

/// `argb` at `a` of its alpha.
pub(crate) fn alpha(argb: u32, a: f64) -> u32 {
    let al = ((argb >> 24) as f64 * a.clamp(0.0, 1.0)).round() as u32;
    (al << 24) | (argb & 0x00FF_FFFF)
}

/// The haze behind a glowing text: the reach of each ring and the alpha of
/// each of its copies.
#[cfg(test)]
pub const HAZE: [(f64, f64); 3] = [(1.5, 0.045), (3.0, 0.034), (4.5, 0.022)];

/// The four whole-unit steps of a text's shade ring: on whole units its
/// copies fall on the ink's own pixels, so the rim is even and does not
/// fatten the strokes as eight shifted by fractions did.
pub const RING: [(f64, f64); 4] = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];

/// What goes under a text of `haze_text`: the haze's colour and strength
/// (0 for none), and the shade - a colour, and the steps it is drawn at -
/// that keeps the ink readable on a bright scene, where a haze only lightens.
pub struct Haze<'a> {
    pub tint: u32,
    pub glow: f64,
    pub shade: u32,
    pub under: &'a [(f64, f64)],
    /// the haze's rings: the reach and the alpha of each (`HAZE` is the
    /// usual)
    pub reach: &'a [(f64, f64)],
}

/// A text over its haze, the Character view's way of setting a glowing
/// text (the quest tracker's, the speech box's replies): a ring of eight
/// copies in the haze's tint at each reach of `haze.reach`, each turned a
/// ring's share of a step on the one inside it so their copies fall between
/// its (what a full
/// tracker redrawn every frame of a fade-in can afford); the shade at each
/// of its steps; then the ink itself, on its own - its strokes stay as thin
/// as the face draws them. `lines` is the text prim's.
#[allow(clippy::too_many_arguments)]
pub fn haze_text(
    d: &mut Draw,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text: &str,
    ink: u32,
    haze: &Haze,
    font: Font,
    lines: i32,
) {
    if haze.glow > 0.0 {
        for (k, (r, a)) in haze.reach.iter().copied().enumerate() {
            for i in 0..8 {
                let turn = (f64::from(i) + k as f64 / haze.reach.len() as f64)
                    * std::f64::consts::FRAC_PI_4;
                d.add(scene::text(
                    x + r * turn.cos(),
                    y + r * turn.sin(),
                    w,
                    h,
                    text,
                    alpha(haze.tint, a * haze.glow),
                    font,
                    false,
                    lines,
                    0,
                ));
            }
        }
    }
    if haze.shade >> 24 != 0 {
        for &(dx, dy) in haze.under {
            d.add(scene::text(
                x + dx,
                y + dy,
                w,
                h,
                text,
                haze.shade,
                font,
                false,
                lines,
                0,
            ));
        }
    }
    d.add(scene::text(x, y, w, h, text, ink, font, false, lines, 0));
}

// ---- the stage -------------------------------------------------------

/// What the stage is drawn from.
pub struct StageIn<'a> {
    pub c: &'a Colours,
    pub now_ms: i64,
    pub mascot: Option<&'a Mascot>,
    /// the mouth as a fraction of the picture
    pub mouth: P,
    /// a drag of the character under way: its outline
    pub moving: bool,
    /// Windows' animations off: the loops stand on their lit frame
    pub still: bool,
    /// the boot-in under way: ms since it began; None at rest
    pub boot: Option<i64>,
    /// the startup loading chip under way (`loading`): ms since the process
    /// began and ms at which the first snapshot came; None at rest
    pub loading: Option<(i64, Option<i64>)>,
    /// the event glitch under way: ms since the event; None at rest
    pub glitch: Option<i64>,
    /// a new face's swap under way (SWAP): ms since the mood changed; None
    /// at rest
    pub swap: Option<i64>,
    /// the worn pack's swap atlas, decoded (Anim::swap), for the swap to
    /// play in place of SWAP's scaling; None for a pack with none
    pub swap_atlas: Option<&'a Swap>,
    /// the panel's opacity (config.opacity): everything but the character
    /// at it, the character and what rides with it at full strength
    pub opacity: f64,
}

/// The stage drawn.
pub struct Stage {
    pub prims: Vec<Prim>,
    pub w: f64,
    pub h: f64,
    /// the character's image prim, for its frame to be stepped in place
    pub mascot: Option<usize>,
    /// the character's picture
    pub character: [f64; 4],
    pub mouth: P,
    /// the stage's rows for the chip and the card (chip::Entry): none now
    /// that the tags are gone
    pub items: Vec<Item>,
    /// what of the window shows and takes the pointer
    pub region: Vec<[f64; 4]>,
    /// the rect (padded as the character's region is) of the swap atlas's
    /// frame while one is drawn, which the window's region takes in beside
    /// `region`: the frame may reach past the face's art. Not a mark: the
    /// quests keep clear of `region` alone.
    pub reach: Option<[f64; 4]>,
    /// the right end of the character, for the card placed right of it
    pub marks_right: f64,
    /// the rect the say box is placed in, in stage units: the character's
    pub say_at: [f64; 4],
    /// when next a loop or a pulse moves, epoch ms; None while all stand
    pub wake: Option<i64>,
}

/// A row's place among the quests: one that needs you first, then cut off,
/// at work, finished unread, queued, idle.
pub(crate) fn tier(row: &Value) -> u8 {
    match s(row, "status").to_ascii_lowercase().as_str() {
        "waiting" | "needs-input" => 0,
        "cutoff" => 1,
        "busy" | "running" => 2,
        _ if model::t(row, "unread") => 3,
        "queued" => 4,
        _ => 5,
    }
}

/// A folder's key, the one the snapshot's `ui.windows` and the phone board
/// share: the collector's own, so the two never part on a letter.
pub(crate) use chatq_overlay_collect::tabs::folder_key;

/// The project a row belongs to, for grouping: the key of its folder, else
/// of its project.
pub(crate) fn quest_group(row: &Value) -> String {
    let cwd = s(row, "cwd");
    if cwd.trim().is_empty() {
        folder_key(&s(row, "project"))
    } else {
        folder_key(&cwd)
    }
}

/// The header of a project with no chat, a VS Code window's folder: the
/// folder's name in capitals, else the window's name; OTHER for neither.
pub(crate) fn window_name(w: &Value) -> String {
    let cwd = s(w, "cwd");
    let leaf = cwd
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let name = if leaf.is_empty() {
        s(w, "window").trim().to_string()
    } else {
        leaf
    };
    if name.is_empty() {
        "OTHER".into()
    } else {
        name.to_uppercase()
    }
}

/// A group's header: its first row's project, else its folder's name, in
/// capitals; OTHER for neither.
pub(crate) fn quest_name(row: &Value) -> String {
    let project = s(row, "project");
    let name = if project.trim().is_empty() {
        let cwd = s(row, "cwd");
        cwd.trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_string()
    } else {
        project
    };
    if name.trim().is_empty() {
        "OTHER".into()
    } else {
        name.trim().to_uppercase()
    }
}

/// One folder's chats, the unit Character view's quest list and the panel's
/// dividers share.
pub(crate) struct FolderGroup<'a> {
    /// `folder_key` of the folder (of the project for a row with no `cwd`)
    pub key: String,
    /// the header, in capitals
    pub name: String,
    /// the folder as its first row has it, case kept; empty for a group
    /// keyed by project alone
    pub cwd: String,
    /// the group's chats in the snapshot's order; none for a folder with a
    /// VS Code window and no chat
    pub rows: Vec<&'a Value>,
}

/// Where a row stands among the others: by `tier`, but a VS Code task that
/// failed before all.
pub(crate) fn place(r: &Value) -> u8 {
    if model::task_ended(r) && eq(&s(r, "status"), "cutoff") {
        0
    } else {
        tier(r) + 1
    }
}

/// The snapshot's chats (never a Recent line) grouped by folder. The groups
/// stand in the order of their most urgent chat (`place`), a tie going to the
/// one seen first; each group's `name` is that chat's. After them, one empty
/// group for each `ui.windows` folder with no chat. Quest order and the
/// panel's dividers both follow it.
pub(crate) fn folder_groups(snap: &Value) -> Vec<FolderGroup<'_>> {
    let rows: Vec<&Value> = model::list(snap, "rows")
        .into_iter()
        .filter(|r| !eq(&s(r, "kind"), "recent"))
        .collect();
    let mut urgent = rows.clone();
    urgent.sort_by_key(|r| place(r));
    let mut groups: Vec<FolderGroup> = Vec::new();
    for r in urgent {
        let key = quest_group(r);
        if groups.iter().all(|g| g.key != key) {
            groups.push(FolderGroup {
                name: quest_name(r),
                cwd: String::new(),
                rows: Vec::new(),
                key,
            });
        }
    }
    for r in rows {
        let key = quest_group(r);
        if let Some(g) = groups.iter_mut().find(|g| g.key == key) {
            if g.rows.is_empty() {
                g.cwd = s(r, "cwd");
            }
            g.rows.push(r);
        }
    }
    let windows = model::get(snap, "ui")
        .map(|ui| model::list(ui, "windows"))
        .unwrap_or_default();
    for w in windows {
        let key = folder_key(&s(w, "cwd"));
        if groups.iter().any(|g| g.key == key) {
            continue;
        }
        groups.push(FolderGroup {
            name: window_name(w),
            cwd: s(w, "cwd"),
            rows: Vec::new(),
            key,
        });
    }
    groups
}

/// `groups`' chats in the order a list too short for them keeps them, what
/// it cuts going from the end: the ones with something to say first (needs
/// you, cut off, at work, finished unread), then each folder's first, then
/// the rest, each in the snapshot's order - its ranks, the newest first in
/// one. So a folder's newest chat outlasts another folder's older ones.
pub(crate) fn keep_order<'a>(snap: &'a Value, groups: &[FolderGroup<'a>]) -> Vec<&'a Value> {
    let mut rows: Vec<&Value> = model::list(snap, "rows")
        .into_iter()
        .filter(|r| !eq(&s(r, "kind"), "recent"))
        .collect();
    rows.sort_by_key(|r| {
        if tier(r) < 4 {
            0
        } else if groups
            .iter()
            .any(|g| g.rows.first().is_some_and(|f| std::ptr::eq(*f, *r)))
        {
            1
        } else {
            2
        }
    });
    rows
}

/// `row` is one of `kept`: the same row of the snapshot, not one like it.
pub(crate) fn kept(kept: &[&Value], row: &Value) -> bool {
    kept.iter().any(|k| std::ptr::eq(*k, row))
}

/// A "(new chat)" target's row key for a folder: `new:` and 12 hex digits of
/// the folder key's FNV-1a 64, so the same folder gives the same key on every
/// run and the key passes the collector's row-key rule (verbs.rs `key`).
pub(crate) fn new_key(folder_key: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in folder_key.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("new:{:012x}", h & 0xffff_ffff_ffff)
}

/// A chat row's badge by its tier: it needs you, is cut off, is at work,
/// finished unread, is queued, or finished and read. A status beats unread.
pub(crate) fn row_sign(row: &Value) -> card::Sign {
    use card::Sign::{Cut, Done, Needs, Queued, Unread, Working};
    [Needs, Cut, Working, Unread, Queued, Done][tier(row) as usize]
}

/// A chat row's colour by its status: the card head's tone.
pub(crate) fn row_tone(c: &Colours, row: &Value) -> u32 {
    match s(row, "status").to_ascii_lowercase().as_str() {
        "waiting" | "needs-input" => c.primary,
        "busy" | "running" => c.work,
        "cutoff" => c.cut,
        "queued" => c.dim,
        _ if model::t(row, "unread") => c.work,
        _ => c.idle,
    }
}

/// A countdown's share of the band: the part of an hour left to its time
/// (cut off to its reset, queued to its send), 0 with none ahead.
pub(crate) fn wedge(row: &Value, now: i64) -> f64 {
    model::row_clock(row)
        .to
        .filter(|&to| to > now)
        .map_or(0.0, |to| ((to - now) as f64 / 3_600_000.0).min(1.0))
}

/// Whether a note warns: the tones note_tone draws in the red and the amber.
fn note_warns(n: &Value) -> bool {
    matches!(
        s(n, "tone").to_ascii_lowercase().as_str(),
        "error" | "critical" | "warn" | "warning"
    )
}

/// A note's tag colours, its text's and its edge's, by its tone.
fn note_tone(c: &Colours, n: &Value) -> (u32, u32) {
    let t = s(n, "tone").to_ascii_lowercase();
    match t.as_str() {
        "error" | "critical" => (c.chrome, c.line),
        "warn" | "warning" => (c.primary, c.primary),
        _ => (c.dim, c.dim),
    }
}

/// The hover card's head (card_head): a gauge's has its label back, as
/// before the bars (0.12.6), its provider left to the badge.
pub(crate) fn hover_head(
    c: &Colours,
    row: &Value,
    snap: &Value,
    now: i64,
    timed: Option<(i64, i64)>,
) -> card::Head {
    let mut h = card_head(c, row, snap, now, timed);
    if eq(&s(row, "kind"), "usage") {
        h.label = "USAGE //".into();
    }
    h
}

/// The Character view card's head for a stage item's row (card::Head): its
/// colour and glyph, its label, and the share left of what it counts down,
/// if it counts. `timed` is the speech box's (deadline, from), the ask's
/// timer when its deadline is the ask's.
pub(crate) fn card_head(
    c: &Colours,
    row: &Value,
    snap: &Value,
    now: i64,
    timed: Option<(i64, i64)>,
) -> card::Head {
    use card::{Glyph, Head};
    let kind = s(row, "kind").to_ascii_lowercase();
    match kind.as_str() {
        "usage" => {
            let none = Value::Null;
            let u = model::get(row, "usage").unwrap_or(&none);
            let wins = model::list(u, "windows");
            let stale = model::t(u, "stale");
            let (mut top_pct, mut tone) = (0.0f64, c.text);
            for w in &wins {
                let (pct, fill) = window_fill(c, stale, w);
                if pct >= top_pct {
                    (top_pct, tone) = (pct, fill);
                }
            }
            Head {
                tone,
                glyph: Glyph::Letters(model::gauge_letter(&s(row, "provider")).to_uppercase()),
                // no title: the provider is the glyph's letters alone
                label: String::new(),
                // the card draws its own gauges (card::ram)
                bar: None,
            }
        }
        "ask" => {
            let deadline = model::get(snap, "header")
                .and_then(|h| model::get(h, "ask"))
                .and_then(crate::snapshot::ask_deadline);
            // in the cut-off red, as its CONTINUE? and its timer
            Head {
                tone: c.cut,
                glyph: Glyph::Arrow,
                label: "ASK".into(),
                bar: timed
                    .filter(|&(d, _)| Some(d) == deadline)
                    .map(|(d, from)| ask_timer(d, from, now).left),
            }
        }
        // the reload tag is in the plain text colour, a note's by its tone
        "reload" => Head {
            tone: c.text,
            glyph: Glyph::Arrow,
            label: s(row, "word"),
            bar: None,
        },
        "notice" => Head {
            tone: note_tone(c, row).0,
            glyph: if note_warns(row) {
                Glyph::Warn
            } else {
                Glyph::Arrow
            },
            label: s(row, "word"),
            bar: None,
        },
        // a chat's state is its badge, no word
        _ => Head {
            tone: row_tone(c, row),
            glyph: Glyph::Quest(row_sign(row)),
            label: String::new(),
            bar: model::row_clock(row).to.map(|_| wedge(row, now)),
        },
    }
}

/// The stage at `inp`: the character and the tags, each over its halo.
pub fn stage(inp: &StageIn, m: &dyn Measure) -> Stage {
    draw_stage(inp, m)
}

fn draw_stage(inp: &StageIn, _m: &dyn Measure) -> Stage {
    let c = inp.c;
    let mut d = Draw::new(1.0);
    // the stage has no tags: its alerts are the gauge window's status boxes
    let items = Vec::new();
    let mut region = Vec::new();
    let mut wake: Vec<i64> = Vec::new();
    let now = inp.now_ms;
    // the character, fit in its box by its frame's shape, centred, then
    // cut to the face's art (anim::Mascot.art) at that scale: the hit, the
    // region, the box and the card keep to the art, not the frame's margins
    let mut mascot = None;
    let mut body = Vec::new();
    let mut frame = CHAR_BOX;
    let mut character = CHAR_BOX;
    let mut reach = None;
    if let Some(mm) = inp.mascot {
        frame = character_rect(mm.w, mm.h);
        let ([x, y, w, h], clip) = art_cut(frame, mm.clip, mm.art);
        character = [x, y, w, h];
        // a new face's swap: the pack's own frames where it ships a swap
        // atlas, else the picture gone for a step or scaled about its foot,
        // as the game pops its hologram between poses; the hit and the
        // region keep the face's own place
        let mut shown: f32 = 1.0;
        let (mut x, mut y, mut w, mut h) = (x, y, w, h);
        let (mut img, mut clip) = (&mm.img, clip);
        if let Some(g) = inp.swap.filter(|_| !inp.still) {
            if let Some(sw) = inp.swap_atlas {
                // the atlas's frame in the face's place, cut to the swap
                // sheet's own art as a face's is, at no other scale; its
                // glitch ghosts are of the same frame
                let k = swap_frame(g, sw.meta.fps);
                if k < i64::from(sw.meta.frames) {
                    let (rect, cut) = art_cut(frame, sw.meta.clip(k as u32), sw.art);
                    [x, y, w, h] = rect;
                    // the window's region takes the frame's rect in too
                    // (Stage.reach), or what lies past the face's art is cut
                    reach = Some([x - 5.0, y - 5.0, w + 10.0, h + 10.0]);
                    clip = cut;
                    img = &sw.img;
                    wake.push(now - g + swap_at(k + 1, sw.meta.fps));
                }
            } else {
                let k = step(g);
                if k < SWAP_STEPS {
                    let (sx, sy) = SWAP[k as usize];
                    if sx == 0.0 {
                        shown = 0.0;
                    } else {
                        (x, y) = (x + w * (1.0 - sx) / 2.0, y + h * (1.0 - sy));
                        (w, h) = (w * sx, h * sy);
                    }
                    wake.push(now - g + step_at(k + 1));
                }
            }
        }
        // an event's glitch: two ghosts of the picture, tinted red and
        // cyan, split either way, and the picture itself jittered; the hit
        // and the region keep the picture's own place
        let (mut gx, mut gy) = (x, y);
        if let Some(g) = inp.glitch.filter(|_| !inp.still) {
            let k = step(g);
            if k < GLITCH_STEPS {
                let (red, cyan, (jx, jy)) = GLITCH[k as usize];
                for (dx, tint) in [(red, c.cut), (cyan, c.work)] {
                    let ghost = scene::image(x + dx, y, w, h, img, clip);
                    body.push(d.prims.len());
                    d.add_at(scene::tinted(ghost, tint), GHOST_K * f64::from(shown));
                }
                (gx, gy) = (x + jx, y + jy);
                wake.push(now - g + step_at(k + 1));
            }
        }
        // drawn while gone too, at no strength: the animator steps the
        // `mascot` prim's frame
        mascot = Some(d.prims.len());
        body.push(d.prims.len());
        let mut pic = scene::image(gx, gy, w, h, img, clip);
        pic.opacity *= shown;
        d.add(pic);
    }
    // the mouth is a fraction of the whole frame, where the pack put it
    let [fx, fy, fw, fh] = frame;
    let mouth = (fx + inp.mouth.0 * fw, fy + inp.mouth.1 * fh);
    let [cx0, cy0, cw, ch] = character;
    if inp.moving {
        let out = art::dashed_rrect(cx0 - 4.0, cy0 - 4.0, cw + 8.0, ch + 8.0, 0.0, 3.0, 3.0);
        if let Some(p) = scene::path(&out, 0, alpha(c.text, 0.6), 1.0, false, false) {
            body.push(d.prims.len());
            d.add(p);
        }
    }
    d.add(scene::hit(
        "character",
        cx0,
        cy0,
        cw,
        ch,
        0.0,
        scene::MOVE,
        0,
    ));
    region.push([cx0 - 5.0, cy0 - 5.0, cw + 10.0, ch + 10.0]);
    if !inp.still {
        // the boot-in's keys are held 2 frames each on the box's 30 a second
        if let Some(t) = inp.boot.filter(|&t| t < BOOT_MS) {
            wake.push(now - t + step_at(step(t) + 1));
        }
    }
    boot_apply(&mut d.prims, &body, boot(inp.boot, inp.still));
    // the panel's opacity, as the boot-in's strengths are put: the marks
    // and chrome at it, the character whole
    boot_apply(&mut d.prims, &body, (inp.opacity, inp.opacity, 1.0));
    // the loading screen's frames: drawn in a window of its own at the
    // screen's bottom centre (loading_screen), timed with the stage
    if let Some((t, loaded)) = inp.loading
        && loading(t, loaded, inp.still).is_some()
    {
        if !inp.still {
            wake.push(now - t + step_at(step(t) + 1));
        } else if let Some(at) = loading_edges(loaded).into_iter().flatten().find(|&e| e > t) {
            wake.push(now - t + at);
        }
    }
    // the box and the card sit by the character
    let (marks_right, say_at) = (cx0 + cw + 5.0, [cx0 - 5.0, cy0 - 5.0, cw + 10.0, ch + 10.0]);
    Stage {
        prims: d.prims,
        w: STAGE_W,
        h: STAGE_H,
        mascot,
        character,
        mouth,
        items,
        region,
        reach,
        marks_right,
        say_at,
        wake: wake.into_iter().min(),
    }
}

// ---- the gauges ------------------------------------------------------

/// How far in from the work area's bottom the gauge window is held, units.
pub const GAUGE_MARGIN: f64 = 4.0;
/// How far in from the work area's left the gauge window stands, units: the
/// game's badge left (69) less the card's padding (12) and the red
/// drawings' column left of the badge (bars::DECOR_W).
pub const GAUGE_X: f64 = 69.0 - 12.0 - crate::bars::DECOR_W;
/// How far down from the work area's top the gauge's topmost line (the grey
/// line, the badge's top) stands, units: the game's 40 on the bent screen.
pub const GAUGE_TOP: f64 = 40.0;
/// the card's top padding (card::PAD_TOP), above that line in the window
const GAUGE_PAD_TOP: f64 = 9.0;

/// The gauge window's corner on a work area, screen pixels at `px` a unit.
pub fn gauge_corner(work: model::Rect, px: f64) -> (i32, i32) {
    (
        work.x + (GAUGE_X * px).round() as i32,
        work.y + ((GAUGE_TOP - GAUGE_PAD_TOP) * px).round() as i32,
    )
}

// ---- the quests ------------------------------------------------------

/// How far in from the work area's right edge the quest window stands, units:
/// the game's crosshair is 38 from the edge, 14 of them the list's padding.
pub const QUEST_MARGIN: f64 = 24.0;

/// How far down from the work area's top the quest window stands, units.
pub const QUEST_TOP: f64 = 120.0;

/// The quest window's corner on a work area, screen pixels at `px` a unit:
/// its right edge `w` pixels wide at the work area's.
pub fn quests_corner(work: model::Rect, w: i32, px: f64) -> (i32, i32) {
    (
        work.right() - w - (QUEST_MARGIN * px).round() as i32,
        work.y + (QUEST_TOP * px).round() as i32,
    )
}

/// The quest window's top and the foot it may run to, screen pixels, clear
/// of the stage's marks (`marks`, its character and tags): where it stands
/// (`q`, run to `foot`) unless that meets them, then `gap` below them or,
/// where more room is above them, ending `gap` over them. The stage stands
/// over the quests (App::stack), so they make way for it, wherever it is
/// dragged.
pub fn quests_clear(q: model::Rect, marks: Option<model::Rect>, foot: i32, gap: i32) -> (i32, i32) {
    let Some(m) = marks else {
        return (q.y, foot);
    };
    let meets = m.x < q.right() && m.right() > q.x && m.y < q.bottom() && m.bottom() > q.y;
    if !meets {
        return (q.y, foot);
    }
    let below = m.bottom() + gap;
    if foot - below >= m.y - gap - q.y {
        (below, foot)
    } else {
        (q.y, m.y - gap)
    }
}

/// What the gauge window is drawn from.
pub struct GaugesIn<'a> {
    pub snap: &'a Value,
    pub c: &'a Colours,
    pub now_ms: i64,
    pub wall: crate::clock::Wall<'a>,
    /// the panel's opacity
    pub opacity: f64,
    /// the bars in motion: their drops, and the last usage ask's vanish
    pub fx: &'a crate::bars::Fx,
    /// device pixels a unit: the gauge window's scale factor
    pub scale: f64,
    /// every provider's card, not the first one's alone (App::gauges_open)
    pub open: bool,
}

/// The gauge window drawn: the card of the provider nearest its limit, and
/// `open` the others' stacked edge to edge under it.
pub struct Gauges {
    pub prims: Vec<Prim>,
    pub w: f64,
    pub h: f64,
    /// each card as a gauge item, its rect in the window's units
    pub items: Vec<Item>,
    /// what of the window takes the pointer: the cards
    pub region: Vec<[f64; 4]>,
    /// when next a bar moves, epoch ms; None while all stand
    pub wake: Option<i64>,
}

/// The gauge window: the Character view card (card::ram) of each provider
/// with a chat open or usage spent lately, in model::usage_order: the first
/// permanently, the others while `open`; clicks passing through. A usage ask out takes
/// the bars away for bars::VANISH_MS, then they come back as the dialog's
/// picker enters (card::Appear's body), the badge and the red drawings
/// standing; no blink.
pub fn gauges(inp: &GaugesIn, m: &dyn Measure) -> Gauges {
    let mut out = Gauges {
        prims: Vec::new(),
        w: 0.0,
        h: 0.0,
        items: Vec::new(),
        region: Vec::new(),
        wake: crate::bars::wake(inp.fx, inp.now_ms),
    };
    let appear = inp.fx.asked.map(|at| {
        // the titles long at rest; the body from the vanish's end
        card::appear(at - 60_000, Some(at + crate::bars::VANISH_MS), inp.now_ms)
    });
    let mut y = 0.0;
    for (i, u) in model::usage_order(inp.snap).into_iter().enumerate() {
        let row = crate::panel::usage_row(u);
        let head = card_head(inp.c, &row, inp.snap, inp.now_ms, None);
        let ci = card::In {
            row: &row,
            model: None,
            open: false,
            said: None,
            look: crate::look::hud_card(),
            opacity: inp.opacity,
            now_ms: inp.now_ms,
            wall: inp.wall,
            head: Some(head),
            motion: None,
            scale: inp.scale,
            fx: Some(inp.fx),
            gauge: card::Gauge::WINDOW,
            bare: false,
            scroll: 0.0,
            open_runs: &[],
            replies: &[],
            reply_lit: None,
            reply_sent: None,
            older: card::Older::More,
            compose: None,
            ask: None,
            answered: None,
        };
        let Some(c) = card::build(&ci, m) else {
            continue;
        };
        let w = c.hud_width();
        // a hidden card's width too: opening the window moves no status box
        out.w = out.w.max(w);
        if i > 0 && !inp.open {
            continue;
        }
        // a frame at the EXP line's reset, so its level-up plays on time
        out.wake = out
            .wake
            .into_iter()
            .chain(card::exp_reset(u, inp.now_ms))
            .min();
        let Some(head) = &ci.head else { continue };
        let dy = dev(y, inp.scale) as f32;
        for mut p in card::face_hud(&c, ci.look, head, inp.opacity, appear) {
            p.y += dy;
            out.prims.push(p);
        }
        let key = s(&row, "key");
        let rect = [0.0, y, w, c.height];
        out.prims.push(scene::hit(
            &key,
            rect[0],
            rect[1],
            rect[2],
            rect[3],
            0.0,
            scene::HAND,
            0,
        ));
        out.items.push(Item {
            key,
            row,
            rect,
            tile: None,
            tip: String::new(),
        });
        out.region.push(rect);
        y += c.height;
    }
    // the status boxes, to the right of the bars (at the window's left with
    // no bars); each is an item, as a gauge's card is, for its hover card
    let boxes = status_boxes(inp.snap, inp.now_ms);
    if !boxes.is_empty() {
        let mut x = if out.w > 0.0 { out.w + BOX_GAP } else { 0.0 };
        for b in &boxes {
            let mut d = Draw::new(inp.opacity);
            status_box(&mut d, inp.c, x, GAUGE_PAD_TOP, b, m);
            out.prims.extend(d.prims);
            let rect = [x, GAUGE_PAD_TOP, BOX_W, BOX_TEXT_H + BOX_W];
            // every box in the region: the window's region clips its
            // drawing too (win32::set_region), so a box left out of it is
            // never seen
            out.region.push(rect);
            if let Some(row) = &b.row {
                out.items.push(Item {
                    key: s(row, "key"),
                    row: row.clone(),
                    rect,
                    tile: None,
                    tip: String::new(),
                });
            }
            x += BOX_W + BOX_GAP;
        }
        out.w = out.w.max(x - BOX_GAP);
        out.h = out.h.max(GAUGE_PAD_TOP + BOX_TEXT_H + BOX_W + 2.0);
        // the reload's seconds and its ring move
        if boxes.iter().any(|b| b.kind == BoxKind::Reload) {
            out.wake = out.wake.into_iter().chain([inp.now_ms + BOX_TICK_MS]).min();
        }
    }
    out.h = out.h.max(y);
    out
}

// ---- the status boxes ------------------------------------------------

/// Memory shows its box above this percent of the commit limit in use
/// (header.memoryPct, written above the same figure by the collectors).
pub const MEM_BOX_FROM: i64 = 85;
/// ...and its text is red above this.
pub const MEM_RED_FROM: i64 = 90;
/// How long a reload ask's box stands: the collectors' own 30 s (the
/// reload notice's life from `seenAt`).
pub const RELOAD_BOX_MS: i64 = 30_000;
/// How often the reload box's seconds and ring are drawn again.
const BOX_TICK_MS: i64 = 100;
/// The tile, units: a square, its top-right and bottom-left corners cut,
/// as the game's status effect tiles beside its health bar are.
const BOX_W: f64 = 36.0;
const BOX_CUT: f64 = 7.0;
/// The tile's lit edge, and its dim track where the sweep has gone.
const BOX_LINE: f64 = 2.0;
const BOX_TRACK_LINE: f64 = 1.5;
/// The lit share's fill, and the whole tile's dark ground: near opaque, as
/// a bright window behind showed through a thinner one and drowned the lit
/// share.
const BOX_LIT_FILL: f64 = 0.28;
const BOX_GROUND: u32 = 0xE608_1418;
/// Between boxes, and between the bars and the first.
const BOX_GAP: f64 = 10.0;
/// The figure above the tile.
const BOX_TEXT_H: f64 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxKind {
    Memory,
    Reload,
    /// a service in trouble (the host's `service` note): a pulse
    Service,
    /// the watcher or an error note: a red `!`
    Alert,
}

/// One status box: what it says above its tile, its share (0 to 1: the
/// memory in use, the reload's time gone, an alert's whole), whether its
/// text and tile are red, whether its icon is red whatever the text, and
/// the notice row its hover card says in a few words (memory's percent
/// and leaks, the reload's window, an alert's notes).
#[derive(Clone, Debug, PartialEq)]
pub struct StatusBox {
    pub kind: BoxKind,
    pub text: String,
    pub frac: f64,
    pub red: bool,
    pub icon_red: bool,
    pub row: Option<Value>,
}

/// The header's notes of the marker words (model::note_notice's), as one
/// row: the first's, its text all of theirs, a line each. In the order of
/// `words`, whatever the header's: the first word is the head, and a long
/// text is cut from the end.
fn note_row(snap: &Value, words: &[&str]) -> Option<Value> {
    let header = model::get(snap, "header")?;
    let notes = model::list(header, "notes");
    let place = |r: &Value| words.iter().position(|w| eq(&s(r, "word"), w));
    let mut rows: Vec<Value> = notes
        .iter()
        .enumerate()
        .filter(|(_, n)| crate::clock::truthy(Some(n)))
        .map(|(i, n)| model::note_notice(n, i as i64))
        .filter(|r| place(r).is_some())
        .collect();
    rows.sort_by_key(place);
    let mut row = rows.first()?.clone();
    row["text"] = Value::String(
        rows.iter()
            .map(|r| s(r, "text"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    Some(row)
}

/// A status box's hover card row: a notice (no keys, no chip), its head
/// `word`, its few words `text`.
fn tip_row(key: &str, word: &str, tone: &str, text: &str) -> Value {
    serde_json::json!({ "key": key, "kind": "notice", "provider": "", "sessionId": "",
        "cwd": "", "tone": tone, "word": word, "text": text })
}

/// The status boxes the snapshot has at `now_ms`, in the order MEM, RLD, SVC,
/// `!`.
/// Memory: above [MEM_BOX_FROM] percent in use (header.memoryPct), its ring
/// the percent of a whole turn; or while a program leaks (a leak note or
/// header.leaks entry), its icon red and, at or under the limit, its text
/// LEAK (an empty track for the ring when the percent is not known), its
/// row the leak notes. Reload: the first reload ask until
/// [RELOAD_BOX_MS] after its `seenAt`, its ring the share of that gone and
/// its text the seconds left (an ask with no `seenAt` has no timer, so no
/// box). Service: one pulse for the host's service notes (a provider's
/// status page in trouble), no text, a full ring, red only while one is an
/// error (a major outage), its row those notes; never the `!`'s. Alert: one `!`
/// for a watcher, an error or a state note (a status word not known), a full
/// red ring, its row those notes.
pub fn status_boxes(snap: &Value, now_ms: i64) -> Vec<StatusBox> {
    let mut out = Vec::new();
    let header = model::get(snap, "header");
    let pct = header
        .and_then(|h| model::get(h, "memoryPct"))
        .and_then(Value::as_f64)
        .map(|p| p.floor() as i64);
    let mut leak = note_row(snap, &["LEAK"]);
    if leak.is_none()
        && let Some(h) = header
    {
        let names: Vec<String> = model::list(h, "leaks")
            .iter()
            .map(|l| s(l, "name"))
            .collect();
        if !names.is_empty() {
            let text = names.join("\n");
            leak = Some(tip_row("notice:leak:0", "LEAK", "warn", &text));
        }
    }
    let over = pct.filter(|&p| p > MEM_BOX_FROM);
    if over.is_some() || leak.is_some() {
        // its hover card: a few words, as a tile is only an icon - the
        // percent over the limit, then what leaks
        let icon_red = leak.is_some();
        let used = over.map(|p| format!("{p}% used"));
        let row = match leak {
            Some(mut l) => {
                if let Some(u) = used {
                    l["text"] = Value::String(format!("{u}\n{}", s(&l, "text")));
                }
                Some(l)
            }
            None => used.map(|u| tip_row("notice:memory", "MEMORY", "warn", &u)),
        };
        out.push(StatusBox {
            kind: BoxKind::Memory,
            text: match over {
                Some(p) => format!("{p}%"),
                None => "LEAK".into(),
            },
            frac: pct.map_or(0.0, |p| (p as f64 / 100.0).clamp(0.0, 1.0)),
            red: pct.is_some_and(|p| p > MEM_RED_FROM),
            icon_red,
            row,
        });
    }
    if let Some(first) = model::reloads(snap).first()
        && model::get(first, "seenAt").is_some_and(|v| v.is_number())
    {
        let gone = (now_ms - model::n(first, "seenAt")).max(0);
        if gone < RELOAD_BOX_MS {
            // its hover card: which window, no more
            let mut win = s(first, "window");
            if win.is_empty() {
                win = "a VS Code window".into();
            }
            let key = format!("notice:reload:{}", model::n(first, "pid"));
            out.push(StatusBox {
                kind: BoxKind::Reload,
                text: ((RELOAD_BOX_MS - gone + 999) / 1000).to_string(),
                frac: gone as f64 / RELOAD_BOX_MS as f64,
                red: false,
                icon_red: false,
                row: Some(tip_row(&key, "RELOAD", "dim", &win)),
            });
        }
    }
    if let Some(row) = note_row(snap, &["STATUS"]) {
        let red = header.is_some_and(|h| {
            model::list(h, "notes")
                .iter()
                .any(|n| eq(&s(n, "kind"), "service") && eq(&s(n, "tone"), "error"))
        });
        out.push(StatusBox {
            kind: BoxKind::Service,
            text: String::new(),
            frac: 1.0,
            red,
            icon_red: red,
            row: Some(row),
        });
    }
    if let Some(row) = note_row(snap, &["WATCHER", "ERROR", "STATE"]) {
        out.push(StatusBox {
            kind: BoxKind::Alert,
            text: String::new(),
            frac: 1.0,
            red: true,
            icon_red: true,
            row: Some(row),
        });
    }
    out
}

/// The tile's corners, clockwise from the top left: a square `w` wide at
/// (x, y), its top-right and bottom-left corners cut by `cut`.
fn tile_corners(x: f64, y: f64, w: f64, cut: f64) -> [P; 6] {
    let (r, b) = (x + w, y + w);
    [
        (x, y),
        (r - cut, y),
        (r, y + cut),
        (r, b),
        (x + cut, b),
        (x, b - cut),
    ]
}

/// Where a ray from (cx, cy) at turn `u` (0 at the top, clockwise) leaves
/// the convex polygon `poly`.
fn ray_hit(poly: &[P], (cx, cy): P, u: f64) -> P {
    let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * u;
    let (dx, dy) = (a.cos(), a.sin());
    let mut best = f64::INFINITY;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (ex, ey) = (q.0 - p.0, q.1 - p.1);
        let den = dx * ey - dy * ex;
        if den.abs() < 1e-12 {
            continue;
        }
        let (wx, wy) = (p.0 - cx, p.1 - cy);
        let t = (wx * ey - wy * ex) / den;
        let s = (wx * dy - wy * dx) / den;
        if t > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&s) {
            best = best.min(t);
        }
    }
    (cx + dx * best, cy + dy * best)
}

/// The edge of the convex polygon `poly` about its centre `c`, swept
/// clockwise from turn `u0` to `u1` (0 the top, 1 the top again): the
/// points where rays at those turns leave it, its corners between them
/// kept sharp. The game's cooldown sweep, on a tile's edge, not a ring.
fn tile_sweep(poly: &[P], c: P, u0: f64, u1: f64) -> Vec<P> {
    let turn = |p: &P| {
        ((p.1 - c.1).atan2(p.0 - c.0) + std::f64::consts::FRAC_PI_2)
            .rem_euclid(std::f64::consts::TAU)
            / std::f64::consts::TAU
    };
    let mut us: Vec<f64> = poly
        .iter()
        .map(turn)
        .filter(|u| *u > u0 && *u < u1)
        .collect();
    us.push(u0);
    us.push(u1);
    us.sort_by(f64::total_cmp);
    us.into_iter().map(|u| ray_hit(poly, c, u)).collect()
}

/// The box's icon, in 12 x 12: a chip for memory, a turning arrow for a
/// reload; none for an alert, whose mark is the warning triangle
/// (card::attention).
fn box_icon(kind: BoxKind) -> Option<Shape> {
    Some(Shape::parse(match kind {
        BoxKind::Memory => {
            "M3,3 H9 V9 H3 Z M5,1 V3 M7,1 V3 M5,9 V11 M7,9 V11 M1,5 H3 M1,7 H3 M9,5 H11 M9,7 H11"
        }
        BoxKind::Reload => "M10,6 A4,4 0 1 1 8.6,3 M9.2,1 V3.4 H6.8",
        BoxKind::Service => "M1,6 H4 L5.5,2.5 L7,9.5 L8.5,6 H11",
        BoxKind::Alert => return None,
    }))
}

/// The share of a box's tile that is lit: the reload's time left (its
/// share gone goes dark), the memory in use, an alert whole.
fn box_lit(b: &StatusBox) -> f64 {
    match b.kind {
        BoxKind::Reload => 1.0 - b.frac,
        _ => b.frac,
    }
    .clamp(0.0, 1.0)
}

/// A status box at (x, y), the top-left of its figure's line, drawn as the
/// game's status effect tile beside its health bar: the figure centred
/// over a square with its top-right and bottom-left corners cut, on a dark
/// ground. From the top clockwise the share gone is dark, its edge a dim
/// track; the rest is lit, a tinted fill and a bright edge, so a timer
/// drains clockwise as the game's do. The icon in the middle.
fn status_box(d: &mut Draw, c: &Colours, x: f64, y: f64, b: &StatusBox, m: &dyn Measure) {
    let ink = if b.red { c.cut } else { c.text };
    let font = timer_font(face(m));
    if !b.text.is_empty() {
        d.add(scene::text(
            x - BOX_GAP / 2.0,
            y,
            BOX_W + BOX_GAP,
            BOX_TEXT_H,
            &b.text,
            ink,
            font,
            false,
            1,
            1,
        ));
    }
    let ty = y + BOX_TEXT_H;
    let poly = tile_corners(x, ty, BOX_W, BOX_CUT);
    let centre = (x + BOX_W / 2.0, ty + BOX_W / 2.0);
    let tile = art::chamfer(x, ty, BOX_W, BOX_W, 0.0, BOX_CUT, 0.0, BOX_CUT);
    d.add_opt(scene::path(
        &tile,
        BOX_GROUND,
        c.box_track,
        BOX_TRACK_LINE,
        false,
        false,
    ));
    let lit = box_lit(b);
    if lit >= 1.0 {
        d.add_opt(scene::path(
            &tile,
            alpha(ink, BOX_LIT_FILL),
            ink,
            BOX_LINE,
            false,
            false,
        ));
    } else if lit > 0.0 {
        let edge = tile_sweep(&poly, centre, 1.0 - lit, 1.0);
        let mut pie = vec![centre];
        pie.extend(edge.iter().copied());
        d.add_opt(scene::path(
            &Shape::from_figures(&[(pie, true)]),
            alpha(ink, BOX_LIT_FILL),
            0,
            0.0,
            false,
            false,
        ));
        d.add_opt(scene::path(
            &Shape::from_figures(&[(edge, false)]),
            0,
            ink,
            BOX_LINE,
            false,
            false,
        ));
    }
    let icon_ink = if b.icon_red {
        c.cut
    } else if lit > 0.0 {
        ink
    } else {
        c.box_track
    };
    let Some(icon) = box_icon(b.kind) else {
        let side = 24.0;
        let (ix, iy) = (centre.0 - side / 2.0, centre.1 - side / 2.0);
        return crate::card::attention(d, ix, iy, side, icon_ink);
    };
    let icon = icon.xf(art::Xf::scale(1.5, centre.0 - 9.0, centre.1 - 9.0));
    d.add_opt(scene::path(&icon, 0, icon_ink, 1.6, true, true));
}

/// An ease-out `ms` long from `t0`: 0 before, 1 after.
pub(crate) fn ease(t: i64, t0: i64, ms: i64) -> f64 {
    let k = ((t - t0) as f64 / ms as f64).clamp(0.0, 1.0);
    1.0 - (1.0 - k).powi(3)
}

/// Whether a row swiped `dist` aside is killed, the kill distance being
/// `kill`: a row that can be deleted, at it or past it.
pub fn killed_at(dist: f64, kill: f64, refused: bool) -> bool {
    !refused && dist >= kill
}

/// The ground a row swiped aside in Panel view uncovers (panel::draw): the
/// space the row left, bare until the pull reaches the kill, then a red
/// block with the bin and a grey one with the row menu's dots beside the
/// row, pulled or let go open - or, on its way out, one block of Gmail's
/// delete red with a black bin on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// the row's slot, units from the panel's corner
    pub slot: [f64; 4],
    /// how far the pointer has pulled the row, units, + to the right: the
    /// kill goes by it
    pub pull: f64,
    /// how far the row has slid, units, signed as the pull
    pub slid: f64,
    /// the pull that kills (panel::swipe_kill)
    pub kill: f64,
    /// a row that may not be deleted: its red block and bin are locked
    /// (LOCKED alpha), and held open its click says IN USE
    pub refused: bool,
    /// the slot closing up after the row went, 0 to 1
    pub shut: f64,
    /// the row is not on its way out (pulled, held open, or springing back):
    /// from the first move, the grey and the red block
    pub split: bool,
    /// the row goes out to be snoozed or archived: its ground is the grey,
    /// not delete red
    pub kept: bool,
    /// the grey block's colour
    pub grey: u32,
}

/// Gmail's delete red, and the black bin on it.
const BIN_RED: u32 = 0xFFE0_6C60;
const BIN_INK: u32 = 0xFF00_0000;
/// The strength of a locked (in use) row's red block and bin.
const LOCKED: f64 = 0.4;

/// A row swiped aside, pulled or let go open, uncovers two blocks from its
/// first move: the grey one with the dots beside the row, shown first, and
/// past it the red one with the bin (dimmed while locked), outermost. Each
/// glyph rides at the middle of a block's full width (panel::more_w) next
/// to the one inside it, cut to what is uncovered, until its block is that
/// wide; a wider red block centres the bin. A row on its way out goes over
/// one block of Gmail's red with a black bin at the slot's edge, at one
/// size either way, cut to what the row has uncovered (over the grey, with
/// no bin, for a snooze or an archive). Square-cornered, as the game's
/// plates are.
pub fn swipe_ground(d: &mut Draw, g: &Ground) {
    let [x, y, w, full] = g.slot;
    let shut = g.shut.clamp(0.0, 1.0);
    let h = full * (1.0 - shut);
    if h <= 0.0 {
        return;
    }
    let dist = g.pull.abs();
    let dead = killed_at(dist, g.kill, g.refused);
    let lock = if g.refused { LOCKED } else { 1.0 };
    // the mark in the space the row left, on the side it left it
    let right = g.slid >= 0.0;
    let span = g.slid.abs().min(w);
    let open = g.split && span > 0.0;
    let sx0 = if right { x } else { x + w - span };
    let [rx, _, rw, _] = crate::panel::bin_rect(g.slot, g.slid);
    let [gx, _, gw, _] = crate::panel::more_rect(g.slot, g.slid);
    if open {
        if rw > 0.0 {
            d.add(scene::rect(rx, y, rw, h, 0.0, alpha(BIN_RED, lock), 0, 0.0));
        }
        d.add(scene::rect(gx, y, gw, h, 0.0, g.grey, 0, 0.0));
    } else if dead {
        let ground = if g.kept { g.grey } else { BIN_RED };
        d.add(scene::rect(sx0, y, span, h, 0.0, ground, 0, 0.0));
    }
    if shut > 0.0 {
        return;
    }
    if open {
        // each glyph's box: its block at full width, next to the row (the
        // grey) or the grey (the red) while narrower; a wider red its own
        let mw = crate::panel::more_w();
        let (gbx, rbx) = if right {
            (x + span - mw, x + span - 2.0 * mw)
        } else {
            (x + w - span, x + w - span + mw)
        };
        let (rbx, rbw) = if rw >= mw { (rx, rw) } else { (rbx, mw) };
        let a = (0.18 * h).clamp(3.0, 6.0);
        let k = 0.24 * a;
        if rw > 0.0 {
            let from = d.prims.len();
            let (bw, bh) = (7.0 * k, 8.25 * k);
            let bin = art::bin_glyph().xf(art::Xf::scale(
                k,
                rbx + (rbw - bw) / 2.0 - 1.5 * k,
                y + (h - bh) / 2.0 - 1.25 * k,
            ));
            let sw = (0.2 * a).max(1.2);
            d.add_opt(scene::path(&bin, 0, alpha(BIN_INK, lock), sw, true, true));
            scene::cut(&mut d.prims[from..], (rx, y, rw, h));
        }
        let from = d.prims.len();
        let dots = art::dots_glyph().xf(art::Xf::scale(
            k,
            gbx + (mw - 10.0 * k) / 2.0,
            y + (h - 10.0 * k) / 2.0,
        ));
        d.add_opt(scene::path(&dots, BIN_INK, 0, 0.0, false, false));
        scene::cut(&mut d.prims[from..], (gx, y, gw, h));
    } else if dead && !g.kept {
        // the same size whichever way the row went and however far: it
        // stands at the slot's own edge, the space the row left uncovering
        // it - and what is not uncovered yet is cut, not shrunk
        let from = d.prims.len();
        let a = (0.18 * h).clamp(3.0, 6.0);
        // the bin's 7 x 8.25 strokes in its 10 x 10 box
        let (k, pad) = (0.24 * a, 4.0);
        let (bw, bh) = (7.0 * k, 8.25 * k);
        let x0 = if right {
            x + pad
        } else {
            x + w - pad - bw.ceil()
        };
        let bin = art::bin_glyph().xf(art::Xf::scale(
            k,
            x0 - 1.5 * k,
            y + (h - bh) / 2.0 - 1.25 * k,
        ));
        let sw = (0.2 * a).max(1.2);
        d.add_opt(scene::path(&bin, 0, BIN_INK, sw, true, true));
        scene::cut(&mut d.prims[from..], (sx0, y, span, h));
    }
}

/// How far a "+" reaches from the middle of a pull's slot, each way, units.
const PLUS_ARM: f64 = 6.0;
const PLUS_STROKE: f64 = 1.6;

/// The ground a divider pulled in Panel view uncovers (panel::draw): the
/// swipe's grey, square-cornered, over the slot `rect`, and on it a black "+"
/// at its middle - dimmed while `refused` (a folder with no `cwd`, which no
/// chat can be opened in: the same lock as an in-use row's bin). `plus` false
/// leaves the mark to the caller, whose open wheel takes its place.
pub fn pull_ground(d: &mut Draw, rect: [f64; 4], grey: u32, refused: bool, plus: bool) {
    let [x, y, w, h] = rect;
    if h <= 0.0 {
        return;
    }
    d.add(scene::rect(x, y, w, h, 0.0, grey, 0, 0.0));
    if !plus {
        return;
    }
    let ink = alpha(BIN_INK, if refused { LOCKED } else { 1.0 });
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let from = d.prims.len();
    d.add(scene::rect(
        cx - PLUS_ARM,
        cy - PLUS_STROKE / 2.0,
        2.0 * PLUS_ARM,
        PLUS_STROKE,
        0.0,
        ink,
        0,
        0.0,
    ));
    d.add(scene::rect(
        cx - PLUS_STROKE / 2.0,
        cy - PLUS_ARM,
        PLUS_STROKE,
        2.0 * PLUS_ARM,
        0.0,
        ink,
        0,
        0.0,
    ));
    // a slot not yet open as far as the mark is tall shows what it has
    scene::cut(&mut d.prims[from..], (x, y, w, h));
}

// the boot-in: its length, its flicker's keys (each held for BOOT_KEY_MS,
// none eased) and how far the live marks trail the chrome
pub const BOOT_MS: i64 = 450;
const BOOT_KEY_MS: i64 = 64;
const BOOT_KEYS: [f64; 6] = [0.0, 0.85, 0.15, 1.0, 0.45, 1.0];
const BOOT_LAG: i64 = 50;

/// The boot flicker's strength `t` ms in: out before it, then its keys
/// held, the last held on.
pub fn flicker(t: i64) -> f64 {
    if t < 0 {
        return 0.0;
    }
    BOOT_KEYS[(t / BOOT_KEY_MS).min(BOOT_KEYS.len() as i64 - 1) as usize]
}

/// The boot-in `t` ms in as (chrome, live, body) strengths: the chrome
/// flickers up first, the live marks (cyan, gold) a beat behind, the
/// character fades in over the whole of it. All 1 at rest - `t` none or
/// past BOOT_MS - and with animations off (`still`).
pub fn boot(t: Option<i64>, still: bool) -> (f64, f64, f64) {
    match t {
        Some(t) if !still && t < BOOT_MS => (
            flicker(t),
            flicker(t - BOOT_LAG),
            (t as f64 / BOOT_MS as f64).clamp(0.0, 1.0),
        ),
        _ => (1.0, 1.0, 1.0),
    }
}

// the startup loading screen (BREACHING...), two phases in one spot at the
// screen's bottom centre, a window of its own (app.rs LOAD). Phase 1: a ring with a turning glyph over a thin bar
// that eases toward LOAD_EASE while the first snapshot is awaited (at least
// LOAD_MIN_MS), then fills in LOAD_FILL_MS. Phase 2: the bar and ring give
// way to the BREACHING... chip, held LOAD_HOLD_MS, then faded in LOAD_FADE_MS.
pub const LOAD_MIN_MS: i64 = 1500;
const LOAD_EASE: f64 = 0.9;
const LOAD_FILL_MS: i64 = 200;
const LOAD_HOLD_MS: i64 = 700;
const LOAD_FADE_MS: i64 = 150;

/// What the loading screen shows: the chip (phase 2) or the ring and bar,
/// the bar's share, and the strength of it all (the fade).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loading {
    pub chip: bool,
    pub bar: f64,
    pub fade: f64,
}

/// When the loading screen's phases change, ms from the process start, once
/// the snapshot is in at `loaded`: the bar whole, the chip in, the chip's
/// hold out. Empty until it is.
fn loading_edges(loaded: Option<i64>) -> Option<[i64; 3]> {
    let full = loaded?.max(LOAD_MIN_MS);
    Some([
        full,
        full + LOAD_FILL_MS,
        full + LOAD_FILL_MS + LOAD_HOLD_MS,
    ])
}

/// The loading screen `t` ms after the process began, the first snapshot in
/// at `loaded` ms (None: not yet). None once it is over. With animations off
/// (`still`) the bar is whole at once when the snapshot is in and the time
/// out, and the chip's hold ends with no fade.
pub fn loading(t: i64, loaded: Option<i64>, still: bool) -> Option<Loading> {
    let ease = (t as f64 / LOAD_MIN_MS as f64).clamp(0.0, 1.0);
    let ease = LOAD_EASE * (1.0 - (1.0 - ease) * (1.0 - ease));
    let wait = Loading {
        chip: false,
        bar: ease,
        fade: 1.0,
    };
    let Some([full, chip, out]) = loading_edges(loaded) else {
        return Some(wait);
    };
    if t < full {
        return Some(wait);
    }
    if t < chip {
        let k = if still {
            1.0
        } else {
            LOAD_EASE + (1.0 - LOAD_EASE) * (t - full) as f64 / LOAD_FILL_MS as f64
        };
        return Some(Loading { bar: k, ..wait });
    }
    let chip_in = Loading {
        chip: true,
        bar: 1.0,
        fade: 1.0,
    };
    if t < out {
        return Some(chip_in);
    }
    if still || t >= out + LOAD_FADE_MS {
        return None;
    }
    Some(Loading {
        fade: 1.0 - (t - out) as f64 / LOAD_FADE_MS as f64,
        ..chip_in
    })
}

/// The loading screen's window, units: both phases fit, the chip the
/// widest.
pub const LOAD_W: f64 = 280.0;
pub const LOAD_H: f64 = 80.0;
/// The chip's middle, down the window.
const LOAD_MID: f64 = LOAD_H - 28.0;
/// The chip's middle, down the screen: where the game has it.
const LOAD_DOWN: f64 = 0.814;

/// The loading window's corner, screen pixels, at `px` pixels a unit: centred,
/// the chip LOAD_DOWN of the monitor's height down, never past the work area.
pub fn loading_corner(work: model::Rect, monitor: model::Rect, px: f64) -> (i32, i32) {
    let (w, h) = ((LOAD_W * px).ceil() as i32, (LOAD_H * px).ceil() as i32);
    let mid = f64::from(monitor.y) + f64::from(monitor.h) * LOAD_DOWN;
    (
        work.x + (work.w - w) / 2,
        ((mid - LOAD_MID * px).round() as i32).min(work.bottom() - h),
    )
}

/// The loading screen in its own LOAD_W by LOAD_H window (`k` from
/// `loading`, `t` ms along): a red ring with a glyph of two arcs turning
/// inside it over a thin red bar, or in their place the dark chip with its
/// red outline and BREACHING... in cyan, its dots counting. `still` stands
/// the turn and the dots.
pub fn loading_screen(
    m: &dyn Measure,
    c: &Colours,
    face: &'static str,
    t: i64,
    k: &Loading,
    still: bool,
    opacity: f64,
) -> Vec<Prim> {
    let mut d = Draw::new(1.0);
    draw_loading(&mut d, m, c, face, t, k, still, opacity);
    d.prims
}

#[allow(clippy::too_many_arguments)]
fn draw_loading(
    d: &mut Draw,
    m: &dyn Measure,
    c: &Colours,
    face: &'static str,
    t: i64,
    k: &Loading,
    still: bool,
    opacity: f64,
) {
    let fade = k.fade * opacity;
    let cx = LOAD_W / 2.0;
    // the two phases' shared spot: ring and bar stand over the chip's box
    let (ch, mid) = (36.0, LOAD_MID);
    if k.chip {
        let font = Font::new(22.0).weight(700).tracking(2.0).face(face);
        let dots = if still {
            3
        } else {
            1 + (t / 250).rem_euclid(3) as usize
        };
        let text = format!("BREACHING{}", ".".repeat(dots));
        let (tw, th) = m.size("BREACHING...", font, None, 0);
        let cw = tw.ceil() + 28.0;
        d.add(scene::rect(
            cx - cw / 2.0,
            mid - ch / 2.0,
            cw,
            ch,
            0.0,
            alpha(c.tag_fill, fade),
            alpha(c.chrome, fade),
            1.0,
        ));
        d.add(scene::text(
            cx - cw / 2.0 + 14.0,
            mid - th / 2.0,
            tw.ceil() + 2.0,
            th,
            &text,
            alpha(c.work, fade),
            font,
            false,
            1,
            0,
        ));
        return;
    }
    let red = alpha(c.chrome, fade);
    // the video's proportions off the bar's width: the ring 0.29 of it, 0.06
    // of it above the bar, the bar 1/19 of it tall
    let bw = 150.0;
    let (bh, gap, rr) = (bw / 19.0, bw * 0.06, bw * 0.29 / 2.0);
    let (bx, by) = (cx - bw / 2.0, LOAD_H - 8.0 - bh);
    let ry = by - gap - rr;
    // the outer ring, still; a dark band in (the disc at 0.8 of its radius); the disc turning once a second
    d.add_opt(scene::path(
        &Shape::circle(cx, ry, rr - 1.0),
        0,
        red,
        2.0,
        false,
        true,
    ));
    let (ro, ri) = (rr * 0.8, rr * 0.36);
    let a = if still {
        0.0
    } else {
        (t as f64 * 0.36).to_radians()
    };
    let at = |r: f64, ang: f64| (cx + r * ang.cos(), ry + r * ang.sin());
    let mut disc = Shape::default();
    for half in [0.0, std::f64::consts::PI] {
        // a C half 164 degrees round, its end drawn out to an arrow tip
        // that chases into the narrow cut before the other half
        let (s, e) = (a + half + 8f64.to_radians(), a + half + 172f64.to_radians());
        let (p0, p1) = (at(ro, s), at(ro, e));
        let tip = at((ro + ri) / 2.0, e + 10f64.to_radians());
        let (q1, q0) = (at(ri, e), at(ri, s));
        disc = disc.and(Shape::parse(&format!(
            "M{} {} A{ro} {ro} 0 0 1 {} {} L{} {} L{} {} A{ri} {ri} 0 0 0 {} {} Z",
            p0.0, p0.1, p1.0, p1.1, tip.0, tip.1, q1.0, q1.1, q0.0, q0.1
        )));
    }
    d.add_opt(scene::path(&disc, red, 0, 0.0, false, false));
    // the centre: a small hole with a thin ring in it
    d.add_opt(scene::path(
        &Shape::circle(cx, ry, rr * 0.2),
        0,
        red,
        1.2,
        false,
        true,
    ));
    // the bar under it
    d.add(scene::rect(bx, by, bw, bh, 0.0, 0, red, 1.0));
    let fill = (bw - 3.0) * k.bar;
    if fill >= 0.5 {
        d.add(scene::rect(
            bx + 1.5,
            by + 1.5,
            fill,
            bh - 3.0,
            0.0,
            red,
            0,
            0.0,
        ));
    }
}

/// Whether a mark is live by its colour: the cyan or the gold. A path's
/// colour is its stroke where it has one, else its fill.
fn is_live(p: &Prim) -> bool {
    let c = if p.kind == 2 && p.sw > 0.0 && p.stroke.alpha() != 0 {
        p.stroke
    } else {
        p.fill
    };
    let (r, g, b) = (
        i32::from(c.red()),
        i32::from(c.green()),
        i32::from(c.blue()),
    );
    g > r + 0x30 || (r > 0xC0 && g > 0x90 && b < 0x80)
}

/// The stage's prims at the boot-in's strengths `k` (chrome, live, body):
/// each prim's opacity scaled by its group's - the `body` prims (the
/// character and what rides with it), else the live marks, else the
/// chrome, halos with it. A hit takes no part.
fn boot_apply(prims: &mut [Prim], body: &[usize], k: (f64, f64, f64)) {
    if k == (1.0, 1.0, 1.0) {
        return;
    }
    for (i, p) in prims.iter_mut().enumerate() {
        if p.kind == 3 {
            continue;
        }
        let g = if body.contains(&i) {
            k.2
        } else if is_live(p) {
            k.1
        } else {
            k.0
        };
        p.opacity *= g as f32;
    }
}

// the event glitch: its steps (100 ms on the box's 30ths), the ghosts'
// strength and, for each step, the red ghost's dx, the cyan one's dx and
// the picture's own jitter
pub const GLITCH_STEPS: i64 = 3;
const GHOST_K: f64 = 0.6;
const GLITCH: [(f64, f64, (f64, f64)); 3] = [
    (-3.0, 2.0, (1.0, 0.0)),
    (2.0, -3.0, (-1.0, 1.0)),
    (-2.0, 3.0, (0.0, -1.0)),
];

// a new face's swap, the game's pop between its hologram's poses read off
// its footage: per step (the box's 30ths) the picture's width and height
// scale about its foot, 0 for a step it is gone; the old face goes in the
// first, the new one stretches, shrinks, goes, squashes and settles
pub const SWAP_STEPS: i64 = 6;
const SWAP: [(f64, f64); 6] = [
    (0.0, 0.0),
    (0.8, 1.3),
    (0.8, 1.3),
    (0.45, 0.45),
    (0.0, 0.0),
    (1.3, 0.6),
];

/// A usage window's percent and its colour: model::window_tone's name in the
/// HUD's own colours, not look::hud_card's, as a pack may override them.
fn window_fill(c: &Colours, stale: bool, win: &Value) -> (f64, u32) {
    let pct = model::f(win, "percent").clamp(0.0, 100.0);
    let fill = match model::window_tone(stale, win) {
        "faint" => c.dim,
        "critical" => c.cut,
        "warning" => c.primary,
        _ => c.text,
    };
    (pct, fill)
}

// ---- the speech box --------------------------------------------------

/// A reply in the picker: what a pick sends, its words, and whether it is
/// the action that goes on (primary) or the rest (secondary).
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub id: String,
    pub label: String,
    pub primary: bool,
}

/// The reply picker: its rows, the one selected, the asking chat's name,
/// a switch under way - the row it came from and its step (`step`, 0
/// to `SWITCH_STEPS`) - and whether the mouse has left the lit row: then
/// no row is lit (the bar goes with the mouse), the key badge and pointer
/// staying on the selected one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picker {
    pub rows: Vec<Reply>,
    pub sel: usize,
    pub speaker: String,
    pub switch: Option<(usize, i64)>,
    pub away: bool,
}

/// A pack's swap atlas, played once at its own fps in place of SWAP: the
/// frame `ms` into it - floor(ms * fps / 1000), over from the atlas's
/// `frames` - and when frame `k` begins, ms, the first at which that frame
/// is the one [swap_frame] gives. [swap_ms] is when it is over.
pub fn swap_frame(ms: i64, fps: u32) -> i64 {
    ms.max(0) * i64::from(fps) / 1000
}

pub fn swap_at(k: i64, fps: u32) -> i64 {
    let fps = i64::from(fps.max(1));
    (k * 1000 + fps - 1) / fps
}

pub fn swap_ms(frames: u32, fps: u32) -> i64 {
    swap_at(i64::from(frames), fps)
}

/// The step `t` ms into a motion: the game's dialogue animates in 30ths
/// of a second, each held, none eased.
pub fn step(t: i64) -> i64 {
    t.max(0) * 30 / 1000
}

/// When step `k` begins, ms from its motion's start.
pub fn step_at(k: i64) -> i64 {
    (k * 1000 + 29) / 30
}

/// The name's appear at rest: LINE_SEQ's last step.
pub const LINE_REST: i64 = LINE_SEQ.len() as i64 - 1;

/// The line's appear at rest, however long its words: they are whole by
/// this step, 0.8 s.
pub const TYPE_REST: i64 = 23;

/// How many of a line's `total` characters are typed at step `k`: two and a
/// half a step, 75 a second as picklog's, and faster where that would not
/// have them whole at `TYPE_REST`. The game flickers its line in whole; the
/// typing is the user's call.
pub fn typed_at(k: i64, total: usize) -> usize {
    let k = k.clamp(0, TYPE_REST) as usize + 1;
    (k * 5 / 2)
        .max(total * k / (TYPE_REST as usize + 1))
        .min(total)
}

/// The first `n` characters of `s`.
pub fn typed_part(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(at, _)| &s[..at])
}

/// The picker's entrance, measured off the game's footage (30 fps = the
/// box's steps): steps 0-3 the selected row's bar is a solid stub 2/9, 4/9,
/// 6/9, 8/9 wide with dark text along the whole row (`HUB_WIPE` steps),
/// step 4 the full plate; the cluster fades in over the wipe (`HUB_FADE`)
/// and slides in from the left over `HUB_REST` steps (`HUB_SLIDE`, times
/// `SAY_K`), no vertical motion; still at step `HUB_REST`.
pub const HUB_WIPE: i64 = 4;
pub const HUB_REST: i64 = 7;
/// The cluster's opacity per wipe step.
const HUB_FADE: [f64; HUB_WIPE as usize] = [1.0, 0.55, 0.72, 0.90];
/// The cluster's x offset per step, game px (times `SAY_K`).
const HUB_SLIDE: [f64; HUB_REST as usize] = [0., -12., -10., -8., -5., -3., -1.];

/// A box's replies come once its line has been said: `ROWS_CH_MS` a
/// character, `ROWS_FLOOR_MS` at the least - the game's, measured off its
/// footage (docs/skin-pack.md "dialog"): never with the line, 0.87 s after
/// "V.", 2.4 s after 32 characters, 4.5-4.8 s after 56.
pub const ROWS_FLOOR_MS: i64 = 800;
pub const ROWS_CH_MS: i64 = 70;

/// How long after its line of `chars` characters a box's replies come;
/// at once for a box with no words.
pub fn rows_wait_ms(chars: usize) -> i64 {
    if chars == 0 {
        return 0;
    }
    (ROWS_CH_MS * chars as i64).max(ROWS_FLOOR_MS)
}

/// The rows' top under the box's plate.
const ROWS_GAP: f64 = 4.0 * SAY_K;

/// A switch: the new plate wiped in and the old one wiped out in this
/// many steps, then still.
pub const SWITCH_STEPS: i64 = 4;

/// The next step after `now` of a motion begun at `at` that rests at step
/// `rest`; none once it rests.
pub fn next_step(at: i64, rest: i64, now: i64) -> Option<i64> {
    let k = step(now - at);
    (k < rest).then(|| at + step_at(k + 1))
}

/// A key the picker takes: a row's digit (1 the top), up, down, Enter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Digit(usize),
    Up,
    Down,
    Enter,
}

/// The picker of `rows` rows, `sel` selected, after `key`: the row
/// selected and whether it is picked. A digit or an arrow selects - the
/// arrows held at the ends - and Enter picks; None for no rows or a digit
/// past them.
pub fn on_key(rows: usize, sel: usize, key: Key) -> Option<(usize, bool)> {
    if rows == 0 {
        return None;
    }
    let sel = sel.min(rows - 1);
    match key {
        Key::Digit(d) => (1..=rows).contains(&d).then(|| (d - 1, false)),
        Key::Up => Some((sel.saturating_sub(1), false)),
        Key::Down => Some(((sel + 1).min(rows - 1), false)),
        Key::Enter => Some((sel, true)),
    }
}

/// A timed default's timer: the part of its step left. It shows no
/// count of seconds, only the bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub left: f64,
}

/// The timer's part left at `now` of a step of `step` ms from `start`:
/// draining linearly, 1 to 0.
pub fn drain(start: i64, step: i64, now: i64) -> f64 {
    if step <= 0 {
        return 0.0;
    }
    1.0 - ((now - start) as f64 / step as f64).clamp(0.0, 1.0)
}

/// The ask's timer at `now`: its step from `from`, when the box first
/// had its `deadline` (epoch ms), to that deadline. The host answers at
/// the deadline: the box only shows it.
pub fn ask_timer(deadline: i64, from: i64, now: i64) -> Timer {
    Timer {
        left: drain(from, deadline - from, now),
    }
}

/// The timer's next step after `now`: every `TIMER_MS` while it drains
/// smoothly, else its seconds' next change; none once it is out.
pub fn timer_wake(deadline: i64, now: i64, smooth: bool) -> Option<i64> {
    let left = deadline - now;
    if left <= 0 {
        return None;
    }
    let second = now + (left - 1).rem_euclid(1000) + 1;
    Some(if smooth {
        (now + TIMER_MS).min(second)
    } else {
        second
    })
}

/// The smooth timer's step, ms: 20 a second, enough for a 2 px bar.
pub const TIMER_MS: i64 = 50;

/// The canon's timed dialog bar, game-1080p units (hud-spec 3.7, measured
/// off Dialog-timed.mp4): a box 398 by 10, `TIMER_GAP` over the replies'
/// first plate, its left at theirs.
pub(crate) const TIMER_W: f64 = 398.0;
pub(crate) const TIMER_H: f64 = 10.0;
const TIMER_GAP: f64 = 16.0;

/// A countdown bar, the canon's timed dialog's: a 1-unit outline in `edge`
/// round `w` by `TIMER_H` from `(x, y)`, a 1-unit ring in `ring` inside it,
/// and inside that the `left` share of the 6-unit fill, anchored left so it
/// drains to its left end. The unlit inside stays clear, no head and no
/// cut corners, as the game's. `u` is the unit (`SAY_K` in the box, 1 on a
/// card); at `scale` every edge is on a whole device pixel and each frame
/// a whole pixel or more thick, so the thin lines stay crisp and even.
#[allow(clippy::too_many_arguments)]
pub(crate) fn timer_bar(
    d: &mut Draw,
    x: f64,
    y: f64,
    w: f64,
    left: f64,
    u: f64,
    scale: f64,
    (fill, edge, ring): (u32, u32, u32),
) {
    let t = (u * scale).round().max(1.0) / scale;
    let (x, y) = (dev(x, scale), dev(y, scale));
    let (w, h) = (dev(x + w, scale) - x, dev(TIMER_H * u, scale));
    // a frame `inset` in, `t` thick
    let mut frame = |inset: f64, col: u32| {
        let (fx, fy, fw, fh) = (x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset);
        for [rx, ry, rw, rh] in [
            [fx, fy, fw, t],
            [fx, fy + fh - t, fw, t],
            [fx, fy + t, t, fh - 2.0 * t],
            [fx + fw - t, fy + t, t, fh - 2.0 * t],
        ] {
            d.add(scene::rect(rx, ry, rw, rh, 0.0, col, 0, 0.0));
        }
    };
    frame(0.0, edge);
    frame(t, ring);
    let fw = dev((w - 4.0 * t) * left.clamp(0.0, 1.0), scale);
    if fw > 0.0 {
        d.add(scene::rect(
            x + 2.0 * t,
            y + 2.0 * t,
            fw,
            h - 4.0 * t,
            0.0,
            fill,
            0,
            0.0,
        ));
    }
}

/// The box's motion now, in steps (`step`): the line's appear (LINE_SEQ
/// and `typed_at`, `TYPE_REST` its rest) and the picker's entrance (`HUB_REST` its rest:
/// the bar's wipe and the cluster's fade and slide). Nothing fades out: a
/// pick, a dismiss and the box's going cut it at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motion {
    pub line: i64,
    pub hub: i64,
}

impl Motion {
    /// The box at rest (the tests' look: the app's box always moves).
    #[cfg(test)]
    pub const STILL: Motion = Motion {
        line: TYPE_REST,
        hub: HUB_REST,
    };
}

/// The motion `line` ms into the line's appear and `hub` ms into the
/// picker's.
pub fn appear(line: i64, hub: i64) -> Motion {
    Motion {
        line: step(line).min(TYPE_REST),
        hub: step(hub).min(HUB_REST),
    }
}

/// What the box says and how.
pub struct SayIn<'a> {
    pub c: &'a Colours,
    /// the HUD's face: the timer's word
    pub face: &'static str,
    /// the speaker's name, said `Name:`; for a status line, STATUS
    pub label: String,
    pub status: bool,
    pub text: String,
    /// a mark before `text`, standing for the words it left out
    pub mark: Option<&'static str>,
    /// a P1's line: the red tone
    pub warn: bool,
    pub picker: Option<&'a Picker>,
    pub timer: Option<Timer>,
    pub motion: Motion,
    /// device pixels a unit: the window's scale factor, 1.0 in the tests.
    /// The reply rows and the window's corner sit on whole device pixels
    /// (`dev`)
    pub scale: f64,
}

/// The box's size, units, before it is placed: its plate alone.
pub struct SayLaid {
    pub box_w: f64,
    pub box_h: f64,
    lines: Vec<String>,
    label: String,
    label_w: f64,
    /// each reply's text width
    rows: Vec<f64>,
}

/// The gap between the name and the words: none with no name.
fn label_gap(label: &str) -> f64 {
    if label.is_empty() { 0.0 } else { LINE_GAP }
}

/// The room a mark takes before the words, its own width and the gap.
fn mark_room(mark: Option<&str>) -> f64 {
    if mark.is_some() {
        SAY_MARK + SAY_MARK_GAP
    } else {
        0.0
    }
}

/// The box laid out: the turn wrapped at the text's column, its lines
/// hung under the text's start, not the name's, and the plate round them.
/// No name (a scene's, App::scene_content) is no label and no gap.
pub fn say_laid(inp: &SayIn, m: &dyn Measure) -> SayLaid {
    let label = if inp.status {
        "STATUS".to_string()
    } else if inp.label.is_empty() {
        String::new()
    } else {
        format!("{}:", inp.label)
    };
    let label_w = m.size(&label, LINE_FONT, None, 0).0.ceil();
    let room = mark_room(inp.mark);
    let lines = speech::wrap(&inp.text, LINE_WRAP - room, LINE_FONT, m);
    let text_w = lines
        .iter()
        .map(|l| m.size(l, LINE_FONT, None, 0).0)
        .fold(0.0, f64::max);
    let [pl, pt, pr, pb] = PAD;
    let box_w = (pl + label_w + label_gap(&label) + room + text_w + pr).ceil();
    let n = lines.len().max(1) as f64;
    let box_h = pt + (n - 1.0) * LINE_PITCH + pb;
    let rows = inp.picker.map_or(Vec::new(), |p| {
        p.rows
            .iter()
            .map(|r| m.size(&r.label, row_font(inp.face), None, 0).0.ceil())
            .collect()
    });
    SayLaid {
        box_w,
        box_h,
        lines,
        label,
        label_w,
        rows,
    }
}

/// Where a list's rows start under a plate `bh` tall; a timed list's bar
/// takes the rows' first place, they go under it.
fn rows_top(bh: f64, timed: bool, scale: f64) -> f64 {
    if timed {
        dev(bh + ROWS_GAP, scale) + (TIMER_H + TIMER_GAP) * SAY_K
    } else {
        bh + ROWS_GAP
    }
}

/// The asking chat's tag's width, its name as drawn.
fn tag_w(name: &str, m: &dyn Measure) -> f64 {
    (TAG_PADS.0 + m.size(name, TAG_FONT, None, 0).0 + TAG_PADS.1).ceil()
}

/// All the box takes of the screen but its feather, `[x, y, w, h]` in units
/// from the plate's corner: the plate, the replies under it and the badge and
/// name left of them. `p` is the replies the box has, shown yet or not, and
/// `timed` whether a timer bar comes with them: it is placed by this from its
/// first frame, so the plate stays put when they come in. By the plate alone
/// the last rows ran off the screen's foot.
pub fn say_reach(
    laid: &SayLaid,
    p: Option<&Picker>,
    timed: bool,
    face: &'static str,
    m: &dyn Measure,
    scale: f64,
) -> [f64; 4] {
    let (bw, bh) = (laid.box_w, laid.box_h);
    let Some(p) = p.filter(|p| !p.rows.is_empty()) else {
        return [0.0, 0.0, bw, bh];
    };
    let p0 = PAD[0];
    let most = p
        .rows
        .iter()
        .map(|r| m.size(&r.label, row_font(face), None, 0).0.ceil())
        .fold(0.0, f64::max)
        + ROW_PAD;
    let mut left = (p0 - ROW_REACH).min(0.0);
    if !p.speaker.is_empty() {
        left = left.min(p0 - TAG_GAP - tag_w(&p.speaker.to_uppercase(), m));
    }
    let mut right = bw.max(p0 + most);
    if timed {
        right = right.max(p0 + TIMER_W * SAY_K);
    }
    let (t, h) = row_span(rows_top(bh, timed, scale), p.rows.len() - 1, scale);
    [left, 0.0, right - left, t + h]
}

/// The box drawn.
pub struct Say {
    pub prims: Vec<Prim>,
    pub w: f64,
    pub h: f64,
    /// where the plate's corner is in the window
    pub box_at: P,
    /// each line's text prim: the tests read where the lines start
    #[cfg_attr(not(test), allow(dead_code))]
    pub lines: Vec<usize>,
    /// each reply's place: `reply:<i>` and its rect
    pub rows: Vec<(String, [f64; 4])>,
    pub region: Vec<[f64; 4]>,
}

/// Which side of the stage the box went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Below,
}

/// The box's gap under the stage, units: the stage's own foot already
/// stands clear of the arcs, so a little more is enough.
const SAY_BELOW: f64 = 10.0;

/// Where the box goes, all in screen pixels, `size` its plate and `reach` all
/// it takes, `[x, y, w, h]` from the plate's corner ([say_reach]) - the
/// plate's corner back:
/// centred under the stage by `SAY_BELOW` when all of it fits on the work area,
/// like a subtitle under the speaker; else left of the stage with a `16k` gap,
/// else right of the character (`marks_right`) by `34k`, the plate's top at
/// the mouth less `16k`; all of it held to the work area, its top left first
/// where it is larger than that.
pub fn place_say(
    stage: [f64; 4],
    marks_right: f64,
    mouth: P,
    size: P,
    reach: [f64; 4],
    work: [f64; 4],
    k: f64,
) -> (P, Side) {
    let [sx, sy, sw, sh] = stage;
    let [wx, wy, ww, wh] = work;
    let w = size.0;
    let [rx, ry, rw, rh] = reach;
    let hold_x = |x: f64| x.clamp(wx - rx, (wx + ww - rx - rw).max(wx - rx));
    let hold_y = |y: f64| y.clamp(wy - ry, (wy + wh - ry - rh).max(wy - ry));
    let below = sy + sh + SAY_BELOW * k;
    if below + ry + rh <= wy + wh {
        return ((hold_x(sx + (sw - w) / 2.0), below), Side::Below);
    }
    let top = hold_y(mouth.1 - 16.0 * k);
    let left = sx - 16.0 * k - rx - rw;
    if left + rx >= wx {
        return ((left, top), Side::Left);
    }
    let right = marks_right + 34.0 * k - rx;
    if right + rx + rw <= wx + ww {
        return ((right, top), Side::Right);
    }
    let x = hold_x(sx + (sw - w) / 2.0);
    ((x, hold_y(below)), Side::Below)
}

/// [place_say] with the visor's bend counted: `bent` is the screen top and
/// foot the whole box is bent to with its plate's corner there. The bend
/// comes after the placing and moves the box by where it stands, so what it
/// carries off the work area is taken off the area and the box placed again;
/// a few rounds settle it.
#[allow(clippy::too_many_arguments)]
pub fn place_say_bent(
    stage: [f64; 4],
    marks_right: f64,
    mouth: P,
    size: P,
    reach: [f64; 4],
    work: [f64; 4],
    k: f64,
    bent: &dyn Fn(P) -> (f64, f64),
) -> (P, Side) {
    let [wx, wy, ww, wh] = work;
    let place = |area| place_say(stage, marks_right, mouth, size, reach, area, k);
    let (mut up, mut down) = (0.0, 0.0);
    let mut got = place(work);
    for _ in 0..4 {
        let (top, foot) = bent(got.0);
        let (over_top, over_foot) = ((wy - top).max(0.0), (foot - (wy + wh)).max(0.0));
        if over_top < 0.5 && over_foot < 0.5 {
            break;
        }
        up += over_top;
        down += over_foot;
        got = place([wx, wy + up, ww, (wh - up - down).max(0.0)]);
    }
    got
}

/// `a`'s colour `k` of the way to `b`'s, `a`'s alpha kept.
pub(crate) fn mix(a: u32, b: u32, k: f64) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (f64::from((a >> s) & 0xFF), f64::from((b >> s) & 0xFF));
        ((x + (y - x) * k).round() as u32) << s
    };
    (a & 0xFF00_0000) | ch(16) | ch(8) | ch(0)
}

/// The text's top for its baseline at `base` in `f`.
fn top_of(base: f64, f: Font) -> f64 {
    base - ASCENT * f.size
}

/// A text of the speech box over its 1-unit drop shadow, both at `a`;
/// the text's prim.
#[allow(clippy::too_many_arguments)]
fn shadowed(
    d: &mut Draw,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    s: &str,
    argb: u32,
    shadow: u32,
    f: Font,
    a: f64,
) -> usize {
    for (dx, col) in [(SAY_K.max(0.5), shadow), (0.0, argb)] {
        let mut p = scene::text(x + dx, y + dx, w, h, s, col, f, false, 1, 0);
        p.opacity = a as f32;
        d.add(p);
    }
    d.prims.len() - 1
}

/// `v` units moved to the nearest whole device pixel at `scale` pixels a
/// unit: `round(v * scale) / scale`. At 1.0 it is the whole unit.
pub fn dev(v: f64, scale: f64) -> f64 {
    (v * scale).round() / scale
}

/// `v` units, not whole ones, on a whole device pixel at a `scale` other
/// than 1.0; at 1.0 untouched. For the lefts and the badges' tops, which
/// were never whole units: the goldens at 100 % keep their fractions, above
/// it they sit on the grid too. (Rows differ in their tops, which `dev`
/// rounds at every scale, not in their lefts.)
pub fn fine(v: f64, scale: f64) -> f64 {
    if scale == 1.0 { v } else { dev(v, scale) }
}

/// The top of row `i` of a picker whose list starts at `top`: on a whole
/// device pixel, as its text (`row_text_top`). Each row is rounded from its
/// exact place, so the rows never drift from the pitch; at a scale where
/// `ROW_PITCH` is not whole pixels (1.25: 43.75) the steps are 43 or 44, in
/// the same pattern for every list, and every row's origin meets the pixel
/// grid alike.
fn row_top(top: f64, i: usize, scale: f64) -> f64 {
    dev(top + ROW_PITCH * i as f64, scale)
}

/// A row's plate height at `scale`: `ROW_H`, its bottom on a whole device
/// pixel above 100 % (`y` already is one); at 1.0 untouched.
fn row_plate_h(y: f64, scale: f64) -> f64 {
    if scale == 1.0 {
        ROW_H
    } else {
        dev(y + ROW_H, scale) - y
    }
}

/// The span of row `i`'s target, top and height: from its own top boundary
/// to the next row's, each on a whole device pixel above 100 % (`fine`), so
/// the targets tile exactly at any scale. At 1.0 it is `ROW_PITCH` from
/// the row's top less half of what the pitch has over `ROW_H`.
fn row_span(top: f64, i: usize, scale: f64) -> (f64, f64) {
    let edge = |i: usize| fine(row_top(top, i, scale) - (ROW_PITCH - ROW_H) / 2.0, scale);
    let t = edge(i);
    if scale == 1.0 {
        (t, ROW_PITCH)
    } else {
        (t, edge(i + 1) - t)
    }
}

/// The top of a reply's text in the row at `y`: centred in `ROW_H`, on a
/// whole device pixel (`y` already is, so the text sits the same distance
/// under every row's top).
fn row_text_top(y: f64, rh: f64, scale: f64) -> f64 {
    dev(y + (ROW_H - rh) / 2.0, scale)
}

/// A reply row's text, not on the lit plate: in the row's own colour over
/// a halo of eight black copies 1 unit out, 45 degrees apart, at 0.35 -
/// the same for every colour, so the rows differ in their ink only. The
/// halo's offsets stay in units, not device pixels: the origin (`x`, `y`)
/// is on a whole device pixel for every row, so the same offsets land the
/// same way on every row at any scale.
#[allow(clippy::too_many_arguments)]
fn reply_text(d: &mut Draw, x: f64, y: f64, w: f64, h: f64, label: &str, lit: u32, font: Font) {
    for i in 0..8 {
        let t = f64::from(i) * std::f64::consts::FRAC_PI_4;
        d.add(scene::text(
            x + t.cos(),
            y + t.sin(),
            w,
            h,
            label,
            alpha(0xFF00_0000, 0.35),
            font,
            false,
            1,
            0,
        ));
    }
    d.add(scene::text(x, y, w, h, label, lit, font, false, 1, 0));
}

/// A bloom's rings: how far out (units) and how strong, and the eight
/// directions the copies are put in.
const BLOOM: [(f64, f64); 2] = [(1.5 * SAY_K, 0.3), (3.0 * SAY_K, 0.12)];
/// The same for the cards' heads, at `CARD_K`.
const CARD_BLOOM: [(f64, f64); 2] = [(1.5 * CARD_K, 0.3), (3.0 * CARD_K, 0.12)];
const BLOOM_DIRS: [(f64, f64); 8] = [
    (-0.7, -0.7),
    (0.0, -1.0),
    (0.7, -0.7),
    (-1.0, 0.0),
    (1.0, 0.0),
    (-0.7, 0.7),
    (0.0, 1.0),
    (0.7, 0.7),
];

/// The bloom of a text prim `p` as the dialog's name has it (`bloom_text`),
/// for the cards: its copies in `argb`, to be drawn behind it, each at the
/// opacity `p` has.
pub(crate) fn bloom_copies(p: &Prim, argb: u32) -> Vec<Prim> {
    let mut out = Vec::new();
    for (r, k) in CARD_BLOOM {
        for (dx, dy) in BLOOM_DIRS {
            let mut c = p.clone();
            c.x += (dx * r) as f32;
            c.y += (dy * r) as f32;
            c.fill = slint::Color::from_argb_encoded(alpha(argb, k));
            out.push(c);
        }
    }
    out
}

/// The name's appear at step `k` (clamped; `LINE_REST` its rest): its x
/// offset in units (at `CARD_K`: the cards' heads), its strength, its bloom.
pub(crate) fn line_at(k: i64) -> (f64, f64, f64) {
    let (nx, na, bloom) = LINE_SEQ[k.clamp(0, LINE_REST) as usize];
    (nx * CARD_K, na, bloom)
}

/// The picker's entrance at step `k` (`HUB_REST` and over its rest): the
/// plate's share wiped in (`HUB_WIPE` steps, 2/9 a step, then whole), the
/// cluster's opacity and its x offset in units.
pub(crate) fn hub_at(k: i64) -> (f64, f64, f64) {
    let k = k.clamp(0, HUB_REST);
    let wipe = if k < HUB_WIPE {
        (2 * k + 2) as f64 / 9.0
    } else {
        1.0
    };
    let fade = if k < HUB_WIPE {
        HUB_FADE[k as usize]
    } else {
        1.0
    };
    let slide = if k < HUB_REST {
        HUB_SLIDE[k as usize] * CARD_K
    } else {
        0.0
    };
    (wipe, fade, slide)
}

/// A text's bloom: copies of it around it in `argb`, fainter further out
/// - the scene has no blur.
#[allow(clippy::too_many_arguments)]
fn bloom_text(d: &mut Draw, x: f64, y: f64, w: f64, h: f64, s: &str, argb: u32, f: Font) {
    for (r, k) in BLOOM {
        for (dx, dy) in BLOOM_DIRS {
            d.add(scene::text(
                x + dx * r,
                y + dy * r,
                w,
                h,
                s,
                alpha(argb, k),
                f,
                false,
                1,
                0,
            ));
        }
    }
}

/// A see-through plate with a soft edge, `argb` inside: five nested
/// rects, each a band's share of the colour, a blur's fall over `FEATHER`
/// across the edge - the scene has no blur.
fn feathered(d: &mut Draw, x: f64, y: f64, w: f64, h: f64, argb: u32) {
    let a = f64::from(argb >> 24) / 255.0;
    let g = FEATHER / 3.0;
    let mut was: f64 = 0.0;
    for (k, share) in [
        (2.0, 0.04),
        (1.0, 0.3),
        (0.0, 0.7),
        (-1.0, 0.92),
        (-2.0, 1.0),
    ] {
        let want: f64 = a * share;
        let layer = 1.0 - (1.0 - want) / (1.0 - was);
        was = want;
        let o = k * g;
        d.add(scene::rect(
            x - o,
            y - o,
            w + 2.0 * o,
            h + 2.0 * o,
            (o + 2.0 * g).max(0.0),
            (((layer * 255.0).round() as u32) << 24) | (argb & 0x00FF_FFFF),
            0,
            0.0,
        ));
    }
}

/// The selected row's plate, `w` wide at (x, y): its bottom-right corner
/// cut, a thin dark edge all round, heavier bottom-right, and a faint
/// bloom - red for the primary - as bands out of it.
#[allow(clippy::too_many_arguments)]
fn row_plate(d: &mut Draw, c: &Colours, x: f64, y: f64, w: f64, h: f64, lit: u32, primary: bool) {
    let glow = if primary { c.bloom } else { alpha(lit, 0.25) };
    let cut = |o: f64| {
        art::chamfer(
            x - o,
            y - o,
            w + 2.0 * o,
            h + 2.0 * o,
            0.0,
            0.0,
            ROW_CUT + o * 0.59,
            0.0,
        )
    };
    for (o, k) in [(6.0 * SAY_K, 0.15), (3.0 * SAY_K, 0.3)] {
        d.add_opt(scene::path(&cut(o), alpha(glow, k), 0, 0.0, false, false));
    }
    d.add_opt(scene::path(
        &cut(SAY_K),
        alpha(c.edge, 0.6),
        0,
        0.0,
        false,
        false,
    ));
    let plate = art::chamfer(x + SAY_K, y + SAY_K, w, h, 0.0, 0.0, ROW_CUT, 0.0);
    d.add_opt(scene::path(&plate, c.edge, 0, 0.0, false, false));
    d.add_opt(scene::path(&cut(0.0), lit, 0, 0.0, false, false));
}

/// The tag's shape, its bottom-left corner `cut`, between `y0` and `y1`
/// only: a band of its fill.
#[allow(clippy::too_many_arguments)]
fn tag_band(x: f64, y: f64, w: f64, h: f64, cut: f64, y0: f64, y1: f64) -> Shape {
    let knee = y + h - cut;
    let left = |v: f64| x + (v - knee).max(0.0);
    let mut pts = vec![(left(y0), y0), (x + w, y0), (x + w, y1), (left(y1), y1)];
    if y0 < knee && knee < y1 {
        pts.push((x, knee));
    }
    Shape::poly(&pts)
}

/// The box at `laid`, its plate's corner at (0, 0); then everything moved
/// so the window's corner is the drawing's top left (`box_at` says where
/// the plate went). No line to the mouth: the game floats its dialogue
/// beside the speaker with nothing joining them.
pub fn say(inp: &SayIn, laid: &SayLaid, m: &dyn Measure) -> Say {
    let c = inp.c;
    let (bw, bh) = (laid.box_w, laid.box_h);
    let mut d = Draw::new(1.0);
    // the plate: see-through, no edge, its edge feathered
    feathered(&mut d, 0.0, 0.0, bw, bh, c.plate);
    let [pl, pt, pr, _] = PAD;
    let (nx, na, bloom) = LINE_SEQ[inp.motion.line.clamp(0, LINE_REST) as usize];
    let lh = m.size("Ag", LINE_FONT, None, 0).1;
    // the name in the red tone with the line's; a status line's label dim
    let name = if inp.status {
        c.dim
    } else if inp.warn {
        c.line
    } else {
        c.name
    };
    let (x, y) = (pl + nx * SAY_K, top_of(pt, LINE_FONT));
    let nw = laid.label_w + 2.0 * SAY_K;
    if bloom > 0.0 {
        bloom_text(
            &mut d,
            x,
            y,
            nw,
            lh,
            &laid.label,
            alpha(name, 0.75 * bloom),
            LINE_FONT,
        );
    }
    shadowed(
        &mut d,
        x,
        y,
        nw,
        lh,
        &laid.label,
        name,
        c.shadow,
        LINE_FONT,
        na,
    );
    let mut tx = pl + laid.label_w + label_gap(&laid.label);
    if let Some(name) = inp.mark {
        let top = pt - SAY_MARK_RISE;
        for (dx, col) in [(SAY_K.max(0.5), c.shadow), (0.0, c.words)] {
            if let Some(p) = scene::canon(name, tx + dx, top + dx, SAY_MARK, col) {
                d.add(p);
            }
        }
        tx += mark_room(inp.mark);
    }
    // laid out whole from its first letter: no word moves as it is typed
    let total = laid.lines.iter().map(|t| t.chars().count()).sum();
    let mut left = typed_at(inp.motion.line, total);
    let mut lines = Vec::new();
    for (k, t) in laid.lines.iter().enumerate() {
        let y = top_of(pt + k as f64 * LINE_PITCH, LINE_FONT);
        let part = typed_part(t, left);
        left = left.saturating_sub(t.chars().count());
        lines.push(shadowed(
            &mut d,
            tx,
            y,
            bw - tx,
            lh,
            part,
            c.words,
            c.shadow,
            LINE_FONT,
            1.0,
        ));
    }
    d.add(scene::hit("speech", 0.0, 0.0, bw, bh, 0.0, scene::HAND, 0));
    // the window's shape: the plate and its feather
    let mut region = vec![[-FEATHER, -FEATHER, bw + 2.0 * FEATHER, bh + 2.0 * FEATHER]];
    // the picker under the box, its plates' left (P) under the name
    let mut rows = Vec::new();
    let mut under = bh;
    let p0 = pl;
    // the timer's left, top and width: under the box by itself, or over
    // the replies as the game's (moved there below)
    let mut bar = (pl, bh + 10.0 * SAY_K, bw - pl - pr);
    if let Some(p) = inp.picker.filter(|p| !p.rows.is_empty()) {
        // a timed list's bar takes the rows' first place, they go under it
        if inp.timer.is_some() {
            bar = (p0, dev(bh + ROWS_GAP, inp.scale), TIMER_W * SAY_K);
        }
        let top = rows_top(bh, inp.timer.is_some(), inp.scale);
        let hs = inp.motion.hub.clamp(0, HUB_REST);
        let hub_from = d.prims.len();
        let rf = row_font(inp.face);
        let rh = m.size("Ag", rf, None, 0).1;
        let widths: Vec<f64> = laid.rows.iter().map(|w| w + ROW_PAD).collect();
        let most = widths.iter().copied().fold(0.0, f64::max);
        let sel = p.sel.min(p.rows.len() - 1);
        // the mouse left the lit row: no bar on any row, whatever was under
        // way (the key badge and pointer stay on the selected one)
        let switch = p.switch.filter(|&(_, k)| k < SWITCH_STEPS && !p.away);
        let lit_row = (!p.away).then_some(sel);
        let k = inp.scale;
        let tx = fine(p0 + ROW_TEXT, k);
        for (i, r) in p.rows.iter().enumerate() {
            let y = row_top(top, i, k);
            let plate_h = row_plate_h(y, k);
            let w = widths.get(i).copied().unwrap_or(ROW_PAD);
            let ty = row_text_top(y, rh, k);
            let tw = w - ROW_TEXT;
            let (lit, on) = if r.primary {
                (c.say_primary, c.on_primary)
            } else {
                (c.text, c.on_optional)
            };
            let text =
                |col: u32, w: f64| scene::text(tx, ty, w, rh, &r.label, col, rf, false, 1, 0);
            if lit_row == Some(i) && hs < HUB_WIPE {
                // appearing: a solid stub of the bar, 2/9 wider a step, its
                // text dark along the whole row
                let pw = w * (2 * hs + 2) as f64 / 9.0;
                d.add(scene::rect(p0, y, pw, plate_h, 0.0, lit, 0, 0.0));
                d.add(text(on, tw));
            } else if let Some((_, k)) = switch.filter(|_| lit_row == Some(i)) {
                // the new plate wipes in, its text dark all along
                d.add(scene::rect(
                    p0,
                    y,
                    w * (2 * k + 2) as f64 / 9.0,
                    plate_h,
                    0.0,
                    lit,
                    0,
                    0.0,
                ));
                d.add(text(on, tw));
            } else if let Some((_, k)) = switch.filter(|&(from, _)| from == i) {
                // the old plate shrinks to its left end over its text
                reply_text(&mut d, tx, ty, tw, rh, &r.label, lit, rf);
                let pw = w * (1.0 - (2 * k + 2) as f64 / 9.0);
                d.add(scene::rect(p0, y, pw, plate_h, 0.0, lit, 0, 0.0));
            } else if lit_row == Some(i) {
                row_plate(&mut d, c, p0, y, w, plate_h, lit, r.primary);
                d.add(text(on, tw));
            } else {
                // the row's own colour, a rule at its left, a dark line each side
                d.add(scene::rect(
                    p0 - SAY_K,
                    y,
                    SAY_K,
                    plate_h,
                    0.0,
                    0x6600_0000,
                    0,
                    0.0,
                ));
                d.add(scene::rect(
                    p0,
                    y,
                    2.0 * SAY_K,
                    plate_h,
                    0.0,
                    alpha(lit, 0.6),
                    0,
                    0.0,
                ));
                d.add(scene::rect(
                    p0 + 2.0 * SAY_K,
                    y,
                    SAY_K,
                    plate_h,
                    0.0,
                    0x6600_0000,
                    0,
                    0.0,
                ));
                reply_text(&mut d, tx, ty, tw, rh, &r.label, lit, rf);
            }
            // the row's target takes in its badge and pointer, 50 left of the plate
            let (hit_y, hit_h) = row_span(top, i, k);
            let hit = [p0 - ROW_REACH, hit_y, most + ROW_REACH, hit_h];
            d.add(scene::hit(
                &format!("reply:{i}"),
                hit[0],
                hit[1],
                hit[2],
                hit[3],
                0.0,
                scene::HAND,
                0,
            ));
            rows.push((format!("reply:{i}"), hit));
            under = y + ROW_H;
        }
        // the key badge on the selected row - its digit - and its pointer
        // towards the others: down from the top row, else up
        let cy = row_top(top, sel, k) + ROW_H / 2.0;
        d.add(scene::rect(
            p0 - 47.0 * SAY_K,
            cy - 14.5 * SAY_K,
            30.0 * SAY_K,
            29.0 * SAY_K,
            3.0 * SAY_K,
            0x5900_0000,
            c.text,
            2.0 * SAY_K,
        ));
        let digit = (sel + 1).to_string();
        let dh = m.size(&digit, TAG_FONT, None, 0).1;
        d.add(scene::text(
            p0 - 47.0 * SAY_K,
            cy + CAP * TAG_FONT.size / 2.0 - ASCENT * TAG_FONT.size,
            30.0 * SAY_K,
            dh,
            &digit,
            c.text,
            TAG_FONT,
            false,
            1,
            1,
        ));
        let (xa, xb) = (p0 - 15.0 * SAY_K, p0 - 7.0 * SAY_K);
        let tri = if sel == 0 {
            Shape::poly(&[
                (xa, cy + 3.0 * SAY_K),
                (xb, cy + 3.0 * SAY_K),
                ((xa + xb) / 2.0, cy + 7.0 * SAY_K),
            ])
        } else {
            Shape::poly(&[
                (xa, cy - 2.0 * SAY_K),
                (xb, cy - 2.0 * SAY_K),
                ((xa + xb) / 2.0, cy - 6.0 * SAY_K),
            ])
        };
        d.add_opt(scene::path(&tri, c.text, 0, 0.0, false, false));
        // the entrance, the game's: the cluster (all of it but the tag and
        // the targets) fades in over the wipe and slides in from the left,
        // each step's shift on a whole device pixel (above 100 %: `fine`) so
        // the rows' text stays on the pixel grid every frame (the fade is
        // only opacity)
        if hs < HUB_WIPE {
            for q in d.prims[hub_from..].iter_mut().filter(|q| q.kind != 3) {
                q.opacity *= HUB_FADE[hs as usize] as f32;
            }
        }
        if hs < HUB_REST {
            let dx = fine(HUB_SLIDE[hs as usize] * SAY_K, k) as f32;
            for q in d.prims[hub_from..].iter_mut().filter(|q| q.kind != 3) {
                q.x += dx;
            }
        }
        // the asking chat's name left of the top row
        if !p.speaker.is_empty() {
            let name = p.speaker.to_uppercase();
            let (nw, nh) = m.size(&name, TAG_FONT, None, 0);
            let w = tag_w(&name, m);
            let (x, y) = (p0 - TAG_GAP - w, top - 0.5 * SAY_K);
            // its fill's dark gradient as three bands on whole units
            let at = |k: f64| (y + TAG_H * k).round();
            for (k, f) in [(0.0, 1.0 / 6.0), (1.0, 0.5), (2.0, 5.0 / 6.0)] {
                let (y0, y1) = (
                    if k == 0.0 { y } else { at(k / 3.0) },
                    if k == 2.0 {
                        y + TAG_H
                    } else {
                        at((k + 1.0) / 3.0)
                    },
                );
                let band = tag_band(x, y, w, TAG_H, TAG_CUT, y0, y1);
                d.add_opt(scene::path(
                    &band,
                    mix(c.tag_top, c.tag_bottom, f),
                    0,
                    0.0,
                    false,
                    false,
                ));
            }
            let inner = art::chamfer(
                x + 2.5 * SAY_K,
                y + 2.5 * SAY_K,
                w - 5.0 * SAY_K,
                TAG_H - 5.0 * SAY_K,
                0.0,
                0.0,
                0.0,
                TAG_CUT - 1.5 * SAY_K,
            );
            d.add_opt(scene::path(&inner, 0, 0x8C00_0000, SAY_K, false, false));
            let edge = art::chamfer(
                x + SAY_K,
                y + SAY_K,
                w - 2.0 * SAY_K,
                TAG_H - 2.0 * SAY_K,
                0.0,
                0.0,
                0.0,
                TAG_CUT - 0.6 * SAY_K,
            );
            d.add_opt(scene::path(&edge, 0, c.tag, 2.0 * SAY_K, false, false));
            shadowed(
                &mut d,
                x + TAG_PADS.0,
                top_of(y + (TAG_H + CAP * TAG_FONT.size) / 2.0, TAG_FONT),
                nw + 2.0 * SAY_K,
                nh,
                &name,
                c.tag,
                c.shadow,
                TAG_FONT,
                1.0,
            );
            region.push([x, y, w, TAG_H]);
        }
        region.push([
            p0 - 50.0 * SAY_K,
            top - 6.0 * SAY_K,
            most + 56.0 * SAY_K,
            under - top + 12.0 * SAY_K,
        ]);
    }
    // the timer, the game's timed dialog bar: the bar alone, no count of
    // seconds by it (user call)
    if let Some(t) = &inp.timer {
        let (x, y, w) = bar;
        let tones = (c.timer, c.timer_edge, c.timer_ring);
        timer_bar(&mut d, x, y, w, t.left, SAY_K, inp.scale, tones);
        region.push([x, y, w, TIMER_H * SAY_K]);
    }
    // the window's corner the drawing's top left
    let mut prims = d.prims;
    let mut l: f64 = 0.0;
    let mut t: f64 = 0.0;
    let mut r: f64 = bw;
    let mut b: f64 = under;
    for q in &region {
        l = l.min(q[0]);
        t = t.min(q[1]);
        r = r.max(q[0] + q[2]);
        b = b.max(q[1] + q[3]);
    }
    // on whole device pixels: the window sits on physical pixels
    // (App::say_layout rounds its place), so its corner in the drawing must
    // be on one too
    let k = inp.scale;
    let (dx, dy) = ((-l * k).ceil() / k, (-t * k).ceil() / k);
    for p in &mut prims {
        p.x += dx as f32;
        p.y += dy as f32;
    }
    for q in &mut region {
        q[0] += dx;
        q[1] += dy;
    }
    for (_, q) in &mut rows {
        q[0] += dx;
        q[1] += dy;
    }
    Say {
        prims,
        w: (r + dx).ceil(),
        h: (b + dy).ceil(),
        box_at: (dx, dy),
        lines,
        rows,
        region,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look;
    use crate::scene::Fixed;
    use serde_json::json;

    const NOW: i64 = 1_760_000_000_000;

    fn colours() -> Colours {
        Colours::of(look("dark"), &Default::default())
    }

    fn say_in<'a>(c: &'a Colours, text: &str) -> SayIn<'a> {
        SayIn {
            c,
            face: "",
            label: "Mira".into(),
            status: false,
            text: text.into(),
            mark: None,
            warn: false,
            picker: None,
            timer: None,
            motion: Motion::STILL,
            scale: 1.0,
        }
    }

    /// Quiet is a mark on the row, not a state of it: its tier and its
    /// sign stay.
    #[test]
    fn a_quiet_chat_keeps_its_tier_and_sign() {
        for status in ["busy", "running"] {
            let plain = json!({ "key": "a", "kind": "session", "status": status });
            let mut quiet = plain.clone();
            quiet["quiet"] = json!({ "since": NOW, "call": "", "at": null });
            assert_eq!(tier(&quiet), tier(&plain));
            assert!(row_sign(&quiet) == row_sign(&plain));
        }
    }

    /// A pack's four colours win over the HUD's own - its `text` the
    /// spoken words' too, its `primary` the picker's plate too, its box
    /// keeping the plate's alpha - and with none the words are the game's
    /// cyan and the name its coral.
    #[test]
    fn a_packs_colours_win_and_the_words_are_cyan_without() {
        let d = look("dark");
        let c = colours();
        assert_eq!(
            (c.text, c.words, c.name, c.primary, c.say_primary),
            (
                0xFF5E_F6FF,
                0xFF5E_F6FF,
                0xFFFF_7067,
                0xFFF0_B537,
                0xFFFF_D740
            )
        );
        let pack: std::collections::BTreeMap<String, String> = [
            ("text", "#112233"),
            ("name", "#445566"),
            ("box", "#778899"),
            ("primary", "#AABBCC"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let p = Colours::of(d, &pack);
        assert_eq!(
            (p.text, p.words, p.name, p.primary, p.say_primary),
            (
                0xFF11_2233,
                0xFF11_2233,
                0xFF44_5566,
                0xFFAA_BBCC,
                0xFFAA_BBCC
            )
        );
        assert_eq!(p.plate, (d.hud("hudPlate") & 0xFF00_0000) | 0x77_8899);
        assert_eq!(c.plate, 0x6600_0000, "black at 40 %");
        assert_eq!((p.chrome, p.line), (c.chrome, c.line), "the rest the HUD's");
    }

    /// The gauge card's USAGE // label takes the shares' rule
    /// (model::window_tone) in the HUD's colours: dim when stale, cut when
    /// limited, else by the server's severity and not by the percent.
    #[test]
    fn the_usage_label_is_toned_as_the_windows_share_is() {
        let c = colours();
        let tone = |stale: bool, percent: i64, severity: &str, limited: bool| {
            let u = json!({ "provider": "Claude", "stale": stale, "windows": [
                { "label": "5h", "percent": percent, "severity": severity, "limited": limited }] });
            hover_head(&c, &crate::panel::usage_row(&u), &Value::Null, NOW, None).tone
        };
        assert_eq!(
            [
                tone(true, 95, "critical", false),
                tone(false, 60, "warning", false),
                tone(false, 80, "normal", false),
                tone(false, 40, "normal", true),
            ],
            [c.dim, c.primary, c.text, c.cut]
        );
    }

    /// The box's words cyan and its name coral; a line in the red tone has
    /// its name red, its words as ever; a status line's label dim.
    #[test]
    fn the_words_are_cyan_and_a_red_lines_name_red() {
        let c = colours();
        let col = slint::Color::from_argb_encoded;
        for (warn, status) in [(false, false), (true, false), (false, true)] {
            let mut inp = say_in(&c, "Two chats wait.");
            inp.warn = warn;
            inp.status = status;
            let laid = say_laid(&inp, &Fixed);
            let s = say(&inp, &laid, &Fixed);
            let label = if status { "STATUS" } else { "Mira:" };
            let want = if status {
                c.dim
            } else if warn {
                c.line
            } else {
                c.name
            };
            // the last of its copies: the bloom's, the shadow, then itself
            let name = s.prims.iter().rfind(|p| p.kind == 1 && p.text == label);
            assert_eq!(name.map(|p| p.fill), Some(col(want)), "warn {warn}");
            assert_eq!(s.prims[s.lines[0]].fill, col(c.words));
            assert_eq!(s.prims[s.lines[0] - 1].fill, col(c.shadow), "its shadow");
        }
    }

    /// Wrapped lines hang under the text's start: the text's column is
    /// wrapped at 785, the name not counted, and every line starts where
    /// the first line's text did; the plate is the block and its padding,
    /// 36 a line (all at SAY_K).
    #[test]
    fn the_box_hangs_its_lines_under_the_text() {
        let c = colours();
        let text = "The build is green and two of the chats wait on an answer from you now.";
        let inp = say_in(&c, text);
        let laid = say_laid(&inp, &Fixed);
        // Fixed: 14.5 a character at 29: "Mira:" 72.5, rounded up
        assert_eq!(laid.label_w, 73.0);
        assert_eq!(laid.lines.len(), 2);
        for l in &laid.lines {
            assert!(Fixed.size(l, LINE_FONT, None, 0).0 <= LINE_WRAP, "{l}");
        }
        let widest = laid
            .lines
            .iter()
            .map(|l| Fixed.size(l, LINE_FONT, None, 0).0)
            .fold(0.0, f64::max);
        assert_eq!(
            laid.box_w,
            (PAD[0] + laid.label_w + LINE_GAP + widest + PAD[2]).ceil()
        );
        assert_eq!(laid.box_h, PAD[1] + LINE_PITCH + PAD[3]);
        let s = say(&inp, &laid, &Fixed);
        let xs: Vec<f32> = s.lines.iter().map(|&i| s.prims[i].x).collect();
        assert!(xs.iter().all(|&x| x == xs[0]));
        assert!((f64::from(xs[0]) - (s.box_at.0 + PAD[0] + laid.label_w + LINE_GAP)).abs() < 1e-3);
        let ys: Vec<f64> = s.lines.iter().map(|&i| f64::from(s.prims[i].y)).collect();
        assert!((ys[1] - ys[0] - LINE_PITCH).abs() < 1e-3);
        let short = say_laid(&say_in(&c, "Hi."), &Fixed);
        assert_eq!(
            short.box_w,
            (PAD[0] + short.label_w + LINE_GAP + Fixed.size("Hi.", LINE_FONT, None, 0).0 + PAD[2])
                .ceil()
        );
        assert_eq!(short.box_h, PAD[1] + PAD[3]);
    }

    /// The timer drains linearly over its step, from all to none.
    #[test]
    fn the_timer_drains_over_its_step() {
        assert_eq!(drain(1000, 5000, 1000), 1.0);
        assert_eq!(drain(1000, 5000, 3500), 0.5);
        assert_eq!(drain(1000, 5000, 6000), 0.0);
        assert_eq!(drain(1000, 5000, 9000), 0.0);
        assert_eq!(drain(1000, 5000, 0), 1.0);
        assert_eq!(drain(1000, 0, 1000), 0.0);
    }

    /// The quests stay put clear of the stage; under it they go below its
    /// marks, or end over them where more room is above.
    #[test]
    fn the_quests_make_way_for_the_stage() {
        let q = model::Rect::new(1500, 120, 300, 400);
        let r = model::Rect::new;
        assert_eq!(quests_clear(q, None, 1000, 24), (120, 1000), "no stage");
        assert_eq!(
            quests_clear(q, Some(r(100, 100, 500, 500)), 1000, 24),
            (120, 1000),
            "left of it"
        );
        assert_eq!(
            quests_clear(q, Some(r(1400, 16, 500, 300)), 1000, 24),
            (340, 1000),
            "the stage parked top right"
        );
        assert_eq!(
            quests_clear(q, Some(r(1400, 500, 500, 300)), 1000, 24),
            (120, 476),
            "low: they end over it"
        );
    }

    /// The ask's timer drains from when the box had its deadline to it,
    /// and wakes the box each smooth step or at each second's change,
    /// never past the deadline.
    #[test]
    fn the_asks_timer_runs_to_its_deadline() {
        let t = ask_timer(6000, 1000, 2100);
        assert!((t.left - 0.78).abs() < 1e-9);
        assert_eq!(ask_timer(6000, 1000, 1000).left, 1.0);
        assert_eq!(ask_timer(6000, 1000, 7000).left, 0.0);
        assert_eq!(timer_wake(6000, 2100, false), Some(3000));
        assert_eq!(timer_wake(6000, 3000, false), Some(4000));
        assert_eq!(timer_wake(6000, 2100, true), Some(2150));
        assert_eq!(timer_wake(6000, 5980, true), Some(6000));
        assert_eq!(timer_wake(6000, 6000, true), None);
    }

    /// The motions step at 30 a second, held, no easing: the line's
    /// appear rests at its ninth step, the picker's and a switch at their
    /// fifth, and each wakes the box at its next step until then.
    #[test]
    fn the_motions_step_at_30_a_second() {
        assert_eq!((step(-5), step(0), step(33), step(34)), (0, 0, 0, 1));
        assert_eq!((step_at(1), step_at(4)), (34, 134));
        for k in 0..12 {
            assert_eq!(step(step_at(k)), k);
            assert_eq!(step(step_at(k) - 1), (k - 1).max(0));
        }
        assert_eq!(appear(0, 0), Motion { line: 0, hub: 0 });
        assert_eq!(appear(100, 50), Motion { line: 3, hub: 1 });
        assert_eq!(appear(767, 300), Motion::STILL, "typed by 767 ms");
        assert_eq!(appear(766, 133), Motion { line: 22, hub: 3 });
        assert_eq!(next_step(1000, SWITCH_STEPS, 1000), Some(1034));
        assert_eq!(next_step(1000, SWITCH_STEPS, 1100), Some(1134));
        assert_eq!(next_step(1000, SWITCH_STEPS, 1134), None);
        assert_eq!(next_step(1000, TYPE_REST, 1250), Some(1267));
        // the picker's entrance rests at its seventh step, 233 ms
        assert_eq!(appear(0, 233), Motion { line: 0, hub: 6 });
        assert_eq!(
            appear(0, 234),
            Motion {
                line: 0,
                hub: HUB_REST
            }
        );
        assert_eq!(appear(0, 5000).hub, 7);
        assert_eq!(Motion::STILL.hub, HUB_REST);
        assert_eq!(next_step(1000, HUB_REST, 1000), Some(1034));
        assert_eq!(next_step(1000, HUB_REST, 1233), Some(1234));
        assert_eq!(next_step(1000, HUB_REST, 1234), None);
    }

    /// Two and a half letters a step; a long line faster, whole at the last
    /// step whatever its length; never cut inside a character.
    #[test]
    fn a_line_is_typed_and_whole_by_the_last_step() {
        assert_eq!([0, 1, 2, 3].map(|k| typed_at(k, 40)), [2, 5, 7, 10]);
        assert_eq!((typed_at(-3, 40), typed_at(99, 40)), (2, 40));
        for total in [0, 1, 2, 57, 58, 61, 400] {
            assert_eq!(typed_at(TYPE_REST, total), total);
            for k in 0..TYPE_REST {
                assert!(typed_at(k, total) <= typed_at(k + 1, total));
            }
        }
        assert_eq!(typed_at(11, 400), 200, "half way at half the time");
        assert_eq!(typed_part("한글 ok", 2), "한글");
        assert_eq!((typed_part("ok", 0), typed_part("ok", 9)), ("", "ok"));
    }

    /// The words of a line of two rows are typed through the first, then the
    /// second, in a box that is whole from the first step.
    #[test]
    fn the_typing_goes_from_row_to_row_and_moves_nothing() {
        let c = colours();
        let text = "The build is green. Two chats wait on you, and the third one is still going.";
        let mut inp = say_in(&c, text);
        let laid = say_laid(&inp, &Fixed);
        assert!(laid.lines.len() > 1);
        let still = say(&inp, &laid, &Fixed);
        let total: usize = laid.lines.iter().map(|t| t.chars().count()).sum();
        for k in 0..=TYPE_REST {
            inp.motion.line = k;
            let s = say(&inp, &laid, &Fixed);
            assert_eq!((s.w, s.h, s.box_at), (still.w, still.h, still.box_at));
            let mut said = String::new();
            for (i, &at) in s.lines.iter().enumerate() {
                let (p, q) = (&s.prims[at], &still.prims[still.lines[i]]);
                assert_eq!((p.x, p.y, p.opacity), (q.x, q.y, 1.0), "step {k}");
                said.push_str(&p.text);
            }
            assert_eq!(said, typed_part(&laid.lines.concat(), typed_at(k, total)));
        }
    }

    /// The name's appear: each step its offset and strength, the bloom's
    /// copies once it has one, the words typed beside it; at rest the name
    /// at the plate's padding.
    #[test]
    fn the_name_flickers_in_as_the_words_are_typed() {
        let c = colours();
        let mut inp = say_in(&c, "One chat finished.");
        let laid = say_laid(&inp, &Fixed);
        let still = say(&inp, &laid, &Fixed);
        let name = |s: &Say| s.prims[s.lines[0] - 2].clone();
        assert_eq!(name(&still).text, "Mira:");
        assert!((f64::from(name(&still).x) - (still.box_at.0 + PAD[0])).abs() < 1e-3);
        for (k, &(dx, na, bloom)) in LINE_SEQ.iter().enumerate() {
            inp.motion = Motion {
                line: k as i64,
                hub: HUB_REST,
            };
            let s = say(&inp, &laid, &Fixed);
            let typed = typed_part("One chat finished.", typed_at(k as i64, 18));
            assert_eq!(s.prims[s.lines[0]].text, typed, "step {k}");
            assert_eq!(f64::from(name(&s).opacity), na as f32 as f64);
            assert!((f64::from(name(&s).x) - (s.box_at.0 + PAD[0] + dx * SAY_K)).abs() < 1e-3);
            let copies = if bloom > 0.0 { 16 } else { 0 };
            assert_eq!(s.prims.len(), still.prims.len() - 16 + copies, "step {k}");
        }
    }

    /// The picker's keys: a digit selects its row, the arrows step and
    /// hold at the ends, Enter picks the row selected; a digit past the
    /// rows, or no rows, is not the picker's.
    #[test]
    fn the_picker_takes_digits_arrows_and_enter() {
        assert_eq!(on_key(2, 0, Key::Digit(2)), Some((1, false)));
        assert_eq!(on_key(2, 1, Key::Digit(1)), Some((0, false)));
        assert_eq!(on_key(2, 0, Key::Digit(3)), None);
        assert_eq!(on_key(2, 0, Key::Digit(0)), None);
        assert_eq!(on_key(2, 0, Key::Down), Some((1, false)));
        assert_eq!(
            on_key(2, 1, Key::Down),
            Some((1, false)),
            "held at the foot"
        );
        assert_eq!(on_key(2, 0, Key::Up), Some((0, false)), "held at the top");
        assert_eq!(on_key(3, 2, Key::Up), Some((1, false)));
        assert_eq!(on_key(2, 1, Key::Enter), Some((1, true)));
        assert_eq!(on_key(0, 0, Key::Enter), None);
        assert_eq!(
            on_key(2, 5, Key::Enter),
            Some((1, true)),
            "a stale selection held to the rows"
        );
    }

    fn two_replies(sel: usize, switch: Option<(usize, i64)>) -> Picker {
        Picker {
            rows: vec![
                Reply {
                    id: "ask-go".into(),
                    label: "Continue 2".into(),
                    primary: true,
                },
                Reply {
                    id: "ask-leave".into(),
                    label: "Leave them".into(),
                    primary: false,
                },
            ],
            sel,
            speaker: "ledger".into(),
            switch,
            away: false,
        }
    }

    /// A row's plain rects: the plates of a wipe, `ROW_H` tall, wider
    /// than its rule.
    fn plates(s: &Say, row: usize) -> Vec<f64> {
        let top = s.rows[row].1[1] + (ROW_PITCH - ROW_H) / 2.0;
        s.prims
            .iter()
            .filter(|p| {
                p.kind == 0
                    && (f64::from(p.y) - top).abs() < 1e-3
                    && (f64::from(p.h) - ROW_H).abs() < 1e-3
                    && f64::from(p.w) > 2.0 * SAY_K + 1e-3
            })
            .map(|p| f64::from(p.w))
            .collect()
    }

    /// The same widths but for the prims' f32.
    fn near(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    /// A switch: the new plate wipes in and the old one out in four steps
    /// of 2/9 each, then the new one is the plate and the old row its rule.
    #[test]
    fn the_switch_wipes_in_four_steps() {
        let c = colours();
        // Fixed: 6 a character at 12, ten characters a row, ceiled
        let w = (10.0 * row_font("").size / 2.0).ceil() + ROW_PAD;
        for k in 0..SWITCH_STEPS {
            let p = two_replies(1, Some((0, k)));
            let mut inp = say_in(&c, "Two chats were cut off.");
            inp.picker = Some(&p);
            let laid = say_laid(&inp, &Fixed);
            let s = say(&inp, &laid, &Fixed);
            let share = (2 * k + 2) as f64 / 9.0;
            assert!(near(&plates(&s, 1), &[w * share]), "the new, step {k}");
            assert!(
                near(&plates(&s, 0), &[w * (1.0 - share)]),
                "the old, step {k}"
            );
        }
        let p = two_replies(1, Some((0, SWITCH_STEPS)));
        let mut inp = say_in(&c, "Two chats were cut off.");
        inp.picker = Some(&p);
        let laid = say_laid(&inp, &Fixed);
        let s = say(&inp, &laid, &Fixed);
        assert!(
            plates(&s, 0).is_empty() && plates(&s, 1).is_empty(),
            "the plate a path, the rule 2 wide"
        );
        let ids: Vec<&str> = s.rows.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["reply:0", "reply:1"]);
    }

    /// The picker's entrance, the game's: for 4 steps the bar is a solid
    /// stub 2/9, 4/9, 6/9, 8/9 wide, the cluster faded 1, 0.55, 0.72, 0.90
    /// and slid left 0, 12, 10, 8, 5, 3, 1 (times SAY_K) over 7 steps; the
    /// speaker's tag and the hit targets never move or dim, and at rest it
    /// is the still drawing.
    #[test]
    fn the_picker_enters_with_a_wipe_a_fade_and_a_slide() {
        let c = colours();
        let p = two_replies(0, None);
        let mut inp = say_in(&c, "Two chats were cut off.");
        inp.picker = Some(&p);
        let laid = say_laid(&inp, &Fixed);
        let w = (10.0 * row_font("").size / 2.0).ceil() + ROW_PAD;
        let find = |s: &Say, t: &str| {
            s.prims
                .iter()
                .rfind(|p| p.kind == 1 && p.text == t)
                .cloned()
                .unwrap()
        };
        inp.motion = Motion::STILL;
        let rest = say(&inp, &laid, &Fixed);
        let fade = [1.0, 0.55, 0.72, 0.90];
        let slide = [0.0, -12.0, -10.0, -8.0, -5.0, -3.0, -1.0];
        for hs in 0..HUB_REST {
            inp.motion = Motion {
                line: TYPE_REST,
                hub: hs,
            };
            let s = say(&inp, &laid, &Fixed);
            let k = hs as usize;
            if hs < HUB_WIPE {
                assert!(
                    near(&plates(&s, 0), &[w * (2 * hs + 2) as f64 / 9.0]),
                    "step {hs}"
                );
            }
            let (a, b) = (find(&s, "Leave them"), find(&rest, "Leave them"));
            let dim = if hs < HUB_WIPE { fade[k] } else { 1.0 };
            assert!(
                (f64::from(a.x - b.x) - slide[k] * SAY_K).abs() < 1e-3,
                "slide, step {hs}"
            );
            assert!(
                (f64::from(a.opacity) - f64::from(b.opacity) * dim).abs() < 1e-3,
                "fade, step {hs}"
            );
            let (a, b) = (find(&s, "LEDGER"), find(&rest, "LEDGER"));
            assert_eq!((a.x, a.opacity), (b.x, b.opacity), "the tag, step {hs}");
            let hits = |s: &Say| {
                s.prims
                    .iter()
                    .filter(|p| p.kind == 3)
                    .map(|p| (p.x, p.y, p.opacity))
                    .collect::<Vec<_>>()
            };
            assert_eq!(hits(&s), hits(&rest), "the targets, step {hs}");
        }
        inp.motion = appear(10_000, 234);
        let end = say(&inp, &laid, &Fixed);
        assert_eq!(end.prims.len(), rest.prims.len());
        for (a, b) in end.prims.iter().zip(&rest.prims) {
            assert_eq!((a.x, a.y, a.opacity), (b.x, b.y, b.opacity));
        }
    }

    /// The mouse left the lit row: no bar on any row - no plate, no switch,
    /// no entrance stub - every row its rule, while the key badge and
    /// pointer stay on the selected one.
    #[test]
    fn an_away_picker_lights_no_row() {
        let c = colours();
        let mut p = two_replies(1, Some((0, 1)));
        let draw = |p: &Picker, hub: i64| {
            let mut inp = say_in(&c, "Two chats were cut off.");
            inp.picker = Some(p);
            inp.motion = Motion {
                line: TYPE_REST,
                hub,
            };
            let laid = say_laid(&inp, &Fixed);
            say(&inp, &laid, &Fixed)
        };
        assert!(!plates(&draw(&p, HUB_REST), 1).is_empty(), "lit: a switch");
        p.away = true;
        for hub in [0, HUB_REST] {
            let s = draw(&p, hub);
            assert!(
                plates(&s, 0).is_empty() && plates(&s, 1).is_empty(),
                "no plate, hub {hub}"
            );
            let rest = draw(
                &Picker {
                    switch: None,
                    ..p.clone()
                },
                hub,
            );
            assert_eq!(s.prims.len(), rest.prims.len(), "no switch either");
            // the badge on the selected row's digit
            assert!(
                s.prims.iter().any(|q| q.kind == 1 && q.text == "2"),
                "the badge stays on the selected row"
            );
        }
    }

    /// Two unlit rows of different colours are set alike: each row's top
    /// and text on whole units (so every row meets the pixel grid the same
    /// way), the same halo - offsets and alphas - under an ink of its own
    /// colour only; the type the HUD's face Regular at 25.
    #[test]
    fn unlit_rows_are_set_alike_on_whole_units() {
        for top in [100.0, 100.3, 100.5, 100.8] {
            for i in 0..5 {
                let y = row_top(top, i, 1.0);
                assert_eq!(y, y.round(), "row {i} of {top}");
                assert_eq!(
                    row_top(top, i + 1, 1.0) - y,
                    ROW_PITCH,
                    "the pitch, row {i}"
                );
            }
        }
        assert_eq!(
            (ROW_PITCH, row_font("X").size, row_font("X").weight),
            (35.0, 25.0, 400)
        );
        let c = colours();
        let row = |label: &str, primary: bool| Reply {
            id: label.into(),
            label: label.into(),
            primary,
        };
        let p = Picker {
            rows: vec![
                row("Lit one", true),
                row("Same words", true),
                row("Same words", false),
            ],
            sel: 0,
            speaker: "ledger".into(),
            switch: None,
            away: false,
        };
        let mut inp = say_in(&c, "Two chats were cut off.");
        inp.picker = Some(&p);
        let laid = say_laid(&inp, &Fixed);
        let s = say(&inp, &laid, &Fixed);
        assert_ne!(c.say_primary, c.text);
        // the texts of a row: its halo copies, then its ink last
        let texts = |i: usize| {
            let (top, bot) = (s.rows[i].1[1], s.rows[i].1[1] + ROW_PITCH);
            s.prims
                .iter()
                .filter(|q| {
                    q.kind == 1
                        && q.text == "Same words"
                        && f64::from(q.y) > top - 2.0
                        && f64::from(q.y) < bot - 2.0
                })
                .cloned()
                .collect::<Vec<_>>()
        };
        let (a, b) = (texts(1), texts(2));
        assert_eq!(a.len(), 9, "eight halo copies and the ink");
        assert_eq!(b.len(), 9);
        let (ink_a, halo_a) = a.split_last().unwrap();
        let (ink_b, halo_b) = b.split_last().unwrap();
        assert_ne!(ink_a.fill, ink_b.fill, "the ink is the row's own");
        let at = |q: &scene::Prim, row: usize| {
            (
                f64::from(q.x) - s.rows[row].1[0],
                f64::from(q.y) - s.rows[row].1[1],
            )
        };
        for (qa, qb) in halo_a.iter().zip(halo_b) {
            let (pa, pb) = (at(qa, 1), at(qb, 2));
            assert!((pa.0 - pb.0).abs() < 1e-3 && (pa.1 - pb.1).abs() < 1e-3);
            assert_eq!(qa.fill, qb.fill, "the same halo for every colour");
            assert_eq!(qa.opacity, qb.opacity);
        }
        let (pa, pb) = (at(ink_a, 1), at(ink_b, 2));
        assert!((pa.0 - pb.0).abs() < 1e-3 && (pa.1 - pb.1).abs() < 1e-3);
        // the rows' tops a whole pitch apart
        let tops = [1, 2].map(|i| s.rows[i].1[1]);
        assert!((tops[1] - tops[0] - ROW_PITCH).abs() < 1e-3);
    }

    /// `n` replies, each with a label of its own.
    fn many_replies(n: usize) -> Picker {
        Picker {
            rows: (0..n)
                .map(|i| Reply {
                    id: format!("r{i}"),
                    label: format!("Reply number {i}"),
                    primary: i == 0,
                })
                .collect(),
            sel: 0,
            speaker: "ledger".into(),
            switch: None,
            away: false,
        }
    }

    /// `v` on a whole device pixel at `k`, to the f32 prims' slack.
    fn on_pixel(v: f64, k: f64) -> bool {
        (v * k - (v * k).round()).abs() < 1e-3
    }

    /// At 125 % and 150 % - where a whole unit is not a whole pixel - every
    /// row's top and its text's top is a whole device pixel, so each row
    /// meets the grid alike. `ROW_PITCH` (35) is 43.75 and 52.5 pixels
    /// there, so the steps between rows are not equal but differ by one,
    /// 43 or 44: rounding each row from its exact place keeps them from
    /// drifting, and the pattern repeats every four rows (175 and 210
    /// pixels are whole) from whatever top the list starts at.
    #[test]
    fn rows_sit_on_whole_device_pixels_above_100_percent() {
        for k in [1.25, 1.5] {
            for top in [100.0, 100.3, 100.5, 100.8, 123.17] {
                let tops: Vec<f64> = (0..12).map(|i| row_top(top, i, k)).collect();
                let texts: Vec<f64> = tops.iter().map(|&y| row_text_top(y, 17.0, k)).collect();
                for (i, (y, t)) in tops.iter().zip(&texts).enumerate() {
                    assert!(on_pixel(*y, k), "row {i} top, {top} at {k}");
                    assert!(on_pixel(*t, k), "row {i} text top, {top} at {k}");
                }
                for v in [&tops, &texts] {
                    let steps: Vec<i64> = v
                        .windows(2)
                        .map(|w| ((w[1] - w[0]) * k).round() as i64)
                        .collect();
                    let (lo, hi) = (steps.iter().min().unwrap(), steps.iter().max().unwrap());
                    assert!(hi - lo <= 1, "steps {steps:?}, {top} at {k}");
                    for i in 0..steps.len() - 4 {
                        assert_eq!(steps[i], steps[i + 4], "the pattern, {top} at {k}");
                    }
                }
                // the text hangs the same device distance under every row's top
                let gaps: Vec<i64> = tops
                    .iter()
                    .zip(&texts)
                    .map(|(y, t)| ((t - y) * k).round() as i64)
                    .collect();
                assert!(gaps.iter().all(|&g| g == gaps[0]), "{gaps:?}");
            }
            // and as drawn: each row's ink at its window's whole pixels,
            // the window's own corner too
            let c = colours();
            let p = many_replies(6);
            let mut inp = say_in(&c, "Two chats were cut off.");
            inp.picker = Some(&p);
            inp.scale = k;
            let laid = say_laid(&inp, &Fixed);
            let s = say(&inp, &laid, &Fixed);
            assert!(
                on_pixel(s.box_at.0, k) && on_pixel(s.box_at.1, k),
                "the corner at {k}"
            );
            for i in 0..6 {
                let label = format!("Reply number {i}");
                let q = s
                    .prims
                    .iter()
                    .rfind(|q| q.kind == 1 && q.text == label)
                    .unwrap();
                assert!(on_pixel(f64::from(q.x), k), "row {i} left, at {k}");
                assert!(on_pixel(f64::from(q.y), k), "row {i} top, at {k}");
            }
        }
    }

    /// The replies' targets tile: each runs from its own top to the next
    /// one's, with no overlap or gap, on whole device pixels above 100 %;
    /// a plate's bottom is one too. At 1.0 each is `ROW_PITCH` tall.
    #[test]
    fn reply_targets_tile_at_any_scale() {
        let c = colours();
        let p = many_replies(6);
        for k in [1.0, 1.25, 1.5] {
            let mut inp = say_in(&c, "Two chats were cut off.");
            inp.picker = Some(&p);
            inp.scale = k;
            let laid = say_laid(&inp, &Fixed);
            let s = say(&inp, &laid, &Fixed);
            for i in 0..6 {
                let [_, y, _, h] = s.rows[i].1;
                if k == 1.0 {
                    assert_eq!(h, ROW_PITCH);
                } else {
                    assert!(on_pixel(y, k) && on_pixel(y + h, k), "row {i} at {k}");
                }
                if let Some(next) = s.rows.get(i + 1) {
                    assert!((y + h - next.1[1]).abs() < 1e-9, "row {i} at {k}");
                }
            }
            for top in [100.0, 100.3, 123.17] {
                for i in 0..6 {
                    let y = row_top(top, i, k);
                    if k == 1.0 {
                        assert_eq!(row_plate_h(y, k), ROW_H);
                    } else {
                        assert!(on_pixel(y + row_plate_h(y, k), k), "plate {i} at {k}");
                    }
                }
            }
        }
    }

    /// While the picker enters - its wipe, its fade and its slide - each
    /// frame's rows have their text origin on a whole device pixel, at 100,
    /// 125 and 150 %: the slide's step is rounded to one, the fade is only
    /// opacity.
    #[test]
    fn the_slide_in_keeps_the_rows_text_on_whole_device_pixels() {
        let c = colours();
        let p = many_replies(4);
        for k in [1.0, 1.25, 1.5] {
            for hs in 0..=HUB_REST {
                let mut inp = say_in(&c, "Two chats were cut off.");
                inp.picker = Some(&p);
                inp.scale = k;
                inp.motion = Motion {
                    line: TYPE_REST,
                    hub: hs,
                };
                let laid = say_laid(&inp, &Fixed);
                let s = say(&inp, &laid, &Fixed);
                for i in 0..4 {
                    let label = format!("Reply number {i}");
                    let q = s
                        .prims
                        .iter()
                        .rfind(|q| q.kind == 1 && q.text == label)
                        .unwrap();
                    // at 100 % the lefts keep their fractions (`fine`)
                    assert!(
                        k == 1.0 || on_pixel(f64::from(q.x), k),
                        "row {i} left, step {hs} at {k}"
                    );
                    assert!(on_pixel(f64::from(q.y), k), "row {i} top, step {hs} at {k}");
                }
            }
        }
    }

    /// The key badge sits on the selected row with its digit, its pointer
    /// down from the top row and up from the others; every place that
    /// takes the pointer, the tag and the badge lie in the window's region.
    #[test]
    fn the_badge_and_its_pointer_follow_the_selection() {
        let c = colours();
        for sel in [0, 1] {
            let p = two_replies(sel, None);
            let mut inp = say_in(&c, "Two chats were cut off.");
            inp.picker = Some(&p);
            let laid = say_laid(&inp, &Fixed);
            let s = say(&inp, &laid, &Fixed);
            let row = s.rows[sel].1;
            // the row's target starts 50 left of its plate, badge and pointer in it
            let p0 = row[0] + 50.0 * SAY_K;
            let mid = row[1] + ROW_PITCH / 2.0;
            let digit = s
                .prims
                .iter()
                .find(|p| p.kind == 1 && p.text == (sel + 1).to_string());
            assert!(digit.is_some(), "its digit");
            let badge = s
                .prims
                .iter()
                .find(|p| {
                    p.kind == 0
                        && (f64::from(p.radius) - 3.0 * SAY_K).abs() < 1e-3
                        && (f64::from(p.w) - 30.0 * SAY_K).abs() < 1e-3
                })
                .unwrap();
            assert!((f64::from(badge.y + badge.h / 2.0) - mid).abs() < 1e-3);
            assert!((f64::from(badge.x) - (p0 - 47.0 * SAY_K)).abs() < 1e-3);
            // the pointer: the small path right of the badge
            let tri = s
                .prims
                .iter()
                .find(|p| {
                    p.kind == 2 && p.w < 12.0 && f64::from(p.x) >= p0 - 16.0 && f64::from(p.x) < p0
                })
                .unwrap();
            let below = f64::from(tri.y + tri.h / 2.0) > mid;
            assert_eq!(below, sel == 0, "sel {sel}");
            // the prims are f32: a hair's slack
            let e = 1e-3;
            let inside = |r: [f64; 4]| {
                s.region.iter().any(|q| {
                    r[0] >= q[0] - e
                        && r[1] >= q[1] - e
                        && r[0] + r[2] <= q[0] + q[2] + e
                        && r[1] + r[3] <= q[1] + q[3] + e
                })
            };
            for p in s.prims.iter().filter(|p| {
                p.kind == 3
                    || (f64::from(p.radius) - 3.0 * SAY_K).abs() < 1e-3
                    || p.text == "LEDGER"
            }) {
                let r = [p.x, p.y, p.w, p.h].map(f64::from);
                assert!(inside(r), "{} {r:?}", p.id);
            }
        }
    }

    /// 10 under the stage, centred, when it fits; else left of the stage,
    /// else 34 right of the character, the top at the mouth less 16;
    /// held on the screen.
    #[test]
    fn the_box_takes_below_then_the_left_then_the_right() {
        let work = [0.0, 0.0, 1920.0, 1040.0];
        let size = (200.0, 60.0);
        let alone = [0.0, 0.0, 200.0, 60.0];
        let (at, side) = place_say(
            [1500.0, 100.0, 244.0, 212.0],
            1728.0,
            (1600.0, 230.0),
            size,
            alone,
            work,
            1.0,
        );
        assert_eq!((at, side), ((1522.0, 322.0), Side::Below));
        let (at, side) = place_say(
            [1800.0, 100.0, 244.0, 212.0],
            2028.0,
            (1900.0, 230.0),
            size,
            alone,
            work,
            1.0,
        );
        assert_eq!(
            (at, side),
            ((1720.0, 322.0), Side::Below),
            "held on the screen"
        );
        let (at, side) = place_say(
            [1500.0, 800.0, 244.0, 212.0],
            1728.0,
            (1600.0, 930.0),
            size,
            alone,
            work,
            1.0,
        );
        assert_eq!((at, side), ((1284.0, 914.0), Side::Left));
        let (at, side) = place_say(
            [100.0, 800.0, 244.0, 212.0],
            328.0,
            (200.0, 1035.0),
            size,
            alone,
            work,
            1.0,
        );
        assert_eq!(
            (at, side),
            ((362.0, 980.0), Side::Right),
            "held to the bottom"
        );
        // at 1.5 the gaps scale
        let (at, side) = place_say(
            [1500.0, 100.0, 366.0, 318.0],
            1842.0,
            (1600.0, 230.0),
            (300.0, 90.0),
            [0.0, 0.0, 300.0, 90.0],
            work,
            1.5,
        );
        assert_eq!((at, side), ((1533.0, 433.0), Side::Below));
        let (at, _) = place_say(
            [1500.0, 700.0, 366.0, 318.0],
            1842.0,
            (1600.0, 830.0),
            (300.0, 90.0),
            [0.0, 0.0, 300.0, 90.0],
            work,
            1.5,
        );
        assert_eq!(at, (1176.0, 806.0));
    }

    /// Four replies and an asking chat's name, as the box would have them.
    fn four_replies() -> Picker {
        Picker {
            speaker: "Draw the map of the harbour".into(),
            ..many_replies(4)
        }
    }

    /// The whole box on the screen, its plate's corner at `at`.
    fn on_work(at: P, reach: [f64; 4], work: [f64; 4]) -> bool {
        let [rx, ry, rw, rh] = reach;
        let [wx, wy, ww, wh] = work;
        let (l, t) = (at.0 + rx, at.1 + ry);
        l >= wx - 0.5 && t >= wy - 0.5 && l + rw <= wx + ww + 0.5 && t + rh <= wy + wh + 0.5
    }

    /// What the box is placed by holds what it draws: every reply's target,
    /// the last one's foot, the asking chat's name and the timer - and is the
    /// plate alone for a box with no replies.
    #[test]
    fn the_box_reaches_over_its_replies() {
        let c = colours();
        let p = four_replies();
        for (timed, scale) in [(false, 1.0), (true, 1.0), (false, 1.25), (true, 1.5)] {
            let mut inp = say_in(&c, "Still got eddies to burn?");
            inp.scale = scale;
            let laid = say_laid(&inp, &Fixed);
            assert_eq!(
                say_reach(&laid, None, timed, "", &Fixed, scale),
                [0.0, 0.0, laid.box_w, laid.box_h]
            );
            let [x, y, w, h] = say_reach(&laid, Some(&p), timed, "", &Fixed, scale);
            inp.picker = Some(&p);
            inp.timer = timed.then_some(Timer { left: 1.0 });
            let laid = say_laid(&inp, &Fixed);
            let s = say(&inp, &laid, &Fixed);
            let (dx, dy) = s.box_at;
            assert_eq!(s.rows.len(), 4);
            for (id, [a, b, cw, ch]) in &s.rows {
                let (a, b) = (a - dx, b - dy);
                assert!(a >= x - 0.01 && a + cw <= x + w + 0.01, "{id} {a} {cw}");
                assert!(b >= y && b + ch <= y + h + 0.01, "{id} {timed} {scale}");
            }
            // the tag, the timer and the rows' shape, but their 6 of margin
            for [a, b, cw, ch] in s.region.iter().skip(1) {
                let (a, b) = (a - dx, b - dy);
                assert!(a >= x - 0.01 && a + cw <= x + w + 6.01, "{a} {cw}");
                assert!(b + ch <= y + h + 6.01, "{b} {ch}");
            }
        }
    }

    /// Low on the screen and by its right edge, four replies: the plate alone
    /// fits where the whole box does not, and the box is placed by the whole.
    #[test]
    fn the_box_and_its_replies_stay_on_the_screen() {
        let c = colours();
        let p = four_replies();
        let inp = say_in(&c, "Still got eddies to burn?");
        let laid = say_laid(&inp, &Fixed);
        let reach = say_reach(&laid, Some(&p), false, "", &Fixed, 1.0);
        let size = (laid.box_w, laid.box_h);
        let alone = [0.0, 0.0, size.0, size.1];
        let work = [0.0, 0.0, 1920.0, 1040.0];
        let place = |sx: f64, sy: f64, reach| {
            let stage = [sx, sy, 244.0, 212.0];
            let mouth = (sx + 100.0, sy + 130.0);
            place_say(stage, sx + 228.0, mouth, size, reach, work, 1.0)
        };
        // the foot: by the plate alone it went under the stage, the replies
        // off the screen
        let (at, side) = place(700.0, 750.0, alone);
        assert!(side == Side::Below && !on_work(at, reach, work), "{at:?}");
        let (at, side) = place(700.0, 750.0, reach);
        assert!(side != Side::Below && on_work(at, reach, work), "{at:?}");
        // the right edge, under the stage still
        let (at, side) = place(1700.0, 100.0, reach);
        assert_eq!(side, Side::Below);
        assert!(on_work(at, reach, work), "{at:?}");
        assert_eq!(at.0 + reach[0] + reach[2], 1920.0, "held to the edge");
        // both corners at the foot
        for sx in [0.0, 1700.0] {
            let (at, _) = place(sx, 830.0, reach);
            assert!(on_work(at, reach, work), "{sx} {at:?}");
        }
        // a box taller and wider than the space: its top left held
        let small = [0.0, 0.0, 100.0, reach[3] - 20.0];
        let stage = [0.0, 0.0, 244.0, 212.0];
        let (at, _) = place_say(stage, 228.0, (100.0, 130.0), size, reach, small, 1.0);
        assert_eq!((at.0 + reach[0], at.1 + reach[1]), (0.0, 0.0), "{at:?}");
    }

    /// The visor's bend comes after the placing and pushes a box low in a
    /// corner further down: placed with it counted, the foot stays on.
    #[test]
    fn the_box_is_placed_for_where_the_visor_bends_it() {
        let c = colours();
        let p = four_replies();
        let inp = say_in(&c, "Still got eddies to burn?");
        let laid = say_laid(&inp, &Fixed);
        let reach = say_reach(&laid, Some(&p), false, "", &Fixed, 1.0);
        let size = (laid.box_w, laid.box_h);
        let work = [0.0, 0.0, 1920.0, 1040.0];
        let bent = |at: P| {
            let v = crate::visor::Visor::new([0.0, 0.0, 1920.0, 1080.0], at, 1.0);
            let [_, t, _, h] = crate::visor::warp_rect(&v, reach);
            (at.1 + t, at.1 + t + h)
        };
        for sx in [0.0, 700.0, 1700.0] {
            let stage = [sx, 830.0, 244.0, 212.0];
            let (mouth, right) = ((sx + 100.0, 960.0), sx + 228.0);
            let (flat, _) = place_say(stage, right, mouth, size, reach, work, 1.0);
            let (at, _) = place_say_bent(stage, right, mouth, size, reach, work, 1.0, &bent);
            let (top, foot) = bent(at);
            assert!(top >= -0.5 && foot <= 1040.5, "{sx}: {top} {foot}");
            if sx != 700.0 {
                assert!(bent(flat).1 > 1040.5, "{sx}: {}", bent(flat).1);
            }
        }
    }

    /// A stage with nothing on it but the character's hit: no tags, no
    /// picture.
    fn bare<'a>(c: &'a Colours) -> StageIn<'a> {
        StageIn {
            c,
            now_ms: NOW,
            mascot: None,
            mouth: MOUTH,
            moving: false,
            still: true,
            boot: None,
            loading: None,
            glitch: None,
            swap: None,
            swap_atlas: None,
            opacity: 1.0,
        }
    }

    /// The boot-in: the chrome flickers up on its keys, the live marks the
    /// same 50 ms behind, the character fades in over the whole; at rest
    /// and with animations off, everything whole.
    #[test]
    fn the_boot_flickers_red_then_cyan_then_rests() {
        let k = |t, still| boot(Some(t), still);
        assert_eq!(k(0, false), (0.0, 0.0, 0.0));
        let (chrome, live, _) = k(64, false);
        assert_eq!((chrome, live), (0.85, 0.0));
        let (chrome, live, _) = k(114, false);
        assert_eq!((chrome, live), (0.85, 0.85), "the live marks 50 ms behind");
        let (chrome, live, body) = k(330, false);
        assert_eq!((chrome, live), (1.0, 0.45));
        assert!((body - 330.0 / 450.0).abs() < 1e-9);
        assert_eq!(k(450, false), (1.0, 1.0, 1.0));
        assert_eq!(k(100, true), (1.0, 1.0, 1.0));
        assert_eq!(boot(None, false), (1.0, 1.0, 1.0));
        assert_eq!(flicker(-1), 0.0);
        assert_eq!(flicker(10_000), 1.0);
    }

    /// The boot-in scales the character's prims (here its drag outline,
    /// the stage having no tags) by the body; a hit is left alone.
    #[test]
    fn the_boot_scales_the_character_and_spares_the_hit() {
        let c = colours();
        let rest = StageIn {
            still: false,
            moving: true,
            ..bare(&c)
        };
        let still = stage(&rest, &Fixed);
        let inp = StageIn {
            boot: Some(100),
            ..rest
        };
        let st = stage(&inp, &Fixed);
        assert_eq!(st.prims.len(), still.prims.len());
        let (_, _, body) = boot(Some(100), false);
        let mut scaled = false;
        for (a, b) in still.prims.iter().zip(&st.prims) {
            let k = if a.kind == 3 {
                1.0
            } else {
                scaled = true;
                body
            };
            assert_eq!(b.opacity, a.opacity * k as f32);
        }
        assert!(scaled && body < 1.0);
    }

    /// The panel's opacity fades every mark and the chrome;
    /// the character stays whole and a hit is left alone.
    #[test]
    fn the_opacity_fades_all_but_the_character() {
        let c = colours();
        let mm = character();
        let whole = StageIn {
            mascot: Some(&mm),
            ..bare(&c)
        };
        let full = stage(&whole, &Fixed);
        let st = stage(
            &StageIn {
                opacity: 0.4,
                ..whole
            },
            &Fixed,
        );
        assert_eq!(st.prims.len(), full.prims.len());
        let pic = st.mascot.unwrap();
        for (i, (a, b)) in full.prims.iter().zip(&st.prims).enumerate() {
            let k = if i == pic || a.kind == 3 { 1.0 } else { 0.4 };
            assert_eq!(b.opacity, a.opacity * k as f32, "prim {i}");
        }
    }

    /// The boot-in wakes the stage at the box's 30 a second until it
    /// rests; at its end and with animations off it adds no wake.
    #[test]
    fn a_boot_wakes_at_30_a_second_until_it_rests() {
        let c = colours();
        let wake = |t, still| {
            let inp = StageIn {
                still,
                boot: Some(t),
                ..bare(&c)
            };
            stage(&inp, &Fixed).wake
        };
        for t in [0, 33, 100, 433] {
            let w = wake(t, false).expect("a wake");
            assert!(w > NOW && w <= NOW + 34, "{t}: {}", w - NOW);
        }
        assert_eq!(wake(450, false), None);
        assert_eq!(wake(100, true), None);
    }

    /// An event's glitch: for 3 steps the picture has two more image prims
    /// under it, tinted red and cyan, and the main one stays `mascot`; the
    /// wake is its next step. At 100 ms and with animations off, none.
    #[test]
    fn a_glitch_draws_two_tinted_ghosts_for_three_frames() {
        let c = colours();
        let mm = character();
        let drawn = |age: i64, still: bool| {
            let inp = StageIn {
                still,
                glitch: Some(age),
                mascot: Some(&mm),
                ..bare(&c)
            };
            stage(&inp, &Fixed)
        };
        let images = |st: &Stage| -> Vec<usize> {
            (0..st.prims.len())
                .filter(|&i| st.prims[i].kind == 4)
                .collect()
        };
        let col = slint::Color::from_argb_encoded;
        for age in [0, 40, 70] {
            let st = drawn(age, false);
            let at = images(&st);
            assert_eq!(at.len(), 3, "{age}");
            assert_eq!(st.prims[at[0]].fill, col(c.cut));
            assert_eq!(st.prims[at[1]].fill, col(c.work));
            assert_eq!(st.prims[at[2]].fill.alpha(), 0, "the picture untinted");
            assert_eq!(st.mascot, Some(at[2]));
            assert_eq!(st.prims[at[0]].opacity, GHOST_K as f32);
            assert_eq!(st.wake, Some(NOW - age + step_at(step(age) + 1)));
            assert_eq!(st.character, drawn(100, false).character, "the hit stands");
        }
        assert_eq!(drawn(0, false).wake, Some(NOW + 34));
        for (age, still) in [(100, false), (0, true)] {
            let st = drawn(age, still);
            assert_eq!(images(&st).len(), 1, "{age} {still}");
            assert_eq!(st.wake, None);
        }
    }

    /// A new face's swap: gone (drawn at no strength, still `mascot`) in
    /// its first step and its fifth, else scaled about the picture's foot,
    /// stretched tall in the second; the hit stands and the wake is its
    /// next step. Over, or with animations off, the picture as at rest.
    #[test]
    fn a_swap_pops_the_picture_about_its_foot() {
        let c = colours();
        let mm = character();
        let drawn = |age: Option<i64>, still: bool| {
            let inp = StageIn {
                still,
                swap: age,
                mascot: Some(&mm),
                ..bare(&c)
            };
            stage(&inp, &Fixed)
        };
        let rest = drawn(None, false);
        let pic = |st: &Stage| st.prims[st.mascot.expect("the picture")].clone();
        let r = pic(&rest);
        for age in [0, step_at(4)] {
            let st = drawn(Some(age), false);
            assert_eq!(pic(&st).opacity, 0.0, "{age}");
            assert_eq!(st.wake, Some(NOW - age + step_at(step(age) + 1)));
        }
        let tall = pic(&drawn(Some(step_at(1)), false));
        assert_eq!(tall.opacity, r.opacity);
        assert!((tall.w - r.w * 0.8).abs() < 0.01 && (tall.h - r.h * 1.3).abs() < 0.01);
        assert!(
            (tall.y + tall.h - (r.y + r.h)).abs() < 0.01,
            "the foot stays"
        );
        assert!(
            (tall.x + tall.w / 2.0 - (r.x + r.w / 2.0)).abs() < 0.01,
            "centred"
        );
        assert_eq!(drawn(Some(step_at(1)), false).character, rest.character);
        for (age, still) in [(step_at(SWAP_STEPS), false), (0, true)] {
            let st = drawn(Some(age), still);
            let p = pic(&st);
            assert_eq!(
                (p.x, p.y, p.w, p.h, p.opacity),
                (r.x, r.y, r.w, r.h, r.opacity)
            );
            assert_eq!(st.wake, None, "{age} {still}");
        }
    }

    /// A swap atlas of the stock warp's shape - 16 frames of 480 x 384 at 30
    /// a second on 4 x 4 - whose frames are cut to `art`; its image is
    /// another size than the face's, so a prim's image says whose it is.
    fn warp(art: [u32; 4]) -> Swap {
        Swap {
            img: slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(
                1920, 1536,
            )),
            meta: crate::skin::AtlasMeta {
                frames: 16,
                fps: 30,
                w: 480,
                h: 384,
                cols: 4,
                rows: 4,
                play: crate::skin::Play::Loop,
            },
            art,
        }
    }

    /// A pack's swap atlas plays in the face's place: frame
    /// floor(ms x fps / 1000) of the swap's sheet, cut to the swap's own
    /// art box and placed as a face frame is - the same rect and strength,
    /// no scaling - the hit and the mouth the face's; the wake is the next
    /// frame's start and the last one's is the end; over, or with
    /// animations off, the face as at rest.
    #[test]
    fn a_swap_atlas_plays_its_frames_in_the_faces_place() {
        let c = colours();
        let mm = character();
        let sw = warp(mm.art);
        let drawn = |age: Option<i64>, still: bool, sw: Option<&Swap>| {
            let inp = StageIn {
                still,
                swap: age,
                swap_atlas: sw,
                mascot: Some(&mm),
                ..bare(&c)
            };
            stage(&inp, &Fixed)
        };
        let pic = |st: &Stage| st.prims[st.mascot.expect("the picture")].clone();
        let rest = drawn(None, false, Some(&sw));
        let r = pic(&rest);
        assert_eq!(r.img, mm.img, "no swap, the face");
        // the frame per ms, floor(ms * 30 / 1000), and where the next begins
        for (age, k) in [
            (0, 0),
            (33, 0),
            (34, 1),
            (66, 1),
            (67, 2),
            (300, 9),
            (533, 15),
        ] {
            assert_eq!(swap_frame(age, 30), k, "{age}");
            let st = drawn(Some(age), false, Some(&sw));
            let p = pic(&st);
            let cell = sw.meta.clip(k as u32);
            assert_eq!(p.img, sw.img, "{age}: the swap's sheet");
            assert_ne!(p.img.size(), mm.img.size());
            let [cx, cy, cw, ch] = crate::anim::cut(cell, sw.art);
            assert_eq!(
                (p.clip_x, p.clip_y, p.clip_w, p.clip_h),
                (cx as i32, cy as i32, cw as i32, ch as i32),
                "{age}: frame {k}'s cell, cut"
            );
            // a swap whose art is the face's: the face's own rect, strength
            // and nothing scaled
            assert_eq!(
                (p.x, p.y, p.w, p.h, p.opacity),
                (r.x, r.y, r.w, r.h, r.opacity)
            );
            assert_eq!(st.wake, Some(NOW - age + swap_at(k + 1, 30)), "{age}");
            assert_eq!((st.character, st.mouth), (rest.character, rest.mouth));
            assert_eq!(st.region, rest.region);
        }
        assert_eq!(swap_at(1, 30), 34);
        assert_eq!(swap_ms(16, 30), 534, "16 frames at 30 a second");
        assert_eq!(swap_frame(533, 30), 15);
        assert_eq!(swap_frame(534, 30), 16);
        // over: the face at rest, nothing more to wake for
        for (age, still) in [(534, false), (5000, false), (0, true), (100, true)] {
            let st = drawn(Some(age), still, Some(&sw));
            let p = pic(&st);
            assert_eq!(p.img, mm.img, "{age} {still}");
            assert_eq!(
                (p.x, p.y, p.w, p.h, p.clip_x, p.clip_y, p.clip_w, p.clip_h),
                (r.x, r.y, r.w, r.h, r.clip_x, r.clip_y, r.clip_w, r.clip_h)
            );
            assert_eq!(st.wake, None, "{age} {still}");
        }
        // the swap sheet's own art box places it: a box half the frame,
        // in the middle, is half the rect the face's art is
        let boxed = warp([120, 96, 360, 288]);
        let st = drawn(Some(0), false, Some(&boxed));
        let p = pic(&st);
        let frame = character_rect(mm.w, mm.h);
        let k = frame[2] / 480.0;
        assert!((f64::from(p.x) - (frame[0] + 120.0 * k)).abs() < 0.01);
        assert!((f64::from(p.y) - (frame[1] + 96.0 * k)).abs() < 0.01);
        assert!((f64::from(p.w) - 240.0 * k).abs() < 0.01);
        assert!((f64::from(p.h) - 192.0 * k).abs() < 0.01);
        assert_eq!(
            (p.clip_x, p.clip_y, p.clip_w, p.clip_h),
            (120, 96, 240, 192),
            "frame 0's cell cut to the box"
        );
        assert_eq!(
            st.character, rest.character,
            "the hit keeps the face's place"
        );
        // the window's region takes the frame's own rect in (reach), the
        // marks' region and the hit not: a frame wider than the face's art
        // is not cut off by the window's region
        assert_eq!(rest.reach, None);
        assert_eq!(drawn(Some(534), false, Some(&sw)).reach, None);
        assert_eq!(drawn(Some(0), true, Some(&sw)).reach, None);
        let pad = |[x, y, w, h]: [f64; 4]| [x - 5.0, y - 5.0, w + 10.0, h + 10.0];
        let (px, py, pw, ph) = (
            f64::from(p.x),
            f64::from(p.y),
            f64::from(p.w),
            f64::from(p.h),
        );
        let boxed_reach = st.reach.expect("the smaller box");
        for (got, want) in boxed_reach.into_iter().zip(pad([px, py, pw, ph])) {
            assert!((got - want).abs() < 0.01, "{got} {want}");
        }
        let whole = warp([0, 0, 480, 384]);
        let big = drawn(Some(0), false, Some(&whole));
        let frame = character_rect(mm.w, mm.h);
        let reach = big.reach.expect("the frame's rect");
        assert_ne!(reach, big.region[0], "wider than the face's art");
        for (got, want) in reach.into_iter().zip(pad(frame)) {
            assert!((got - want).abs() < 0.01, "{got} {want}");
        }
        assert_eq!(big.region, rest.region, "the marks keep the face's");
    }

    /// A glitch begun during a swap splits the swap's frame - the two
    /// ghosts and the picture are of it - and the mouth, which the stage
    /// only places, never draws over the picture, stays at the face's place
    /// through the warp's empty frames too.
    #[test]
    fn a_glitch_ghosts_the_swap_frame_and_the_mouth_stays() {
        let c = colours();
        let mm = character();
        let sw = warp(mm.art);
        let drawn = |glitch: Option<i64>, swap: Option<i64>| {
            let inp = StageIn {
                still: false,
                glitch,
                swap,
                swap_atlas: Some(&sw),
                mascot: Some(&mm),
                ..bare(&c)
            };
            stage(&inp, &Fixed)
        };
        let images = |st: &Stage| -> Vec<Prim> {
            st.prims.iter().filter(|p| p.kind == 4).cloned().collect()
        };
        let calm = drawn(None, None);
        let st = drawn(Some(40), Some(100));
        let at = images(&st);
        assert_eq!(at.len(), 3, "two ghosts and the picture");
        let cell = crate::anim::cut(sw.meta.clip(swap_frame(100, 30) as u32), sw.art);
        for p in &at {
            assert_eq!(p.img, sw.img);
            assert_eq!(
                (p.clip_x, p.clip_y, p.clip_w, p.clip_h),
                (
                    cell[0] as i32,
                    cell[1] as i32,
                    cell[2] as i32,
                    cell[3] as i32
                )
            );
        }
        assert_eq!(
            st.mascot,
            Some(st.prims.iter().rposition(|p| p.kind == 4).unwrap())
        );
        // both motions wake it: the glitch's next step comes first
        assert_eq!(st.wake, Some(NOW - 40 + step_at(step(40) + 1)));
        assert!(st.wake < Some(NOW - 100 + swap_at(swap_frame(100, 30) + 1, 30)));
        for age in [0, 100, 533] {
            let st = drawn(None, Some(age));
            assert_eq!(st.mouth, calm.mouth, "{age}");
            assert_eq!((st.marks_right, st.say_at), (calm.marks_right, calm.say_at));
        }
    }

    /// The stage has no labels now (AUTO is not drawn), so nothing decodes
    /// and nothing wakes it, animations on or off.
    #[test]
    fn the_stage_has_no_labels_to_decode() {
        let c = colours();
        let moving = StageIn {
            still: false,
            ..bare(&c)
        };
        let st = stage(&moving, &Fixed);
        assert_eq!(st.wake, None);
        assert!(st.prims.iter().all(|p| p.kind != 1));
    }

    /// The HUD face: under a measure that knows no face, Segoe UI ('').
    #[test]
    fn the_face_falls_back_to_the_scenes_own() {
        assert_eq!(face(&Fixed), "");
    }

    /// A missing face measures as the text stack's fallback, which is
    /// neither the scene's Segoe UI nor as wide: as this machine's text
    /// stack has it, Segoe UI 47, a missing face 44, Bahnschrift 41.
    struct Lacks;

    impl Measure for Lacks {
        fn size(&self, _s: &str, font: Font, _wrap: Option<f64>, _lines: i32) -> (f64, f64) {
            let w = match font.family {
                "" => 47.0,
                "Bahnschrift" => 41.0,
                _ => 44.0,
            };
            (w, 16.0)
        }
    }

    /// A face is told from a missing one's fallback, not from Segoe UI: a
    /// missing condensed instance is passed over for Bahnschrift.
    #[test]
    fn a_missing_face_is_never_taken_for_found() {
        assert_eq!(face(&Lacks), "Bahnschrift");
    }

    /// The face as this machine has it, measured: Bahnschrift ships with
    /// Windows 10 and on; which of its instances answers is printed, so a
    /// missing condensed one is seen, not guessed - and a face taken is
    /// one the text stack has, not its fallback.
    #[test]
    fn the_face_is_measured_on_this_machine() {
        let (sc, _w) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let f = face(&m);
        let w = |f: &'static str| m.size("MMMM", Font::new(13.0).face(f), None, 0).0;
        println!(
            "hud face: {f:?}; MMMM at 13: SemiCondensed {}, Bahnschrift {}, Segoe UI {}, missing {}",
            w("Bahnschrift SemiCondensed"),
            w("Bahnschrift"),
            w(""),
            w(NO_FACE)
        );
        assert!(["Bahnschrift SemiCondensed", "Bahnschrift", ""].contains(&f));
        assert!(f.is_empty() || (w(f) - w(NO_FACE)).abs() > 0.5, "{f:?}");
    }

    /// The status boxes: memory above 85 with its ring the percent of a
    /// turn and its text red above 90; the first reload ask for 30 s from
    /// `seenAt`, its ring the share gone, its text the seconds left.
    #[test]
    fn the_status_boxes_sweep_memory_and_the_reloads_30_seconds() {
        let mem = |p: i64| json!({ "header": { "memoryPct": p } });
        assert!(status_boxes(&mem(85), NOW).is_empty());
        assert!(status_boxes(&mem(40), NOW).is_empty());
        assert!(status_boxes(&json!({ "header": { "memoryPct": null } }), NOW).is_empty());
        let b = status_boxes(&mem(88), NOW);
        assert_eq!(
            b,
            [StatusBox {
                kind: BoxKind::Memory,
                text: "88%".into(),
                frac: 0.88,
                red: false,
                icon_red: false,
                row: Some(
                    json!({ "key": "notice:memory", "kind": "notice", "provider": "",
                    "sessionId": "", "cwd": "", "tone": "warn", "word": "MEMORY",
                    "text": "88% used" })
                )
            }]
        );
        assert!(!status_boxes(&mem(90), NOW)[0].red, "red is above 90");
        let b = status_boxes(&mem(91), NOW);
        assert!(b[0].red && b[0].text == "91%");
        let b = status_boxes(&mem(100), NOW);
        assert_eq!(b[0].frac, 1.0);

        let rl = |seen: i64| json!({ "header": { "reload": [{ "pid": 1, "id": "r", "seenAt": seen }] } });
        let b = status_boxes(&rl(NOW), NOW);
        assert_eq!(
            (b[0].kind, b[0].text.as_str(), b[0].frac),
            (BoxKind::Reload, "30", 0.0)
        );
        // its card: the window alone
        let row = b[0].row.as_ref().unwrap();
        assert_eq!(
            (
                s(row, "key"),
                s(row, "kind"),
                s(row, "word"),
                s(row, "text")
            ),
            (
                "notice:reload:1".into(),
                "notice".into(),
                "RELOAD".into(),
                "a VS Code window".into()
            )
        );
        let named =
            json!({ "header": { "reload": [{ "pid": 1, "window": "web-app", "seenAt": NOW }] } });
        assert_eq!(
            s(status_boxes(&named, NOW)[0].row.as_ref().unwrap(), "text"),
            "web-app"
        );
        let b = status_boxes(&rl(NOW - 7_500), NOW);
        assert_eq!((b[0].text.as_str(), b[0].frac), ("23", 0.25));
        let b = status_boxes(&rl(NOW - 29_999), NOW);
        assert_eq!(b[0].text, "1");
        assert!(
            status_boxes(&rl(NOW - 30_000), NOW).is_empty(),
            "gone at a full turn"
        );
        assert!(status_boxes(&rl(NOW - 99_000), NOW).is_empty());
        // no seenAt, no timer, no box
        let none = json!({ "header": { "reload": [{ "pid": 1, "id": "r" }] } });
        assert!(status_boxes(&none, NOW).is_empty());

        // both, memory first, side by side in the gauge window
        let both = json!({ "header": { "memoryPct": 95,
            "reload": [{ "pid": 1, "id": "r", "seenAt": NOW - 1_000 }] } });
        let b = status_boxes(&both, NOW);
        assert_eq!(
            b.iter().map(|b| b.kind).collect::<Vec<_>>(),
            [BoxKind::Memory, BoxKind::Reload]
        );
    }

    /// A leak shows the MEM box under the limit - LEAK for its text, the
    /// ring the percent (empty with none), the icon red, the text red only
    /// above 90 - its row the leaking programs; a watcher or an error note
    /// is one red `!` box with a full ring and no text; the order is MEM,
    /// RLD, `!`.
    #[test]
    fn a_leak_shows_the_mem_box_and_a_watcher_or_error_the_bang_box() {
        let leak =
            |n: &str| json!({ "kind": "leak", "tone": "warn", "text": format!("{n} grew 3 GB") });
        let snap =
            json!({ "header": { "memoryPct": 60, "notes": [leak("chrome"), leak("node")] } });
        let b = status_boxes(&snap, NOW);
        assert_eq!(b.len(), 1);
        assert_eq!(
            (b[0].kind, b[0].text.as_str(), b[0].frac),
            (BoxKind::Memory, "LEAK", 0.6)
        );
        assert!(b[0].icon_red && !b[0].red);
        let row = b[0].row.as_ref().unwrap();
        assert_eq!(s(row, "text"), "chrome grew 3 GB\nnode grew 3 GB");
        assert_eq!(s(row, "kind"), "notice");
        // no percent: an empty track
        let snap = json!({ "header": { "notes": [leak("chrome")] } });
        let b = status_boxes(&snap, NOW);
        assert_eq!((b[0].text.as_str(), b[0].frac), ("LEAK", 0.0));
        // header.leaks alone also counts, its names the text
        let snap = json!({ "header": { "leaks": [{ "name": "chrome" }] } });
        let b = status_boxes(&snap, NOW);
        assert_eq!(s(b[0].row.as_ref().unwrap(), "text"), "chrome");
        // over the limit the percent shows, red over 90, the icon red too
        let snap = json!({ "header": { "memoryPct": 95, "notes": [leak("chrome")] } });
        let b = status_boxes(&snap, NOW);
        assert_eq!(b[0].text, "95%");
        assert!(b[0].red && b[0].icon_red);
        // ...and the card is the percent, then the leak, a few words: the
        // memory note's long text is left to the panel
        let note = json!({ "kind": "memory", "tone": "warn",
            "text": "memory low: 95% used, 1.2 GB left - most: Code 9.8 GB" });
        let snap = json!({ "header": { "memoryPct": 95, "notes": [leak("chrome"), note] } });
        let row = status_boxes(&snap, NOW)[0].row.clone().unwrap();
        assert_eq!(s(&row, "word"), "LEAK");
        assert_eq!(s(&row, "text"), "95% used\nchrome grew 3 GB");
        // high memory alone: a plain icon, its card the percent
        let b = status_boxes(&json!({ "header": { "memoryPct": 95 } }), NOW);
        assert!(!b[0].icon_red);
        assert_eq!(s(b[0].row.as_ref().unwrap(), "text"), "95% used");

        let alert = |text: &str, tone: &str| json!({ "kind": "x", "tone": tone, "text": text });
        for note in [alert("watcher stopped", "warn"), alert("boom", "error")] {
            let b = status_boxes(&json!({ "header": { "notes": [note] } }), NOW);
            assert_eq!(b.len(), 1);
            assert_eq!(b[0].kind, BoxKind::Alert);
            assert!(b[0].text.is_empty() && b[0].frac == 1.0 && b[0].red && b[0].icon_red);
            assert!(!s(b[0].row.as_ref().unwrap(), "text").is_empty());
        }
        // other notes make no box
        let plain = json!({ "header": { "notes": [alert("hi", "warn"),
            { "kind": "memory", "tone": "warn", "text": "m" }] } });
        assert!(status_boxes(&plain, NOW).is_empty());

        let all = json!({ "header": { "memoryPct": 50, "notes": [leak("chrome"), alert("boom", "error")],
            "reload": [{ "pid": 1, "id": "r", "seenAt": NOW - 1_000 }] } });
        let kinds: Vec<_> = status_boxes(&all, NOW).iter().map(|b| b.kind).collect();
        assert_eq!(kinds, [BoxKind::Memory, BoxKind::Reload, BoxKind::Alert]);
    }

    /// A status word not known is said in the `!` box, so Character view and
    /// the desk device say it as the panel does.
    #[test]
    fn a_state_note_raises_the_bang() {
        let note = json!({ "kind": "state", "tone": "warn",
            "text": "Claude Code says a chat is \"x\": not known here\nrest" });
        assert_eq!(model::note_notice(&note, 0)["word"], "STATE");
        let b = status_boxes(&json!({ "header": { "notes": [note] } }), NOW);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].kind, BoxKind::Alert);
        let row = b[0].row.as_ref().unwrap();
        assert_eq!(s(row, "word"), "STATE");
        assert!(s(row, "text").starts_with("Claude Code says a chat is \"x\""));
    }

    #[test]
    fn a_stopped_watcher_is_said_before_an_unknown_state() {
        let notes = json!([
            { "kind": "state", "tone": "warn", "text": "Claude Code says a chat is \"x\"" },
            { "kind": "", "tone": "error", "text": "boom" },
            { "kind": "", "tone": "warn", "text": "watcher stopped" },
        ]);
        let b = status_boxes(&json!({ "header": { "notes": notes } }), NOW);
        let row = b[0].row.as_ref().unwrap();
        assert_eq!(s(row, "word"), "WATCHER");
        assert_eq!(
            s(row, "text"),
            "watcher stopped\nboom\nClaude Code says a chat is \"x\""
        );
    }

    /// A service note is the SVC box: a pulse between RLD and `!`, no text, a
    /// full ring, red only for tone error, its card the notes' lines; and
    /// it never raises the `!`, whatever its tone.
    #[test]
    fn a_service_note_is_the_svc_box_and_never_the_bang() {
        let svc = |tone: &str, text: &str| json!({ "kind": "service", "tone": tone, "text": text });
        for tone in ["warn", "dim"] {
            let snap = json!({ "header": { "notes": [svc(tone, "Claude Code: partial outage\nhttps://x")] } });
            let b = status_boxes(&snap, NOW);
            assert_eq!(b.len(), 1, "{tone}");
            assert_eq!(b[0].kind, BoxKind::Service);
            assert!(b[0].text.is_empty() && b[0].frac == 1.0);
            assert!(!b[0].red && !b[0].icon_red, "{tone}: not red");
            let row = b[0].row.as_ref().unwrap();
            assert_eq!(
                (s(row, "word"), s(row, "kind")),
                ("STATUS".into(), "notice".into())
            );
            assert_eq!(s(row, "text"), "Claude Code: partial outage\nhttps://x");
        }
        // an error tone is red, and still no `!`
        let snap = json!({ "header": { "notes": [svc("error", "Claude Code: major outage")] } });
        let b = status_boxes(&snap, NOW);
        assert_eq!(
            b.iter().map(|b| b.kind).collect::<Vec<_>>(),
            [BoxKind::Service]
        );
        assert!(b[0].red && b[0].icon_red);
        // one warn and one error: one box, red, both notes on the card
        let snap = json!({ "header": { "notes": [svc("warn", "a"), svc("error", "b")] } });
        let b = status_boxes(&snap, NOW);
        assert_eq!(b.len(), 1);
        assert!(b[0].red);
        assert_eq!(s(b[0].row.as_ref().unwrap(), "text"), "a\nb");
        // the order: MEM, RLD, SVC, `!`
        let all = json!({ "header": { "memoryPct": 95,
            "notes": [svc("warn", "a"), { "kind": "x", "tone": "error", "text": "boom" }],
            "reload": [{ "pid": 1, "id": "r", "seenAt": NOW - 1_000 }] } });
        let kinds: Vec<_> = status_boxes(&all, NOW).iter().map(|b| b.kind).collect();
        assert_eq!(
            kinds,
            [
                BoxKind::Memory,
                BoxKind::Reload,
                BoxKind::Service,
                BoxKind::Alert
            ]
        );
        // no service note, no box
        assert!(status_boxes(&json!({ "header": { "notes": [] } }), NOW).is_empty());
        // the box is drawn: its icon is the pulse, in the gauge window
        let g = gauges_of(&json!({ "header": { "notes": [svc("warn", "a")] }, "rows": [] }));
        let keys: Vec<&str> = g.items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["notice:service:0"]);
        assert!(!g.prims.is_empty());
        // its icon is the pulse, not another box's
        assert_eq!(
            box_icon(BoxKind::Service),
            Some(Shape::parse("M1,6 H4 L5.5,2.5 L7,9.5 L8.5,6 H11"))
        );
        for other in [BoxKind::Memory, BoxKind::Reload, BoxKind::Alert] {
            assert_ne!(box_icon(BoxKind::Service), box_icon(other), "{other:?}");
        }
        // drawn as the textless full tile the alert's box is, but for its icon:
        // one path where the warning triangle is its line, its corners and
        // the two parts of its `!`
        let alert = gauges_of(&json!({ "header": { "notes": [
            { "kind": "x", "tone": "error", "text": "a" }] }, "rows": [] }));
        assert_eq!(g.prims.len() + 3, alert.prims.len());
    }

    /// The stage has none of the old tags (AUTO, ASK, notes, MUTE, ...): no
    /// row, no region but the character's, whatever the snapshot says.
    #[test]
    fn the_stage_has_no_tags() {
        let c = colours();
        let inp = StageIn { ..bare(&c) };
        let st = stage(&inp, &Fixed);
        assert!(st.items.is_empty());
        assert_eq!(st.region.len(), 1, "the character alone");
        assert!(
            st.prims
                .iter()
                .all(|p| p.kind != 1 || !["AUTO", "MUTE", "ASK 2", "NOTE 2"].contains(&&*p.text)),
            "no tag text"
        );
    }

    /// The gauge window with no bars still draws its boxes, from its left;
    /// each box is an item (a hover card) and in the region; with nothing
    /// to say it is empty.
    #[test]
    fn the_gauge_window_draws_boxes_with_no_gauges() {
        let none = gauges_of(&json!({ "header": {}, "rows": [] }));
        assert!(none.prims.is_empty() && none.w == 0.0 && none.h == 0.0);
        let snap = json!({ "header": { "memoryPct": 50,
            "notes": [{ "kind": "leak", "tone": "warn", "text": "chrome grew" },
                { "kind": "x", "tone": "error", "text": "boom" }],
            "reload": [{ "pid": 1, "id": "r", "seenAt": NOW }] }, "rows": [] });
        let g = gauges_of(&snap);
        assert!(!g.prims.is_empty());
        let keys: Vec<&str> = g.items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["notice:leak:0", "notice:reload:1", "notice:error"]);
        // all three in the region: the region clips the drawing, so one
        // left out is never seen
        assert_eq!(g.region.len(), 3);
        assert_eq!(g.items[0].rect[0], 0.0, "from the left with no bars");
        let boxes = 3.0 * BOX_W + 2.0 * BOX_GAP;
        assert_eq!(g.w, boxes);
        assert!(g.h >= GAUGE_PAD_TOP + BOX_TEXT_H + BOX_W);
        // beside the bars when there are some
        let mut with = gauge_snap(&["claude"], gauge_usage());
        with["header"]["memoryPct"] = json!(95);
        let g = gauges_of(&with);
        let bar_w = g.items[0].rect[2];
        assert!(g.w >= bar_w + BOX_GAP + BOX_W);
    }

    /// The tile's sweep runs clockwise from the top along its edge, its
    /// cut corners kept, and a reload's lit share is its time left.
    #[test]
    fn the_tile_sweep_runs_clockwise_from_the_top_along_its_edge() {
        let poly = tile_corners(0.0, 0.0, 20.0, 4.0);
        let c = (10.0, 10.0);
        let near = |a: P, b: P| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
        // the top's middle round to the right's middle: past the cut corner
        let q = tile_sweep(&poly, c, 0.0, 0.25);
        assert!(near(q[0], (10.0, 0.0)), "{q:?}");
        assert!(near(*q.last().unwrap(), (20.0, 10.0)), "{q:?}");
        assert!(
            q.iter().any(|p| near(*p, (16.0, 0.0))),
            "the cut's start kept: {q:?}"
        );
        assert!(
            q.iter().any(|p| near(*p, (20.0, 4.0))),
            "the cut's end kept: {q:?}"
        );
        // the left half: down the bottom-left cut, up to the top again
        let q = tile_sweep(&poly, c, 0.5, 1.0);
        assert!(
            near(q[0], (10.0, 20.0)) && near(*q.last().unwrap(), (10.0, 0.0)),
            "{q:?}"
        );
        assert!(
            q.iter().any(|p| near(*p, (0.0, 0.0))),
            "the square corner kept"
        );
        let rl = |frac: f64| StatusBox {
            kind: BoxKind::Reload,
            text: String::new(),
            frac,
            red: false,
            icon_red: false,
            row: None,
        };
        assert_eq!(box_lit(&rl(0.25)), 0.75, "a reload lights its time left");
        assert_eq!(
            box_lit(&StatusBox {
                kind: BoxKind::Memory,
                ..rl(0.92)
            }),
            0.92
        );
    }

    fn col(argb: u32) -> slint::Color {
        slint::Color::from_argb_encoded(argb)
    }

    #[test]
    fn a_haze_text_is_its_haze_its_shade_and_its_ink() {
        let texts = |d: &Draw, c: u32| {
            d.prims
                .iter()
                .filter(|p| p.kind == 1 && p.fill == col(c))
                .count()
        };
        let f = Font::new(13.0);
        let mut d = Draw::new(1.0);
        let haze = Haze {
            tint: 0xFFFF5A14,
            glow: 1.0,
            shade: 0x80800000,
            under: &RING,
            reach: &HAZE,
        };
        haze_text(
            &mut d, 10.0, 20.0, 80.0, 16.0, "Ag", 0xFFFFF850, &haze, f, 0,
        );
        // three rings of eight, four on whole units, the ink last and alone
        assert_eq!(d.prims.len(), 24 + 4 + 1);
        assert_eq!(texts(&d, 0xFFFFF850), 1);
        assert_eq!(texts(&d, 0x80800000), 4);
        let ink = d.prims.last().unwrap();
        assert_eq!((ink.x, ink.y), (10.0, 20.0));
        let off: Vec<_> = d.prims[24..28]
            .iter()
            .map(|p| (p.x - 10.0, p.y - 20.0))
            .collect();
        assert_eq!(off, [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)]);
        // no glow, no shade: the ink alone
        let mut d = Draw::new(1.0);
        let none = Haze {
            tint: 0,
            glow: 0.0,
            shade: 0,
            under: &RING,
            reach: &HAZE,
        };
        haze_text(&mut d, 0.0, 0.0, 80.0, 16.0, "Ag", 0xFFFFF850, &none, f, 0);
        assert_eq!(d.prims.len(), 1);
    }

    // ---- golden pictures: the real measure, Slint's software renderer

    fn rich() -> Value {
        let mut rows = vec![
            json!({ "key": "a", "kind": "session", "provider": "claude", "status": "waiting", "cwd": "C:/w/atlas",
                "since": NOW - 65_000, "unread": true }),
            json!({ "key": "b", "kind": "session", "provider": "claude", "status": "busy", "cwd": "C:/w/forge", "since": NOW - 3_700_000 }),
            json!({ "key": "c", "kind": "session", "provider": "codex", "status": "running", "cwd": "C:/w/relay", "since": NOW - 610_000 }),
            json!({ "key": "d", "kind": "job", "provider": "claude", "status": "queued", "title": "nightly", "sendAt": NOW + 1_800_000 }),
            json!({ "key": "e", "kind": "cutoff", "provider": "claude", "status": "cutoff", "cwd": "C:/w/ledger", "resetsAt": NOW + 1_260_000 }),
        ];
        rows.push(json!({ "key": "g", "kind": "session", "provider": "claude", "status": "idle", "cwd": "C:/w/spare", "since": NOW - 90_000_000 }));
        rows.push(json!({ "key": "h", "kind": "session", "provider": "claude", "status": "idle", "cwd": "C:/w/old", "since": NOW - 9_000_000 }));
        json!({
            "schema": 1, "at": NOW,
            "config": { "autoContinue": "on" },
            "header": {
                "usage": [
                    { "provider": "claude", "windows": [
                        { "label": "5h", "percent": 42, "resetsAt": NOW + 7_200_000 },
                        { "label": "week", "percent": 81, "resetsAt": NOW + 200_000_000 }] },
                    { "provider": "codex", "stale": true, "windows": [{ "label": "5h", "percent": 100, "limited": true }] }
                ],
                "notes": [{ "kind": "memory", "tone": "warn", "text": "memory" }, { "kind": "x", "tone": "error", "text": "e" }],
                "ask": { "count": 2, "keys": ["e"], "titles": ["Fix the build"], "at": NOW - 600_000 },
                "reload": [{ "pid": 4321, "id": "r1", "window": "proj", "text": "Extensions changed" }],
                "sys": { "memPct": 63, "memFreeGB": 11.8, "memTotalGB": 32.0,
                    "diskDrive": "D:", "diskFreeGB": 412.6, "diskTotalGB": 931.5 }
            },
            "rows": rows
        })
    }

    fn character() -> Mascot {
        let mut a = crate::anim::Anim::new(crate::skin::Skin::default(), crate::skin::Mood::Idle);
        for _ in 0..7 {
            a.advance();
        }
        a.mascot()
    }

    fn golden_stage(name: &str) {
        golden_stage_at(name, None, None);
    }

    /// As `golden_stage`, the boot-in `boot` ms along or the glitch `glitch`
    /// ms along (its motion, so not still).
    fn golden_stage_at(name: &str, boot: Option<i64>, glitch: Option<i64>) {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let c = colours();
        let mm = character();
        let inp = StageIn {
            c: &c,
            now_ms: NOW,
            mascot: Some(&mm),
            mouth: MOUTH,
            moving: false,
            still: boot.is_none() && glitch.is_none(),
            boot,
            loading: None,
            glitch,
            swap: None,
            swap_atlas: None,
            opacity: 1.0,
        };
        let st = stage(&inp, &m);
        let (w, h) = (st.w as u32, st.h as u32);
        scene::show(&sc, st.prims);
        let rgb = scene::golden::render(&sc, &win, w, h);
        scene::golden::check(name, w, h, &rgb);
    }

    #[test]
    fn golden_hud_stage_busy() {
        golden_stage("hud-stage-busy");
    }

    /// 100 ms into the boot-in: the chrome at its second key (.85), the
    /// live marks not yet in, the character a fifth in, the labels half
    /// decoded (step 3 of 6).
    #[test]
    fn golden_hud_boot_mid() {
        golden_stage_at("hud-boot-mid", Some(100), None);
    }

    /// The startup loading screen `t` ms in, the snapshot in at `loaded`.
    fn golden_loading(name: &str, t: i64, loaded: Option<i64>) {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let c = colours();
        let k = loading(t, loaded, false).unwrap();
        let prims = loading_screen(&m, &c, face(&m), t, &k, false, 1.0);
        let (w, h) = (LOAD_W as u32, LOAD_H as u32);
        scene::show(&sc, prims);
        let rgb = scene::golden::render(&sc, &win, w, h);
        scene::golden::check(name, w, h, &rgb);
    }

    /// The loading window's first phase 700 ms in, no snapshot yet: the red
    /// still ring round a disc of two turning arrow-tipped halves over the
    /// thin bar 0.64 full (the ease toward 0.9).
    #[test]
    fn golden_hud_loading_mid() {
        golden_loading("hud-loading-mid", 700, None);
    }

    /// Its second phase: the bar full, the dark red-outlined chip with
    /// BREACHING... in cyan in their place.
    #[test]
    fn golden_hud_loading_chip() {
        golden_loading("hud-loading-chip", 2000, Some(400));
    }

    /// The loading screen: the bar eases toward 0.9 while the snapshot is
    /// awaited; with it in and 1.5 s out the bar fills in 200 ms, the chip
    /// takes its place for 700 ms, fades in 150 and is over. With animations
    /// off the bar is whole at once and the chip goes with no fade.
    #[test]
    fn the_loading_screen_eases_fills_shows_the_chip_fades_and_ends() {
        let bar = |t, l, still| loading(t, l, still).map(|k| (k.chip, k.bar, k.fade));
        assert_eq!(bar(0, None, false), Some((false, 0.0, 1.0)));
        let (_, b, _) = bar(750, None, false).unwrap();
        assert!(b > 0.5 && b < 0.9, "{b}");
        let (_, b, _) = bar(10_000, None, false).unwrap();
        assert!(
            (b - 0.9).abs() < 1e-9,
            "never past the ease before the snapshot"
        );
        // in at 400: the bar still eases to 1500, fills to 1700, the chip to
        // 2400, fades to 2550
        assert!(bar(1499, Some(400), false).unwrap().1 < 0.9 + 1e-9);
        let (chip, b, _) = bar(1600, Some(400), false).unwrap();
        assert!(!chip && (b - 0.95).abs() < 1e-9, "{b}");
        assert_eq!(bar(1700, Some(400), false), Some((true, 1.0, 1.0)));
        assert_eq!(bar(2399, Some(400), false), Some((true, 1.0, 1.0)));
        let (chip, _, fade) = bar(2475, Some(400), false).unwrap();
        assert!(chip && (fade - 0.5).abs() < 1e-9);
        assert_eq!(bar(2550, Some(400), false), None);
        // a late snapshot: the same from its arrival
        assert_eq!(bar(3000, Some(3000), false).unwrap().1, 0.9);
        assert_eq!(bar(3200, Some(3000), false), Some((true, 1.0, 1.0)));
        // still: whole once in and out, no fade, the chip's hold then over
        assert_eq!(bar(1500, Some(400), true), Some((false, 1.0, 1.0)));
        assert_eq!(bar(1700, Some(400), true), Some((true, 1.0, 1.0)));
        assert_eq!(bar(2399, Some(400), true), Some((true, 1.0, 1.0)));
        assert_eq!(bar(2400, Some(400), true), None);
    }

    /// Phase 1 draws five prims in its window (ring, disc, centre, bar and
    /// its fill), phase 2 two (box, text), all inside it; the dots count
    /// with the time and stand at three still. The stage draws none of it
    /// and wakes at 30 a second under it, still only for its next phase.
    #[test]
    fn the_loading_screen_draws_two_phases_and_wakes() {
        let c = colours();
        let draw = |t, loaded, still| {
            let k = loading(t, loaded, still).unwrap();
            loading_screen(&Fixed, &c, "", t, &k, still, 1.0)
        };
        let words = |ps: &[Prim]| {
            ps.iter()
                .find(|p| p.kind == 1 && p.text.starts_with("BREACHING"))
                .map(|p| p.text.to_string())
        };
        let inside = |ps: &[Prim]| {
            ps.iter().all(|p| {
                p.x >= 0.0
                    && p.y >= 0.0
                    && f64::from(p.x + p.w) <= LOAD_W
                    && f64::from(p.y + p.h) <= LOAD_H
            })
        };
        let one = draw(100, None, false);
        assert_eq!(one.len(), 5);
        assert_eq!(words(&one), None);
        assert!(inside(&one));
        let two = draw(2000, Some(400), false);
        assert_eq!(two.len(), 2);
        assert_eq!(words(&two).as_deref(), Some("BREACHING..."));
        assert!(inside(&two));
        assert_eq!(
            words(&draw(1800, Some(400), false)).as_deref(),
            Some("BREACHING..")
        );
        assert_eq!(
            words(&draw(2000, Some(400), true)).as_deref(),
            Some("BREACHING...")
        );
        let run = |t, loaded, still| {
            let inp = StageIn {
                still,
                loading: Some((t, loaded)),
                ..bare(&c)
            };
            stage(&inp, &Fixed)
        };
        let base = stage(&bare(&c), &Fixed).prims.len();
        let st = run(100, None, false);
        assert_eq!(st.prims.len(), base, "none of it on the stage");
        let w = st.wake.expect("a wake");
        assert!(w > NOW && w <= NOW + 34, "{}", w - NOW);
        assert_eq!(
            run(100, None, true).wake,
            None,
            "no frame to wait for still"
        );
        assert_eq!(run(100, Some(400), true).wake, Some(NOW + 1400));
        assert_eq!(run(1500, Some(400), true).wake, Some(NOW + 200));
    }

    /// The loading window stands centred with its chip 81.4 % down the
    /// monitor, on one anywhere, and stays over a tall taskbar.
    #[test]
    fn the_loading_window_stands_where_the_game_has_it() {
        let monitor = model::Rect::new(2560, -200, 2880, 1800);
        let work = model::Rect::new(2560, -200, 2880, 1728);
        let (x, y) = loading_corner(work, monitor, 1.5);
        assert_eq!(x, 2560 + (2880 - 420) / 2);
        assert_eq!(y, -200 + 1465 - 78);
        let low = model::Rect::new(2560, -200, 2880, 1400);
        assert_eq!(loading_corner(low, monitor, 1.5).1, 1200 - 120);
    }

    /// 40 ms into an event's glitch (its frame 1): the picture split into a
    /// red ghost 2 units right and a cyan one 3 left, itself jittered, the
    /// labels settled. The proof that colorize tints an image prim.
    #[test]
    fn golden_hud_glitch() {
        golden_stage_at("hud-glitch", None, Some(40));
    }

    fn golden_say(name: &str, set: impl Fn(&mut SayIn)) {
        golden_say_on(name, 0xFF3A_4250, set);
    }

    /// golden_say over the opaque `ground`.
    fn golden_say_on(name: &str, ground: u32, set: impl Fn(&mut SayIn)) {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let c = colours();
        let text = "The build is green. Two chats wait on you, and the third one is still going.";
        let mut inp = say_in(&c, text);
        inp.face = face(&m);
        set(&mut inp);
        let laid = say_laid(&inp, &m);
        let s = say(&inp, &laid, &m);
        // on a ground, as over a wallpaper: the HUD carries its own halo
        let mut prims = vec![scene::rect(0.0, 0.0, s.w, s.h, 0.0, ground, 0, 0.0)];
        prims.extend(s.prims);
        let (w, h) = (s.w as u32, s.h as u32);
        scene::show(&sc, prims);
        let rgb = scene::golden::render(&sc, &win, w, h);
        scene::golden::check(name, w, h, &rgb);
    }

    /// The line's fourth step: ten letters typed, the name in full bloom and
    /// not yet home.
    #[test]
    fn golden_hud_say_appear() {
        golden_say("hud-say-appear", |i| {
            i.motion = Motion {
                line: 3,
                hub: HUB_REST,
            }
        });
    }

    fn ledger() -> &'static Picker {
        Box::leak(Box::new(Picker {
            rows: vec![
                Reply {
                    id: "ask-go".into(),
                    label: "Continue 2".into(),
                    primary: true,
                },
                Reply {
                    id: "ask-leave".into(),
                    label: "Leave them".into(),
                    primary: false,
                },
            ],
            sel: 0,
            speaker: "ledger".into(),
            switch: None,
            away: false,
        }))
    }

    #[test]
    fn golden_hud_say_choice_timer() {
        let p = ledger();
        golden_say("hud-say-choice-timer", |i| {
            i.status = true;
            i.text = "2 chats were cut off at 14:20 and can go on.".into();
            i.picker = Some(p);
            i.timer = Some(Timer {
                left: drain(0, 5000, 1100),
            });
        });
    }

    /// A permission request's box (App::say_content): who asks, the chat's
    /// title, and the one reply.
    #[test]
    fn golden_hud_say_permit() {
        let p: &'static Picker = Box::leak(Box::new(Picker {
            rows: vec![Reply {
                id: "permit-see".into(),
                label: "See it".into(),
                primary: true,
            }],
            sel: 0,
            speaker: "Fix the login".into(),
            switch: None,
            away: false,
        }));
        golden_say("hud-say-permit", |i| {
            i.text = "#12 asks: Bash".into();
            i.picker = Some(p);
        });
    }

    /// The picker mid-entrance: its third step, a solid bar 6/9 out, the
    /// cluster at 0.72 and 10 units left of its place, the tag whole.
    #[test]
    fn golden_hud_say_hub_appear() {
        let p = ledger();
        golden_say("hud-say-hub-appear", |i| {
            i.status = true;
            i.text = "2 chats were cut off at 14:20 and can go on.".into();
            i.picker = Some(p);
            i.motion = Motion { line: 2, hub: 2 };
        });
    }

    #[test]
    fn golden_hud_say_right() {
        golden_say("hud-say-right", |i| i.warn = true);
    }

    /// A snooze, an archive and a delete as the box says them: the solid
    /// mark, then what is left of the words.
    #[test]
    fn golden_hud_say_marks() {
        for (kind, text) in [
            ("snooze", "snoozed 'Cast the blade' until tomorrow 08:00"),
            ("archive", "Archived \"Cast the blade\"."),
            ("delete", "Deleted \"Cast the blade\"."),
        ] {
            let (mark, words) = crate::brief::said_mark(kind, "dim", text).unwrap();
            golden_say(&format!("hud-say-{kind}"), |i| {
                i.mark = Some(mark);
                i.text = words.clone();
            });
        }
    }

    /// A scene's box (App::scene_content): no name, so no label and no gap
    /// (label_gap), two sentences and three replies, the first primary, no
    /// asking chat and no timer.
    #[test]
    fn golden_hud_say_scene() {
        let row = |id: &str, label: &str, primary: bool| Reply {
            id: id.into(),
            label: label.into(),
            primary,
        };
        let p: &'static Picker = Box::leak(Box::new(Picker {
            rows: vec![
                row("go", "Ship it", true),
                row("wait", "Give it a minute", false),
                row("no", "Not today", false),
            ],
            ..Picker::default()
        }));
        golden_say("hud-say-scene", |i| {
            i.label = String::new();
            i.text = "The tests are green. Shall I ship it?".into();
            i.picker = Some(p);
        });
    }

    /// The dialog hub's rows (App::talk_content): the picker with no asking
    /// chat's tag, each row gold (`main`) or cyan (`optional`).
    fn hub_rows(rows: &[(&str, bool)]) -> &'static Picker {
        Box::leak(Box::new(Picker {
            rows: rows
                .iter()
                .enumerate()
                .map(|(i, (t, primary))| Reply {
                    id: i.to_string(),
                    label: (*t).into(),
                    primary: *primary,
                })
                .collect(),
            ..Picker::default()
        }))
    }

    /// The built-in dialog's hub: its line and its three gold rows.
    #[test]
    fn golden_hud_say_talk_hub() {
        let p = hub_rows(&[("Usage", true), ("Chats", true), ("Machine", true)]);
        golden_say("hud-say-talk-hub", |i| {
            i.text = "Reports available.".into();
            i.picker = Some(p);
        });
    }

    /// The hub over a near-white scene: the replies' shade and haze are
    /// all that sets them off it.
    #[test]
    fn golden_hud_say_talk_hub_light() {
        let p = hub_rows(&[("Usage", true), ("Chats", true), ("Machine", false)]);
        golden_say_on("hud-say-talk-hub-light", 0xFFF8_F8F8, |i| {
            i.text = "Reports available.".into();
            i.picker = Some(p);
        });
    }

    /// A pack's hub of five: three gold and two cyan (fixture text).
    #[test]
    fn golden_hud_say_talk_hub_five() {
        let p = hub_rows(&[
            ("First thing", true),
            ("Second thing", true),
            ("Third thing", true),
            ("Idle chatter", false),
            ("Another aside", false),
        ]);
        golden_say("hud-say-talk-hub-five", |i| {
            i.text = "What would you like?".into();
            i.picker = Some(p);
        });
    }

    /// The deck node's report, the box after its opener, `rich()`'s sys read
    /// as talk::report has it.
    #[test]
    fn golden_hud_say_talk_report() {
        let snap = rich();
        let d = crate::talk::dialog(&crate::skin::Skin::default());
        let node = &d.nodes["deck"];
        let f = crate::talk::Facts {
            snap: &snap,
            now_ms: NOW,
            wall: &crate::clock::local_wall,
        };
        let lines = crate::talk::report(&crate::talk::Report::Deck, node, &f);
        let first = lines.split('\n').next().unwrap().to_string();
        assert!(first.starts_with("Memory: 63% used"), "{first}");
        golden_say("hud-say-talk-report", |i| {
            i.text = first.clone();
        });
    }

    /// The built-in skin in Character view: its star fit in
    /// the character's box as a pack's picture is, its skin.json's
    /// colours and anchor (App::redraw_hud's Colours::of and mouth_of),
    /// and its box to the left level with that anchor - low in the star -
    /// as App::say_layout places it on a screen too short for it under the
    /// stage; on a ground.
    #[test]
    fn golden_hud_builtin() {
        golden_builtin("hud-builtin", "Out of Panel view after 25 min.");
    }

    fn golden_builtin(name: &str, text: &str) {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let sk = crate::skin::Skin::default();
        let c = Colours::of(look("dark"), &sk.manifest.colours);
        let mm = character();
        let mk = &sk.manifest.mascot;
        let mouth = (
            mk.anchor[0] as f64 / f64::from(mk.w),
            mk.anchor[1] as f64 / f64::from(mk.h),
        );
        let mut snap = rich();
        snap["header"]["notes"] = json!([]);
        snap["header"]["reload"] = json!([]);
        let inp = StageIn {
            c: &c,
            now_ms: NOW,
            mascot: Some(&mm),
            mouth,
            moving: false,
            still: true,
            boot: None,
            loading: None,
            glitch: None,
            swap: None,
            swap_atlas: None,
            opacity: 1.0,
        };
        let st = stage(&inp, &m);
        let mut si = say_in(&c, text);
        si.face = face(&m);
        si.label = sk.manifest.voice.clone();
        let laid = say_laid(&si, &m);
        let w = 1100.0;
        let sx = w - st.w;
        let [ax, ay, aw, ah] = st.say_at;
        let stage_at = [sx + ax, ay, aw, ah];
        let mouth_at = (sx + st.mouth.0, st.mouth.1);
        let ((bx, by), side) = place_say(
            stage_at,
            sx + st.marks_right,
            mouth_at,
            (laid.box_w, laid.box_h),
            [0.0, 0.0, laid.box_w, laid.box_h],
            [0.0, 0.0, w, 400.0],
            1.0,
        );
        // too short for the box under the stage: it goes left, its top at
        // the mouth less 16, so the anchor shows (it does not, under)
        assert_eq!(side, Side::Left);
        let say = say(&si, &laid, &m);
        let (ox, oy) = (bx - say.box_at.0, by - say.box_at.1);
        let left = ox.min(sx).floor();
        let (gw, gh) = (w - left, st.h.max(oy + say.h).ceil());
        let mut prims = vec![scene::rect(0.0, 0.0, gw, gh, 0.0, 0xFF3A_4250, 0, 0.0)];
        prims.extend(crate::fade::layer(&st.prims, 1.0, (sx - left, 0.0)));
        prims.extend(crate::fade::layer(&say.prims, 1.0, (ox - left, oy)));
        let (gw, gh) = (gw as u32, gh as u32);
        scene::show(&sc, prims);
        let rgb = scene::golden::render(&sc, &win, gw, gh);
        scene::golden::check(name, gw, gh, &rgb);
    }

    // ---- the gauge window

    fn utc(ms: i64) -> chrono::NaiveDateTime {
        chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    /// A snapshot with a chat open for each of `providers`, and `usage`.
    fn gauge_snap(providers: &[&str], usage: Value) -> Value {
        let rows: Vec<Value> = providers
            .iter()
            .enumerate()
            .map(|(i, p)| {
                json!({ "key": format!("r{i}"), "kind": "session", "provider": p, "status": "idle",
                "cwd": "C:/w/atlas", "since": NOW - 60_000 })
            })
            .collect();
        json!({ "schema": 1, "at": NOW, "header": { "usage": usage }, "rows": rows })
    }

    fn gauge_usage() -> Value {
        json!([
            { "provider": "codex", "status": "1m ago", "windows": [
                { "label": "5h", "percent": 64, "severity": "normal", "resetsAt": NOW + 3_600_000 },
                { "label": "week", "percent": 12, "severity": "normal", "resetsAt": NOW + 200_000_000 }] },
            { "provider": "claude", "status": "2m ago", "windows": [
                { "label": "5h", "percent": 30, "severity": "normal", "resetsAt": NOW + 7_200_000 },
                { "label": "week", "percent": 81, "severity": "warning", "resetsAt": NOW + 200_000_000 },
                { "label": "Fable week", "percent": 40, "severity": "normal", "resetsAt": NOW + 210_000_000 }] }
        ])
    }

    fn gauges_with(snap: &Value, m: &dyn Measure) -> Gauges {
        gauges_fx(snap, m, &crate::bars::Fx::default())
    }

    fn gauges_fx(snap: &Value, m: &dyn Measure, fx: &crate::bars::Fx) -> Gauges {
        gauges_at(snap, m, fx, true)
    }

    fn gauges_at(snap: &Value, m: &dyn Measure, fx: &crate::bars::Fx, open: bool) -> Gauges {
        let c = colours();
        let wall = |ms| utc(ms);
        let inp = GaugesIn {
            snap,
            c: &c,
            now_ms: NOW,
            wall: &wall,
            opacity: 1.0,
            fx,
            scale: 1.0,
            open,
        };
        gauges(&inp, m)
    }

    fn gauges_of(snap: &Value) -> Gauges {
        gauges_with(snap, &Fixed)
    }

    /// At rest the one card of the provider nearest its limit; open, the
    /// others under it, and neither it nor a status box moves.
    #[test]
    fn one_gauge_stands_and_the_others_open_under_it() {
        let mut snap = gauge_snap(&["codex", "claude"], gauge_usage());
        snap["header"]["memoryPct"] = json!(92);
        let at = |snap: &Value, open| gauges_at(snap, &Fixed, &Default::default(), open);
        let (rest, open) = (at(&snap, false), at(&snap, true));
        let of = |g: &Gauges| -> Vec<(String, [f64; 4])> {
            g.items.iter().map(|i| (i.key.clone(), i.rect)).collect()
        };
        let (r, o) = (of(&rest), of(&open));
        assert_eq!((r.len(), o.len()), (2, 3), "{r:?} {o:?}");
        assert_eq!(r[0].0, "usage:claude");
        assert_eq!(r[0], o[0], "the first stays");
        assert_eq!(r[1], o[2], "the memory box stays");
        assert_eq!(rest.w, open.w);
        // Codex further on than Claude's 81%
        snap["header"]["usage"][0]["windows"][0]["percent"] = json!(90);
        assert_eq!(of(&at(&snap, false))[0].0, "usage:codex");
    }

    /// Open, one card a provider with a chat open, the nearest its limit
    /// first, each below the last, each with its hit and region.
    #[test]
    fn open_gauges_stack_one_card_each() {
        let g = gauges_of(&gauge_snap(&["codex", "claude"], gauge_usage()));
        let keys: Vec<&str> = g.items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["usage:claude", "usage:codex"]);
        assert_eq!(g.items[0].rect[1], 0.0);
        assert_eq!(g.items[1].rect[1], g.items[0].rect[3]);
        assert_eq!(g.h, g.items[1].rect[1] + g.items[1].rect[3]);
        assert_eq!(g.region.len(), 2);
        assert_eq!(g.region[1], g.items[1].rect);
        for k in keys {
            assert!(g.prims.iter().any(|p| p.kind == 3 && p.id.as_str() == k));
        }
    }

    /// A provider with usage but no chat open has no card.
    #[test]
    fn a_provider_with_no_open_row_has_no_gauge() {
        let g = gauges_of(&gauge_snap(&["claude"], gauge_usage()));
        assert_eq!(g.items.len(), 1);
        assert_eq!(g.items[0].key, "usage:claude");
        let none = gauges_of(&gauge_snap(&[], gauge_usage()));
        assert!(none.items.is_empty() && none.prims.is_empty() && none.h == 0.0);
    }

    /// Antigravity's usage is one weekly bucket, no 5h window: its card is
    /// built with the week's pips and words and no "5H" bar words - the
    /// health bar's track stands empty (card::ram, `share_left(None)` is 0).
    #[test]
    fn an_antigravity_gauge_with_only_a_week_window_draws() {
        let usage = json!([{ "provider": "Antigravity", "status": "1m ago", "windows": [
            { "label": "week", "percent": 9, "severity": "normal", "resetsAt": NOW + 200_000_000 }] }]);
        let g = gauges_of(&gauge_snap(&["antigravity"], usage));
        assert_eq!(g.items.len(), 1);
        assert_eq!(g.items[0].key, "usage:antigravity");
        assert_eq!(model::gauge_letter("Antigravity"), "Ag");
        let texts: Vec<&str> = g
            .prims
            .iter()
            .filter(|p| p.kind == 1)
            .map(|p| &*p.text)
            .collect();
        assert!(texts.contains(&"AG"), "{texts:?}");
        assert!(
            texts.contains(&"WEEK") && texts.contains(&"91%"),
            "{texts:?}"
        );
        assert!(!texts.contains(&"5H"), "{texts:?}");
    }

    /// Copilot's usage has no 5h and no week window, only its month's quotas.
    fn copilot_usage() -> Value {
        json!([{ "provider": "Copilot", "status": "1m ago", "windows": [
            { "label": "premium", "percent": 30, "severity": "normal", "resetsAt": NOW + 900_000_000 },
            { "label": "chat", "percent": 88, "severity": "warning", "resetsAt": NOW + 900_000_000 },
            { "label": "code", "percent": 100, "severity": "critical", "resetsAt": NOW + 900_000_000 }] }])
    }

    /// Each of Copilot's quotas has a bar with its words, and no empty 5h
    /// bar stands over them.
    #[test]
    fn a_copilot_gauge_draws_each_of_its_quotas() {
        let g = gauges_of(&gauge_snap(&["copilot"], copilot_usage()));
        let texts: Vec<&str> = g
            .prims
            .iter()
            .filter(|p| p.kind == 1)
            .map(|p| &*p.text)
            .collect();
        for want in ["PREMIUM", "70%", "CHAT", "12%", "CODE", "0%"] {
            assert!(texts.contains(&want), "{want}: {texts:?}");
        }
        assert!(!texts.contains(&"5H"), "{texts:?}");
        let mut one = copilot_usage();
        one[0]["windows"].as_array_mut().unwrap().truncate(1);
        let one = gauges_of(&gauge_snap(&["copilot"], one));
        assert!(one.h < g.h, "a bar a quota: {} {}", one.h, g.h);
    }

    #[test]
    fn the_gauge_keeps_to_the_work_areas_top_left() {
        let work = model::Rect::new(100, 50, 1920, 1080);
        // the red drawings' 30 units left of the badge's 57
        assert_eq!(gauge_corner(work, 1.5), (141, 97));
        assert_eq!(gauge_corner(work, 1.0), (127, 81));
    }

    /// The box and the card anchor to the character alone: `say_at` is its
    /// rect, a hair out, `marks_right` its right edge, and of the window only
    /// the character and the tags take the pointer.
    #[test]
    fn the_stage_says_at_the_character_and_takes_only_its_region() {
        let c = colours();
        let st = stage(&bare(&c), &Fixed);
        let [cx, cy, cw, ch] = CHAR_BOX;
        assert_eq!(st.say_at, [cx - 5.0, cy - 5.0, cw + 10.0, ch + 10.0]);
        assert_eq!(st.marks_right, cx + cw + 5.0);
        assert_eq!(st.region[0], st.say_at, "the character first");
        assert_eq!(st.region.len(), 1, "nothing else: no tags, dials or usage");
        assert!(st.items.is_empty());
        let ids: Vec<&str> = st
            .prims
            .iter()
            .filter(|p| p.kind == 3)
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(ids, ["character"], "the character is the one hit");
    }

    /// The quest window stands at the work area's right edge, `QUEST_TOP`
    /// down, whatever its width and scale.
    #[test]
    fn the_quests_keep_to_the_work_areas_right_edge() {
        let work = model::Rect::new(100, 50, 1000, 800);
        assert_eq!(quests_corner(work, 420, 1.5), (1100 - 420 - 36, 50 + 180));
        assert_eq!(quests_corner(work, 280, 1.0), (1100 - 280 - 24, 50 + 120));
    }

    fn golden_gauges(name: &str, snap: &Value) {
        golden_gauges_fx(name, snap, &crate::bars::Fx::default());
    }

    fn golden_gauges_fx(name: &str, snap: &Value, fx: &crate::bars::Fx) {
        let (sc, win) = scene::golden::scene();
        let g = gauges_fx(snap, &scene::Measurer::new(&sc), fx);
        let (gw, gh) = (g.w.ceil() as u32 + 16, g.h.ceil() as u32 + 16);
        let mut prims = vec![scene::rect(
            0.0,
            0.0,
            f64::from(gw),
            f64::from(gh),
            0.0,
            0xFF3A_4250,
            0,
            0.0,
        )];
        prims.extend(crate::fade::layer(&g.prims, 1.0, (8.0, 8.0)));
        scene::show(&sc, prims);
        let rgb = scene::golden::render(&sc, &win, gw, gh);
        scene::golden::check(name, gw, gh, &rgb);
    }

    /// Claude and Codex, their 5h and week windows lit by the share left,
    /// Claude's "Fable week" its RAM pips, each with its resets.
    #[test]
    fn golden_hud_gauges() {
        golden_gauges(
            "hud-gauges",
            &gauge_snap(&["claude", "codex"], gauge_usage()),
        );
    }

    /// Figures read just now: Claude's 5h running out, its health bar part
    /// yellow (its top line says when), Codex's week a red share.
    #[test]
    fn golden_hud_gauges_pace() {
        let mut usage = gauge_usage();
        for u in usage.as_array_mut().unwrap() {
            u["at"] = json!(NOW);
        }
        usage[0]["windows"][1]["percent"] = json!(80);
        usage[1]["windows"][0]["percent"] = json!(68);
        golden_gauges("hud-gauges-pace", &gauge_snap(&["claude", "codex"], usage));
    }

    /// The same cards at their worst: a long status, a limited 5h, a long
    /// model name, a far reset - the text wraps and elides inside the card.
    #[test]
    fn golden_hud_gauges_long() {
        let usage = json!([{ "provider": "claude", "status": "cached 23:07, ask failed, try again later",
            "windows": [
                { "label": "5h", "percent": 100, "severity": "critical", "limited": true, "resetsAt": NOW + 3_600_000 },
                { "label": "week", "percent": 88, "severity": "warning", "resetsAt": NOW + 900_000_000 },
                { "label": "Fable Unicorn Extra Long Model week", "percent": 63, "severity": "normal", "resetsAt": NOW + 950_000_000 }] }]);
        golden_gauges("hud-gauges-long", &gauge_snap(&["claude"], usage));
    }

    /// Claude's bars at a fall's peak: the health's and the stamina's cyan
    /// fill from the new edge to the top, every used RAM pip cyan.
    #[test]
    fn golden_hud_gauges_drop() {
        let snap = gauge_snap(&["claude"], gauge_usage());
        let mut fx = crate::bars::Fx::default();
        fx.bars = crate::bars::after(&fx.bars, &snap, NOW);
        for b in fx.bars.values_mut() {
            b.at = NOW;
        }
        golden_gauges_fx("hud-gauges-drop", &snap, &fx);
    }

    /// Claude's EXP line's reset reached `t` ms ago: its badge's level-up
    /// (bars::level_at), Codex's at rest.
    fn golden_levelup(name: &str, t: i64) {
        let snap = gauge_snap(&["claude", "codex"], gauge_usage());
        let mut fx = crate::bars::Fx::default();
        fx.levels.insert(
            "claude".into(),
            crate::bars::Level {
                to: None,
                at: NOW - t,
            },
        );
        golden_gauges_fx(name, &snap, &fx);
    }

    /// The level-up's white chevron risen in, the letters gone.
    #[test]
    fn golden_hud_gauges_levelup_chevron() {
        golden_levelup("hud-gauges-levelup-chevron", 500);
    }

    /// The level-up's flood: the badge cyan, glowing, its letters dark.
    #[test]
    fn golden_hud_gauges_levelup_flood() {
        golden_levelup("hud-gauges-levelup-flood", 3000);
    }

    /// A level-up asks for frames while it plays; at rest the gauges ask
    /// for one at the EXP line's reset, to play the next.
    #[test]
    fn a_level_up_wakes_the_gauges_while_it_plays() {
        // the 5h's reset 2 h and 30 s off
        let snap = gauge_snap(
            &["claude"],
            json!([{ "provider": "claude", "windows": [
                { "label": "5h", "percent": 30, "resetsAt": NOW + 7_230_000 }] }]),
        );
        let at = |t: i64| {
            let mut fx = crate::bars::Fx::default();
            fx.levels.insert(
                "claude".into(),
                crate::bars::Level {
                    to: None,
                    at: NOW - t,
                },
            );
            gauges_fx(&snap, &Fixed, &fx).wake
        };
        assert_eq!(at(100), Some(NOW + step_at(1)));
        // at rest: the 5h's reset
        assert_eq!(at(crate::bars::LEVEL_END), Some(NOW + 7_230_000));
    }

    /// The status boxes right of the bars: memory at 92% (red text, its
    /// ring nearly round) and a reload ask a third of the way through its
    /// 30 s (10 s gone, 20 left).
    #[test]
    fn golden_hud_gauges_status() {
        let mut snap = gauge_snap(&["claude"], gauge_usage());
        snap["header"]["memoryPct"] = json!(92);
        snap["header"]["reload"] =
            json!([{ "pid": 1, "id": "r", "window": "w", "seenAt": NOW - 10_000 }]);
        golden_gauges("hud-gauges-status", &snap);
    }

    /// No bars at all, the boxes from the window's left: memory at 60% with
    /// a leak (LEAK over a 60% ring, the icon red), a reload ask 10 s in,
    /// and the red `!` box of an error, its ring whole.
    #[test]
    fn golden_hud_gauges_leak_error() {
        let snap = json!({ "schema": 1, "at": NOW, "rows": [], "header": { "memoryPct": 60,
            "notes": [{ "kind": "leak", "tone": "warn", "text": "chrome grew 3 GB in 12 min" },
                { "kind": "x", "tone": "error", "text": "boom" }],
            "reload": [{ "pid": 1, "id": "r", "window": "w", "seenAt": NOW - 10_000 }] } });
        golden_gauges("hud-gauges-leak-error", &snap);
    }

    /// The folder groups stand by their most urgent chat (a tie to the one
    /// seen first) with a chat's rows in the snapshot's order, Recent lines
    /// left out; the folders of windows with no chat follow, each once, and
    /// a path's case, slashes and a trailing one make one folder.
    #[test]
    fn folder_groups_stand_by_urgency_then_windows_with_no_chat() {
        let snap = json!({ "rows": [
            { "key": "a1", "cwd": "C:\\Work\\Alpha", "project": "alpha", "status": "idle" },
            { "key": "b1", "cwd": "c:/work/beta/", "project": "beta", "status": "idle" },
            { "key": "a2", "cwd": "c:/work/alpha", "project": "alpha", "status": "waiting" },
            { "key": "r1", "kind": "recent", "cwd": "c:/work/gamma", "project": "gamma" },
            { "key": "p1", "project": "Loose", "status": "idle" },
        ], "ui": { "windows": [
            { "window": "w1", "cwd": "C:\\Work\\Beta" },
            { "window": "w2", "cwd": "c:/work/delta" },
            { "window": "w3", "cwd": "C:/Work/Delta/" },
            { "window": "w4", "cwd": "" },
        ] } });
        let g = folder_groups(&snap);
        let keys: Vec<&str> = g.iter().map(|g| g.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "c:/work/alpha",
                "c:/work/beta",
                "loose",
                "c:/work/delta",
                ""
            ]
        );
        let ids = |g: &FolderGroup| -> Vec<String> { g.rows.iter().map(|r| s(r, "key")).collect() };
        assert_eq!(ids(&g[0]), ["a1", "a2"]);
        assert_eq!(ids(&g[1]), ["b1"]);
        // the first row's cwd, its case kept; none for a project-only group
        assert_eq!(g[0].cwd, "C:\\Work\\Alpha");
        assert_eq!(g[2].cwd, "");
        // a window's folder: its name in capitals, the folder as it has it
        assert_eq!(
            (g[3].name.as_str(), g[3].cwd.as_str()),
            ("DELTA", "c:/work/delta")
        );
        assert!(g[3].rows.is_empty());
        assert_eq!(g[0].name, "ALPHA");
        assert_eq!(g[4].name, "w4".to_uppercase());
        assert!(folder_groups(&json!({ "rows": [] })).is_empty());
    }

    /// Two chats of one tier keep the snapshot's order of their folders.
    #[test]
    fn a_failed_task_stands_before_a_folder_that_waits() {
        let mut snap = json!({ "rows": [
            { "key": "t:7:1", "kind": "task", "status": "cutoff", "exitCode": 3, "project": "B", "cwd": "c:/b" },
            { "key": "s:1", "status": "waiting", "project": "A", "cwd": "c:/a" } ] });
        let names = |snap: &Value| -> Vec<String> {
            folder_groups(snap).into_iter().map(|g| g.name).collect()
        };
        assert_eq!(names(&snap), ["B", "A"]);
        // a cut-off chat is not
        snap["rows"][0]["kind"] = "claude".into();
        assert_eq!(names(&snap), ["A", "B"]);
    }

    #[test]
    fn folder_groups_tie_goes_to_the_first_seen() {
        let snap = json!({ "rows": [
            { "key": "x", "cwd": "c:/x", "status": "idle" },
            { "key": "y", "cwd": "c:/y", "status": "idle" },
            { "key": "z", "cwd": "c:/z", "status": "busy" },
        ] });
        let keys: Vec<String> = folder_groups(&snap).into_iter().map(|g| g.key).collect();
        assert_eq!(keys, ["c:/z", "c:/x", "c:/y"]);
    }

    /// A folder's new-chat key is the same on every run and for every
    /// spelling of the folder, and is a row key the collector takes
    /// (`[0-9A-Za-z_.:-]`, `new:` and twelve hex digits).
    #[test]
    fn new_key_is_stable_and_a_row_key() {
        let k = new_key(&folder_key("C:\\Work\\Alpha\\"));
        assert_eq!(k, new_key("c:/work/alpha"));
        assert_ne!(k, new_key("c:/work/beta"));
        assert_eq!(k.len(), 16);
        assert!(k.starts_with("new:"));
        assert!(
            k[4..]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        // FNV-1a 64 of "c:/work/alpha" (0x84ce56dd2b054c43), low 48 bits: fixed, so a key never moves between builds
        assert_eq!(k, "new:56dd2b054c43");
    }

    #[test]
    fn a_pull_ground_is_its_grey_and_a_plus_that_a_refusal_dims() {
        let ink = |d: &Draw| d.prims.iter().filter(|p| p.fill == col(BIN_INK)).count();
        let dim = |d: &Draw| {
            d.prims
                .iter()
                .filter(|p| p.fill == col(alpha(BIN_INK, LOCKED)))
                .count()
        };
        // the grey, then a "+" of two black bars at its middle
        let mut d = Draw::new(1.0);
        pull_ground(&mut d, [10.0, 20.0, 100.0, 40.0], 0xFFD0D0D0, false, true);
        assert_eq!(d.prims.len(), 3);
        assert_eq!(d.prims[0].fill, col(0xFFD0D0D0));
        assert_eq!((d.prims[0].x, d.prims[0].y), (10.0, 20.0));
        assert_eq!(ink(&d), 2);
        // refused: the same mark, locked
        let mut d = Draw::new(1.0);
        pull_ground(&mut d, [10.0, 20.0, 100.0, 40.0], 0xFFD0D0D0, true, true);
        assert_eq!((ink(&d), dim(&d)), (0, 2));
        // the caller's own mark (the open wheel): the grey alone
        let mut d = Draw::new(1.0);
        pull_ground(&mut d, [10.0, 20.0, 100.0, 40.0], 0xFFD0D0D0, false, false);
        assert_eq!(d.prims.len(), 1);
        // no slot, nothing
        let mut d = Draw::new(1.0);
        pull_ground(&mut d, [10.0, 20.0, 100.0, 0.0], 0xFFD0D0D0, false, true);
        assert!(d.prims.is_empty());
    }
}
