// The Mac window module's sums (mac/win32.rs), with nothing of the system in
// them, so their tests run on Windows too (main.rs mounts this file there
// for the tests alone).
//
// The panel counts in screen pixels from the main screen's top left, y down,
// as Windows does. Cocoa counts in points from its bottom left, y up, and
// has no one pixel grid over screens of different scales. So one scale is
// used for all of them, the panel's own screen's: exact while every screen
// has it, near enough to place a window where they differ.

use crate::win32::RECT;

/// A rectangle in Cocoa's points: its bottom left corner, and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Points {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// `p` in screen pixels, `scale` pixels a point, `tall` the main screen's
/// height in points. The size is rounded on its own, not as a difference of
/// two rounded edges, so a moved window keeps it.
pub fn rect(p: Points, scale: f64, tall: f64) -> RECT {
    let px = |v: f64| (v * scale).round() as i32;
    let (left, top) = (px(p.x), px(tall - p.y - p.h));
    RECT {
        left,
        top,
        right: left + px(p.w),
        bottom: top + px(p.h),
    }
}

/// [rect] the other way.
pub fn points(r: RECT, scale: f64, tall: f64) -> Points {
    let pt = |v: i32| f64::from(v) / scale;
    let h = pt(r.bottom - r.top);
    Points {
        x: pt(r.left),
        y: tall - pt(r.top) - h,
        w: pt(r.right - r.left),
        h,
    }
}

/// A place in Cocoa's points as the pixel it is in.
pub fn pixel(x: f64, y: f64, scale: f64, tall: f64) -> (i32, i32) {
    (
        (x * scale).floor() as i32,
        ((tall - y) * scale).floor() as i32,
    )
}

/// Which of `all` holds (x, y), else the nearest: MonitorFromPoint's
/// MONITOR_DEFAULTTONEAREST.
pub fn nearest(all: &[Points], x: f64, y: f64) -> Option<usize> {
    let far = |p: &Points| {
        let dx = (p.x - x).max(x - p.x - p.w).max(0.0);
        let dy = (p.y - y).max(y - p.y - p.h).max(0.0);
        dx * dx + dy * dy
    };
    (0..all.len()).min_by(|&a, &b| far(&all[a]).total_cmp(&far(&all[b])))
}

/// The Mac's key code of a Windows one, for the letters, the digits and
/// Esc: where the key sits on a US keyboard (kVK_ANSI_*), which is how both
/// systems count them.
pub fn key_code(vk: u16) -> Option<u16> {
    // A to Z, then 0 to 9
    const LETTERS: [u16; 26] = [
        0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16,
        6,
    ];
    const DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    match vk {
        0x41..=0x5A => Some(LETTERS[usize::from(vk - 0x41)]),
        0x30..=0x39 => Some(DIGITS[usize::from(vk - 0x30)]),
        0x1B => Some(53),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TALL: f64 = 900.0;

    /// A window at the main screen's top left corner, one lower and to the
    /// right, and one on a screen left of and above it.
    #[test]
    fn a_window_from_points_to_pixels_and_back() {
        for (p, scale, want) in [
            ((0.0, 700.0, 300.0, 200.0), 1.0, (0, 0, 300, 200)),
            ((0.0, 700.0, 300.0, 200.0), 2.0, (0, 0, 600, 400)),
            ((100.0, 50.0, 40.0, 30.0), 2.0, (200, 1640, 280, 1700)),
            ((-500.0, 1000.0, 40.0, 30.0), 1.0, (-500, -130, -460, -100)),
        ] {
            let p = Points {
                x: p.0,
                y: p.1,
                w: p.2,
                h: p.3,
            };
            let r = rect(p, scale, TALL);
            assert_eq!((r.left, r.top, r.right, r.bottom), want);
            assert_eq!(points(r, scale, TALL), p);
        }
    }

    /// The pointer at the very top is in the first row, not above it, and
    /// inside the rect of a window that starts there.
    #[test]
    fn the_pointer_is_in_the_pixel_under_it() {
        assert_eq!(pixel(0.0, TALL, 2.0, TALL), (0, 0));
        assert_eq!(pixel(10.5, TALL - 20.5, 2.0, TALL), (21, 41));
        assert_eq!(pixel(-0.5, TALL, 1.0, TALL), (-1, 0));
    }

    #[test]
    fn the_screen_at_a_place_or_the_nearest() {
        let at = |x, y| Points {
            x,
            y,
            w: 100.0,
            h: 100.0,
        };
        let all = [at(0.0, 0.0), at(100.0, 50.0)];
        assert_eq!(nearest(&all, 50.0, 50.0), Some(0));
        assert_eq!(nearest(&all, 150.0, 60.0), Some(1));
        assert_eq!(nearest(&all, -900.0, 10.0), Some(0));
        assert_eq!(nearest(&all, 150.0, 900.0), Some(1));
        assert_eq!(nearest(&[], 0.0, 0.0), None);
    }

    /// The card's keys and Esc; a key with no twin is none.
    #[test]
    fn the_keys_the_panel_watches() {
        for (vk, code) in [
            (b'F', 3),
            (b'R', 15),
            (b'Z', 6),
            (b'X', 7),
            (b'A', 0),
            (b'0', 29),
            (0x1B, 53),
        ] {
            assert_eq!(key_code(u16::from(vk)), Some(code), "vk {vk:#x}");
        }
        assert_eq!(key_code(0x70), None);
    }
}
