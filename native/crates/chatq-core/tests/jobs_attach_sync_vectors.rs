//! native/vectors/jobs-attach-sync.json: what [jobstore::create_job_with]
//! does with the files that come with a prompt and the files the prompt
//! links to, as New-ChatqJob does under each PowerShell - the staged files
//! into the job's folder (moved or copied, taken back when one fails), the
//! links of the prompt brought in and pointed at the job's folder, the
//! files that could not be, the folder that is left empty, the prompt file's
//! text, every path left in the queue and the stage folders, and the line of
//! jobs.log.
//!
//! Pinned: the words and order of the refusals, the names a file goes in
//! under, the link pattern and what it takes for a file in the queue, the
//! copy of a file in another job's folder, the words of a file that is gone
//! or open elsewhere, and that a `:` in a path which names no file, as a
//! line number does, makes no link. Not in the vector, and left to the step
//! by attachsync::leave_to_step: a source or link that is a folder, a
//! reparse point, a reserved device name or a path of 260 characters or
//! more, a link to a stream that is there, and any other failure of a move
//! or copy; -Image and -Images; two files added in one clock tick (the order
//! of their creation times).
//!
//! The editions agree on every case; the vector holds one answer for both.

mod common;

use chatq_core::attachsync::{Attach, Stop};
use chatq_core::jobstore::{self, Info, Kind, NewJob, NewRow};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-10-19T20:30:15.2500000Z";

/// The file given the Hidden attribute (Windows only).
#[cfg(windows)]
fn hide(open: &mut fs::OpenOptions) {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    open.attributes(FILE_ATTRIBUTE_HIDDEN);
}

#[cfg(not(windows))]
fn hide(_: &mut fs::OpenOptions) {}

