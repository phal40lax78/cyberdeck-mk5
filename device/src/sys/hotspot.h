// A new WiFi from a phone, with no cable: the board's own hotspot for a few
// minutes, with one page on it that lists the networks and takes a password. It
// adds a network and nothing else. The link task runs it, in place of the link;
// the loop task shows view(), saves what joined and says so with saved().
#pragma once

#include <Arduino.h>

#include "nvs.h"
#include "wifi.h"

namespace spot {

enum class Step : uint8_t {
  Off,
  Looking,  // for the networks around, before the hotspot is up
  Open,
  Trying,   // the network the phone named
  Joined,
  Failed,   // the hotspot did not start: `why`
};

struct View {
  Step step;
  bool phone;      // one is on the hotspot
  bool asked;      // and has had the page, whole
  char name[12];   // the hotspot's, and its password: new ones each time
  char pass[13];
  char ssid[33];   // the last one tried, "" before one
  wlan::State met; // what that try met, Joined too; None while it goes on, or for no word of ours
  uint8_t reason;  // the core's number for it, 0 for none
  bool unsaved;    // it joined, and the board could not keep it
  const char* why; // Failed: what did not start
};

// Link task only.
void open();
void close();
bool on();
void poll();

// Any task.
void view(View& out);
// The network that joined, once; the caller wipes it, and tells how the saving went.
// Only then is it said to have joined.
bool take(store::Net& out);
void saved(bool ok);

extern const char kUrl[];  // the page's

}  // namespace spot
