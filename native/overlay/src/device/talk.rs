// The device's lines and question menu (docs/desk-device-spec.md 9.5, 9.6):
// the link's own events::Watch and pick::Engine over each second's snapshot,
// the line on show on the device, and the talk::Talk its tap on the character
// opens, over the worn skin's words. `Lines` lives across sessions (link.rs's
// Ctx). It touches no socket and no clock: the time and the snapshot come in,
// the bodies to send go out. The panel picks and talks apart (app.rs
// lines_tick, app/dialog.rs).
//
// The bodies are pinned by native/vectors/device-talk.json, which the
// firmware reads too.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::demo;
use crate::pick::{self, Chatter, Pri};
use crate::talk::{self, Facts, Step, Talk};
use crate::{clock, events, mood, selflog, skin, speech};

/// The hub waiting on a pick closes by itself after this.
const HUB_MS: i64 = 60_000;

/// Not fed for longer than this - no session, a stale file - what happened
/// meanwhile is old news: a short drop of the WiFi is not.
const GAP_MS: i64 = 60_000;

/// A scene's box stays until its next: as long as a P1 is held.
const SCENE_MS: i64 = 12 * 60 * 60 * 1000;

/// The link's own picker state, beside the panel's skin-state.json.
const STATE: &str = "device-skin-state.json";

/// The pack the lines and the talk are worded by.
struct Worn {
    id: String,
    skin: skin::Skin,
    phrases: mood::Phrases,
    dialog: talk::Dialog,
}

impl Worn {
    fn load(data: &std::path::Path, id: &str) -> Worn {
        let skin = skin::load_or_default(data, id);
        Worn {
            id: id.to_string(),
            phrases: mood::Phrases::of(&skin),
            dialog: talk::dialog(&skin),
            skin,
        }
    }
}

/// The line on show on the device; `line` None for a scene's, which the
/// engine knows nothing of.
struct Live {
    id: i64,
    line: Option<pick::Line>,
    end: i64,
}

/// The talk under way.
struct Open {
    talk: Talk,
    /// when the hub waiting on a pick gives up
    give_up: Option<i64>,
}

pub struct Lines {
    data: PathBuf,
    engine: pick::Engine,
    watch: events::Watch,
    /// the last tick
    fed: i64,
    worn: Option<Worn>,
    live: Option<Live>,
    said_id: i64,
    open: Option<Open>,
    /// the last `talk`'s `n`: a pick or a next for any other is stale
    n: u64,
    /// the mood of the last `snap`, for a talk with none of its own
    pub snap_mood: String,
    /// Demo mode's scene, while one is on
    pub scene: Option<demo::Scene>,
    /// the scene and the box of it last said
    shown: Option<(i64, u64)>,
    /// the scene and the fire of it last taken
    fired: (i64, u64),
}

impl Lines {
    /// The state read back, `chatter` over what it holds.
    pub fn new(data: PathBuf, chatter: Option<Chatter>, seed: u64, now: i64) -> Lines {
        let mut st = pick::State::read(&data.join(STATE));
        st.chatter = chatter.unwrap_or_else(|| own_chatter(&data));
        Lines {
            engine: pick::Engine::new(st, seed, now),
            data,
            watch: events::Watch::default(),
            fed: now,
            worn: None,
            live: None,
            said_id: 0,
            open: None,
            n: 0,
            snap_mood: mood_word(skin::Mood::Idle),
            scene: None,
            shown: None,
            fired: (0, 0),
        }
    }

    /// `device.chatter` as set, else the overlay's own level.
    pub fn set_chatter(&mut self, chatter: Option<Chatter>) {
        self.engine.st.chatter = chatter.unwrap_or_else(|| own_chatter(&self.data));
        self.engine.dirty = true;
    }

    /// The skin the device wears: loaded anew when it changed, which ends a
    /// talk and a line in the old voice.
    pub fn wear(&mut self, id: &str, now: i64) -> Vec<String> {
        if self.worn.as_ref().is_some_and(|w| w.id == id) {
            return Vec::new();
        }
        self.worn = Some(Worn::load(&self.data, id));
        let mut out: Vec<String> = self.close().into_iter().collect();
        if let Some(l) = self.live.take() {
            out.push(say_end_body(l.id));
            self.ended(&l, now);
        }
        // a scene's box is said again in the new skin
        self.shown = None;
        out
    }

