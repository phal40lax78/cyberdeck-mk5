// The banners a quest brings and leaves: the game's "new job", "job
// complete" and "job failed", from the user's captures of them, read at 30 fps (hud::step).
// They share a window at the work area's left edge (app.rs DONE): the later
// of the two takes it. Their units are the captures' 1080p pixels, so their
// parts stand where the game's do. The two are one choreography; the done
// banner's shard is larger, its text green and set right of it, and its
// badge is a green shield of its own (below the NEW QUEST notes).
//
// NEW QUEST, in frames from the row's arrival: the label and the title flash one
// frame; a caller's header types out in red behind a red block, a column of
// numbers and a red box beside it; a data shard's empty shell comes in
// faint, then its pieces fly in from the left and seat - the label plate,
// the disc with a trail, its hub, then the face, large, landing
// see-through; a plus pops in large with a glowing cross and an outlined
// shield closes round it; the label types out behind a yellow block; the
// title comes in whole, dims four frames, then holds. It leaves the other
// way: the title flickers out, a yellow block eats the label from its end,
// the shield fades as an outline, a red bar eats the header back, the shard
// dims last. With Windows' animations off it is the held banner, then gone.
// The capture's TRACK JOB prompt is left out: the window is click-through.
//
// QUEST COMPLETE, from a quest's deletion: the same to the shard seated;
// then no plus but a solid green shield, popping in large and settling,
// that opens to an outline round an inset as a glow square behind it fades;
// the label types out behind a green block. It leaves its own way: the
// shield loses its inset a frame, the title flickers out, the label and the
// shield fade to ghosts, the label is cut, a green block takes its start,
// the red bar eats the header, the shard dims, the red box lingers.
//
// QUEST FAILED, from a quest's archiving: the game's "job failed", from a
// third capture. NEW QUEST's parts, where they stand and when, all in red;
// a cross pops in large three frames later than the plus, shrinks small,
// and the shield closes round it with no glowing cross; its label types in
// its own steps; it holds less long.

use crate::art::Shape;
use crate::card;
use crate::hud::{self, alpha};
use crate::model;
use crate::scene::{self, Draw, Font, Measure, Prim};

/// Which banner: a quest come, one done, or one archived (failed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    New,
    Done,
    Failed,
}

/// What differs between the two banners: where their parts stand, how
/// their text is set and inked, and when they leave.
struct Look {
    label: &'static str,
    /// the shard's inks, and whether its badge's mark is a cross (else a
    /// plus)
    shard_ink: Shard,
    cross: bool,
    /// the label's letters in the capture ("NEW JOB", "JOB COMPLETE"):
    /// its typing and its blocks are timed in these, scaled to ours
    ref_letters: f64,
    shard: [(f64, f64); 4],
    badge_x: f64,
    label_x: f64,
    label_y: f64,
    title_x: f64,
    title_y: f64,
    title_size: f64,
    title_tracking: f64,
    /// the title's lines' width
    title_w: f64,
    line: f64,
    height: f64,
    /// the label's and the badge's ink, the label's block, the title's ink
    ink: u32,
    block: u32,
    title_ink: u32,
    out: i64,
    end: i64,
}

const NEW: Look = Look {
    label: "NEW QUEST",
    shard_ink: GOLD_SHARD,
    cross: false,
    ref_letters: REF_LETTERS,
    shard: SHARD,
    badge_x: BADGE_X,
    label_x: LABEL_X,
    label_y: LABEL_Y,
    title_x: TITLE_X,
    title_y: TITLE_Y,
    title_size: 29.0,
    title_tracking: -0.85,
    title_w: TITLE_W,
    line: LINE,
    height: HEIGHT,
    ink: INK,
    block: BLOCK,
    title_ink: WHITE,
    out: BEGUN_OUT,
    end: BEGUN_END,
};

/// The done capture's parts stand right of the new one's by its larger
/// shard, its title a size up and set tighter.
const DONE: Look = Look {
    label: "QUEST COMPLETE",
    shard_ink: GOLD_SHARD,
    cross: false,
    ref_letters: 12.0,
    shard: [(69.0, 32.0), (110.0, 61.0), (110.0, 153.0), (69.0, 124.0)],
    badge_x: 131.0,
    label_x: 163.0,
    label_y: 47.0,
    title_x: 129.0,
    title_y: 92.0,
    title_size: 33.0,
    title_tracking: 0.0,
    // the capture's title breaks a line sooner than the new one's
    title_w: 560.0,
    line: 45.0,
    height: 180.0,
    ink: GREEN,
    block: GREEN_BLOCK,
    title_ink: GREEN,
    out: DONE_OUT,
    end: DONE_END,
};

/// The failed capture's parts stand where the new one's do; all of it is
/// red, and its shield holds a cross. Its frames are NEW QUEST's, timed in
/// that capture's letters too.
const FAILED: Look = Look {
    label: "QUEST FAILED",
    shard_ink: RED_SHARD,
    cross: true,
    ink: FAIL_INK,
    block: FAIL_BLOCK,
    title_ink: FAIL_TITLE,
    out: FAILED_OUT,
    end: FAILED_END,
    ..NEW
};

fn look(kind: Kind) -> &'static Look {
    match kind {
        Kind::New => &NEW,
        Kind::Done => &DONE,
        Kind::Failed => &FAILED,
    }
}

/// The NEW QUEST label's letters in its capture ("NEW JOB").
const REF_LETTERS: f64 = 7.0;
/// The QUEST COMPLETE ink, its label's block.
const GREEN: u32 = 0xFF7AEEA2;
const GREEN_BLOCK: u32 = 0xFF5FE08C;
/// The QUEST FAILED label's and badge's ink, its block, its title's ink.
const FAIL_INK: u32 = 0xFFEC6A7C;
const FAIL_BLOCK: u32 = 0xFFE04A5C;
const FAIL_TITLE: u32 = 0xFFE86274;
/// The shard's face, its lit plate and disc, its recess, its side, its rim.
const GOLD: u32 = 0xFFD1A43F;
const PALE: u32 = 0xFFD8AD4C;
const DEEP: u32 = 0xFF9C7016;
const SIDE: u32 = 0xFFAE8431;
const RIM: u32 = 0xFFF4DA8E;

/// A shard's inks: its face, its lit plate and disc, its recess, its side,
/// its rim.
struct Shard {
    gold: u32,
    pale: u32,
    deep: u32,
    side: u32,
    rim: u32,
}

const GOLD_SHARD: Shard = Shard {
    gold: GOLD,
    pale: PALE,
    deep: DEEP,
    side: SIDE,
    rim: RIM,
};

/// The failed capture's shard: all of it red.
const RED_SHARD: Shard = Shard {
    gold: 0xFFDC3E4E,
    pale: 0xFFE85566,
    deep: 0xFF8C1826,
    side: 0xFFA82A38,
    rim: 0xFFF59AA4,
};
/// The label's and the badge's ink, and the label's block.
const INK: u32 = 0xFFE6CC7C;
const BLOCK: u32 = 0xFFDEB93E;
const WHITE: u32 = 0xFFFFFFFF;
/// The header's red, and its block's.
const RED: u32 = 0xFFA23A49;
const RED_BAR: u32 = 0xFFDC4560;
const DARK: u32 = 0xFF0A0604;
/// The shield's inside: near black, a little red.
const SHIELD_IN: u32 = 0xFF140200;
const SHADE: u32 = 0xFF00000C;
/// The haze's rings, as the quest-done banner's.
const HAZE: [(f64, f64); 4] = [(3.0, 0.04), (6.0, 0.03), (10.0, 0.018), (13.5, 0.008)];

