// What the console keeps between runs: `Read-ChatConsoleState` of the WPF console
// ported. console-state.json holds its size, whether it was maximized, the two
// pane sizes, the draft and what was typed for a job and not yet saved or sent.
// Where it was is an older console's, so x and y are
// dropped: the panel decides now. Everything is read as the JSON it is, not
// into a struct, because PowerShell keeps whatever else the file has (a newer
// or older console's keys, a value of another type) and writes it back, and
// this must do the same.
//
// Deferred: DEFERRED.md "A place of its own for the console"

use serde_json::{Map, Value, json};

use super::details::Words;

/// The key a property name is held under: PowerShell looks properties up
/// without regard to case (`PSObject.Properties[$k]`, `Remove`, `Set-ChatqProp`),
/// so a hand-edited or other writer's `Max` or `W` is the `max` or `w`.
fn held(m: &Map<String, Value>, name: &str) -> Option<String> {
    m.keys().find(|k| k.eq_ignore_ascii_case(name)).cloned()
}

/// PowerShell's `[bool]` of a value read from JSON: null, 0, "" and an empty
/// list are false; any other string is true, "false" and "0" too; an object is
/// true; a list of one is its element. `max` and `units` go through it, so an
/// older or hand-edited file still reads as a bool.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => match a.as_slice() {
            [] => false,
            [one] => truthy(one),
            _ => true,
        },
        Value::Object(_) => true,
    }
}

/// `text` is the file's contents, `None` when it is missing. A file that
/// is empty, damaged or not an object reads as `{}`: Read-ChatqJson answers
/// $null for it, and the defaults fill the rest. The answer is an object
/// holding, in that file's order and then the defaults', every key the
/// file had except x and y, plus w, h, draft (null), max, units (bool), left
/// 300, queue 230 and folders [] where it had none.
pub fn read_state(text: Option<&str>) -> Value {
    let text = text.map(|t| t.strip_prefix('\u{feff}').unwrap_or(t));
    let mut s = match text.map(serde_json::from_str::<Value>) {
        Some(Ok(Value::Object(m))) => m,
        _ => Map::new(),
    };
    for k in ["x", "y"] {
        if let Some(h) = held(&s, k) {
            s.remove(&h);
        }
    }
    for k in ["w", "h", "draft"] {
        if held(&s, k).is_none() {
            s.insert(k.into(), Value::Null);
        }
    }
    for k in ["max", "units"] {
        let key = held(&s, k).unwrap_or_else(|| k.into());
        let on = s.get(&key).is_some_and(truthy);
        s.insert(key, Value::Bool(on));
    }
    for (k, v) in [
        ("left", json!(300)),
        ("queue", json!(230)),
        ("folders", json!([])),
    ] {
        if held(&s, k).is_none() {
            s.insert(k.into(), v);
        }
    }
    Value::Object(s)
}

/// `name` set to `v` as PowerShell's `$s.name = v` / `Set-ChatqProp` sets it:
/// under the key the file has it by, whatever its case, else as `name`. A
/// state that is not an object (read_state never answers one) is left as it is.
pub fn put(s: &mut Value, name: &str, v: Value) {
    let Some(m) = s.as_object_mut() else { return };
    let key = held(m, name).unwrap_or_else(|| name.to_string());
    m.insert(key, v);
}

/// What the window says of itself when the state is saved, as
/// `Save-ChatConsoleDraft` takes it: `size` only while the
/// window shows normal (neither maximized nor minimized), so one Windows
/// maximized keeps the size it had; the pane sizes only when they have been
/// measured (> 0). Sizes are in logical units, the 96-based ones WPF kept
/// (`units: true`), not pixels. There is no `max`: this console never
/// maximizes, so `kept` always writes `max` false.
pub struct Window {
    pub size: Option<(f64, f64)>,
    pub left: f64,
    pub queue: f64,
}

/// `[Math]::Round` takes a half to the even side: a whole-number JSON value,
/// as ConvertTo-Json writes a whole double.
fn round(v: f64) -> Value {
    json!(v.round_ties_even() as i64)
}

