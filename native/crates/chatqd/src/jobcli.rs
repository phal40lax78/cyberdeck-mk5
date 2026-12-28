//! `chatqd job create|slot|register --format 1 --root <R>` (native/SPEC.md,
//! "The job verb"): a job the shell's chatq has settled on, written by the
//! store the console and the phone use. `create` writes a whole job. The
//! editor's is two calls with the tab between them: `slot` for the number, id
//! and prompt file, `register` for the job once the prompt is in it. The
//! request is one JSON object on stdin, since a prompt can pass what a command
//! line holds; the answer is one line of JSON. A job may be written only once,
//! so the exit code says whether PowerShell may write it instead.

use crate::USAGE;
use chatq_core::attachsync::{self, Attach, Stop};
use chatq_core::jobstore::{self, Created, Info, Kind, NewChat, NewChatErr, NewJob, NewRow, Slot};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::Utc;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

/// What the request and the record have to be; `$script:ChatqJobFormat` in
/// src/commands.ps1 goes up with it at any change to either.
pub const FORMAT: &str = "1";

/// The job is written.
const MADE: u8 = 0;
/// Said why, and no job is queued: PowerShell does not try.
const SAID: u8 = 1;
/// PowerShell is to do this one; no job is queued.
const STEP: u8 = 2;
/// Another format: no job is queued.
const OTHER: u8 = 3;

pub fn run(args: &[String]) -> ExitCode {
    let (code, line) = answer(args, &mut std::io::stdin().lock(), Zone::Local, Utc::now());
    if let Some(line) = line {
        // a pipe gone by now leaves a job with no answer, which the shell
        // takes as doubt: not a panic's 101 over a job that is written
        let _ = writeln!(std::io::stdout(), "{line}");
    }
    ExitCode::from(code)
}

/// The exit code and the line for stdout.
fn answer(args: &[String], stdin: &mut dyn Read, zone: Zone, now: Instant) -> (u8, Option<String>) {
    let usage = (USAGE, None);
    let [verb, format, version, rest @ ..] = args else {
        return usage;
    };
    if !["create", "slot", "register"].contains(&verb.as_str()) || format != "--format" {
        return usage;
    }
    // the format first: another one's other arguments are not ours to judge
    if version != FORMAT {
        let why = format!("chatqd writes job format {FORMAT}, not {version}");
        return (OTHER, Some(json!({ "error": why }).to_string()));
    }
    let [flag, root] = rest else {
        return usage;
    };
    if flag != "--root" {
        return usage;
    }
    // a request cut short is not whole JSON, so nothing is written of it
    let mut bytes = Vec::new();
    if stdin.read_to_end(&mut bytes).is_err() {
        return usage;
    }
    let p = Paths::new(root);
    match verb.as_str() {
        "slot" => match SlotRequest::parse(&bytes) {
            Some(req) => slot(&p, &req, zone, now),
            None => usage,
        },
        verb => match Request::parse(&bytes, verb == "register") {
            Some(req) => match &req.slot {
                Some(at) => register(&p, &req, at, zone, now),
                None => create(&p, &req, zone, now),
            },
            None => usage,
        },
    }
}

/// A whole request's object and the flavour of the shell that sent it.
fn read(bytes: &[u8]) -> Option<(Value, Flavour)> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let fl = match v.get("ps")?.as_str()? {
        "desktop" => Flavour::Desktop,
        "core" => Flavour::Core,
        _ => return None,
    };
    Some((v, fl))
}

/// What `slot` is given: the chat, and the name for the prompt file where it
/// is not the chat's title.
struct SlotRequest {
    fl: Flavour,
    row: NewRow,
    title: String,
}

impl SlotRequest {
    fn parse(bytes: &[u8]) -> Option<SlotRequest> {
        let (v, fl) = read(bytes)?;
        let r = v.get("row").filter(|r| r.is_object())?;
        let row = NewRow {
            provider: string(r, "provider")?,
            id: string(r, "id")?,
            title: string(r, "title")?,
            ..NewRow::default()
        };
        let title = string(&v, "title")?;
        Some(SlotRequest { fl, row, title })
    }
}

