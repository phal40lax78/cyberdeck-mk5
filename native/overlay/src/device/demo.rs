// Demo mode on the device too (docs/desk-device-spec.md 9.7): while a scene is
// on, the overlay keeps data/device-demo.json (`Share`, written from
// app/cue.rs) and the link reads it (`Demo`), lays the scene's patches over the
// overlay.json it sends from, and says the scene's lines (talk.rs). The link
// is a process of its own, so a file is what they share. The overlay writes it
// at each change and every BEAT_MS; one older than GONE_MS is an overlay that
// is gone, its scene with it.

use std::path::Path;
use std::time::SystemTime;

use serde_json::{Value, json};

use crate::selflog;

pub const FILE: &str = "device-demo.json";
/// Written again this often with nothing changed.
const BEAT_MS: i64 = 1000;
/// Not written for this long, the scene is over.
const GONE_MS: i64 = 5000;
/// A `fire` read later than this is old news.
pub const FIRE_MS: i64 = 5000;
/// The fires kept in the file: more than come between two reads.
const FIRES: usize = 8;

/// A made-up row's key.
pub fn made_up(key: &str) -> bool {
    crate::app::made_up(key)
}

/// The box a scene has up.
#[derive(Clone, Debug, PartialEq)]
pub struct Say {
    pub n: u64,
    pub name: String,
    pub text: String,
}

/// An event said now: its count, when it came, its id and words.
#[derive(Clone, Debug, PartialEq)]
pub struct Fire {
    pub n: u64,
    pub at: i64,
    pub id: String,
    pub words: String,
}

/// A scene as it stands, but for its patches.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// when it began, which tells it from the one before
    pub began: i64,
    /// the skin's own lines speak in it
    pub lines: bool,
    pub mood: Option<String>,
    pub say: Option<Say>,
    pub fires: Vec<Fire>,
}

/// The overlay's side.
#[derive(Default)]
pub struct Share {
    fires: Vec<Fire>,
    fired: u64,
    wrote: Option<(Value, i64)>,
}

impl Share {
    pub fn fire(&mut self, id: &str, words: &str, now: i64) {
        self.fired += 1;
        self.fires.push(Fire {
            n: self.fired,
            at: now,
            id: id.into(),
            words: words.into(),
        });
        if self.fires.len() > FIRES {
            self.fires.remove(0);
        }
    }

    /// The scene written if it changed or a beat is due. Nothing with no
    /// device: device.json is the link's.
    pub fn put(&mut self, data: &Path, mut scene: Scene, patches: &[Value], now: i64) {
        scene.fires.clone_from(&self.fires);
        let mut v = body(&scene, patches);
        if self
            .wrote
            .as_ref()
            .is_some_and(|(was, at)| *was == v && now - at < BEAT_MS)
            || !data.join("device.json").exists()
        {
            return;
        }
        self.wrote = Some((v.clone(), now));
        v["at"] = json!(now);
        // one not written is written at the next beat
        if let Err(e) = chatq_core::fsx::save_text(&data.join(FILE), &v.to_string()) {
            selflog::line(&format!("ui scene: {FILE} not written: {e}"));
        }
    }
}

/// The scene over: the device goes back at once, not when the file is old.
pub fn over(data: &Path) {
    let _ = std::fs::remove_file(data.join(FILE));
}

fn body(s: &Scene, patches: &[Value]) -> Value {
    let fires: Vec<Value> = s
        .fires
        .iter()
        .map(|f| json!({"n": f.n, "at": f.at, "id": f.id, "words": f.words}))
        .collect();
    json!({
        "v": 1, "began": s.began, "lines": s.lines, "mood": s.mood,
        "say": s.say.as_ref().map(|s| json!({"n": s.n, "name": s.name, "text": s.text})),
        "fires": fires, "patches": patches,
    })
}

fn read(v: &Value) -> Option<(Scene, Vec<Value>)> {
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    if v["v"] != 1 {
        return None;
    }
    let fires = v["fires"].as_array()?.iter().filter_map(|f| {
        Some(Fire {
            n: f["n"].as_u64()?,
            at: f["at"].as_i64()?,
            id: text(f, "id"),
            words: text(f, "words"),
        })
    });
    let scene = Scene {
        began: v["began"].as_i64()?,
        lines: v["lines"] == true,
        mood: v["mood"].as_str().map(String::from),
        say: v["say"]["n"].as_u64().map(|n| Say {
            n,
            name: text(&v["say"], "name"),
            text: text(&v["say"], "text"),
        }),
        fires: fires.collect(),
    };
    Some((scene, v["patches"].as_array()?.clone()))
}

/// The link's side.
#[derive(Default)]
pub struct Demo {
    /// the file last read: its time and size
    seen: Option<(SystemTime, u64)>,
    at: i64,
    scene: Option<Scene>,
    patches: Vec<Value>,
    /// patches were let go: the real data back is no news
    quiet: bool,
}

impl Demo {
    /// A look at the file; true when what it says changed.
    pub fn look(&mut self, data: &Path, now: i64) -> bool {
        let path = data.join(FILE);
        let meta = std::fs::metadata(&path)
            .and_then(|m| Ok((m.modified()?, m.len())))
            .ok();
        let mut next = None;
        if let Some(meta) = meta {
            if self.seen != Some(meta) {
                let v = std::fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
                if let Some(v) = v {
                    self.seen = Some(meta);
                    self.at = v["at"].as_i64().unwrap_or(0);
                    next = read(&v);
                } else {
                    // caught as it was written: the next look has it
                    next = self.now();
                }
            } else {
                next = self.now();
            }
        }
        let next = next.filter(|_| now - self.at <= GONE_MS);
        if next == self.now() {
            return false;
        }
        let was = self.scene.is_some();
        let (scene, patches) = next.map_or((None, Vec::new()), |(s, p)| (Some(s), p));
        if was != scene.is_some() {
            let word = if was { "over" } else { "on" };
            selflog::line(&format!("device: demo {word}"));
        }
        self.quiet |= !patches.starts_with(&self.patches);
        (self.scene, self.patches) = (scene, patches);
        true
    }

