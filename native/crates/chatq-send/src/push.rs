//! Web Push, the alert channel to the phone's browser (native/SPEC.md 2.13):
//! RFC 8291's encryption (aes128gcm, one record), RFC 8292's VAPID header,
//! the POST to the push service through the [Transport], and the phone's
//! `push` acts (key, sub, off). The block in config.json and which endpoints
//! are taken are [chatq_core::pushconf]'s.
//!
//! Nothing here logs an endpoint, a key or a payload: a line names the host.

use crate::alert::Sender;
use crate::down;
use crate::transport::{Method, Request, Transport, with_retries};
use aes_gcm::aead::Aead;
use aes_gcm::{Aes128Gcm, KeyInit};
use chatq_core::config::read_config;
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::paths::Paths;
use chatq_core::pushconf::{self, Sub};
use chatq_core::replyconfig::DEFAULT_PAGE;
use chatq_core::replystate::DownKind;
use chatq_core::time::{Flavour, Instant};
use chatq_core::wire::{b64url_decode, b64url_encode};
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::{PublicKey, SecretKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;
use zeroize::Zeroizing;

/// The most a push's plaintext may be, in bytes.
pub const MAX_PLAINTEXT: usize = 3000;
/// The one record's size, as the header says it.
const RECORD: u32 = 4096;
/// The VAPID token's life: 12 hours, under RFC 8292's 24.
const TOKEN_SECONDS: i64 = 12 * 3600;
/// A permission request waits minutes, so its push is not kept a day.
const TTL_PERMIT: u32 = 3600;
const TTL: u32 = 86400;
/// The push that says a phone is now sent to.
const TEST_TAG: &str = "chatq-push-test";

/// An alert as the phone shows it.
pub struct Note<'a> {
    pub title: &'a str,
    pub text: &'a str,
    /// the reply link, or empty
    pub url: &'a str,
    /// what a later push replaces, or empty
    pub tag: &'a str,
    pub event: &'a str,
    pub quiet: bool,
    pub loud: bool,
}

/// What a send needs of the world.
pub struct Cx<'a> {
    pub paths: &'a Paths,
    pub fl: Flavour,
    pub transport: &'a dyn Transport,
    pub now: Instant,
    pub random: &'a dyn Fn(&mut [u8]),
    pub sleep: &'a dyn Fn(Duration),
    pub log: &'a dyn Fn(&str),
}