/// The frame either entrance has settled by; each banner's exit's first
/// frame, and the one it is gone at. Both job-complete captures hold 221
/// frames from the flash (frame 3 here) to the exit. The failed capture
/// flashes at its own frame 73; counted as here, its cross pops at 22-27
/// and its exit starts at 156.
pub const HELD: i64 = 44;
pub const BEGUN_OUT: i64 = 167;
pub const BEGUN_END: i64 = BEGUN_OUT + 15;
pub const DONE_OUT: i64 = 224;
pub const DONE_END: i64 = DONE_OUT + 13;
pub const FAILED_OUT: i64 = 156;
pub const FAILED_END: i64 = FAILED_OUT + 16;

/// How far in from the work area's left the window stands, units, and how
/// far down its work area's height its top is: the capture's parts, less
/// this, are where they stand in the window.
const LEFT: f64 = 8.0;
const TOP: f64 = 0.44;
/// The header: the number column's left and its rows' pitch, the text's
/// left and its letters' top; the red box.
const NUMS_X: f64 = 35.0;
const NUMS_Y: f64 = 12.0;
const NUMS_PITCH: f64 = 5.5;
const HEAD_X: f64 = 60.0;
const HEAD_Y: f64 = 13.0;
const RBOX: [f64; 4] = [32.0, 41.0, 20.0, 21.0];
/// The shard's corners: top left, top right, bottom right, bottom left.
/// Measured column by column, its top and bottom both fall about 0.7 px a
/// pixel across.
/// The held goldens matched to the captures' held frames, ours/capture, px
/// (Quest initiated.mp4, Quest done.mp4, Quest done 2.mp4 and Quest
/// failed.mp4, 1080p).
/// NEW QUEST: title x 132-629 / 132-626 (y 555-575), shard 76-106 x
/// 510-594 / 76-105 x 510-591. QUEST COMPLETE: title 140-625 / 140-626 x
/// 564-587, its second line's end 609 / 608, badge 138-157 both, shard
/// 77-115 x 512-599 / 76-115 x 506-599. The failed capture alone: shard
/// 76-105 x 512-595, badge 129-151, label from 164, title from 130 x
/// 554-575. NEW QUEST's own capture: badge 130-150, label from 164.
const SHARD: [(f64, f64); 4] = [(68.0, 31.0), (99.0, 53.0), (99.0, 124.0), (68.0, 102.0)];
/// The badge's left and top and its size; the label's left and its
/// letters' top; the title's left, its first line's letters' top, the
/// lines' pitch and their width; the window's right margin and height.
const BADGE_X: f64 = 121.0;
const BADGE_Y: f64 = 41.0;
const BADGE: f64 = 22.0;
const LABEL_X: f64 = 153.0;
const LABEL_Y: f64 = 46.0;
const TITLE_X: f64 = 121.0;
const TITLE_Y: f64 = 83.0;
const LINE: f64 = 45.0;
const TITLE_W: f64 = 600.0;
const MARGIN: f64 = 16.0;
const HEIGHT: f64 = 170.0;

/// How many banners there are at most, the one on and those waiting their
/// turn: each holds the next up for 6 to 8 s, so a longer line would tell
/// of news minutes old. Past it the oldest waiting goes.
pub const LINE_UP: usize = 3;

/// A quest just come, done or failed (App.banner): which, its row's key
/// (its header's number), its title, `t` ms since, and `still` with
/// Windows' animations off.
pub struct Banner {
    pub kind: Kind,
    pub key: String,
    pub title: String,
    pub t: i64,
    pub still: bool,
}

/// The banner of `kind` over once `t` ms are.
pub fn over(kind: Kind, t: i64) -> bool {
    t >= hud::step_at(look(kind).end)
}

/// When the banner next changes, ms since it began: every frame of its
/// entrance and its exit, and in the hold the exit's start; held still, its
/// end. None once it is over.
pub fn wake(kind: Kind, t: i64, still: bool) -> Option<i64> {
    let lk = look(kind);
    if over(kind, t) {
        return None;
    }
    if still {
        return Some(hud::step_at(lk.end));
    }
    // the done banner's shield loses its inset two frames before its exit
    let quiet = match kind {
        Kind::New | Kind::Failed => lk.out,
        Kind::Done => lk.out - 2,
    };
    let k = hud::step(t);
    Some(hud::step_at(if (HELD..quiet).contains(&k) {
        quiet
    } else {
        k + 1
    }))
}

/// The window's corner on a work area, screen pixels at `px` a unit: `LEFT`
/// in, its top at 44 % of the work area's height.
pub fn corner(work: model::Rect, px: f64) -> (i32, i32) {
    (
        work.x + (LEFT * px).round() as i32,
        work.y + (TOP * f64::from(work.h)).round() as i32,
    )
}

/// The window's size for `kind`, units.
pub fn size(kind: Kind) -> (f64, f64) {
    let lk = look(kind);
    (lk.title_x + TITLE_W + MARGIN, lk.height)
}

/// A piece of the shard flying in: its offset, units, and for the face its
/// size against its rest's and its strength.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fly {
    dx: f64,
    dy: f64,
    k: f64,
    a: f64,
}

const fn at(dx: f64, dy: f64) -> Option<Fly> {
    Some(Fly {
        dx,
        dy,
        k: 1.0,
        a: 1.0,
    })
}

const SEAT: Option<Fly> = at(0.0, 0.0);

/// The banner's parts at one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Frame {
    /// the number column's rows shown, and its strength
    nums: usize,
    nums_a: f64,
    /// the header's share of its letters shown, and the red block after
    /// them, its share of the letters long; the red box
    typed: f64,
    bar: f64,
    rbox: bool,
    /// the shard's empty shell; its pieces, None unseen; the disc's trail;
    /// the whole shard's strength
    shell: f64,
    plate: Option<Fly>,
    disc: Option<Fly>,
    trail: bool,
    hub: Option<Fly>,
    face: Option<Fly>,
    shard: f64,
    /// the plus's strength and size against its rest's; the shield's
    /// strength and whether it is only its outline; the glowing cross
    plus: f64,
    plus_k: f64,
    shield: f64,
    halo: f64,
    /// the done banner's shield: its strength and size against its rest's,
    /// whether it is an outline round an inset (else solid), the inset's
    /// strength, and the glow square behind it
    badge: f64,
    badge_k: f64,
    inset: bool,
    fill: f64,
    glow: f64,
    /// the label's strength and its letters shown, in the capture's
    /// letters; its block from and to, in the capture's letters
    label: f64,
    letters: f64,
    block: Option<(f64, f64, f64)>,
    title: f64,
}

/// The banner of `kind` at frame `k`; held still, the hold's.
fn frame(kind: Kind, k: i64, still: bool) -> Frame {
    match kind {
        Kind::New => frame_new(k, still),
        Kind::Done => frame_done(k, still),
        Kind::Failed => frame_failed(k, still),
    }
}

