//! Web Push: RFC 8291 Appendix A's vector, the VAPID header's signature, and
//! the sends over a scripted transport. Nothing here reaches a push service.

use super::*;
use crate::alert::{Alert, Caller, CallerKind, Carry};
use crate::testing::{Fake, Scripted};
use chatq_core::culture::Culture;
use p256::ecdsa::VerifyingKey;
use p256::ecdsa::signature::Verifier;
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

// RFC 8291 Appendix A
const PLAIN: &str = "When I grow up, I want to be a watermelon";
const AS_PRIVATE: &str = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw";
const AS_PUBLIC: &str =
    "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8";
const UA_PUBLIC: &str =
    "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
const SALT: &str = "DGv6ra1nlYgDCS1FRnbzlw";
const AUTH: &str = "BTBZMqHH6r4Tts7J_aSIgg";
const BODY: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";

const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
const FCM: &str = "https://fcm.googleapis.com/fcm/send/one";
const MOZ: &str = "https://updates.push.services.mozilla.com/wpush/v2/two";

fn bytes(s: &str) -> Vec<u8> {
    b64url_decode(s).unwrap()
}

#[test]
fn the_body_is_rfc_8291s_appendix_a() {
    let ours = SecretKey::from_slice(&bytes(AS_PRIVATE)).unwrap();
    assert_eq!(public_key(AS_PRIVATE).as_deref(), Some(AS_PUBLIC));
    let salt: [u8; 16] = bytes(SALT).try_into().unwrap();
    let body = encrypt(
        PLAIN.as_bytes(),
        &bytes(UA_PUBLIC),
        &bytes(AUTH),
        &salt,
        &ours,
    )
    .unwrap();
    assert_eq!(b64url_encode(&body), BODY);
    assert!(encrypt(b"x", &bytes(UA_PUBLIC)[..64], &bytes(AUTH), &salt, &ours).is_none());
    assert!(encrypt(b"x", &bytes(UA_PUBLIC), &[0; 15], &salt, &ours).is_none());
}

/// The header's token checked with its own `k`, and its claims.
fn claims(header: &str) -> Value {
    let rest = header.strip_prefix("vapid t=").unwrap();
    let (token, k) = rest.split_once(", k=").unwrap();
    let (signed, sig) = token.rsplit_once('.').unwrap();
    let key = VerifyingKey::from_sec1_bytes(&bytes(k)).unwrap();
    let sig = Signature::from_slice(&bytes(sig)).unwrap();
    key.verify(signed.as_bytes(), &sig).unwrap();
    let (head, body) = signed.split_once('.').unwrap();
    let head: Value = serde_json::from_slice(&bytes(head)).unwrap();
    assert_eq!(head, json!({"typ": "JWT", "alg": "ES256"}));
    serde_json::from_slice(&bytes(body)).unwrap()
}

#[test]
fn the_vapid_header_is_signed_by_the_key_it_names() {
    let sign = signing_key(AS_PRIVATE).unwrap();
    let h = vapid(&sign, AS_PUBLIC, "https://a.example", DEFAULT_PAGE, 1234);
    assert_eq!(
        claims(&h),
        json!({"aud": "https://a.example", "exp": 1234, "sub": DEFAULT_PAGE})
    );
}

#[test]
fn the_contact_is_an_https_page_and_no_address() {
    assert_eq!(contact(&json!({})), DEFAULT_PAGE);
    let page = |p: &str| contact(&json!({"reply": {"page": p}}));
    assert_eq!(
        page("https://me.example/r.html"),
        "https://me.example/r.html"
    );
    assert_eq!(page("http://me.example/"), DEFAULT_PAGE);
    assert_eq!(page("https://me@example.com/"), DEFAULT_PAGE);
}

