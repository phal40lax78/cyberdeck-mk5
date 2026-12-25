// The link's handshake and seal (docs/desk-device-spec.md 6.3): the four
// clear bodies, the keys and proofs derived from the link key L and the two
// nonces, and the sealed frames (AES-256-CBC with PKCS7, then HMAC-SHA256:
// encrypt, then MAC). HMAC and b64url are chatq-core's wire.rs; the AES is
// chatq-send's seal.rs. native/vectors/device-link.json pins every byte, from
// an independent PowerShell reading of the spec (tests/vectors/device-link.ps1).
//
// A sealed frame, after its length: kind (1), counter (8, little-endian), iv
// (16, fresh random), the ciphertext, and the MAC (32) over kind, counter,
// iv and ciphertext.

use aes::Aes256;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use chatq_core::wire::{b64url_decode, b64url_encode, hmac_sha256, same_bytes};
use serde_json::Value;
use zeroize::Zeroizing;

use super::frame::{End, Frame, KIND_CLEAR, SEAL_OVER};

/// A 32-byte key, zeroed when dropped.
pub type Key = Zeroizing<[u8; 32]>;

/// One direction's keys: the AES-256 key and the HMAC key.
pub struct Way {
    pub enc: Key,
    pub mac: Key,
}

/// What both sides work out from L and the bytes of `hello` and `welcome`.
pub struct Derived {
    /// `HMAC(L, "chatq-link-auth")` (read by the vector test only)
    #[cfg_attr(not(test), allow(dead_code))]
    pub ka: Key,
    /// `HMAC(L, "chatq-link-key" || T)`
    #[cfg_attr(not(test), allow(dead_code))]
    pub ks: Key,
    pub dev_proof: [u8; 32],
    pub pc_proof: [u8; 32],
    pub pc: Way,
    pub dev: Way,
}

/// `T = u32le(len H) || H || u32le(len W) || W`, H and W the bodies of
/// `hello` and `welcome` as they went on the wire, not re-serialised.
pub fn transcript(h: &[u8], w: &[u8]) -> Vec<u8> {
    let mut t = Vec::with_capacity(8 + h.len() + w.len());
    for part in [h, w] {
        // a handshake body is at most 511 bytes (the clear frame's limit)
        t.extend_from_slice(
            &u32::try_from(part.len())
                .expect("a short body")
                .to_le_bytes(),
        );
        t.extend_from_slice(part);
    }
    t
}

fn hmac_of(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    hmac_sha256(key, &parts.concat())
}

// Deferred: DEFERRED.md "A recorded desk device session can be read by whoever gets its key"
pub fn derive(l: &[u8; 32], h: &[u8], w: &[u8]) -> Derived {
    let t = transcript(h, w);
    let ka = Zeroizing::new(hmac_sha256(l, b"chatq-link-auth"));
    let ks = Zeroizing::new(hmac_of(l, &[b"chatq-link-key", &t]));
    let way = |enc: &[u8], mac: &[u8]| Way {
        enc: Zeroizing::new(hmac_sha256(&*ks, enc)),
        mac: Zeroizing::new(hmac_sha256(&*ks, mac)),
    };
    Derived {
        dev_proof: hmac_of(&*ka, &[b"dev", &t]),
        pc_proof: hmac_of(&*ka, &[b"pc", &t]),
        pc: way(b"enc:pc", b"mac:pc"),
        dev: way(b"enc:dev", b"mac:dev"),
        ka,
        ks,
    }
}

// The four bodies are built with format!, never serde: their bytes are what
// both proofs cover, so they are pinned (and the device's C builds them the
// same way).

