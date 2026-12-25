// The handshake's keys and proofs, and the sealed frames (desk-device-spec
// 6.3): HMAC-SHA256 and AES-256-CBC with PKCS7 through mbedTLS 3, encrypt
// then MAC. The PC's twin is native/overlay/src/device/seal.rs.
// Deferred: DEFERRED.md "A recorded desk device session can be read by whoever gets its key"
#pragma once

#include "frame.h"

namespace cqlink {

// one direction's keys
struct Way {
  uint8_t enc[32];
  uint8_t mac[32];
};

// what both sides work out from L and the bytes of `hello` and `welcome`
struct Derived {
  uint8_t ka[32];
  uint8_t ks[32];
  uint8_t devProof[32];
  uint8_t pcProof[32];
  Way pc;   // PC to device
  Way dev;  // device to PC
};

// `h` and `w` are the two bodies as they went on the wire.
bool derive(const uint8_t key[32], const uint8_t* h, size_t hn, const uint8_t* w, size_t wn, Derived& out);

// constant time over `n`
bool sameBytes(const uint8_t* a, const uint8_t* b, size_t n);
// a zeroing the compiler may not drop
void wipe(void* p, size_t n);

// Exactly `want` bytes of unpadded b64url, or false.
bool b64urlDecode(const char* text, uint8_t* out, size_t want);
// Unpadded b64url and a NUL; `out` needs (n * 4 + 2) / 3 + 1.
void b64urlEncode(const uint8_t* in, size_t n, char* out);

// The device's two handshake bodies, written by hand: their bytes are what
// the proofs cover. The length, or 0 if `out` is too small.
size_t welcomeBody(const uint8_t nd[16], char* out, size_t cap);
size_t proofBody(const uint8_t proof[32], char* out, size_t cap);

// An answer as the phone seals one (spec 8.5), under `akey`:
// prefix.mid.iv.ciphertext.MAC, the last three b64url. The length, or 0 if
// `out` is too small.
size_t sealAnswer(const uint8_t akey[32], const char* prefix, const char* label, const char* mid,
                  const uint8_t iv[16], const uint8_t* body, size_t n, char* out, size_t cap);

// A whole sealed frame, length field first, into `out`; its size, or 0.
size_t sealFrame(const Way& way, uint8_t kind, uint64_t counter, const uint8_t iv[16], const uint8_t* body,
                 size_t n, uint8_t* out, size_t cap);

// A sealed frame as FrameReader holds it (kind, counter, iv, ciphertext,
// MAC). Checked in this order: whole blocks; the MAC, before anything is
// decrypted; the counter; the padding. `plain` needs len - kSealOver bytes.
End openFrame(const Way& way, const uint8_t* frame, size_t len, uint64_t expect, uint8_t* plain, size_t cap,
              size_t& plainLen);

}  // namespace cqlink
