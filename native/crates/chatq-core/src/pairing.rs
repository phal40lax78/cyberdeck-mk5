//! Pairing a phone, the PC's side of it, with nothing sent: the phone's
//! answer opened and judged, the pairing link, which channels can carry it,
//! and what a start, a confirm, a cancel and a forget change in config.json.
//! The changes to replies.json are [replystate](crate::replystate)'s.
//! Nothing here logs, and no error or `Debug` says anything of a key or a
//! topic, or of what was in a message.
//! Vectors: native/vectors/pair-crypto.json and pair-state.json.

use crate::json::{self, eq_true, fix_lone_surrogates, get, to_ps_string, truthy};
use crate::live::registry::ps_double_text;
use crate::replystate::Candidate;
use crate::time::{Flavour, Instant, Zone, date_of_in};
use crate::uripart::uri_part_units;
use crate::{configfile, gates, permitrun, pushconf, qr, replyconfig, rsa, secret, wire};
use regex::Regex;
use serde_json::{Map, Value};
use std::fmt;
use std::sync::LazyLock;
use zeroize::Zeroizing;

/// .NET's `\D`: anything but a decimal digit.
static NOT_DIGIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\D").expect("a pattern"));

/// The answer to the pairing `pair_id`, opened with its private key
/// `key_json`: the payload, `v` 2. The errors are fixed texts; what follows
/// "could not be read: " is this side's own. An empty `pair_id` is no pairing
/// in progress.
pub fn open_answer(message: &str, key_json: &str, pair_id: &str) -> Result<Value, String> {
    let sealed = wire::pair_sealed(message, Some(pair_id).filter(|s| !s.is_empty()))?;
    let plain = rsa::open(key_json, &sealed)?;
    let json = std::str::from_utf8(&plain)
        .map_err(|_| "could not be read: it is not UTF-8".to_string())?;
    let not_v2 = || "not a version 2 pairing".to_string();
    // ConvertFrom-Json gives $null for no text at all
    if json.trim().is_empty() {
        return Err(not_v2());
    }
    let o: Value = serde_json::from_str(&fix_lone_surrogates(json))
        .map_err(|_| "could not be read: it is not JSON".to_string())?;
    if to_ps_string(get(gates::unroll(Some(&o)), "v")) != "2" {
        return Err(not_v2());
    }
    Ok(o)
}

/// How old, or how far ahead, an answer's time may be, in seconds.
const ANSWER_SLACK_S: f64 = 1200.0;
/// How long a label of a phone may be, in UTF-16 units.
const LABEL_MAX: usize = 40;
/// How much of this PC's name a pairing link carries, in UTF-16 units.
const HOST_MAX: usize = 30;

/// What an opened answer holds. `d`, the phone's key, is a secret.
pub struct Answer {
    /// the key in base64url, as it is kept
    pub d: Zeroizing<String>,
    pub label: String,
    /// as shown: "123 456"
    pub code: String,
}

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answer")
            .field("label", &self.label)
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}

/// `$pl.ts -as [double]`: None where PowerShell gives $null. Only "NaN"
/// converts to a NaN in 5.1; pwsh 7 takes any case, with a sign. The
/// infinities land outside the window whichever way they are spelled.
pub fn ts_double(v: Option<&Value>, fl: Flavour) -> Option<f64> {
    match v {
        None | Some(Value::Null) => Some(0.0),
        Some(Value::Bool(b)) => Some(f64::from(u8::from(*b))),
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => {
            let t = s.trim();
            match t {
                "" => Some(0.0),
                "NaN" => Some(f64::NAN),
                _ if fl == Flavour::Core
                    && t.strip_prefix(['+', '-'])
                        .unwrap_or(t)
                        .eq_ignore_ascii_case("nan") =>
                {
                    Some(f64::NAN)
                }
                "Infinity" | "+Infinity" => Some(f64::INFINITY),
                "-Infinity" => Some(f64::NEG_INFINITY),
                t => ps_double_text(t),
            }
        }
        Some(_) => None,
    }
}

