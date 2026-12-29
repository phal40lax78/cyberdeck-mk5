// WiFi as a station (spec 8.2, 10.3): the core's auto-reconnect off and our
// own with backoff, and the five states read from the disconnect reasons. The
// radio is 2.4 GHz only. Not named `wifi`: the core has a WiFi.h, and Windows
// file names have no case.
#pragma once

#include <Arduino.h>

#include "nvs.h"

namespace wlan {

enum class State : uint8_t { None, Connecting, Joined, WrongPassword, NoNetwork, NoAddress };

// Station mode, which also turns the radio on: call before the first code is
// made (spec 10.2, random bytes).
void begin();

// The networks to be on, newest first; 0 for none. The same list while joined
// changes nothing. Link task only, as poll() is.
void use(const store::Net* nets, int count);
void poll();

// any task
State state();
bool joining();  // an attempt is on: WPA3 has core 0 for about 250 ms of it, before all else
uint8_t reason();        // the core's number for why the last join was refused or lost, 0 for none
const char* word(State s);  // the words of 8.2, "no network" for None
void ip(char* out, size_t cap);  // "" unless joined
int rssi();                      // above 0 when not known

}  // namespace wlan
