#include <math.h>

#include "../sys/nvs.h"
#include "../sys/wifi.h"
#include "alert.h"
#include "pace.h"

namespace hud {

namespace {

using pen::Al;
using pen::Sign;

constexpr float kD = static_cast<float>(M_PI) / 180;
constexpr float kUs = 258, kUe = 326;            // the small gauge's angles
constexpr float kLargeUs = 254, kLargeUe = 328;  // and the large one's
constexpr uint32_t kHp = 0xF04E5E, kRam = 0x78D0BE, kTrack = 0x3A1A20, kExp = 0x96EBDF, kExpOff = 0x2C2A2C;
// the PC's hudRush, hudRushLost and hudPrimary (native/overlay/src/look.rs)
constexpr uint32_t kRush = 0xFFD645, kRushLost = 0xFD6F13, kWarn = 0xF0B537;
constexpr uint32_t kDrop = 0xA8F2EC, kDropEdge = 0xF4FFFF, kTile = 0x0B1216;
constexpr int kPips = 36;
constexpr float kPipWide = 0.74f;  // of the way from one to the next
constexpr uint32_t kDropMs = 1100, kWeekSlow = 4, kLevelMs = 7600;
// the yellow of the health bar (bars.rs): a gain fills, a loss is held and then closes
constexpr uint32_t kRushIn = 500, kLostHold = 200, kLostEnd = 1500;

constexpr uint32_t kSayMs = 5000;

// ---- a chat's sign that has just changed

struct Seen {
  uint32_t id;
  Sign sign;
  uint32_t at;  // 0: not of late
};
Seen g_seen[cqlink::kRows] = {};
bool g_known = false;

pen::Blink blinkNow(uint32_t id) {
  if (g.anim) {
    for (const Seen& s : g_seen) {
      if (s.id == id && s.at) return pen::blink(g.ms - s.at);
    }
  }
  return {};
}

// ---- usage as it moves

// Each window's fall by itself, and the reset the EXP line counts to, as after() and
// levels() in the PC's native/overlay/src/bars.rs keep them.
struct Meter {
  char provider[cqlink::kWordSize];
  int32_t pct[cqlink::kWindows];
  uint32_t dropAt[cqlink::kWindows];  // 0: none
  float rush, rushFrom;  // how much of the health bar is yellow, and was: shares of the bar
  uint32_t rushAt;       // 0: it stands
  int64_t to;          // epoch ms, 0: no reset ahead
  uint32_t levelAt;
};
Meter g_meter[cqlink::kProviders] = {};

int pctOf(const cqlink::UsageWindow* w) { return w ? constrain(static_cast<int>(w->pct), 0, 100) : 0; }

// neither a 5h nor a week (Copilot's premium, chat and code): each has a health bar
// of its own, as other_windows() in native/overlay/src/card.rs; a model's week is none
bool modelWeek(const cqlink::UsageWindow& w) {
  const size_t n = strlen(w.label);
  return n > 5 && !strcasecmp(w.label + n - 5, " week");
}
bool quotas(const cqlink::Usage& u) {
  bool any = false;
  for (int i = 0; i < u.windowCount; i++) {
    if (!strcasecmp(u.windows[i].label, "5h") || !strcasecmp(u.windows[i].label, "week")) return false;
    any = any || !modelWeek(u.windows[i]);
  }
  return any;
}

// The window of a gauge's bar, by its label as window_part() there: 0 the 5 hours,
// 1 the week; null when it has none. Of quotas, the bars in turn.
const cqlink::UsageWindow* partOf(const cqlink::Usage& u, int part) {
  if (quotas(u)) {
    for (int i = 0; i < u.windowCount; i++) {
      if (!modelWeek(u.windows[i]) && !part--) return &u.windows[i];
    }
    return nullptr;
  }
  for (int i = 0; part < 2 && i < u.windowCount; i++) {
    if (!strcasecmp(u.windows[i].label, part ? "week" : "5h")) return &u.windows[i];
  }
  return nullptr;
}

int pctOf(const cqlink::Usage& u, int part) { return pctOf(partOf(u, part)); }

int most(const cqlink::Usage& u) { return max(max(pctOf(u, 0), pctOf(u, 1)), pctOf(u, 2)); }

bool usedUp(const cqlink::UsageWindow& w) { return w.limited || pctOf(&w) >= 100; }

float expShare(const cqlink::Usage& u) {
  if (!u.expReset || u.expLen <= 0 || !g.m.utcMs) return 0;
  return constrain(1 - static_cast<float>(u.expReset - g.m.utcMs) / u.expLen, 0.0f, 1.0f);
}

// The share a drop's fill reaches, `t` ms after the bar landed at `left`: whole at
// once, held, eased down; -1 while none plays (bars::top).
float dropTop(float left, uint32_t t) {
  if (t >= kDropMs) return -1;
  const float p = t < 300 ? 0 : (t - 300) / 800.0f;
  return left + (1 - left) * (1 - p * p * (3 - 2 * p));
}

float weekTop(const Meter& w, float left) { return w.dropAt[1] ? dropTop(left, (g.ms - w.dropAt[1]) / kWeekSlow) : -1; }

float rushOf(const cqlink::Usage& u) {
  const cqlink::UsageWindow* five = quotas(u) ? nullptr : partOf(u, 0);
  return five ? pace::rush(u, *five, g.m.utcMs) : 0;
}

// one that ends is gone at once
bool rushing(const Meter& w) { return w.rushAt && w.rush > 0 && g.ms - w.rushAt < (w.rush > w.rushFrom ? kRushIn : kLostEnd); }

// Where the solid yellow ends, and what stands past it: the half lit gain or the
// orange loss (Rush::ends).
void rushEnds(const Meter& w, float& solid, float& past) {
  solid = past = w.rush;
  if (!rushing(w)) return;
  const float t = g.ms - w.rushAt;
  if (w.rush > w.rushFrom) solid = pen::mix(w.rushFrom, w.rush, t / kRushIn);
  else past = pen::mix(w.rushFrom, w.rush, constrain((t - kLostHold) / (kLostEnd - kLostHold), 0.0f, 1.0f));
}

// a bar's number: by its window's severity or its pace, the health's yellow with its
// bar but never from red (tone() in the PC's ram())
uint32_t inkOf(const cqlink::Usage& u, const Meter& w, int part) {
  if (u.old) return pen::kFaint;
  const cqlink::UsageWindow& win = *partOf(u, part);
  const bool worst = usedUp(win) || !strcasecmp(win.sev, "critical");
  if (!part && w.rush > 0 && !worst) return kRush;
  const pace::Level tone = pace::tone(u, win, g.m.utcMs);
  return tone == pace::Level::Critical ? pen::kFrame : tone == pace::Level::Warning ? kWarn : pen::kCyan;
}

bool falling(const cqlink::Usage& u, const Meter& w) {
  const uint32_t slow = quotas(u) ? 1 : kWeekSlow;  // the pips fall slower
  for (int i = 0; i < cqlink::kWindows; i++) {
    if (w.dropAt[i] && g.ms - w.dropAt[i] < kDropMs * (i == 1 ? slow : 1)) return true;
  }
  return rushing(w);
}

// The gauge card's own heights and gaps, from the rim in: EXP 4, 3.6, 5 hours
// 12.3, 3, the week 15. The large one's are that 1.37 times over once they are bent,
// so before the bend they are the larger the nearer the rim (glass::flatOf).
float heightAt(int i, float k) {
  static const float kLarge[6] = {6.8f, 16.7f, 24.8f, 48.8f, 54, 77.9f};
  // the experience line is a hair here, under three pixels before the bend
  static const float kSmall[6] = {6.6f, 9.2f, 14.2f, 31, 34.6f, 54};
  return 227.4f - pen::mix(kSmall[i], kLarge[i], k);
}

void band(lv_layer_t* l, float r1, float r0, float d0, float d1, uint32_t rgb, uint8_t o, pen::Pt at) {
  const int a = lroundf(r1), b = lroundf(r0);
  pen::sector(l, a, max(2, a - b), d0, d1, rgb, o, 1, at);
}

// The health bar's end: its corner toward the pips is cut. `d1` is where it ends;
// one laid over another that ends `on` degrees further has what it reaches of that cut.
void bar(lv_layer_t* l, float r1, float r0, float d0, float d1, uint32_t rgb, uint8_t o, pen::Pt at, float on = 0) {
  if (d1 <= d0) return;
  const float a = lroundf(r1), b = lroundf(r0), whole = (a - b) * 0.3f / a / kD, cut = min(d1 - d0, whole - on);
  if (cut <= 0) return band(l, a, b, d0, d1, rgb, o, at);
  band(l, a, b, d0, d1 - cut, rgb, o, at);
  const float in = d1 - cut - 0.2f;  // a little under the band, or the seam shows
  const float up = on > 0 ? 0.42f * cut / whole : 0.42f;
  const pen::Pt p[5] = {pen::at(a, in, at), pen::at(a, d1, at), pen::at(b + (a - b) * up, d1, at), pen::at(b, d1 - cut, at), pen::at(b, in, at)};
  pen::poly(l, p, 5, rgb, o);
}

// One of the game's RAM pips, the mean of the 36 in design/cp-ui/ref/hud/s0_tl.png: its
// foot's corner toward the bar's end is cut, the side toward the start has a notch over
// the foot, and near the top there is a small hole. pen::poly wants no hollow corner,
// so it is three pieces, one over the other. `moving`: only its outline, in one piece,
// as 36 whole ones a gauge are too slow to follow a finger.
void pip(lv_layer_t* l, float r1, float r0, float d, float w, uint32_t rgb, uint8_t o, bool hole, bool moving, pen::Pt at) {
  auto q = [&](float x, float y) { return pen::at(r1 + (r0 - r1) * y, d + w * x, at); };
  if (moving) {
    const pen::Pt all[5] = {q(0.05f, 0), q(1, 0), q(1, 0.85f), q(0.5f, 1), q(0.05f, 1)};
    pen::poly(l, all, 5, rgb, o);
    return;
  }
  const pen::Pt body[5] = {q(0.2f, 0), q(1, 0), q(1, 0.85f), q(0.5f, 1), q(0.2f, 1)};
  const pen::Pt head[5] = {q(0, 0), q(0.45f, 0), q(0.45f, 0.72f), q(0.2f, 0.72f), q(0, 0.63f)};
  const pen::Pt foot[5] = {q(0.02f, 1), q(0.45f, 1), q(0.45f, 0.85f), q(0.2f, 0.85f), q(0.02f, 0.92f)};
  pen::poly(l, body, 5, rgb, o);
  pen::poly(l, head, 5, rgb, o);
  pen::poly(l, foot, 5, rgb, o);
  if (!hole) return;
  const pen::Pt dot[4] = {q(0.24f, 0.1f), q(0.48f, 0.1f), q(0.48f, 0.17f), q(0.24f, 0.17f)};
  pen::poly(l, dot, 4, kTile, o / 2);
}

// ---- the badge of the large gauge, with the level up that a reset is

// The badge `t` ms into its level up, bars::level_at number for number: its scale, how
// strong its letters, its chevron and the flood are, and how far the chevron has risen.
struct Level {
  float scale = 1, letters = 1, up = 0, rise = 0, flood = 0;
};

Level levelNow(uint32_t t) {
  Level v;
  if (t >= kLevelMs) return v;
  auto p = [&](float a, float b) { return constrain((t - a) / (b - a), 0.0f, 1.0f); };
  auto soft = [](float x) { return x * x * (3 - 2 * x); };
  for (uint32_t b : {0u, 3600u}) {
    if (t < b || t - b >= 300) continue;
    v.scale *= t - b < 50 ? 1 + 0.3f * p(b, b + 50) : t - b < 200 ? 1.3f : 1.3f - 0.3f * soft(p(b + 200, b + 300));
  }
  auto set = [&](float letters, float up, float rise) { v.letters = letters, v.up = up, v.rise = rise; };
  if (t < 300) set(1, 0, 0);
  else if (t < 450) set(1 - p(300, 450), p(300, 450), soft(p(300, 450)));
  else if (t < 600) set(0, 1, 1);
  else if (t < 650) set(0, 1 - p(600, 650), 1);
  else if (t < 750) set(0, 0, 0);
  else if (t < 950) set(0, p(750, 950), soft(p(750, 950)));
  else if (t < 1000) set(0, 1 - p(950, 1000), 1);
  else if (t < 1300) set(0, 0, 0);
  else if (t < 1450) set(0, p(1300, 1450), soft(p(1300, 1450)));
  else if (t < 1550) set(p(1450, 1550), 1 - p(1450, 1550), 1);
  else if (t < 2250) set(1, 0, 0);
  else if (t < 2300) set(1 - p(2250, 2300), 0, 0);
  else if (t < 2550) set(0, 0, 0);
  else if (t < 2600) set(p(2550, 2600), 0, 0);
  else if (t < 4000) set(1, 0, 0);
  else if (t < 4150) set(1 - p(4000, 4150), 0, 0);
  else if (t < 4350) set(0, 1, soft(p(4150, 4250)));
  else if (t < 4450) set(0, 1 - p(4350, 4450), 1);
  else if (t < 4550) set(0, 0, 0);
  else set(p(4550, 4650), 0, 0);
  v.flood = t < 2250 ? 0 : t < 7000 ? p(2250, 2400) : 1 - soft(p(7000, 7600));
  return v;
}

uint32_t between(uint32_t a, uint32_t b, float k) {
  uint32_t out = 0;
  for (int i = 0; i < 24; i += 8) out |= static_cast<uint32_t>(lroundf(pen::mix(a >> i & 255, b >> i & 255, k))) << i;
  return out;
}

void badge(lv_layer_t* l, float r, float deg, const char* letters, uint32_t levelAt, uint8_t o, pen::Pt at) {
  const pen::Pt c = pen::at(r, deg, at);
  const float sn = sinf(deg * kD), cs = cosf(deg * kD);
  const Level v = levelNow(levelAt ? g.ms - levelAt : kLevelMs);
  auto turn = [&](float x, float y) -> pen::Pt {
    x *= v.scale * 1.1f, y *= v.scale * 1.6f;  // the bend leaves 0.7 of what lies across the rim
    return {c.x + x * cs - y * sn, c.y + x * sn + y * cs};
  };
  const pen::Pt box[5] = {turn(-20, -20), turn(20, -20), turn(20, 20), turn(-10, 20), turn(-20, 10)};
  pen::poly(l, box, 5, kTile, o);
  pen::loop(l, box, 5, 2.4f, kRam, o);
  if (v.flood > 0) {
    pen::poly(l, box, 5, pen::kCyan, o * v.flood);
    pen::loop(l, box, 5, 2.4f, pen::kCyan, o * v.flood);
  }
  if (v.up > 0) {  // 0.42 of the badge wide, 0.26 high, 0.15 thick
    const float my = (1 - v.rise) * 12;
    const uint32_t rgb = between(kDropEdge, kTile, v.flood);
    const pen::Pt a[4] = {turn(0, my - 5.2f), turn(8.4f, my - 0.8f), turn(8.4f, my + 5.2f), turn(0, my + 0.8f)};
    const pen::Pt b[4] = {turn(0, my - 5.2f), turn(0, my + 0.8f), turn(-8.4f, my + 5.2f), turn(-8.4f, my - 0.8f)};
    pen::poly(l, a, 4, rgb, o * v.up);
    pen::poly(l, b, 4, rgb, o * v.up);
  }
  pen::around(l, letters, &font_big, r - 10, deg, between(kRam, kTile, v.flood), Al::Mid, o * v.letters, at);
}

// the red mark beyond the badge, as bars::decor in native/overlay/src/bars.rs has
// it: a diamond round four dots, a dot off the middle of each of its sides, a small
// L at each corner. It stands upright, not along the rim: aslant it is no diamond.
void aim(lv_layer_t* l, float r, float deg, uint8_t o, pen::Pt at) {
  const pen::Pt c = pen::at(r, deg, at);
  const float sn = sinf(deg * kD), cs = cosf(deg * kD);
  auto turn = [&](float x, float y) -> pen::Pt {
    // stretched across the rim as the badge is
    const float u = (x * cs + y * sn) * 1.1f, v = (y * cs - x * sn) * 1.6f;
    return {c.x + u * cs - v * sn, c.y + u * sn + v * cs};
  };
  auto go = [&](float x0, float y0, float x1, float y1) { pen::line(l, turn(x0, y0), turn(x1, y1), 1.6f, kHp, o * 7 / 10); };
  constexpr float w = 8, h = 8.5f, ex = 9.7f, ey = 11.7f, leg = 2.4f, z = 1;
  for (float x : {-1.0f, 1.0f}) {
    for (float y : {-1.0f, 1.0f}) {
      go(x * w, 0, 0, y * h);
      go(x * (ex - leg), y * ey, x * ex, y * ey);
      go(x * ex, y * ey, x * ex, y * (ey - leg));
      for (const pen::Pt d : {pen::Pt{x * 1.9f, y * 2.1f}, pen::Pt{x * 5.4f, y * 5.9f}}) {
        const pen::Pt dot[4] = {turn(d.x - z, d.y - z), turn(d.x + z, d.y - z), turn(d.x + z, d.y + z), turn(d.x - z, d.y + z)};
        pen::poly(l, dot, 4, kHp, o * 7 / 10);
      }
    }
  }
}

// The gauge of provider `p`, `turn` degrees along the rim from its place and grown by
// `k`, 0 to 1. `next`: one that only looks in beside the grown one, with no marks.
void gauge(lv_layer_t* l, int p, float turn, float k, uint8_t o, bool next = false) {
  const cqlink::Usage& u = snap().usage[p];
  const Meter& w = g_meter[p];
  // The bend only moves a point toward or from the middle, so an arc around the
  // middle stays one.
  float r[6];
  for (int i = 0; i < 6; i++) r[i] = heightAt(i, k);
  const pen::Pt at = {kC, kC};
  const bool large = k >= 0.999f;
  const float us = pen::mix(kUs, kLargeUs, k) + turn, ue = pen::mix(kUe, kLargeUe, k) + turn, all = ue - us;

  const bool moving = next || (k > 0 && !large) || g.usage != g.usageAt;
  // a bar's dark part is drawn from just before its lit part's end: a large one is dear
  const float now = us + all * expShare(u);
  band(l, r[0], r[1], max(us, now - 0.5f), ue, kExpOff, o, at);
  band(l, r[0], r[1], us, now, kExp, o, at);

  const cqlink::UsageWindow* const part[3] = {partOf(u, 0), partOf(u, 1), partOf(u, 2)};
  const bool each = quotas(u);  // a health bar each, as far apart as the bar and the pips
  const float pitch = r[2] - r[4];
  for (int i = 0; i < 3; i++) {
    if (i && !(each && part[i])) break;
    const float top = r[2] - i * pitch, foot = r[3] - i * pitch;
    const float left = part[i] ? 1 - pctOf(part[i]) / 100.0f : 0, end = us + all * left;
    float solid = 0, past = 0;
    if (!i) rushEnds(w, solid, past);
    // all of it yellow is drawn so, with no red at its edges
    const bool whole = solid > 0 && solid >= left;
    bar(l, top, foot, max(us, end - 4), ue, kTrack, o, at);
    bar(l, top, foot, us, end, whole ? kRush : kHp, o, at);
    auto over = [&](float to, uint32_t rgb, uint8_t a) {
      const float e = us + all * min(to, left);
      if ((e - us) * kD * top >= 1) bar(l, top, foot, us, e, rgb, a, at, end - e);
    };
    if (!whole) {
      if (past > solid) over(past, w.rush > w.rushFrom ? kRush : kRushLost, w.rush > w.rushFrom ? o / 2 : o);
      over(solid, kRush, o);
    }
    if (w.dropAt[i]) {
      const float to = dropTop(left, g.ms - w.dropAt[i]);
      if (to > left) band(l, top, foot, end, us + all * to, kDrop, o, at);
    }
  }
  if (part[1] && !each) {
    const float week = 1 - pctOf(part[1]) / 100.0f, step = all * 0.97f / (kPips - 1 + kPipWide);
    const int lit = static_cast<int>(ceilf(week * kPips));
    const float fill = max(0.0f, weekTop(w, week)) * kPips;
    for (int i = 0; i < kPips; i++) {
      const float d = us + i * step, held = constrain(fill - i, 0.0f, 1.0f);
      pip(l, r[4], r[5], d, step * kPipWide, i < lit ? kRam : held >= 1 ? kDrop : kHp, o, large, moving, at);
      // the pip it is leaving empties from its top down
      if (i >= lit && held > 0 && held < 1) band(l, r[5] + (r[4] - r[5]) * held, r[5], d, d + step * kPipWide, kDrop, o, at);
    }
  }
  auto midOf = [&](int i) { return i && !each ? (r[4] + r[5]) / 2 : (r[2] + r[3]) / 2 - i * pitch; };
  char text[24];
  if (k < 0.5f) {  // what is left, in per cent, past the end of each and level with it
    for (int i = 0; i < 3; i++) {
      if (!part[i]) continue;
      snprintf(text, sizeof(text), "%d", 100 - pctOf(part[i]));
      pen::around(l, text, &font_s, midOf(i) - 6, ue + 1.5f, inkOf(u, w, i), Al::Left, o, at);
    }
    return;
  }

  char name[24];
  providerName(u, name, sizeof(name));
  const bool codex = !strcmp(u.provider, "codex"), copilot = !strcmp(u.provider, "copilot");
  const bool agy = !strcmp(u.provider, "antigravity");
  const char two[3] = {name[0], codex ? 'X' : copilot ? 'P' : agy ? 'G' : name[1], 0};
  const float mid = (r[2] + r[5]) / 2;
  if (next && turn < 0) {  // the one after has its end here, not its badge
    const pen::Pt c = pen::at(mid, ue + 7);
    pen::text(l, two, &font_l, c.x, c.y + 7.5f, kRam, Al::Mid, o);
    return;
  }
  if (large) badge(l, mid, us - 25 / mid / kD, two, w.levelAt, o, at);
  if (large && !next) aim(l, mid - 5, us - 66 / mid / kD, o, at);

  if (next) return;
  for (int i = 0; i < 3; i++) {
    if (!part[i]) continue;
    snprintf(text, sizeof(text), "%d%%", 100 - pctOf(part[i]));
    pen::around(l, text, &font_big, midOf(i) - 10, ue + 1.5f, inkOf(u, w, i), Al::Left, o, at);
  }
  if (!large) return;
  const int64_t to = u.expReset ? u.expReset : part[0] ? part[0]->reset : 0;  // the EXP line's
  text[0] = 0;
  if (u.old) {
    kit::ageText(text, sizeof(text), u.asof, g.m.utcMs);
    if (*text && strcmp(text, "now")) strlcat(text, " old", sizeof(text));
  } else if (to > g.m.utcMs && g.m.utcMs) {
    spanText(to - g.m.utcMs, true, text, sizeof(text));
  }
  // under the last bar
  const float base = (each && part[2] ? r[3] - 2 * pitch : r[5]) - 20;
  // it stands on the character, so it has a dark edge, once it is at rest
  auto say = [&](const char* s, float deg, uint32_t rgb) {
    for (const float d : {-1.2f, 1.2f}) {
      if (moving) break;
      pen::around(l, s, &font_m, base + d, deg, 0x06040A, Al::Right, o, at);
      pen::around(l, s, &font_m, base, deg + d / base / kD, 0x06040A, Al::Right, o, at);
    }
    pen::around(l, s, &font_m, base, deg, rgb, Al::Right, o, at);
  };
  // a 5h running out says when, the reset after it where both fit (card.rs's ram())
  const int64_t gone = !each && part[0] ? pace::of(u, *part[0], g.m.utcMs).out : 0;
  if (!gone) return say(text, ue, u.old ? pen::kFaint : pen::kCyan);
  char when[24], out[32], tail[32];
  kit::whenText(when, sizeof(when), gone, g.m.utcMs, g.m.tz);
  snprintf(out, sizeof(out), "out ~%s", when);
  snprintf(tail, sizeof(tail), " \xC2\xB7 %s", text);
  const float wide = pen::width(&font_m, tail) / base / kD;
  const bool both = *text && wide + pen::width(&font_m, out) / base / kD <= all;
  if (both) say(tail, ue, pen::kCyan);
  say(out, both ? ue - wide : ue, pen::kFrame);
}

// ---- alerts

constexpr uint32_t kBoxGround = 0x081418;

// status_box in the PC's native/overlay/src/hud.rs without its figure: a square of
// half side `z`, two corners cut, its dark ground and dim track; the lit share, up to
// the top clockwise, tinted and with a bright edge; the icon half as wide as it.
template <typename On>
void tile(lv_layer_t* l, const Shown& s, On on, float z, float edge) {
  const float k = z * 7 / 18;
  const pen::Pt box[6] = {{-z, -z}, {z - k, -z}, {z, -z + k}, {z, z}, {-z + k, z}, {-z, z - k}};
  pen::Pt p[6];
  for (int i = 0; i < 6; i++) p[i] = on(box[i].x, box[i].y);
  pen::poly(l, p, 6, kBoxGround, 230);
  pen::loop(l, p, 6, edge * 0.75f, kBoxTrack);
  if (s.lit >= 1) {
    pen::poly(l, p, 6, s.rgb, 71);
    pen::loop(l, p, 6, edge, s.rgb);
  } else if (s.lit > 0) {
    pen::Pt e[8];
    const int n = edgeOf(box, 1 - s.lit, 1, e);
    for (int i = 1; i < n; i++) {
      const pen::Pt part[3] = {on(0, 0), on(e[i - 1].x, e[i - 1].y), on(e[i].x, e[i].y)};
      pen::poly(l, part, 3, s.rgb, 71);
      pen::line(l, part[1], part[2], edge, s.rgb);
    }
  }
  const float f = z / 25.2f;  // icon()'s 12 units are 25.2 wide, the box's half is 18 of its 36
  icon(l, s.icon, [&](float x, float y) { return on(x * f, y * f); }, edge * 0.8f, s.mark);
}

// Character view's status boxes (status_box in the PC's native/overlay/src/hud.rs),
// past the end of the gauge and its numbers, along the rim, each one's figure over it.
// Each is drawn taller than wide, as the bend leaves about 0.6 of what lies across the
// rim there.
constexpr int kBoxes = 7;
constexpr float kBoxRad = 184, kBoxHalf = 8.2f, kBoxTall = 1.7f, kBoxStep = 6.2f;
const lv_area_t kBoxesArea = {8, 8, 390, 150};
constexpr int kRunMs = 250;  // a reload's 30 s go once round its box, about 100 pixels

// where the i-th stands, `past` the gauge's end, in degrees
constexpr float kPast = 14;
float boxDeg(int i, float past) { return (snap().usageCount ? kUe + past : kUe - 38) + i * kBoxStep; }

void boxes(lv_layer_t* l, float past = kPast) {
  if (!pen::touches(l, kBoxesArea)) return;
  kit::Alert all[kit::kAlertMost];
  const int n = min(kit::alerts(snap(), cards(), all), kBoxes);
  Shown s;
  for (int i = 0; i < n; i++) {
    describe(all[i], s);
    const float deg = boxDeg(i, past), sn = sinf(deg * kD), cs = cosf(deg * kD);
    const pen::Pt c = pen::at(kBoxRad, deg);
    auto on = [&](float x, float y) -> pen::Pt {
      y *= kBoxTall;
      return {c.x + x * cs - y * sn, c.y + x * sn + y * cs};
    };
    tile(l, s, on, kBoxHalf, 1.6f);
    if (*s.fig) pen::around(l, s.fig, &font_xs, kBoxRad + kBoxHalf * kBoxTall + 5, deg, s.rgb, Al::Mid);
  }
}

// ---- the chats

lv_area_t chatArea(float y) {
  const float r = chatX((y - kC) / pitch());
  if (g.page == Page::Chats) return pen::area(r - 132, y - 22, 152, 44);
  return pen::area(r - 92, y - 16, 112, 32);
}

void chat(lv_layer_t* l, int n) {
  const float e = n - g.roll, v = chatSeen(e);
  if (v <= 0) return;
  const bool big = g.page == Page::Chats && g.open >= 0.5f;
  const float y = kC + e * pitch(), z = big ? 1.33f : 1;
  const lv_font_t* const f = big ? &font_big : &font_clock;
  if (!pen::touches(l, chatArea(y))) return;
  const cqlink::Row& c = snap().rows[n];
  char t[12];
  clockOf(c, t, sizeof(t));
  // a long clock ("12h02") pushes its badge in
  const float r = chatX(e), bx = min(r - 61 * z, r - pen::width(f, t) - 14 * z);
  const pen::Blink b = blinkNow(kit::idOf(c.key));
  const uint8_t o = 255 * v * b.o;
  // behind the badge and, with no title here, the clock
  if (b.bar > 0) pen::fill(l, bx - 14 * z, y - 14 * z, r + 7 + 14 * z - bx, 28 * z, pen::kTeal, 51 * v * b.bar);
  if (v > 0.5f) pen::sign(l, bx, y, 8.5f * z, signOf(c), b, c.quiet);
  const float foot = y + 6.5f * z;
  pen::text(l, t, f, r + 1, foot + 1, 0x06040A, Al::Right, o * 3 / 4);
  pen::text(l, t, f, r, foot, pen::kClock, Al::Right, o);
}

void tracker(lv_layer_t* l) {
  for (int n = 0; n < chats(); n++) chat(l, n);
}

// ---- the page of titles: Character view's quest list. Its sizes are those of
// LIST_Q in the PC's native/overlay/src/card.rs, whose text is 21, at 23 / 21:
// the project and the title in one size, the badge as tall as their line

// from where a row's clock ends at the rim. The clocks follow the rim, the rows
// half as much: kFollow of the way in from the rim at the list's first line
constexpr float kFollow = 0.5f;
constexpr float kHeadIn = 333, kBoxIn = 297, kTextIn = 275, kTitleW = 228;
constexpr float kRowHigh = 37, kLineHigh = 32, kGroupGap = 14, kBox = 13;
constexpr float kListTop = 96, kListEnd = 370;  // where the first and the last line stand

float rowX(float y) {
  const float least = rimX(kListTop);
  return least + (min(rimX(y), rimX(kC)) - least) * kFollow;
}

struct Place {
  float y;  // the title's first line, from the first project's name
  int lines;
  bool head;
};
Place g_place[cqlink::kRows];
float g_long = 0;     // from the first project's name to the last line
float g_listed = NAN;  // the scroll it is drawn at, NAN: it is to be drawn

int titleOf(const cqlink::Row& c, char* lines, size_t cap, uint16_t* at) {
  return pen::wrap(&font_l, c.title, kTitleW, 2, lines, cap, at);
}

void layList() {
  static char lines[300];
  uint16_t at[2];
  float y = 0;
  for (int i = 0; i < chats(); i++) {
    const cqlink::Row& c = snap().rows[i];
    const bool head = !i || strcmp(c.project, snap().rows[i - 1].project);
    if (head) y += kRowHigh + (i ? kGroupGap : 0);
    const int n = max(1, titleOf(c, lines, sizeof(lines), at));
    Place& p = g_place[i];
    if (p.y != y || p.lines != n || p.head != head) g_listed = NAN;
    p = {y, n, head};
    y += (n - 1) * kLineHigh + kRowHigh;
  }
  y = max(0.0f, y - kRowHigh);
  if (y != g_long) g_listed = NAN;
  g_long = y;
}

float listMost() { return max(0.0f, g_long - (kListEnd - kListTop)); }
// where the first project's name stands, not scrolled: a list that fits is in the middle
float listTop() { return listMost() > 0 ? kListTop : kC - g_long / 2; }
float listY(int n) { return listTop() - g.list + g_place[n].y; }

// a line fades out past the first and the last place
float seenAt(float y) { return constrain(min(y - kListTop + 24, kListEnd + 24 - y) / 24, 0.0f, 1.0f); }

lv_area_t questArea(int n) {
  const Place& p = g_place[n];
  const float up = p.head ? kRowHigh + 20 : 20;
  return pen::area(36, listY(n) - up, 418, up + 20 + (p.lines - 1) * kLineHigh);
}

void quest(lv_layer_t* l, int n) {
  if (!pen::touches(l, questArea(n))) return;
  const cqlink::Row& c = snap().rows[n];
  static char lines[300];
  uint16_t at[2];
  const float y = listY(n), hy = y - kRowHigh;
  if (const float v = g_place[n].head ? seenAt(hy) : 0; v > 0) {
    char name[sizeof(c.project)];
    strlcpy(name, *c.project ? c.project : "OTHER", sizeof(name));
    for (char* p = name; *p; p++) {
      if (*p >= 'a' && *p <= 'z') *p -= 32;
    }
    if (pen::wrap(&font_l, name, 250, 1, lines, sizeof(lines), at)) {
      pen::text(l, lines, &font_l, rowX(hy) - kHeadIn, hy + 7.5f, pen::kYellow, Al::Left, 255 * v);
    }
    pen::crosshair(l, rimX(hy), hy, 22, 255 * v);
  }
  const Sign s = signOf(c);
  const pen::Blink b = blinkNow(kit::idOf(c.key));
  const uint32_t ink = pen::lit(pen::ink(s), b);
  const float r = rimX(y), box_x = rowX(y) - kBoxIn, text_x = rowX(y) - kTextIn;
  const int count = titleOf(c, lines, sizeof(lines), at);
  for (int i = 0; i < count; i++) {
    const float ly = y + i * kLineHigh, v = seenAt(ly);
    if (v <= 0) continue;
    const char* t = lines + at[i];
    const float from = i ? text_x - 6 : box_x - kBox - 3;
    if (b.bar > 0) pen::fill(l, from, ly - 16, text_x + 8 + pen::width(&font_l, t) - from, kLineHigh, pen::kTeal, 51 * v * b.bar);
    pen::text(l, t, &font_l, text_x, ly + 7.5f, ink, Al::Left, 255 * v * b.o);
  }
  const float v = seenAt(y);
  if (v <= 0) return;
  pen::Blink box = b;
  box.o *= v;
  pen::sign(l, box_x, y, kBox, s, box, c.quiet);
  char t[12];
  clockOf(c, t, sizeof(t));
  pen::text(l, t, &font_m, r + 1, y + 8.5f, 0x06040A, Al::Right, 191 * v);
  pen::text(l, t, &font_m, r, y + 7.5f, pen::kClock, Al::Right, 255 * v);
}

// ---- what the character says

char g_said[cqlink::textSize(cqlink::kReloadChars)] = "";
Box* g_sayBox = nullptr;
uint32_t g_sayFrom = 0;  // 0: nothing is said

void saidDraw(lv_layer_t* l) {
  if (g_sayFrom) boxDraw(l, *g_sayBox);
}

// ---- the log

constexpr float kLogFoot = 368;
const lv_area_t kLogArea = {62, 312, 330, 378};

// it gives way to what else stands along the foot
bool logSeen() { return logOn() && !g_sayFrom && !lineOn() && !bannerOn() && !transferOn() && !*linkLost(); }

// ---- with no PC

// The flatline's box in the screen's corner (telemetry in the PC's
// native/overlay/src/flatlined.rs), its reason in place of its rows of figures.
const lv_area_t kAwayArea = {60, 328, 406, 428};

void away(lv_layer_t* l) {
  if (!*linkLost() || g_sayFrom || !pen::touches(l, kAwayArea)) return;
  constexpr float x = 133, y = 346, w = 200, h = 37, bar = 17;
  constexpr uint32_t kDim = 0x7A1A24, kInk = 0xFF5159;
  boxShade(l, x - 8, y - 6, w + 16, h + 34);
  pen::fill(l, x, y, w, bar, kDim);
  const pen::Pt box[4] = {{x, y}, {x + w, y}, {x + w, y + h}, {x, y + h}};
  pen::loop(l, box, 4, 1.4f, kDim);
  for (const float d : {1.0f, 0.0f}) {  // over its own dark, as the red bar's words
    pen::text(l, "CONNECTION LOST", &font_s, x + 6 + d, y + h - 5 + d, d ? 0x06040A : kInk);
    pen::text(l, linkLost(), &font_s, x + 6 + d, y + h + 17 + d, d ? 0x06040A : kInk);
  }
}

// ---- what is on show, so that only a change is drawn

const lv_area_t kGaugeArea = {0, 20, 182, 290};
const lv_area_t kChatsArea = {230, 0, 465, 465};

uint32_t g_drawn[cqlink::kRows], g_gauge, g_alerts, g_link;
float g_rolled = -99;
bool g_open = false;

uint32_t mixIn(uint32_t h, uint32_t v) { return (h ^ v) * 16777619u; }

// what of a gauge's bars and numbers their percents do not tell
uint32_t barsLook(const cqlink::Usage& u, const Meter& w) {
  uint32_t h = mixIn(pctOf(u, 2), lroundf(w.rush * 100));
  for (int i = 0; i < cqlink::kWindows; i++) h = mixIn(h, partOf(u, i) ? inkOf(u, w, i) : 0);
  return h;
}

uint32_t gaugeLook() {
  uint32_t h = snap().usageCount;
  if (!h) return 0;
  const int p = usageOrder(0);
  const cqlink::Usage& u = snap().usage[p];
  h = mixIn(mixIn(mixIn(h, p), pctOf(u, 0)), pctOf(u, 1) + u.windowCount * 256);
  h = mixIn(h, barsLook(u, g_meter[p]));
  h = mixIn(h, static_cast<uint32_t>(expShare(u) * 200));
  return mixIn(h, falling(u, g_meter[p]) ? g.ms / 33 : 0);
}

}  // namespace

// ---- shared

float pitch() { return g.page == Page::Chats ? pen::mix(kPitch, kGrownPitch, g.open) : kPitch; }
int seenNow() { return g.page == Page::Chats ? kGrownSeen : kSeen; }
bool rolls() { return chats() > seenNow(); }
float restRoll() { return rolls() ? seenNow() / 2 : (chats() - 1) / 2.0f; }
bool listRolls() { return chats() > 0; }
// from the first project's name in the middle, where the glass is widest, to the last line there
float listIn(float list) { return constrain(list, min(0.0f, listTop() - kC), max(0.0f, listTop() + g_long - kC)); }

void listOpen(int n, float y) {
  g.list = constrain(listTop() + g_place[constrain(n, 0, max(0, chats() - 1))].y - y, 0.0f, listMost());
  g_listed = NAN;
}

// One arc, flatter than the rim: seven stand whole inside the glass, and its ends
// run off over the edge, which cuts the next ones.
float chatX(float e) {
  const float dy = e * pitch();
  return 429 - dy * dy / 580;
}

// Those under the words along the foot give way to them.
float chatSeen(float e) {
  if (fabsf(e) > kSeen) return 0;  // off the glass
  const float past = saying() || lineOn() ? e : 0;
  return constrain(3 - past, 0.0f, 1.0f);
}

int listNear(float y) {
  for (int n = 0; n < chats(); n++) {
    const float from = listY(n) - kRowHigh / 2;
    if (y >= from && y < from + kRowHigh + (g_place[n].lines - 1) * kLineHigh) return n;
  }
  return -1;
}

float rollIn(float roll) { return rolls() ? constrain(roll, seenNow() / 2 + 0.0f, chats() - 1.0f - seenNow() / 2) : restRoll(); }

pen::Sign signOf(const cqlink::Row& r) {
  static const struct {
    const char* word;
    Sign sign;
  } kSigns[] = {{"need", Sign::Need}, {"unread", Sign::Unread}, {"work", Sign::Work},
                {"done", Sign::Done}, {"cut", Sign::Cut},       {"queue", Sign::Queue}};
  for (const auto& k : kSigns) {
    if (!strcmp(r.sign, k.word)) return k.sign;
  }
  return Sign::Done;
}

// format_row_clock() in native/overlay/src/model.rs: days from 24 hours on, and one
// that counts down says the minute it is in
void spanText(int64_t ms, bool down, char* out, size_t cap) {
  const long min = static_cast<long>((ms / 1000 + (down ? 59 : 0)) / 60);
  if (min >= 1440) snprintf(out, cap, "%ldd%02ld", ::min(min / 1440, 99L), min / 60 % 24);
  else snprintf(out, cap, "%ldh%02ld", min / 60, min % 60);
}

void clockOf(const cqlink::Row& r, char* out, size_t cap) {
  out[0] = 0;
  const int64_t now = g.m.utcMs;
  if (!now) return;
  if (r.clockTo > now) {
    char t[12];
    spanText(r.clockTo - now, true, t, sizeof(t));
    snprintf(out, cap, "%s%s", isdigit(t[1]) ? "" : "-", t);  // two digits leave it no room, as on the PC
  } else if (r.clockFrom && r.clockFrom <= now) {
    spanText(now - r.clockFrom, false, out, cap);
  }
}

void providerName(const cqlink::Usage& u, char* out, size_t cap) {
  strlcpy(out, u.provider, cap);
  for (char* p = out; *p; p++) *p = toupper(*p);
}

float rimX(float y) {
  const float d = fabsf(y - kC) + 7;
  return kC + sqrtf(max(0.0f, 213 * 213 - d * d)) - 2;
}

int usageOrder(int i) {
  int at[cqlink::kProviders];
  const int n = snap().usageCount;
  for (int k = 0; k < n; k++) {
    int j = k;
    for (; j > 0 && most(snap().usage[at[j - 1]]) < most(snap().usage[k]); j--) at[j] = at[j - 1];
    at[j] = k;
  }
  return i < n ? at[i] : 0;
}

bool limitedAt(int p) {
  if (p >= snap().usageCount) return false;
  const cqlink::Usage& u = snap().usage[p];
  for (int i = 0; i < u.windowCount; i++) {
    if (u.windows[i].limited) return true;
  }
  return false;
}

const cqlink::UsageWindow* resetOf(const cqlink::Usage& u) {
  // reset_window() in native/overlay/src/clock.rs, as the PC sends it
  if (u.back >= 0 && u.back < u.windowCount && u.windows[u.back].reset > g.m.utcMs) return &u.windows[u.back];
  const cqlink::UsageWindow* next = nullptr;
  for (int i = 0; i < u.windowCount; i++) {
    const cqlink::UsageWindow& w = u.windows[i];
    if (w.limited) return &w;  // no reset ahead is known, or an overlay before `back`
    if (w.reset > g.m.utcMs && (!next || w.reset < next->reset)) next = &w;
  }
  return next;
}

// bars::levels: the reset an EXP line counted to has come, or the window has moved on
// to a later one with it near.
static void levels() {
  const int64_t now = g.m.utcMs;
  if (!now) return;
  for (int p = 0; p < snap().usageCount; p++) {
    const cqlink::Usage& u = snap().usage[p];
    Meter& w = g_meter[p];
    const int64_t to = u.expReset > now ? u.expReset : 0;
    if (windowCame(w.to, to, now)) {
      if (g.anim) w.levelAt = max<uint32_t>(g.ms, 1);
      char name[24];
      providerName(u, name, sizeof(name));
      logLine(windowVerb(u), name);
    }
    w.to = to;
    // its yellow goes on from what is on the screen, a change still playing too (bars::rushes)
    const float rush = rushOf(u);
    if (rush == w.rush) continue;
    float solid, past;
    rushEnds(w, solid, past);
    w.rushFrom = rush > solid ? solid : past;
    w.rush = rush;
    w.rushAt = g.anim ? max<uint32_t>(g.ms, 1) : 0;
  }
}

void mainSnap() {
  const uint32_t at = max<uint32_t>(g.ms, 1);  // never 0
  Seen now[cqlink::kRows] = {};
  for (int i = 0; i < chats(); i++) {
    // one new to the list blinks too; with more at the PC it may only have moved up
    now[i] = {kit::idOf(snap().rows[i].key), signOf(snap().rows[i]), g_known && !snap().more ? at : 0};
    for (const Seen& s : g_seen) {
      if (s.id == now[i].id) now[i].at = s.sign == now[i].sign ? s.at : at;
    }
  }
  memcpy(g_seen, now, sizeof(now));
  layList();

  // by its name, and also after a time with no PC: a fall in between still plays
  static Meter was[cqlink::kProviders];  // off the stack
  memcpy(was, g_meter, sizeof(was));
  for (int p = 0; p < snap().usageCount; p++) {
    const cqlink::Usage& u = snap().usage[p];
    const int32_t pct[cqlink::kWindows] = {pctOf(u, 0), pctOf(u, 1), pctOf(u, 2)};
    Meter w = {};
    w.rush = w.rushFrom = rushOf(u);  // a gauge coming in plays none
    strlcpy(w.provider, u.provider, sizeof(w.provider));
    memcpy(w.pct, pct, sizeof(pct));
    w.to = u.expReset > g.m.utcMs ? u.expReset : 0;
    for (const Meter& o : was) {
      if (!*o.provider || strcmp(o.provider, u.provider)) continue;
      w = o;
      for (int i = 0; i < cqlink::kWindows; i++) {
        if (pct[i] != w.pct[i]) w.dropAt[i] = pct[i] > w.pct[i] && g.anim ? at : 0;
        w.pct[i] = pct[i];
      }
      break;
    }
    g_meter[p] = w;
  }
  g_known = g.m.linked;
  if (!g_known) memset(g_seen, 0, sizeof(g_seen));
}

void mainTick() {
  const bool open = g.page == Page::Titles;
  if (open != g_open) {
    g_open = open;
    memset(g_drawn, 0, sizeof(g_drawn));
    g_rolled = -99;
  }
  static bool words = false;
  if (const bool now = saying() || lineOn(); g.roll != g_rolled || words != now) {
    if (words == now && fabsf(g.roll - g_rolled) < 1) {  // where each one was and is
      for (int n = 0; n < chats(); n++) {
        const lv_area_t a = chatArea(kC + (n - g_rolled) * kPitch), b = chatArea(kC + (n - g.roll) * kPitch);
        glass::dirty(glass::Base, {min(a.x1, b.x1), min(a.y1, b.y1), max(a.x2, b.x2), max(a.y2, b.y2)});
      }
      glass::still();
    } else {
      glass::dirty(glass::Base, kChatsArea);
    }
    words = now;
    g_rolled = g.roll;
  }
  if (open && g.list != g_listed) {
    g_listed = g.list;
    glass::dirty(glass::Over);
  }
  // these show the chats and the times as well
  static uint32_t seq = 0, minute = 0;
  const uint32_t now = static_cast<uint32_t>(g.m.utcMs / 60000);
  if ((seq != g.m.seq || minute != now) && (g.page == Page::Usage || g.page == Page::Chats)) {
    glass::dirty(glass::Over);
  }
  seq = g.m.seq;
  minute = now;
  for (int n = 0; n < cqlink::kRows; n++) {
    uint32_t h = 0;
    if (isChat(n) && (open || chatSeen(n - g.roll) > 0)) {
      const cqlink::Row& c = snap().rows[n];
      const uint32_t id = kit::idOf(c.key);
      char t[12];
      clockOf(c, t, sizeof(t));
      const Sign s = signOf(c);
      h = mixIn(mixIn(mixIn(id, static_cast<uint32_t>(s)), pen::look(blinkNow(id))), kit::idOf(t));
      h = mixIn(h, c.quiet);
      if (open) h = mixIn(mixIn(h, kit::idOf(c.title)), kit::idOf(c.project));
    }
    if (h == g_drawn[n]) continue;
    g_drawn[n] = h;
    if (!open) glass::dirty(glass::Base, chatArea(kC + (n - g.roll) * kPitch));
    else if (isChat(n)) glass::dirty(glass::Over, questArea(n));
    else g_listed = NAN;  // one that is gone
  }

  levels();
  uint32_t h = gaugeLook();
  if (h != g_gauge) {
    g_gauge = h;
    glass::dirty(glass::Base, kGaugeArea);
  }
  kit::Alert all[kit::kAlertMost];
  h = kit::alerts(snap(), cards(), all);
  for (int i = static_cast<int>(h) - 1; i >= 0; i--) h = mixIn(h, all[i].id);
  h = mixIn(h, snap().usageCount > 0);  // they stand after the gauge
  for (int i = 0; i < snap().noteCount; i++) {
    const cqlink::Note& t = snap().notes[i];
    h = mixIn(mixIn(h, t.lit * 2 + t.red), kit::idOf(t.fig));
  }
  if (h != g_alerts) {
    g_alerts = h;
    glass::dirty(glass::Base, kBoxesArea);
  }
  // a reload's seconds run: its box alone, as often as its edge moves by a pixel
  static uint32_t ran = 0;
  if (const uint32_t t = static_cast<uint32_t>(g.m.utcMs / kRunMs); t != ran) {
    ran = t;
    const int n = kit::alerts(snap(), cards(), all);
    for (int i = 0; i < n; i++) {
      if (all[i].kind != kit::AlertKind::Reload || !snap().reloads[all[i].index].seen) continue;
      if (i < kBoxes) {
        // under a grown gauge they stand further on
        const bool gauge = g.page == Page::Usage;
        const pen::Pt c = pen::at(kBoxRad, boxDeg(i, gauge ? pen::mix(kPast, 27, g.open) : kPast));
        const lv_area_t a = pen::area(c.x - 36, c.y - 36, 72, 72);  // its figure too
        if (!gauge) glass::dirty(glass::Base, a);
        if (open || gauge || g.page == Page::Chats) glass::dirty(glass::Over, a);
      }
    }
  }
  h = kit::idOf(linkLost());
  if (h != g_link) {
    g_link = h;
    glass::dirty(glass::Base, kAwayArea);
  }
  // grown or not, the chats at rest are drawn as they stand now
  static bool grown = false;
  if (const bool now = g.page == Page::Chats; now != grown) {
    grown = now;
    g_rolled = -99;
    glass::dirty(glass::Base, kChatsArea);
  }
  if (g.page == Page::Chats) {
    static float roll = -99, wide = -1;
    if (roll != g.roll || wide != g.open) glass::dirty(glass::Over, kChatsArea);
    roll = g.roll, wide = g.open;
    for (int n = 0; n < chats(); n++) {
      if (pen::look(blinkNow(kit::idOf(snap().rows[n].key)))) glass::dirty(glass::Over, chatArea(kC + (n - g.roll) * pitch()));
    }
  }
  logTick(logSeen(), kLogArea);
  if (g_sayFrom && g.ms - g_sayFrom >= kSayMs) sayStop();
  if (g_sayFrom && boxMoves(*g_sayBox)) glass::dirty(glass::Base, boxArea(*g_sayBox));
}

void drawMain(lv_layer_t* l) {
  if (snap().usageCount && pen::touches(l, kGaugeArea)) gauge(l, usageOrder(0), 0, false, 255);
  boxes(l);
  if (!bannerOn() && !transferOn()) tracker(l);
  away(l);
  if (logSeen() && pen::touches(l, kLogArea)) logDraw(l, kLogFoot, pen::kCyan);
  saidDraw(l);
  drawLine(l);
  if (bannerOn()) drawBanner(l);
  else drawTransfer(l);
}

void drawTitles(lv_layer_t* l) {
  boxes(l);
  for (int n = 0; n < chats(); n++) quest(l, n);
}

void drawChats(lv_layer_t* l) {
  if (snap().usageCount && pen::touches(l, kGaugeArea)) gauge(l, usageOrder(0), 0, 0, 255);
  boxes(l);
  tracker(l);
}

// The gauge grown in its place, and as much as there is room for of the one before and
// the one after it along the rim.
void drawUsage(lv_layer_t* l) {
  tracker(l);
  const float k = g.open;
  if (g.usage < 0.01f) boxes(l, pen::mix(kPast, 27, k));  // the grown gauge's numbers reach further
  if (!snap().usageCount) pen::text(l, "NO USAGE YET", &font_m, 60, 180, pen::kFaint);
  const lv_area_t whole = l->_clip_area;
  for (int i = 0; i < snap().usageCount; i++) {
    const float d = i - g.usage, far = min(1.0f, fabsf(d));
    if (fabsf(d) > 1.01f || (k < 0.999f && far > 0.5f)) continue;
    if (far < 0.99f) {
      gauge(l, usageOrder(i), -d * kNext, k, pen::mix(255, 150, far), far > 0.5f);
      continue;
    }
    // it fades out away from the grown one
    static const lv_area_t kAfter[3] = {{0, 300, 189, 465}, {190, 300, 219, 465}, {220, 300, 249, 465}};
    static const lv_area_t kBefore[3] = {{200, 0, 279, 110}, {280, 0, 304, 110}, {305, 0, 329, 110}};
    for (int j = 0; j < 3; j++) {
      if (pen::narrow(l, (d > 0 ? kAfter : kBefore)[j])) gauge(l, usageOrder(i), -d * kNext, k, 150 - 50 * j, true);
      l->_clip_area = whole;
    }
  }
}

void usageTick() {
  static uint32_t drawn = 0;
  uint32_t h = 7;
  for (int i = 0; i < snap().usageCount; i++) {
    const cqlink::Usage& u = snap().usage[i];
    const Meter& w = g_meter[i];
    h = mixIn(mixIn(mixIn(mixIn(h, pctOf(u, 0)), pctOf(u, 1)), u.old), barsLook(u, w));
    h = mixIn(h, static_cast<uint32_t>(expShare(u) * 200));
    h = mixIn(h, falling(u, w) ? g.ms / 33 : 0);
    h = mixIn(h, w.levelAt && g.ms - w.levelAt < kLevelMs ? g.ms / 33 : 0);
  }
  h = mixIn(h, static_cast<uint32_t>(g.m.utcMs / 60000));
  h = mixIn(h, static_cast<uint32_t>(lroundf(g.usage * 1000)));
  h = mixIn(h, static_cast<uint32_t>(lroundf(g.open * 1000)));
  if (h == drawn) return;
  drawn = h;
  glass::dirty(glass::Over, {0, 0, 392, 465});  // as far as a gauge gets, turning
}

void say(const char* text) {
  if (!*text || taking()) return;
  strlcpy(g_said, text, sizeof(g_said));
  if (!g_sayBox && !(g_sayBox = boxNew())) return;
  if (g_sayFrom) glass::dirty(glass::Base, boxArea(*g_sayBox));
  boxLay(*g_sayBox, {talkVoice(), g_said, "", nullptr, 0, -1, false, kLineL, kLineR, kLineFoot}, true);
  g_sayFrom = max<uint32_t>(g.ms, 1);  // `| 1` is later than now: it was over as it began
  glass::dirty(glass::Base, boxArea(*g_sayBox));
}

bool saying() { return g_sayFrom != 0; }

void sayStop() {
  if (!g_sayFrom) return;
  g_sayFrom = 0;
  glass::dirty(glass::Base, boxArea(*g_sayBox));
}

// Why there is no PC. While it is said it covers what away() draws, so it names
// the cause itself. "the PC's Settings": this device has a Settings of its own.
static const char* awayWords() {
  if (g.v->up && g.v->haveSnap && g.v->stale) return "Your PC is up, but the overlay froze. Try restarting it.";
  if (store::num(store::Num::Carrier) == store::kBle) {
    return "I only listen on Bluetooth, and your PC is not there. My Settings can change that.";
  }
  switch (wlan::state()) {
    case wlan::State::None: return "Nobody told me the WiFi. Pair me from the PC's Settings.";
    case wlan::State::Connecting: return "Still joining the WiFi. Poke me again in a moment.";
    case wlan::State::WrongPassword: return "The WiFi refused my password. Give me a new one in the PC's Settings.";
    case wlan::State::NoNetwork: return "I cannot find your WiFi. Did the router move out?";
    case wlan::State::NoAddress: return "The WiFi let me in, then gave me no address. Try restarting the router.";
    case wlan::State::Joined: break;
  }
  return "Your PC went quiet. It is asleep, or the overlay is closed.";
}

// The most pressing thing there is, in one or two sentences.
void sayNow() {
  char t[200], span[24];
  if (!g.m.linked) return say(awayWords());
  for (int i = 0; i < snap().usageCount; i++) {
    if (!limitedAt(i)) continue;
    char name[24];
    providerName(snap().usage[i], name, sizeof(name));
    // the 5 hours' reset does not end a week's limit whose own is not known
    const cqlink::UsageWindow* w = resetOf(snap().usage[i]);
    kit::whenText(span, sizeof(span), w->limited ? w->reset : 0, g.m.utcMs, g.m.tz);
    snprintf(t, sizeof(t), *span ? "%s hit its limit. Back at %s." : "%s hit its limit.", name, span);
    return say(t);
  }
  int work = 0;
  for (int i = 0; i < chats(); i++) {
    const cqlink::Row& r = snap().rows[i];
    if (signOf(r) == Sign::Work) work++;
    if (signOf(r) != Sign::Need) continue;
    kit::ageText(span, sizeof(span), r.since, g.m.utcMs);
    const char* who = *r.project ? r.project : r.title;
    if (*span && strcmp(span, "now")) snprintf(t, sizeof(t), "%s needs you. Waiting %s already.", who, span);
    else snprintf(t, sizeof(t), "%s needs you.", who);
    return say(t);
  }
  if (snap().counts.unread > 0) {
    const long n = snap().counts.unread;
    snprintf(t, sizeof(t), n == 1 ? "%ld chat finished. Go have a look." : "%ld chats finished. Go have a look.", n);
    return say(t);
  }
  if (work) {
    snprintf(t, sizeof(t), work == 1 ? "%d chat at work. Nothing needs you." : "%d chats at work. Nothing needs you.", work);
    return say(t);
  }
  say("All quiet. Suspiciously quiet.");
}

}  // namespace hud
