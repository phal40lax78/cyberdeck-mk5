// The dialog hub on the App (talk.rs is the pure runner, docs/skin-pack.md
// "dialog" the skin's side): a plain click on the character in Character
// view opens it as the box the HUD draws for a scene's say (cue.rs) - the
// hub's rows, then, after the pick, the node's turns one box each - and the
// pick, a click on the box and the clock move it on. Between two turns, and after the rows are cut, it is empty (no
// window at all, App::say_layout). It is the character's own, sent to no
// one: a pick writes no overlay-cmd. It opens with the lines muted, a click
// being asked for, and not over a scene, whose box is the scene's.
//
// While it is open no line of the skin speaks (lines_tick, clock_lines,
// user_line). It shuts on Esc (only with the pointer on the box or the
// character, or the box's window in front: the key is read system-wide), a
// press outside the box and the character, caught even if shorter than a
// poll (App::talk_poll, the pointer's poll), another click on the character,
// the end of a node's chain, the panel hiding or folding, either look
// switch, a skin worn anew and a scene arriving; the box then falls back
// at once to what it was under (a host's said, the ask) - no skin line is
// played again.
//
// The engine opens one talk itself: the skin's `weekly` node as the week's
// usage passes each 5% (App::talk_weekly), on the same terms as the hub and
// not muted or over a talk already open.

use std::rc::Rc;

use super::pointer::Drag;
use super::stage::Content;
use super::{App, SAY};
use crate::talk::{self, Facts, Step, Talk};
use crate::{clock, events, selflog, ui, win32};

/// The talk box's key: `talk:` and the count of nodes entered, so each
/// node is a new box (App::say_pick, App::say_hit tell it by this).
pub(super) const KEY: &str = "talk:";

impl App {
    /// The hub opened, the skin's line off the slot (lines_tick ends it
    /// once the dialog is over, as it does a skin worn anew): false with the
    /// stage not up or a scene's box up.
    pub(super) fn talk_open(&mut self) -> bool {
        if !self.hud_on() || self.scene_boxed() {
            return false;
        }
        let t = Talk::open(&self.dialog, ui::epoch_ms());
        self.talk_show(t, "hub");
        true
    }

    /// The skin's weekly talk (talk::WEEKLY) about window `u`, as the week
    /// passes a 5% step (events.rs `weekly`): false, and no talk, with the
    /// stage not up, a scene's box or a talk already up, the lines muted,
    /// or the skin with no such node.
    pub(super) fn talk_weekly(&mut self, u: &events::Usage) -> bool {
        let now = ui::epoch_ms();
        if !self.hud_on() || self.scene_boxed() || self.talk.is_some() || self.lines.is_muted(now) {
            return false;
        }
        let snap = Rc::clone(&self.snap);
        let f = Facts {
            snap: &snap,
            now_ms: now,
            wall: &clock::local_wall,
        };
        let vars = talk::usage_vars(u, &f);
        let Some(t) = Talk::at(&self.dialog, talk::WEEKLY, now, vars, &f) else {
            return false;
        };
        self.talk_show(t, talk::WEEKLY);
        true
    }

    /// Talk `t` on the box, the skin's line off the slot.
    fn talk_show(&mut self, t: Talk, what: &str) {
        self.said.take_if(|x| x.said.kind == "line");
        self.speech = None;
        self.talk = Some(t);
        // the opening click is not a press outside: its low bit is spent
        win32::buttons();
        self.talk_held = false;
        selflog::line(&format!("ui: talk opened ({what})"));
        self.redraw();
    }

    /// The dialog shut, its box cut at once and the usual one back.
    pub(super) fn talk_close(&mut self) {
        if self.talk.take().is_none() {
            return;
        }
        selflog::line("ui: talk closed");
        self.say.cut();
        self.say_wake();
        self.redraw();
    }