#[test]
fn a_payload_is_cut_to_3000_bytes_text_first() {
    let long = "\u{d55c}".repeat(4000);
    let note = |title, text, url| Note {
        title,
        text,
        url,
        tag: "t",
        event: "done",
        quiet: true,
        loud: false,
    };
    let p = alert_payload(&note("title", &long, "https://x/#a"));
    assert!(p.len() <= MAX_PLAINTEXT, "{}", p.len());
    assert!(p.len() > MAX_PLAINTEXT - 8, "{}", p.len());
    let v: Value = serde_json::from_str(&p).unwrap();
    assert_eq!(v["title"], "title");
    assert_eq!(v["url"], "https://x/#a");
    assert_eq!(v["quiet"], true);
    assert!(v["text"].as_str().unwrap().ends_with('\u{2026}'));
    let url = format!("https://x/#{}", "a".repeat(4000));
    let p = alert_payload(&note("title", "text", &url));
    let v: Value = serde_json::from_str(&p).unwrap();
    assert_eq!(
        (v["url"].as_str(), p.len() <= MAX_PLAINTEXT),
        (Some(""), true)
    );
    assert!(settled_payload("t", &long).len() <= MAX_PLAINTEXT);
}

#[test]
fn a_tag_is_the_callers_else_the_chats_else_the_alerts() {
    let job = json!({"sessionId": "0123456789abcdefXYZ"});
    let cfg = json!({});
    assert_eq!(tag_of(&cfg, Some("mine"), Some(&job), Some("a")), "mine");
    assert_eq!(
        tag_of(&cfg, None, Some(&job), Some("a")),
        "chatq-0123456789ab"
    );
    let off = json!({"join": {"perChat": false}});
    assert_eq!(tag_of(&off, None, Some(&job), Some("a")), "chatq-a");
    assert_eq!(tag_of(&cfg, None, None, None), "");
}

/// A data folder, a scripted transport and a fake world.
struct Fix {
    root: PathBuf,
    paths: Paths,
    env: Fake,
    tr: Scripted,
    logged: RefCell<Vec<String>>,
}

fn sub(endpoint: &str) -> Value {
    json!({"endpoint": endpoint, "p256dh": UA_PUBLIC,
        "auth": {"value": AUTH, "protected": false}, "name": "phone"})
}

fn push_on(subs: Value) -> Value {
    json!({"on": true, "key": {"value": AS_PRIVATE, "protected": false}, "subs": subs})
}

impl Fix {
    fn new(name: &str, cfg: Value) -> Fix {
        // under native/target, never %TEMP%
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatq-send-push-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        let paths = Paths::new(root.to_str().unwrap());
        fs::write(paths.config(), cfg.to_string()).unwrap();
        Fix {
            root,
            paths,
            env: Fake::default(),
            tr: Scripted::default(),
            logged: RefCell::default(),
        }
    }

    fn with<T>(&self, run: impl FnOnce(&Sender) -> T) -> T {
        let culture = Culture::invariant();
        let caller = Caller {
            kind: CallerKind::Cli,
            ps: PathBuf::from("pwsh.exe"),
            job_tag: None,
        };
        let log = |s: &str| self.logged.borrow_mut().push(s.to_string());
        run(&Sender {
            paths: &self.paths,
            caller: &caller,
            transport: &self.tr,
            env: &self.env,
            fl: Flavour::Core,
            culture: &culture,
            log: &log,
        })
    }

    fn cfg(&self) -> Value {
        read_config(&self.paths.config(), Flavour::Core)
    }

    fn logs(&self) -> String {
        self.logged.borrow().join("\n")
    }
}

