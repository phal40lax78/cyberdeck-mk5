//! The pairing's RSA-2048 key on Windows CNG, the system crypto
//! [New-ChatqRsa](src/phone.ps1) uses there: a new pair ([generate]), and the
//! phone's answer opened by RSA-OAEP with SHA-256 for the hash and for MGF1
//! and an empty label ([open]), as WebCrypto's `RSA-OAEP-256` seals it. The
//! private half is kept as [Start-ChatqReplyPairing](src/phone.ps1) writes it
//! and [ConvertTo-ChatqRsaParameters](src/phone.ps1) reads it, so a pairing
//! one engine began the other can finish. Off Windows both functions fail:
//! the Mac's pairing stays PowerShell's.
//!
//! Nothing here logs, and no error says anything of a key.
//! Vector: native/vectors/pair-crypto.json.

use std::fmt;
use zeroize::Zeroizing;

/// A new pairing key. The modulus and exponent go out in the pairing link;
/// `json` is the whole private key, to be kept protected.
pub struct PairKey {
    pub modulus: Vec<u8>,
    pub exponent: Vec<u8>,
    pub json: Zeroizing<String>,
}

/// Nothing of the key.
impl fmt::Debug for PairKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairKey(<redacted>)")
    }
}

/// What [open] says of every failure, so a log tells nothing of where one
/// was.
#[cfg(windows)]
const NOT_OPENED: &str = "could not be read: it does not open with this pairing's key";

/// The eight fields of a stored key, in the order they are written.
#[cfg(windows)]
const FIELDS: [&str; 8] = ["Modulus", "Exponent", "D", "P", "Q", "DP", "DQ", "InverseQ"];

#[cfg(not(windows))]
pub fn generate() -> Result<PairKey, String> {
    Err("Unsupported".into())
}

#[cfg(not(windows))]
pub fn open(_json: &str, _sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    Err("Unsupported".into())
}

