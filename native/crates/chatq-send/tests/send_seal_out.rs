//! Rust to PowerShell and the page: what
//! chatq-send seals, written to `$CARGO_TARGET_TMPDIR/send-seal-out.json`
//! for tests/send-seal-check.ps1 (Unprotect-ChatqDownMessage and
//! Unprotect-ChatqPermitCard, under 5.1 and pwsh 7) and
//! tests/send-seal-page-check.js (docs/reply.html's own code) to open. The
//! deflate is checked by this round trip only: no case compares compressed
//! bytes.
//!
//! Each entry is {kind: "down" | "card", d: hex, id, plaintext, message}.
//! The test also opens every message here, so a failure of the two checks
//! after it is the other side's, not the seal's.
//!
//! The whole answers at the end are what down::send_down and
//! down::send_reply_text put on a recording transport, not a seal made here:
//! an inline message, an attachment, and one cut to go inline after the
//! attachment was refused.

use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::replyconfig::read_in;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_send::down::{Ctx, send_down, send_reply_text};
use chatq_send::seal::{
    EXPAND_MAX, compress, open_card, open_down, seal_card, seal_down, seal_down_deflated,
};
use chatq_send::transport::{Method, Reply, Request, Transport};
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A raw Deflate stream of stored blocks: the bytes uncompressed, "plain"
/// to the reader, which still inflates them.
fn stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunks = data.chunks(65535).peekable();
    if chunks.peek().is_none() {
        out.extend([1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(c) = chunks.next() {
        let last = u8::from(chunks.peek().is_none());
        let n = u16::try_from(c.len()).expect("a block of at most 65535");
        out.push(last);
        out.extend(n.to_le_bytes());
        out.extend((!n).to_le_bytes());
        out.extend(c);
    }
    out
}

/// A text of about `n` characters that does not compress much: words of
/// letters from a fixed generator, so the sealed answer is attachment-sized.
fn noise(n: usize) -> String {
    let mut x: u32 = 0x1234_5678;
    let mut s = String::with_capacity(n + 16);
    while s.len() < n {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        s.push(char::from(b'a' + ((x >> 24) % 26) as u8));
        if (x >> 16).is_multiple_of(7) {
            s.push(' ');
        }
    }
    s
}

fn entry(kind: &str, d: &[u8], id: &str, plaintext: &str, message: &str) -> Value {
    json!({"kind": kind, "d": to_hex(d), "id": id, "plaintext": plaintext, "message": message})
}

/// Keeps each request's verb and sealed text, and refuses the verbs it was
/// told to.
struct Recorder {
    sent: RefCell<Vec<(Method, String)>>,
    refuse: Vec<Method>,
}

impl Transport for Recorder {
    fn send(&self, r: &Request) -> Result<Reply, String> {
        self.sent
            .borrow_mut()
            .push((r.method, String::from_utf8(r.body.to_vec()).unwrap()));
        if self.refuse.contains(&r.method) {
            return Err("HTTP 413".into());
        }
        Ok(Reply {
            status: 200,
            body: String::new(),
        })
    }
}

/// What chatq-send puts on the down topic for the phone page: an inline
/// answer, an attachment, and a cut one. The plaintext of the first two is
/// built here, in the key order the PowerShell writes, so the check does not
/// rest on the opener this crate wrote.
fn whole_answers(d: &[u8], out: &mut Vec<Value>) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("send-seal-out-data");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data")).unwrap();
    let paths = Paths::new(root.to_str().unwrap());
    // the key as config.json keeps it: D in base64url
    let key = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
    let cfg = json!({"reply": {"on": true,
        "topic": {"value": "topic-one", "protected": false},
        "key": {"value": key, "protected": false}}});
    let now: Instant = DateTime::parse_from_rfc3339("2026-10-15T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
    fs::write(paths.config(), cfg.to_string()).unwrap();
    let rc = read_in(&cfg, now, Flavour::Core, zone);
    assert_eq!(rc.master.as_deref().map(|m| m.as_slice()), Some(d));
    let culture = Culture::invariant();
    let iv = std::cell::Cell::new(0x40u8);
    let random = |buf: &mut [u8]| {
        for b in buf {
            *b = iv.get();
            iv.set(iv.get().wrapping_add(1));
        }
    };
    let log = |_: &str| {};
    let ask = |_: &Value| None;
    let run = |refuse: Vec<Method>, go: &dyn Fn(&Ctx)| -> Vec<(Method, String)> {
        let rec = Recorder {
            sent: RefCell::new(Vec::new()),
            refuse,
        };
        go(&Ctx {
            paths: &paths,
            rc: &rc,
            transport: &rec,
            now,
            fl: Flavour::Core,
            zone,
            culture: &culture,
            random: &random,
            log: &log,
            ask: &ask,
        });
        rec.sent.into_inner()
    };

    // a short answer, with Hangul, straight to send_down
    let did = "abcdefghij";
    let body = json!({"v": 3, "kind": "reply", "ref": did, "ts": 1_790_000_000_000_i64,
        "event": "done", "title": "\u{d55c}\u{ae00} docs", "at": null, "cut": 0,
        "parts": [{"t": "text", "s": "\u{d55c}\u{ae00} all done"}, {"t": "tool", "s": "Bash ls"}]});
    let sent = run(vec![], &|cx| {
        assert!(send_down(cx, &mut None, did, body.clone(), None).ok);
    });
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, Method::Post);
    out.push(entry("down", d, did, &body.to_string(), &sent[0].1));

    // a long answer from a transcript, through send_reply_text: an attachment
    let aid = "mnopqr2345";
    let text = noise(28_000);
    let chat = root.join("data").join("chat.jsonl");
    fs::write(
        &chat,
        format!(
            "{}\n{}\n",
            r#"{"type":"user","message":{"role":"user","content":"go"}}"#,
            json!({"type": "assistant", "timestamp": "2026-10-15T11:59:30.000Z",
                "message": {"model": "m", "content": [{"type": "text", "text": text}]}}),
        ),
    )
    .unwrap();
    let job = json!({"sessionId": "s-1", "title": "docs", "path": chat.to_str().unwrap()});
    let sent = run(vec![], &|cx| {
        assert!(send_reply_text(cx, &mut None, aid, "done", Some(&job), false).sent);
    });
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, Method::Put);
    let expected = json!({"v": 3, "kind": "reply", "ref": aid, "ts": now.timestamp_millis(),
        "event": "done", "title": "docs", "at": "2026-10-15T11:59:30.0000000Z", "cut": 0,
        "parts": [{"t": "text", "s": text}]});
    out.push(entry("down", d, aid, &expected.to_string(), &sent[0].1));

    // the same where the server will not keep an attachment: cut to go inline
    let sent = run(vec![Method::Put], &|cx| {
        assert!(send_reply_text(cx, &mut None, "abcdefghi2", "done", Some(&job), false).sent);
    });
    let (put, post) = (&sent[0], &sent[1]);
    assert_eq!((put.0, post.0), (Method::Put, Method::Post));
    assert!(post.1.len() <= 3900);
    // what the page opens is what was cut: the end of the text, and the cut
    let cut = open_down(&post.1, d, Some("abcdefghi2"), EXPAND_MAX).unwrap();
    let v: Value = serde_json::from_str(&cut).unwrap();
    let kept = v["parts"][0]["s"].as_str().unwrap();
    assert!(text.ends_with(kept));
    assert_eq!(v["cut"].as_u64().unwrap(), (text.len() - kept.len()) as u64);
    out.push(entry("down", d, "abcdefghi2", &cut, &post.1));
}

