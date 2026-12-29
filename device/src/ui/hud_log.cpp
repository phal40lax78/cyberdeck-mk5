// What has just happened, a line each at the lower left, as the pickup log of the
// PC's Character view (native/overlay/src/picklog.rs) and with its times. Both views'.
#include "hud_in.h"

namespace hud {

namespace {

constexpr int kLogs = 3;
constexpr uint32_t kLogMs = 12000, kLogFade = 500;
constexpr float kLogStep = 19;

struct Log {
  char text[64];
  uint32_t at;
};
Log g_log[kLogs];  // the oldest first
int g_logs = 0;

}  // namespace

void logLine(const char* verb, const char* what) {
  if (g_logs == kLogs) memmove(&g_log[0], &g_log[1], --g_logs * sizeof(Log));
  Log& e = g_log[g_logs++];
  snprintf(e.text, sizeof(e.text), "%s: %s", verb, what);
  e.at = g.ms;
}

bool logOn() { return g_logs; }

void logDraw(lv_layer_t* l, float foot, uint32_t rgb, uint32_t ground) {
  for (int i = 0; i < g_logs; i++) {
    const Log& e = g_log[i];
    const uint32_t age = g.ms - e.at;
    const float y = foot - (g_logs - 1 - i) * kLogStep, x = kC * 2 - rimX(y) + 4;
    const float o = g.anim && age > kLogMs ? 1 - min(1.0f, (age - kLogMs) / static_cast<float>(kLogFade)) : 1;
    char t[sizeof(e.text)];
    strlcpy(t, e.text, sizeof(t));
    if (g.anim) t[min<size_t>(sizeof(t) - 1, (age * 30 / 1000 + 1) * 5 / 2)] = 0;  // two and a half letters a 30th
    if (ground) pen::fill(l, x - 6, y - 14, pen::width(&font_s, t) + 12, kLogStep, ground, 225 * o);
    pen::said(l, t, &font_s, x, y, rgb, pen::Al::Left, 255 * o);
  }
}

void logTick(bool seen, const lv_area_t& area) {
  static uint32_t drawn = 0;
  while (g_logs && g.ms - g_log[0].at >= kLogMs + (g.anim ? kLogFade : 0)) {
    memmove(&g_log[0], &g_log[1], --g_logs * sizeof(Log));
  }
  uint32_t h = seen ? g_logs : 0;
  for (int i = 0; h && i < g_logs; i++) {
    const uint32_t age = g.ms - g_log[i].at;
    if (g.anim && (age < 1000 || age >= kLogMs)) h = h * 31 + age / 33;
    h = h * 31 + g_log[i].at;
  }
  if (h == drawn) return;
  drawn = h;
  glass::dirty(glass::Base, area);
}

}  // namespace hud
