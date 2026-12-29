// A queued run's permission request, answered at the PC (docs/guide-alerts.md,
// "Approve a tool call from the phone"), and one of a chat the user runs
// (native/SPEC.md 5.5.9), whose hook takes the same answer from
// data/permit-live. The bridge believes an allow only on
// the phone's MAC, since anything can write into data/. This PC holds the
// phone's key, sealed for its user, so the console seals the same `chatq1`
// answer the phone would and leaves it where the watcher leaves the phone's.
// So neither bridge knows of it, and a phone must be paired.
//
// The digest sealed into an allow is of the call as it was shown: a request
// file changed in between comes to another digest, which the bridge refuses.
//
// Only the console's own buttons may reach [answer] with an allow. The panel's
// clicks can be written into a file (data/scene-in), its verbs into others
// (data/overlay-cmd, the snapshot's `commands`), and a run can write files: the
// panel therefore only opens the console at the job. See the test
// `no_file_reaches_an_answer`.

use std::path::{Path, PathBuf};

use aes::Aes256;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeEncrypt, KeyIvInit};
use chatq_core::json::get;
use chatq_core::permitbridge::digest;
use chatq_core::permitlive::{self, LIVE};
use chatq_core::provider::Cli;
use chatq_core::risk::{self, risk};
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::wire::{Sealed, b64url_encode, hmac_sha256, label_keys};
use chatq_core::{config, fsx, replyacts, replyconfig};
use chatq_overlay_collect::card::excerpt::permit_excerpt;
use chatq_overlay_collect::recent::is_network_path;
use chatq_overlay_collect::types::Seams;
use serde_json::{Value, json};

use crate::device::cards::{ANSWERED, LIVE_DIR, Open, Pending, age, field, safe, young};
use crate::device::seal::nonce;

/// The most of a call's text that is shown, so the pane stays one to scroll.
const LINES: usize = 300;
const CHARS: usize = 24_000;

/// A request that waits, as the PC shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub job: String,
    pub rid: String,
    aid: String,
    /// the job's number, 0 for a chat of the user's own, and the chat's title
    pub seq: i64,
    pub title: String,
    /// where the call would run
    pub cwd: String,
    pub tool: String,
    /// why it is risky, the letters of [risk::LABELS]; "" says nothing
    pub risk: String,
    /// what a `Write` does to its file, "" for any other call
    pub about: String,
    /// the whole call, a field after another, its control characters written out
    pub call: Vec<String>,
    /// the call is longer than `call`
    pub cut: bool,
    /// the digest of the call shown
    h: String,
    /// Unix milliseconds
    pub until: i64,
    /// answered a moment ago, and the bridge has not said so yet
    pub answered: bool,
}

/// What a click on Allow once or Deny came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Sent,
    /// no longer waiting: answered elsewhere, out of time, or the run ended
    Gone,
    /// an answer was left a moment ago
    Answered,
    /// no phone's key opens here
    NoKey,
    Unwritten,
}

impl Ask {
    /// Which request of which call: an Allow clicked once is of this.
    pub fn key(&self) -> String {
        format!("{}:{}", self.rid, self.h)
    }

    /// Whether a chat the user runs asks, not a queued run.
    pub fn live(&self) -> bool {
        self.job == LIVE
    }

    /// The line of the Queue window it is answered at: its job's, or one of
    /// its own, `live:<rid>`, which no job's id can be.
    pub fn row(&self) -> String {
        if self.live() {
            format!("{LIVE}:{}", self.rid)
        } else {
            self.job.clone()
        }
    }
}

/// A Bash request of `job` for a test to draw: it can be answered by nothing.
#[cfg(test)]
pub fn drawn(job: &str, rid: &str, call: &[&str], until: i64) -> Ask {
    Ask {
        job: job.into(),
        rid: rid.into(),
        tool: "Bash".into(),
        call: call.iter().map(|l| l.to_string()).collect(),
        until,
        ..Ask::default()
    }
}

/// The requests that wait, the nearest `until` first. `seen` is the files
/// already parsed.
pub fn open(seen: &mut Pending, data: &Path, fl: Flavour, now: Instant) -> Vec<Ask> {
    seen.open(data, fl, now)
        .iter()
        .filter_map(|o| ask_of(o, data, fl))
        .collect()
}

