// The clock face: it stands on the glass in place of a dark screen, and for a moment
// it says how full the battery is when a cable goes in. Thin lines on black, and at
// rest all of it a few pixels elsewhere every minute, for the panel's sake.
#include <math.h>

#include "../m0/hw.h"
#include "hud_in.h"
#if CHATQ_PANEL
#include "panel/panel.h"
#endif

namespace hud {

namespace {

using pen::Al;

constexpr uint32_t kFillMs = 900;
constexpr uint32_t kLow = 15;
#if !CHATQ_PANEL
constexpr int kRingR = 212, kRingW = 9;  // the splash's
constexpr uint32_t kTrack = 0x16262B, kSoftCyan = 0x3FA6AE;
#endif

uint32_t g_from = 0;   // when the cable went in, 0: at rest
float g_full = 0;      // how much of the splash's ring is there, degrees; in Panel view of the battery, percent
int g_cell = -1;       // percent, below 0 with no battery
hw::Supply g_supply{};
uint32_t g_readAt = 0, g_look = 0;

void readCell() {
  g_readAt = g.ms;
  g_cell = hw::batteryPercent();
  g_supply = hw::supply();
}

bool low() { return g_cell >= 0 && g_cell <= static_cast<int>(kLow) && !g_supply.in; }

const char* chargeWord() {
  return g_cell < 0 ? "No battery" : g_supply.charging ? "Charging" : g_cell >= 95 ? "Charged" : "Plugged in";
}

#if !CHATQ_PANEL
uint32_t ink() { return low() ? pen::kRed : pen::kCyan; }

float degOf(float percent) { return constrain(percent, 0.0f, 100.0f) * 3.6f; }

void ring(lv_layer_t* l, int r, int w, float d0, float d1, uint32_t rgb, pen::Pt mid) {
  for (float d = d0; d < d1; d += 120) pen::sector(l, r, w, d, min(d + 120, d1), rgb, 255, 1, mid);  // it does half a circle at most
}
#endif

// where the face stands this minute: a round of twelve places, five pixels out
pen::Pt place() {
  const float a = (g.m.haveTime ? g.m.utcMs / 60000 : g.ms / 60000) % 12 * static_cast<float>(M_PI) / 6;
  return {roundf(kC + 5 * cosf(a)), roundf(kC + 5 * sinf(a))};
}

// The reset that comes next, of a limit that is reached before any other's
const cqlink::UsageWindow* nextReset(int& provider) {
  const cqlink::UsageWindow* best = nullptr;
  for (int i = 0; i < snap().usageCount; i++) {
    const cqlink::UsageWindow* w = resetOf(snap().usage[i]);
    if (!w || w->reset <= g.m.utcMs) continue;
    if (best && (w->limited != best->limited ? best->limited : w->reset >= best->reset)) continue;
    best = w;
    provider = i;
  }
  return best;
}

#if CHATQ_PANEL

using panel::hue;

const lv_area_t kCellArea = {140, 140, 330, 240};  // the battery and all that moves in it

// Panel view's: the settings' battery, large, filling to where it is
void drawCharge(lv_layer_t* l) {
  pen::fill(l, 0, 0, glass::kN, glass::kN, hue.frame);
  const uint32_t rgb = low() ? hue.red : g_supply.charging ? hue.warn : hue.accent;
  panel::battery(l, kC - 4, 190, 5, g_full, g_supply.in, rgb, hue.frame);
  char t[8];
  if (g_cell >= 0) {
    snprintf(t, sizeof(t), "%d", g_cell);
    // three cells as the clock's, and the sign after them
    const float wide = panel::digitsWide(3) * 1.6f, x = kC - (wide + 6 + pen::width(&font_l, "%")) / 2;
    panel::digits(l, t, 3, x, 256, 1.6f, rgb);
    pen::text(l, "%", &font_l, x + wide + 6, 256 + 27 * 1.6f, rgb);
  }
  pen::text(l, chargeWord(), &font_m, kC, 330, hue.dim, Al::Mid);
}

// On black whatever the theme: it stands for a dark screen, and black is an AMOLED's
// unlit. The time, what comes back next and the battery, with no dial.
void drawRest(lv_layer_t* l) {
  const pen::Pt c = place();
  const uint32_t words = panel::lightness(hue.text) > panel::lightness(hue.frame) ? hue.text : hue.frame;
  const uint32_t soft = panel::blend(words, 0, 0.35f);
  char t[64], at[24];
  if (g.m.haveTime) {
    kit::clockText(at, sizeof(at), g.m.utcMs, g.m.tz);
    pen::text(l, at, &font_digits, c.x, c.y + 4, words, Al::Mid);
    int provider = 0;
    if (const cqlink::UsageWindow* w = nextReset(provider)) {
      char name[24], in[24];
      panel::fullName(snap().usage[provider], name, sizeof(name));
      snprintf(t, sizeof(t), "%s %s %s", name, w->label, w->limited ? "back" : "resets");
      pen::text(l, t, &font_m, c.x, c.y + 44, w->limited ? hue.red : soft, Al::Mid);
      kit::whenText(at, sizeof(at), w->reset, g.m.utcMs, g.m.tz);
      leftText(in, sizeof(in), w->reset - g.m.utcMs);
      snprintf(t, sizeof(t), "%s \xC2\xB7 %s", at, in);
      pen::text(l, t, &font_m, c.x, c.y + 68, hue.accent, Al::Mid);
    }
  }
  if (g_cell < 0) return;
  const float y = g.m.haveTime ? c.y - 72 : c.y;
  snprintf(t, sizeof(t), "%d%%", g_cell);
  const float x = c.x - (34 + 8 + pen::width(&font_m, t)) / 2;
  const uint32_t rgb = low() ? hue.red : g_supply.charging ? hue.warn : hue.accent;
  panel::battery(l, x + 15, y, 1, g_cell, g_supply.in, rgb, 0);
  pen::text(l, t, &font_m, x + 42, y + 6, soft);
}

#else

void drawCharge(lv_layer_t* l) {
  ring(l, kRingR, kRingW, 0, 360, kTrack, pen::kMid);
  if (g_full > 0) ring(l, kRingR, kRingW, 0, g_full, ink(), pen::kMid);
  bolt(l, kC, 158, 2, g_supply.charging ? pen::kYellow : pen::kCyan);
  char t[8];
  if (g_cell >= 0) {
    snprintf(t, sizeof(t), "%d%%", g_cell);
    pen::text(l, t, &font_digits, kC, 254, ink(), Al::Mid);
  }
  pen::text(l, chargeWord(), &font_l, kC, 292, 0xC9C2C4, Al::Mid);
}

void drawRest(lv_layer_t* l) {
  const pen::Pt c = place();
  char t[64], at[24];
  if (g_cell >= 0) ring(l, 222, 3, 0, max(1.0f, degOf(g_cell)), ink() == pen::kRed ? pen::kRed : kSoftCyan, c);
  if (g.m.haveTime) {
    for (int d = 0; d < 360; d += 15) {
      const bool long_ = d % 90 == 0;
      pen::line(l, pen::at(202, d, c), pen::at(long_ ? 192 : 198, d, c), 1.5f, 0x5A2320);
    }
    int provider = 0;
    const float now = dayDeg(g.m.utcMs);
    if (const cqlink::UsageWindow* w = nextReset(provider)) {
      const int64_t left = w->reset - g.m.utcMs;
      const float to = now + min(359.0f, left / 240000.0f);
      ring(l, 201, 3, now, to, kSoftCyan, c);
      const pen::Pt e = pen::at(200, to, c);
      pen::disc(l, e.x, e.y, 5, pen::kCyan);
      char name[24];
      providerName(snap().usage[provider], name, sizeof(name));
      kit::whenText(at, sizeof(at), w->reset, g.m.utcMs, g.m.tz);
      snprintf(t, sizeof(t), "%s %s %s", name, w->label, w->limited ? "back" : "resets");
      pen::text(l, t, &font_m, c.x, c.y + 56, w->limited ? pen::kRed : 0x9A7F83, Al::Mid);
      char in[24];
      leftText(in, sizeof(in), left);
      snprintf(t, sizeof(t), "%s \xC2\xB7 %s", at, in);
      pen::text(l, t, &font_l, c.x, c.y + 84, kSoftCyan, Al::Mid);
    }
    const pen::Pt n = pen::at(200, now, c);
    pen::disc(l, n.x, n.y, 6, pen::kRed);
    kit::clockText(at, sizeof(at), g.m.utcMs, g.m.tz);
    pen::text(l, at, &font_digits, c.x, c.y + 14, pen::kCyan, Al::Mid);
  }
  if (g_cell < 0) return;
  // with no time yet the battery is all there is to say
  const float y = g.m.haveTime ? c.y - 66 : c.y + 8;
  snprintf(t, sizeof(t), "%d%%", g_cell);
  const float wide = pen::width(&font_l, t), x = c.x - (wide + (g_supply.in ? 16 : 0)) / 2;
  if (g_supply.in) bolt(l, x + 5, y - 8, 0.9f, g_supply.charging ? pen::kYellow : kSoftCyan);
  pen::text(l, t, &font_l, x + (g_supply.in ? 16 : 0), y, ink() == pen::kRed ? pen::kRed : kSoftCyan);
}

#endif

}  // namespace

void bolt(lv_layer_t* l, float x, float y, float z, uint32_t rgb) {
  const pen::Pt up[3] = {{x + 2 * z, y - 9 * z}, {x - 6 * z, y + 2 * z}, {x + 1 * z, y + 2 * z}};
  const pen::Pt down[3] = {{x - 2 * z, y + 9 * z}, {x + 6 * z, y - 2 * z}, {x - 1 * z, y - 2 * z}};
  pen::poly(l, up, 3, rgb);
  pen::poly(l, down, 3, rgb);
}

void faceOpen(bool charge) {
  g_from = charge ? g.ms | 1 : 0;
  g_full = 0;
  g_look = 0;
  readCell();
}

void faceTick() {
  if (g.ms - g_readAt >= 1000) readCell();
  uint32_t h = (g_cell + 2) * 8u + g_supply.in * 4u + g_supply.charging * 2u + (g_from != 0);
  if (!g_from) {
    int provider = 0;
    const cqlink::UsageWindow* w = nextReset(provider);
    h = h * 31u + static_cast<uint32_t>(g.m.haveTime ? g.m.utcMs / 60000 : g.ms / 60000);
    if (w) h = h * 31u + static_cast<uint32_t>(w->reset / 1000) * 2u + w->limited;
  }
  if (h != g_look) {
    g_look = h;
    glass::dirty(glass::Over);
  }
  if (!g_from) return;
#if CHATQ_PANEL
  const float full = max(g_cell, 0) * (g.anim ? pen::ease((g.ms - g_from) / static_cast<float>(kFillMs)) : 1);
  if (full <= g_full) return;
  g_full = full;
  glass::dirty(glass::Over, kCellArea);
#else
  const float to = degOf(g_cell) * (g.anim ? pen::ease((g.ms - g_from) / static_cast<float>(kFillMs)) : 1);
  if (to <= g_full) return;
  // only where the ring has grown
  lv_area_t a = {glass::kN, glass::kN, 0, 0};
  for (float d = g_full - 1; d < to + 5; d += 4) {
    for (const int r : {kRingR + 2, kRingR - kRingW - 2}) {
      const pen::Pt p = pen::at(r, min(d, to + 1));
      a.x1 = min<int32_t>(a.x1, p.x), a.y1 = min<int32_t>(a.y1, p.y);
      a.x2 = max<int32_t>(a.x2, p.x + 1), a.y2 = max<int32_t>(a.y2, p.y + 1);
    }
  }
  g_full = to;
  glass::dirty(glass::Over, a);
#endif
}

void drawFace(lv_layer_t* l) {
  if (g_from) drawCharge(l);
  else drawRest(l);
}

}  // namespace hud