/// Held open with no sharing: nothing else can move, copy or delete it.
#[cfg(windows)]
fn hold(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[cfg(not(windows))]
fn hold(path: &Path) -> fs::File {
    fs::File::open(path).unwrap()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// `[Array]::Sort(.., [StringComparer]::Ordinal)`: by UTF-16 code unit.
fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// A case's own path, with the system's separator between names.
fn native(name: &str) -> String {
    name.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// `t` with each `from` of the paths under `%Q%` and `%S%` made `to`: the
/// vector spells them with `\`.
fn swap_seps(t: &str, from: &str, to: &str) -> String {
    let from_re = regex::escape(from);
    let re =
        regex::Regex::new(&format!(r#"%[QS]%(?:{from_re}[^\\/"'\r\n)>]*)+"#)).expect("a pattern");
    re.replace_all(t, |c: &regex::Captures| c[0].replace(from, to))
        .into_owned()
}

/// `^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  `: a line's leading stamp.
fn unstamp(line: &str) -> &str {
    let b = line.as_bytes();
    let digits = |from: usize, n: usize| {
        b.get(from..from + n)
            .is_some_and(|d| d.iter().all(u8::is_ascii_digit))
    };
    let shape = digits(0, 4)
        && b.get(4) == Some(&b'-')
        && digits(5, 2)
        && b.get(7) == Some(&b'-')
        && digits(8, 2)
        && b.get(10) == Some(&b'T');
    if !shape {
        return line;
    }
    let mut at = 11;
    while b
        .get(at)
        .is_some_and(|c| c.is_ascii_digit() || *c == b':' || *c == b'.')
    {
        at += 1;
    }
    if at == 11 {
        return line;
    }
    match b.get(at) {
        Some(b'Z') => at += 1,
        Some(b'+' | b'-')
            if digits(at + 1, 2) && b.get(at + 3) == Some(&b':') && digits(at + 4, 2) =>
        {
            at += 6;
        }
        _ => return line,
    }
    if b.get(at..at + 2) == Some(b"  ") {
        &line[at + 2..]
    } else {
        line
    }
}

/// jobs.log cut at each line break, each stamp taken off.
fn log_lines(p: &Paths) -> Vec<String> {
    let Ok(t) = fs::read_to_string(p.log_dir().join("jobs.log")) else {
        return Vec::new();
    };
    let mut parts: Vec<&str> = t.split('\n').collect();
    if parts.last() == Some(&"") {
        parts.pop();
    }
    parts.into_iter().map(|l| unstamp(l).to_string()).collect()
}

/// The entries a case starts with: `{name, text, hidden}`, a name with a
/// `/` after it a folder, any other a file, under `root`.
fn write_tree(root: &Path, entries: &Value) {
    for e in entries.as_array().into_iter().flatten() {
        let name = text(e, "name");
        let path = root.join(native(name.trim_end_matches('/')));
        if name.ends_with('/') {
            fs::create_dir_all(&path).unwrap();
            continue;
        }
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut open = fs::OpenOptions::new();
        open.write(true).create_new(true);
        if e["hidden"] == true {
            hide(&mut open);
        }
        open.open(&path)
            .unwrap()
            .write_all(text(e, "text").as_bytes())
            .unwrap();
    }
}

/// Every path under `root` by its name with `/` between, a folder with a
/// `/` after it, a file as `path=text` (the text left off for a .json and a
/// name that begins with `#`), sorted ordinally.
fn read_tree(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = format!("{rel}{name}");
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                out.push(format!("{path}/"));
                walk(&e.path(), &format!("{path}/"), out);
            } else if name.to_lowercase().ends_with(".json") || name.starts_with('#') {
                out.push(path);
            } else {
                let t = fs::read(e.path()).unwrap_or_default();
                out.push(format!("{path}={}", String::from_utf8_lossy(&t)));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, "", &mut out);
    out.sort_by(|a, b| ordinal(a, b));
    out
}

/// The code New-ChatqJob gives an error, from its text.
fn code_of(text: &str) -> &'static str {
    if text.starts_with("a file could not be copied") {
        "copy"
    } else if text.starts_with("-Continue") {
        "kind"
    } else if text.starts_with("empty prompt") {
        "empty"
    } else if text.starts_with("-Model ") {
        "model"
    } else if text.starts_with("only a Claude, Codex, Antigravity or Copilot CLI") {
        "provider"
    } else {
        "mode"
    }
}

/// One case under one flavour, as the vector's answer.
fn run(case: &Case, root: &Path, fl: Flavour) -> Value {
    let input = &case.input;
    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root).unwrap();
    let p = Paths::new(root.to_str().unwrap());
    let q = std::path::absolute(p.queue_dir()).unwrap();
    let st = q.parent().unwrap().join("stage");
    fs::create_dir_all(&q).unwrap();
    fs::create_dir_all(&st).unwrap();
    write_tree(&st, &input["stage"]);
    write_tree(&q, &input["queue"]);
    let (qs, ss) = (
        q.to_string_lossy().into_owned(),
        st.to_string_lossy().into_owned(),
    );
    // ConvertTo-NvJasToken, and its opposite for the prompt. Off Windows
    // `%QF%` and `%Q%` are the same text, and no answer keeps a `%QF%`
    let tok = |s: &str| {
        if cfg!(windows) {
            s.replace(&qs.replace('\\', "/"), "%QF%")
                .replace(&qs, "%Q%")
                .replace(&ss, "%S%")
        } else {
            swap_seps(&s.replace(&qs, "%Q%").replace(&ss, "%S%"), "/", r"\")
        }
    };
    let mut prompt = text(input, "prompt").to_string();
    if !cfg!(windows) {
        prompt = swap_seps(&prompt, r"\", "/");
    }
    let prompt = prompt
        .replace("%QF%", &qs.replace('\\', "/"))
        .replace("%Q%", &qs)
        .replace("%S%", &ss);

    let row = NewRow {
        provider: "claude".into(),
        id: "0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001".into(),
        title: text(input, "title").into(),
        titled: "first message".into(),
        group: "D--work-proj".into(),
        path: "C:\\Users\\x\\.claude\\projects\\D--work-proj\\0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001.jsonl".into(),
        when: Some(
            DateTime::parse_from_rfc3339("2026-10-19T18:00:00.0000000+09:00")
                .unwrap()
                .with_timezone(&Utc),
        ),
    };
    let info = Info {
        cwd: "D:\\work\\proj".into(),
        mode: Some("default".into()),
        model: Some("claude-opus-4-1".into()),
        sandbox: None,
        network: false,
        effort: None,
        sandbox_unknown: None,
    };
    let job = NewJob {
        row: &row,
        info: &info,
        kind: if text(input, "kind") == "continue" {
            Kind::Continue
        } else {
            Kind::Prompt
        },
        prompt: &prompt,
        rule: "picked",
        no_links: input["noLinks"] == true,
        set: Vec::new(),
        log_note: None,
        home: None,
        mode: None,
        model: None,
    };
    let files: Vec<String> = input["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let n = f.as_str().unwrap_or_default();
            if n.is_empty() {
                String::new()
            } else {
                st.join(native(n)).to_string_lossy().into_owned()
            }
        })
        .collect();
    let att = Attach {
        files: &files,
        moved: input["move"] == true,
        image: &[],
        step: true,
    };
    let now: Instant = DateTime::parse_from_rfc3339(NOW)
        .unwrap()
        .with_timezone(&Utc);
    let zone = Zone::Fixed(FixedOffset::east_opt(0).unwrap());

    // names held open with no sharing for the whole call
    let held: Vec<fs::File> = input["lock"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            let l = l.as_str().unwrap_or_default();
            let (base, name) = l.split_at(2);
            hold(&if base == "s:" { &st } else { &q }.join(native(name)))
        })
        .collect();
    let made = jobstore::create_job_with(&p, &job, &att, fl, zone, now);
    drop(held);

    let (err, files, missed, prompt) = match made {
        Err(Stop::Said(t)) => (
            json!({ "code": code_of(&t), "text": tok(&t) }),
            json!([]),
            json!([]),
            Value::Null,
        ),
        Err(Stop::Step(why)) => panic!("{}: left to the step: {why}", case.name),
        Ok(c) => {
            let file = text(&c.job, "promptFile");
            let t = fs::read_to_string(q.join(file)).unwrap();
            (
                Value::Null,
                Value::Array(
                    c.files
                        .iter()
                        .map(|f| json!({ "name": f.name, "length": f.length }))
                        .collect(),
                ),
                Value::Array(c.missed.iter().map(|m| json!(tok(m))).collect()),
                json!(tok(&t)),
            )
        }
    };
    let tree = |root: &PathBuf| -> Vec<String> { read_tree(root).iter().map(|e| tok(e)).collect() };
    json!({
        "err": err,
        "files": files,
        "missed": missed,
        "prompt": prompt,
        "queue": tree(&q),
        "stage": tree(&st),
        "log": log_lines(&p),
    })
}

#[test]
fn files_and_links_come_in_as_powershell_brings_them() {
    // native/ by its parents, not by `..`: off Windows a `..` stays in the path,
    // and a file not written as its full path is the step's
    let native_dir = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let base = native_dir
        .unwrap()
        .join("target")
        .join("test-data")
        .join("jobs_attach_sync");
    let mut report = Report::new("jobs-attach-sync.json");
    let cases = common::load("jobs-attach-sync");
    let one_file = cases
        .iter()
        .find(|c| c.name == "two spellings of one file, capital and small sigma")
        .expect("the case of one file by two spellings");
    for (n, case) in cases.iter().enumerate() {
        // no Mac has a hidden attribute or a file held against every other
        // reader, or drops a trailing dot: those cases are Windows's
        let needs_windows = case.input["lock"].as_array().is_some_and(|l| !l.is_empty())
            || case.input.to_string().contains(r#""hidden":true"#)
            // GetFullPath drops a name's trailing dot there; elsewhere the dot
            // is part of the name, so the link names no file
            || case.name == "a link whose path ends in a dot";
        if !cfg!(windows) && needs_windows {
            continue;
        }
        for fl in case.flavours() {
            let answer = run(
                case,
                &base.join(format!("c{n}-{}", common::edition(fl))),
                fl,
            );
            // a Mac's volume takes a final sigma for a small one, so there the
            // two links name one file and are answered as such
            let one = cfg!(target_os = "macos")
                && case.name.starts_with("a capital sigma and a final sigma");
            report.check_ordered(if one { one_file } else { case }, fl, &answer);
        }
    }
    report.finish();
}
