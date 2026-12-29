// The `cards` message (docs/desk-device-spec.md 8.3) from data/permit,
// data/permit-live, data/queue, data/ask and the snapshot, and the device's `ans` written as an
// answer file (8.5, "The link's part").
//
// The link builds the card and takes the path from it, never from the
// device's words. It does not open an answer: whether it may allow anything
// is for the hook or the bridge to judge. Card text and `raw` go to no log.
//
// Pinned by native/vectors/device-cards.json and device-ans.json, whose Expect
// blocks are PowerShell readings of the spec (tests/vectors/).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use chatq_core::askhook::gates::alive_by_lock;
use chatq_core::askhook::questions::{self, Question};
use chatq_core::fsx;
use chatq_core::json::{get, parse_tolerant_in, to_ps_string, truthy};
use chatq_core::permitbridge::digest;
use chatq_core::permitlive::{self, LIVE};
use chatq_core::time::{Flavour, Instant, Zone, date_of, stamp_utc};
use chatq_overlay_collect::card::excerpt::permit_excerpt;
use chatq_overlay_collect::recent::is_network_path;
use chatq_overlay_collect::types::{ELLIPSIS, Seams};
use serde_json::{Value, json};

use super::act;
use super::snap::{ROW_TITLE, cut, cut_but};
use crate::model;

pub const GONE: &str = "That card is gone.";
pub const ANSWERED: &str = "Already answered. Wait a moment.";

/// The most `raw` may be.
const RAW_MAX: usize = 4096;
/// An answer file younger than this is still being read.
const YOUNG: Duration = Duration::from_secs(3);
/// The body's ceiling, under the frame's 65,536.
const BODY_MAX: usize = 60_000;
/// The folder of the requests of the user's own chats, under data/
/// (native/SPEC.md 5.5.9).
pub(crate) const LIVE_DIR: &str = "permit-live";
/// Cards go whole up to here, the nearest `until` first. A later one goes as a
/// stub, so the device still counts it in its "+N at the PC".
const WHOLE_MAX: usize = 50_000;
/// A request holds the whole input of its call, which may be a file's text.
const FILE_MAX: u64 = 8 << 20;

/// What the device holds. For a tool with no excerpt of its own, the name is
/// all that says what the call does: one that is cut is `part`.
const TOOL: usize = 64;
const WHAT: usize = 600;
const ABOUT: usize = 120;
const FOLDER: usize = 40;
const WHY: usize = 120;
/// AskUserQuestion takes 4 questions of 4 options; past these a question set
/// is cut and gets no buttons, since answers go by number.
const QUESTIONS: usize = 4;
const OPTIONS: usize = 4;
const HEAD: usize = 60;
const TEXT: usize = 600;
const LABEL: usize = 120;
const DESC: usize = 240;

/// A question set as the device holds it, for `cards.ask` and for the chat's
/// card (card.rs): what is past the caps is left off.
pub(super) fn questions_json(all: &[Question]) -> Vec<Value> {
    all.iter()
        .take(QUESTIONS)
        .map(|q| {
            let o: Vec<Value> =
                q.o.iter()
                    .take(OPTIONS)
                    .map(|(l, d)| json!({"l": cut(l, LABEL), "d": cut_but(d, DESC, "\n")}))
                    .collect();
            json!({
                "head": cut(&q.h, HEAD), "text": cut_but(&q.t, TEXT, "\n"),
                "multi": q.m, "o": o,
            })
        })
        .collect()
}

/// One card, and what orders it.
struct Card {
    until: i64,
    rid: String,
    permit: bool,
    body: Value,
}

type Stamp = (SystemTime, u64);

/// What a permit's request says of its call, worked out once per writing of
/// the request: the excerpt looks at the disk for a `Write`.
struct Call {
    stamp: Stamp,
    cwd: String,
    tool: String,
    what: String,
    about: String,
    h: String,
    part: bool,
    /// the risk labels' letters, "" for none
    risk: String,
}