/// QUEST FAILED at frame `k`: NEW QUEST's, but its cross pops later than
/// the plus would, small before the shield closes, with no glowing cross
/// behind; its label types in its own steps; its hold is shorter.
fn frame_failed(k: i64, still: bool) -> Frame {
    if still {
        return frame_new(k, true);
    }
    if k >= FAILED_OUT {
        return frame_new(BEGUN_OUT + (k - FAILED_OUT), false);
    }
    let f = Frame {
        halo: 0.0,
        ..frame_new(k.min(HELD), false)
    };
    match k {
        18..=27 => {
            let (plus, plus_k) = match k {
                22 | 23 => (1.0, 1.9),
                24 => (1.0, 1.3),
                25..=27 => (1.0, 0.6),
                _ => (0.0, 0.0),
            };
            Frame {
                plus,
                plus_k,
                shield: 0.0,
                ..f
            }
        }
        28..=35 => {
            let i = (k - 28) as usize;
            // the capture's "JOB FAILED" in NEW QUEST's seven letters
            let r = REF_LETTERS / 10.0;
            Frame {
                letters: [1.0, 2.0, 3.0, 6.0, 9.0, 10.0, 10.0, 10.0][i] * r,
                block: [
                    None,
                    None,
                    Some((0.0, 3.0)),
                    Some((0.0, 3.0)),
                    Some((4.0, 8.0)),
                    Some((7.0, 10.0)),
                    Some((10.5, 13.0)),
                    None,
                ][i]
                    .map(|(a, b)| (a * r, b * r, 0.85)),
                ..f
            }
        }
        _ => f,
    }
}

/// A NEW QUEST frame without its plus and its shield, for the done banner.
fn bare(f: Frame) -> Frame {
    Frame {
        plus: 0.0,
        plus_k: 0.0,
        shield: 0.0,
        halo: 0.0,
        ..f
    }
}

/// QUEST COMPLETE at frame `k`: NEW QUEST's to the shard seated, then its
/// own shield, label and exit.
fn frame_done(k: i64, still: bool) -> Frame {
    let n = DONE.ref_letters;
    let held = Frame {
        badge: 1.0,
        badge_k: 1.0,
        inset: true,
        fill: 1.0,
        letters: n,
        ..bare(frame_new(HELD, false))
    };
    if still {
        return held;
    }
    let glow = match k {
        27..=34 => 0.5,
        35 => 0.4,
        36 => 0.3,
        37 => 0.2,
        38 => 0.1,
        _ => 0.0,
    };
    let set = Frame { glow, ..held };
    let quiet = Frame {
        label: 0.0,
        letters: 0.0,
        title: 0.0,
        ..set
    };
    let none = Frame::default();
    match k {
        3 => Frame {
            letters: n,
            ..frame_new(3, false)
        },
        ..=20 => bare(frame_new(k, false)),
        21..=26 => {
            let i = (k - 21) as usize;
            let (badge, badge_k) = [
                (0.6, 1.6),
                (1.0, 1.6),
                (1.0, 1.2),
                (1.0, 0.95),
                (1.0, 1.0),
                (1.0, 1.0),
            ][i];
            Frame {
                badge,
                badge_k,
                ..bare(frame_new(k, false))
            }
        }
        27 => quiet,
        28..=35 => {
            let i = (k - 28) as usize;
            Frame {
                label: 1.0,
                letters: [1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 12.0, 12.0][i],
                block: [
                    None,
                    None,
                    Some((0.0, 3.0, 0.85)),
                    Some((3.0, 5.0, 0.85)),
                    Some((5.0, 8.0, 0.85)),
                    Some((10.0, 12.5, 0.85)),
                    Some((12.0, 14.0, 0.85)),
                    None,
                ][i],
                ..quiet
            }
        }
        36 => quiet,
        37 | 38 => Frame {
            label: 0.5,
            letters: n,
            ..quiet
        },
        40..=43 => Frame { title: 0.55, ..set },
        _ if k < DONE_OUT - 2 => set,
        _ if k == DONE_OUT - 2 => Frame { fill: 0.0, ..held },
        _ if k < DONE_OUT => held,
        _ => {
            // the label, the shield, then the header and the shard go
            let out = Frame {
                label: 0.0,
                title: 0.0,
                badge: 0.0,
                ..held
            };
            match k - DONE_OUT {
                0 => Frame { title: 0.6, ..held },
                1 => held,
                2 => Frame {
                    label: 0.3,
                    badge: 0.3,
                    fill: 0.3,
                    ..out
                },
                3 => Frame {
                    label: 0.35,
                    badge: 0.3,
                    fill: 0.0,
                    bar: 0.1,
                    ..out
                },
                4 => Frame {
                    label: 0.55,
                    letters: 7.0,
                    typed: 0.85,
                    bar: 0.25,
                    ..out
                },
                5 => Frame {
                    block: Some((0.0, 2.0, 1.0)),
                    typed: 0.55,
                    bar: 0.25,
                    ..out
                },
                j @ 6..=10 => {
                    let i = (j - 6) as usize;
                    Frame {
                        typed: [0.35, 0.2, 0.1, 0.05, 0.03][i],
                        bar: [0.25, 0.25, 0.2, 0.1, 0.05][i],
                        nums_a: [1.0, 1.0, 0.0, 0.3, 0.0][i],
                        shard: [1.0, 1.0, 0.5, 0.3, 0.0][i],
                        ..out
                    }
                }
                11 | 12 => Frame { rbox: true, ..none },
                _ => none,
            }
        }
    }
}

