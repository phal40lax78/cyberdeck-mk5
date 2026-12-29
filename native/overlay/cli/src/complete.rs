//! `complete <what>`: the rows a PowerShell completer turns into
//! CompletionResults, as ASCII JSON so no console encoding touches them.

use crate::cmd::tab;
use crate::out;
use crate::req::Request;
use chatq_core::jobs;
use chatq_core::json::{get, to_ps_string};
use chatq_core::time::Zone;
use serde_json::{Value, json};

/// JSON with every character past ASCII as `\uXXXX`.
pub fn ascii(v: &Value) -> String {
    let mut s = String::new();
    for c in v.to_string().chars() {
        if c.is_ascii() {
            s.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                s.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    s
}

fn row(value: &str, text: &str, tip: &str) -> Value {
    json!({"value": value, "text": text, "tip": tip})
}

/// The job numbers that begin with `word`, in the queue's order.
fn job_rows(all: &[Value], word: &str) -> Vec<Value> {
    all.iter()
        .filter_map(|j| {
            let field = |k: &str| to_ps_string(get(Some(j), k));
            let seq = field("seq");
            seq.starts_with(word).then(|| {
                let (title, state) = (field("title"), field("state"));
                row(
                    &seq,
                    &format!("#{seq} {title} [{state}]"),
                    &format!("{title}\n{state}"),
                )
            })
        })
        .collect()
}

fn triples(all: tab::Rows) -> Vec<Value> {
    all.iter()
        .map(|(value, text, tip)| row(value, text, tip))
        .collect()
}

pub fn run(r: &Request, what: &str) -> i32 {
    let word = r.text("word");
    let rows = match what {
        "jobs" => job_rows(
            &jobs::get_jobs(&r.paths().queue_dir(), r.flavour(), Zone::Local),
            word,
        ),
        "runs" => crate::cmd::runs::complete(r, word)
            .iter()
            .map(|l| row(l, l, l))
            .collect(),
        "titles" => triples(tab::titles(r, word)),
        "cycle" => triples(tab::cycle(r, word)),
        "partial" => triples(tab::partial(r, word)),
        "age" => triples(tab::row_age(r, word)),
        "prompts" => triples(tab::saved(r, word)),
        "archived" => triples(crate::cmd::chats::archived_titles(r, word)),
        _ => return 64,
    };
    out::line(&ascii(&Value::Array(rows)));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_ascii_and_start_with_the_word() {
        let all = [
            json!({"seq":12,"title":"\u{d55c}","state":"queued"}),
            json!({"seq":3,"title":"b","state":"done"}),
        ];
        let rows = job_rows(&all, "1");
        assert_eq!(rows.len(), 1);
        let s = ascii(&Value::Array(rows));
        assert!(s.is_ascii() && s.contains("\\ud55c"), "{s}");
    }
}
