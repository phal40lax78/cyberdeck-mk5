// The Bluetooth carrier (spec 6.1): one GATT service with a characteristic each
// way, one connection, no pairing. The link task (tcp.cpp) owns all of it and
// takes what came with poll(); the NimBLE host's task only fills the queue.
//
// The radio takes 42 KB of internal RAM while it is up, so it is started when
// WiFi does not reach the PC, and stopped once it does.
#pragma once

#include <stddef.h>
#include <stdint.h>

namespace cqlink {
namespace ble {

// Advertise as `name`. False: too little memory, or the radio would not start.
bool start(const char* name);
void stop();
bool up();

enum class What : uint8_t { None, Opened, Packet, Closed };

// The next thing that happened. Opened: a PC listens, and its handshake's time
// starts; Closed comes before the next Opened. Packet: `size` bytes at `data`, good until
// the next call.
What poll(const uint8_t*& data, size_t& size);

// One whole frame to the PC that opened; false when it is gone or takes nothing.
bool send(const uint8_t* frame, size_t n);
// Let the PC that opened go.
void close();

// for the `net` command: "off", "waiting" or "connected"
const char* word();

}  // namespace ble
}  // namespace cqlink