/// The window's part of `s` set as Save-ChatConsoleDraft sets it (max, w, h,
/// units, left, queue); the draft, the folders and any key a newer or older
/// console wrote are the state's own and stay. `max` is written false even
/// where the file had it true: a console with no Maximize that has saved is
/// not left maximized for the WPF console that reads the file.
pub fn kept(s: &mut Value, w: &Window) {
    put(s, "max", json!(false));
    if let Some((width, height)) = w.size {
        put(s, "w", round(width));
        put(s, "h", round(height));
        put(s, "units", json!(true));
    }
    if w.left > 0.0 {
        put(s, "left", round(w.left));
    }
    if w.queue > 0.0 {
        put(s, "queue", round(w.queue));
    }
}

/// The chat or new chat a draft is for: `target` of
/// `Save-ChatConsoleDraft`'s draft, its keys in its order. A
/// new chat has no id, title or project (null).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DraftTarget {
    /// `chat` or `new` (an older console wrote `session`, which is a chat)
    pub kind: String,
    pub id: Option<String>,
    pub provider: Option<String>,
    pub title: Option<String>,
    pub project: Option<String>,
    pub cwd: Option<String>,
    pub path: Option<String>,
}

/// What is being written, for the next time the console opens: the draft of
/// console-state.json. `files` is the staged files' list as the file has it
/// (`Name`, `Path`, `Dir`, `Size`): this module keeps it whole, as staging
/// is stage.rs's.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub target: Option<DraftTarget>,
    pub text: String,
    pub files: Value,
    pub when: String,
    pub when_value: String,
    pub mode: String,
    pub model: String,
    pub sandbox: String,
    pub new_cwd: String,
    pub new_name: String,
}

fn opt(s: &Option<String>) -> Value {
    s.as_ref().map_or(Value::Null, |s| json!(s))
}

/// `$s.draft = [pscustomobject]@{ target; text; files; when; whenValue; mode;
/// model; sandbox; newCwd; newName }` of Save-ChatConsoleDraft, as
/// ConvertTo-Json writes it: the same keys in the same order, a null for a
/// target none, a list for the files.
pub fn draft_value(d: &Draft) -> Value {
    let target = d.target.as_ref().map_or(Value::Null, |t| {
        json!({
            "Kind": t.kind, "Id": opt(&t.id), "Provider": opt(&t.provider),
            "Title": opt(&t.title), "Project": opt(&t.project),
            "Cwd": opt(&t.cwd), "Path": opt(&t.path),
        })
    });
    let files = match &d.files {
        Value::Array(_) => d.files.clone(),
        Value::Null => json!([]),
        one => json!([one]),
    };
    json!({
        "target": target, "text": d.text, "files": files, "when": d.when,
        "whenValue": d.when_value, "mode": d.mode, "model": d.model,
        "sandbox": d.sandbox, "newCwd": d.new_cwd, "newName": d.new_name,
    })
}

/// A property of an object by name, case apart (`$d.Prop`).
fn field<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    let m = v.as_object()?;
    held(m, name).and_then(|k| m.get(&k))
}

/// `[string]$x`: null is empty, a bool is `True` or `False`.
fn text_of(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(true)) => "True".into(),
        Some(Value::Bool(false)) => "False".into(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => other.to_string(),
    }
}

/// A property that may be null: the string, none for null or absent.
fn maybe(v: &Value, name: &str) -> Option<String> {
    match field(v, name) {
        None | Some(Value::Null) => None,
        other => Some(text_of(other)),
    }
}

