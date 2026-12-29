// The device's settings in NVS, namespace `chatq` (spec 10.4), in the clear
// (Deferred: DEFERRED.md "The desk device keeps its keys and WiFi password in the clear").
// Nothing here is ever logged. Only the loop task writes; any task
// may read, each getting a copy.
#pragma once

#include <Arduino.h>

#include "../link/snap.h"
#include "rounds.h"

namespace store {

// forget() leaves `minfw`, `skin`, `look`, `bright`, `anim`, `night`,
// `rest`, `chime` and `face`.
struct Config {
  char id[11];  // "" when not paired
  uint8_t key[32];
  uint8_t akey[32];
  char host[cqlink::textSize(cqlink::kHostChars)];  // the PC's name
  bool paired() const { return id[0] != 0; }
};

// A WiFi network; an empty ssid is an unused place.
struct Net {
  char ssid[33];
  char pass[65];
};
constexpr int kNets = rounds::kMost;

// Read once, before any other call.
void begin();

// A copy: the caller wipes it (cqlink::wipe) when done.
void get(Config& out);
bool paired();
// The networks kept, newest first, and how many: the caller wipes the copy.
int nets(Net (&out)[kNets]);

// The id goes last, so a write cut short leaves the device not paired.
bool savePairing(const char* id, const uint8_t key[32], const uint8_t akey[32], const char* host);
// Adds one at the front: its name again replaces it, a fifth drops the last.
bool saveWifi(const char* ssid, const char* pass);
bool saveHost(const char* host);
// The panel's brightness, 5 to 100; 60 before one is saved.
int bright();
bool saveBright(int percent);
// Whether the screens move and blink; they do before one is saved.
bool anim();
bool saveAnim(bool on);
// Settings that are one number each, with what they are before one is saved.
enum class Num : uint8_t {
  Night,    // dimmed from this hour, 20 to 24, until 7; 0 never. 0
  Rest,     // the screen off after so many minutes, 0 never, -1 as the PC's cfg says. -1
  Carrier,  // one of the three below. kAuto
  Chime,    // how loud in percent, 0 none. 0
  Face,     // the clock in place of a dark screen: one of the three below. kNever
};
constexpr int kAuto = 0, kWifi = 1, kBle = 2;
constexpr int kNever = 0, kPlugged = 1, kAlways = 2;
int num(Num which);
bool saveNum(Num which, int value);
// The pack last worn, for the time before the PC is there; "" before one.
void skin(char* out, size_t cap);
bool saveSkin(const char* id);
// The PC's theme last worn, for the time before the PC is there (Panel view); false before one.
bool look(cqlink::Look& out);
bool saveLook(const cqlink::Look& look);
// The newest firmware that has run its first minute here (sys/guard.h); "" before one.
void minFw(char* out, size_t cap);
bool saveMinFw(const char* fw);
// The pairing and the WiFi settings (spec 7.3).
void forget();

}  // namespace store