    /// The box as the talk says it, as scene_content has a scene's: the
    /// turn on show in its speaker's name (the skin's voice, or `you`'s),
    /// the rows while they are up, the picked one lit.
    /// Empty - no name, no words, no rows - between two turns
    /// and once the rows are cut.
    pub(super) fn talk_content(&self) -> Option<Content> {
        let t = self.talk.as_ref()?;
        let voice = self.anim.skin().voice().to_string();
        let blank = t.blank();
        let who = t.speaker().map_or_else(|| voice.clone(), str::to_string);
        Some(Content {
            key: format!("{KEY}{}", t.n),
            label: if blank { String::new() } else { who },
            text: if blank {
                String::new()
            } else {
                t.turn().to_string()
            },
            replies: if t.rows_up() {
                t.replies.clone()
            } else {
                Vec::new()
            },
            // the box stands where its last turn's rows fit, from the first
            room: if blank { Vec::new() } else { t.replies.clone() },
            speaker: voice,
            lit: t.picked(),
            ..Content::default()
        })
    }

    /// A pick is under way: the rows are not to be moved or picked again.
    pub(super) fn talk_picking(&self) -> bool {
        self.talk.as_ref().is_some_and(Talk::picking)
    }

    /// The talk's clock, run off the box's timer (App::speech_step): the
    /// next turn, the pick's next stage, a chained node.
    pub(super) fn talk_tick(&mut self) {
        self.talk_run(|t, d, f| t.tick(d, f));
    }

    /// Reply `i` picked (App::say_pick): its row held lit. Ignored with
    /// the rows not up, or a pick already made.
    pub(super) fn talk_pick(&mut self, i: Option<usize>) {
        let Some(i) = i.filter(|&i| self.talk.as_ref().is_some_and(|t| t.can_pick(i))) else {
            return;
        };
        self.talk_run(|t, _, f| t.pick(i, f));
    }

    /// The box clicked (App::say_hit): the turn on show hurried.
    pub(super) fn talk_click(&mut self) {
        self.talk_run(|t, d, f| t.click(d, f));
    }

