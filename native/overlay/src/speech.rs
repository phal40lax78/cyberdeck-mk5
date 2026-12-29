// The speech box's clock and its lines: a skin's line split into its
// turns, one turn a box, each up CH_MS a character and a reading pause
// before the next; the last held to the line's own end. A turn's typing is
// the box's (hud::say), over well inside this time, and wakes nothing here;
// it is wrapped once by whole words.
// Pure but for the measure; times are epoch ms from the caller.

use crate::scene::{Font, Measure};
use crate::talk;

/// A character's share of its turn's time up, before the reading pause:
/// reading time, longer than the box takes to type it (hud::typed_at).
pub const CH_MS: i64 = 18;

/// The hold after a turn that has another after it: 1.2 s and 40 ms a
/// character, 4 s at most.
pub fn read_pause(n: usize) -> i64 {
    (1200 + 40 * n as i64).min(4000)
}

/// The last turn's hold once typed: 2.5 s and 60 ms a character, 8 s at
/// most - pick::Engine::show's reading time, for that turn alone.
pub fn read_ms(n: usize) -> i64 {
    (2500 + 60 * n as i64).min(8000)
}

/// A line's turns: its lines, each's spaces made one, the empty ones
/// dropped.
pub fn split_turn(text: &str) -> Vec<String> {
    text.split('\n')
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect()
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// What a click on the box did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// the next turn begun
    Next,
    /// the last turn: the line is done with
    Dismiss,
}

/// A line on show: its turns, the boxes they page as, the one up, when it
/// came up.
#[derive(Clone, Debug, PartialEq)]
pub struct Speech {
    /// the line's own turns, whole
    turns: Vec<String>,
    /// what the box pages: the turns, one past the cap cut onto more
    /// (Speech::boxed)
    parts: Vec<String>,
    i: usize,
    t0: i64,
    start: i64,
    show_ms: i64,
}

impl Speech {
    /// `text` from `now`, the line's own showing time `show_ms` the least
    /// it lasts; None for a text with no turn.
    pub fn new(text: &str, now: i64, show_ms: i64) -> Option<Speech> {
        let turns = split_turn(text);
        (!turns.is_empty()).then_some(Speech {
            parts: turns.clone(),
            turns,
            i: 0,
            t0: now,
            start: now,
            show_ms: show_ms.max(0),
        })
    }

    /// The same line, a turn past `max` characters cut at its spaces onto
    /// more boxes (talk::wrap), as the dialog's are: the box pages them one
    /// at a time. `turns` keeps each whole for the side card, which shows
    /// them all at once and has no box to fill (aside::build).
    pub fn boxed(mut self, max: usize) -> Speech {
        self.parts = self.turns.iter().flat_map(|t| talk::wrap(t, max)).collect();
        self
    }

    pub fn part(&self) -> &str {
        &self.parts[self.i]
    }

    /// The line's turns, all of them, each whole (never cut onto boxes).
    pub fn turns(&self) -> &[String] {
        &self.turns
    }

    /// The boxes the turns page as (Speech::boxed).
    pub fn boxes(&self) -> &[String] {
        &self.parts
    }

    /// The box on show, its place in `boxes`.
    #[cfg(test)]
    pub fn turn(&self) -> usize {
        self.i
    }

    /// A turn after this one.
    pub fn more(&self) -> bool {
        self.i + 1 < self.parts.len()
    }

    fn len(&self) -> usize {
        chars(self.part())
    }

    /// When this turn gives way to the next.
    fn due(&self) -> i64 {
        self.t0 + self.len() as i64 * CH_MS + read_pause(self.len())
    }

    /// The turns `now` has passed moved through, each begun at the last's
    /// due time; whether the turn changed.
    pub fn settle(&mut self, now: i64) -> bool {
        let mut moved = false;
        while self.more() && now >= self.due() {
            self.t0 = self.due();
            self.i += 1;
            moved = true;
        }
        moved
    }

    /// When the box next changes: the next turn's due time, or never (the
    /// said slot's own end takes it away).
    pub fn wake(&self) -> Option<i64> {
        self.more().then(|| self.due())
    }

    /// When the line ends: every turn left up and held, the last its
    /// reading time - no sooner than its own showing time from the start.
    pub fn end(&self) -> i64 {
        let mut t = self.t0;
        for (k, p) in self.parts.iter().enumerate().skip(self.i) {
            let n = chars(p);
            t += n as i64 * CH_MS
                + if k + 1 < self.parts.len() {
                    read_pause(n)
                } else {
                    read_ms(n)
                };
        }
        t.max(self.start + self.show_ms)
    }

    /// A click on the box at `now`: never a typing to finish, so the next
    /// turn or the line's end.
    pub fn click(&mut self, now: i64) -> Click {
        if self.more() {
            self.i += 1;
            self.t0 = now;
            Click::Next
        } else {
            Click::Dismiss
        }
    }
}