/// `$([int]$x)` inside a text: rounded to even, and nothing at all where the
/// cast fails.
fn int_text(x: f64) -> String {
    let r = x.round_ties_even();
    if r >= f64::from(i32::MIN) && r <= f64::from(i32::MAX) {
        format!("{}", r as i32)
    } else {
        String::new()
    }
}

/// Unicode's format characters (Cf) below U+10000, the ones both editions
/// of PowerShell match: the regex there sees UTF-16 units, so none above.
fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{AD}'
            | '\u{600}'..='\u{605}'
            | '\u{61C}'
            | '\u{6DD}'
            | '\u{70F}'
            | '\u{890}'..='\u{891}'
            | '\u{8E2}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

/// At most `max` UTF-16 units, never between the two halves of an emoji.
fn cut(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        if units > max {
            return &text[..at];
        }
    }
    text
}

/// A label for status lines: no control or format characters (a bidi
/// override would make a stranger's label read as yours), 40 at most.
fn label_of(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_control() && !is_format(*c))
        .collect();
    match cut(clean.trim(), LABEL_MAX) {
        "" => "a phone".to_string(),
        l => l.to_string(),
    }
}

/// What is asked of an opened answer
/// (`payload`, from [open_answer]): a 32-byte key and a time within 20
/// minutes of `now`. The error is what follows "refused - " in the log.
pub fn judge(payload: &Value, now: Instant, fl: Flavour) -> Result<Answer, String> {
    let pl = gates::unroll(Some(payload));
    let d = Zeroizing::new(to_ps_string(get(pl, "d")));
    let key = wire::b64url_decode(&d).map(Zeroizing::new);
    let ts = ts_double(get(pl, "ts"), fl);
    let Some(key) = key.filter(|k| k.len() == 32) else {
        return Err("the key is not 32 bytes".into());
    };
    let Some(ts) = ts else {
        return Err("no time in it".into());
    };
    // a NaN is outside neither bound, as PowerShell compares one
    let age = (now.timestamp_millis() as f64 - ts) / 1000.0;
    if age > ANSWER_SLACK_S {
        return Err(format!("sent {} s ago", int_text(age)));
    }
    if age < -ANSWER_SLACK_S {
        return Err(format!("{} s ahead", int_text(-age)));
    }
    Ok(Answer {
        d: Zeroizing::new(wire::b64url_encode(&key)),
        label: label_of(&to_ps_string(get(pl, "label"))),
        code: wire::pair_code_spaced(&key),
    })
}

/// What a pairing link says.
pub struct Link<'a> {
    pub server: &'a str,
    /// the phone's page talks to this in `server`'s place when there is one
    pub relay: Option<&'a str>,
    /// a secret
    pub topic: &'a str,
    pub page: &'a str,
    pub pair_id: &'a str,
    pub modulus: &'a [u8],
    pub exponent: &'a [u8],
    /// this PC's name
    pub host: &'a str,
    pub join_only: bool,
}

/// The pairing link. It carries the topic: never logged.
pub fn link(l: &Link, fl: Flavour) -> Zeroizing<String> {
    let units = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let mut host = units(l.host);
    host.truncate(HOST_MAX);
    let s = l.relay.filter(|r| !r.is_empty()).unwrap_or(l.server);
    let mut q = vec![
        ("v", units("2")),
        ("m", units("pair")),
        ("s", units(s)),
        ("t", units(l.topic)),
        ("a", units(l.pair_id)),
        ("n", units(&wire::b64url_encode(l.modulus))),
        ("x", units(&wire::b64url_encode(l.exponent))),
        ("h", host),
    ];
    if l.join_only {
        q.push(("j", units("1")));
    }
    let parts: Vec<String> = q
        .iter()
        .map(|(k, v)| format!("{k}={}", uri_part_units(v, fl)))
        .collect();
    Zeroizing::new(format!("{}#{}", l.page, parts.join("&")))
}

