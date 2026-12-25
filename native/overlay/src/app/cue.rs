// The scene seam (native/SPEC.md, "The scene seam"): a director's file
// of lines, read every 120 ms as the drive's is (App::cue_poll), puts its
// own box up in Character view and holds the character's mood - a scripted
// scene, for a demo or a take. The file is CHATQ_PANEL_SCENE's, the scene
// on from the start; without it, `<data>/scene-in`, the scene on from its
// first file to an `end` (Demo mode: the live overlay, its real chats and
// settings, plays the director's lines). Unlike the drive, the real
// pointer, tray and hotkeys stay; while the scene is on the skin's, the
// clock's and the user's lines are off (App::lines_tick, App::clock_lines,
// App::user_line), so only the scene speaks.
//
// - `say <json>`: {name, text, replies: [{id, label, primary}], mood} - a
//   new box at once, over every other (App::say_content); its text's lines
//   are its turns, each up and read as a skin line's are (speech.rs), the
//   last held until the next say or a clear, its replies under the last
//   once it is said (App::rows_at). `name` empty is no name;
//   `mood` holds as `mood <name>` does.
// - `mood <name> [ms]`: that mood held for ms, or until the next mood;
//   `mood -` lets it go to the snapshot's.
// - `clear`: the box cut.
// - `end`: the scene off - its box cut, its mood let go, its patches gone,
//   the skin's lines back.
// - Demo mode's triggers (demo.rs): `patch <json>` lays data over the
//   host's snapshot, so the overlay's own code answers it (a gauge to 91%
//   and its u90 line); `unpatch` lets the patches go, the events watch
//   taking the real data back as no news; `lines on|off` lets the skin's
//   own lines speak in the scene, every event then forced past the
//   picker's gates; `fire <event> [words]` says one event now.
// - `drive <drive line>`: one of the drive's lines (App::drive_line - `hover
//   <key>`, `click <part>`, `key <id>`, `row-press` ...) acted on as the
//   pointer's: a hover brings a quest's card up, `key key:delete` or
//   `key key:archive` sends it away with its banner. The pointer it fakes
//   (App.fake) wins over the real one until `hover -` or the scene's `end`.
// A pick of reply i goes back as `scene <id>` in `scene-out` beside the
// file (App::say_pick) and ends the box, as the ask's does; a click on the
// box's last turn with no reply to pick, as `scene click`. Not overlay-cmd:
// the live host takes that file, so a director could not read it. A line it
// cannot read is logged and passed over.

use std::path::PathBuf;

use serde_json::Value;

use super::App;
use crate::hud::Reply;
use crate::skin::Mood;
use crate::{device, selflog, speech, ui};

/// The box's key, before its count: a pick of it is the director's.
pub(super) const KEY: &str = "scene:";
/// A picker's rows at most.
const ROWS: usize = 4;

