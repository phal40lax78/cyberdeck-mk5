#include "seal.h"

#include <mbedtls/aes.h>
#include <mbedtls/md.h>
#include <mbedtls/platform_util.h>
#include <stdio.h>
#include <string.h>

#include <initializer_list>

namespace cqlink {

namespace {

struct Part {
  const void* data;
  size_t n;
};

Part text(const char* s) { return {s, strlen(s)}; }

// HMAC-SHA256 over the parts, one after the other. Every key here is 32 bytes.
bool hmac(const uint8_t key[32], std::initializer_list<Part> parts, uint8_t out[32]) {
  mbedtls_md_context_t c;
  mbedtls_md_init(&c);
  bool ok = mbedtls_md_setup(&c, mbedtls_md_info_from_type(MBEDTLS_MD_SHA256), 1) == 0 &&
            mbedtls_md_hmac_starts(&c, key, 32) == 0;
  for (const Part& p : parts) ok = ok && mbedtls_md_hmac_update(&c, static_cast<const uint8_t*>(p.data), p.n) == 0;
  ok = ok && mbedtls_md_hmac_finish(&c, out) == 0;
  mbedtls_md_free(&c);
  return ok;
}

// `in` and `out` may be the same buffer. In pieces, through the stack: given
// PSRAM, the AES hardware's driver asks for internal RAM of the text's own size,
// and with Bluetooth up there may be none.
bool cbc(const uint8_t key[32], bool encrypt, const uint8_t iv[16], const uint8_t* in, uint8_t* out, size_t n) {
  mbedtls_aes_context c;
  mbedtls_aes_init(&c);
  uint8_t chain[16];  // mbedTLS overwrites the iv it is given
  memcpy(chain, iv, 16);
  const int set = encrypt ? mbedtls_aes_setkey_enc(&c, key, 256) : mbedtls_aes_setkey_dec(&c, key, 256);
  alignas(16) uint8_t piece[512];
  bool ok = set == 0;
  for (size_t at = 0; ok && at < n; at += sizeof(piece)) {
    const size_t some = n - at < sizeof(piece) ? n - at : sizeof(piece);
    memcpy(piece, in + at, some);
    ok = mbedtls_aes_crypt_cbc(&c, encrypt ? MBEDTLS_AES_ENCRYPT : MBEDTLS_AES_DECRYPT, some, chain, piece, piece) == 0;
    memcpy(out + at, piece, some);
  }
  wipe(piece, sizeof(piece));
  mbedtls_aes_free(&c);
  return ok;
}

void le(uint8_t* out, uint64_t v, int bytes) {
  for (int i = 0; i < bytes; i++) out[i] = static_cast<uint8_t>(v >> (8 * i));
}

const char kB64[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

size_t fit(int wrote, size_t cap) { return wrote > 0 && static_cast<size_t>(wrote) < cap ? wrote : 0; }

}  // namespace

bool sameBytes(const uint8_t* a, const uint8_t* b, size_t n) {
  volatile uint8_t diff = 0;
  for (size_t i = 0; i < n; i++) diff = diff | (a[i] ^ b[i]);
  return diff == 0;
}

void wipe(void* p, size_t n) { mbedtls_platform_zeroize(p, n); }

bool b64urlDecode(const char* s, uint8_t* out, size_t want) {
  if (!s || strlen(s) != (want * 4 + 2) / 3) return false;
  uint32_t acc = 0;
  int bits = 0;
  for (; *s; s++) {
    const char* at = strchr(kB64, *s);
    if (!at) return false;
    acc = acc << 6 | static_cast<uint32_t>(at - kB64);
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      *out++ = static_cast<uint8_t>(acc >> bits);
    }
  }
  // the spare bits of the last character are zero, as the PC's decoder holds
  return (acc & ((1u << bits) - 1)) == 0;
}

void b64urlEncode(const uint8_t* in, size_t n, char* out) {
  uint32_t acc = 0;
  int bits = 0;
  for (size_t i = 0; i < n; i++) {
    acc = acc << 8 | in[i];
    bits += 8;
    while (bits >= 6) {
      bits -= 6;
      *out++ = kB64[(acc >> bits) & 63];
    }
  }
  if (bits) *out++ = kB64[(acc << (6 - bits)) & 63];
  *out = 0;
}

size_t welcomeBody(const uint8_t nd[16], char* out, size_t cap) {
  char b[23];
  b64urlEncode(nd, 16, b);
  return fit(snprintf(out, cap, "{\"t\":\"welcome\",\"v\":1,\"nd\":\"%s\"}", b), cap);
}

size_t proofBody(const uint8_t proof[32], char* out, size_t cap) {
  char b[44];
  b64urlEncode(proof, 32, b);
  return fit(snprintf(out, cap, "{\"t\":\"proof\",\"p\":\"%s\"}", b), cap);
}

bool derive(const uint8_t key[32], const uint8_t* h, size_t hn, const uint8_t* w, size_t wn, Derived& d) {
  uint8_t lh[4], lw[4];
  le(lh, hn, 4);
  le(lw, wn, 4);
  // T = u32le(len H) || H || u32le(len W) || W
  const Part t1{lh, 4}, t2{h, hn}, t3{lw, 4}, t4{w, wn};
  return hmac(key, {text("chatq-link-auth")}, d.ka) &&
         hmac(key, {text("chatq-link-key"), t1, t2, t3, t4}, d.ks) &&
         hmac(d.ka, {text("dev"), t1, t2, t3, t4}, d.devProof) &&
         hmac(d.ka, {text("pc"), t1, t2, t3, t4}, d.pcProof) && hmac(d.ks, {text("enc:pc")}, d.pc.enc) &&
         hmac(d.ks, {text("mac:pc")}, d.pc.mac) && hmac(d.ks, {text("enc:dev")}, d.dev.enc) &&
         hmac(d.ks, {text("mac:dev")}, d.dev.mac);
}

size_t sealAnswer(const uint8_t akey[32], const char* prefix, const char* label, const char* mid,
                  const uint8_t iv[16], const uint8_t* body, size_t n, char* out, size_t cap) {
  uint8_t c[544];
  const size_t ct = (n / 16 + 1) * 16;
  // prefix, mid and four dots; iv, ciphertext and MAC as b64url; a NUL
  if (ct > sizeof(c) || strlen(prefix) + strlen(mid) + 4 + 22 + (ct * 4 + 2) / 3 + 43 + 1 > cap) return 0;
  uint8_t k[32], enc[32], mac[32], tag[32];
  memcpy(c, body, n);
  memset(c + n, static_cast<int>(ct - n), ct - n);  // PKCS7
  const bool ok = hmac(akey, {text(label), text(mid)}, k) && hmac(k, {text("enc")}, enc) &&
                  hmac(k, {text("mac")}, mac) && cbc(enc, true, iv, c, c, ct);
  size_t at = 0;
  if (ok) {
    at = snprintf(out, cap, "%s.%s.", prefix, mid);
    b64urlEncode(iv, 16, out + at);
    at += strlen(out + at);
    out[at++] = '.';
    b64urlEncode(c, ct, out + at);
    at += strlen(out + at);
    if (hmac(mac, {{out, at}}, tag)) {
      out[at++] = '.';
      b64urlEncode(tag, 32, out + at);
      at += strlen(out + at);
    } else {
      at = 0;
    }
  }
  wipe(k, sizeof(k));
  wipe(enc, sizeof(enc));
  wipe(mac, sizeof(mac));
  wipe(c, sizeof(c));
  return at;
}

size_t sealFrame(const Way& way, uint8_t kind, uint64_t counter, const uint8_t iv[16], const uint8_t* body,
                 size_t n, uint8_t* out, size_t cap) {
  // length(4) kind(1) counter(8) iv(16) ciphertext MAC(32)
  if (n > kBodyPcMax) return 0;
  const size_t ct = (n / 16 + 1) * 16;
  const size_t total = 4 + kSealOver + ct;
  if (total > cap) return 0;
  le(out, kSealOver + ct, 4);
  out[4] = kind;
  le(out + 5, counter, 8);
  memcpy(out + 13, iv, 16);
  uint8_t* c = out + 29;
  memcpy(c, body, n);
  memset(c + n, static_cast<int>(ct - n), ct - n);  // PKCS7
  if (!cbc(way.enc, true, iv, c, c, ct)) return 0;
  if (!hmac(way.mac, {{out + 4, 1 + 8 + 16 + ct}}, c + ct)) return 0;
  return total;
}

End openFrame(const Way& way, const uint8_t* frame, size_t len, uint64_t expect, uint8_t* plain, size_t cap,
              size_t& plainLen) {
  plainLen = 0;
  if (len == 0 || frame[0] == kKindClear) return End::Kind;
  const size_t ct = len > kSealOver ? len - kSealOver : 0;
  if (ct == 0 || ct % 16 != 0) return End::Blocks;
  if (ct > cap) return End::Limit;
  uint8_t tag[32];
  if (!hmac(way.mac, {{frame, len - 32}}, tag)) return End::Failed;
  if (!sameBytes(tag, frame + len - 32, 32)) return End::Mac;
  uint64_t counter = 0;
  for (int i = 0; i < 8; i++) counter |= static_cast<uint64_t>(frame[1 + i]) << (8 * i);
  if (counter != expect) return End::Counter;
  if (!cbc(way.enc, false, frame + 9, frame + 25, plain, ct)) return End::Failed;
  // the MAC has passed, so this need not run in constant time
  const uint8_t pad = plain[ct - 1];
  if (pad == 0 || pad > 16) return End::Padding;
  for (size_t i = 1; i <= pad; i++) {
    if (plain[ct - i] != pad) return End::Padding;
  }
  plainLen = ct - pad;
  return End::None;
}

}  // namespace cqlink