/// What a pairing QR code would take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// the link's length in bytes
    pub length: usize,
    /// 0 when no version holds it
    pub version: u8,
    pub cols: usize,
    pub rows: usize,
}

/// The QR code's plan: the real link's length, with
/// stand-ins of the same length for the topic, the pairing's id and the key.
pub fn qr_plan(cfg: &Value, host: &str, now: Instant, fl: Flavour) -> Plan {
    let rc = replyconfig::read(cfg, now, fl);
    let topic = format!("chatq-{}", "a".repeat(24));
    let l = link(
        &Link {
            server: &rc.server,
            relay: rc.relay.as_deref(),
            topic: &topic,
            page: &rc.page,
            pair_id: "aaaaaaaaaa",
            modulus: &[0; 256],
            exponent: &[1, 0, 1],
            host,
            join_only: false,
        },
        fl,
    );
    let length = l.len();
    let version = qr::version(length);
    let size = usize::from(version) * 4 + 17;
    let (cols, rows) = match version {
        0 => (0, 0),
        _ => (2 + size + 8, (size + 8).div_ceil(2)),
    };
    Plan {
        length,
        version,
        cols,
        rows,
    }
}

/// Without Web Push: can a channel carry the
/// pairing link. Web Push cannot here: pairing drops its phones.
pub fn link_channel(cfg: &Value) -> bool {
    let join = get(Some(cfg), "join");
    if truthy(join) && truthy(get(join, "apiKey")) && truthy(get(join, "device")) {
        return true;
    }
    if permitrun::command_links(cfg) {
        return true;
    }
    let ntfy = get(Some(cfg), "ntfy");
    if truthy(ntfy) && truthy(get(ntfy, "topic")) {
        return match get(ntfy, "server") {
            v if truthy(v) => https(&to_ps_string(v)),
            _ => true,
        };
    }
    false
}

/// `-match '^https://'`, which reads the scheme in any case.
fn https(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
}

/// The channels a pairing push's
/// link will go through, before it is sent.
pub fn pair_channels(cfg: &Value) -> Vec<&'static str> {
    let mut via = Vec::new();
    if truthy(get(Some(cfg), "join")) {
        via.push("join");
    }
    let ntfy = get(Some(cfg), "ntfy");
    let server = get(ntfy, "server");
    if truthy(ntfy) && !(truthy(server) && !https(&to_ps_string(server))) {
        via.push("ntfy");
    }
    if permitrun::command_links(cfg) {
        via.push("command");
    }
    via
}

/// `PairTrusted` of the reply config: a pairing is waiting whose alert went
/// through Join alone, and reply.trustJoin is still on.
pub fn trusted(cfg: &Value, now: Instant, fl: Flavour) -> bool {
    trusted_in(cfg, now, fl, Zone::Local)
}

/// [trusted], with a zoneless expiry read in `zone`.
pub fn trusted_in(cfg: &Value, now: Instant, fl: Flavour, zone: Zone) -> bool {
    let pairing = get(replyconfig::reply_block(cfg), "pairing");
    replyconfig::read_in(cfg, now, fl, zone).pair_id.is_some()
        && trust_join(cfg)
        && eq_true(get(pairing, "joinOnly"))
}

/// `TrustJoin`: reply.trustJoin is on.
pub fn trust_join(cfg: &Value) -> bool {
    eq_true(get(replyconfig::reply_block(cfg), "trustJoin"))
}

/// Would the standing start mark replies.json
/// ([ReplyState::start_standing](crate::replystate::ReplyState::start_standing)):
/// replies on, a phone paired and reply.listen always.
pub fn standing_wanted(cfg: &Value) -> bool {
    let rp = gates::unroll(get(Some(cfg), "reply"));
    truthy(rp)
        && eq_true(get(rp, "on"))
        && truthy(get(rp, "topic"))
        && truthy(get(rp, "key"))
        && json::ieq(&to_ps_string(get(rp, "listen")), "always")
}

// The changes to config.json's object, each made inside
// [configfile::change](crate::configfile::change).

