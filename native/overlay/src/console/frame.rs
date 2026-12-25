// The console window's frame, decided without a window (docs/console-slint-spec.md
// 3.6): how wide the column is, where it stands beside what the panel names,
// the edge that resizes it, the height a box asks for and the alpha of the
// panel's opacity. Pure, so each rule has a test of its own; window.rs and
// sys.rs only ask.

/// A rectangle of the window in logical pixels (its top left the origin):
/// where a control is, for a test that points at it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The column's width, logical pixels, until the user resizes it
/// (console-state.json's `dockW`; [the panel](native/overlay/src/app/dock.rs)
/// docks a window it has not seen at the same).
pub const WIDTH: f64 = 400.0;
/// The least and the most a resize gives it.
pub const WIDTHS: (f64, f64) = (340.0, 640.0);
/// The height it opens at when no panel says one.
pub const HEIGHT: f64 = 680.0;
/// The strip along the outer edge that resizes it, logical pixels.
pub const EDGE: f64 = 6.0;

/// The width the state keeps, held between the bounds; [WIDTH] where it keeps
/// none (0).
pub fn width_of(kept: f64) -> f64 {
    if kept > 0.0 {
        kept.clamp(WIDTHS.0, WIDTHS.1)
    } else {
        WIDTH
    }
}

/// The column's left side, screen pixels: flush with the edge `edge`, on its
/// `left` or not, and inside the work area - as the panel places it
/// ([dock](native/overlay/src/app/dock.rs)).
pub fn column_x(edge: i32, width: i32, left: bool, work_left: i32, work_right: i32) -> i32 {
    let x = if left { edge - width } else { edge };
    x.min(work_right - width).max(work_left)
}

/// Whether the column `x` of a window `w` wide is in its resize strip: along
/// the outer edge, away from the panel, so the left one of a column left of
/// it.
pub fn edge_hit(w: i32, x: i32, strip: i32, left: bool) -> bool {
    if left {
        (0..strip).contains(&x)
    } else {
        (w - strip..w).contains(&x)
    }
}

/// The top and height of a window asked to be `h` tall at `y` while what is up
/// in it needs `need`: grown down to that, kept between `top` and `bottom`,
/// and moved up if it must be. One tall enough is left as asked.
pub fn raised(y: i32, h: i32, need: i32, top: i32, bottom: i32) -> (i32, i32) {
    if need <= h {
        return (y, h);
    }
    let h = need.min(bottom - top).max(h);
    (y.min(bottom - h).max(top), h)
}

/// The range of the panel's opacity, which the console takes as its own.
pub const OPACITY: (f64, f64) = (0.3, 1.0);

/// The window's alpha for an opacity (LWA_ALPHA, 0 to 255).
pub fn alpha_of(opacity: f64) -> u8 {
    (opacity.clamp(OPACITY.0, OPACITY.1) * 255.0).round() as u8
}

/// The opacity the snapshot's config holds, as the panel reads it
/// ([App::opacity](native/overlay/src/app.rs)): 0.94 where it has none.
pub fn opacity_of(cfg: f64) -> f64 {
    if cfg > 0.0 {
        cfg.clamp(OPACITY.0, OPACITY.1)
    } else {
        0.94
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_width_is_the_kept_one_between_its_bounds_else_the_usual() {
        assert_eq!(width_of(0.0), 400.0);
        assert_eq!(width_of(512.0), 512.0);
        assert_eq!(width_of(100.0), 340.0);
        assert_eq!(width_of(1200.0), 640.0);
    }

    /// Flush with the edge on either side of it, and pulled back inside a
    /// work area it would leave.
    #[test]
    fn the_column_stands_flush_with_the_edge_it_is_given() {
        assert_eq!(column_x(1540, 400, true, 0, 1920), 1140);
        assert_eq!(column_x(380, 400, false, 0, 1920), 380);
        assert_eq!(column_x(200, 400, true, 0, 1920), 0);
        assert_eq!(column_x(1800, 400, false, 0, 1920), 1520);
        assert_eq!(column_x(-380, 400, true, -1920, 0), -780);
    }

    /// Only the outer edge resizes: the one away from the panel.
    #[test]
    fn the_resize_strip_is_along_the_outer_edge_alone() {
        assert!(edge_hit(400, 0, 6, true));
        assert!(edge_hit(400, 5, 6, true));
        assert!(!edge_hit(400, 6, 6, true));
        assert!(!edge_hit(400, 399, 6, true), "the panel's side");
        assert!(edge_hit(400, 399, 6, false));
        assert!(edge_hit(400, 394, 6, false));
        assert!(!edge_hit(400, 393, 6, false));
        assert!(!edge_hit(400, 0, 6, false), "the panel's side");
        assert!(!edge_hit(400, -1, 6, true));
        assert!(!edge_hit(400, 400, 6, false));
        assert!(!edge_hit(400, 0, 0, true), "not yet placed");
    }

    #[test]
    fn a_window_too_short_grows_down_and_moves_up_only_if_it_must() {
        // tall enough: as asked, even past the foot
        assert_eq!(raised(100, 500, 400, 0, 1040), (100, 500));
        assert_eq!(raised(900, 300, 0, 0, 1040), (900, 300));
        assert_eq!(raised(100, 160, 400, 0, 1040), (100, 400));
        assert_eq!(raised(800, 160, 400, 0, 1040), (640, 400));
        // never taller than the work area, never above it
        assert_eq!(raised(100, 160, 2000, 40, 1040), (40, 1000));
    }

    #[test]
    fn the_alpha_follows_the_panels_opacity_between_its_ends() {
        assert_eq!(alpha_of(1.0), 255);
        assert_eq!(alpha_of(0.3), 77);
        assert_eq!(alpha_of(0.0), 77, "never under the least");
        assert_eq!(opacity_of(0.0), 0.94);
        assert_eq!(opacity_of(0.1), 0.3);
        assert_eq!(opacity_of(0.6), 0.6);
    }
}