/// A permission request that still waits for its answer, as its files say.
pub(crate) struct Open {
    pub until: i64,
    pub rid: String,
    pub job: String,
    pub aid: String,
    pub req: Rc<Value>,
    /// the job that asks; for a chat of the user's own (`job` is [LIVE]), its
    /// title and cwd alone
    pub q: Rc<Value>,
    path: PathBuf,
    at: Stamp,
}

/// What a session holds of the cards: the last message sent, and the files
/// already parsed (a file is read again only when its time or size moves).
#[derive(Default)]
pub struct Pending {
    sent: Option<Value>,
    files: HashMap<PathBuf, (Stamp, Option<Rc<Value>>)>,
    calls: HashMap<PathBuf, Rc<Call>>,
    seen: HashSet<PathBuf>,
}

/// A name that is one part of a path and nothing more.
pub(crate) fn safe(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(crate) fn field(v: &Value, k: &str) -> String {
    to_ps_string(get(Some(v), k))
}

fn stamp(path: &Path) -> Option<Stamp> {
    let m = fs::metadata(path).ok()?;
    (m.is_file() && m.len() <= FILE_MAX).then_some((m.modified().ok()?, m.len()))
}

/// The entries of `dir`, by name.
fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    out.sort();
    out
}

/// The rids of the `<rid>.req.json` files in `dir`.
fn requests(dir: &Path) -> Vec<String> {
    names(dir)
        .into_iter()
        .filter_map(|n| n.strip_suffix(".req.json").map(String::from))
        .filter(|rid| safe(rid))
        .collect()
}

/// `until`, if it is still ahead.
fn ahead(v: &Value, fl: Flavour, now: Instant) -> Option<i64> {
    date_of(get(Some(v), "until"), fl)
        .filter(|u| *u > now)
        .map(|u| u.timestamp_millis())
}

/// The one thing that says a card has buttons: `deviceKey` as JSON `true`.
fn btn(req: &Value) -> bool {
    get(Some(req), "deviceKey") == Some(&Value::Bool(true))
}

/// A card with its long texts gone and no buttons, still one the device takes.
fn stub(card: &mut Value, permit: bool) {
    card["btn"] = json!(false);
    if permit {
        card["what"] = json!(ELLIPSIS.to_string());
        card["about"] = json!("");
        card["part"] = json!(true);
    } else {
        card["why"] = json!("");
        card["q"] = json!([{"head": "", "text": ELLIPSIS.to_string(), "multi": false, "o": []}]);
    }
}

fn leaf(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
}

impl Pending {
    fn file(&mut self, path: &Path, fl: Flavour) -> Option<(Stamp, Rc<Value>)> {
        let at = stamp(path)?;
        self.seen.insert(path.to_path_buf());
        if let Some((was, v)) = self.files.get(path)
            && *was == at
        {
            return v.clone().map(|v| (at, v));
        }
        let v = fs::read(path)
            .ok()
            .and_then(|b| parse_tolerant_in(&b, fl).value)
            .map(Rc::new);
        self.files.insert(path.to_path_buf(), (at, v.clone()));
        v.map(|v| (at, v))
    }

    fn call(
        &mut self,
        path: &Path,
        at: Stamp,
        req: &Value,
        q: &Value,
        rid: &str,
        fl: Flavour,
    ) -> Option<Rc<Call>> {
        let cwd = &field(q, "cwd");
        if let Some(c) = self.calls.get(path)
            && c.stamp == at
            && c.cwd == *cwd
        {
            return Some(c.clone());
        }
        let (tool, raw) = (field(req, "tool"), field(req, "inputRaw"));
        let h = digest(rid, &tool, &raw);
        if field(req, "digest") != h {
            return None;
        }
        let input = parse_tolerant_in(raw.as_bytes(), fl).value;
        let seams = Seams::real();
        let network = |p: &str| is_network_path(p, &seams);
        let ex = permit_excerpt(&tool, input.as_ref(), cwd, fl, &network);
        // a control character the device would not draw is a part not shown
        let plain = ex.what.replace("\r\n", "\n").replace('\t', " ");
        let what = cut_but(&plain, WHAT, "\n");
        let named = cut(&tool, TOOL);
        // a chat's own request names its provider; a run's is its job's
        let risk = crate::permit::labels(req, q, &tool, input.as_ref());
        let c = Rc::new(Call {
            stamp: at,
            cwd: cwd.clone(),
            part: ex.hidden || what != plain || named != tool,
            tool: named,
            what,
            about: cut(&ex.detail, ABOUT),
            h,
            risk,
        });
        self.calls.insert(path.to_path_buf(), c.clone());
        Some(c)
    }