/// The name `obj` has for `name`, which is read in any case.
pub(crate) fn key_of(obj: &Map<String, Value>, name: &str) -> Option<String> {
    obj.keys().find(|k| json::ieq(k, name)).cloned()
}

/// A property set in place, else added at the end.
pub(crate) fn set(obj: &mut Map<String, Value>, name: &str, v: Value) {
    let k = key_of(obj, name).unwrap_or_else(|| name.to_string());
    obj.insert(k, v);
}

/// True when there was one to take out.
pub(crate) fn drop_key(obj: &mut Map<String, Value>, name: &str) -> bool {
    key_of(obj, name).is_some_and(|k| obj.shift_remove(&k).is_some())
}

pub(crate) fn object_of<'a>(
    obj: &'a mut Map<String, Value>,
    name: &str,
) -> Option<&'a mut Map<String, Value>> {
    let k = key_of(obj, name)?;
    // a list of one reads as its item ([gates::unroll]), so it is edited so
    let mut v = obj.get_mut(&k)?;
    if matches!(v, Value::Array(a) if a.len() == 1) {
        v = &mut v[0];
    }
    v.as_object_mut()
}

/// The reply block's pairing, when its id is `pair_id` exactly.
fn pairing_of<'a>(
    cfg: &'a mut Map<String, Value>,
    pair_id: &str,
) -> Option<&'a mut Map<String, Value>> {
    let rp = object_of(cfg, "reply")?;
    let pairing = object_of(rp, "pairing")?;
    let id = key_of(pairing, "id").and_then(|k| pairing.get(&k));
    (to_ps_string(id) == pair_id).then_some(pairing)
}

/// A pairing that begins, as it goes into config.json.
pub struct Begin<'a> {
    pub pair_id: &'a str,
    /// the new reply topic; a secret
    pub topic: &'a str,
    /// [rsa::PairKey]'s JSON; a secret
    pub key_json: &'a str,
    /// the stamp it runs out at
    pub until: &'a str,
    /// shown as a QR code
    pub qr: bool,
}

/// A pairing's start in config.json: the old phone
/// gone with its key and its Web Push, a new topic, the pairing, replies on.
pub fn start_edit(cfg: &mut Map<String, Value>, b: &Begin, fl: Flavour) -> Result<(), String> {
    let mut rp = object_of(cfg, "reply").cloned().unwrap_or_default();
    for k in ["key", "phone", "pairedAt", "pairedRelay"] {
        drop_key(&mut rp, k);
    }
    set(&mut rp, "topic", configfile::protect(b.topic)?);
    let relay =
        key_of(&rp, "relay").and_then(|k| replyconfig::relay_url(&to_ps_string(rp.get(&k)), fl));
    let mut pairing = Map::new();
    pairing.insert("id".into(), b.pair_id.into());
    pairing.insert("key".into(), configfile::protect(b.key_json)?);
    pairing.insert("expires".into(), b.until.into());
    pairing.insert("relay".into(), relay.unwrap_or_default().into());
    if b.qr {
        pairing.insert("qr".into(), true.into());
    }
    set(&mut rp, "pairing", Value::Object(pairing));
    set(&mut rp, "on", true.into());
    set(cfg, "reply", Value::Object(rp));
    pushconf::clear_subs(cfg);
    Ok(())
}

/// A confirm's config.json: the phone's
/// key `d` in, the pairing out. False, and nothing changed, when the pairing
/// `pair_id` is not the one waiting any more.
pub fn confirm_edit(
    cfg: &mut Map<String, Value>,
    pair_id: &str,
    d: &str,
    label: &str,
    paired_at: &str,
) -> Result<bool, String> {
    let Some(pairing) = pairing_of(cfg, pair_id) else {
        return Ok(false);
    };
    let relay = key_of(pairing, "relay").map(|k| to_ps_string(pairing.get(&k)));
    let key = configfile::protect(d)?;
    let Some(rp) = object_of(cfg, "reply") else {
        return Ok(false);
    };
    set(rp, "key", key);
    set(rp, "phone", label.into());
    set(rp, "pairedAt", paired_at.into());
    match relay {
        Some(r) => set(rp, "pairedRelay", r.into()),
        None => {
            drop_key(rp, "pairedRelay");
        }
    }
    drop_key(rp, "pairing");
    Ok(true)
}

