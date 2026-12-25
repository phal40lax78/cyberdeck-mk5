//! The phone's answers as the PC takes them (native/SPEC.md 5.5.1, 5.5.2): the
//! ask hook's [Test-ChatqAskAnswer](src/ask.ps1) and the permit bridge's
//! [Test-ChatqPermitAnswer](src/permit.ps1), each over a sealed message
//! opened with one key: the phone's as it is now, or the desk device's where
//! [key_for] chose it. chatq-core checks the MAC
//! ([open_sealed]); the AES is here, since core stays free of it. Vectors:
//! native/vectors/ask-answer.json and permit-answer.json.
//!
//! The payload version goes with the prefix: a `chatq1` payload needs `v` 1
//! or 2 ([Unprotect-ChatqReplyMessage](src/phone.ps1)), a `chatq3c` payload
//! `v` 3 ([Unprotect-ChatqComposeMessage](src/phone-down.ps1)), compared as
//! text. A payload that does not read (not UTF-8, not JSON) says so with this
//! side's words: PowerShell's are .NET's exception text, which no vector pins.

use crate::seal::aes_decrypt;
use chatq_core::askhook::answers::{convert, other_text};
use chatq_core::askhook::questions::Question;
use chatq_core::json::{fix_lone_surrogates, get, ieq, to_ps_string, truthy};
use chatq_core::live::registry::ps_double_text;
use chatq_core::time::Flavour;
use chatq_core::wire::{Sealed, b64url_decode, label_keys, open_sealed, prefix_matches};
use serde_json::Value;

/// A minute's slack each side of the request's window, in milliseconds.
const SLACK_MS: i64 = 60_000;

/// What the hook remembers of the answers it took: the nonces (and, for the
/// bridge, the alerts) used before. PowerShell keeps them in `@{}`, whose keys
/// compare case-blind.
#[derive(Clone, Debug, Default)]
pub struct Used {
    pub nonces: Vec<String>,
    pub aids: Vec<String>,
}

fn has(list: &[String], key: &str) -> bool {
    list.iter().any(|k| ieq(k, key))
}

/// The prefix says which kind a sealed message is.
fn kind_of(raw: &str) -> Sealed {
    if raw.starts_with("chatq3c.") {
        Sealed::Compose
    } else {
        Sealed::Reply
    }
}

/// The key [ask] or [permit] is then run under: the device's when the seal of
/// `ans` holds under it and not under the phone's, else the phone's, so an
/// answer sealed under neither is judged as it was without a device.
pub fn key_for<'a>(
    ans: &Value,
    phone: Option<&'a [u8]>,
    device: Option<&'a [u8]>,
    fl: Flavour,
) -> Option<&'a [u8]> {
    let raw = field(ans, "raw");
    let holds = |key| open_sealed(&raw, key, kind_of(&raw), fl).is_ok();
    if !holds(phone) && holds(device) {
        device
    } else {
        phone
    }
}

/// A sealed message opened and its payload read: the id it was sealed under
/// and the payload, or `(stage, error)` as [Open-ChatqSealed](src/phone-down.ps1)
/// and the unprotect functions say how far it got.
fn unprotect(
    message: &str,
    master: Option<&[u8]>,
    kind: Sealed,
    fl: Flavour,
) -> Result<(String, Value), (&'static str, String)> {
    let id = open_sealed(message, master, kind, fl).map_err(|r| (r.stage, r.error.to_string()))?;
    let unread = |e: String| ("decrypt", format!("could not be read: {e}"));
    let master = master.expect("a key that opened the MAC");
    let parts: Vec<&str> = message.trim().split('.').collect();
    let (Some(iv), Some(ct)) = (b64url_decode(parts[2]), b64url_decode(parts[3])) else {
        return Err(("decrypt", "could not be read: bad encoding".into()));
    };
    let iv = <[u8; 16]>::try_from(iv).map_err(|_| unread("bad iv".into()))?;
    let keys = label_keys(master, kind.label(), &id);
    let plain = aes_decrypt(&keys.enc, &iv, &ct).map_err(unread)?;
    let json = String::from_utf8(plain).map_err(|e| unread(e.to_string()))?;
    let o: Value =
        serde_json::from_str(&fix_lone_surrogates(&json)).map_err(|e| unread(e.to_string()))?;
    let v = to_ps_string(get(Some(&o), "v"));
    let ok = match kind {
        Sealed::Reply => (v == "1" || v == "2") && truthy(get(Some(&o), "act")),
        Sealed::Compose => v == "3" && truthy(get(Some(&o), "act")),
    };
    if !ok {
        return Err((
            "decrypt",
            match kind {
                Sealed::Reply => "not a chatq reply payload".into(),
                Sealed::Compose => "not a version 3 payload".into(),
            },
        ));
    }
    Ok((id, o))
}

