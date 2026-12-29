//! native/vectors/jobs-create.json: what [jobstore::create_job] writes for a
//! chat already picked, as New-ChatqJob does under each PowerShell - the
//! job's .json (its 44 keys in order, then the keys `set` added), the prompt
//! file, the queue folder's names and the lines of jobs.log. Also: the first
//! case's .json is, byte for byte, the record json-compat's "chatqd wrote a
//! job record" has both PowerShells read.
//!
//! A case with `newChat` is `-Kind new` (the console's + New chat):
//! [jobstore::create_new_chat_job] makes the row and info from the folder it
//! names, which the case has made first under its own folder (`<root>`), as it
//! has the claude home and the folder a relative path is made absolute
//! against. The session id, the id's last four characters and `<root>` are
//! masked as the vector masks them, and `held` is data/held-titles.json read
//! back. A case with staged files (`newChat.sources`, moved in) or a link the
//! sync takes answers `files` and `missed` too, and with sources `left`, those
//! still where the case made them. They need Windows' paths: elsewhere those
//! cases are not run.

mod common;

use chatq_core::attachsync::Attach;
use chatq_core::fsx;
use chatq_core::jobstore::{self, Info, Kind, NewChat, NewChatErr, NewJob, NewRow};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;

/// The keys of New-ChatqJobRecord, before the ones `set` adds.
const RECORD_KEYS: usize = 44;

/// The file given the Hidden attribute, which `Get-ChildItem` leaves out
/// for want of `-Force` (Windows only).
#[cfg(windows)]
fn hide(open: &mut fs::OpenOptions) {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    open.attributes(FILE_ATTRIBUTE_HIDDEN);
}

#[cfg(not(windows))]
fn hide(_: &mut fs::OpenOptions) {}

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

fn opt<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key].as_str()
}

/// A key the PowerShell runner reads as `[string]` where the case has it, so
/// an explicit null is the empty string, and a missing key stays null.
fn given(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .map(|x| x.as_str().unwrap_or_default().to_string())
}

/// The case's starting state: queue folder and held-titles.json.
fn make_state(p: &Paths, input: &Value) {
    let files = input["files"].as_array();
    let dirs = input["dirs"].as_array();
    let q = p.queue_dir();
    if files.is_some() || dirs.is_some() {
        fs::create_dir_all(&q).unwrap();
    }
    for d in dirs.into_iter().flatten() {
        fs::create_dir_all(q.join(d.as_str().unwrap())).unwrap();
    }
    for f in files.into_iter().flatten() {
        let mut open = fs::OpenOptions::new();
        open.write(true).create_new(true);
        if f["hidden"] == true {
            hide(&mut open);
        }
        open.open(q.join(text(f, "name")))
            .unwrap()
            .write_all(text(f, "text").as_bytes())
            .unwrap();
    }
    if let Some(h) = input["heldTitles"].as_str() {
        fs::create_dir_all(p.held_titles().parent().unwrap()).unwrap();
        fs::write(p.held_titles(), h.as_bytes()).unwrap();
    }
}

/// The code New-ChatqJob gives a refusal, from its text.
fn refusal_code(text: &str) -> &'static str {
    if text.starts_with("-Model ") {
        "model"
    } else if text.starts_with("no such folder") {
        "info"
    } else if text.starts_with("only a Claude, Codex, Antigravity or Copilot CLI") {
        "provider"
    } else if text.starts_with("empty prompt") {
        "empty"
    } else if text.starts_with("a file could not be copied") {
        "copy"
    } else {
        "mode"
    }
}

/// `[Array]::Sort(.., [StringComparer]::Ordinal)`: by UTF-16 code unit.
fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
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

/// The job as it reads back: the record's keys in the order written, then
/// the keys `set` added, sorted (PowerShell's Hashtable gives them in an
/// order no run repeats). A Rust writer's own order for those is held to
/// `set`'s, with titleHeld after them.
fn job_answer(case: &Case, job: &Value) -> Result<Value, String> {
    let Some(obj) = job.as_object() else {
        return Err("the job file is no object".into());
    };
    let keys: Vec<&String> = obj.keys().collect();
    if keys.len() < RECORD_KEYS {
        return Err(format!("{} keys, not {RECORD_KEYS}", keys.len()));
    }
    let (head, tail) = keys.split_at(RECORD_KEYS);
    let mut want: Vec<String> = Vec::new();
    if let Some(set) = case.input["set"].as_object() {
        for k in set.keys() {
            let known = head.iter().any(|h| h.eq_ignore_ascii_case(k))
                || want.iter().any(|w| w.eq_ignore_ascii_case(k));
            if !known {
                want.push(k.clone());
            }
        }
    }
    if tail.iter().any(|k| *k == "titleHeld") && !want.iter().any(|w| w == "titleHeld") {
        want.push("titleHeld".into());
    }
    let got: Vec<&str> = tail.iter().map(|k| k.as_str()).collect();
    if got != want {
        return Err(format!(
            "keys after the record's 44 are {got:?}, not {want:?}"
        ));
    }
    let mut sorted: Vec<String> = tail.iter().map(|k| (*k).clone()).collect();
    sorted.sort_by(|a, b| ordinal(a, b));
    let mut m = Map::new();
    for k in head.iter().map(|k| (*k).clone()).chain(sorted) {
        m.insert(k.clone(), obj[&k].clone());
    }
    Ok(Value::Object(m))
}