impl Drop for Fix {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn note(event: &'static str) -> Note<'static> {
    Note {
        title: "a title",
        text: "a text",
        url: "",
        tag: "chatq-x",
        event,
        quiet: false,
        loud: false,
    }
}

#[test]
fn a_push_carries_its_headers_and_a_sealed_body() {
    let f = Fix::new("headers", json!({"push": push_on(json!([sub(FCM)]))}));
    let cfg = f.cfg();
    assert_eq!(f.with(|s| s.push_note(&cfg, &note("done"), true)), None);
    assert_eq!(
        f.with(|s| s.push_note(&cfg, &note("permission"), true)),
        None
    );
    let calls = f.tr.calls();
    assert_eq!(calls.len(), 2);
    let c = &calls[0];
    assert_eq!((c.method, c.url.as_str()), (Method::Post, FCM));
    assert_eq!(c.header("Content-Encoding"), Some("aes128gcm"));
    assert_eq!(c.header("TTL"), Some("86400"));
    assert_eq!(c.header("Urgency"), Some("normal"));
    let topic = c.header("Topic").unwrap();
    assert_eq!(topic.len(), 32);
    assert_eq!(topic, &b64url_encode(&Sha256::digest(b"chatq-x"))[..32]);
    let claims = claims(c.header("Authorization").unwrap());
    assert_eq!(claims["aud"], "https://fcm.googleapis.com");
    let exp = claims["exp"].as_i64().unwrap() - f.env.now.get().timestamp();
    assert_eq!(exp, TOKEN_SECONDS);
    assert!(!String::from_utf8_lossy(&c.body).contains("a title"));
    assert_eq!(calls[1].header("TTL"), Some("3600"));
    assert_eq!(calls[1].header("Urgency"), Some("high"));
}

#[test]
fn a_gone_subscription_is_dropped_and_the_others_still_get_it() {
    let f = Fix::new(
        "gone",
        json!({"push": push_on(json!([sub(FCM), sub(MOZ)])), "quiet": "keep me"}),
    );
    f.tr.fail(Some("fcm"), "the server answered 410");
    let cfg = f.cfg();
    assert_eq!(f.with(|s| s.push_note(&cfg, &note("done"), false)), None);
    assert_eq!(f.tr.calls().len(), 2, "not tried again");
    let left = pushconf::subs(&f.cfg());
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].endpoint, MOZ);
    assert_eq!(f.cfg()["quiet"], "keep me");
    let logs = f.logs();
    assert!(logs.contains("fcm.googleapis.com answered 410"), "{logs}");
    assert!(!logs.contains("fcm/send"), "{logs}");
}

#[test]
fn a_failure_names_the_host_alone() {
    let f = Fix::new("fails", json!({"push": push_on(json!([sub(FCM)]))}));
    f.tr.fail(None, "the request timed out");
    let cfg = f.cfg();
    assert_eq!(
        f.with(|s| s.push_note(&cfg, &note("done"), true))
            .as_deref(),
        Some("fcm.googleapis.com: the request timed out")
    );
    assert_eq!(pushconf::subs(&f.cfg()).len(), 1);
}

#[test]
fn a_phone_with_push_alone_gets_the_alert_and_its_link() {
    let f = Fix::new(
        "alone",
        json!({"push": push_on(json!([sub(FCM)])), "reply": {"on": true,
            "topic": {"value": "topic-one", "protected": false},
            "key": {"value": KEY, "protected": false}}}),
    );
    let out = f.with(|s| s.send(&mut Carry::default(), &Alert::new("done", "all done", 1)));
    assert!(out.sent, "{:?} {:?}", out.report, out.last_error);
    assert!(out.pushed);
    assert!(
        out.report.iter().any(|l| l == "push: sent"),
        "{:?}",
        out.report
    );
    assert_eq!(f.tr.to("fcm.googleapis.com").len(), 1);
}

#[test]
fn one_channel_failing_does_not_stop_push() {
    let f = Fix::new(
        "both",
        json!({"push": push_on(json!([sub(FCM)])),
            "ntfy": {"topic": {"value": "t", "protected": false}, "server": "https://n.example"}}),
    );
    for _ in 0..3 {
        f.tr.fail(Some("n.example"), "the connection failed");
    }
    let out = f.with(|s| s.send(&mut Carry::default(), &Alert::new("done", "x", 1)));
    assert!(out.sent, "{:?}", out.report);
    assert_eq!(f.tr.to("fcm.googleapis.com").len(), 1);
}

#[test]
fn a_settled_push_goes_only_when_set_up() {
    let f = Fix::new("settled", json!({"push": {"on": false}}));
    let random = |b: &mut [u8]| b.fill(7);
    let sleep = |_: Duration| {};
    let log = |_: &str| {};
    let send = |cfg: &Value| {
        let cx = Cx {
            paths: &f.paths,
            fl: Flavour::Core,
            transport: &f.tr,
            now: f.env.now.get(),
            random: &random,
            sleep: &sleep,
            log: &log,
        };
        send_settled(&cx, cfg, "chatq-p-r", "Answered at the PC")
    };
    assert_eq!(send(&f.cfg()), None);
    assert!(f.tr.calls().is_empty());
    assert_eq!(send(&json!({"push": push_on(json!([sub(FCM)]))})), None);
    assert_eq!(f.tr.calls().len(), 1);
}