#[test]
fn seal_out() {
    let d1: Vec<u8> = (0..32).collect();
    let d2: Vec<u8> = (0..32).map(|i| 0xF0 - i * 3).collect();
    let ko = "\u{d55c}\u{ae00}";
    let mut out = Vec::new();

    let down = |did: &str, parts: &str| {
        format!(
            r#"{{"v":3,"kind":"reply","ref":"{did}","event":"done","title":"docs","parts":[{parts}]}}"#
        )
    };
    let part = |t: &str| format!(r#"{{"role":"assistant","text":{}}}"#, json!(t));

    // a short answer, deflated here
    let j = down("abcdefghij", &part("all done"));
    let m = seal_down(&d1, "abcdefghij", &j, &[1; 16]).unwrap();
    assert!(m.len() < 3900);
    out.push(entry("down", &d1, "abcdefghij", &j, &m));

    // Hangul under another key
    let j = down("mnopqr2345", &part(&format!("{ko} {ko}")));
    let m = seal_down(&d2, "mnopqr2345", &j, &[2; 16]).unwrap();
    out.push(entry("down", &d2, "mnopqr2345", &j, &m));

    // "plain": the same bytes in stored blocks, which the reader inflates
    let j = down("abcdefghij", &part("not compressed"));
    let m = seal_down_deflated(&d1, "abcdefghij", &stored(j.as_bytes()), &[3; 16]).unwrap();
    out.push(entry("down", &d1, "abcdefghij", &j, &m));

    // attachment-sized: a long answer that hardly compresses
    let j = down("abcdefghij", &part(&noise(300_000)));
    let m = seal_down(&d1, "abcdefghij", &j, &[4; 16]).unwrap();
    assert!(m.len() > 3900 && m.len() < 1_900_000, "{}", m.len());
    out.push(entry("down", &d1, "abcdefghij", &j, &m));

    // the same, in stored blocks: more than 65535 bytes, so several
    let m = seal_down_deflated(&d1, "abcdefghij", &stored(j.as_bytes()), &[5; 16]).unwrap();
    out.push(entry("down", &d1, "abcdefghij", &j, &m));

    // an answer that compresses well, so the inflate is many times the sealed
    let j = down("abcdefghij", &part(&"the same line again. ".repeat(5000)));
    let z = compress(j.as_bytes());
    assert!(z.len() < j.len() / 20);
    let m = seal_down_deflated(&d1, "abcdefghij", &z, &[6; 16]).unwrap();
    out.push(entry("down", &d1, "abcdefghij", &j, &m));

    // cards, in the shape the page's openCard takes
    for (d, aid, iv, w) in [
        (&d1, "abcdefghij", [7u8; 16], "git status".to_string()),
        (&d2, "mnopqr2345", [8; 16], format!("echo {ko}")),
    ] {
        let card = format!(
            r#"{{"v":1,"t":"Bash","w":{},"u":1790000000000,"h":"Ab3_Ab3_Ab3_Ab3_Ab3_Ab"}}"#,
            json!(w)
        );
        let m = seal_card(d, aid, &card, &iv);
        out.push(entry("card", d, aid, &card, &m));
    }

    whole_answers(&d1, &mut out);

    // opened here first
    for e in &out {
        let d: Vec<u8> = (0..32)
            .map(|i| u8::from_str_radix(&e["d"].as_str().unwrap()[i * 2..i * 2 + 2], 16).unwrap())
            .collect();
        let (id, msg, plain) = (
            e["id"].as_str().unwrap(),
            e["message"].as_str().unwrap(),
            e["plaintext"].as_str().unwrap(),
        );
        let got = match e["kind"].as_str().unwrap() {
            "down" => open_down(msg, &d, Some(id), EXPAND_MAX).unwrap(),
            _ => open_card(msg, &d).unwrap(),
        };
        assert_eq!(got, plain);
    }

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("send-seal-out.json"),
        serde_json::to_string(&Value::Array(out)).unwrap(),
    )
    .unwrap();
}