/// NEW QUEST at frame `k`; held still, the hold's.
fn frame_new(k: i64, still: bool) -> Frame {
    let header = Frame {
        nums: 4,
        nums_a: 1.0,
        typed: 1.0,
        rbox: true,
        ..Frame::default()
    };
    let shard = Frame {
        plate: SEAT,
        disc: SEAT,
        hub: SEAT,
        face: SEAT,
        shard: 1.0,
        ..header
    };
    let badge = Frame {
        plus: 1.0,
        plus_k: 1.0,
        shield: 1.0,
        ..shard
    };
    let held = Frame {
        label: 0.95,
        letters: REF_LETTERS,
        title: 1.0,
        ..badge
    };
    if still {
        return held;
    }
    let none = Frame::default();
    if k < 0 {
        return none;
    }
    match k {
        0..=2 => none,
        3 => Frame {
            label: 0.85,
            letters: REF_LETTERS,
            title: 0.85,
            ..none
        },
        4..=8 => {
            let i = (k - 4) as usize;
            Frame {
                nums: [1, 2, 3, 4, 4][i],
                nums_a: 1.0,
                typed: [0.0, 0.0, 0.0, 0.1, 0.2][i],
                bar: [0.0, 0.0, 0.25, 0.25, 0.25][i],
                ..none
            }
        }
        9..=12 => {
            let i = (k - 9) as usize;
            Frame {
                typed: [0.3, 0.45, 0.6, 0.7][i],
                bar: 0.25,
                shell: 0.55,
                shard: 1.0,
                ..header
            }
        }
        13..=21 => {
            let i = (k - 13) as usize;
            let plate = [
                at(-20.0, 10.0),
                at(-13.0, 7.0),
                at(-10.0, 5.0),
                at(-7.0, 3.0),
                at(-3.0, 1.0),
                SEAT,
                SEAT,
                SEAT,
                SEAT,
            ][i];
            let disc = [
                None,
                None,
                None,
                at(-22.0, 10.0),
                at(-12.0, 5.0),
                SEAT,
                SEAT,
                SEAT,
                SEAT,
            ][i];
            let hub = [
                None,
                None,
                None,
                None,
                None,
                at(-25.0, 9.0),
                at(-16.0, 9.0),
                SEAT,
                SEAT,
            ][i];
            let face = match k {
                19 => Some(Fly {
                    dx: -34.0,
                    dy: 14.0,
                    k: 1.1,
                    a: 1.0,
                }),
                20 => Some(Fly {
                    dx: -22.0,
                    dy: 8.0,
                    k: 1.05,
                    a: 1.0,
                }),
                21 => Some(Fly {
                    dx: -8.0,
                    dy: 1.0,
                    k: 1.0,
                    a: 0.55,
                }),
                _ => None,
            };
            let (plus, plus_k, halo) = match k {
                18 => (0.35, 1.9, 0.0),
                19 => (1.0, 1.9, 1.0),
                20 => (1.0, 1.4, 0.8),
                21 => (1.0, 1.15, 0.6),
                _ => (0.0, 0.0, 0.0),
            };
            Frame {
                shell: 0.7,
                plate,
                disc,
                trail: k == 16 || k == 17,
                hub,
                face,
                shard: 1.0,
                plus,
                plus_k,
                halo,
                ..header
            }
        }
        22..=27 => {
            let i = (k - 22) as usize;
            Frame {
                shield: [0.0, 0.0, 0.5, 0.8, 1.0, 1.0][i],
                halo: [0.6, 0.6, 0.6, 0.5, 0.4, 0.25][i],
                ..badge
            }
        }
        28..=35 => {
            let i = (k - 28) as usize;
            Frame {
                label: 1.0,
                letters: [1.0, 2.0, 3.0, 5.0, 7.0, 7.0, 7.0, 7.0][i],
                block: [
                    None,
                    None,
                    Some((0.0, 3.0, 0.85)),
                    Some((0.0, 3.0, 0.85)),
                    Some((2.0, 5.0, 0.85)),
                    Some((6.0, 9.0, 0.85)),
                    Some((9.5, 11.5, 0.85)),
                    None,
                ][i],
                ..badge
            }
        }
        36 => Frame {
            label: 0.45,
            letters: REF_LETTERS,
            ..badge
        },
        37 | 38 => Frame { title: 0.0, ..held },
        40..=43 => Frame {
            title: 0.55,
            ..held
        },
        _ if k < BEGUN_OUT => held,
        _ => match k - BEGUN_OUT {
            0 | 2 => Frame { title: 0.6, ..held },
            1 => held,
            3 => Frame {
                label: 0.55,
                block: Some((10.5, 12.0, 0.4)),
                title: 0.0,
                ..held
            },
            4 => Frame {
                label: 0.8,
                block: Some((8.0, 10.5, 0.8)),
                title: 0.0,
                ..held
            },
            5 => Frame {
                label: 0.8,
                letters: 5.0,
                block: Some((5.0, 7.5, 0.9)),
                title: 0.0,
                ..held
            },
            6 => Frame {
                label: 0.8,
                letters: 1.0,
                block: Some((1.0, 3.0, 0.85)),
                title: 0.0,
                ..held
            },
            j @ 7..=14 => {
                let i = (j - 7) as usize;
                let fade = [0.4, 0.3, 0.15, 0.0, 0.0, 0.0, 0.0, 0.0][i];
                Frame {
                    plus: if i < 2 { fade } else { 0.0 },
                    shield: fade,
                    typed: [1.0, 1.0, 0.8, 0.6, 0.45, 0.3, 0.2, 0.1][i],
                    bar: [0.0, 0.05, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25][i],
                    nums_a: [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.3, 0.0][i],
                    rbox: i != 4 && i != 5 && i != 6,
                    shard: if i == 7 { 0.6 } else { 1.0 },
                    label: 0.0,
                    title: 0.0,
                    ..held
                }
            }
            _ => none,
        },
    }
}

/// The capture's shard seen turned: a quad, its flat (u, v) - each 0 to 1 -
/// taken across it from its corners.
#[derive(Clone, Copy)]
struct Quad([(f64, f64); 4]);

/// The shard's flat size, units: its pieces are drawn true in it, then the
/// quad takes them.
const FLAT: (f64, f64) = (28.0, 64.0);
/// The face's share of the shard's width; its side the rest.
const FACE_U: f64 = 0.89;

impl Quad {
    fn at(&self, u: f64, v: f64) -> (f64, f64) {
        let [a, b, c, d] = self.0;
        let top = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
        let bot = (d.0 + (c.0 - d.0) * u, d.1 + (c.1 - d.1) * u);
        (top.0 + (bot.0 - top.0) * v, top.1 + (bot.1 - top.1) * v)
    }

    /// The flat points `pts` (units of FLAT) on the quad.
    fn poly(&self, pts: &[(f64, f64)]) -> Shape {
        let on: Vec<(f64, f64)> = pts
            .iter()
            .map(|&(x, y)| self.at(x / FLAT.0, y / FLAT.1))
            .collect();
        Shape::poly(&on)
    }

    /// Moved by `f`'s offset and grown by its size about the middle.
    fn flown(&self, f: &Fly) -> Quad {
        let (cx, cy) = self.at(0.5, 0.5);
        Quad(
            self.0
                .map(|(x, y)| (cx + (x - cx) * f.k + f.dx, cy + (y - cy) * f.k + f.dy)),
        )
    }
}

/// A circle about (x, y), `r` across, flat units.
fn circle(x: f64, y: f64, r: f64) -> Vec<(f64, f64)> {
    (0..36)
        .map(|i| {
            let a = f64::from(i) * 10.0_f64.to_radians();
            (x + r * a.cos(), y + r * a.sin())
        })
        .collect()
}

/// The cuts at the shard's top left and bottom right corners, flat units
/// across and down: the captures' silhouettes have them.
const CUT_TL: (f64, f64) = (5.0, 5.0);
const CUT_BR: (f64, f64) = (5.0, 4.0);

/// The whole shard, its side with it, its corners cut.
fn body() -> Vec<(f64, f64)> {
    let (w, h) = FLAT;
    vec![
        (CUT_TL.0, 0.0),
        (w, 0.0),
        (w, h - CUT_BR.1),
        (w - CUT_BR.0, h),
        (0.0, h),
        (0.0, CUT_TL.1),
    ]
}

/// The shard's face: the body left of its side, the bottom right cut
/// where the body's cut crosses it.
fn face() -> Vec<(f64, f64)> {
    let (w, h) = FLAT;
    // the body's cut at the face's right edge
    let y = h - CUT_BR.1 + CUT_BR.1 * (w - FACE_W) / CUT_BR.0;
    vec![
        (CUT_TL.0, 0.0),
        (FACE_W, 0.0),
        (FACE_W, y.min(h)),
        (w - CUT_BR.0, h),
        (0.0, h),
        (0.0, CUT_TL.1),
    ]
}

/// The rectangle from (x0, y0) to (x1, y1), flat units.
fn flat_rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(f64, f64)> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

const FACE_W: f64 = FLAT.0 * FACE_U;
/// The disc's middle and radius, flat units; its ring's and its hub's.
const DISC: (f64, f64, f64) = (11.7, 40.0, 11.0);
const DISC_RING: f64 = 4.2;
const HUB_HOLE: f64 = 2.8;
const HUB: f64 = 1.5;

/// The label plate: the shard's top, inset, its bottom stepping down to a
/// tab at its right that lies over the disc.
fn plate() -> Vec<(f64, f64)> {
    let (l, t, r) = (2.5, 2.5, FACE_W - 2.5);
    vec![
        (l, t),
        (r, t),
        (r, 25.6),
        (15.4, 25.6),
        (15.4, 18.5),
        (l, 18.5),
    ]
}

fn path(d: &mut Draw, s: &Shape, fill: u32, stroke: u32, sw: f64) {
    d.add_opt(scene::path(s, fill, stroke, sw, false, false));
}

