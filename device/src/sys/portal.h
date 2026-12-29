// What a phone on the board's own hotspot sends, read: one HTTP request, one
// DNS question. No Arduino here: the vectors build tests it
// (test/vectors_main.cpp). The sockets are hotspot.cpp's.
#pragma once

#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include <strings.h>

namespace portal {

constexpr size_t kRequestMost = 2048;  // a phone's own headers are about 500 bytes

struct Request {
  bool post;
  char path[32];   // up to a `?`
  char host[32];   // with no port; "" without one, or with one too long to be ours
  const char* body;
  size_t size;
};

enum class Got : uint8_t { More, Whole, Bad };

// The value of a header in `head`, which ends at `end`; null without it.
inline const char* header(const char* head, const char* end, const char* name) {
  const size_t n = strlen(name);
  for (const char* p = head; p < end;) {
    const char* eol = static_cast<const char*>(memchr(p, 0x0D, end - p));
    if (!eol) eol = end;
    if (static_cast<size_t>(eol - p) > n && p[n] == 0x3A && !strncasecmp(p, name, n)) {
      p += n + 1;
      while (p < eol && *p == 0x20) p++;
      return p;
    }
    p = eol + 2;
  }
  return nullptr;
}

// `text` holds `n` bytes and a zero after them.
inline Got read(const char* text, size_t n, Request& out) {
  out = Request{};
  const char* split = strstr(text, "\r\n\r\n");
  if (!split) return n >= kRequestMost ? Got::Bad : Got::More;
  out.post = !strncmp(text, "POST ", 5);
  if (!out.post && strncmp(text, "GET ", 4)) return Got::Bad;
  const char* path = text + (out.post ? 5 : 4);
  const size_t pathLen = strcspn(path, " ?\r");
  if (*path != 0x2F) return Got::Bad;
  // one too long is none of ours: it is sent to the page
  if (pathLen < sizeof(out.path)) memcpy(out.path, path, pathLen);
  const char* line = strstr(text, "\r\n") + 2;
  if (const char* host = header(line, split, "Host")) {
    const size_t len = strcspn(host, ":\r");
    if (len < sizeof(out.host)) memcpy(out.host, host, len);
  }
  out.body = split + 4;
  size_t want = 0;
  if (const char* len = header(line, split, "Content-Length")) {
    for (; *len >= 0x30 && *len <= 0x39; len++) {
      want = want * 10 + (*len - 0x30);
      if (want > kRequestMost) return Got::Bad;
    }
  }
  const size_t head = out.body - text;
  if (head + want > kRequestMost) return Got::Bad;
  if (n < head + want) return Got::More;
  out.size = want;
  return Got::Whole;
}

// The answer to a DNS question: every name is at `ip`, so the phone finds that
// it has no way out and opens the page. 0: nothing to say.
inline size_t dns(const uint8_t* in, size_t n, const uint8_t ip[4], uint8_t* out, size_t cap) {
  if (n < 17 || (in[2] & 0x80) || in[4] || in[5] != 1) return 0;
  size_t at = 12;
  while (at < n && in[at]) {
    if (in[at] > 63) return 0;
    at += in[at] + 1;
  }
  if (at + 5 > n) return 0;
  const bool a = !in[at + 1] && in[at + 2] == 1;
  at += 5;
  if (at + 16 > cap) return 0;
  memcpy(out, in, at);
  out[2] = 0x84 | (in[2] & 1);
  out[3] = 0;
  memset(out + 6, 0, 6);
  if (!a) return at;  // no IPv6 here: the name is there, with no address of that kind
  out[7] = 1;
  const uint8_t rest[12] = {0xC0, 12, 0, 1, 0, 1, 0, 0, 0, 0, 0, 4};
  memcpy(out + at, rest, 12);
  memcpy(out + at + 12, ip, 4);
  return at + 16;
}

}  // namespace portal