/// The slot `register` is given back.
struct Taken {
    seq: i64,
    id: String,
    file: String,
}

/// The chat a new one is made in.
struct NewAt {
    cwd: String,
    title: String,
    claude_home: String,
}

/// What stdin holds for `create` and `register`. A new chat to be made has
/// `new_chat` and no row or info. Any other job has both, and so has every
/// `register`: its shell has made the new chat's row already.
struct Request {
    fl: Flavour,
    kind: Kind,
    new_chat: Option<NewAt>,
    row: NewRow,
    info: Info,
    prompt: String,
    rule: String,
    mode: Option<String>,
    model: Option<String>,
    home: Option<String>,
    files: Vec<String>,
    set: Vec<(String, Value)>,
    /// `register` alone
    slot: Option<Taken>,
}

/// A string or null, a missing key as null; None for any other value.
fn text(v: &Value, key: &str) -> Option<Option<String>> {
    match v.get(key) {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(s)) => Some(Some(s.clone())),
        Some(_) => None,
    }
}

/// [text] with null as the empty string.
fn string(v: &Value, key: &str) -> Option<String> {
    text(v, key).map(Option::unwrap_or_default)
}

impl Request {
    /// None for anything but a whole request: the shell built it, so a
    /// part that does not read is a shell and an exe that differ.
    fn parse(bytes: &[u8], register: bool) -> Option<Request> {
        let (v, fl) = read(bytes)?;
        let (kind, is_new) = match v.get("kind")?.as_str()? {
            "prompt" => (Kind::Prompt, false),
            "continue" => (Kind::Continue, false),
            "new" => (Kind::Prompt, true),
            _ => return None,
        };
        let (new_chat, row, info) = if is_new && !register {
            let n = v.get("newChat").filter(|n| n.is_object())?;
            let at = NewAt {
                cwd: string(n, "cwd")?,
                title: string(n, "title")?,
                claude_home: string(n, "claudeHome")?,
            };
            (Some(at), NewRow::default(), Info::default())
        } else {
            let r = v.get("row").filter(|r| r.is_object())?;
            let row = NewRow {
                provider: string(r, "provider")?,
                id: string(r, "id")?,
                title: string(r, "title")?,
                titled: string(r, "titled")?,
                group: string(r, "group")?,
                path: string(r, "path")?,
                // `chatWhen` comes through `set`, as the shell holds it
                when: None,
            };
            let i = v.get("info").filter(|i| i.is_object())?;
            let info = Info {
                cwd: string(i, "cwd")?,
                mode: text(i, "mode")?,
                model: text(i, "model")?,
                sandbox: text(i, "sandbox")?,
                network: match i.get("network") {
                    None | Some(Value::Null) => false,
                    Some(b) => b.as_bool()?,
                },
                effort: text(i, "effort")?,
                sandbox_unknown: text(i, "sandboxUnknown")?,
            };
            (None, row, info)
        };
        let files = match v.get("files") {
            None | Some(Value::Null) => Vec::new(),
            Some(f) => f
                .as_array()?
                .iter()
                .map(|x| x.as_str().map(str::to_string))
                .collect::<Option<_>>()?,
        };
        let mut set: Vec<(String, Value)> = match v.get("set") {
            None | Some(Value::Null) => Vec::new(),
            Some(s) => s
                .as_array()?
                .iter()
                .map(|pair| match pair.as_array()?.as_slice() {
                    [Value::String(k), x] => Some((k.clone(), x.clone())),
                    _ => None,
                })
                .collect::<Option<_>>()?,
        };
        let slot = if register {
            // first, as create_new_chat_job puts it
            if is_new {
                set.insert(0, ("kind".to_string(), json!("new")));
            }
            let s = v.get("slot").filter(|s| s.is_object())?;
            Some(Taken {
                seq: s.get("seq")?.as_i64()?,
                id: string(s, "id")?,
                file: string(s, "file")?,
            })
        } else {
            None
        };
        Some(Request {
            fl,
            kind,
            new_chat,
            row,
            info,
            prompt: string(&v, "prompt")?,
            rule: string(&v, "rule")?,
            mode: text(&v, "mode")?,
            model: text(&v, "model")?,
            home: text(&v, "home")?,
            files,
            set,
            slot,
        })
    }
}

