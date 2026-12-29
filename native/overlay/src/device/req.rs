// data/device-req (docs/desk-device-spec.md 5.4): what an op asks of the
// running link, since only the link holds a session. A request is
// `<stamp>-<op>.json`, written aside and renamed, so a half-written one is
// never taken; the link takes them oldest first and removes each when it is
// done or refused. The op's name is the file name's: what the link
// needs of the file is the pack a `sync` names or the firmware an `update`
// does, and no secret ever is in it.

use std::io;
use std::path::{Path, PathBuf};

use chatq_overlay_collect::paths::OverlayPaths;

use super::update::Ui;

pub struct Request {
    pub path: PathBuf,
    /// the file's name without `.json`: what device.json's `work.id` names
    /// after a `forget`
    pub stem: String,
    pub op: String,
}

/// Leaves a request for `op`; its stem.
pub fn put(paths: &OverlayPaths, op: &str) -> io::Result<Request> {
    leave(paths, op, serde_json::json!({ "op": op }))
}

/// A `sync` for the pack `id`; "" for the skin the device should wear.
pub fn put_sync(paths: &OverlayPaths, id: &str) -> io::Result<Request> {
    leave(paths, "sync", serde_json::json!({ "op": "sync", "id": id }))
}

/// An `update` to the `ui` firmware.
pub fn put_update(paths: &OverlayPaths, ui: Ui) -> io::Result<Request> {
    let body = serde_json::json!({ "op": "update", "ui": ui.word() });
    leave(paths, "update", body)
}

/// The pack a `sync` names; "" for none.
pub fn id(r: &Request) -> String {
    word(r, "id")
}

/// The firmware an `update` names.
pub fn ui(r: &Request) -> Ui {
    Ui::of(&word(r, "ui")).unwrap_or_default()
}

fn word(r: &Request, key: &str) -> String {
    let body = chatq_core::fsx::read_json(&r.path, chatq_core::time::Flavour::Desktop);
    body.and_then(|b| b[key].as_str().map(str::to_string))
        .unwrap_or_default()
}

fn leave(paths: &OverlayPaths, op: &str, body: serde_json::Value) -> io::Result<Request> {
    let stem = format!("{}-{op}", chrono::Utc::now().format("%Y%m%dT%H%M%S%6f"));
    let path = paths.device_req().join(format!("{stem}.json"));
    chatq_core::fsx::save_text(&path, &body.to_string())?;
    Ok(Request {
        path,
        stem,
        op: op.to_string(),
    })
}

/// The requests waiting, oldest first (the stamp sorts). A `.tmp` still being
/// written is not one.
pub fn pending(paths: &OverlayPaths) -> Vec<Request> {
    let Ok(dir) = std::fs::read_dir(paths.device_req()) else {
        return Vec::new();
    };
    let mut all: Vec<Request> = dir
        .filter_map(|e| {
            let path = e.ok()?.path();
            let stem = path
                .file_name()?
                .to_str()?
                .strip_suffix(".json")?
                .to_string();
            let op = stem.split_once('-').map(|(_, op)| op.to_string())?;
            Some(Request { path, stem, op })
        })
        .collect();
    all.sort_by(|a, b| a.stem.cmp(&b.stem));
    all
}

pub fn done(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// A link that starts takes none of an earlier one's: a `forget` left by an op
/// that died would otherwise end the next pairing.
pub fn clear(paths: &OverlayPaths) {
    for r in pending(paths) {
        done(&r.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;

    #[test]
    fn requests_come_oldest_first_and_a_tmp_is_not_one() {
        let data = testkit::data_dir("req");
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        assert!(pending(&paths).is_empty());
        let first = put(&paths, "set").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        put(&paths, "forget").unwrap();
        std::fs::write(paths.device_req().join("0-set.json.tmp"), "{").unwrap();
        let ops: Vec<String> = pending(&paths).into_iter().map(|r| r.op).collect();
        assert_eq!(ops, ["set", "forget"]);
        done(&first.path);
        assert_eq!(pending(&paths).len(), 1);
        clear(&paths);
        assert!(pending(&paths).is_empty());
    }
}