/// The disc at `q`, its hub hole in it, at strength `a`.
fn draw_disc(d: &mut Draw, q: &Quad, a: f64, ink: &Shard) {
    let (x, y, r) = DISC;
    path(
        d,
        &q.poly(&circle(x, y, r)),
        alpha(ink.pale, a),
        alpha(ink.deep, a),
        1.0,
    );
    path(
        d,
        &q.poly(&circle(x, y, DISC_RING)),
        0,
        alpha(ink.deep, 0.4 * a),
        1.0,
    );
    path(
        d,
        &q.poly(&circle(x, y, HUB_HOLE)),
        alpha(ink.deep, a),
        0,
        0.0,
    );
}

/// The shard at the strengths of `f`: its shell while it is empty, its
/// face and side once seated, its pieces where they fly.
fn draw_shard(d: &mut Draw, f: &Frame, corners: [(f64, f64); 4], ink: &Shard) {
    let q = Quad(corners);
    let s = f.shard;
    let seated = f.face == SEAT;
    if !seated && f.shell > 0.0 {
        let a = f.shell * s;
        path(
            d,
            &q.poly(&body()),
            alpha(DARK, 0.2 * a),
            alpha(ink.gold, 0.6 * a),
            1.0,
        );
        // the shell's side, a line in from its right edge
        path(
            d,
            &q.poly(&[(FACE_W, 0.0), (FACE_W, FLAT.1)]),
            0,
            alpha(ink.rim, 0.3 * a),
            1.0,
        );
    }
    if seated {
        // the side, then the face, its recess under the plate
        path(
            d,
            &q.poly(&body()),
            alpha(ink.side, s),
            alpha(ink.rim, 0.6 * s),
            1.0,
        );
        path(
            d,
            &q.poly(&face()),
            alpha(ink.gold, s),
            alpha(ink.rim, 0.9 * s),
            1.0,
        );
        path(
            d,
            &q.poly(&flat_rect(2.5, 16.0, FACE_W - 2.5, FLAT.1 - 2.5)),
            alpha(ink.deep, 0.25 * s),
            0,
            0.0,
        );
    }
    if let Some(fd) = f.disc {
        if f.trail {
            let t = Fly {
                dx: fd.dx * 1.6,
                dy: fd.dy * 1.4,
                ..fd
            };
            draw_disc(d, &q.flown(&t), 0.3 * s, ink);
        }
        draw_disc(d, &q.flown(&fd), s, ink);
    }
    if let Some(fh) = f.hub {
        let (x, y, _) = DISC;
        path(
            d,
            &q.flown(&fh).poly(&circle(x, y, HUB)),
            alpha(ink.pale, s),
            0,
            0.0,
        );
    }
    if let Some(fp) = f.plate {
        path(
            d,
            &q.flown(&fp).poly(&plate()),
            alpha(ink.pale, s),
            alpha(ink.rim, 0.8 * s),
            1.0,
        );
    }
    // the face flying in over the rest, see-through as it lands
    if let Some(ff) = f.face.filter(|_| !seated) {
        path(
            d,
            &q.flown(&ff).poly(&face()),
            alpha(ink.gold, ff.a * s),
            alpha(ink.rim, ff.a * s),
            1.0,
        );
    }
}

/// The quest banners' shard at rest, all red as the failed one's, on
/// `corners` (its flat top left, top right, bottom right, bottom left):
/// the ask dialog's picture (card::save_disk).
pub(crate) fn red_shard(d: &mut Draw, corners: [(f64, f64); 4]) {
    draw_shard(d, &frame_new(HELD, true), corners, &RED_SHARD);
}

/// The badge's shield at (x, y), `size` across: a square, its bottom left
/// corner cut.
fn shield(x: f64, y: f64, size: f64) -> Shape {
    let k = size / BADGE;
    let p = |px: f64, py: f64| (x + px * k, y + py * k);
    Shape::poly(&[
        p(0.0, 0.0),
        p(22.0, 0.0),
        p(22.0, 22.0),
        p(6.5, 22.0),
        p(0.0, 15.5),
    ])
}

/// A plus about (x, y): its arms `len` from end to end, `w` thick.
fn plus(d: &mut Draw, x: f64, y: f64, len: f64, w: f64, fill: u32) {
    d.add(scene::rect(
        x - len / 2.0,
        y - w / 2.0,
        len,
        w,
        0.0,
        fill,
        0,
        0.0,
    ));
    d.add(scene::rect(
        x - w / 2.0,
        y - len / 2.0,
        w,
        len,
        0.0,
        fill,
        0,
        0.0,
    ));
}

fn font_title(lk: &Look, face: &'static str) -> Font {
    Font::new(lk.title_size)
        .weight(350)
        .face(face)
        .tracking(lk.title_tracking)
}

/// A cross about (x, y): its arms `len` from end to end across, `w` thick.
fn cross(d: &mut Draw, x: f64, y: f64, len: f64, w: f64, fill: u32) {
    let (h, t) = (len / 2.0, w / std::f64::consts::SQRT_2);
    for s in [1.0, -1.0] {
        // a bar from top left to bottom right, or mirrored
        let bar = [
            (x - s * h, y - h + t),
            (x - s * (h - t), y - h),
            (x + s * h, y + h - t),
            (x + s * (h - t), y + h),
        ];
        path(
            d,
            &Shape::poly(&[bar[0], bar[1], bar[2], bar[3]]),
            fill,
            0,
            0.0,
        );
    }
}

fn font_label(face: &'static str) -> Font {
    Font::new(20.0).weight(400).face(face).tracking(-1.0)
}

fn font_head(face: &'static str) -> Font {
    Font::new(9.0).weight(600).face(face).tracking(1.8)
}

fn font_nums(face: &'static str) -> Font {
    Font::new(5.0).weight(400).face(face)
}

/// The width of `s` in `f`.
fn width(m: &dyn Measure, s: &str, f: Font) -> f64 {
    m.size(s, f, None, 0).0
}

/// How far a text's box stands above its capitals' top, units, in `f`: the
/// face's own ascent less its capitals, as Bahnschrift sets them.
fn cap_drop(f: Font) -> f64 {
    0.27 * f.size
}

/// A text of the banner's: a haze of faint copies behind in `tint`, a dark
/// ring under the ink, then the ink.
#[allow(clippy::too_many_arguments)]
fn text(
    d: &mut Draw,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    s: &str,
    ink: u32,
    tint: u32,
    glow: f64,
    f: Font,
) {
    let haze = hud::Haze {
        tint,
        glow,
        shade: alpha(SHADE, 0.8 * f64::from(ink >> 24) / 255.0),
        under: &hud::RING,
        reach: &HAZE,
    };
    hud::haze_text(d, x, y, w, h, s, ink, &haze, f, 0);
}

/// The header's number for `key`: three of an address's numbers, the same
/// for the same chat, and the four numbers of its column.
fn address(key: &str) -> (String, [String; 4]) {
    // FNV-1a: the same key, the same number, on every run
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let addr = format!("{}.{}.{}", 1 + h % 254, (h >> 8) % 256, (h >> 16) % 256);
    let col = [24, 32, 40, 48].map(|s| format!("{:06}", (h >> s) % 1_000_000));
    (addr, col)
}

/// The first `share` of `s`'s letters, rounded.
fn first(s: &str, share: f64) -> String {
    let n = s.chars().count();
    let k = ((n as f64 * share).round() as usize).min(n);
    s.chars().take(k).collect()
}

