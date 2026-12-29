//! The seal: AES, the down message, the permit card and the topic (spec 4.8).
//!
//! The PC to phone direction, which chatq-core's wire.rs (inbound, MAC only)
//! never needed: the sealing and its callers,
//! with the openers the tests and the round trip need
//! (a down message's and a permit card's). Vectors:
//! native/vectors/send-seal.json; Rust to the page: tests/send_seal_out.rs
//! with tests/send-seal-page-check.js.

use aes::Aes256;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use chatq_core::json::{get, to_ps_string};
use chatq_core::wire::{
    LabelKeys, b64url_decode, b64url_encode, hmac_sha256, label_keys, same_bytes,
};
use serde_json::Value;

/// The letters of a random name: 32, so a byte's
/// value mod 32 picks one without bias.
const ABC: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// What [expand] is given at most by default: 4 MB.
pub const EXPAND_MAX: usize = 4 << 20;

/// AES-256-CBC with PKCS7, encrypting.
pub fn aes_encrypt(key: &[u8; 32], iv: &[u8; 16], data: &[u8]) -> Vec<u8> {
    cbc::Encryptor::<Aes256>::new_from_slices(key, iv)
        .expect("a 32-byte key and a 16-byte iv")
        .encrypt_padded_vec::<Pkcs7>(data)
}

/// AES-256-CBC with PKCS7, decrypting. Err
/// is a ciphertext that is no whole blocks or whose padding is wrong.
pub fn aes_decrypt(key: &[u8; 32], iv: &[u8; 16], data: &[u8]) -> Result<Vec<u8>, String> {
    cbc::Decryptor::<Aes256>::new_from_slices(key, iv)
        .expect("a 32-byte key and a 16-byte iv")
        .decrypt_padded_vec::<Pkcs7>(data)
        .map_err(|_| "padding is invalid and cannot be removed".to_string())
}

/// `-cmatch '^[a-z2-7]{10}$'`. .NET's `$` matches before a final line feed
/// too, so one is let by, and stays in the id, its keys and the message.
pub fn sealed_id(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    s.len() == 10 && s.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
}

/// The head is the prefix, the
/// id, b64url(iv) and b64url(AES-CBC(enc, iv, data)), joined by dots; the
/// seal is the head, a dot and b64url(HMAC(mac, head)), under one message's
/// keys. The iv is the caller's (16 random bytes, or fixed for a vector).
pub fn seal(keys: &LabelKeys, prefix: &str, id: &str, data: &[u8], iv: &[u8; 16]) -> String {
    let ct = aes_encrypt(&keys.enc, iv, data);
    let head = format!("{prefix}.{id}.{}.{}", b64url_encode(iv), b64url_encode(&ct));
    let mac = hmac_sha256(&keys.mac, head.as_bytes());
    format!("{head}.{}", b64url_encode(&mac))
}

/// Raw Deflate, what the page's
/// `DecompressionStream('deflate-raw')` reads. The bytes differ from .NET's
/// (D6); only the round trip is compared.
pub fn compress(bytes: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec(bytes, 6)
}

/// Raw Deflate opened, or None for
/// bytes that are not, or that would come to more than `max` (a few
/// kilobytes can inflate to gigabytes).
pub fn expand(bytes: &[u8], max: usize) -> Option<Vec<u8>> {
    miniz_oxide::inflate::decompress_to_vec_with_limit(bytes, max).ok()
}

/// Bytes already
/// deflated, sealed as they are under `chatq-down:` and prefix `chatq3d`. Err
/// is a throw's words: a key that is not 32 bytes, or a `did` that is
/// not ten of `[a-z2-7]`.
pub fn seal_down_deflated(
    d: &[u8],
    did: &str,
    deflated: &[u8],
    iv: &[u8; 16],
) -> Result<String, String> {
    if d.len() != 32 {
        return Err("the phone's key must be 32 bytes".into());
    }
    if !sealed_id(did) {
        return Err("a message id is 10 of [a-z2-7]".into());
    }
    let ks = label_keys(d, "chatq-down:", did);
    Ok(seal(&ks, "chatq3d", did, deflated, iv))
}

/// The JSON's
/// UTF-8, deflated here, then [seal_down_deflated].
pub fn seal_down(d: &[u8], did: &str, json: &str, iv: &[u8; 16]) -> Result<String, String> {
    seal_down_deflated(d, did, &compress(json.as_bytes()), iv)
}

