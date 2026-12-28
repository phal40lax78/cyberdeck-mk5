#include <math.h>

#include "../sys/nvs.h"
#include "../sys/wifi.h"
#include "hud_in.h"

namespace hud {

namespace {

using pen::Al;
using pen::Sign;

constexpr float kD = static_cast<float>(M_PI) / 180;
constexpr float kUs = 258, kUe = 326;            // the small gauge's angles
constexpr float kLargeUs = 254, kLargeUe = 328;  // and the large one's
constexpr uint32_t kHp = 0xF04E5E, kRam = 0x78D0BE, kTrack = 0x3A1A20, kExp = 0x96EBDF, kExpOff = 0x2C2A2C;
constexpr uint32_t kDrop = 0xA8F2EC, kDropEdge = 0xF4FFFF, kTile = 0x0B1216;
constexpr int kPips = 36;
constexpr float kPipWide = 0.74f;  // of the way from one to the next
constexpr uint32_t kDropMs = 1100, kWeekSlow = 4, kLevelMs = 7600;
constexpr int64_t kLevelNear = 120000;  // a reset seen later than this was not watched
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
  int32_t pct[2];
  uint32_t dropAt[2];  // 0: none
  int64_t to;          // epoch ms, 0: no reset ahead
  uint32_t levelAt;
};
Meter g_meter[cqlink::kProviders] = {};
int g_level = -1;

int pctOf(const cqlink::UsageWindow* w) { return w ? constrain(static_cast<int>(w->pct), 0, 100) : 0; }

// The window of a gauge's bar, by its label as window_part() in the PC's
// native/overlay/src/card.rs: 0 the 5 hours, 1 the week; null when it has none. With
// neither (Copilot) its first window stands in for the 5 hours.
const cqlink::UsageWindow* partOf(const cqlink::Usage& u, int part) {
  bool week = false;
  for (int i = 0; i < u.windowCount; i++) {
    if (!strcasecmp(u.windows[i].label, part ? "week" : "5h")) return &u.windows[i];
    week = week || !strcasecmp(u.windows[i].label, "week");
  }
  return part || week || !u.windowCount ? nullptr : &u.windows[0];
}

int pctOf(const cqlink::Usage& u, int part) { return pctOf(partOf(u, part)); }

int most(const cqlink::Usage& u) { return max(pctOf(u, 0), pctOf(u, 1)); }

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

bool falling(const Meter& w) {
  return (w.dropAt[0] && g.ms - w.dropAt[0] < kDropMs) || (w.dropAt[1] && g.ms - w.dropAt[1] < kDropMs * kWeekSlow);
}

// The gauge card's own heights and gaps, from the rim in: EXP 4, 3.6, 5 hours
// 12.3, 3, the week 15. The large one's are that 1.37 times over once they are bent,
// so before the bend they are the larger the nearer the rim (glass::flatOf).
float heightAt(int i, bool large) {
  static const float kLarge[6] = {6.8f, 16.7f, 24.8f, 48.8f, 54, 77.9f};
  // the experience line is a hair here, under three pixels before the bend
  static const float kSmall[6] = {6.6f, 9.2f, 14.2f, 31, 34.6f, 54};
  return 227.4f - (large ? kLarge : kSmall)[i];
}

void band(lv_layer_t* l, float r1, float r0, float d0, float d1, uint32_t rgb, uint8_t o, pen::Pt at) {
  const int a = lroundf(r1), b = lroundf(r0);
  pen::sector(l, a, max(2, a - b), d0, d1, rgb, o, 1, at);
}

// The health bar's end: its corner toward the pips is cut. `d1` is where it ends.
void bar(lv_layer_t* l, float r1, float r0, float d0, float d1, uint32_t rgb, uint8_t o, pen::Pt at) {
  const float a = lroundf(r1), b = lroundf(r0), cut = min(d1 - d0, (a - b) * 0.3f / a / kD);
  if (cut <= 0) return;
  band(l, a, b, d0, d1 - cut, rgb, o, at);
  const float in = d1 - cut - 0.2f;  // a little under the band, or the seam shows
  const pen::Pt p[5] = {pen::at(a, in, at), pen::at(a, d1, at), pen::at(b + (a - b) * 0.42f, d1, at), pen::at(b, d1 - cut, at), pen::at(b, in, at)};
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

// where the circle of a gauge `in` pixels further in has its centre: each is the
// same flat shape, slid from the rim, and only the bend makes them differ
pen::Pt slid(float in) { return pen::at(-in, (kLargeUs + kLargeUe) / 2); }

void gauge(lv_layer_t* l, int p, float in, bool large, uint8_t o) {
  const cqlink::Usage& u = snap().usage[p];
  const Meter& w = g_meter[p];
  // The bend only moves a point toward or from the middle, so an arc around the
  // middle stays one.
  float r[6];
  for (int i = 0; i < 6; i++) r[i] = heightAt(i, large);
  const pen::Pt at = slid(in);
  const float us = large ? kLargeUs : kUs, ue = large ? kLargeUe : kUe, all = ue - us;

  const bool moving = fabsf(in) > 0.5f;
  // a bar's dark part is drawn from just before its lit part's end: a large one is dear
  const float now = us + all * expShare(u);
  band(l, r[0], r[1], max(us, now - 0.5f), ue, kExpOff, o, at);
  band(l, r[0], r[1], us, now, kExp, o, at);

  const cqlink::UsageWindow* const part[2] = {partOf(u, 0), partOf(u, 1)};
  const float left = part[0] ? 1 - pctOf(part[0]) / 100.0f : 0;
  const float end = us + all * left;
  bar(l, r[2], r[3], max(us, end - 4), ue, kTrack, o, at);
  bar(l, r[2], r[3], us, end, kHp, o, at);
  if (w.dropAt[0]) {
    const float top = dropTop(left, g.ms - w.dropAt[0]);
    if (top > left) band(l, r[2], r[3], end, us + all * top, kDrop, o, at);
  }
  if (part[1]) {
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
  char text[24];
  if (!large) {  // what is left, in per cent, past the end of each and level with it
    for (int i = 0; i < 2; i++) {
      if (!part[i]) continue;
      snprintf(text, sizeof(text), "%d", 100 - pctOf(part[i]));
      const uint32_t rgb = u.old ? pen::kFaint : usedUp(*part[i]) ? pen::kFrame : pen::kCyan;
      pen::around(l, text, &font_s, (i ? r[4] + r[5] : r[2] + r[3]) / 2 - 6, ue + 1.5f, rgb, Al::Left, o, at);
    }
    return;
  }

  char name[24];
  providerName(u, name, sizeof(name));
  const bool codex = !strcmp(u.provider, "codex"), copilot = !strcmp(u.provider, "copilot");
  const bool agy = !strcmp(u.provider, "antigravity");
  const char two[3] = {name[0], codex ? 'X' : copilot ? 'P' : agy ? 'G' : name[1], 0};
  const float mid = (r[2] + r[5]) / 2;
  badge(l, mid, us - 25 / mid / kD, two, w.levelAt, o, at);
  aim(l, mid - 5, us - 66 / mid / kD, o, at);

  const uint32_t ink = u.old ? pen::kFaint : pen::kCyan;
  for (int i = 0; i < 2; i++) {
    if (!part[i]) continue;
    snprintf(text, sizeof(text), "%d%%", 100 - pctOf(part[i]));
    pen::around(l, text, &font_big, (i ? r[4] + r[5] : r[2] + r[3]) / 2 - 10, ue + 1.5f, !u.old && usedUp(*part[i]) ? pen::kFrame : ink,
                Al::Left, o, at);
  }
  const int64_t to = u.expReset ? u.expReset : part[0] ? part[0]->reset : 0;  // the EXP line's
  text[0] = 0;
  if (u.old) {
    kit::ageText(text, sizeof(text), u.asof, g.m.utcMs);
    if (*text && strcmp(text, "now")) strlcat(text, " old", sizeof(text));
  } else if (to > g.m.utcMs && g.m.utcMs) {
    spanText(to - g.m.utcMs, true, text, sizeof(text));
  }
  // it stands on the character, so it has a dark edge, once it is at rest
  for (const float d : {-1.2f, 1.2f}) {
    if (moving) break;
    pen::around(l, text, &font_m, r[5] - 20 + d, ue, 0x06040A, Al::Right, o, at);
    pen::around(l, text, &font_m, r[5] - 20, ue + d / r[5] / kD, 0x06040A, Al::Right, o, at);
  }
  pen::around(l, text, &font_m, r[5] - 20, ue, u.old ? pen::kFaint : pen::kCyan, Al::Right, o, at);
}

// ---- alerts

constexpr uint32_t kBoxTrack = 0x3A2C10, kBoxGround = 0x081418;

struct Shown {
  char head[32];
  char text[cqlink::textSize(cqlink::kReloadChars)];
  char icon;  // '!', 'r' round again, 'p' a lock, '?', 'm' a chip, 's' a pulse
  uint32_t rgb;   // the box's and its figure's
  uint32_t mark;  // the icon's
  float lit;      // how much of the box is lit, the last part up to its top: 0 to 1
  char fig[8];    // over the box
};

void describe(const kit::Alert& a, Shown& s) {
  const cqlink::Snapshot& n = snap();
  s.icon = '!';
  s.rgb = a.rgb;
  s.mark = 0;
  s.lit = 1;
  s.head[0] = s.text[0] = s.fig[0] = 0;
  switch (a.kind) {
    case kit::AlertKind::Permit: {
      const cqlink::PermitCard& c = cards().permit[a.index];
      s.icon = 'p';
      s.rgb = pen::kYellow;
      // no number: the call is one of a chat the user runs
      if (c.n > 0) snprintf(s.head, sizeof(s.head), "PERMIT  #%ld", static_cast<long>(c.n));
      else snprintf(s.head, sizeof(s.head), "PERMIT");
      snprintf(s.text, sizeof(s.text), "%s: %s", c.tool, c.chat);
      break;
    }
    case kit::AlertKind::Question: {
      const cqlink::AskCard& c = cards().ask[a.index];
      s.icon = '?';
      s.rgb = pen::kYellow;
      strlcpy(s.head, "QUESTION", sizeof(s.head));
      strlcpy(s.text, *c.chat ? c.chat : c.q[0].text, sizeof(s.text));
      break;
    }
    case kit::AlertKind::Ask: {
      s.icon = 'r';
      s.rgb = pen::kRed;
      strlcpy(s.head, "CONTINUE?", sizeof(s.head));
      snprintf(s.text, sizeof(s.text), "%ld can continue", static_cast<long>(n.ask.count));
      break;
    }
    case kit::AlertKind::Reload: {
      const cqlink::Reload& r = n.reloads[a.index];
      s.icon = 'r';
      s.rgb = pen::kCyan;
      strlcpy(s.head, "RELOAD", sizeof(s.head));
      strlcpy(s.text, *r.window ? r.window : "a VS Code window", sizeof(s.text));
      if (r.seen && g.m.utcMs) {
        const int left = constrain(static_cast<int>(cqlink::kReloadMs - (g.m.utcMs - r.seen)), 0, static_cast<int>(cqlink::kReloadMs));
        s.lit = static_cast<float>(left) / cqlink::kReloadMs;
        snprintf(s.fig, sizeof(s.fig), "%d", (left + 999) / 1000);
      }
      break;
    }
    case kit::AlertKind::Note: {
      const cqlink::Note& t = n.notes[a.index];
      s.rgb = t.red ? pen::kRed : pen::kCyan;
      s.mark = strcmp(t.tone, "error") ? 0 : pen::kRed;
      s.lit = t.lit / 100.0f;
      strlcpy(s.fig, t.fig, sizeof(s.fig));
      strlcpy(s.head, t.word, sizeof(s.head));
      if (!strcmp(s.head, "MEMORY") || !strcmp(s.head, "LEAK")) s.icon = 'm';
      if (!strcmp(s.head, "STATUS")) s.icon = 's';
      strlcpy(s.text, t.text, sizeof(s.text));
      break;
    }
  }
  if (!s.mark) s.mark = s.lit > 0 ? s.rgb : kBoxTrack;
}

constexpr int kAlertRows = 7;
constexpr float kAlertX[kAlertRows] = {126, 104, 92, 88, 92, 104, 126};
constexpr float kAlertTop = 62, kAlertHigh = 56;  // the first one's middle, and from one to the next
constexpr int kAlertsFrom = 34, kAlertsTo = 430;  // they are seen between these
float g_alertsAt = 0;  // the scroll they are drawn at

// they follow the rim as they are dragged
float alertX(float y) {
  const float i = constrain((y - kAlertTop) / kAlertHigh, 0.0f, kAlertRows - 1.0f);
  const int k = min(static_cast<int>(i), kAlertRows - 2);
  return pen::mix(kAlertX[k], kAlertX[k + 1], i - k);
}

// An alert's icon, `on` putting a point of it, in pixels from its box's middle, on
// the layer; `w` its lines' width.
template <typename On>
void icon(lv_layer_t* l, char which, On on, float w, uint32_t rgb) {
  auto go = [&](float x0, float y0, float x1, float y1) { pen::line(l, on(x0, y0), on(x1, y1), w, rgb); };
  auto block = [&](float x, float y, float wide, float high) {
    const pen::Pt p[4] = {on(x, y), on(x + wide, y), on(x + wide, y + high), on(x, y + high)};
    pen::poly(l, p, 4, rgb);
  };
  if (which == 'p') {  // a lock
    block(-8, -2, 16, 12);
    go(-5, -2, -5, -8);
    go(-5, -8, 0, -11);
    go(0, -11, 5, -8);
    go(5, -8, 5, -2);
  } else if (which == '?') {
    static const pen::Pt kMark[] = {{-6, -6}, {-3, -10}, {3, -10}, {6, -6}, {5, -3}, {0, 1}, {0, 4}};
    for (int q = 1; q < 7; q++) go(kMark[q - 1].x, kMark[q - 1].y, kMark[q].x, kMark[q].y);
    block(-1.5f, 8, 3, 3);
  } else if (which == 'm' || which == 's') {
    // Character view's box_icon: 12 units, two points a line
    static const pen::Pt kChip[] = {{3, 3}, {9, 3},  {9, 3}, {9, 9},  {9, 9}, {3, 9},  {3, 9}, {3, 3},
                                    {5, 1}, {5, 3},  {7, 1}, {7, 3},  {5, 9}, {5, 11}, {7, 9}, {7, 11},
                                    {1, 5}, {3, 5},  {1, 7}, {3, 7},  {9, 5}, {11, 5}, {9, 7}, {11, 7}};
    static const pen::Pt kPulse[] = {{1, 6}, {4, 6},     {4, 6}, {5.5f, 2.5f},   {5.5f, 2.5f}, {7, 9.5f},
                                     {7, 9.5f}, {8.5f, 6}, {8.5f, 6}, {11, 6}};
    const pen::Pt* at = which == 'm' ? kChip : kPulse;
    const int count = which == 'm' ? 24 : 10;
    auto of = [](float u) { return (u - 6) * 2.1f; };
    for (int q = 0; q < count; q += 2) go(of(at[q].x), of(at[q].y), of(at[q + 1].x), of(at[q + 1].y));
  } else if (which == '!') {
    // the PC's attention() in native/overlay/src/card.rs: a triangle, thicker at its
    // corners; by the gauge it is 11 pixels wide, so one line and a bar
    static const pen::Pt kTri[3] = {{0, -13}, {15, 12.3f}, {-15, 12.3f}};
    const bool fine = w > 1.5f;
    for (int q = 0; q < 3; q++) {
      const pen::Pt &a = kTri[q], &b = kTri[(q + 1) % 3];
      pen::line(l, on(a.x, a.y), on(b.x, b.y), w * (fine ? 0.75f : 1.2f), rgb);
      if (!fine) continue;
      const float dx = (b.x - a.x) * 0.26f, dy = (b.y - a.y) * 0.26f;
      pen::line(l, on(a.x, a.y), on(a.x + dx, a.y + dy), w * 1.4f, rgb);
      pen::line(l, on(b.x, b.y), on(b.x - dx, b.y - dy), w * 1.4f, rgb);
    }
    if (fine) {
      block(-1.4f, -4, 2.8f, 8);
      block(-1.4f, 6, 2.8f, 2.8f);
    } else {
      block(-2, -3, 4, 10);
    }
  } else {  // Character view's: a circle's part and its arrow
    auto of = [](float u) { return (u - 6) * 2.1f; };
    const float to = atan2f(-2.7f, 2.6f) + 2 * static_cast<float>(M_PI);
    float wasX = of(10), wasY = 0;
    for (int q = 1; q <= 14; q++) {
      const float a = to * q / 14, x = 4 * 2.1f * cosf(a), y = 4 * 2.1f * sinf(a);
      go(wasX, wasY, x, y);
      wasX = x;
      wasY = y;
    }
    go(of(9.2f), of(1), of(9.2f), of(3.4f));
    go(of(9.2f), of(3.4f), of(6.8f), of(3.4f));
  }
}

// Where a ray from the middle at turn `u`, 0 the top and clockwise, leaves the box `p`.
pen::Pt rayHit(const pen::Pt p[6], float u) {
  const float a = 2 * static_cast<float>(M_PI) * u, dx = sinf(a), dy = -cosf(a);
  float best = 99;
  for (int i = 0; i < 6; i++) {
    const pen::Pt &a0 = p[i], &b0 = p[(i + 1) % 6];
    const float ex = b0.x - a0.x, ey = b0.y - a0.y, den = dx * ey - dy * ex;
    if (fabsf(den) < 1e-6f) continue;
    const float t = (a0.x * ey - a0.y * ex) / den, s = (a0.x * dy - a0.y * dx) / den;
    if (t > 0 && s >= -1e-4f && s <= 1.0001f) best = min(best, t);
  }
  return {dx * best, dy * best};
}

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
    const pen::Pt mid = on(0, 0);
    float at[8];
    int n = 0;
    at[n++] = 1 - s.lit;
    for (int i = 1; i <= 6; i++) {  // the corners from the top right on, the top left last
      const pen::Pt& c = box[i % 6];
      const float u = fmodf(atan2f(c.x, -c.y) / (2 * static_cast<float>(M_PI)) + 1, 1);
      if (u > at[0] && u < 1) at[n++] = u;
    }
    at[n++] = 1;
    pen::Pt was = rayHit(box, at[0]);
    for (int i = 1; i < n; i++) {
      const pen::Pt now = rayHit(box, at[i]);
      const pen::Pt part[3] = {mid, on(was.x, was.y), on(now.x, now.y)};
      pen::poly(l, part, 3, s.rgb, 71);
      pen::line(l, part[1], part[2], edge, s.rgb);
      was = now;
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
  const float r = chatX((y - kC) / kPitch);
  return pen::area(r - 92, y - 16, 112, 32);
}

void chat(lv_layer_t* l, int n) {
  const float e = n - g.roll, v = chatSeen(e);
  if (v <= 0) return;
  const float y = kC + e * kPitch;
  if (!pen::touches(l, chatArea(y))) return;
  const cqlink::Row& c = snap().rows[n];
  char t[12];
  clockOf(c, t, sizeof(t));
  // a long clock ("12h02") pushes its badge in
  const float r = chatX(e), bx = min(r - 61, r - pen::width(&font_clock, t) - 14);
  const pen::Blink b = blinkNow(kit::idOf(c.key));
  const uint8_t o = 255 * v * b.o;
  // behind the badge and, with no title here, the clock
  if (b.bar > 0) pen::fill(l, bx - 14, y - 14, r + 21 - bx, 28, pen::kTeal, 51 * v * b.bar);
  if (v > 0.5f) pen::sign(l, bx, y, 8.5f, signOf(c), b, c.quiet);
  pen::text(l, t, &font_clock, r + 1, y + 7.5f, 0x06040A, Al::Right, o * 3 / 4);
  pen::text(l, t, &font_clock, r, y + 6.5f, pen::kClock, Al::Right, o);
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
float g_listed = -1;  // the scroll it is drawn at, -1: it is to be drawn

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
    if (p.y != y || p.lines != n || p.head != head) g_listed = -1;
    p = {y, n, head};
    y += (n - 1) * kLineHigh + kRowHigh;
  }
  y = max(0.0f, y - kRowHigh);
  if (y != g_long) g_listed = -1;
  g_long = y;
}

float listMost() { return max(0.0f, g_long - (kListEnd - kListTop)); }
float listY(int n) { return (listMost() > 0 ? kListTop - g.list : kC - g_long / 2) + g_place[n].y; }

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

uint32_t gaugeLook() {
  uint32_t h = snap().usageCount;
  if (!h) return 0;
  const int p = usageOrder(0);
  const cqlink::Usage& u = snap().usage[p];
  h = mixIn(mixIn(mixIn(h, p), pctOf(u, 0)), pctOf(u, 1) + u.windowCount * 256);
  h = mixIn(h, static_cast<uint32_t>(expShare(u) * 200));
  return mixIn(h, falling(g_meter[p]) ? g.ms / 33 : 0);
}

}  // namespace

// ---- shared

bool rolls() { return chats() > kSeen; }
float restRoll() { return chats() > kSeen ? kSeen / 2 : (chats() - 1) / 2.0f; }
bool listRolls() { return listMost() > 0; }
float listIn(float list) { return constrain(list, 0.0f, listMost()); }

void listOpen() {
  const int n = constrain(static_cast<int>(lroundf(g.roll)), 0, max(0, chats() - 1));
  g.list = listIn(kListTop + g_place[n].y - kC);
  g_listed = -1;
}

// One arc, flatter than the rim: seven stand whole inside the glass, and its ends
// run off over the edge, which cuts the next ones.
float chatX(float e) {
  const float dy = e * kPitch;
  return 429 - dy * dy / 580;
}

// Those under the words along the foot give way to them, and on the page of
// alerts those at both ends.
float chatSeen(float e) {
  if (fabsf(e) > kSeen) return 0;  // off the glass
  const float past = g.page == Page::Alerts ? fabsf(e) : saying() || lineOn() ? e : 0;
  return constrain(3 - past, 0.0f, 1.0f);
}

int listNear(float y) {
  for (int n = 0; n < chats(); n++) {
    const float from = listY(n) - kRowHigh / 2;
    if (y >= from && y < from + kRowHigh + (g_place[n].lines - 1) * kLineHigh) return n;
  }
  return -1;
}

float rollIn(float roll) { return rolls() ? constrain(roll, kSeen / 2 + 0.0f, chats() - 1.0f - kSeen / 2) : restRoll(); }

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

int levelUp() {
  const int p = g_level;
  g_level = -1;
  return p;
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
    if (w.to && (w.to <= now || !to || to > w.to) && llabs(now - w.to) <= kLevelNear && g.anim) {
      w.levelAt = max<uint32_t>(g.ms, 1);
      g_level = p;
    }
    w.to = to;
  }
}