/// The draft `Restore-ChatConsoleDraft` reads out of the
/// state, none where there is none. A target of kind `new` stays a new chat;
/// any other is a chat. `now` is a draft from before Next had its name, and
/// `at` (the WPF console's own choice, gone since D27) reads as `in`, its
/// time kept, so it is never sent early.
pub fn draft_of(s: &Value) -> Option<Draft> {
    let d = field(s, "draft").filter(|d| d.is_object())?;
    let target = field(d, "target")
        .filter(|t| t.is_object())
        .map(|t| DraftTarget {
            kind: if text_of(field(t, "Kind")).eq_ignore_ascii_case("new") {
                "new".into()
            } else {
                "chat".into()
            },
            id: maybe(t, "Id"),
            provider: maybe(t, "Provider"),
            title: maybe(t, "Title"),
            project: maybe(t, "Project"),
            cwd: maybe(t, "Cwd"),
            path: maybe(t, "Path"),
        });
    let when = text_of(field(d, "when"));
    Some(Draft {
        target,
        text: text_of(field(d, "text")),
        files: field(d, "files").cloned().unwrap_or(Value::Null),
        when: if when.eq_ignore_ascii_case("now") || when.is_empty() {
            "next".into()
        } else if when.eq_ignore_ascii_case("at") {
            "in".into()
        } else {
            when.to_lowercase()
        },
        when_value: text_of(field(d, "whenValue")),
        mode: text_of(field(d, "mode")),
        model: text_of(field(d, "model")),
        sandbox: text_of(field(d, "sandbox")),
        new_cwd: text_of(field(d, "newCwd")),
        new_name: text_of(field(d, "newName")),
    })
}

/// Words in a job's box that are longer than this, in bytes, are not kept:
/// the state is rewritten whole each time, and nobody types this much.
pub const TYPED_MAX: usize = 256 * 1024;

/// The state's `typed`: what was typed for a job and neither saved nor sent,
/// as (job id, what it was typed for, the words).
pub fn typed_value(typed: &[(String, Words, String)]) -> Value {
    typed
        .iter()
        .filter(|(_, _, text)| text.len() <= TYPED_MAX)
        .map(|(job, kind, text)| {
            let kind = match kind {
                Words::Prompt => "prompt",
                Words::Message => "message",
            };
            json!({ "job": job, "kind": kind, "text": text })
        })
        .collect()
}

/// [typed_value] read back: none for a state without it, and an entry that
/// does not say all three is passed over.
pub fn typed_of(s: &Value) -> Vec<(String, Words, String)> {
    let list = field(s, "typed").and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(|e| {
            let kind = match field(e, "kind")?.as_str()? {
                "prompt" => Words::Prompt,
                "message" => Words::Message,
                _ => return None,
            };
            let job = field(e, "job")?.as_str()?.to_string();
            let text = field(e, "text")?.as_str()?.to_string();
            (text.len() <= TYPED_MAX).then_some((job, kind, text))
        })
        .collect()
}