    /// The permission requests of `data` that wait at `now`: a queued run's,
    /// sent to the phone, not answered, taken back or out of time, and asked by
    /// the run their job is still in; and those of the user's own chats
    /// ([Pending::waiting_live]). The one rule for the device, the console and the panel
    /// (permit.rs).
    fn waiting(&mut self, data: &Path, fl: Flavour, now: Instant) -> Vec<Open> {
        let mut out = Vec::new();
        let root = data.join("permit");
        // no job is named [LIVE]: a folder of that name is not one's
        for job in (names(&root).into_iter()).filter(|n| safe(n) && n != LIVE) {
            let dir = root.join(&job);
            for rid in requests(&dir) {
                let path = dir.join(format!("{rid}.req.json"));
                let Some((at, req)) = self.file(&path, fl) else {
                    continue;
                };
                let over = ["answer", "withdrawn", "timedOut"]
                    .iter()
                    .any(|k| truthy(get(Some(&req), k)));
                if over || field(&req, "rid") != rid {
                    continue;
                }
                let Some((_, sent)) = self.file(&dir.join(format!("{rid}.sent.json")), fl) else {
                    continue;
                };
                let aid = field(&sent, "aid");
                let Some(until) = ahead(&sent, fl, now) else {
                    continue;
                };
                if truthy(get(Some(&sent), "declined")) || !safe(&aid) {
                    continue;
                }
                let queued = data.join("queue").join(format!("{job}.json"));
                let Some((_, q)) = self.file(&queued, fl) else {
                    continue;
                };
                // alive: the job still runs the run that asks
                let run = field(&req, "run");
                if field(&q, "state") != "running" || run.is_empty() || field(&q, "runId") != run {
                    continue;
                }
                out.push(Open {
                    until,
                    rid,
                    job: job.clone(),
                    aid,
                    req,
                    q,
                    path,
                    at,
                });
            }
        }
        self.waiting_live(data, fl, now, &mut out);
        out
    }

    /// Those of chats the user runs: no job to be in, so the hook's own lock
    /// says it still waits ([permitlive::is_open]). Its `sent.json` is there
    /// from the start, pushed or not.
    fn waiting_live(&mut self, data: &Path, fl: Flavour, now: Instant, out: &mut Vec<Open>) {
        let dir = data.join(LIVE_DIR);
        for rid in requests(&dir) {
            let path = permitlive::request_file(&dir, &rid);
            let Some((at, req)) = self.file(&path, fl) else {
                continue;
            };
            if field(&req, "rid") != rid || !permitlive::is_open(&req, &dir, now, fl, Zone::Local) {
                continue;
            }
            let Some((_, sent)) = self.file(&permitlive::sent_file(&dir, &rid), fl) else {
                continue;
            };
            let Some(aid) = permitlive::aid_of(&sent).filter(|a| safe(a)) else {
                continue;
            };
            let Some(until) = ahead(&req, fl, now) else {
                continue;
            };
            let q = json!({"title": field(&req, "title"), "cwd": field(&req, "cwd")});
            out.push(Open {
                until,
                rid,
                job: LIVE.into(),
                aid,
                req,
                q: Rc::new(q),
                path,
                at,
            });
        }
    }