/// Why [open_reply] did not open a message: what
/// [Unprotect-ChatqReplyMessage](src/phone.ps1) answers. It holds no key and
/// no plaintext.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenFail {
    /// the alert it was sealed for, once the message got as far as its MAC
    pub aid: Option<String>,
    /// format, mac or decrypt
    pub stage: &'static str,
    pub error: String,
}

/// [Unprotect-ChatqReplyMessage](src/phone.ps1): a `chatq1` message opened
/// with the phone's key: the alert id and the payload.
pub fn open_reply(
    message: &str,
    master: Option<&[u8]>,
    fl: Flavour,
) -> Result<(String, Value), OpenFail> {
    unprotect(message, master, Sealed::Reply, fl).map_err(|(stage, error)| OpenFail {
        aid: match open_sealed(message, master, Sealed::Reply, fl) {
            Ok(id) => Some(id),
            Err(r) => r.id,
        },
        stage,
        error,
    })
}

/// `[string]$x` of the field, as the answer file holds it.
fn field(v: &Value, name: &str) -> String {
    to_ps_string(get(Some(v), name))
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

/// `$null -eq $ts -or $ts -lt $lo -or $ts -gt $hi`, over the request's
/// window: a NaN is outside neither bound, as in PowerShell.
fn outside(pl: &Value, at_ms: i64, until_ms: i64, fl: Flavour) -> bool {
    let lo = (at_ms - SLACK_MS) as f64;
    let hi = (until_ms + SLACK_MS) as f64;
    match ts_double(get(Some(pl), "ts"), fl) {
        None => true,
        Some(ts) => ts < lo || ts > hi,
    }
}

/// The hook's own record of its request: never the request file, which
/// anything can write.
pub struct AskReq<'a> {
    pub rid: &'a str,
    pub digest: &'a str,
    /// the request's `at` and `until`, in Unix milliseconds
    pub at_ms: i64,
    pub until_ms: i64,
    pub questions: &'a [Question],
}

/// [Test-ChatqAskAnswer](src/ask.ps1)'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct AskVerdict {
    pub ok: bool,
    /// the answers in order, question text first, when `ok`
    pub answers: Vec<(String, String)>,
    pub why: Option<String>,
}

/// [Test-ChatqAskAnswer](src/ask.ps1): `ans` is `<rid>.ans.json` as read.
/// Believed only when it verifies: act answer, this request's own rid and
/// digest, a time between the ask and the deadline (a minute's slack each
/// side), a nonce not taken before, and an answer to every question. A
/// `chatq3c` message is taken as well as a `chatq1`.
pub fn ask(
    req: &AskReq,
    ans: &Value,
    master: Option<&[u8]>,
    used: &mut Used,
    fl: Flavour,
) -> AskVerdict {
    let no = |why: String| AskVerdict {
        ok: false,
        answers: Vec::new(),
        why: Some(why),
    };
    let raw = field(ans, "raw");
    let pl = match unprotect(&raw, master, kind_of(&raw), fl) {
        Ok((_, pl)) => pl,
        Err((stage, error)) => return no(format!("not sealed by the phone ({stage}: {error})")),
    };
    let act = field(&pl, "act");
    if !ieq(&act, "answer") {
        return no(format!("act {act}"));
    }
    if !prefix_matches(&field(&pl, "rid"), req.rid, fl) {
        return no("another question's answer".into());
    }
    if !prefix_matches(&field(&pl, "qh"), req.digest, fl) {
        return no("the question changed after it was shown".into());
    }
    if outside(&pl, req.at_ms, req.until_ms, fl) {
        return no("sent outside the question's time".into());
    }
    let nonce = field(&pl, "nonce");
    if nonce.is_empty() || has(&used.nonces, &nonce) {
        return no("a nonce used before".into());
    }
    used.nonces.push(nonce);
    match convert(req.questions, get(Some(&pl), "a"), get(Some(&pl), "o")) {
        Ok(answers) => AskVerdict {
            ok: true,
            answers,
            why: None,
        },
        Err(why) => no(why),
    }
}

/// The bridge's own record of a request.
pub struct PermitReq<'a> {
    /// the alert the watcher sent the request under, once it did
    pub aid: Option<&'a str>,
    pub digest: &'a str,
    pub at_ms: i64,
    pub until_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// nothing taken: the deadline decides
    Wait,
    Allow,
    Refuse,
    /// a refuse that did not verify: it still refuses, with no note
    RefuseUnverified,
}