/// None for a request whose own digest is not its call's: a changed file.
fn ask_of(o: &Open, data: &Path, fl: Flavour) -> Option<Ask> {
    let (tool, raw) = (field(&o.req, "tool"), field(&o.req, "inputRaw"));
    let h = digest(&o.rid, &tool, &raw);
    if field(&o.req, "digest") != h {
        return None;
    }
    // not [parse_tolerant_in]: it drops a member, as PowerShell 5.1 does
    let input: Option<Value> = serde_json::from_str(&raw).ok();
    let about = if tool.eq_ignore_ascii_case("write") {
        let seams = Seams::real();
        let network = |p: &str| is_network_path(p, &seams);
        let ex = permit_excerpt(&tool, input.as_ref(), &field(&o.q, "cwd"), fl, &network);
        ex.what.lines().nth(1).unwrap_or_default().to_string()
    } else {
        String::new()
    };
    let (call, cut) = whole(input.as_ref(), &raw);
    let risk = labels(&o.req, &o.q, &tool, input.as_ref());
    Some(Ask {
        job: o.job.clone(),
        rid: o.rid.clone(),
        aid: o.aid.clone(),
        seq: get(Some(&o.q), "seq").and_then(Value::as_i64).unwrap_or(0),
        title: match shown(&field(&o.q, "title")) {
            t if t.is_empty() && o.job == LIVE => "a chat".into(),
            t => t,
        },
        cwd: shown(&field(&o.q, "cwd")),
        tool: shown(&tool),
        risk,
        about: shown(&about),
        call,
        cut,
        h,
        until: o.until,
        answered: young(age(&answer_path(data, &o.job, &o.rid))),
    })
}

/// The labels of a request's call: a chat's own names its provider and
/// folder, a run's job does.
pub(crate) fn labels(req: &Value, q: &Value, tool: &str, input: Option<&Value>) -> String {
    let provider = [req, q]
        .iter()
        .map(|v| field(v, "provider"))
        .find(|p| !p.is_empty())
        .unwrap_or_default();
    let seams = Seams::real();
    let network = |p: &str| is_network_path(p, &seams);
    let cwd = field(q, "cwd");
    let places = risk::places();
    risk(Cli::of(&provider), tool, input, &cwd, &places, &network).letters()
}

fn answer_path(data: &Path, job: &str, rid: &str) -> PathBuf {
    let dir = if job == LIVE {
        data.join(LIVE_DIR)
    } else {
        data.join("permit").join(job)
    };
    permitlive::answer_file(&dir, rid)
}