/// `text` cut into lines no wider than `w`, broken after a space; a word
/// wider than a line is broken by its letters.
pub(crate) fn wrap(m: &dyn Measure, text: &str, f: Font, w: f64) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let cur = lines.last().cloned().unwrap_or_default();
        let joined = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if width(m, &joined, f) <= w {
            *lines.last_mut().expect("a line") = joined;
        } else {
            if !cur.is_empty() {
                lines.push(String::new());
            }
            for ch in word.chars() {
                let at = lines.last().cloned().unwrap_or_default();
                let next = format!("{at}{ch}");
                if !at.is_empty() && width(m, &next, f) > w {
                    lines.push(ch.to_string());
                } else {
                    *lines.last_mut().expect("a line") = next;
                }
            }
        }
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// The title in capitals, two lines at most, the second cut with an
/// ellipsis.
fn lines_of(m: &dyn Measure, lk: &Look, face: &'static str, title: &str) -> Vec<String> {
    let f = font_title(lk, face);
    let lines = wrap(m, &title.to_uppercase(), f, lk.title_w);
    card::two_lines(m, lines, f, lk.title_w)
}

/// The banner of `bg` in a window of `size(bg.kind)`, its prims at `scale`
/// pixels a unit.
pub fn draw(d: &mut Draw, m: &dyn Measure, face: &'static str, bg: &Banner, scale: f64) {
    let lk = look(bg.kind);
    let f = frame(bg.kind, hud::step(bg.t), bg.still);
    let dev = |v: f64| hud::dev(v, scale);
    let (addr, col) = address(&bg.key);
    // the header: its number column, its red box, its text and block
    if f.nums > 0 && f.nums_a > 0.0 {
        let nf = font_nums(face);
        let nh = m.size("0", nf, None, 0).1;
        for (i, n) in col.iter().take(f.nums).enumerate() {
            d.add(scene::text(
                NUMS_X,
                dev(NUMS_Y + i as f64 * NUMS_PITCH - cap_drop(nf)),
                40.0,
                nh,
                n,
                alpha(RED, f.nums_a),
                nf,
                false,
                0,
                0,
            ));
        }
    }
    if f.rbox {
        let [x, y, w, h] = RBOX;
        d.add(scene::rect(x, y, w, h, 0.0, 0, alpha(RED, 0.9), 1.5));
        // its three rows of small glyphs
        let gf = font_nums(face);
        let gh = m.size("0", gf, None, 0).1;
        for (i, g) in ["ØOO", "ØOO", "TNNNN"].iter().enumerate() {
            d.add(scene::text(
                x + 4.0,
                dev(y + 4.0 + 4.6 * i as f64 - cap_drop(gf)),
                w - 6.0,
                gh,
                g,
                alpha(RED, 0.8),
                gf,
                false,
                0,
                0,
            ));
        }
    }
    let head = format!("CONNECTION {addr}");
    let hf = font_head(face);
    let hh = m.size("AG", hf, None, 0).1;
    let hy = dev(HEAD_Y - cap_drop(hf));
    if f.typed > 0.0 {
        let shown = first(&head, f.typed);
        d.add(scene::text(
            HEAD_X, hy, TITLE_W, hh, &shown, RED, hf, false, 0, 0,
        ));
    }
    if f.bar > 0.0 {
        let from = width(m, &first(&head, f.typed), hf);
        // a quarter of the header long, cut short at its end
        let w = width(m, &head, hf) * f.bar.min(1.0 - f.typed + 0.05).max(0.04);
        d.add(scene::rect(
            HEAD_X + from,
            HEAD_Y - 0.5,
            w,
            7.0,
            0.0,
            RED_BAR,
            0,
            0.0,
        ));
    }
    draw_shard(d, &f, lk.shard, &lk.shard_ink);
    // the badge: the glowing cross, the plus, the shield round it
    let mid = (lk.badge_x + BADGE / 2.0, BADGE_Y + BADGE / 2.0);
    if f.halo > 0.0 {
        // a soft smear, wider than tall, and the cross in it
        let (w, h) = (46.0, 10.0);
        d.add(scene::rect(
            mid.0 - w / 2.0,
            mid.1 - h / 2.0,
            w,
            h,
            h / 2.0,
            alpha(GOLD, 0.14 * f.halo),
            0,
            0.0,
        ));
        plus(d, mid.0, mid.1, 30.0, 7.0, alpha(GOLD, 0.22 * f.halo));
    }
    // the shield under the plus: its dark inside would hide it
    if f.shield > 0.0 {
        let sh = shield(lk.badge_x, BADGE_Y, BADGE);
        // its inside fades faster than its edge, as the capture's
        let inside = alpha(SHIELD_IN, 0.9 * f.shield * f.shield);
        path(d, &sh, inside, alpha(lk.ink, f.shield), 1.3);
    }
    if f.plus > 0.0 && lk.cross {
        cross(
            d,
            mid.0,
            mid.1,
            12.0 * f.plus_k,
            2.6 * f.plus_k.max(1.0),
            alpha(lk.ink, f.plus),
        );
    } else if f.plus > 0.0 {
        plus(
            d,
            mid.0,
            mid.1,
            13.0 * f.plus_k,
            // the arms grow longer than they thicken
            3.6 * (1.0 + 0.45 * (f.plus_k - 1.0)),
            alpha(lk.ink, f.plus),
        );
    }
    // the done banner's shield: its glow square, then solid, or an outline
    // round an inset
    if f.glow > 0.0 {
        let s = 1.7 * BADGE;
        let sh = shield(mid.0 - s / 2.0, mid.1 - s / 2.0, s);
        path(d, &sh, alpha(lk.ink, 0.3 * f.glow), 0, 0.0);
    }
    if f.badge > 0.0 {
        let s = BADGE * f.badge_k;
        let (x, y) = (mid.0 - s / 2.0, mid.1 - s / 2.0);
        if f.inset {
            path(d, &shield(x, y, s), 0, alpha(lk.ink, f.badge), 1.5);
            if f.fill > 0.0 {
                let gap = 3.5;
                path(
                    d,
                    &shield(x + gap, y + gap, s - 2.0 * gap),
                    alpha(lk.ink, f.fill.min(f.badge)),
                    0,
                    0.0,
                );
            }
        } else {
            path(d, &shield(x, y, s), alpha(lk.ink, f.badge), 0, 0.0);
        }
    }
    // the label beside it, and its block
    let lf = font_label(face);
    let n = lk.label.chars().count() as f64;
    let per = width(m, lk.label, lf) / n;
    if f.label > 0.0 && f.letters > 0.0 {
        let lh = m.size("AG", lf, None, 0).1;
        let shown = first(lk.label, f.letters / lk.ref_letters);
        text(
            d,
            lk.label_x,
            dev(lk.label_y - cap_drop(lf)),
            TITLE_W,
            lh,
            &shown,
            alpha(lk.ink, f.label),
            lk.ink,
            0.35 * f.label,
            lf,
        );
    }
    if let Some((a, b, s)) = f.block {
        let x0 = lk.label_x + a / lk.ref_letters * n * per;
        let x1 = lk.label_x + b / lk.ref_letters * n * per;
        d.add(scene::rect(
            x0,
            lk.label_y - 2.0,
            x1 - x0,
            18.0,
            0.0,
            alpha(lk.block, s),
            0,
            0.0,
        ));
    }
    // the title, its haze faint
    if f.title > 0.0 {
        let tf = font_title(lk, face);
        let th = m.size("AG", tf, None, 0).1;
        for (i, l) in lines_of(m, lk, face, &bg.title).iter().enumerate() {
            text(
                d,
                lk.title_x,
                dev(lk.title_y + i as f64 * lk.line - cap_drop(tf)),
                TITLE_W,
                th,
                l,
                alpha(lk.title_ink, f.title),
                lk.title_ink,
                0.25 * f.title,
                tf,
            );
        }
    }
}