#[cfg(windows)]
pub use win::{generate, open};

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use super::{FIELDS, NOT_OPENED, PairKey};
    use crate::json;
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde_json::Value;
    use std::ffi::c_void;
    use windows::Win32::Security::Cryptography::{
        BCRYPT_KEY_HANDLE, BCRYPT_OAEP_PADDING_INFO, BCRYPT_PAD_OAEP, BCRYPT_RSA_ALG_HANDLE,
        BCRYPT_RSAFULLPRIVATE_BLOB, BCRYPT_RSAFULLPRIVATE_MAGIC, BCRYPT_SHA256_ALGORITHM,
        BCryptDecrypt, BCryptDestroyKey, BCryptExportKey, BCryptFinalizeKeyPair,
        BCryptGenerateKeyPair, BCryptImportKeyPair,
    };
    use zeroize::Zeroizing;

    /// `BCRYPT_RSAKEY_BLOB`: six little-endian words ahead of the numbers.
    const HEADER: usize = 24;

    /// A CNG key, destroyed on drop.
    pub(super) struct Key(pub(super) BCRYPT_KEY_HANDLE);

    impl Drop for Key {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: the handle is one CNG gave this guard, destroyed
                // here once.
                let _ = unsafe { BCryptDestroyKey(self.0) };
            }
        }
    }

    /// A new RSA-2048 pair from the system's own random source.
    pub fn generate() -> Result<PairKey, String> {
        let fail = |e: windows::core::Error| e.message();
        let mut key = Key(BCRYPT_KEY_HANDLE::default());
        // SAFETY: the algorithm is CNG's pseudo-handle and key.0 a place for
        // the handle.
        unsafe { BCryptGenerateKeyPair(BCRYPT_RSA_ALG_HANDLE, &mut key.0, 2048, 0) }
            .ok()
            .map_err(fail)?;
        // SAFETY: key.0 is the unfinished pair just made.
        unsafe { BCryptFinalizeKeyPair(key.0, 0) }
            .ok()
            .map_err(fail)?;
        let mut len = 0u32;
        // SAFETY: with no buffer only the length is written, into len.
        unsafe { BCryptExportKey(key.0, None, BCRYPT_RSAFULLPRIVATE_BLOB, None, &mut len, 0) }
            .ok()
            .map_err(fail)?;
        let mut blob = Zeroizing::new(vec![0u8; len as usize]);
        // SAFETY: blob is as long as CNG asked for, and len receives what was
        // written.
        unsafe {
            BCryptExportKey(
                key.0,
                None,
                BCRYPT_RSAFULLPRIVATE_BLOB,
                Some(blob.as_mut_slice()),
                &mut len,
                0,
            )
        }
        .ok()
        .map_err(fail)?;
        let blob = blob
            .get(..len as usize)
            .ok_or("the exported key is cut short")?;
        from_blob(blob).ok_or_else(|| "the exported key is not as expected".into())
    }

    /// The stored fields out of a `BCRYPT_RSAFULLPRIVATE_BLOB`: the header,
    /// then PublicExponent, Modulus, Prime1, Prime2, Exponent1, Exponent2,
    /// Coefficient and PrivateExponent, all big-endian. None unless the
    /// magic is right and the lengths add up to the blob.
    pub(super) fn from_blob(blob: &[u8]) -> Option<PairKey> {
        let word = |i: usize| -> Option<usize> {
            let b = blob.get(i * 4..i * 4 + 4)?;
            Some(u32::from_le_bytes(b.try_into().ok()?) as usize)
        };
        if word(0)? != BCRYPT_RSAFULLPRIVATE_MAGIC.0 as usize {
            return None;
        }
        let (e, n, p, q) = (word(2)?, word(3)?, word(4)?, word(5)?);
        let lens = [e, n, p, q, p, q, p, n];
        let all = lens.iter().try_fold(HEADER, |a, l| a.checked_add(*l))?;
        if all != blob.len() {
            return None;
        }
        let mut at = HEADER;
        let [
            exponent,
            modulus,
            prime1,
            prime2,
            exp1,
            exp2,
            coeff,
            private,
        ] = lens.map(|l| {
            let part = &blob[at..at + l];
            at += l;
            part
        });
        let values = [
            modulus, exponent, private, prime1, prime2, exp1, exp2, coeff,
        ];
        // reserved whole first, so no reallocation leaves a copy behind
        let mut json = Zeroizing::new(String::with_capacity(blob.len() * 2 + 128));
        for (i, (name, value)) in FIELDS.iter().zip(values).enumerate() {
            json.push(if i == 0 { '{' } else { ',' });
            json.push('"');
            json.push_str(name);
            json.push_str("\":\"");
            STANDARD.encode_string(value, &mut json);
            json.push('"');
        }
        json.push('}');
        Some(PairKey {
            modulus: modulus.to_vec(),
            exponent: exponent.to_vec(),
            json,
        })
    }

    /// [Resize-ChatqBigEndian](src/phone.ps1): padded or trimmed at the
    /// front to `len`, which leaves the value alone. None where there is
    /// more than zeros to trim.
    fn resize(bytes: &[u8], len: usize) -> Option<Zeroizing<Vec<u8>>> {
        let mut out = Zeroizing::new(vec![0u8; len]);
        if bytes.len() > len {
            let (extra, rest) = bytes.split_at(bytes.len() - len);
            if extra.iter().any(|b| *b != 0) {
                return None;
            }
            out.copy_from_slice(rest);
        } else {
            out[len - bytes.len()..].copy_from_slice(bytes);
        }
        Some(out)
    }

    /// The stored key as CNG imports it, and the modulus's length, as
    /// [ConvertTo-ChatqRsaParameters](src/phone.ps1) sizes the fields.
    pub(super) fn to_blob(text: &str) -> Option<(Zeroizing<Vec<u8>>, usize)> {
        let o: Value = serde_json::from_str(text).ok()?;
        let field = |name: &str| -> Option<Zeroizing<Vec<u8>>> {
            let s = json::get(Some(&o), name)?.as_str()?;
            STANDARD.decode(s).ok().map(Zeroizing::new)
        };
        let [modulus, exponent, d, p, q, dp, dq, qi] = FIELDS.map(field);
        let modulus = modulus?;
        let zeros = modulus
            .iter()
            .take_while(|b| **b == 0)
            .count()
            .min(modulus.len().checked_sub(1)?);
        let modulus = &modulus[zeros..];
        let n = modulus.len();
        let h = n.div_ceil(2);
        let exponent = exponent?;
        let parts = [
            resize(&p?, h)?,
            resize(&q?, h)?,
            resize(&dp?, h)?,
            resize(&dq?, h)?,
            resize(&qi?, h)?,
            resize(&d?, n)?,
        ];
        let head = [
            BCRYPT_RSAFULLPRIVATE_MAGIC.0,
            u32::try_from(n.checked_mul(8)?).ok()?,
            u32::try_from(exponent.len()).ok()?,
            u32::try_from(n).ok()?,
            u32::try_from(h).ok()?,
            u32::try_from(h).ok()?,
        ];
        let len = HEADER + exponent.len() + n * 2 + h * 5;
        let mut blob = Zeroizing::new(Vec::with_capacity(len));
        blob.extend(head.iter().flat_map(|w| w.to_le_bytes()));
        blob.extend_from_slice(&exponent);
        blob.extend_from_slice(modulus);
        for part in &parts {
            blob.extend_from_slice(part);
        }
        Some((blob, n))
    }

    /// The stored key imported, and the modulus's length.
    pub(super) fn import(text: &str) -> Option<(Key, usize)> {
        let (blob, n) = to_blob(text)?;
        let mut key = Key(BCRYPT_KEY_HANDLE::default());
        // SAFETY: the algorithm is CNG's pseudo-handle, key.0 a place for the
        // handle and blob outlives the call, which only reads it.
        unsafe {
            BCryptImportKeyPair(
                BCRYPT_RSA_ALG_HANDLE,
                None,
                BCRYPT_RSAFULLPRIVATE_BLOB,
                &mut key.0,
                &blob,
                0,
            )
        }
        .ok()
        .ok()?;
        Some((key, n))
    }

    /// `sealed` opened with the stored key `text` (the JSON
    /// [Unprotect-ChatqPairMessage](src/phone.ps1) takes): the plain bytes.
    /// It must be exactly as long as the modulus. Every failure is one text.
    pub fn open(text: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        decrypt(text, sealed).ok_or_else(|| NOT_OPENED.to_string())
    }

    fn decrypt(text: &str, sealed: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        let (key, n) = import(text)?;
        if sealed.len() != n {
            return None;
        }
        let info = BCRYPT_OAEP_PADDING_INFO {
            pszAlgId: BCRYPT_SHA256_ALGORITHM,
            pbLabel: std::ptr::null_mut(),
            cbLabel: 0,
        };
        let mut plain = Zeroizing::new(vec![0u8; n]);
        let mut len = 0u32;
        // SAFETY: key is an imported private key; sealed and plain are slices
        // of the lengths passed; info lives across the call and is the
        // structure BCRYPT_PAD_OAEP takes.
        unsafe {
            BCryptDecrypt(
                key.0,
                Some(sealed),
                Some((&raw const info).cast::<c_void>()),
                None,
                Some(plain.as_mut_slice()),
                &mut len,
                BCRYPT_PAD_OAEP,
            )
        }
        .ok()
        .ok()?;
        plain.truncate(len as usize);
        Some(plain)
    }
}

