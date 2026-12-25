//! `data/setup/choices.json`: what the user chose in Maintenance
//! (docs/maintenance-spec.md 5.6). One format for the menu, the window, the
//! saver's hook and the verbs; PowerShell's `Get-ChatqPluginWant` reads its
//! `tokenSaver` too.
//!
//! Read tolerant: a missing, unreadable or malformed file is every default
//! (saver off, nothing chosen). A `format` above [FORMAT] is read as the
//! defaults and never written, so an older Chat Manager leaves a newer file
//! alone. A key this version does not know is kept as it was read: a write
//! puts back what it found.
//!
//! Written under `choices.lock` beside it ([fsx::lock_for](crate::fsx::lock_for)),
//! read again under that lock by [update], so two writers (the menu and a
//! verb) never lose each other's tick.

use crate::fsx;
use serde_json::{Map, Value, json};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The newest format this version reads and writes.
pub const FORMAT: u64 = 1;

/// The privacy catalog's update item: it is `updatePolicy` too, and a read
/// holds either one as both (docs/maintenance-spec.md 5.6, 7.1), so a file
/// that says only one of them is still the item chosen.
pub const UPDATE_ITEM: &str = "update-no-auto-restart";

/// How long a write waits for the lock.
const LOCK_WAIT: Duration = Duration::from_secs(3);

/// A tool the user ticked: a `winget export` package, with its options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub id: String,
    /// where the package comes from (`winget`; `msstore` for a Store id)
    pub source: String,
    /// extra arguments for the install (`--location C:\pwsh7`)
    pub args: Vec<String>,
}

/// The history backup's own choices (step 3 writes them; read here so a
/// write of the rest keeps them).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub dir: String,
    pub daily: bool,
    pub file_history: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    /// `off`, `warn` or `deny`
    pub token_saver: String,
    /// ids of the privacy items (docs/maintenance-spec.md 7.1) ticked
    pub privacy: Vec<String>,
    pub update_policy: bool,
    pub tools: Vec<Tool>,
    pub notes: String,
    pub history: History,
    /// keys of the file this version does not know
    extra: Map<String, Value>,
    /// the file said a format above [FORMAT]: these are defaults, not to be
    /// written over it
    newer: bool,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices {
            token_saver: "off".into(),
            privacy: Vec::new(),
            update_policy: false,
            tools: Vec::new(),
            notes: String::new(),
            history: History::default(),
            extra: Map::new(),
            newer: false,
        }
    }
}