pub fn hello(np: &[u8; 16]) -> String {
    format!(r#"{{"t":"hello","v":1,"np":"{}"}}"#, b64url_encode(np))
}

// the device's half of the handshake: the PC only reads these, the fake
// (tests) writes them
#[cfg_attr(not(test), allow(dead_code))]
pub fn welcome(nd: &[u8; 16]) -> String {
    format!(r#"{{"t":"welcome","v":1,"nd":"{}"}}"#, b64url_encode(nd))
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn proof(p: &[u8; 32]) -> String {
    format!(r#"{{"t":"proof","p":"{}"}}"#, b64url_encode(p))
}

pub fn ready(p: &[u8; 32]) -> String {
    format!(r#"{{"t":"ready","p":"{}"}}"#, b64url_encode(p))
}

/// A clear body: UTF-8, one JSON object whose `t` is `t`.
fn clear_body(body: &[u8], t: &str) -> Result<Value, End> {
    let v = body_value(body)?;
    if v["t"] == t { Ok(v) } else { Err(End::Json) }
}

/// A nonce field: b64url of exactly 16 bytes, else `Nonce`.
fn nonce_of(v: &Value, field: &str) -> Result<[u8; 16], End> {
    v[field]
        .as_str()
        .and_then(b64url_decode)
        .and_then(|b| <[u8; 16]>::try_from(b).ok())
        .ok_or(End::Nonce)
}

/// The version `v` of `hello` and `welcome`: 1, as an integer.
fn version_ok(v: &Value) -> Result<(), End> {
    if v["v"].as_i64() == Some(1) {
        Ok(())
    } else {
        Err(End::V)
    }
}

/// The device's side of `hello`: the nonce. (The fake's, and what the
/// device's C does.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn read_hello(body: &[u8]) -> Result<[u8; 16], End> {
    let v = clear_body(body, "hello")?;
    version_ok(&v)?;
    nonce_of(&v, "np")
}

/// The PC's side of `welcome`: a `v` other than 1 is `V`, a nonce that does
/// not decode to 16 bytes (padding included) is `Nonce`.
pub fn read_welcome(body: &[u8]) -> Result<[u8; 16], End> {
    let v = clear_body(body, "welcome")?;
    version_ok(&v)?;
    nonce_of(&v, "nd")
}

/// A proof body: `t` is `proof` (the device's) or `ready` (the PC's), `p`
/// the 32 bytes in b64url. Anything else in `p` is a proof that fails.
pub fn read_proof(body: &[u8], t: &str) -> Result<[u8; 32], End> {
    let v = clear_body(body, t)?;
    v["p"]
        .as_str()
        .and_then(b64url_decode)
        .and_then(|b| <[u8; 32]>::try_from(b).ok())
        .ok_or(End::Proof)
}

/// 16 fresh random bytes: a nonce, or a frame's iv.
pub fn nonce() -> [u8; 16] {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the operating system's random bytes");
    b
}

/// Seals this side's frames: the counter starts at 0 and goes up by one per
/// frame of kind 1 or 2.
pub struct Sealer {
    way: Way,
    next: u64,
}

impl Sealer {
    pub fn new(way: Way) -> Self {
        Sealer { way, next: 0 }
    }

    /// The whole frame, length field first, with the iv the caller gives
    /// (fixed, for a vector).
    pub fn seal_with(&mut self, kind: u8, body: &[u8], iv: &[u8; 16]) -> Vec<u8> {
        debug_assert!(kind != KIND_CLEAR, "a clear frame is frame::clear");
        let ct = cbc::Encryptor::<Aes256>::new_from_slices(&*self.way.enc, iv)
            .expect("a 32-byte key and a 16-byte iv")
            .encrypt_padded_vec::<Pkcs7>(body);
        let counter = self.next.to_le_bytes();
        let mut signed = Vec::with_capacity(1 + 8 + 16 + ct.len());
        signed.push(kind);
        signed.extend_from_slice(&counter);
        signed.extend_from_slice(iv);
        signed.extend_from_slice(&ct);
        let tag = hmac_sha256(&*self.way.mac, &signed);
        // the limits keep a body to 64 KB, so this cannot fail
        let len = u32::try_from(signed.len() + tag.len()).expect("a frame within its limit");
        debug_assert_eq!(len as usize, SEAL_OVER as usize + ct.len());
        let mut out = Vec::with_capacity(4 + len as usize);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&signed);
        out.extend_from_slice(&tag);
        self.next += 1;
        out
    }

    pub fn seal(&mut self, kind: u8, body: &[u8]) -> Vec<u8> {
        self.seal_with(kind, body, &nonce())
    }
}

/// Opens the other side's frames, expecting their counter to run 0, 1, 2...
pub struct Opener {
    way: Way,
    next: u64,
}

impl Opener {
    pub fn new(way: Way) -> Self {
        Opener { way, next: 0 }
    }

    /// The body's bytes, checked in this order: whole blocks; the MAC, in
    /// constant time and before anything is decrypted; the counter; then the
    /// decryption and its padding. The MAC first means a flipped byte and a
    /// skipped counter are told apart (a replayed frame has a good MAC). A
    /// failure leaves the counter where it was; the session ends on it
    /// anyway.
    pub fn open(&mut self, f: &Frame) -> Result<Vec<u8>, End> {
        // counter, iv, then the ciphertext and the 32-byte MAC
        const HEAD: usize = 8 + 16;
        const TAG: usize = 32;
        if f.kind == KIND_CLEAR {
            return Err(End::Kind);
        }
        let r = &f.rest;
        let ct_len = r.len().saturating_sub(HEAD + TAG);
        if ct_len == 0 || !ct_len.is_multiple_of(16) {
            return Err(End::Blocks);
        }
        let (signed, tag) = r.split_at(r.len() - TAG);
        let mut input = Vec::with_capacity(1 + signed.len());
        input.push(f.kind);
        input.extend_from_slice(signed);
        if !same_bytes(&hmac_sha256(&*self.way.mac, &input), tag) {
            return Err(End::Mac);
        }
        let counter = u64::from_le_bytes(r[..8].try_into().expect("8 bytes"));
        if counter != self.next {
            return Err(End::Counter);
        }
        let plain = cbc::Decryptor::<Aes256>::new_from_slices(&*self.way.enc, &r[8..HEAD])
            .expect("a 32-byte key and a 16-byte iv")
            .decrypt_padded_vec::<Pkcs7>(&r[HEAD..r.len() - TAG])
            .map_err(|_| End::Padding)?;
        self.next += 1;
        Ok(plain)
    }
}

/// A body as the link takes it: UTF-8, one JSON object with a text `t`.
pub fn body(bytes: &[u8]) -> Result<Value, End> {
    let v = body_value(bytes)?;
    if v["t"].is_string() {
        Ok(v)
    } else {
        Err(End::Json)
    }
}

/// UTF-8 and one JSON object, whatever its `t`.
fn body_value(bytes: &[u8]) -> Result<Value, End> {
    let text = std::str::from_utf8(bytes).map_err(|_| End::Json)?;
    match serde_json::from_str::<Value>(text) {
        Ok(v) if v.is_object() => Ok(v),
        _ => Err(End::Json),
    }
}

#[cfg(test)]
mod tests {
    use super::super::frame::{From, KIND_FILE, KIND_JSON, Reader, STALL, clear};
    use super::super::testkit;
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    fn hex(s: &str) -> Vec<u8> {
        assert!(s.len().is_multiple_of(2), "odd hex: {s}");
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
            .collect()
    }

    fn to_hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    fn arr<const N: usize>(s: &str) -> [u8; N] {
        hex(s).try_into().expect("the right number of bytes")
    }

    fn way(enc: &str, mac: &str) -> Way {
        Way {
            enc: Zeroizing::new(arr(enc)),
            mac: Zeroizing::new(arr(mac)),
        }
    }

    fn text<'a>(v: &'a Value, k: &str) -> &'a str {
        v[k].as_str()
            .unwrap_or_else(|| panic!("no text {k} in {v}"))
    }

    fn handshake(input: &Value, want: &Value, name: &str) {
        let (l, np, nd) = (
            arr::<32>(text(input, "L")),
            arr::<16>(text(input, "np")),
            arr::<16>(text(input, "nd")),
        );
        let (h, w) = (hello(&np), welcome(&nd));
        let d = derive(&l, h.as_bytes(), w.as_bytes());
        let got = json!({
            "hello": h,
            "welcome": w,
            "proof": proof(&d.dev_proof),
            "ready": ready(&d.pc_proof),
            "helloFrame": to_hex(&clear(h.as_bytes())),
            "welcomeFrame": to_hex(&clear(w.as_bytes())),
            "proofFrame": to_hex(&clear(proof(&d.dev_proof).as_bytes())),
            "readyFrame": to_hex(&clear(ready(&d.pc_proof).as_bytes())),
            "t": to_hex(&transcript(h.as_bytes(), w.as_bytes())),
            "ka": to_hex(&*d.ka),
            "devProof": to_hex(&d.dev_proof),
            "pcProof": to_hex(&d.pc_proof),
            "ks": to_hex(&*d.ks),
            "encPc": to_hex(&*d.pc.enc),
            "macPc": to_hex(&*d.pc.mac),
            "encDev": to_hex(&*d.dev.enc),
            "macDev": to_hex(&*d.dev.mac),
        });
        assert_eq!(&got, want, "{name}");
        // what the device's reader makes of the PC's bodies and the other way
        assert_eq!(read_hello(h.as_bytes()), Ok(np), "{name}");
        assert_eq!(read_welcome(w.as_bytes()), Ok(nd), "{name}");
        assert_eq!(
            read_proof(text(&got, "proof").as_bytes(), "proof"),
            Ok(d.dev_proof),
            "{name}"
        );
        assert_eq!(
            read_proof(text(&got, "ready").as_bytes(), "ready"),
            Ok(d.pc_proof),
            "{name}"
        );
    }

    fn seal_case(input: &Value, want: &Value, name: &str) {
        let mut s = Sealer::new(way(text(input, "enc"), text(input, "mac")));
        s.next = input["counter"].as_u64().expect("a counter");
        let kind = u8::try_from(input["kind"].as_u64().expect("a kind")).expect("a kind byte");
        let frame = s.seal_with(
            kind,
            text(input, "body").as_bytes(),
            &arr(text(input, "iv")),
        );
        assert_eq!(json!({ "frame": to_hex(&frame) }), *want, "{name}");
        assert_eq!(s.next, input["counter"].as_u64().unwrap() + 1, "{name}");
    }

    fn opens(input: &Value) -> Result<Vec<u8>, End> {
        let from = if text(input, "from") == "pc" {
            From::Pc
        } else {
            From::Device
        };
        let ready = input["ready"].as_bool().expect("ready");
        let mut o = Opener::new(way(text(input, "enc"), text(input, "mac")));
        o.next = input["counter"].as_u64().expect("the counter expected");
        // through the Reader, so the length checks run as they do live
        let mut r = Reader::new(Cursor::new(hex(text(input, "frame"))), STALL);
        let f = r.next(from, ready, None)?;
        let plain = o.open(&f)?;
        // only a JSON frame holds a body; a file frame's bytes are the file's
        if f.kind == KIND_JSON {
            body(&plain)?;
        }
        Ok(plain)
    }

    fn open_case(input: &Value, want: &Value, name: &str) {
        let got = match opens(input) {
            Ok(b) => json!({"ok": true, "body": String::from_utf8(b).expect("text")}),
            Err(e) => json!({"ok": false, "end": e.word()}),
        };
        assert_eq!(&got, want, "{name}");
    }

    fn head_case(input: &Value, want: &Value, name: &str) {
        let from = if text(input, "from") == "pc" {
            From::Pc
        } else {
            From::Device
        };
        let ready = input["ready"].as_bool().expect("ready");
        let head = hex(text(input, "head"));
        let len = u32::from_le_bytes(head[..4].try_into().expect("4 length bytes"));
        let mut r = super::super::frame::check_len(len, ready);
        if r.is_ok() && head.len() > 4 {
            r = super::super::frame::check_kind(len, head[4], from, ready);
        }
        let got = match r {
            Ok(()) => json!({"ok": true}),
            Err(e) => json!({"ok": false, "end": e.word()}),
        };
        assert_eq!(&got, want, "{name}");
    }

    fn tamper_case(input: &Value, want: &Value, name: &str) {
        let (l, np, nd) = (
            arr::<32>(text(input, "L")),
            arr::<16>(text(input, "np")),
            arr::<16>(text(input, "nd")),
        );
        let (h, w) = (hello(&np).into_bytes(), welcome(&nd).into_bytes());
        // what the other side saw: one byte of one body changed on the way
        let (mut h2, mut w2) = (h.clone(), w.clone());
        let at = usize::try_from(input["at"].as_u64().expect("at")).expect("at");
        let xor = u8::try_from(input["xor"].as_u64().expect("xor")).expect("xor");
        match text(input, "part") {
            "hello" => h2[at] ^= xor,
            _ => w2[at] ^= xor,
        }
        // one side's proof is over the bytes it saw, the other checks it over
        // its own: a changed hello is seen by the device, a changed welcome
        // by the PC
        let (dev, pc) = if text(input, "part") == "hello" {
            (derive(&l, &h2, &w), derive(&l, &h, &w))
        } else {
            (derive(&l, &h, &w), derive(&l, &h, &w2))
        };
        let end = if same_bytes(&dev.dev_proof, &pc.dev_proof) {
            "none"
        } else {
            End::Proof.word()
        };
        assert_eq!(json!({ "end": end }), *want, "{name}");
    }

    fn welcome_case(input: &Value, want: &Value, name: &str) {
        let got = match read_welcome(text(input, "text").as_bytes()) {
            Ok(nd) => json!({"ok": true, "nd": to_hex(&nd)}),
            Err(e) => json!({"ok": false, "end": e.word()}),
        };
        assert_eq!(&got, want, "{name}");
    }

    #[test]
    fn the_device_link_vectors_hold() {
        let cases = testkit::load("device-link");
        let mut seen = std::collections::BTreeSet::new();
        for c in &cases {
            let op = text(&c.input, "op").to_string();
            match op.as_str() {
                "handshake" => handshake(&c.input, &c.expect, &c.name),
                "seal" => seal_case(&c.input, &c.expect, &c.name),
                "open" => open_case(&c.input, &c.expect, &c.name),
                "head" => head_case(&c.input, &c.expect, &c.name),
                "tamper" => tamper_case(&c.input, &c.expect, &c.name),
                "welcome" => welcome_case(&c.input, &c.expect, &c.name),
                other => panic!("{}: no such op {other}", c.name),
            }
            seen.insert(op);
        }
        // a case kind dropped from the file would leave its check unrun
        assert_eq!(seen.len(), 6, "{seen:?}");
    }

    fn pair() -> (Sealer, Opener) {
        let key = |b: u8| Zeroizing::new([b; 32]);
        let w = |b: u8| Way {
            enc: key(b),
            mac: key(b + 1),
        };
        (Sealer::new(w(1)), Opener::new(w(1)))
    }

    fn frame_of(bytes: &[u8], from: From) -> Frame {
        Reader::new(Cursor::new(bytes.to_vec()), STALL)
            .next(from, true, None)
            .expect("a frame")
    }

    #[test]
    fn a_sealer_and_an_opener_agree_over_three_frames() {
        let (mut s, mut o) = pair();
        for (kind, body) in [
            (KIND_JSON, &b"{\"t\":\"ping\"}"[..]),
            (KIND_JSON, b"0123456789abcdef"),
            (KIND_FILE, b"x"),
        ] {
            let bytes = s.seal(kind, body);
            let f = frame_of(&bytes, From::Pc);
            assert_eq!(f.kind, kind);
            assert_eq!(o.open(&f), Ok(body.to_vec()));
        }
        assert_eq!((s.next, o.next), (3, 3));
    }

    #[test]
    fn two_seals_of_one_body_differ_by_their_iv() {
        let (mut s, _) = pair();
        let (a, b) = (s.seal(KIND_JSON, b"{}"), s.seal(KIND_JSON, b"{}"));
        assert_ne!(a[13..29], b[13..29]);
    }

    #[test]
    fn a_failed_open_leaves_the_counter_where_it_was() {
        let (mut s, mut o) = pair();
        let first = s.seal(KIND_JSON, b"{\"t\":\"a\"}");
        let second = s.seal(KIND_JSON, b"{\"t\":\"b\"}");
        // the second frame is a skipped counter, and a good MAC
        assert_eq!(o.open(&frame_of(&second, From::Pc)), Err(End::Counter));
        assert_eq!(o.next, 0);
        assert!(o.open(&frame_of(&first, From::Pc)).is_ok());
        // and a replay of the first is a counter that has passed
        assert_eq!(o.open(&frame_of(&first, From::Pc)), Err(End::Counter));
        assert_eq!(o.next, 1);
    }

    #[test]
    fn a_flipped_byte_anywhere_is_a_bad_mac() {
        let (mut s, mut o) = pair();
        let bytes = s.seal(KIND_JSON, b"{\"t\":\"ping\"}");
        // every byte from the kind on, the tag's last included
        for i in 4..bytes.len() {
            let mut bad = bytes.clone();
            bad[i] ^= 0x01;
            let mut r = Reader::new(Cursor::new(bad), STALL);
            // a flipped kind byte is no kind 1, and Reader says so first
            match r.next(From::Pc, true, None) {
                Ok(f) => assert_eq!(o.open(&f), Err(End::Mac), "byte {i}"),
                Err(e) => assert_eq!((i, e), (4, End::Kind)),
            }
        }
        assert_eq!(o.next, 0);
    }

    #[test]
    fn a_clear_frame_is_not_opened() {
        let (_, mut o) = pair();
        let f = Frame {
            kind: KIND_CLEAR,
            rest: vec![0; 80],
        };
        assert_eq!(o.open(&f), Err(End::Kind));
    }

    #[test]
    fn the_nonce_is_16_fresh_bytes() {
        assert_ne!(nonce(), nonce());
    }

    #[test]
    fn a_body_is_one_utf8_object_with_a_text_t() {
        assert!(body(br#"{"t":"ping"}"#).is_ok());
        for bad in [&b"[]"[..], b"{}", br#"{"t":1}"#, b"\xff", b"{", br#""t""#] {
            assert_eq!(
                body(bad),
                Err(End::Json),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
    }

    #[test]
    fn the_hello_and_welcome_readers_name_what_is_wrong() {
        let nd = [7u8; 16];
        assert_eq!(read_welcome(welcome(&nd).as_bytes()), Ok(nd));
        assert_eq!(
            read_welcome(br#"{"t":"welcome","v":2,"nd":"AAAAAAAAAAAAAAAAAAAAAA"}"#),
            Err(End::V)
        );
        assert_eq!(
            read_welcome(br#"{"t":"welcome","nd":"AAAAAAAAAAAAAAAAAAAAAA"}"#),
            Err(End::V)
        );
        // 15 bytes, and 16 with padding
        assert_eq!(
            read_welcome(br#"{"t":"welcome","v":1,"nd":"AAAAAAAAAAAAAAAAAAAA"}"#),
            Err(End::Nonce)
        );
        assert_eq!(
            read_welcome(br#"{"t":"welcome","v":1,"nd":"AAAAAAAAAAAAAAAAAAAAAA=="}"#),
            Err(End::Nonce)
        );
        assert_eq!(read_welcome(b"nope"), Err(End::Json));
        // a hello is not a welcome
        assert_eq!(read_welcome(hello(&nd).as_bytes()), Err(End::Json));
        assert_eq!(read_hello(hello(&nd).as_bytes()), Ok(nd));
        // a proof of the wrong length fails as a proof
        assert_eq!(
            read_proof(br#"{"t":"proof","p":"AAAA"}"#, "proof"),
            Err(End::Proof)
        );
    }
}