/// The pairing marked as one whose alert went through Join alone, while it
/// is still `pair_id` and reply.trustJoin still on. True when marked.
pub fn mark_join_only(cfg: &mut Map<String, Value>, pair_id: &str) -> bool {
    let trust =
        object_of(cfg, "reply").and_then(|rp| key_of(rp, "trustJoin").map(|k| eq_true(rp.get(&k))));
    if trust != Some(true) {
        return false;
    }
    let Some(pairing) = pairing_of(cfg, pair_id) else {
        return false;
    };
    set(pairing, "joinOnly", true.into());
    true
}

/// The mark taken off again: the pairing goes back to the code. True when
/// there was one.
pub fn unmark_join_only(cfg: &mut Map<String, Value>, pair_id: &str) -> bool {
    pairing_of(cfg, pair_id).is_some_and(|p| drop_key(p, "joinOnly"))
}

/// The pairing `pair_id` taken out: its alert was not sent. True when it
/// was there.
pub fn remove_pairing(cfg: &mut Map<String, Value>, pair_id: &str) -> bool {
    pairing_of(cfg, pair_id).is_some()
        && object_of(cfg, "reply").is_some_and(|rp| drop_key(rp, "pairing"))
}

/// What [cancel_edit] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled {
    /// a pairing was waiting
    pub was: bool,
    /// a phone is paired: the reply window stays
    pub paired: bool,
    /// config.json is to be saved
    pub changed: bool,
}

/// A pairing stopped, in config.json.
pub fn cancel_edit(cfg: &mut Map<String, Value>, now: Instant, fl: Flavour) -> Cancelled {
    let mut out = Cancelled {
        was: false,
        paired: false,
        changed: false,
    };
    let Some(rp) = object_of(cfg, "reply") else {
        return out;
    };
    out.paired = key_of(rp, "key").is_some();
    let Some(k) = key_of(rp, "pairing") else {
        return out;
    };
    let pairing = gates::unroll(rp.get(&k));
    out.was = truthy(get(pairing, "id"))
        && date_of_in(get(pairing, "expires"), fl, Zone::Local).is_some_and(|x| x > now);
    rp.shift_remove(&k);
    out.changed = true;
    out
}

/// What [forget_edit] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forgot {
    /// a phone was paired
    pub was: bool,
    /// config.json is to be saved
    pub changed: bool,
}

/// The paired phone removed, in config.json.
pub fn forget_edit(cfg: &mut Map<String, Value>) -> Forgot {
    let mut out = Forgot {
        was: false,
        changed: false,
    };
    let Some(rp) = object_of(cfg, "reply") else {
        return out;
    };
    out.was = key_of(rp, "key").is_some();
    for k in ["key", "phone", "pairedAt", "pairedRelay", "pairing"] {
        out.changed |= drop_key(rp, k);
    }
    out.changed |= pushconf::clear_subs(cfg);
    out
}

/// Why a confirm is refused: its code and words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    pub error: String,
}

fn refused(code: &'static str, error: impl Into<String>) -> Refused {
    Refused {
        code,
        error: error.into(),
    }
}

/// The digits of a code as typed: spaces and the like are ignored.
pub fn code_digits(code: &str) -> String {
    NOT_DIGIT.replace_all(code, "").into_owned()
}

/// What a confirm asks first: an id, or
/// six digits, and a pairing still waiting. Returns that pairing's id.
pub fn confirmable(
    cfg: &Value,
    code: &str,
    id: Option<&str>,
    now: Instant,
    fl: Flavour,
) -> Result<String, Refused> {
    if id.is_none_or(str::is_empty) && code_digits(code).chars().count() != 6 {
        return Err(refused(
            "bad-code",
            "the code is six digits, as the phone shows it",
        ));
    }
    replyconfig::read(cfg, now, fl).pair_id.ok_or_else(|| {
        refused(
            "no-pairing",
            "no pairing is waiting - chatnotify -Pair starts one",
        )
    })
}