impl Verdict {
    /// `$r.Verdict`, as the bridge's code spells it.
    pub fn text(self) -> &'static str {
        match self {
            Verdict::Wait => "wait",
            Verdict::Allow => "allow",
            Verdict::Refuse => "refuse",
            Verdict::RefuseUnverified => "refuse-unverified",
        }
    }
}

/// [Test-ChatqPermitAnswer](src/permit.ps1)'s answer.
#[derive(Clone, Debug, PartialEq)]
pub struct PermitVerdict {
    pub verdict: Verdict,
    pub note: Option<String>,
    pub why: Option<String>,
}

/// [Test-ChatqPermitAnswer](src/permit.ps1): the message the phone posted, as
/// the watcher wrote it (`ans`: `raw` and the claimed `act`). allow and
/// refuse only when it verifies: a `chatq1` message, act permit or refuse,
/// the aid the watcher sent the request under, this request's digest for a
/// permit, a time within the window and a nonce and aid not taken before. A
/// refuse that does not verify still refuses, with no note: a forged file can
/// only ever deny. The aid is the opened message's own.
pub fn permit(
    req: &PermitReq,
    ans: &Value,
    master: Option<&[u8]>,
    used: &mut Used,
    fl: Flavour,
) -> PermitVerdict {
    let mut claims = ieq(&field(ans, "act"), "refuse");
    let fail = |why: &str, claims: bool| PermitVerdict {
        verdict: if claims {
            Verdict::RefuseUnverified
        } else {
            Verdict::Wait
        },
        note: None,
        why: Some(why.to_string()),
    };
    let (aid, pl) = match unprotect(&field(ans, "raw"), master, Sealed::Reply, fl) {
        Ok(r) => r,
        Err((stage, error)) => {
            return fail(
                &format!("not sealed by the phone ({stage}: {error})"),
                claims,
            );
        }
    };
    let act = field(&pl, "act");
    let is_permit = ieq(&act, "permit");
    if !is_permit && !ieq(&act, "refuse") {
        return fail(&format!("act {act}"), claims);
    }
    claims = !is_permit;
    if !req
        .aid
        .is_some_and(|a| !a.is_empty() && prefix_matches(&aid, a, fl))
    {
        return fail("another alert's answer", claims);
    }
    if is_permit && !prefix_matches(&field(&pl, "h"), req.digest, fl) {
        return fail("another request's digest", claims);
    }
    if outside(&pl, req.at_ms, req.until_ms, fl) {
        return fail("sent outside the request's time", claims);
    }
    let nonce = field(&pl, "nonce");
    if nonce.is_empty() || has(&used.nonces, &nonce) {
        return fail("a nonce used before", claims);
    }
    if has(&used.aids, &aid) {
        return fail("an alert answered before", claims);
    }
    used.nonces.push(nonce);
    used.aids.push(aid);
    if is_permit {
        return PermitVerdict {
            verdict: Verdict::Allow,
            note: None,
            why: None,
        };
    }
    let note = other_text(get(Some(&pl), "text"));
    PermitVerdict {
        verdict: Verdict::Refuse,
        note: (!note.is_empty()).then_some(note),
        why: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seal::seal;
    use chatq_core::wire::b64url_encode;
    use serde_json::json;

    const D: [u8; 32] = [3; 32];
    const IV: [u8; 16] = [9; 16];
    const AID: &str = "abcdefghij";

    fn sealed(prefix: &str, label: &str, payload: &str) -> String {
        let keys = label_keys(&D, label, AID);
        seal(&keys, prefix, AID, payload.as_bytes(), &IV)
    }

    fn reply(payload: &str) -> Value {
        json!({"act": "refuse", "raw": sealed("chatq1", "chatq-alert:", payload)})
    }

    fn preq() -> PermitReq<'static> {
        PermitReq {
            aid: Some(AID),
            digest: "dig",
            at_ms: 1_000_000,
            until_ms: 2_000_000,
        }
    }

    const REFUSE: &str =
        r#"{"v":1,"act":"refuse","text":"no \u200b thanks","nonce":"n1","ts":1500000}"#;

    #[test]
    fn a_verified_refuse_carries_its_cleaned_note() {
        let mut used = Used::default();
        let v = permit(
            &preq(),
            &reply(REFUSE),
            Some(&D),
            &mut used,
            Flavour::Desktop,
        );
        assert_eq!(v.verdict, Verdict::Refuse);
        assert_eq!(v.note.as_deref(), Some("no   thanks"));
        assert_eq!(used.nonces, ["n1"]);
        assert_eq!(used.aids, [AID]);
        // the same answer again: the nonce is used
        let v = permit(
            &preq(),
            &reply(REFUSE),
            Some(&D),
            &mut used,
            Flavour::Desktop,
        );
        assert_eq!(v.verdict, Verdict::RefuseUnverified);
        assert_eq!(v.why.as_deref(), Some("a nonce used before"));
    }

    #[test]
    fn a_bad_mac_still_refuses_only_when_it_claimed_a_refuse() {
        let mut ans = reply(REFUSE);
        let raw = ans["raw"].as_str().unwrap().to_string();
        let cut = raw.len() - 2;
        ans["raw"] = json!(format!("{}AA", &raw[..cut]));
        let v = permit(
            &preq(),
            &ans,
            Some(&D),
            &mut Used::default(),
            Flavour::Desktop,
        );
        assert_eq!(v.verdict, Verdict::RefuseUnverified);
        assert_eq!(
            v.why.as_deref(),
            Some("not sealed by the phone (mac: the MAC does not match)")
        );
        ans["act"] = json!("permit");
        let v = permit(
            &preq(),
            &ans,
            Some(&D),
            &mut Used::default(),
            Flavour::Desktop,
        );
        assert_eq!(v.verdict, Verdict::Wait);
    }

    #[test]
    fn a_chatq3c_is_no_permit_answer() {
        let payload = r#"{"v":3,"act":"refuse","nonce":"n1","ts":1500000}"#;
        let ans = json!({"act": "refuse", "raw": sealed("chatq3c", "chatq-phone:", payload)});
        let v = permit(
            &preq(),
            &ans,
            Some(&D),
            &mut Used::default(),
            Flavour::Desktop,
        );
        assert_eq!(v.verdict, Verdict::RefuseUnverified);
        assert_eq!(
            v.why.as_deref(),
            Some("not sealed by the phone (format: not a chatq reply)")
        );
    }

    #[test]
    fn the_payload_version_goes_with_the_prefix() {
        let v3 = r#"{"v":3,"act":"refuse","nonce":"n1","ts":1500000}"#;
        let (_, e) = unprotect(
            &sealed("chatq1", "chatq-alert:", v3),
            Some(&D),
            Sealed::Reply,
            Flavour::Desktop,
        )
        .unwrap_err();
        assert_eq!(e, "not a chatq reply payload");
        let v1 = r#"{"v":1,"act":"answer"}"#;
        let (_, e) = unprotect(
            &sealed("chatq3c", "chatq-phone:", v1),
            Some(&D),
            Sealed::Compose,
            Flavour::Desktop,
        )
        .unwrap_err();
        assert_eq!(e, "not a version 3 payload");
        assert!(
            unprotect(
                &sealed("chatq1", "chatq-alert:", r#"{"v":"2","act":"x"}"#),
                Some(&D),
                Sealed::Reply,
                Flavour::Desktop
            )
            .is_ok()
        );
    }

    #[test]
    fn a_ts_that_is_not_a_number_is_outside_and_a_nan_is_not() {
        let pl = |ts: Value| json!({ "ts": ts });
        let d = Flavour::Desktop;
        assert!(outside(&pl(json!("abc")), 0, 0, d));
        assert!(outside(&pl(json!([1])), 0, 0, d));
        assert!(outside(&pl(Value::Null), 100_000, 100_000, d));
        assert!(!outside(&pl(json!("NaN")), 0, 0, d));
        assert!(!outside(&pl(json!(" 5 ")), 0, 0, d));
        assert!(outside(&pl(json!(60_001)), 0, 0, d));
        assert!(!outside(&pl(json!(60_000)), 0, 0, d));
    }

    #[test]
    fn pwsh_7_reads_a_nan_in_any_case_and_5_1_only_as_spelled() {
        let pl = |ts: &str| json!({ "ts": ts });
        for s in ["nan", "NAN", "+NaN", "-NaN", " nan "] {
            assert!(!outside(&pl(s), 0, 0, Flavour::Core), "{s}");
            assert!(outside(&pl(s), 0, 0, Flavour::Desktop), "{s}");
        }
        assert!(outside(&pl("++nan"), 0, 0, Flavour::Core));
    }

    #[test]
    fn the_nonce_set_is_case_blind_like_a_hashtable() {
        let used = ["AbC".to_string()];
        assert!(has(&used, "abc"));
        assert!(!has(&used, "abd"));
    }

    #[test]
    fn an_iv_is_b64url() {
        // the sealed message's second part is what the MAC covers
        let m = sealed("chatq1", "chatq-alert:", "{}");
        assert_eq!(m.split('.').nth(2), Some(b64url_encode(&IV).as_str()));
    }
}
