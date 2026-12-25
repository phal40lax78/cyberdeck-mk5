// The app's screens for the round panel (spec 8.2): which of Pair, Confirm and
// the main screen (hud.h) is on show, and how BOOT, time and the link move
// between them; the dimming too. Loop task only. The link task's word comes in
// through cqlink::tcp::view().
#pragma once

#include <lvgl.h>

namespace screens {

// Build them. Needs ui::init(). Without it tick() still obeys a `forget`.
void init();

// Once a loop: pick what is on show and fill it.
void tick();

// BOOT on a lit screen: one step back.
void boot();

// A serial command put a chart up: the app stays off the screen until BOOT.
void chart();

// Say so on the screen, and restart.
[[noreturn]] void restart();

// Erase the pairing and the WiFi, and restart (spec 7.3).
void forget();

}  // namespace screens
