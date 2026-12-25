// The link frame (desk-device-spec 6.2), one format on both carriers,
// little-endian: u32 length of what follows, a kind byte, and the rest. No
// crypto here (seal.h). Every limit is on the length field, so a frame is
// refused before its bytes are taken in. The PC's twin is
// native/overlay/src/device/frame.rs; native/vectors/device-link.json holds
// both to the same bytes.
#pragma once

#include <stddef.h>
#include <stdint.h>

// not "link": that is a POSIX function
namespace cqlink {

constexpr uint8_t kKindClear = 0;
constexpr uint8_t kKindJson = 1;
constexpr uint8_t kKindFile = 2;

// a sealed frame's length beyond its ciphertext: kind, counter, iv and MAC
constexpr uint32_t kSealOver = 57;
// before `ready`: a clear frame, at most this long
constexpr uint32_t kClearMax = 512;

constexpr size_t kBodyPcMax = 65536;
constexpr size_t kBodyDevMax = 8192;
constexpr size_t kBodyFileMax = 4096;

// PKCS7 always adds a byte, so a body of a whole block gets one block more
constexpr uint32_t sealedMax(size_t body) { return kSealOver + static_cast<uint32_t>((body / 16 + 1) * 16); }

constexpr uint32_t kPcJsonMax = sealedMax(kBodyPcMax);
constexpr uint32_t kDevJsonMax = sealedMax(kBodyDevMax);
constexpr uint32_t kFileMax = sealedMax(kBodyFileMax);
static_assert(kPcJsonMax == 65609 && kDevJsonMax == 8265 && kFileMax == 4169, "spec 6.2's limits");

// bytes that stop coming for this long inside a frame end the session
constexpr uint32_t kStallMs = 2000;

enum class From : uint8_t { Pc, Device };

// Why a session ends. No protocol case is answered; the word is for the log
// and the vectors.
enum class End : uint8_t {
  None,  // it has not
  Closed,
  Stall,
  Limit,
  Kind,
  Blocks,
  Mac,
  Counter,
  Padding,
  Json,
  Nonce,
  V,
  Proof,
  Unpaired,
  Deadline,
  Silence,
  Bye,
  Failed,  // this side: no memory, or mbedTLS refused
  Io,      // the carrier would not take the bytes
  Packet,  // a Bluetooth packet out of step (packets.h)
};

const char* endWord(End e);

// The length alone: the 512 of a clear frame, before the kind byte is there.
End checkLen(uint32_t len, bool ready);
// Length and kind: allowed here, within its limit, and a sealed frame's
// ciphertext a whole, non-zero number of blocks.
End checkKind(uint32_t len, uint8_t kind, From from, bool ready);

// u32le(1 + n) || 0 || body; the bytes written, or 0 if `out` is too small.
size_t clearFrame(const uint8_t* body, size_t n, uint8_t* out, size_t cap);

// Takes a stream's bytes in, a frame at a time, into a buffer of the
// caller's: the kind byte and everything after it.
class FrameReader {
 public:
  void setBuffer(uint8_t* buf, size_t cap);
  // Takes up to `n` bytes, never past the frame's end. Not End::None: the
  // session ends and the reader is not used again.
  End feed(const uint8_t* data, size_t n, size_t& used, From from, bool ready);
  bool done() const { return headGot_ == 4 && got_ != 0 && got_ == len_; }
  // some of a frame is here and not all of it: the stall rule applies
  bool midFrame() const { return headGot_ != 0 && !done(); }
  const uint8_t* frame() const { return buf_; }  // kind, then the rest
  size_t size() const { return len_; }
  void next() { headGot_ = 0, got_ = 0, len_ = 0; }

 private:
  uint8_t* buf_ = nullptr;
  size_t cap_ = 0;
  uint8_t head_[4] = {};
  size_t headGot_ = 0;
  size_t got_ = 0;
  uint32_t len_ = 0;
};

}  // namespace cqlink
