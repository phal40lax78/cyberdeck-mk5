// What keeps the AMOLED from burning in, and what wakes it (desk-device-spec
// 8.2, "Burn-in", "Waking"). Guesses until the panel has been
// looked at over weeks.
#pragma once

#include <stdint.h>

namespace rest {

constexpr uint32_t kDimAfterMs = 30000;  // no touch and no wake
constexpr int kDimPercent = 20;          // of the set brightness
constexpr uint32_t kWakeMs = 30000;

constexpr int kNightPercent = 35;  // of the set brightness, while night dimming is on
constexpr int kNightEnds = 7;      // o'clock

constexpr int kFacePercent = 25;  // of the set brightness, for the clock face

constexpr int kBrightMin = 5;
constexpr int kBrightMax = 100;
constexpr int kBrightDefault = 60;

}  // namespace rest