    /// [Pending::waiting] on its own, the nearest `until` first, for who
    /// draws no device's cards.
    pub(crate) fn open(&mut self, data: &Path, fl: Flavour, now: Instant) -> Vec<Open> {
        self.seen.clear();
        let mut out = self.waiting(data, fl, now);
        let seen = &self.seen;
        self.files.retain(|p, _| seen.contains(p));
        out.sort_by(|a, b| (a.until, &a.rid).cmp(&(b.until, &b.rid)));
        out
    }

    fn permits(&mut self, data: &Path, fl: Flavour, now: Instant, out: &mut Vec<Card>) {
        for o in self.waiting(data, fl, now) {
            let cwd = field(&o.q, "cwd");
            let Some(call) = self.call(&o.path, o.at, &o.req, &o.q, &o.rid, fl) else {
                continue;
            };
            let n = get(Some(&o.q), "seq").and_then(Value::as_i64).unwrap_or(0);
            out.push(Card {
                until: o.until,
                rid: o.rid.clone(),
                permit: true,
                body: json!({
                    "rid": o.rid, "job": o.job, "aid": o.aid, "tool": call.tool,
                    "what": call.what, "about": call.about,
                    "folder": cut(leaf(&cwd), FOLDER),
                    "chat": cut(&field(&o.q, "title"), ROW_TITLE),
                    "n": n, "h": call.h, "until": o.until, "part": call.part,
                    "btn": btn(&o.req),
                }),
            });
            // only when there is one, so a card without reads as before
            if !call.risk.is_empty()
                && let Some(c) = out.last_mut()
            {
                c.body["risk"] = json!(call.risk);
            }
        }
    }

    fn asks(
        &mut self,
        data: &Path,
        fl: Flavour,
        overlay: Option<&Value>,
        now: Instant,
        out: &mut Vec<Card>,
    ) {
        let dir = data.join("ask");
        for rid in requests(&dir) {
            let Some((_, req)) = self.file(&dir.join(format!("{rid}.req.json")), fl) else {
                continue;
            };
            let Some(until) = ahead(&req, fl, now) else {
                continue;
            };
            let qh = field(&req, "qh");
            if field(&req, "state") != "open"
                || field(&req, "rid") != rid
                || !safe(&qh)
                || alive_by_lock(&req, &dir) != Some(true)
            {
                continue;
            }
            let all = questions::of_raw(&field(&req, "questionsRaw"));
            if all.is_empty() {
                continue;
            }
            let cut_off = all.len() > QUESTIONS || all.iter().any(|q| q.o.len() > OPTIONS);
            let q = questions_json(&all);
            let session = field(&req, "session");
            let row = overlay
                .into_iter()
                .flat_map(|f| model::list(f, "rows"))
                .find(|r| !session.is_empty() && model::s(r, "sessionId") == session);
            let chat = row.map_or(String::new(), |r| cut(&model::s(r, "title"), ROW_TITLE));
            // whole, or none: a cut key would name nothing
            let k = row.map_or(String::new(), |r| model::s(r, "key"));
            let sid8: String = session.chars().take(8).collect();
            let mut body = json!({
                "rid": rid, "qh": qh, "sid8": sid8, "until": until,
                "btn": btn(&req) && !cut_off,
                "chat": chat, "k": k, "why": cut(&field(&req, "badAnswer"), WHY), "q": q,
            });
            if let Some(at) = date_of(get(Some(&req), "at"), fl) {
                body["at"] = json!(at.timestamp_millis());
            }
            out.push(Card {
                until,
                rid: rid.clone(),
                permit: false,
                body,
            });
        }
    }