/// The one answer of `mine` (the pairing's, [candidates_of]) that `id` or
/// `code` names, with its key opened.
///
/// [candidates_of]: crate::replystate::ReplyState::candidates_of
pub fn select<'a>(
    mine: &[&'a Candidate],
    code: &str,
    id: Option<&str>,
) -> Result<(&'a Candidate, Zeroizing<String>), Refused> {
    let id = id.filter(|s| !s.is_empty());
    let digits = code_digits(code);
    let hits: Vec<&'a Candidate> = mine
        .iter()
        .copied()
        .filter(|c| match id {
            Some(id) => c.id == id,
            None => code_digits(&c.code) == digits,
        })
        .collect();
    let c = match hits[..] {
        [c] => c,
        [] => {
            let what = match id {
                Some(id) => format!("no answer {id}"),
                None => {
                    // by characters: a digit of another script is not one byte
                    let at = digits.char_indices().nth(3);
                    let (a, b) = digits.split_at(at.map_or(digits.len(), |(i, _)| i));
                    format!("no answer with the code {a} {b}")
                }
            };
            let waiting = match mine.len() {
                0 => "none has come in yet".to_string(),
                n => format!("{n} waiting, none with it"),
            };
            return Err(refused(
                "no-answer",
                format!("{what} to this pairing - {waiting}"),
            ));
        }
        // one of them is not the phone in your hand, and which cannot be
        // told - so neither
        _ => {
            return Err(refused(
                "same-code",
                format!(
                    "{} answers have that code - pair again (chatnotify -Pair)",
                    hits.len()
                ),
            ));
        }
    };
    let d = secret::unprotect(Some(&c.d))
        .filter(|d| wire::b64url_decode(d).is_some_and(|k| k.len() == 32))
        .ok_or_else(|| {
            refused(
                "key-unreadable",
                "that answer's key cannot be read here - pair again",
            )
        })?;
    Ok((c, d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;
    use serde_json::json;

    const FL: [Flavour; 2] = [Flavour::Desktop, Flavour::Core];

    fn now() -> Instant {
        crate::time::parse_stamp("2026-10-15T09:00:00.0000000Z", Flavour::Desktop).unwrap()
    }

    fn payload(offset_ms: i64) -> Value {
        let d = wire::b64url_encode(&[7; 32]);
        json!({"v": "2", "d": d, "ts": now().timestamp_millis() + offset_ms})
    }

    #[test]
    fn an_answer_is_taken_to_twenty_minutes_either_way_and_no_further() {
        for fl in FL {
            for ok in [-1_200_000, 0, 1_200_000] {
                assert!(judge(&payload(ok), now(), fl).is_ok(), "{ok}");
            }
            let why = |ms| judge(&payload(ms), now(), fl).unwrap_err();
            assert_eq!(why(-1_200_001), "sent 1200 s ago");
            assert_eq!(why(-1_201_500), "sent 1202 s ago");
            assert_eq!(why(1_200_001), "1200 s ahead");
        }
    }

    #[test]
    fn a_pairing_is_waiting_until_the_instant_it_runs_out() {
        let cfg = json!({"reply": {"trustJoin": true, "pairing": {
            "id": "abcdefghij", "expires": "2026-10-15T09:00:00.0000000Z", "joinOnly": true}}});
        let before = now() - TimeDelta::milliseconds(1);
        for fl in FL {
            assert!(trusted(&cfg, before, fl));
            assert!(confirmable(&cfg, "000000", None, before, fl).is_ok());
            assert!(!trusted(&cfg, now(), fl));
            let r = confirmable(&cfg, "000000", None, now(), fl).unwrap_err();
            assert_eq!(r.code, "no-pairing");
            let mut m = cfg.as_object().unwrap().clone();
            assert!(!cancel_edit(&mut m, now(), fl).was);
            let mut m = cfg.as_object().unwrap().clone();
            assert!(cancel_edit(&mut m, before, fl).was);
        }
    }

    #[test]
    fn six_digits_of_another_script_are_refused_not_cut_apart() {
        // Arabic-Indic, two bytes each: byte 3 is inside the second one
        let code = "\u{661}\u{662}\u{663}\u{664}\u{665}\u{666}";
        let cfg = json!({"reply": {"pairing": {
            "id": "abcdefghij", "expires": "2999-01-01T00:00:00.0000000Z"}}});
        assert!(confirmable(&cfg, code, None, now(), Flavour::Desktop).is_ok());
        let r = select(&[], code, None).unwrap_err();
        assert_eq!(r.code, "no-answer");
        assert!(
            r.error
                .contains("\u{661}\u{662}\u{663} \u{664}\u{665}\u{666}"),
            "{}",
            r.error
        );
    }

    #[test]
    fn a_reply_block_that_is_a_list_of_one_is_edited_as_it_is_read() {
        let cfg = json!({"reply": [{"key": "k", "pairing": [{
            "id": "abcdefghij", "expires": "2999-01-01T00:00:00.0000000Z"}]}]});
        let mut m = cfg.as_object().unwrap().clone();
        let c = cancel_edit(&mut m, now(), Flavour::Desktop);
        assert!(c.was && c.paired && c.changed, "{c:?}");
        assert!(m["reply"][0].get("pairing").is_none());
        let mut m = cfg.as_object().unwrap().clone();
        let f = forget_edit(&mut m);
        assert!(f.was && f.changed, "{f:?}");
        assert!(m["reply"][0].get("key").is_none());
    }

    #[test]
    fn an_answers_debug_and_a_candidates_show_no_key() {
        let a = judge(&payload(0), now(), Flavour::Desktop).unwrap();
        let c = Candidate {
            id: "abcdef".into(),
            pid: "abcdefghij".into(),
            d: json!({"value": a.d.as_str(), "protected": false}),
            label: a.label.clone(),
            code: a.code.clone(),
            at: None,
            expires: None,
        };
        for shown in [format!("{a:?}"), format!("{c:?}")] {
            assert!(!shown.contains(a.d.as_str()), "{shown}");
        }
    }

    /// tests/fixtures/pair-vector.json is sealed by Node's RSA-OAEP-SHA256:
    /// its payload comes out as written, also with the key's numbers stripped
    /// of their leading zero bytes.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_node_made_pairing_opens_byte_for_byte_with_short_key_numbers_too() {
        use base64::Engine;
        use base64::engine::general_purpose::STANDARD;
        let fx: Value =
            serde_json::from_str(include_str!("../../../../tests/fixtures/pair-vector.json"))
                .unwrap();
        let mut key = fx["private"].clone();
        let (message, pid) = (fx["message"].as_str().unwrap(), fx["pid"].as_str().unwrap());
        let want: Value = serde_json::from_str(fx["payload"].as_str().unwrap()).unwrap();
        let open = |key: &Value| open_answer(message, &key.to_string(), pid).expect("it opens");
        assert_eq!(open(&key), want);
        for (_, v) in key.as_object_mut().unwrap() {
            let bytes = STANDARD.decode(v.as_str().unwrap()).unwrap();
            let zeros = bytes.iter().take_while(|b| **b == 0).count();
            let lean = &bytes[zeros.min(bytes.len() - 1)..];
            *v = STANDARD.encode(lean).into();
        }
        assert_eq!(open(&key), want);
        // and longer than their length: the zeros in front go again
        for (_, v) in key.as_object_mut().unwrap() {
            let mut long = vec![0u8, 0];
            long.extend(STANDARD.decode(v.as_str().unwrap()).unwrap());
            *v = STANDARD.encode(long).into();
        }
        assert_eq!(open(&key), want);
    }
}