/// The queue folder's names, each put through `fix`, sorted ordinally, a
/// folder with a "/" after.
fn queue_names(q: &Path, fix: &dyn Fn(String) -> String) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(q)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            fix(if e.file_type().is_ok_and(|t| t.is_dir()) {
                n + "/"
            } else {
                n
            })
        })
        .collect();
    names.sort_by(|a, b| ordinal(a, b));
    names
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

/// `ConvertTo-NvJobsCreateMasked` on one string: each mask's `from` put as
/// its `to`, in order.
fn mask_str(s: &str, masks: &[(String, String)]) -> String {
    masks
        .iter()
        .fold(s.to_string(), |s, (from, to)| s.replace(from.as_str(), to))
}

/// `ConvertTo-NvJobsCreateMasked`: every string of `v`, names too.
fn masked(v: &Value, masks: &[(String, String)]) -> Value {
    match v {
        Value::String(s) => Value::String(mask_str(s, masks)),
        Value::Array(a) => Value::Array(a.iter().map(|x| masked(x, masks)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (mask_str(k, masks), masked(x, masks)))
                .collect(),
        ),
        _ => v.clone(),
    }
}

/// A job id with its session id's first four characters as `-<hex4>`:
/// `-creplace '-hex4(?=(-\d+)?$)'`.
fn mask_id(id: &str, hex4: &str) -> String {
    let key = format!("-{hex4}");
    let (mut out, mut last) = (String::new(), 0);
    for (i, _) in id.match_indices(&key) {
        let rest = &id[i + key.len()..];
        let digits = rest
            .strip_prefix('-')
            .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
        if i >= last && (rest.is_empty() || digits) {
            out.push_str(&id[last..i]);
            out.push_str("-<hex4>");
            last = i + key.len();
        }
    }
    out.push_str(&id[last..]);
    out
}

/// data/held-titles.json read back: its marks by the masked name, sorted
/// ordinally (null for no file).
fn held_answer(p: &Paths, masks: &[(String, String)]) -> Value {
    let Ok(text) = fs::read_to_string(p.held_titles()) else {
        return Value::Null;
    };
    let read: Value = serde_json::from_str(&text).expect("held-titles.json is JSON");
    let mut marks: Vec<(String, Value)> = read
        .as_object()
        .expect("held-titles.json is an object")
        .iter()
        .map(|(k, v)| (mask_str(k, masks), masked(v, masks)))
        .collect();
    marks.sort_by(|a, b| ordinal(&a.0, &b.0));
    Value::Object(marks.into_iter().collect())
}