    /// The `cards` message as the files stand, the nearest `until` first.
    pub fn look(
        &mut self,
        data: &Path,
        fl: Flavour,
        overlay: Option<&Value>,
        now: Instant,
    ) -> Value {
        self.seen.clear();
        let mut cards = Vec::new();
        self.permits(data, fl, now, &mut cards);
        self.asks(data, fl, overlay, now, &mut cards);
        let seen = &self.seen;
        self.files.retain(|p, _| seen.contains(p));
        self.calls.retain(|p, _| seen.contains(p));
        cards.sort_by(|a, b| (a.until, &a.rid).cmp(&(b.until, &b.rid)));
        let (mut permit, mut ask) = (Vec::new(), Vec::new());
        let mut size = r#"{"t":"cards","permit":[],"ask":[]}"#.len();
        for mut c in cards {
            let mut more = c.body.to_string().len() + 1;
            if size + more > WHOLE_MAX {
                stub(&mut c.body, c.permit);
                more = c.body.to_string().len() + 1;
            }
            if size + more > BODY_MAX {
                continue;
            }
            size += more;
            if c.permit {
                permit.push(c.body);
            } else {
                ask.push(c.body);
            }
        }
        json!({"t": "cards", "permit": permit, "ask": ask})
    }

    /// Whether the `cards` last sent holds a question of the chat of row `key`.
    pub fn has_ask(&self, key: &str) -> bool {
        let asks = self.sent.as_ref().and_then(|c| c["ask"].as_array());
        asks.is_some_and(|a| a.iter().any(|c| c["k"] == key))
    }

    /// The `cards` body to send, if it is not the one last sent; the first
    /// call of a session always has one.
    pub fn due(
        &mut self,
        data: &Path,
        fl: Flavour,
        overlay: Option<&Value>,
        now: Instant,
    ) -> Option<String> {
        let cards = self.look(data, fl, overlay, now);
        if self.sent.as_ref() == Some(&cards) {
            return None;
        }
        let body = cards.to_string();
        self.sent = Some(cards);
        Some(body)
    }

    /// An `ans` taken: the answer file written or not, and the `ack` to send.
    /// None for one with no number.
    pub fn answer(
        &mut self,
        data: &Path,
        fl: Flavour,
        overlay: Option<&Value>,
        ans: &Value,
        now: Instant,
    ) -> Option<String> {
        let n = ans["n"].as_i64()?;
        let no = |say| Some(act::ack(n, false, say));
        let Some((file, mut body)) = self.sent.as_ref().and_then(|sent| take(sent, ans)) else {
            return no(GONE);
        };
        // the card may have left since it was sent
        let here = self.look(data, fl, overlay, now);
        if take(&here, ans).is_none_or(|(f, b)| f != file || b != body) {
            return no(GONE);
        }
        let path = data.join(&file);
        if young(age(&path)) {
            return no(ANSWERED);
        }
        body["at"] = json!(stamp_utc(now));
        if let Err(e) = fsx::save_text(&path, &body.to_string()) {
            crate::selflog::line(&format!("device: ans {n} not written: {e}"));
            return no("");
        }
        crate::selflog::line(&format!("device: ans {n}: {} written", file.display()));
        Some(act::ack(n, true, ""))
    }
}

/// How long ago `path` was written; None where there is no file.
pub(crate) fn age(path: &Path) -> Option<Duration> {
    let at = fs::metadata(path).ok()?.modified().ok()?;
    // a time ahead of the clock counts by its distance, not as young for ever
    let now = SystemTime::now();
    Some(
        now.duration_since(at)
            .unwrap_or_else(|ahead| ahead.duration()),
    )
}

pub fn young(age: Option<Duration>) -> bool {
    age.is_some_and(|a| a < YOUNG)
}

