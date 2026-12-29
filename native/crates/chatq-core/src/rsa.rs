//! The pairing's RSA-2048 key on the system's own crypto: the phone's answer
//! opened by RSA-OAEP with SHA-256 for the hash and for MGF1 and an empty
//! label ([open]), as WebCrypto's `RSA-OAEP-256` seals it, by CNG on Windows
//! and by Security.framework on a Mac. A new pair ([generate]) is made by the
//! same two, into no keychain; elsewhere it is unsupported. The private half
//! is kept in the one JSON form, so a pairing the PowerShell engine began can
//! still be finished.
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
#[cfg(any(windows, target_os = "macos"))]
const NOT_OPENED: &str = "could not be read: it does not open with this pairing's key";

/// The eight fields of a stored key, in the order they are written.
#[cfg(any(windows, target_os = "macos", test))]
const FIELDS: [&str; 8] = ["Modulus", "Exponent", "D", "P", "Q", "DP", "DQ", "InverseQ"];

#[cfg(not(any(windows, target_os = "macos")))]
pub fn generate() -> Result<PairKey, String> {
    Err("Unsupported".into())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn open(_json: &str, _sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    Err("Unsupported".into())
}

#[cfg(target_os = "macos")]
pub use mac::{generate, open};

/// The stored text of `values`, in the order of [FIELDS].
#[cfg(any(windows, target_os = "macos", test))]
fn stored(values: [&[u8]; 8]) -> PairKey {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    // reserved whole first, so no reallocation leaves a copy behind
    let room: usize = values.iter().map(|v| v.len() * 2 + 16).sum();
    let mut json = Zeroizing::new(String::with_capacity(room));
    for (i, (name, value)) in FIELDS.iter().zip(values).enumerate() {
        json.push(if i == 0 { '{' } else { ',' });
        json.push('"');
        json.push_str(name);
        json.push_str("\":\"");
        STANDARD.encode_string(value, &mut json);
        json.push('"');
    }
    json.push('}');
    PairKey {
        modulus: values[0].to_vec(),
        exponent: values[1].to_vec(),
        json,
    }
}

/// The stored key as a PKCS#1 `RSAPrivateKey` in DER, which
/// Security.framework imports, and the modulus's length. It only lays the
/// eight numbers out; .NET's `ExportRSAPrivateKey` writes the same bytes.
#[cfg(any(target_os = "macos", test))]
mod der {
    use super::{FIELDS, PairKey, stored};
    use crate::json;
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde_json::Value;
    use zeroize::Zeroizing;

    /// A tag, the length and the content.
    fn put(out: &mut Vec<u8>, tag: u8, content: &[u8]) {
        out.push(tag);
        let n = content.len();
        if n < 128 {
            out.push(n as u8);
        } else {
            let be = n.to_be_bytes();
            let skip = be.iter().take_while(|b| **b == 0).count();
            out.push(0x80 | (be.len() - skip) as u8);
            out.extend_from_slice(&be[skip..]);
        }
        out.extend_from_slice(content);
    }

    /// An unsigned number as an INTEGER: no leading zeros, but one where the
    /// top bit would read as a sign.
    fn integer(out: &mut Vec<u8>, number: &[u8]) {
        let skip = number.iter().take_while(|b| **b == 0).count();
        let number = &number[skip..];
        let mut content = Zeroizing::new(Vec::with_capacity(number.len() + 1));
        if number.first().is_none_or(|b| *b >= 0x80) {
            content.push(0);
        }
        content.extend_from_slice(number);
        put(out, 0x02, &content);
    }

    /// The content of the DER value of tag `tag` at the front of `at`,
    /// which moves past it.
    fn take<'a>(at: &mut &'a [u8], tag: u8) -> Option<&'a [u8]> {
        let (&found, rest) = at.split_first()?;
        let (&first, mut rest) = rest.split_first()?;
        if found != tag {
            return None;
        }
        let mut len = usize::from(first);
        if first >= 0x80 {
            let count = usize::from(first & 0x7f);
            if count == 0 || count > 4 {
                return None;
            }
            len = 0;
            for _ in 0..count {
                let (&b, after) = rest.split_first()?;
                len = (len << 8) | usize::from(b);
                rest = after;
            }
        }
        let content = rest.get(..len)?;
        *at = &rest[len..];
        Some(content)
    }

    /// A PKCS#1 `RSAPrivateKey`, as Security.framework exports one, as the
    /// stored fields, each as wide as .NET's `ExportParameters` makes it: D
    /// as the modulus, the primes' five half of it. None for anything else.
    pub(super) fn from_pkcs1(der: &[u8]) -> Option<PairKey> {
        let mut at = der;
        let mut body = take(&mut at, 0x30)?;
        if !at.is_empty() || take(&mut body, 0x02)? != [0] {
            return None;
        }
        let mut numbers = [&[][..]; 8];
        for number in &mut numbers {
            let n = take(&mut body, 0x02)?;
            let skip = n.iter().take_while(|b| **b == 0).count();
            *number = &n[skip..];
        }
        if !body.is_empty() {
            return None;
        }
        let n = numbers[0].len();
        let h = n.div_ceil(2);
        let widths = [n, numbers[1].len(), n, h, h, h, h, h];
        let mut wide: Vec<Zeroizing<Vec<u8>>> = Vec::with_capacity(8);
        for (number, width) in numbers.into_iter().zip(widths) {
            let pad = width.checked_sub(number.len())?;
            let mut out = Zeroizing::new(vec![0u8; width]);
            out[pad..].copy_from_slice(number);
            wide.push(out);
        }
        Some(stored(std::array::from_fn(|i| wide[i].as_slice())))
    }

    pub(super) fn pkcs1(text: &str) -> Option<(Zeroizing<Vec<u8>>, usize)> {
        let o: Value = serde_json::from_str(text).ok()?;
        let field = |name: &str| -> Option<Zeroizing<Vec<u8>>> {
            let s = json::get(Some(&o), name)?.as_str()?;
            STANDARD.decode(s).ok().map(Zeroizing::new)
        };
        let mut numbers = Vec::with_capacity(FIELDS.len());
        for value in FIELDS.map(field) {
            numbers.push(value?);
        }
        let n = numbers[0].iter().skip_while(|b| **b == 0).count();
        // reserved whole first, so no reallocation leaves a copy behind
        let room = text.len() + 64;
        let mut body = Zeroizing::new(Vec::with_capacity(room));
        integer(&mut body, &[]); // the version: two primes
        for number in &numbers {
            integer(&mut body, number);
        }
        let mut out = Zeroizing::new(Vec::with_capacity(room));
        put(&mut out, 0x30, &body);
        Some((out, n))
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use super::{NOT_OPENED, PairKey, der};
    use core_foundation::base::TCFType;
    use core_foundation::data::CFData;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::error::CFError;
    use core_foundation::string::CFString;
    use security_framework::key::{Algorithm, GenerateKeyOptions, KeyType, SecKey};
    use security_framework_sys::item::{
        kSecAttrKeyClass, kSecAttrKeyClassPrivate, kSecAttrKeyType, kSecAttrKeyTypeRSA,
    };
    use security_framework_sys::key::SecKeyCreateWithData;
    use zeroize::Zeroizing;

    /// A new RSA-2048 pair from the system's own random source. No place
    /// is named for it, so it goes into no keychain.
    pub fn generate() -> Result<PairKey, String> {
        let mut options = GenerateKeyOptions::default();
        options.set_key_type(KeyType::rsa()).set_size_in_bits(2048);
        let key = SecKey::new(&options).map_err(|e| e.to_string())?;
        let data = key
            .external_representation()
            .ok_or("the key could not be exported")?;
        der::from_pkcs1(data.bytes()).ok_or_else(|| "the exported key is not as expected".into())
    }

    /// The stored key imported, into no keychain, and the modulus's length.
    fn import(text: &str) -> Option<(SecKey, usize)> {
        let (der, n) = der::pkcs1(text)?;
        let data = CFData::from_buffer(&der);
        // SAFETY: the four are Security.framework's own constant strings,
        // which live as long as the process; the get rule retains them.
        let attributes = unsafe {
            CFDictionary::from_CFType_pairs(&[
                (
                    CFString::wrap_under_get_rule(kSecAttrKeyType),
                    CFString::wrap_under_get_rule(kSecAttrKeyTypeRSA),
                ),
                (
                    CFString::wrap_under_get_rule(kSecAttrKeyClass),
                    CFString::wrap_under_get_rule(kSecAttrKeyClassPrivate),
                ),
            ])
        };
        let mut error = std::ptr::null_mut();
        // SAFETY: data and attributes are live across the call, and error is
        // a place for the error it may make.
        let key = unsafe {
            SecKeyCreateWithData(
                data.as_concrete_TypeRef(),
                attributes.as_concrete_TypeRef(),
                &mut error,
            )
        };
        if key.is_null() {
            if !error.is_null() {
                // SAFETY: an error handed out by a Create call is ours to
                // release.
                drop(unsafe { CFError::wrap_under_create_rule(error) });
            }
            return None;
        }
        // SAFETY: a non-null key from a Create call, released by the wrapper.
        Some((unsafe { SecKey::wrap_under_create_rule(key) }, n))
    }

    /// `sealed` opened with the stored key `text`: the plain bytes. It must
    /// be exactly as long as the modulus. Every failure is one text.
    pub fn open(text: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        let decrypt = || {
            let (key, n) = import(text)?;
            if sealed.len() != n {
                return None;
            }
            key.decrypt_data(Algorithm::RSAEncryptionOAEPSHA256, sealed)
                .ok()
                .map(Zeroizing::new)
        };
        decrypt().ok_or_else(|| NOT_OPENED.to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// What the phone's WebCrypto does with the public half.
        fn seal(json: &str, plain: &[u8], how: Algorithm) -> Vec<u8> {
            let (key, _) = import(json).expect("the key imports");
            let public = key.public_key().expect("its public half");
            public.encrypt_data(how, plain).expect("sealed")
        }

        #[test]
        fn a_new_key_opens_what_is_sealed_to_it_and_nothing_else() {
            let (a, b) = (generate().unwrap(), generate().unwrap());
            assert_ne!(a.modulus, b.modulus);
            assert_eq!(a.modulus.len(), 256);
            assert!(a.modulus[0] >= 0x80);
            assert_eq!(a.exponent, [1, 0, 1]);
            assert!(a.json.starts_with("{\"Modulus\""));
            assert_eq!(format!("{a:?}"), "PairKey(<redacted>)");

            let oaep = Algorithm::RSAEncryptionOAEPSHA256;
            let sealed = seal(&a.json, b"an answer", oaep);
            assert_eq!(open(&a.json, &sealed).unwrap().as_slice(), b"an answer");
            let sha1 = seal(&a.json, b"an answer", Algorithm::RSAEncryptionOAEPSHA1);
            for (json, sealed) in [
                (&b.json[..], &sealed[..]),
                (&a.json[..], &sealed[1..]),
                (&a.json[..], &sha1[..]),
                ("{}", &sealed[..]),
            ] {
                assert_eq!(open(json, sealed).unwrap_err(), NOT_OPENED);
            }
        }
    }
}

/// tests/fixtures/pair-pwsh.json: a key, its DER and a message, all made by
/// pwsh's .NET RSA (tests/fixtures/make-pair-pwsh.ps1). Test key only.
#[cfg(test)]
mod pwsh_tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde_json::Value;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../../../tests/fixtures/pair-pwsh.json"))
            .expect("the fixture")
    }

    fn bytes(v: &Value) -> Vec<u8> {
        STANDARD
            .decode(v.as_str().expect("a text"))
            .expect("base64")
    }

    #[test]
    fn the_der_of_a_stored_key_is_dotnets() {
        let f = fixture();
        let (der, n) = super::der::pkcs1(&f["key"].to_string()).expect("laid out");
        assert_eq!(n, 256);
        assert_eq!(der.as_slice(), bytes(&f["pkcs1"]));
        assert!(super::der::pkcs1("{}").is_none());
    }

    #[test]
    fn a_der_key_is_stored_as_dotnet_stores_it() {
        let f = fixture();
        let der = bytes(&f["pkcs1"]);
        let key = super::der::from_pkcs1(&der).expect("read");
        let stored: Value = serde_json::from_str(&key.json).expect("JSON");
        for name in super::FIELDS {
            assert!(stored[name] == f["key"][name], "{name} differs");
        }
        assert_eq!(key.modulus, bytes(&f["key"]["Modulus"]));
        assert_eq!(key.exponent, bytes(&f["key"]["Exponent"]));
        let (back, _) = super::der::pkcs1(&key.json).expect("laid out");
        assert_eq!(back.as_slice(), der);
        for bad in [&der[..der.len() - 1], &[&der[..], &[0]].concat(), &der[1..]] {
            assert!(super::der::from_pkcs1(bad).is_none());
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn what_pwsh_sealed_opens_with_the_key_it_stored() {
        let f = fixture();
        let key = f["key"].to_string();
        let sealed = bytes(&f["sealed"]);
        let plain = super::open(&key, &sealed).expect("opens");
        assert_eq!(plain.as_slice(), f["plain"].as_str().unwrap().as_bytes());
        let mut flipped = sealed.clone();
        flipped[100] ^= 1;
        for bad in [&flipped[..], &sealed[1..]] {
            assert_eq!(super::open(&key, bad).unwrap_err(), super::NOT_OPENED);
        }
        assert_eq!(
            super::open(&key, &bytes(&f["sealedSha1"])).unwrap_err(),
            super::NOT_OPENED
        );
    }
}

#[cfg(windows)]
pub use win::{generate, open};

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use super::{FIELDS, NOT_OPENED, PairKey, stored};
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
        Some(stored([
            modulus, exponent, private, prime1, prime2, exp1, exp2, coeff,
        ]))
    }

    /// `bytes` padded or trimmed at the front to `len`, which leaves the value
    /// alone. None where there is more than zeros to trim.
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

    /// The stored key as CNG imports it, and the modulus's length, by which
    /// the fields are sized.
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

    /// `sealed` opened with the stored key `text` (its JSON): the plain bytes.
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
