//! What the live-chat pieces share: the case-blind maps PowerShell's `@{}`
//! is, a process as [Get-ChatProcessTable](src/overlay-data.ps1) lists it,
//! and one `<home>/sessions/<pid>.json` as
//! [Read-ChatqSessionRegistry](src/live-chats.ps1) makes it. Moved from the
//! overlay collector's `types`, which re-exports each at its old path, so
//! chatqd can use them without the overlay's crates.

use crate::json::to_ps_string;
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use std::collections::HashMap;

// ---------------------------------------------------------------- keys

/// A key as a `@{}` hashtable compares it: case-blind, as
/// [chatq_core::json::ieq] is (`to_uppercase`, which is ASCII's on ASCII).
pub fn fold(s: &str) -> String {
    s.to_uppercase()
}

/// A PowerShell `@{}` or `[ordered]@{}` of string keys: looked up
/// case-blind, iterated in insertion order. Setting a key already there
/// keeps its first spelling and its place, as both do; [CiMap::remove] then
/// [CiMap::insert] moves one to the end.
#[derive(Clone, Debug)]
pub struct CiMap<V> {
    items: Vec<(String, V)>,
    index: HashMap<String, usize>,
}

/// A `@{}` used as a set (`$h[$k] = $true`).
pub type CiSet = CiMap<()>;

impl<V> Default for CiMap<V> {
    fn default() -> Self {
        CiMap {
            items: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<V> CiMap<V> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(&fold(key))
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.index.get(&fold(key)).map(|&i| &self.items[i].1)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        match self.index.get(&fold(key)) {
            Some(&i) => Some(&mut self.items[i].1),
            None => None,
        }
    }

    /// The key as first spelled.
    pub fn key_of(&self, key: &str) -> Option<&str> {
        self.index
            .get(&fold(key))
            .map(|&i| self.items[i].0.as_str())
    }

    /// `$h[$key] = $value`: the old value, if the key was there.
    pub fn insert(&mut self, key: impl Into<String>, value: V) -> Option<V> {
        let key = key.into();
        let f = fold(&key);
        match self.index.get(&f) {
            Some(&i) => Some(std::mem::replace(&mut self.items[i].1, value)),
            None => {
                self.index.insert(f, self.items.len());
                self.items.push((key, value));
                None
            }
        }
    }

    /// `$h.Remove($key)`
    pub fn remove(&mut self, key: &str) -> Option<V> {
        let i = self.index.remove(&fold(key))?;
        let (_, v) = self.items.remove(i);
        for j in self.index.values_mut() {
            if *j > i {
                *j -= 1;
            }
        }
        Some(v)
    }

    /// Keeps the entries `keep` says yes to, in their order.
    pub fn retain(&mut self, mut keep: impl FnMut(&str, &V) -> bool) {
        self.items.retain(|(k, v)| keep(k, v));
        self.reindex();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.index.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &V)> {
        self.items.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&str, &mut V)> {
        self.items.iter_mut().map(|(k, v)| (k.as_str(), v))
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(|(k, _)| k.as_str())
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.items.iter().map(|(_, v)| v)
    }

    fn reindex(&mut self) {
        self.index = self
            .items
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (fold(k), i))
            .collect();
    }
}

impl<V> FromIterator<(String, V)> for CiMap<V> {
    fn from_iter<T: IntoIterator<Item = (String, V)>>(iter: T) -> Self {
        let mut m = CiMap::new();
        for (k, v) in iter {
            m.insert(k, v);
        }
        m
    }
}

/// A JSON object, in its order; a key repeated in another case keeps the
/// first spelling and the last value.
impl<'de, V: DeserializeOwned> Deserialize<'de> for CiMap<V> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let m = Map::<String, Value>::deserialize(d)?;
        let mut out = CiMap::new();
        for (k, v) in m {
            out.insert(k, serde_json::from_value(v).map_err(D::Error::custom)?);
        }
        Ok(out)
    }
}