/// `<setup dir>/choices.json`'s lock.
fn lock_path(path: &Path) -> PathBuf {
    path.with_file_name("choices.lock")
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

const KNOWN: [&str; 7] = [
    "format",
    "tokenSaver",
    "privacy",
    "updatePolicy",
    "tools",
    "notes",
    "history",
];

impl Choices {
    /// Whether the file this was read from is of a newer format (so a write
    /// refuses).
    pub fn is_newer(&self) -> bool {
        self.newer
    }

    fn from_value(v: &Value) -> Choices {
        let Some(o) = v.as_object() else {
            return Choices::default();
        };
        if o.get("format").and_then(Value::as_u64).unwrap_or(FORMAT) > FORMAT {
            return Choices {
                newer: true,
                ..Choices::default()
            };
        }
        let saver = o.get("tokenSaver").and_then(Value::as_str).unwrap_or("off");
        let tools = o
            .get("tools")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|t| {
                        let id = t.get("id")?.as_str()?.trim();
                        (!id.is_empty()).then(|| Tool {
                            id: id.to_string(),
                            source: t
                                .get("source")
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .unwrap_or("winget")
                                .to_string(),
                            args: strings(t.get("args")),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let h = o.get("history");
        let mut privacy = strings(o.get("privacy"));
        let mut update_policy = o
            .get("updatePolicy")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        // the update item and `updatePolicy` are one choice, said in either
        if update_policy && !privacy.iter().any(|p| p == UPDATE_ITEM) {
            privacy.push(UPDATE_ITEM.to_string());
        }
        update_policy |= privacy.iter().any(|p| p == UPDATE_ITEM);
        Choices {
            token_saver: if matches!(saver, "warn" | "deny") {
                saver.to_string()
            } else {
                "off".into()
            },
            privacy,
            update_policy,
            tools,
            notes: o
                .get("notes")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            history: History {
                dir: h
                    .and_then(|h| h.get("dir"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                daily: h
                    .and_then(|h| h.get("daily"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                file_history: h
                    .and_then(|h| h.get("fileHistory"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            },
            extra: o
                .iter()
                .filter(|(k, _)| !KNOWN.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            newer: false,
        }
    }

    /// The file's text: the known keys in the spec's order, then the ones
    /// this version did not know.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("format".into(), json!(FORMAT));
        m.insert("tokenSaver".into(), json!(self.token_saver));
        m.insert("privacy".into(), json!(self.privacy));
        m.insert("updatePolicy".into(), json!(self.update_policy));
        m.insert(
            "tools".into(),
            Value::Array(
                self.tools
                    .iter()
                    .map(|t| json!({"id": t.id, "source": t.source, "args": t.args}))
                    .collect(),
            ),
        );
        m.insert("notes".into(), json!(self.notes));
        m.insert(
            "history".into(),
            json!({
                "dir": self.history.dir,
                "daily": self.history.daily,
                "fileHistory": self.history.file_history,
            }),
        );
        for (k, v) in &self.extra {
            m.insert(k.clone(), v.clone());
        }
        Value::Object(m)
    }

    /// The same, as an export carries it: without the history folder, which
    /// is this PC's (docs/maintenance-spec.md 5.6).
    pub fn for_export(&self) -> Value {
        let mut v = self.to_value();
        if let Some(h) = v.get_mut("history").and_then(Value::as_object_mut) {
            h.remove("dir");
        }
        v
    }

    /// A `choices.json` read from an export, its machine-bound parts
    /// ignored: a different format is defaults.
    pub fn from_export(bytes: &[u8]) -> Choices {
        parse(bytes)
    }
}

fn parse(bytes: &[u8]) -> Choices {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match serde_json::from_slice::<Value>(bytes) {
        Ok(v) => Choices::from_value(&v),
        Err(_) => Choices::default(),
    }
}

/// The choices at `path`: every default when it is missing or not readable.
pub fn read(path: &Path) -> Choices {
    match std::fs::read(path) {
        Ok(b) => parse(&b),
        Err(_) => Choices::default(),
    }
}

fn save(path: &Path, c: &Choices) -> io::Result<()> {
    if c.newer {
        return Err(io::Error::other(
            "choices.json was made by a newer Chat Manager and is left alone",
        ));
    }
    let text = serde_json::to_string_pretty(&c.to_value()).map_err(io::Error::other)? + "\n";
    fsx::save_text(path, &text)
}

fn locked(path: &Path) -> io::Result<std::fs::File> {
    fsx::lock_for(&lock_path(path), LOCK_WAIT)
        .ok_or_else(|| io::Error::other("data/setup/choices.lock is held by another process"))
}

/// `c` written to `path` under the lock. A `c` read from a newer file
/// refuses.
pub fn write(path: &Path, c: &Choices) -> io::Result<()> {
    let _lock = locked(path)?;
    save(path, c)
}

/// Read, changed by `f` and written again, all under one hold of the lock,
/// so another writer's change between is never lost. Returns what was
/// written.
pub fn update(path: &Path, f: impl FnOnce(&mut Choices)) -> io::Result<Choices> {
    let _lock = locked(path)?;
    let mut c = read(path);
    f(&mut c);
    save(path, &c)?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-setupchoices")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn missing_file_is_defaults() {
        let d = dir("missing");
        let c = read(&d.join("choices.json"));
        assert_eq!(c, Choices::default());
        assert_eq!(c.token_saver, "off");
        assert!(c.privacy.is_empty() && !c.update_policy && c.tools.is_empty());
        // an unreadable one too: not JSON, an array, a saver word it does not know
        fs::write(d.join("choices.json"), "not json").unwrap();
        assert_eq!(read(&d.join("choices.json")), Choices::default());
        fs::write(d.join("choices.json"), "[1]").unwrap();
        assert_eq!(read(&d.join("choices.json")), Choices::default());
        fs::write(
            d.join("choices.json"),
            r#"{"format":1,"tokenSaver":"loud"}"#,
        )
        .unwrap();
        assert_eq!(read(&d.join("choices.json")).token_saver, "off");
    }

    #[test]
    fn newer_format_is_read_as_defaults_and_never_written() {
        let d = dir("newer");
        let p = d.join("choices.json");
        let text = r#"{"format":2,"tokenSaver":"deny","privacy":["advertising-id"]}"#;
        fs::write(&p, text).unwrap();
        let c = read(&p);
        assert!(c.is_newer());
        assert_eq!(c.token_saver, "off");
        assert!(c.privacy.is_empty());
        assert!(write(&p, &c).is_err());
        assert!(update(&p, |c| c.token_saver = "warn".into()).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), text);
    }

    #[test]
    fn the_update_item_and_update_policy_are_one_choice_said_in_either() {
        let d = dir("update-policy");
        let p = d.join("choices.json");
        // the spec's shape: the boolean alone
        fs::write(&p, r#"{"format":1,"privacy":[],"updatePolicy":true}"#).unwrap();
        let c = read(&p);
        assert!(c.update_policy);
        assert_eq!(c.privacy, [UPDATE_ITEM]);
        // the item alone
        fs::write(&p, r#"{"format":1,"privacy":["update-no-auto-restart"]}"#).unwrap();
        assert!(read(&p).update_policy);
        // neither: nothing, and not added twice when both are said
        fs::write(
            &p,
            r#"{"format":1,"privacy":["location"],"updatePolicy":false}"#,
        )
        .unwrap();
        let c = read(&p);
        assert!(!c.update_policy && c.privacy == ["location"]);
        fs::write(
            &p,
            r#"{"format":1,"privacy":["update-no-auto-restart"],"updatePolicy":true}"#,
        )
        .unwrap();
        assert_eq!(read(&p).privacy, [UPDATE_ITEM]);
        // an export is read the same way
        let c = Choices::from_export(br#"{"format":1,"updatePolicy":true}"#);
        assert_eq!(c.privacy, [UPDATE_ITEM]);
    }

    #[test]
    fn write_keeps_unknown_keys() {
        let d = dir("unknown");
        let p = d.join("choices.json");
        fs::write(
            &p,
            r#"{"format":1,"future":{"a":[1,2]},"tokenSaver":"warn","notes":"n"}"#,
        )
        .unwrap();
        let c = update(&p, |c| c.privacy.push("location".into())).unwrap();
        assert_eq!(c.privacy, ["location"]);
        let v: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        assert_eq!(v["future"], json!({"a": [1, 2]}));
        assert_eq!(v["tokenSaver"], "warn");
        assert_eq!(v["notes"], "n");
        assert_eq!(v["privacy"], json!(["location"]));
        // the spec's order: format first, the unknown key last
        let keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys.first().unwrap(), "format");
        assert_eq!(keys.last().unwrap(), "future");
        // the lock is let go
        assert!(fsx::lock_for(&lock_path(&p), Duration::from_millis(10)).is_some());
    }

    #[test]
    fn tools_and_history_round_trip_and_an_export_leaves_the_history_folder_out() {
        let d = dir("tools");
        let p = d.join("choices.json");
        let mut c = Choices::default();
        c.tools.push(Tool {
            id: "Microsoft.PowerShell".into(),
            source: "winget".into(),
            args: vec!["--location".into(), r"C:\pwsh7".into()],
        });
        c.history = History {
            dir: r"E:\backup".into(),
            daily: true,
            file_history: false,
        };
        write(&p, &c).unwrap();
        assert_eq!(read(&p), c);
        let ex = c.for_export();
        assert!(ex["history"].get("dir").is_none());
        assert_eq!(ex["history"]["daily"], true);
        assert_eq!(ex["tools"][0]["args"][1], r"C:\pwsh7");
    }
}