    /// `l` gone from the device: the engine told, if the line was its own.
    fn ended(&mut self, l: &Live, now: i64) {
        if l.line.is_some() {
            self.engine.ended(&at(now));
            self.save(now);
        }
    }

    /// The real data back from under a demo's patches: taken as said.
    pub fn quiet(&mut self, snap: &Value, now: i64) {
        let _ = self.watch.diff(&events::Look::of(snap), now);
    }

    /// The scene's box, if it is another than the last said: over the talk
    /// and the line on show, and gone when the scene lets it go.
    fn scene_say(&mut self, now: i64) -> Vec<String> {
        let want = self
            .scene
            .as_ref()
            .and_then(|s| Some((s.began, s.say.clone()?, s.mood.clone())));
        let key = want.as_ref().map(|(began, say, _)| (*began, say.n));
        if key == self.shown {
            return Vec::new();
        }
        self.shown = key;
        let mut out = Vec::new();
        if want.is_some() {
            out.extend(self.close());
        }
        if let Some(l) = self.live.take_if(|l| want.is_some() || l.line.is_none()) {
            out.push(say_end_body(l.id));
            self.ended(&l, now);
        }
        if let (Some((_, say, mood)), Some(worn)) = (want, &self.worn) {
            let max = pick::Words::of(&worn.skin, &worn.phrases).max;
            if let Some(sp) = speech::Speech::new(&say.text, now, SCENE_MS) {
                let sp = sp.boxed(max);
                self.said_id += 1;
                out.push(say_body(
                    self.said_id,
                    mood.as_deref().unwrap_or(&self.snap_mood),
                    &say.name,
                    Pri::Sys,
                    0,
                    SCENE_MS,
                    sp.boxes(),
                ));
                self.live = Some(Live {
                    id: self.said_id,
                    line: None,
                    end: now + SCENE_MS,
                });
            }
        }
        out
    }

    /// The worn pack's files changed (transfer.rs): its words read again.
    pub fn reload(&mut self) {
        if let Some(w) = &self.worn {
            self.worn = Some(Worn::load(&self.data, &w.id));
        }
    }

    /// The second's look at a snapshot that is not stale: its events offered
    /// to the engine, a line that moved on ended, the next one picked.
    pub fn tick(&mut self, snap: &Value, mood: &mut mood::State, now: i64) -> Vec<String> {
        let mut out = self.scene_say(now);
        let Some(worn) = &self.worn else {
            return out;
        };
        let at = at(now);
        // as in the overlay: a scene speaks alone, or has each of the skin's
        // lines said, not diced (App::scene_mutes, App::lines_taken)
        let muted = self.scene.as_ref().is_some_and(|s| !s.lines);
        let force = self.scene.as_ref().is_some_and(|s| s.lines);
        if now - self.fed > GAP_MS {
            self.watch = events::Watch::default();
            self.engine.forget();
        }
        self.fed = now;
        let mut look = events::Look::of(snap);
        let evs = self.watch.diff(&look, now);
        look.last_work = self.watch.last_work();
        let words = pick::Words::of(&worn.skin, &worn.phrases);
        // the weekly talk is the panel's
        for mut e in evs.into_iter().filter(|e| e.id != "weekly") {
            e.force |= force;
            self.engine.emit(e, &words, &at);
        }
        // the link cannot tell whether the user is there, so it says so
        let clock = if muted {
            Vec::new()
        } else {
            self.engine.clock_events(&at, true)
        };
        for mut e in clock {
            if e.id == "morning" {
                e.n = Some(look.idle() as i64);
            }
            self.engine.emit(e, &words, &at);
        }
        for f in self.scene.iter().flat_map(|s| &s.fires) {
            let began = self.scene.as_ref().map_or(0, |s| s.began);
            if (began, f.n) <= self.fired {
                continue;
            }
            self.fired = (began, f.n);
            // the weekly talk is the panel's here too
            let id = crate::app::demo::FIRE.iter().find(|i| **i == f.id);
            if let Some(id) = id.filter(|i| **i != "weekly" && now - f.at <= demo::FIRE_MS) {
                let ev = crate::app::demo::fired(id, &f.words, &look, now);
                self.engine.emit(ev, &words, &at);
            }
        }
        let moved = |l: &mut Live| l.line.as_ref().is_some_and(|l| l.moved_on(&look));
        if let Some(l) = self.live.take_if(moved) {
            out.push(say_end_body(l.id));
            if let Some((key, _)) = l.line.as_ref().and_then(|l| l.chat.as_ref()) {
                self.engine.moved_on(key);
            }
            self.engine.ended(&at);
        }
        let pri = |l: &Live| l.line.as_ref().map_or(Pri::Sys, |l| l.pri);
        let live = self.live.as_ref().map(pri);
        if self.open.is_none()
            && !muted
            && let Some(line) = self.engine.pump(&look, &words, live, &at)
        {
            if let Some(old) = self.live.take() {
                out.push(say_end_body(old.id));
                self.engine.ended(&at);
            }
            if let Some(sp) =
                speech::Speech::new(&line.text, now, line.show_ms).map(|s| s.boxed(words.max))
            {
                let end = sp.end();
                self.said_id += 1;
                out.push(say_body(
                    self.said_id,
                    line.mood.as_str(),
                    worn.skin.voice(),
                    line.pri,
                    line.hold_ms,
                    end - now,
                    sp.boxes(),
                ));
                mood.say(line.mood, now + line.hold_ms);
                selflog::line(&format!("device: line {} {}", line.id, line.pri.as_str()));
                self.live = Some(Live {
                    id: self.said_id,
                    line: Some(line),
                    end,
                });
            }
        }
        self.save(now);
        out
    }