/// `text` cut to lines `width` wide in `font`, greedily by whole words,
/// each candidate measured whole and unwrapped; a word wider than the
/// width alone on its line, where its prim cuts it with an ellipsis.
pub fn wrap(text: &str, width: f64, font: Font, m: &dyn Measure) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for w in text.split(' ').filter(|w| !w.is_empty()) {
        if cur.is_empty() {
            cur = w.to_string();
            continue;
        }
        let next = format!("{cur} {w}");
        if m.size(&next, font, None, 0).0 <= width {
            cur = next;
        } else {
            lines.push(std::mem::replace(&mut cur, w.to_string()));
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The box as the HUD says it (App::say_content): the voice over the
/// turn, in the red tone for a P1.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub voice: String,
    pub text: String,
    pub warn: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Fixed;

    const T: i64 = 1_800_000_000_000;

    #[test]
    fn the_pauses_and_the_turns() {
        assert_eq!(read_pause(0), 1200);
        assert_eq!(read_pause(10), 1600);
        assert_eq!(read_pause(70), 4000);
        assert_eq!(read_pause(200), 4000);
        assert_eq!(read_ms(10), 3100);
        assert_eq!(read_ms(200), 8000);
        assert_eq!(
            split_turn("One two.\n\n  Three   four. \n"),
            ["One two.", "Three four."]
        );
        assert!(split_turn(" \n ").is_empty());
        assert!(Speech::new("\n", T, 0).is_none());
    }

    /// A turn is up 18 ms a character; the typing is the box's: nothing
    /// wakes a lone turn, which ends read after that.
    #[test]
    fn a_turn_is_up_18_ms_a_character_on_a_fixed_clock() {
        let s = Speech::new("abcde", T, 0).unwrap();
        assert_eq!(s.wake(), None);
        assert_eq!(s.end(), T + 90 + read_ms(5));
        // the line's own showing time, where longer, holds it
        assert_eq!(Speech::new("abcde", T, 30_000).unwrap().end(), T + 30_000);
    }

    #[test]
    fn turns_follow_each_other_after_their_reading_pause() {
        let mut s = Speech::new("abc\nde", T, 0).unwrap();
        let due = T + 3 * CH_MS + read_pause(3);
        assert_eq!(s.wake(), Some(due));
        assert!(!s.settle(due - 1));
        assert_eq!(s.part(), "abc");
        assert!(s.settle(due + 5));
        assert_eq!(s.part(), "de");
        assert!(!s.more());
        assert_eq!(s.end(), due + 2 * CH_MS + read_ms(2));
        // a gap past both turns' due times lands on the last
        let mut s = Speech::new("a\nb\nc", T, 0).unwrap();
        assert!(s.settle(T + 60_000));
        assert_eq!(s.part(), "c");
    }

    #[test]
    fn turns_and_turn_follow_the_line() {
        let mut s = Speech::new("abc\nde", T, 0).unwrap();
        assert_eq!(s.turns(), ["abc", "de"]);
        assert_eq!(s.turn(), 0);
        assert!(s.settle(T + 60_000));
        assert_eq!((s.turns().len(), s.turn()), (2, 1));
    }

    /// A turn past the cap pages as more boxes, cut at its spaces, and
    /// stays one whole turn for the side card (2026-12-04: "... A better" /
    /// "prompt." came there as two turns, a turn's gap inside a sentence).
    #[test]
    fn a_long_turn_pages_as_boxes_and_stays_one_turn() {
        let s = Speech::new("aaa bbb ccc\ndd", T, 0).unwrap();
        assert_eq!(s.boxes(), ["aaa bbb ccc", "dd"], "unboxed: the turns");
        let mut s = s.boxed(7);
        assert_eq!(s.boxes(), ["aaa bbb", "ccc", "dd"]);
        assert_eq!(s.turns(), ["aaa bbb ccc", "dd"]);
        assert_eq!(s.part(), "aaa bbb");
        assert!(s.settle(T + 60_000));
        assert_eq!((s.part(), s.turn()), ("dd", 2));
        // a turn within the cap is one box
        let s = Speech::new("aaa bbb", T, 0).unwrap().boxed(7);
        assert_eq!(s.boxes(), s.turns());
    }

    /// A click turns, then dismisses: no typing to finish first.
    #[test]
    fn a_click_turns_then_dismisses() {
        let mut s = Speech::new("abcdef\ngh", T, 0).unwrap();
        assert_eq!(s.click(T + 20), Click::Next);
        assert_eq!(s.part(), "gh");
        assert_eq!(s.end(), T + 20 + 2 * CH_MS + read_ms(2));
        assert_eq!(s.click(T + 30), Click::Dismiss);
    }

    #[test]
    fn lines_break_at_whole_words() {
        // Fixed: 5.5 units a character at 11
        let f = Font::new(11.0);
        let lines = wrap("aa bb cc dddddddddddddddddddd e", 50.0, f, &Fixed);
        assert_eq!(lines, ["aa bb cc", "dddddddddddddddddddd", "e"]);
        assert_eq!(wrap("", 50.0, f, &Fixed), Vec::<String>::new());
    }
}