/// The banner's prims, for a window of `size(bg.kind)`.
pub fn prims(
    m: &dyn Measure,
    face: &'static str,
    bg: &Banner,
    opacity: f64,
    scale: f64,
) -> Vec<Prim> {
    let mut d = Draw::new(opacity);
    draw(&mut d, m, face, bg, scale);
    d.prims
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Fixed;

    fn begun(t: i64, still: bool) -> Banner {
        Banner {
            kind: Kind::New,
            key: "s:1".into(),
            title: "I really want to stay at your house".into(),
            t,
            still,
        }
    }

    fn at_k(k: i64) -> i64 {
        hud::step_at(k)
    }

    #[test]
    fn the_frames_follow_the_capture() {
        let f = |k| frame(Kind::New, k, false);
        // nothing, then the flash, then the header
        assert_eq!(f(0), Frame::default());
        assert_eq!((f(3).label, f(3).title, f(3).shard), (0.85, 0.85, 0.0));
        assert_eq!((f(4).nums, f(4).typed), (1, 0.0));
        assert!(f(6).bar > 0.0 && f(6).typed == 0.0);
        assert!(f(9).rbox && f(9).shell > 0.0 && f(9).plate.is_none());
        assert_eq!((f(13).typed, f(13).bar), (1.0, 0.0));
        // the pieces fly in and seat: the plate, the disc, the hub, the face
        assert_eq!(f(13).plate, at(-20.0, 10.0));
        assert_eq!(f(18).plate, SEAT);
        assert!(f(15).disc.is_none() && f(16).disc.is_some() && f(16).trail);
        assert_eq!(f(18).disc, SEAT);
        assert_eq!(f(18).hub.map(|h| h.dx), Some(-25.0));
        assert_eq!(f(20).hub, SEAT);
        assert_eq!(f(19).face.map(|h| h.k), Some(1.1));
        assert_eq!(f(21).face.map(|h| h.a), Some(0.55));
        assert_eq!(f(22).face, SEAT);
        // the plus pops, the shield closes round it, the cross dies away
        assert_eq!((f(18).plus, f(18).plus_k), (0.35, 1.9));
        assert_eq!((f(19).plus_k, f(21).plus_k, f(22).plus_k), (1.9, 1.15, 1.0));
        assert_eq!((f(23).shield, f(24).shield, f(26).shield), (0.0, 0.5, 1.0));
        assert!(f(27).halo > 0.0 && f(28).halo == 0.0);
        // the label types behind its block, dims a frame, the title comes
        assert_eq!(
            (f(28).letters, f(31).letters, f(32).letters),
            (1.0, 5.0, 7.0)
        );
        assert!(f(29).block.is_none() && f(30).block.is_some() && f(35).block.is_none());
        assert_eq!(f(36).label, 0.45);
        assert_eq!((f(38).title, f(39).title, f(40).title), (0.0, 1.0, 0.55));
        assert_eq!(f(43).title, 0.55);
        // held to the exit
        assert_eq!(f(HELD), f(100));
        assert_eq!(f(100), f(BEGUN_OUT - 1));
        // the exit
        let j = |n| frame(Kind::New, BEGUN_OUT + n, false);
        assert_eq!((j(0).title, j(1).title, j(2).title), (0.6, 1.0, 0.6));
        assert_eq!((j(3).title, j(3).label), (0.0, 0.55));
        assert_eq!((j(5).letters, j(6).letters), (5.0, 1.0));
        assert_eq!((j(7).label, j(7).shield, j(7).plus), (0.0, 0.4, 0.4));
        assert_eq!((j(9).shield, j(9).plus), (0.15, 0.0));
        assert_eq!(j(10).shield, 0.0);
        assert!(j(9).typed < 1.0 && j(9).bar > 0.0);
        assert_eq!((j(14).shard, j(13).shard), (0.6, 1.0));
        assert_eq!(j(15), Frame::default());
        // animations off: the held banner for the whole time
        for k in [0, 5, 30, HELD, 150, BEGUN_OUT + 4] {
            assert_eq!(
                frame(Kind::New, k, true),
                frame(Kind::New, HELD, false),
                "k {k}"
            );
        }
    }

    #[test]
    fn the_wake_is_every_frame_while_it_changes() {
        assert_eq!(wake(Kind::New, 0, false), Some(at_k(1)));
        assert_eq!(wake(Kind::New, at_k(30), false), Some(at_k(31)));
        assert_eq!(wake(Kind::New, at_k(HELD), false), Some(at_k(BEGUN_OUT)));
        assert_eq!(wake(Kind::New, at_k(100), false), Some(at_k(BEGUN_OUT)));
        assert_eq!(
            wake(Kind::New, at_k(BEGUN_OUT), false),
            Some(at_k(BEGUN_OUT + 1))
        );
        assert!(!over(Kind::New, at_k(BEGUN_END) - 1));
        assert!(over(Kind::New, at_k(BEGUN_END)));
        assert_eq!(wake(Kind::New, at_k(BEGUN_END), false), None);
        assert_eq!(wake(Kind::New, 100, true), Some(at_k(BEGUN_END)));
    }

    #[test]
    fn the_corner_is_the_left_edge_at_44_percent() {
        let work = model::Rect::new(100, 50, 1920, 1000);
        assert_eq!(corner(work, 1.0), (108, 50 + 440));
        assert_eq!(corner(work, 1.5), (112, 50 + 440));
    }

    #[test]
    fn the_quad_takes_the_flat_corners_to_the_shards() {
        let q = Quad(SHARD);
        assert_eq!(q.at(0.0, 0.0), SHARD[0]);
        assert_eq!(q.at(1.0, 0.0), SHARD[1]);
        assert_eq!(q.at(1.0, 1.0), SHARD[2]);
        assert_eq!(q.at(0.0, 1.0), SHARD[3]);
        let f = Fly {
            dx: 3.0,
            dy: -2.0,
            k: 2.0,
            a: 1.0,
        };
        let (cx, cy) = q.at(0.5, 0.5);
        let g = q.flown(&f);
        let (gx, gy) = g.at(0.5, 0.5);
        assert!((gx - cx - 3.0).abs() < 1e-9 && (gy - cy + 2.0).abs() < 1e-9);
    }

    #[test]
    fn the_header_number_is_the_chats_own() {
        let (a, col) = address("s:1");
        assert_eq!(address("s:1").0, a, "the same on every call");
        assert_ne!(address("s:2").0, a);
        assert_eq!(a.split('.').count(), 3);
        assert!(col.iter().all(|c| c.len() == 6));
    }

    #[test]
    fn the_title_is_two_lines_of_capitals_at_most() {
        assert_eq!(lines_of(&Fixed, &NEW, "", "a b"), ["A B"]);
        let l = lines_of(&Fixed, &NEW, "", &"word ".repeat(80));
        assert_eq!(l.len(), 2);
        assert!(l[1].ends_with('\u{2026}'));
    }

    #[test]
    fn the_banner_draws_only_what_its_frame_has() {
        let n = |k| prims(&Fixed, "", &begun(at_k(k), false), 1.0, 1.0).len();
        assert_eq!(n(0), 0);
        assert!(n(3) > 0, "the flash is text");
        assert!(n(30) > n(10));
        assert_eq!(n(BEGUN_END), 0);
        let p = prims(&Fixed, "", &begun(0, true), 1.0, 1.0);
        assert!(
            p.iter()
                .filter(|p| p.kind == 2)
                .all(|p| p.x >= 0.0 && p.x + p.w <= size(Kind::New).0 as f32 + 1.0)
        );
    }

    /// The banner's frame at `t` ms (animations off with `still`), over a dark
    /// ground, as `name`.
    fn golden(name: &str, t: i64, still: bool) {
        golden_of(name, &begun(t, still));
    }

    /// `bg`'s frame over a dark ground, as `name`.
    fn golden_of(name: &str, bg: &Banner) {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let face = hud::face(&m);
        let (w, h) = size(bg.kind);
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
        ps.extend(crate::fade::layer(
            &prims(&m, face, bg, 1.0, 1.0),
            1.0,
            (8.0, 8.0),
        ));
        scene::show(&sc, ps);
        let rgb = scene::golden::render(&sc, &win, gw, gh);
        scene::golden::check(name, gw, gh, &rgb);
    }

    #[test]
    fn golden_begun_header() {
        golden("hud-begun-header", at_k(11), false);
    }

    #[test]
    fn golden_begun_fly() {
        golden("hud-begun-fly", at_k(19), false);
    }

    #[test]
    fn golden_begun_typing() {
        golden("hud-begun-typing", at_k(31), false);
    }

    #[test]
    fn golden_begun_held() {
        golden("hud-begun", 3000, false);
    }

    #[test]
    fn golden_begun_out() {
        golden("hud-begun-out", at_k(BEGUN_OUT + 5), false);
    }

    #[test]
    fn golden_begun_still() {
        golden("hud-begun-still", 100, true);
    }

    fn done(t: i64, still: bool) -> Banner {
        Banner {
            kind: Kind::Done,
            ..begun(t, still)
        }
    }

    #[test]
    fn the_done_banner_is_the_new_ones_to_the_shard_then_its_own() {
        let f = |k| frame(Kind::Done, k, false);
        let n = |k| frame(Kind::New, k, false);
        // the header, the shard and its pieces as NEW QUEST's, no plus
        for k in [0, 4, 9, 13, 16, 19] {
            assert_eq!(f(k), bare(n(k)), "k {k}");
        }
        assert_eq!((f(3).letters, f(3).title), (12.0, 0.85));
        assert!(f(19).plus == 0.0 && n(19).plus > 0.0);
        // the shield pops in large and solid, settles, opens round its inset
        assert_eq!((f(21).badge, f(21).badge_k), (0.6, 1.6));
        assert_eq!(
            (f(23).badge_k, f(24).badge_k, f(26).badge_k),
            (1.2, 0.95, 1.0)
        );
        assert!(!f(26).inset && f(27).inset);
        assert!(f(27).glow > 0.0 && f(38).glow > 0.0 && f(39).glow == 0.0);
        // the label types, all its letters, then blinks before the title
        assert_eq!((f(28).letters, f(34).letters), (1.0, 12.0));
        assert_eq!((f(36).label, f(37).label, f(39).label), (0.0, 0.5, 0.95));
        assert_eq!((f(38).title, f(39).title, f(40).title), (0.0, 1.0, 0.55));
        // held, its inset gone a frame, then the exit
        assert_eq!(f(HELD), f(150));
        assert_eq!(f(DONE_OUT - 2).fill, 0.0);
        assert_eq!(f(DONE_OUT - 1), f(HELD));
        let j = |i| f(DONE_OUT + i);
        assert_eq!((j(0).title, j(1).title, j(2).title), (0.6, 1.0, 0.0));
        assert_eq!((j(2).badge, j(3).fill, j(4).badge), (0.3, 0.0, 0.0));
        assert_eq!((j(4).letters, j(5).label), (7.0, 0.0));
        assert!(j(5).block.is_some() && j(6).block.is_none());
        assert_eq!((j(8).shard, j(10).shard), (0.5, 0.0));
        assert!(j(11).rbox && j(11).typed == 0.0);
        assert_eq!(j(13), Frame::default());
        // animations off: the held banner for the whole time
        for k in [0, 5, 30, HELD, 150, DONE_OUT + 4] {
            assert_eq!(frame(Kind::Done, k, true), f(HELD), "k {k}");
        }
    }

    #[test]
    fn the_done_banner_waits_out_its_hold() {
        assert_eq!(
            wake(Kind::Done, at_k(HELD), false),
            Some(at_k(DONE_OUT - 2))
        );
        assert_eq!(
            wake(Kind::Done, at_k(DONE_OUT - 2), false),
            Some(at_k(DONE_OUT - 1))
        );
        assert!(!over(Kind::Done, at_k(DONE_END) - 1));
        assert!(over(Kind::Done, at_k(DONE_END)));
        assert_eq!(wake(Kind::Done, 100, true), Some(at_k(DONE_END)));
        assert!(size(Kind::Done).0 > size(Kind::New).0);
    }

    #[test]
    fn golden_done_pop() {
        golden_of("hud-done-pop", &done(at_k(22), false));
    }

    #[test]
    fn golden_done_typing() {
        golden_of("hud-done-typing", &done(at_k(31), false));
    }

    #[test]
    fn golden_done_held() {
        golden_of("hud-done", &done(3000, false));
    }

    #[test]
    fn golden_done_out() {
        golden_of("hud-done-out", &done(at_k(DONE_OUT + 3), false));
    }

    #[test]
    fn golden_done_still() {
        golden_of("hud-done-still", &done(100, true));
    }

    fn failed(t: i64, still: bool) -> Banner {
        Banner {
            kind: Kind::Failed,
            ..begun(t, still)
        }
    }

    #[test]
    fn the_failed_banner_is_the_new_ones_with_a_late_cross() {
        let f = |k| frame(Kind::Failed, k, false);
        let n = |k| frame(Kind::New, k, false);
        // NEW QUEST's to the shard seated, its cross late and no glow
        for k in [0, 3, 4, 9, 13, 16, 36, 40, HELD] {
            assert_eq!(f(k), Frame { halo: 0.0, ..n(k) }, "k {k}");
        }
        assert_eq!((f(19).plus, f(21).plus), (0.0, 0.0));
        assert_eq!((f(22).plus_k, f(24).plus_k, f(26).plus_k), (1.9, 1.3, 0.6));
        assert_eq!((f(27).shield, f(28).shield), (0.0, 1.0));
        // its label in its own steps, all of it by frame 33
        assert!(f(29).letters < f(31).letters && f(33).letters == REF_LETTERS);
        assert!(f(30).block.is_some() && f(35).block.is_none());
        // a shorter hold, then NEW QUEST's exit
        assert_eq!(f(FAILED_OUT - 1), n(HELD));
        assert_eq!(f(FAILED_OUT + 3), n(BEGUN_OUT + 3));
        assert!(over(Kind::Failed, at_k(FAILED_END)));
        assert!(!over(Kind::Failed, at_k(FAILED_END) - 1));
        assert_eq!(
            wake(Kind::Failed, at_k(HELD), false),
            Some(at_k(FAILED_OUT))
        );
        assert_eq!(frame(Kind::Failed, 7, true), n(HELD));
        assert_eq!(size(Kind::Failed), size(Kind::New));
    }

    #[test]
    fn golden_failed_pop() {
        golden_of("hud-failed-pop", &failed(at_k(22), false));
    }

    #[test]
    fn golden_failed_typing() {
        golden_of("hud-failed-typing", &failed(at_k(31), false));
    }

    #[test]
    fn golden_failed_held() {
        golden_of("hud-failed", &failed(3000, false));
    }

    #[test]
    fn golden_failed_out() {
        golden_of("hud-failed-out", &failed(at_k(FAILED_OUT + 5), false));
    }

    #[test]
    fn golden_failed_still() {
        golden_of("hud-failed-still", &failed(100, true));
    }
}