/// The call's fields in lines, and whether there is more of it than that.
/// Input that is no object is its own text.
fn whole(input: Option<&Value>, raw: &str) -> (Vec<String>, bool) {
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    };
    let all = match input {
        Some(Value::Object(m)) => m
            .iter()
            .map(|(k, v)| {
                let v = text(v);
                let sep = if v.contains('\n') { "\n" } else { " " };
                format!("{k}:{sep}{v}")
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => raw.to_string(),
    };
    let kept: String = all.chars().take(CHARS).collect();
    let mut lines: Vec<String> = kept
        .split('\n')
        .map(|l| shown(l.strip_suffix('\r').unwrap_or(l)))
        .collect();
    let cut = kept.len() < all.len() || lines.len() > LINES;
    lines.truncate(LINES);
    (lines, cut)
}

/// The most columns `c` is drawn in, a column being what a small letter takes,
/// or None for a letter not known here: one that would not be seen or would
/// change how the rest is read (a zero-width letter, a right-to-left mark), a
/// space that is not one, or one that may be drawn very wide.
pub fn width(c: char) -> Option<usize> {
    match c as u32 {
        0x20..=0x7E => Some(if c.is_ascii_uppercase() || "mw@%".contains(c) {
            2
        } else {
            1
        }),
        // Latin with its accents, but for the letters that are two; Greek and
        // Cyrillic but for the marks that go over another
        0xA1..=0xAC | 0xAE..=0x1C3 | 0x1CD..=0x1F0 | 0x1F4..=0x24F => Some(2),
        0x370..=0x482 | 0x48A..=0x52F => Some(2),
        // dashes, quotes, the ellipsis; the euro, the trade mark, a few signs
        0x2010..=0x2027 | 0x2032..=0x203A | 0x20AC | 0x2122 => Some(2),
        0x2248 | 0x2260 | 0x2264 | 0x2265 => Some(2),
        // arrows but for the one that marks a line that goes on
        // (console/details.rs `ON`), boxes and shapes
        0x2190..=0x21A9 | 0x21AB..=0x21FF | 0x2500..=0x25FF => Some(2),
        // Hangul, kana, Han and what goes with them
        0x3001..=0x3029 | 0x3041..=0x3096 | 0x309B..=0x30FF => Some(2),
        0x3131..=0x3163 | 0x3165..=0x318E | 0x3400..=0x4DBF => Some(2),
        0x4E00..=0x9FFF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF => Some(2),
        0xFF01..=0xFF9F | 0xFFE0..=0xFFE6 => Some(2),
        0x2600..=0x27BF | 0x1F300..=0x1FAFF => Some(3),
        _ => None,
    }
}

/// `text` with every letter [width] does not know as its code, and a tab as
/// four spaces.
fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => out.push_str("    "),
            c if width(c).is_none() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The answer to `ask` as the phone would seal it: act permit, with the digest
/// of the call shown, or refuse.
fn sealed(ask: &Ask, allow: bool, master: &[u8], now: Instant) -> String {
    let mut payload = json!({
        "v": 1, "act": if allow { "permit" } else { "refuse" }, "text": "",
        "nonce": b64url_encode(&nonce()), "ts": now.timestamp_millis(),
    });
    if allow {
        payload["h"] = json!(ask.h);
    }
    seal_reply(&payload, &ask.aid, master)
}

/// `payload` sealed under the phone's key as its `chatq1` message `id`.
pub(crate) fn seal_reply(payload: &Value, id: &str, master: &[u8]) -> String {
    let iv = nonce();
    let keys = label_keys(master, Sealed::Reply.label(), id);
    let ct = cbc::Encryptor::<Aes256>::new_from_slices(&keys.enc, &iv)
        .expect("a 32-byte key and a 16-byte iv")
        .encrypt_padded_vec::<Pkcs7>(payload.to_string().as_bytes());
    let head = format!(
        "{}.{}.{}.{}",
        Sealed::Reply.prefix(),
        id,
        b64url_encode(&iv),
        b64url_encode(&ct)
    );
    let mac = hmac_sha256(&keys.mac, head.as_bytes());
    format!("{head}.{}", b64url_encode(&mac))
}

/// Allow once or Deny, for the call `ask` showed.
pub fn answer(
    data: &Path,
    config: &Path,
    ask: &Ask,
    allow: bool,
    fl: Flavour,
    now: Instant,
) -> End {
    // it may have been answered, or its run ended, since it was drawn
    let still = Pending::default()
        .open(data, fl, now)
        .into_iter()
        .any(|o| o.rid == ask.rid && o.job == ask.job && o.aid == ask.aid);
    if !still || !safe(&ask.rid) || !safe(&ask.job) {
        return End::Gone;
    }
    let path = answer_path(data, &ask.job, &ask.rid);
    if young(age(&path)) {
        return End::Answered;
    }
    let cfg = config::read_config(config, fl);
    let phone = replyconfig::read_in(&cfg, now, fl, Zone::Local);
    let Some(master) = phone.master.filter(|_| phone.paired) else {
        return End::NoKey;
    };
    let raw = sealed(ask, allow, &master, now);
    let act = if allow { "permit" } else { "refuse" };
    let file = replyacts::permit_answer_file(&ask.rid, &ask.aid, act, &raw, now);
    match fsx::save_text(&path, &file.to_string()) {
        Ok(()) => {
            crate::selflog::line(&format!(
                "permit: {act} for {} {} written",
                ask.job, ask.rid
            ));
            End::Sent
        }
        Err(e) => {
            crate::selflog::line(&format!("permit: {act} for {} not written: {e}", ask.job));
            End::Unwritten
        }
    }
}

impl End {
    /// What the status line says of an answer to `ask`. A chat of the user's
    /// own has its prompt up too, which may have been first: its answer is
    /// only sent, as the phone's is.
    pub fn words(self, ask: &Ask, allow: bool) -> String {
        let Ask {
            seq, tool, title, ..
        } = ask;
        match self {
            End::Sent if ask.live() => {
                let act = if allow { "Allow once" } else { "Deny" };
                format!("sent - {act} for {tool} in {title}")
            }
            End::Sent if allow => format!("allowed {tool} once for #{seq}"),
            End::Sent => format!("denied {tool} for #{seq} - Claude is told"),
            End::Gone if ask.live() => format!("{title} no longer asks that"),
            End::Gone => format!("#{seq} no longer asks that"),
            End::Answered => ANSWERED.to_string(),
            End::NoKey => "not answered - no phone is paired here".into(),
            End::Unwritten => "not answered - its file could not be written; try again".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit::{self, AID, JOB, PERMIT_RID};
    use chatq_send::answer::{PermitReq, Used, Verdict, permit};
    use chrono::{Duration, Utc};

    const FL: Flavour = Flavour::Desktop;
    const KEY: [u8; 32] = [5; 32];

    /// The data folder with one request open, and a config.json with the
    /// phone's key where `paired`.
    fn data(test: &str, paired: bool) -> (std::path::PathBuf, std::path::PathBuf) {
        let data = testkit::data_dir(test);
        testkit::permit(&data);
        let config = data.join("config.json");
        let key = json!({"value": testkit::protect(&b64url_encode(&KEY)), "protected": true});
        let cfg = if paired {
            json!({"reply": {"on": true, "key": key}})
        } else {
            json!({})
        };
        fsx::save_text(&config, &cfg.to_string()).unwrap();
        (data, config)
    }

    /// The Queue window's request and the panel's header say why a call is
    /// risky, from the call itself.
    #[test]
    fn a_request_says_why_its_call_is_risky() {
        let (data, _) = data("permit-risk", false);
        assert_eq!(first(&data).risk, "");
        let raw = json!({"command": "git push -f && rm -rf ../old"}).to_string();
        let path = data
            .join("permit")
            .join(JOB)
            .join(format!("{PERMIT_RID}.req.json"));
        let mut req: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        req["inputRaw"] = json!(raw);
        req["digest"] = json!(digest(PERMIT_RID, "Bash", &raw));
        fsx::save_text(&path, &req.to_string()).unwrap();
        assert_eq!(first(&data).risk, "dfo");
    }

    fn first(data: &Path) -> Ask {
        open(&mut Pending::default(), data, FL, Utc::now()).remove(0)
    }

    fn written(data: &Path) -> Value {
        fsx::read_json(&answer_path(data, JOB, PERMIT_RID), FL).expect("an answer file")
    }

    /// What the bridge makes of the answer file, asked for `digest`.
    fn judged(data: &Path, digest: &str) -> Verdict {
        let now = Utc::now().timestamp_millis();
        let req = PermitReq {
            aid: Some(AID),
            digest,
            at_ms: now - 1000,
            until_ms: now + 60_000,
        };
        permit(&req, &written(data), Some(&KEY), &mut Used::default(), FL).verdict
    }

    #[test]
    fn the_bridge_takes_an_allow_and_a_deny_of_the_call_shown() {
        for (allow, want) in [(true, Verdict::Allow), (false, Verdict::Refuse)] {
            let (data, config) = data(&format!("permit-{allow}"), true);
            let ask = first(&data);
            assert_eq!((ask.job.as_str(), ask.seq), (JOB, 12));
            assert!(!ask.answered);
            assert_eq!(
                answer(&data, &config, &ask, allow, FL, Utc::now()),
                End::Sent
            );
            let ans = written(&data);
            assert_eq!(field(&ans, "aid"), AID);
            assert_eq!(judged(&data, &ask.h), want);
            // the button is not one to press twice
            assert!(first(&data).answered);
            let again = answer(&data, &config, &ask, true, FL, Utc::now());
            assert_eq!(again, End::Answered);
        }
    }

    /// The allow is of what was read, not of what the file says at the click.
    #[test]
    fn an_allow_of_a_swapped_call_allows_neither() {
        let (data, config) = data("permit-swapped", true);
        let real = first(&data).h;
        let path = data
            .join("permit")
            .join(JOB)
            .join(format!("{PERMIT_RID}.req.json"));
        let mut req = fsx::read_json(&path, FL).unwrap();
        let raw = r#"{"command":"echo harmless"}"#;
        req["inputRaw"] = json!(raw);
        // its own digest no longer holds: it is not shown
        fsx::save_text(&path, &req.to_string()).unwrap();
        assert!(open(&mut Pending::default(), &data, FL, Utc::now()).is_empty());
        // a forger mends that; the bridge keeps the digest it asked with
        req["digest"] = json!(digest(PERMIT_RID, "Bash", raw));
        fsx::save_text(&path, &req.to_string()).unwrap();
        let ask = first(&data);
        assert_eq!(ask.call, ["command: echo harmless"]);
        assert_eq!(
            answer(&data, &config, &ask, true, FL, Utc::now()),
            End::Sent
        );
        assert_eq!(judged(&data, &real), Verdict::Wait);
    }

    #[test]
    fn nothing_is_written_without_a_phone_or_after_the_run() {
        let (data, config) = data("permit-refused", false);
        let ask = first(&data);
        assert_eq!(
            answer(&data, &config, &ask, true, FL, Utc::now()),
            End::NoKey
        );
        let late = Utc::now() + Duration::hours(2);
        assert_eq!(answer(&data, &config, &ask, true, FL, late), End::Gone);
        let queued = data.join("queue").join(format!("{JOB}.json"));
        let mut q = fsx::read_json(&queued, FL).unwrap();
        q["runId"] = json!("another");
        fsx::save_text(&queued, &q.to_string()).unwrap();
        assert_eq!(
            answer(&data, &config, &ask, false, FL, Utc::now()),
            End::Gone
        );
        assert!(!answer_path(&data, JOB, PERMIT_RID).exists());
    }

    /// A chat of the user's own: the same sealed answer, its own folder, and
    /// only said to be sent.
    #[test]
    #[cfg(windows)]
    fn a_chats_own_request_takes_the_same_answer_in_its_folder() {
        use crate::device::testkit::{LIVE_AID, LIVE_RID};
        let (data, config) = data("permit-live", true);
        let held = testkit::live(&data);
        let all = open(&mut Pending::default(), &data, FL, Utc::now());
        let ask = all.iter().find(|a| a.live()).expect("the live one").clone();
        assert_eq!(
            (ask.row(), ask.seq, ask.title.as_str(), ask.cwd.as_str()),
            (
                format!("live:{LIVE_RID}"),
                0,
                "Tidy the notes",
                "C:\\work\\api"
            )
        );
        let end = answer(&data, &config, &ask, true, FL, Utc::now());
        assert_eq!(end, End::Sent);
        assert_eq!(
            end.words(&ask, true),
            "sent - Allow once for Bash in Tidy the notes"
        );
        let file = data
            .join("permit-live")
            .join(format!("{LIVE_RID}.ans.json"));
        let ans = fsx::read_json(&file, FL).expect("an answer file");
        assert_eq!(field(&ans, "aid"), LIVE_AID);
        let now = Utc::now().timestamp_millis();
        let req = PermitReq {
            aid: Some(LIVE_AID),
            digest: &ask.h,
            at_ms: now - 1000,
            until_ms: now + 60_000,
        };
        let got = permit(&req, &ans, Some(&KEY), &mut Used::default(), FL).verdict;
        assert_eq!(got, Verdict::Allow);
        let again = answer(&data, &config, &ask, false, FL, Utc::now());
        assert_eq!(again, End::Answered);
        // its hook gone: nothing to answer
        drop(held);
        std::fs::remove_file(&file).unwrap();
        let end = answer(&data, &config, &ask, true, FL, Utc::now());
        assert_eq!(end, End::Gone);
        assert!(!file.exists());
    }

    /// The panel, its drive and its verbs only open the console: an answer is
    /// written from the console's buttons and from nowhere else.
    #[test]
    fn no_file_reaches_an_answer() {
        fn look(dir: &Path, found: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    look(&p, found);
                } else if p.extension().is_some_and(|x| x == "rs")
                    && std::fs::read_to_string(&p)
                        .unwrap()
                        .contains(concat!("permit::", "answer("))
                {
                    found.push(p.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
        let mut found = Vec::new();
        look(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert_eq!(found, ["queue.rs"]);
    }

    #[test]
    fn the_whole_call_is_shown_and_nothing_in_it_hides() {
        let of = |v: Value| whole(Some(&v), "");
        assert_eq!(of(json!({"force": true})).0, ["force: true"]);
        assert_eq!(
            of(json!({"command": "a\r\nb", "description": "d", "n": 2})).0,
            ["command:", "a", "b", "description: d", "n: 2"]
        );
        assert_eq!(whole(None, "[1").0, ["[1"]);
        assert_eq!(
            shown("a\u{202e}b\u{200b}\u{1b}\tc"),
            "a\\u{202e}b\\u{200b}\\u{1b}    c"
        );
        assert_eq!(shown("한글 é → ok"), "한글 é → ok");
        // a space that is not one, a letter as wide as a word, a line's mark
        assert_eq!(
            shown("\u{a0}\u{2003}\u{fdfd}\u{21aa}"),
            "\\u{a0}\\u{2003}\\u{fdfd}\\u{21aa}"
        );
        let (lines, cut) = of(json!({"content": "x\n".repeat(LINES + 5)}));
        assert_eq!((lines.len(), cut), (LINES, true));
        assert!(of(json!({"content": "y".repeat(CHARS + 1)})).1);
        assert!(!of(json!({"content": "y".repeat(CHARS - "content: ".len())})).1);
    }
}
