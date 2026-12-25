// The Bluetooth carrier's packets (spec 6.1): a link frame cut to what one GATT
// write or notification holds, and put together again. Each packet starts with
// one byte: bit 7 on a frame's first, bit 6 on its last, bits 0 to 5 a number
// from 0, one more per packet in each direction, 63 then 0. The PC's twin is
// native/overlay/src/device/packets.rs; native/vectors/device-ble.json holds
// both to the same bytes.
//
// A packet's bytes go to the session as they come, not once the frame is
// whole: its FrameReader has the limits and the stall rule.
#pragma once

#include <stddef.h>
#include <stdint.h>
#include <string.h>

namespace cqlink {

// the smallest packet there is, and the largest: GATT's own limit on a value
constexpr size_t kRoomMin = 20;
constexpr size_t kRoomMax = 512;

// the bytes a packet may have on a connection of this ATT size
constexpr size_t packetRoom(size_t mtu) {
  return mtu < kRoomMin + 3 ? kRoomMin : mtu > kRoomMax + 3 ? kRoomMax : mtu - 3;
}

constexpr uint8_t kPacketFirst = 0x80, kPacketLast = 0x40, kPacketNumber = 0x3F;

class Cutter {
 public:
  // The next packet of the frame, from `at`, which moves on; its bytes in `out`,
  // which has `room`.
  size_t next(const uint8_t* frame, size_t n, size_t& at, uint8_t* out, size_t room) {
    size_t take = room - 1;
    if (take > n - at) take = n - at;
    out[0] = number_ | (at == 0 ? kPacketFirst : 0) | (at + take == n ? kPacketLast : 0);
    memcpy(out + 1, frame + at, take);
    number_ = (number_ + 1) & kPacketNumber;
    at += take;
    return take + 1;
  }

 private:
  uint8_t number_ = 0;
};

class Joiner {
 public:
  // Whether the packet is in step: the frame's bytes are then all of it after
  // the first. False ends the session, and the joiner is not used again.
  bool take(const uint8_t* packet, size_t size) {
    if (size < 2) return false;
    const bool first = packet[0] & kPacketFirst, last = packet[0] & kPacketLast;
    const uint8_t* b = packet + 1;
    const size_t n = size - 1;
    if ((packet[0] & kPacketNumber) != number_ || first != (left_ == 0)) return false;
    if (first) {
      if (n < 4) return false;
      left_ = 4 + (static_cast<uint64_t>(b[0]) | static_cast<uint64_t>(b[1]) << 8 |
                   static_cast<uint64_t>(b[2]) << 16 | static_cast<uint64_t>(b[3]) << 24);
    }
    // the last packet is the one that fills the frame, and only that one
    if (n > left_ || last != (n == left_)) return false;
    left_ -= n;
    number_ = (number_ + 1) & kPacketNumber;
    return true;
  }

 private:
  uint8_t number_ = 0;
  uint64_t left_ = 0;  // what the open frame still lacks, 0 with none open
};

}  // namespace cqlink