/// The state written as Save-ChatqJson writes it: UTF-8 with no byte order
/// mark, aside and swapped in ([fsx::save_text]), so the WPF console and the
/// phone board never read half. Indented, as ConvertTo-Json is.
pub fn write_state(path: &std::path::Path, s: &Value) -> std::io::Result<()> {
    chatq_core::fsx::save_text(path, &format!("{s:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;

    #[test]
    fn a_property_is_set_under_the_key_the_file_has_it_by() {
        let mut s = read_state(Some(r#"{"Max": true, "W": 900, "extra": [1]}"#));
        put(&mut s, "max", json!(false));
        put(&mut s, "w", json!(1000));
        put(&mut s, "new", json!("x"));
        assert_eq!(s["Max"], json!(false));
        assert_eq!(s["W"], json!(1000));
        assert!(s.get("max").is_none() && s.get("w").is_none());
        assert_eq!(s["new"], json!("x"));
        assert_eq!(s["extra"], json!([1]));
        put(&mut Value::Null, "a", json!(1));
    }

    /// Save-ChatConsoleDraft: max false always (this console has no Maximize),
    /// the size (units) only while normal, the panes when measured; halves go to the even side; what else the
    /// state holds, the draft above all, stays as it was.
    #[test]
    fn the_window_is_kept_as_the_draft_saver_keeps_it_and_the_rest_stays() {
        let mut s = read_state(Some(
            r#"{"x": 5, "y": 6, "draft": {"text": "hi", "files": []}, "folders": ["C:\\a"], "other": 1}"#,
        ));
        kept(
            &mut s,
            &Window {
                size: Some((980.5, 681.5)),
                left: 312.5,
                queue: 0.0,
            },
        );
        assert_eq!(
            (s["max"].clone(), s["w"].clone(), s["h"].clone()),
            (json!(false), json!(980), json!(682))
        );
        assert_eq!(
            (s["units"].clone(), s["left"].clone()),
            (json!(true), json!(312))
        );
        assert_eq!(s["queue"], json!(230), "unmeasured: as it was");
        assert!(s.get("x").is_none() && s.get("y").is_none());
        assert_eq!(s["draft"]["text"], json!("hi"));
        assert_eq!(
            (s["folders"].clone(), s["other"].clone()),
            (json!(["C:\\a"]), json!(1))
        );
        // not normal (Windows maximized it): the size it had is the one kept
        kept(
            &mut s,
            &Window {
                size: None,
                left: 300.0,
                queue: 200.0,
            },
        );
        assert_eq!(
            (s["max"].clone(), s["w"].clone()),
            (json!(false), json!(980))
        );
        assert_eq!(s["queue"], json!(200));
    }

    /// A state saved maximized (by the WPF console, or by this one before it
    /// lost Maximize) opens at its normal size: the size it holds is read,
    /// `max` is read as a flag nothing here acts on, and the first save
    /// writes it false, under the key the file has it by, the size kept.
    #[test]
    fn a_state_saved_maximized_is_kept_normal_with_its_size() {
        let mut s = read_state(Some(
            r#"{"Max": true, "w": 900, "h": 600, "units": true, "left": 310}"#,
        ));
        assert_eq!(s["Max"], json!(true));
        kept(
            &mut s,
            &Window {
                size: None,
                left: 310.0,
                queue: 0.0,
            },
        );
        assert_eq!(s["Max"], json!(false));
        assert!(s.get("max").is_none());
        assert_eq!((s["w"].clone(), s["h"].clone()), (json!(900), json!(600)));
    }

    #[test]
    fn the_state_is_written_whole_and_reads_back_as_it_was() {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("console-test")
            .join("state");
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("console-state.json");
        let mut s = read_state(Some(r#"{"draft": {"text": "h\u00e9llo \"q\""}}"#));
        kept(
            &mut s,
            &Window {
                size: Some((900.0, 600.0)),
                left: 280.0,
                queue: 240.0,
            },
        );
        write_state(&p, &s).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(!text.starts_with('\u{feff}'));
        assert_eq!(read_state(Some(&text)), s);
        assert!(!d.join("console-state.json.tmp").exists());
    }

    /// Every case says what Read-ChatConsoleState said. The input's `file`
    /// is written as JSON (ConvertTo-Json), `raw` is the text itself, and
    /// neither means the file is missing.
    #[test]
    fn every_state_case_says_what_powershell_said() {
        let n = testkit::check("state", |i| {
            let text = if let Some(r) = i.get("raw") {
                Some(r.as_str().unwrap().to_string())
            } else {
                i.get("file").map(|f| f.to_string())
            };
            let bom = i.get("bom").is_some_and(|b| b == &json!(true));
            let text = text.map(|t| if bom { format!("\u{feff}{t}") } else { t });
            read_state(text.as_deref())
        });
        assert!(n >= 42, "cases: {n}");
    }

    fn draft() -> Draft {
        Draft {
            target: Some(DraftTarget {
                kind: "chat".into(),
                id: Some("0c0c".into()),
                provider: Some("claude".into()),
                title: Some("add the search box".into()),
                project: Some("Mk5".into()),
                cwd: Some("C:\\work\\Mk5".into()),
                path: None,
            }),
            text: "line one\nline \"two\" h\u{e9}llo".into(),
            files: json!([{"Name": "a.png", "Path": "C:\\a.png", "Dir": false, "Size": 3}]),
            when: "in".into(),
            when_value: "90m".into(),
            mode: "plan".into(),
            model: "opus".into(),
            sandbox: "".into(),
            new_cwd: "C:\\work".into(),
            new_name: "notes".into(),
        }
    }

    /// Save-ChatConsoleDraft's keys, in its order, and Restore-ChatConsoleDraft
    /// reads back what was written - the files kept as the file has them.
    #[test]
    fn a_draft_is_written_as_the_draft_saver_writes_it_and_reads_back() {
        let d = draft();
        let v = draft_value(&d);
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "target",
                "text",
                "files",
                "when",
                "whenValue",
                "mode",
                "model",
                "sandbox",
                "newCwd",
                "newName"
            ]
        );
        let tk: Vec<&str> = v["target"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            tk,
            ["Kind", "Id", "Provider", "Title", "Project", "Cwd", "Path"]
        );
        assert_eq!(v["target"]["Path"], Value::Null);
        let mut s = read_state(None);
        put(&mut s, "draft", v);
        assert_eq!(draft_of(&s), Some(d));
    }

    /// A new chat has no id, title or project (null, not an empty string); no
    /// target at all is null; staged files that are none are a list.
    #[test]
    fn a_new_chats_draft_keeps_its_nulls_and_no_target_is_null() {
        let mut d = draft();
        d.target = Some(DraftTarget {
            kind: "new".into(),
            cwd: Some("C:\\work".into()),
            provider: Some("claude".into()),
            ..DraftTarget::default()
        });
        d.files = Value::Null;
        let v = draft_value(&d);
        assert_eq!(v["target"]["Kind"], json!("new"));
        assert_eq!(v["target"]["Id"], Value::Null);
        assert_eq!(v["files"], json!([]));
        d.target = None;
        assert_eq!(draft_value(&d)["target"], Value::Null);
    }

    /// An older console's draft: `session` is a chat, `now` is Next, and the
    /// WPF console's At reads as In with its time, never sent early (K36).
    #[test]
    fn an_older_draft_reads_as_the_newer_console_has_it() {
        let s = read_state(Some(
            r#"{"draft": {"target": {"Kind": "session", "Id": "x"}, "text": "t",
                "when": "at", "whenValue": "14:30", "files": null}}"#,
        ));
        let d = draft_of(&s).unwrap();
        assert_eq!(d.target.unwrap().kind, "chat");
        assert_eq!((d.when.as_str(), d.when_value.as_str()), ("in", "14:30"));
        for (said, want) in [
            ("now", "next"),
            ("", "next"),
            ("Turn", "turn"),
            ("In", "in"),
        ] {
            let s = read_state(Some(&format!(r#"{{"draft": {{"when": "{said}"}}}}"#)));
            assert_eq!(draft_of(&s).unwrap().when, want, "{said:?}");
        }
        assert_eq!(draft_of(&read_state(Some(r#"{"draft": null}"#))), None);
        assert_eq!(draft_of(&read_state(Some(r#"{"draft": "x"}"#))), None);
    }

    /// What was typed for a job reads back as it was written; a state from
    /// before it was kept, a damaged one and half an entry read as nothing,
    /// and words past the cap are not kept.
    #[test]
    fn typed_words_read_back_and_an_older_or_damaged_state_has_none() {
        let typed = vec![
            (
                "j1".to_string(),
                Words::Prompt,
                "h\u{e9}\n\"q\"".to_string(),
            ),
            ("j2".to_string(), Words::Message, "go on".to_string()),
        ];
        let mut s = read_state(None);
        put(&mut s, "typed", typed_value(&typed));
        assert_eq!(typed_of(&read_state(Some(&s.to_string()))), typed);
        for t in [
            r#"{"draft": {"text": "hi"}}"#,
            "not json",
            r#"{"typed": "x"}"#,
            r#"{"typed": [5, {"job": "j1"}, {"job": "j1", "kind": "other", "text": "t"}]}"#,
        ] {
            assert!(typed_of(&read_state(Some(t))).is_empty(), "{t}");
        }
        let long = "x".repeat(TYPED_MAX + 1);
        let v = typed_value(&[("j1".into(), Words::Message, long.clone())]);
        assert_eq!(v, json!([]));
        let s = json!({ "typed": [{ "job": "j1", "kind": "message", "text": long }] });
        assert!(typed_of(&s).is_empty());
    }

    #[test]
    fn a_top_level_value_that_is_not_an_object_reads_as_empty() {
        for t in ["5", "[1]", "\"x\"", "true"] {
            assert_eq!(read_state(Some(t))["left"], json!(300), "{t}");
        }
    }
}
