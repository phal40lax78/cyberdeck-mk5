//! The question a Claude transcript is waiting on, over the tail of the file,
//! with [checkpoint::real_prompt](crate::checkpoint::real_prompt) for what
//! counts as a real prompt. Each candidate line is parsed with `serde_json`,
//! where PowerShell reads it leniently: a line 5.1 reads
//! though it is no JSON is skipped here (native/SPEC.md 5.5.6 D3). Vector:
//! native/vectors/ask-pending.json.

use crate::askhook::questions::{self, Question};
use crate::checkpoint::real_prompt;
use crate::json::{eq_true, fix_lone_surrogates, get, ieq, to_ps_string, truthy};
use crate::live::index::read_tail;
use crate::time::{Flavour, Instant, Zone, date_of_in};
use crate::transcript::get_json_string;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The tail read first, then the one read when that holds no assistant record.
const TAILS: [u64; 2] = [1 << 20, 4 << 20];

/// A pending AskUserQuestion call: `ToolUseId`, `At`, `Mode`, `Questions`
/// (whole, in order) and `Raw` (the call's input as parsed).
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub tool_use_id: String,
    pub at: Option<Instant>,
    pub mode: Option<String>,
    pub questions: Vec<Question>,
    pub raw: Value,
}

/// A line's assistant record and the last AskUserQuestion block in it.
fn call_of(line: &str) -> Option<(Value, Value)> {
    // PowerShell reads a lone surrogate escape (text cut mid-emoji); serde_json does not
    let o: Value = serde_json::from_str(&fix_lone_surrogates(line)).ok()?;
    if !truthy(Some(&o))
        || !ieq(&to_ps_string(get(Some(&o), "type")), "assistant")
        || eq_true(get(Some(&o), "isSidechain"))
    {
        return None;
    }
    let msg = get(Some(&o), "message").filter(|m| truthy(Some(m)))?;
    let blocks: Vec<&Value> = match get(Some(msg), "content") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(one) => vec![one],
    };
    let call = blocks
        .into_iter()
        .rfind(|b| {
            truthy(Some(b))
                && ieq(&to_ps_string(get(Some(b), "type")), "tool_use")
                && ieq(&to_ps_string(get(Some(b), "name")), "AskUserQuestion")
        })?
        .clone();
    Some((o, call))
}

/// The newest
/// AskUserQuestion call that is not a side chain's, with no `tool_result`
/// for it and no real prompt after it. The tail is 1 MB, then 4 MB when
/// that holds no assistant record at all. None for no file, none pending,
/// or a read that fails.
pub fn pending_ask(path: &Path, fl: Flavour, zone: Zone) -> Option<Pending> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let len = std::fs::metadata(path).ok().filter(|m| m.is_file())?.len();
    for size in TAILS {
        let Some(t) = read_tail(path, size, fl).filter(|t| !t.is_empty()) else {
            break;
        };
        let lines: Vec<&str> = t.split('\n').collect();
        // the first line of a tail is cut in two
        let start = usize::from(size < len);
        let mut saw_assistant = false;
        let mut found = None;
        for i in (start..lines.len()).rev() {
            let l = lines[i];
            if !l.contains("\"type\":\"assistant\"") {
                continue;
            }
            saw_assistant = true;
            if !l.contains("\"AskUserQuestion\"") {
                continue;
            }
            if let Some((rec, call)) = call_of(l) {
                found = Some((i, rec, call));
                break;
            }
        }
        let Some((at_line, rec, call)) = found else {
            if !saw_assistant && size < len {
                continue;
            }
            break;
        };
        let id = to_ps_string(get(Some(&call), "id"));
        let quoted = format!("\"{id}\"");
        let open = !lines[at_line + 1..].iter().any(|l| {
            (!id.is_empty()
                && l.contains("\"type\":\"tool_result\"")
                && l.contains(quoted.as_str()))
                || real_prompt(l, fl)
        });
        if !open {
            return None;
        }
        let input = get(Some(&call), "input").cloned().unwrap_or(Value::Null);
        return Some(Pending {
            tool_use_id: id,
            at: date_of_in(get(Some(&rec), "timestamp"), fl, zone),
            mode: get_json_string(&t, "permissionMode"),
            questions: questions::from_input(&input),
            raw: input,
        });
    }
    None
}

