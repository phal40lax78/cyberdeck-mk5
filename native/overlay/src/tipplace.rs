// Where the panel's tooltips go, and how wide they are: shared by both
// systems' Tip (tooltip.rs, mac/tooltip.rs).

use crate::model::Rect;

/// WPF's ToolTip wraps at its own width; this one at 400 pixels.
pub const WIDTH: isize = 400;

/// Where a menu row's tip goes, top left, screen pixels: beside its level
/// at the row's height, or under the level when there is no room beside
/// it, so it never covers the list's other rows (the Cut-off chats list's
/// marked one). A tip is `w` by `h` at most; it must fit `work` and touch
/// none of `others`, the menu's other levels. Under the level is the last
/// resort, taken whether it fits or not.
pub fn beside_menu(
    level: Rect,
    row_y: i32,
    others: &[Rect],
    work: Rect,
    gap: i32,
    (w, h): (i32, i32),
) -> (i32, i32) {
    let clear = |x: i32, y: i32| {
        let tip = Rect::new(x, y, w, h);
        x >= work.x
            && y >= work.y
            && tip.right() <= work.right()
            && tip.bottom() <= work.bottom()
            && others.iter().all(|o| {
                tip.right() <= o.x || o.right() <= x || tip.bottom() <= o.y || o.bottom() <= y
            })
    };
    let right = (level.right() + gap, row_y);
    if clear(right.0, right.1) {
        return right;
    }
    (level.x, level.bottom() + gap)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Cut-off chats list's Continue tip, placed at the pointer, lay
    /// over the rows under Continue; beside the list or under it, it
    /// touches none of them.
    #[test]
    fn a_menu_rows_tip_is_clear_of_its_list() {
        let (size, work) = ((400, 100), Rect::new(0, 0, 1920, 1080));
        let list = Rect::new(1000, 300, 220, 90);
        let apart = |t: (i32, i32)| {
            let (r, b) = (t.0 + size.0, t.1 + size.1);
            r <= list.x || list.right() <= t.0 || b <= list.y || list.bottom() <= t.1
        };
        // room on the right: beside the list, at the row's height
        let at = beside_menu(list, 312, &[], work, 6, size);
        assert_eq!(at, (1226, 312), "beside");
        assert!(apart(at));
        // the list at the screen's right edge: under it
        let edge = Rect::new(1800, 300, 100, 90);
        assert_eq!(beside_menu(edge, 312, &[], work, 6, size), (1800, 396));
        // another level open on the right: under, not over that one
        let sub = Rect::new(1230, 300, 200, 60);
        let at = beside_menu(list, 312, &[sub], work, 6, size);
        assert_eq!(at, (1000, 396), "not over the other level");
        assert!(apart(at));
        // another level clear of the tip: still beside
        let far = Rect::new(100, 300, 200, 60);
        assert_eq!(beside_menu(list, 312, &[far], work, 6, size).0, 1226);
    }
}
