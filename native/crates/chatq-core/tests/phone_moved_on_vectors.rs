//! native/vectors/phone-moved-on.json: what [movedon] says of one transcript
//! line, of a transcript past a time, and of a chat and its job since the
//! phone was shown them, as Get-ChatqLineRecord, Get-ChatqTypedAfter and
//! Get-ChatqMovedOn do under each PowerShell, in Korea Standard Time.

mod common;

use chatq_core::movedon::{BUDGET, Shown, Why, line_record, moved_on, typed_after};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// The case's transcript lines: a `{head, n, tail}` is head + n x + tail.
fn lines_of(input: &Value) -> Vec<String> {
    input["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| match l.as_str() {
            Some(s) => s.to_string(),
            None => format!(
                "{}{}{}",
                text(l, "head"),
                "x".repeat(l["n"].as_u64().unwrap() as usize),
                text(l, "tail")
            ),
        })
        .collect()
}

/// The byte the line after the first `count` starts at.
fn offset(lines: &[String], count: &Value) -> Option<i64> {
    let count = count.as_u64()? as usize;
    Some(lines[..count].iter().map(|l| l.len() as i64 + 1).sum())
}

fn run(case: &Case, root: &Path, fl: Flavour) -> Value {
    let input = &case.input;
    let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
    let provider = text(input, "provider");
    if text(input, "kind") == "line" {
        let r = line_record(
            text(input, "line"),
            input["long"] == true,
            provider == "codex",
            fl,
            zone,
        );
        return json!({ "at": r.at, "dated": r.dated, "typed": r.typed, "human": r.human });
    }

    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root).unwrap();
    let lines = lines_of(input);
    let mut all = lines.join("\n");
    if !lines.is_empty() && input["noEnd"] != true {
        all.push('\n');
    }
    let chat = root.join("chat.jsonl");
    fs::write(&chat, all).unwrap();

    if text(input, "kind") == "file" {
        let from = offset(&lines, &input["fromLine"])
            .map(|n| n + input["fromPlus"].as_i64().unwrap_or(0))
            .or_else(|| input["from"].as_i64());
        let skip: Vec<(i64, i64)> = input["skip"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|w| (w[0].as_i64().unwrap(), w[1].as_i64().unwrap()))
            .collect();
        let r = typed_after(
            &chat,
            input["after"].as_i64().unwrap(),
            &skip,
            from,
            input["budget"].as_u64().unwrap_or(BUDGET),
            provider == "codex",
            fl,
            zone,
        )
        .unwrap();
        return json!({ "at": r.at, "reached": r.reached, "done": r.done });
    }

    let p = Paths::new(root.to_str().unwrap());
    fs::create_dir_all(p.queue_dir()).unwrap();
    for j in input["jobs"].as_array().into_iter().flatten() {
        let name = format!("{}.json", text(j, "id"));
        fs::write(p.queue_dir().join(name), j.to_string()).unwrap();
    }
    let mut job = input["job"].clone();
    if let Some(end) = offset(&lines, &input["endLine"]) {
        job["endLen"] = json!(end);
    }
    let path = match text(input, "path") {
        "chat" => chat,
        "gone" => root.join("gone.jsonl"),
        _ => "".into(),
    };
    let shown = Shown {
        job: Some(&job).filter(|j| !j.is_null()),
        mark: text(input, "mark"),
        since: input["since"]
            .as_str()
            .map(|s| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)),
        since_len: offset(&lines, &input["sinceLine"]),
        path: path.to_str().unwrap(),
        provider,
        session_id: text(input, "sessionId"),
        loose: input["loose"] == true,
        job_only: input["jobOnly"] == true,
    };
    match moved_on(&p, &shown, fl, zone, Utc::now()) {
        Some(m) => json!({ "why": m.why.map(|w| w.word()), "typedAt": m.typed_at }),
        None => json!("unsure"),
    }
}

#[test]
fn moved_on_answers_as_powershell_does() {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/phone_moved_on_vectors");
    let mut report = Report::new("phone-moved-on.json");
    for (n, case) in common::load("phone-moved-on").iter().enumerate() {
        for fl in case.flavours() {
            let root = base.join(format!("c{n}-{}", common::edition(fl)));
            report.check(case, fl, &run(case, &root, fl));
        }
    }
    report.finish();
}

/// Rust alone: PowerShell takes a transcript that will not open for one
/// with nothing typed, and no vector's file is past the budget.
#[test]
fn a_look_cut_short_is_typed_and_one_that_cannot_be_made_is_unsure() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/phone_moved_on_unsure");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let p = Paths::new(root.to_str().unwrap());
    let chat = root.join("chat.jsonl");
    let since = DateTime::parse_from_rfc3339("2026-10-15T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let why = |since_len| {
        let shown = Shown {
            since: Some(since),
            since_len,
            path: chat.to_str().unwrap(),
            ..Shown::default()
        };
        moved_on(&p, &shown, Flavour::Desktop, Zone::Local, Utc::now()).map(|m| m.why)
    };
    // more than the budget with no prompt, and `since` never come back to:
    // written since its length then, or read back from the end
    let mut f = fs::File::create(&chat).unwrap();
    f.seek(SeekFrom::Start(BUDGET + 1_048_576)).unwrap();
    let last = r#"{"type":"assistant","uuid":"u","timestamp":"2026-10-15T12:30:00Z"}"#;
    writeln!(f, "\n{last}").unwrap();
    drop(f);
    for since_len in [Some(0), None] {
        assert_eq!(why(since_len), Some(Some(Why::Typed)), "{since_len:?}");
    }
    // there, and held by another so that it will not open
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&chat)
            .unwrap();
        assert!(chat.is_file());
        assert_eq!(why(None), None);
    }
}