/// What an `ans` comes to against a `cards` message: the answer file's path
/// under data/, from the card's own names, and what goes in it but `at`. None
/// for a card that message does not have, one with no buttons, and a
/// malformed `ans`.
pub fn take(cards: &Value, ans: &Value) -> Option<(PathBuf, Value)> {
    let kind = ans["kind"].as_str()?;
    if !matches!(kind, "permit" | "ask") {
        return None;
    }
    let rid = ans["rid"].as_str()?;
    let permit = kind == "permit";
    let card = cards[kind].as_array()?.iter().find(|c| {
        c["rid"].as_str() == Some(rid) && (!permit || c["job"].as_str() == ans["job"].as_str())
    })?;
    let raw = ans["raw"].as_str()?;
    let sealed = (1..=RAW_MAX).contains(&raw.len())
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    let rid = card["rid"].as_str().filter(|s| safe(s))?;
    if card["btn"] != true || !sealed {
        return None;
    }
    if !permit {
        let file = Path::new("ask").join(format!("{rid}.ans.json"));
        return Some((
            file,
            json!({"v": 1, "rid": rid, "via": "device", "raw": raw}),
        ));
    }
    let act = ans["act"]
        .as_str()
        .filter(|a| matches!(*a, "permit" | "refuse"))?;
    let job = card["job"].as_str().filter(|s| safe(s))?;
    let dir = if job == LIVE {
        PathBuf::from(LIVE_DIR)
    } else {
        Path::new("permit").join(job)
    };
    let file = permitlive::answer_file(&dir, rid);
    Some((
        file,
        json!({"v": 1, "rid": rid, "aid": card["aid"], "act": act, "raw": raw}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit::{self, AID, ASK_RID, JOB, PERMIT_RID};
    use chrono::{TimeZone, Utc};

    fn put(path: PathBuf, v: &Value) {
        fsx::save_text(&path, &v.to_string()).expect("a case's file");
    }

    #[test]
    fn the_device_cards_vectors_hold() {
        for (i, c) in testkit::load("device-cards").iter().enumerate() {
            let data = testkit::data_dir(&format!("cards-{i}"));
            let list = |k: &str| c.input[k].as_array().cloned().unwrap_or_default();
            for j in list("jobs") {
                let id = j["id"].as_str().expect("id");
                put(data.join("queue").join(format!("{id}.json")), &j["job"]);
            }
            for p in list("permit") {
                let (job, rid) = (p["job"].as_str(), p["rid"].as_str());
                let dir = data.join("permit").join(job.expect("job"));
                let rid = rid.expect("rid");
                put(dir.join(format!("{rid}.req.json")), &p["req"]);
                if !p["sent"].is_null() {
                    put(dir.join(format!("{rid}.sent.json")), &p["sent"]);
                }
            }
            let mut held = Vec::new();
            for a in list("ask") {
                let rid = a["rid"].as_str().expect("rid");
                let dir = data.join("ask");
                put(dir.join(format!("{rid}.req.json")), &a["req"]);
                let lock = dir.join(format!("{rid}.lock"));
                fs::write(&lock, "").expect("the lock file");
                if a["held"] == true {
                    held.push(fsx::try_lock(&lock).expect("the lock"));
                }
            }
            let now = Utc
                .timestamp_millis_opt(c.input["now"].as_i64().expect("now"))
                .unwrap();
            let overlay = json!({"rows": c.input["rows"]});
            for fl in [Flavour::Desktop, Flavour::Core] {
                let mut got = Pending::default().look(&data, fl, Some(&overlay), now);
                // the labels are Rust's alone: PowerShell's cards say none
                for card in got["permit"].as_array_mut().into_iter().flatten() {
                    card.as_object_mut().expect("a card").remove("risk");
                }
                assert_eq!(got, c.expect, "{} ({fl:?})", c.name);
            }
        }
    }

    /// The labels of the whole call go with its card, past what the card
    /// shows of it, and a card cut to a stub keeps them.
    #[test]
    fn a_risky_call_sends_its_letters_and_a_stub_keeps_them() {
        let data = testkit::data_dir("cards-risk");
        testkit::permit(&data);
        let fl = Flavour::Desktop;
        let card = || {
            let all = Pending::default().look(&data, fl, None, Utc::now());
            all["permit"][0].clone()
        };
        assert!(card().get("risk").is_none(), "{}", card());
        let raw = json!({"command": format!("{}git push -f; rm x", "ls\n".repeat(400))});
        let raw = raw.to_string();
        let path = data
            .join("permit")
            .join(JOB)
            .join(format!("{PERMIT_RID}.req.json"));
        let mut req: Value =
            serde_json::from_str(&fs::read_to_string(&path).expect("the request")).expect("JSON");
        req["inputRaw"] = json!(raw);
        req["digest"] = json!(digest(PERMIT_RID, "Bash", &raw));
        put(path, &req);
        let mut got = card();
        assert_eq!(got["risk"], "df", "{got}");
        stub(&mut got, true);
        assert_eq!(
            (&got["risk"], &got["what"]),
            (&json!("df"), &json!("\u{2026}"))
        );
    }

    #[test]
    fn the_device_ans_vectors_hold() {
        for c in testkit::load("device-ans") {
            let (cards, ans) = (&c.input["cards"], &c.input["ans"]);
            let age = c.input["age"].as_u64().map(Duration::from_secs);
            let n = ans["n"].as_i64();
            let mut got = json!({"ack": null, "file": null, "body": null});
            if let Some(n) = n {
                let taken = take(cards, ans);
                let say = match &taken {
                    None => GONE,
                    Some(_) if young(age) => ANSWERED,
                    Some(_) => "",
                };
                got["ack"] = serde_json::from_str(&act::ack(n, say.is_empty(), say)).expect("ack");
                if say.is_empty() {
                    let (file, body) = taken.expect("taken");
                    got["file"] = json!(file.to_string_lossy().replace('\\', "/"));
                    got["body"] = body;
                }
            }
            assert_eq!(got, c.expect, "{}", c.name);
        }
    }

    fn say_of(ack: Option<String>) -> (bool, String) {
        let v: Value = serde_json::from_str(&ack.expect("an ack")).expect("JSON");
        (
            v["ok"] == true,
            v["say"].as_str().unwrap_or_default().into(),
        )
    }

    #[test]
    #[cfg(windows)]
    fn a_chats_own_request_is_a_card_and_is_answered_in_its_own_folder() {
        use testkit::{LIVE_AID, LIVE_RID};
        let data = testkit::data_dir("cards-live");
        testkit::permit(&data);
        let held = testkit::live(&data);
        // a job folder of the live word is no queued run's, nor a chat's
        let forged = data.join("permit").join(LIVE).join("forged.req.json");
        put(forged, &json!({"rid": "forged"}));
        let fl = Flavour::Desktop;
        let mut p = Pending::default();
        let cards: Value =
            serde_json::from_str(&p.due(&data, fl, None, Utc::now()).expect("cards"))
                .expect("JSON");
        let all = cards["permit"].as_array().expect("permit");
        assert_eq!(all.len(), 2);
        let c = all.iter().find(|c| c["job"] == LIVE).expect("the live one");
        assert_eq!(
            (
                &c["rid"],
                &c["aid"],
                &c["n"],
                &c["chat"],
                &c["folder"],
                &c["btn"]
            ),
            (
                &json!(LIVE_RID),
                &json!(LIVE_AID),
                &json!(0),
                &json!("Tidy the notes"),
                &json!("api"),
                &json!(true)
            )
        );
        let ans = json!({"t": "ans", "n": 3, "kind": "permit", "rid": LIVE_RID,
            "job": LIVE, "act": "refuse", "raw": "chatq1.a.b.c.d"});
        let got = p.answer(&data, fl, None, &ans, Utc::now());
        assert_eq!(say_of(got), (true, String::new()));
        let dir = data.join(LIVE_DIR);
        let wrote =
            fs::read_to_string(permitlive::answer_file(&dir, LIVE_RID)).expect("the answer");
        let wrote: Value = serde_json::from_str(&wrote).expect("JSON");
        assert_eq!(
            (&wrote["aid"], &wrote["act"]),
            (&json!(LIVE_AID), &json!("refuse"))
        );
        assert!(
            !data
                .join("permit")
                .join(LIVE)
                .join(format!("{LIVE_RID}.ans.json"))
                .exists()
        );
        // its hook gone, so is the card
        drop(held);
        let now = p.due(&data, fl, None, Utc::now()).expect("one card less");
        assert!(!now.contains(LIVE_RID), "{now}");
    }

    #[test]
    fn a_card_past_the_body_cap_is_still_sent_to_be_counted() {
        let data = testkit::data_dir("cards-full");
        let dir = data.join("ask");
        let long = "q".repeat(TEXT);
        let option = json!({"label": "l".repeat(LABEL), "description": "d".repeat(DESC)});
        let one = json!({"question": long, "options": vec![option; 4]});
        let questions = Value::Array(vec![one; QUESTIONS]).to_string();
        let mut held = Vec::new();
        for i in 0..8 {
            let rid = format!("rid{i}");
            put(
                dir.join(format!("{rid}.req.json")),
                &json!({"v": 1, "rid": rid, "qh": "qh", "state": "open", "lock": true,
                    "deviceKey": true, "session": "4f0c2a11",
                    "until": format!("2099-01-01T00:0{i}:00Z"), "questionsRaw": questions}),
            );
            let lock = dir.join(format!("{rid}.lock"));
            fs::write(&lock, "").expect("the lock file");
            held.push(fsx::try_lock(&lock).expect("the lock"));
        }
        let got = Pending::default().look(&data, Flavour::Desktop, None, Utc::now());
        assert!(got.to_string().len() <= BODY_MAX);
        let ask = got["ask"].as_array().expect("ask");
        assert_eq!(ask.len(), 8);
        assert_eq!(
            (&ask[0]["btn"], &ask[0]["q"][0]["text"]),
            (&json!(true), &json!(long))
        );
        let last = &ask[7];
        assert_eq!(
            (&last["btn"], &last["q"][0]["text"]),
            (&json!(false), &json!(ELLIPSIS.to_string()))
        );
    }

    #[test]
    fn an_answer_is_written_once_and_only_while_its_card_stands() {
        let data = testkit::data_dir("cards-answer");
        testkit::permit(&data);
        let lock = testkit::ask(&data);
        let fl = Flavour::Desktop;
        let ans = json!({"t": "ans", "n": 1, "kind": "permit", "rid": PERMIT_RID,
            "job": JOB, "act": "permit", "raw": "chatq1.a.b.c.d"});
        let mut p = Pending::default();
        // no card sent yet
        let got = p.answer(&data, fl, None, &ans, Utc::now());
        assert_eq!(say_of(got), (false, GONE.to_string()));
        assert!(p.due(&data, fl, None, Utc::now()).is_some());
        assert!(p.due(&data, fl, None, Utc::now()).is_none(), "unchanged");
        let got = p.answer(&data, fl, None, &ans, Utc::now());
        assert_eq!(say_of(got), (true, String::new()));
        let file = data
            .join("permit")
            .join(JOB)
            .join(format!("{PERMIT_RID}.ans.json"));
        let wrote: Value =
            serde_json::from_str(&fs::read_to_string(&file).expect("the answer")).expect("JSON");
        assert_eq!(
            (&wrote["rid"], &wrote["aid"], &wrote["act"], &wrote["raw"]),
            (
                &json!(PERMIT_RID),
                &json!(AID),
                &json!("permit"),
                &json!("chatq1.a.b.c.d")
            )
        );
        assert!(wrote["at"].as_str().is_some_and(|s| s.ends_with('Z')));
        let got = p.answer(&data, fl, None, &ans, Utc::now());
        assert_eq!(say_of(got), (false, ANSWERED.to_string()));
        // the question's hook dies between the card and the tap
        drop(lock);
        let ask = json!({"t": "ans", "n": 2, "kind": "ask", "rid": ASK_RID, "raw": "a.b"});
        let got = p.answer(&data, fl, None, &ask, Utc::now());
        assert_eq!(say_of(got), (false, GONE.to_string()));
        assert!(
            !data
                .join("ask")
                .join(format!("{ASK_RID}.ans.json"))
                .exists()
        );
        let now = p.due(&data, fl, None, Utc::now()).expect("one card less");
        assert!(now.contains(r#""ask":[]"#), "{now}");
    }
}
