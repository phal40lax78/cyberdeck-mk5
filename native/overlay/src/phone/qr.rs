// The pairing code's picture (docs/phone-setup-slint-spec.md 7.1, D3): the
// modules are PowerShell's (Start-ChatqReplyPairing -Qr through the `pairqr`
// op, the same matrix `chatnotify -Pair -Qr` prints); this only paints them. No
// QR encoder is here, and nothing is written anywhere: the rows live in the
// model's `Qr` and in the buffer the window shows.

/// The white border round the code, in modules (the QR standard's four).
pub const QUIET: usize = 4;

/// Physical pixels a module covers: `max(2, floor(4 * scale))`, so a module is
/// a whole number of device pixels at 100, 125 and 150 % (4, 5 and 6) and the
/// logical size (`pixels / scale`) is the same number of logical pixels at each.
pub fn module_px(scale: f32) -> u32 {
    ((4.0 * scale).floor() as u32).max(2)
}

/// The code as RGBA, black modules on white with the quiet zone, `module_px`
/// pixels a module: (the side in pixels, the pixels). `None` for rows that are
/// not a square of `0` and `1` (a code is never drawn from a broken matrix).
pub fn pixels(rows: &[String], module_px: u32) -> Option<(u32, Vec<u8>)> {
    let n = rows.len();
    if n == 0
        || module_px == 0
        || rows
            .iter()
            .any(|r| r.chars().count() != n || r.chars().any(|c| c != '0' && c != '1'))
    {
        return None;
    }
    let mp = module_px as usize;
    let side = (n + 2 * QUIET) * mp;
    let mut buf = vec![255u8; side * side * 4];
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            if c != '1' {
                continue;
            }
            for py in 0..mp {
                let line = ((y + QUIET) * mp + py) * side;
                for px in 0..mp {
                    let at = (line + (x + QUIET) * mp + px) * 4;
                    buf[at..at + 3].fill(0);
                }
            }
        }
    }
    Some((side as u32, buf))
}

/// A fixed 25 x 25 matrix: the three finder squares and a plain pattern.
#[cfg(test)]
pub fn matrix25() -> Vec<String> {
    let n = 25;
    (0..n)
        .map(|y: usize| {
            (0..n)
                .map(|x: usize| {
                    let finder = |fx: usize, fy: usize| {
                        let (dx, dy) = (x.wrapping_sub(fx), y.wrapping_sub(fy));
                        dx < 7 && dy < 7 && {
                            let edge = dx == 0 || dx == 6 || dy == 0 || dy == 6;
                            let core = (2..=4).contains(&dx) && (2..=4).contains(&dy);
                            edge || core
                        }
                    };
                    let gap = |fx: usize, fy: usize| {
                        x.wrapping_add(1).wrapping_sub(fx) < 9
                            && y.wrapping_add(1).wrapping_sub(fy) < 9
                    };
                    let dark = if finder(0, 0) || finder(n - 7, 0) || finder(0, n - 7) {
                        true
                    } else if gap(0, 0) || gap(n - 7, 0) || gap(0, n - 7) {
                        false
                    } else {
                        (x * 7 + y * 13 + x * y).is_multiple_of(3)
                    };
                    if dark { '1' } else { '0' }
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// U qr_buffer_is_whole_modules: at 100, 125 and 150 % a module is 4, 5
    /// and 6 pixels, the side is whole modules, and its logical size is the
    /// same at each scale.
    #[test]
    fn qr_buffer_is_whole_modules() {
        let rows = matrix25();
        for (scale, mp) in [(1.0_f32, 4u32), (1.25, 5), (1.5, 6)] {
            assert_eq!(module_px(scale), mp, "scale {scale}");
            let (side, rgba) = pixels(&rows, mp).expect("a square of 0 and 1");
            assert_eq!(side, (25 + 2 * QUIET as u32) * mp);
            assert_eq!(rgba.len(), (side * side * 4) as usize);
            assert_eq!(
                side as f32 / scale,
                (25 + 2 * QUIET) as f32 * 4.0,
                "logical size"
            );
            let px = |x: u32, y: u32| rgba[((y * side + x) * 4) as usize..][..4].to_vec();
            // the quiet zone is white and opaque
            for q in 0..(QUIET as u32 * mp) {
                assert_eq!(px(q, q), [255, 255, 255, 255]);
                assert_eq!(px(side - 1 - q, 3), [255, 255, 255, 255]);
            }
            // every module is one colour over all its pixels, and is the row's
            for (y, row) in rows.iter().enumerate() {
                for (x, c) in row.chars().enumerate() {
                    let want = if c == '1' {
                        [0, 0, 0, 255]
                    } else {
                        [255, 255, 255, 255]
                    };
                    let (ox, oy) = ((x + QUIET) as u32 * mp, (y + QUIET) as u32 * mp);
                    for dy in 0..mp {
                        for dx in 0..mp {
                            assert_eq!(px(ox + dx, oy + dy), want, "module {x},{y}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_module_is_never_under_two_pixels() {
        assert_eq!(module_px(0.25), 2);
        assert_eq!(module_px(1.75), 7);
        assert_eq!(module_px(2.0), 8);
    }

    #[test]
    fn a_broken_matrix_is_not_drawn() {
        assert!(pixels(&[], 4).is_none());
        assert!(pixels(&["01".into(), "0".into()], 4).is_none());
        assert!(pixels(&["01".into(), "02".into()], 4).is_none());
        assert!(pixels(&["0101".into()], 4).is_none());
        assert!(pixels(&["01".into(), "10".into()], 0).is_none());
        assert!(pixels(&["01".into(), "10".into()], 4).is_some());
    }

    #[test]
    fn the_matrix_for_the_golden_is_fixed() {
        let m = matrix25();
        assert_eq!(m.len(), 25);
        assert!(m.iter().all(|r| r.len() == 25));
        assert!(m[0].starts_with("1111111"));
        assert_eq!(m, matrix25());
    }
}
