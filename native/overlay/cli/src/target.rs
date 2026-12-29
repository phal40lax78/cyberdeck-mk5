//! Which job a ref names.

use chatq_core::json::{get, ieq, to_ps_string};
use serde_json::Value;

fn id_of(j: &Value) -> String {
    to_ps_string(get(Some(j), "id"))
}

/// `yyyyMMdd-HHmmss-xxxx`, `-2` after it or not.
fn id_shaped(r: &str) -> bool {
    let parts: Vec<&str> = r.split('-').collect();
    let digits = |s: &str, n: usize| n > 0 && s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    (parts.len() == 3 || (parts.len() == 4 && digits(parts[3], parts[3].len())))
        && digits(parts[0], 8)
        && digits(parts[1], 6)
        && parts[2].len() == 4
        && parts[2].bytes().all(|b| b.is_ascii_alphanumeric())
}

/// By the #n the lists show, or by the id or a prefix of it. A whole id is
/// only ever that job; a number is the open job holding it, else the newest.
pub fn find_job<'a>(jobs: &'a [Value], reference: &str) -> Option<&'a Value> {
    let r = reference.trim().trim_start_matches('#');
    if r.is_empty() {
        return None;
    }
    if r.bytes().all(|b| b.is_ascii_digit()) {
        let n: i64 = r.parse().ok()?;
        return jobs
            .iter()
            .filter(|j| to_ps_string(get(Some(j), "seq")).parse() == Ok(n))
            .max_by_key(|j| {
                let state = to_ps_string(get(Some(j), "state"));
                let open = ["queued", "running", "needs-input", "failed"]
                    .iter()
                    .any(|s| ieq(s, &state));
                (open, id_of(j).to_lowercase())
            });
    }
    let only = |mut hits: Vec<&'a Value>| if hits.len() == 1 { hits.pop() } else { None };
    let whole: Vec<&Value> = jobs.iter().filter(|j| ieq(&id_of(j), r)).collect();
    if whole.len() == 1 || id_shaped(r) {
        return only(whole);
    }
    let low = r.to_lowercase();
    only(
        jobs.iter()
            .filter(|j| id_of(j).to_lowercase().starts_with(&low))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_ref_finds_what_find_chatqjob_finds() {
        let jobs = [
            json!({"id":"20260101-000000-abcd","seq":1,"state":"done"}),
            json!({"id":"20260102-000000-abcd","seq":1,"state":"queued"}),
            json!({"id":"20260103-000000-abcd","seq":1,"state":"done"}),
            json!({"id":"20260104-000000-ffff-2","seq":2,"state":"done"}),
        ];
        let id = |r: &str| find_job(&jobs, r).map(id_of);
        assert_eq!(id("#1").as_deref(), Some("20260102-000000-abcd"));
        assert_eq!(
            id("20260104-000000-ff").as_deref(),
            Some("20260104-000000-ffff-2")
        );
        // digits alone are a number, never a prefix
        assert_eq!(id("20260104"), None);
        assert_eq!(id("2026010-"), None);
        // a whole id that is gone is not its sibling
        assert_eq!(id("20260104-000000-ffff"), None);
        assert_eq!(id("3"), None);
        assert_eq!(id(""), None);
        // the whole id, listed after one that starts with it
        let two = [
            json!({"id":"20260105-000000-abcd-2","seq":5}),
            json!({"id":"20260105-000000-abcd","seq":6}),
        ];
        let got = find_job(&two, "20260105-000000-abcd").map(id_of);
        assert_eq!(got.as_deref(), Some("20260105-000000-abcd"));
    }
}