/// The card's UTF-8 sealed under
/// `chatq-card:` and prefix `chatq1c`, not deflated. No check of its
/// arguments, as there: its one caller made them.
pub fn seal_card(d: &[u8], aid: &str, card: &str, iv: &[u8; 16]) -> String {
    let ks = label_keys(d, "chatq-card:", aid);
    seal(&ks, "chatq1c", aid, card.as_bytes(), iv)
}

/// `chatq-` and 24 letters of
/// `HMAC(D, "chatq-down-topic")` mod 32, or None for a key that is not 32
/// bytes.
pub fn down_topic(d: &[u8]) -> Option<String> {
    if d.len() != 32 {
        return None;
    }
    let h = hmac_sha256(d, b"chatq-down-topic");
    let tail: String = h[..24]
        .iter()
        .map(|b| ABC[usize::from(b % 32)] as char)
        .collect();
    Some(format!("chatq-{tail}"))
}

/// 8 letters of `HMAC(D,
/// "chatq-pick:" + aid)` mod 32; None unless D is 32 bytes and the aid is
/// ten of `[a-z2-7]`.
pub fn pick_tag(d: &[u8], aid: &str) -> Option<String> {
    if d.len() != 32 || !sealed_id(aid) {
        return None;
    }
    let h = hmac_sha256(d, format!("chatq-pick:{aid}").as_bytes());
    Some(
        h[..8]
            .iter()
            .map(|b| ABC[usize::from(b % 32)] as char)
            .collect(),
    )
}

pub use chatq_core::random::random_name;

/// The checks every sealed message is opened with, up to the plaintext, in
/// this order: the parts and prefix, the
/// id, the encoding, the key (`key32`: the down opener's own check, which
/// the card's does not make), the MAC in constant time, then the cipher.
fn open(
    message: &str,
    prefix: &str,
    label: &str,
    d: &[u8],
    only: Option<&str>,
    key32: bool,
) -> Result<Vec<u8>, String> {
    let p: Vec<&str> = message.split('.').collect();
    if p.len() != 5 || p[0] != prefix || !sealed_id(p[1]) {
        return Err(format!("not a {prefix} message"));
    }
    if only.is_some_and(|id| id != p[1]) {
        return Err("for another request".into());
    }
    let iv = b64url_decode(p[2]).and_then(|v| <[u8; 16]>::try_from(v).ok());
    let ct = b64url_decode(p[3]).filter(|c| !c.is_empty() && c.len() % 16 == 0);
    let mac = b64url_decode(p[4]).filter(|m| m.len() == 32);
    let (Some(iv), Some(ct), Some(mac)) = (iv, ct, mac) else {
        return Err("bad encoding".into());
    };
    if key32 && d.len() != 32 {
        return Err("no phone paired".into());
    }
    let ks = label_keys(d, label, p[1]);
    let want = hmac_sha256(&ks.mac, p[..4].join(".").as_bytes());
    if !same_bytes(&want, &mac) {
        return Err("the MAC does not match".into());
    }
    aes_decrypt(&ks.enc, &iv, &ct).map_err(|e| format!("could not be decrypted: {e}"))
}

/// For the tests and the
/// round trip: the message trimmed, opened, inflated (`max` bytes at most),
/// read as UTF-8 and as JSON whose `v` is 3 and `ref` its did. The JSON text,
/// or the stage's error.
pub fn open_down(message: &str, d: &[u8], did: Option<&str>, max: usize) -> Result<String, String> {
    let message = message.trim();
    let z = open(message, "chatq3d", "chatq-down:", d, did, true)?;
    let plain = expand(&z, max).ok_or("not raw deflate, or over the size allowed")?;
    let json = String::from_utf8(plain).map_err(|e| format!("could not be read: {e}"))?;
    let o: Value = serde_json::from_str(&json).map_err(|e| format!("could not be read: {e}"))?;
    let id = message.split('.').nth(1).unwrap_or_default();
    // `[string]$o.v -ne '3'`: the number 3, 3.0, "3" and a one-item list all
    // read "3", and the member name is case-blind
    if to_ps_string(get(Some(&o), "v")) != "3" || o["ref"].as_str() != Some(id) {
        return Err("not a version 3 message for this id".into());
    }
    Ok(json)
}

