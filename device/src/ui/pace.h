// Where a usage window lands at its reset, at its average pace so far:
// native/crates/chatq-core/src/pace.rs number for number, and window_pace(),
// paced() and rush() of native/overlay/src/card.rs. No Arduino here: the
// vectors build tests it (test/vectors_main.cpp).
#pragma once

#include <math.h>
#include <stdint.h>
#include <string.h>
#include <strings.h>

#include "../link/snap.h"

namespace pace {

constexpr int64_t kFiveMs = 5 * 3600000LL, kWeekMs = 7 * 86400000LL;
constexpr float kRushMin = 0.05f;  // the least of the health bar yellow, so that a 5h barely over is seen

enum class Level : uint8_t { None, Warning, Critical };  // 90 to 100 %, past 100 %

struct Pace {
  Level level = Level::None;
  float over = 0;   // how far past the whole window it lands: 0.25 for 125 %
  int64_t out = 0;  // when it runs out, epoch ms; 0: before the reset it does not
};

// 0 for a window whose length is not known (a month)
inline int64_t length(const char* label) {
  if (!strcasecmp(label, "5h")) return kFiveMs;
  const size_t n = strlen(label);
  if (!strcasecmp(label, "week") || (n > 5 && !strcasecmp(label + n - 5, " week"))) return kWeekMs;
  return 0;
}

// `at` is when the figure was read. Nothing at the limit, under 10 % used, or
// with under a twentieth of the window gone.
inline Pace of(const char* label, int32_t pct, bool limited, int64_t reset, int64_t at, int64_t now) {
  Pace p;
  const int64_t len = length(label), left = reset - now;
  if (!len || !reset || !at || !now || left <= 0 || left > len) return p;
  const int64_t gone = at - (reset - len);
  if (limited || pct < 10 || pct >= 100 || gone < len / 20) return p;
  const double lands = static_cast<double>(pct) * len / gone;
  if (lands > 100) {
    p.level = Level::Critical;
    p.over = lands / 100 - 1;
    const int64_t out = at + llround(static_cast<double>(gone) * (100 - pct) / pct);
    if (out > now && out < reset) p.out = out;
  } else if (lands >= 90) {
    p.level = Level::Warning;
  }
  return p;
}

// none for figures that were not read again
inline Pace of(const cqlink::Usage& u, const cqlink::UsageWindow& w, int64_t now) {
  return u.old ? Pace() : of(w.label, w.pct, w.limited, w.reset, u.asof, now);
}

// a window's own severity, or its pace's where that is worse
inline Level tone(const cqlink::Usage& u, const cqlink::UsageWindow& w, int64_t now) {
  if (w.limited || w.pct >= 100 || !strcasecmp(w.sev, "critical")) return Level::Critical;
  const Level p = of(u, w, now).level;
  return p == Level::None && !strcasecmp(w.sev, "warning") ? Level::Warning : p;
}

// How much of the health bar is yellow, a share of the whole bar and no more than
// what is left of it; to a hundredth, so a reading that moves it less plays nothing.
inline float rush(const cqlink::Usage& u, const cqlink::UsageWindow& five, int64_t now) {
  const float over = of(u, five, now).over, left = 1 - five.pct / 100.0f;
  return over > 0 ? fminf(roundf(fmaxf(over, kRushMin) * 100) / 100, left) : 0;
}

}  // namespace pace