#[test]
fn the_phones_acts_make_the_key_keep_the_sub_and_drop_it() {
    let f = Fix::new(
        "acts",
        json!({"reply": {"on": true,
            "topic": {"value": "topic-one", "protected": false},
            "key": {"value": KEY, "protected": false}}}),
    );
    f.with(|s| s.push_act("klmnopqrst", &json!({"op": "key"})));
    let key = pushconf::key(&f.cfg()).unwrap();
    assert_eq!(bytes(&key).len(), 32);
    f.with(|s| s.push_act("klmnopqrst", &json!({"op": "key"})));
    assert_eq!(*pushconf::key(&f.cfg()).unwrap(), *key, "made once");

    let bad = json!({"op": "sub", "sub": {"endpoint": "https://evil.example/x",
        "p256dh": UA_PUBLIC, "auth": AUTH}});
    let lines = f.with(|s| s.push_act("klmnopqrst", &bad));
    assert!(lines[0].contains("not one chatq sends to"), "{lines:?}");
    assert!(f.tr.to("evil").is_empty());
    assert!(pushconf::subs(&f.cfg()).is_empty());

    let good = json!({"op": "sub", "name": "Pixel", "sub": {"endpoint": FCM,
        "p256dh": UA_PUBLIC, "auth": AUTH}});
    let lines = f.with(|s| s.push_act("klmnopqrst", &good));
    assert_eq!(lines, ["push klmnopqrst: the test push went"]);
    assert_eq!(pushconf::subs(&f.cfg()).len(), 1);
    assert_eq!(f.tr.to("fcm.googleapis.com").len(), 1);
    // each act was answered on the down topic, sealed
    let answers = f.tr.to("ntfy.sh");
    assert_eq!(answers.len(), 4, "{:?}", f.logs());
    assert!(answers.iter().all(|a| !a.text().contains("\"push\"")));

    f.with(|s| s.push_act("klmnopqrst", &json!({"op": "off", "endpoint": FCM})));
    assert!(pushconf::subs(&f.cfg()).is_empty());
    assert!(!pushconf::ready(&f.cfg()));
}

#[test]
fn pushed_says_the_push_service_itself_took_the_alert() {
    let f = Fix::new(
        "pushed",
        json!({"push": push_on(json!([sub(FCM)])),
            "ntfy": {"topic": {"value": "t", "protected": false}, "server": "https://n.example"}}),
    );
    for _ in 0..3 {
        f.tr.fail(Some("fcm"), "the connection failed");
    }
    let out = f.with(|s| s.send(&mut Carry::default(), &Alert::new("done", "x", 1)));
    assert!(out.sent && !out.pushed, "{:?}", out.report);
}

#[test]
fn a_sub_whose_answer_does_not_go_is_taken_out_again() {
    let f = Fix::new(
        "unanswered",
        json!({"reply": {"on": true,
            "topic": {"value": "topic-one", "protected": false},
            "key": {"value": KEY, "protected": false}}}),
    );
    let act = |endpoint: &str| {
        json!({"op": "sub", "name": "Pixel", "sub": {"endpoint": endpoint,
            "p256dh": UA_PUBLIC, "auth": AUTH}})
    };
    f.with(|s| s.push_act("klmnopqrst", &json!({"op": "key"})));
    f.with(|s| s.push_act("klmnopqrst", &act(FCM)));
    for _ in 0..20 {
        f.tr.fail(Some("ntfy.sh"), "the connection failed");
    }

    // one that was there already stays, with no second test push
    f.with(|s| s.push_act("klmnopqrst", &act(FCM)));
    assert_eq!(pushconf::subs(&f.cfg()).len(), 1);
    assert_eq!(f.tr.to("fcm.googleapis.com").len(), 1);

    let lines = f.with(|s| s.push_act("klmnopqrst", &act(MOZ)));
    let left = pushconf::subs(&f.cfg());
    assert_eq!(left.len(), 1, "{lines:?}");
    assert_eq!(left[0].endpoint, FCM);
    assert!(f.tr.to("mozilla").is_empty());
    assert!(
        lines
            .iter()
            .any(|l| l == "push klmnopqrst: updates.push.services.mozilla.com is dropped again"),
        "{lines:?}"
    );
    assert!(lines.iter().all(|l| !l.contains("wpush")), "{lines:?}");
}