/// `text` cut at a character so that `make` of it is at most
/// [MAX_PLAINTEXT] bytes: the cut, and whether even nothing fits.
fn fit(text: &str, make: impl Fn(&str) -> String) -> (String, bool) {
    let whole = make(text);
    if whole.len() <= MAX_PLAINTEXT {
        return (whole, true);
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    // the longest start that fits with its ellipsis
    let cut = |n: usize| make(&format!("{}\u{2026}", &text[..ends[n]]));
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if cut(mid).len() <= MAX_PLAINTEXT {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    match lo.checked_sub(1) {
        Some(n) => (cut(n), true),
        None => (make(""), false),
    }
}

/// `{v:1, kind:'alert', ...}`: the text is cut first, then the title; a link
/// too long to go with them is left out.
pub fn alert_payload(n: &Note) -> String {
    let make = |title: &str, text: &str, url: &str| {
        json!({"v": 1, "kind": "alert", "title": title, "text": text, "url": url,
            "tag": n.tag, "event": n.event, "quiet": n.quiet})
        .to_string()
    };
    let (body, ok) = fit(n.text, |t| make(n.title, t, n.url));
    if ok {
        return body;
    }
    let url = if make("", "", n.url).len() <= MAX_PLAINTEXT {
        n.url
    } else {
        ""
    };
    let (body, ok) = fit(n.title, |t| make(t, "", url));
    if ok { body } else { make("", "", "") }
}

/// `{v:1, kind:'settled', tag, text}`
pub fn settled_payload(tag: &str, text: &str) -> String {
    fit(text, |t| {
        json!({"v": 1, "kind": "settled", "tag": tag, "text": t}).to_string()
    })
    .0
}

/// The tag a later push of the same thing replaces: the caller's own, else
/// Join's notification id for the chat ([join_url](crate::join::join_url)),
/// else the alert's id, as the worker's renotify needs one.
pub fn tag_of(cfg: &Value, tag: Option<&str>, job: Option<&Value>, aid: Option<&str>) -> String {
    if let Some(t) = tag.filter(|t| !t.is_empty()) {
        return t.to_string();
    }
    let per_chat = get(get(Some(cfg), "join"), "perChat") != Some(&Value::Bool(false));
    let sid = to_ps_string(get(job, "sessionId"));
    if per_chat && !sid.is_empty() {
        return format!("chatq-{}", sid.chars().take(12).collect::<String>());
    }
    aid.map_or(String::new(), |a| format!("chatq-{a}"))
}

fn expand<const N: usize>(salt: &[u8], ikm: &[u8], info: &[u8]) -> Zeroizing<[u8; N]> {
    let mut out = Zeroizing::new([0u8; N]);
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand(info, &mut out[..])
        .expect("N is far under HKDF's limit");
    out
}

/// A key's public point, 65 bytes uncompressed.
fn point(key: &SecretKey) -> Vec<u8> {
    key.public_key().to_sec1_point(false).as_bytes().to_vec()
}

/// RFC 8291: `plain` for the browser whose public key is `ua_public` (65
/// bytes, uncompressed) and secret `auth`, under this message's own key
/// pair and `salt`: the whole `aes128gcm` body, header and one record.
fn encrypt(
    plain: &[u8],
    ua_public: &[u8],
    auth: &[u8],
    salt: &[u8; 16],
    ours: &SecretKey,
) -> Option<Vec<u8>> {
    if ua_public.len() != 65 || auth.len() != 16 {
        return None;
    }
    let theirs = PublicKey::from_sec1_bytes(ua_public).ok()?;
    let as_public = point(ours);
    let shared = p256::ecdh::diffie_hellman(ours.to_nonzero_scalar(), theirs.as_affine());
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(ua_public);
    info.extend_from_slice(&as_public);
    let ikm = expand::<32>(auth, shared.raw_secret_bytes(), &info);
    let cek = expand::<16>(salt, &ikm[..], b"Content-Encoding: aes128gcm\0");
    let nonce = expand::<12>(salt, &ikm[..], b"Content-Encoding: nonce\0");
    let mut record = Zeroizing::new(plain.to_vec());
    // the delimiter of the last record
    record.push(2);
    let cipher = Aes128Gcm::new_from_slice(&cek[..]).ok()?;
    let sealed = cipher.encrypt((&*nonce).into(), &record[..]).ok()?;
    let mut body = salt.to_vec();
    body.extend_from_slice(&RECORD.to_be_bytes());
    body.push(u8::try_from(as_public.len()).ok()?);
    body.extend_from_slice(&as_public);
    body.extend_from_slice(&sealed);
    Some(body)
}

/// A P-256 private key from random bytes: nearly any 32 are one.
fn secret_key(random: &dyn Fn(&mut [u8])) -> SecretKey {
    let mut bytes = Zeroizing::new([0u8; 32]);
    for _ in 0..8 {
        random(&mut bytes[..]);
        if let Ok(k) = SecretKey::from_slice(&bytes[..]) {
            return k;
        }
    }
    panic!("no random bytes made a key");
}

/// A new VAPID private key, base64url.
pub fn new_key(random: &dyn Fn(&mut [u8])) -> Zeroizing<String> {
    let k = secret_key(random);
    Zeroizing::new(b64url_encode(&k.to_bytes()))
}

fn signing_key(private: &str) -> Option<SigningKey> {
    let bytes = Zeroizing::new(b64url_decode(private)?);
    SigningKey::from_slice(&bytes).ok()
}

/// The public half of a VAPID private key as the browser takes it: base64url
/// of the 65 byte uncompressed point.
pub fn public_key(private: &str) -> Option<String> {
    let bytes = Zeroizing::new(b64url_decode(private)?);
    let k = SecretKey::from_slice(&bytes).ok()?;
    Some(b64url_encode(&point(&k)))
}

/// RFC 8292's header: `vapid t=<ES256 token>, k=<public key>`.
fn vapid(key: &SigningKey, public: &str, aud: &str, sub: &str, exp: i64) -> String {
    let part = |v: Value| b64url_encode(v.to_string().as_bytes());
    let head = format!(
        "{}.{}",
        part(json!({"typ": "JWT", "alg": "ES256"})),
        part(json!({"aud": aud, "exp": exp, "sub": sub}))
    );
    let sig: Signature = key.sign(head.as_bytes());
    format!(
        "vapid t={head}.{}, k={public}",
        b64url_encode(&sig.to_bytes())
    )
}

/// The token's `sub`: the phone's page, over https, never an address of yours.
fn contact(cfg: &Value) -> String {
    let page = to_ps_string(get(get(Some(cfg), "reply"), "page"));
    let https = page
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
    if https && !page.contains('@') {
        page
    } else {
        DEFAULT_PAGE.to_string()
    }
}

struct Envelope<'a> {
    payload: &'a str,
    ttl: u32,
    urgent: bool,
    tag: &'a str,
    quick: bool,
}

/// `what` to each of `subs`: Ok when one push service took it, else what went
/// wrong with the last. A subscription the service says is gone (404, 410) is
/// dropped from config.json, so it is logged once.
fn post(cx: &Cx, cfg: &Value, subs: &[Sub], what: &Envelope) -> Result<(), String> {
    let private = pushconf::key(cfg).ok_or("the key cannot be read here")?;
    let (Some(sign), Some(public)) = (signing_key(&private), public_key(&private)) else {
        return Err("the key is no P-256 key".into());
    };
    let ttl = what.ttl.to_string();
    let urgency = if what.urgent { "high" } else { "normal" };
    let topic: String = if what.tag.is_empty() {
        String::new()
    } else {
        b64url_encode(&Sha256::digest(what.tag.as_bytes()))
            .chars()
            .take(32)
            .collect()
    };
    let contact = contact(cfg);
    let (mut sent, mut last) = (false, None);
    for sub in subs {
        let Some(host) = pushconf::endpoint_host(&sub.endpoint) else {
            continue;
        };
        let mut salt = [0u8; 16];
        (cx.random)(&mut salt);
        let ua = b64url_decode(&sub.p256dh).unwrap_or_default();
        let auth = Zeroizing::new(b64url_decode(&sub.auth).unwrap_or_default());
        let ours = secret_key(cx.random);
        let Some(body) = encrypt(what.payload.as_bytes(), &ua, &auth, &salt, &ours) else {
            last = Some(format!("{host}: the phone's keys do not read"));
            continue;
        };
        let authorization = vapid(
            &sign,
            &public,
            &format!("https://{host}"),
            &contact,
            cx.now.timestamp() + TOKEN_SECONDS,
        );
        let mut headers = vec![
            ("Authorization", authorization.as_str()),
            ("Content-Encoding", "aes128gcm"),
            ("TTL", ttl.as_str()),
            ("Urgency", urgency),
        ];
        if !topic.is_empty() {
            headers.push(("Topic", topic.as_str()));
        }
        let mut gone = None;
        let err = with_retries(what.quick, cx.sleep, &mut |timeout| {
            let r = cx.transport.send_direct(&Request {
                method: Method::Post,
                url: &sub.endpoint,
                headers: &headers,
                content_type: Some("application/octet-stream"),
                body: &body,
                timeout,
            });
            match r {
                Ok(_) => Ok(None),
                Err(e) => match ["404", "410"]
                    .iter()
                    .find(|c| e == format!("the server answered {c}"))
                {
                    Some(code) => {
                        gone = Some(*code);
                        Ok(None)
                    }
                    None => Err(e),
                },
            }
        });
        if let Some(code) = gone {
            (cx.log)(&format!(
                "push: {host} answered {code} - that phone's push is dropped"
            ));
            if let Err(e) = pushconf::remove(cx.paths, cx.fl, &sub.endpoint) {
                (cx.log)(&format!("push: it could not be dropped - {e}"));
            }
            last = Some(format!("{host}: the phone's push is gone"));
        } else if let Some(e) = err {
            last = Some(format!("{host}: {e}"));
        } else {
            sent = true;
        }
    }
    match (sent, last) {
        (true, _) => Ok(()),
        (false, Some(e)) => Err(e),
        (false, None) => Err("no phone to push to".into()),
    }
}

/// An alert to every subscribed phone; None when sent, else what went wrong.
pub fn send_alert(cx: &Cx, cfg: &Value, note: &Note, quick: bool) -> Option<String> {
    let permit = ieq(note.event, "permission");
    let payload = alert_payload(note);
    let what = Envelope {
        payload: &payload,
        ttl: if permit { TTL_PERMIT } else { TTL },
        urgent: note.loud || permit || ieq(note.event, "needs input"),
        tag: note.tag,
        quick,
    };
    post(cx, cfg, &pushconf::subs(cfg), &what).err()
}

/// The live permit alert ended: its notification says `text` instead. None
/// when sent or when push is not set up.
pub fn send_settled(cx: &Cx, cfg: &Value, tag: &str, text: &str) -> Option<String> {
    if !pushconf::ready(cfg) {
        return None;
    }
    let payload = settled_payload(tag, text);
    let what = Envelope {
        payload: &payload,
        ttl: TTL_PERMIT,
        urgent: false,
        tag,
        quick: true,
    };
    post(cx, cfg, &pushconf::subs(cfg), &what).err()
}

/// The subscription a `sub` act holds, or why it is not taken.
fn sub_of(payload: &Value) -> Result<Sub, &'static str> {
    let s = get(Some(payload), "sub");
    let endpoint = to_ps_string(get(s, "endpoint"));
    if pushconf::endpoint_host(&endpoint).is_none() {
        return Err("that browser's push service is not one chatq sends to");
    }
    let p256dh = to_ps_string(get(s, "p256dh"));
    let auth = Zeroizing::new(to_ps_string(get(s, "auth")));
    let point =
        b64url_decode(&p256dh).filter(|b| b.len() == 65 && PublicKey::from_sec1_bytes(b).is_ok());
    let secret = b64url_decode(&auth).filter(|b| b.len() == 16);
    if point.is_none() || secret.is_none() {
        return Err("the subscription's keys do not read");
    }
    let name = to_ps_string(get(Some(payload), "name"));
    let name = name.chars().filter(|c| !c.is_control()).collect();
    Ok(Sub {
        endpoint,
        p256dh,
        auth,
        name,
    })
}

