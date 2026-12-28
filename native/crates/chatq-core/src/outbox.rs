//! data/outbox, one file for each live alert on its way, as
//! [Send-ChatqLiveAlert](src/phone.ps1) writes it: the event, the text, the
//! priority and the chat it is about. The sender takes each and sends it
//! ([Send-ChatqOutbox](src/phone.ps1), chatq_send::outbox), reading it with
//! what is here.

use crate::fsx;
use crate::json::{get, ps_return, to_pretty, to_ps_string, truthy};
use crate::paths::Paths;
use crate::time::{Flavour, Instant, stamp_utc};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

/// What one alert says. An empty string is a field with nothing to say:
/// `provider`, `job_id` and `kind` are then left out of the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub event: String,
    pub text: String,
    pub priority: i64,
    pub session_id: String,
    pub title: String,
    pub cwd: String,
    pub path: String,
    /// the chat's Claude home, null in the file for none
    pub home: Option<String>,
    pub provider: String,
    pub job_id: String,
    pub kind: String,
}

/// `data/outbox/<name>.json`, its keys in Send-ChatqLiveAlert's order, `at`
/// the time it was handed over. The file's path.
pub fn write(p: &Paths, e: &Entry, name: &str, now: Instant) -> io::Result<PathBuf> {
    let mut o = Map::new();
    for (k, v) in [
        ("v", json!(1)),
        ("at", json!(stamp_utc(now))),
        ("event", json!(e.event)),
        ("text", json!(e.text)),
        ("priority", json!(e.priority)),
        ("sessionId", json!(e.session_id)),
        ("title", json!(e.title)),
        ("cwd", json!(e.cwd)),
        ("path", json!(e.path)),
        ("home", json!(e.home.as_deref().filter(|h| !h.is_empty()))),
    ] {
        o.insert(k.to_string(), v);
    }
    for (k, v) in [
        ("provider", &e.provider),
        ("jobId", &e.job_id),
        ("kind", &e.kind),
    ] {
        if !v.is_empty() {
            o.insert(k.to_string(), json!(v));
        }
    }
    let file = p.outbox_dir().join(format!("{name}.json"));
    fsx::save_text(&file, &to_pretty(&Value::Object(o)))?;
    Ok(file)
}

/// What an outbox file reads as.
#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    /// an alert: an object with an event
    Alert(Value),
    NotAnAlert,
    /// it reads only repaired or lossy: what it says is PowerShell's to tell
    PsOnly,
}

/// [Send-ChatqOutboxFile](src/phone.ps1)'s read of one file.
pub fn read(path: &Path, fl: Flavour) -> Read {
    let Some((_, t)) = fsx::read_json_raw(path, fl) else {
        return Read::NotAnAlert;
    };
    if t.repaired || t.lossy {
        return Read::PsOnly;
    }
    match ps_return(t.value, fl) {
        Some(v) if truthy(get(Some(&v), "event")) => Read::Alert(v),
        _ => Read::NotAnAlert,
    }
}

/// [ConvertTo-ChatqLiveJob](src/phone.ps1): what a live alert says about its
/// chat, in a job's shape.
pub fn live_job(a: &Value) -> Value {
    let f = |n: &str| {
        get(Some(a), n)
            .filter(|v| truthy(Some(v)))
            .map(|v| to_ps_string(Some(v)))
    };
    json!({
        "id": null, "seq": null, "sessionId": f("sessionId"),
        "provider": f("provider").unwrap_or_else(|| "claude".into()),
        "title": f("title"), "path": f("path"), "cwd": f("cwd"), "home": f("home"),
        "state": "live", "live": true,
    })
}

/// The `*.json` files of `dir` not in `done`, by write time then name.
pub fn list(dir: &Path, done: &HashSet<String>) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let wanted = name.to_ascii_lowercase().ends_with(".json") && !done.contains(&name);
            let at = e.metadata().and_then(|m| m.modified()).ok();
            wanted.then(|| (at, name, e.path()))
        })
        .collect();
    files.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    files.into_iter().map(|f| f.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_holds_the_keys_in_powershells_order() {
        let root = std::env::temp_dir().join(format!("chatq-outbox-{}", std::process::id()));
        let p = Paths::new(root.to_str().unwrap());
        let now = chrono::DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let mut e = Entry {
            event: "usage".into(),
            text: "Claude 5h at 91%".into(),
            kind: "threshold".into(),
            ..Entry::default()
        };
        let f = write(&p, &e, "abc", now).unwrap();
        assert_eq!(f, p.outbox_dir().join("abc.json"));
        let keys = |f: &PathBuf| -> Vec<String> {
            let v: Value = serde_json::from_slice(&std::fs::read(f).unwrap()).unwrap();
            v.as_object().unwrap().keys().cloned().collect()
        };
        let common = [
            "v",
            "at",
            "event",
            "text",
            "priority",
            "sessionId",
            "title",
            "cwd",
            "path",
            "home",
        ];
        assert_eq!(keys(&f)[..10], common);
        assert_eq!(keys(&f)[10..], ["kind"]);
        e.provider = "codex".into();
        e.job_id = "j1".into();
        e.home = Some("D:\\h".into());
        let f = write(&p, &e, "def", now).unwrap();
        assert_eq!(keys(&f)[10..], ["provider", "jobId", "kind"]);
        let v: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        assert_eq!(v["home"], "D:\\h");
        assert_eq!(v["sessionId"], "");
        let _ = std::fs::remove_dir_all(root);
    }
}