#[cfg(all(test, windows))]
#[allow(unsafe_code)]
mod tests {
    use super::win::{from_blob, import, to_blob};
    use super::*;
    use std::ffi::c_void;
    use windows::Win32::Security::Cryptography::{
        BCRYPT_OAEP_PADDING_INFO, BCRYPT_PAD_OAEP, BCRYPT_SHA1_ALGORITHM, BCRYPT_SHA256_ALGORITHM,
        BCryptEncrypt,
    };
    use windows::core::PCWSTR;

    /// What the phone's WebCrypto does with the public half.
    fn seal(json: &str, plain: &[u8], hash: PCWSTR) -> Vec<u8> {
        let (key, n) = import(json).expect("the key imports");
        let info = BCRYPT_OAEP_PADDING_INFO {
            pszAlgId: hash,
            pbLabel: std::ptr::null_mut(),
            cbLabel: 0,
        };
        let mut out = vec![0u8; n];
        let mut len = 0u32;
        // SAFETY: key is a live key; plain and out are slices of the lengths
        // passed; info lives across the call.
        unsafe {
            BCryptEncrypt(
                key.0,
                Some(plain),
                Some((&raw const info).cast::<c_void>()),
                None,
                Some(out.as_mut_slice()),
                &mut len,
                BCRYPT_PAD_OAEP,
            )
        }
        .ok()
        .expect("sealed");
        assert_eq!(len as usize, n);
        out
    }

    #[test]
    fn a_new_key_opens_what_is_sealed_to_it_and_nothing_else() {
        let (a, b) = (generate().unwrap(), generate().unwrap());
        assert_ne!(a.modulus, b.modulus);
        assert_eq!(a.modulus.len(), 256);
        assert!(a.modulus[0] >= 0x80);
        assert_eq!(a.exponent, [1, 0, 1]);
        let names: Vec<usize> = ["Modulus", "Exponent", "D", "P", "Q", "DP", "DQ", "InverseQ"]
            .map(|n| a.json.find(&format!("\"{n}\":\"")).expect(n))
            .to_vec();
        assert!(names.is_sorted() && a.json.starts_with("{\"Modulus\""));

        let sealed = seal(&a.json, b"an answer", BCRYPT_SHA256_ALGORITHM);
        assert_eq!(open(&a.json, &sealed).unwrap().as_slice(), b"an answer");
        let no = |json: &str, sealed: &[u8]| {
            assert_eq!(open(json, sealed).unwrap_err(), NOT_OPENED);
        };
        no(&b.json, &sealed);
        no(&a.json, &sealed[1..]);
        no(&a.json, &[&[0u8][..], &sealed].concat());
        let mut flipped = sealed.clone();
        flipped[100] ^= 1;
        no(&a.json, &flipped);
        no(&a.json, &seal(&a.json, b"an answer", BCRYPT_SHA1_ALGORITHM));
        no("{}", &sealed);
        no("not json", &sealed);
    }

    #[test]
    fn a_blob_that_does_not_add_up_is_refused() {
        let a = generate().unwrap();
        let (blob, n) = to_blob(&a.json).unwrap();
        assert_eq!(n, 256);
        // to_blob lays the fields out as the export does
        assert!(from_blob(&blob).is_some());
        assert!(from_blob(&blob[..blob.len() - 1]).is_none());
        assert!(from_blob(&[&blob[..], &[0]].concat()).is_none());
        let mut magic = blob.to_vec();
        magic[0] ^= 1;
        assert!(from_blob(&magic).is_none());
        assert!(from_blob(&blob[..10]).is_none());
    }

    #[test]
    fn a_new_key_is_never_shown() {
        let a = generate().unwrap();
        assert_eq!(format!("{a:?}"), "PairKey(<redacted>)");
    }
}