/// A line of the director's.
#[derive(Debug, PartialEq)]
pub(super) enum Cue {
    Say(Said),
    /// a mood held, for so many ms or to the next; None lets it go
    Mood(Option<(Mood, Option<i64>)>),
    Clear,
    End,
    /// Demo mode's (demo.rs): data laid over the host's snapshot
    Patch(Value),
    Unpatch,
    /// the skin's own lines on or off while the scene is on
    Lines(bool),
    /// an event said now, about the row or window its words hold
    Fire(&'static str, String),
    /// a drive line (pointer.rs), the pointer's or a key's, acted on now
    Drive(String),
}

/// A `say`'s box.
#[derive(Debug, PartialEq)]
pub(super) struct Said {
    name: String,
    text: String,
    replies: Vec<Reply>,
    mood: Option<Mood>,
}

/// The box up: its count, so each say is a new one, its words and turns.
pub(super) struct Up {
    pub(super) n: u64,
    pub(super) name: String,
    pub(super) replies: Vec<Reply>,
    /// None for a box with no words
    pub(super) speech: Option<speech::Speech>,
}

/// The scene's state: its file, the box up and the mood held, until when
/// (epoch ms; None to the next mood); stuck while the file cannot be taken.
pub(super) struct Cues {
    path: PathBuf,
    pub(super) up: Option<Up>,
    n: u64,
    held: Option<(Mood, Option<i64>)>,
    stuck: bool,
    /// Demo mode's patches, stamped (demo::stamp), in order
    pub(super) patches: Vec<Value>,
    /// the skin's own lines speak in the scene (`lines on`, or a `fire`)
    pub(super) lines: bool,
    began: i64,
    /// the scene as the desk device's link is told it
    share: device::demo::Share,
}

fn mood_of(name: &str) -> Result<Mood, String> {
    Mood::parse(name).ok_or_else(|| format!("no such mood: {name}"))
}

fn said_of(v: &Value) -> Result<Said, String> {
    let o = v.as_object().ok_or("say: not a JSON object")?;
    let text = |k: &str| match o.get(k) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(format!("say: {k} is not a string")),
    };
    let rows = match o.get("replies") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(_) => return Err("say: replies is not a list".into()),
    };
    if rows.len() > ROWS {
        return Err(format!("say: {} replies, {ROWS} at most", rows.len()));
    }
    let replies = rows
        .iter()
        .map(|r| {
            let id = r.get("id").and_then(Value::as_str).unwrap_or("");
            let label = r.get("label").and_then(Value::as_str);
            let primary = match r.get("primary") {
                None | Some(Value::Null) => Some(false),
                Some(p) => p.as_bool(),
            };
            let word = !id.is_empty() && !id.contains(char::is_whitespace);
            match (label, primary) {
                (Some(label), Some(primary)) if word => Ok(Reply {
                    id: id.into(),
                    label: label.into(),
                    primary,
                }),
                _ => Err(
                    "say: a reply needs an id of one word, a label and a primary of true or false"
                        .to_string(),
                ),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mood = match o.get("mood") {
        None | Some(Value::Null) => None,
        Some(Value::String(m)) => Some(mood_of(m)?),
        Some(_) => return Err("say: mood is not a string".into()),
    };
    Ok(Said {
        name: text("name")?,
        text: text("text")?,
        replies,
        mood,
    })
}

/// A line read: its cue, or what is wrong with it.
pub(super) fn parse(line: &str) -> Result<Cue, String> {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    match word {
        "say" => {
            let v: Value = serde_json::from_str(rest).map_err(|e| format!("say: {e}"))?;
            Ok(Cue::Say(said_of(&v)?))
        }
        "mood" => {
            let mut parts = rest.split_whitespace();
            let (name, ms) = (parts.next(), parts.next());
            if parts.next().is_some() {
                return Err("mood: a name and ms at most".into());
            }
            match (name, ms) {
                (Some("-"), None) => Ok(Cue::Mood(None)),
                (Some(n), None) => Ok(Cue::Mood(Some((mood_of(n)?, None)))),
                (Some(n), Some(ms)) => {
                    let ms: i64 = ms
                        .parse()
                        .ok()
                        .filter(|&ms| ms > 0)
                        .ok_or_else(|| format!("mood: {ms} is not ms"))?;
                    Ok(Cue::Mood(Some((mood_of(n)?, Some(ms)))))
                }
                (None, _) => Err("mood: no mood".into()),
            }
        }
        "clear" if rest.is_empty() => Ok(Cue::Clear),
        "end" if rest.is_empty() => Ok(Cue::End),
        "patch" => {
            let v: Value = serde_json::from_str(rest).map_err(|e| format!("patch: {e}"))?;
            if !v.is_object() {
                return Err("patch: not a JSON object".into());
            }
            Ok(Cue::Patch(v))
        }
        "unpatch" if rest.is_empty() => Ok(Cue::Unpatch),
        "lines" => match rest {
            "on" => Ok(Cue::Lines(true)),
            "off" => Ok(Cue::Lines(false)),
            _ => Err("lines: on or off".into()),
        },
        "fire" => {
            let (id, m) = rest.split_once(' ').unwrap_or((rest, ""));
            let id = super::demo::FIRE
                .iter()
                .find(|&&f| f == id)
                .ok_or_else(|| format!("fire: no such event: {id}"))?;
            Ok(Cue::Fire(id, m.trim().to_string()))
        }
        "drive" if rest.is_empty() => Err("drive: no drive line".into()),
        "drive" => Ok(Cue::Drive(rest.to_string())),
        _ => Err(format!("no such line: {word}")),
    }
}

impl Cues {
    /// Under CHATQ_PANEL_SCENE only.
    pub(super) fn from_env() -> Option<Cues> {
        std::env::var_os("CHATQ_PANEL_SCENE")
            .filter(|v| !v.is_empty())
            .map(|v| Cues::new(PathBuf::from(v)))
    }

    pub(super) fn new(path: PathBuf) -> Cues {
        Cues {
            path,
            up: None,
            n: 0,
            held: None,
            stuck: false,
            patches: Vec::new(),
            lines: false,
            began: ui::epoch_ms(),
            share: device::demo::Share::default(),
        }
    }

    /// Where the picks go: `scene-out` beside the scene's file.
    pub(super) fn out(&self) -> PathBuf {
        self.path.with_file_name("scene-out")
    }

    /// The file's text, taken as the host takes overlay-cmd (Commands::take):
    /// renamed to `<file>.<pid>` first, read, deleted, so no line is acted
    /// on twice. Empty with no file; one that cannot be taken is left, tried
    /// again at each poll and said once. Read lossily, a BOM dropped, so
    /// bytes not UTF-8 are skipped lines, never a file stuck.
    fn take_file(&mut self) -> String {
        let mut take = self.path.clone().into_os_string();
        take.push(format!(".{}", std::process::id()));
        let take = PathBuf::from(take);
        let _ = std::fs::remove_file(&take);
        match std::fs::rename(&self.path, &take) {
            Ok(()) => self.stuck = false,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.stuck = false;
                return String::new();
            }
            Err(e) => {
                if !self.stuck {
                    selflog::line(&format!(
                        "ui scene: the file cannot be taken - tried again each poll: {e}"
                    ));
                }
                self.stuck = true;
                return String::new();
            }
        }
        let bytes = std::fs::read(&take).unwrap_or_else(|e| {
            selflog::line(&format!("ui scene: the file cannot be read: {e}"));
            Vec::new()
        });
        let _ = std::fs::remove_file(&take);
        let text = String::from_utf8_lossy(&bytes);
        text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()
    }

    /// A cue acted on at `now`, epoch ms. True if it put a box up: the
    /// scene owns the box then, and the dialog (dialog.rs) gives it up.
    pub(super) fn take(&mut self, c: Cue, now: i64) -> bool {
        match c {
            Cue::Say(s) => {
                self.n += 1;
                if let Some(m) = s.mood {
                    self.held = Some((m, None));
                }
                self.up = Some(Up {
                    n: self.n,
                    name: s.name,
                    replies: s.replies,
                    speech: speech::Speech::new(&s.text, now, 0),
                });
                true
            }
            Cue::Mood(m) => {
                self.held = m.map(|(m, ms)| (m, ms.map(|ms| now + ms)));
                false
            }
            Cue::Clear => {
                self.up = None;
                false
            }
            Cue::Lines(on) => {
                self.lines = on;
                false
            }
            // the App's to act on (App::cue_line): the snapshot, the picker
            Cue::End | Cue::Patch(_) | Cue::Unpatch | Cue::Fire(..) | Cue::Drive(_) => false,
        }
    }

    /// The mood held at `now`, if any.
    pub(super) fn held(&self, now: i64) -> Option<Mood> {
        self.held
            .filter(|(_, until)| until.is_none_or(|t| now < t))
            .map(|(m, _)| m)
    }

    /// The scene for the desk device (device/demo.rs).
    fn share(&mut self, data: &std::path::Path, now: i64) {
        let say = self.up.as_ref().and_then(|u| {
            Some(device::demo::Say {
                n: u.n,
                name: u.name.clone(),
                text: u.speech.as_ref()?.turns().join("\n"),
            })
        });
        let scene = device::demo::Scene {
            began: self.began,
            lines: self.lines,
            mood: self.held(now).map(|m| m.as_str().to_string()),
            say,
            fires: Vec::new(),
        };
        self.share.put(data, scene, &self.patches, now);
    }

    /// A held mood run out by `now` let go: true if one was.
    fn expire(&mut self, now: i64) -> bool {
        self.held
            .take_if(|(_, until)| until.is_some_and(|t| now >= t))
            .is_some()
    }
}

impl App {
    /// The scene's file's lines, each acted on once, the file taken
    /// (Cues::take_file) - and a held mood run out let go; drawn anew if
    /// either. With no scene on, a `<data>/scene-in` come turns one on.
    pub(super) fn cue_poll(&mut self) {
        if self.cue.is_none() {
            let live = self.data.join("scene-in");
            if !live.exists() {
                return;
            }
            selflog::line("ui scene: on (scene-in)");
            self.cue = Some(Cues::new(live));
        }
        let Some(q) = self.cue.as_mut() else { return };
        let now = ui::epoch_ms();
        let mut acted = q.expire(now);
        let text = q.take_file();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            acted |= self.cue_line(line, now);
        }
        if let Some(q) = self.cue.as_mut() {
            q.share(&self.data, now);
        }
        if acted {
            self.redraw();
        }
    }

    /// One line acted on: false for one it cannot read, logged.
    pub(super) fn cue_line(&mut self, line: &str, now: i64) -> bool {
        let Some(q) = self.cue.as_mut() else {
            return false;
        };
        let word = line.split(' ').next().unwrap_or("");
        match parse(line) {
            Ok(Cue::End) => {
                selflog::line("ui scene: end");
                let boxed = q.up.is_some();
                let patched = !q.patches.is_empty();
                self.cue = None;
                device::demo::over(&self.data);
                // the real pointer comes back; a scene's fake one would
                // hold the card up with nobody to move it
                self.fake = None;
                if boxed {
                    self.say.cut();
                    self.say_wake();
                }
                if patched {
                    self.resnap(true);
                }
                true
            }
            Ok(Cue::Patch(p)) => {
                selflog::line("ui scene: patch");
                q.patches.push(super::demo::stamp(p, now));
                self.resnap(false);
                true
            }
            Ok(Cue::Unpatch) => {
                selflog::line("ui scene: unpatch");
                q.patches.clear();
                self.resnap(true);
                true
            }
            Ok(Cue::Fire(id, m)) => {
                // a fired line is heard: the skin's lines on from here
                q.lines = true;
                q.share.fire(id, &m, now);
                self.demo_fire(id, &m);
                true
            }
            Ok(Cue::Drive(d)) => {
                selflog::line(&format!(
                    "ui scene: drive {}",
                    d.split(' ').next().unwrap_or("")
                ));
                self.drive_line(&d);
                true
            }
            Ok(c) => {
                selflog::line(&format!("ui scene: {word}"));
                if q.take(c, now) && self.talk.is_some() {
                    self.talk_close();
                }
                true
            }
            Err(e) => {
                selflog::line(&format!("ui scene: {e}; skipped"));
                false
            }
        }
    }

    /// The turns on show: a scene's box's, else the skin line's.
    pub(super) fn turns(&mut self) -> Option<&mut speech::Speech> {
        match self.cue.as_mut().and_then(|q| q.up.as_mut()) {
            Some(up) => up.speech.as_mut(),
            None => self.speech.as_mut(),
        }
    }

    /// A click on a scene's box: its next turn, else - no reply to pick -
    /// `scene click`. False with no scene box up: the skin line's click.
    pub(super) fn cue_click(&mut self) -> bool {
        let Some(up) = self.cue.as_mut().and_then(|q| q.up.as_mut()) else {
            return false;
        };
        let now = ui::epoch_ms();
        let next = up.speech.as_mut().is_some_and(|sp| {
            sp.settle(now);
            sp.click(now) == speech::Click::Next
        });
        if next {
            self.redraw();
        } else if up.replies.is_empty() {
            self.cue_send("click");
        }
        true
    }

    /// A scene on with the skin's lines off (no `lines on`): the skin's,
    /// the clock's and the user's lines are not said.
    pub(super) fn scene_mutes(&self) -> bool {
        self.cue.as_ref().is_some_and(|q| !q.lines)
    }

    /// A scene the dialog must not open over: its lines off, or its box up.
    pub(super) fn scene_boxed(&self) -> bool {
        self.cue
            .as_ref()
            .is_some_and(|q| !q.lines || q.up.is_some())
    }

    /// `scene <what>` for the director, in `scene-out` (Cues::out).
    pub(super) fn cue_send(&self, what: &str) {
        if let Some(q) = self.cue.as_ref() {
            crate::cmdline::send_to(&q.out(), &format!("scene {what}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_800_000_000_000;

    fn row(id: &str, label: &str, primary: bool) -> Reply {
        Reply {
            id: id.into(),
            label: label.into(),
            primary,
        }
    }

    /// A say's box: its name, words, up to four replies and a mood; a name,
    /// replies and a mood left out are none, a primary left out false.
    #[test]
    fn a_say_line_reads_its_box() {
        let c = parse(
            r#"say {"name":"Ada","text":"Two.\nTurns.","replies":[{"id":"yes","label":"Yes","primary":true},{"id":"no","label":"No"}],"mood":"smug"}"#,
        );
        assert_eq!(
            c,
            Ok(Cue::Say(Said {
                name: "Ada".into(),
                text: "Two.\nTurns.".into(),
                replies: vec![row("yes", "Yes", true), row("no", "No", false)],
                mood: Some(Mood::Smug),
            }))
        );
        assert_eq!(
            parse(r#"say {"text":"Hi."}"#),
            Ok(Cue::Say(Said {
                name: String::new(),
                text: "Hi.".into(),
                replies: Vec::new(),
                mood: None,
            }))
        );
    }

    /// Mood and clear lines; `mood -` lets go.
    #[test]
    fn mood_and_clear_lines_read() {
        assert_eq!(
            parse("mood angry"),
            Ok(Cue::Mood(Some((Mood::Angry, None))))
        );
        assert_eq!(
            parse("mood scared 2500"),
            Ok(Cue::Mood(Some((Mood::Scared, Some(2500)))))
        );
        assert_eq!(parse("mood -"), Ok(Cue::Mood(None)));
        assert_eq!(parse("clear"), Ok(Cue::Clear));
        assert_eq!(parse("end"), Ok(Cue::End));
        assert!(parse("end now").is_err());
        assert_eq!(
            parse(r#"patch {"only":true}"#),
            Ok(Cue::Patch(serde_json::json!({"only":true})))
        );
        assert!(parse("patch [1]").is_err());
        assert_eq!(parse("unpatch"), Ok(Cue::Unpatch));
        assert_eq!(parse("lines on"), Ok(Cue::Lines(true)));
        assert!(parse("lines maybe").is_err());
        assert_eq!(
            parse("fire done billing api"),
            Ok(Cue::Fire("done", "billing api".into()))
        );
        assert!(parse("fire nope").is_err());
        assert_eq!(
            parse("drive hover demo:x"),
            Ok(Cue::Drive("hover demo:x".into()))
        );
        assert_eq!(
            parse("drive key key:delete"),
            Ok(Cue::Drive("key key:delete".into()))
        );
        assert!(parse("drive").is_err());
        assert!(parse("drive  ").is_err());
    }

    /// A scene's `drive` line is the drive's: the pointer it fakes is the
    /// one the panel reads with no drive seam, and `hover -` or `end` lets
    /// it go. A drive line with no word of the drive's is logged, passed over.
    #[test]
    fn a_drive_line_moves_the_pointer_and_end_lets_it_go() {
        let mut a = super::super::test_app("scene-drive");
        assert!(a.drive.is_none());
        a.cue = Some(Cues::new(PathBuf::new()));
        let now = ui::epoch_ms();
        assert!(a.cue_line("drive hover bar", now));
        assert!(a.fake.is_some());
        assert_eq!(a.cursor(), a.fake);
        assert!(a.cue_line("drive hover -", now));
        assert!(a.fake.is_none());
        assert!(a.cue_line("drive hover bar", now));
        assert!(a.cue_line("end", now));
        assert!(a.fake.is_none());
        a.cue = Some(Cues::new(PathBuf::new()));
        assert!(!a.cue_line("drive", now), "no drive line: skipped");
    }

    /// A line it cannot read is an error, never a panic: not JSON, the
    /// wrong shapes, five replies, a reply with no id or a two-word one, a
    /// mood the skins have not, ms not a count, a word it has not.
    #[test]
    fn a_bad_line_is_an_error() {
        for line in [
            "say",
            "say {",
            "say []",
            r#"say {"text":3}"#,
            r#"say {"text":"a","replies":{}}"#,
            r#"say {"text":"a","replies":[{"label":"x"}]}"#,
            r#"say {"text":"a","replies":[{"id":"a b","label":"x"}]}"#,
            r#"say {"text":"a","replies":[{"id":"a","label":"x","primary":"yes"}]}"#,
            r#"say {"text":"a","replies":[{"id":"1","label":"1"},{"id":"2","label":"2"},{"id":"3","label":"3"},{"id":"4","label":"4"},{"id":"5","label":"5"}]}"#,
            r#"say {"text":"a","mood":"glum"}"#,
            "mood",
            "mood glum",
            "mood smug soon",
            "mood smug 0",
            "mood smug -5",
            "mood smug 10 20",
            "clear now",
            "dance",
            "",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
    }

    /// Each say is a new box, its count up; its mood held to the next; a
    /// clear cuts the box and keeps the mood.
    #[test]
    fn each_say_is_a_new_box() {
        let mut q = Cues::new(PathBuf::new());
        let say = |t: &str| parse(&format!(r#"say {{"text":"{t}","mood":"pleased"}}"#)).unwrap();
        q.take(say("One."), T);
        q.take(say("One."), T + 1);
        let up = q.up.as_ref().unwrap();
        assert_eq!((up.n, up.speech.as_ref().unwrap().part()), (2, "One."));
        assert_eq!(q.held(T + 3_600_000), Some(Mood::Pleased));
        q.take(Cue::Clear, T + 2);
        assert!(q.up.is_none());
        assert_eq!(q.held(T + 2), Some(Mood::Pleased));
    }

    /// A mood with ms holds that long, then lets go once; with none, until
    /// the next; `mood -` at once.
    #[test]
    fn a_held_mood_runs_its_ms_or_to_the_next() {
        let mut q = Cues::new(PathBuf::new());
        q.take(parse("mood angry 1000").unwrap(), T);
        assert_eq!(q.held(T + 999), Some(Mood::Angry));
        assert_eq!(q.held(T + 1000), None);
        assert!(!q.expire(T + 999));
        assert!(q.expire(T + 1000));
        assert!(!q.expire(T + 1000));
        q.take(parse("mood smug").unwrap(), T);
        assert!(!q.expire(T + 86_400_000));
        assert_eq!(q.held(T + 86_400_000), Some(Mood::Smug));
        q.take(parse("mood -").unwrap(), T);
        assert_eq!(q.held(T), None);
    }

    /// The character wears a held mood over the snapshot's, a say's own
    /// too, and the snapshot's again once `mood -` lets it go.
    #[test]
    fn a_held_mood_wins_over_the_state_mood() {
        let mut a = super::super::test_app("scene-mood");
        a.snap = serde_json::json!({ "rows": [{ "key": "s:1", "status": "busy" }] }).into();
        a.sync_mood();
        assert_eq!(a.anim.mood(), Mood::Ready);
        a.cue = Some(Cues::new(PathBuf::new()));
        let now = ui::epoch_ms();
        assert!(a.cue_line("mood angry", now));
        a.sync_mood();
        assert_eq!(a.anim.mood(), Mood::Angry);
        assert!(a.cue_line(r#"say {"text":"Hm.","mood":"smug"}"#, now));
        a.sync_mood();
        assert_eq!(a.anim.mood(), Mood::Smug);
        assert!(a.cue_line("mood -", now));
        a.sync_mood();
        assert_eq!(a.anim.mood(), Mood::Ready);
    }

    /// In a scene the skin's lines are off: a line the picker would say at
    /// once - the unmask's, forced - is not said; out of one, it is.
    #[test]
    fn a_scene_silences_the_skins_lines() {
        let mut a = super::super::test_app("scene-silence");
        a.cue = Some(Cues::new(PathBuf::new()));
        let at = crate::pick::At {
            ms: ui::epoch_ms(),
            wall: &crate::clock::local_wall,
        };
        let words = crate::pick::Words::of(a.anim.skin(), &a.phrases);
        a.lines.emit(
            crate::events::Ev {
                id: "unmask",
                count: 1,
                n: Some(3),
                minutes: Some(3),
                user: true,
                force: true,
                ..crate::events::Ev::default()
            },
            &words,
            &at,
        );
        a.lines_tick(std::time::Instant::now());
        assert!(a.said.is_none() && a.line.is_none());
        a.cue = None;
        a.lines_tick(std::time::Instant::now());
        assert!(a.said.as_ref().is_some_and(|x| x.said.kind == "line"));
    }
}