/// One case under one flavour: the answer in the vector's shape, and the
/// text of the .json written (None for a refusal).
fn run(case: &Case, root: &Path, fl: Flavour) -> (Value, Option<String>) {
    let input = &case.input;
    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root).unwrap();
    // a new chat's folders are under the case's own, absolute and normal as
    // PowerShell's are
    let new_chat = input["newChat"].is_object();
    let root_abs = std::path::absolute(root)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let p = Paths::new(if new_chat {
        &root_abs
    } else {
        root.to_str().unwrap()
    });
    make_state(&p, input);

    let mins = input["utcOffsetMinutes"].as_i64().unwrap() as i32;
    let zone = Zone::Fixed(FixedOffset::east_opt(mins * 60).unwrap());
    let locked = input["lockHeld"] == true;
    let now = if locked {
        Utc::now()
    } else {
        instant(text(input, "now"))
    };
    let r = &input["row"];
    let row = NewRow {
        provider: text(r, "provider").into(),
        id: text(r, "id").into(),
        title: text(r, "title").into(),
        titled: text(r, "titled").into(),
        group: text(r, "group").into(),
        path: text(r, "path").into(),
        // the shell's cases give it to `set`, as the text the index holds
        when: opt(r, "when")
            .filter(|_| input["shell"] != true)
            .map(instant),
    };
    let i = &input["info"];
    let info = Info {
        cwd: text(i, "cwd").into(),
        mode: opt(i, "mode").map(str::to_string),
        model: opt(i, "model").map(str::to_string),
        sandbox: given(i, "sandbox"),
        network: i["network"] == true,
        effort: given(i, "effort"),
        sandbox_unknown: given(i, "sandboxUnknown"),
    };
    let mut set: Vec<(String, Value)> = input["set"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    // the console's Send: -First, -NotBefore and -SendNow, which New-ChatqJobRecord
    // writes in place; here `set` puts them on the same keys (spec 4.3). `first`
    // is the stamp createdAt has: the record's own clock.
    let send = &input["send"];
    if send.is_object() {
        let first = if send["first"] == true {
            json!(chatq_core::time::stamp_utc(now))
        } else {
            Value::Null
        };
        set.push(("first".into(), first));
        set.push(("notBefore".into(), send["notBefore"].clone()));
        set.push(("sendNow".into(), json!(send["sendNow"] == true)));
    }
    // the shell's chatq, as `chatqd job create` is given it
    let mut rule = text(input, "rule");
    if input["shell"] == true {
        let resolve = &input["resolve"];
        if resolve.is_object() {
            rule = text(resolve, "rule");
        }
        // a new chat has no row: its record's chatWhen is null as it is
        if !new_chat {
            set.push(("chatWhen".into(), r["when"].clone()));
        }
        set.push((
            "typed".into(),
            json!(opt(input, "typed").filter(|t| !t.is_empty())),
        ));
        // a whole score is `1` as 5.1 writes it and `1.0` as pwsh 7 does
        let score = match resolve["score"].as_f64() {
            Some(s) if fl == Flavour::Desktop && s.fract() == 0.0 => json!(s as i64),
            _ => resolve["score"].clone(),
        };
        set.push(("score".into(), score));
        set.push(("runnerUp".into(), resolve["runnerUp"].clone()));
        if input["first"] == true {
            set.push(("first".into(), json!(chatq_core::time::stamp_utc(now))));
        }
        if input["notBefore"].is_string() {
            set.push(("notBefore".into(), input["notBefore"].clone()));
        }
    }
    let job = NewJob {
        row: &row,
        info: &info,
        kind: if text(input, "kind") == "continue" {
            Kind::Continue
        } else {
            Kind::Prompt
        },
        prompt: text(input, "prompt"),
        rule,
        no_links: input["noLinks"] == true,
        set,
        log_note: opt(input, "logNote"),
        home: opt(input, "home"),
        mode: opt(input, "mode"),
        model: opt(input, "model"),
    };

    // another process holds the number lock for the whole call
    let holder = locked.then(|| {
        fs::create_dir_all(p.seq_lock().parent().unwrap()).unwrap();
        fsx::try_lock(&p.seq_lock()).expect("the test takes the lock first")
    });
    let made = if new_chat {
        let nc_in = &input["newChat"];
        let under = |rel: &str| Path::new(&root_abs).join(rel);
        for d in nc_in["folders"].as_array().into_iter().flatten() {
            fs::create_dir_all(under(d.as_str().unwrap())).unwrap();
        }
        for f in nc_in["files"].as_array().into_iter().flatten() {
            fs::write(under(f.as_str().unwrap()), b"x").unwrap();
        }
        let cwd = text(nc_in, "cwd").replace("<root>", &root_abs);
        let base = text(nc_in, "base").replace("<root>", &root_abs);
        fs::create_dir_all(&base).unwrap();
        let home = under("claude").to_str().unwrap().to_string();
        let nc = NewChat {
            cwd: &cwd,
            title: text(nc_in, "title"),
            base: Path::new(&base),
            claude_home: &home,
        };
        // the console's staged files move in
        let sources: Vec<String> = nc_in["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| under(s.as_str().unwrap()).to_str().unwrap().to_string())
            .collect();
        let att = Attach {
            files: &sources,
            moved: true,
            image: &[],
            step: true,
        };
        jobstore::create_new_chat_job(&p, &nc, &job, &att, fl, zone, now)
    } else {
        jobstore::create_job(&p, &job, fl, zone, now).map_err(NewChatErr::Refused)
    };
    drop(holder);

    let q = p.queue_dir();
    // a new chat's random ids and the case's folder, masked as the vector does
    let mut masks: Vec<(String, String)> = Vec::new();
    if let (true, Ok(c)) = (new_chat, &made) {
        let sid = text(&c.job, "sessionId").to_string();
        let hex4 = sid[..4].to_string();
        assert_eq!(sid.len(), 36, "{}: a guid", case.name);
        assert_eq!(&sid[14..15], "4", "{}: a version 4 guid", case.name);
        assert!(
            c.id.contains(&format!("-{hex4}")),
            "{}: {}",
            case.name,
            c.id
        );
        masks.push((sid, "<sid>".into()));
        masks.push((c.id.clone(), mask_id(&c.id, &hex4)));
    }
    if new_chat {
        masks.push((root_abs.clone(), "<root>".into()));
        masks.push((
            chatq_core::live::transcript::slug(&root_abs),
            "<rootslug>".into(),
        ));
    }
    // what a new chat's files answer beside the rest: taken before the match,
    // which moves `made`
    let staged = input["newChat"]["sources"].as_array();
    let linked = input["noLinks"] != true
        && (text(input, "prompt").contains("](")
            || text(&input["newChat"], "title").contains("]("));
    let extra = (new_chat && (staged.is_some() || linked)).then(|| {
        let (files, missed) = match &made {
            Ok(c) => (
                c.files
                    .iter()
                    .map(|a| json!({ "name": a.name, "length": a.length }))
                    .collect::<Vec<_>>(),
                c.missed.clone(),
            ),
            Err(_) => (Vec::new(), Vec::new()),
        };
        let left = staged.map(|s| {
            s.iter()
                .filter(|s| Path::new(&root_abs).join(s.as_str().unwrap()).exists())
                .cloned()
                .collect::<Vec<_>>()
        });
        (files, missed, left)
    });
    let made_id = made.as_ref().ok().map(|c| c.id.clone());
    let queue_fix = |n: String| match (&made_id, locked, new_chat) {
        (Some(id), true, _) => n.replace(id.as_str(), "<id>"),
        (_, _, true) => mask_str(&n, &masks),
        _ => n,
    };
    let (mut answer, file) = match made {
        Err(NewChatErr::Step(why)) => return (json!({ "step": why }), None),
        Err(NewChatErr::Refused(e)) => (
            json!({
                "err": { "code": refusal_code(&e), "text": e },
                "job": null,
                "prompt": null,
                "queue": queue_names(&q, &queue_fix),
                "log": log_lines(&p),
            }),
            None,
        ),
        Ok(c) => {
            let file = fs::read_to_string(q.join(format!("{}.json", c.id))).unwrap();
            let mut read: Value = serde_json::from_str(&file).unwrap();
            assert_eq!(
                read, c.job,
                "{}: the value returned is the file's",
                case.name
            );
            let prompt = fs::read_to_string(q.join(text(&read, "promptFile"))).unwrap();
            if locked {
                read["id"] = json!("<id>");
                read["createdAt"] = json!("<now>");
                read["history"][0]["at"] = json!("<now>");
            }
            let job = job_answer(case, &read).unwrap_or_else(|e| panic!("{}: {e}", case.name));
            (
                json!({
                    "err": null,
                    "job": job,
                    "prompt": prompt,
                    "queue": queue_names(&q, &queue_fix),
                    "log": log_lines(&p),
                }),
                Some(file),
            )
        }
    };
    if let Some((files, missed, left)) = extra {
        answer["files"] = json!(files);
        answer["missed"] = json!(missed);
        if let Some(left) = left {
            answer["left"] = json!(left);
        }
    }
    if new_chat {
        answer = masked(&answer, &masks);
        answer["held"] = held_answer(&p, &masks);
    }
    (answer, file)
}

#[test]
fn jobs_are_written_as_powershell_writes_them() {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/jobs_create_vectors");
    let mut report = Report::new("jobs-create.json");
    let mut first_file = None;
    for (n, case) in common::load("jobs-create").iter().enumerate() {
        // a new chat's folders are Windows paths, and a hidden attribute is
        // Windows's alone
        let windows_only = case.input["newChat"].is_object()
            || case.input.to_string().contains(r#""hidden":true"#);
        if !cfg!(windows) && windows_only {
            continue;
        }
        for fl in case.flavours() {
            let (answer, file) = run(
                case,
                &base.join(format!("c{n}-{}", common::edition(fl))),
                fl,
            );
            report.check_ordered(case, fl, &answer);
            if n == 0 {
                first_file = file;
            }
        }
    }
    // the reverse of json-compat: the record both PowerShells read back is
    // the one a Rust writer writes
    let compat = common::load("json-compat");
    let record = compat
        .iter()
        .find(|c| c.name == "chatqd wrote a job record")
        .expect("json-compat has the job record");
    if first_file.as_deref() != record.input["pretty"].as_str() {
        report.fail(
            record,
            Flavour::Core,
            "the first jobs-create case's file is not json-compat's job record",
        );
    }
    report.finish();
}