    /// Each wake: a line whose time is up, the talk's own clock.
    pub fn clock(&mut self, snap: &Value, now: i64) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(l) = self.live.take_if(|l| now >= l.end) {
            out.push(say_end_body(l.id));
            self.ended(&l, now);
        }
        if let Some(o) = &self.open {
            if o.give_up.is_some_and(|t| now >= t) {
                out.extend(self.close());
            } else if o.talk.wake().is_some_and(|t| now >= t) {
                out.extend(self.run(snap, now, |t, d, f| t.tick(d, f)));
            }
        }
        out
    }

    /// When [Lines::clock] next has something to do.
    pub fn wake(&self) -> Option<i64> {
        let line = self.live.as_ref().map(|l| l.end);
        let talk = self.open.as_ref().and_then(|o| o.talk.wake().or(o.give_up));
        line.into_iter().chain(talk).min()
    }

    /// The device's `said`: the line on show over, by time or by a tap.
    pub fn said(&mut self, body: &Value, now: i64) {
        let id = body["id"].as_i64();
        let Some(l) = self.live.take_if(|l| Some(l.id) == id) else {
            return;
        };
        if body["how"] == "dismissed" && l.line.is_some() {
            self.engine.dismiss(&at(now));
            self.save(now);
        } else {
            self.ended(&l, now);
        }
    }

    /// The device's `talk`: the menu opened, picked from, hurried or closed.
    pub fn talk(&mut self, body: &Value, snap: &Value, now: i64) -> Vec<String> {
        // a box that moved on under the finger
        let fresh = body["n"].as_u64() == Some(self.n);
        match body["do"].as_str().unwrap_or_default() {
            "open" => {
                let Some(worn) = &self.worn else {
                    return Vec::new();
                };
                // the device has let its line go, with no `said`
                let talk = Talk::open(&worn.dialog, now);
                if let Some(l) = self.live.take() {
                    self.ended(&l, now);
                }
                selflog::line("device: talk opened");
                self.open = Some(Open {
                    talk,
                    give_up: None,
                });
                self.show(now).into_iter().collect()
            }
            "pick" if fresh => {
                let row = body["row"].as_u64().map(|r| r as usize);
                let Some(row) = row else {
                    return Vec::new();
                };
                self.run(snap, now, |t, _, f| t.pick(row, f))
            }
            "next" if fresh => self.run(snap, now, |t, d, f| t.click(d, f)),
            // not answered: the device has shut it already
            "close" => {
                self.close();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// The session over: the line and the talk with it.
    pub fn end(&mut self, now: i64) {
        self.close();
        if let Some(l) = self.live.take() {
            self.ended(&l, now);
        }
        self.shown = None;
    }

    /// The talk shut: the `talk-end` for it, if one was open.
    fn close(&mut self) -> Option<String> {
        self.open.take()?;
        selflog::line("device: talk closed");
        Some(json!({"t": "talk-end"}).to_string())
    }

    /// One input given to the open talk, and what it changed.
    fn run(
        &mut self,
        snap: &Value,
        now: i64,
        input: impl FnOnce(&mut Talk, &talk::Dialog, &Facts<'_>) -> Step,
    ) -> Vec<String> {
        let (Some(worn), Some(open)) = (&self.worn, &mut self.open) else {
            return Vec::new();
        };
        let f = Facts {
            snap,
            now_ms: now,
            wall: &clock::local_wall,
        };
        match input(&mut open.talk, &worn.dialog, &f) {
            Step::Stay => Vec::new(),
            Step::Moved => self.show(now).into_iter().collect(),
            Step::Close => self.close().into_iter().collect(),
        }
    }

    /// The box as it is now, under a new `n`.
    fn show(&mut self, now: i64) -> Option<String> {
        let (worn, open) = (self.worn.as_ref()?, self.open.as_mut()?);
        let t = &open.talk;
        open.give_up = t.wake().is_none().then_some(now + HUB_MS);
        self.n += 1;
        let blank = t.blank();
        let name = t.speaker().unwrap_or(worn.skin.voice());
        let rows: Vec<(&str, bool)> = if t.rows_up() {
            t.replies
                .iter()
                .map(|r| (r.label.as_str(), r.primary))
                .collect()
        } else {
            Vec::new()
        };
        Some(talk_body(
            self.n,
            t.mood.as_deref().unwrap_or(&self.snap_mood),
            if blank { "" } else { name },
            if blank { "" } else { t.turn() },
            &rows,
            t.picked().map_or(-1, |r| r as i64),
        ))
    }

    fn save(&mut self, now: i64) {
        pick::save(&mut self.engine, &self.data.join(STATE), &at(now));
    }
}

fn at(ms: i64) -> pick::At<'static> {
    pick::At {
        ms,
        wall: &clock::local_wall,
    }
}

/// The overlay's own chatter level (skin-state.json).
fn own_chatter(data: &std::path::Path) -> Chatter {
    pick::State::read(&data.join("skin-state.json")).chatter
}

fn mood_word(m: skin::Mood) -> String {
    m.as_str().to_string()
}

fn say_body(
    id: i64,
    mood: &str,
    name: &str,
    pri: Pri,
    hold_ms: i64,
    end_ms: i64,
    boxes: &[String],
) -> String {
    json!({"t": "say", "id": id, "mood": mood, "name": name, "pri": pri.as_str(),
           "holdMs": hold_ms, "endMs": end_ms, "boxes": boxes})
    .to_string()
}

fn say_end_body(id: i64) -> String {
    json!({"t": "say-end", "id": id}).to_string()
}

/// `rows` as `(text, gold)`.
fn talk_body(
    n: u64,
    mood: &str,
    name: &str,
    text: &str,
    rows: &[(&str, bool)],
    lit: i64,
) -> String {
    let rows: Vec<Value> = rows
        .iter()
        .map(|(t, main)| json!({"t": t, "main": main}))
        .collect();
    json!({"t": "talk", "n": n, "mood": mood, "name": name, "text": text,
           "rows": rows, "lit": lit})
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;

    /// Now, so the states' days agree with the calls'.
    fn t0() -> i64 {
        chrono::Utc::now().timestamp_millis()
    }

    /// The link's lines over the built-in skin, the day's clock lines said.
    fn lines(test: &str, now: i64) -> Lines {
        let data = testkit::data_dir(test);
        testkit::quiet_clock(&data, now);
        let mut l = Lines::new(data, None, 7, now);
        l.wear("default", now);
        l
    }

    /// The built-in words worn with one line of small talk in place of
    /// theirs.
    fn chatty(l: &mut Lines) {
        crate::device::fake::small_skin(&l.data, "chatty");
        let words = include_str!("../../../../skins/default/lines.json");
        let mut words: Value = serde_json::from_str(words.trim_start_matches('\u{feff}')).unwrap();
        words["talk"] = json!([{"mode": "both", "when": "any", "topic": "a", "text": "Hm."}]);
        std::fs::write(l.data.join("skins/chatty/lines.json"), words.to_string()).unwrap();
        l.wear("chatty", t0());
    }

    fn snap(status: &str, since: i64) -> Value {
        testkit::overlay(
            since,
            vec![
                json!({"key": "s:a", "kind": "session", "status": status, "title": "Fix it",
                        "project": "web", "since": since, "sessionId": "a"}),
            ],
        )
    }

    fn parsed(bodies: &[String]) -> Vec<Value> {
        bodies
            .iter()
            .map(|b| serde_json::from_str(b).unwrap())
            .collect()
    }

    /// The bodies of a tick `ms` after `now`.
    fn step(l: &mut Lines, s: &Value, now: i64) -> Vec<Value> {
        parsed(&l.tick(s, &mut mood::State::default(), now))
    }

    /// A chat that works and then waits: the P1 line's `say`.
    fn waiting(l: &mut Lines, now: i64) -> Value {
        step(l, &snap("busy", now), now);
        let got = step(l, &snap("waiting", now + 1000), now + 1000);
        let say = got.into_iter().find(|b| b["t"] == "say").expect("a say");
        assert_eq!(say["pri"], "P1");
        say
    }

    fn talk(l: &mut Lines, body: Value, now: i64) -> Vec<Value> {
        parsed(&l.talk(&body, &snap("idle", now), now))
    }

    #[test]
    fn a_picked_line_is_the_say_and_the_mood_is_worn() {
        let now = t0();
        let mut l = lines("talk-say", now);
        let mut m = mood::State::default();
        assert!(l.tick(&snap("busy", now), &mut m, now).is_empty());
        let file = snap("waiting", now + 1000);
        let got = parsed(&l.tick(&file, &mut m, now + 1000));
        assert_eq!(got.len(), 1, "{got:?}");
        let say = &got[0];
        assert_eq!(say["t"], "say");
        assert_eq!(say["id"], 1);
        assert_eq!(say["name"], skin::Skin::default().voice());
        // a P1 about a chat stays while the chat waits
        assert_eq!(say["endMs"], 12 * 60 * 60 * 1000);
        assert!(say["holdMs"].as_i64().unwrap() > 0);
        assert!(!say["boxes"].as_array().unwrap().is_empty());
        assert_eq!(say["mood"], m.now(&file, now + 1100).mood.as_str());
        assert_eq!(l.wake(), Some(now + 1000 + 12 * 60 * 60 * 1000));
        // the chat moved on
        let got = step(&mut l, &snap("busy", now + 2000), now + 2000);
        assert_eq!(got, [json!({"t": "say-end", "id": 1})]);
        assert_eq!(l.wake(), None);
    }

    fn scene(n: u64, text: &str, lines: bool) -> demo::Scene {
        demo::Scene {
            began: 1,
            lines,
            mood: Some("smug".into()),
            say: (n > 0).then(|| demo::Say {
                n,
                name: "Ada".into(),
                text: text.into(),
            }),
            fires: Vec::new(),
        }
    }

    #[test]
    fn a_scenes_box_is_said_once_over_the_talk_and_hushes_the_skin() {
        let now = t0();
        let mut l = lines("talk-scene", now);
        step(&mut l, &snap("busy", now), now);
        talk(&mut l, json!({"t": "talk", "do": "open"}), now);
        l.scene = Some(scene(1, "One.\nTwo.", false));
        // the chat waits now, a P1 with no scene on
        let got = step(&mut l, &snap("waiting", now + 1000), now + 1000);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0]["t"], "talk-end");
        assert_eq!(got[1]["boxes"], json!(["One.", "Two."]));
        assert_eq!(
            (got[1]["name"].clone(), got[1]["mood"].clone()),
            (json!("Ada"), json!("smug"))
        );
        assert!(step(&mut l, &snap("waiting", now + 1000), now + 2000).is_empty());
        // tapped away on the device: not said again, nor counted
        let said = json!({"t": "said", "id": got[1]["id"], "how": "dismissed"});
        l.said(&said, now + 2500);
        assert!(l.engine.st.dismissals.is_empty());
        assert!(step(&mut l, &snap("waiting", now + 1000), now + 3000).is_empty());
        // the next box, then none
        l.scene = Some(scene(2, "Three.", false));
        let got = step(&mut l, &snap("waiting", now + 1000), now + 4000);
        assert_eq!(got.len(), 1, "{got:?}");
        l.scene = Some(scene(0, "", false));
        let end = step(&mut l, &snap("waiting", now + 1000), now + 5000);
        assert_eq!(end, [json!({"t": "say-end", "id": got[0]["id"]})]);
    }

    #[test]
    fn a_fire_is_said_once_and_an_old_one_never() {
        let now = t0();
        let mut l = lines("talk-fire", now);
        let file = snap("idle", now);
        step(&mut l, &file, now);
        let fire = |n, at| demo::Fire {
            n,
            at,
            id: "done".into(),
            words: "fix".into(),
        };
        let mut s = scene(0, "", true);
        s.fires = vec![fire(1, now - demo::FIRE_MS - 1)];
        l.scene = Some(s.clone());
        assert!(step(&mut l, &file, now).is_empty(), "old");
        s.fires.push(fire(2, now));
        l.scene = Some(s);
        let got = step(&mut l, &file, now + 1000);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0]["t"], "say");
        l.said(
            &json!({"t": "said", "id": got[0]["id"], "how": "done"}),
            now + 1500,
        );
        assert!(step(&mut l, &file, now + 2000).is_empty(), "once");
    }

    #[test]
    fn said_reaches_the_engine_and_a_dismissal_is_counted() {
        let now = t0();
        let mut l = lines("talk-said", now);
        let id = waiting(&mut l, now)["id"].clone();
        l.said(&json!({"t": "said", "id": 99, "how": "dismissed"}), now);
        assert!(l.live.is_some() && l.engine.st.dismissals.is_empty());
        l.said(
            &json!({"t": "said", "id": id, "how": "dismissed"}),
            now + 3000,
        );
        assert!(l.live.is_none());
        assert_eq!(l.engine.st.dismissals, [now + 3000]);
        assert_eq!(l.engine.st.last_end, now + 3000);
        let saved = pick::State::read(&l.data.join(STATE));
        assert_eq!(saved.last_end, now + 3000);

        let id = {
            step(&mut l, &snap("busy", now + 600_000), now + 600_000);
            let got = step(&mut l, &snap("waiting", now + 601_000), now + 601_000);
            got.iter().find(|b| b["t"] == "say").expect("a say")["id"].clone()
        };
        l.said(
            &json!({"t": "said", "id": id, "how": "done"}),
            now + 602_000,
        );
        assert!(l.live.is_none());
        assert_eq!(l.engine.st.dismissals.len(), 1);
        assert_eq!(l.engine.st.last_end, now + 602_000);
    }

    #[test]
    fn a_p1_over_small_talk_ends_it_first() {
        let now = t0();
        let mut l = lines("talk-over", now);
        chatty(&mut l);
        step(&mut l, &snap("busy", now), now);
        l.engine.st.next_talk = now;
        let got = step(&mut l, &snap("busy", now), now + 1000);
        let small = got.iter().find(|b| b["t"] == "say").expect("small talk");
        assert_eq!(small["pri"], "P4");
        let got = step(&mut l, &snap("waiting", now + 2000), now + 2000);
        assert_eq!(got[0], json!({"t": "say-end", "id": small["id"]}));
        assert_eq!(
            (got[1]["t"].clone(), got[1]["pri"].clone()),
            (json!("say"), json!("P1"))
        );
    }

    #[test]
    fn a_line_ends_by_its_own_time() {
        let now = t0();
        let mut l = lines("talk-end-ms", now);
        chatty(&mut l);
        step(&mut l, &snap("busy", now), now);
        l.engine.st.next_talk = now;
        let say = step(&mut l, &snap("busy", now), now + 1000).remove(0);
        let end = now + 1000 + say["endMs"].as_i64().unwrap();
        assert_eq!(l.wake(), Some(end));
        assert!(l.clock(&Value::Null, end - 1).is_empty());
        let got = parsed(&l.clock(&Value::Null, end));
        assert_eq!(got, [json!({"t": "say-end", "id": say["id"]})]);
        assert_eq!(l.engine.st.last_end, end);
    }

    #[test]
    fn the_menu_opens_takes_a_pick_and_a_next_and_closes() {
        let now = t0();
        let mut l = lines("talk-menu", now);
        l.engine.mute(now + 3_600_000);
        l.engine.st.chatter = Chatter::Off;
        let got = talk(&mut l, json!({"t": "talk", "do": "open"}), now);
        let mut hub = got[0].clone();
        let mut at = now;
        while hub["rows"].as_array().unwrap().is_empty() {
            at = l.wake().expect("the hub's next box");
            if let Some(b) = parsed(&l.clock(&Value::Null, at)).pop() {
                hub = b;
            }
        }
        assert_eq!(hub["lit"], -1);
        assert!(!hub["name"].as_str().unwrap().is_empty());
        assert_eq!(l.wake(), Some(at + HUB_MS));
        let n = hub["n"].as_u64().unwrap();
        // a stale pick, and the hub's box takes no next
        let stale = json!({"t": "talk", "do": "pick", "n": n - 1, "row": 0});
        assert!(talk(&mut l, stale, at).is_empty());
        assert!(talk(&mut l, json!({"t": "talk", "do": "next", "n": n}), at).is_empty());
        let got = talk(
            &mut l,
            json!({"t": "talk", "do": "pick", "n": n, "row": 0}),
            at,
        );
        assert_eq!(
            (got[0]["n"].clone(), got[0]["lit"].clone()),
            (json!(n + 1), json!(0))
        );
        // the row cut, then the node's first box, which a next hurries
        let mut last = got[0].clone();
        while last["lit"] != -1 || last["text"] == "" {
            at = l.wake().expect("the next stage");
            last = parsed(&l.clock(&Value::Null, at)).pop().expect("a box");
        }
        let next = json!({"t": "talk", "do": "next", "n": last["n"]});
        assert_eq!(talk(&mut l, next.clone(), at).len(), 1);
        assert!(talk(&mut l, next, at).is_empty(), "stale by now");
        assert!(talk(&mut l, json!({"t": "talk", "do": "close"}), at).is_empty());
        assert!(l.open.is_none() && l.wake().is_none());
        // the count goes on, over an open one too
        let a = talk(&mut l, json!({"t": "talk", "do": "open"}), at);
        let b = talk(&mut l, json!({"t": "talk", "do": "open"}), at);
        assert_eq!(b[0]["n"].as_u64().unwrap(), a[0]["n"].as_u64().unwrap() + 1);
    }

    #[test]
    fn the_hub_gives_up_after_a_minute_and_a_skin_change_ends_it() {
        let now = t0();
        let mut l = lines("talk-hub", now);
        talk(&mut l, json!({"t": "talk", "do": "open"}), now);
        let mut at = now;
        while let Some(t) = l.wake().filter(|&t| t < at + HUB_MS) {
            at = t;
            l.clock(&Value::Null, at);
        }
        let end = l.wake().expect("the hub's end");
        assert_eq!(end - at, HUB_MS);
        assert_eq!(
            parsed(&l.clock(&Value::Null, end)),
            [json!({"t": "talk-end"})]
        );

        talk(&mut l, json!({"t": "talk", "do": "open"}), now);
        assert!(l.wear("default", now).is_empty());
        assert_eq!(parsed(&l.wear("other", now)), [json!({"t": "talk-end"})]);

        let id = waiting(&mut l, now)["id"].clone();
        assert_eq!(
            parsed(&l.wear("default", now + 2000)),
            [json!({"t": "say-end", "id": id})]
        );
        assert_eq!(l.engine.st.last_end, now + 2000);
    }

    #[test]
    fn what_happened_while_the_device_was_away_is_not_said() {
        let now = t0();
        let mut l = lines("talk-away", now);
        step(&mut l, &snap("busy", now), now);
        l.end(now);
        let back = now + 3 * 3_600_000;
        // small talk may come, the chat's wait not
        for at in [back, back + 1000] {
            let got = step(&mut l, &snap("waiting", now + 1000), at);
            assert!(got.iter().all(|b| b["pri"] != "P1"), "{got:?}");
        }
        // a short drop carries on
        let mut l = lines("talk-blip", now);
        step(&mut l, &snap("busy", now), now);
        l.end(now);
        let got = step(&mut l, &snap("waiting", now + 20_000), now + 20_000);
        assert_eq!(got[0]["t"], "say");
    }

    #[test]
    fn a_talk_ends_the_line_and_holds_the_next_back() {
        let now = t0();
        let mut l = lines("talk-held", now);
        waiting(&mut l, now);
        let got = talk(&mut l, json!({"t": "talk", "do": "open"}), now + 2000);
        assert_eq!(got.len(), 1, "no say-end: {got:?}");
        assert!(l.live.is_none());
        step(&mut l, &snap("busy", now + 600_000), now + 600_000);
        let file = snap("waiting", now + 601_000);
        assert!(step(&mut l, &file, now + 601_000).is_empty());
        // shut, what waited is said
        talk(&mut l, json!({"t": "talk", "do": "close"}), now + 602_000);
        assert_eq!(step(&mut l, &file, now + 602_000)[0]["t"], "say");
    }

    #[test]
    fn the_chatter_is_the_devices_else_the_overlays() {
        let now = t0();
        let data = testkit::data_dir("talk-chatter");
        std::fs::write(data.join("skin-state.json"), r#"{"chatter":"low"}"#).unwrap();
        let mut l = Lines::new(data, None, 7, now);
        assert_eq!(l.engine.st.chatter, Chatter::Low);
        l.set_chatter(Some(Chatter::Off));
        assert_eq!(l.engine.st.chatter, Chatter::Off);
        l.set_chatter(None);
        assert_eq!(l.engine.st.chatter, Chatter::Low);
    }

    #[test]
    fn the_device_talk_vectors_hold() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/device-talk.json");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let cases = |k: &str| v[k].as_array().unwrap().clone();
        let s = |v: &Value| v.as_str().unwrap().to_string();
        for c in cases("say") {
            let w = &c["want"];
            let boxes: Vec<String> = w["boxes"].as_array().unwrap().iter().map(s).collect();
            let got = say_body(
                w["id"].as_i64().unwrap(),
                &s(&w["mood"]),
                &s(&w["name"]),
                Pri::parse(&s(&w["pri"])),
                w["holdMs"].as_i64().unwrap(),
                w["endMs"].as_i64().unwrap(),
                &boxes,
            );
            assert_eq!(got, s(&c["body"]));
        }
        for c in cases("sayEnd") {
            assert_eq!(say_end_body(c["id"].as_i64().unwrap()), s(&c["body"]));
        }
        for c in cases("talk") {
            let w = &c["want"];
            let rows: Vec<(String, bool)> = w["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| (s(&r["t"]), r["main"].as_bool().unwrap()))
                .collect();
            let rows: Vec<(&str, bool)> = rows.iter().map(|(t, m)| (t.as_str(), *m)).collect();
            let got = talk_body(
                w["n"].as_u64().unwrap(),
                &s(&w["mood"]),
                &s(&w["name"]),
                &s(&w["text"]),
                &rows,
                w["lit"].as_i64().unwrap(),
            );
            assert_eq!(got, s(&c["body"]));
        }
        for c in cases("talkEnd") {
            let now = t0();
            let mut l = lines("talk-vectors", now);
            talk(&mut l, json!({"t": "talk", "do": "open"}), now);
            assert_eq!(l.close(), Some(s(&c["body"])));
        }
        // the device's bodies: what this side reads of them
        for c in cases("said").iter().chain(&cases("talkOut")) {
            let b: Value = serde_json::from_str(&s(&c["body"])).unwrap();
            for k in ["id", "how", "do", "n", "row"] {
                assert_eq!(b.get(k), c.get(k), "{b}");
            }
        }
    }
}
