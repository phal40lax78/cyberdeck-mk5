//! Writing data/config.json, for what chatq-core writes of it: the `push`
//! block ([pushconf](crate::pushconf)) and the `reply` block of a pairing
//! ([pairing](crate::pairing)). Under data/config.lock, as
//! every writer of config holds it, the rest of the file as it
//! was.

use crate::fsx;
use crate::json::to_pretty;
use crate::paths::Paths;
use crate::secret;
use crate::time::Flavour;
use serde_json::{Map, Value, json};
use std::fmt;
use std::time::Duration;

/// A secret as config.json holds one.
pub fn protect(text: &str) -> Result<Value, String> {
    if cfg!(windows) {
        let hex = secret::protect(text).ok_or("the secret could not be protected")?;
        Ok(json!({"value": hex, "protected": true}))
    } else {
        Ok(json!({"value": text, "protected": false}))
    }
}

/// Why [change] wrote nothing. Its `Display` is the line pairing and push
/// have always shown.
#[derive(Debug, PartialEq, Eq)]
pub enum ChangeError {
    /// data/config.lock is held
    Busy,
    /// the file reads only repaired or lossy (SPEC 2.2): PowerShell reads
    /// and writes it as it is, so the change is PowerShell's
    Theirs,
    /// the file does not read, or is no object; the line that says which
    Unreadable(&'static str),
    /// `change` said no
    Edit(String),
    /// the file could not be saved
    Save(String),
}

const UNREADABLE: &str = "config.json cannot be read - left as it is";

impl fmt::Display for ChangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ChangeError::Busy => "data/config.lock is held by another process",
            ChangeError::Theirs => UNREADABLE,
            ChangeError::Unreadable(line) => line,
            ChangeError::Edit(why) | ChangeError::Save(why) => why,
        })
    }
}

impl From<ChangeError> for String {
    fn from(e: ChangeError) -> String {
        e.to_string()
    }
}

/// config.json read again under its lock, `change`d and saved whole. A file
/// that does not read as written is left as it is. `change` returns false to
/// write nothing. The lock is released before this returns, so nothing else
/// is locked under it.
pub fn change(
    p: &Paths,
    fl: Flavour,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<bool, String>,
) -> Result<(), ChangeError> {
    let path = p.config();
    let lock = path.with_file_name("config.lock");
    let _held = fsx::lock_for(&lock, Duration::from_secs(3)).ok_or(ChangeError::Busy)?;
    let mut cfg = match fsx::read_json_raw(&path, fl) {
        Some((_, t)) if !t.repaired && !t.lossy => match t.value {
            Some(Value::Object(m)) => m,
            _ => {
                return Err(ChangeError::Unreadable(
                    "config.json is no object - left as it is",
                ));
            }
        },
        Some(_) => return Err(ChangeError::Theirs),
        None if !path.exists() => Map::new(),
        None => return Err(ChangeError::Unreadable(UNREADABLE)),
    };
    if !change(&mut cfg).map_err(ChangeError::Edit)? {
        return Ok(());
    }
    fsx::save_private(&path, &to_pretty(&Value::Object(cfg)))
        .map_err(|e| ChangeError::Save(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_nothing_was_written() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/configfile_why");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).expect("a scratch data/");
        let p = Paths::new(root.to_str().expect("a UTF-8 path"));
        let save = |text: &[u8]| std::fs::write(p.config(), text).expect("written");
        let go = || change(&p, Flavour::Desktop, |_| Ok(true));

        save(b"[1]");
        assert_eq!(
            go().map_err(String::from),
            Err("config.json is no object - left as it is".to_string())
        );
        // a bad byte reads lossy: not this side's to save
        save(b"{\"a\":\"\xff\"}");
        assert_eq!(go(), Err(ChangeError::Theirs));
        assert_eq!(
            std::fs::read(p.config()).expect("read"),
            b"{\"a\":\"\xff\"}"
        );
        save(b"{ no");
        assert_eq!(go(), Err(ChangeError::Unreadable(UNREADABLE)));
        save(b"{}");
        let no = change(&p, Flavour::Desktop, |_| Err("no".into()));
        assert_eq!(no, Err(ChangeError::Edit("no".into())));
        assert_eq!(go(), Ok(()));
    }

    #[test]
    fn a_save_waits_for_the_lock_and_keeps_what_its_holder_wrote() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/configfile_wait");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).expect("a scratch data/");
        let p = Paths::new(root.to_str().expect("a UTF-8 path"));
        std::fs::write(p.config(), b"{}").expect("written");
        let held = fsx::try_lock(&p.config().with_file_name("config.lock")).expect("the lock");
        let path = p.config();
        let holder = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            std::fs::write(path, br#"{"theirs":1}"#).expect("written");
            drop(held);
        });
        let got = change(&p, Flavour::Desktop, |c| {
            c.insert("mine".into(), Value::from(2));
            Ok(true)
        });
        holder.join().expect("the holder");
        assert_eq!(got, Ok(()));
        let cfg = fsx::read_json(&p.config(), Flavour::Desktop).expect("config.json");
        assert_eq!(
            (&cfg["theirs"], &cfg["mine"]),
            (&Value::from(1), &Value::from(2))
        );
    }
}
