// K55, the keyboard in the lists: where Up and Down put a list's cursor, and
// where the queue's lines are, so it can be scrolled to one. The cursor is the
// line the keys stand on while the list has them; Enter (or Space) picks it,
// as a click does. It is not the pick: moving it takes no chat to the
// prompt, which is what a pick does.
//
// The Tab ring itself (which element has the keys next) is in view.rs, where
// the elements are; its names are what `text focus` says.

/// Where `delta` (-1 Up, +1 Down) puts the cursor among the lines it may stand
/// on, as an index into `keys`: one step, kept inside the list (a list does
/// not go round). With no cursor, or one whose line has gone, Down comes to
/// the first line and Up to the last. None for a list with no such line.
pub fn step(keys: &[&str], cursor: &str, delta: i32) -> Option<usize> {
    if keys.is_empty() {
        return None;
    }
    let last = keys.len() - 1;
    Some(match keys.iter().position(|k| *k == cursor) {
        Some(at) if delta < 0 => at.saturating_sub(1),
        Some(at) => (at + 1).min(last),
        None if delta < 0 => last,
        None => 0,
    })
}

/// A queue list line's height, `QueueLine`'s.
pub const QUEUE_HEIGHT: f32 = 22.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn down_and_up_step_once_and_stop_at_the_ends() {
        let k = ["a", "b", "c"];
        assert_eq!(step(&k, "a", 1), Some(1));
        assert_eq!(step(&k, "b", 1), Some(2));
        assert_eq!(step(&k, "c", 1), Some(2));
        assert_eq!(step(&k, "c", -1), Some(1));
        assert_eq!(step(&k, "a", -1), Some(0));
    }

    #[test]
    fn with_no_cursor_down_takes_the_first_line_and_up_the_last() {
        let k = ["a", "b", "c"];
        assert_eq!(step(&k, "", 1), Some(0));
        assert_eq!(step(&k, "", -1), Some(2));
        // a line that went from the list is no cursor either
        assert_eq!(step(&k, "gone", 1), Some(0));
        assert_eq!(step(&k, "gone", -1), Some(2));
        assert_eq!(step(&[], "", 1), None);
    }
}