impl Sender<'_> {
    fn push_cx<'b>(&'b self, random: &'b dyn Fn(&mut [u8]), sleep: &'b dyn Fn(Duration)) -> Cx<'b> {
        Cx {
            paths: self.paths,
            fl: self.fl,
            transport: self.transport,
            now: self.env.now(),
            random,
            sleep,
            log: self.log,
        }
    }

    /// The push channel of one alert.
    pub(crate) fn push_note(&self, cfg: &Value, note: &Note, quick: bool) -> Option<String> {
        let random = |b: &mut [u8]| self.env.random(b);
        let sleep = |d| self.env.sleep(d);
        send_alert(&self.push_cx(&random, &sleep), cfg, note, quick)
    }

    /// A `push` act of the phone's, its message checked and its nonce spent
    /// already: `op` key, sub or off, answered on the down topic under `cid`.
    /// A new subscription gets one push to show it works. Returns the lines
    /// for replies.log.
    pub fn push_act(&self, cid: &str, payload: &Value) -> Vec<String> {
        let op = to_ps_string(get(Some(payload), "op"));
        let mut lines = Vec::new();
        let random = |b: &mut [u8]| self.env.random(b);
        let off = |why: &str| json!({"on": false, "why": why});
        let mut test = None;
        let said = match op.as_str() {
            "key" => match pushconf::ensure_key(self.paths, self.fl, || new_key(&random)) {
                Ok(k) => match public_key(&k) {
                    Some(public) => json!({"key": public}),
                    None => off("the PC's key does not read"),
                },
                Err(e) => off(&e),
            },
            "sub" => match sub_of(payload) {
                Err(why) => off(why),
                Ok(sub) => {
                    let had = pushconf::subs(&read_config(&self.paths.config(), self.fl))
                        .iter()
                        .any(|s| s.endpoint == sub.endpoint);
                    match pushconf::add(self.paths, self.fl, &sub, self.env.now()) {
                        Ok(()) => {
                            test = Some((sub, had));
                            json!({"on": true})
                        }
                        Err(e) => off(&e),
                    }
                }
            },
            "off" => {
                let endpoint = to_ps_string(get(Some(payload), "endpoint"));
                match pushconf::remove(self.paths, self.fl, &endpoint) {
                    Ok(_) => json!({"on": false}),
                    Err(e) => json!({"on": true, "why": e}),
                }
            }
            _ => off("this PC does not know that push op"),
        };
        if let Some(why) = said.get("why").filter(|w| truthy(Some(w))) {
            lines.push(format!("push {cid}: {}", to_ps_string(Some(why))));
        }
        let cfg = read_config(&self.paths.config(), self.fl);
        if let Some(e) = self.push_answer(&cfg, cid, said) {
            lines.push(format!("push {cid} not answered - {e}"));
            // the page never learns that it is on: a new subscription goes
            // again, one that was there stays, and neither gets the test
            if let Some((sub, false)) = test.take() {
                let host = pushconf::endpoint_host(&sub.endpoint).unwrap_or_default();
                lines.push(match pushconf::remove(self.paths, self.fl, &sub.endpoint) {
                    Ok(_) => format!("push {cid}: {host} is dropped again"),
                    Err(e) => format!("push {cid}: {host} could not be dropped - {e}"),
                });
            }
        }
        if let Some((sub, _)) = test {
            let note = Note {
                title: "chatq",
                text: "Push alerts are on for this phone",
                url: "",
                tag: TEST_TAG,
                event: "test",
                quiet: false,
                loud: true,
            };
            let payload = alert_payload(&note);
            let what = Envelope {
                payload: &payload,
                ttl: TTL,
                urgent: true,
                tag: TEST_TAG,
                quick: true,
            };
            let sleep = |d| self.env.sleep(d);
            match post(&self.push_cx(&random, &sleep), &cfg, &[sub], &what) {
                Ok(()) => lines.push(format!("push {cid}: the test push went")),
                Err(e) => lines.push(format!("push {cid}: the test push did not go - {e}")),
            }
        }
        lines
    }

    /// `{v:3, kind:'push', ref, ts, ...}` on the down topic, sealed as the
    /// board's answers are. None when it went.
    fn push_answer(&self, cfg: &Value, cid: &str, said: Value) -> Option<String> {
        self.on_down(cfg, |cx| {
            let mut body =
                json!({"v": 3, "kind": "push", "ref": cid, "ts": cx.now.timestamp_millis()});
            for (k, v) in said.as_object().into_iter().flatten() {
                body[k] = v.clone();
            }
            // with a relay the count is taken only if it falls back on ntfy.sh
            if cx.rc.keep.is_none() && !down::add_down_count(cx, DownKind::Other) {
                return Some("the day's down messages are used (reply.downPerDay)".into());
            }
            let sent = down::send_down(cx, &mut None, cid, body, Some(DownKind::Other));
            (!sent.ok).then(|| sent.error.unwrap_or_else(|| "it did not go".into()))
        })
    }
}

/// `chatqd push`: an alert PowerShell made, `{title, text, url, tag, event,
/// quiet, loud, quick}`. None when sent, else what went wrong.
pub fn send_finished(cx: &Cx, cfg: &Value, alert: &Value) -> Option<String> {
    if !pushconf::ready(cfg) {
        return Some("push is not set up".into());
    }
    let s = |n: &str| to_ps_string(get(Some(alert), n));
    let b = |n: &str| truthy(get(Some(alert), n));
    let (title, text, url, tag, event) = (s("title"), s("text"), s("url"), s("tag"), s("event"));
    let note = Note {
        title: &title,
        text: &text,
        url: &url,
        tag: &tag,
        event: &event,
        quiet: b("quiet"),
        loud: b("loud"),
    };
    send_alert(cx, cfg, &note, b("quick"))
}

#[cfg(test)]
mod tests;