/// A process as [Get-ChatProcessTable](src/overlay-data.ps1) lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Proc {
    /// `Pid`
    pub pid: u32,
    /// `Parent`: th32ParentProcessID
    pub parent: u32,
    /// `Name`: the image name with `.exe` cut (case-blind), its case kept
    pub name: String,
    /// `Start`, as the raw FILETIME `GetProcessTimes` gave (which
    /// `StartTime.ToFileTimeUtc()` round-trips); None where it could not be
    /// read, which every start test lets pass
    pub created: Option<u64>,
}

/// One `<claudeHome>/sessions/<pid>.json`, as
/// [Read-ChatqSessionRegistry](src/live-chats.ps1) makes it. Raw fields keep
/// the JSON value; the rest are `[string]` casts (`''` for none).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    /// `Pid`: `[int]$o.pid`
    #[serde(alias = "Pid")]
    pub pid: i32,
    /// `SessionId`
    #[serde(alias = "SessionId")]
    pub session_id: String,
    /// `Cwd`
    #[serde(alias = "Cwd")]
    pub cwd: String,
    /// `Status`: `waiting`, `busy`, `idle`, `shell` or empty, case kept; a
    /// word none of them reads `busy` ([Entry::status_word])
    #[serde(alias = "Status")]
    pub status: String,
    /// `StatusWord`: the registry's own word where this version does not know
    /// it, else empty
    #[serde(alias = "StatusWord")]
    pub status_word: String,
    /// `WaitingFor`: raw, a string or an object
    #[serde(alias = "WaitingFor")]
    pub waiting_for: Option<Value>,
    /// `Name`
    #[serde(alias = "Name")]
    pub name: String,
    /// `Kind`: `interactive`, `print`, or empty
    #[serde(alias = "Kind")]
    pub kind: String,
    /// `ProcStart`: raw; a FILETIME digit string on Windows
    #[serde(alias = "ProcStart")]
    pub proc_start: Option<Value>,
    /// `StartedAt`: raw, epoch ms
    #[serde(alias = "StartedAt")]
    pub started_at: Option<Value>,
    /// `UpdatedAt`: raw, epoch ms
    #[serde(alias = "UpdatedAt")]
    pub updated_at: Option<Value>,
    /// `StatusUpdatedAt`: raw, carried while the status holds
    #[serde(alias = "StatusUpdatedAt")]
    pub status_updated_at: Option<Value>,
    /// `PidDomain`: `win32:<HOST>`
    #[serde(alias = "PidDomain")]
    pub pid_domain: String,
    /// `Entrypoint`: `claude-vscode`, `cli`, `sdk-*`, ...
    #[serde(alias = "Entrypoint")]
    pub entrypoint: String,
    /// `Version`
    #[serde(alias = "Version")]
    pub version: String,
}

impl Entry {
    /// `$pk`: `"$($e.Pid)|$($e.ProcStart)|$($e.StartedAt)"`, the key of
    /// `$Ctx.Alive` and `$Ctx.Chains`.
    pub fn pid_key(&self) -> String {
        format!(
            "{}|{}|{}",
            self.pid,
            raw_text(self.proc_start.as_ref()),
            raw_text(self.started_at.as_ref())
        )
    }
}

pub fn raw_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        v => to_ps_string(v),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ci_map_is_a_ps_hashtable() {
        let mut m: CiMap<i32> = CiMap::new();
        assert_eq!(m.insert("Abc", 1), None);
        m.insert("def", 2);
        assert_eq!(m.insert("ABC", 3), Some(1));
        assert_eq!(m.key_of("abc"), Some("Abc"));
        assert_eq!(m.keys().collect::<Vec<_>>(), ["Abc", "def"]);
        assert_eq!(m.remove("aBc"), Some(3));
        assert_eq!(m.get("DEF"), Some(&2));
        m.insert("abc", 4);
        assert_eq!(m.keys().collect::<Vec<_>>(), ["def", "abc"]);
        m.retain(|k, _| k != "def");
        assert_eq!(m.get("ABC"), Some(&4));
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn a_pid_key_renders_raw_values_as_ps_does() {
        let e = Entry {
            pid: 12,
            proc_start: Some(Value::from("134346197461820071")),
            started_at: Some(Value::from(1_700_000_000_000_i64)),
            ..Entry::default()
        };
        assert_eq!(e.pid_key(), "12|134346197461820071|1700000000000");
        assert_eq!(Entry::default().pid_key(), "0||");
    }
}