float alertsIn(float to) {
  kit::Alert all[kit::kAlertMost];
  return constrain(to, 0.0f, max(0, kit::alerts(snap(), cards(), all) - kAlertRows) * kAlertHigh);
}

int alertNear(float y) {
  if (y < kAlertsFrom || y >= kAlertsTo) return -1;
  kit::Alert all[kit::kAlertMost];
  const int i = static_cast<int>(floorf((y + g.alerts - kAlertTop) / kAlertHigh + 0.5f));
  return i >= 0 && i < kit::alerts(snap(), cards(), all) ? i : -1;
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
  Meter was[cqlink::kProviders];
  memcpy(was, g_meter, sizeof(was));
  for (int p = 0; p < snap().usageCount; p++) {
    const cqlink::Usage& u = snap().usage[p];
    const int32_t pct[2] = {pctOf(u, 0), pctOf(u, 1)};
    Meter w = {};
    strlcpy(w.provider, u.provider, sizeof(w.provider));
    memcpy(w.pct, pct, sizeof(pct));
    w.to = u.expReset > g.m.utcMs ? u.expReset : 0;
    for (const Meter& o : was) {
      if (!*o.provider || strcmp(o.provider, u.provider)) continue;
      w = o;
      for (int i = 0; i < 2; i++) {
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
  if (g.page == Page::Alerts && g.alerts != g_alertsAt) {
    g_alertsAt = g.alerts;
    glass::dirty(glass::Over);
  }
  // these two show the chats and the times as well
  static uint32_t seq = 0, minute = 0;
  const uint32_t now = static_cast<uint32_t>(g.m.utcMs / 60000);
  if ((seq != g.m.seq || minute != now) && (g.page == Page::Usage || g.page == Page::Alerts)) {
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
    else g_listed = -1;  // one that is gone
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
    if (g.page == Page::Alerts) glass::dirty(glass::Over);
  }
  // a reload's seconds run: its box alone, as often as its edge moves by a pixel
  static uint32_t ran = 0;
  if (const uint32_t t = static_cast<uint32_t>(g.m.utcMs / kRunMs); t != ran) {
    ran = t;
    const int n = kit::alerts(snap(), cards(), all);
    for (int i = 0; i < n; i++) {
      if (all[i].kind != kit::AlertKind::Reload || !snap().reloads[all[i].index].seen) continue;
      if (i < kBoxes) {
        const pen::Pt c = pen::at(kBoxRad, boxDeg(i, kPast));
        const lv_area_t a = pen::area(c.x - 36, c.y - 36, 72, 72);  // its figure too
        glass::dirty(glass::Base, a);
        if (open) glass::dirty(glass::Over, a);
      }
      if (g.page == Page::Alerts) {
        const float y = kAlertTop + i * kAlertHigh - g.alerts;
        glass::dirty(glass::Over, pen::area(alertX(y) - 24, y - 26, 48, 52));
      }
    }
  }
  h = kit::idOf(linkLost());
  if (h != g_link) {
    g_link = h;
    glass::dirty(glass::Base, kAwayArea);
  }
  if (g_sayFrom && g.ms - g_sayFrom >= kSayMs) sayStop();
  if (g_sayFrom && boxMoves(*g_sayBox)) glass::dirty(glass::Base, boxArea(*g_sayBox));
}

void drawMain(lv_layer_t* l) {
  if (snap().usageCount && pen::touches(l, kGaugeArea)) gauge(l, usageOrder(0), 0, false, 255);
  boxes(l);
  if (!bannerOn() && !transferOn()) tracker(l);
  away(l);
  saidDraw(l);
  drawLine(l);
  if (bannerOn()) drawBanner(l);
  else drawTransfer(l);
}

void drawTitles(lv_layer_t* l) {
  boxes(l);
  for (int n = 0; n < chats(); n++) quest(l, n);
}

void drawAlerts(lv_layer_t* l) {
  tracker(l);
  kit::Alert all[kit::kAlertMost];
  const int n = kit::alerts(snap(), cards(), all);
  if (!n) {
    pen::text(l, "NO ALERTS", &font_m, kC, 74, pen::kFaint, Al::Mid);
    return;
  }
  const lv_area_t whole = l->_clip_area;
  if (!pen::narrow(l, {0, kAlertsFrom, 465, kAlertsTo})) return;
  Shown s;
  for (int i = 0; i < n; i++) {
    const float y = kAlertTop + i * kAlertHigh - g.alerts, x = alertX(y), z = 20;
    if (!pen::touches(l, pen::area(x - 24, y - 26, 340, 54))) continue;
    describe(all[i], s);
    tile(l, s, [&](float dx, float dy) { return pen::Pt{x + dx, y + dy}; }, z, 2.6f);
    char line[200];
    uint16_t at;
    pen::text(l, s.head, &font_m, x + 32, y - 2, s.rgb);
    if (pen::wrap(&font_m, s.text, 262, 1, line, sizeof(line), &at)) {
      pen::text(l, line, &font_m, x + 32, y + 18, 0xCFE9EC);
    }
  }
  l->_clip_area = whole;
}

void drawUsage(lv_layer_t* l) {
  tracker(l);
  boxes(l, 27);  // the large gauge's numbers reach further
  if (!snap().usageCount) pen::text(l, "NO USAGE YET", &font_m, 60, 180, pen::kFaint);
  for (int i = 0; i < snap().usageCount; i++) {
    // one at a time: a drag slides it off over the rim, and then the next one into its
    // place. Two at once are twice the drawing, too slow to follow a finger.
    const float o = (i - g.usage) * kNext, near = fabsf(o) / kNext;
    if (near < 0.5f) gauge(l, usageOrder(i), o, true, 255 * (1 - 2 * near));
  }
  pen::key(l, kAskAt.x, kAskAt.y, pen::Key::Ask, "ASK", keyOut(pen::Key::Ask) ? 0.1f : g.m.linked ? 1 : 0.35f);
}

void usageTick() {
  keyMoved(pen::Key::Ask, kAskAt.x, kAskAt.y);
  static uint32_t drawn = 0;
  uint32_t h = 7;
  for (int i = 0; i < snap().usageCount; i++) {
    const cqlink::Usage& u = snap().usage[i];
    const Meter& w = g_meter[i];
    h = mixIn(mixIn(mixIn(h, pctOf(u, 0)), pctOf(u, 1)), u.old);
    h = mixIn(h, static_cast<uint32_t>(expShare(u) * 200));
    h = mixIn(h, falling(w) ? g.ms / 33 : 0);
    h = mixIn(h, w.levelAt && g.ms - w.levelAt < kLevelMs ? g.ms / 33 : 0);
  }
  h = mixIn(h, static_cast<uint32_t>(g.m.utcMs / 60000));
  h = mixIn(h, static_cast<uint32_t>(lroundf(g.usage * 1000)));
  if (h == drawn) return;
  drawn = h;
  glass::dirty(glass::Over, {0, 16, 276, 380});  // as far as a gauge gets, sliding
}

void say(const char* text) {
  if (!*text) return;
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