/// What a cached look was made of: length, write time, flavour and zone
/// (`at` and the decode depend on the last two).
type Stamp = (u64, Option<SystemTime>, Flavour, Zone);

/// The last look at each transcript by path, and what was pending then. A
/// board built every 10 s parses nothing new.
#[derive(Default)]
pub struct Cache {
    seen: HashMap<PathBuf, (Stamp, Option<Pending>)>,
}

impl Cache {
    /// [pending_ask], kept by path, length, write time, flavour and zone.
    pub fn get(&mut self, path: &Path, fl: Flavour, zone: Zone) -> Option<Pending> {
        let md = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        let stamp = (md.len(), md.modified().ok(), fl, zone);
        if let Some((seen, result)) = self.seen.get(path)
            && *seen == stamp
        {
            return result.clone();
        }
        let result = pending_ask(path, fl, zone);
        self.seen
            .insert(path.to_path_buf(), (stamp, result.clone()));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(0).unwrap())
    }

    fn call(id: &str) -> String {
        format!(
            "{{\"type\":\"assistant\",\"timestamp\":\"2026-10-15T03:00:10.000Z\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"id\":\"{id}\",\"name\":\"AskUserQuestion\",\"input\":{{\"questions\":[{{\"question\":\"Q?\",\"options\":[{{\"label\":\"A\"}}]}}]}}}}]}}}}"
        )
    }

    fn file(name: &str, lines: &[String]) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/askpending");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, lines.join("\n") + "\n").unwrap();
        p
    }

    #[test]
    fn the_open_call_is_found_and_a_result_closes_it() {
        let open = file("open.jsonl", &[call("toolu_1")]);
        let p = pending_ask(&open, Flavour::Desktop, zone()).expect("pending");
        assert_eq!(p.tool_use_id, "toolu_1");
        assert_eq!(p.questions.len(), 1);
        let shut = file(
            "shut.jsonl",
            &[
                call("toolu_1"),
                "{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"toolu_1\"}]}}".into(),
            ],
        );
        assert!(pending_ask(&shut, Flavour::Desktop, zone()).is_none());
    }

    #[test]
    fn a_cache_reads_an_unchanged_file_once() {
        let path = file("cache-same.jsonl", &[call("toolu_1")]);
        let written = std::fs::metadata(&path).unwrap().modified().unwrap();
        let mut cache = Cache::default();
        let mut id = || {
            let got = cache.get(&path, Flavour::Desktop, zone());
            got.map(|p| p.tool_use_id)
        };
        assert_eq!(id().as_deref(), Some("toolu_1"));
        // other words under the same length and write time: not read again
        std::fs::write(&path, call("toolu_2") + "\n").unwrap();
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(written).unwrap();
        assert_eq!(id().as_deref(), Some("toolu_1"));
    }

    #[test]
    fn a_cache_answers_until_the_file_changes() {
        let path = file("cache.jsonl", &[call("toolu_1")]);
        let mut cache = Cache::default();
        let first = cache.get(&path, Flavour::Desktop, zone());
        assert_eq!(first.map(|p| p.tool_use_id), Some("toolu_1".to_string()));
        std::fs::write(&path, call("toolu_22") + "\n").unwrap();
        let second = cache.get(&path, Flavour::Desktop, zone());
        assert_eq!(second.map(|p| p.tool_use_id), Some("toolu_22".to_string()));
        assert!(
            cache
                .get(&path.with_extension("none"), Flavour::Desktop, zone())
                .is_none()
        );
    }
}
