#include "frame.h"

#include <string.h>

namespace cqlink {

const char* endWord(End e) {
  switch (e) {
    case End::None: return "none";
    case End::Closed: return "closed";
    case End::Stall: return "stall";
    case End::Limit: return "limit";
    case End::Kind: return "kind";
    case End::Blocks: return "blocks";
    case End::Mac: return "mac";
    case End::Counter: return "counter";
    case End::Padding: return "padding";
    case End::Json: return "json";
    case End::Nonce: return "nonce";
    case End::V: return "v";
    case End::Proof: return "proof";
    case End::Unpaired: return "unpaired";
    case End::Deadline: return "deadline";
    case End::Silence: return "silence";
    case End::Bye: return "bye";
    case End::Failed: return "failed";
    case End::Io: return "io";
    case End::Packet: return "packet";
  }
  return "?";
}

End checkLen(uint32_t len, bool ready) {
  // a length of 0 holds not even a kind byte
  if (len == 0) return End::Kind;
  if (!ready && len > kClearMax) return End::Limit;
  return End::None;
}

End checkKind(uint32_t len, uint8_t kind, From from, bool ready) {
  const End e = checkLen(len, ready);
  if (e != End::None) return e;
  uint32_t max;
  if (kind == kKindClear && !ready) {
    return End::None;  // the handshake
  } else if (kind == kKindJson && ready) {
    max = from == From::Pc ? kPcJsonMax : kDevJsonMax;
  } else if (kind == kKindFile && ready && from == From::Pc) {
    max = kFileMax;  // files go to the device, never from it
  } else {
    return End::Kind;
  }
  if (len > max) return End::Limit;
  const uint32_t ct = len > kSealOver ? len - kSealOver : 0;
  if (ct == 0 || ct % 16 != 0) return End::Blocks;
  return End::None;
}

size_t clearFrame(const uint8_t* body, size_t n, uint8_t* out, size_t cap) {
  if (cap < 5 || n > cap - 5) return 0;
  const uint32_t len = static_cast<uint32_t>(n + 1);
  for (int i = 0; i < 4; i++) out[i] = static_cast<uint8_t>(len >> (8 * i));
  out[4] = kKindClear;
  memcpy(out + 5, body, n);
  return 5 + n;
}

void FrameReader::setBuffer(uint8_t* buf, size_t cap) {
  buf_ = buf;
  cap_ = cap;
  next();
}

End FrameReader::feed(const uint8_t* data, size_t n, size_t& used, From from, bool ready) {
  used = 0;
  while (used < n && !done()) {
    if (headGot_ < 4) {
      head_[headGot_++] = data[used++];
      if (headGot_ < 4) continue;
      len_ = static_cast<uint32_t>(head_[0]) | static_cast<uint32_t>(head_[1]) << 8 |
             static_cast<uint32_t>(head_[2]) << 16 | static_cast<uint32_t>(head_[3]) << 24;
      const End e = checkLen(len_, ready);
      if (e != End::None) return e;
    } else if (got_ == 0) {
      const uint8_t kind = data[used++];
      const End e = checkKind(len_, kind, from, ready);
      if (e != End::None) return e;
      if (len_ > cap_) return End::Limit;
      buf_[got_++] = kind;
    } else {
      size_t take = len_ - got_;
      if (take > n - used) take = n - used;
      memcpy(buf_ + got_, data + used, take);
      got_ += take;
      used += take;
    }
  }
  return End::None;
}

}  // namespace cqlink