impl Request {
    fn job(&self) -> NewJob<'_> {
        NewJob {
            row: &self.row,
            info: &self.info,
            kind: self.kind,
            prompt: &self.prompt,
            rule: &self.rule,
            no_links: false,
            set: self.set.clone(),
            log_note: None,
            home: self.home.as_deref(),
            mode: self.mode.as_deref(),
            model: self.model.as_deref(),
        }
    }
}

fn said(why: String) -> (u8, Option<String>) {
    (SAID, Some(json!({ "error": why }).to_string()))
}

fn step(why: &str) -> (u8, Option<String>) {
    (STEP, Some(json!({ "step": why }).to_string()))
}

fn slot(p: &Paths, req: &SlotRequest, zone: Zone, now: Instant) -> (u8, Option<String>) {
    let name = if req.title.is_empty() {
        &req.row.title
    } else {
        &req.title
    };
    match jobstore::take_slot(p, &req.row, name, req.fl, zone, now) {
        Ok(s) => {
            let line = json!({ "seq": s.seq, "id": s.id, "file": s.file, "header": s.header });
            (MADE, Some(line.to_string()))
        }
        // no prompt typed yet, so only that there is no job
        Err(e) => said(format!("{e} - nothing queued")),
    }
}

/// `^\d{8}-\d{6}-[0-9A-Za-z_-]+$`: an id [jobstore::take_slot] makes, and so
/// no path.
fn job_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() > 16
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'-'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && b[15] == b'-'
        && b[16..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

/// A name in the queue folder itself.
fn bare_name(file: &str) -> bool {
    !file.is_empty() && file != "." && file != ".." && !file.contains(['/', '\\', ':'])
}

/// The job of a slot whose prompt the editor wrote. The prompt file is the
/// user's text: read here, never written or removed.
fn register(
    p: &Paths,
    req: &Request,
    at: &Taken,
    zone: Zone,
    now: Instant,
) -> (u8, Option<String>) {
    if !job_id(&at.id) || !bare_name(&at.file) {
        return step("not a slot's id and file");
    }
    let queue = p.queue_dir();
    if queue.join(format!("{}.json", at.id)).exists() {
        return said(format!("a job {} is there already - nothing queued", at.id));
    }
    let path = queue.join(&at.file);
    let Ok(bytes) = std::fs::read(&path) else {
        return step("the prompt file does not read");
    };
    // ReadAllText knows these marks; the link sync reads UTF-8 alone
    let wide = [&b"\xff\xfe"[..], b"\xfe\xff", b"\x00\x00\xfe\xff"]
        .iter()
        .any(|mark| bytes.starts_with(mark));
    let Some(text) = std::str::from_utf8(&bytes).ok().filter(|_| !wide) else {
        return step("the prompt file is not UTF-8");
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let dir = queue.join(&at.id);
    if let Some(why) = attachsync::leave_to_step(p, &dir, text, &Attach::default(), false) {
        return step(why);
    }
    let slot = Slot {
        seq: at.seq,
        id: at.id.clone(),
        file: at.file.clone(),
        path,
        header: String::new(),
    };
    // no held title is looked up: PowerShell's editor path has none
    match jobstore::register_job(p, &req.job(), slot, &req.row.title, false, true, zone, now) {
        Ok(made) => done(&made),
        // an error is from <id>.json or before: the tab's text is all there
        // is of the job, and nothing else tells the user where it went
        Err(e) => said(format!(
            "{e} - nothing queued; the prompt is in data/queue/{}",
            at.file
        )),
    }
}

fn create(p: &Paths, req: &Request, zone: Zone, now: Instant) -> (u8, Option<String>) {
    let job = req.job();
    // the files are copied, and one only PowerShell can read goes back to it
    let att = Attach {
        files: &req.files,
        moved: false,
        step: true,
    };
    match &req.new_chat {
        None => match jobstore::create_job_with(p, &job, &att, req.fl, zone, now) {
            Ok(made) => done(&made),
            Err(Stop::Said(why)) => said(why),
            Err(Stop::Step(why)) => step(why),
        },
        Some(at) => {
            // the folder the shell started this in is the shell's own
            let base = std::env::current_dir().unwrap_or_default();
            let nc = NewChat {
                cwd: &at.cwd,
                title: &at.title,
                base: Path::new(&base),
                claude_home: &at.claude_home,
            };
            match jobstore::create_new_chat_job(p, &nc, &job, &att, req.fl, zone, now) {
                Ok(made) => done(&made),
                Err(NewChatErr::Refused(why)) => said(why),
                Err(NewChatErr::Step(why)) => step(why),
            }
        }
    }
}

fn done(made: &Created) -> (u8, Option<String>) {
    let files: Vec<Value> = made
        .files
        .iter()
        .map(|f| json!({ "name": f.name, "length": f.length }))
        .collect();
    let line = json!({ "job": made.job, "files": files, "missed": made.missed });
    (MADE, Some(line.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;
    use std::fs;
    use std::path::PathBuf;

    /// A fresh root under native/target/test-data (never %TEMP%).
    fn root(name: &str) -> PathBuf {
        // native/ by its parents, not by `..`: off Windows a `..` stays in the
        // path, and a file not written as its full path is the step's
        let native = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
        let r = native
            .unwrap()
            .join("target")
            .join("test-data")
            .join("chatqd-jobcli")
            .join(name);
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(&r).unwrap();
        r
    }

    fn args(root: &Path) -> Vec<String> {
        ["create", "--format", "1", "--root", root.to_str().unwrap()]
            .map(String::from)
            .to_vec()
    }

    fn verb(root: &Path, verb: &str) -> Vec<String> {
        let mut a = args(root);
        a[0] = verb.into();
        a
    }

    /// A slot for [request]'s chat, taken and answered: its prompt file, and
    /// the `register` request for it.
    fn slotted(root: &Path) -> (PathBuf, Value) {
        let mut v = request();
        let ask = json!({ "ps": "desktop", "kind": "prompt", "row": v["row"], "title": "" });
        let (code, line) = call(&verb(root, "slot"), &bytes(&ask));
        assert_eq!(code, MADE, "{line:?}");
        let s = line.unwrap();
        let queue = Paths::new(root.to_str().unwrap()).queue_dir();
        let path = queue.join(s["file"].as_str().unwrap());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            s["header"].as_str().unwrap()
        );
        assert!(queue.join(s["id"].as_str().unwrap()).is_dir());
        v["prompt"] = Value::Null;
        v["slot"] = json!({ "seq": s["seq"], "id": s["id"], "file": s["file"] });
        (path, v)
    }

    #[test]
    fn a_slot_is_taken_and_its_job_registered() {
        let r = root("editor");
        let (path, v) = slotted(&r);
        assert_eq!(jobs(&r), 0);
        let id = v["slot"]["id"].as_str().unwrap().to_string();
        assert_eq!(v["slot"]["seq"], 1);
        assert_eq!(v["slot"]["file"], "#1 Fix it.md");
        let header = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("\u{feff}{header}from the tab")).unwrap();
        let (code, line) = call(&verb(&r, "register"), &bytes(&v));
        assert_eq!(code, MADE, "{line:?}");
        let job = line.unwrap()["job"].clone();
        assert_eq!(job["id"], id.as_str());
        assert_eq!(job["seq"], 1);
        assert_eq!(job["kind"], "prompt");
        assert_eq!(job["promptFile"], "#1 Fix it.md");
        assert_eq!(job["typed"], "fix");
        assert_eq!(jobs(&r), 1);
        assert!(path.is_file());
        assert!(!path.parent().unwrap().join(&id).exists(), "empty: gone");
        // there already: said, and no second
        let (code, line) = call(&verb(&r, "register"), &bytes(&v));
        assert_eq!(code, SAID, "{line:?}");
        assert!(line.unwrap()["error"].is_string());
        assert_eq!(jobs(&r), 1);
    }

    #[test]
    fn a_new_chats_job_is_registered_as_new_under_no_held_title() {
        let r = root("editor-new");
        let data = r.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(
            data.join("held-titles.json"),
            r#"{"0c0c1234-0c0c":{"title":"phone chat","at":"2026-10-19T00:00:00.0000000Z"}}"#,
        )
        .unwrap();
        let (_, mut v) = slotted(&r);
        v["kind"] = json!("new");
        let (code, line) = call(&verb(&r, "register"), &bytes(&v));
        assert_eq!(code, MADE, "{line:?}");
        let job = line.unwrap()["job"].clone();
        assert_eq!(job["kind"], "new");
        assert_eq!(job["title"], "Fix it");
        assert_eq!(job["titleHeld"], Value::Null);
    }

    #[test]
    fn register_leaves_to_powershell_what_it_cannot_read_and_writes_nothing() {
        let r = root("editor-step");
        let (path, v) = slotted(&r);
        let before = queue(&r);
        for text in [
            &b"\xff\xfeg\x00o\x00"[..],
            b"\xfe\xff\x00g\x00o",
            b"go \xc3\x28",
        ] {
            fs::write(&path, text).unwrap();
            let (code, line) = call(&verb(&r, "register"), &bytes(&v));
            assert_eq!(code, STEP, "{text:?}: {line:?}");
            assert!(line.unwrap()["step"].is_string());
            assert_eq!(fs::read(&path).unwrap(), text);
            assert_eq!(queue(&r), before);
        }
        fs::write(&path, "go").unwrap();
        for (key, value) in [
            ("file", json!("..\\queue\\#1 Fix it.md")),
            ("file", json!("C:x.md")),
            ("file", json!("..")),
            ("file", json!("gone.md")),
            ("id", json!("..\\..\\x")),
            ("id", json!("20261019-203015-")),
        ] {
            let mut bad = v.clone();
            bad["slot"][key] = value.clone();
            let (code, line) = call(&verb(&r, "register"), &bytes(&bad));
            assert_eq!(code, STEP, "{value}: {line:?}");
            assert_eq!(queue(&r), before, "{value}");
        }
        for key in ["slot", "row", "info"] {
            let mut bad = v.clone();
            bad[key] = Value::Null;
            assert_eq!(
                call(&verb(&r, "register"), &bytes(&bad)),
                (USAGE, None),
                "{key}"
            );
        }
        let mut bad = v.clone();
        bad["slot"]["seq"] = json!("1");
        assert_eq!(call(&verb(&r, "register"), &bytes(&bad)), (USAGE, None));
        assert_eq!(
            call(&verb(&r, "slot"), br#"{"ps":"desktop"}"#),
            (USAGE, None)
        );
        assert_eq!(queue(&r), before);
    }

    #[cfg(windows)]
    #[test]
    fn register_hands_back_a_link_the_sync_cannot_be_sure_of() {
        let r = root("editor-link");
        let (path, v) = slotted(&r);
        let shot = path.with_file_name("shot.png");
        fs::write(&shot, "pic").unwrap();
        fs::write(path.with_file_name("shot.png:note"), "x").unwrap();
        let text = "see [x](<./shot.png:note>)";
        fs::write(&path, text).unwrap();
        let before = queue(&r);
        let (code, line) = call(&verb(&r, "register"), &bytes(&v));
        assert_eq!(code, STEP, "{line:?}");
        assert_eq!(line.unwrap()["step"], "a ':' inside a link's path");
        assert_eq!(queue(&r), before);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn a_write_that_fails_says_nothing_is_queued_and_where_the_prompt_is() {
        let r = root("editor-full");
        let (path, v) = slotted(&r);
        fs::write(&path, "long and dear").unwrap();
        // a folder where the job's file is put together: every try fails
        let id = v["slot"]["id"].as_str().unwrap();
        fs::create_dir(path.with_file_name(format!("{id}.json.tmp"))).unwrap();
        let (code, line) = call(&verb(&r, "register"), &bytes(&v));
        assert_eq!(code, SAID, "{line:?}");
        let why = line.unwrap()["error"].as_str().unwrap().to_string();
        assert!(
            why.ends_with(" - nothing queued; the prompt is in data/queue/#1 Fix it.md"),
            "{why}"
        );
        assert_eq!(jobs(&r), 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), "long and dear");

        // and a slot that cannot be taken, its queue folder being a file
        let r = root("slot-full");
        fs::create_dir_all(r.join("data")).unwrap();
        fs::write(r.join("data").join("queue"), "").unwrap();
        let row = request()["row"].clone();
        let ask = json!({ "ps": "desktop", "kind": "prompt", "row": row, "title": "" });
        let (code, line) = call(&verb(&r, "slot"), &bytes(&ask));
        assert_eq!(code, SAID, "{line:?}");
        let why = line.unwrap()["error"].as_str().unwrap().to_string();
        assert!(why.ends_with(" - nothing queued"), "{why}");
    }

    fn call(args: &[String], stdin: &[u8]) -> (u8, Option<Value>) {
        let now = DateTime::parse_from_rfc3339("2026-10-19T20:30:15.25Z")
            .unwrap()
            .with_timezone(&Utc);
        let (code, line) = answer(args, &mut &stdin[..], Zone::Local, now);
        let line = line.map(|l| {
            assert!(!l.contains('\n'), "one line: {l}");
            serde_json::from_str(&l).unwrap()
        });
        (code, line)
    }

    /// The queue folder's names, sorted.
    fn queue(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(Paths::new(root.to_str().unwrap()).queue_dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn jobs(root: &Path) -> usize {
        queue(root).iter().filter(|n| n.ends_with(".json")).count()
    }

    fn request() -> Value {
        json!({
            "ps": "desktop", "kind": "prompt",
            "row": { "provider": "claude", "id": "0c0c1234-0c0c", "title": "Fix it",
                     "titled": "first message", "group": "D--p", "path": "C:\\p\\a.jsonl" },
            "info": { "cwd": "D:\\p", "mode": "default", "model": null, "sandbox": null,
                      "network": false, "effort": null, "sandboxUnknown": null },
            "prompt": "go", "rule": "exact", "mode": null, "model": null, "home": null,
            "files": [],
            "set": [["chatWhen", "2026-10-19T18:00:00.0000000+09:00"], ["typed", "fix"], ["score", 1]],
        })
    }

    fn bytes(v: &Value) -> Vec<u8> {
        v.to_string().into_bytes()
    }

    #[test]
    fn a_job_is_written_and_answered() {
        let r = root("made");
        let (code, line) = call(&args(&r), &bytes(&request()));
        assert_eq!(code, MADE, "{line:?}");
        let line = line.unwrap();
        let job = &line["job"];
        assert_eq!(job["typed"], "fix");
        assert_eq!(job["score"].to_string(), "1", "the token sent is kept");
        assert_eq!(job["chatWhen"], "2026-10-19T18:00:00.0000000+09:00");
        assert_eq!(job["model"], Value::Null);
        assert_eq!(job["sandbox"], Value::Null);
        assert_eq!(line["files"], json!([]));
        assert_eq!(line["missed"], json!([]));
        assert_eq!(jobs(&r), 1);
    }

    #[test]
    fn the_format_is_read_first() {
        let r = root("format");
        let body = bytes(&request());
        let mut a = args(&r);
        a[2] = "2".into();
        // whatever else the call holds
        a[3] = "--elsewhere".into();
        let (code, line) = call(&a, &body);
        assert_eq!(code, OTHER);
        assert!(line.unwrap()["error"].is_string());
        for bad in [
            vec!["create", "--root", "R"],
            vec!["create", "--root", "R", "--format", "1"],
            vec!["create", "--format", "1"],
            vec!["create"],
            vec!["drop", "--format", "1", "--root", "R"],
            vec![],
        ] {
            let bad: Vec<String> = bad.into_iter().map(String::from).collect();
            assert_eq!(call(&bad, &body), (USAGE, None), "{bad:?}");
        }
        assert_eq!(jobs(&r), 0);
    }

    #[test]
    fn a_request_that_is_not_whole_writes_nothing() {
        let r = root("cut");
        let body = bytes(&request());
        assert_eq!(call(&args(&r), b""), (USAGE, None));
        assert_eq!(call(&args(&r), &body[..body.len() - 1]), (USAGE, None));
        for (key, value) in [
            ("kind", json!("later")),
            ("ps", json!("bash")),
            ("ps", Value::Null),
            ("row", Value::Null),
            ("info", json!("here")),
            ("prompt", json!({ "value": "go" })),
            ("files", json!("C:\\a.txt")),
            ("set", json!([["typed"]])),
        ] {
            let mut v = request();
            v[key] = value;
            assert_eq!(call(&args(&r), &bytes(&v)), (USAGE, None), "{key}");
        }
        assert!(queue(&r).is_empty());
        // a mark before it is let be
        let mut marked = b"\xef\xbb\xbf".to_vec();
        marked.extend(body);
        assert_eq!(call(&args(&r), &marked).0, MADE);
    }

    #[test]
    fn every_refusal_leaves_the_queue_as_it_was() {
        let r = root("refused");
        assert_eq!(call(&args(&r), &bytes(&request())).0, MADE);
        let before = queue(&r);
        let gone = r.join("gone.txt").to_str().unwrap().to_string();
        let there = r.join("there.txt");
        fs::write(&there, "x").unwrap();
        for (key, value) in [
            ("model", json!("a b")),
            ("mode", json!("read-only")),
            ("prompt", json!("  ")),
            ("files", json!([gone])),
        ] {
            let mut v = request();
            v[key] = value;
            let (code, line) = call(&args(&r), &bytes(&v));
            assert_eq!(code, SAID, "{key}: {line:?}");
            assert!(line.unwrap()["error"].is_string(), "{key}");
            assert_eq!(queue(&r), before, "{key}");
        }
        let mut v = request();
        v["row"]["provider"] = json!("gemini");
        assert_eq!(call(&args(&r), &bytes(&v)).0, SAID);
        let mut v = request();
        v["kind"] = json!("continue");
        v["files"] = json!([there.to_str().unwrap()]);
        assert_eq!(call(&args(&r), &bytes(&v)).0, SAID);
        assert_eq!(queue(&r), before);
        // a source only PowerShell reads: the step's, with nothing left
        let mut v = request();
        v["files"] = json!(["there.txt"]);
        let (code, line) = call(&args(&r), &bytes(&v));
        assert_eq!(code, STEP, "{line:?}");
        assert!(line.unwrap()["step"].is_string());
        assert_eq!(queue(&r), before);
    }

    #[test]
    fn the_rows_titled_reaches_the_held_title() {
        for (titled, title) in [
            ("first message", "phone chat"),
            ("auto", "Fix it"),
            ("renamed", "Fix it"),
        ] {
            let r = root(&format!("held-{}", titled.len()));
            let data = r.join("data");
            fs::create_dir_all(&data).unwrap();
            fs::write(
                data.join("held-titles.json"),
                r#"{"0c0c1234-0c0c":{"title":"phone chat","at":"2026-10-19T00:00:00.0000000Z"}}"#,
            )
            .unwrap();
            let mut v = request();
            v["row"]["titled"] = json!(titled);
            let (code, line) = call(&args(&r), &bytes(&v));
            assert_eq!(code, MADE, "{titled}");
            assert_eq!(line.unwrap()["job"]["title"], title, "{titled}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chat_is_made_in_its_folder() {
        let r = root("new");
        let folder = r.join("work");
        fs::create_dir_all(&folder).unwrap();
        let v = json!({
            "ps": "core", "kind": "new",
            "newChat": { "cwd": folder.to_str().unwrap(), "title": "",
                         "claudeHome": r.join("claude").to_str().unwrap() },
            "prompt": "build it", "rule": "new", "mode": null, "model": null, "home": null,
            "files": [], "set": [["whenSpare", 30]],
        });
        let (code, line) = call(&args(&r), &bytes(&v));
        assert_eq!(code, MADE, "{line:?}");
        let job = line.unwrap()["job"].clone();
        assert_eq!(job["kind"], "new");
        assert_eq!(job["title"], "build it");
        assert_eq!(job["whenSpare"], 30);
        let mut gone = v.clone();
        gone["newChat"]["cwd"] = json!(r.join("gone").to_str().unwrap());
        assert_eq!(call(&args(&r), &bytes(&gone)).0, SAID);
        let mut share = v;
        share["newChat"]["cwd"] = json!("\\\\host\\share");
        assert_eq!(call(&args(&r), &bytes(&share)).0, STEP);
        assert_eq!(jobs(&r), 1);
    }
}