    fn now(&self) -> Option<(Scene, Vec<Value>)> {
        Some((self.scene.clone()?, self.patches.clone()))
    }

    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_ref()
    }

    /// Whether patches were let go since the last call.
    pub fn take_quiet(&mut self) -> bool {
        std::mem::take(&mut self.quiet)
    }

    /// overlay.json's bytes with the scene's patches laid over them, by the
    /// overlay's own code; as they are with none, or if they do not parse.
    pub fn lay(&self, bytes: Vec<u8>) -> Vec<u8> {
        if self.patches.is_empty() {
            return bytes;
        }
        let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        match serde_json::from_slice::<Value>(text) {
            Ok(v) => crate::app::demo::apply(&v, &self.patches)
                .to_string()
                .into_bytes(),
            Err(_) => bytes,
        }
    }

    /// An `act`'s line about a made-up row, done as the scene's own patch:
    /// the overlay takes it from scene-in, so the row changes on both. None
    /// for a line about anything else; Some(false) for one a made-up row
    /// cannot do.
    pub fn act(&self, data: &Path, line: &str) -> Option<bool> {
        let mut words = line.split(' ');
        let verb = words.next().unwrap_or_default();
        let key = words.flat_map(|w| w.split(',')).find(|w| made_up(w))?;
        let mut row = json!({ "key": key });
        match verb {
            "archive" | "delete" => row["remove"] = json!(true),
            "read" => row["unread"] = json!(false),
            "unread" => row["unread"] = json!(true),
            _ => return Some(false),
        }
        if self.scene.is_none() {
            return Some(false);
        }
        let line = format!("patch {}\n", json!({ "rows": [row] }));
        Some(chatq_core::fsx::append(&data.join("scene-in"), &line).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;

    const T: i64 = 1_800_000_000_000;

    fn scene() -> Scene {
        Scene {
            began: T,
            lines: true,
            mood: Some("smug".into()),
            say: Some(Say {
                n: 2,
                name: "Ada".into(),
                text: "Hi.".into(),
            }),
            fires: Vec::new(),
        }
    }

    fn folder(test: &str) -> std::path::PathBuf {
        let data = testkit::data_dir(test);
        std::fs::write(data.join("device.json"), "{}").unwrap();
        data
    }

    #[test]
    fn what_the_overlay_shares_the_link_reads() {
        let data = folder("demo-share");
        let (mut share, mut demo) = (Share::default(), Demo::default());
        assert!(!demo.look(&data, T), "no file, no demo");
        share.fire("u90", "5h", T);
        let patch = json!({"rows": [{"key": "demo:1", "title": "Ship it"}]});
        share.put(&data, scene(), std::slice::from_ref(&patch), T);
        assert!(demo.look(&data, T));
        assert!(!demo.look(&data, T), "read once");
        let got = demo.scene().unwrap();
        assert_eq!(got.fires.len(), 1);
        assert_eq!((got.fires[0].n, got.fires[0].id.as_str()), (1, "u90"));
        assert_eq!(got.say, scene().say);
        assert_eq!(got.mood.as_deref(), Some("smug"));
        assert!(!demo.take_quiet(), "a patch come is news");
        let laid = demo.lay(testkit::overlay(1, vec![]).to_string().into_bytes());
        let laid: Value = serde_json::from_slice(&laid).unwrap();
        assert_eq!(laid["rows"][0]["title"], "Ship it");
        // the patches let go
        share.put(&data, scene(), &[], T + 1);
        assert!(demo.look(&data, T + 1));
        assert!(demo.take_quiet() && !demo.take_quiet());
        // the end
        over(&data);
        assert!(demo.look(&data, T + 2));
        assert!(demo.scene().is_none());
    }

    #[test]
    fn an_overlay_that_is_gone_takes_its_demo_along() {
        let data = folder("demo-gone");
        let (mut share, mut demo) = (Share::default(), Demo::default());
        share.put(&data, scene(), &[], T);
        assert!(demo.look(&data, T));
        assert!(!demo.look(&data, T + GONE_MS));
        assert!(demo.look(&data, T + GONE_MS + 1));
        assert!(demo.scene().is_none());
        // a beat brings it back
        share.put(&data, scene(), &[], T + GONE_MS + 2);
        assert!(demo.look(&data, T + GONE_MS + 2));
        assert!(demo.scene().is_some());
    }

    #[test]
    fn nothing_is_written_with_no_device() {
        let data = testkit::data_dir("demo-none");
        Share::default().put(&data, scene(), &[], T);
        assert!(!data.join(FILE).exists());
    }

    #[test]
    fn an_act_on_a_made_up_row_is_a_patch() {
        let data = folder("demo-act");
        let mut demo = Demo::default();
        Share::default().put(&data, scene(), &[], T);
        demo.look(&data, T);
        assert_eq!(demo.act(&data, "delete s:real"), None);
        assert_eq!(demo.act(&data, "refresh"), None);
        assert_eq!(demo.act(&data, "snooze demo:1 60"), Some(false));
        assert_eq!(demo.act(&data, "ask-go s:a,demo:1"), Some(false));
        assert_eq!(demo.act(&data, "delete demo:1"), Some(true));
        let sent = std::fs::read_to_string(data.join("scene-in")).unwrap();
        assert_eq!(
            sent,
            "patch {\"rows\":[{\"key\":\"demo:1\",\"remove\":true}]}\n"
        );
    }
}