    /// One input given to the talk, and what it did drawn. A new turn
    /// under a move or size drag waits, the timer stopped, for the drag's
    /// end to draw it (App::speech_step does the same).
    fn talk_run(&mut self, run: impl FnOnce(&mut Talk, &talk::Dialog, &Facts<'_>) -> Step) {
        let snap = Rc::clone(&self.snap);
        let f = Facts {
            snap: &snap,
            now_ms: ui::epoch_ms(),
            wall: &clock::local_wall,
        };
        let Some(t) = self.talk.as_mut() else {
            return;
        };
        match run(t, &self.dialog, &f) {
            Step::Stay => self.sync_speech(),
            Step::Close => self.talk_close(),
            Step::Moved => {
                if matches!(self.drag, Some(Drag::Move { .. } | Drag::Size(_))) {
                    self.speech_timer.stop();
                } else {
                    self.redraw();
                }
            }
        }
    }

    /// Polled with the pointer (App::hover), as the menu's is: Esc shuts
    /// the dialog, so does a press outside its box and the character. A
    /// press on the character is end_drag's, which toggles. Not under the
    /// drive, whose `talk-close` stands in.
    pub(super) fn talk_poll(&mut self) {
        if self.talk.is_none() || self.drive.is_some() {
            return;
        }
        let (down, since) = win32::buttons();
        let pressed = since || down && !self.talk_held;
        self.talk_held = down;
        let at = win32::cursor_now();
        let on_box = at.is_some_and(|at| self.visible[SAY] && self.win_rect(SAY).holds(at.0, at.1));
        let on_character =
            at.is_some_and(|at| self.mascot_rect().is_some_and(|r| r.holds(at.0, at.1)));
        let keys_here = on_box || on_character || win32::foreground() == self.hwnds[SAY];
        let press = (pressed && at.is_some()).then_some(!on_box && !on_character);
        if shuts(win32::escape_down(), keys_here, press) {
            self.talk_close();
        }
    }
}

/// Whether the poll shuts the talk. Esc is read system-wide, so it counts
/// only with the pointer on the box or the character or the box's window
/// in the foreground (`keys_here`); `press` is a button pressed since the
/// last poll, and whether it fell outside the box and the character.
fn shuts(escape: bool, keys_here: bool, press: Option<bool>) -> bool {
    escape && keys_here || press == Some(true)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::skin::Mood;

    /// An app in Character view, shown, with a dialog of its own: a hub of
    /// two rows, "about" (the skin's box, V's, then "more" by its go) and
    /// "bye" (closing at once). V is the user's character.
    fn talk_app(name: &str) -> App {
        let mut a = super::super::test_app(name);
        a.shown = true;
        a.st.disguise = None;
        a.st.collapsed = false;
        a.dialog = talk::load(
            &json!({
                "say": "Hello.",
                "you": "V",
                "mood": "idle",
                "rows": [
                    {"t": "About", "kind": "main", "go": "about"},
                    {"t": "Bye", "kind": "optional", "go": "bye"}
                ],
                "nodes": {
                    "about": {
                        "say": ["I am here.", {"you": "Oh."}],
                        "mood": "pleased",
                        "go": "more"
                    },
                    "more": {"say": "That is all."},
                    "bye": {"say": "Later."}
                }
            }),
            "test",
        )
        .unwrap();
        a
    }

    /// The box the talk makes, up as the draw would put it (redraw is
    /// idle in a panel never started).
    fn show(a: &mut App) {
        let c = a.say_content(ui::epoch_ms());
        a.set_say(c);
    }

    /// The talk's clock moved on: its stage began `ms` ago, so it is due,
    /// and the timer's step run.
    fn past(a: &mut App, ms: i64) {
        a.talk.as_mut().unwrap().age(ms);
        a.talk_tick();
    }

    /// A pick run out: its row held, the empty beat.
    fn finish_pick(a: &mut App) {
        for ms in [talk::PICK_HELD_MS, talk::PICK_BEAT_MS] {
            past(a, ms);
        }
    }

    /// The turn on show held out, and the empty box after it.
    fn next_turn(a: &mut App) {
        let hold = talk::hold_ms(a.talk.as_ref().unwrap().turn().chars().count());
        past(a, hold);
        if a.talk.is_some() {
            past(a, talk::TALK_GAP_MS);
        }
    }

    /// A click on the character: pressed on its hit, let go unmoved.
    fn click_character(a: &mut App) {
        a.mascot_press = true;
        let at = a.pos[super::super::PANEL];
        a.drag = Some(Drag::Move {
            mx: at.0,
            my: at.1,
            x: at.0,
            y: at.1,
        });
        a.end_drag();
    }

    /// A plain click on the character opens the hub, with the lines muted
    /// too, and never pokes; a second click shuts it. A drag is no click.
    #[test]
    fn a_plain_click_on_the_character_opens_the_hub_and_a_second_closes_it() {
        let mut a = talk_app("talk-click");
        a.lines.mute(i64::MAX / 2);
        click_character(&mut a);
        assert_eq!(a.talk.as_ref().map(|t| t.node.as_str()), Some("hub"));
        assert!(a.said.is_none(), "no poke said");
        click_character(&mut a);
        assert!(a.talk.is_none(), "the second click toggles it shut");
        // a press that moved the panel is a drag, not a click
        a.mascot_press = true;
        let at = a.pos[super::super::PANEL];
        a.drag = Some(Drag::Move {
            mx: at.0,
            my: at.1,
            x: at.0 + 9,
            y: at.1,
        });
        a.end_drag();
        assert!(a.talk.is_none());
    }

    /// Not in Panel view or folded, not over a scene's box, not with the
    /// panel hidden.
    /// The week's 5% step opens the skin's weekly node with no hub, its
    /// slots filled; not muted, not over a talk, not off the stage, and not
    /// for a skin with no such node.
    #[test]
    fn the_weeks_step_opens_the_weekly_talk() {
        let mut a = talk_app("talk-weekly");
        let u = events::Usage {
            provider: "Claude".into(),
            window: "week".into(),
            percent: 40,
            limited: false,
            resets_at: None,
        };
        assert!(!a.talk_weekly(&u), "the test skin has no weekly node");
        a.dialog = talk::load(
            &json!({
                "say": "Hello.",
                "rows": [{"t": "Bye", "kind": "main", "go": "bye"}],
                "nodes": {
                    "bye": {"say": "Later."},
                    "weekly": {"say": "{provider} weekly: {percent}%."}
                }
            }),
            "test",
        )
        .unwrap();
        a.lines.mute(ui::epoch_ms() + 60_000);
        assert!(!a.talk_weekly(&u), "muted");
        a.lines.mute(0);
        a.st.disguise = Some(0);
        assert!(!a.talk_weekly(&u), "off the stage");
        // folded, Character view keeps its stage
        a.st.disguise = None;
        a.st.collapsed = true;
        assert!(a.talk_weekly(&u));
        let t = a.talk.as_ref().unwrap();
        assert_eq!(
            (t.node.as_str(), t.turn()),
            ("weekly", "Claude weekly: 40%.")
        );
        assert!(!a.talk_weekly(&u), "over a talk");
    }

    #[test]
    fn the_hub_opens_only_on_the_stage() {
        let mut a = talk_app("talk-gates");
        a.st.collapsed = true;
        assert!(a.talk_open(), "folded, the stage is still up");
        a.talk_close();
        a.st.collapsed = false;
        a.st.disguise = Some(0);
        assert!(!a.talk_open());
        a.st.disguise = None;
        a.cue = Some(super::super::cue::Cues::new(a.data.join("scene")));
        assert!(!a.talk_open());
        a.cue = None;
        a.shown = false;
        a.mascot_press = true;
        a.drag = Some(Drag::Move {
            mx: 0,
            my: 0,
            x: a.pos[super::super::PANEL].0,
            y: a.pos[super::super::PANEL].1,
        });
        a.end_drag();
        assert!(a.talk.is_none(), "a hidden panel takes no click");
        assert!(a.talk_open());
    }

    /// The box is the talk's: keyed by the node count, the rows on the
    /// hub's last turn, in the skin's voice; a pick
    /// holds the box and its rows, then the rows are cut and the box is
    /// empty, then the node starts.
    #[test]
    fn the_box_is_the_talks_and_a_pick_runs_its_stages() {
        let mut a = talk_app("talk-box");
        assert!(a.talk_open());
        show(&mut a);
        let c = a.talk_content().unwrap();
        assert_eq!(c.key, "talk:1");
        assert_eq!(c.text, "Hello.");
        assert!(!c.more);
        assert_eq!(
            c.replies
                .iter()
                .map(|r| r.label.as_str())
                .collect::<Vec<_>>(),
            ["About", "Bye"]
        );
        assert!(c.replies[0].primary && !c.replies[1].primary);
        assert_eq!(c.label, a.anim.skin().voice());
        assert_eq!(a.say_drawn()["key"], json!("talk:1"));

        // the picked row stays lit, the box and its rows as they were
        a.say_pick(0);
        assert_eq!(a.talk.as_ref().map(|t| t.node.as_str()), Some("hub"));
        assert_eq!(a.talk.as_ref().and_then(|t| t.picked()), Some(0));
        let c = a.talk_content().unwrap();
        assert_eq!((c.key.as_str(), c.text.as_str()), ("talk:1", "Hello."));
        assert_eq!(c.replies.len(), 2);
        assert_eq!(c.lit, Some(0));
        show(&mut a);
        assert_eq!(a.say_drawn()["replies"], json!(["About", "Bye"]));
        // then the rows are cut and the box is empty
        past(&mut a, talk::PICK_HELD_MS);
        let c = a.talk_content().unwrap();
        assert_eq!(c.key, "talk:1");
        assert!(c.text.is_empty() && c.label.is_empty() && c.replies.is_empty());
        show(&mut a);
        assert_eq!(a.say_drawn()["replies"], json!([]));
        // then the scene starts: V says the row first
        past(&mut a, talk::PICK_BEAT_MS);
        assert_eq!(a.talk.as_ref().map(|t| t.node.as_str()), Some("about"));
        show(&mut a);
        let c = a.talk_content().unwrap();
        assert_eq!(
            (c.key.as_str(), c.label.as_str(), c.text.as_str()),
            ("talk:2", "V", "About")
        );
        assert!(!c.more && c.replies.is_empty());
    }

    /// A turn before the last keeps the room its rows will need, so the box
    /// does not change sides when they come.
    #[test]
    fn an_early_turn_keeps_room_for_the_rows() {
        let mut a = talk_app("talk-room");
        a.dialog = talk::load(
            &json!({
                "say": ["Hello.", "Well?"],
                "you": "V",
                "mood": "idle",
                "rows": [
                    {"t": "About", "kind": "main", "go": "bye"},
                    {"t": "Bye", "kind": "optional", "go": "bye"}
                ],
                "nodes": {"bye": {"say": "Later."}}
            }),
            "test",
        )
        .unwrap();
        assert!(a.talk_open());
        let c = a.talk_content().unwrap();
        assert_eq!((c.text.as_str(), c.replies.len()), ("Hello.", 0));
        assert_eq!(c.room.len(), 2);
        past(&mut a, talk::hold_ms(6));
        assert!(a.talk_content().unwrap().room.is_empty(), "the empty box");
        past(&mut a, talk::TALK_GAP_MS);
        let c = a.talk_content().unwrap();
        assert_eq!((c.text.as_str(), c.replies.len()), ("Well?", 2));
    }

    /// The empty box is no window, yet the talk's timer keeps running
    /// through it: it would stall there for good otherwise.
    #[test]
    fn the_timer_runs_through_the_empty_box() {
        let mut a = talk_app("talk-gap-timer");
        a.hud_shown = true;
        assert!(a.talk_open());
        show(&mut a);
        a.say_pick(0);
        past(&mut a, talk::PICK_HELD_MS);
        // the rows are cut: the box is empty and not shown
        a.set_say_shown(false);
        a.sync_speech();
        assert!(a.speech_timer.running(), "the beat before the node waits");
        a.speech_timer.stop();
        a.sync_speech();
        assert!(a.speech_timer.running());
    }

    /// The monologue: V's echo, the skin's box, V's turn, each its own
    /// speaker, an empty box between two, the chain on to "more", and the
    /// end of it closes the talk.
    #[test]
    fn the_monologue_runs_its_turns_and_the_end_of_the_chain_closes() {
        let mut a = talk_app("talk-mono");
        let voice = a.anim.skin().voice().to_string();
        assert!(a.talk_open());
        show(&mut a);
        a.say_pick(0);
        finish_pick(&mut a);
        let mut seen = Vec::new();
        while a.talk.is_some() {
            let c = a.talk_content().unwrap();
            assert!(!c.more);
            seen.push((c.key, c.label, c.text));
            // the box between two turns is empty, the key kept
            let hold = talk::hold_ms(a.talk.as_ref().unwrap().turn().chars().count());
            past(&mut a, hold);
            if let Some(c) = a.talk_content() {
                assert!(c.text.is_empty() && c.label.is_empty() && !c.more);
                assert_eq!(c.key, seen.last().unwrap().0);
                past(&mut a, talk::TALK_GAP_MS);
            }
        }
        let s = |k: &str, l: &str, t: &str| (k.to_string(), l.to_string(), t.to_string());
        assert_eq!(
            seen,
            [
                s("talk:2", "V", "About"),
                s("talk:2", &voice, "I am here."),
                s("talk:2", "V", "Oh."),
                s("talk:3", &voice, "That is all."),
            ]
        );
        show(&mut a);
        assert_eq!(
            a.say_drawn()["key"],
            json!(""),
            "the box falls back at once"
        );
    }

    /// A click on the box hurries the turn on show to the next, with no
    /// empty box; on the hub, waiting on a pick, it does nothing.
    #[test]
    fn a_click_on_the_box_hurries_the_turn() {
        let mut a = talk_app("talk-hurry");
        assert!(a.talk_open());
        show(&mut a);
        a.talk_click();
        assert_eq!(a.talk.as_ref().map(|t| t.node.as_str()), Some("hub"));
        a.say_pick(0);
        a.talk_click();
        assert_eq!(
            a.talk.as_ref().and_then(|t| t.picked()),
            Some(0),
            "not in a pick"
        );
        finish_pick(&mut a);
        a.talk_click();
        assert_eq!(a.talk_content().unwrap().text, "I am here.");
        a.talk_click();
        a.talk_click();
        assert_eq!(a.talk_content().unwrap().text, "That is all.", "the chain");
        a.talk_click();
        assert!(a.talk.is_none(), "the end");
    }

    /// Keys, clicks and a second pick do nothing while a pick runs.
    #[test]
    fn input_is_ignored_during_a_pick() {
        let mut a = talk_app("talk-ignore");
        assert!(a.talk_open());
        show(&mut a);
        a.say_pick(0);
        for stage in [talk::PICK_HELD_MS, talk::PICK_BEAT_MS] {
            show(&mut a);
            a.say_key(crate::hud::Key::Digit(2));
            a.say_key(crate::hud::Key::Down);
            a.say_key(crate::hud::Key::Enter);
            a.say_pick(1);
            a.say_hit("reply:1", "enter");
            a.say_hit("reply:1", "up");
            a.say_hit("speech", "up");
            let t = a.talk.as_ref().unwrap();
            assert_eq!((t.node.as_str(), t.picked()), ("hub", Some(0)), "{stage}");
            past(&mut a, stage);
        }
        assert_eq!(a.talk.as_ref().map(|t| t.node.as_str()), Some("about"));
    }

    /// A row whose node has no go: its one box is held, then the talk is
    /// over.
    #[test]
    fn a_node_with_no_go_closes_the_talk_after_its_last_box() {
        let mut a = talk_app("talk-bye");
        assert!(a.talk_open());
        show(&mut a);
        a.say_pick(1);
        finish_pick(&mut a);
        assert_eq!(a.talk.as_ref().map(|t| t.node.as_str()), Some("bye"));
        next_turn(&mut a);
        assert!(a.talk.is_some(), "the echo came first");
        next_turn(&mut a);
        assert!(a.talk.is_none());
        assert_eq!(a.say_drawn()["key"], json!(""));
    }

    /// What the panel has sent the host (overlay-cmd), a line each.
    fn sent(a: &App) -> usize {
        std::fs::read_to_string(a.data.join("overlay-cmd"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    /// A pick, by the drive or by the digit, writes no command and no
    /// answer to the ask: the talk is the character's own.
    #[test]
    fn a_talk_pick_writes_no_command() {
        let mut a = talk_app("talk-nocmd");
        a.snap =
            json!({ "header": { "ask": { "count": 1, "keys": ["c:1"], "at": ui::epoch_ms() } } })
                .into();
        assert!(a.talk_open());
        show(&mut a);
        a.drive_line("say-pick 0");
        assert_eq!(a.drawn()["talk"], json!("hub"), "held first");
        finish_pick(&mut a);
        assert_eq!(a.drawn()["talk"], json!("about"));
        assert_eq!(sent(&a), 0);
        a.talk_close();
        assert_eq!(
            a.say_content(ui::epoch_ms()).map(|c| c.key).as_deref(),
            Some("ask:c:1"),
            "the ask was not answered by a pick"
        );
    }

    /// The hub's rows wait for its line to be said, never with it: no
    /// key reaches them meanwhile, and a click on the box brings them at
    /// once. Windows' animations off, they wait just the same: the wait is
    /// pacing, not motion.
    #[test]
    fn the_rows_wait_for_the_line_and_a_box_click_brings_them() {
        for motion in [true, false] {
            let what = format!("animations {motion}");
            let mut a = talk_app(&format!("talk-rows-wait-{motion}"));
            a.motion = motion;
            a.hud_shown = true;
            assert!(a.talk_open());
            show(&mut a);
            let now = ui::epoch_ms();
            let said = now + crate::hud::rows_wait_ms("Hello.".len());
            assert!(
                a.rows_pending(now) && !a.say_waits(now),
                "{what}: not with the line"
            );
            assert!(a.say_waits(said + 50), "{what}: once it is said");
            assert!(a.say_timer.running(), "{what}: woken when they are due");
            a.say_key(crate::hud::Key::Enter);
            assert_eq!(
                a.talk.as_ref().and_then(|t| t.picked()),
                None,
                "{what}: no key meanwhile"
            );
            a.say_hit("speech", "up");
            let now = ui::epoch_ms();
            assert!(
                !a.rows_pending(now) && a.say_waits(now),
                "{what}: a click brings them"
            );
        }
    }

    /// A digit selects a row and Enter picks it, the node the drive's
    /// say-pick reaches.
    #[test]
    fn keys_pick_a_row_after_the_box_click() {
        let mut a = talk_app("talk-keys");
        assert!(a.talk_open());
        show(&mut a);
        a.say_hit("speech", "up");
        a.say_key(crate::hud::Key::Digit(2));
        assert_eq!(
            a.talk.as_ref().and_then(|t| t.picked()),
            None,
            "selected, not picked"
        );
        a.say_key(crate::hud::Key::Enter);
        assert_eq!(a.talk.as_ref().and_then(|t| t.picked()), Some(1));
        finish_pick(&mut a);
        assert_eq!(a.drawn()["talk"], json!("bye"));
        let mut b = talk_app("talk-keys-drive");
        assert!(b.talk_open());
        show(&mut b);
        b.drive_line("say-pick 1");
        finish_pick(&mut b);
        assert_eq!(b.drawn()["talk"], json!("bye"));
    }

    /// The talk's box goes over a skin line and the ask; a close gives the
    /// box back to the ask at once, the skin's line not played again.
    #[test]
    fn the_talk_outranks_a_skin_line_and_the_ask_comes_back_after() {
        let mut a = talk_app("talk-outranks");
        let now = ui::epoch_ms();
        a.snap = json!({ "header": { "ask": { "count": 1, "keys": ["c:1"], "at": now } } }).into();
        let key = |a: &mut App| a.say_content(now).map(|c| c.key);
        a.said = Some(super::super::SaidSlot {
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
        a.speech = crate::speech::Speech::new("Hello.", now, 0);
        assert_eq!(key(&mut a).as_deref(), Some("line:"));
        assert!(a.talk_open());
        assert_eq!(key(&mut a).as_deref(), Some("talk:1"));
        show(&mut a);
        a.talk_close();
        assert_eq!(a.say_drawn()["key"], json!(""), "cut at once");
        assert_eq!(key(&mut a).as_deref(), Some("ask:c:1"));
    }

    /// A scene's box is the scene's: the hub does not open under it, and a
    /// scene's say closes one open.
    #[test]
    fn a_scene_outranks_the_talk_and_no_hub_opens_under_a_scene() {
        let mut a = talk_app("talk-scene");
        a.cue = Some(super::super::cue::Cues::new(a.data.join("scene")));
        assert!(a.cue_line(r#"say {"text":"Hi."}"#, ui::epoch_ms()));
        a.mascot_press = true;
        let at = a.pos[super::super::PANEL];
        a.drag = Some(Drag::Move {
            mx: at.0,
            my: at.1,
            x: at.0,
            y: at.1,
        });
        a.end_drag();
        assert!(a.talk.is_none(), "the click does nothing");
        assert!(
            a.say_content(ui::epoch_ms())
                .unwrap()
                .key
                .starts_with("scene:")
        );
    }

    /// Hiding and Panel view each end it; folding Character view keeps it.
    #[test]
    fn hiding_and_panel_view_close_the_talk_a_fold_keeps_it() {
        let mut a = talk_app("talk-hide");
        assert!(a.talk_open());
        a.sync_shown();
        assert!(!a.shown, "no snapshot yet: the panel is not wanted");
        assert!(a.talk.is_none(), "hidden");
        assert!(a.talk_open());
        a.set_collapsed(true);
        assert!(a.talk.is_some(), "folded");
        a.set_collapsed(false);
        a.disguise("on");
        assert!(a.talk.is_none(), "Panel view");
    }

    /// Its mood is the face's while it is open (the spec's `the_nodes_mood_is_worn`).
    #[test]
    fn the_nodes_mood_is_worn() {
        let mut a = talk_app("talk-mood");
        assert!(a.talk_open());
        show(&mut a);
        a.say_pick(0);
        finish_pick(&mut a);
        a.sync_mood();
        assert_eq!(a.anim.mood(), Mood::Pleased);
        a.talk_close();
        a.sync_mood();
        assert_ne!(a.anim.mood(), Mood::Pleased);
    }

    /// While it is open no line speaks; the skin line on the slot went
    /// when it opened and the slot is free after.
    #[test]
    fn no_line_speaks_while_the_talk_is_open() {
        let mut a = talk_app("talk-quiet");
        a.said = Some(super::super::SaidSlot {
            id: String::new(),
            said: crate::panel::Said {
                kind: "line".into(),
                tone: "dim".into(),
                text: "x".into(),
                about: String::new(),
                word: "Z".into(),
            },
            until: std::time::Instant::now() + std::time::Duration::from_secs(9),
        });
        assert!(a.talk_open());
        assert!(a.said.is_none(), "the line is off the slot");
        a.lines_tick(std::time::Instant::now());
        a.clock_lines();
        assert!(a.said.is_none());
    }

    /// The closes: the panel hiding, a scene arriving; the box falls back at
    /// once.
    #[test]
    fn the_closes_end_the_talk_and_the_box_with_it() {
        let mut a = talk_app("talk-closes");
        assert!(a.talk_open());
        show(&mut a);
        a.set_hidden(true);
        assert!(a.talk.is_none());
        assert_eq!(a.say_drawn()["key"], json!(""));

        a.st.hidden = false;
        a.shown = true;
        assert!(a.talk_open());
        a.cue = Some(super::super::cue::Cues::new(a.data.join("scene")));
        assert!(a.cue_line(r#"say {"name":"Z","text":"Hi."}"#, ui::epoch_ms()));
        assert!(a.talk.is_none(), "a scene's box takes the stage");
        // and a mood or a clear cue does not
        a.cue = None;
        assert!(a.talk_open());
        a.cue = Some(super::super::cue::Cues::new(a.data.join("scene")));
        assert!(a.cue_line("mood sad", ui::epoch_ms()));
        assert!(a.talk.is_some());
        a.cue = None;

        a.talk_close();
        assert!(a.talk.is_none());
    }

    /// A skin worn anew shuts the talk and reads the new skin's dialog.
    #[test]
    fn a_skin_worn_anew_closes_the_talk_and_reloads_the_dialog() {
        let mut a = talk_app("talk-wear");
        let own = a.dialog.clone();
        assert!(a.talk_open());
        a.wear_skin();
        assert!(a.talk.is_none(), "the old voice's hub is shut");
        assert_eq!(a.dialog, talk::dialog(a.anim.skin()));
        assert_ne!(a.dialog, own, "the worn skin's dialog, not the old one");
    }

    /// The poll's decision: a press outside the box and the character
    /// shuts it, one on either does not; Esc counts only with the keys
    /// here, being read system-wide.
    #[test]
    fn a_press_outside_or_esc_with_the_keys_here_shuts_the_talk() {
        assert!(shuts(false, false, Some(true)), "outside");
        assert!(!shuts(false, false, Some(false)), "on the box or character");
        assert!(!shuts(false, false, None), "no press");
        assert!(shuts(true, true, None), "Esc here");
        assert!(!shuts(true, false, None), "Esc in another app");
        assert!(!shuts(true, false, Some(false)));
    }

    /// The drive: `character-click` is the click through the real press and
    /// release, `talk-close` the Esc.
    #[test]
    fn the_drive_clicks_the_character_and_closes_the_talk() {
        let mut a = talk_app("talk-drive");
        a.drive = Some(a.data.join("drive"));
        a.built = Some(crate::panel::Built {
            prims: Vec::new(),
            width: 162.0,
            height: 60.0,
            items: Vec::new(),
            rows: 0,
            recent: 0,
            row_h: 0.0,
            recent_h: 0.0,
            line: 0.0,
            mascot: None,
            mascot_at: Some([10.0, 10.0, 40.0, 40.0]),
        });
        a.drive_line("character-click");
        assert_eq!(a.drawn()["talk"], json!("hub"));
        a.drive_line("talk-close");
        assert_eq!(a.drawn()["talk"], json!(null));
        a.drive_line("character-click");
        a.drive_line("character-click");
        assert_eq!(a.drawn()["talk"], json!(null), "toggled");
    }
}