/// The card's JSON text, or
/// None for a card that does not open whole.
pub fn open_card(card: &str, d: &[u8]) -> Option<String> {
    let plain = open(card, "chatq1c", "chatq-card:", d, None, false).ok()?;
    let json = String::from_utf8(plain).ok()?;
    serde_json::from_str::<Value>(&json).ok()?;
    Some(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: [u8; 32] = [7; 32];

    /// Our deflate opened by someone else's inflaters, the page's among them:
    /// a round trip cannot tell a dialect only this crate reads. Skipped with
    /// no node on the PC.
    #[test]
    fn our_deflate_opens_in_nodes_inflaters() {
        const JS: &str = "
const fs = require('fs'), raw = fs.readFileSync(process.argv[1]);
(async () => {
  const want = require('zlib').inflateRawSync(raw);
  const s = new Blob([raw]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
  const got = Buffer.from(await new Response(s).arrayBuffer());
  if (!want.equals(got)) process.exit(3);
  process.stdout.write(got);
})();
";
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/inflate");
        std::fs::create_dir_all(&dir).unwrap();
        let mut x = 12345u32;
        let noise: Vec<u8> = (0..200_000)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
                (x >> 16) as u8
            })
            .collect();
        let sets = [
            "\u{D55C}\u{AE00} answer \u{1F600} ".repeat(50).into_bytes(),
            (0..1_048_576).map(|i| 65 + (i % 7) as u8).collect(),
            noise,
        ];
        for (i, plain) in sets.iter().enumerate() {
            let file = dir.join(format!("{i}.deflate"));
            std::fs::write(&file, compress(plain)).unwrap();
            let out = match std::process::Command::new("node")
                .args(["-e", JS])
                .arg(&file)
                .output()
            {
                Ok(o) => o,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
                Err(e) => panic!("{e}"),
            };
            assert!(out.status.success(), "{i}: {out:?}");
            assert_eq!(&out.stdout, plain, "set {i}");
        }
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// NIST SP 800-38A F.2.5, CBC-AES256.Encrypt, its first block: the
    /// padding block follows, so the whole is two blocks.
    #[test]
    fn aes_matches_nist() {
        let key: [u8; 32] =
            unhex("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4")
                .try_into()
                .unwrap();
        let iv: [u8; 16] = unhex("000102030405060708090a0b0c0d0e0f")
            .try_into()
            .unwrap();
        let pt = unhex("6bc1bee22e409f96e93d7e117393172a");
        let ct = aes_encrypt(&key, &iv, &pt);
        assert_eq!(ct.len(), 32);
        assert_eq!(ct[..16], unhex("f58c4c04d6e5f1ba779eabfb5f7bfbd6")[..]);
        assert_eq!(aes_decrypt(&key, &iv, &ct).unwrap(), pt);
    }

    #[test]
    fn aes_refuses_bad_padding_and_lengths() {
        let key = [1u8; 32];
        let iv = [2u8; 16];
        assert!(aes_decrypt(&key, &iv, &[0; 16]).is_err());
        assert!(aes_decrypt(&key, &iv, &[0; 17]).is_err());
        assert!(aes_decrypt(&key, &iv, &[]).is_err());
    }

    #[test]
    fn the_down_message_opens_both_ways() {
        let json = r#"{"v":3,"ref":"abcdefghij","x":"한글"}"#;
        let m = seal_down(&D, "abcdefghij", json, &[9; 16]).unwrap();
        let p: Vec<&str> = m.split('.').collect();
        assert_eq!((p.len(), p[0], p[1]), (5, "chatq3d", "abcdefghij"));
        assert_eq!(p[2], b64url_encode(&[9; 16]));
        assert_eq!(
            open_down(&m, &D, Some("abcdefghij"), EXPAND_MAX).unwrap(),
            json
        );
        assert_eq!(
            open_down(&format!(" {m}\n"), &D, None, EXPAND_MAX).unwrap(),
            json
        );
        // another id, another key, a changed character, a bomb limit
        assert_eq!(
            open_down(&m, &D, Some("bcdefghijk"), EXPAND_MAX).unwrap_err(),
            "for another request"
        );
        assert_eq!(
            open_down(&m, &[8; 32], None, EXPAND_MAX).unwrap_err(),
            "the MAC does not match"
        );
        assert_eq!(
            open_down(&m, &D[..31], None, EXPAND_MAX).unwrap_err(),
            "no phone paired"
        );
        let mut bad = m.clone().into_bytes();
        bad[20] = if bad[20] == b'A' { b'B' } else { b'A' };
        assert!(open_down(&String::from_utf8(bad).unwrap(), &D, None, EXPAND_MAX).is_err());
        assert!(open_down(&m, &D, None, 5).is_err());
    }

    /// The opener compares `[string]$o.v -ne '3'`, so any
    /// value that reads "3" passes, not only the number.
    #[test]
    fn the_version_is_compared_as_text() {
        let open = |v: &str| {
            let json = format!(r#"{{"v":{v},"ref":"abcdefghij"}}"#);
            let m = seal_down(&D, "abcdefghij", &json, &[9; 16]).unwrap();
            open_down(&m, &D, None, EXPAND_MAX).is_ok()
        };
        for v in ["3", "3.0", r#""3""#, "[3]", "3e0"] {
            assert!(open(v), "{v}");
        }
        for v in ["2", "4", r#""three""#, "true", "null", "[3,3]", "[]"] {
            assert!(!open(v), "{v}");
        }
        // the member name is case-blind too
        let m = seal_down(&D, "abcdefghij", r#"{"V":3,"ref":"abcdefghij"}"#, &[9; 16]).unwrap();
        assert!(open_down(&m, &D, None, EXPAND_MAX).is_ok());
    }

    #[test]
    fn a_down_message_is_refused_with_a_bad_key_or_id() {
        let iv = [0; 16];
        assert_eq!(
            seal_down(&D[..31], "abcdefghij", "{}", &iv).unwrap_err(),
            "the phone's key must be 32 bytes"
        );
        assert_eq!(
            seal_down(&D, "ABCDEFGHIJ", "{}", &iv).unwrap_err(),
            "a message id is 10 of [a-z2-7]"
        );
        // .NET's $ lets one final line feed through
        assert!(seal_down(&D, "abcdefghij\n", "{}", &iv).is_ok());
        assert!(seal_down(&D, "abcdefghij\n\n", "{}", &iv).is_err());
    }

    #[test]
    fn the_card_opens_and_is_not_a_down_message() {
        let card = r#"{"v":1,"t":"Bash"}"#;
        let m = seal_card(&D, "abcdefghij", card, &[3; 16]);
        assert!(m.starts_with("chatq1c.abcdefghij."));
        assert_eq!(open_card(&m, &D).as_deref(), Some(card));
        assert_eq!(open_card(&m, &[8; 32]), None);
        assert!(open_down(&m, &D, None, EXPAND_MAX).is_err());
    }

    #[test]
    fn deflate_round_trips_and_stops_at_its_limit() {
        let text = "a".repeat(5000);
        let z = compress(text.as_bytes());
        assert!(z.len() < 100);
        assert_eq!(expand(&z, 5000).unwrap(), text.as_bytes());
        assert_eq!(expand(&z, 4999), None);
        assert_eq!(expand(&[0x07], 100), None);
        assert_eq!(expand(&compress(b""), 10).unwrap(), b"");
    }

    #[test]
    fn names_topics_and_tags_take_their_letters_mod_32() {
        assert_eq!(random_name(&[0, 1, 25, 26, 31, 32, 255]), "abz27a7");
        let t = down_topic(&D).unwrap();
        assert_eq!(t.len(), 6 + 24);
        assert!(t.starts_with("chatq-"));
        assert_eq!(down_topic(&D[..31]), None);
        assert_eq!(pick_tag(&D, "abcdefghij").unwrap().len(), 8);
        assert_eq!(pick_tag(&D, "abcdefghi"), None);
        assert_eq!(pick_tag(&D[..31], "abcdefghij"), None);
        assert_eq!(pick_tag(&D, "ABCDEFGHIJ"), None);
    }

    /// tests/fixtures/down-vector.json, Node's crypto and zlib: opened here,
    /// the JSON as written.
    #[test]
    fn the_node_made_down_message_opens_as_written() {
        let v: Value =
            serde_json::from_str(include_str!("../../../../tests/fixtures/down-vector.json"))
                .unwrap();
        let s = |k: &str| v[k].as_str().unwrap();
        let d = b64url_decode(s("master")).unwrap();
        let json = open_down(s("message"), &d, Some(s("did")), EXPAND_MAX).unwrap();
        assert_eq!(json, s("payload"));
        assert!(json.contains("yes, commit it \u{D55C}\u{AE00}"));
    }
}
